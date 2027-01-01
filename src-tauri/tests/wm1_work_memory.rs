//! WM-1 phase 1 (owner decision 2026-11-01, WORK_MEMORY_DESIGN §4): what a
//! chapter is written with is recalled from the work's memory by what the
//! chapter plans, not only by how recent it is. Offline and deterministic.

use ai_novel_production_system_core::work_memory::{local_vector_similarity, recall, Memory, RecallQuery};
use std::time::Instant;

fn memory(chapter: i64, subject: &str, kind: &str, detail: &str) -> Memory {
    Memory {
        chapter,
        subject: subject.into(),
        kind: kind.into(),
        detail: detail.into(),
    }
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| name.to_string()).collect()
}

/// Six details a chapter about nothing in particular, for `chapters`
/// chapters, newest last.
fn filler(chapters: i64) -> Vec<Memory> {
    (1..=chapters)
        .flat_map(|chapter| {
            // WM-2b: each background detail is stated in two chapters, so the
            // formal-memory gate keeps it while the count stays the same.
            let group = (chapter + 1) / 2;
            (0..6).map(move |index| {
                memory(
                    chapter,
                    "路人",
                    "OBJECT",
                    &format!("第{group}组的第{index}件杂物"),
                )
            })
        })
        .collect()
}

fn details(recalled: &[serde_json::Value]) -> Vec<&str> {
    recalled
        .iter()
        .map(|item| item["detail"].as_str().unwrap())
        .collect()
}

#[test]
fn wm1_the_people_on_stage_come_first_and_newest_first() {
    let memories = vec![
        memory(1, "林薇", "HABIT", "喝黑咖啡不加糖"),
        memory(2, "林薇", "HABIT", "喝黑咖啡不加糖"),
        memory(2, "钟楼", "PLACE", "钟楼顶层的窗玻璃碎了一角"),
        memory(3, "钟楼", "PLACE", "钟楼顶层的窗玻璃碎了一角"),
        memory(3, "沈砚", "HABIT", "进门先看表"),
        memory(5, "沈砚", "HABIT", "进门先看表"),
        memory(4, "沈砚", "APPEARANCE", "左手缠着纱布"),
        memory(6, "沈砚", "APPEARANCE", "左手缠着纱布"),
    ];
    let on_stage = names(&["沈砚"]);
    let people = names(&["沈砚", "林薇"]);
    let query = RecallQuery {
        on_stage: &on_stage,
        people: &people,
        text: "沈砚在档案室翻账本",
    };
    let recalled = recall(&memories, &query, 40);
    assert_eq!(
        details(&recalled),
        vec!["左手缠着纱布", "进门先看表", "钟楼顶层的窗玻璃碎了一角"]
    );
    assert_eq!(recalled[0]["chapter"], 6);
    assert_eq!(recalled[0]["subject"], "沈砚");
    assert_eq!(recalled[0]["kind"], "APPEARANCE");
}

#[test]
fn wm1_a_later_detail_of_the_same_thing_comes_before_the_earlier_one() {
    // 时间敏感: the preference of chapter 3 changed by chapter 9. Both are
    // stated twice, so WM-2b keeps them; the newer one comes first.
    let memories = vec![
        memory(3, "沈砚", "PREFERENCE", "不吃辣"),
        memory(4, "沈砚", "PREFERENCE", "不吃辣"),
        memory(9, "沈砚", "PREFERENCE", "爱吃辣"),
        memory(10, "沈砚", "PREFERENCE", "爱吃辣"),
    ];
    let on_stage = names(&["沈砚"]);
    let query = RecallQuery {
        on_stage: &on_stage,
        people: &on_stage,
        text: "",
    };
    let recalled = recall(&memories, &query, 40);
    assert_eq!(recalled[0]["chapter"], 10);
    assert_eq!(recalled[1]["chapter"], 4, "the earlier one stays traceable");
}

#[test]
fn wm1_a_setup_long_ago_is_recalled_when_the_plan_brings_it_back() {
    // 久远设定: chapter 5's object, chapter 300's plan names it, and 1,800
    // newer details stand in between.
    let mut memories = vec![
        memory(5, "铜钥匙", "OBJECT", "钥匙柄上刻着一只缺耳的猫"),
        memory(6, "铜钥匙", "OBJECT", "钥匙柄上刻着一只缺耳的猫"),
    ];
    memories.extend(filler(299));
    let on_stage = names(&["沈砚"]);
    let query = RecallQuery {
        on_stage: &on_stage,
        people: &on_stage,
        text: "沈砚在旧抽屉里找到那把铜钥匙",
    };
    let recalled = recall(&memories, &query, 40);
    assert_eq!(recalled.len(), 40);
    assert_eq!(recalled[0]["detail"], "钥匙柄上刻着一只缺耳的猫");
}

#[test]
fn wm1_an_absent_person_s_traits_are_never_recalled_but_their_things_may_be() {
    // 张冠李戴 (the worst error): 林薇 is not in this chapter. Her habit
    // never comes in, even when the plan's words touch it; her cup does
    // when the plan uses it, still marked as hers.
    let memories = vec![
        memory(2, "林薇", "HABIT", "每天喝黑咖啡"),
        memory(4, "林薇", "HABIT", "每天喝黑咖啡"),
        memory(2, "林薇", "APPEARANCE", "短发别着铜发夹"),
        memory(4, "林薇", "APPEARANCE", "短发别着铜发夹"),
        memory(3, "林薇", "OBJECT", "搪瓷咖啡杯缺了一个耳朵"),
        memory(5, "林薇", "OBJECT", "搪瓷咖啡杯缺了一个耳朵"),
    ];
    let on_stage = names(&["沈砚"]);
    let people = names(&["沈砚", "林薇"]);
    let query = RecallQuery {
        on_stage: &on_stage,
        people: &people,
        text: "沈砚端起那只搪瓷咖啡杯，喝了一口黑咖啡",
    };
    let recalled = recall(&memories, &query, 40);
    assert_eq!(details(&recalled), vec!["搪瓷咖啡杯缺了一个耳朵"]);
    assert_eq!(recalled[0]["subject"], "林薇");
}

