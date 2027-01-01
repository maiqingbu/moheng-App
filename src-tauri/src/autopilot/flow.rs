use super::gateway::{
    action_count, action_recorded, stable_command_id, AutoPilotGateway, EVENT_ACTION,
    EVENT_COMPLETED, EVENT_FAILURE, EVENT_STOPPED,
};
use super::policy::{
    classify_failure, is_routine_auto_decision, threshold_exceeded, AutoPilotOptions,
    FailureClassification, FAILURE_AUTHOR_DECISION,
};
use serde_json::{json, Value};

enum Step {
    Continue,
    Waiting(String),
    Stopped {
        class: &'static str,
        reason: String,
        failure: Option<FailureClassification>,
    },
    Completed {
        export: Option<Value>,
    },
}

struct Runner<'a> {
    gateway: &'a dyn AutoPilotGateway,
    options: &'a AutoPilotOptions,
    project_id: String,
    events: Vec<Value>,
    actions: Vec<Value>,
    steps: u32,
    last_command: Option<Value>,
}

impl<'a> Runner<'a> {
    fn query(&self, name: &str, request: Value) -> Result<Value, String> {
        self.gateway.query(name, request)
    }

    fn record_event(&mut self, event_type: &str, payload: Value) -> Result<(), String> {
        let action = payload["action"].as_str().unwrap_or("UNKNOWN");
        // S1-B: the event id used to be (project, steps, action) only. The
        // front end drives the flow one step per request, so `steps` is always
        // 1 and every later chapter's PRODUCE_CHAPTER/RETRY_CHAPTER action
        // collided with the first one (INSERT OR IGNORE dropped the audit row
        // and broke per-chapter attempt counting). Keep replay idempotence by
        // hashing the stable command/target plus the run's requested time.
        let discriminator = payload
            .get("commandId")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned)
            .or_else(|| {
                payload
                    .get("target")
                    .and_then(Value::as_str)
                    .map(|target| format!("{action}:{target}"))
            })
            .unwrap_or_else(|| action.to_owned());
        let event_key = format!(
            "{discriminator}:{}:{}",
            self.options.requested_at,
            payload
                .get("reason")
                .and_then(Value::as_str)
                .unwrap_or("")
        );
        let event_id = format!(
            "autopilot:{event_type}:{}:{}:{}",
            self.project_id,
            action,
            short_digest(&event_key)
        );
        let mut stored = payload.clone();
        stored["at"] = json!(self.options.requested_at);
        stored["projectId"] = json!(self.project_id);
        self.gateway
            .record_event(&self.project_id, &event_id, event_type, stored.clone())?;
        self.events.push(stored.clone());
        if event_type == EVENT_ACTION {
            self.actions.push(stored);
        }
        Ok(())
    }

    fn act(
        &mut self,
        action: &str,
        target: Option<&str>,
        label: &str,
        command_type: &str,
        payload: Value,
    ) -> Result<Value, String> {
        let command_id = stable_command_id(&self.project_id, label);
        let idempotency_key = format!("{command_id}:key");
        self.last_command = Some(json!({
            "action": action,
            "target": target,
            "commandType": command_type,
            "commandId": command_id
        }));
        let response = self.gateway.command(
            &self.project_id,
            &command_id,
            &idempotency_key,
            command_type,
            payload,
        )?;
        self.record_event(
            EVENT_ACTION,
            json!({
                "action": action,
                "target": target,
                "commandType": command_type,
                "commandId": command_id,
                "finalStatus": response.get("finalStatus").cloned().unwrap_or(json!("ok")),
                "replayed": response["replayed"].as_bool().unwrap_or(false)
            }),
        )?;
        Ok(response)
    }

    /// RV-06: retry limits count consecutive failures/attempts, not the whole
    /// project history. A committed production action for the chapter resets
    /// the counter so a later incident starts from zero again.
    fn chapter_attempts(&self, chapter_id: &str) -> u32 {
        let mut attempts = 0_u32;
        for event in self.events.iter().rev() {
            if event["target"].as_str() != Some(chapter_id) {
                continue;
            }
            match event["action"].as_str() {
                Some("RETRY_CHAPTER" | "REGENERATE_CHAPTER") => {
                    if event["finalStatus"].as_str() == Some("committed") {
                        break;
                    }
                    attempts += 1;
                }
                Some("PRODUCE_CHAPTER") if event["finalStatus"].as_str() == Some("committed") => {
                    break;
                }
                _ => {}
            }
        }
        attempts
    }

    fn failure_count(&self, target: Option<&str>) -> u32 {
        let mut failures = 0_u32;
        for event in self.events.iter().rev() {
            let event_target = event["target"].as_str();
            match target {
                Some(wanted) => {
                    if event_target != Some(wanted) {
                        continue;
                    }
                    if event["action"].as_str() == Some("FAILURE") {
                        failures += 1;
                        continue;
                    }
                    if matches!(
                        event["action"].as_str(),
                        Some("PRODUCE_CHAPTER" | "RETRY_CHAPTER" | "REGENERATE_CHAPTER")
                    ) && event["finalStatus"].as_str() == Some("committed")
                    {
                        break;
                    }
                }
                None => {
                    if event_target.is_some() {
                        continue;
                    }
                    if event["action"].as_str() == Some("FAILURE") {
                        failures += 1;
                        continue;
                    }
                    if event["action"].as_str() != Some("STOP")
                        && event["finalStatus"].as_str() == Some("committed")
                    {
                        break;
                    }
                }
            }
        }
        failures
    }
}

