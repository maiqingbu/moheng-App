//! PRODUCTION_RULES §2/§3: the chapter contract.
//!
//! One chapter is handed from planning to writing to audit with the same five
//! items: the task and its requirements, what already happened, what must
//! change, what is optional, and how the chapter closes. This module derives
//! those items from decisions the plan and the current stage step already
//! made, so the contract is a view of the same authority rather than a second
//! ledger (PRODUCTION_RULES §1). Writing and audit read the same values.

use serde_json::{json, Value};
use std::collections::BTreeSet;

/// The contract version; the writer and auditor are told which one they got.
pub const CONTRACT_VERSION: &str = "chapter-contract.r1";

/// How much of the shorter change a verdict must share to count as judging
/// the same item: the model may reword the change it was shown.
const VERDICT_OVERLAP_TENTHS: usize = 5;

fn text(value: &Value) -> &str {
    value.as_str().map(str::trim).unwrap_or("")
}

/// The five items of this chapter, derived from the plan's own decisions and
/// the current stage step (`stageStep` input, when a required step is active).
///
/// - task: the stage task id and its requirements, plus this chapter's goal;
/// - prior: the situation the chapter starts from;
/// - mustChange: what the chapter has to leave changed (`spine.change` and
///   the planned outcome);
/// - optional: the beats the plan chose but the writer may shape freely;
/// - mustPay: the hooks this chapter says it pays off;
/// - closure: the hook it ends on and the events that carry the change.
pub fn derive(plan: &Value, stage: Option<&Value>) -> Value {
    let craft = &plan["craft"];
    let task = match stage {
        Some(stage) => json!({
            "taskId":stage["taskId"],
            "objective":stage["objective"],
            "requirements":stage.pointer("/outcomeRules/conditions").cloned().unwrap_or_else(|| json!([])),
            "goal":plan["chapterGoal"]
        }),
        None => json!({
            "taskId":Value::Null,
            "objective":Value::Null,
            "requirements":[],
            "goal":plan["chapterGoal"]
        }),
    };

    let mut prior = Vec::new();
    let before = text(&craft["situationChange"]["before"]);
    if !before.is_empty() {
        prior.push(json!({"source":"situationChange.before","stated":before}));
    }

    let mut must_change = Vec::new();
    let spine_change = text(&craft["spine"]["change"]);
    if !spine_change.is_empty() {
        must_change.push(json!({"source":"spine.change","change":spine_change}));
    }
    let after = text(&craft["situationChange"]["after"]);
    if !after.is_empty() && after != spine_change {
        must_change.push(json!({"source":"situationChange.after","change":after}));
    }

    let mut optional = Vec::new();
    for (source, label) in [
        ("craft.bigTurn", "bigTurn"),
        ("craft.smallDiscovery", "smallDiscovery"),
        ("craft.protagonistWin", "protagonistWin"),
        ("craft.warmth", "warmth"),
        ("craft.emotionalBeat", "emotionalBeat"),
    ] {
        let content = text(&craft[label]);
        if !content.is_empty() {
            optional.push(json!({"source":source,"content":content}));
        }
    }
    if !text(&craft["device"]["howUsed"]).is_empty() {
        optional.push(json!({
            "source":"craft.device",
            "content":format!("{}：{}", text(&craft["device"]["name"]), text(&craft["device"]["howUsed"]))
        }));
    }
    for loss in craft["newLosses"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|loss| !loss.is_empty())
    {
        optional.push(json!({"source":"craft.newLosses","content":loss}));
    }

    let must_pay = craft["closedLoopIds"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|loop_id| json!({"loopId":loop_id}))
        .collect::<Vec<_>>();

    let scene_events = craft["scenes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|scene| scene["events"].as_array())
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|event| !event.is_empty())
        .map(|event| json!(event))
        .collect::<Vec<_>>();

    json!({
        "payloadSchema":CONTRACT_VERSION,
        "version":CONTRACT_VERSION,
        "task":task,
        "prior":prior,
        "mustChange":must_change,
        "optional":optional,
        "mustPay":must_pay,
        "closure":{"endHook":craft["endHook"],"sceneEvents":scene_events}
    })
}

/// Batch 50 (owner decision 2026-12-09): carry the previous chapter's exit
/// state into the contract. The writer must open by continuing that time,
/// place and unfinished action; a jump needs an explicit transition.
pub fn with_prior_exit(mut contract: Value, prior_exit: Option<&Value>) -> Value {
    if let Some(exit) = prior_exit {
        contract["priorExit"] = exit.clone();
    }
    contract
}