#[test]
fn wm1_a_person_the_plan_mentions_counts_as_in_the_chapter() {
    let memories = vec![
        memory(2, "林薇", "HABIT", "每天喝黑咖啡"),
        memory(4, "林薇", "HABIT", "每天喝黑咖啡"),
    ];
    let on_stage = names(&["沈砚"]);
    let people = names(&["沈砚", "林薇"]);
    let query = RecallQuery {
        on_stage: &on_stage,
        people: &people,
        text: "沈砚想起林薇说过的话",
    };
    assert_eq!(
        details(&recall(&memories, &query, 40)),
        vec!["每天喝黑咖啡"]
    );
}

#[test]
fn wm1_a_detail_stated_again_is_kept_once_at_its_newest() {
    let memories = vec![
        memory(1, "沈砚", "HABIT", "进门先看表"),
        memory(6, "沈砚", "HABIT", "进门先看表"),
    ];
    let on_stage = names(&["沈砚"]);
    let query = RecallQuery {
        on_stage: &on_stage,
        people: &on_stage,
        text: "",
    };
    let recalled = recall(&memories, &query, 40);
    assert_eq!(recalled.len(), 1);
    assert_eq!(recalled[0]["chapter"], 6);
}

#[test]
fn wm1_three_thousand_chapters_of_memory_are_recalled_quickly() {
    // 规模: about six details a chapter for 3,000 chapters.
    let mut memories = filler(3000);
    memories.push(memory(12, "铜钥匙", "OBJECT", "钥匙柄上刻着一只缺耳的猫"));
    memories.push(memory(13, "铜钥匙", "OBJECT", "钥匙柄上刻着一只缺耳的猫"));
    let on_stage = names(&["沈砚"]);
    let query = RecallQuery {
        on_stage: &on_stage,
        people: &on_stage,
        text: "沈砚在旧抽屉里找到那把铜钥匙",
    };
    let started = Instant::now();
    let recalled = recall(&memories, &query, 40);
    let took = started.elapsed();
    assert_eq!(recalled[0]["detail"], "钥匙柄上刻着一只缺耳的猫");
    assert!(took.as_millis() < 1000, "recall took {took:?}");
}

#[test]
fn later02_local_vector_recall_brings_related_domain_detail_without_exact_pairs() {
    let memories = vec![
        memory(1, "周敏", "PREFERENCE", "对花生过敏，不能吃饼干"),
        memory(2, "周敏", "PREFERENCE", "对花生过敏，不能吃饼干"),
        memory(3, "赵刚", "OBJECT", "渡轮的登记簿放在铁皮柜里"),
        memory(4, "赵刚", "OBJECT", "渡轮的登记簿放在铁皮柜里"),
    ];
    let empty = Vec::<String>::new();
    let query = RecallQuery {
        on_stage: &empty,
        people: &empty,
        text: "他拿起一块饼干",
    };
    let recalled = recall(&memories, &query, 1);
    assert_eq!(details(&recalled), vec!["对花生过敏，不能吃饼干"]);
    assert!(
        local_vector_similarity("对花生过敏，不能吃饼干", "他拿起一块饼干") >= 0.35,
        "同一语义域的饼干与花生过敏应达到向量阈值"
    );
    assert!(
        local_vector_similarity("对花生过敏，不能吃饼干", "渡轮在凌晨封存") < 0.35,
        "无关内容不应误触发向量召回"
    );
}

#[test]
fn later02_local_vector_does_not_elevate_unrelated_memory_over_exact_match() {
    let memories = vec![
        memory(1, "周敏", "PREFERENCE", "对花生过敏，不能吃饼干"),
        memory(2, "周敏", "PREFERENCE", "对花生过敏，不能吃饼干"),
        memory(3, "赵刚", "OBJECT", "渡轮的登记簿放在铁皮柜里"),
        memory(4, "赵刚", "OBJECT", "渡轮的登记簿放在铁皮柜里"),
    ];
    let empty = Vec::<String>::new();
    let query = RecallQuery {
        on_stage: &empty,
        people: &empty,
        text: "渡轮的登记簿放在铁皮柜里",
    };
    let recalled = recall(&memories, &query, 1);
    assert_eq!(details(&recalled), vec!["渡轮的登记簿放在铁皮柜里"]);
}


#[test]
fn recall_omits_an_oversized_first_memory_and_keeps_shorter_facts() {
    let oversized = "旧钥匙的细节".repeat(1100);
    let memories = vec![
        memory(1, "钥匙", "OBJECT", "钥匙柄上刻着一只缺耳的猫"),
        memory(2, "钥匙", "OBJECT", "钥匙柄上刻着一只缺耳的猫"),
        memory(3, "钥匙", "OBJECT", &oversized),
        memory(4, "钥匙", "OBJECT", &oversized),
    ];
    let query = RecallQuery { on_stage: &[], people: &[], text: "钥匙" };
    let selection = ai_novel_production_system_core::work_memory::recall_within(&memories, &query, 40, 6000);
    assert_eq!(selection.omitted, 1);
    assert_eq!(details(&selection.items), vec!["钥匙柄上刻着一只缺耳的猫"]);
}
