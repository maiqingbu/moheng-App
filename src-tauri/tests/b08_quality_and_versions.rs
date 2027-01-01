use ai_novel_production_system_core::chapter_length::ChapterLengthRange;
use ai_novel_production_system_core::chapter_quality::{
    chapter_passes, work_acceptance, ChapterPassInputs,
};
use ai_novel_production_system_core::repositories::ui_projection::{chapter_version_detail, chapter_versions};
use libsql_rusqlite::Connection;
use serde_json::json;

fn clean(chapter_no: u32) -> ChapterPassInputs {
    ChapterPassInputs {
        chapter_no,
        committed: true,
        hard_facts: 0,
        continuity_blockers: 0,
        characters: 2100,
        range: ChapterLengthRange { min: 2000, max: 2200 },
        artifacts_bound: true,
        facts_readable: true,
        memory_readable: true,
    }
}

#[test]
fn quality_four_conditions_aggregate_into_one_work_acceptance() {
    let clean_three = || (1..=3).map(clean).collect::<Vec<_>>();
    let passes = clean_three().iter().map(chapter_passes).collect::<Vec<_>>();
    let passed = work_acceptance(true, 3, &passes);
    assert_eq!(passed["overallStatus"], "PASS");
    assert_eq!(passed["passedChapters"], json!([1, 2, 3]));
    assert_eq!(passed["failures"], json!([]));

    // Condition 1: signing pass with the author's platform confirmation.
    let unsigned = work_acceptance(false, 3, &passes);
    assert_eq!(unsigned["overallStatus"], "FAIL");
    assert_eq!(unsigned["failures"], json!(["SIGNING_NOT_CONFIRMED"]));

    // Condition 2: no provable hard fact or confirmed continuity blocker.
    let mut hard_fact = clean_three();
    hard_fact[1].hard_facts = 1;
    let hard_fact_passes = hard_fact.iter().map(chapter_passes).collect::<Vec<_>>();
    let failed = work_acceptance(true, 3, &hard_fact_passes);
    assert_eq!(failed["overallStatus"], "FAIL");
    assert_eq!(failed["failedChapters"], json!([2]));
    assert_eq!(
        failed["chapters"][1]["failures"],
        json!(["HARD_FACT"])
    );
    let mut blocker = clean_three();
    blocker[2].continuity_blockers = 1;
    let blocker_passes = blocker.iter().map(chapter_passes).collect::<Vec<_>>();
    assert_eq!(
        work_acceptance(true, 3, &blocker_passes)["failures"],
        json!(["CHAPTERS_FAILED"])
    );
    assert_eq!(
        work_acceptance(true, 3, &blocker_passes)["chapters"][2]["failures"],
        json!(["CONTINUITY_BLOCKER"])
    );

    // Condition 3: chapter length stays inside the work's range.
    let mut short = clean_three();
    short[0].characters = 1700;
    let short_passes = short.iter().map(chapter_passes).collect::<Vec<_>>();
    assert_eq!(
        work_acceptance(true, 3, &short_passes)["chapters"][0]["failures"],
        json!(["LENGTH_OUT_OF_RANGE"])
    );

    // Condition 4: chapter, receipt, audit, plan, facts and memory agree.
    for (case, expected) in [
        ("artifacts", "ARTIFACTS_NOT_BOUND"),
        ("facts", "FACTS_UNREADABLE"),
        ("memory", "MEMORY_UNREADABLE"),
    ] {
        let mut broken = clean_three();
        match case {
            "artifacts" => broken[0].artifacts_bound = false,
            "facts" => broken[0].facts_readable = false,
            "memory" => broken[0].memory_readable = false,
            _ => {}
        }
        let broken_passes = broken.iter().map(chapter_passes).collect::<Vec<_>>();
        assert_eq!(
            work_acceptance(true, 3, &broken_passes)["chapters"][0]["failures"],
            json!([expected]),
            "{case}"
        );
    }
}

