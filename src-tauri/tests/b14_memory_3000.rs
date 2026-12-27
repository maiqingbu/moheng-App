use ai_novel_production_system_core::project_db::paths::AppPaths;
use ai_novel_production_system_core::project_db::ProjectManager;
use ai_novel_production_system_core::repositories::work_memory::earlier_memories;
use ai_novel_production_system_core::work_memory::{recall_within, RecallQuery};
use std::time::Instant;
use tempfile::tempdir;

const PROJECT_ID: &str = "proj-b14-memory-3000";
const NOW: &str = "2026-12-22T00:00:00Z";
const CHAPTERS: i64 = 3_000;

#[test]
fn b14_memory_recall_reads_three_thousand_committed_chapters_under_one_second() {
    let temp = tempdir().unwrap();
    let manager = ProjectManager::new(AppPaths::new(temp.path()));
    let connection = manager.create(PROJECT_ID, "三千章记忆召回", NOW).unwrap();
    connection
        .execute(
            "INSERT INTO books(book_id,project_id,book_no,title,status,created_at,updated_at) VALUES ('book:3000',?1,1,'规模书','ACTIVE',?2,?2)",
            libsql_rusqlite::params![PROJECT_ID, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO volumes(volume_id,project_id,book_id,volume_no,title,status,chapter_start,chapter_end,target_words,created_at,updated_at) VALUES ('volume:3000',?1,'book:3000',1,'规模卷','PRODUCING',1,3000,9000000,?2,?2)",
            libsql_rusqlite::params![PROJECT_ID, NOW],
        )
        .unwrap();
    let details = [
        ("HABIT", "进门先看表"),
        ("APPEARANCE", "左手缠着纱布"),
        ("PREFERENCE", "不吃辣"),
        ("HABIT", "把袖子卷到手肘"),
        ("OBJECT", "钥匙挂在腰侧"),
        ("HABIT", "说话前先清嗓子"),
    ];
    connection.execute_batch("BEGIN IMMEDIATE").unwrap();
    {
        let mut chapter = connection
            .prepare(
                "INSERT INTO chapters(chapter_id,project_id,volume_id,chapter_no,title,status,word_count,final_artifact_id,final_version,created_at,updated_at) VALUES (?1,?2,'volume:3000',?3,?4,'COMMITTED',2500,?5,1,?6,?6)",
            )
            .unwrap();
        let mut memory = connection
            .prepare(
                "INSERT INTO work_memory(project_id,chapter_id,ordinal,chapter_no,subject,kind,content) VALUES (?1,?2,?3,?4,'沈砚',?5,?6)",
            )
            .unwrap();
        let mut source = connection
            .prepare("INSERT INTO work_memory_sources(project_id,chapter_id,receipt_hash) VALUES (?1,?2,?3)")
            .unwrap();
        for chapter_no in 1..=CHAPTERS {
            let chapter_id = format!("chapter:3000:{chapter_no:04}");
            chapter
                .execute(libsql_rusqlite::params![
                    chapter_id,
                    PROJECT_ID,
                    chapter_no,
                    format!("第{chapter_no}章"),
                    format!("final:3000:{chapter_no:04}"),
                    NOW
                ])
                .unwrap();
            for (ordinal, (kind, detail)) in details.iter().enumerate() {
                memory
                    .execute(libsql_rusqlite::params![
                        PROJECT_ID,
                        chapter_id,
                        ordinal as i64,
                        chapter_no,
                        kind,
                        detail
                    ])
                    .unwrap();
            }
            if chapter_no == 12 || chapter_no == 13 {
                memory
                    .execute(libsql_rusqlite::params![
                        PROJECT_ID,
                        chapter_id,
                        details.len() as i64,
                        chapter_no,
                        "OBJECT",
                        "钥匙柄上刻着一只缺耳的猫"
                    ])
                    .unwrap();
            }
            source
                .execute(libsql_rusqlite::params![
                    PROJECT_ID,
                    chapter_id,
                    format!("receipt-hash-{chapter_no}")
                ])
                .unwrap();
        }
        connection
            .execute(
                "INSERT INTO work_memory_sync_state(project_id,committed_count,last_chapter_no,watermark,synced_at) VALUES (?1,?2,?3,?4,?4)",
                libsql_rusqlite::params![PROJECT_ID, CHAPTERS, CHAPTERS, NOW],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO chapters(chapter_id,project_id,volume_id,chapter_no,title,status,word_count,created_at,updated_at) VALUES ('chapter:3000:3001',?1,'volume:3000',3001,'第3001章','PLANNED',0,?2,?2)",
                libsql_rusqlite::params![PROJECT_ID, NOW],
            )
            .unwrap();
    }
    connection.execute_batch("COMMIT").unwrap();

    let on_stage = vec!["沈砚".to_string()];
    let query = RecallQuery {
        on_stage: &on_stage,
        people: &on_stage,
        text: "沈砚在旧抽屉里找到那把铜钥匙",
    };
    let started = Instant::now();
    let memories = earlier_memories(&connection, PROJECT_ID, "chapter:3000:3001").unwrap();
    let selection = recall_within(&memories, &query, 40, 6000);
    let elapsed_ms = started.elapsed().as_millis();
    assert!(
        memories.len() >= CHAPTERS as usize * details.len(),
        "memories fetched: {}",
        memories.len()
    );
    assert!(!selection.items.is_empty());
    assert!(selection.items.len() <= 40, "items={}", selection.items.len());
    assert!(
        selection
            .items
            .iter()
            .any(|item| item["detail"] == "钥匙柄上刻着一只缺耳的猫"),
        "the old key setup must still be recalled"
    );
    // The owner-facing bound is 1s for the release desktop build. Debug
    // builds run unoptimized, so they keep a looser guard and print the same
    // measurement for comparison.
    let budget_ms = if cfg!(debug_assertions) { 3000 } else { 1000 };
    assert!(
        elapsed_ms < budget_ms,
        "3000-chapter recall took {elapsed_ms}ms (budget {budget_ms}ms)"
    );
    println!(
        "B14_MEMORY_3000|profile={}|chapters={CHAPTERS}|memories={}|recalled={}|omitted={}|elapsedMs={elapsed_ms}|budgetMs={budget_ms}",
        if cfg!(debug_assertions) { "debug" } else { "release" },
        memories.len(),
        selection.items.len(),
        selection.omitted
    );
}
