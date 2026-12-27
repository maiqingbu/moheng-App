//! 批次 67：修订提交新的正式版本，旧正文不能被覆盖，作者要能读回改前那一版。

use ai_novel_production_system_core::commands::KernelState;
use ai_novel_production_system_core::project_db::paths::AppPaths;
use ai_novel_production_system_core::repositories::ui_projection::chapter_version_detail;
use serde_json::json;
use tempfile::tempdir;

const NOW: &str = "2026-12-12T00:00:00Z";
const PROJECT: &str = "p1";
const CHAPTER: &str = "chap:one";

fn seed_two_versions(connection: &libsql_rusqlite::Connection) {
    let scope = json!({"level":"CHAPTER","chapterId":CHAPTER}).to_string();
    connection
        .execute(
            "INSERT INTO books(book_id,project_id,book_no,title,status,created_at,updated_at) VALUES ('book:one',?1,1,'正篇','ACTIVE',?2,?2)",
            libsql_rusqlite::params![PROJECT, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO volumes(volume_id,project_id,book_id,volume_no,title,status,chapter_start,chapter_end,target_words,created_at,updated_at) VALUES ('vol:one',?1,'book:one',1,'第一卷','READY',1,10,1000,?2,?2)",
            libsql_rusqlite::params![PROJECT, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO chapters(chapter_id,project_id,volume_id,chapter_no,title,importance_class,status,word_count,created_at,updated_at) VALUES (?1,?2,'vol:one',1,'第一份锚点笔记','NORMAL','COMMITTED',2100,?3,?3)",
            libsql_rusqlite::params![CHAPTER, PROJECT, NOW],
        )
        .unwrap();
    for (artifact_id, hash, created_at, payload) in [
        (
            "art:first",
            "a".repeat(64),
            "2026-12-11T00:00:00Z",
            json!({"body":"旧正文第一段。"}),
        ),
        (
            "art:second",
            "b".repeat(64),
            "2026-12-12T00:00:00Z",
            json!({"body":"新正文第一段。","revision":{"instruction":"开头先察觉茶里有异样"}}),
        ),
    ] {
        connection
            .execute(
                "INSERT INTO artifacts(artifact_id,project_id,artifact_type,scope_level,scope_key,version,schema_version,artifact_status,payload_hash,provenance_json,created_at,committed_at) VALUES (?1,?2,'FinalChapter','CHAPTER',?3,1,'m0a.artifact.v1','COMMITTED',?4,'{}',?5,?5)",
                libsql_rusqlite::params![artifact_id, PROJECT, scope, hash, created_at],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO artifact_payloads(artifact_id,version,payload_json,payload_hash) VALUES (?1,1,?2,?3)",
                libsql_rusqlite::params![artifact_id, payload.to_string(), hash],
            )
            .unwrap();
    }
    connection
        .execute(
            "INSERT INTO canonical_heads(project_id,artifact_type,scope_level,scope_key,artifact_id,version,payload_hash) VALUES (?1,'FinalChapter','CHAPTER',?2,'art:second',1,?3)",
            libsql_rusqlite::params![PROJECT, scope, "b".repeat(64)],
        )
        .unwrap();
}

fn open_state(temp: &tempfile::TempDir) -> KernelState {
    let state = KernelState::new(AppPaths::new(temp.path()));
    state.manager.create(PROJECT, "作品甲", NOW).unwrap();
    state
}

#[test]
fn the_first_text_is_still_readable_after_a_revision() {
    let temp = tempdir().unwrap();
    let state = open_state(&temp);
    let connection = state.manager.open(PROJECT, "", NOW).unwrap();
    seed_two_versions(&connection);

    let first = chapter_version_detail(&connection, PROJECT, CHAPTER, "art:first:v1").unwrap();
    assert_eq!(first["label"], "v1");
    assert_eq!(first["body"], "旧正文第一段。");
    assert_eq!(first["current"], false, "旧版不是当前正文");
    assert!(first["previous"].is_null(), "第一版没有上一版可比");
}

#[test]
fn a_later_version_carries_the_text_it_replaced() {
    let temp = tempdir().unwrap();
    let state = open_state(&temp);
    let connection = state.manager.open(PROJECT, "", NOW).unwrap();
    seed_two_versions(&connection);

    let second = chapter_version_detail(&connection, PROJECT, CHAPTER, "art:second:v1").unwrap();
    assert_eq!(second["label"], "v2");
    assert_eq!(second["body"], "新正文第一段。");
    assert_eq!(second["current"], true);
    assert_eq!(second["reason"], "REVISION");
    assert_eq!(second["chapterNumber"], 1);
    assert_eq!(second["chapterTitle"], "第一份锚点笔记");
    assert_eq!(second["previous"]["label"], "v1");
    assert_eq!(second["previous"]["body"], "旧正文第一段。");
    assert_eq!(second["previous"]["reason"], "FIRST_VERSION");
}

#[test]
fn an_unknown_version_is_reported_as_not_found() {
    let temp = tempdir().unwrap();
    let state = open_state(&temp);
    let connection = state.manager.open(PROJECT, "", NOW).unwrap();
    seed_two_versions(&connection);

    assert!(chapter_version_detail(&connection, PROJECT, CHAPTER, "art:missing:v1").is_err());
}