/// The plan-side problems of the contract itself: the chapter must name what
/// it changes, and the change must not be the goal said twice. Whether the
/// prose actually shows it is the audit's job (`review_verdicts`).
pub fn completeness_problems(plan: &Value) -> Vec<String> {
    if !plan["craft"].is_object() {
        return Vec::new();
    }
    let contract = derive(plan, None);
    let mut problems = Vec::new();
    if contract["mustChange"].as_array().is_none_or(Vec::is_empty) {
        problems.push(
            "本章必须发生的变化没有写：spine.change 或 situationChange.after 至少写清一项这一章结束时不可撤回的变化"
                .into(),
        );
    }
    let change = text(&plan["craft"]["spine"]["change"]);
    let goal = text(&plan["craft"]["spine"]["goal"]);
    if !change.is_empty() && change == goal {
        problems.push(
            "spine.change 与 spine.goal 相同：改变要写这一章永久改变了什么，不是重复目标".into(),
        );
    }
    problems
}

fn squeeze(value: &str) -> String {
    value.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Whether `quote` appears in `body`, ignoring whitespace differences only.
fn quote_on_page(body: &str, quote: &str) -> bool {
    !quote.is_empty() && (body.contains(quote) || squeeze(body).contains(&squeeze(quote)))
}

/// The audit's verdict on the chapter contract. Only `mustChange` is judged
/// (PRODUCTION_RULES §3: the narrow item this handoff fixes); each entry the
/// model returns is matched to the contract item it judges, and a quote must
/// be located in the body before it counts. Returns a report with `status`
/// (`PASS` / `REVIEW` / `UNVERIFIED`), the per-item detail and the findings
/// the reminder holds for the reader.
pub fn review_verdicts(contract: &Value, verdicts: &[Value], body: &str) -> Value {
    let items = contract["mustChange"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if items.is_empty() {
        return json!({
            "version":CONTRACT_VERSION,
            "status":"UNVERIFIED",
            "reason":"NO_MUST_CHANGE",
            "detail":[],
            "findings":[]
        });
    }
    let mut detail = Vec::new();
    let mut findings = Vec::new();
    let mut unjudged = 0_i64;
    let mut missed = 0_i64;
    // One verdict judges one item: a verdict already matched must not cover a
    // second change that resembles it.
    let mut used = BTreeSet::new();
    for item in &items {
        let change = text(&item["change"]);
        let pairs = crate::chapter_craft::telling_pairs(change);
        let mut stated = None;
        for (index, verdict) in verdicts.iter().enumerate() {
            if used.contains(&index) {
                continue;
            }
            let judged = text(&verdict["change"]);
            if judged == change
                || (judged.chars().count() >= 4
                    && crate::chapter_craft::pairs_overlap(
                        &pairs,
                        &crate::chapter_craft::telling_pairs(judged),
                        VERDICT_OVERLAP_TENTHS,
                    ))
            {
                used.insert(index);
                stated = Some(verdict);
                break;
            }
        }
        match stated {
            None => {
                unjudged += 1;
                detail.push(json!({"change":change,"shown":Value::Null,"quote":Value::Null}));
                findings.push(json!({
                    "code":"CONTRACT_CHANGE_UNJUDGED",
                    "change":change,
                    "problem":format!("审计没有核对本章必须发生的变化「{change}」")
                }));
            }
            Some(verdict) if verdict["shown"] != json!(true) => {
                missed += 1;
                detail.push(json!({"change":change,"shown":false,"quote":verdict["quote"]}));
                findings.push(json!({
                    "code":"CONTRACT_CHANGE_NOT_SHOWN",
                    "change":change,
                    "quote":verdict["quote"],
                    "problem":format!("审计判断本章必须发生的变化「{change}」没有在正文里发生")
                }));
            }
            Some(verdict) => {
                let quote = text(&verdict["quote"]);
                if !quote_on_page(body, quote) {
                    missed += 1;
                    detail.push(json!({"change":change,"shown":true,"quote":verdict["quote"]}));
                    findings.push(json!({
                        "code":"CONTRACT_QUOTE_UNVERIFIED",
                        "change":change,
                        "quote":verdict["quote"],
                        "problem":format!("审计为「{change}」给的引文在正文里找不到，结论待核实")
                    }));
                } else {
                    detail.push(json!({"change":change,"shown":true,"quote":quote}));
                }
            }
        }
    }
    let status = if missed > 0 {
        "REVIEW"
    } else if unjudged > 0 {
        "UNVERIFIED"
    } else {
        "PASS"
    };
    json!({
        "version":CONTRACT_VERSION,
        "status":status,
        "detail":detail,
        "findings":findings
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> Value {
        json!({
            "chapterGoal":"主角拿到账册，确认父亲欠债的真相",
            "craft":{
                "situationChange":{"before":"主角只知道父亲欠债","after":"主角知道债主是谁并拿到账册"},
                "spine":{"goal":"查清父亲之死","change":"账册落入主角手中，债主身份公开","cost":"失去最后一个中间人"},
                "scenes":[{"place":"当铺","events":["主角用母亲的镯子换回账册"]}],
                "endHook":"债主站在当铺门口叫出主角的姓",
                "closedLoopIds":["loop:1"],
                "warmth":"伙计偷偷多给了一杯热水",
                "openLoops":[]
            }
        })
    }

    #[test]
    fn batch46_the_contract_carries_the_five_items_from_the_plan() {
        let stage = json!({
            "taskId":"task:required:goal:g1:step:2",
            "objective":"主角拿到父亲留下的账册",
            "outcomeRules":{"conditions":[{"id":1,"requiredOutcome":"账册在主角手里"}]}
        });
        let contract = derive(&plan(), Some(&stage));
        assert_eq!(contract["version"], CONTRACT_VERSION);
        assert_eq!(contract["task"]["taskId"], "task:required:goal:g1:step:2");
        assert_eq!(
            contract["task"]["requirements"][0]["requiredOutcome"],
            "账册在主角手里"
        );
        assert_eq!(contract["prior"][0]["stated"], "主角只知道父亲欠债");
        assert_eq!(contract["mustChange"].as_array().unwrap().len(), 2);
        assert_eq!(contract["optional"][0]["source"], "craft.warmth");
        assert_eq!(contract["mustPay"][0]["loopId"], "loop:1");
        assert_eq!(
            contract["closure"]["sceneEvents"][0],
            "主角用母亲的镯子换回账册"
        );
    }

    #[test]
    fn batch50_the_contract_carries_the_previous_chapter_exit_state() {
        let exit = json!({
            "chapterNo":2,
            "ending":"他把纸塞进右耳。",
            "lastPassage":"风把纸吹得翻起来。他把纸塞进右耳。",
            "rule":"开场必须承接上一章结尾的时间、地点与未完成动作。"
        });
        let contract = with_prior_exit(derive(&plan(), None), Some(&exit));
        assert_eq!(contract["priorExit"]["chapterNo"], 2);
        assert_eq!(
            contract["priorExit"]["rule"],
            "开场必须承接上一章结尾的时间、地点与未完成动作。"
        );
        assert!(with_prior_exit(derive(&plan(), None), None)
            .get("priorExit")
            .is_none());
    }

    #[test]
    fn batch46_a_plan_without_a_change_is_reported() {
        let mut plan = plan();
        plan["craft"]["spine"]["change"] = json!("");
        plan["craft"]["situationChange"]["after"] = json!("");
        let problems = completeness_problems(&plan);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("必须发生的变化")),
            "{problems:?}"
        );
    }

    #[test]
    fn batch46_a_change_that_repeats_the_goal_is_reported() {
        let mut plan = plan();
        plan["craft"]["spine"]["goal"] = json!("账册落入主角手中");
        plan["craft"]["spine"]["change"] = json!("账册落入主角手中");
        let problems = completeness_problems(&plan);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("spine.goal")),
            "{problems:?}"
        );
    }

    #[test]
    fn batch46_a_shown_change_with_a_located_quote_passes() {
        let contract = derive(&plan(), None);
        let body = "主角把镯子推过柜台，换回了那本账册。";
        let verdicts = vec![
            json!({"change":"账册落入主角手中，债主身份公开","shown":true,"quote":"主角把镯子推过柜台，换回了那本账册。"}),
            json!({"change":"主角知道债主是谁并拿到账册","shown":true,"quote":"换回了那本账册"}),
        ];
        let review = review_verdicts(&contract, &verdicts, body);
        assert_eq!(review["status"], "PASS");
        assert!(review["findings"].as_array().unwrap().is_empty());
    }

    #[test]
    fn batch46_a_missing_change_goes_to_review() {
        let contract = derive(&plan(), None);
        let body = "主角把镯子推过柜台，换回了那本账册。";
        let verdicts = vec![
            json!({"change":"账册落入主角手中，债主身份公开","shown":true,"quote":"换回了那本账册"}),
            json!({"change":"主角知道债主是谁并拿到账册","shown":false}),
        ];
        let review = review_verdicts(&contract, &verdicts, body);
        assert_eq!(review["status"], "REVIEW");
        assert!(review["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|finding| finding["code"] == "CONTRACT_CHANGE_NOT_SHOWN"));
    }

    #[test]
    fn batch46_an_unjudged_change_is_unverified() {
        let contract = derive(&plan(), None);
        let review = review_verdicts(&contract, &[], "正文");
        assert_eq!(review["status"], "UNVERIFIED");
        assert_eq!(review["findings"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn batch46_a_quote_not_on_the_page_is_unverified() {
        let contract = derive(&plan(), None);
        let verdicts = vec![
            json!({"change":"账册落入主角手中，债主身份公开","shown":true,"quote":"账册被烧掉了"}),
            json!({"change":"主角知道债主是谁并拿到账册","shown":true,"quote":"账册"}),
        ];
        let review = review_verdicts(&contract, &verdicts, "主角把镯子推过柜台，换回了那本账册。");
        assert_eq!(review["status"], "REVIEW");
        assert!(review["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|finding| finding["code"] == "CONTRACT_QUOTE_UNVERIFIED"));
    }
}
