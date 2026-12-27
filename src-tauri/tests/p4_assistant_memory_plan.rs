//! P4: the project assistant can answer "what does this work remember" from the
//! work's own long-term memory, using a read-only capability and a deterministic
//! plan when no model is configured.

use ai_novel_production_system_core::harness::{
    diagnose_keyword_intent, plan_support_for_context, ProjectScope,
};

fn scope() -> ProjectScope {
    ProjectScope {
        project_id: "proj:p4".into(),
        project_revision: 3,
        question_digest: "a".repeat(64),
        requested_mode: "DIAGNOSE".into(),
        requested_scope: "PROJECT".into(),
    }
}

#[test]
fn p4_memory_question_plans_only_read_only_memory_lookup() {
    for question in [
        "作品里记得哪些外貌和习惯细节？",
        "主角之前写过的细节有哪些",
        "哪些描写已经用腻了",
    ] {
        assert_eq!(diagnose_keyword_intent(question), "MEMORY", "{question}");
        let plan = plan_support_for_context(&scope(), "MEMORY", false, "2026-12-23T00:00:00Z")
            .unwrap();
        let capabilities = plan
            .steps
            .iter()
            .map(|step| step.capability_id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(capabilities, vec!["query_work_memory"]);
    }
}

#[test]
fn p4_other_questions_do_not_get_the_memory_query() {
    // 规划问题优先走规划约束，不会误派记忆查询。
    assert_eq!(diagnose_keyword_intent("下一章还有哪些任务和规划约束"), "PLANNING_CONSTRAINTS");
    assert_eq!(diagnose_keyword_intent("角色现在知道这件事了吗"), "KNOWLEDGE");
    assert_eq!(diagnose_keyword_intent("还有哪些承诺没有回收"), "CONTINUITY");
    assert_eq!(diagnose_keyword_intent("这部作品现在什么情况"), "PROJECT_OVERVIEW");
    for intent in ["PLANNING_CONSTRAINTS", "KNOWLEDGE", "CONTINUITY", "PROJECT_OVERVIEW"] {
        let plan =
            plan_support_for_context(&scope(), intent, false, "2026-12-23T00:00:00Z").unwrap();
        assert!(
            !plan
                .steps
                .iter()
                .any(|step| step.capability_id == "query_work_memory"),
            "{intent} 不应包含记忆查询"
        );
    }
}
