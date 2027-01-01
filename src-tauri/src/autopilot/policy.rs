use serde_json::{json, Value};

pub const FAILURE_AUTO_RETRY: &str = "AUTO_RETRY";
pub const FAILURE_AUTO_REGENERATE: &str = "AUTO_REGENERATE";
pub const FAILURE_AUTO_REPLAN: &str = "AUTO_REPLAN";
pub const FAILURE_BUDGET_OR_QUOTA: &str = "BUDGET_OR_QUOTA_EXHAUSTED";
pub const FAILURE_FACT_OR_PLOT: &str = "FACT_OR_PLOT_CHANGE";
pub const FAILURE_UNKNOWN_REMOTE: &str = "UNKNOWN_REMOTE_OUTCOME";
pub const FAILURE_THRESHOLD: &str = "CONSECUTIVE_FAILURE_THRESHOLD";
pub const FAILURE_AUTHOR_DECISION: &str = "AUTHOR_DECISION_REQUIRED";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailureClassification {
    pub class: &'static str,
    pub action: &'static str,
    pub should_stop: bool,
    pub reason: String,
}

impl FailureClassification {
    pub fn to_json(&self) -> Value {
        json!({
            "failureClass": self.class,
            "action": self.action,
            "shouldStop": self.should_stop,
            "reason": self.reason
        })
    }
}

fn stop(class: &'static str, action: &'static str, reason: &str) -> FailureClassification {
    FailureClassification {
        class,
        action,
        should_stop: true,
        reason: reason.to_string(),
    }
}

fn auto(class: &'static str, action: &'static str, reason: &str) -> FailureClassification {
    FailureClassification {
        class,
        action,
        should_stop: false,
        reason: reason.to_string(),
    }
}