#[test]
fn chapter_version_list_contains_only_official_final_texts_with_revision_labels() {
    let connection = Connection::open_in_memory().unwrap();
    connection
        .execute_batch(
            "CREATE TABLE artifacts(project_id TEXT,artifact_id TEXT,version INTEGER,scope_level TEXT,scope_key TEXT,artifact_type TEXT,created_at TEXT);\
             CREATE TABLE artifact_payloads(artifact_id TEXT,version INTEGER,payload_json TEXT);\
             CREATE TABLE canonical_heads(project_id TEXT,scope_level TEXT,scope_key TEXT,artifact_type TEXT,artifact_id TEXT,version INTEGER);",
        )
        .unwrap();
    let scope = json!({"level":"CHAPTER","chapterId":"c1"}).to_string();
    connection
        .execute(
            "INSERT INTO artifacts VALUES('p','final-1',1,'CHAPTER',?1,'FinalChapter','2026-12-22T00:00:00Z')",
            libsql_rusqlite::params![scope],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO artifact_payloads VALUES('final-1',1,?1)",
            libsql_rusqlite::params![json!({"body":"第一版正文"}).to_string()],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO artifacts VALUES('p','final-2',1,'CHAPTER',?1,'FinalChapter','2026-12-22T01:00:00Z')",
            libsql_rusqlite::params![scope],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO artifact_payloads VALUES('final-2',1,?1)",
            libsql_rusqlite::params![json!({"body":"第二版正文","revision":{"fromVersionId":"final-1:v1"}}).to_string()],
        )
        .unwrap();
    // Plans are not texts of the chapter and must stay out of the version list.
    connection
        .execute(
            "INSERT INTO artifacts VALUES('p','plan-1',1,'CHAPTER',?1,'ChapterPlan','2026-12-22T00:30:00Z')",
            libsql_rusqlite::params![scope],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO canonical_heads VALUES('p','CHAPTER',?1,'FinalChapter','final-2',1)",
            libsql_rusqlite::params![scope],
        )
        .unwrap();
    let versions = chapter_versions(&connection, "p", "c1", None, 30).unwrap();
    let items = versions["items"].as_array().unwrap();
    assert_eq!(versions["total"], 2);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["label"], "v1");
    assert_eq!(items[0]["reason"], "FIRST_VERSION");
    assert_eq!(items[0]["current"], false);
    assert_eq!(items[1]["label"], "v2");
    assert_eq!(items[1]["reason"], "REVISION");
    assert_eq!(items[1]["current"], true);
}


#[test]
fn same_timestamp_versions_follow_their_revision_links_and_keep_the_previous_body() {
    let connection = Connection::open_in_memory().unwrap();
    connection.execute_batch(
        "CREATE TABLE artifacts(project_id TEXT,artifact_id TEXT,version INTEGER,scope_level TEXT,scope_key TEXT,artifact_type TEXT,created_at TEXT);
         CREATE TABLE artifact_payloads(artifact_id TEXT,version INTEGER,payload_json TEXT,payload_hash TEXT);
         CREATE TABLE canonical_heads(project_id TEXT,scope_level TEXT,scope_key TEXT,artifact_type TEXT,artifact_id TEXT,version INTEGER,payload_hash TEXT);
         CREATE TABLE chapters(project_id TEXT,chapter_id TEXT,chapter_no INTEGER,title TEXT,status TEXT,final_artifact_id TEXT,final_version INTEGER);
         CREATE TABLE production_events(project_id TEXT,event_type TEXT,payload_json TEXT);
         INSERT INTO chapters VALUES('p','c1',1,'同刻修订','COMMITTED','final-a',1);",
    ).unwrap();
    let scope = json!({"level":"CHAPTER","chapterId":"c1"}).to_string();
    for (id, body) in [
        ("final-a", json!({"body":"修订正文","revision":{"basedOn":{"artifactId":"final-z","version":1}}})),
        ("final-z", json!({"body":"原稿正文"})),
    ] {
        connection.execute(
            "INSERT INTO artifacts VALUES('p',?1,1,'CHAPTER',?2,'FinalChapter','2026-12-22T00:00:00Z')",
            [id, &scope],
        ).unwrap();
        connection.execute("INSERT INTO artifact_payloads VALUES(?1,1,?2,?3)", [id, &body.to_string(), &format!("hash-{id}")]).unwrap();
    }
    connection.execute(
        "INSERT INTO canonical_heads VALUES('p','CHAPTER',?1,'FinalChapter','final-a',1,'hash-final-a')", [&scope],
    ).unwrap();
    let version_one = chapter_versions(&connection, "p", "c1", None, 1).unwrap();
    assert_eq!(version_one["items"][0]["id"], "final-z:v1");
    let version_two = chapter_versions(&connection, "p", "c1", version_one["nextCursor"].as_str(), 1).unwrap();
    assert_eq!(version_two["items"][0]["id"], "final-a:v1");
    assert_eq!(version_two["items"][0]["label"], "v2");
    let detail = chapter_version_detail(&connection, "p", "c1", "final-a:v1").unwrap();
    assert_eq!(detail["label"], "v2");
    assert_eq!(detail["previous"]["body"], "原稿正文");
}
