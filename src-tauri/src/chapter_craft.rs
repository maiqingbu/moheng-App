//! Craft rules that sit between the length range and the v2 skills: what
//! the planner is given, what a usable plan must contain, and which signals
//! the later steps choose their skills by.

use crate::chapter_length::ChapterLengthRange;
use crate::skills_v2::StepSignals;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};

pub const CHAPTER_ROLES: [&str; 7] = ["普通", "过渡", "重要", "升级", "回报", "高潮前", "高潮"];

/// Batch 11: a chapter's name is the chapter's own, not the placeholder the
/// row is created with (`第N章 · 开篇` / `第N章 · 当前卷推进`). Long enough to
/// lose that shape, short enough to stay a name.
pub const CHAPTER_TITLE_MAX_CHARS: usize = 20;

/// Whether `title` is still the placeholder a chapter row is created with,
/// before its plan names the chapter.
pub fn is_placeholder_chapter_title(title: &str) -> bool {
    let title = title.trim();
    if matches!(title, "开篇" | "当前卷推进") {
        return true;
    }
    let Some(rest) = title.strip_prefix('第') else {
        return false;
    };
    let digits = rest
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>();
    if digits.is_empty() {
        return false;
    }
    let Some(rest) = rest[digits.len()..].strip_prefix('章') else {
        return false;
    };
    let rest = rest.trim_start_matches(['·', ' ', '　', '-', '—', '：', ':']);
    rest.is_empty() || matches!(rest, "开篇" | "当前卷推进")
}

/// Why a chapter title cannot name a chapter, if it cannot.
pub fn chapter_title_problem(title: &str) -> Option<&'static str> {
    let title = title.trim();
    if title.is_empty() {
        return Some("empty");
    }
    if title.contains(['\n', '\r']) {
        return Some("multiline");
    }
    if is_placeholder_chapter_title(title) {
        return Some("placeholder");
    }
    if title.chars().count() > CHAPTER_TITLE_MAX_CHARS {
        return Some("too_long");
    }
    None
}

/// A model-written title with any placeholder prefix trimmed away, so a
/// plan that answers `第3章 · 门禁记录` still names itself `门禁记录`.
pub fn clean_chapter_title(title: &str) -> String {
    let title = title.trim();
    let trimmed = title
        .strip_prefix('第')
        .and_then(|rest| {
            let digits = rest.chars().take_while(char::is_ascii_digit).count();
            (digits > 0).then(|| &rest[digits..])
        })
        .and_then(|rest| rest.strip_prefix('章'))
        .map(|rest| rest.trim_start_matches(['·', ' ', '　', '-', '—', '：', ':']))
        .filter(|rest| !rest.is_empty())
        .unwrap_or(title);
    trimmed.trim().to_owned()
}

/// Where in the user's range a chapter of this role should land.
pub fn role_range(role: &str, range: ChapterLengthRange) -> ChapterLengthRange {
    let span = range.max - range.min;
    let at = |quarters: i64| range.min + span * quarters / 4;
    let (min, max) = match role {
        "过渡" => (at(0), at(2)),
        "普通" => (at(1), at(3)),
        "重要" | "升级" | "回报" | "高潮前" => (at(2), at(4)),
        "高潮" => (at(3), at(4)),
        _ => (range.min, range.max),
    };
    ChapterLengthRange { min, max }
}

/// The self-check points the prompt asks the model to verify before
/// returning, matched by the deterministic post-render audit in
/// `audit_skills`. Skills stop being advisory prose here: the model must run
/// the checklist itself, then the runtime recomputes it from the prose and
/// feeds failing passages into the bounded rewrite loop.
pub fn enforcement_checkpoints(stage: &str) -> Vec<&'static str> {
    match stage {
        "render" | "rewrite" => vec![
            "voice_rhythm_varied",
            "voice_openers_varied",
            "voice_no_template",
            "voice_spoken_roughness",
            "voice_plain_and_concrete",
            "dramatic_show_not_tell",
            "dramatic_scene_not_exposition",
        ],
        _ => vec!["apply_every_injected_method"],
    }
}

/// The selected v2 skills for one step, as handed to the model.
pub fn guidance(stage: &str, signals: &StepSignals) -> Result<Value, String> {
    let skills =
        crate::skills_v2::select_for_step(stage, signals, crate::skills_v2::stage_budget(stage))?;
    let checkpoints = enforcement_checkpoints(stage);
    Ok(json!({
        "skillsVersion":crate::skills_v2::SKILLS_V2_VERSION,
        "stage":stage,
        "skills":skills,
        "enforcement":{
            "mode":"MANDATORY",
            "selfCheck":true,
            "runtimeAudit":matches!(stage, "render" | "rewrite"),
            "checkpoints":checkpoints,
            "onFailure":"失败项原文交给 REWRITE_PASSAGES 定向改写"
        }
    }))
}

/// Audit observable prose signals associated with the selected skills.
/// These proxies cannot establish that a story-specific method was executed.
pub fn audit_skills(guidance: &Value, body: &str) -> Value {
    audit_skill_signals(guidance, &crate::humanity::evaluate(body))
}

pub(crate) fn audit_skill_signals(guidance: &Value, report: &crate::humanity::HumanityReport) -> Value {
    let failed = report
        .findings
        .iter()
        .filter_map(|finding| finding["code"].as_str())
        .collect::<BTreeSet<_>>();
    const RHYTHM: (&str, &str, &[&str]) = (
        "voice_rhythm_varied",
        "句长与段长有起伏，既非整齐划一也非全章碎短句",
        &[
            "humanity_uniform_sentences",
            "humanity_uniform_paragraphs",
            "humanity_jagged_short_sentences",
        ],
    );
    const OPENERS: (&str, &str, &[&str]) = (
        "voice_openers_varied",
        "段首与句首不扎堆同一写法",
        &["humanity_flat_openers", "humanity_sentence_pattern_reuse"],
    );
    const TEMPLATE: (&str, &str, &[&str]) = (
        "voice_no_template",
        "无模板句、套话、书面转述和重复短语",
        &[
            "humanity_template_phrases",
            "humanity_written_paraphrase",
            "humanity_phrase_loop",
        ],
    );
    const ROUGHNESS: (&str, &str, &[&str]) = (
        "voice_spoken_roughness",
        "对话和叙述保留口语语气词与毛边",
        &["humanity_oral_roughness_missing", "humanity_flat_dialogue"],
    );
    const PLAIN: (&str, &str, &[&str]) = (
        "voice_plain_and_concrete",
        "不用比喻套话，不堆精确数字",
        &["humanity_simile_density", "humanity_precise_numbers"],
    );
    const SHOW: (&str, &str, &[&str]) = (
        "dramatic_show_not_tell",
        "用动作、对话和细节呈现，不直接下情绪结论",
        &["humanity_inner_labeling"],
    );
    const SCENE: (&str, &str, &[&str]) = (
        "dramatic_scene_not_exposition",
        "不靠冒号交底、不写成一句一段的分镜",
        &["humanity_colon_exposition", "humanity_storyboard_paragraphs"],
    );
    // Every selected skill is audited against concrete checkpoints: skills
    // with their own craft method map to the checkpoints that method states,
    // and plot/plot-adjacent skills inherit the stage's prose baseline rather
    // than being recorded as a vacuous pass. The baseline is what any prose
    // delivered under this guidance must satisfy.
    let checks_for = |skill_id: &str| -> Vec<(&'static str, &'static str, &'static [&'static str])> {
        match skill_id {
            "S32" => vec![RHYTHM, OPENERS, TEMPLATE, ROUGHNESS, PLAIN],
            "S27" => vec![SHOW, SCENE],
            "S28" => vec![ROUGHNESS, SHOW],
            "S29" => vec![SHOW, SCENE],
            "S31" => vec![SCENE, TEMPLATE],
            "S30" => vec![RHYTHM, PLAIN],
            "S33" => vec![SHOW, SCENE],
            "S40" | "S46" => vec![TEMPLATE, ROUGHNESS, PLAIN, SHOW],
            "S11" | "S12" | "S14" | "S10" | "S23" | "S24" | "S26" | "S34" | "S47" | "S06" => {
                vec![RHYTHM, OPENERS, TEMPLATE, ROUGHNESS, PLAIN, SHOW, SCENE]
            }
            _ => vec![RHYTHM, OPENERS, TEMPLATE, ROUGHNESS, PLAIN, SHOW, SCENE],
        }
    };
    let mut mechanical = 0usize;
    let mut failed_count = 0usize;
    let mut failed_codes: BTreeSet<String> = BTreeSet::new();
    let mut skill_results = Vec::new();
    for skill in guidance["skills"].as_array().into_iter().flatten() {
        let skill_id = skill["skillId"].as_str().unwrap_or_default();
        let checks = checks_for(skill_id)
            .into_iter()
            .map(|(id, label, codes)| {
                let trigger: Vec<&str> = codes
                    .iter()
                    .copied()
                    .filter(|code| failed.contains(code))
                    .collect();
                let passed = trigger.is_empty();
                mechanical += 1;
                if !passed {
                    failed_count += 1;
                    failed_codes.extend(trigger.iter().map(|code| (*code).to_owned()));
                }
                json!({
                    "id":id,
                    "label":label,
                    "passed":passed,
                    "violatedCodes":trigger,
                })
            })
            .collect::<Vec<_>>();
        let status = if checks.iter().all(|check| check["passed"] == true) {
            "prose_checks_passed"
        } else {
            "prose_checks_failed"
        };
        skill_results.push(json!({
            "skillId":skill_id,
            "title":skill["title"],
            "status":status,
            "methodVerified":false,
            "checks":checks,
        }));
    }
    let findings = report
        .findings
        .iter()
        .filter(|finding| {
            finding["code"]
                .as_str()
                .is_some_and(|code| failed_codes.contains(code))
        })
        .take(6)
        .cloned()
        .collect::<Vec<_>>();
    json!({
        "skillsVersion":crate::skills_v2::SKILLS_V2_VERSION,
        "humanityRuleVersion":crate::humanity::rule_version(),
        "stage":guidance["stage"],
        "enforcementMode":guidance["enforcement"]["mode"],
        "scope":"PROSE_PROXY_ONLY",
        "skills":skill_results,
        "mechanicalChecks":mechanical,
        "failedChecks":failed_count,
        "passed":failed_count == 0,
        "failedCodes":failed_codes.into_iter().collect::<Vec<_>>(),
        "findings":findings,
    })
}

/// P2: guidance for a step before any chapter is written: story directions,
/// story setup, book plan or volume plan. Story setup designs the cast and
/// the mechanism; a volume plan stands at a volume boundary.
pub fn setup_guidance(stage: &str) -> Result<Value, String> {
    let events: &[&str] = match stage {
        "story_setup" => &["new_major_character", "new_ability"],
        "volume_plan" => &["volume_boundary"],
        _ => &[],
    };
    let signals = StepSignals {
        events: events.iter().map(|event| event.to_string()).collect(),
        ..Default::default()
    };
    guidance(stage, &signals)
}

/// The ids of the skills in a `guidance` value, in order.
pub fn guidance_skill_ids(guidance: &Value) -> Vec<String> {
    guidance["skills"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|skill| skill.get("skillId").and_then(Value::as_str))
        .map(ToOwned::to_owned)
        .collect()
}

/// Extra planner input: chapter position, what the recent chapters already
/// did, the role options with their sub-ranges, and the selected skills.
pub fn planning_inputs(
    chapter_number: Option<u32>,
    recent_chapters: &[Value],
    range: ChapterLengthRange,
) -> Result<Value, String> {
    let signals = planning_signals(chapter_number, recent_chapters);
    let roles = CHAPTER_ROLES
        .iter()
        .map(|role| {
            let sub = role_range(role, range);
            json!({"role":role,"min":sub.min,"max":sub.max})
        })
        .collect::<Vec<_>>();
    Ok(json!({
        "chapterNumber":chapter_number,
        "recentChapters":recent_chapters,
        "chapterRoleOptions":roles,
        "sceneTypeOptions":crate::skills_v2::scene_type_vocabulary()?,
        "craftGuidance":guidance("chapter_plan", &signals)?
    }))
}

fn normalized_goal(goal: &str) -> String {
    goal.chars()
        .filter(|c| {
            !c.is_whitespace()
                && !c.is_ascii_punctuation()
                && !"，。、；：！？“”‘’《》（）…—".contains(*c)
        })
        .collect()
}

pub(crate) fn goal_repeats<'a>(goal: &str, mut prior: impl Iterator<Item = &'a str>) -> bool {
    let goal = normalized_goal(goal);
    !goal.is_empty() && prior.any(|previous| normalized_goal(previous) == goal)
}

/// Rejects a plan that cannot be written well: a missing role or a goal
/// that repeats a recent chapter's.
pub fn validate_plan_craft(plan: &Value, recent_chapters: &[Value]) -> Result<(), String> {
    if !plan
        .get("chapterRole")
        .and_then(Value::as_str)
        .is_some_and(|role| CHAPTER_ROLES.contains(&role))
    {
        return Err("B08_PLAN_ROLE_INVALID".into());
    }
    let prior = recent_chapters
        .iter()
        .filter_map(|chapter| chapter["chapterGoal"].as_str());
    if goal_repeats(plan["chapterGoal"].as_str().unwrap_or_default(), prior) {
        return Err("B08_PLAN_GOAL_REPEATED".into());
    }
    Ok(())
}

/// Signals for the steps after planning, read from the committed plan.
pub fn plan_signals(plan: &Value, chapter_number: Option<u32>) -> StepSignals {
    // Batch 38: the v3 plan writes its scene kinds on craft.scenes, while the
    // older plan wrote sceneExecution. Read both, or the dialogue and
    // exposition methods are never selected.
    let mut scene_types = plan
        .get("sceneExecution")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|scene| scene.get("sceneType").and_then(Value::as_str))
        .map(crate::skills_v2::canonical_scene_type)
        .collect::<Vec<_>>();
    for scene in plan["craft"]["scenes"].as_array().into_iter().flatten() {
        let Some(label) = scene["sceneType"].as_str() else {
            continue;
        };
        let label = crate::skills_v2::canonical_scene_type(label);
        if !scene_types.contains(&label) {
            scene_types.push(label);
        }
    }
    StepSignals {
        chapter_number,
        chapter_role: plan
            .get("chapterRole")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        scene_types,
        ..StepSignals::default()
    }
}

/// Signals for planning a chapter: its position, and the role and scene
/// types of the previous chapter (`recent_chapters` is newest first), since
/// this chapter's own are not chosen yet.
pub fn planning_signals(chapter_number: Option<u32>, recent_chapters: &[Value]) -> StepSignals {
    let previous = recent_chapters.first();
    StepSignals {
        chapter_number,
        chapter_role: previous
            .and_then(|chapter| chapter.get("chapterRole"))
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        scene_types: previous
            .and_then(|chapter| chapter.get("sceneTypes"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(crate::skills_v2::canonical_scene_type)
            .collect(),
        ..StepSignals::default()
    }
}

/// Plan rejections the planner can fix itself, with what to tell it.
const REPLANNABLE: [(&str, &str); 4] = [
    (
        "ROLLING_HORIZON_CAPACITY_INVALID",
        "horizonPreview 条数不符合 horizonPreviewCapacity：容量为 0～2 时返回不超过容量的条数，否则返回 3 到 min(8, 容量) 条，每条都是 {\"objective\":string,\"tentative\":true}。",
    ),
    ("B08_PLAN_LENGTH_OUT_OF_RANGE", "每个场景都必须给出整数 estimatedCharacters，且所有场景之和要落在 chapterLengthRange 内：按区间调整场景和节拍数量，让内容自然撑起篇幅。"),
    ("B08_PLAN_ROLE_INVALID", "chapterRole 缺失或不在 chapterRoleOptions 中：从中选择一个本章角色，并让场景篇幅总和落在该角色的区间内。"),
    ("B08_PLAN_GOAL_REPEATED", "本章目标与 recentChapters 中已写章节的目标重复：从最近一章的结尾继续，给本章一个带来新推进的目标。"),
];

/// The feedback for a plan rejection the planner can fix, or `None` when
/// planning again would not help.
pub fn plan_feedback(code: &str) -> Option<Value> {
    // VD-1: a rejected direction is told so in its own words.
    if let Some(problems) = code
        .strip_prefix(crate::book_direction::DIRECTION_ERROR)
        .and_then(|rest| rest.strip_prefix(':'))
    {
        return Some(json!({
            "rejectedFor":crate::book_direction::DIRECTION_ERROR,
            "instruction":"上一版方向没有通过检查：逐条修正 problems 里的问题，返回完整的新方向。",
            "problems":problems.split('；').collect::<Vec<_>>()
        }));
    }
    // CRAFT v3: the r2 plan checks list every problem for one corrected plan.
    if let Some(problems) = code
        .strip_prefix(crate::craft_plan::PLAN_CRAFT_ERROR)
        .and_then(|rest| rest.strip_prefix(':'))
    {
        return Some(json!({
            "rejectedFor":crate::craft_plan::PLAN_CRAFT_ERROR,
            "instruction":"上一版计划没有通过写作决定检查：逐条修正 problems 里的问题，返回完整的新计划。",
            "problems":problems.split('；').collect::<Vec<_>>()
        }));
    }
    // Batch 43: the same feedback for a broken spine, unpaid hook or repeated
    // conflict, but this error is not downgraded by the lenient last pass.
    if let Some(problems) = code
        .strip_prefix(crate::craft_plan::PLAN_STRUCTURE_ERROR)
        .and_then(|rest| rest.strip_prefix(':'))
    {
        return Some(json!({
            "rejectedFor":crate::craft_plan::PLAN_STRUCTURE_ERROR,
            "instruction":"上一版计划破坏了故事脊椎、欠下到期钩子或重复了同一冲突：逐条修正 problems 里的问题，返回完整的新计划；这一项不接受带病通过。",
            "problems":problems.split('；').collect::<Vec<_>>()
        }));
    }
    // Owner decision 2026-12-02: a plan's explicit layout numbers must agree
    // before the writer builds prose on them.
    if let Some(problems) = code
        .strip_prefix(PLAN_LAYOUT_ERROR)
        .and_then(|rest| rest.strip_prefix(':'))
    {
        return Some(json!({
            "rejectedFor":PLAN_LAYOUT_ERROR,
            "instruction":"上一版计划的排数、每排位数和位号自相矛盾：按 problems 修正布局数字，返回完整的新计划。",
            "problems":problems.split('；').collect::<Vec<_>>()
        }));
    }
    // Owner decision 2026-12-02: the previous chapter's explicit appointment
    // must be fulfilled or explicitly deferred.
    if let Some(problems) = code
        .strip_prefix(PLAN_PROMISE_ERROR)
        .and_then(|rest| rest.strip_prefix(':'))
    {
        return Some(json!({
            "rejectedFor":PLAN_PROMISE_ERROR,
            "instruction":"上一章结尾明确约定的事，本章计划没有兑现：要么把该行动写进计划，要么明确写延期、取消或改期。",
            "problems":problems.split('；').collect::<Vec<_>>()
        }));
    }
    // QC-1 (fourth acceptance run): any contract violation the checks above
    // missed is sent back too, so a new schema rule never fails a chapter
    // without a replan. Validator messages can quote the whole plan; the end
    // says what is wrong.
    if let Some(violation) = ["B08_PLANNING_CONTRACT:", "CHAPTER_PLAN_CONTRACT:"]
        .iter()
        .find_map(|prefix| code.strip_prefix(prefix))
    {
        let violation = violation
            .strip_prefix("CHAPTER_PLAN_CONTRACT:")
            .unwrap_or(violation);
        let count = violation.chars().count();
        let tail = violation
            .chars()
            .skip(count.saturating_sub(PLAN_VIOLATION_CHARACTERS))
            .collect::<String>();
        return Some(json!({
            "rejectedFor":"CHAPTER_PLAN_CONTRACT",
            "instruction":"上一版计划不符合计划格式：按 problems 修正，返回完整的新计划。",
            "problems":[if count > PLAN_VIOLATION_CHARACTERS { format!("…{tail}") } else { tail }]
        }));
    }
    REPLANNABLE
        .iter()
        .find(|(known, _)| *known == code)
        .map(|(_, instruction)| json!({"rejectedFor":code,"instruction":instruction}))
}

/// How much of a plan contract violation goes back to the planner.
const PLAN_VIOLATION_CHARACTERS: usize = 160;

/// A plan whose explicit layout numbers contradict each other.
const PLAN_LAYOUT_ERROR: &str = "B08_PLAN_LAYOUT_CONFLICT";
/// A plan that drops an explicit appointment from the previous chapter.
const PLAN_PROMISE_ERROR: &str = "B08_PLAN_PROMISE";

/// Adds the craft planning inputs to a planner request.
pub fn extend_planning_input(
    input: &mut Value,
    chapter_number: Option<u32>,
    recent_chapters: &[Value],
    range: ChapterLengthRange,
) -> Result<(), String> {
    if let (Some(input), Value::Object(extra)) = (
        input.as_object_mut(),
        planning_inputs(chapter_number, recent_chapters, range)?,
    ) {
        input.extend(extra);
    }
    Ok(())
}

/// CRAFT v3 plans (`chapter-plan.r2`) carry writing decisions instead of
/// scene/beat length estimates, so the r1 length and beat checks skip them.
pub fn is_craft_plan(plan: &Value) -> bool {
    plan.get("payloadSchema").and_then(Value::as_str) == Some("chapter-plan.r2")
}

/// The length and craft checks a plan must pass before it is written.
pub fn check_plan(
    plan: &Value,
    range: ChapterLengthRange,
    recent_chapters: &[Value],
) -> Result<(), String> {
    crate::chapter_length::validate_plan_length(plan, range)?;
    validate_plan_craft(plan, recent_chapters)?;
    let layout = crate::advisory_diagnostics::plan_layout_problems(plan);
    if !layout.is_empty() {
        return Err(format!("{PLAN_LAYOUT_ERROR}:{}", layout.join("；")));
    }
    Ok(())
}

/// LD-2: prose with a paragraph over 300 characters, a chapter barely
/// broken into paragraphs (real run round 22: one paragraph; round 26: four
/// of 400 to 600 characters, where a chapter's run 40 to 150).
pub fn is_unbroken(body: &str) -> bool {
    body.lines().any(is_long_paragraph)
}

/// The most characters a paragraph runs before it counts as unbroken.
const PARAGRAPH_CHARS: usize = 300;

fn is_long_paragraph(paragraph: &str) -> bool {
    paragraph.chars().count() > PARAGRAPH_CHARS
}

/// How many characters a paragraph broken by `break_long_paragraphs` runs
/// before it ends at the next sentence end.
const BROKEN_PARAGRAPH_CHARS: usize = 220;

/// Round 13 (review 2026-11-27): `body` with each paragraph over
/// `PARAGRAPH_CHARS` broken at sentence ends outside quotes, about every
/// `BROKEN_PARAGRAPH_CHARS` characters; the words stay as they are.
pub fn break_long_paragraphs(body: &str) -> String {
    if !is_unbroken(body) {
        return body.to_owned();
    }
    body.split('\n')
        .map(|line| {
            if !is_long_paragraph(line) {
                return line.to_string();
            }
            let mut segments = Vec::new();
            let mut current = String::new();
            let (mut depth, mut ended) = (0_i32, false);
            for c in line.chars() {
                current.push(c);
                match c {
                    '“' | '「' => depth += 1,
                    '”' | '」' => depth -= 1,
                    _ => {}
                }
                let ends = matches!(c, '。' | '！' | '？' | '…');
                let sentence_end = ends || (matches!(c, '”' | '」') && ended);
                ended = ends;
                if depth <= 0 && sentence_end {
                    segments.push(std::mem::take(&mut current));
                }
            }
            if !current.is_empty() {
                segments.push(current);
            }
            let mut broken: Vec<String> = Vec::new();
            let mut line_buffer = String::new();
            for segment in segments {
                let current_len = line_buffer.chars().count();
                let segment_len = segment.chars().count();
                if current_len > 0
                    && (current_len >= BROKEN_PARAGRAPH_CHARS
                        || current_len + segment_len > PARAGRAPH_CHARS)
                {
                    broken.push(std::mem::take(&mut line_buffer));
                }
                line_buffer.push_str(&segment);
            }
            if !line_buffer.is_empty() {
                broken.push(line_buffer);
            }
            broken.join("\n")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Real run round 32: Markdown the writer leaves in the prose, which the
/// signing check rejects (F1-2): a line of only `*`, `-` or `_` (a scene
/// break) goes, leaving the blank line; heading, bold and list marks go.
fn strip_markdown(body: &str) -> String {
    let lines = body
        .lines()
        .filter(|line| {
            let line = line.trim();
            line.is_empty()
                || !line
                    .chars()
                    .all(|c| matches!(c, '*' | '-' | '_' | '＊' | ' '))
        })
        .map(|line| {
            let indent = &line[..line.len() - line.trim_start().len()];
            let text = line.trim_start();
            let text = text.trim_start_matches('#');
            let text = if text.len() < line.trim_start().len() {
                text.trim_start()
            } else {
                text
            };
            let text = text
                .strip_prefix("- ")
                .or_else(|| text.strip_prefix("* "))
                .unwrap_or(text);
            format!("{indent}{}", text.replace("**", ""))
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut stripped = lines;
    while stripped.contains("\n\n\n") {
        stripped = stripped.replace("\n\n\n", "\n\n");
    }
    stripped
}

/// Chinese typography for committed prose (owner rule: signing checks forbid
/// mixed full/half-width punctuation and repeated punctuation): half-width
/// punctuation becomes full-width, and a period touching ASCII letters or
/// digits becomes `．` so labels, decimals and dates survive.
pub fn normalize_typography(body: &str) -> String {
    let body = strip_markdown(body);
    let chars = body.chars().collect::<Vec<_>>();
    let ascii_alnum = |index: Option<usize>| {
        index
            .and_then(|index| chars.get(index))
            .is_some_and(char::is_ascii_alphanumeric)
    };
    let mut converted = String::with_capacity(body.len());
    let mut index = 0;
    while index < chars.len() {
        let character = chars[index];
        let digit = |index: Option<usize>| {
            index
                .and_then(|index| chars.get(index))
                .is_some_and(char::is_ascii_digit)
        };
        // A decimal point or clock colon between digits is not punctuation.
        if matches!(character, '.' | ':') && digit(index.checked_sub(1)) && digit(Some(index + 1)) {
            converted.push(character);
            index += 1;
            continue;
        }
        if character == '.' {
            let run = chars[index..].iter().take_while(|c| **c == '.').count();
            if run >= 2 {
                converted.push_str("……");
            } else if ascii_alnum(index.checked_sub(1)) || ascii_alnum(Some(index + 1)) {
                converted.push('．');
            } else {
                converted.push('。');
            }
            index += run;
            continue;
        }
        converted.push(match character {
            ',' => '，',
            '!' => '！',
            '?' => '？',
            ':' => '：',
            ';' => '；',
            other => other,
        });
        index += 1;
    }
    let mut normalized = String::with_capacity(converted.len());
    let mut newlines = 0;
    let mut previous = None;
    for character in converted.chars() {
        if character == '\n' {
            newlines += 1;
            if newlines > 2 {
                continue;
            }
        } else {
            newlines = 0;
        }
        // RV-08: keep authorial punctuation rough edges such as `！！`/`？？`;
        // only collapse accidental doubled commas/periods/colons/semicolons.
        if previous == Some(character) && "。，；：".contains(character) {
            continue;
        }
        normalized.push(character);
        previous = Some(character);
    }
    normalized
}

/// The body split into sentences, each with its closing mark.
fn sentences(body: &str) -> Vec<String> {
    sentence_spans(body)
        .into_iter()
        .map(|(start, end)| body[start..end].to_string())
        .collect()
}

/// The byte spans of `sentences`, trimmed, in order.
pub(crate) fn sentence_spans(body: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut push = |start: usize, end: usize| {
        let text = &body[start..end];
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            let from = start + (text.len() - text.trim_start().len());
            spans.push((from, from + trimmed.len()));
        }
    };
    let mut start = 0;
    let mut characters = body.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        if character == '\n' {
            push(start, index);
            start = index + 1;
        } else if matches!(character, '。' | '！' | '？' | '…') {
            // A closing quote or a doubled mark after the mark belongs to
            // this sentence (2026-10-25: split off alone, it matched every
            // repeated line).
            let mut end = index + character.len_utf8();
            while let Some((next, mark)) = characters
                .next_if(|&(_, mark)| matches!(mark, '”' | '’' | '」' | '』' | '…' | '！' | '？'))
            {
                end = next + mark.len_utf8();
            }
            push(start, end);
            start = end;
        }
    }
    push(start, body.len());
    spans
}

/// Words the writer leans on across chapters (2026-10-19 reading).
const BODY_TICS: [&str; 8] = [
    "喉结",
    "指尖",
    "指腹",
    "指节",
    "铁锈",
    "瞳孔",
    "攥紧",
    "深吸一口气",
];
const SIMILE_MARKERS: [&str; 6] = ["像", "仿佛", "如同", "宛如", "似的", "好似"];
const NOT_SIMILES: [&str; 16] = [
    "图像",
    "影像",
    "录像",
    "摄像",
    "成像",
    "画像",
    "肖像",
    "偶像",
    "镜像",
    "头像",
    "像素",
    "好像",
    "不像",
    "想像",
    "像往常",
    "类似",
];
const MEASURE_UNITS: [&str; 10] = [
    "毫米", "厘米", "公分", "赫兹", "分钟", "公里", "秒", "步", "米", "度",
];

pub(crate) fn is_numeral(character: char) -> bool {
    character.is_ascii_digit() || "零〇一二两三四五六七八九十百千万".contains(character)
}

/// Pseudo-precise measures in a sentence: a number right before a unit.
fn measure_count(sentence: &str) -> usize {
    let chars = sentence.chars().collect::<Vec<_>>();
    (1..chars.len())
        .filter(|&index| is_numeral(chars[index - 1]) && !is_numeral(chars[index]))
        .filter(|&index| {
            let rest = chars[index..].iter().collect::<String>();
            MEASURE_UNITS.iter().any(|unit| rest.starts_with(unit))
        })
        .count()
}

fn simile_count(sentence: &str) -> usize {
    let mut cleaned = sentence.to_string();
    for word in NOT_SIMILES {
        cleaned = cleaned.replace(word, "");
    }
    SIMILE_MARKERS
        .iter()
        .map(|marker| cleaned.matches(marker).count())
        .sum()
}

/// Body tics the recent chapters used twice or more, for the writer to
/// leave out of the next chapter.
pub fn overused_tics(history: &[String]) -> Vec<String> {
    BODY_TICS
        .iter()
        .filter(|tic| {
            history
                .iter()
                .map(|text| text.matches(*tic).count())
                .sum::<usize>()
                >= 2
        })
        .map(|tic| tic.to_string())
        .collect()
}

/// How many of the model prose habits the rule findings look for appear in
/// `text`: similes, body tics, pseudo-precise measures and panel brackets.
pub fn habit_count(text: &str) -> usize {
    simile_count(text)
        + BODY_TICS
            .iter()
            .map(|tic| text.matches(tic).count())
            .sum::<usize>()
        + measure_count(text)
        + text.matches('【').count()
        + STOCK_TROPES
            .iter()
            .map(|trope| text.matches(trope).count())
            .sum::<usize>()
}

/// Sentences that occur once in the body, so an edit can quote them.
fn unique_sentences(body: &str) -> Vec<String> {
    sentences(body)
        .into_iter()
        .filter(|sentence| body.matches(sentence.as_str()).count() == 1)
        .collect()
}

/// One rule finding, in the shape the review findings use.
fn rule_finding(
    code: &str,
    severity: &str,
    quote: &str,
    problem: String,
    suggestion: &str,
) -> Value {
    json!({"code":code,"severity":severity,"quote":quote,"problem":problem,"suggestion":suggestion,"source":"rule"})
}

const CLAUSE_SEPARATORS: [char; 7] = ['，', '。', '；', '！', '？', '、', '：'];

/// The clauses of `texts` with at least `min_chars` characters.
fn long_clauses(texts: &[String], min_chars: usize) -> impl Iterator<Item = &str> {
    texts
        .iter()
        .flat_map(|text| text.split(CLAUSE_SEPARATORS))
        .map(str::trim)
        .filter(move |clause| clause.chars().count() >= min_chars)
}

/// Owner decision (2026-10-19): habits of model prose the review model keeps
/// missing, found by rule and sent to the rewrite with the review findings:
/// plan wording copied into the prose, pseudo-precise measures, simile
/// overload, body tics used more than once, and system-panel brackets.
/// Each finding quotes one sentence that occurs once.
pub fn rule_findings(plan: &Value, body: &str) -> Vec<Value> {
    let sentences = unique_sentences(body);
    let mut findings = Vec::new();
    let mut flagged = std::collections::BTreeSet::new();
    let mut flag =
        |sentence: &str, code: &str, severity: &str, problem: String, suggestion: &str| {
            if flagged.insert(sentence.to_string()) {
                findings.push(rule_finding(code, severity, sentence, problem, suggestion));
            }
        };
    // Plan wording: any clause of 8 or more characters taken over verbatim.
    let mut plan_texts = vec![plan
        .get("chapterGoal")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()];
    for scene in plan
        .get("sceneExecution")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        for key in ["goal", "conflict", "turn", "result"] {
            plan_texts.extend(
                scene
                    .get(key)
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned),
            );
        }
        plan_texts.extend(
            scene
                .get("beats")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned),
        );
    }
    // CRAFT v3 plans carry their decisions under `craft`. RV-03: a turn's
    // landmark `action` and `newConsequence` are required delivery material
    // for the scene, not summary wording to avoid; they must not become a
    // `summary_where_scene_needed` finding when the writer delivers them.
    collect_plan_craft_strings(&plan["craft"], &mut plan_texts);
    for clause in long_clauses(&plan_texts, 8) {
        if let Some(sentence) = sentences.iter().find(|sentence| sentence.contains(clause)) {
            flag(
                sentence,
                "summary_where_scene_needed",
                "HIGH",
                format!("照搬了章节计划的表述「{clause}」"),
                "用动作、细节和对话把这个变化演出来",
            );
        }
    }
    // Measures beyond the first two.
    let mut measures = 0;
    for sentence in &sentences {
        let count = measure_count(sentence);
        measures += count;
        if count > 0 && measures > 2 {
            flag(
                sentence,
                "prose_wordy",
                "MEDIUM",
                "精确到单位的数字过多，像在读仪器读数".into(),
                "去掉不必要的数字，只留对情节有用的",
            );
        }
    }
    // Similes: one per thousand characters, at least two per chapter (owner
    // decision 2026-12-10: earlier chapters were leaning on them).
    let allowed = (body.chars().count() / 1000).max(2);
    let mut similes = 0;
    for sentence in &sentences {
        let count = simile_count(sentence);
        similes += count;
        if count > 0 && similes > allowed {
            flag(
                sentence,
                "prose_wordy",
                "MEDIUM",
                "比喻过密".into(),
                "删去这个比喻，或换成直接的动作或细节",
            );
        }
    }
    // The narrator explaining why instead of showing cause through action or
    // dialogue (owner decision 2026-12-10).
    for sentence in &sentences {
        if sentence.contains('“') || sentence.contains('”') {
            continue;
        }
        if let Some(marker) = [
            "之所以",
            "是因为",
            "这意味着",
            "这说明",
            "也就是说",
            "换句话说",
            "原因很简单",
        ]
        .into_iter()
        .find(|marker| sentence.contains(marker))
        {
            flag(
                sentence,
                "telling_not_showing",
                "MEDIUM",
                "叙述者替读者解释因果".into(),
                &format!("删掉「{marker}」这类解释，把原因写成可见的动作、物件或对白"),
            );
        }
    }
    // Body tics: every use after the first in this chapter (2026-10-20).
    for tic in BODY_TICS {
        if body.matches(tic).count() >= 2 {
            for sentence in sentences
                .iter()
                .filter(|sentence| sentence.contains(tic))
                .skip(1)
            {
                flag(
                    sentence,
                    "word_repetition",
                    "MEDIUM",
                    format!("「{tic}」在本章和最近几章反复出现"),
                    "换成这个人物此刻独有的反应",
                );
            }
        }
    }
    // System-panel brackets beyond three.
    for sentence in sentences
        .iter()
        .filter(|sentence| sentence.contains('【'))
        .skip(3)
    {
        flag(
            sentence,
            "info_dump",
            "MEDIUM",
            "系统提示框式文字过多".into(),
            "把信息融进人物的观察或对话",
        );
    }
    findings.truncate(8);
    findings
}

/// Every string in a JSON value, depth first.
pub(crate) fn collect_strings(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(text) => out.push(text.clone()),
        Value::Array(items) => items.iter().for_each(|item| collect_strings(item, out)),
        Value::Object(map) => map.values().for_each(|item| collect_strings(item, out)),
        _ => {}
    }
}

/// Plan `craft` strings that the summary-wording rule should avoid. The
/// landmark delivery fields (`action`/`newConsequence`) are intentionally
/// left out: the writer is required to deliver them in the scene, so reusing
/// their wording is delivery, not a plan-speaking summary (RV-03).
fn collect_plan_craft_strings(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(text) => out.push(text.clone()),
        Value::Array(items) => items
            .iter()
            .for_each(|item| collect_plan_craft_strings(item, out)),
        Value::Object(map) => {
            for (key, item) in map {
                if key == "landmarks" {
                    if let Some(landmarks) = item.as_array() {
                        for landmark in landmarks {
                            if let Some(fields) = landmark.as_object() {
                                for (field, child) in fields {
                                    if field != "action" && field != "newConsequence" {
                                        collect_plan_craft_strings(child, out);
                                    }
                                }
                            }
                        }
                    }
                    continue;
                }
                collect_plan_craft_strings(item, out);
            }
        }
        _ => {}
    }
}

/// Stock devices and stock phrasings readers recognise at once
/// (CRAFT_V3_DESIGN §4.4 trope blacklist).
const STOCK_TROPES: &[&str] = &[
    "灰衣人",
    "灰色外套的男人跟",
    "如果你看到这张纸条",
    "如果你看到这个",
    "警笛声由远及近",
    "匿名短信",
    "不要相信任何人",
    "别相信任何人",
    "倒吸一口凉气",
    "嘴角勾起一抹",
    "空气仿佛凝固",
    "眼中闪过一丝",
    "心中一凛",
];
/// Narrator asides that tell what the point-of-view character cannot know.
const AUTHOR_ASIDES: &[&str] = &[
    "他不知道的是",
    "她不知道的是",
    "殊不知",
    "他并不知道",
    "她并不知道",
];
/// A phrase of this many characters used a third time in one chapter is a loop.
const LOOP_CHARACTERS: usize = 8;
/// Clauses of this many characters copied from the story bible.
const BIBLE_CLAUSE_CHARACTERS: usize = 10;

/// The post-write rule checks of a CRAFT v3 chapter: the r1 rules (with the
/// plan's craft wording), stock tropes, author asides under a strict point of
/// view, in-chapter loops and wording copied from the story bible.
pub fn craft_rule_findings(
    plan: &Value,
    body: &str,
    bible: &Value,
    style_card: Option<&Value>,
) -> Vec<Value> {
    let mut findings = rule_findings(plan, body);
    findings.extend(ordinal_residue_findings(body));
    // Batch 38: a count next to a quote has to match what the quote holds.
    findings.extend(quoted_count_findings(body));
    let unique = unique_sentences(body);
    let mut flag = |sentence: &str, code: &str, problem: String, suggestion: &str| {
        if !findings.iter().any(|finding| finding["quote"] == sentence) {
            findings.push(rule_finding(code, "MEDIUM", sentence, problem, suggestion));
        }
    };
    for trope in STOCK_TROPES {
        if let Some(sentence) = unique.iter().find(|sentence| sentence.contains(trope)) {
            flag(
                sentence,
                "repeated_pattern",
                format!("「{trope}」是读者一眼认得出的套路"),
                "换成这个故事独有的事件或反应",
            );
        }
    }
    let strict = style_card.is_some_and(|card| card["narration"]["povPolicy"] == "STRICT");
    if strict {
        for aside in AUTHOR_ASIDES {
            for sentence in unique.iter().filter(|sentence| sentence.contains(aside)) {
                flag(
                    sentence,
                    "pov_info_leak",
                    format!("「{aside}」写了主角不知道的事"),
                    "删掉，或改成主角此刻能看到、听到的线索",
                );
            }
        }
    }
    for (phrase, second_use) in looped_phrases(body) {
        if let Some(sentence) = unique.iter().find(|sentence| {
            sentence.contains(&phrase)
                && body
                    .find(sentence.as_str())
                    .is_some_and(|start| start > second_use)
        }) {
            flag(
                sentence,
                "redundancy",
                format!("「{phrase}」在本章第三次出现"),
                "删去或换一种说法，不要反复确认同一件事",
            );
        }
    }
    let mut bible_texts = Vec::new();
    collect_strings(bible, &mut bible_texts);
    for clause in long_clauses(&bible_texts, BIBLE_CLAUSE_CHARACTERS) {
        if let Some(sentence) = unique.iter().find(|sentence| sentence.contains(clause)) {
            flag(
                sentence,
                "summary_where_scene_needed",
                format!("照搬了故事底稿的表述「{clause}」"),
                "用这一刻的具体动作和对话来写",
            );
        }
    }
    for finding in pronoun_findings(body, bible) {
        if !findings
            .iter()
            .any(|known| known["quote"] == finding["quote"])
        {
            findings.push(finding);
        }
    }
    findings.truncate(8);
    findings
}

/// Batch 6: how many gender-contradicting pronouns a chapter is told about.
/// Batch 38 raises it to three so a speaker-tag binding can join the
/// sentence-level findings.
const MAX_PRONOUN_FINDINGS: usize = 3;

/// Batch 6: a chapter sentence that names exactly one character of known
/// gender but calls them by the other pronoun — the setting fixed 「吴医生，
/// 女」 and the chapter writes 「他抬起头」 — or a sentence that opens with
/// the other pronoun right after a sentence naming that character. A
/// sentence naming two characters is skipped because the pronoun may point
/// at either; a pronoun inside quotation is the speaker's word; and 「他们」
/// or 「她母亲」 do not refer to the character alone.
fn pronoun_findings(body: &str, bible: &Value) -> Vec<Value> {
    let people = bible_people(bible);
    let spans = sentence_spans(body);
    let mut findings: Vec<Value> = Vec::new();
    for (index, &(start, end)) in spans.iter().enumerate() {
        if findings.len() == MAX_PRONOUN_FINDINGS {
            break;
        }
        let sentence = &body[start..end];
        // Batch 38: a name inside the quoted speech is not the sentence's
        // subject, so it must not make a correct speaker tag look wrong.
        let outside = outside_quotes(sentence);
        let named = people
            .iter()
            .filter(|(name, _)| outside.contains(name.as_str()))
            .collect::<Vec<_>>();
        let [only] = named.as_slice() else {
            continue;
        };
        let (name, expected) = (only.0.as_str(), only.1);
        let other = if expected == '他' { '她' } else { '他' };
        if pronoun_starts_a_clause(&outside, other) {
            push_pronoun_finding(&mut findings, sentence, name, expected, other, false);
            continue;
        }
        let Some(&(next_start, next_end)) = spans.get(index + 1) else {
            continue;
        };
        let next = &body[next_start..next_end];
        let named_later = people.iter().any(|(name, _)| next.contains(name.as_str()));
        if !named_later && pronoun_starts_a_clause(&outside_quotes(next), other) {
            push_pronoun_finding(&mut findings, next, name, expected, other, true);
        }
    }
    // Batch 38: a dialogue tag binds to the speaker of the quote, not only to
    // the sentence that happens to carry the name.
    for finding in speaker_tag_findings(body, &people) {
        if findings.len() >= MAX_PRONOUN_FINDINGS {
            break;
        }
        if !findings
            .iter()
            .any(|known| known["quote"] == finding["quote"])
        {
            findings.push(finding);
        }
    }
    findings
}

/// The speaker tags a chapter writes after a closing quote.
const SPEAKER_TAGS: [&str; 6] = ["他说", "她说", "他问", "她问", "他道", "她道"];

/// Batch 38: the pronoun of the dialogue tag after a quote must match the
/// nearest named person before that quote in the same paragraph. Only that
/// clear case is judged, so a paragraph without a preceding name or with an
/// unknown gender stays alone.
fn speaker_tag_findings(body: &str, people: &[(String, char)]) -> Vec<Value> {
    let mut findings = Vec::new();
    for paragraph in body.split('\n') {
        let spans = sentence_spans(paragraph);
        for (close, _) in paragraph.match_indices('”') {
            let after = &paragraph[close + '”'.len_utf8()..];
            let written = after
                .trim_start_matches(['，', ',', ' ', '　'])
                .chars()
                .take(2)
                .collect::<String>();
            let Some(pronoun) = SPEAKER_TAGS
                .iter()
                .find_map(|tag| (*tag == written).then(|| tag.chars().next().unwrap()))
            else {
                continue;
            };
            let Some((index, &(start, end))) = spans
                .iter()
                .enumerate()
                .find(|(_, (start, end))| *start <= close && close < *end)
            else {
                continue;
            };
            let sentence = &paragraph[start..end];
            // Names inside the quoted speech are not the speaker. The
            // sentence's own subject, or the previous sentence's one named
            // person, is.
            let before_tag = outside_quotes(&sentence[..close - start]);
            let here = distinct_names(&before_tag, people);
            let speaker = match here.len() {
                1 => here.into_iter().next(),
                0 => index
                    .checked_sub(1)
                    .map(|previous| {
                        let (from, to) = spans[previous];
                        distinct_names(&outside_quotes(&paragraph[from..to]), people)
                    })
                    .filter(|previous| previous.len() == 1)
                    .and_then(|previous| previous.into_iter().next()),
                _ => None,
            };
            let Some((name, expected)) = speaker else {
                continue;
            };
            if expected == pronoun {
                continue;
            }
            if findings
                .iter()
                .any(|known: &Value| known["quote"] == sentence)
            {
                continue;
            }
            findings.push(rule_finding(
                "gender_inconsistent",
                "MEDIUM",
                sentence,
                format!(
                    "这句用「{pronoun}」作说话人标记，但说话人是{name}，设定里{}",
                    gender_name(expected)
                ),
                format!("说话人标记改成「{expected}」，或直接写{name}").as_str(),
            ));
            if findings.len() >= MAX_PRONOUN_FINDINGS {
                return findings;
            }
        }
    }
    findings
}

/// The distinct story people named in `text`, with their pronouns.
fn distinct_names(text: &str, people: &[(String, char)]) -> Vec<(String, char)> {
    let mut named: Vec<(String, char)> = Vec::new();
    for (name, expected) in people {
        if text.contains(name.as_str()) && !named.iter().any(|(known, _)| known == name) {
            named.push((name.clone(), *expected));
        }
    }
    named
}

fn push_pronoun_finding(
    findings: &mut Vec<Value>,
    sentence: &str,
    name: &str,
    expected: char,
    other: char,
    from_earlier: bool,
) {
    if findings
        .iter()
        .any(|known| known["quote"].as_str() == Some(sentence))
        || findings.len() == MAX_PRONOUN_FINDINGS
    {
        return;
    }
    let problem = if from_earlier {
        format!(
            "上一句写的是{name}，设定里{}，这一句却用「{other}」接下去",
            gender_name(expected)
        )
    } else {
        format!(
            "设定里{name}是{}，这一句却用了「{other}」",
            gender_name(expected)
        )
    };
    findings.push(rule_finding(
        "gender_inconsistent",
        "MEDIUM",
        sentence,
        problem,
        format!("按设定改成「{expected}」，或直接换成{name}，不要混用").as_str(),
    ));
}

fn gender_name(pronoun: char) -> &'static str {
    if pronoun == '他' {
        "男"
    } else {
        "女"
    }
}

/// Every person the bible gives a gender to, with the pronoun the setting
/// calls them by.
fn bible_people(bible: &Value) -> Vec<(String, char)> {
    std::iter::once(&bible["protagonist"])
        .chain(std::iter::once(&bible["antagonist"]))
        .chain(bible["cast"].as_array().into_iter().flatten())
        .filter_map(|person| {
            let name = person["name"]
                .as_str()
                .filter(|name| !name.is_empty())?
                .to_string();
            let pronoun = match person["gender"].as_str() {
                Some("男") => '他',
                Some("女") => '她',
                _ => return None,
            };
            Some((name, pronoun))
        })
        .collect()
}

/// `sentence` without its quotation.
fn outside_quotes(sentence: &str) -> String {
    let mut outside = String::new();
    let mut quoted = false;
    for character in sentence.chars() {
        match character {
            '“' => quoted = true,
            '”' => quoted = false,
            _ if !quoted => outside.push(character),
            _ => {}
        }
    }
    outside
}

/// Whether `text` starts a clause with `pronoun`: after punctuation or at
/// the sentence's start, so it points back at the sentence's subject.
/// 「看见他」, 「递给他」 and 「她母亲」 are not the character the sentence
/// named.
fn pronoun_starts_a_clause(text: &str, pronoun: char) -> bool {
    const KIN: &str = "们父母爸妈哥姐弟妹儿女夫妻叔伯婶姨爷奶孙";
    text.char_indices().any(|(index, character)| {
        if character != pronoun {
            return false;
        }
        let before = text[..index].chars().next_back();
        let next = text[index..].chars().nth(1);
        (before.is_none() || "，。！？；：、".contains(before.unwrap()))
            && !next.is_some_and(|next| KIN.contains(next))
    })
}

/// Phrases of `LOOP_CHARACTERS` characters (no punctuation) used three or
/// more times in the body, in first-use order, with the byte offset of the
/// second use; one pass over the body.
fn looped_phrases(body: &str) -> Vec<(String, usize)> {
    let characters = body.char_indices().collect::<Vec<_>>();
    let mut uses: std::collections::HashMap<String, Vec<usize>> = Default::default();
    let mut order = Vec::new();
    for window in characters.windows(LOOP_CHARACTERS) {
        if window
            .iter()
            .any(|(_, character)| "，。！？、；：…“”\n ".contains(*character))
        {
            continue;
        }
        let phrase = window
            .iter()
            .map(|(_, character)| character)
            .collect::<String>();
        let positions = uses.entry(phrase.clone()).or_default();
        if positions.is_empty() {
            order.push(phrase);
        }
        positions.push(window[0].0);
    }
    order
        .into_iter()
        .filter_map(|phrase| {
            let positions = &uses[&phrase];
            (positions.len() >= 3).then(|| (phrase.clone(), positions[1]))
        })
        .collect()
}

/// Chapter-level rhythm compared with the style card's targets. These are
/// notes for the receipt and the prose optimizer, not quote edits.
pub fn rhythm_notes(body: &str, style_card: &Value) -> Vec<String> {
    let metrics = crate::style_card::measure(body);
    let target = |key: &str, bound: &str| style_card["targets"][key][bound].as_f64();
    let mut notes = Vec::new();
    if let Some(max) = target("avgParagraphChars", "max") {
        if metrics.avg_paragraph_chars > max + 6.0 {
            notes.push(format!(
                "段落偏长：平均每段 {} 字，风格卡上限 {max} 字",
                metrics.avg_paragraph_chars
            ));
        }
    }
    // Point 2 (Zhuque calibration): shortParagraphPct used to be enforced as
    // a minimum share, which pushed every chapter toward clipped one-line
    // paragraphs and a uniformly short, machine-predictable sentence rhythm.
    // Paragraph length now varies freely around the average target; only the
    // average ceiling and the spoken/dialogue targets stay as notes.
    if let Some(min) = target("dialogueParagraphPct", "min") {
        if metrics.dialogue_paragraph_pct < min - 8.0 {
            notes.push(format!(
                "对白段偏少：只占 {}%，风格卡至少 {min}%",
                metrics.dialogue_paragraph_pct
            ));
        }
    }
    if let Some(max) = target("dialogueParagraphPct", "max") {
        if metrics.dialogue_paragraph_pct > max + 12.0 {
            notes.push(format!(
                "对白段偏多：占 {}%，风格卡上限 {max}%",
                metrics.dialogue_paragraph_pct
            ));
        }
    }
    if let Some(max) = target("similePer1k", "max") {
        if metrics.simile_per_1k > max {
            notes.push(format!(
                "比喻偏多：每千字 {} 个，风格卡上限 {max} 个",
                metrics.simile_per_1k
            ));
        }
    }
    if let Some(max) = target("explainPer1k", "max") {
        if metrics.explain_per_1k > max + 1.0 {
            notes.push(format!(
                "解释性连接词偏多：每千字 {} 个，风格卡上限 {max} 个",
                metrics.explain_per_1k
            ));
        }
    }
    // Punctuation density: above the upper bound is noise; below half the
    // lower bound is the flat tone the style card warns about. The lower
    // bound itself is not enforced strictly because scene pacing varies.
    if let Some(min) = target("exclaimPer1k", "min") {
        if min > 0.0 && metrics.exclaim_per_1k < min * 0.5 {
            notes.push(format!(
                "感叹偏少：每千字 {} 个，风格卡下限 {min} 个",
                metrics.exclaim_per_1k
            ));
        }
    }
    if let Some(max) = target("exclaimPer1k", "max") {
        if metrics.exclaim_per_1k > max + 4.0 {
            notes.push(format!(
                "感叹偏多：每千字 {} 个，风格卡上限 {max} 个",
                metrics.exclaim_per_1k
            ));
        }
    }
    if let Some(min) = target("questionPer1k", "min") {
        if min > 0.0 && metrics.question_per_1k < min * 0.5 {
            notes.push(format!(
                "问句偏少：每千字 {} 个，风格卡下限 {min} 个",
                metrics.question_per_1k
            ));
        }
    }
    if let Some(max) = target("questionPer1k", "max") {
        if metrics.question_per_1k > max + 4.0 {
            notes.push(format!(
                "问号偏多：每千字 {} 个，风格卡上限 {max} 个",
                metrics.question_per_1k
            ));
        }
    }
    if let Some(min) = target("ellipsisPer1k", "min") {
        if min > 0.0 && metrics.ellipsis_per_1k < min * 0.5 {
            notes.push(format!(
                "省略偏少：每千字 {} 个，风格卡下限 {min} 个",
                metrics.ellipsis_per_1k
            ));
        }
    }
    if let Some(max) = target("ellipsisPer1k", "max") {
        if metrics.ellipsis_per_1k > max + 3.0 {
            notes.push(format!(
                "省略偏多：每千字 {} 个，风格卡上限 {max} 个",
                metrics.ellipsis_per_1k
            ));
        }
    }
    if metrics.exclaim_per_1k == 0.0
        && metrics.question_per_1k == 0.0
        && metrics.ellipsis_per_1k == 0.0
    {
        notes.push("语气平：全章没有感叹、问句和省略".into());
    }
    notes
}

/// Characters in a phrase the signing check counts as a repetition.
pub(crate) const PHRASE_CHARACTERS: usize = 12;
/// The use of a phrase window that fails signing F1-5.
pub(crate) const REPEATED_PHRASE_TIMES: usize = 3;

/// F1-5 checks the complete opening. Each text is counted separately so no
/// window is formed across the boundary between chapters.
pub(crate) fn signing_repeated_phrase_windows<'a>(
    bodies: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    let texts = bodies
        .into_iter()
        .map(|body| body.chars().collect())
        .collect::<Vec<_>>();
    let mut windows = phrase_window_counts(&texts)
        .into_iter()
        .filter(|(_, count)| *count >= REPEATED_PHRASE_TIMES)
        .map(|(window, _)| window.iter().collect())
        .collect::<Vec<_>>();
    windows.sort_unstable();
    windows
}

/// The exact contiguous duplicate threshold used by signing check C0-3.
pub(crate) const ORIGINALITY_SPAN_CHARS: usize = 100;

fn originality_windows(body: &str) -> impl Iterator<Item = &str> {
    let offsets = body
        .char_indices()
        .map(|(index, _)| index)
        .chain(std::iter::once(body.len()))
        .collect::<Vec<_>>();
    (0..offsets.len().saturating_sub(ORIGINALITY_SPAN_CHARS))
        .map(move |start| &body[offsets[start]..offsets[start + ORIGINALITY_SPAN_CHARS]])
}

/// Check each candidate against earlier candidate windows and the reference
/// corpus. Duplicates that occur only inside the reference corpus are irrelevant.
pub(crate) fn originality_duplicate<'a>(
    references: impl IntoIterator<Item = &'a str>,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let mut seen: HashSet<&str> = references
        .into_iter()
        .flat_map(originality_windows)
        .collect();
    candidates
        .into_iter()
        .flat_map(originality_windows)
        .find(|span| !seen.insert(*span))
}

pub(crate) fn duplicate_in_chapter(body: &str) -> Option<&str> {
    originality_duplicate(std::iter::empty(), [body])
}

/// A window mostly of ASCII letters, digits and hyphens is an identifier
/// (an archive number, an account name), not a repeated phrase (owner
/// decision 2026-10-24).
pub(crate) fn is_identifier_window(window: &[char]) -> bool {
    window
        .iter()
        .filter(|c| c.is_ascii_alphanumeric() || **c == '-')
        .count()
        * 2
        >= window.len()
}

/// Phrases of `PHRASE_CHARACTERS` or more characters that already occur at
/// least twice in `texts`, so the writer can avoid a third use.
pub fn repeated_phrases(texts: &[String]) -> Vec<String> {
    phrases_used(texts, 0, 2)
}

/// How long a whole spoken line may be to count as a short one.
const SHORT_LINE_CHARS: usize = 6;

/// A short line without its closing punctuation, so 记着。 and 记着！ are one.
fn line_key(line: &str) -> &str {
    line.trim_end_matches(['。', '！', '？', '…', '，', '.', '!', '?'])
}

/// The whole quoted lines (such as “记着。”) of `text`, in speaking order:
/// two to `max` characters, and not only common words, so 好 or 是的 never
/// count.
fn quoted_lines_in_order(text: &str, max: usize) -> Vec<&str> {
    text.split('“')
        .skip(1)
        .filter_map(|rest| rest.split_once('”').map(|(line, _)| line.trim()))
        .filter(|line| {
            let key = line_key(line);
            (2..=max).contains(&key.chars().count())
                && key
                    .chars()
                    .any(|c| is_han(c) && !COMMON_CHARACTERS.contains(c))
        })
        .collect()
}

fn short_lines_in_order(text: &str) -> Vec<&str> {
    quoted_lines_in_order(text, SHORT_LINE_CHARS)
}

/// The short exchanges `text` speaks: each line with the line that answers
/// it. Batch 7: a lone short line is often a natural reply (“上个月。”), so
/// only the same question and answer together count as a repetition.
fn short_exchanges(text: &str) -> BTreeSet<(String, String)> {
    short_lines_in_order(text)
        .windows(2)
        .map(|pair| (line_key(pair[0]).to_string(), line_key(pair[1]).to_string()))
        .collect()
}

/// The short lines the latest chapter of `history` (newest first) spoke
/// (real run round 9: the same two-word exchange closed scene after scene,
/// below the length the phrase checks look at; round 12: a chapter spoke
/// the one before's exchanges again).
pub fn recent_short_lines(history: &[String]) -> Vec<String> {
    let Some(latest) = history.first() else {
        return Vec::new();
    };
    // Batch 27: only the line that starts an exchange is avoided. A lone
    // short line is often a natural reply (“上个月。”), and banning it made
    // the writer dodge ordinary answers; the question is the part that
    // repeats.
    let mut seen = BTreeSet::new();
    short_lines_in_order(latest)
        .windows(2)
        .map(|pair| pair[0].to_string())
        .filter(|line| seen.insert(line_key(line).to_string()))
        .collect()
}

/// How many recent chapters the writer is shown lines and sentences from.
const RECENT_REUSE_CHAPTERS: usize = 3;
/// The longest sentence listed: longer ones are passages, not a phrase.
const RECENT_SENTENCE_CHARS: usize = 60;
/// How many sentences one chapter contributes, so all the recent chapters
/// are covered rather than the newest filling the list alone.
const MAX_SENTENCES_PER_CHAPTER: usize = 6;
/// How many sentences one chapter's writing is asked to say differently.
const MAX_RECENT_SENTENCES: usize = 16;
/// A quoted line this long is distinctive enough to avoid once it has been
/// spoken in more than one recent chapter.
const REPEATED_LINE_CHARS: usize = 7;

/// Whole sentences of `COPIED_SENTENCE_CHARACTERS` or more characters the
/// recent chapters wrote, newest first (batch 28: `repeated_phrases` only
/// lists phrases already used twice, so a sentence used once in the last
/// chapter was free to copy; the review then had to rewrite it).
pub fn recent_sentences(history: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut listed = Vec::new();
    for text in history.iter().take(RECENT_REUSE_CHAPTERS) {
        let mut from_chapter = 0;
        for (start, end) in sentence_spans(text) {
            let sentence = &text[start..end];
            if !(COPIED_SENTENCE_CHARACTERS..=RECENT_SENTENCE_CHARS)
                .contains(&sentence.chars().count())
            {
                continue;
            }
            // A sentence of dates or names alone teaches the writer nothing.
            if !sentence
                .chars()
                .any(|character| is_han(character) && !COMMON_CHARACTERS.contains(character))
            {
                continue;
            }
            if seen.insert(sentence.to_owned()) {
                listed.push(sentence.to_owned());
                from_chapter += 1;
                if from_chapter == MAX_SENTENCES_PER_CHAPTER || listed.len() == MAX_RECENT_SENTENCES
                {
                    break;
                }
            }
        }
        if listed.len() == MAX_RECENT_SENTENCES {
            break;
        }
    }
    listed
}

/// Quoted lines of two to `REPEATED_LINE_CHARS` characters spoken in more
/// than one of the recent chapters (the batch 27 acceptance still repeated
/// 第三个是我自己 and 笔迹对得上 across chapters). A lone natural reply is
/// left alone; a line that already came back is the writer reusing it.
pub fn repeated_short_lines(history: &[String]) -> Vec<String> {
    let mut chapters = BTreeMap::<&str, usize>::new();
    for text in history.iter().take(RECENT_REUSE_CHAPTERS) {
        let in_chapter = quoted_lines_in_order(text, REPEATED_LINE_CHARS)
            .into_iter()
            .map(line_key)
            .collect::<BTreeSet<_>>();
        for line in in_chapter {
            *chapters.entry(line).or_default() += 1;
        }
    }
    chapters
        .into_iter()
        .filter(|(_, chapters)| *chapters >= 2)
        .map(|(line, _)| line.to_owned())
        .collect()
}

/// A finding for each exchange of `body` whose short question and short
/// answer the latest chapter of `history` (newest first) already spoke.
pub(crate) fn short_line_findings(history: &[String], body: &str) -> Vec<Value> {
    let exchanged = history
        .first()
        .map(|latest| short_exchanges(latest))
        .unwrap_or_default();
    if exchanged.is_empty() {
        return Vec::new();
    }
    let spans = sentence_spans(body);
    let turns = spans
        .iter()
        .enumerate()
        .flat_map(|(index, &(start, end))| {
            short_lines_in_order(&body[start..end])
                .into_iter()
                .map(move |line| (index, line))
        })
        .collect::<Vec<_>>();
    let mut findings: Vec<Value> = Vec::new();
    for pair in turns.windows(2) {
        let (first_index, first) = pair[0];
        let (_, second) = pair[1];
        if !exchanged.contains(&(line_key(first).to_string(), line_key(second).to_string())) {
            continue;
        }
        let Some(quote) = unique_quote_ending_at(body, &spans, first_index) else {
            continue;
        };
        if findings
            .iter()
            .any(|known| known["quote"].as_str() == Some(quote))
        {
            continue;
        }
        findings.push(rule_finding(
            "word_repetition",
            "MEDIUM",
            quote,
            format!("「{first}」到「{second}」这一问一答上一章说过"),
            "换一组这个场面才有的话，或删掉这段对白",
        ));
    }
    findings
}

/// Phrases of `text` whose third (or later) use, counting `history`, would
/// fail the signing repetition check (F1-5).
pub fn overused_phrases(history: &[String], text: &str) -> Vec<String> {
    let texts = history
        .iter()
        .cloned()
        .chain([text.to_string()])
        .collect::<Vec<_>>();
    phrases_used(&texts, history.len(), REPEATED_PHRASE_TIMES)
}

/// An exact F1-5 window that the edit added another instance of. Existing
/// repeats in the saved draft are left for the prose review to address.
pub(crate) fn added_overused_phrase(
    history: &[String],
    before: &str,
    after: &str,
) -> Option<String> {
    let mut texts = history
        .iter()
        .map(|text| text.chars().collect::<Vec<_>>())
        .collect::<Vec<_>>();
    texts.push(before.chars().collect());
    let old_counts = phrase_window_counts(&texts);
    let mut edited = texts[..history.len()].to_vec();
    let after = after.chars().collect::<Vec<_>>();
    edited.push(after);
    let new_counts = phrase_window_counts(&edited);
    edited
        .last()?
        .windows(PHRASE_CHARACTERS)
        .find(|&window| {
            let new = new_counts.get(window).copied().unwrap_or(0);
            new >= REPEATED_PHRASE_TIMES && new > old_counts.get(window).copied().unwrap_or(0)
        })
        .map(|window| window.iter().collect())
}

/// Measure the whole candidate, independent of the display limit and how
/// the same covered characters are grouped for rewrite suggestions.
pub(crate) fn repeated_character_count(history: &[String], body: &str) -> usize {
    let texts = history
        .iter()
        .map(String::as_str)
        .chain([body])
        .map(|text| text.chars().collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let counts = phrase_window_counts(&texts);
    repeated_coverage(
        texts.last().expect("candidate included"),
        &counts,
        REPEATED_PHRASE_TIMES,
    )
    .into_iter()
    .filter(|covered| *covered)
    .count()
}

/// Rule findings the rewrite must fix, one for each sentence of `body` that
/// uses one of `phrases` (from `overused_phrases`): given only the phrases,
/// a real rewrite left them alone (2026-10-24). A sentence used more than
/// once in the chapter is quoted with the sentences before it until the
/// quote is unique (2026-10-25), so the rewrite can find each use.
pub fn repetition_findings(phrases: &[String], body: &str) -> Vec<Value> {
    if phrases.is_empty() {
        return Vec::new();
    }
    let spans = sentence_spans(body);
    spans
        .iter()
        .enumerate()
        .filter_map(|(index, &(start, end))| {
            let sentence = &body[start..end];
            let phrase = phrases
                .iter()
                .find(|phrase| uses_phrase(sentence, phrase))?;
            let quote = unique_quote_ending_at(body, &spans, index)?;
            Some(rule_finding(
                "word_repetition",
                "MEDIUM",
                quote,
                format!("「{phrase}」在最近几章已经出现两次，这是第三次"),
                "换一种说法写这句，意思和信息不变",
            ))
        })
        .collect()
}

/// Sentence `index` of `body` (spans from `sentence_spans`), with the
/// sentences before it until the quote occurs only once.
fn unique_quote_ending_at<'a>(
    body: &'a str,
    spans: &[(usize, usize)],
    index: usize,
) -> Option<&'a str> {
    unique_quote(body, spans, (index, index))
}

/// The sentences numbered `first` to `last`, with as many before them as it
/// takes to occur once in `body`.
fn unique_quote<'a>(
    body: &'a str,
    spans: &[(usize, usize)],
    (first, last): (usize, usize),
) -> Option<&'a str> {
    let end = spans[last].1;
    (0..=first)
        .rev()
        .map(|from| &body[spans[from].0..end])
        .find(|quote| body.matches(quote).nth(1).is_none())
}

/// QC-1.2 (fifth acceptance run): when chapter 1's opening does not show
/// its planned threat, a finding on the first sentence asks the rewrite to
/// add it right after, once; what the rewrite leaves is reported.
pub fn opening_threat_finding(plan: &Value, body: &str) -> Option<Value> {
    if opening_threat_on_page(plan, body) {
        return None;
    }
    let threat = threat_as_planned(plan)?;
    let spans = sentence_spans(body);
    if spans.is_empty() {
        return None;
    }
    Some(rule_finding(
        "opening_threat",
        "HIGH",
        unique_quote_ending_at(body, &spans, 0)?,
        format!("开头 600 字内没有写出开篇压力：{threat}"),
        "保留这句原文，紧接着用一两句写出这件事和时限（按呈现方式：通知、电话或有人当面说出），其余不变",
    ))
}

/// A Chinese character of the common block.
pub(crate) fn is_han(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
}

/// Whether `c` is too common a character to tie a passage to a fact.
pub(crate) fn is_common(c: char) -> bool {
    COMMON_CHARACTERS.contains(c)
}

/// Characters too common to tie a passage to a fact.
const COMMON_CHARACTERS: &str =
    "的了着过在是有不没也都就还又和与及把被给让向对从到为他她它我你们这那个一上下里中正很再已";

/// The pairs of adjacent Chinese characters in `text` that can tie a
/// passage to it.
pub(crate) fn telling_pairs(text: &str) -> BTreeSet<(char, char)> {
    let chars = text.chars().collect::<Vec<_>>();
    chars
        .windows(2)
        .filter(|pair| {
            pair.iter()
                .all(|c| is_han(*c) && !COMMON_CHARACTERS.contains(*c))
        })
        .map(|pair| (pair[0], pair[1]))
        .collect()
}

/// QC-1.5: the most contradictions a chapter's check may keep, and the
/// most it may report before the whole check is distrusted.
const MAX_CONTRADICTIONS: usize = 5;
const UNTRUSTED_CONTRADICTIONS: usize = 15;

/// QC-1.5 (2026-10-26, third acceptance: 169 reported, nearly all
/// restatements, omissions or facts of the same chapter): the reported
/// contradictions that hold up, as `{sentence, chapter, established,
/// conflict}`. The check cites a sentence and an `earlierFacts` entry by
/// number; a report is kept only when both exist, the fact is from an
/// earlier chapter than `chapter`, the check says the two cannot both be
/// true, they share a telling character pair (the same matter), the
/// sentence does not just restate the fact, and the sentence was not kept
/// already; at most `MAX_CONTRADICTIONS`. A check reporting more than
/// `UNTRUSTED_CONTRADICTIONS` is not trusted at all (`Err`).
pub fn credible_contradictions(
    reported: &[Value],
    earlier_facts: &[Value],
    sentences: &[String],
    chapter: i64,
) -> Result<Vec<Value>, String> {
    if reported.len() > UNTRUSTED_CONTRADICTIONS {
        return Err(format!("QC1_CONTINUITY_UNTRUSTED:{}", reported.len()));
    }
    let squeeze = |text: &str| text.chars().filter(|c| is_han(*c)).collect::<String>();
    let mut kept = Vec::<Value>::new();
    for item in reported {
        if item["impossibleTogether"] != json!(true) {
            continue;
        }
        let Some(number) = item["sentence"].as_u64() else {
            continue;
        };
        let (Some(sentence), Some(fact)) = (
            sentences.get(number as usize),
            item["fact"]
                .as_u64()
                .and_then(|index| earlier_facts.get(index as usize)),
        ) else {
            continue;
        };
        let from = fact["chapter"].as_i64().unwrap_or(chapter);
        let established = fact["fact"].as_str().unwrap_or("");
        let (said, fixed) = (squeeze(sentence), squeeze(established));
        let restates = said.contains(&fixed) || fixed.contains(&said);
        if from >= chapter
            || restates
            || telling_pairs(sentence).is_disjoint(&telling_pairs(established))
            || kept.iter().any(|other| other["sentence"] == json!(number))
        {
            continue;
        }
        kept.push(json!({
            "sentence":number,
            "chapter":from,
            "established":established,
            "conflict":item["conflict"]
        }));
        if kept.len() == MAX_CONTRADICTIONS {
            break;
        }
    }
    Ok(kept)
}

/// QC-1.5: what earlier chapters fixed, numbered for the continuity check
/// to cite (`{n, chapter, subject, fact}`): the established details, then
/// the ledger's facts that name the chapter they come from.
pub fn earlier_facts(established: &Value, ledger: &[Value]) -> Vec<Value> {
    let details = established.as_array().into_iter().flatten().map(|detail| {
        (
            detail["chapter"].clone(),
            detail["subject"].clone(),
            detail["detail"].as_str().unwrap_or("").to_owned(),
        )
    });
    let facts = ledger
        .iter()
        .filter(|fact| fact["chapter"].is_i64())
        .map(|fact| {
            let mut parts = Vec::new();
            collect_strings(&fact["value"], &mut parts);
            (
                fact["chapter"].clone(),
                fact["subject"].clone(),
                format!(
                    "{}：{}",
                    fact["predicate"].as_str().unwrap_or(""),
                    parts.join("，")
                ),
            )
        });
    details
        .chain(facts)
        .filter(|(_, _, fact)| !fact.is_empty())
        .enumerate()
        .map(|(n, (chapter, subject, fact))| {
            json!({"n":n,"chapter":chapter,"subject":subject,"fact":fact})
        })
        .collect()
}

/// QC-1 (owner decision 2026-10-30): how often one object or detail may be
/// written: in a chapter (as the writer is told), and in a chapter of a run
/// of four that all write it more than `DETAIL_WINDOW_TOTAL` times in all.
const DETAIL_PER_CHAPTER: usize = 3;
const DETAIL_PER_CHAPTER_IN_A_RUN: usize = 2;
const DETAIL_WINDOW_TOTAL: usize = 10;
/// Characters that make a phrase an action or a grammar fragment (把纤维,
/// 他伸手, 了一下) rather than an object or a detail. Not `COMMON_CHARACTERS`:
/// that set holds 一, 上, 下 and 里, which details such as 左手小指第一节 use.
const NOT_A_DETAIL: &str = "把被给让了着过他她它我你们的地得在是";
/// The most detail findings a chapter sends to the rewrite, so they leave
/// room for the others.
pub(crate) const MAX_DETAIL_FINDINGS: usize = 6;

/// QC-1 (owner decision 2026-10-30; fifth acceptance run: 存钱罐 eleven
/// times in a chapter, 左手小指第一节 in every chapter): each sentence of
/// `body` that writes an object or detail (3 to 6 Chinese characters, never
/// a person's name, an action or one of `catchphrases`, which keep a
/// stricter rule) past its allowance (`DETAIL_PER_CHAPTER`, or
/// `DETAIL_PER_CHAPTER_IN_A_RUN` when the last three chapters and this one
/// all write it and more than `DETAIL_WINDOW_TOTAL` times together), for the
/// rewrite to word it differently or leave it out; the object stays. At most
/// `MAX_DETAIL_FINDINGS`, taken from the phrases in turn. Also returns the
/// details that ran through the four chapters, for the next writer.
pub fn detail_repetition_findings(
    history: &[String],
    body: &str,
    names: &[&str],
    catchphrases: &[String],
) -> (Vec<Value>, Vec<String>) {
    let skip = |phrase: &str| {
        phrase.chars().any(|c| NOT_A_DETAIL.contains(c))
            || names
                .iter()
                .any(|name| phrase.contains(name) || name.contains(phrase))
            || catchphrases.iter().any(|catchphrase| {
                catchphrase.contains(phrase) || phrase.contains(catchphrase.as_str())
            })
    };
    let mut over = Vec::new();
    for (phrase, here, earlier) in repeated_han_phrases(history, body, 2, skip) {
        let in_a_run = earlier.len() == CATCHPHRASE_WINDOW
            && earlier.iter().all(|count| *count > 0)
            && earlier.iter().sum::<usize>() + here > DETAIL_WINDOW_TOTAL;
        let allowed = if in_a_run {
            DETAIL_PER_CHAPTER_IN_A_RUN
        } else {
            DETAIL_PER_CHAPTER
        };
        if here > allowed {
            over.push((phrase, allowed, in_a_run));
        }
    }
    // The longest phrase speaks for those inside it.
    over.sort_by_key(|(phrase, _, _)| std::cmp::Reverse(phrase.chars().count()));
    let mut chosen = Vec::<(String, usize, bool)>::new();
    for item in over {
        if !chosen
            .iter()
            .any(|(longer, _, _)| longer.contains(item.0.as_str()))
        {
            chosen.push(item);
        }
    }
    let allowances = chosen
        .iter()
        .map(|(phrase, allowed, in_a_run)| {
            let problem = if *in_a_run {
                format!("「{phrase}」最近几章每章都在写，本章写 {allowed} 次就够")
            } else {
                format!("「{phrase}」本章已经写了 {allowed} 次")
            };
            (phrase.clone(), *allowed, problem)
        })
        .collect::<Vec<_>>();
    let mut per_phrase = excess_use_findings(
        &allowances,
        body,
        "detail_repetition",
        "换个说法提到它（代称、动作或干脆省去），物件本身和信息不变",
    )
    .into_iter()
    .map(Vec::into_iter)
    .collect::<Vec<_>>();
    // The slots go round the phrases, so one cannot take them all.
    let mut findings = Vec::new();
    while findings.len() < MAX_DETAIL_FINDINGS {
        let before = findings.len();
        for phrase_findings in &mut per_phrase {
            if findings.len() < MAX_DETAIL_FINDINGS {
                findings.extend(phrase_findings.next());
            }
        }
        if findings.len() == before {
            break;
        }
    }
    let running = chosen
        .into_iter()
        .filter(|(_, _, in_a_run)| *in_a_run)
        .map(|(phrase, _, _)| phrase)
        .collect();
    (findings, running)
}

/// RP-1 §5 (owner decision 2026-11-02, option A): how often a two-character
/// word must appear in the chapter, in how many of this and the recent
/// chapters, and how many candidates the continuity check judges.
const MOTIF_MIN_HERE: usize = 5;
const MOTIF_SPREAD: usize = 3;
const MAX_MOTIF_CANDIDATES: usize = 12;

/// RP-1 §5: two-character words (鳞斑, 金星) the chapter writes at least
/// `MOTIF_MIN_HERE` times that also ran through the recent chapters (in at
/// least `MOTIF_SPREAD` of the four), never part of a name nor a grammar
/// pair, most used first. Many are ordinary words (起来, 声音), so the
/// continuity check says which are images written to excess.
/// `{word, thisChapter, chapters}` each.
pub fn motif_candidates(history: &[String], body: &str, names: &[&str]) -> Vec<Value> {
    let chars = body.chars().collect::<Vec<_>>();
    let mut counts = BTreeMap::<String, usize>::new();
    for pair in chars.windows(2) {
        if pair
            .iter()
            .all(|c| is_han(*c) && !COMMON_CHARACTERS.contains(*c) && !NOT_A_DETAIL.contains(*c))
        {
            *counts.entry(pair.iter().collect()).or_default() += 1;
        }
    }
    let mut candidates = counts
        .into_iter()
        .filter(|(word, here)| {
            *here >= MOTIF_MIN_HERE && !names.iter().any(|name| name.contains(word.as_str()))
        })
        .map(|(word, here)| {
            let chapters = 1 + history
                .iter()
                .take(CATCHPHRASE_WINDOW)
                .filter(|text| text.contains(word.as_str()))
                .count();
            (word, here, chapters)
        })
        .filter(|(_, _, chapters)| *chapters >= MOTIF_SPREAD)
        .collect::<Vec<_>>();
    candidates.sort_by_key(|(_, here, _)| std::cmp::Reverse(*here));
    candidates
        .into_iter()
        .take(MAX_MOTIF_CANDIDATES)
        .map(|(word, here, chapters)| json!({"word":word,"thisChapter":here,"chapters":chapters}))
        .collect()
}

/// RP-1 §5: each sentence writing one of `motifs` (the images the
/// continuity check found overused) past `DETAIL_PER_CHAPTER`, for the
/// rewrite to word differently, as an overused detail is.
pub fn motif_findings(motifs: &[String], body: &str) -> Vec<Value> {
    let allowances = motifs
        .iter()
        .map(|motif| {
            (
                motif.clone(),
                DETAIL_PER_CHAPTER,
                format!("「{motif}」这几章反复在写，本章已经写了 {DETAIL_PER_CHAPTER} 次"),
            )
        })
        .collect::<Vec<_>>();
    excess_use_findings(
        &allowances,
        body,
        "detail_repetition",
        "换个说法提到它（代称、动作或干脆省去），物件本身和信息不变",
    )
    .into_iter()
    .flatten()
    .collect()
}

/// QC-1: how long a sentence copied from a recent chapter must be to count,
/// and how many chapters back copies are looked for.
const COPIED_SENTENCE_CHARACTERS: usize = 15;
/// Batch 13 (ten-chapter review 2026-12-04): the copied-sentence and gesture
/// checks read the same eight chapters the repetition checks already read,
/// so a sentence reused three chapters back is no longer out of reach.
const COPIED_SENTENCE_WINDOW: usize = 8;
/// Batch 13: a sentence this long staged this many times in one chapter is
/// the same gesture written again, not prose.
const REPEATED_SENTENCE_CHARACTERS: usize = 8;
const REPEATED_SENTENCE_TIMES: usize = 3;
/// How many copied sentences one rewrite is asked to reword.
const MAX_COPIED_SENTENCE_FINDINGS: usize = 4;

/// An expansion must not increase the number of copies of a complete sentence
/// already present in its draft.
pub(crate) fn added_copied_sentence<'a>(before: &str, after: &'a str) -> Option<&'a str> {
    let mut old_counts = std::collections::HashMap::new();
    for (start, end) in sentence_spans(before) {
        *old_counts.entry(&before[start..end]).or_insert(0) += 1;
    }
    let mut new_counts = std::collections::HashMap::new();
    for (start, end) in sentence_spans(after) {
        let sentence = &after[start..end];
        if sentence.chars().count() >= COPIED_SENTENCE_CHARACTERS {
            let count = new_counts.entry(sentence).or_insert(0);
            *count += 1;
            if *count >= 2 && *count > old_counts.get(sentence).copied().unwrap_or(0) {
                return Some(sentence);
            }
        }
    }
    None
}

/// QC-1 (third acceptance: 14 sentences repeated word for word across
/// chapters; sixth: one written twice within chapter 1): each sentence of
/// `body` of at least `COPIED_SENTENCE_CHARACTERS` characters that occurs
/// word for word earlier in the chapter or in one of the recent chapters,
/// for the rewrite to word anew.
pub fn copied_sentence_findings(history: &[String], body: &str) -> Vec<Value> {
    let spans = sentence_spans(body);
    spans
        .iter()
        .enumerate()
        .filter_map(|(index, &(start, end))| {
            let sentence = &body[start..end];
            let length = sentence.chars().count();
            let prior_in_chapter = body[..start].matches(sentence).count();
            let problem = if length >= REPEATED_SENTENCE_CHARACTERS
                && prior_in_chapter + 1 >= REPEATED_SENTENCE_TIMES
            {
                "这句在本章里已经第三次出现"
            } else if length >= COPIED_SENTENCE_CHARACTERS && prior_in_chapter > 0 {
                "这句和本章前面的一句一字不差"
            } else if length >= REPEATED_SENTENCE_CHARACTERS
                && history
                    .iter()
                    .take(COPIED_SENTENCE_WINDOW)
                    .any(|text| text.contains(sentence))
            {
                "这句和最近几章里的一句一字不差"
            } else {
                return None;
            };
            Some(rule_finding(
                "copied_sentence",
                "MEDIUM",
                unique_quote_ending_at(body, &spans, index)?,
                problem.into(),
                "换一种写法，或删去重复的交代，意思和信息不变",
            ))
        })
        .take(MAX_COPIED_SENTENCE_FINDINGS)
        .collect()
}

/// Batch 47 (ten-chapter review 2026-12-08): how long a passage copied word
/// for word from a committed chapter must be before it blocks the chapter.
/// Sentence-level hints already exist; chapter 4 of the review still carried
/// 1193 characters of chapter 2 because only four short sentences per pass
/// were listed and nothing checked the whole passage.
const PRIOR_COPY_SPAN_CHARS: usize = 80;
/// The longest passage of `body`, at least `PRIOR_COPY_SPAN_CHARS`, that
/// already occurs word for word in one of `history`; grown to the full run
/// so the writer is shown the whole block, not an arbitrary window.
pub(crate) fn copied_prior_span(history: &[String], body: &str) -> Option<String> {
    let offsets = body
        .char_indices()
        .map(|(index, _)| index)
        .chain(std::iter::once(body.len()))
        .collect::<Vec<_>>();
    if offsets.len() <= PRIOR_COPY_SPAN_CHARS {
        return None;
    }
    for start_index in 0..offsets.len() - PRIOR_COPY_SPAN_CHARS {
        let start = offsets[start_index];
        let mut end_index = start_index + PRIOR_COPY_SPAN_CHARS;
        let mut end = offsets[end_index];
        if !history.iter().any(|text| text.contains(&body[start..end])) {
            continue;
        }
        while end_index + 1 < offsets.len() {
            let longer = &body[start..offsets[end_index + 1]];
            if history.iter().any(|text| text.contains(longer)) {
                end_index += 1;
                end = offsets[end_index];
            } else {
                break;
            }
        }
        return Some(body[start..end].to_owned());
    }
    None
}

/// A short quoted line repeated in one chapter can be a deliberate refrain
/// (a catchphrase, an order someone repeats). Anything longer is a repeat.
fn is_quoted_refrain(sentence: &str) -> bool {
    sentence.chars().count() <= 20
        && ((sentence.starts_with('“') && sentence.ends_with('”'))
            || (sentence.starts_with('「') && sentence.ends_with('」')))
}

/// Within one chapter, a 20+ character sentence written twice is stitching
/// even on its second use (real run 2026-12-30: a 32-character sentence was
/// inserted twice into adjacent paragraphs by two length expansions); short
/// quoted refrains stay allowed. A third use at the same length is stitching
/// regardless.
const REPEATED_SENTENCE_SPAN_CHARS: usize = 20;

/// A 20+ character complete sentence repeated in two immediately adjacent
/// sentence positions is a stitching repeat even on its second use (real
/// run 2026-12-30 chapter 4: two length expansions inserted the same
/// 32-character sentence into adjacent paragraphs, sentence spans 7 and 8).
/// Short quoted refrains and repeats separated by another sentence are left
/// alone; a third use at the same length is stitching regardless.
pub(crate) fn repeated_sentence_span(body: &str) -> Option<String> {
    repeated_sentence_counts(body).into_keys().next().map(str::to_owned)
}

/// Count every offending complete sentence, so an earlier repeat cannot mask
/// a different one added by an edit.
pub(crate) fn repeated_sentence_counts(body: &str) -> BTreeMap<&str, usize> {
    let mut counts = BTreeMap::<&str, (usize, bool)>::new();
    let mut previous = "";
    for (start, end) in sentence_spans(body) {
        let sentence = &body[start..end];
        if sentence.chars().count() >= REPEATED_SENTENCE_SPAN_CHARS {
            let (count, adjacent) = counts.entry(sentence).or_default();
            *count += 1;
            *adjacent |= previous == sentence && !is_quoted_refrain(sentence);
        }
        previous = sentence;
    }
    counts.into_iter().filter_map(|(sentence, (count, adjacent))| {
        (adjacent || count >= REPEATED_SENTENCE_TIMES).then_some((sentence, count))
    }).collect()
}

/// Verb-initial clauses in narrative (not dialogue) that almost always need
/// a person as their subject. Real run 2026-12-30 chapter 5 lost subjects
/// during a humanity rewrite ("低下头去", "低声说", "没接话", "拽了他一把").
const SUBJECTLESS_VERB_STARTS: &[&str] = &[
    "低下", "低头", "抬眼", "抬头", "转头", "转身", "转过", "缩了", "咽了", "咽下", "没接",
    "没吭", "没说", "没回", "点了", "摇了", "皱了", "叹了", "低声", "轻声", "小声", "沉声",
    "淡淡", "冷笑", "苦笑", "笑了", "愣了", "怔了", "停了", "顿了", "站起", "坐起", "蹲下",
    "靠在", "退了", "冲上", "冲了", "扑上", "走了", "跑了", "伸手", "抬起", "放下", "收回",
    "抓起", "拽了", "扯了", "拉了", "推开", "握住", "攥紧", "攥了", "摸了", "擦了", "蹭了",
    "翻了", "掏出", "塞进", "递过", "接过", "打开", "关上", "咬紧", "咬着", "闭上", "睁开",
    "弯下", "晃了", "摆了", "挥了", "拍了", "敲了", "踩了", "踢了", "把", "将",
];

/// Discourse openers that start with a verb character but are complete
/// idioms, not subjectless actions.
const SUBJECTLESS_DISCOURSE_STARTS: &[&str] = &[
    "看来", "看起来", "看上去", "听上去", "听说", "据说", "想来", "说起", "说到底", "说白了",
    "说不定", "眼看着", "紧接着",
];

fn clause_head(sentence: &str) -> &str {
    sentence
        .split(['，', ',', '。', '！', '？', '；', ';', '：', ':'])
        .next()
        .unwrap_or(sentence)
}

fn starts_with_subjectless_action(sentence: &str, names: &[String]) -> bool {
    let first = clause_head(sentence);
    // A named object after the verb does not supply a subject. Common
    // nominalized actions and titles are subjects in their own right.
    let nominalized = !first.starts_with(['把', '将'])
        && ["的动作", "的人", "的声音", "的手"].iter().any(|phrase| first.contains(phrase));
    !nominalized
        && !names.iter().any(|name| !name.is_empty() && sentence.starts_with(name))
        && !["将军", "将领", "将士", "把手", "低声下气"].iter().any(|word| first.starts_with(word))
        && !SUBJECTLESS_DISCOURSE_STARTS.iter().any(|opener| sentence.starts_with(opener))
        && SUBJECTLESS_VERB_STARTS.iter().any(|verb| sentence.starts_with(verb))
}

fn dialogue_sentence_mask(body: &str, spans: &[(usize, usize)]) -> Vec<bool> {
    let mut mask = Vec::with_capacity(spans.len());
    let mut in_dialogue = false;
    let mut cursor = 0usize;
    let toggle = |character: char, state: &mut bool| match character {
        '“' | '「' | '『' => *state = true,
        '”' | '」' | '』' => *state = false,
        '"' => *state = !*state,
        _ => {}
    };
    for &(start, end) in spans {
        for character in body[cursor..start].chars() {
            toggle(character, &mut in_dialogue);
        }
        let starts_in_dialogue = in_dialogue
            || body[start..end]
                .trim_start()
                .starts_with(['“', '「', '『', '"']);
        mask.push(starts_in_dialogue);
        for character in body[start..end].chars() {
            toggle(character, &mut in_dialogue);
        }
        cursor = end;
    }
    mask
}

fn sentence_has_explicit_subject(sentence: &str, names: &[String]) -> bool {
    let trimmed = sentence.trim_start_matches(|character: char| {
        matches!(
            character,
            '“' | '”' | '「' | '」' | ' ' | '\t' | '\n' | '，' | ',' | '。' | '！' | '？'
        )
    });
    const PRONOUN_SUBJECTS: &[&str] = &[
        "他", "她", "它", "我", "你", "您", "我们", "你们", "他们", "她们", "它们",
        "咱们", "大家", "众人", "所有人", "两人",
    ];
    names
        .iter()
        .any(|name| !name.is_empty() && trimmed.starts_with(name))
        || PRONOUN_SUBJECTS
            .iter()
            .any(|pronoun| trimmed.starts_with(pronoun))
}

/// Sentences that still look subjectless after context (RV-03): dialogue is
/// never scanned, an explicit subject in the preceding sentence (or a line of
/// dialogue just before) licenses up to three continuous omitted-subject
/// actions, and only a run with no such context counts as a defect.
fn subjectless_sentence_entries<'a>(body: &'a str, names: &[String]) -> Vec<(usize, &'a str)> {
    let spans = sentence_spans(body);
    let dialogue_mask = dialogue_sentence_mask(body, &spans);
    let mut context_remaining = 0u32;
    let mut entries = Vec::new();
    for (index, &(start, end)) in spans.iter().enumerate() {
        let sentence = &body[start..end];
        if dialogue_mask[index] {
            context_remaining = 3;
            continue;
        }
        if sentence.trim().is_empty() {
            continue;
        }
        if starts_with_subjectless_action(sentence, names) {
            if context_remaining > 0 {
                context_remaining -= 1;
            } else {
                entries.push((index, sentence));
            }
        } else if sentence_has_explicit_subject(sentence, names) {
            context_remaining = 3;
        }
    }
    entries
}

pub(crate) fn subjectless_sentence_counts<'a>(body: &'a str, names: &[String]) -> BTreeMap<&'a str, usize> {
    let mut counts = BTreeMap::new();
    for (_, sentence) in subjectless_sentence_entries(body, names) {
        *counts.entry(sentence).or_default() += 1;
    }
    counts
}

/// Findings are bounded for display; edit checks use all occurrences.
pub fn subjectless_narrative_findings(body: &str, names: &[String]) -> Vec<Value> {
    let spans = sentence_spans(body);
    subjectless_sentence_entries(body, names)
        .into_iter()
        .filter_map(|(index, sentence)| {
            let anchor = unique_quote_ending_at(body, &spans, index)
                .filter(|quote| quote.chars().take(161).count() <= 160);
            let mut finding = rule_finding(
                "subjectless_narrative",
                "HIGH",
                anchor.unwrap_or(sentence),
                "这句开口就是动作，没写是谁在做".to_owned(),
                "在所示引文中给这句动作补上主语，保留引文内其余内容",
            );
            finding["sentence"] = json!(sentence);
            finding["sentenceNumber"] = json!(index + 1);
            finding["uniqueAnchor"] = json!(anchor.is_some());
            Some(finding)
        })
        .take(3)
        .collect()
}

/// A rewrite reply truncates a very long quote (real run 2026-12-24:
/// chapter 49 copied a 400+ character block from chapter 45 and the model
/// returned a dangling, non-matching quote). Split the copied block on
/// sentence boundaries into rewrite-sized chunks, so every edit can match
/// and the whole block is rewritten.
const COPIED_FINDING_CHUNK_CHARS: usize = 160;

fn copied_span_chunks(span: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut start: Option<usize> = None;
    let mut end = 0usize;
    let push_long = |text: &str, chunks: &mut Vec<String>| {
        let mut from = 0usize;
        let indices = text.char_indices().map(|(i, _)| i).collect::<Vec<_>>();
        while from < text.len() {
            let from_char = indices
                .iter()
                .position(|&byte| byte == from)
                .unwrap_or(indices.len());
            let to_char = (from_char + COPIED_FINDING_CHUNK_CHARS).min(indices.len());
            let to = if to_char < indices.len() {
                indices[to_char]
            } else {
                text.len()
            };
            chunks.push(text[from..to].to_owned());
            from = to;
        }
    };
    for (s, e) in sentence_spans(span) {
        match start {
            Some(st) if e - st <= COPIED_FINDING_CHUNK_CHARS => {
                end = e;
            }
            Some(st) => {
                chunks.push(span[st..end].to_owned());
                start = Some(s);
                end = e;
            }
            None => {
                start = Some(s);
                end = e;
            }
        }
    }
    if let Some(st) = start {
        if end - st > COPIED_FINDING_CHUNK_CHARS {
            push_long(&span[st..end], &mut chunks);
        } else {
            chunks.push(span[st..end].to_owned());
        }
    }
    chunks
}

/// Batch 47: the copied passage as rewrite findings, so the existing
/// rewrite pass is told exactly which blocks to write anew.
pub fn copied_span_findings(history: &[String], body: &str) -> Vec<Value> {
    copied_prior_span(history, body)
        .map(|span| {
            copied_span_chunks(&span)
                .into_iter()
                .map(|chunk| {
                    rule_finding(
                        "copied_passage",
                        "HIGH",
                        &chunk,
                        "这一段和已提交的前章大段一字不差，读者会认出是旧内容".into(),
                        "整段改写成本章的新行动或新后果，不要保留原来的句子顺序和措辞",
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Batch 47 (owner decision 2026-12-08): one malformed advisory item must
/// not discard the whole continuity reply. The ten-chapter review lost the
/// review of chapters 4, 6, 8 and 9 because a single extra or missing
/// property failed the spec; the rules say to keep the parts that verify.
/// Rebuild the reply from the fields the spec knows, drop items that still
/// fail on their own, and return it only when the result is valid.
pub(crate) fn salvage_continuity_payload(capability: &str, raw: &Value) -> Option<Value> {
    let (required, fields): (&[&str], &[&str]) = match capability {
        "CHECK_CONTINUITY" => (
            &["contradictions", "catchphrases"],
            &[
                "contradictions",
                "narrativeIssues",
                "catchphrases",
                "motifs",
            ],
        ),
        "CONFIRM_NARRATIVE_CONTINUITY" => (
            &["narrativeIssues"],
            &["narrativeIssues", "dismissedCandidates"],
        ),
        _ => return None,
    };
    let object = raw.as_object()?;
    if !fields.iter().any(|field| object.contains_key(*field)) {
        return None;
    }
    let mut out = serde_json::Map::new();
    let mut had_items = false;
    let mut any_kept = false;
    for field in fields {
        let mut kept = Vec::new();
        for item in raw
            .get(*field)
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            had_items = true;
            let Some(cleaned) = clean_continuity_item(field, item) else {
                continue;
            };
            if continuity_item_alone(capability, required, fields, field, &cleaned) {
                kept.push(cleaned);
            } else if *field == "narrativeIssues" {
                // A hardEvidence block the model got wrong (an extra
                // `subject`, a missing outcome) still leaves a usable
                // candidate: keep the item without it.
                let mut without = cleaned.clone();
                if let Some(object) = without.as_object_mut() {
                    object.remove("hardEvidence");
                }
                if continuity_item_alone(capability, required, fields, field, &without) {
                    kept.push(without);
                }
            }
        }
        any_kept |= !kept.is_empty();
        out.insert((*field).into(), json!(kept));
    }
    // Nothing the model meant to report survived: the reply is not a clean
    // "no issues", so it must still fail instead of quietly passing.
    if had_items && !any_kept {
        return None;
    }
    let candidate = Value::Object(out);
    crate::model_output::check(capability, &candidate)
        .ok()
        .map(|()| candidate)
}

/// The fields a spec item may carry, in each continuity reply.
fn clean_continuity_item(field: &str, item: &Value) -> Option<Value> {
    fn pick(item: &Value, keys: &[&str]) -> Value {
        let mut object = serde_json::Map::new();
        for key in keys {
            if let Some(value) = item.get(*key) {
                object.insert((*key).into(), value.clone());
            }
        }
        Value::Object(object)
    }
    match field {
        "catchphrases" | "motifs" => item.as_str().map(|text| json!(text)),
        "contradictions" => Some(pick(
            item,
            &["sentence", "fact", "conflict", "impossibleTogether"],
        )),
        "narrativeIssues" => {
            let mut object = pick(
                item,
                &[
                    "sentence",
                    "chapter",
                    "priorSentence",
                    "currentQuote",
                    "priorQuote",
                    "kind",
                    "reason",
                ],
            );
            if let Some(hard) = item.get("hardEvidence") {
                object["hardEvidence"] = pick(
                    hard,
                    &[
                        "relation",
                        "replays",
                        "priorOutcome",
                        "currentOutcome",
                        "subject",
                    ],
                );
            }
            Some(object)
        }
        "dismissedCandidates" => Some(pick(
            item,
            &["number", "relation", "currentQuote", "earlierQuote"],
        )),
        _ => None,
    }
}

/// Whether one rebuilt item passes the spec on its own, with every other
/// list empty.
fn continuity_item_alone(
    capability: &str,
    required: &[&str],
    fields: &[&str],
    field: &str,
    item: &Value,
) -> bool {
    let mut probe = serde_json::Map::new();
    for name in required.iter().copied().chain(fields.iter().copied()) {
        probe.insert(name.into(), json!([]));
    }
    probe.insert(field.into(), json!([item]));
    crate::model_output::check(capability, &Value::Object(probe)).is_ok()
}

/// How many appearance regressions one chapter's reminder lists.
const MAX_APPEARANCE_REGRESSIONS: usize = 5;

/// B12 (real run 2026-12-04): the crack crossed the collar in chapter 6, but
/// chapters 7 and 9 described it from shoulder to chin again. A person's
/// recorded appearance that returns to an older chapter's wording after a
/// later chapter moved it on is compared here across chapters. Only an exact
/// return counts and it is a reminder, not a block: a look may legitimately
/// change back (a bandage taken off, a sleeve rolled down).
pub fn appearance_regression_findings(
    earlier: &[crate::work_memory::Memory],
    audit: &Value,
    body: &str,
) -> Vec<Value> {
    let normalized = |text: &str| {
        text.chars()
            .filter(|character| {
                !character.is_whitespace()
                    && !"，。、；：！？“”‘’（）《》…—,.;:!?\"'()[]{}".contains(*character)
            })
            .collect::<String>()
    };
    let mut histories: BTreeMap<&str, Vec<(i64, String)>> = BTreeMap::new();
    for memory in earlier.iter().filter(|memory| memory.kind == "APPEARANCE") {
        let history = histories.entry(memory.subject.as_str()).or_default();
        match history.last_mut() {
            Some((chapter, detail)) if *chapter == memory.chapter => {
                *detail = memory.detail.clone()
            }
            _ => history.push((memory.chapter, memory.detail.clone())),
        }
    }
    audit["continuityDetails"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["kind"].as_str() == Some("APPEARANCE"))
        .filter_map(|item| {
            let quote = item["quote"].as_str().unwrap_or_default().trim();
            let subject = item["subject"].as_str().unwrap_or_default().trim();
            let detail = item["detail"].as_str().unwrap_or_default().trim();
            if quote.is_empty() || detail.is_empty() || !body.contains(quote) {
                return None;
            }
            let history = histories.get(subject)?;
            let (previous_chapter, previous_detail) = history.last()?;
            if history.len() < 2 {
                return None;
            }
            let current = normalized(detail);
            if current.is_empty() || current == normalized(previous_detail) {
                return None;
            }
            let (returned_from_chapter, _) = history[..history.len() - 1]
                .iter()
                .rev()
                .find(|(_, older)| normalized(older) == current)?;
            Some(json!({
                "code":"appearance_regression",
                "subject":subject,
                "detail":detail,
                "previousDetail":previous_detail,
                "previousChapter":previous_chapter,
                "returnedFromChapter":returned_from_chapter,
                "evidence":{"quote":quote}
            }))
        })
        .take(MAX_APPEARANCE_REGRESSIONS)
        .collect()
}

/// Batch 5 (real run 2026-12-02): how many recent chapters a replayed
/// gesture is looked for in, and how long the shared run must be. Batch 13
/// widened the window to the eight chapters the repetition checks read.
const GESTURE_WINDOW: usize = 8;
/// How many replayed gestures one chapter is asked to rewrite.
const MAX_GESTURE_FINDINGS: usize = 2;
const GESTURE_RUN: usize = 8;

pub fn replayed_gesture_findings(bodies: &[String], body: &str, motif_text: &str) -> Vec<Value> {
    let motif = motif_text
        .chars()
        .filter(|character| is_han(*character))
        .collect::<String>();
    let spans = sentence_spans(body);
    let mut findings = Vec::new();
    for (index, &(start, end)) in spans.iter().enumerate() {
        if findings.len() == MAX_GESTURE_FINDINGS {
            break;
        }
        let sentence = &body[start..end];
        if bodies
            .iter()
            .take(GESTURE_WINDOW)
            .any(|earlier| earlier.contains(sentence))
        {
            // A whole sentence copied verbatim is the copied-sentence
            // check's finding, not this one.
            continue;
        }
        let shared_run = |earlier: &str| {
            sentence_spans(earlier)
                .into_iter()
                .filter_map(|(from, to)| {
                    shared_han_run(sentence, &earlier[from..to], &motif, GESTURE_RUN)
                })
                .next()
        };
        let Some((back, run)) = bodies
            .iter()
            .take(GESTURE_WINDOW)
            .enumerate()
            .find_map(|(back, earlier)| shared_run(earlier).map(|run| (back, run)))
        else {
            continue;
        };
        let Some(quote) = unique_quote_ending_at(body, &spans, index) else {
            continue;
        };
        let mut finding = rule_finding(
            "repeated_event",
            "MEDIUM",
            quote,
            format!("「{run}」这个动作，往前数第 {} 章已经演过一次", back + 1),
            "把这个动作换成本章独有的写法，或删掉这段动作，信息不变",
        );
        finding["comparison"] = json!({"gesture":run});
        findings.push(finding);
    }
    findings
}

/// The longest run of at least `minimum` Chinese characters `a` and `b`
/// share in the same order, ignoring everything that is not Chinese, and
/// not named by `motif`: a gesture the plan or bible names is intended.
fn shared_han_run(a: &str, b: &str, motif: &str, minimum: usize) -> Option<String> {
    let run = longest_common_han_run(a, b);
    if run.len() < minimum {
        return None;
    }
    // Checking the shortest named windows is enough: a longer substring of
    // the run inside the motif contains one of them.
    let named = run.windows(minimum).any(|window| {
        let part = window.iter().collect::<String>();
        motif.contains(part.as_str())
    });
    (!named).then(|| run.iter().collect())
}

fn longest_common_han_run(a: &str, b: &str) -> Vec<char> {
    let a = a
        .chars()
        .filter(|character| is_han(*character))
        .collect::<Vec<_>>();
    let b = b
        .chars()
        .filter(|character| is_han(*character))
        .collect::<Vec<_>>();
    let mut previous = vec![0usize; b.len() + 1];
    let mut current = vec![0usize; b.len() + 1];
    let mut best = (0usize, 0usize);
    for (index, left) in a.iter().enumerate() {
        current.fill(0);
        for (offset, right) in b.iter().enumerate() {
            if left == right {
                current[offset + 1] = previous[offset] + 1;
                if current[offset + 1] > best.0 {
                    best = (current[offset + 1], index + 1);
                }
            }
        }
        std::mem::swap(&mut previous, &mut current);
    }
    a[best.1 - best.0..best.1].to_vec()
}

/// All that follows the opening-pressure marker in chapter 1's first scene.
/// Batch 36 reads the neutral marker first and the pre-36 wording second.
fn threat_as_planned(plan: &Value) -> Option<&str> {
    let conflict = plan
        .pointer("/craft/scenes/0/conflict")
        .and_then(Value::as_str)?;
    conflict
        .split_once(crate::craft_plan::OPENING_THREAT_MARK)
        .or_else(|| conflict.split_once(crate::craft_plan::LEGACY_OPENING_THREAT_MARK))
        .map(|(_, threat)| threat)
}

/// Chapter 1's planned pressure: the event and its deadline that follow the
/// opening-pressure marker in its first scene, without how the opening shows
/// it (whose props alone would not show the pressure).
fn planned_threat(plan: &Value) -> Option<String> {
    let threat = threat_as_planned(plan)?;
    let threat = threat
        .split_once(crate::craft_plan::THREAT_ON_PAGE)
        .or_else(|| threat.split_once(crate::craft_plan::LEGACY_THREAT_ON_PAGE))
        .map_or(threat, |(before, _)| before);
    Some(
        threat
            .replace(crate::craft_plan::THREAT_DEADLINE, "")
            .replace(crate::craft_plan::LEGACY_THREAT_DEADLINE, ""),
    )
}

/// QC-1.2: whether chapter 1's planned pressure (the first scene's opening
/// marker) shows within the first `OPENING_THREAT_WITHIN` characters of
/// `body`, the place the writer is told to put it: at least `THREAT_PAIRS`
/// telling character pairs of it are there. Without a planned pressure there
/// is nothing to check.
pub fn opening_threat_on_page(plan: &Value, body: &str) -> bool {
    const THREAT_PAIRS: usize = 3;
    let Some(threat) = planned_threat(plan) else {
        return true;
    };
    let opening = body
        .chars()
        .take(crate::craft_plan::OPENING_THREAT_WITHIN)
        .collect::<String>();
    telling_pairs(&threat)
        .intersection(&telling_pairs(&opening))
        .count()
        >= THREAT_PAIRS
}

/// QC-1.4: how many chapters back catchphrases are looked for.
const CATCHPHRASE_WINDOW: usize = 3;
/// RP-1: in how many of this and the recent chapters a catchphrase
/// candidate appears at least.
const MIN_CATCHPHRASE_SPREAD: usize = 3;
/// RP-1: how many candidates the continuity check judges.
const MAX_CATCHPHRASE_CANDIDATES: usize = 20;
/// QC-1.4 (sixth acceptance: 的时候 taken for a catchphrase): whether a
/// grammar fragment may begin or end with `c` (的时候, 了一下): the
/// characters of `NOT_A_DETAIL` and a few more. Only the edges are looked
/// at, so tics such as 愣了一下 stay candidates.
fn is_grammar_edge(c: char) -> bool {
    NOT_A_DETAIL.contains(c) || "和与就也都又".contains(c)
}

/// QC-1.4 (owner decision 2026-10-26): short phrases (3 to 6 Chinese
/// characters) the chapter uses that also ran through the recent chapters
/// (in at least 3 of the 4; RP-1: once a chapter is enough), the most
/// widespread first and at most `MAX_CATCHPHRASE_CANDIDATES`, the longest
/// of overlapping ones, never containing a name nor found in
/// `story_text` (what the bible, the plan and earlier facts name: objects,
/// places, devices). Which of them are
/// catchphrases rather than things the story names is for the continuity
/// check to say. `{phrase, thisChapter, recentChapters}` each.
pub fn catchphrase_candidates(
    history: &[String],
    body: &str,
    names: &[&str],
    story_text: &str,
) -> Vec<Value> {
    let mut found = BTreeMap::<String, (usize, usize, usize)>::new();
    for (phrase, here, earlier) in repeated_han_phrases(history, body, 1, |phrase| {
        phrase.starts_with(is_grammar_edge)
            || phrase.ends_with(is_grammar_edge)
            || names.iter().any(|name| phrase.contains(name))
            || story_text.contains(phrase)
    }) {
        let total = here + earlier.iter().sum::<usize>();
        let chapters = 1 + earlier.iter().filter(|count| **count > 0).count();
        // RP-1: a phrase used once a chapter counts too.
        if chapters >= MIN_CATCHPHRASE_SPREAD {
            found.insert(phrase, (here, total - here, chapters));
        }
    }
    let mut candidates = found
        .iter()
        .filter(|(phrase, (_, recent, _))| {
            !found.iter().any(|(longer, (_, longer_recent, _))| {
                longer.len() > phrase.len()
                    && longer.contains(phrase.as_str())
                    && longer_recent >= recent
            })
        })
        .collect::<Vec<_>>();
    // Longer phrases before common three-character ones (点点头) of the same
    // spread, so those never crowd out a real catchphrase.
    candidates.sort_by_key(|(phrase, (here, recent, chapters))| {
        std::cmp::Reverse((*chapters, phrase.chars().count(), here + recent))
    });
    candidates
        .into_iter()
        .take(MAX_CATCHPHRASE_CANDIDATES)
        .map(|(phrase, (here, recent, chapters))| {
            json!({"phrase":phrase,"thisChapter":here,"recentChapters":recent,"chapters":chapters})
        })
        .collect()
}

/// RP-1: how many recent chapters' endings, and how much of each ending,
/// a chapter's ending is compared with.
const ENDING_WINDOW: usize = 3;
const ENDING_COMPARED: usize = 200;

fn ending(body: &str) -> String {
    let count = body.chars().count();
    body.chars()
        .skip(count.saturating_sub(ENDING_COMPARED))
        .collect()
}

/// Whether at least `tenths` in 10 of the telling pairs of the shorter of
/// `a` and `b` are also in the other.
pub(crate) fn pairs_overlap(
    a: &BTreeSet<(char, char)>,
    b: &BTreeSet<(char, char)>,
    tenths: usize,
) -> bool {
    let shorter = a.len().min(b.len());
    shorter > 0 && a.intersection(b).count() * 10 >= shorter * tenths
}

/// RP-1 (real runs 13-15): a rewrite finding on the last sentence when the
/// chapter closes much like one of the latest chapters (`bodies` newest
/// first): at least 3 in 10 telling pairs of the shorter ending also in the
/// other.
pub fn ending_repetition_findings(bodies: &[String], body: &str) -> Vec<Value> {
    let here = telling_pairs(&ending(body));
    let Some(back) = bodies
        .iter()
        .take(ENDING_WINDOW)
        .position(|earlier| pairs_overlap(&here, &telling_pairs(&ending(earlier)), 3))
    else {
        return Vec::new();
    };
    let spans = sentence_spans(body);
    spans
        .len()
        .checked_sub(1)
        .and_then(|last| unique_quote_ending_at(body, &spans, last))
        .map(|quote| {
            rule_finding(
                "ending_repetition",
                "MEDIUM",
                quote,
                format!("章末收尾和往前数第 {} 章的收尾几乎一样", back + 1),
                "换一个动作、物件和画面收尾，章末钩子的事实不变",
            )
        })
        .into_iter()
        .collect()
}

/// Batch 37: a paragraph that is only an ordinal ("第二次。") is generation
/// residue, not prose; the reader sees the counter instead of the story.
pub fn ordinal_residue_findings(body: &str) -> Vec<Value> {
    const ORDINAL_CHARS: &str = "零一二三四五六七八九十百两";
    body.split('\n')
        .map(str::trim)
        .filter(|paragraph| {
            let text = paragraph.trim_end_matches(['。', '！', '？', '…', ' ']);
            let Some(rest) = text.strip_prefix('第') else {
                return false;
            };
            let Some(rest) = rest
                .strip_suffix('次')
                .or_else(|| rest.strip_suffix('回'))
                .or_else(|| rest.strip_suffix('遍'))
            else {
                return false;
            };
            !rest.is_empty()
                && (rest.chars().all(|c| ORDINAL_CHARS.contains(c))
                    || rest.chars().all(|c| c.is_ascii_digit() || ('０'..='９').contains(&c)))
        })
        .take(2)
        .map(|paragraph| {
            rule_finding(
                "ordinal_residue",
                "MEDIUM",
                paragraph.trim(),
                "这一行只有一个次序词，像是生成过程留下的计数残渣".into(),
                "删掉这一行，或把它并回上一段，把第几次写进具体动作里",
            )
        })
        .collect()
}

/// Batch 37: chapters in a row closed on a simile ("……像有人替他把门关好了").
/// The images differ, so the sentence-level ending check misses the template.
pub fn template_ending_findings(prior_bodies: &[String], body: &str) -> Vec<Value> {
    const TEMPLATE_ENDING_WINDOW: usize = 5;
    const TEMPLATE_ENDING_MIN: usize = 3;
    let spans = sentence_spans(body);
    let Some(&(start, end)) = spans.last() else {
        return Vec::new();
    };
    let closing = &body[start..end];
    if !closing.contains('像') || closing.chars().count() > 60 {
        return Vec::new();
    }
    let window = prior_bodies.len().min(TEMPLATE_ENDING_WINDOW);
    let earlier = prior_bodies
        .iter()
        .take(TEMPLATE_ENDING_WINDOW)
        .filter(|prior| {
            sentence_spans(prior)
                .last()
                .is_some_and(|&(start, end)| prior[start..end].contains('像'))
        })
        .count();
    if earlier < TEMPLATE_ENDING_MIN {
        return Vec::new();
    }
    vec![rule_finding(
        "template_ending",
        "MEDIUM",
        closing,
        format!("最近 {window} 章里有 {earlier} 章用带「像」的比喻句收尾，这一章又是同一种收法"),
        "换一个收尾方式：用一个动作、物件或一句对白停住，不要再用比喻句作结",
    )]
}

/// QC-1.4: each sentence using one of `catchphrases` after the chapter's
/// first use of it, for the rewrite to word differently.
pub fn catchphrase_findings(catchphrases: &[String], body: &str) -> Vec<Value> {
    let allowances = catchphrases
        .iter()
        .map(|phrase| {
            (
                phrase.clone(),
                1,
                format!("「{phrase}」是这几章反复出现的口头禅，本章已经用过一次"),
            )
        })
        .collect::<Vec<_>>();
    excess_use_findings(
        &allowances,
        body,
        "catchphrase",
        "换一种说法写这句，或删掉这个词，意思和信息不变",
    )
    .into_iter()
    .flatten()
    .collect()
}

/// The distinct runs of 3 to 6 Chinese characters `body` uses at least
/// `min_here` times that `skip` does not refuse, each with its count in `body` and in
/// each of the recent chapters of `history` (newest first).
fn repeated_han_phrases(
    history: &[String],
    body: &str,
    min_here: usize,
    skip: impl Fn(&str) -> bool,
) -> Vec<(String, usize, Vec<usize>)> {
    let chars = body.chars().collect::<Vec<_>>();
    let mut seen = BTreeSet::new();
    let mut phrases = Vec::new();
    for size in 3..=6 {
        for window in chars.windows(size) {
            if !window.iter().all(|c| is_han(*c)) {
                continue;
            }
            let phrase = window.iter().collect::<String>();
            if !seen.insert(phrase.clone()) || skip(&phrase) {
                continue;
            }
            let here = body.matches(phrase.as_str()).count();
            if here < min_here {
                continue;
            }
            let earlier = history
                .iter()
                .take(CATCHPHRASE_WINDOW)
                .map(|text| text.matches(phrase.as_str()).count())
                .collect();
            phrases.push((phrase, here, earlier));
        }
    }
    phrases
}

/// For each `(phrase, allowed, problem)`, a finding on each sentence of
/// `body` using the phrase past its first `allowed` uses, one finding a
/// sentence across all phrases; the findings of each phrase in order.
fn excess_use_findings(
    allowances: &[(String, usize, String)],
    body: &str,
    code: &str,
    fix: &str,
) -> Vec<Vec<Value>> {
    let spans = sentence_spans(body);
    let mut flagged = BTreeSet::new();
    allowances
        .iter()
        .map(|(phrase, allowed, problem)| {
            let mut uses = 0;
            let mut findings = Vec::new();
            for (index, &(start, end)) in spans.iter().enumerate() {
                if !body[start..end].contains(phrase.as_str()) {
                    continue;
                }
                uses += 1;
                if uses <= *allowed || !flagged.insert(index) {
                    continue;
                }
                if let Some(quote) = unique_quote_ending_at(body, &spans, index) {
                    findings.push(rule_finding(code, "MEDIUM", quote, problem.clone(), fix));
                }
            }
            findings
        })
        .collect()
}

/// QC-1.5: a rewrite finding for each sentence the continuity check found
/// contradicting an earlier chapter (`{sentence, chapter, established,
/// conflict}`, `sentence` an index of `sentence_spans`).
pub fn contradiction_findings(contradictions: &[Value], body: &str) -> Vec<Value> {
    let spans = sentence_spans(body);
    contradictions
        .iter()
        .filter_map(|item| {
            let index = usize::try_from(item["sentence"].as_u64()?).ok()?;
            if index >= spans.len() {
                return None;
            }
            Some(rule_finding(
                "continuity_contradiction",
                "HIGH",
                unique_quote_ending_at(body, &spans, index)?,
                format!(
                    "和第 {} 章：{} 矛盾（{}）",
                    item["chapter"],
                    item["established"].as_str().unwrap_or(""),
                    item["conflict"].as_str().unwrap_or("")
                ),
                "改写这句，让它和前文一致；如果情况确实变了，写出变化的原因",
            ))
        })
        .collect()
}

/// Places a plan can leave an object that the object does not travel in.
const FIXED_PLACE_MARKERS: [&str; 6] = ["仍留在", "留在", "放在", "收在", "锁在", "搁在"];
/// A place the character carries with them: using the object elsewhere is
/// not a contradiction.
const CARRIED_PLACE_MARKERS: [&str; 9] = ["包", "袋", "兜", "口袋", "怀", "手", "身", "衣", "裤"];
/// What the prose does with an object. Merely mentioning it is not use.
const OBJECT_USE_MARKERS: [&str; 15] = [
    "拿起", "端起", "摸出", "拿出", "取出", "握着", "攥着", "放进", "收进", "放在", "搁在", "扣回",
    "倒进", "喝", "带着",
];

/// Batch 12: the plan's chapter-end situation can say where a fixed object
/// stays ("陶瓷杯仍留在B区库房抽屉内"). When the prose uses that object and
/// never touches that place again, the object is in two places at once.
pub fn planned_object_state_findings(plan: &Value, body: &str) -> Vec<Value> {
    let after = plan
        .pointer("/craft/situationChange/after")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let mut findings = Vec::new();
    for (object, location) in planned_placements(after) {
        if CARRIED_PLACE_MARKERS
            .iter()
            .any(|marker| location.contains(marker))
        {
            continue;
        }
        let Some(quote) = body_uses_object_away_from(body, &object, &location) else {
            continue;
        };
        findings.push(rule_finding(
            "planned_object_state_conflict",
            "HIGH",
            &quote,
            format!(
                "计划里「{object}」章末仍在「{location}」，正文却在别处用它，全章没有回到那里取出它"
            ),
            "改写用它的这句：先写清怎么从原处取出，或让它留在原处；确实换了地方就写出转移动作",
        ));
    }
    findings
}

/// The object states a plan's situation text declares, as object and place.
fn planned_placements(text: &str) -> Vec<(String, String)> {
    let mut placements = Vec::new();
    for clause in text.split(['，', '。', '；', '！', '？', '\n']) {
        let Some((marker, at)) = FIXED_PLACE_MARKERS
            .iter()
            .filter_map(|marker| clause.find(marker).map(|at| (*marker, at)))
            .min_by_key(|(_, at)| *at)
        else {
            continue;
        };
        let before = &clause[..at];
        let after = &clause[at + marker.len()..];
        let object = before
            .rsplit(['把', '将', '被', '的'])
            .next()
            .unwrap_or(before)
            .trim()
            .trim_start_matches(['了', '仍'])
            .to_owned();
        let location = after
            .trim()
            .trim_end_matches(['内', '里', '中', '上', '下'])
            .trim()
            .to_owned();
        if object.is_empty()
            || object.chars().count() > 8
            || location.is_empty()
            || location.chars().count() > 20
            || !object.chars().all(is_han)
        {
            continue;
        }
        placements.push((object, location));
    }
    placements
}

/// The first sentence of `body` that uses `object` while the body never
/// reaches `location` again.
fn body_uses_object_away_from(body: &str, object: &str, location: &str) -> Option<String> {
    if body_reaches_place(body, location) {
        return None;
    }
    sentence_spans(body).into_iter().find_map(|(start, end)| {
        let sentence = body[start..end].trim();
        (object_is_named(object, sentence)
            && OBJECT_USE_MARKERS
                .iter()
                .any(|marker| sentence.contains(marker)))
        .then(|| sentence.to_owned())
    })
}

/// Whether the body names the place again, by any two-character run of its
/// name ("B区库房抽屉" is reached by "库房" or "抽屉").
fn body_reaches_place(body: &str, location: &str) -> bool {
    let chars = location.chars().collect::<Vec<_>>();
    chars
        .windows(2)
        .map(|pair| pair.iter().collect::<String>())
        .filter(|pair| pair.chars().all(is_han))
        .any(|pair| body.contains(&pair))
}

/// Whether a sentence names the object, allowing the everyday short form
/// ("杯子" for 陶瓷杯, "盒子" for 胶片盒).
fn object_is_named(object: &str, sentence: &str) -> bool {
    if sentence.contains(object) {
        return true;
    }
    object
        .chars()
        .last()
        .is_some_and(|last| "杯盒瓶罐刀".contains(last) && sentence.contains(&format!("{last}子")))
}

/// Batch 14: a year that is also the last segment of a coded identifier in
/// the bible ("B-12-1987" is an ID tail, not a year) must not be written as a
/// year of a person or an event, and a countdown must end at the deadline it
/// is counting to.
pub fn number_time_findings(bible: &str, plan: &Value, body: &str) -> Vec<Value> {
    let coded = coded_identifier_years(&format!("{bible}{}", plan["craft"]));
    let mut findings = Vec::new();
    let spans = sentence_spans(body);
    for &(start, end) in &spans {
        let sentence = body[start..end].trim();
        if sentence.is_empty() {
            continue;
        }
        if let Some(year) = year_claimed_in(sentence) {
            if coded.contains(&year)
                && ["岁", "出生", "操作", "最后", "时间", "记录"]
                    .iter()
                    .any(|marker| sentence.contains(marker))
                && !sentence.contains("编号")
                && !sentence.contains("尾号")
            {
                findings.push(rule_finding(
                    "identifier_year_misuse",
                    "MEDIUM",
                    sentence,
                    format!("「{year}」在设定里是编号的一部分，不是年份"),
                    "改掉这句里的年份；如果指的是编号，写成编号而不是年份",
                ));
            }
        }
    }
    if let Some((quote, mismatch)) = countdown_mismatch(body) {
        if mismatch > 60 {
            findings.push(rule_finding(
                "countdown_deadline_mismatch",
                "MEDIUM",
                &quote,
                "倒计时加在当前时刻之后，落不到本章说的截止时刻".into(),
                "改倒计时或截止时刻，让两者对得上",
            ));
        }
    }
    if let Some(quote) = elapsed_deadline_countdown(body, &spans) {
        findings.push(rule_finding(
            "countdown_deadline_mismatch",
            "MEDIUM",
            &quote,
            "场景已过当晚截止点，正文仍对原期限倒数，也没有交代延期或另设期限".into(),
            "确认原期限已过，删除仍未到期的倒数；若是新倒计时，先写出对应的新通知与明确期限",
        ));
    }
    findings
}

/// Batch 38: the chapter restates an established count with another number
/// ("默念八个字" becoming "默念十个字"). The shared two-character context and
/// the same unit keep this from matching an unrelated count; it only feeds
/// the rewrite, never blocks the chapter.
pub fn established_count_findings(prior_bodies: &[String], body: &str) -> Vec<Value> {
    const MAX: usize = 2;
    let established = crate::advisory_diagnostics::established_count_facts(prior_bodies);
    if established.is_empty() {
        return Vec::new();
    }
    let mut findings = Vec::new();
    let mut reported: Vec<String> = Vec::new();
    for (start, end) in sentence_spans(body) {
        let sentence = body[start..end].trim();
        if sentence.is_empty() {
            continue;
        }
        for (value, _number, unit, context) in crate::advisory_diagnostics::count_phrases(sentence)
        {
            // Ordinals ("第一次") and per-action repetition counts ("看了一遍")
            // describe different occurrences of an action, not a fixed fact
            // about the world; only counted quantities are compared.
            if unit == "次" || unit == "遍" || value.starts_with('第') {
                continue;
            }
            let Some(prior) = established.iter().find(|item| {
                item["unit"].as_str() == Some(unit.as_str())
                    && item["context"].as_str() == Some(context.as_str())
                    && item["value"].as_str() != Some(value.as_str())
            }) else {
                continue;
            };
            if reported.contains(&value) {
                continue;
            }
            let prior_value = prior["value"].as_str().unwrap_or_default().to_owned();
            reported.push(value.clone());
            findings.push(rule_finding(
                "established_count_changed",
                "MEDIUM",
                sentence,
                format!("前文已经写定「{prior_value}」，这里写成了「{value}」"),
                "沿用前文的数量；如果数量确实变了，写清是什么让数量改变",
            ));
            if findings.len() >= MAX {
                return findings;
            }
        }
    }
    findings
}

/// Batch 38: the chapter states an absolute date differently from a
/// committed chapter that describes it with the same preceding words. The
/// shared context keeps two unrelated dates apart; it only feeds the
/// rewrite.
pub fn established_date_findings(prior_bodies: &[String], body: &str) -> Vec<Value> {
    const MAX: usize = 2;
    let established = crate::advisory_diagnostics::established_date_facts(prior_bodies);
    if established.is_empty() {
        return Vec::new();
    }
    let mut findings = Vec::new();
    let mut reported: Vec<String> = Vec::new();
    for (start, end) in sentence_spans(body) {
        let sentence = body[start..end].trim();
        if sentence.is_empty() {
            continue;
        }
        for (value, context) in crate::advisory_diagnostics::date_phrases(sentence) {
            let Some(prior) = established.iter().find(|item| {
                item["context"].as_str() == Some(context.as_str())
                    && item["value"].as_str() != Some(value.as_str())
            }) else {
                continue;
            };
            if reported.contains(&value) {
                continue;
            }
            let prior_value = prior["value"].as_str().unwrap_or_default().to_owned();
            reported.push(value.clone());
            findings.push(rule_finding(
                "established_date_changed",
                "MEDIUM",
                sentence,
                format!("前文已经写定日期「{prior_value}」，这里写成了「{value}」"),
                "沿用前文已经写定的日期；如果日期确实不同，写清是另一件事的日期",
            ));
            if findings.len() >= MAX {
                return findings;
            }
        }
    }
    findings
}

/// Batch 38: a count word next to a quotation must match the quotation's
/// own length ("这八个字" naming 「九七年八月」, five characters). Only the
/// count words that sit beside the quote are read; it feeds the rewrite.
pub fn quoted_count_findings(body: &str) -> Vec<Value> {
    const MAX: usize = 2;
    let spans = sentence_spans(body);
    let mut findings = Vec::new();
    let counted = |text: &str| {
        text.chars()
            .filter(|c| !c.is_whitespace() && !is_punctuation(*c))
            .count()
    };
    for (index, (start, end)) in spans.iter().enumerate() {
        let sentence = body[*start..*end].trim();
        if sentence.is_empty() {
            continue;
        }
        let quotes = quote_pairs(sentence);
        // The count word beside one quotation.
        for &(open, close) in &quotes {
            let quoted = &sentence[open + '“'.len_utf8()..close];
            let count = counted(quoted);
            if count < 2 {
                continue;
            }
            let before = sentence[..open].chars().rev().take(12).collect::<String>();
            let after = sentence[close + '”'.len_utf8()..]
                .chars()
                .take(12)
                .collect::<String>();
            let Some(expected) = count_word_in(&before).or_else(|| count_word_in(&after)) else {
                continue;
            };
            if expected == count {
                continue;
            }
            findings.push(rule_finding(
                "quoted_count_mismatch",
                "MEDIUM",
                sentence,
                format!("这里写「{expected}个字」，但引号里是「{quoted}」，共 {count} 个字"),
                "按引号里的实际字数改写计数，或换成不写具体字数的说法",
            ));
            if findings.len() >= MAX {
                return findings;
            }
        }
        // A count that names a list of quotations ("第一块：“癸未冬至”……九个字").
        if !quotes.is_empty() || index == 0 {
            continue;
        }
        let Some(expected) = count_word_in(sentence) else {
            continue;
        };
        let previous = body[spans[index - 1].0..spans[index - 1].1].trim();
        if quote_pairs(previous).is_empty() {
            continue;
        }
        let from = index.saturating_sub(3);
        let mut quoted: Vec<&str> = Vec::new();
        let mut enumerated = false;
        for (span_start, span_end) in &spans[from..index] {
            let part = &body[*span_start..*span_end];
            if part.contains("第一") || part.contains("其一") || part.contains('、') {
                enumerated = true;
            }
            for (open, close) in quote_pairs(part) {
                quoted.push(&part[open + '“'.len_utf8()..close]);
            }
        }
        if !enumerated || !(2..=4).contains(&quoted.len()) {
            continue;
        }
        let total = quoted.iter().map(|part| counted(part)).sum::<usize>();
        if total == expected {
            continue;
        }
        findings.push(rule_finding(
            "quoted_count_mismatch",
            "MEDIUM",
            sentence,
            format!(
                "这里写「{expected}个字」，但前面列出的「{}」共 {total} 个字",
                quoted.join("、")
            ),
            "按引号里的实际字数改写计数，或换成不写具体字数的说法",
        ));
        if findings.len() >= MAX {
            return findings;
        }
    }
    findings
}

fn quote_pairs(text: &str) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    let mut open = None;
    for (index, character) in text.char_indices() {
        if character == '“' {
            open = Some(index);
        } else if character == '”' {
            if let Some(start) = open.take() {
                pairs.push((start, index));
            }
        }
    }
    pairs
}

fn count_word_in(text: &str) -> Option<usize> {
    for (at, _) in text.match_indices("个字") {
        let digits = text[..at]
            .chars()
            .rev()
            .take_while(|c| is_numeral(*c))
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>();
        if let Some(number) = crate::advisory_diagnostics::parse_number(&digits) {
            return Some(number);
        }
    }
    None
}

fn is_punctuation(c: char) -> bool {
    "，。！？；：、“”‘’（）《》〈〉【】…—,.!?;:\"'()[]{}".contains(c)
}

/// Batch 38: the opening paragraph must answer the previous ending's
/// question, sound or action, or make an explicit jump with a time phrase.
/// It only feeds the rewrite; a shared telling pair or any explicit time
/// phrase is enough to leave the chapter alone.
pub fn first_paragraph_findings(prior_ending: &str, body: &str) -> Vec<Value> {
    const OPENING_TRANSITIONS: [&str; 24] = [
        "第二天",
        "第二日",
        "次日",
        "翌日",
        "第三天",
        "第三日",
        "两天后",
        "两日后",
        "三天后",
        "三日后",
        "几天后",
        "数日后",
        "半个月后",
        "一个月后",
        "当晚",
        "深夜",
        "凌晨",
        "清晨",
        "天没亮",
        "天亮前",
        "天亮",
        "黄昏",
        "回到",
        "与此同时",
    ];
    let prior_ending = prior_ending.trim();
    if prior_ending.is_empty() {
        return Vec::new();
    }
    let Some(first) = body
        .split('\n')
        .map(str::trim)
        .find(|paragraph| !paragraph.is_empty())
    else {
        return Vec::new();
    };
    if OPENING_TRANSITIONS
        .iter()
        .any(|phrase| first.contains(phrase))
        || pairs_overlap(&telling_pairs(first), &telling_pairs(prior_ending), 1)
    {
        return Vec::new();
    }
    vec![rule_finding(
        "first_paragraph_ignores_ending",
        "MEDIUM",
        first,
        "第一段既没有回应上一章结尾留下的问题、声音或动作，也没有用明确的时间短语换场".to_string(),
        "让第一段接住上一章结尾，或用“第二天”“三天后”“回到……”这类明确时间短语换场",
    )]
}

/// Batch 39: the permanent features that identify one body — a prosthetic
/// leg, a missing finger, an eye patch. A feature is never a tool: tools are
/// handed between people and would only add noise.
const PERSONAL_FEATURES: [&str; 17] = [
    "假腿", "假肢", "义肢", "木腿", "铁腿", "钢腿", "断指", "断臂", "独臂", "残臂", "瞎眼", "独眼",
    "假眼", "义眼", "眼罩", "铁钩", "钩手",
];
/// A feature named with one of these is being handed over, so the sentence
/// no longer attributes it to the person it mentions.
const FEATURE_TRANSFERS: [&str; 12] = [
    "递给", "交给", "还给", "塞给", "借给", "送给", "转交", "递回", "交回", "接过", "拿走", "夺过",
];
/// Body motions that make a feature the subject of a sentence ("假腿磕在石
/// 阶上"), rather than a detail someone looks at or uses as an object.
const FEATURE_ACTIONS: [&str; 24] = [
    "磕", "碰", "迈", "抬", "站", "走", "蹲", "跪", "踩", "跺", "伸", "弯", "搁", "横", "夹", "撑",
    "颤", "抖", "响", "蹬", "踢", "挪", "拖", "晃",
];

fn bible_person_entries(bible: &Value) -> impl Iterator<Item = &Value> {
    std::iter::once(&bible["protagonist"])
        .chain(std::iter::once(&bible["antagonist"]))
        .chain(bible["cast"].as_array().into_iter().flatten())
}

/// Whether a clause opens with `feature` and then a body motion, so the
/// sentence stages the feature as the body's own: "假腿磕在石阶上".
fn feature_opens_an_action(text: &str, feature: &str) -> bool {
    text.split(['，', ',', '；', ';', '：', ':'])
        .map(str::trim)
        .any(|clause| {
            let Some(rest) = clause.strip_prefix(feature) else {
                return false;
            };
            FEATURE_ACTIONS
                .iter()
                .any(|action| rest.starts_with(*action))
        })
}

/// Batch 39: a permanent personal feature belongs to one person. When a
/// chapter writes it in a sentence naming someone else, or right after
/// someone else leaves — "哑伯已经走了。假腿磕在石阶上" — the feature is
/// attributed to the wrong body. Only owners the bible or committed chapters
/// establish with one clear name are judged; a feature claimed by two people
/// is ambiguous and left alone. It only feeds the rewrite.
pub fn character_prop_findings(prior_bodies: &[String], body: &str, bible: &Value) -> Vec<Value> {
    const MAX: usize = 2;
    let people = bible_people(bible);
    if people.is_empty() {
        return Vec::new();
    }
    let mut owners: Vec<(String, String)> = Vec::new();
    for feature in PERSONAL_FEATURES {
        let mut found: BTreeSet<String> = BTreeSet::new();
        for person in bible_person_entries(bible) {
            let name = person["name"].as_str().unwrap_or_default();
            if name.is_empty() || !people.iter().any(|(known, _)| known == name) {
                continue;
            }
            let mut texts = Vec::new();
            collect_strings(person, &mut texts);
            if texts.iter().any(|text| text.contains(feature)) {
                found.insert(name.to_owned());
            }
        }
        if found.is_empty() {
            for prior in prior_bodies {
                for (start, end) in sentence_spans(prior) {
                    let outside = outside_quotes(&prior[start..end]);
                    if !outside.contains(feature) {
                        continue;
                    }
                    let named = distinct_names(&outside, &people);
                    if named.len() == 1 {
                        found.insert(named[0].0.clone());
                    }
                }
            }
        }
        if found.len() == 1 {
            owners.push((
                feature.to_string(),
                found.into_iter().next().unwrap_or_default(),
            ));
        }
    }
    if owners.is_empty() {
        return Vec::new();
    }
    let mut findings: Vec<Value> = Vec::new();
    for paragraph in body.split('\n') {
        let spans = sentence_spans(paragraph);
        for (index, &(start, end)) in spans.iter().enumerate() {
            let sentence = &paragraph[start..end];
            let outside = outside_quotes(sentence);
            let named = distinct_names(&outside, &people);
            for (feature, owner) in &owners {
                if !outside.contains(feature)
                    || FEATURE_TRANSFERS.iter().any(|verb| outside.contains(*verb))
                {
                    continue;
                }
                let wrong = if named.len() == 1 && &named[0].0 != owner {
                    let wrong = named[0].0.clone();
                    let possessive = format!("{wrong}的{feature}");
                    (outside.contains(&possessive) || feature_opens_an_action(&outside, feature))
                        .then_some(wrong)
                } else if named.is_empty() && feature_opens_an_action(&outside, feature) {
                    index.checked_sub(1).and_then(|previous| {
                        let (from, to) = spans[previous];
                        let earlier =
                            distinct_names(&outside_quotes(&paragraph[from..to]), &people);
                        (earlier.len() == 1 && &earlier[0].0 != owner).then(|| earlier[0].0.clone())
                    })
                } else {
                    None
                };
                let Some(wrong) = wrong else {
                    continue;
                };
                if findings.iter().any(|finding| finding["quote"] == sentence) {
                    continue;
                }
                findings.push(rule_finding(
                    "character_prop_mismatch",
                    "MEDIUM",
                    sentence,
                    format!("前文里「{feature}」是{owner}的，这里紧接在{wrong}之后，读起来成了{wrong}的"),
                    format!("写清是{owner}的{feature}，或把这段动作换回{owner}").as_str(),
                ));
                if findings.len() >= MAX {
                    return findings;
                }
            }
        }
    }
    findings
}

/// Batch 39: a relative time the committed chapters already tied to a
/// concrete word, restated with another year count ("十年前那个雨夜" becoming
/// "三十年前那个雨夜"). The shared context keeps unrelated times apart; it
/// only feeds the rewrite.
pub fn relative_time_findings(prior_bodies: &[String], body: &str) -> Vec<Value> {
    const MAX: usize = 2;
    let established = crate::advisory_diagnostics::relative_time_facts(prior_bodies);
    let mut findings: Vec<Value> = Vec::new();
    let mut reported: Vec<String> = Vec::new();
    let mut local: Vec<(String, String)> = Vec::new();
    for (start, end) in sentence_spans(body) {
        let sentence = body[start..end].trim();
        if sentence.is_empty() {
            continue;
        }
        for (value, contexts) in crate::advisory_diagnostics::relative_time_phrases(sentence) {
            let mut conflict: Option<(String, &'static str, String)> = None;
            for context in &contexts {
                if let Some(fact) = established.iter().find(|fact| {
                    fact["context"].as_str() == Some(context.as_str())
                        && fact["value"].as_str() != Some(value.as_str())
                }) {
                    conflict = Some((
                        fact["value"].as_str().unwrap_or_default().to_owned(),
                        "前文",
                        context.clone(),
                    ));
                    break;
                }
                if let Some((_, earlier)) = local
                    .iter()
                    .find(|(known, earlier)| known == context && earlier != &value)
                {
                    conflict = Some((earlier.clone(), "本章前面", context.clone()));
                    break;
                }
            }
            for context in contexts {
                if !local.iter().any(|(known, _)| known == &context) {
                    local.push((context, value.clone()));
                }
            }
            let Some((previous, source, context)) = conflict else {
                continue;
            };
            if reported.contains(&value) {
                continue;
            }
            reported.push(value.clone());
            findings.push(rule_finding(
                "relative_time_changed",
                "MEDIUM",
                sentence,
                format!("{source}把「{context}」写成「{previous}」，这里改成了「{value}」"),
                "沿用一个年数；如果确是另一件事，写清它换了一个具体的参照物",
            ));
            if findings.len() >= MAX {
                return findings;
            }
        }
    }
    findings
}

/// Batch 39: one address written two ways across the book ("师父/师傅"). The
/// variant the committed chapters use is the book's; a chapter that switches
/// to the other one is sent to the rewrite.
pub fn honorific_variant_findings(prior_bodies: &[String], body: &str) -> Vec<Value> {
    const MAX: usize = 2;
    const PAIRS: [(&str, &str); 1] = [("师父", "师傅")];
    let mut findings: Vec<Value> = Vec::new();
    for (first, second) in PAIRS {
        let prior_first = prior_bodies
            .iter()
            .map(|text| text.matches(first).count())
            .sum::<usize>();
        let prior_second = prior_bodies
            .iter()
            .map(|text| text.matches(second).count())
            .sum::<usize>();
        let current_first = body.matches(first).count();
        let current_second = body.matches(second).count();
        let total_first = prior_first + current_first;
        let total_second = prior_second + current_second;
        let (dominant, minority, dominant_total, minority_current, prior_dominant) =
            if total_first >= total_second {
                (
                    first,
                    second,
                    total_first,
                    current_second,
                    prior_first >= prior_second,
                )
            } else {
                (
                    second,
                    first,
                    total_second,
                    current_first,
                    prior_second >= prior_first,
                )
            };
        if minority_current == 0 {
            continue;
        }
        let minority_total = total_first + total_second - dominant_total;
        if dominant_total < 2 || dominant_total < 2 * minority_total || !prior_dominant {
            continue;
        }
        for (start, end) in sentence_spans(body) {
            let sentence = body[start..end].trim();
            if sentence.is_empty() || !sentence.contains(minority) {
                continue;
            }
            if findings.iter().any(|finding| finding["quote"] == sentence) {
                continue;
            }
            findings.push(rule_finding(
                "honorific_variant",
                "MEDIUM",
                sentence,
                format!("这本书一直写「{dominant}」，这一句写成了「{minority}」"),
                format!("统一成「{dominant}」").as_str(),
            ));
            if findings.len() >= MAX {
                return findings;
            }
        }
    }
    findings
}

/// The verbs that mark a countable event next to the object an ordinal names
/// ("烧第三回香", "抄第二遍经").
const ORDINAL_VERBS: [char; 19] = [
    '烧', '燃', '点', '焚', '上', '敬', '续', '插', '供', '添', '引', '抄', '写', '念', '诵', '读',
    '敲', '推', '撬',
];
/// A function word after a verb is not the object of a countable event.
const ORDINAL_OBJECT_STOPS: [char; 20] = [
    '来', '去', '了', '着', '过', '的', '地', '得', '到', '在', '上', '下', '里', '中', '他', '她',
    '它', '我', '你', '人',
];

/// The ordinals that name a countable event in one sentence, as
/// `(ordinal, object, verb)`. Only "V第N回O" and "第N次VO" are read, so a
/// recitation count followed by punctuation ("第三遍，") is not an event.
fn ordinal_actions(sentence: &str) -> Vec<(usize, String, char)> {
    let chars = sentence.chars().collect::<Vec<_>>();
    let mut found = Vec::new();
    for (index, character) in chars.iter().enumerate() {
        if *character != '第' {
            continue;
        }
        let mut end = index + 1;
        while end < chars.len() && is_numeral(chars[end]) {
            end += 1;
        }
        if end == index + 1 {
            continue;
        }
        let Some(classifier) = chars.get(end).copied() else {
            continue;
        };
        if !"次回遍趟".contains(classifier) {
            continue;
        }
        let number = chars[index + 1..end].iter().collect::<String>();
        let Some(ordinal) = crate::advisory_diagnostics::parse_number(&number) else {
            continue;
        };
        if ordinal <= 1 {
            continue;
        }
        let after = end + 1;
        let (verb, object_start) = if index > 0 && ORDINAL_VERBS.contains(&chars[index - 1]) {
            (chars[index - 1], after)
        } else if chars
            .get(after)
            .is_some_and(|character| ORDINAL_VERBS.contains(character))
        {
            (chars[after], after + 1)
        } else {
            continue;
        };
        let object = chars[object_start..]
            .iter()
            .take_while(|character| is_han(**character))
            .take(2)
            .collect::<String>();
        if object.is_empty()
            || ORDINAL_OBJECT_STOPS.contains(&object.chars().next().unwrap_or_default())
        {
            continue;
        }
        found.push((ordinal, object, verb));
    }
    found
}

/// How many clauses in `texts` stage the event `verb` + `object`.
fn count_action_clauses(texts: &[String], verb: char, object: &str) -> usize {
    let mut count = 0;
    for text in texts {
        for sentence in sentences(text) {
            for clause in sentence.split([
                '，', '。', '；', '！', '？', '、', '：', ',', ';', ':', '!', '?',
            ]) {
                if clause.contains(verb) && clause.contains(object) {
                    count += 1;
                }
            }
        }
    }
    count
}

/// Batch 39: an ordinal that understates how often the chapter and the
/// committed chapters already staged the same event — "你等我烧第三回香"
/// after the incense has burned more than three times. One extra mention is
/// tolerated because "烧剩的香" is a state, not another burn. It only feeds
/// the rewrite.
pub fn ordinal_drift_findings(prior_bodies: &[String], body: &str) -> Vec<Value> {
    const MAX: usize = 2;
    let mut texts = prior_bodies.to_vec();
    texts.push(body.to_owned());
    let mut findings: Vec<Value> = Vec::new();
    let mut reported: Vec<(usize, String, char)> = Vec::new();
    for (start, end) in sentence_spans(body) {
        let sentence = body[start..end].trim();
        if sentence.is_empty() {
            continue;
        }
        for (ordinal, object, verb) in ordinal_actions(sentence) {
            if reported.contains(&(ordinal, object.clone(), verb)) {
                continue;
            }
            let actual = count_action_clauses(&texts, verb, &object);
            if actual <= ordinal + 1 {
                continue;
            }
            reported.push((ordinal, object.clone(), verb));
            findings.push(rule_finding(
                "ordinal_drift",
                "MEDIUM",
                sentence,
                format!("这里写第{ordinal}回「{verb}{object}」，但前后文已经写到 {actual} 次"),
                "按实际发生的次数改写序数，或删掉序数只写这一次动作",
            ));
            if findings.len() >= MAX {
                return findings;
            }
        }
    }
    findings
}

/// Batch 40: the perception verbs a viewpoint sentence opens with. A
/// sentence that starts with the other gender's pronoun and one of these
/// verbs has switched into another person's head mid-paragraph.
const VIEWPOINT_VERBS: [&str; 11] = [
    "记得",
    "想起",
    "知道",
    "看见",
    "听见",
    "觉得",
    "明白",
    "认得",
    "猜到",
    "感到",
    "意识到",
];

/// Batch 40: a paragraph is in the viewpoint of the first person it names.
/// A later sentence that opens with the other pronoun and a perception verb,
/// and names that other person only after the pronoun ("她记得……柳穗还咳了
/// 两声"), has slipped into that person's head without a scene change. It only
/// feeds the rewrite.
pub fn pov_pronoun_findings(bible: &Value, body: &str) -> Vec<Value> {
    const MAX: usize = 2;
    let people = bible_people(bible);
    if people.is_empty() {
        return Vec::new();
    }
    let mut findings: Vec<Value> = Vec::new();
    for paragraph in body.split('\n') {
        let spans = sentence_spans(paragraph);
        let Some(lead) = spans.iter().find_map(|&(start, end)| {
            distinct_names(&outside_quotes(&paragraph[start..end]), &people)
                .into_iter()
                .next()
        }) else {
            continue;
        };
        for (index, &(start, end)) in spans.iter().enumerate() {
            if index == 0 || findings.len() >= MAX {
                continue;
            }
            let sentence = paragraph[start..end].trim();
            let outside = outside_quotes(sentence);
            let chars = outside.chars().collect::<Vec<_>>();
            let Some(&pronoun) = chars.first() else {
                continue;
            };
            if !matches!(pronoun, '他' | '她') || pronoun == lead.1 {
                continue;
            }
            let tail = chars[1..].iter().collect::<String>();
            let Some(verb) = VIEWPOINT_VERBS.iter().find(|verb| tail.starts_with(**verb)) else {
                continue;
            };
            // A person of that gender already named in the paragraph is a
            // legitimate referent; the slip is when the name only comes later.
            let earlier = spans[..index]
                .iter()
                .map(|&(from, to)| outside_quotes(&paragraph[from..to]))
                .collect::<String>();
            if distinct_names(&earlier, &people)
                .iter()
                .any(|(_, gender)| *gender == pronoun)
            {
                continue;
            }
            let Some((name, _)) = distinct_names(&outside, &people)
                .into_iter()
                .find(|(_, gender)| *gender == pronoun)
            else {
                continue;
            };
            if findings
                .iter()
                .any(|finding| finding["quote"].as_str() == Some(sentence))
            {
                continue;
            }
            findings.push(rule_finding(
                "pov_pronoun_shift",
                "MEDIUM",
                sentence,
                format!(
                    "这一段先写{}，这一句却用「{pronoun}{verb}」写{name}的感知，视角从{}跳到了{name}",
                    lead.0, lead.0
                ),
                format!(
                    "若仍是{}的视角，改成「{}{verb}」或直接写{}；若确实换视角，另起一段写清",
                    lead.0, lead.1, lead.0
                )
                .as_str(),
            ));
        }
    }
    findings
}

/// The martial-school addresses that name a specific person. A book-time
/// first use with nobody named beside it is a dangling address.
const ADDRESS_TERMS: [&str; 10] = [
    "师叔", "师伯", "师姑", "师祖", "师娘", "师母", "师兄", "师姐", "师弟", "师妹",
];

/// Batch 40: an address that neither the bible nor a committed chapter has
/// introduced, in a sentence that names nobody, is sent to the rewrite so the
/// speaker either names the person or drops the address. It only feeds the
/// rewrite.
pub fn dangling_address_findings(bible: &Value, prior_bodies: &[String], body: &str) -> Vec<Value> {
    const MAX: usize = 2;
    let mut bible_texts = Vec::new();
    collect_strings(bible, &mut bible_texts);
    let prior_text = prior_bodies.join("\n");
    let established = ADDRESS_TERMS
        .iter()
        .copied()
        .filter(|term| {
            bible_texts.iter().any(|text| text.contains(term)) || prior_text.contains(term)
        })
        .collect::<Vec<_>>();
    let names = bible_names(bible);
    let mut findings: Vec<Value> = Vec::new();
    let mut offset = 0usize;
    for paragraph in body.split('\n') {
        let spans = sentence_spans(paragraph);
        // A name in an earlier sentence of the same paragraph binds the
        // address; "沈砚。守阁人，他师兄。" is bound, while a paragraph that
        // opens with the address and no name is not.
        let mut context = String::new();
        for &(start, end) in &spans {
            let sentence = paragraph[start..end].trim();
            context.push_str(sentence);
            if sentence.is_empty() {
                continue;
            }
            for term in ADDRESS_TERMS {
                if !sentence.contains(term) || established.contains(&term) {
                    continue;
                }
                // The chapter has already used the address.
                if body[..offset + start].contains(term) {
                    continue;
                }
                if names.iter().any(|name| context.contains(name.as_str())) {
                    continue;
                }
                if findings
                    .iter()
                    .any(|finding| finding["quote"].as_str() == Some(sentence))
                {
                    continue;
                }
                findings.push(rule_finding(
                    "dangling_address_term",
                    "MEDIUM",
                    sentence,
                    format!("本章第一次出现「{term}」，设定和前文都没有这个人，句子里也没写是谁"),
                    format!("写出{term}的名字，或删掉这个称呼").as_str(),
                ));
                break;
            }
            if findings.len() >= MAX {
                return findings;
            }
        }
        offset += paragraph.len() + 1;
    }
    findings
}

/// Every name the story bible gives, regardless of whether it has a gender.
fn bible_names(bible: &Value) -> Vec<String> {
    std::iter::once(&bible["protagonist"])
        .chain(std::iter::once(&bible["antagonist"]))
        .chain(bible["cast"].as_array().into_iter().flatten())
        .filter_map(|person| person["name"].as_str().map(ToOwned::to_owned))
        .filter(|name| !name.is_empty())
        .collect()
}

/// Measure words a "last one" is counted with.
const LAST_MEASURES: [char; 10] = ['块', '颗', '件', '张', '瓶', '包', '根', '枚', '支', '盒'];

/// The object a sentence calls the last one ("最后一块蜜饯", "蜜饯只剩最后
/// 一块").
fn last_item_objects(sentence: &str) -> Vec<String> {
    let chars = sentence.chars().collect::<Vec<_>>();
    let mut objects = Vec::new();
    for (at, _) in sentence.match_indices("最后") {
        let index = sentence[..at].chars().count();
        if chars.get(index + 2) != Some(&'一')
            || !chars
                .get(index + 3)
                .is_some_and(|measure| LAST_MEASURES.contains(measure))
        {
            continue;
        }
        let object = chars[index + 4..]
            .iter()
            .take_while(|character| is_han(**character))
            .take(4)
            .collect::<String>();
        if !object.is_empty() {
            objects.push(object);
        }
    }
    for (at, _) in sentence.match_indices("只剩") {
        let before = sentence[..at].chars().rev().collect::<String>();
        let object = before
            .chars()
            .take_while(|character| is_han(*character))
            .take(4)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>();
        let object = object
            .trim_start_matches(['也', '还', '就', '都', '又', '只', '已', '早'])
            .to_owned();
        if !object.is_empty() {
            objects.push(object);
        }
    }
    objects
}

/// Batch 40: an object a committed chapter already gave as the last one is
/// not given again as the last one. "最后一块蜜饯" in chapters 2 and 4, then
/// "蜜饯只剩最后一块" in chapter 6, is one supply described three times. It
/// only feeds the rewrite.
pub fn last_item_findings(prior_bodies: &[String], body: &str) -> Vec<Value> {
    const MAX: usize = 2;
    let mut given: BTreeSet<String> = BTreeSet::new();
    for prior in prior_bodies {
        for sentence in sentences(prior) {
            given.extend(last_item_objects(&sentence));
        }
    }
    if given.is_empty() {
        return Vec::new();
    }
    let mut findings: Vec<Value> = Vec::new();
    let mut reported: BTreeSet<String> = BTreeSet::new();
    for (start, end) in sentence_spans(body) {
        let sentence = body[start..end].trim();
        if sentence.is_empty() || sentence.contains("不是") || sentence.contains("并非") {
            continue;
        }
        for object in last_item_objects(sentence) {
            if !given.contains(&object) || reported.contains(&object) {
                continue;
            }
            reported.insert(object.clone());
            findings.push(rule_finding(
                "last_item_restated",
                "MEDIUM",
                sentence,
                format!("前文已经给过最后一块{object}，这一章又写最后一块{object}"),
                format!("按前文的数量改：写清是不是另拿了一块{object}、或者把这一次的“最后”去掉")
                    .as_str(),
            ));
            if findings.len() >= MAX {
                return findings;
            }
        }
    }
    findings
}

/// Batch 40: the characters compared for reuse: Han and ASCII letters or
/// digits, with punctuation and whitespace dropped.
fn reuse_chars(text: &str) -> Vec<char> {
    text.chars()
        .filter(|character| is_han(*character) || character.is_ascii_alphanumeric())
        .collect()
}

/// The maximal runs of `current` that also appear in `prior`, as
/// `(start, length)` in normalized characters. A run reaches at least
/// `window` characters.
fn shared_runs(prior: &[char], current: &[char], window: usize) -> Vec<(usize, usize)> {
    if prior.len() < window || current.len() < window {
        return Vec::new();
    }
    let mut known = HashSet::new();
    for start in 0..=prior.len() - window {
        known.insert(prior[start..start + window].to_vec());
    }
    let mut matched = vec![false; current.len() - window + 1];
    for (start, slot) in matched.iter_mut().enumerate() {
        *slot = known.contains(&current[start..start + window]);
    }
    let mut runs = Vec::new();
    let mut index = 0;
    while index < matched.len() {
        if !matched[index] {
            index += 1;
            continue;
        }
        let start = index;
        while index + 1 < matched.len() && matched[index + 1] {
            index += 1;
        }
        runs.push((start, index - start + window));
        index += 1;
    }
    runs
}

/// The first sentence of `body` that contains the opening of `run`, so a
/// finding quotes a passage the rewrite can locate.
fn quote_containing(body: &str, run: &str) -> Option<String> {
    let needle = run.chars().take(8).collect::<String>();
    sentence_spans(body).into_iter().find_map(|(start, end)| {
        let sentence = body[start..end].trim();
        (!sentence.is_empty()
            && reuse_chars(sentence)
                .iter()
                .collect::<String>()
                .contains(&needle))
        .then(|| sentence.to_owned())
    })
}

/// Batch 40: a clause of twelve or more characters the recent chapters
/// already wrote word for word. The whole-sentence check misses a repeated
/// action whose sentences differ by a word ("把自己的手腕递过来，并在他掌
/// 边……节奏渐渐合到一处" / "……节奏合在一处"). It only feeds the rewrite.
pub fn clause_reuse_findings(prior_bodies: &[String], body: &str) -> Vec<Value> {
    const WINDOW: usize = 12;
    const MAX: usize = 2;
    let current = reuse_chars(body);
    let mut findings: Vec<Value> = Vec::new();
    let mut reported: BTreeSet<String> = BTreeSet::new();
    for prior in prior_bodies.iter().take(8) {
        let earlier = reuse_chars(prior);
        for (start, length) in shared_runs(&earlier, &current, WINDOW) {
            let run = current[start..start + length].iter().collect::<String>();
            if reported.contains(&run) {
                continue;
            }
            let Some(quote) = quote_containing(body, &run) else {
                continue;
            };
            reported.insert(run.clone());
            findings.push(rule_finding(
                "clause_reuse",
                "MEDIUM",
                &quote,
                format!(
                    "这一句和最近几章里的一段话逐字相同（「{}」）",
                    run.chars().take(40).collect::<String>()
                ),
                "换一种写法；若是刻意回环，写清这次和上次的区别",
            ));
            if findings.len() >= MAX {
                return findings;
            }
        }
    }
    findings
}

/// Batch 40: two consecutive chapters that share at least two runs of ten
/// characters are staging the same experiment twice — the same test, the same
/// reaction, the same words. The chapter has to continue from the result or
/// say what changed. It only feeds the rewrite.
pub fn repeated_experiment_findings(previous_body: &str, body: &str) -> Vec<Value> {
    const WINDOW: usize = 10;
    let earlier = reuse_chars(previous_body);
    let current = reuse_chars(body);
    let mut runs = shared_runs(&earlier, &current, WINDOW)
        .into_iter()
        .filter(|(_, length)| *length >= WINDOW)
        .collect::<Vec<_>>();
    if runs.len() < 2 {
        return Vec::new();
    }
    runs.sort_by_key(|(_, length)| std::cmp::Reverse(*length));
    let named = runs
        .iter()
        .take(2)
        .map(|&(start, length)| current[start..start + length].iter().collect::<String>())
        .collect::<Vec<_>>();
    let Some(quote) = quote_containing(body, &named[0]) else {
        return Vec::new();
    };
    vec![rule_finding(
        "repeated_experiment",
        "MEDIUM",
        &quote,
        format!(
            "这一章和上一章有 {} 段话近乎一字不差（「{}」等），像把同一场试验又演了一遍",
            runs.len(),
            named[0].chars().take(40).collect::<String>()
        ),
        "从上一章的结果接着写；若必须再试一次，写清这次改变了什么条件、得到什么新结果",
    )]
}

/// The remaining years a sentence claims ("还有九年", "只剩三年").
fn year_balance_in(sentence: &str) -> Option<usize> {
    for marker in ["还有", "只剩", "剩"] {
        let Some(at) = sentence.find(marker) else {
            continue;
        };
        let rest = &sentence[at + marker.len()..];
        let digits = rest
            .chars()
            .take_while(|character| is_numeral(*character))
            .collect::<String>();
        if digits.is_empty() || !rest[digits.len()..].starts_with('年') {
            continue;
        }
        if let Some(number) = crate::advisory_diagnostics::parse_number(&digits) {
            return Some(number);
        }
    }
    None
}

/// Whether the story ever states how many years of life it started with.
fn lifespan_total_stated(text: &str) -> bool {
    sentences(text).into_iter().any(|sentence| {
        if !sentence.contains("寿元") && !sentence.contains("阳寿") {
            return false;
        }
        let chars = sentence.chars().collect::<Vec<_>>();
        for (index, character) in chars.iter().enumerate() {
            if *character != '寿' || chars.get(index + 1) != Some(&'元') || index < 2 {
                continue;
            }
            if chars[index - 1] != '年' {
                continue;
            }
            if chars[..index - 1]
                .iter()
                .rev()
                .take_while(|character| is_numeral(**character))
                .count()
                > 0
            {
                return true;
            }
        }
        (sentence.contains("原本")
            || sentence.contains("本来")
            || sentence.contains("一共")
            || sentence.contains("共有"))
            && chars
                .windows(2)
                .any(|pair| is_numeral(pair[0]) && pair[1] == '年')
    })
}

/// Batch 40: "还有九年" needs a source. When a chapter writes a remaining
/// lifespan but no chapter or the bible ever says how many years it started
/// with, the balance cannot be checked; a balance that grows is wrong even
/// when the total is known. It only feeds the rewrite.
pub fn lifespan_balance_findings(bible: &Value, prior_bodies: &[String], body: &str) -> Vec<Value> {
    if !body.contains("寿元") && !body.contains("阳寿") {
        return Vec::new();
    }
    let Some((quote, balance)) = sentence_spans(body).into_iter().find_map(|(start, end)| {
        let sentence = body[start..end].trim().to_owned();
        year_balance_in(&sentence).map(|years| (sentence, years))
    }) else {
        return Vec::new();
    };
    let prior_balance = prior_bodies.iter().rev().find_map(|text| {
        sentences(text)
            .into_iter()
            .find_map(|sentence| year_balance_in(&sentence))
    });
    if let Some(earlier) = prior_balance {
        if balance > earlier {
            return vec![rule_finding(
                "lifespan_balance_unexplained",
                "MEDIUM",
                &quote,
                format!("前文已经只剩{earlier}年寿元，这里却写成{balance}年"),
                "按前文付出的年数改，或写清这一章为什么多了几年寿元",
            )];
        }
        return Vec::new();
    }
    let mut bible_texts = Vec::new();
    collect_strings(bible, &mut bible_texts);
    if bible_texts.iter().any(|text| lifespan_total_stated(text))
        || prior_bodies.iter().any(|text| lifespan_total_stated(text))
        || lifespan_total_stated(body)
    {
        return Vec::new();
    }
    vec![rule_finding(
        "lifespan_balance_unexplained",
        "MEDIUM",
        &quote,
        format!("这里写还剩{balance}年寿元，但全书没有交代原本多少年、已经燃掉几年"),
        "补一句原本的寿元和已经付出的年数，或改成相对说法（又少一年）",
    )]
}

/// Batch 41: whether the prose actually reaches the plan. A planned scene
/// whose event never lands, or a planned change the chapter never shows, is
/// sent back to the rewrite with the missing item quoted. Batch 74: when the
/// plan carries landmarks (one action per scene), landing is exact — that
/// action must appear word for word on the page — so the plan and the render
/// prompt no longer ask for contradictory things. Plans without landmarks
/// fall back to the earlier result check.
pub fn planned_scene_findings(plan: &Value, body: &str) -> Vec<Value> {
    let landmarks = plan["craft"]["landmarks"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut findings = Vec::new();
    for (index, scene) in plan["craft"]["scenes"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        if !landmarks.is_empty() {
            let action = landmarks
                .iter()
                .find(|item| item["scene"].as_i64() == Some(index as i64 + 1))
                .map(|item| item["action"].as_str().unwrap_or_default().trim())
                .filter(|action| !action.is_empty());
            let Some(action) = action else {
                continue;
            };
            if !landmark_on_page(action, body) {
                findings.push(rule_finding(
                    "plan_scene_unfulfilled",
                    "MEDIUM",
                    action,
                    format!("第 {} 场计划的动作「{action}」没有原样出现在正文里", index + 1),
                    "把这条动作写进这一场：原句照写，或整串字嵌进你自己的句子里；写完核对这串字在正文中连续出现",
                ));
            }
            continue;
        }
        let body_pairs = telling_pairs(body);
        let events = scene["events"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|event| !event.is_empty())
            .collect::<Vec<_>>();
        if events.is_empty() {
            continue;
        }
        if events.iter().any(|event| event_on_page(event, &body_pairs)) {
            continue;
        }
        findings.push(rule_finding(
            "plan_scene_unfulfilled",
            "MEDIUM",
            events[0],
            format!(
                "第 {} 场计划的事件「{}」没有在正文落地",
                index + 1,
                events[0]
            ),
            "按计划把这场的关键动作和结果写出来；若正文改成了别的事件，改写后同步更新计划",
        ));
    }
    // Batch 74: with landmarks, the last one carries the chapter's ending
    // situation, so the fuzzy check on the plan's wording is not run again.
    if !landmarks.is_empty() {
        return findings;
    }
    let body_pairs = telling_pairs(body);
    let after = plan["craft"]["situationChange"]["after"]
        .as_str()
        .unwrap_or_default()
        .trim();
    let change = plan["craft"]["spine"]["change"]
        .as_str()
        .unwrap_or_default()
        .trim();
    if !after.is_empty() && !event_on_page(after, &body_pairs) {
        findings.push(rule_finding(
            "plan_outcome_unfulfilled",
            "MEDIUM",
            after,
            format!("计划要求本章结束时「{after}」，正文没有写出这个改变"),
            "把这一改变落到具体动作、对话或可见结果上，让读者看到局面真的变了",
        ));
    }
    if !change.is_empty() && change != after && !event_on_page(change, &body_pairs) {
        findings.push(rule_finding(
            "plan_change_unfulfilled",
            "MEDIUM",
            change,
            format!("故事脊椎要求这一章永久改变「{change}」，正文没有写出这个改变"),
            "把这一改变写成无法撤回的事实（失去、公开、断掉、签下、毁掉等），而不是一句判断",
        ));
    }
    findings
}

/// Batch 74: the actions a plan requires word for word; the length cut must
/// not remove them, or a trimmed chapter fails the plan check.
pub fn planned_landmarks(plan: &Value) -> Vec<String> {
    plan["craft"]["landmarks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item["action"].as_str())
        .map(str::trim)
        .filter(|action| !action.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

/// What a landmark match ignores: whitespace and punctuation. The plan states
/// the action, the prose may wrap it in its own sentence and punctuation.
fn landmark_squeeze(text: &str) -> String {
    text.chars()
        .filter(|character| {
            !character.is_whitespace()
                && !character.is_ascii_punctuation()
                && !"，。！？；：、‘’“”「」『』（）《》〈〉【】—…·～".contains(*character)
        })
        .collect()
}

/// Batch 74: whether the landmark's action is on the page, punctuation and
/// whitespace aside.
fn landmark_on_page(action: &str, body: &str) -> bool {
    let needle = landmark_squeeze(&normalize_typography(action));
    if needle.is_empty() {
        return false;
    }
    landmark_squeeze(&normalize_typography(body)).contains(&needle)
}

fn event_on_page(event: &str, body_pairs: &BTreeSet<(char, char)>) -> bool {
    let pairs = telling_pairs(event);
    if pairs.len() < 3 {
        return true;
    }
    let hits = pairs
        .iter()
        .filter(|pair| body_pairs.contains(*pair))
        .count();
    hits >= 3 && hits * 100 >= pairs.len() * 35
}

/// RV-16: a paragraph with two dated clock anchors and a sentence that
/// claims an exact "从…到…" duration must add up. Only explicit dates, clear
/// clock times and exact duration wording are compared; anything ambiguous
/// is skipped so this stays a provable hard fact rather than a style guess.
fn duration_span_findings(body: &str) -> Vec<Value> {
    const MAX: usize = 2;
    let mut findings = Vec::new();
    for paragraph in body.split('\n') {
        let paragraph = paragraph.trim();
        if paragraph.is_empty() {
            continue;
        }
        if let Some(finding) = duration_span_finding(paragraph) {
            findings.push(finding);
            if findings.len() >= MAX {
                break;
            }
        }
    }
    findings
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DatedClock {
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
}

fn duration_span_finding(paragraph: &str) -> Option<Value> {
    let spans = sentence_spans(paragraph);
    if spans.is_empty() {
        return None;
    }
    let mut anchors: Vec<(usize, DatedClock)> = Vec::new();
    let mut durations: Vec<(usize, i64)> = Vec::new();
    for (index, &(start, end)) in spans.iter().enumerate() {
        let sentence = paragraph[start..end].trim();
        for anchor in dated_clock_anchors(sentence) {
            anchors.push((index, anchor));
        }
        if has_duration_span_cue(sentence) {
            for minutes in exact_duration_minutes(sentence) {
                durations.push((index, minutes));
            }
        }
    }
    let mut unique_anchors: Vec<(usize, DatedClock)> = Vec::new();
    for (index, anchor) in anchors {
        if !unique_anchors.iter().any(|(_, seen)| *seen == anchor) {
            unique_anchors.push((index, anchor));
        }
    }
    if unique_anchors.len() != 2 || durations.is_empty() {
        return None;
    }
    let (first_index, first) = unique_anchors[0];
    let (second_index, second) = unique_anchors[1];
    let actual = dated_clock_span_minutes(first, second)?;
    let (claim_index, claimed) = durations
        .iter()
        .find(|(_, claimed)| actual.abs_diff(*claimed) > 1)?;
    let first_sentence = [first_index, second_index, *claim_index]
        .into_iter()
        .min()
        .unwrap_or(0);
    let last_sentence = [first_index, second_index, *claim_index]
        .into_iter()
        .max()
        .unwrap_or(first_sentence);
    let quote = paragraph[spans[first_sentence].0..spans[last_sentence].1].trim();
    if quote.is_empty() {
        return None;
    }
    Some(rule_finding(
        "duration_span_mismatch",
        "HIGH",
        quote,
        format!(
            "从{}到{}实际是{}，正文却写成{}",
            format_dated_clock(first),
            format_dated_clock(second),
            format_duration_minutes(actual),
            format_duration_minutes(*claimed)
        ),
        "按前后日期和时刻改写这段时长，或改写日期/时刻，使两者对得上",
    ))
}

fn has_duration_span_cue(sentence: &str) -> bool {
    let has_range = sentence.contains('从') && (sentence.contains('到') || sentence.contains('至'));
    has_range
        || ["前后", "间隔", "历时", "相差", "跨度"]
            .iter()
            .any(|marker| sentence.contains(marker))
}

const EXACT_DURATION_CUES: [&str; 9] = [
    "整整", "足足", "正好", "恰好", "刚好", "总计", "共计", "一共", "总共",
];

fn exact_duration_minutes(sentence: &str) -> Vec<i64> {
    let chars: Vec<char> = sentence.chars().collect();
    let mut claims = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let Some(cue) = EXACT_DURATION_CUES
            .iter()
            .find(|cue| starts_with_chars(&chars, index, cue))
        else {
            index += 1;
            continue;
        };
        let mut cursor = index + cue.chars().count();
        while cursor < chars.len() && (chars[cursor].is_whitespace() || chars[cursor] == '有') {
            cursor += 1;
        }
        if let Some((number, after_number)) = take_spoken_number(&chars, cursor) {
            if let Some((minutes, end)) = duration_unit_minutes(&chars, number, after_number) {
                let tail: String = chars[end..].iter().take(2).collect();
                let approximate = tail.starts_with('多')
                    || tail.starts_with('余')
                    || tail.starts_with("左右")
                    || tail.starts_with("上下");
                if !approximate && !claims.contains(&minutes) {
                    claims.push(minutes);
                }
                index = end;
                continue;
            }
        }
        index += cue.chars().count();
    }
    claims
}

fn duration_unit_minutes(chars: &[char], number: i64, index: usize) -> Option<(i64, usize)> {
    let units: [(&str, i64, i64); 7] = [
        ("个半小时", 60, 30),
        ("个半钟头", 60, 30),
        ("个小时", 60, 0),
        ("小时", 60, 0),
        ("个钟头", 60, 0),
        ("钟头", 60, 0),
        ("分钟", 1, 0),
    ];
    for (unit, multiplier, extra) in units {
        if starts_with_chars(chars, index, unit) {
            return Some((
                number.saturating_mul(multiplier).saturating_add(extra),
                index + unit.chars().count(),
            ));
        }
    }
    None
}

fn starts_with_chars(chars: &[char], index: usize, pattern: &str) -> bool {
    let mut cursor = index;
    for character in pattern.chars() {
        if chars.get(cursor) != Some(&character) {
            return false;
        }
        cursor += 1;
    }
    true
}

fn is_spoken_number_char(character: char) -> bool {
    character.is_ascii_digit()
        || matches!(
            character,
            '零' | '〇' | '一' | '二' | '两' | '三' | '四' | '五' | '六' | '七' | '八' | '九'
                | '十' | '百' | '千' | '万'
        )
}

fn take_spoken_number(chars: &[char], start: usize) -> Option<(i64, usize)> {
    let mut end = start;
    while end < chars.len() && is_spoken_number_char(chars[end]) {
        end += 1;
    }
    if end == start {
        return None;
    }
    let text: String = chars[start..end].iter().collect();
    parse_spoken_number(&text).map(|value| (value, end))
}

fn parse_spoken_number(text: &str) -> Option<i64> {
    if text.is_empty() {
        return None;
    }
    if text.chars().all(|character| character.is_ascii_digit()) {
        return text.parse::<i64>().ok();
    }
    let digit = |character: char| match character {
        '零' | '〇' => Some(0),
        '一' => Some(1),
        '二' | '两' => Some(2),
        '三' => Some(3),
        '四' => Some(4),
        '五' => Some(5),
        '六' => Some(6),
        '七' => Some(7),
        '八' => Some(8),
        '九' => Some(9),
        _ => None,
    };
    let mut total = 0i64;
    let mut section = 0i64;
    let mut current = 0i64;
    let mut seen = false;
    for character in text.chars() {
        if let Some(value) = digit(character) {
            current = value;
            seen = true;
            continue;
        }
        match character {
            '十' | '百' | '千' => {
                let unit = match character {
                    '十' => 10,
                    '百' => 100,
                    _ => 1000,
                };
                section += if current == 0 { unit } else { current * unit };
                current = 0;
                seen = true;
            }
            '万' => {
                total += (section + current) * 10_000;
                section = 0;
                current = 0;
                seen = true;
            }
            _ => return None,
        }
    }
    seen.then_some(total + section + current)
}

fn dated_clock_anchors(text: &str) -> Vec<DatedClock> {
    let chars: Vec<char> = text.chars().collect();
    let mut anchors = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] != '月' {
            index += 1;
            continue;
        }
        let mut month_start = index;
        while month_start > 0 && is_spoken_number_char(chars[month_start - 1]) {
            month_start -= 1;
        }
        if month_start == index {
            index += 1;
            continue;
        }
        let month_text: String = chars[month_start..index].iter().collect();
        let Some(month) = parse_spoken_number(&month_text).filter(|month| (1..=12).contains(month))
        else {
            index += 1;
            continue;
        };
        let Some((day, after_day)) = take_spoken_number(&chars, index + 1) else {
            index += 1;
            continue;
        };
        if !(1..=31).contains(&day)
            || !matches!(chars.get(after_day), Some('号' | '日'))
        {
            index += 1;
            continue;
        }
        let after_date = after_day + 1;
        let mut cursor = after_date;
        let mut skipped = 0;
        while cursor < chars.len()
            && skipped < 6
            && matches!(
                chars[cursor],
                '，' | ',' | ' ' | '　' | '的' | '当' | '天' | '那' | '一'
            )
        {
            cursor += 1;
            skipped += 1;
        }
        let Some((hour, minute, end)) = clock_time_at(&chars, cursor) else {
            index = after_date;
            continue;
        };
        anchors.push(DatedClock {
            month,
            day,
            hour,
            minute,
        });
        index = end.max(after_date);
    }
    anchors
}

fn clock_time_at(chars: &[char], index: usize) -> Option<(i64, i64, usize)> {
    let mut cursor = index;
    let period = [
        "凌晨", "清晨", "早晨", "早上", "上午", "中午", "下午", "傍晚", "晚上", "夜里", "夜间",
        "深夜", "午夜",
    ]
    .iter()
    .find(|marker| starts_with_chars(chars, cursor, marker))
    .copied();
    if let Some(marker) = period {
        cursor += marker.chars().count();
    }
    if cursor >= chars.len() {
        return None;
    }
    let (hour, minute, end) = if let Some((hour, minute, end)) = colon_time_at(chars, cursor) {
        (hour, minute, end)
    } else {
        let (hour, after_hour) = take_spoken_number(chars, cursor)?;
        if chars.get(after_hour) != Some(&'点') {
            return None;
        }
        let mut minute = 0;
        let mut end = after_hour + 1;
        if let Some(&next) = chars.get(end) {
            if next == '半' {
                minute = 30;
                end += 1;
            } else if next == '整' {
                end += 1;
            } else if is_spoken_number_char(next) {
                if let Some((parsed, after_minute)) = take_spoken_number(chars, end) {
                    if (0..60).contains(&parsed) {
                        minute = parsed;
                        end = after_minute;
                        if chars.get(end) == Some(&'分') {
                            end += 1;
                        }
                    }
                }
            }
        }
        (hour, minute, end)
    };
    if !(0..60).contains(&minute) {
        return None;
    }
    let (hour, minute) = apply_clock_period(hour, minute, period)?;
    Some((hour, minute, end))
}

fn colon_time_at(chars: &[char], start: usize) -> Option<(i64, i64, usize)> {
    let mut index = start;
    let mut hour = 0i64;
    let mut hour_digits = 0;
    while index < chars.len() && chars[index].is_ascii_digit() && hour_digits < 2 {
        hour = hour * 10 + (chars[index] as u8 - b'0') as i64;
        index += 1;
        hour_digits += 1;
    }
    if hour_digits == 0 || chars.get(index) != Some(&':') {
        return None;
    }
    index += 1;
    let first = chars.get(index)?.is_ascii_digit().then_some(chars[index])?;
    let second = chars
        .get(index + 1)?
        .is_ascii_digit()
        .then_some(chars[index + 1])?;
    let minute = (first as u8 - b'0') as i64 * 10 + (second as u8 - b'0') as i64;
    index += 2;
    if chars.get(index) == Some(&':') {
        let mut seconds_end = index + 1;
        while seconds_end < chars.len() && chars[seconds_end].is_ascii_digit() {
            seconds_end += 1;
        }
        if seconds_end == index + 1 {
            return None;
        }
        index = seconds_end;
    }
    Some((hour, minute, index))
}

fn apply_clock_period(hour: i64, minute: i64, period: Option<&str>) -> Option<(i64, i64)> {
    let (hour, minute) = match period {
        None => {
            if !(0..=24).contains(&hour) {
                return None;
            }
            (hour, minute)
        }
        Some("凌晨" | "清晨" | "早晨" | "早上" | "上午") => {
            if !(1..=11).contains(&hour) {
                return None;
            }
            (hour, minute)
        }
        Some("中午") => {
            if hour == 12 {
                (12, minute)
            } else if (1..=5).contains(&hour) {
                (hour + 12, minute)
            } else {
                (hour, minute)
            }
        }
        Some("下午" | "傍晚") => {
            if !(1..=12).contains(&hour) {
                return None;
            }
            if hour < 12 {
                (hour + 12, minute)
            } else {
                (hour, minute)
            }
        }
        Some("晚上" | "夜里" | "夜间") => {
            if !(1..=12).contains(&hour) {
                return None;
            }
            if hour == 12 {
                (24, minute)
            } else if hour < 12 {
                (hour + 12, minute)
            } else {
                (hour, minute)
            }
        }
        Some("深夜" | "午夜") => {
            if !(1..=12).contains(&hour) {
                return None;
            }
            if hour == 12 {
                (24, minute)
            } else if hour <= 5 {
                (hour, minute)
            } else {
                (hour + 12, minute)
            }
        }
        _ => return None,
    };
    (minute < 60).then_some((hour, minute))
}

fn dated_clock_span_minutes(first: DatedClock, second: DatedClock) -> Option<i64> {
    let start = dated_clock_absolute_minutes(first)?;
    let mut end = dated_clock_absolute_minutes(second)?;
    if end < start {
        if first.month >= 11 && second.month <= 2 {
            end += 365 * 24 * 60;
        } else {
            return None;
        }
    }
    (end > start).then_some(end - start)
}

fn dated_clock_absolute_minutes(anchor: DatedClock) -> Option<i64> {
    const MONTH_DAYS: [i64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if !(1..=12).contains(&anchor.month) || anchor.minute >= 60 {
        return None;
    }
    let max_day = if anchor.month == 2 {
        29
    } else {
        MONTH_DAYS[(anchor.month - 1) as usize]
    };
    if !(1..=max_day).contains(&anchor.day) || !(0..=24).contains(&anchor.hour) {
        return None;
    }
    let days: i64 = MONTH_DAYS[..(anchor.month - 1) as usize].iter().sum();
    let day_of_year = days + anchor.day - 1;
    Some(day_of_year * 24 * 60 + anchor.hour * 60 + anchor.minute)
}

fn format_dated_clock(anchor: DatedClock) -> String {
    format!(
        "{}月{}日 {:02}:{:02}",
        anchor.month, anchor.day, anchor.hour, anchor.minute
    )
}

fn format_duration_minutes(minutes: i64) -> String {
    let hours = minutes / 60;
    let rest = minutes % 60;
    if hours > 0 && rest > 0 {
        format!("{hours} 小时 {rest} 分钟")
    } else if hours > 0 {
        format!("{hours} 小时")
    } else {
        format!("{rest} 分钟")
    }
}

/// Batch 42: a stated grid must agree with the number of cells it is said to
/// hold, and a thing old enough to be rusted through cannot have a fresh
/// break. Both are read-only findings that go to the rewrite.
pub fn hard_fact_findings(body: &str) -> Vec<Value> {
    let mut findings = duration_span_findings(body);
    for sentence in body.split(['。', '！', '？', '\n', '；', ';']) {
        let sentence = sentence.trim();
        if sentence.is_empty() {
            continue;
        }
        if let Some(finding) = grid_count_finding(sentence) {
            findings.push(finding);
        }
        if let Some(finding) = age_freshness_finding(sentence) {
            findings.push(finding);
        }
    }
    findings
}

/// Batch 50 (ten-chapter review 2026-12-09): the finished body must be prose,
/// not a mangled model envelope. A stray JSON brace, a markdown fence, a
/// literal `\n` or the `}，{` splice is output corruption, not a style choice;
/// it goes to the rewrite first and blocks the chapter if it survives.
pub fn body_integrity_findings(body: &str) -> Vec<Value> {
    const MAX: usize = 3;
    const MARKERS: &[(&str, &str, &str)] = &[
        (
            "}，{",
            "相邻片段被拼接",
            "删掉多余的 JSON/结构符号，重写这一段",
        ),
        ("{", "左花括号", "正文不应出现花括号"),
        ("}", "右花括号", "正文不应出现花括号"),
        ("[", "左方括号", "正文不应出现方括号"),
        ("]", "右方括号", "正文不应出现方括号"),
        ("```", "代码围栏", "删掉代码围栏，只保留正文"),
        ("`", "反引号", "删掉反引号"),
        ("\\n", "转义换行", "改用真实换行"),
        ("\\t", "转义制表符", "删掉转义制表符"),
    ];
    let mut findings = Vec::new();
    for (marker, label, fix) in MARKERS {
        let Some(index) = body.find(marker) else {
            continue;
        };
        let start = body[..index]
            .char_indices()
            .rev()
            .find(|(_, c)| matches!(c, '。' | '！' | '？' | '\n'))
            .map_or(0, |(i, c)| i + c.len_utf8());
        let quote: String = body[start..].chars().take(80).collect();
        findings.push(rule_finding(
            "body_integrity",
            "HIGH",
            &quote,
            format!("正文出现{label}「{marker}」，属于输出损坏"),
            fix,
        ));
        if findings.len() >= MAX {
            break;
        }
    }
    findings
}

/// Remove duplicate narrative lines and terminal surplus closing marks.
/// A missing quotation or reveal needs an actual edit to the prose.
pub fn repair_text_integrity(body: &str) -> String {
    const QUOTES: [(char, char); 3] = [('“', '”'), ('「', '」'), ('『', '』')];
    let mut balances = [0usize; QUOTES.len()];
    let mut surplus = QUOTES.map(|(open, close)| body.matches(close).count().saturating_sub(body.matches(open).count()));
    let mut paragraphs = Vec::new();
    let mut last_non_empty: Option<String> = None;
    for original in body.split_inclusive('\n') {
        let mut line = String::with_capacity(original.len());
        let trim_end = original.trim_end().len();
        let was_in_quote = balances.iter().any(|balance| *balance > 0);
        for (index, ch) in original.char_indices() {
            let mut remove = false;
            for (kind, (open, close)) in QUOTES.into_iter().enumerate() {
                if ch == open {
                    balances[kind] += 1;
                } else if ch == close {
                    if balances[kind] > 0 {
                        balances[kind] -= 1;
                    } else if index + ch.len_utf8() == trim_end && surplus[kind] > 0
                        && original[..index].contains(open)
                    {
                        surplus[kind] -= 1;
                        remove = true;
                    }
                }
            }
            if !remove {
                line.push(ch);
            }
        }
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            if !was_in_quote && balances.iter().all(|balance| *balance == 0)
                && last_non_empty.as_deref() == Some(trimmed)
                && trimmed.chars().count() >= 8
                && !is_quoted_refrain(trimmed)
            {
                if paragraphs.last().is_some_and(|previous: &String| previous.trim().is_empty()) {
                    paragraphs.pop();
                }
                continue;
            }
            last_non_empty = Some(trimmed.to_owned());
        }
        paragraphs.push(line);
    }
    let mut repaired = paragraphs.concat();
    if !body.ends_with('\n') && repaired.ends_with('\n') {
        repaired.pop();
    }
    repaired
}

/// Batch 73: the ways a finished body is provably broken rather than merely
/// weak. A paragraph that ends on a colon or an opening quote introduces
/// nothing; a quote mark without its pair is half a line; two identical
/// paragraphs in a row are a stitched repeat. All three go to the rewrite
/// first and block the chapter if they survive it.
pub fn text_integrity_findings(body: &str) -> Vec<Value> {
    const MAX: usize = 4;
    const OPENERS: [char; 5] = ['：', '“', '「', '『', '（'];
    let mut findings = Vec::new();
    let trimmed = body.trim_end();
    if let Some(last) = trimmed.chars().last().filter(|last| OPENERS.contains(last)) {
        let tail = trimmed
            .chars()
            .rev()
            .take(80)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<String>();
        findings.push(rule_finding(
            "dangling_opener",
            "HIGH",
            tail.trim(),
            format!("正文以「{last}」结尾，后面没有内容"),
            "补上它引出的内容，或删掉这个符号",
        ));
    }
    for (open, close) in [('“', '”'), ('「', '」'), ('『', '』'), ('（', '）')] {
        let opened = body.matches(open).count();
        let closed = body.matches(close).count();
        let mut depth = 0usize;
        let mut unmatched_close = false;
        for ch in body.chars() {
            if ch == open {
                depth += 1;
            } else if ch == close {
                unmatched_close |= depth == 0;
                depth = depth.saturating_sub(1);
            }
        }
        if !unmatched_close && depth == 0 {
            if let Some(line) = body.lines().find(|line| line.split(open).skip(1).any(|part|
                part.split_once(close).is_some_and(|(inside, _)| inside.trim().is_empty())
            )) {
                findings.push(rule_finding(
                    "empty_quote", "HIGH", line.trim(),
                    "引号内缺少正文".into(), "补上由引号引出的正文",
                ));
            }
            continue;
        }
        let quote = unmatched_quote_paragraph(body, open, close);
        findings.push(rule_finding(
            "unpaired_quote",
            "HIGH",
            &quote,
            format!("「{open}」出现 {opened} 次、「{close}」出现 {closed} 次，引号不成对"),
            "补齐丢失的引号，或删掉多余的半个引号",
        ));
        if findings.len() >= MAX {
            return findings;
        }
    }
    let paragraphs = body
        .split('\n')
        .map(str::trim)
        .filter(|paragraph| !paragraph.is_empty())
        .collect::<Vec<_>>();
    for pair in paragraphs.windows(2) {
        if pair[0] == pair[1] && pair[0].chars().count() >= 8 && !is_quoted_refrain(pair[0]) {
            findings.push(rule_finding(
                "repeated_paragraph",
                "HIGH",
                &pair[0].chars().take(80).collect::<String>(),
                "连续两段文字完全相同，是重复拼接".to_string(),
                "删掉重复的一段，或改成真正推进情节的内容",
            ));
            break;
        }
    }
    findings.extend(placeholder_name_findings(body));
    // RV-03: paragraph_style_findings (storyboard) stays a rewrite hint and is
    // recorded separately; it no longer joins the blocking integrity findings
    // because the human-tone anchor deliberately allows fragments and
    // single-sentence paragraphs. The extreme threshold is kept for the
    // rewrite hint only.
    findings.truncate(MAX);
    findings
}

/// G7 (S2-4): named characters must come from the story bible or this
/// chapter's plan; placeholder names such as 保安甲, 王某 or 某某 must never
/// reach the page. Returns the distinct placeholder tokens found in `text`.
pub fn placeholder_name_hits(text: &str) -> Vec<String> {
    const ROLE_PREFIXES: &[&str] = &[
        "保安", "守卫", "路人", "士兵", "群众", "男人", "女人", "老人", "青年", "少年",
        "伙计", "店员", "警察", "医生", "护士", "村民", "弟子", "学生", "同事", "司机",
        "侍从", "护卫", "手下", "仆人", "丫鬟", "掌柜", "老板", "小二", "公差", "兵丁",
        "杀手", "刺客", "保镖", "工头", "船夫", "摊主", "行人",
    ];
    const SURNAMES: &str =
        "王李张刘陈杨黄赵周吴徐孙马朱胡郭何高林罗郑梁谢宋唐许韩冯邓曹彭曾肖田董袁潘于蒋蔡余杜叶程苏魏吕丁任沈姚卢姜崔钟谭陆汪范金石廖贾夏韦付方白邹孟熊秦邱江尹薛闫段雷侯龙史陶黎贺顾毛郝龚邵万钱严覃武戴莫孔向汤";
    let mut hits = Vec::new();
    let mut push = |hit: String| {
        if !hits.contains(&hit) {
            hits.push(hit);
        }
    };
    for marker in ["某某", "某甲", "某乙", "某丙", "某丁", "无名氏", "路人甲"] {
        if text.contains(marker) {
            push(marker.to_string());
        }
    }
    let chars = text.chars().collect::<Vec<_>>();
    // Ordinary words such as 由于某种原因 / 关于某事 / 对于某人 / 位于某处 use
    // 某 as an indefinite pronoun, not as a placeholder name. Only a
    // function-word surname (于/向/任/余) followed by an ordinary compound
    // continuation is exempt: a real 姓+某 placeholder such as 王某日程 /
    // 李某时间 / 赵某地位 / 王某人 must still be flagged even when the next
    // character starts an ordinary noun.
    const ORDINARY_MOU_PREFIXES: &str = "于向任余";
    const ORDINARY_MOU_FOLLOW: &str =
        "种事人处些时地个项件次段年月日天方部阶区类领域程";
    for (index, &character) in chars.iter().enumerate() {
        if character == '某' {
            if let Some(&previous) = index.checked_sub(1).and_then(|at| chars.get(at)) {
                let ordinary_compound = ORDINARY_MOU_PREFIXES.contains(previous)
                    && chars
                        .get(index + 1)
                        .is_some_and(|next| ORDINARY_MOU_FOLLOW.contains(*next));
                if SURNAMES.contains(previous) && !ordinary_compound {
                    push(format!("{previous}某"));
                }
            }
        }
    }
    for role in ROLE_PREFIXES {
        for suffix in ['甲', '乙', '丙', '丁'] {
            let token = format!("{role}{suffix}");
            if text.contains(&token) {
                push(token);
            }
        }
    }
    // A bare 甲/乙/丙/丁 used as a speaker's name: bounded on both sides and
    // followed by a speech or action verb.
    const VERBS: &str = "说道问答喊叫笑道看走站坐哼摇点冷沉抬转";
    for (index, &character) in chars.iter().enumerate() {
        if !"甲乙丙丁".contains(character) {
            continue;
        }
        let previous_boundary = index == 0
            || chars
                .get(index - 1)
                .is_some_and(|c| c.is_whitespace() || "，。！？；：、“”「」".contains(*c));
        let next = chars.get(index + 1).copied();
        let named = next.is_some_and(|c| VERBS.contains(c) || "，。！？；：".contains(c));
        if previous_boundary && named {
            push(character.to_string());
        }
    }
    hits
}

pub fn placeholder_name_findings(body: &str) -> Vec<Value> {
    const MAX: usize = 4;
    let mut findings = Vec::new();
    for (start, end) in sentence_spans(body) {
        let sentence = body[start..end].trim();
        if sentence.is_empty() {
            continue;
        }
        let hits = placeholder_name_hits(sentence);
        if hits.is_empty() {
            continue;
        }
        findings.push(rule_finding(
            "placeholder_name",
            "HIGH",
            sentence,
            format!("出现占位人名「{}」：人物必须有确定名字或具体身份", hits.join("、")),
            "删掉甲/乙/丙/丁、某某、王某这类占位称呼，改成设定里已有的人名或具体身份",
        ));
        if findings.len() >= MAX {
            break;
        }
    }
    findings
}

/// G7 plan-side check: reject placeholder names in scene people, events,
/// landmarks and the chapter goal before the writer is asked to use them.
pub fn plan_placeholder_name_problems(plan: &Value) -> Vec<String> {
    let mut texts = Vec::new();
    collect_strings(&plan["craft"], &mut texts);
    if let Some(goal) = plan["chapterGoal"].as_str() {
        texts.push(goal.to_owned());
    }
    let mut hits = Vec::new();
    for text in &texts {
        for hit in placeholder_name_hits(text) {
            if !hits.contains(&hit) {
                hits.push(hit);
            }
        }
    }
    for person in plan["craft"]["scenes"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|scene| scene["people"].as_array().into_iter().flatten())
    {
        if let Some(name) = person["name"].as_str() {
            let trimmed = name.trim();
            if trimmed.chars().count() <= 2
                && trimmed.chars().all(|c| "甲乙丙丁某".contains(c))
                && !hits.contains(&trimmed.to_string())
            {
                hits.push(trimmed.to_string());
            }
        }
    }
    hits.into_iter()
        .map(|hit| {
            format!(
                "章纲出现占位人名「{hit}」：改成确定的人名或去名化的具体身份（如码头账房），不要用甲乙丙、某、某某"
            )
        })
        .collect()
}

/// G6 (S2-4): a chapter written almost entirely as one short narrative
/// sentence per paragraph is a storyboard, not prose. Dialogue paragraphs
/// stay out of the measure; the check needs at least 20 narrative paragraphs
/// so a short, dialogue-heavy chapter is never mistaken for one.
pub fn paragraph_style_findings(body: &str) -> Vec<Value> {
    const MIN_NARRATION_PARAGRAPHS: usize = 20;
    const MAX_SINGLE_SENTENCE_SHARE: f64 = 0.85;
    const MAX_AVERAGE_NARRATION_CHARS: f64 = 25.0;
    let paragraphs = body
        .split('\n')
        .map(str::trim)
        .filter(|paragraph| !paragraph.is_empty())
        .collect::<Vec<_>>();
    let narration = paragraphs
        .iter()
        .copied()
        .filter(|paragraph| !paragraph.contains(['“', '”', '「', '」', '『', '』']))
        .collect::<Vec<_>>();
    if narration.len() < MIN_NARRATION_PARAGRAPHS {
        return Vec::new();
    }
    let single = narration
        .iter()
        .filter(|paragraph| sentence_spans(paragraph).len() <= 1)
        .collect::<Vec<_>>();
    let share = single.len() as f64 / narration.len() as f64;
    let average = narration
        .iter()
        .map(|paragraph| paragraph.chars().filter(|c| !c.is_whitespace()).count())
        .sum::<usize>() as f64
        / narration.len() as f64;
    if share <= MAX_SINGLE_SENTENCE_SHARE || average > MAX_AVERAGE_NARRATION_CHARS {
        return Vec::new();
    }
    let quote = single
        .first()
        .map(|paragraph| paragraph.chars().take(80).collect::<String>())
        .unwrap_or_default();
    vec![rule_finding(
        "storyboard_paragraphs",
        "HIGH",
        &quote,
        format!(
            "叙述段有 {:.0}% 是一句一段、平均每段 {:.0} 字，成了分镜体",
            share * 100.0,
            average
        ),
        "把连续的一句一段合并成有前因后果的叙述段，只在动作转折和对话处留短段",
    )]
}

/// The paragraph holding the first mark that does not pair, so the finding
/// can quote a passage the rewrite is able to locate.
fn unmatched_quote_paragraph(body: &str, open: char, close: char) -> String {
    let mut stack = Vec::new();
    let mut stray = None;
    for (index, character) in body.char_indices() {
        if character == open {
            stack.push(index);
        } else if character == close && stack.pop().is_none() {
            stray = Some(index);
            break;
        }
    }
    let position = stray.or_else(|| stack.first().copied()).unwrap_or(0);
    let start = body[..position].rfind('\n').map_or(0, |index| index + 1);
    let end = body[position..]
        .find('\n')
        .map_or(body.len(), |index| position + index);
    body[start..end].trim().chars().take(120).collect()
}

/// Batch 73: a rewrite may polish the sentence an opener introduced, but it
/// must not replace it with something else. A real run lost the line that
/// said what the inscription read: the edit swapped the sentence after the
/// colon for an action, leaving the colon introducing nothing. Batch 74: the
/// refusal is about an opener the body keeps. A passage that carries its own
/// opener is replaced whole, colon and all, so condensing it is a repair—
/// that is how a repeated disclosure becomes a retelling instead of being
/// said again.
pub fn reveal_lost(body: &str, start: usize, end: usize, replacement: &str) -> bool {
    const OPENERS: [char; 6] = ['：', '“', '「', '『', '（', '('];
    let chars = body.chars().collect::<Vec<_>>();
    if start >= end || end > chars.len() {
        return false;
    }
    let quote = chars[start..end].iter().collect::<String>();
    // A quote that is itself the line an opener introduced is the reveal:
    // rewriting it wholesale removes what the reader was about to learn.
    let before = chars[..start].iter().rev().find(|c| !c.is_whitespace());
    before.is_some_and(|opener| OPENERS.contains(opener) && !content_survives(&quote, replacement))
}

/// Most of what made `original` say something must still be in `replacement`.
/// A short line carries too little to judge, so it passes.
fn content_survives(original: &str, replacement: &str) -> bool {
    let distinctive = |text: &str| {
        text.chars()
            .filter(|c| is_han(*c) && !COMMON_CHARACTERS.contains(*c))
            .collect::<BTreeSet<_>>()
    };
    let original = distinctive(original);
    if original.len() < 4 {
        return true;
    }
    let kept = distinctive(replacement);
    original.iter().filter(|c| kept.contains(*c)).count() * 2 >= original.len()
}

/// Batch 43: a confirmed continuity blocker whose quoted passage is only a
/// repeated ambient detail (a sound, onomatopoeia, a light or a smell) is not
/// a material replay. It is recorded but does not stop the chapter: real runs
/// held a whole chapter because a furnace went 噗 again.
pub fn sensory_detail_only(quote: &str) -> bool {
    const SENSORY: [&str; 10] = ["声", "响", "光", "亮", "暗", "冷", "热", "气味", "香", "臭"];
    const SOUND: [&str; 12] = [
        "噗", "咔", "轰", "叮", "嗡", "咚", "哗", "啪", "嗤", "咕", "嚓", "哐",
    ];
    quote.chars().count() <= 30
        && SENSORY.iter().any(|word| quote.contains(word))
        && SOUND.iter().any(|word| quote.contains(word))
}

/// Batch 42: a distinctive line belongs to one mouth. When the same quoted
/// line is given to two named characters, the rewrite is asked to give one of
/// them their own words.
pub fn dialogue_reassignment_findings(
    bible: &Value,
    prior_bodies: &[String],
    body: &str,
) -> Vec<Value> {
    let names = bible_names(bible);
    if names.is_empty() {
        return Vec::new();
    }
    let mut prior_speakers = BTreeMap::new();
    for prior in prior_bodies {
        for (line, speaker) in quoted_lines(prior, &names) {
            prior_speakers.entry(line).or_insert(speaker);
        }
    }
    let mut findings = Vec::new();
    let mut reported = BTreeSet::new();
    for (line, speaker) in quoted_lines(body, &names) {
        let Some(previous) = prior_speakers.get(&line) else {
            continue;
        };
        if previous == &speaker || !reported.insert(line.clone()) {
            continue;
        }
        findings.push(rule_finding(
            "dialogue_reassigned",
            "MEDIUM",
            &line,
            format!("同一句「{line}」在前文是{previous}说的，本章给了{speaker}"),
            "保留一个人的说法，给另一个人换一句符合他自己身份和处境的话",
        ));
    }
    findings
}

fn quoted_lines(text: &str, names: &[String]) -> Vec<(String, String)> {
    let chars = text.char_indices().collect::<Vec<_>>();
    let mut lines = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index].1 != '“' {
            index += 1;
            continue;
        }
        let start = chars[index].0;
        let mut end = None;
        let mut cursor = index + 1;
        while cursor < chars.len() {
            if chars[cursor].1 == '”' {
                end = Some(chars[cursor].0);
                break;
            }
            cursor += 1;
        }
        let Some(end) = end else { break };
        let line = text[start + '“'.len_utf8()..end]
            .chars()
            .filter(|c| !c.is_whitespace() && !"，。、；：！？".contains(*c))
            .collect::<String>();
        if (8..=40).contains(&line.chars().count()) {
            let before = &text[..start];
            let after_start = end + '”'.len_utf8();
            let after = text
                .get(after_start..after_start + 40.min(text.len() - after_start))
                .unwrap_or_default();
            let speaker = names
                .iter()
                .filter_map(|name| {
                    let at = after.find(name)?;
                    let tag = after[at + name.len()..].chars().take(3).collect::<String>();
                    ["说", "道", "问", "答", "笑", "喊", "低声", "嘟囔"]
                        .iter()
                        .any(|word| tag.contains(word))
                        .then_some((0, name))
                })
                .max_by_key(|(_, name)| after.rfind(name.as_str()).unwrap_or_default())
                .map(|(_, name)| name.clone())
                .or_else(|| {
                    names
                        .iter()
                        .filter_map(|name| before.rfind(name.as_str()).map(|at| (at, name)))
                        .max_by_key(|(at, _)| *at)
                        .map(|(_, name)| name.clone())
                });
            if let Some(speaker) = speaker {
                lines.push((line, speaker));
            }
        }
        index = cursor + 1;
    }
    lines
}

fn number_after_marker(text: &str, marker: &str) -> Option<usize> {
    let start = text.find(marker)? + marker.len();
    let digits = text[start..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || "零一二三四五六七八九十两".contains(*c))
        .collect::<String>();
    crate::advisory_diagnostics::parse_number(&digits)
}

fn grid_count_finding(sentence: &str) -> Option<Value> {
    let columns = number_after_marker(sentence, "横")?;
    let rows = number_after_marker(sentence, "竖")?;
    let cells = number_after_marker(sentence, "隔成").or_else(|| {
        let at = sentence.find('格')?;
        let before = &sentence[..at];
        let digits = before
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit() || "零一二三四五六七八九十两".contains(*c))
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>();
        crate::advisory_diagnostics::parse_number(&digits)
    })?;
    if columns < 2 || rows < 2 || cells == columns * rows {
        return None;
    }
    Some(rule_finding(
        "grid_count_mismatch",
        "HIGH",
        sentence,
        format!(
            "写横{columns}竖{rows}，却隔成{cells}格；{columns}×{rows}={}",
            columns * rows
        ),
        "把格子数改成与横竖一致的数，或改写横竖的数目",
    ))
}

const FRESHNESS: [&str; 8] = [
    "断口还新",
    "断口很新",
    "锈还没长",
    "锈未长",
    "血迹未干",
    "土还松",
    "漆还亮",
    "新茬",
];

fn age_freshness_finding(sentence: &str) -> Option<Value> {
    if !sentence.contains("年") {
        return None;
    }
    let age_at = sentence.find('年')?;
    let before = &sentence[..age_at];
    let digits = before
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit() || "零一二三四五六七八九十两".contains(*c))
        .collect::<String>()
        .chars()
        .rev()
        .collect::<String>();
    let age = crate::advisory_diagnostics::parse_number(&digits)?;
    if age < 10 {
        return None;
    }
    let fresh = FRESHNESS
        .iter()
        .find(|phrase| sentence.contains(**phrase))?;
    Some(rule_finding(
        "age_freshness_conflict",
        "HIGH",
        sentence,
        format!("同一句里写了{age}年，又写“{fresh}”；{age}年的东西不该是新的"),
        "把年代改小，或删掉“还新/未干/未长”这类新鲜痕迹",
    ))
}

/// Four-digit years that appear as the last segment of a coded identifier.
fn coded_identifier_years(text: &str) -> BTreeSet<String> {
    let mut years = BTreeSet::new();
    for (index, _) in text.match_indices(|character: char| character.is_ascii_digit()) {
        let digits = text[index..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>();
        if digits.len() != 4 {
            continue;
        }
        let year = digits.parse::<i64>().unwrap_or_default();
        if !(1900..=2100).contains(&year) {
            continue;
        }
        let before = text[..index].trim_end();
        let Some(without_dash) = before.strip_suffix('-') else {
            continue;
        };
        let middle = without_dash.rsplit('-').next().unwrap_or_default().trim();
        if !middle.is_empty() && middle.chars().all(|character| character.is_ascii_digit()) {
            years.insert(digits);
        }
    }
    years
}

/// The year a sentence claims as a year, if it does.
fn year_claimed_in(sentence: &str) -> Option<String> {
    let mut rest = sentence;
    while let Some(at) = rest.find('年') {
        let before = &rest[..at];
        let year = before
            .chars()
            .rev()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>();
        if year.len() == 4 {
            return Some(year);
        }
        rest = &rest[at + '年'.len_utf8()..];
    }
    None
}

/// Flag a countdown to an evening cutoff after the narrative passes it,
/// unless the text establishes a new deadline or extension.
fn elapsed_deadline_countdown(body: &str, spans: &[(usize, usize)]) -> Option<String> {
    const EVENING: &[&str] = &["今晚", "今夜", "今天晚上"];
    const NEXT_DAY: &[&str] = &["第二天", "次日", "翌日", "隔天"];
    const EARLY_MORNING: &[&str] = &["凌晨", "深夜"];
    const NEW_DEADLINE: &[&str] = &[
        "延期到", "期限改到", "期限延至", "期限顺延", "新的截止时间", "新期限是", "重新设定期限",
    ];
    let mut cutoff = None;
    let mut next_day = false;
    for (index, &(start, end)) in spans.iter().enumerate() {
        let sentence = &body[start..end];
        next_day |= NEXT_DAY.iter().any(|marker| sentence.contains(marker));
        next_day |= matches!(cutoff, Some(12 | 24))
            && EARLY_MORNING.iter().any(|marker| {
                sentence
                    .strip_prefix(marker)
                    .and_then(clock_hour)
                    .is_some_and(|(current, _)| (1..=5).contains(&current))
            });
        if NEW_DEADLINE.iter().any(|marker| sentence.contains(marker)) {
            cutoff = None;
        }
        for marker in EVENING {
            if let Some((hour, rest)) = sentence
                .split_once(marker)
                .and_then(|(_, rest)| clock_hour(rest))
            {
                if rest.starts_with("前") || rest.starts_with("之前") {
                    cutoff = Some(hour);
                    next_day = false;
                }
            }
        }
        let Some(hour) = cutoff else { continue };
        let still_counting = next_day
            && sentence.split(['离', '距']).skip(1).any(|relative| {
                let remaining = relative.strip_prefix("截止").or_else(|| {
                    clock_hour(relative).and_then(|(target, rest)| (target == hour).then_some(rest))
                });
                remaining.is_some_and(|rest| {
                    ["还有", "还剩", "只剩", "仅剩", "不到"]
                        .iter()
                        .any(|cue| rest.starts_with(cue))
                })
            });
        if still_counting {
            return Some(unique_quote_ending_at(body, spans, index).unwrap_or(sentence).to_owned());
        }
    }
    None
}

fn clock_hour(text: &str) -> Option<(i64, &str)> {
    let (hour, rest) = text.split_once('点')?;
    let hour = hour.trim();
    if hour.chars().count() > 2 {
        return None;
    }
    let number = if hour == "两" {
        2
    } else {
        hour.parse::<i64>().ok().or_else(|| chinese_hour(hour))?
    };
    (1..=24).contains(&number).then_some((number, rest))
}

/// The chapter's countdown sentence and how many minutes its end misses the
/// nearest deadline the chapter states.
fn countdown_mismatch(body: &str) -> Option<(String, i64)> {
    let (quote, seconds) = sentence_spans(body).into_iter().find_map(|(start, end)| {
        let sentence = body[start..end].trim();
        countdown_seconds(sentence).map(|seconds| (sentence.to_owned(), seconds))
    })?;
    let clock = first_clock(body)?;
    let deadline = first_deadline(&quote).or_else(|| first_deadline(body))?;
    let end = (clock + seconds / 60).rem_euclid(24 * 60);
    let difference = (end - deadline).abs();
    let mismatch = difference.min(24 * 60 - difference);
    Some((quote, mismatch))
}

/// A countdown written HH:MM:SS somewhere in `text`, as seconds.
fn countdown_seconds(text: &str) -> Option<i64> {
    let characters = text.chars().collect::<Vec<_>>();
    for start in 0..characters.len() {
        let Some((hours, next)) = digits_at(&characters, start) else {
            continue;
        };
        if next + 2 >= characters.len() || characters[next] != ':' {
            continue;
        }
        let Some((minutes, next)) = digits_at(&characters, next + 1) else {
            continue;
        };
        if next + 2 >= characters.len() || characters[next] != ':' {
            continue;
        }
        let Some((seconds, next)) = digits_at(&characters, next + 1) else {
            continue;
        };
        let continues = characters
            .get(next)
            .is_some_and(|character| character.is_ascii_digit() || *character == ':');
        if !continues && hours <= 48 && minutes < 60 && seconds < 60 {
            return Some(hours * 3600 + minutes * 60 + seconds);
        }
    }
    None
}

/// One or two digits at `start`, as a number and the index after them.
fn digits_at(characters: &[char], start: usize) -> Option<(i64, usize)> {
    let mut index = start;
    while index < characters.len() && characters[index].is_ascii_digit() && index - start < 2 {
        index += 1;
    }
    if index == start {
        return None;
    }
    let digits = characters[start..index].iter().collect::<String>();
    Some((digits.parse().ok()?, index))
}

/// The first HH:MM clock in the body, as minutes past midnight.
fn first_clock(body: &str) -> Option<i64> {
    let characters = body.chars().collect::<Vec<_>>();
    for start in 0..characters.len() {
        let Some((hours, next)) = digits_at(&characters, start) else {
            continue;
        };
        if hours >= 24 || next >= characters.len() || characters[next] != ':' {
            continue;
        }
        let Some((minutes, next)) = digits_at(&characters, next + 1) else {
            continue;
        };
        let further = characters
            .get(next)
            .is_some_and(|character| character.is_ascii_digit() || *character == ':');
        if minutes < 60 && !further {
            return Some(hours * 60 + minutes);
        }
    }
    None
}

/// The first deadline the chapter names ("凌晨四点", "今晚十二点前"), as
/// minutes past midnight.
fn first_deadline(body: &str) -> Option<i64> {
    for (marker, offset) in [
        ("凌晨", 0),
        ("早上", 0),
        ("上午", 0),
        ("中午", 12),
        ("下午", 12),
        ("晚上", 12),
        ("今晚", 12),
    ] {
        let Some(at) = body.find(marker) else {
            continue;
        };
        let rest = &body[at + marker.len()..];
        let Some(hour) = rest
            .chars()
            .take_while(|character| *character != '点')
            .collect::<String>()
            .trim()
            .parse::<i64>()
            .ok()
            .or_else(|| chinese_hour(&rest.chars().take_while(|c| *c != '点').collect::<String>()))
        else {
            continue;
        };
        if hour <= 12 {
            return Some(((hour + offset) % 24) * 60);
        }
    }
    None
}

/// A spelled-out hour up to twelve ("四" → 4, "十二" → 12).
fn chinese_hour(text: &str) -> Option<i64> {
    let text = text.trim();
    if text == "十" {
        return Some(10);
    }
    let digits = [
        ("一", 1),
        ("二", 2),
        ("三", 3),
        ("四", 4),
        ("五", 5),
        ("六", 6),
        ("七", 7),
        ("八", 8),
        ("九", 9),
    ];
    if let Some(rest) = text.strip_prefix('十') {
        return digits
            .iter()
            .find(|(word, _)| *word == rest)
            .map(|(_, value)| 10 + value);
    }
    digits
        .iter()
        .find(|(word, _)| *word == text)
        .map(|(_, value)| *value)
}

pub(crate) fn numbered_body_sentences(body: &str) -> Vec<Value> {
    sentence_spans(body)
        .into_iter()
        .enumerate()
        .map(|(number, (start, end))| json!({"number":number,"text":&body[start..end]}))
        .collect()
}

pub(crate) fn continuity_anchors(body: &str) -> Vec<String> {
    const MAX_ANCHORS: usize = 96;
    let candidates = body
        .split(['。', '！', '？', '，', '；', '：', '、', '\n'])
        .map(|clause| {
            let chars = clause.chars().collect::<Vec<_>>();
            chars
                .windows(4)
                .filter(|window| window.iter().copied().all(is_han))
                .filter_map(|window| {
                    let anchor = window.iter().collect::<String>();
                    let specificity = telling_pairs(&anchor).len();
                    (specificity >= 2).then_some((anchor, specificity))
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let mut frequency = BTreeMap::new();
    for (anchor, _) in candidates.iter().flatten() {
        *frequency.entry(anchor.as_str()).or_insert(0_usize) += 1;
    }
    let mut seen = BTreeSet::new();
    let mut selected = Vec::new();
    for sentence in &candidates {
        let mut ranked = sentence
            .iter()
            .filter(|(anchor, _)| frequency[anchor.as_str()] <= 2)
            .collect::<Vec<_>>();
        ranked.sort_by_key(|(anchor, specificity)| {
            (frequency[anchor.as_str()], std::cmp::Reverse(*specificity))
        });
        selected.extend(
            ranked
                .into_iter()
                .filter_map(|(anchor, _)| seen.insert(anchor).then_some(anchor))
                .take(2),
        );
    }
    if selected.len() > MAX_ANCHORS {
        return (0..MAX_ANCHORS)
            .map(|i| selected[i * selected.len() / MAX_ANCHORS].clone())
            .collect();
    }
    selected.into_iter().cloned().collect()
}

pub(crate) fn add_recalled_continuity_prose(
    prior: &mut Vec<Value>,
    chapters: &[&crate::repositories::ops::ContinuityChapter],
    body: &str,
) {
    const MAX_WINDOWS: usize = 12;
    const MAX_QUOTED_CHARS: usize = 4_800;
    const MAX_SENTENCE_CHARS: usize = 240;
    let current_chars = body.chars().collect::<Vec<_>>();
    let phrases = current_chars
        .windows(4)
        .filter(|window| window.iter().copied().all(is_han))
        .map(|window| window.iter().collect::<String>())
        .filter(|phrase| telling_pairs(phrase).len() >= 2)
        .collect::<BTreeSet<_>>();
    let current_pairs = sentence_spans(body)
        .into_iter()
        .map(|(start, end)| telling_pairs(&body[start..end]))
        .filter(|pairs| pairs.len() >= 4)
        .collect::<Vec<_>>();
    let mut passages = Vec::new();
    let mut outcome_sentences = BTreeMap::new();
    for (chapter_index, chapter) in chapters.iter().enumerate() {
        let existing = prior
            .iter()
            .find(|entry| entry["chapterNo"] == chapter.chapter_no);
        if existing.is_some_and(|entry| entry["chapterId"] != chapter.chapter_id) {
            continue;
        }
        let visible = existing
            .and_then(|entry| entry["sentences"].as_array())
            .map_or(0, Vec::len);
        let spans = sentence_spans(&chapter.body);
        let outcome_byte = chapter
            .outcome_end
            .and_then(|end| chapter.body.char_indices().nth(end.saturating_sub(1)))
            .map(|(byte, _)| byte);
        for (number, &(start, end)) in spans.iter().enumerate().skip(visible) {
            let sentence = &chapter.body[start..end];
            if sentence.chars().count() > MAX_SENTENCE_CHARS {
                continue;
            }
            if outcome_byte.is_some_and(|byte| (start..end).contains(&byte)) {
                // A recorded outcome needs no vocabulary overlap to reach review.
                passages.push((usize::MAX, 0, chapter.chapter_no, chapter_index, number));
                outcome_sentences.insert(chapter_index, number);
                continue;
            }
            let chars = sentence.chars().collect::<Vec<_>>();
            let hits = chars
                .windows(4)
                .filter(|window| window.iter().copied().all(is_han))
                .map(|window| window.iter().collect::<String>())
                .filter(|phrase| phrases.contains(phrase))
                .count();
            if hits == 0 {
                continue;
            }
            let pairs = telling_pairs(sentence);
            let shared = current_pairs
                .iter()
                .map(|other| pairs.intersection(other).count())
                .max()
                .unwrap_or_default();
            if shared >= 4 {
                passages.push((shared, hits, chapter.chapter_no, chapter_index, number));
            }
        }
    }
    passages.sort_by_key(|&(shared, hits, chapter, _, number)| {
        std::cmp::Reverse((shared, hits, chapter, number))
    });
    let mut windows: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    let mut used = 0;
    for (_, _, _, chapter, number) in passages {
        let selected = windows.entry(chapter).or_default();
        if selected.len() >= 15 || selected.contains(&number) {
            continue;
        }
        selected.extend(number.saturating_sub(1)..=number.saturating_add(1));
        used += 1;
        if used == MAX_WINDOWS {
            break;
        }
    }
    let mut quote_chars = 0;
    for (index, numbers) in windows {
        let chapter = &chapters[index];
        let existing = prior
            .iter_mut()
            .find(|entry| entry["chapterNo"] == chapter.chapter_no);
        if existing
            .as_ref()
            .is_some_and(|entry| entry["chapterId"] != chapter.chapter_id)
        {
            continue;
        }
        let visible = existing
            .as_ref()
            .and_then(|entry| entry["sentences"].as_array())
            .map_or(0, Vec::len);
        let sentences = sentence_spans(&chapter.body)
            .into_iter()
            .enumerate()
            .filter(|(number, _)| *number >= visible && numbers.contains(number))
            .filter_map(|(number, (start, end))| {
                let text = &chapter.body[start..end];
                let len = text.chars().count();
                if len > MAX_SENTENCE_CHARS || quote_chars + len > MAX_QUOTED_CHARS {
                    return None;
                }
                quote_chars += len;
                Some(json!({"number":number,"text":text}))
            })
            .collect::<Vec<_>>();
        if sentences.is_empty() {
            continue;
        }
        let outcome_sentence = outcome_sentences.get(&index).copied().filter(|number| {
            sentences
                .iter()
                .any(|sentence| sentence["number"] == json!(number))
        });
        let source = json!({"chapterId":chapter.chapter_id,"finalRef":chapter.final_ref});
        let entry = if let Some(entry) = existing {
            if let Some(existing) = entry["sentences"].as_array_mut() {
                existing.extend(sentences);
                existing.sort_by_key(|sentence| sentence["number"].as_u64());
            }
            entry["source"] = source;
            entry["excerpts"] = json!(true);
            entry
        } else {
            prior.push(
                json!({"chapterNo":chapter.chapter_no,"chapterId":chapter.chapter_id,
                             "source":source,"excerpts":true,"sentences":sentences}),
            );
            prior
                .last_mut()
                .expect("the recalled chapter was just added")
        };
        if let Some(number) = outcome_sentence {
            entry["recordedOutcomeSentence"] = json!(number);
        }
    }
}

fn numbered_prior_sentence(chapter: &Value, number: usize) -> Option<&str> {
    chapter["sentences"]
        .as_array()?
        .iter()
        .find(|sentence| sentence["number"].as_u64() == Some(number as u64))?["text"]
        .as_str()
}

/// Candidate pairs for the model to judge, including actions outside the
/// verb list and restatements that rearrange the same result.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReusedPassage {
    chapter: i64,
    prior_sentence: usize,
    sentence: usize,
}

pub(crate) fn recurring_outcome_candidates(
    prior: &[Value],
    current: &[Value],
    minimum_pairs: usize,
) -> Vec<ReusedPassage> {
    let number = |sentence: &Value| usize::try_from(sentence["number"].as_u64()?).ok();
    let earlier = prior
        .iter()
        .flat_map(|chapter| {
            chapter["sentences"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|sentence| {
                    let pairs = telling_pairs(sentence["text"].as_str()?);
                    (pairs.len() >= minimum_pairs).then_some((
                        chapter["chapterNo"].as_i64()?,
                        number(sentence)?,
                        pairs,
                    ))
                })
        })
        .collect::<Vec<_>>();
    let mut matches = current
        .iter()
        .filter_map(|sentence| {
            let pairs = telling_pairs(sentence["text"].as_str()?);
            if pairs.len() < minimum_pairs {
                return None;
            }
            let (score, chapter, prior_sentence) = earlier
                .iter()
                .filter_map(|(chapter, number, prior_pairs)| {
                    let shared = pairs.intersection(prior_pairs).count();
                    let shorter = pairs.len().min(prior_pairs.len());
                    (shared >= minimum_pairs && shared * 2 >= shorter)
                        .then_some((shared, *chapter, *number))
                })
                .max_by_key(|(shared, chapter, _)| (*shared, *chapter))?;
            Some((
                score,
                ReusedPassage {
                    chapter,
                    prior_sentence,
                    sentence: number(sentence)?,
                },
            ))
        })
        .collect::<Vec<_>>();
    matches.sort_by_key(|(shared, _)| std::cmp::Reverse(*shared));
    matches
        .into_iter()
        .take(8)
        .map(|(_, candidate)| candidate)
        .collect()
}

/// Round 13 remaining defect: a replayed short action (塞底片、跳校验码) shares
/// only three telling pairs a sentence, so the fixed eight never offered it
/// to the check and the fixed six missed it until confirmation. Three still
/// needs a near-identical four-character run.
pub(crate) const REPLAY_SENTENCE_PAIRS: usize = 3;

/// Batch 36: the result-change cues a repeated action uses when it now ends
/// differently. They are cues, not a content vocabulary; the acceptance's
/// finger test ("没有回弹", "无阻力") is a progression, not the same event.
/// Batch 38: "第一次" and "头一回" are deliberately absent. They often
/// introduce a repeated event as if it were new, which is the defect the
/// check exists to catch, not a new result.
const NEW_RESULT_CUES: [&str; 8] = [
    "没有",
    "没摸到",
    "没回弹",
    "不再",
    "却",
    "反而",
    "无阻力",
    "失效",
];

fn states_a_new_result(current: &str, prior: &str) -> bool {
    NEW_RESULT_CUES
        .iter()
        .any(|cue| current.contains(cue) && !prior.contains(cue))
}

/// A scene with two material beats in the same order merits a local rewrite
/// even when they are not among the fixed physical transition verbs.
pub(crate) fn replayed_passage_findings(prior: &[Value], body: &str) -> Vec<Value> {
    let spans = sentence_spans(body);
    let mut matches =
        recurring_outcome_candidates(prior, &numbered_body_sentences(body), REPLAY_SENTENCE_PAIRS);
    matches.sort_by_key(|hit| hit.sentence);
    let mut findings = Vec::new();
    let mut next = 0;
    for (index, first) in matches.iter().enumerate() {
        let start = first.sentence;
        if start < next {
            continue;
        }
        for second in &matches[index + 1..] {
            let end = second.sentence;
            if end - start > 8 {
                break;
            }
            if first.chapter != second.chapter
                || !second
                    .prior_sentence
                    .checked_sub(first.prior_sentence)
                    .is_some_and(|gap| (1..=8).contains(&gap))
            {
                continue;
            }
            let quote = &body[spans[start].0..spans[end].1];
            let context = &body[spans[start.saturating_sub(1)].0..spans[end].1];
            if quote.chars().count() > 320
                || body.matches(quote).count() != 1
                || ["回忆", "回想", "想起", "复述", "转述"]
                    .iter()
                    .any(|word| context.contains(word))
            {
                continue;
            }
            let earlier = prior
                .iter()
                .find(|chapter| chapter["chapterNo"] == first.chapter);
            let earlier_quote = |index| {
                earlier
                    .and_then(|chapter| numbered_prior_sentence(chapter, index))
                    .unwrap_or("")
            };
            let first_quote = earlier_quote(first.prior_sentence);
            let last_quote = earlier_quote(second.prior_sentence);
            if states_a_new_result(quote, &format!("{first_quote}{last_quote}")) {
                continue;
            }
            let mut finding = rule_finding("repeated_event", "HIGH", quote,
                format!("第 {} 章已依次写过「{first_quote}」和「{last_quote}」。请核对这段是否重演了同一组动作或结果。", first.chapter),
                "从已经发生的场面之后写起，保留这里新增的行动、证据或后果。只换同义词不算改：删去重演的动作，从它的结果写起。若是有意重试，写清新的触发原因。");
            finding["comparison"] = json!({
                "chapter":first.chapter,"firstSentence":first.prior_sentence,"lastSentence":second.prior_sentence
            });
            findings.push(finding);
            next = end + 1;
            break;
        }
        if findings.len() == 2 {
            break;
        }
    }
    findings
}

pub(crate) fn recurring_transition_candidates(prior: &[Value], current: &[Value]) -> Vec<Value> {
    const ACTIONS: &[&str] = &[
        "弹开",
        "打开",
        "开启",
        "解开",
        "揭开",
        "发现",
        "取出",
        "交出",
        "承认",
        "夺回",
        "坍塌",
        "烧起来",
        "脱手飞出",
        "露出",
    ];
    fn action_context(text: &str, action: &str) -> Option<String> {
        let (before, _) = text.rsplit_once(action)?;
        let clause = before.rsplit(['，', '。', '；', '！', '？']).next()?;
        let chars = clause.chars().collect::<Vec<_>>();
        Some(chars[chars.len().saturating_sub(12)..].iter().collect())
    }
    let history = prior
        .iter()
        .flat_map(|chapter| {
            chapter["sentences"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|sentence| {
                    (
                        &chapter["chapterNo"],
                        &sentence["number"],
                        sentence["text"].as_str().unwrap_or(""),
                    )
                })
        })
        .collect::<Vec<_>>();
    current
        .iter()
        .filter_map(|sentence| {
            let text = sentence["text"].as_str()?;
            ACTIONS.iter().find_map(|action| {
                let subject = action_context(text, action)?;
                let chars = subject.chars().collect::<Vec<_>>();
                let width = if *action == "脱手飞出" { 2 } else { 4 };
                let anchors = chars
                    .windows(width)
                    .filter(|word| word.iter().copied().all(is_han))
                    .map(|word| word.iter().collect::<String>())
                    .collect::<Vec<_>>();
                history
                    .iter()
                    .find_map(|(chapter, prior_sentence, earlier)| {
                        let context = action_context(earlier, action)?;
                        let anchor = anchors
                            .iter()
                            .find(|anchor| context.contains(anchor.as_str()))?;
                        Some(json!({"sentence":sentence["number"],"chapter":chapter,
                            "priorSentence":prior_sentence,"action":action,"sharedWording":anchor}))
                    })
            })
        })
        .take(8)
        .collect()
}

/// Two matching outcomes in the same narrow interval merit a rewrite even
/// when the model overlooks the repeated sequence.
pub(crate) fn replayed_transition_findings(prior: &[Value], body: &str) -> Vec<Value> {
    let spans = sentence_spans(body);
    let current = numbered_body_sentences(body);
    let candidates = recurring_transition_candidates(prior, &current);
    candidates.windows(2).filter_map(|pair| {
        let (first, second) = (&pair[0], &pair[1]);
        if first["chapter"] != second["chapter"] || first["action"] == second["action"] {
            return None;
        }
        let destructive = [first, second].iter().any(|event| matches!(event["action"].as_str(), Some("烧起来" | "坍塌")));
        let nearby = |key: &str| second[key].as_u64()?.checked_sub(first[key].as_u64()?).filter(|gap| (1..=3).contains(gap));
        if !destructive || nearby("sentence").is_none() || nearby("priorSentence").is_none() {
            return None;
        }
        let from = usize::try_from(first["sentence"].as_u64()?).ok()?;
        let to = usize::try_from(second["sentence"].as_u64()?).ok()?;
        let passage = &body[spans[from].0..spans[to].1];
        let context = &body[spans[from.saturating_sub(1)].0..spans[to].1];
        if body.matches(passage).count() != 1
            || ["回忆", "回想", "想起", "如同上次"].iter().any(|mark| context.contains(mark))
        {
            return None;
        }
        // Batch 38: the same two actions landing on a new result are a
        // progression, not a replay.
        let earlier_chapter = prior
            .iter()
            .find(|chapter| chapter["chapterNo"] == first["chapter"]);
        let earlier_text = |event: &Value| {
            earlier_chapter
                .and_then(|chapter| {
                    numbered_prior_sentence(
                        chapter,
                        usize::try_from(event["priorSentence"].as_u64()?).ok()?,
                    )
                })
                .unwrap_or("")
        };
        if states_a_new_result(
            passage,
            &format!("{}{}", earlier_text(first), earlier_text(second)),
        ) {
            return None;
        }
        let mut finding = rule_finding("repeated_event", "HIGH", passage,
            format!("第 {} 章已经先后写了「{}」和「{}」，本章同一小段再次按原顺序发生。", first["chapter"], first["action"].as_str()?, second["action"].as_str()?),
            "从前章已发生的结果往前写。若故事确实安排再次发生，交代造成重演的变化以及新的后果。");
        finding["comparison"] = json!({
            "chapter":first["chapter"],"firstSentence":first["priorSentence"],"lastSentence":second["priorSentence"]
        });
        Some(finding)
    }).take(2).collect()
}

struct SpokenParagraph {
    start: usize,
    end: usize,
    words: BTreeSet<(char, char)>,
    question: bool,
}

fn spoken_paragraphs(body: &str) -> Vec<SpokenParagraph> {
    let mut offset = 0;
    body.split_inclusive('\n')
        .filter_map(|line| {
            let start = offset;
            offset += line.len();
            let speech = line
                .split('“')
                .skip(1)
                .filter_map(|segment| segment.split_once('”').map(|(text, _)| text))
                .collect::<String>();
            let chars = speech
                .chars()
                .filter(|&c| {
                    is_han(c) && (!COMMON_CHARACTERS.contains(c) || matches!(c, '不' | '没'))
                })
                .collect::<Vec<_>>();
            if chars.len() < 5 {
                return None;
            }
            Some(SpokenParagraph {
                start,
                end: start + line.trim_end().len(),
                words: chars.windows(2).map(|pair| (pair[0], pair[1])).collect(),
                question: speech.ends_with('？'),
            })
        })
        .collect()
}

/// Repeated disclosures can be restated without repeating a physical verb.
/// These matches request a rewrite and still require independent confirmation
/// before a chapter can be held for review.
pub(crate) fn replayed_dialogue_findings(
    history: &[Value],
    bodies: &[String],
    body: &str,
) -> Vec<Value> {
    let prior = history
        .iter()
        .zip(bodies)
        .map(|(chapter, text)| {
            let excerpt_end = text
                .char_indices()
                .nth(4_000)
                .map_or(text.len(), |(index, _)| index);
            let text = &text[..excerpt_end];
            (&chapter["chapterNo"], text, spoken_paragraphs(text))
        })
        .collect::<Vec<_>>();
    let current = spoken_paragraphs(body);
    let overlap = |left: &SpokenParagraph, right: &SpokenParagraph, minimum, tenths| {
        left.words.intersection(&right.words).count() >= minimum
            && pairs_overlap(&left.words, &right.words, tenths)
    };
    let mut next_offset = 0;
    current
        .iter()
        .enumerate()
        .filter_map(|(index, line)| {
            if line.start < next_offset {
                return None;
            }
            let (chapter, prior_body, previous, end) =
                prior.iter().find_map(|(chapter, text, lines)| {
                    lines.iter().enumerate().find_map(|(prior_index, earlier)| {
                        if line.question && earlier.question && overlap(line, earlier, 4, 4) {
                            let answer = current.get(index + 1)?;
                            let prior_answer = lines.get(prior_index + 1)?;
                            if !answer.question
                                && !prior_answer.question
                                && answer.start - line.end <= 150
                                && prior_answer.start - earlier.end <= 150
                                && overlap(answer, prior_answer, 4, 4)
                            {
                                return Some((
                                    chapter,
                                    *text,
                                    &text[earlier.start..prior_answer.end],
                                    answer.end,
                                ));
                            }
                        }
                        if !line.question && !earlier.question && overlap(line, earlier, 7, 8) {
                            return Some((
                                chapter,
                                *text,
                                &text[earlier.start..earlier.end],
                                line.end,
                            ));
                        }
                        None
                    })
                })?;
            let quote = &body[line.start..end];
            if body.matches(quote).count() != 1
                || ["回忆", "回想", "复述", "转述"]
                    .iter()
                    .any(|word| quote.contains(word))
            {
                return None;
            }
            // Batch 38: the same exchange reaching a new result is not a
            // repeated disclosure.
            if states_a_new_result(quote, previous) {
                return None;
            }
            next_offset = end;
            let mut finding = rule_finding(
                "repeated_event",
                "HIGH",
                quote,
                format!(
                    "第 {} 章已在对话中交代过「{previous}」。请核对本章是否重新揭示了同一事实。",
                    chapter
                ),
                "保留对话真正带来的新信息和后果。若角色是在转述已知事实，写明转述的对象与目的。",
            );
            finding["comparison"] = json!({"chapter":chapter,"quote":previous});
            if let Some((first, last)) = numbered_passage_range(prior_body, previous) {
                finding["comparison"]["firstSentence"] = json!(first);
                finding["comparison"]["lastSentence"] = json!(last);
            }
            Some(finding)
        })
        .take(3)
        .collect()
}

pub(crate) fn exact_punctuation_matched_quote<'a>(
    sentence: &'a str,
    reported: &str,
) -> Option<&'a str> {
    let normalize = |text: &str| {
        text.chars()
            .filter(|character| !character.is_whitespace())
            .map(|character| match character {
                '，' => ',',
                '。' => '.',
                '！' => '!',
                '？' => '?',
                '：' => ':',
                '；' => ';',
                '“' | '”' => '"',
                other => other,
            })
            .collect::<String>()
    };
    let needle = normalize(reported);
    if needle.is_empty() {
        return None;
    }
    let normalized = normalize(sentence);
    let mut matches = normalized.match_indices(&needle);
    let (offset, _) = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    let mut original = sentence
        .char_indices()
        .filter(|(_, character)| !character.is_whitespace());
    let (start, _) = original.nth(normalized[..offset].chars().count())?;
    let end = match needle.chars().count() - 1 {
        0 => start + sentence[start..].chars().next()?.len_utf8(),
        rest => original
            .nth(rest - 1)
            .map(|(end, character)| end + character.len_utf8())?,
    };
    Some(&sentence[start..end])
}

pub(crate) fn numbered_passage_range(body: &str, passage: &str) -> Option<(usize, usize)> {
    let exact = exact_punctuation_matched_quote(body, passage)?;
    let start = body.find(exact)?;
    let end = start + exact.len();
    let spans = sentence_spans(body);
    let first = spans
        .iter()
        .position(|&(from, to)| from <= start && start < to)?;
    let last = spans
        .iter()
        .position(|&(from, to)| from < end && end <= to)?;
    Some((first, last))
}

/// G8 (2026-12-08): a REPEATED_EVENT is only proven when the two outcomes are
/// the same result, not merely the same action. A chapter that repeats a
/// gesture but ends somewhere new has a new consequence, and holding it as a
/// replay loses a good chapter. The outcomes prove a replay when they share at
/// least three telling character pairs; a short outcome (fewer pairs) is the
/// same result when at least two of its pairs and half of them are shared.
/// RV-05 (2026-12-31): a containment relationship alone is not proof — the
/// longer side must not add three or more new telling pairs, otherwise a new
/// consequence tacked onto the repeated outcome would be misjudged as replay.
pub(crate) fn same_completed_outcome(prior: &str, current: &str) -> bool {
    if prior.is_empty() || current.is_empty() {
        return false;
    }
    if prior == current {
        return true;
    }
    let prior_pairs = telling_pairs(prior);
    let current_pairs = telling_pairs(current);
    if current.contains(prior) {
        // The new outcome repeats the prior one and may append a fresh
        // consequence; only treat it as replay when the added wording carries
        // fewer than three new telling pairs.
        let added_pairs = current_pairs.difference(&prior_pairs).count();
        return added_pairs < 3;
    }
    if prior.contains(current) {
        // The new outcome only restates part of the prior outcome: nothing new
        // happened, so it is the same completed outcome.
        return true;
    }
    let shared = prior_pairs.intersection(&current_pairs).count();
    let shorter = prior_pairs.len().min(current_pairs.len());
    shared >= 3 || (shared >= 2 && shared * 2 >= shorter)
}

/// `prior_is_formal_source` says the prior quote was located through the
/// chapter's formal source (its recorded event) rather than the prose
/// excerpt. That record already states a completed outcome, so a re-telling
/// bound to it is a replay even when the new wording shares no phrase; the
/// outcome comparison only guards repeats of prose.
pub(crate) fn has_grounded_continuity_proof(issue: &Value, prior_is_formal_source: bool) -> bool {
    let evidence = &issue["hardEvidence"];
    let relation_matches = matches!(
        (issue["kind"].as_str(), evidence["relation"].as_str()),
        (Some("REPEATED_EVENT"), Some("COMPLETED_OUTCOME_REPLAYED"))
            | (Some("STATE_CONFLICT"), Some("INCOMPATIBLE_STATES"))
    );
    if !relation_matches {
        return false;
    }
    if issue["kind"] == "REPEATED_EVENT" {
        let persistence = |text: &str| {
            [
                "还在原处",
                "仍在原处",
                "还在原位",
                "仍在原位",
                "还留在原处",
                "仍留在原处",
                "没有挪动",
            ]
            .iter()
            .any(|state| text.contains(state))
        };
        let outcome = evidence["currentOutcome"].as_str().unwrap_or_default();
        let passage = issue["currentQuote"].as_str().unwrap_or_default();
        let earlier_clause = exact_punctuation_matched_quote(passage, outcome)
            .and_then(|exact| passage.find(exact))
            .and_then(|start| {
                passage[..start]
                    .rsplit(['。', '！', '？', '；', '但', '却'])
                    .next()
            })
            .unwrap_or_default();
        // The result can be phrased as a short continuation of the
        // preceding state clause. A separate later action has its own proof.
        if persistence(outcome) || (!outcome.contains(['但', '却']) && persistence(earlier_clause))
        {
            return false;
        }
    }
    let exact_outcome = |quote: &str, outcome: &str| {
        let outcome = evidence[outcome].as_str().unwrap_or("");
        outcome.chars().count() >= 4
            && issue[quote]
                .as_str()
                .is_some_and(|text| exact_punctuation_matched_quote(text, outcome).is_some())
    };
    if !exact_outcome("priorQuote", "priorOutcome")
        || !exact_outcome("currentQuote", "currentOutcome")
    {
        return false;
    }
    if issue["kind"] != "STATE_CONFLICT" {
        return prior_is_formal_source
            || same_completed_outcome(
                evidence["priorOutcome"].as_str().unwrap_or_default(),
                evidence["currentOutcome"].as_str().unwrap_or_default(),
            );
    }
    let Some(subject) = evidence["subject"]
        .as_str()
        .filter(|name| name.chars().count() >= 2)
    else {
        return false;
    };
    let subject_tail = |key: &str| {
        let quote = issue[key].as_str()?;
        let exact = exact_punctuation_matched_quote(quote, subject)?;
        let tail = quote.get(quote.find(exact)? + exact.len()..)?;
        Some(tail)
    };
    let (Some(prior), Some(current)) = (subject_tail("priorQuote"), subject_tail("currentQuote"))
    else {
        return false;
    };
    let component = |tail: &str| {
        let ordinal = tail.strip_prefix('第')?;
        let boundary = ordinal.find(|character: char| {
            !character.is_ascii_digit() && !"一二三四五六七八九十两".contains(character)
        })?;
        let (number, rest) = ordinal.split_at(boundary);
        let unit = rest.chars().next()?;
        (!number.is_empty() && "节层排室格指枚段".contains(unit)).then(|| (number.to_owned(), unit))
    };
    if let (Some((prior_number, prior_unit)), Some((current_number, current_unit))) =
        (component(prior), component(current))
    {
        if prior_unit == current_unit && prior_number != current_number {
            return false;
        }
    }
    evidence["priorOutcome"] != evidence["currentOutcome"]
}

/// An independent reviewer may clear a suspicion when its two exact passages
/// show a transition, a different referent, or a material new consequence.
pub(crate) fn grounded_continuity_dismissals(
    reported: &[Value],
    candidates: &[Value],
    prior: &[Value],
) -> BTreeSet<usize> {
    let locate = exact_punctuation_matched_quote;
    reported
        .iter()
        .filter_map(|item| {
            if !matches!(
                item["relation"].as_str(),
                Some(
                    "SHOWN_TRANSITION"
                        | "DIFFERENT_REFERENT"
                        | "NEW_MATERIAL_OUTCOME"
                        | "ESTABLISHED_PREMISE"
                )
            ) {
                return None;
            }
            let index = usize::try_from(item["number"].as_u64()?).ok()?;
            let candidate = candidates
                .iter()
                .find(|candidate| candidate["candidateNumber"] == item["number"])?;
            locate(
                candidate["currentPassage"].as_str()?,
                item["currentQuote"].as_str()?,
            )?;
            let evidence = &candidate["earlierEvidence"];
            let chapter = prior_chapter_number(evidence)?.as_i64()?;
            let source = prior.iter().find(|entry| entry["chapterNo"] == chapter)?;
            if evidence
                .get("priorSource")
                .is_some_and(|expected| expected != &source["source"])
            {
                return None;
            }
            let quote = item["earlierQuote"].as_str()?;
            let sentences = source["sentences"].as_array()?;
            sentences
                .iter()
                .any(|sentence| {
                    sentence["text"]
                        .as_str()
                        .is_some_and(|text| locate(text, quote).is_some())
                        && sentence["number"].as_u64().is_some_and(|number| {
                            continuity_prior_passage_matches(evidence, number, quote)
                        })
                })
                .then_some(index)
        })
        .collect()
}

pub(crate) struct ContinuityConfirmation {
    pub blockers: Vec<Value>,
    pub dismissals: Vec<Value>,
    pub needs_evidence: BTreeSet<u64>,
}

pub(crate) fn ground_continuity_confirmation(
    review: &Value,
    candidates: &[Value],
    prior: &[Value],
    body: &str,
    current_chapter: Option<u32>,
) -> ContinuityConfirmation {
    let mut blockers: Vec<Value> = Vec::new();
    let mut needs_evidence = BTreeSet::new();
    let verdicts = review["dismissedCandidates"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let cleared = grounded_continuity_dismissals(verdicts, candidates, prior);
    let mut disputed = BTreeSet::new();
    let bind = |issue: &Value| {
        narrative_continuity_findings(std::slice::from_ref(issue), prior, body)
            .into_iter()
            .find(|finding| {
                candidates
                    .iter()
                    .any(|candidate| confirms_same_continuity_pair(candidate, &finding["evidence"]))
            })
    };
    for reported in review["narrativeIssues"].as_array().into_iter().flatten() {
        let mut issue = reported.clone();
        let uses_current_number = current_chapter
            .is_some_and(|chapter| issue["chapter"].as_u64() == Some(u64::from(chapter)));
        // A reviewer can spell out the current chapter number instead of
        // returning null. The original candidate and both exact sentence
        // positions must still bind the confirmation.
        if uses_current_number {
            issue["chapter"] = Value::Null;
        }
        let issue = &issue;
        // The bound finding knows where the prior quote came from: a formal
        // chapter source (its recorded event) or the prose excerpt.
        let bound = bind(issue);
        let prior_is_formal_source = bound
            .as_ref()
            .is_some_and(|finding| finding["evidence"].get("priorSource").is_some());
        if has_grounded_continuity_proof(issue, prior_is_formal_source) {
            let finding = bound.or_else(|| {
                if !uses_current_number {
                    return None;
                }
                // The current number can also be echoed in place of the
                // earlier source. Recover only a unique, exact candidate pair.
                let chapters = candidates
                    .iter()
                    .filter_map(|candidate| {
                        prior_chapter_number(&candidate["earlierEvidence"])?.as_i64()
                    })
                    .collect::<BTreeSet<_>>();
                let mut matched = chapters.into_iter().filter_map(|chapter| {
                    let mut sourced = issue.clone();
                    sourced["chapter"] = json!(chapter);
                    bind(&sourced)
                });
                let first = matched.next()?;
                matched.next().is_none().then_some(first)
            });
            if let Some(finding) = finding {
                let conflicts = candidates
                    .iter()
                    .filter(|candidate| {
                        confirms_same_continuity_pair(candidate, &finding["evidence"])
                    })
                    .filter_map(|candidate| candidate["candidateNumber"].as_u64())
                    .filter(|number| cleared.contains(&(*number as usize)))
                    .collect::<Vec<_>>();
                if !conflicts.is_empty() {
                    disputed.extend(conflicts);
                } else if !blockers
                    .iter()
                    .any(|prior| prior["evidence"] == finding["evidence"])
                {
                    blockers.push(finding);
                }
                continue;
            }
        }
        for candidate in candidates {
            let same_chapter =
                prior_chapter_number(&candidate["earlierEvidence"]) == issue.get("chapter");
            let range = &candidate["currentSentenceRange"];
            let in_range = match (
                range["firstSentence"].as_u64(),
                range["lastSentence"].as_u64(),
            ) {
                (Some(first), Some(last)) => issue["sentence"]
                    .as_u64()
                    .is_some_and(|number| (first..=last).contains(&number)),
                _ => false,
            };
            let overlaps = match (
                candidate["currentPassage"].as_str(),
                issue["currentQuote"].as_str(),
            ) {
                (Some(passage), Some(quote)) => overlapping_continuity_quote(passage, quote),
                _ => false,
            };
            if same_chapter && (in_range || overlaps) {
                needs_evidence.extend(candidate["candidateNumber"].as_u64());
            }
        }
    }
    let mut dismissals = Vec::new();
    for verdict in verdicts {
        let Some(number) = verdict["number"].as_u64() else {
            continue;
        };
        if cleared.contains(&(number as usize)) && !disputed.contains(&number) {
            dismissals.push(verdict.clone());
        } else if candidates
            .iter()
            .any(|candidate| candidate["candidateNumber"] == verdict["number"])
        {
            needs_evidence.insert(number);
        }
    }
    needs_evidence.retain(|number| !cleared.contains(&(*number as usize)));
    needs_evidence.extend(disputed);
    ContinuityConfirmation {
        blockers,
        dismissals,
        needs_evidence,
    }
}

/// Owner decision 2026-11-25: a lasting state described again is a reminder
/// and never holds the chapter; an action or a disclosure replayed does.
pub(crate) fn release_restated_states(blockers: &mut Vec<Value>) {
    blockers.retain(|finding| {
        let proof = &finding["evidence"]["hardEvidence"];
        proof["relation"] != "COMPLETED_OUTCOME_REPLAYED" || proof["replays"] != "STATE"
    });
}

/// How many of the findings a repair was given are still among those `left`
/// in the revised chapter: the same passage, or the same earlier passage or
/// fact again. Each one left stands for one given; the others are not the
/// repair's.
pub(crate) fn named_findings_left(
    given: (&[Value], &[Value]),
    left: (&[Value], &[Value]),
) -> usize {
    let count = |given: &[Value], left: &[Value], same: &[fn(&Value, &Value) -> bool]| {
        let mut left = left.iter().collect::<Vec<_>>();
        let mut given = given.iter().collect::<Vec<_>>();
        let before = given.len();
        for same in same {
            given.retain(|finding| {
                let found = left.iter().position(|other| same(finding, other));
                found.map(|index| left.swap_remove(index)).is_none()
            });
        }
        before - given.len()
    };
    let same_quote = |one: &Value, other: &Value| one["quote"] == other["quote"];
    let same_fact = |one: &Value, other: &Value| one["established"] == other["established"];
    count(given.0, left.0, &[same_quote, same_earlier_passage])
        + count(given.1, left.1, &[same_fact])
}

/// Whether two findings cite the same earlier passage: overlapping sentences
/// of one chapter, or, within the chapter itself, the same quote.
fn same_earlier_passage(one: &Value, other: &Value) -> bool {
    let cited = |finding: &Value| {
        let evidence = finding.get("comparison").unwrap_or(&finding["evidence"]);
        let sentence = |key: &str| {
            evidence[key]
                .as_u64()
                .or(evidence["priorSentence"].as_u64())
        };
        (
            prior_chapter_number(evidence).and_then(Value::as_i64),
            sentence("firstSentence").zip(sentence("lastSentence")),
            evidence["priorQuote"].as_str().map(ToOwned::to_owned),
        )
    };
    let (chapter, sentences, quote) = cited(one);
    let (other_chapter, other_sentences, other_quote) = cited(other);
    match (chapter, other_chapter) {
        (Some(chapter), Some(other_chapter)) => {
            chapter == other_chapter
                && sentences.zip(other_sentences).is_some_and(
                    |((first, last), (other_first, other_last))| {
                        first <= other_last && other_first <= last
                    },
                )
        }
        (None, None) => quote.is_some() && quote == other_quote,
        _ => false,
    }
}

fn prior_chapter_number(evidence: &Value) -> Option<&Value> {
    evidence
        .get("priorChapter")
        .or_else(|| evidence.get("chapter"))
}

fn overlapping_continuity_quote(left: &str, right: &str) -> bool {
    !left.is_empty()
        && !right.is_empty()
        && (exact_punctuation_matched_quote(left, right).is_some()
            || exact_punctuation_matched_quote(right, left).is_some())
}

fn continuity_prior_passage_matches(expected: &Value, number: u64, quote: &str) -> bool {
    if let Some(prior) = expected["priorSentence"].as_u64() {
        if number != prior {
            return false;
        }
    }
    let expected_quote = expected["priorQuote"]
        .as_str()
        .or_else(|| expected["quote"].as_str())
        .or_else(|| expected["fact"].as_str());
    if let (Some(first), Some(last)) = (
        expected["firstSentence"].as_u64(),
        expected["lastSentence"].as_u64(),
    ) {
        return (first..=last).contains(&number)
            && expected_quote.is_none_or(|text| overlapping_continuity_quote(text, quote));
    }
    expected_quote.is_some_and(|text| overlapping_continuity_quote(text, quote))
}

pub(crate) fn confirms_same_continuity_pair(candidate: &Value, reported: &Value) -> bool {
    let expected = &candidate["earlierEvidence"];
    let Some(number) = reported["priorSentence"].as_u64() else {
        return false;
    };
    let Some(prior_quote) = reported["priorQuote"].as_str() else {
        return false;
    };
    let Some(current_quote) = reported["currentQuote"].as_str() else {
        return false;
    };
    let same_range = match (
        candidate["currentSentenceRange"]["firstSentence"].as_u64(),
        candidate["currentSentenceRange"]["lastSentence"].as_u64(),
    ) {
        (Some(first), Some(last)) => reported["currentSentence"]
            .as_u64()
            .is_some_and(|number| (first..=last).contains(&number)),
        _ => true,
    };
    same_range
        && candidate["currentPassage"]
            .as_str()
            .is_some_and(|passage| overlapping_continuity_quote(passage, current_quote))
        && prior_chapter_number(expected)
            .is_some_and(|chapter| chapter == &reported["priorChapter"])
        && expected
            .get("priorSource")
            .is_none_or(|source| source == &reported["priorSource"])
        && continuity_prior_passage_matches(expected, number, prior_quote)
}

/// The most consecutive sentences a reviewer may quote as one passage.
const QUOTED_SENTENCES: usize = 3;

/// `quote` as it stands in the sentence numbered `index`, or in up to
/// `QUOTED_SENTENCES` consecutive sentences that include it, with the numbers
/// of the first and the last of them (real run 2026-11-25, round 6: passages
/// quoted in full were refused and a replayed scene went through).
fn quote_around<'a>(
    sentence: impl Fn(usize) -> Option<&'a str>,
    index: usize,
    quote: &str,
) -> Option<((usize, usize), String)> {
    (0..QUOTED_SENTENCES).find_map(|more| {
        (index.saturating_sub(more)..=index).find_map(|first| {
            let last = first + more;
            let located = |numbers: std::ops::Range<usize>| {
                let passage = numbers.map(&sentence).collect::<Option<String>>()?;
                exact_punctuation_matched_quote(&passage, quote).map(ToOwned::to_owned)
            };
            let found = located(first..last + 1)?;
            // A quote that stands without the first or the last of them is
            // not a quote of these sentences.
            (located(first + 1..last + 1).is_none() && located(first..last).is_none())
                .then_some(((first, last), found))
        })
    })
}

/// A model may file `REPEATED_EVENT` while its own reason says the two acts
/// differ. Such a self-contradicting finding never holds a chapter.
fn denies_repetition(reason: &str) -> bool {
    [
        "无重复动作",
        "不构成重复",
        "并非重复",
        "没有重复",
        "并未重复",
        "不是重复",
        "不属于重复",
    ]
    .iter()
    .any(|phrase| reason.contains(phrase))
}

/// Require an exact passage from a supplied final chapter or an earlier
/// passage of this chapter before admitting a narrative finding.
pub fn narrative_continuity_findings(
    reported: &[Value],
    prior: &[Value],
    body: &str,
) -> Vec<Value> {
    let spans = sentence_spans(body);
    let mut seen = BTreeSet::new();
    reported
        .iter()
        .filter_map(|item| {
            let index = usize::try_from(item["sentence"].as_u64()?).ok()?;
            let reason = item["reason"].as_str()?;
            let kind = item["kind"].as_str()?;
            if kind == "REPEATED_EVENT" && denies_repetition(reason) {
                return None;
            }
            let prior_index = usize::try_from(item["priorSentence"].as_u64()?).ok()?;
            let current_quote = item["currentQuote"].as_str()?;
            let prior_quote = item["priorQuote"].as_str()?;
            if [current_quote, prior_quote]
                .iter()
                .any(|quote| !(4..=180).contains(&quote.chars().count()))
                || reason.trim().is_empty()
                || reason.chars().count() > 180
            {
                return None;
            }
            let in_body = |number: usize| spans.get(number).map(|&(from, to)| &body[from..to]);
            let (sentences, current_evidence) = quote_around(in_body, index, current_quote)?;
            let current = unique_quote(body, &spans, sentences)?;
            let (quote, location, source) = if item.get("chapter")?.is_null() {
                let ((_, last), quote) = quote_around(in_body, prior_index, prior_quote)?;
                if last >= sentences.0 {
                    return None;
                }
                (quote, "本章前文".to_string(), None)
            } else {
                let chapter = item["chapter"].as_i64()?;
                let entry = prior.iter().find(|entry| entry["chapterNo"] == chapter)?;
                let (_, quote) = quote_around(
                    |number| numbered_prior_sentence(entry, number),
                    prior_index,
                    prior_quote,
                )?;
                (quote, format!("第 {chapter} 章原文"), entry.get("source"))
            };
            if kind == "REPEATED_EVENT" {
                // Batch 38: the same action landing on a new result is a
                // progression, not a replay — the same exemption the
                // deterministic paths use. Wording-free semantic repeats
                // stay admissible, so this only exempts a changed result.
                if states_a_new_result(current, &quote) {
                    return None;
                }
            }
            let (code, fix) = match kind {
                "REPEATED_EVENT" => ("repeated_event", "承接事件已经发生的结果，写出本章真正新增的行动或后果。若是再次尝试或回忆，明确写出区别。"),
                "STATE_CONFLICT" => ("cross_chapter_state_conflict", "承接前文已经确立的状态。若本章确实有状态变化，用现有情节交代变化的过程。"),
                _ => return None,
            };
            if !seen.insert(index) {
                return None;
            }
            let mut finding = rule_finding(code, "HIGH", current, format!("{location}「{quote}」。{reason}"), fix);
            finding["evidence"] = json!({
                "priorChapter":item["chapter"],"priorSentence":prior_index,"priorQuote":quote,
                "currentSentence":index,"currentQuote":current_evidence
            });
            let prior_is_formal_source = source.is_some();
            if let Some(source) = source {
                finding["evidence"]["priorSource"] = source.clone();
            }
            if has_grounded_continuity_proof(item, prior_is_formal_source) {
                finding["evidence"]["hardEvidence"] = item["hardEvidence"].clone();
            }
            Some(finding)
        })
        .take(3)
        .collect()
}

/// Whether `sentence` is part of `phrase`: one of its windows is in it, or,
/// for a sentence shorter than a window, all of it.
fn uses_phrase(sentence: &str, phrase: &str) -> bool {
    let chars = sentence.chars().collect::<Vec<_>>();
    if chars.len() < PHRASE_CHARACTERS {
        // Punctuation alone is in every phrase that spans a line break.
        return chars.iter().any(|c| c.is_alphanumeric()) && phrase.contains(sentence);
    }
    chars
        .windows(PHRASE_CHARACTERS)
        .any(|window| phrase.contains(&window.iter().collect::<String>()))
}

/// How often each phrase window occurs across `texts`, the one count both
/// the writing checks and signing F1-5 use (2026-10-25): windows across
/// paragraphs and punctuation count, identifier windows do not.
pub(crate) fn phrase_window_counts(
    texts: &[Vec<char>],
) -> std::collections::HashMap<&[char], usize> {
    let mut counts = std::collections::HashMap::<&[char], usize>::new();
    for text in texts {
        for window in text.windows(PHRASE_CHARACTERS) {
            if !is_identifier_window(window) {
                *counts.entry(window).or_default() += 1;
            }
        }
    }
    counts
}

/// Maximal spans in `texts[from..]` covered by phrases used at least
/// `times` times across all of `texts`.
fn phrases_used(texts: &[String], from: usize, times: usize) -> Vec<String> {
    let texts = texts
        .iter()
        .map(|text| text.chars().collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let counts = phrase_window_counts(&texts);
    let mut phrases = Vec::new();
    for text in &texts[from..] {
        let covered = repeated_coverage(text, &counts, times);
        let mut start = None;
        for (index, is_covered) in covered.iter().chain([&false]).enumerate() {
            match (start, is_covered) {
                (None, true) => start = Some(index),
                (Some(from), false) => {
                    let phrase = text[from..index].iter().collect::<String>();
                    if !phrases.contains(&phrase) {
                        phrases.push(phrase);
                    }
                    start = None;
                }
                _ => {}
            }
        }
    }
    phrases.truncate(30);
    phrases
}

fn repeated_coverage(
    text: &[char],
    counts: &std::collections::HashMap<&[char], usize>,
    times: usize,
) -> Vec<bool> {
    let mut covered = vec![false; text.len()];
    for (start, window) in text.windows(PHRASE_CHARACTERS).enumerate() {
        if counts.get(window).is_some_and(|count| *count >= times) {
            covered[start..start + PHRASE_CHARACTERS].fill(true);
        }
    }
    covered
}

#[cfg(test)]
mod tests {
    #[test]
    fn batch37_a_lone_ordinal_paragraph_is_residue() {
        let body = "他推开门。\n\n第二次。\n\n屋里没有人。";
        let findings = ordinal_residue_findings(body);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0]["code"], "ordinal_residue");
        assert_eq!(findings[0]["quote"], "第二次。");
        assert!(ordinal_residue_findings("他第三次推开门。").is_empty());
    }

    #[test]
    fn isolated_arabic_ordinals_are_rewrite_findings_but_dialogue_and_actions_are_not() {
        let findings = ordinal_residue_findings("第2次。\n\n第１２回。");
        let quotes = findings.iter().map(|finding| finding["quote"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(quotes, ["第2次。", "第１２回。"]);
        assert!(ordinal_residue_findings("“第2次。”\n\n他第２次推开门。").is_empty());
    }

    #[test]
    fn batch37_three_simile_endings_make_a_template() {
        let prior = vec![
            "他推开门。\n\n门外没有人，像有人替他把门关好了。".to_string(),
            "她低下头。\n\n风停了，像谁把整条街按住了。".to_string(),
            "他关上灯。\n\n黑暗落下来，像一层灰。".to_string(),
        ];
        let body = "他走出门。\n\n街上空着，像刚被谁扫过一遍。";
        let findings = template_ending_findings(&prior, body);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0]["code"], "template_ending");
        assert!(
            template_ending_findings(&prior[..2], body).is_empty(),
            "two earlier simile endings are not yet a template"
        );
    }

    #[test]
    fn batch37_rhythm_notes_name_excess_similes() {
        let card = serde_json::json!({"targets":{"similePer1k":{"max":0}}});
        let notes = rhythm_notes("他好像被钉住。她仿佛被风吹散。天宛如一块墨。", &card);
        assert!(
            notes.iter().any(|note| note.contains("比喻偏多")),
            "{notes:?}"
        );
    }

    #[test]
    fn an_edit_can_introduce_a_signing_repeat_using_two_instances_from_history() {
        let phrase = "他听见自己心跳漏了整整一拍";
        let history = vec![format!("空白里，{phrase}。起风后，{phrase}，他合上窗。")];
        let before = "他把窗栓拉紧。";
        let after = format!("{before}{phrase}。门铃突然响了。");
        let added = added_overused_phrase(&history, before, &after).unwrap();
        assert!(phrase.contains(&added));
        assert!(added_overused_phrase(&history, &after, &format!("{after}她走进屋。")).is_none());
        assert!(added_overused_phrase(&history, &after, before).is_none());
    }

    #[test]
    fn batch5_a_gesture_replayed_with_a_new_tail_is_flagged() {
        let earlier = vec!["林薇没说话。她把杯子端起来，转了小半圈，又放下。".to_string()];
        let body = "林薇把杯子端起来，转了小半圈，没喝。";
        let findings = replayed_gesture_findings(&earlier, body, "");
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0]["code"], "repeated_event");
        assert!(
            findings[0]["problem"]
                .as_str()
                .unwrap()
                .contains("转了小半圈"),
            "{findings:?}"
        );
    }

    #[test]
    fn batch5_an_ordinary_short_line_is_not_a_gesture_replay() {
        let earlier = vec!["沈砚没说话。".to_string()];
        let body = "他把档案合上。沈砚没说话。";
        assert!(replayed_gesture_findings(&earlier, body, "").is_empty());
    }

    #[test]
    fn batch5_a_gesture_the_plan_names_is_an_intended_motif() {
        let earlier = vec!["她把杯子端起来，转了小半圈，又放下。".to_string()];
        let body = "她把杯子端起来，转了小半圈，没喝。";
        let motif = "她习惯把杯子端起来，转了小半圈，再开口";
        assert!(replayed_gesture_findings(&earlier, body, motif).is_empty());
    }

    #[test]
    fn batch6_a_wrong_pronoun_for_a_known_character_is_flagged() {
        let bible = json!({
            "protagonist":{"name":"吴医生","gender":"女"},
            "antagonist":{},
            "cast":[]
        });
        let findings = pronoun_findings("吴医生把病历翻过一页，他抬起头。", &bible);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0]["code"], "gender_inconsistent");
    }

    #[test]
    fn batch6_a_pronoun_beside_two_named_characters_is_skipped() {
        let bible = json!({
            "protagonist":{"name":"吴医生","gender":"女"},
            "antagonist":{"name":"陈默","gender":"男"},
            "cast":[]
        });
        assert!(pronoun_findings("吴医生看着陈默，他没有说话。", &bible).is_empty());
    }

    #[test]
    fn batch6_a_kinship_pronoun_is_not_the_character() {
        let bible = json!({
            "protagonist":{"name":"吴医生","gender":"男"},
            "antagonist":{},
            "cast":[]
        });
        assert!(pronoun_findings("吴医生想起她母亲。", &bible).is_empty());
    }

    #[test]
    fn batch6_a_pronoun_inside_quotation_is_the_speakers_word() {
        let bible = json!({
            "protagonist":{"name":"吴医生","gender":"女"},
            "antagonist":{},
            "cast":[]
        });
        assert!(pronoun_findings("吴医生说：“他明天会来。”", &bible).is_empty());
    }

    #[test]
    fn batch6_a_pronoun_after_a_verb_is_not_the_named_character() {
        let bible = json!({
            "protagonist":{"name":"阿秋","gender":"女"},
            "antagonist":{},
            "cast":[]
        });
        assert!(pronoun_findings("阿秋看见他站在门口。", &bible).is_empty());
    }

    #[test]
    fn batch6_a_pronoun_opening_the_next_sentence_follows_the_named_character() {
        let bible = json!({
            "protagonist":{"name":"吴医生","gender":"女"},
            "antagonist":{},
            "cast":[]
        });
        let findings = pronoun_findings("吴医生把病历合上。他推了推眼镜。", &bible);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0]["quote"]
            .as_str()
            .unwrap()
            .contains("推了推眼镜"));
    }

    #[test]
    fn round58_a_grain_still_in_place_is_not_a_second_fall() {
        let mut issue = json!({
            "kind":"REPEATED_EVENT",
            "priorQuote":"一颗正卡进《青崖药经》虫蛀的窟窿里，把网洞塞住了。",
            "currentQuote":"昨夜卡进窟窿的那粒银灰还在原处，堵着‘灵脉’二字间的网洞，旁边却新添了两粒。",
            "hardEvidence":{
                "relation":"COMPLETED_OUTCOME_REPLAYED",
                "priorOutcome":"一颗正卡进《青崖药经》虫蛀的窟窿里",
                "currentOutcome":"昨夜卡进窟窿的那粒银灰还在原处"
            }
        });
        assert!(!has_grounded_continuity_proof(&issue, false));
        issue["hardEvidence"]["currentOutcome"] = json!("堵着‘灵脉’二字间的网洞");
        assert!(!has_grounded_continuity_proof(&issue, false));
        issue["currentQuote"] = json!("新落下一颗银灰，又卡进《青崖药经》同一个窟窿。");
        issue["hardEvidence"]["currentOutcome"] =
            json!("新落下一颗银灰，又卡进《青崖药经》同一个窟窿");
        assert!(has_grounded_continuity_proof(&issue, false));
    }
    #[test]
    fn round70_a_repeated_action_with_a_new_consequence_is_not_a_replay() {
        // Batch 47, chapter 8 of the xianxia acceptance: the same qi-drawing
        // method is used again, but the outcome moves on (the blue line
        // advances, the bell tongue is eaten through). The old proof accepted
        // the issue because both outcomes were quoted verbatim; the chapter
        // was then held as a replay it was not.
        let mut issue = json!({
            "kind":"REPEATED_EVENT",
            "priorQuote":"他按师父教的法子，三浅一深地引气，灰丹壳上浮起一层极淡的青色。",
            "currentQuote":"铃舌蚀穿，青线又往前爬。执事乙的右耳已经听不见了。",
            "hardEvidence":{
                "relation":"COMPLETED_OUTCOME_REPLAYED",
                "priorOutcome":"他按师父教的法子，三浅一深地引气，灰丹壳上浮起一层极淡的青色。",
                "currentOutcome":"青线又往前爬"
            }
        });
        assert!(!has_grounded_continuity_proof(&issue, false));
        // The prior quote grounded in the chapter's formal record is itself
        // the completed outcome: re-telling it is a replay even when the new
        // wording shares no phrase.
        assert!(has_grounded_continuity_proof(&issue, true));
        // The same result said again stays a replay.
        issue["hardEvidence"]["currentOutcome"] =
            json!("他按师父教的法子，三浅一深地引气，灰丹壳上浮起一层极淡的青色。");
        issue["currentQuote"] =
            json!("他按师父教的法子，三浅一深地引气，灰丹壳上浮起一层极淡的青色。");
        assert!(has_grounded_continuity_proof(&issue, false));
    }

    #[test]
    fn round70_a_replayed_short_operation_stays_grounded() {
        // Round 69's shape: the operation is the same even when the two
        // outcomes are worded from different ends.
        let issue = json!({
            "kind":"REPEATED_EVENT",
            "priorQuote":"他迅速调出系统底层协议日志，发现这13秒里，有人手动执行了三次数据擦除覆盖操作。",
            "currentQuote":"他放大底层协议日志，三次擦除覆盖操作的时间戳依次跳出来：13秒、13秒、13秒。",
            "hardEvidence":{
                "relation":"COMPLETED_OUTCOME_REPLAYED",
                "priorOutcome":"有人手动执行了三次数据擦除覆盖操作",
                "currentOutcome":"三次擦除覆盖操作的时间戳依次跳出来"
            }
        });
        assert!(has_grounded_continuity_proof(&issue, false));
    }

    #[test]
    fn round57_a_different_referent_requires_both_dismissal_quotes() {
        let candidates = [json!({
            "candidateNumber":7,
            "currentPassage":"她左耳垂突然浮现细密血丝。",
            "earlierEvidence":{"priorChapter":2,"priorQuote":"他拇指抹过自己左耳垂。"}
        })];
        let prior = [json!({"chapterNo":2,"sentences":numbered_body_sentences(
            "他拇指抹过自己左耳垂。柳青梧原本耳后就有血丝。"
        )})];
        let mut dismissal = json!({
            "number":7,"relation":"DIFFERENT_REFERENT",
            "currentQuote":"她左耳垂突然浮现细密血丝","earlierQuote":"他拇指抹过自己左耳垂"
        });
        assert_eq!(
            grounded_continuity_dismissals(&[dismissal.clone()], &candidates, &prior),
            BTreeSet::from([7])
        );
        dismissal["earlierQuote"] = json!("柳青梧原本耳后就有血丝");
        assert!(grounded_continuity_dismissals(&[dismissal], &candidates, &prior).is_empty());
    }

    #[test]
    fn round61_an_unbound_claim_targets_only_its_candidate_and_preserves_a_grounded_dismissal() {
        let body = "陆照又用斜光确认两页纸出自同一人。赵伯手背的旧裂口更深，有一道正在渗血。";
        let prior = [json!({"chapterNo":2,"sentences":numbered_body_sentences(
            "陆照用斜光确认两页纸出自同一人。赵伯手背浮着几道新添的裂口。"
        )})];
        let candidates = [
            json!({"candidateNumber":3,"currentPassage":"陆照又用斜光确认两页纸出自同一人。",
                "currentSentenceRange":{"firstSentence":0,"lastSentence":0},
                "earlierEvidence":{"chapter":2,"firstSentence":0,"lastSentence":0}}),
            json!({"candidateNumber":7,"currentPassage":"赵伯手背的旧裂口更深，有一道正在渗血。",
                "currentSentenceRange":{"firstSentence":1,"lastSentence":1},
                "earlierEvidence":{"chapter":2,"firstSentence":1,"lastSentence":1}}),
        ];
        let genuine_transition = json!({"number":7,"relation":"NEW_MATERIAL_OUTCOME",
            "currentQuote":"旧裂口更深，有一道正在渗血","earlierQuote":"手背浮着几道新添的裂口"});
        let first = json!({
            "narrativeIssues":[{"kind":"REPEATED_EVENT","chapter":2,"priorSentence":0,"sentence":0,
                "priorQuote":"陆照用斜光确认两页纸出自同一人","currentQuote":"陆照又用斜光确认两页纸出自同一人",
                "reason":"再次确认同一结果","hardEvidence":{"relation":"COMPLETED_OUTCOME_REPLAYED",
                    "priorOutcome":"确认两页纸出自同一人","currentOutcome":"用斜光……同一人"}}],
            "dismissedCandidates":[genuine_transition]
        });
        let initial = ground_continuity_confirmation(&first, &candidates, &prior, body, Some(3));
        assert!(initial.blockers.is_empty());
        assert_eq!(initial.dismissals, [genuine_transition]);
        assert_eq!(initial.needs_evidence, BTreeSet::from([3]));

        let mut corrected = first;
        corrected["narrativeIssues"][0]["hardEvidence"]["currentOutcome"] =
            json!("确认两页纸出自同一人");
        let verified =
            ground_continuity_confirmation(&corrected, &candidates[..1], &prior, body, Some(3));
        assert_eq!(verified.blockers.len(), 1);
        assert!(verified.dismissals.is_empty());
        assert!(verified.needs_evidence.is_empty());
    }

    #[test]
    fn confirmation_cannot_substitute_a_different_earlier_passage_for_the_same_current_sentence() {
        let candidate = json!({
            "currentPassage":"他又一次说出玉珏和棺木的气味相同。",
            "currentSentenceRange":{"firstSentence":9,"lastSentence":9},
            "earlierEvidence":{"priorChapter":2,"priorSentence":19,"priorQuote":"玉珏和棺木的气味相同。"}
        });
        let mut actual = json!({
            "currentSentence":9,"currentQuote":"玉珏和棺木的气味相同",
            "priorChapter":2,"priorSentence":19,"priorQuote":"玉珏和棺木的气味相同"
        });
        assert!(confirms_same_continuity_pair(&candidate, &actual));
        actual["priorSentence"] = json!(22);
        assert!(!confirms_same_continuity_pair(&candidate, &actual));
        actual["priorSentence"] = json!(19);
        actual["priorChapter"] = json!(3);
        assert!(!confirms_same_continuity_pair(&candidate, &actual));
    }

    #[test]
    fn round68_confirmation_binds_the_current_chapter_number_to_its_earlier_sentence() {
        let quote = "他调出系统日志，查到同一时刻有一段时间戳断层。";
        let body = format!("{quote}沈砚抬起头。{quote}");
        let candidates = [json!({
            "candidateNumber":0,
            "currentPassage":format!("沈砚抬起头。{quote}"),
            "currentSentenceRange":{"firstSentence":1,"lastSentence":2},
            "earlierEvidence":{"priorChapter":null,"priorSentence":0,"priorQuote":quote}
        })];
        let mut review = json!({"narrativeIssues":[{
            "kind":"REPEATED_EVENT","chapter":1,"priorSentence":0,"sentence":2,
            "priorQuote":quote,"currentQuote":quote,"reason":"同一次日志发现原句重演",
            "hardEvidence":{"relation":"COMPLETED_OUTCOME_REPLAYED",
                "priorOutcome":"查到同一时刻有一段时间戳断层",
                "currentOutcome":"查到同一时刻有一段时间戳断层"}
        }]});
        assert_eq!(
            ground_continuity_confirmation(&review, &candidates, &[], &body, Some(1))
                .blockers
                .len(),
            1
        );
        assert!(
            ground_continuity_confirmation(&review, &candidates, &[], &body, Some(2))
                .blockers
                .is_empty()
        );
        review["narrativeIssues"][0]["priorSentence"] = json!(2);
        assert!(
            ground_continuity_confirmation(&review, &candidates, &[], &body, Some(1))
                .blockers
                .is_empty()
        );
    }

    #[test]
    fn round69_the_nominated_prior_source_can_recover_a_mislabeled_confirmation() {
        let earlier =
            "他迅速调出系统底层协议日志，发现这13秒里，有人手动执行了三次数据擦除覆盖操作。";
        let body = "他放大底层协议日志，三次擦除覆盖操作的时间戳依次跳出来：13秒、13秒、13秒。";
        let prior = [json!({"chapterNo":1,"sentences":numbered_body_sentences(earlier)})];
        let candidates = [json!({
            "candidateNumber":0,"currentPassage":body,
            "currentSentenceRange":{"firstSentence":0,"lastSentence":0},
            "earlierEvidence":{"priorChapter":1,"priorSentence":0,"priorQuote":earlier}
        })];
        let mut review = json!({"narrativeIssues":[{
            "kind":"REPEATED_EVENT","chapter":2,"priorSentence":0,"sentence":0,
            "priorQuote":earlier,"currentQuote":body,"reason":"同一次日志发现重演",
            "hardEvidence":{"relation":"COMPLETED_OUTCOME_REPLAYED",
                "priorOutcome":"有人手动执行了三次数据擦除覆盖操作",
                "currentOutcome":"三次擦除覆盖操作的时间戳依次跳出来"}
        }]});
        let confirmed = ground_continuity_confirmation(&review, &candidates, &prior, body, Some(2));
        assert_eq!(confirmed.blockers.len(), 1);
        assert_eq!(confirmed.blockers[0]["evidence"]["priorChapter"], 1);
        review["narrativeIssues"][0]["chapter"] = json!(3);
        assert!(
            ground_continuity_confirmation(&review, &candidates, &prior, body, Some(2))
                .blockers
                .is_empty()
        );
    }

    #[test]
    fn round69_conflicting_judgments_on_the_same_pair_require_another_review() {
        let earlier = "他用斜光确认纸页出自同一人。";
        let body = "他再次确认两页纸出自同一人。";
        let prior = [json!({"chapterNo":1,"sentences":numbered_body_sentences(earlier)})];
        let candidates = [json!({
            "candidateNumber":0,"currentPassage":body,
            "currentSentenceRange":{"firstSentence":0,"lastSentence":0},
            "earlierEvidence":{"priorChapter":1,"priorSentence":0,"priorQuote":earlier}
        })];
        let review = json!({
            "narrativeIssues":[{
                "kind":"REPEATED_EVENT","chapter":1,"priorSentence":0,"sentence":0,
                "priorQuote":earlier,"currentQuote":body,"reason":"重复确认",
                "hardEvidence":{"relation":"COMPLETED_OUTCOME_REPLAYED",
                    "priorOutcome":"纸页出自同一人","currentOutcome":"两页纸出自同一人"}
            }],
            "dismissedCandidates":[{"number":0,"relation":"NEW_MATERIAL_OUTCOME","currentQuote":body,"earlierQuote":earlier}]
        });
        let confirmed = ground_continuity_confirmation(&review, &candidates, &prior, body, Some(2));
        assert!(confirmed.blockers.is_empty());
        assert!(confirmed.dismissals.is_empty());
        assert_eq!(confirmed.needs_evidence, BTreeSet::from([0]));
    }

    #[test]
    fn a_recalled_remote_passage_preserves_its_sparse_sentence_and_formal_reference() {
        use crate::generated::types::ArtifactRef;
        use crate::repositories::ops::ContinuityChapter;
        let earlier = "他闻出玉珏上的松脂焦香与师父棺木里的气味一样。";
        let current = "那层松脂焦香贴着鼻腔泛上来，跟师父棺木里的气味完全一样。";
        let body = format!("{}\n{earlier}", "闲叙一段。".repeat(75));
        let source = ContinuityChapter {
            chapter_id: "chap:opening:two".into(),
            chapter_no: 2,
            final_ref: ArtifactRef {
                artifact_id: "art:opening:two".into(),
                version: 1,
                payload_hash: "c".repeat(64),
            },
            body,
            outcome_end: None,
        };
        let anchors = continuity_anchors(current);
        assert!(
            anchors.iter().any(|anchor| earlier.contains(anchor)),
            "{anchors:?}"
        );
        let mut prior = Vec::new();
        add_recalled_continuity_prose(&mut prior, &[&source], current);
        let findings = narrative_continuity_findings(
            &[json!({
                "sentence":0,"chapter":2,"priorSentence":75,
                "priorQuote":earlier,"currentQuote":current,"kind":"REPEATED_EVENT","reason":"把已经认出的气味再次写成首次发现"
            })],
            &prior,
            current,
        );
        assert_eq!(findings.len(), 1, "{prior:?}");
        assert_eq!(
            findings[0]["evidence"]["priorSource"]["finalRef"]["artifactId"],
            "art:opening:two"
        );
        assert_eq!(findings[0]["evidence"]["priorSentence"], 75);
    }

    #[test]
    fn a_reason_that_denies_repetition_cannot_hold_the_chapter() {
        let earlier = "他掏出手机，对着工牌背面拍了一张。";
        let repeated = "他又掏出手机，对着工牌背面拍了一张。";
        let prior = [json!({"chapterNo":5,"sentences":numbered_body_sentences(earlier)})];
        let issue = |current: &str, reason: &str| {
            json!({
                "sentence":0,"chapter":5,"priorSentence":0,
                "priorQuote":earlier,"currentQuote":current,
                "kind":"REPEATED_EVENT","reason":reason
            })
        };
        assert!(narrative_continuity_findings(
            &[issue(
                repeated,
                "两处均为对关键物的主动位移操作，但对象、工具、目的均不同，无重复动作"
            )],
            &prior,
            repeated,
        )
        .is_empty());
        assert_eq!(
            narrative_continuity_findings(
                &[issue(repeated, "两次拍工牌背面照片的动作完全相同")],
                &prior,
                repeated
            )
            .len(),
            1
        );
    }
    #[test]
    fn material_outcome_candidates_cover_disclosures_and_actions_outside_the_verb_list() {
        for (chapter, earlier, current) in [
            (
                4,
                "他凑近看，四道刮痕排在一起，前三道毛边朝里，第四道毛边朝外。",
                "银斑血迹边缘，第四道刮痕浮出来了，渗入式的，毛边朝外，跟前三道刮掉的完全不同。",
            ),
            (
                9,
                "陆照接过焦纸，折成三角，塞进青铜断口的凹槽。",
                "陆照把拓片折成三角，塞进青铜断口凹槽。",
            ),
        ] {
            let prior = [json!({"chapterNo":chapter,"sentences":numbered_body_sentences(earlier)})];
            let candidates =
                recurring_outcome_candidates(&prior, &numbered_body_sentences(current), 8);
            assert_eq!(
                json!(candidates),
                json!([{"chapter":chapter,"priorSentence":0,"sentence":0}])
            );
        }
    }

    #[test]
    fn round52_similar_beats_in_the_same_order_flag_the_replayed_scene() {
        let earlier = concat!(
            "“回管事。”陆照忽然伸手，拇指按在桌沿上，压出两道印。\n\n",
            "力道、间距、深浅。跟今早他在门框上按的那两道，分毫不差。\n\n",
            "柳管事瞳孔一缩，袖口那处麻线结猛地绷紧，勒进腕肉里。\n\n",
            "柳管事盯着他看了三息。炭盆里一点余烬爆了声轻响。",
        );
        let current = concat!(
            "“小的手不抖。”他伸出手，拇指按在桌沿，压出两道印。\n\n",
            "力道、间距、深浅，跟今早门框上那两道分毫不差。柳管事瞳孔缩了一下，袖口的麻线结绷紧，勒进肉里。\n\n",
            "柳管事盯他三息。炭盆里余烬爆了声轻响。",
        );
        let prior = [json!({"chapterNo":3,"sentences":numbered_body_sentences(earlier)})];
        let findings = replayed_passage_findings(&prior, current);
        assert!(
            findings
                .iter()
                .any(|finding| finding["code"] == "repeated_event"),
            "{findings:?}"
        );
    }

    #[test]
    fn batch36_a_replay_with_a_new_result_is_not_flagged() {
        // The ten-chapter acceptance's finger test repeated the action but
        // landed on a new result ("没有回弹", "无阻力"); it is a progression,
        // not the same event.
        let earlier = concat!(
            "他伸手去摸内袋里的手机，左手食指按在左键上。\n\n",
            "按下去，回弹。\n\n",
            "他用右手拇指去掐左手食指的指腹，掐下去，像掐一块别人的皮。",
        );
        let current = concat!(
            "他伸手去摸内袋里的手机，左手食指按在锁屏键上。\n\n",
            "按下去，没有回弹的感觉。\n\n",
            "他低头看。手指确实按下去了，屏幕亮了。可那一下的阻力，他没摸到。",
        );
        let prior = [json!({"chapterNo":2,"sentences":numbered_body_sentences(earlier)})];
        let findings = replayed_passage_findings(&prior, current);
        assert!(
            !findings
                .iter()
                .any(|finding| finding["code"] == "repeated_event"),
            "{findings:?}"
        );
        let static_replay = concat!(
            "他伸手去摸内袋里的手机，左手食指按在左键上。\n\n",
            "按下去，回弹。\n\n",
            "他用右手拇指去掐左手食指的指腹，掐下去，像掐一块别人的皮。",
        );
        let findings = replayed_passage_findings(&prior, static_replay);
        assert!(
            findings
                .iter()
                .any(|finding| finding["code"] == "repeated_event"),
            "{findings:?}"
        );
    }

    #[test]
    fn batch36_the_opening_pressure_parses_new_and_legacy_markers() {
        let new_plan = json!({"craft":{"scenes":[{"conflict":"开篇压力：债主三天后收走面馆（时限：三天后；呈现方式：伙计把催债单拍在柜台上）"}]}});
        assert!(planned_threat(&new_plan)
            .unwrap_or_default()
            .contains("债主三天后收走面馆"));
        let old_plan = json!({"craft":{"scenes":[{"conflict":"迫近的威胁：债主三天后收走面馆（期限：三天后；开头写法：伙计把催债单拍在柜台上）"}]}});
        assert!(planned_threat(&old_plan)
            .unwrap_or_default()
            .contains("债主三天后收走面馆"));
    }

    #[test]
    fn round13_short_action_replays_are_flagged_before_confirmation() {
        // Chapter 3's short operations shared only three telling pairs a
        // sentence; the old eight/six thresholds left them to the model
        // confirmation.
        let earlier = concat!(
            "他把底片塞进卡槽。\n\n",
            "他跳过校验码，敲下十六位。\n\n",
            "屏幕浮出画面。",
        );
        let current = concat!(
            "她把底片塞进卡槽。\n\n",
            "她跳过校验码，敲下十六位。\n\n",
            "屏幕浮出画面。",
        );
        let prior = [json!({"chapterNo":3,"sentences":numbered_body_sentences(earlier)})];
        let findings = replayed_passage_findings(&prior, current);
        assert!(
            findings
                .iter()
                .any(|finding| finding["code"] == "repeated_event"),
            "{findings:?}"
        );
    }

    #[test]
    fn round62_different_finger_segments_cannot_prove_incompatible_states() {
        let prior = "左手小指第一节裂开一道口子，渗着幽蓝色的血。";
        let current = "左手小指第二节的白点淡了。";
        let issue = json!({
            "kind":"STATE_CONFLICT","priorQuote":prior,"currentQuote":current,
            "hardEvidence":{"relation":"INCOMPATIBLE_STATES",
                "priorOutcome":prior,"currentOutcome":current,
                "subject":"左手小指"}
        });
        assert!(!has_grounded_continuity_proof(&issue, false));
    }

    #[test]
    fn contradictory_states_of_the_same_seal_can_provide_confirmation_proof() {
        let prior = "库门封条完整，封泥没有缺口。";
        let current = "同一刻，库门封条断成两截，封泥撒满台阶。";
        let issue = json!({
            "kind":"STATE_CONFLICT","priorQuote":prior,"currentQuote":current,
            "hardEvidence":{"relation":"INCOMPATIBLE_STATES",
                "priorOutcome":"库门封条完整","currentOutcome":"库门封条断成两截",
                "subject":"库门封条"}
        });
        assert!(has_grounded_continuity_proof(&issue, false));
    }

    #[test]
    fn round51_a_guessed_state_does_not_supply_confirmation_proof() {
        let mut issue = json!({
            "kind":"STATE_CONFLICT",
            "priorQuote":"她指腹按下去，痕边泛出微青。",
            "currentQuote":"掌心三道浅痕末端，一道微青细线正缓缓延伸。",
        });
        assert!(!has_grounded_continuity_proof(&issue, false));
        issue["hardEvidence"] = json!({
            "relation":"INCOMPATIBLE_STATES",
            "priorOutcome":"痕边泛出微青",
            "currentOutcome":"第一次出现细线"
        });
        assert!(!has_grounded_continuity_proof(&issue, false));
    }

    #[test]
    fn round50_repeated_dialogue_is_checked_even_with_different_wording() {
        let prior = [json!({"chapterNo":7}), json!({"chapterNo":9})];
        let bodies = [
            concat!(
                "陆照沉默了两息，问：“你父亲拓到一半收手，是烧了纸，还是烧了手？”\n\n",
                "柳青梧把袖子放下来，声音很平：“烧了半截小指。剩下的半截，他后来用来按契。”",
            ).into(),
            concat!(
                "“丙寅年冬至子时。”他念，每个字都念得很慢，“你师祖写这八个字的时候，墨里掺了银粉。他说，银粉是从灵脉里取的，灵脉不死，这字就不灭。”\n\n",
                "“阵眼认了。”他说，声音很平，“你填进去的那一处，它认了。”",
            ).into(),
        ];
        let body = concat!(
            "“师父当年拓到一半收手，”他抬头看柳青梧，“是看见字就烧了纸，还是手先烧起来？”\n\n",
            "柳青梧垂下手，袖口盖回腕上，语气听不出起伏：“半截小指没保住。剩下的半截，按了契。”\n\n",
            "“子时。”他念，语速很慢，“你师祖写那八个字的时候，墨里掺银粉。他说，银粉从灵脉里取，灵脉不死，字就不灭。”\n\n",
            "“灵脉没死。”陆照说，“沉眠了。”\n\n",
            "陈砚没回头：“阵眼认了。你填进去那一处，它认了。剩下的，它自己找路。”",
        );
        let findings = replayed_dialogue_findings(&prior, &bodies, body);
        assert_eq!(findings.len(), 3, "{findings:?}");
        for (finding, chapter, fragment) in [
            (&findings[0], "第 7 章", "半截小指"),
            (&findings[1], "第 9 章", "墨里掺银粉"),
            (&findings[2], "第 9 章", "阵眼认了"),
        ] {
            assert!(finding["problem"].as_str().unwrap().contains(chapter));
            assert!(finding["quote"].as_str().unwrap().contains(fragment));
        }
    }

    #[test]
    fn a_repeated_question_that_gets_a_new_answer_is_not_a_replay() {
        let prior = [json!({"chapterNo":7})];
        let bodies =
            ["“谁把租约藏进了井边的石龛？”\n\n“先前回来那个老药童，袖口上糊着碎霜。”".into()];
        let body = "“谁把租约藏进了井边的石龛？”\n\n“周使的信使。他借这事陷害陈砚。”";
        assert!(replayed_dialogue_findings(&prior, &bodies, body).is_empty());
    }

    #[test]
    fn round48_burning_the_same_scabbard_and_losing_the_sword_again_is_flagged() {
        let prior = [json!({"chapterNo":6,"sentences":numbered_body_sentences(
            "鞘口渗出一缕青烟，紧接着整条剑鞘烧起来，幽火顺着鞘身往上爬，热浪掀起袍角。剑柄脱手飞出，撞在对面墙上。"
        )})];
        let current = "他一脚踏进夹道。鞘口渗出一缕青烟，紧接着整条剑鞘烧起来，幽火顺着鞘身往上爬。剑柄脱手飞出，撞在对墙。";
        let findings = replayed_transition_findings(&prior, current);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "repeated_event");
        assert!(replayed_transition_findings(
            &prior,
            &current.replace("他一脚踏进夹道。", "陆照回想起先前的一幕。")
        )
        .is_empty());
    }

    #[test]
    fn a_replayed_mirror_opening_is_flagged_for_review_even_with_new_wording() {
        let prior = [
            json!({"chapterNo":7,"sentences":numbered_body_sentences("镜背夹层无声弹开。里面有星砂结晶。")}),
        ];
        let current = numbered_body_sentences("铜锈簌簌剥落，镜背夹层弹开一条缝。衣柜门也弹开了。");
        assert_eq!(
            recurring_transition_candidates(&prior, &current),
            vec![json!({
                "sentence":0,"chapter":7,"priorSentence":0,"action":"弹开","sharedWording":"镜背夹层"
            })]
        );
    }

    #[test]
    fn evidence_keeps_the_original_paragraph_break_when_the_model_shortens_it() {
        let source = "“谢”。\n\n跟阿沅拼出来的那个字，同一把刀刻的。";
        assert_eq!(
            exact_punctuation_matched_quote(source, "“谢”。\n跟阿沅拼出来的那个字，同一把刀刻的。"),
            Some(source)
        );
        assert!(exact_punctuation_matched_quote(source, "“柳”。跟阿沅拼出来的那个字").is_none());
    }

    #[test]
    fn markdown_left_in_the_prose_is_taken_out_before_signing_reads_it() {
        // Real run round 32: "* * *" scene breaks failed signing (F1-2,
        // leftover Markdown) and no model evaluation ran.
        let body =
            "他抬头看。\n\n* * *\n\n残渣里有光。\n\n---\n\n## 第二幕\n**阿公**没回头。\n- 一\n* 二";
        assert_eq!(
            normalize_typography(body),
            "他抬头看。\n\n残渣里有光。\n\n第二幕\n阿公没回头。\n一\n二"
        );
    }

    #[test]
    fn every_chapter_plan_weighs_the_protagonists_agency_and_the_readers_desire() {
        // Owner decision 2026-11-03: S38 goes into chapter planning, as no
        // check reports a passive protagonist for it to be chosen by.
        let skills =
            guidance_skill_ids(&guidance("chapter_plan", &planning_signals(Some(5), &[])).unwrap());
        assert!(skills.contains(&"S38".to_string()), "{skills:?}");
        // The planning residents all still fit the budget.
        for resident in ["S14", "S25", "S26", "S36", "S39"] {
            assert!(
                skills.contains(&resident.to_string()),
                "{resident}: {skills:?}"
            );
        }
    }

    #[test]
    fn every_skill_can_be_selected_by_some_step() {
        // P2: S04, S07 and S43 were never selected, for want of signals.
        let chapter_stages = ["chapter_plan", "render", "review", "rewrite"];
        let never = crate::skills_v2::catalog()
            .unwrap()
            .iter()
            .filter(|skill| {
                !skill.inject.keys().any(|stage| {
                    // A chapter step's signals can match any trigger.
                    (chapter_stages.contains(&stage.as_str()) && !skill.triggers.is_empty())
                        || guidance_skill_ids(&setup_guidance(stage).unwrap()).contains(&skill.id)
                })
            })
            .map(|skill| skill.id.clone())
            .collect::<Vec<_>>();
        assert!(never.is_empty(), "never selected: {never:?}");
    }

    #[test]
    fn a_chapter_with_a_paragraph_over_300_characters_is_unbroken() {
        // LD-2 (real run round 22): chapter 1 came back as one paragraph;
        // round 26: as four of 400 to 600 characters.
        assert!(is_unbroken(&"正".repeat(401)));
        assert!(is_unbroken(&format!(
            "{}\n{}",
            "正".repeat(100),
            "正".repeat(301)
        )));
        assert!(!is_unbroken(&format!(
            "{}\n{}",
            "正".repeat(300),
            "正".repeat(300)
        )));
    }

    #[test]
    fn round130_a_redraw_left_unbroken_is_broken_at_sentence_ends() {
        // Review 2026-11-27: the redraw was never checked for paragraphs.
        let sentence = format!("{}。", "正".repeat(59));
        let spoken = format!("“{}。{}”", "说".repeat(40), "话".repeat(40));
        let long = format!("{}{spoken}{}", sentence.repeat(3), sentence.repeat(3));
        let body = format!("开头。\n{long}\n结尾。");
        let broken = break_long_paragraphs(&body);
        assert!(!is_unbroken(&broken), "{broken}");
        assert_eq!(broken.replace('\n', ""), body.replace('\n', ""));
        assert!(broken
            .lines()
            .all(|line| line.matches('“').count() == line.matches('”').count()));
        assert!(broken.starts_with("开头。\n") && broken.ends_with("\n结尾。"));
        let short = "一句。\n两句。";
        assert_eq!(break_long_paragraphs(short), short);
    }

    #[test]
    fn a_rejected_direction_is_told_it_is_a_direction() {
        let feedback = plan_feedback(&format!(
            "{}:阶段少了",
            crate::book_direction::DIRECTION_ERROR
        ))
        .unwrap();
        assert_eq!(
            feedback["rejectedFor"],
            crate::book_direction::DIRECTION_ERROR
        );
        assert!(feedback["instruction"]
            .as_str()
            .unwrap()
            .starts_with("上一版方向"));
        assert_eq!(feedback["problems"], serde_json::json!(["阶段少了"]));
    }

    use super::*;

    #[test]
    fn round75_a_replay_quoted_over_two_sentences_still_holds() {
        // Chapter 7 told chapter 6's finding again; the reviewer quoted both
        // passages in full and numbered one of their sentences.
        let prior_body = "他抬头。“差五像素。”沈砚把镊子搁下，“圆珠笔的滚珠在转折处停了一下，墨就多拖五像素宽。可你给我的图里，一点拖尾都没有。”小陈没答。";
        let body = "小陈数完了。\n\n沈砚把镊子搁下，“滚珠在转折处停了一下，墨就多拖五像素。你给我的图里，一点拖尾都没有。”\n\n他站起来。";
        let prior = [json!({"chapterNo":6,"sentences":numbered_body_sentences(prior_body)})];
        let prior_quote = "“差五像素。”沈砚把镊子搁下，“圆珠笔的滚珠在转折处停了一下，墨就多拖五像素宽。可你给我的图里，一点拖尾都没有。”";
        let quote = "沈砚把镊子搁下，“滚珠在转折处停了一下，墨就多拖五像素。你给我的图里，一点拖尾都没有。”";
        let candidates = [json!({
            "candidateNumber":0,"currentPassage":quote,
            "currentSentenceRange":{"firstSentence":1,"lastSentence":2},
            "earlierEvidence":{"chapter":6,"firstSentence":1,"lastSentence":3,"quote":prior_quote},
        })];
        let mut issue = json!({
            "chapter":6,"sentence":1,"priorSentence":2,"kind":"REPEATED_EVENT",
            "currentQuote":quote,"priorQuote":prior_quote,"reason":"同一结论被完整复述",
            "hardEvidence":{"relation":"COMPLETED_OUTCOME_REPLAYED","replays":"DISCLOSURE",
                "currentOutcome":"滚珠在转折处停了一下，墨就多拖五像素。",
                "priorOutcome":"圆珠笔的滚珠在转折处停了一下，墨就多拖五像素宽。"},
        });
        let blockers = |issue: &Value| {
            ground_continuity_confirmation(
                &json!({"narrativeIssues":[issue]}),
                &candidates,
                &prior,
                body,
                Some(7),
            )
            .blockers
        };
        let held = blockers(&issue);
        assert_eq!(held.len(), 1);
        assert!(body.contains(held[0]["quote"].as_str().unwrap()));
        assert!(held[0]["quote"].as_str().unwrap().contains(quote));
        // Words that are not on the page still prove nothing.
        issue["currentQuote"] =
            json!("沈砚把镊子搁下，“滚珠停了两下。你给我的图里，一点拖尾都没有。”");
        assert!(blockers(&issue).is_empty());
    }

    #[test]
    fn a_state_described_again_never_holds_the_chapter() {
        let finding = |relation: &str, replays: &str| json!({"evidence":{"hardEvidence":{"relation":relation,"replays":replays}}});
        let mut blockers = vec![
            finding("COMPLETED_OUTCOME_REPLAYED", "STATE"),
            finding("COMPLETED_OUTCOME_REPLAYED", "ACTION"),
            finding("INCOMPATIBLE_STATES", "STATE"),
        ];
        release_restated_states(&mut blockers);
        assert_eq!(blockers.len(), 2);
        assert_eq!(blockers[0]["evidence"]["hardEvidence"]["replays"], "ACTION");
    }

    /// Real run 2026-11-25: the repair fixed two of three passages, the check
    /// found three others, and the repair was thrown away.
    #[test]
    fn a_repair_is_judged_by_the_passages_it_was_given() {
        let named = |quote: &str, prior: u64| json!({"quote":quote,"evidence":{"priorChapter":2,"priorSentence":prior}});
        let given = [
            named("拖痕断开一条线。", 106),
            named("柜子露出一角。", 107),
            named("退后半步。", 103),
        ];
        let found = |left: &[Value]| named_findings_left((&given, &[]), (left, &[]));
        // Two passages are fixed; the third is unchanged.
        let others = [
            named("印子发烫。", 35),
            named("印子透红。", 35),
            named("退后半步。", 103),
        ];
        assert_eq!(found(&others), 1);
        // Worded differently but the same earlier passage again.
        assert_eq!(found(&[named("拖痕朝外翻着。", 106)]), 1);
        // Of three findings on one earlier passage, the one left counts once.
        let alike = [named("甲。", 35), named("乙。", 35), named("丙。", 35)];
        assert_eq!(
            named_findings_left((&alike, &[]), (&[named("丙。", 35)], &[])),
            1
        );
        // A rule's finding and the model's are the same when they cite the
        // same sentences.
        let rule =
            json!({"quote":"甲。","comparison":{"chapter":2,"firstSentence":34,"lastSentence":36}});
        assert_eq!(
            named_findings_left((&[rule], &[]), (&[named("乙。", 35)], &[])),
            1
        );
        let fact = json!({"sentence":4,"established":"印子平复了大半"});
        let same = json!({"sentence":9,"established":"印子平复了大半"});
        let facts =
            |left: &[Value]| named_findings_left((&[], &[fact.clone(), fact.clone()]), (&[], left));
        assert_eq!(facts(&[same]), 1);
        assert_eq!(facts(&[]), 0);
    }

    const RANGE: ChapterLengthRange = ChapterLengthRange {
        min: 2000,
        max: 3000,
    };

    fn scene(scene_type: &str, beats: usize, estimate: i64) -> Value {
        json!({
            "sceneType":scene_type,
            "goal":"拿到档案",
            "beats":(0..beats).map(|n| format!("节拍{n}")).collect::<Vec<_>>(),
            "estimatedCharacters":estimate
        })
    }

    fn plan(role: &str, goal: &str, scenes: Vec<Value>) -> Value {
        json!({"chapterRole":role,"chapterGoal":goal,"sceneExecution":scenes})
    }

    #[test]
    fn craft_role_ranges_stay_inside_the_user_range() {
        let range = |min, max| ChapterLengthRange { min, max };
        assert_eq!(role_range("过渡", RANGE), range(2000, 2500));
        assert_eq!(role_range("普通", RANGE), range(2250, 2750));
        assert_eq!(role_range("回报", RANGE), range(2500, 3000));
        assert_eq!(role_range("高潮", RANGE), range(2750, 3000));
        assert_eq!(role_range("未知", RANGE), RANGE);
    }

    fn codes(findings: &[Value]) -> Vec<String> {
        findings
            .iter()
            .map(|finding| finding["code"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn batch19_an_appearance_that_returns_to_an_older_chapter_is_a_reminder() {
        let memory = |chapter: i64, detail: &str| crate::work_memory::Memory {
            chapter,
            subject: "沈砚".into(),
            kind: "APPEARANCE".into(),
            detail: detail.into(),
        };
        let earlier = vec![
            memory(5, "裂纹从肩头延伸到下巴"),
            memory(6, "裂纹斜着爬过领口"),
        ];
        let audit = json!({"continuityDetails":[
            {"subject":"沈砚","kind":"APPEARANCE","detail":"裂纹从肩头延伸到下巴","quote":"他抬手，裂纹从肩头延伸到下巴。"},
            {"subject":"沈砚","kind":"APPEARANCE","detail":"裂纹斜着爬过领口","quote":"领口的扣子松着。"},
            {"subject":"沈砚","kind":"PREFERENCE","detail":"喝豆浆不加糖","quote":"他端起碗。"}
        ]});
        let body = "他抬手，裂纹从肩头延伸到下巴。领口的扣子松着。他端起碗。";
        let findings = appearance_regression_findings(&earlier, &audit, body);
        assert_eq!(codes(&findings), vec!["appearance_regression"]);
        assert_eq!(findings[0]["returnedFromChapter"], 5);
        assert_eq!(findings[0]["previousChapter"], 6);
        assert_eq!(findings[0]["previousDetail"], "裂纹斜着爬过领口");
        // The same look as the latest chapter is not a regression.
        let latest = json!({"continuityDetails":[
            {"subject":"沈砚","kind":"APPEARANCE","detail":"裂纹斜着爬过领口","quote":"领口的扣子松着。"}
        ]});
        assert!(appearance_regression_findings(&earlier, &latest, body).is_empty());
        // A quote the body no longer holds proves nothing.
        let absent = json!({"continuityDetails":[
            {"subject":"沈砚","kind":"APPEARANCE","detail":"裂纹从肩头延伸到下巴","quote":"正文里没有这句。"}
        ]});
        assert!(appearance_regression_findings(&earlier, &absent, body).is_empty());
    }

    #[test]
    fn craft_rule_findings_flag_plan_wording_copied_into_the_prose() {
        let plan = json!({"chapterGoal":"沈砚决定追查姐姐的下落","sceneExecution":[
            {"beats":["沈砚眼神从迷茫转为坚定，决定反击"]}]});
        let body = "雨停了。沈砚眼神从迷茫转为坚定，决定反击。他推开门。";
        let findings = rule_findings(&plan, body);
        assert_eq!(codes(&findings), vec!["summary_where_scene_needed"]);
        assert_eq!(findings[0]["severity"], "HIGH");
        assert_eq!(findings[0]["quote"], "沈砚眼神从迷茫转为坚定，决定反击。");
        assert_eq!(findings[0]["source"], "rule");
    }

    #[test]
    fn craft_rule_findings_flag_pseudo_precise_measures_beyond_two() {
        let body = "门开了三公分。他退后两步。灯闪了7秒。脚印六十八厘米。他停在两毫米外。";
        let findings = rule_findings(&json!({}), body);
        assert_eq!(codes(&findings), vec!["prose_wordy"; 3]);
        assert_eq!(findings[0]["quote"], "灯闪了7秒。");
    }

    #[test]
    fn craft_rule_findings_count_similes_but_not_words_that_contain_xiang() {
        let plain = "屏幕上的图像和录像都是像素。".repeat(10);
        assert!(rule_findings(&json!({}), &plain).is_empty());
        let similes = ["他像风。", "雨像针。", "灯像眼。", "门像嘴。", "夜像墨。"]
            .iter()
            .enumerate()
            .map(|(n, s)| format!("{n}{s}"))
            .collect::<String>();
        let findings = rule_findings(&json!({}), &similes);
        assert_eq!(codes(&findings), vec!["prose_wordy"; 3]);
    }

    #[test]
    fn craft_rule_findings_flag_narrator_causal_explanation() {
        let body = "他把碗放下，之所以不喝，是因为水已经凉了。他站起来。";
        let findings = rule_findings(&json!({}), body);
        assert!(findings
            .iter()
            .any(|finding| finding["code"] == "telling_not_showing"));
        // A character's own line is not the narrator explaining.
        assert!(rule_findings(&json!({}), "“我之所以来，是因为你。”").is_empty());
    }

    #[test]
    fn craft_rule_findings_flag_a_body_tic_used_twice_in_a_chapter() {
        let body = "他喉结动了动。她笑了。喉结又滚了一下。";
        let findings = rule_findings(&json!({}), body);
        assert_eq!(codes(&findings), vec!["word_repetition"]);
        assert_eq!(findings[0]["quote"], "喉结又滚了一下。");
        assert!(rule_findings(&json!({}), "他喉结动了动。她笑了。").is_empty());
    }

    #[test]
    fn craft_tics_the_recent_chapters_lean_on_are_listed_for_the_writer() {
        let history = vec![
            "他喉结滚动。她看着他。".to_string(),
            "喉结一紧。指尖发凉。".to_string(),
        ];
        assert_eq!(overused_tics(&history), vec!["喉结".to_string()]);
        assert!(overused_tics(&[]).is_empty());
    }

    #[test]
    fn craft_habit_count_sums_similes_tics_measures_and_panels() {
        assert_eq!(habit_count("他推开门。"), 0);
        assert_eq!(
            habit_count("指尖停在键上，像被磁石吸住，三毫米外是【警告】。"),
            4
        );
        assert_eq!(habit_count("屏幕上的图像全是像素。"), 0);
    }

    #[test]
    fn craft_planner_scene_labels_reach_the_skills_written_for_them() {
        // Labels a real planner used (2026-10-19) that no skill listed.
        let plan = json!({"chapterRole":"重要","sceneExecution":[
            {"sceneType":"动作冲突"},{"sceneType":"过渡"}
        ]});
        let signals = plan_signals(&plan, Some(6));
        assert_eq!(
            signals.scene_types,
            vec!["战斗".to_string(), "转场".to_string()]
        );
        let render = guidance_skill_ids(&guidance("render", &signals).unwrap());
        assert!(render.contains(&"S30".to_string()), "{render:?}");
        assert!(render.contains(&"S34".to_string()), "{render:?}");
    }

    #[test]
    fn craft_planner_is_offered_the_scene_types_the_skills_know() {
        let inputs = planning_inputs(Some(5), &[], RANGE).unwrap();
        let options = inputs["sceneTypeOptions"].as_array().unwrap();
        for known in ["战斗", "信息揭示", "情绪峰值", "转场", "调查", "日常"] {
            assert!(options.contains(&json!(known)), "{known} missing");
        }
    }

    #[test]
    fn craft_chapter_planning_follows_the_previous_chapter_role_and_scenes() {
        let recent = vec![
            json!({"chapterNo":7,"chapterGoal":"潜入档案库","ending":"灯灭了。",
            "chapterRole":"高潮前","sceneTypes":["调查","关系转折"]}),
        ];
        let inputs = planning_inputs(Some(8), &recent, RANGE).unwrap();
        let plan = guidance_skill_ids(&inputs["craftGuidance"]);
        for expected in ["S20", "S22", "S05"] {
            assert!(
                plan.contains(&expected.to_string()),
                "{expected} not in {plan:?}"
            );
        }
    }

    #[test]
    fn craft_planning_inputs_carry_recent_chapters_roles_and_guidance() {
        let recent =
            vec![json!({"chapterNo":1,"chapterGoal":"林默接下委托","ending":"门外有人敲了三下。"})];
        let inputs = planning_inputs(Some(2), &recent, RANGE).unwrap();
        assert_eq!(inputs["chapterNumber"], 2);
        assert_eq!(inputs["recentChapters"], json!(recent));
        let roles = inputs["chapterRoleOptions"].as_array().unwrap();
        assert_eq!(roles.len(), CHAPTER_ROLES.len());
        assert_eq!(roles[0], json!({"role":"普通","min":2250,"max":2750}));
        let skills = inputs["craftGuidance"]["skills"].as_array().unwrap();
        assert!(skills.iter().any(|skill| skill["skillId"] == "S26"));
        assert!(skills.iter().any(|skill| skill["skillId"] == "S13"));
        assert!(skills
            .iter()
            .all(|skill| skill["reason"].as_str().is_some_and(|r| !r.is_empty())));
    }

    #[test]
    fn craft_accepts_a_plan_with_a_role_and_a_new_goal() {
        let ok = plan(
            "普通",
            "查明委托人的记忆为何被覆盖",
            vec![
                scene("调查", 3, 900),
                scene("对峙", 3, 900),
                scene("揭示", 2, 700),
            ],
        );
        assert_eq!(validate_plan_craft(&ok, &[]), Ok(()));
    }

    #[test]
    fn craft_rejects_a_missing_role_but_not_a_scene_without_beats() {
        let no_role = json!({"chapterGoal":"目标","sceneExecution":[scene("调查", 3, 2500)]});
        assert_eq!(
            validate_plan_craft(&no_role, &[]),
            Err("B08_PLAN_ROLE_INVALID".into())
        );
        // Owner decision (2026-10-23): beat counts and per-beat lengths are
        // retired; a chapter is written whole and sized afterwards.
        let one_beat = plan("普通", "目标", vec![scene("调查", 1, 2500)]);
        assert_eq!(validate_plan_craft(&one_beat, &[]), Ok(()));
    }

    #[test]
    fn craft_rejects_a_goal_that_repeats_a_recent_chapter() {
        let recent = vec![json!({"chapterNo":1,"chapterGoal":"林默决定调查委托人。"})];
        let repeated = plan(
            "普通",
            "林默决定调查委托人",
            vec![
                scene("调查", 3, 900),
                scene("对峙", 3, 900),
                scene("揭示", 2, 700),
            ],
        );
        assert_eq!(
            validate_plan_craft(&repeated, &recent),
            Err("B08_PLAN_GOAL_REPEATED".into())
        );
    }

    #[test]
    fn craft_plan_signals_read_role_and_scene_types() {
        let committed = plan(
            "回报",
            "目标",
            vec![scene("战斗", 3, 900), scene("对话为主", 2, 600)],
        );
        let signals = plan_signals(&committed, Some(5));
        assert_eq!(signals.chapter_number, Some(5));
        assert_eq!(signals.chapter_role.as_deref(), Some("回报"));
        assert_eq!(signals.scene_types, vec!["战斗", "对话为主"]);
    }

    #[test]
    fn batch38_craft_scene_types_reach_the_skill_signals() {
        let plan = json!({"chapterRole":"重要","craft":{"scenes":[
            {"place":"审讯室","sceneType":"对话为主","conflict":"两人对峙","events":["他逼问"],"readerQuestion":"谁在说谎"},
            {"place":"档案室","sceneType":"设定交代","conflict":"档案缺页","events":["她翻档案"],"readerQuestion":"缺的那页写了什么"}
        ]}});
        let signals = plan_signals(&plan, Some(7));
        assert_eq!(signals.scene_types, vec!["对话为主", "设定交代"]);
    }

    #[test]
    fn craft_typography_makes_punctuation_full_width_and_keeps_labels() {
        assert_eq!(
            normalize_typography("他说:走吧,别回头!真的?好...我知道了."),
            "他说：走吧，别回头！真的？好……我知道了。"
        );
        assert_eq!(
            normalize_typography("备注：S.Y. 已归档，倒计时00:07，峰值0.87，日期2013.08.17。"),
            // Decimal points and clock colons stay as they are written.
            "备注：S．Y． 已归档，倒计时00:07，峰值0.87，日期2013.08.17。"
        );
        assert_eq!(
            normalize_typography("什么？？！！不行。。"),
            "什么？？！！不行。"
        );
        assert_eq!(
            normalize_typography("第一段。\n\n\n\n第二段。"),
            "第一段。\n\n第二段。"
        );
        assert_eq!(normalize_typography("——好吧……"), "——好吧……");
    }

    #[test]
    fn round130_a_short_line_of_the_latest_chapter_is_avoided_then_rewritten() {
        // Real run round 12: chapter 9 spoke chapter 8's exchanges again
        // (“什么时候的事。”“上个月。”), one chapter later.
        let history = [
            "“什么时候的事。”\n“上个月。”沈砚把袖子卷起。“好。”".to_string(),
            "陈默看着他。“记着。”他说。".to_string(),
        ];
        // Only the question that opens the exchange is avoided; the answer
        // is often a natural reply the next chapter may still speak.
        assert_eq!(recent_short_lines(&history), ["什么时候的事。"]);
        assert!(recent_short_lines(&[]).is_empty());
        let body = "陈伯点头。\n“什么时候的事。”\n“上个月。”\n“记着。”";
        let findings = short_line_findings(&history, body);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0]["quote"]
            .as_str()
            .unwrap()
            .contains("什么时候的事"));
    }

    #[test]
    fn batch7_a_lone_short_line_out_of_its_exchange_is_not_flagged() {
        // Batch 7: “上个月。” alone is a natural reply; only the same
        // question and answer together are a repetition.
        let history = ["“什么时候的事。”\n“上个月。”".to_string()];
        let body = "陈伯点头。\n“上个月。”\n“记着。”";
        assert!(short_line_findings(&history, body).is_empty());
    }

    #[test]
    fn batch7_the_same_exchange_with_other_punctuation_is_still_flagged() {
        let history = ["“什么时候的事。”\n“上个月。”".to_string()];
        let body = "“什么时候的事？”\n“上个月！”";
        assert_eq!(short_line_findings(&history, body).len(), 1);
    }

    #[test]
    fn batch28_a_sentence_used_once_in_the_last_chapter_reaches_the_writer() {
        // Batch 27 acceptance: 8 sentences were still copied word for word
        // and rewritten afterwards, because a phrase used once was not in
        // the avoid list.
        let history = [
            "沈砚把录音带翻了个面，按下播放键。“你听了。”".to_string(),
            "他走了。".to_string(),
        ];
        let listed = recent_sentences(&history);
        assert!(listed
            .iter()
            .any(|sentence| sentence.starts_with("沈砚把录音带翻了个面")));
        // Too short to be a copied sentence.
        assert!(!listed.iter().any(|sentence| sentence == "他走了。"));
        assert!(recent_sentences(&[]).is_empty());
    }

    #[test]
    fn batch28_a_line_spoken_in_two_recent_chapters_is_avoided() {
        // Batch 27 acceptance: 第三个是我自己 came back two chapters later.
        let history = [
            "“第三个是我自己。”沈砚说。".to_string(),
            "“笔迹对得上。”他说。".to_string(),
            "“第三个是我自己。”".to_string(),
        ];
        assert_eq!(repeated_short_lines(&history), ["第三个是我自己"]);
        // A lone natural reply is not a reuse.
        assert!(repeated_short_lines(&["“上个月。”".to_string()]).is_empty());
    }

    #[test]
    fn batch8_the_cup_gesture_of_the_real_sample_is_flagged() {
        // The 2026-12-03 acceptance: chapter 7 staged the cup this way, and
        // chapter 8 restaged it with a new tail, which the terminal review
        // caught by hand.
        let history = vec!["林薇没说话。她把杯子端起来，转了小半圈，又放下。".to_string()];
        let body = "“三遍。”她把杯子端起来，转了小半圈，又放下，“你那个数，跟这个，对得上。”";
        let findings = replayed_gesture_findings(&history, body, "");
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0]["problem"]
            .as_str()
            .unwrap()
            .contains("转了小半圈"));
        // The new tail is why the copied-sentence check let it through.
        assert!(copied_sentence_findings(&history, body).is_empty());
    }

    #[test]
    fn batch8_a_five_character_gesture_stays_below_the_threshold() {
        // A known boundary: the earlier cup beat shares only five
        // characters, below the eight the gesture check looks for.
        let history = vec!["她把杯子端起来，转了小半圈，又放下。".to_string()];
        let body = "她捏着杯耳转了小半圈，没喝。";
        assert!(replayed_gesture_findings(&history, body, "").is_empty());
    }

    #[test]
    fn craft_repeated_phrases_lists_twice_used_phrases_once() {
        let texts = vec![
            "他把那张泛黄的旧照片翻过来看。雨还在下。".to_string(),
            "她又提起那张泛黄的旧照片翻过来看的事。".to_string(),
        ];
        let phrases = repeated_phrases(&texts);
        assert_eq!(phrases, vec!["那张泛黄的旧照片翻过来看".to_string()]);
        assert!(repeated_phrases(&["各不相同的一句话。".to_string()]).is_empty());
    }

    #[test]
    fn craft_overused_phrases_lists_third_uses_in_the_new_text_only() {
        let motif = "白裙下摆扬起，褶皱里藏着三颗蓝莓籽";
        let history = vec![format!("第一章{motif}。"), format!("第二章{motif}。")];
        assert_eq!(
            overused_phrases(&history, &format!("他又看见{motif}。")),
            vec![format!("{motif}。")]
        );
        assert!(overused_phrases(&history, "他什么也没看见。").is_empty());
        assert!(overused_phrases(&history[..1], &format!("又是{motif}。")).is_empty());
    }

    #[test]
    fn batch11_placeholder_titles_are_recognised() {
        for title in [
            "第1章 · 开篇",
            "第12章 · 当前卷推进",
            "第3章",
            "开篇",
            "当前卷推进",
        ] {
            assert!(is_placeholder_chapter_title(title), "{title}");
            assert!(chapter_title_problem(title).is_some(), "{title}");
        }
        for title in ["门禁记录少了一页", "杯耳的缺口", "第37份备份"] {
            assert!(!is_placeholder_chapter_title(title), "{title}");
            assert!(chapter_title_problem(title).is_none(), "{title}");
        }
    }

    #[test]
    fn batch11_a_models_title_keeps_its_own_words_only() {
        assert_eq!(clean_chapter_title("第3章 · 门禁记录"), "门禁记录");
        assert_eq!(clean_chapter_title("第10章：杯耳的缺口"), "杯耳的缺口");
        assert_eq!(clean_chapter_title("  杯耳的缺口  "), "杯耳的缺口");
        assert_eq!(clean_chapter_title("第一份备份"), "第一份备份");
        assert_eq!(
            chapter_title_problem(&"长".repeat(CHAPTER_TITLE_MAX_CHARS + 1)),
            Some("too_long")
        );
    }

    #[test]
    fn batch12_an_object_left_at_a_fixed_place_is_not_used_elsewhere() {
        let plan = json!({"craft":{"situationChange":{"before":"","after":"胶片显影成功；陶瓷杯仍留在B区库房抽屉内。"}}});
        let body = "母亲端着水杯回来，放下。\n沈砚拿起杯子，没喝。\n沈砚把水喝完，杯底扣回茶几，杯耳缺口朝上。";
        let findings = planned_object_state_findings(&plan, body);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "planned_object_state_conflict");
        assert_eq!(findings[0]["severity"], "HIGH");
        assert_eq!(findings[0]["quote"], "沈砚拿起杯子，没喝。");
    }

    #[test]
    fn batch12_returning_to_the_place_or_carrying_the_object_is_fine() {
        let plan = json!({"craft":{"situationChange":{"after":"陶瓷杯仍留在B区库房抽屉内。"}}});
        let body = "他回到B区库房，拉开抽屉，把杯子拿出来喝了一口。";
        assert!(planned_object_state_findings(&plan, body).is_empty());
        let carried = json!({"craft":{"situationChange":{"after":"胶片放在背包侧袋里。"}}});
        assert!(planned_object_state_findings(&carried, "他摸出胶片，对着灯看。").is_empty());
        assert!(planned_object_state_findings(&plan, "他推门出去，雨还在下。").is_empty());
    }

    #[test]
    fn batch13_a_short_sentence_staged_three_times_in_one_chapter_is_a_repeat() {
        let body = "沈砚把左手从裤袋里拿出来。\n他说了句什么。\n沈砚把左手从裤袋里拿出来。\n她看着。\n沈砚把左手从裤袋里拿出来。";
        let findings = copied_sentence_findings(&[], body);
        assert!(findings.iter().any(|finding| finding["problem"]
            .as_str()
            .unwrap_or_default()
            .contains("第三次")));
    }

    #[test]
    fn batch13_a_short_second_use_across_chapters_is_rewritten() {
        let history = vec!["前文。她扣上盒盖，抱在怀里。".to_string()];
        let body = "小满把纽扣放进盒里。她扣上盒盖，抱在怀里。";
        let findings = copied_sentence_findings(&history, body);
        assert_eq!(findings.len(), 1);
        assert!(findings[0]["problem"]
            .as_str()
            .unwrap_or_default()
            .contains("一字不差"));
    }

    #[test]
    fn batch47_a_long_copied_passage_is_found() {
        let copied = "沈砚把底片放回牛皮纸袋，指尖在封口上停了一下，随后把纸袋塞进背包最里层，拉上拉链，起身把椅子推回桌下，走到门口又回头看了一眼那盏还亮着的台灯，才把外套搭在臂弯里，摸出钥匙扣在掌心转了一圈，确认门锁扣好。";
        assert!(copied.chars().count() >= 80);
        let history = vec![format!("前章结尾。{copied}然后他关灯离开。")];
        let body = format!("本章开头。{copied}门在身后合上。");
        let span = copied_prior_span(&history, &body).expect("long copy is found");
        assert!(span.contains("沈砚把底片放回牛皮纸袋"));
        let findings = copied_span_findings(&history, &body);
        assert!(!findings.is_empty());
        assert!(findings.iter().all(|finding| finding["quote"]
            .as_str()
            .is_some_and(|quote| body.contains(quote))));
    }

    #[test]
    fn p105_p1_06_long_copied_passage_is_split_into_rewritable_findings() {
        let first = "指头碰到塑料壳，没实感，像隔着层水。他往里按了按，指头尖陷进去半截，绿灯闪了一下，灭了。";
        let second = "他把整只手按上去。面板内部的线路隔着一层壳传来微弱的麻意，他再往里探，碰着某个凸起的小部件，往下一压。铁门后头咔嗒一声，锁舌缩回去了。";
        let third = "许棠把门推开一条缝，里头黑得看不见底。“你手还能这样用。”“就这一会儿。”林屿把手抽回来，掌心里那层虚白退了一点，手又有了重量。";
        let copied = format!("{first}\n\n{second}\n\n{third}");
        assert!(copied.chars().count() >= 160);
        let history = vec![format!("前章。{copied}后文。")];
        let body = format!("开头。{copied}结尾。");
        let findings = copied_span_findings(&history, &body);
        assert!(findings.len() >= 2, "long copy must be split, got {}", findings.len());
        for finding in &findings {
            let quote = finding["quote"].as_str().expect("quote");
            assert!(quote.chars().count() <= 160, "chunk too long: {}", quote.chars().count());
            assert!(body.contains(quote));
            assert_eq!(finding["code"], "copied_passage");
        }
        let joined = findings
            .iter()
            .filter_map(|finding| finding["quote"].as_str())
            .collect::<String>();
        assert!(joined.contains(first) && joined.contains(second) && joined.contains(third));
    }

    #[test]
    fn batch47_a_short_overlap_is_not_a_copied_passage() {
        let history = vec!["她扣上盒盖，抱在怀里，转身走进雨里。".to_string()];
        let body = "小满收好纽扣。她扣上盒盖，抱在怀里，转身走进雨里。";
        assert!(copied_prior_span(&history, body).is_none());
    }

    #[test]
    fn batch47_a_sentence_written_twice_in_one_chapter_is_found() {
        let sentence = "沈砚把黄铜钥匙扣塞进贴身口袋，又隔着布料按了按。";
        assert!(sentence.chars().count() >= 20);
        let body = format!("{sentence}走廊尽头的灯灭了。{sentence}他贴着墙往前挪。{sentence}");
        assert_eq!(repeated_sentence_span(&body).as_deref(), Some(sentence));
    }

    #[test]
    fn a_twenty_character_sentence_repeated_twice_is_blocked_but_a_refrain_is_not() {
        // Real run 2026-12-30 chapter 4: two length expansions inserted the
        // same 32-character sentence once each; the old 3-hit rule missed it.
        let sentence = "沈砚把钥匙重新挂回脖子上，拉过衣领把它遮住。";
        assert!(sentence.chars().count() >= 20);
        let body = format!("{sentence}\n\n{sentence}\n\n走廊里没人。");
        assert_eq!(repeated_sentence_span(&body).as_deref(), Some(sentence));

        let separated = format!("{sentence}\n\n他往门外看了一眼。\n\n{sentence}\n\n走廊里没人。");
        assert!(repeated_sentence_span(&separated).is_none());

        let refrain = "“你先回去。”";
        let allowed = format!("{refrain}\n\n他把门带上。\n\n{refrain}\n\n楼道里静下来。");
        assert!(repeated_sentence_span(&allowed).is_none());

        let short = "他把钥匙收好。";
        let short_twice = format!("{short}\n\n门外响起脚步声。\n\n{short}");
        assert!(repeated_sentence_span(&short_twice).is_none());
    }

    #[test]
    fn a_sentence_without_its_subject_is_found_and_a_named_one_is_not() {
        let names = vec!["沈砚".to_string(), "林婉".to_string()];
        // RV-03: a narrative action right after dialogue is a clear-context
        // omission, not a defect; the two opening fragments with no subject
        // context at all are still found.
        let broken = "低下头去，指甲抠进工牌背面那层黑亮的油渍里。\n低声说，喉咙里干得冒烟。\n“走。”拽了他一把，门外是空的。";
        let findings = subjectless_narrative_findings(broken, &names);
        let quotes = findings
            .iter()
            .filter_map(|finding| finding["quote"].as_str())
            .collect::<Vec<_>>();
        assert_eq!(findings.len(), 2, "{findings:?}");
        assert!(quotes.iter().any(|quote| quote.contains("低下头去")));
        assert!(quotes.iter().any(|quote| quote.contains("低声说")));
        assert!(!quotes.iter().any(|quote| quote.contains("拽了他一把")));

        // Continuous actions after an explicit subject and dialogue lines with
        // verb-initial clauses are not defects either.
        let continuous = "沈砚推开门，走进铺子。\n低下头去，把鞋上的泥蹭掉。\n低声说了句“打烊了”。";
        assert!(subjectless_narrative_findings(continuous, &names).is_empty());
        let with_dialogue = "“把东西放下。转身就走。”\n低声说了一句，他把门带上。\n拽了他一把，门外是空的。";
        assert!(subjectless_narrative_findings(with_dialogue, &names).is_empty());
        // Without any subject context, a bare action is still reported.
        let no_context = "屋里没人。\n拽了他一把，门外是空的。";
        assert_eq!(subjectless_narrative_findings(no_context, &names).len(), 1);

        let named = "沈砚低下头去，指甲抠进工牌背面。\n林婉低声说，喉咙里干得冒烟。\n他知道，看来这事没有完。\n低头看手机的人很多。";
        assert!(subjectless_narrative_findings(named, &names).is_empty());
    }

    #[test]
    fn batch47_a_broken_continuity_reply_keeps_its_valid_items() {
        let good = json!({
            "sentence":0,"chapter":1,"priorSentence":0,
            "currentQuote":"走廊尽头的灯灭了","priorQuote":"走廊尽头的灯灭了",
            "kind":"REPEATED_EVENT","reason":"同一句披露又出现"
        });
        let mut bad = good.clone();
        bad["hardEvidence"] = json!({
            "relation":"COMPLETED_OUTCOME_REPLAYED",
            "priorOutcome":"她说了巡视时间"
        });
        let raw = json!({
            "contradictions":[],"catchphrases":[],
            "narrativeIssues":[good, bad]
        });
        let salvaged = salvage_continuity_payload("CHECK_CONTINUITY", &raw).expect("salvaged");
        let items = salvaged["narrativeIssues"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|item| item.get("hardEvidence").is_none()));
    }

    #[test]
    fn write04_an_incomplete_item_is_dropped_while_a_valid_finding_survives() {
        let good = json!({
            "sentence":44,"chapter":4,"priorSentence":60,
            "currentQuote":"他把金属片搁在桌面上","priorQuote":"她把金属片推过桌面",
            "kind":"STATE_CONFLICT","reason":"金属片的位置与前章冲突",
            "hardEvidence":{
                "relation":"INCOMPATIBLE_STATES",
                "priorOutcome":"金属片在桌面上","currentOutcome":"他把金属片收进口袋"
            }
        });
        let unfinished = json!({
            "sentence":9,"chapter":5,"priorSentence":40,
            "currentQuote":"他掀起那张金属片",
            "hardEvidence":null
        });
        let raw = json!({
            "contradictions":[],"catchphrases":[],
            "narrativeIssues":[good, unfinished]
        });
        assert!(crate::model_output::check("CHECK_CONTINUITY", &raw).is_err());
        let salvaged = salvage_continuity_payload("CHECK_CONTINUITY", &raw).expect("salvaged");
        let items = salvaged["narrativeIssues"].as_array().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["sentence"], json!(44));
    }

    #[test]
    fn batch47_a_confirm_reply_with_an_extra_field_is_salvaged() {
        let raw = json!({
            "narrativeIssues":[{
                "sentence":3,"chapter":2,"priorSentence":5,
                "currentQuote":"她又把巡视时间说了一遍","priorQuote":"她把巡视时间说了一遍",
                "kind":"REPEATED_EVENT","reason":"同一披露再次发生",
                "hardEvidence":{
                    "relation":"COMPLETED_OUTCOME_REPLAYED",
                    "priorOutcome":"她说出了巡视时间","currentOutcome":"她说出了巡视时间"
                }
            }],
            "dismissedCandidates":[{
                "number":0,"relation":"SHOWN_TRANSITION",
                "currentQuote":"他推门进去","earlierQuote":"他推门进去","reason":"不是重演"
            }]
        });
        let salvaged =
            salvage_continuity_payload("CONFIRM_NARRATIVE_CONTINUITY", &raw).expect("salvaged");
        assert_eq!(salvaged["narrativeIssues"].as_array().unwrap().len(), 1);
        let dismissed = &salvaged["dismissedCandidates"].as_array().unwrap()[0];
        assert!(dismissed.get("reason").is_none());
    }

    #[test]
    fn batch47_a_reply_without_known_fields_is_not_salvaged() {
        let raw = json!({"text":"不是规范回复"});
        assert!(salvage_continuity_payload("CHECK_CONTINUITY", &raw).is_none());
    }

    #[test]
    fn batch13_a_gesture_is_looked_for_in_eight_chapters() {
        let history = (0..8)
            .map(|index| {
                if index == 6 {
                    "她昨天把杯子端起来，转了小半圈，又放下。".to_string()
                } else {
                    format!("第{index}章的正文。")
                }
            })
            .collect::<Vec<_>>();
        let body = "林薇把杯子端起来，转了小半圈，没喝。";
        assert!(!replayed_gesture_findings(&history, body, "").is_empty());
    }

    #[test]
    fn batch14_an_identifier_tail_is_not_a_year() {
        let bible = "编号 B-12-1987 对应沈瑶身份证尾号。";
        let plan = json!({"craft":{"situationChange":{"after":"拿到登记簿。"}}});
        let findings = number_time_findings(bible, &plan, "1987年，沈瑶二十岁。");
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "identifier_year_misuse");
        assert!(number_time_findings(bible, &plan, "2024年，他回到上海。").is_empty());
        assert!(number_time_findings(bible, &plan, "他想起编号B-12-1987。").is_empty());
    }

    #[test]
    fn batch50_body_integrity_flags_json_splices_and_fences() {
        let spliced = body_integrity_findings("他把玉珏放回案上。}，{他转身出门。");
        assert_eq!(spliced[0]["code"], "body_integrity");
        assert!(spliced.iter().any(|finding| finding["problem"]
            .as_str()
            .unwrap_or_default()
            .contains("拼接")));
        assert!(!body_integrity_findings("```\n他把玉珏放回案上。\n```").is_empty());
        assert!(body_integrity_findings("他把玉珏放回案上，转身出门。").is_empty());
    }

    #[test]
    fn batch73_text_integrity_flags_dangling_openers_unpaired_quotes_and_repeats() {
        let dangling = text_integrity_findings("他打开表盖，内壁刻着一行小字，笔画新得发亮：");
        assert_eq!(dangling[0]["code"], "dangling_opener");
        assert!(text_integrity_findings("他说：“走吧。”").is_empty());
        let unpaired = text_integrity_findings("他说：“走吧。他转身出门。");
        assert!(unpaired
            .iter()
            .any(|finding| finding["code"] == "unpaired_quote"));
        let repeated =
            text_integrity_findings("他伸手把门推开，走进雨里。\n\n他伸手把门推开，走进雨里。");
        assert!(repeated
            .iter()
            .any(|finding| finding["code"] == "repeated_paragraph"));
        assert!(text_integrity_findings("他把门推开，走进雨里。\n\n雨点砸在伞面上。").is_empty());
    }

    #[test]
    fn repair_text_integrity_keeps_missing_content_visible() {
        let raw = "“就在那时候动。”那是唯一的窗口期。”\n\n他把门推开，走进雨里。\n\n他把门推开，走进雨里。\n\n他打开表盖，内壁刻着一行小字：";
        let repaired = repair_text_integrity(raw);
        assert_eq!(repaired.matches("他把门推开，走进雨里。").count(), 1);
        assert!(repaired.starts_with("“就在那时候动。”那是唯一的窗口期。"));
        assert!(repaired.ends_with('：'));
        assert_eq!(text_integrity_findings(&repaired)[0]["code"], "dangling_opener");

        for unfinished in ["沈砚只说了两个字：“", "他说：“走吧。他转身出门。", "他说：“”"] {
            assert_eq!(repair_text_integrity(unfinished), unfinished);
            assert!(!text_integrity_findings(unfinished).is_empty());
        }
        let multiline = "“这话别再提。\n我不想再听。”";
        assert_eq!(repair_text_integrity(multiline), multiline);
        assert!(text_integrity_findings(multiline).is_empty());
    }

    #[test]
    fn audit_c1_counts_subjectless_occurrences_even_with_named_objects() {
        let names = vec!["林婉".into()];
        assert_eq!(subjectless_narrative_findings("把林婉拉回屋里。低下头去。门外起了风。低下头去。", &names).len(), 3);
        assert!(subjectless_narrative_findings("转身的动作牵扯到旧伤。将军走了过来。", &names).is_empty());
    }

    #[test]
    fn a_clean_prose_proxy_does_not_verify_character_entrance() {
        let guidance = json!({"stage":"render","skills":[{"skillId":"S11","title":"人物登场"}]});
        let audit = audit_skills(&guidance, "石头。");
        assert_eq!(audit["scope"], "PROSE_PROXY_ONLY");
        assert_eq!(audit["skills"][0]["status"], "prose_checks_passed");
        assert_eq!(audit["skills"][0]["methodVerified"], false);
    }

    #[test]
    fn audit_c2_counts_complete_sentence_positions_and_all_repeat_groups() {
        let a = "沈砚把手里那叠沾了雨水的纸塞回抽屉的最底层。";
        let b = "林婉蹲下身摸了摸木箱边缘被铁针划出来的记号。";
        assert!(repeated_sentence_span(&format!("他念：{a}风停了。她又念：{a}雨大了。{a}")).is_none());
        let body = format!("{a}{a}风停了。{b}{b}");
        assert_eq!(repeated_sentence_counts(&body), BTreeMap::from([(a, 2), (b, 2)]));
    }

    #[test]
    fn s2_g6_storyboard_narration_is_flagged_and_mixed_prose_is_not() {
        let storyboard = (0..22)
            .map(|index| format!("他走过第{index}块石板。"))
            .collect::<Vec<_>>()
            .join("\n");
        // RV-03: storyboard stays a rewrite hint (paragraph_style_findings)
        // and no longer joins the blocking text integrity findings.
        let findings = paragraph_style_findings(&storyboard);
        assert!(
            findings
                .iter()
                .any(|finding| finding["code"] == "storyboard_paragraphs"),
            "{findings:?}"
        );
        assert!(!text_integrity_findings(&storyboard)
            .iter()
            .any(|finding| finding["code"] == "storyboard_paragraphs"));
        let mixed = (0..22)
            .map(|index| {
                if index % 2 == 0 {
                    format!("他走过第{index}块石板，听见巷口传来一声闷响。脚步没停，手已经按在账本上。")
                } else {
                    format!("他走过第{index}块石板。")
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(paragraph_style_findings(&mixed).is_empty());
    }

    #[test]
    fn s2_g7_placeholder_names_are_flagged_in_prose_and_plan() {
        assert_eq!(placeholder_name_hits("保安甲把门推开。"), vec!["保安甲"]);
        assert!(placeholder_name_hits("装甲车停在码头。").is_empty());
        let findings = placeholder_name_findings("保安甲把门推开。\n“王某，你过来。”");
        assert!(findings
            .iter()
            .any(|finding| finding["code"] == "placeholder_name"));
        for ordinary in [
            "由于某种原因，他没有回答。",
            "关于某事，大家都没有再提。",
            "对于某人来说，这个选择并不轻松。",
            "他们位于某处废弃的仓库。",
            "他向某个方向走去。",
        ] {
            assert!(
                placeholder_name_hits(ordinary).is_empty(),
                "{ordinary} must not be read as a placeholder name"
            );
        }
        assert_eq!(placeholder_name_hits("王某说：“走吧。”"), vec!["王某"]);
        assert_eq!(placeholder_name_hits("他把信交给李某。"), vec!["李某"]);
        for placeholder in [
            "王某突然说：“走吧。”",
            "王某皱眉。",
            "王某低声问。",
            "王某日程排得很满。",
            "李某时间不够。",
            "赵某地位很高。",
            "王某人很好。",
        ] {
            assert_eq!(
                placeholder_name_hits(placeholder),
                vec![format!("{}某", placeholder.chars().next().unwrap())],
                "{placeholder} must still be read as a placeholder name"
            );
        }
        let plan = json!({"craft":{"scenes":[{"people":[{"name":"保安甲"}]}],"landmarks":[{"scene":1,"action":"把门推开","newConsequence":"发现里面没人"}]}});
        let problems = plan_placeholder_name_problems(&plan);
        assert!(problems.iter().any(|problem| problem.contains("保安甲")));
        let clean = json!({"craft":{"scenes":[{"people":[{"name":"沈砚"}]}]}});
        assert!(plan_placeholder_name_problems(&clean).is_empty());
    }

    #[test]
    fn batch73_a_reveal_sentence_is_not_replaced_wholesale() {
        let body =
            "他打开表盖。蚀刻的数字旁边多了一行小字，笔画新得发亮：\n\n你听见的，是她正在被删除的现在。";
        let chars = body.chars().count();
        let quote = "你听见的，是她正在被删除的现在。".chars().count();
        let (start, end) = (chars - quote, chars);
        assert!(reveal_lost(
            body,
            start,
            end,
            "沈砚盯着那行字，一个字一个字读过去，读到“删除”时表针顿了一下。"
        ));
        assert!(!reveal_lost(
            body,
            start,
            end,
            "你听见的，是她正在被删掉的现在。"
        ));
        let dialogue = "他低声说：“明天别来。”";
        let opening = "他低声说：“".chars().count();
        assert!(reveal_lost(
            dialogue,
            opening,
            dialogue.chars().count(),
            "“"
        ));
        assert!(!reveal_lost(
            dialogue,
            opening,
            dialogue.chars().count(),
            "明天别来。”"
        ));
        // Batch 74: a passage carrying its own opener is replaced whole, so
        // no opener is left behind; a repeated disclosure may become a
        // retelling instead of being said again.
        let whole = "他打开表盖，内壁刻着一行小字：你听见的，是她正在被删除的现在。";
        let carried = "内壁刻着一行小字：你听见的，是她正在被删除的现在。".chars().count();
        let (start, end) = (whole.chars().count() - carried, whole.chars().count());
        assert!(!reveal_lost(
            whole,
            start,
            end,
            "他打开表盖，内壁刻着一行字，字迹被磨花了。"
        ));
    }

    #[test]
    fn batch14_a_countdown_must_end_at_the_deadline() {
        let plan = json!({"craft":{}});
        let body = "7:03。倒计时浮窗跳着03:59:47。凌晨四点，批量覆盖。";
        let findings = number_time_findings("", &plan, body);
        assert!(findings
            .iter()
            .any(|finding| finding["code"] == "countdown_deadline_mismatch"));
        let consistent = "23:07。倒计时浮窗跳着04:53:00。凌晨四点，批量覆盖。";
        assert!(!number_time_findings("", &plan, consistent)
            .iter()
            .any(|finding| finding["code"] == "countdown_deadline_mismatch"));
    }

    #[test]
    fn natural_countdown_cannot_reuse_last_nights_deadline_after_a_day_turn() {
        let plan = json!({"craft":{}});
        let opening = "广播通知：所有修复员须在今晚十二点前上交今日操作日志。";
        let tail = "广播里的倒计时滴答作响，离十二点还有不到十个小时。";
        let stale = format!("{opening}深夜两点，沈砚修好照片。第二天中午，他走进食堂。{tail}");
        let has_mismatch = |text: &str| {
            number_time_findings("", &plan, text).iter()
                .any(|finding| finding["code"] == "countdown_deadline_mismatch")
        };
        assert!(has_mismatch(&stale));
        assert!(!has_mismatch(&format!("{opening}当晚十点，沈砚赶到楼下。{tail}")));
        assert!(!has_mismatch(&format!("{opening}第二天中午，广播宣布新的截止时间：今晚十二点前。{tail}")));
        assert!(!has_mismatch(&format!("{opening}次日中午，广播说期限改到三天后。{tail}")));
    }

    #[test]
    fn midnight_cutoff_is_already_elapsed_in_the_early_morning() {
        let plan = json!({"craft":{}});
        let opening = "广播通知：所有修复员须在今晚十二点前上交今日操作日志。";
        let countdown = "深夜两点，距离截止还有十个小时。";
        let findings = number_time_findings(
            "",
            &plan,
            &format!("{opening}{countdown}第二天中午，他走进食堂。"),
        );
        assert!(findings.iter().any(|finding| {
            finding["code"] == "countdown_deadline_mismatch" && finding["quote"] == countdown
        }));
        for passage in [
            "当晚十点，距离截止还有两个小时。",
            "深夜两点，截止已经过去两个小时。",
            "广播说期限延至中午十二点。深夜两点，距离截止还有十个小时。",
            "凌晨两点，广播宣布新期限是今晚十二点前。距离截止还有二十二个小时。",
            "深夜两点，他攥住怀表。距离扫描还有十分钟。",
        ] {
            assert!(
                !number_time_findings("", &plan, &format!("{opening}{passage}"))
                    .iter()
                    .any(|finding| finding["code"] == "countdown_deadline_mismatch"),
                "{passage}"
            );
        }
    }

    #[test]
    fn p105_action_repetition_counts_are_not_treated_as_fixed_facts() {
        let prior = ["许棠看了两遍，把纸折好。".to_owned()];
        assert!(established_count_findings(&prior, "许棠盯着那行字看了一遍。").is_empty());
        assert!(!established_count_findings(&["她默念八个字。".to_owned()], "她默念十个字。").is_empty());
    }

    #[test]
    fn batch38_a_count_a_prior_chapter_fixed_is_not_restated_differently() {
        let prior = ["她默念八个字。".to_owned()];
        let findings = established_count_findings(&prior, "她默念十个字，睁开眼。");
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "established_count_changed");
        assert!(established_count_findings(&prior, "她数了十遍。").is_empty());
        // An ordinal describes a different occurrence, not a changed count.
        assert!(
            established_count_findings(&["他第一次来。".to_owned()], "他第二次来。").is_empty()
        );
    }

    #[test]
    fn batch38_a_date_a_prior_chapter_fixed_is_not_restated_differently() {
        let prior = ["档案日期2003.04.12。".to_owned()];
        let findings = established_date_findings(&prior, "档案日期2003.04.13，他签了字。");
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "established_date_changed");
        assert!(established_date_findings(&prior, "他出生在2004.05.20。").is_empty());
    }

    #[test]
    fn batch39_a_permanent_feature_belongs_to_one_body() {
        let bible = json!({
            "protagonist":{"name":"沈砚","gender":"男"},
            "antagonist":{"name":"陆照","gender":"男"},
            "cast":[{"name":"哑伯","gender":"男","role":"老仆","relation":"旧人",
                     "privateAgenda":"守","speechStyle":"哑","contrastWithProtagonist":"沉默",
                     "firstAppears":1}]
        });
        let prior = ["沈砚的假腿磕在石阶上，一声，停一声。".to_owned()];
        let findings =
            character_prop_findings(&prior, "哑伯已经走了。假腿磕在石阶上，一声一声。", &bible);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "character_prop_mismatch");
        assert!(findings[0]["quote"]
            .as_str()
            .unwrap_or_default()
            .contains("假腿"));
        // The owner's own leg is fine, and a tool handed over is not a body.
        assert!(character_prop_findings(&prior, "沈砚的假腿磕在石阶上。", &bible).is_empty());
        assert!(character_prop_findings(&prior, "陆照把铁钳递给沈砚。", &bible).is_empty());
    }

    #[test]
    fn batch39_a_relative_time_keeps_the_word_it_describes() {
        let prior = ["十年前那个雨夜，师父蹲在炉边。".to_owned()];
        let findings = relative_time_findings(&prior, "三十年前那个雨夜，他也蹲在炉边。");
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "relative_time_changed");
        assert!(relative_time_findings(&prior, "十年前那个雨夜，他又蹲在炉边。").is_empty());
    }

    #[test]
    fn batch39_the_books_address_is_kept() {
        let prior = [
            "师父说，师父的字。".to_owned(),
            "师父当年也点过。".to_owned(),
        ];
        let findings = honorific_variant_findings(&prior, "师傅在时，总说这炉火看着门。");
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "honorific_variant");
        assert!(honorific_variant_findings(&prior, "师父在时，总说这炉火看着门。").is_empty());
    }

    #[test]
    fn batch39_an_ordinal_must_match_the_events_already_staged() {
        let prior = [
            "他烧香。".to_owned(),
            "他烧香。".to_owned(),
            "他烧香。".to_owned(),
            "他烧香。".to_owned(),
        ];
        let findings = ordinal_drift_findings(&prior, "你等我烧第三回香。");
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "ordinal_drift");
        // A count that covers the staged events is left alone.
        assert!(ordinal_drift_findings(&prior, "你等我烧第五回香。").is_empty());
    }

    #[test]
    fn batch40_a_narration_stays_in_the_viewpoints_pronoun() {
        let bible = json!({
            "protagonist":{"name":"陆照","gender":"男"},
            "antagonist":{"name":"赵大锤","gender":"男"},
            "cast":[{"name":"柳穗","gender":"女","role":"药圃杂役","relation":"旧人",
                     "privateAgenda":"查清","speechStyle":"脆","contrastWithProtagonist":"外柔",
                     "firstAppears":2}]
        });
        let body = "陆照展开第一份。纸角微潮。她记得那日午后落了半刻雨，柳穗还咳了两声。";
        let findings = pov_pronoun_findings(&bible, body);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "pov_pronoun_shift");
        assert!(pov_pronoun_findings(
            &bible,
            "陆照展开第一份。纸角微潮。他记得那日午后落了半刻雨。"
        )
        .is_empty());
        // A paragraph led by 柳穗 may open her perception with 她.
        assert!(pov_pronoun_findings(
            &bible,
            "柳穗展开第一份。纸角微潮。她记得那日午后落了半刻雨。"
        )
        .is_empty());
    }

    #[test]
    fn batch40_an_address_must_name_someone() {
        let bible = json!({
            "protagonist":{"name":"陆照","gender":"男"},
            "antagonist":{"name":"赵大锤","gender":"男"},
            "cast":[{"name":"柳穗","gender":"女","role":"药圃杂役","relation":"旧人",
                     "privateAgenda":"查清","speechStyle":"脆","contrastWithProtagonist":"外柔",
                     "firstAppears":2}]
        });
        let prior = ["陆照管沈砚叫师兄。".to_owned()];
        let findings =
            dangling_address_findings(&bible, &prior, "“师叔今早咳了半盏血。”她接过碗。");
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "dangling_address_term");
        // 师兄 is already the book's address, and a name beside it binds it.
        assert!(
            dangling_address_findings(&bible, &prior, "“师兄今早咳了半盏血。”她接过碗。")
                .is_empty()
        );
        assert!(dangling_address_findings(
            &bible,
            &prior,
            "“师叔赵大锤今早咳了半盏血。”她接过碗。"
        )
        .is_empty());
        // The bible itself may introduce the address.
        let book_bible = json!({
            "protagonist":{"name":"陆照","gender":"男"},
            "antagonist":null,
            "cast":[{"name":"沈砚","gender":"男","relation":"师兄"}]
        });
        assert!(dangling_address_findings(
            &book_bible,
            &[],
            "“回去路上，看看你师兄。”婆婆把碗递出来。"
        )
        .is_empty());
    }

    #[test]
    fn batch40_the_last_item_is_not_given_twice() {
        let prior = ["她从怀里掏出个油纸小包。“最后一块蜜饯。”她说。".to_owned()];
        let findings = last_item_findings(
            &prior,
            "柳穗沉默了一阵，从怀里掏出个油纸小包。“最后一块蜜饯。”她说。",
        );
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "last_item_restated");
        assert!(
            last_item_findings(&["她端来一碗药。".to_owned()], "“最后一块蜜饯。”她说。").is_empty()
        );
        assert!(last_item_findings(&prior, "“最后一块糕。”她说。").is_empty());
    }

    #[test]
    fn batch40_a_reused_clause_is_rewritten() {
        let prior = [
            "柳穗忽然把自己的手腕递过来，并在他掌边。两处蚀纹一明一暗，节奏渐渐合到一处。"
                .to_owned(),
        ];
        let body =
            "柳穗沉默了一阵，把自己的手腕递过来，并在他掌边。两处蚀纹一明一暗，节奏合在一处。";
        let findings = clause_reuse_findings(&prior, body);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "clause_reuse");
        assert!(clause_reuse_findings(&prior, "柳穗把陶盒盖上，转身去灶前看火。").is_empty());
    }

    #[test]
    fn batch40_the_same_experiment_does_not_run_twice() {
        let previous =
            "陆照蹲下。这坑他朝浆面抬了抬下巴。赵大锤把手缩进袖子。赵大锤盯着他看了半晌。";
        let body = "陆照站起。这坑他朝浆面抬了抬下巴。赵大锤把布缠回去。赵大锤盯着他看了半晌。";
        let findings = repeated_experiment_findings(previous, body);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "repeated_experiment");
        assert!(
            repeated_experiment_findings(previous, "赵大锤把铁钳插进土里，转身下山。").is_empty()
        );
    }

    #[test]
    fn batch40_a_lifespan_balance_has_a_source() {
        let bible = json!({
            "protagonist":{"name":"陆照","gender":"男"},
            "antagonist":{"name":"赵大锤","gender":"男"},
            "cast":[]
        });
        let body = "“寿元。”陆照说，“一年。”\n\n“还有九年。”他对着自己的手说。";
        let findings = lifespan_balance_findings(&bible, &[], body);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "lifespan_balance_unexplained");
        // A stated starting total, or a smaller balance than the prior one,
        // is left alone.
        assert!(lifespan_balance_findings(
            &bible,
            &[],
            "师父说他原本有十年寿元。\n\n“寿元。”陆照说，“一年。”\n\n“还有九年。”"
        )
        .is_empty());
        assert!(lifespan_balance_findings(
            &bible,
            &["“还有九年。”他说。".to_owned()],
            "“寿元。”陆照说，“一年。”\n\n“还有八年。”"
        )
        .is_empty());
    }

    #[test]
    fn batch42_a_line_does_not_change_mouths() {
        let bible = json!({
            "protagonist":{"name":"柳穗","gender":"女"},
            "antagonist":null,
            "cast":[{"name":"阿沅","gender":"女"},{"name":"林恪","gender":"男"}]
        });
        let prior = "阿沅把炭条往炉里一塞：“炭条不往耳根底下长。”".to_owned();
        let body = "林恪蹲下去，学她的样子：“炭条不往耳根底下长。”";
        let findings = dialogue_reassignment_findings(&bible, &[prior], body);
        assert!(findings.iter().any(|finding| {
            finding["code"] == "dialogue_reassigned"
                && finding["problem"]
                    .as_str()
                    .is_some_and(|problem| problem.contains("阿沅") && problem.contains("林恪"))
        }));
        let own_words = "林恪蹲下去，学她的样子：“炭条又不会往耳根底下钻。”";
        assert!(dialogue_reassignment_findings(
            &bible,
            &["阿沅说：“炭条不往耳根底下长。”".to_owned()],
            own_words
        )
        .is_empty());
    }

    #[test]
    fn batch43_a_repeated_ambient_sound_is_not_a_material_replay() {
        assert!(sensory_detail_only("数到第七下，炉膛里“噗”了一声。"));
        assert!(sensory_detail_only("殿角铜铃“叮”地一响。"));
        assert!(!sensory_detail_only(
            "陆照把三枚废丹倒进炉口，咬破舌尖点燃青焰。"
        ));
        assert!(!sensory_detail_only(
            "他把玉简翻过来，拇指按在裂纹上，裂纹又长了一寸。"
        ));
    }

    #[test]
    fn batch42_numbers_and_ages_must_agree_with_the_world() {
        let findings = hard_fact_findings("炉台横三竖二，隔成九格，每格一只旧丹盒。");
        assert!(findings
            .iter()
            .any(|finding| finding["code"] == "grid_count_mismatch"));
        let ok = hard_fact_findings("炉台横三竖二，隔成六格，每格一只旧丹盒。");
        assert!(ok
            .iter()
            .all(|finding| finding["code"] != "grid_count_mismatch"));
        let age = hard_fact_findings("这条矿道废了二十年，断口还新。");
        assert!(age
            .iter()
            .any(|finding| finding["code"] == "age_freshness_conflict"));
        let unrelated = hard_fact_findings("二十年前的旧案，今天有了新线索。");
        assert!(unrelated
            .iter()
            .all(|finding| finding["code"] != "age_freshness_conflict"));
    }

    #[test]
    fn rv16_dated_clock_span_must_match_the_stated_duration() {
        let real = "三年前，六月十七号，早上六点半。姐姐沈清是六月二十号上午十点从印刷厂下夜班后不见的。从六点半到十点，整整七十二个小时。";
        let findings = hard_fact_findings(real);
        let mismatch = findings
            .iter()
            .find(|finding| finding["code"] == "duration_span_mismatch")
            .unwrap_or_else(|| panic!("expected duration_span_mismatch: {findings:?}"));
        assert_eq!(mismatch["severity"], "HIGH");
        let problem = mismatch["problem"].as_str().unwrap_or_default();
        assert!(problem.contains("75 小时 30 分钟"), "{problem}");
        assert!(problem.contains("72 小时"), "{problem}");
        assert!(mismatch["quote"].as_str().unwrap_or_default().contains("六月十七号"));

        let correct = "三年前，六月十七号，早上六点半。姐姐沈清是六月二十号上午十点从印刷厂下夜班后不见的。从六点半到十点，整整七十五个半小时。";
        assert_eq!(
            exact_duration_minutes("从六点半到十点，整整七十二个小时。"),
            vec![4320]
        );
        assert_eq!(
            exact_duration_minutes("从六点半到十点，整整七十五个半小时。"),
            vec![4530]
        );
        assert!(hard_fact_findings(correct)
            .iter()
            .all(|finding| finding["code"] != "duration_span_mismatch"));

        let same_day =
            "六月十七号早上六点半出发，六月十七号上午十点到达。从六点半到十点，整整三个半小时。";
        assert!(hard_fact_findings(same_day)
            .iter()
            .all(|finding| finding["code"] != "duration_span_mismatch"));

        let no_range_cue =
            "六月十七号早上六点半他醒来，六月二十号上午十点他回到家。这三天他整整七十二个小时没合眼。";
        assert!(hard_fact_findings(no_range_cue)
            .iter()
            .all(|finding| finding["code"] != "duration_span_mismatch"));

        let approximate = "六月十七号早上六点半出发，六月二十号上午十点到达。从六点半到十点，整整七十多个小时。";
        assert!(exact_duration_minutes("从六点半到十点，整整七十多个小时。").is_empty());
        assert!(hard_fact_findings(approximate)
            .iter()
            .all(|finding| finding["code"] != "duration_span_mismatch"));
    }

    #[test]
    fn batch41_the_prose_must_reach_the_planned_scenes_and_change() {
        let plan = json!({"craft":{
            "situationChange":{"after":"林满被彭三的人盯上"},
            "spine":{"change":"调包货单被当众揭开"},
            "scenes":[
                {"events":["林满在码头和老董为少了两箱货争起来"]},
                {"events":["林满在面馆门板上发现一张借据"]}
            ]
        }});
        let missing =
            "林满在码头和老董为少了两箱货争起来，只记下几笔货号。回到面馆，只剩一张赊账单。";
        let findings = planned_scene_findings(&plan, missing);
        assert!(findings.iter().any(|finding| {
            finding["code"] == "plan_scene_unfulfilled"
                && finding["quote"]
                    .as_str()
                    .is_some_and(|quote| quote.contains("借据"))
        }));
        assert!(findings
            .iter()
            .any(|finding| finding["code"] == "plan_change_unfulfilled"));
        let done = "林满在码头和老董为少了两箱货争起来，当众把调包货单揭开。回到面馆，门板上贴着一张借据，彭三的人盯上了他。";
        let findings = planned_scene_findings(&plan, done);
        assert!(findings
            .iter()
            .all(|finding| finding["code"] != "plan_scene_unfulfilled"));
        assert!(findings
            .iter()
            .all(|finding| finding["code"] != "plan_change_unfulfilled"));
    }

    #[test]
    fn batch74_a_landmark_action_must_appear_word_for_word() {
        let plan = json!({"craft":{
            "landmarks":[{"scene":1,"action":"把货单拍在老董面前的秤台上","newConsequence":"老董的调包被当众揭开"}],
            "scenes":[{"events":["林满在码头和老董为少了两箱货争起来"]}],
            "situationChange":{"after":"被彭三的人盯上"},
            "spine":{"change":"调包货单被当众揭开"}
        }});
        let done = "林满没有争辩，把货单拍在老董面前的秤台上，秤盘弹了一下。";
        let findings = planned_scene_findings(&plan, done);
        assert!(findings.is_empty(), "{findings:?}");
        // Punctuation between the actions does not break the match.
        let punctuated = "林满把货单拍在老董面前的秤台上。老董没伸手。";
        let findings = planned_scene_findings(&plan, punctuated);
        assert!(findings.is_empty(), "{findings:?}");
        // A paraphrase is not the planned action, even when the event lands.
        let paraphrased = "林满把货单摔到老董面前，秤盘弹了一下。";
        let findings = planned_scene_findings(&plan, paraphrased);
        assert!(
            findings.iter().any(|finding| {
                finding["code"] == "plan_scene_unfulfilled"
                    && finding["quote"] == "把货单拍在老董面前的秤台上"
            }),
            "{findings:?}"
        );
        // With landmarks the ending situation rides on the last one, so the
        // plan's own wording is not checked a second time.
        assert!(findings
            .iter()
            .all(|finding| finding["code"] != "plan_outcome_unfulfilled"));
    }

    #[test]
    fn batch38_a_dialogue_tag_binds_to_the_speaker_not_a_name_in_the_quote() {
        let bible = json!({
            "protagonist":{"name":"林晚","gender":"女"},
            "antagonist":{"name":"周维真","gender":"男"},
            "cast":[]
        });
        // The quote names 周维真, but 林晚 is speaking; the tag must be 她.
        let body = "林晚把笔推过去。“周维真已经签了。”他说。";
        let findings = pronoun_findings(body, &bible);
        assert!(
            findings
                .iter()
                .any(|finding| finding["code"] == "gender_inconsistent"),
            "{findings:?}"
        );
        assert!(pronoun_findings("林晚把笔推过去。“周维真已经签了。”她说。", &bible).is_empty());
        // The object before the quote is not the speaker.
        assert!(pronoun_findings("周维真把纸推给林晚。“你签。”他说。", &bible).is_empty());
    }

    #[test]
    fn batch38_a_count_beside_a_quote_matches_its_length() {
        let body = "他指着纸上：“九七年八月”，说这八个字要记住。";
        let findings = quoted_count_findings(body);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "quoted_count_mismatch");
        assert!(quoted_count_findings("他说“九七年八月”这五个字。").is_empty());
    }

    #[test]
    fn batch38_a_count_naming_a_list_of_quotes_matches_the_list() {
        let body =
            "第一块：“癸未冬至”。第二块：“林守业”。第三块：“灵田东区”。\n\n九个字，墨色发青。";
        let findings = quoted_count_findings(body);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "quoted_count_mismatch");
        // A dialogue exchange is not an enumerated list.
        assert!(quoted_count_findings("“走。”“不。”他说了三个字。").is_empty());
    }

    #[test]
    fn batch38_the_first_paragraph_answers_the_previous_ending() {
        let ending = "他把手按在锁屏键上，屏幕亮起，没有回弹。";
        assert!(first_paragraph_findings(
            ending,
            "他再一次按下锁屏键，屏幕依旧没有回弹。\n\n天亮时，他出门。"
        )
        .is_empty());
        assert!(first_paragraph_findings(ending, "第二天，他去了城西的旧货市场。").is_empty());
        let ignored = first_paragraph_findings(
            ending,
            "旧货市场的摊主正在收摊，街上没什么人。\n\n他走到柜台前。",
        );
        assert_eq!(ignored.len(), 1);
        assert_eq!(ignored[0]["code"], "first_paragraph_ignores_ending");
    }

    #[test]
    fn batch38_a_model_replay_with_a_new_result_is_not_held() {
        let earlier = "他伸手去摸内袋里的手机，左手食指按在左键上。按下去，回弹。";
        let current = "他又伸手去摸内袋里的手机，左手食指按在锁屏键上。按下去，没有回弹。";
        let prior = [json!({"chapterNo":2,"sentences":numbered_body_sentences(earlier)})];
        let issue = json!({
            "sentence":1,"chapter":2,"priorSentence":1,
            "priorQuote":"按下去，回弹。","currentQuote":"按下去，没有回弹。",
            "kind":"REPEATED_EVENT","reason":"同一动作重演"
        });
        assert!(narrative_continuity_findings(&[issue], &prior, current).is_empty());
    }

    #[test]
    fn skills_are_mandatory_and_the_post_render_audit_checks_each_selected_method() {
        let guidance = guidance("render", &StepSignals::default()).unwrap();
        assert_eq!(guidance["enforcement"]["mode"], "MANDATORY");
        assert_eq!(guidance["enforcement"]["selfCheck"], true);
        assert_eq!(guidance["enforcement"]["runtimeAudit"], true);
        assert!(guidance["enforcement"]["checkpoints"]
            .as_array()
            .unwrap()
            .iter()
            .any(|point| point == "voice_rhythm_varied"));

        let jagged = [
            "他推开了门。",
            "屋里黑得很。",
            "桌上压着信。",
            "信封白得扎眼。",
            "他拆开看了看。",
            "里面只有半张。",
            "字迹潦草得很。",
            "他凑近灯下看。",
            "半天没认出字。",
            "门外忽然有响动。",
            "脚步声慢慢近了。",
            "他赶紧把信收好。",
            "转身去吹灯。",
            "黑暗一下压下来。",
            "他背贴着墙站。",
            "连气都不敢喘。",
            "门闩轻轻响了一声。",
            "有人从外头推门。",
            "门缝里透进一线光。",
            "影子先探了进来。",
            "他攥紧了袖口。",
            "手心全是冷汗。",
            "那人站在门槛上。",
            "没说话也没进屋。",
            "风从后窗灌进来。",
            "吹得灯芯晃了晃。",
            "他等着那人开口。",
            "屋里静得发闷。",
            "过了好一阵子。",
            "那人才把门带上。",
        ]
        .join("\n");
        let audit = audit_skills(&guidance, &jagged);
        assert_eq!(audit["passed"], false);
        // Every selected skill carries real checkpoints; none is recorded as
        // a vacuous pass just because it has no bespoke mapping.
        for skill in audit["skills"].as_array().unwrap() {
            assert!(
                !skill["checks"].as_array().unwrap().is_empty(),
                "skill without checks: {skill}"
            );
            assert_ne!(skill["status"], "recorded", "skill was not audited: {skill}");
        }
        assert!(audit["failedChecks"].as_u64().unwrap() >= 1);
        assert!(audit["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|finding| finding["quote"].as_str().is_some()));
        assert!(audit["failedCodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|code| code == "humanity_jagged_short_sentences"));
        let s32 = audit["skills"]
            .as_array()
            .unwrap()
            .iter()
            .find(|skill| skill["skillId"] == "S32")
            .expect("S32 is always selected for render");
        assert_eq!(s32["status"], "prose_checks_failed");
        assert_eq!(s32["methodVerified"], false);
        assert_eq!(s32["checks"][0]["id"], "voice_rhythm_varied");
        assert_eq!(s32["checks"][0]["passed"], false);

        let spoken = [
            "老周把算盘往柜台上一推，眼皮都没抬。",
            "“又来啦？这月的账，你娘还欠着三吊呢。”",
            "沈砚没接话，手揣在袖子里，攥着那把铜钥匙，攥得指节发白。",
            "“咋，哑巴了？”老周哼了一声，“你爹在的时候可不这样，嘴碎得很，啥都敢赊。”",
            "外头雨点砸在瓦上，噼里啪啦的，跟有人拿豆子往下倒似的。",
            "沈砚憋了半天，才说：“周叔，我爹……是不是留了个匣子在您这儿？”",
            "老周的手停在半空，抬头看他，眉毛抖了抖。",
            "“啥匣子？没有。”他嘴上说着没有，脚却悄悄往柜台底下挪了半步。",
            "沈砚没动。他知道。",
            "不对——他其实拿不准，可老周这半步，已经替他答了。",
            "“行吧。”沈砚笑了笑，把钥匙往柜台上一搁，“那我回去问问我娘。”",
            "老周的脸一下就白了，嘴里嘟囔：“问啥问，你娘晓得个啥……”",
            "柜台底下“咚”的一声，像是什么东西磕在了木板上。",
        ]
        .join("\n");
        let passed = audit_skills(&guidance, &spoken);
        assert_eq!(passed["passed"], true, "{passed}");
        assert_eq!(passed["failedChecks"], 0);
        assert!(passed["findings"].as_array().unwrap().is_empty());
    }

    #[test]
    fn rv03_landmark_delivery_is_not_plan_wording_to_avoid() {
        let plan = json!({"craft":{
            "bigTurn":"林满发现货单是彭三的人连夜调包的",
            "landmarks":[{
                "scene":1,
                "action":"把货单拍在老董面前的秤台上",
                "newConsequence":"老董的调包被当众揭开"
            }],
            "scenes":[{"events":["林满在码头和老董为少了两箱货争起来"]}]
        }});
        let delivered =
            "林满把货单拍在老董面前的秤台上。老董的调包被当众揭开，他转身就走。";
        let findings = rule_findings(&plan, delivered);
        assert!(
            findings
                .iter()
                .all(|finding| finding["code"] != "summary_where_scene_needed"),
            "{findings:?}"
        );
        let copied = "林满发现货单是彭三的人连夜调包的，他捏紧了纸。";
        assert!(rule_findings(&plan, copied)
            .iter()
            .any(|finding| finding["code"] == "summary_where_scene_needed"));
    }

    #[test]
    fn rv05_containment_needs_new_telling_pairs_for_a_new_consequence() {
        let prior = "他把铜钥匙插进了锁孔";
        let with_consequence = "他把铜钥匙插进了锁孔，却发现锁芯早已被人换过";
        assert!(!same_completed_outcome(prior, with_consequence));
        assert!(same_completed_outcome(
            prior,
            "他把铜钥匙插进了锁孔了"
        ));
        assert!(same_completed_outcome(with_consequence, prior));
        assert!(same_completed_outcome(with_consequence, with_consequence));
    }
}
