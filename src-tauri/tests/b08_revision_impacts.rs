use ai_novel_production_system_core::production::revision_impacts;
use libsql_rusqlite::Connection;
use serde_json::json;

#[test]
fn revision_impacts_distinguish_quoted_plans_from_unplanned_later_chapters() {
    let connection = Connection::open_in_memory().unwrap();
    connection
        .execute_batch(
            "CREATE TABLE chapters(project_id TEXT,chapter_id TEXT,chapter_no INTEGER,title TEXT,status TEXT);\
             CREATE TABLE canonical_heads(project_id TEXT,artifact_type TEXT,scope_key TEXT,scope_level TEXT,artifact_id TEXT,version INTEGER);\
             CREATE TABLE artifact_payloads(artifact_id TEXT,version INTEGER,payload_json TEXT);",
        )
        .unwrap();
    connection
        .execute_batch(
            "INSERT INTO chapters VALUES('p','c1',1,'第一章','COMMITTED');\
             INSERT INTO chapters VALUES('p','c3',3,'第三章','PLANNED');\
             INSERT INTO chapters VALUES('p','c4',4,'第四章','PLANNED');",
        )
        .unwrap();
    let old = "万南天把算盘拨到第三遍，库房账上四十斤新茶。他合上册子，走到后门。";
    let new = "万南天把算盘拨到第三遍，库房账上四十斤新茶。他合上册子，从后门离开。";
    let removed = "他合上册子，走到后门";
    let plan = json!({"craft":{"scenes":[{"events":[removed]}]}}).to_string();
    connection
        .execute(
            "INSERT INTO canonical_heads VALUES('p','ChapterPlan',?1,'CHAPTER','plan:c3',1)",
            libsql_rusqlite::params![r#"{"chapterId":"c3","level":"CHAPTER"}"#],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO artifact_payloads VALUES('plan:c3',1,?1)",
            libsql_rusqlite::params![plan],
        )
        .unwrap();
    // c4 has no canonical plan yet: it must be counted as later but not as planned.
    let (later, planned, impacts) = revision_impacts(&connection, "p", 1, old, new).unwrap();
    assert_eq!((later, planned), (2, 1));
    assert_eq!(impacts.len(), 1);
    assert_eq!(impacts[0]["chapterId"], "c3");
    assert_eq!(impacts[0]["chapterNumber"], 3);
    assert_eq!(impacts[0]["reason"], "PLAN_QUOTES_REVISED_TEXT");
    assert_eq!(impacts[0]["quotes"], json!([removed]));
    // When the revision keeps the quoted wording there is no impact item.
    let (later, planned, impacts) = revision_impacts(&connection, "p", 1, old, old).unwrap();
    assert_eq!((later, planned), (2, 1));
    assert!(impacts.is_empty());
}