fn short_digest(value: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn text_field(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

fn pitch_story_core(pitch: Option<&Value>, creation: Option<&Value>) -> Value {
    let pitch = pitch.cloned().unwrap_or_else(|| json!({}));
    let forbidden = creation
        .and_then(|value| value.get("forbidden"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| vec![value.to_owned()])
        .or_else(|| {
            pitch
                .get("forbiddenReveals")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect()
                })
        })
        .unwrap_or_default();
    json!({
        "protagonist": pitch.get("protagonist").and_then(Value::as_str).unwrap_or("主角"),
        "desire": pitch.get("protagonistDesire").and_then(Value::as_str).unwrap_or("完成故事目标"),
        "mechanism": pitch.get("mechanism").and_then(Value::as_str).unwrap_or("每次选择都会留下可验证代价"),
        "conflict": pitch.get("worldConflict").and_then(Value::as_str).unwrap_or("旧秩序阻碍主角前进"),
        "readerPromise": pitch.get("promise").and_then(Value::as_str).unwrap_or("每章回收局部线索并留下新问题"),
        "forbiddenReveals": forbidden
    })
}

fn next_chapter_is_ready(center: &Value, chapter_id: &str) -> bool {
    center["chapterPlan"].is_object()
        && center["chapterPlan"]["ref"]["artifactId"]
            .as_str()
            .is_some_and(|value| !value.is_empty())
        && center["nextChapter"]["id"].as_str() == Some(chapter_id)
}

fn failure_text(center: &Value) -> String {
    let mut parts = Vec::new();
    for pointer in [
        "/gate/reason",
        "/jobError",
        "/heldDraft/qualityReport/verdict",
    ] {
        if let Some(value) = center.pointer(pointer).and_then(Value::as_str) {
            if !value.trim().is_empty() {
                parts.push(value.to_owned());
            }
        }
    }
    if center.get("heldDraft").is_some_and(Value::is_object) {
        parts.push("HELD_DRAFT".into());
    }
    if center.pointer("/heldDraft/qualityReport/verdictReasons").is_some() {
        parts.push("QUALITY".into());
    }
    parts.join(" ")
}

fn reminder_matches_active_chapter(decision: &Value, center: &Value) -> bool {
    let chapter_id = decision["chapterId"]
        .as_str()
        .or_else(|| decision["sourceRef"].as_str());
    let Some(chapter_id) = chapter_id else {
        return true;
    };
    let active = center["activeChapterId"]
        .as_str()
        .or_else(|| center["nextChapter"]["id"].as_str())
        .or_else(|| center["heldReview"]["chapterId"].as_str())
        .or_else(|| center["heldDraft"]["chapterId"].as_str());
    active.is_none_or(|current| current == chapter_id)
}

fn auto_ack_decision(runner: &mut Runner<'_>, decision: &Value) -> Result<Step, String> {
    let decision_id = decision["id"].as_str().unwrap_or("");
    runner.act(
        "ACKNOWLEDGE_AUDIT_REMINDER",
        Some(decision_id),
        &format!("decision:{decision_id}:ack"),
        "decision_submit",
        json!({"decisionId": decision_id, "choice": "ACKNOWLEDGE"}),
    )?;
    Ok(Step::Continue)
}

fn step_setup(runner: &mut Runner<'_>) -> Result<Option<Step>, String> {
    let setup = runner.query("story_setup", json!({"projectId": runner.project_id}))?;
    let status = setup["status"].as_str().unwrap_or("NOT_SELECTED");
    if status == "SETUP_SAVED" {
        return Ok(None);
    }
    let directions =
        runner.query("story_directions", json!({"projectId": runner.project_id, "scope":"PROJECT","pageSize":20}))?;
    let pitches = directions["pitches"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if pitches.is_empty() {
        if directions.pointer("/generationState/status").and_then(Value::as_str) == Some("FAILED") {
            // Retrying with the same stable identity is safe: failed attempts have no receipt.
            runner.act(
                "GENERATE_DIRECTIONS",
                None,
                "story-directions",
                "story_directions_generate",
                json!({}),
            )?;
        } else {
            runner.act(
                "GENERATE_DIRECTIONS",
                None,
                "story-directions",
                "story_directions_generate",
                json!({}),
            )?;
        }
        return Ok(Some(Step::Continue));
    }
    let selected = setup["selectedPitchId"].as_str();
    if selected.is_none() || status == "NOT_SELECTED" {
        let pitch_id = pitches[0]["id"].as_str().unwrap_or("");
        if pitch_id.is_empty() {
            return Ok(Some(Step::Stopped {
                class: FAILURE_AUTHOR_DECISION,
                reason: "故事方向缺少可用标识，无法自动选择。".into(),
                failure: None,
            }));
        }
        runner.act(
            "SELECT_PITCH",
            Some(pitch_id),
            &format!("pitch:{pitch_id}"),
            "pitch_select",
            json!({"pitchIds":[pitch_id]}),
        )?;
        return Ok(Some(Step::Continue));
    }
    let selected_pitch = pitches
        .iter()
        .find(|pitch| pitch["id"].as_str() == selected)
        .or_else(|| pitches.first());
    let core = pitch_story_core(selected_pitch, runner.options.creation.as_ref());
    runner.act(
        "SAVE_STORY_SETUP",
        None,
        "story-setup",
        "story_setup_save",
        json!({"storyCore": core}),
    )?;
    Ok(Some(Step::Continue))
}

fn handle_blocked_chapter(runner: &mut Runner<'_>, center: &Value) -> Result<Step, String> {
    let text = failure_text(center);
    let classification = classify_failure(&text);
    let chapter_id = center["activeChapterId"]
        .as_str()
        .or_else(|| center["nextChapter"]["id"].as_str())
        .or_else(|| center.pointer("/heldReview/chapterId").and_then(Value::as_str))
        .unwrap_or("")
        .to_owned();
    let volume_id = center["nextChapter"]["volumeId"]
        .as_str()
        .or_else(|| center.pointer("/heldDraft/volumeId").and_then(Value::as_str))
        .unwrap_or("")
        .to_owned();
    let execution_mode = center["nextChapter"]["executionMode"]
        .as_str()
        .unwrap_or("LONG_FORM")
        .to_owned();
    if classification.should_stop {
        return Ok(Step::Stopped {
            class: classification.class,
            reason: classification.reason.clone(),
            failure: Some(classification),
        });
    }
    if chapter_id.is_empty() || volume_id.is_empty() {
        return Ok(Step::Stopped {
            class: FAILURE_AUTHOR_DECISION,
            reason: "章节被拦截，但投影缺少章节或分卷标识，无法自动恢复。".into(),
            failure: None,
        });
    }
    if classification.action == "RECOMPILE_CHAPTER_PLAN" {
        let attempts = action_count(&runner.events, "RECOMPILE_CHAPTER_PLAN", Some(&chapter_id));
        runner.act(
            "RECOMPILE_CHAPTER_PLAN",
            Some(&chapter_id),
            &format!("replan:{chapter_id}:{}", attempts + 1),
            "planning_compile_chapter_plan",
            json!({
                "chapterId": chapter_id,
                "chapterGoalHint": "章纲与正式事实冲突，按当前权威状态重新编译并继续本章。"
            }),
        )?;
        return Ok(Step::Continue);
    }
    let attempts = runner.chapter_attempts(&chapter_id);
    if attempts >= runner.options.max_chapter_attempts {
        let threshold = threshold_exceeded(attempts, runner.options.max_chapter_attempts);
        return Ok(Step::Stopped {
            class: threshold.class,
            reason: threshold.reason.clone(),
            failure: Some(threshold),
        });
    }
    let action = if classification.action == "RETRY_CHAPTER" {
        "RETRY_CHAPTER"
    } else {
        "REGENERATE_CHAPTER"
    };
    let retry_job = center
        .pointer("/heldReview/jobId")
        .and_then(Value::as_str)
        .or_else(|| center.pointer("/heldDraft/jobId").and_then(Value::as_str))
        .or_else(|| center.pointer("/tasks/0/id").and_then(Value::as_str))
        .map(ToOwned::to_owned);
    let mut payload = json!({
        "chapterId": chapter_id,
        "volumeId": volume_id,
        "executionMode": execution_mode,
        "entityIds": [],
        "references": [],
        "skillsEnabled": false
    });
    if let Some(job_id) = retry_job {
        payload["retryOfJobId"] = json!(job_id);
    }
    runner.act(
        action,
        Some(&chapter_id),
        &format!("chapter:{chapter_id}:attempt:{}", attempts + 1),
        "production_start",
        payload,
    )?;
    Ok(Step::Continue)
}

fn step_opening(runner: &mut Runner<'_>, center: &Value, opening: &Value) -> Result<Option<Step>, String> {
    if opening["ready"].as_bool() != Some(true) {
        runner.act(
            "OPENING_READY",
            None,
            "opening-ready",
            "opening_ready",
            json!({"approved": true}),
        )?;
        return Ok(Some(Step::Continue));
    }
    let completed = center["openingProgress"]["completed"].as_i64().unwrap_or(0);
    if completed >= 3 {
        return Ok(None);
    }
    if center["isActive"].as_bool() == Some(true) {
        return Ok(Some(Step::Waiting("开篇章节生产正在进行中。".into())));
    }
    if center["heldDraft"].is_object()
        || center["jobStatus"].as_str() == Some("FAILED")
        || center["gate"]["status"].as_str() == Some("BLOCKED")
    {
        return Ok(Some(handle_blocked_chapter(runner, center)?));
    }
    if !action_recorded(&runner.events, "OPENING_START_CREATING", None) {
        runner.act(
            "OPENING_START_CREATING",
            None,
            "opening-start-creating",
            "opening_start_creating",
            json!({}),
        )?;
        return Ok(Some(Step::Continue));
    }
    let chapter_id = center["nextChapter"]["id"].as_str().unwrap_or("");
    let volume_id = center["nextChapter"]["volumeId"].as_str().unwrap_or("");
    if chapter_id.is_empty() {
        return Ok(Some(Step::Waiting("开篇章节拓扑尚未生成。".into())));
    }
    let attempts = runner.chapter_attempts(chapter_id);
    runner.act(
        "PRODUCE_OPENING_CHAPTER",
        Some(chapter_id),
        &format!("opening-chapter:{chapter_id}:{}", attempts + 1),
        "production_start",
        json!({
            "chapterId": chapter_id,
            "volumeId": volume_id,
            "executionMode": "OPENING_BOOTSTRAP",
            "entityIds": [],
            "references": [],
            "skillsEnabled": false
        }),
    )?;
    Ok(Some(Step::Continue))
}

fn step_signing(runner: &mut Runner<'_>, center: &Value) -> Result<Option<Step>, String> {
    let signing = &center["signing"];
    let status = signing["status"].as_str().unwrap_or("NOT_STARTED");
    match status {
        "NOT_STARTED" => {
            runner.act(
                "OPENING_EVALUATE",
                None,
                "opening-evaluate",
                "opening_evaluate",
                json!({}),
            )?;
            Ok(Some(Step::Continue))
        }
        "IN_REVIEW" => Ok(Some(Step::Waiting("开篇签约评估正在进行中。".into()))),
        "PASS" => {
            if signing.pointer("/confirmation/confirmed").and_then(Value::as_bool) == Some(true) {
                return Ok(None);
            }
            let platform_id = signing["platformMatrix"]
                .as_array()
                .and_then(|items| {
                    items
                        .iter()
                        .find(|item| item["mainstream"] == true && item["status"] == "PASS")
                })
                .and_then(|item| item["platformId"].as_str());
            let Some(platform_id) = platform_id else {
                return Ok(Some(Step::Stopped {
                    class: FAILURE_AUTHOR_DECISION,
                    reason: "没有通过评估的主流平台可供自动确认，请作者选择签约平台。".into(),
                    failure: None,
                }));
            };
            runner.act(
                "CONFIRM_SIGNING_PLATFORM",
                Some(platform_id),
                &format!("signing-confirm:{platform_id}"),
                "signing_confirm",
                json!({"platformId": platform_id}),
            )?;
            Ok(Some(Step::Continue))
        }
        "FAIL" => Ok(Some(Step::Stopped {
            class: FAILURE_AUTHOR_DECISION,
            reason: format!("开篇签约评估未通过：{}", text_field(signing, "verdict")),
            failure: None,
        })),
        other => Ok(Some(Step::Waiting(format!("签约评估状态为 {other}，暂不推进。")))),
    }
}

fn find_active_volume(runner: &Runner<'_>) -> Result<Option<Value>, String> {
    let page = runner.query(
        "volume_list",
        json!({"projectId": runner.project_id, "pageSize": 100}),
    )?;
    let volumes = page["items"].as_array().cloned().unwrap_or_default();
    let active = volumes
        .iter()
        .find(|volume| volume["status"].as_str() != Some("CLOSED"))
        .cloned();
    Ok(active.or_else(|| volumes.last().cloned()))
}

fn step_long_form(runner: &mut Runner<'_>, center: &Value) -> Result<Step, String> {
    if center["bookPlan"]["status"].as_str() != Some("APPROVED")
        || center["bookPlan"]["reapprovalRequired"].as_bool() == Some(true)
    {
        runner.act(
            "REVISE_BOOK_PLAN",
            None,
            "book-plan-revise",
            "book_plan_revise",
            json!({}),
        )?;
        return Ok(Step::Continue);
    }

    let committed = center["committedChapters"].as_i64().unwrap_or(0);
    if let Some(target) = runner.options.target_chapters {
        if committed >= target {
            return Ok(Step::Stopped {
                class: "TARGET_REACHED",
                reason: format!("已无人值守完成目标 {target} 章。"),
                failure: None,
            });
        }
    }

    if center["isActive"].as_bool() == Some(true) {
        return Ok(Step::Waiting("章节生产正在进行中。".into()));
    }
    if center["heldDraft"].is_object()
        || center["jobStatus"].as_str() == Some("FAILED")
        || center["gate"]["status"].as_str() == Some("BLOCKED")
    {
        return handle_blocked_chapter(runner, center);
    }

    let Some(volume) = find_active_volume(runner)? else {
        return Ok(Step::Stopped {
            class: FAILURE_AUTHOR_DECISION,
            reason: "作品缺少可用分卷，无法继续长篇生产。".into(),
            failure: None,
        });
    };
    let volume_id = volume["id"].as_str().unwrap_or("").to_owned();
    if volume_id.is_empty() {
        return Ok(Step::Stopped {
            class: FAILURE_AUTHOR_DECISION,
            reason: "分卷投影缺少标识。".into(),
            failure: None,
        });
    }
    let volume_status = volume["status"].as_str().unwrap_or("");
    if volume_status == "CLOSED" {
        return step_endgame(runner, &volume_id);
    }

    let next_chapter = center.get("nextChapter").cloned().unwrap_or(Value::Null);
    if next_chapter.is_object() {
        let chapter_id = next_chapter["id"].as_str().unwrap_or("").to_owned();
        if chapter_id.is_empty() {
            return Ok(Step::Stopped {
                class: FAILURE_AUTHOR_DECISION,
                reason: "下一章投影缺少标识。".into(),
                failure: None,
            });
        }
        if !next_chapter_is_ready(center, &chapter_id) {
            if !action_recorded(&runner.events, "CREATE_VOLUME_INTENT", Some(&volume_id)) {
                runner.act(
                    "CREATE_VOLUME_INTENT",
                    Some(&volume_id),
                    &format!("volume-intent:{volume_id}"),
                    "planning_create_volume_intent",
                    json!({"volumeId": volume_id}),
                )?;
                return Ok(Step::Continue);
            }
            if !action_recorded(&runner.events, "CREATE_VOLUME_PLAN", Some(&volume_id)) {
                runner.act(
                    "CREATE_VOLUME_PLAN",
                    Some(&volume_id),
                    &format!("volume-plan:{volume_id}"),
                    "planning_create_volume_plan",
                    json!({"volumeId": volume_id}),
                )?;
                return Ok(Step::Continue);
            }
            let attempts = action_count(&runner.events, "COMPILE_CHAPTER_PLAN", Some(&chapter_id));
            runner.act(
                "COMPILE_CHAPTER_PLAN",
                Some(&chapter_id),
                &format!("compile:{chapter_id}:{}", attempts + 1),
                "planning_compile_chapter_plan",
                json!({
                    "chapterId": chapter_id,
                    "chapterGoalHint": "承接正式事实与当前卷纲，推进本章目标并留下可回收后果。"
                }),
            )?;
            return Ok(Step::Continue);
        }
        let attempts = runner.chapter_attempts(&chapter_id);
        runner.act(
            "PRODUCE_CHAPTER",
            Some(&chapter_id),
            &format!("chapter:{chapter_id}:{}", attempts + 1),
            "production_start",
            json!({
                "chapterId": chapter_id,
                "volumeId": next_chapter["volumeId"].as_str().unwrap_or(&volume_id),
                "executionMode": next_chapter["executionMode"].as_str().unwrap_or("LONG_FORM"),
                "entityIds": [],
                "references": [],
                "skillsEnabled": false
            }),
        )?;
        return Ok(Step::Continue);
    }

    let planned = volume["plannedChapters"].as_i64().unwrap_or(0);
    let committed_in_volume = volume["committedChapters"].as_i64().unwrap_or(0);
    if planned > 0 && committed_in_volume >= planned {
        runner.act(
            "CLOSE_VOLUME",
            Some(&volume_id),
            &format!("volume-close:{volume_id}"),
            "volume_close",
            json!({
                "volumeId": volume_id,
                "reason": "本卷计划章节已全部正式提交，自动驾驶执行卷末收束。"
            }),
        )?;
        return Ok(Step::Continue);
    }
    let prepare_target = format!("{volume_id}:{}", committed_in_volume + 1);
    if !action_recorded(&runner.events, "PREPARE_NEXT_CHAPTER", Some(&prepare_target)) {
        runner.act(
            "PREPARE_NEXT_CHAPTER",
            Some(&prepare_target),
            &format!("prepare:{volume_id}:{}", committed_in_volume + 1),
            "planning_prepare_next_chapter",
            json!({"volumeId": volume_id}),
        )?;
        return Ok(Step::Continue);
    }
    Ok(Step::Waiting("等待下一章准备结果。".into()))
}

fn step_endgame(runner: &mut Runner<'_>, volume_id: &str) -> Result<Step, String> {
    if !action_recorded(&runner.events, "CLOSE_VOLUME", Some(volume_id)) {
        runner.act(
            "CLOSE_VOLUME",
            Some(volume_id),
            &format!("volume-close:{volume_id}"),
            "volume_close",
            json!({
                "volumeId": volume_id,
                "reason": "本卷已完成，自动驾驶执行卷末收束。"
            }),
        )?;
        return Ok(Step::Continue);
    }
    if runner.options.auto_handoff && !action_recorded(&runner.events, "VOLUME_HANDOFF", Some(volume_id)) {
        let page = runner.query(
            "volume_list",
            json!({"projectId": runner.project_id, "pageSize": 100}),
        )?;
        let volume = page["items"]
            .as_array()
            .and_then(|items| items.iter().find(|item| item["id"].as_str() == Some(volume_id)))
            .cloned()
            .unwrap_or_else(|| json!({}));
        let chapter_start = volume["chapterEnd"].as_i64().unwrap_or(0) + 1;
        let planned = volume["plannedChapters"].as_i64().unwrap_or(1).max(1);
        let chapter_end = chapter_start + planned - 1;
        let number = volume["number"].as_i64().unwrap_or(1) + 1;
        let next_volume_id = crate::stable_id::StableIdentityFactory::from_command(
            crate::stable_id::StableIdKind::Volume,
            &format!("autopilot:{}:handoff:{chapter_start}", runner.project_id),
        )?;
        runner.act(
            "VOLUME_HANDOFF",
            Some(volume_id),
            &format!("volume-handoff:{volume_id}"),
            "volume_handoff",
            json!({
                "currentVolumeId": volume_id,
                "nextVolumeId": next_volume_id,
                "title": format!("第{number}卷"),
                "chapterStart": chapter_start,
                "chapterEnd": chapter_end,
                "targetWords": planned * 3000
            }),
        )?;
        return Ok(Step::Continue);
    }
    let completion =
        runner.query("completion_status", json!({"projectId": runner.project_id}))?;
    if completion["completed"].as_bool() == Some(true) {
        if !action_recorded(&runner.events, "EXPORT_FINAL", None) {
            let export = runner
                .gateway
                .export_project(&runner.project_id, "autopilot-final-export")?;
            runner.record_event(
                EVENT_COMPLETED,
                json!({"action":"EXPORT_FINAL","target":null,"export":export}),
            )?;
            return Ok(Step::Completed { export: Some(export) });
        }
        return Ok(Step::Completed { export: None });
    }
    match completion["status"].as_str().unwrap_or("") {
        "READY" => {
            runner.act(
                "COMPLETE_BOOK",
                None,
                "complete-book",
                "complete_book",
                json!({}),
            )?;
            Ok(Step::Continue)
        }
        "NEEDS_DECISION" | "BLOCKED" => {
            let Some(summary) = runner.options.ending_summary.clone() else {
                return Ok(Step::Stopped {
                    class: FAILURE_AUTHOR_DECISION,
                    reason: "完结需要作者确认结局与遗留事项；请作者给出结局确认后再继续自动驾驶。".into(),
                    failure: None,
                });
            };
            if !action_recorded(&runner.events, "ENDGAME_CONTRACT_CREATE", None) {
                runner.act(
                    "ENDGAME_CONTRACT_CREATE",
                    None,
                    "endgame-contract",
                    "endgame_contract_create",
                    json!({
                        "requestedEnding": {
                            "summary": summary,
                            "confirmationSource": "USER_CONFIRMED",
                            "confirmedAt": runner.options.requested_at
                        }
                    }),
                )?;
                return Ok(Step::Continue);
            }
            Ok(Step::Stopped {
                class: FAILURE_AUTHOR_DECISION,
                reason: "作者确认的结局已记录，但完结检查仍有阻塞项，请作者处理遗留义务。".into(),
                failure: None,
            })
        }
        other => Ok(Step::Waiting(format!("完结检查状态为 {other}，暂不推进。"))),
    }
}

fn execute_step(runner: &mut Runner<'_>) -> Result<Step, String> {
    let overview = runner.query("overview", json!({"projectId": runner.project_id}))?;
    let project = &overview["project"];
    let mode = project["mode"].as_str().unwrap_or("");
    if !mode.eq_ignore_ascii_case("AUTO") {
        return Ok(Step::Stopped {
            class: FAILURE_AUTHOR_DECISION,
            reason: "作品未处于自动驾驶（AUTO）模式，请作者切换模式或手动推进。".into(),
            failure: None,
        });
    }
    let run_state = project["runState"].as_str().unwrap_or("");
    let block_reason = project["blockReason"].as_str().unwrap_or("");
    // Legacy rows stored PLAN_STALE as PAUSED; treat it as a system block,
    // never as an author pause, so AUTO_REPLAN can recompile the plan.
    let system_plan_block = run_state == "BLOCKED" || block_reason == "PLAN_STALE";
    let author_stopped = run_state == "CANCELLED"
        || (run_state == "PAUSED" && !system_plan_block);
    if author_stopped {
        return Ok(Step::Stopped {
            class: "PAUSED_OR_CANCELLED",
            reason: "作者已暂停或取消当前运行，自动驾驶立即停止。".into(),
            failure: None,
        });
    }
    let center = runner.query(
        "production_center",
        json!({"projectId": runner.project_id, "scope":"PROJECT", "pageSize":50}),
    )?;
    // `production_cancel` records the project as FAILED while the job is
    // CANCELLED; a cancelled job must stop auto mode just like PAUSED.
    if center["jobStatus"].as_str() == Some("CANCELLED") {
        return Ok(Step::Stopped {
            class: "PAUSED_OR_CANCELLED",
            reason: "作者已取消当前章节生产，自动驾驶立即停止。".into(),
            failure: None,
        });
    }

    let decisions = runner.query(
        "decisions",
        json!({"projectId": runner.project_id, "status":"pending", "pageSize":100}),
    )?;
    if let Some(decision) = decisions["items"].as_array().and_then(|items| items.first()) {
        if is_routine_auto_decision(decision) && reminder_matches_active_chapter(decision, &center) {
            return auto_ack_decision(runner, decision);
        }
        let title = decision["title"].as_str().unwrap_or("待决定事项");
        let kind = decision["decisionType"].as_str().unwrap_or("UNKNOWN");
        return Ok(Step::Stopped {
            class: FAILURE_AUTHOR_DECISION,
            reason: format!("存在必须由作者决定的事项：{title}（{kind}），已保留在待决定页。"),
            failure: None,
        });
    }

    let committed = project["committedChapters"].as_i64().unwrap_or(0);
    if committed < 3 {
        if let Some(step) = step_setup(runner)? {
            return Ok(step);
        }
        let opening = runner.query("opening_ready", json!({"projectId": runner.project_id}))?;
        if opening["ready"].as_bool() != Some(true) {
            runner.act(
                "OPENING_READY",
                None,
                "opening-ready",
                "opening_ready",
                json!({"approved": true}),
            )?;
            return Ok(Step::Continue);
        }
        if let Some(step) = step_opening(runner, &center, &opening)? {
            return Ok(step);
        }
        return Ok(Step::Continue);
    }
    if let Some(step) = step_signing(runner, &center)? {
        return Ok(step);
    }
    step_long_form(runner, &center)
}

pub fn run(
    gateway: &dyn AutoPilotGateway,
    options: &AutoPilotOptions,
) -> Result<Value, String> {
    let mut project_id = options.project_id.clone();
    if project_id.is_none() {
        let mut creation = options
            .creation
            .clone()
            .ok_or_else(|| "IPC_INVALID:payload.creation".to_string())?;
        if creation.get("mode").and_then(Value::as_str).is_none() {
            creation["mode"] = json!("AUTO");
        }
        let command_id = "autopilot:create-project";
        let created = gateway.command(
            "",
            command_id,
            &format!("{command_id}:key"),
            "project_create_from_idea",
            creation,
        )?;
        let created_id = created
            .get("projectId")
            .or_else(|| created.get("resultProjectId"))
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| "AUTOPILOT_PROJECT_CREATE_NO_ID".to_string())?
            .to_owned();
        gateway.record_event(
            &created_id,
            &format!("autopilot:created:{created_id}"),
            EVENT_ACTION,
            json!({
                "action":"CREATE_PROJECT",
                "target":null,
                "commandType":"project_create_from_idea",
                "commandId":command_id,
                "finalStatus":created["finalStatus"],
                "at": options.requested_at,
                "projectId": created_id
            }),
        )?;
        project_id = Some(created_id);
    }
    let project_id = project_id.unwrap();
    let events = gateway.load_events(&project_id).unwrap_or_default();
    let mut runner = Runner {
        gateway,
        options,
        project_id,
        events,
        actions: Vec::new(),
        steps: 0,
        last_command: None,
    };

    loop {
        if runner.steps >= options.max_steps {
            let report = json!({
                "projectId": runner.project_id,
                "status": "STEP_LIMIT",
                "reason": format!("已达到本次自动驾驶步数上限 {}，可再次运行并从投影继续。", options.max_steps),
                "stepsExecuted": runner.steps,
                "actions": runner.actions
            });
            return Ok(report);
        }
        runner.steps += 1;
        match execute_step(&mut runner) {
            Ok(Step::Continue) => continue,
            Ok(Step::Waiting(reason)) => {
                return Ok(json!({
                    "projectId": runner.project_id,
                    "status":"WAITING",
                    "reason": reason,
                    "stepsExecuted": runner.steps,
                    "actions": runner.actions
                }));
            }
            Ok(Step::Stopped { class, reason, failure }) => {
                if class != "TARGET_REACHED" {
                    let _ = runner.record_event(
                        EVENT_STOPPED,
                        json!({
                            "action":"STOP",
                            "target":null,
                            "failureClass":class,
                            "reason":reason,
                            "failure": failure.as_ref().map(FailureClassification::to_json)
                        }),
                    );
                }
                return Ok(json!({
                    "projectId": runner.project_id,
                    "status": if class == "TARGET_REACHED" { "TARGET_REACHED" } else { "STOPPED" },
                    "failureClass": class,
                    "reason": reason,
                    "failure": failure.map(|value| value.to_json()),
                    "stepsExecuted": runner.steps,
                    "actions": runner.actions
                }));
            }
            Ok(Step::Completed { export }) => {
                return Ok(json!({
                    "projectId": runner.project_id,
                    "status":"COMPLETED",
                    "reason":"作品已完成并导出。",
                    "stepsExecuted": runner.steps,
                    "export": export,
                    "actions": runner.actions
                }));
            }
            Err(error) => {
                let classification = classify_failure(&error);
                let target = runner
                    .last_command
                    .as_ref()
                    .and_then(|command| command["target"].as_str())
                    .map(ToOwned::to_owned);
                let failures = runner.failure_count(target.as_deref());
                let exceeded = !classification.should_stop
                    && failures >= options.max_chapter_attempts.saturating_sub(1);
                let final_classification = if exceeded {
                    threshold_exceeded(failures + 1, options.max_chapter_attempts)
                } else {
                    classification.clone()
                };
                let _ = runner.record_event(
                    EVENT_FAILURE,
                    json!({
                        "action":"FAILURE",
                        "target": target,
                        "error": error,
                        "lastCommand": runner.last_command,
                        "failure": final_classification.to_json()
                    }),
                );
                if final_classification.should_stop {
                    let _ = runner.record_event(
                        EVENT_STOPPED,
                        json!({
                            "action":"STOP",
                            "target": target,
                            "failureClass": final_classification.class,
                            "reason": final_classification.reason,
                            "failure": final_classification.to_json()
                        }),
                    );
                    return Ok(json!({
                        "projectId": runner.project_id,
                        "status":"STOPPED",
                        "failureClass": final_classification.class,
                        "reason": final_classification.reason,
                        "failure": final_classification.to_json(),
                        "stepsExecuted": runner.steps,
                        "actions": runner.actions
                    }));
                }
            }
        }
    }
}