/// Deterministic failure classifier (S1-2). D2: only failures the system can
/// judge are automatic. D3: quota/budget never adds model calls automatically.
pub fn classify_failure(raw: &str) -> FailureClassification {
    let text = raw.trim();
    let upper = text.to_uppercase();

    if matches!(upper.split(':').next(),
        Some("B08_RENDER_LENGTH_OUT_OF_RANGE" | "B08_RENDER_DUPLICATE_SPAN" | "B08_PRIOR_COPY_SPAN")
    ) {
        return auto(
            FAILURE_AUTO_REGENERATE,
            "REGENERATE_CHAPTER",
            "正文未通过字数或重复检查，自动驾驶将保留章纲并重新生成本章。",
        );
    }
    if upper.starts_with("B08_REVISION_OLD_TEXT_RETAINED")
        || upper.starts_with("B08_REVISION_KEY_FACT_MISSING")
    {
        return stop(
            FAILURE_AUTHOR_DECISION,
            "STOP_FOR_AUTHOR",
            "本章修订未通过验收，请按原意见继续修订这一章。",
        );
    }
    if upper.contains("UNKNOWN_REMOTE_OUTCOME") || upper.contains("REMOTE_OUTCOME_UNKNOWN") {
        return stop(
            FAILURE_UNKNOWN_REMOTE,
            "STOP_FOR_AUTHOR",
            "上次模型调用的远端结果无法确认，必须由作者决定重试、标记失败或取消。",
        );
    }
    if upper.contains("BUDGET")
        || upper.contains("QUOTA")
        || upper.contains("INSUFFICIENT")
        || upper.contains("COST_LIMIT")
        || upper.contains("WAITING_BUDGET")
        || upper.contains("MODEL_RUN_BUDGET")
    {
        return stop(
            FAILURE_BUDGET_OR_QUOTA,
            "STOP_FOR_AUTHOR",
            "预算或章节调用额度已耗尽；本批严格不自动追加额度，请作者手动处理。",
        );
    }
    if upper.contains("FACT_CONFLICT")
        || upper.contains("CANON_CONFLICT")
        || upper.contains("CHANGE_REQUEST")
        || upper.contains("RETCON")
        || upper.contains("REVISION_FACT")
        || upper.contains("ESTABLISHED_FACT")
        || upper.contains("HARD_FACT")
        || upper.contains("STORY_CHANGE")
        || upper.contains("PLOT_CHANGE")
    {
        return stop(
            FAILURE_FACT_OR_PLOT,
            "STOP_FOR_AUTHOR",
            "涉及事实、设定或剧情变更，必须由作者决定，自动驾驶不会自动确认。",
        );
    }
    if upper.contains("PLAN_STALE")
        || upper.contains("RECOMPILE_REQUIRED")
        || upper.contains("CHAPTER_PLAN_STALE")
        || upper.contains("CHAPTER_PLAN_CONFLICT")
        || upper.contains("PLAN_CONFLICT")
    {
        return auto(
            FAILURE_AUTO_REPLAN,
            "RECOMPILE_CHAPTER_PLAN",
            "章纲与当前正式事实冲突或已过期，自动驾驶将重新编译章纲后再续写。",
        );
    }
    if upper.contains("QUALITY")
        || upper.contains("NARRATIVE_REVIEW")
        || upper.contains("CONTINUITY")
        || upper.contains("HELD_DRAFT")
        || upper.contains("REVIEW_DRAFT")
        || upper.contains("TEXT_INTEGRITY")
        || upper.contains("BODY_INTEGRITY")
    {
        return auto(
            FAILURE_AUTO_REGENERATE,
            "REGENERATE_CHAPTER",
            "章节质量或连续性检查未通过并已扣章，自动驾驶将带着原稿重新生成。",
        );
    }
    if upper.contains("MODEL_TRANSPORT")
        || upper.contains("PROVIDER_TIMEOUT")
        || upper.contains("TIMEOUT")
        || upper.contains("TEMPORARY")
        || upper.contains("NETWORK")
        || upper.contains("PROVIDER_UNAVAILABLE")
        || upper.contains("RATE_LIMIT")
        || upper.contains("CONNECTION")
        || upper.contains("TRANSPORT")
    {
        return auto(
            FAILURE_AUTO_RETRY,
            "RETRY_CHAPTER",
            "模型调用发生可重试的临时故障，自动驾驶将重试当前步骤。",
        );
    }
    let reason = if text.is_empty() {
        "出现需要作者判断的问题，自动驾驶已停下。".to_string()
    } else {
        format!("出现需要作者判断的问题（{text}），自动驾驶已停下。")
    };
    stop(FAILURE_AUTHOR_DECISION, "STOP_FOR_AUTHOR", &reason)
}

pub fn threshold_exceeded(_attempts: u32, limit: u32) -> FailureClassification {
    FailureClassification {
        class: FAILURE_THRESHOLD,
        action: "STOP_FOR_AUTHOR",
        should_stop: true,
        reason: format!(
            "同一章节连续失败或重生成已达到 {} 次上限，自动驾驶已停下交作者处理。",
            limit.max(1)
        ),
    }
}

/// D2: routine audit reminders without author-level plan/continuity holds are
/// system-decidable. Everything else stays for the author.
pub fn is_routine_auto_decision(decision: &Value) -> bool {
    if decision["decisionType"].as_str() != Some("AUDIT_REMINDER") {
        return false;
    }
    if decision["rememberable"].as_bool() == Some(true) {
        return false;
    }
    let title = decision["title"].as_str().unwrap_or("");
    let summary = decision["summary"].as_str().unwrap_or("");
    !(title.contains("章纲")
        || title.contains("计划")
        || title.contains("连续性")
        || title.contains("本章目标")
        || summary.contains("章纲")
        || summary.contains("计划需要")
        || summary.contains("连续性")
        || summary.contains("本章目标"))
}

#[derive(Debug, Clone)]
pub struct AutoPilotOptions {
    pub project_id: Option<String>,
    pub creation: Option<Value>,
    pub max_steps: u32,
    pub max_chapter_attempts: u32,
    pub target_chapters: Option<i64>,
    pub ending_summary: Option<String>,
    pub auto_handoff: bool,
    pub requested_at: String,
}

