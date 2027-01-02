//! 2000 万字规模的细节保真探针：8000 章（每章约 2500 字）共 48,000 条记忆，
//! 第 100 章定下的细节必须在第 8001 章的规划/写作召回里按需取回，而不是只取最近若干章。

use ai_novel_production_system_core::project_db::paths::AppPaths;
use ai_novel_production_system_core::project_db::ProjectManager;
use ai_novel_production_system_core::repositories::work_memory::earlier_memories;
use ai_novel_production_system_core::work_memory::{recall_within, RecallQuery};
use std::time::Instant;
use tempfile::tempdir;

const PROJECT_ID: &str = "proj-b14-memory-20m";
const NOW: &str = "2027-01-02T00:00:00Z";
const CHAPTERS: i64 = 8_000;
const EARLY_DETAIL: &str = "左腕内侧有一道月牙形旧烫伤";

#[test]
fn b14_memory_recall_keeps_an_early_detail_at_eight_thousand_chapters() {
    let temp = tempdir().unwrap();
    let manager = ProjectManager::new(AppPaths::new(temp.path()));
    let connection = manager.create(PROJECT_ID, "八千章记忆召回", NOW).unwrap();
    connection
        .execute(
            "INSERT INTO books(book_id,project_id,book_no,title,status,created_at,updated_at) VALUES ('book:8000',?1,1,'规模书','ACTIVE',?2,?2)",
            libsql_rusqlite::params![PROJECT_ID, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO volumes(volume_id,project_id,book_id,volume_no,title,status,chapter_start,chapter_end,target_words,created_at,updated_at) VALUES ('volume:8000',?1,'book:8000',1,'规模卷','PRODUCING',1,8000,20000000,?2,?2)",
            libsql_rusqlite::params![PROJECT_ID, NOW],
        )
        .unwrap();
    let details = ["OBJECT", "PREFERENCE", "RELATION", "OBJECT", "PREFERENCE", "RELATION"];
    connection.execute_batch("BEGIN IMMEDIATE").unwrap();
    {
        let mut chapter = connection
            .prepare(
                "INSERT INTO chapters(chapter_id,project_id,volume_id,chapter_no,title,status,word_count,final_artifact_id,final_version,created_at,updated_at) VALUES (?1,?2,'volume:8000',?3,?4,'COMMITTED',2500,?5,1,?6,?6)",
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
            let chapter_id = format!("chapter:8000:{chapter_no:04}");
            chapter
                .execute(libsql_rusqlite::params![
                    chapter_id,
                    PROJECT_ID,
                    chapter_no,
                    format!("第{chapter_no}章"),
                    format!("final:8000:{chapter_no:04}"),
                    NOW
                ])
                .unwrap();
            let group = (chapter_no + 1) / 2;
            for (ordinal, kind) in details.iter().enumerate() {
                let pool = "甲乙丙丁戊己庚辛壬癸子丑寅卯辰巳午未申酉戌亥乾坤震巽坎离艮兑金木水火土风雷山泽春夏秋冬东西南北上下左右内外前后大小多少高低长短明暗冷暖甜苦酸咸";
                let chars: Vec<char> = pool.chars().collect();
                let mut x = (group as u64)
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add((ordinal as u64 + 1).wrapping_mul(1442695040888963407));
                let detail: String = (0..10)
                    .map(|_| {
                        x = x
                            .wrapping_mul(6364136223846793005)
                            .wrapping_add(1442695040888963407);
                        chars[((x >> 33) as usize) % chars.len()]
                    })
                    .collect();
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
            if chapter_no == 100 || chapter_no == 101 {
                memory
                    .execute(libsql_rusqlite::params![
                        PROJECT_ID,
                        chapter_id,
                        details.len() as i64,
                        chapter_no,
                        "OBJECT",
                        EARLY_DETAIL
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
                "INSERT INTO chapters(chapter_id,project_id,volume_id,chapter_no,title,status,word_count,created_at,updated_at) VALUES ('chapter:8000:8001',?1,'volume:8000',8001,'第8001章','PLANNED',0,?2,?2)",
                libsql_rusqlite::params![PROJECT_ID, NOW],
            )
            .unwrap();
    }
    connection.execute_batch("COMMIT").unwrap();

    let on_stage = vec!["沈砚".to_string()];
    let query = RecallQuery {
        on_stage: &on_stage,
        people: &on_stage,
        text: "沈砚抬起手，左腕内侧那道月牙形旧烫伤露了出来",
    };
    let started = Instant::now();
    let memories = earlier_memories(&connection, PROJECT_ID, "chapter:8000:8001").unwrap();
    let selection = recall_within(&memories, &query, 40, 6000);
    let elapsed_ms = started.elapsed().as_millis();
    assert!(
        memories.len() >= CHAPTERS as usize * details.len(),
        "memories fetched: {}",
        memories.len()
    );
    assert!(selection.items.len() <= 40, "items={}", selection.items.len());
    assert!(selection.omitted > 0, "budget must trim the rest and report it");
    assert!(
        selection
            .items
            .iter()
            .any(|item| item["detail"] == EARLY_DETAIL && item["chapter"] == 101),
        "the detail fixed in chapter 100 must still be recalled at chapter 8001"
    );
    let budget_ms = if cfg!(debug_assertions) { 6000 } else { 2000 };
    assert!(
        elapsed_ms < budget_ms,
        "8000-chapter recall took {elapsed_ms}ms (budget {budget_ms}ms)"
    );
    println!(
        "B14_MEMORY_20M|profile={}|chapters={CHAPTERS}|memories={}|recalled={}|omitted={}|elapsedMs={elapsed_ms}|budgetMs={budget_ms}",
        if cfg!(debug_assertions) { "debug" } else { "release" },
        memories.len(),
        selection.items.len(),
        selection.omitted
    );
}