impl AutoPilotOptions {
    pub fn from_payload(payload: &Value, default_now: &str) -> Result<Self, String> {
        let project_id = payload
            .get("projectId")
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .map(ToOwned::to_owned);
        let creation = payload
            .get("creation")
            .filter(|value| value.is_object())
            .cloned();
        if project_id.is_none() && creation.is_none() {
            return Err("IPC_INVALID:payload.projectId".into());
        }
        let max_steps = payload
            .get("maxSteps")
            .and_then(Value::as_u64)
            .map(|value| value.clamp(1, 500) as u32)
            .unwrap_or(120);
        let max_chapter_attempts = payload
            .get("maxChapterAttempts")
            .and_then(Value::as_u64)
            .map(|value| value.clamp(1, 10) as u32)
            .unwrap_or(3);
        let target_chapters = payload
            .get("targetChapters")
            .and_then(Value::as_i64)
            .filter(|value| *value > 0);
        let ending_summary = payload
            .get("endingSummary")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned);
        let auto_handoff = payload
            .get("autoHandoff")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let requested_at = payload
            .get("requestedAt")
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(default_now)
            .to_owned();
        Ok(Self {
            project_id,
            creation,
            max_steps,
            max_chapter_attempts,
            target_chapters,
            ending_summary,
            auto_handoff,
            requested_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_20261228_failure_classes_cover_every_s1_2_category() {
        for (raw, class, stop) in [
            ("BUDGET_EXHAUSTED", FAILURE_BUDGET_OR_QUOTA, true),
            ("CHAPTER_QUOTA_EXHAUSTED", FAILURE_BUDGET_OR_QUOTA, true),
            ("FACT_CONFLICT", FAILURE_FACT_OR_PLOT, true),
            ("UNKNOWN_REMOTE_OUTCOME", FAILURE_UNKNOWN_REMOTE, true),
            ("PROVIDER_TIMEOUT", FAILURE_AUTO_RETRY, false),
            ("B08_QUALITY_NOT_PASS:weak", FAILURE_AUTO_REGENERATE, false),
            ("NARRATIVE_REVIEW_REQUIRED", FAILURE_AUTO_REGENERATE, false),
            ("B08_TEXT_INTEGRITY", FAILURE_AUTO_REGENERATE, false),
            ("B08_RENDER_LENGTH_OUT_OF_RANGE:1788:1800-2200", FAILURE_AUTO_REGENERATE, false),
            ("B08_RENDER_DUPLICATE_SPAN:过长重复段", FAILURE_AUTO_REGENERATE, false),
            ("B08_BODY_INTEGRITY", FAILURE_AUTO_REGENERATE, false),
            ("PLAN_STALE", FAILURE_AUTO_REPLAN, false),
            ("SOMETHING_ELSE", FAILURE_AUTHOR_DECISION, true),
        ] {
            let result = classify_failure(raw);
            assert_eq!(result.class, class, "raw={raw}");
            assert_eq!(result.should_stop, stop, "raw={raw}");
            assert!(result.reason.chars().any(|ch| ch >= '\u{4e00}'));
        }
    }

    #[test]
    fn owner_20261228_budget_never_auto_adds_quota() {
        let result = classify_failure("WAITING_BUDGET");
        assert!(result.should_stop);
        assert_eq!(result.class, FAILURE_BUDGET_OR_QUOTA);
        assert!(result.reason.contains("不自动追加额度"));
        assert!(!result.action.contains("RESET"));
    }

    #[test]
    fn owner_20261228_only_routine_reminders_are_auto_decisions() {
        assert!(is_routine_auto_decision(&json!({
            "decisionType":"AUDIT_REMINDER","title":"有 1 条内容需要留意","rememberable":false
        })));
        assert!(!is_routine_auto_decision(&json!({
            "decisionType":"AUDIT_REMINDER","title":"提醒","rememberable":true
        })));
        assert!(!is_routine_auto_decision(&json!({
            "decisionType":"CHAPTER_REVISION_FACT_REVIEW","title":"事实变更"
        })));
        assert!(!is_routine_auto_decision(&json!({
            "decisionType":"AUDIT_REMINDER","title":"章纲需要确认"
        })));
    }
}
