use super::*;
use std::sync::Mutex;

/// A configured-provider stand-in for the v2 craft rules. Plan N (0-based)
/// is `plans[N]` (the last repeats); writer call N — the chapter, then its
/// length adjustment — returns `body_lengths[N]` characters (the last
/// repeats). Chapters are written whole (owner decision 2026-10-23).
struct CraftGateway {
    plans: Vec<Value>,
    body_lengths: Vec<usize>,
    /// Writes half-width punctuation into each part, as real writers do.
    punctuation_sample: bool,
    /// Times writer call N repeats `MOTIF` (missing calls repeat it none).
    motifs: Vec<usize>,
    /// The first audit reports an unresolved hard problem.
    fail_first_audit: bool,
    /// The review flags the last 12 characters of the chapter as wordy, and
    /// the rewrite replaces them with this text.
    rewrite_ending: Option<String>,
    /// Text writer call N adds to its body (missing calls add none).
    inject: Vec<String>,
    /// The first cut chooses only the first this many sentences.
    first_cut: Option<usize>,
    /// The filler is one run with no line break, so it is one sentence (the
    /// ending, never cut).
    unbroken_filler: bool,
    /// Final paragraph appended to the rendered chapter (a weak-ending
    /// fixture when a test needs the strict hook to hold).
    ending: Option<&'static str>,
    inputs: Mutex<Vec<(String, Value)>>,
}

impl CraftGateway {
    fn new(plans: Vec<Value>, body_lengths: &[usize]) -> Self {
        Self {
            plans,
            body_lengths: body_lengths.to_vec(),
            punctuation_sample: false,
            motifs: Vec::new(),
            fail_first_audit: false,
            rewrite_ending: None,
            inject: Vec::new(),
            first_cut: None,
            unbroken_filler: false,
            ending: None,
            inputs: Mutex::new(Vec::new()),
        }
    }

    fn inputs(&self, capability: &str) -> Vec<Value> {
        self.inputs
            .lock()
            .unwrap()
            .iter()
            .filter(|(name, _)| name == capability)
            .map(|(_, input)| input.clone())
            .collect()
    }
}

/// A recurring image a writer is known to reuse word for word.
const MOTIF: &str = "白裙下摆扬起，褶皱里藏着三颗蓝莓籽。";

fn scene(scene_type: &str, beats: usize, estimate: i64) -> Value {
    json!({
        "objective":"推进场景","sceneType":scene_type,"goal":"拿到线索","conflict":"守卫阻拦",
        "turn":"守卫放行","result":"拿到线索但被盯上",
        "beats":(0..beats).map(|n| format!("节拍{n}")).collect::<Vec<_>>(),
        "estimatedCharacters":estimate
    })
}

fn good_plan() -> Value {
    json!({"chapterRole":"普通","sceneExecution":[scene("调查", 3, 900), scene("战斗", 3, 900), scene("对话为主", 2, 700)]})
}

impl ProductionModelGateway for CraftGateway {
    fn allows_derived_story_bible(&self) -> bool {
        false
    }

    fn enforces_chapter_length(&self) -> bool {
        true
    }

    fn resolve_step_profile(
        &self,
        capability: &str,
    ) -> Result<ai_novel_production_system_core::production::ResolvedProviderProfile, String> {
        let mut profile = self.resolve_profile()?;
        match capability {
            "RENDER_CHAPTER" => profile.model = "writer-model".into(),
            "AUDIT_EXTRACT" => profile.model = "audit-model".into(),
            _ => {}
        }
        Ok(profile)
    }

    fn invoke(&self, capability: &str, input: &Value) -> Result<ProductionModelResponse, String> {
        let plans = self.inputs("PLAN_STRATEGY").len();
        let renders =
            self.inputs("RENDER_CHAPTER").len() + self.inputs("ADJUST_CHAPTER_LENGTH").len();
        self.inputs
            .lock()
            .unwrap()
            .push((capability.to_string(), input.clone()));
        let audits = self.inputs("AUDIT_EXTRACT").len();
        let writes = matches!(capability, "RENDER_CHAPTER" | "ADJUST_CHAPTER_LENGTH");
        let mut response =
            RecordingGateway.invoke(if writes { "RENDER_CHAPTER" } else { capability }, input)?;
        // The first attempt's audit and its resend are off the output spec,
        // which still fails the chapter (LD-1).
        if capability == "AUDIT_EXTRACT" && self.fail_first_audit && audits <= 2 {
            response
                .output
                .as_object_mut()
                .unwrap()
                .remove("canonCandidates");
        }
        match (capability, &self.rewrite_ending) {
            ("REVIEW_CHAPTER", Some(_)) => {
                let body = input["body"].as_str().unwrap().chars().collect::<Vec<_>>();
                let ending = body[body.len() - 12..].iter().collect::<String>();
                response.output = json!({"findings":[{"code":"prose_wordy","severity":"HIGH",
                    "quote":ending,"problem":"收尾拖沓","suggestion":"收紧"}]});
            }
            ("CUT_CHAPTER", _)
                if self.inputs("CUT_CHAPTER").len() == 1 && self.first_cut.is_some() =>
            {
                response.output = json!({"cut":(1..=self.first_cut.unwrap()).collect::<Vec<_>>()});
            }
            ("REWRITE_PASSAGES", Some(replacement)) => {
                response.output = json!({"edits":[{"quote":input["findings"][0]["quote"],"replacement":replacement}]});
            }
            _ => {}
        }
        if capability == "PLAN_STRATEGY" {
            let plan = self
                .plans
                .get(plans)
                .unwrap_or_else(|| self.plans.last().unwrap());
            for (key, value) in plan.as_object().unwrap() {
                response.output[key] = value.clone();
            }
        }
        if writes && self.punctuation_sample {
            // Half-width punctuation the writer is known to produce.
            let mut length = *self
                .body_lengths
                .get(renders)
                .unwrap_or_else(|| self.body_lengths.last().unwrap());
            let opening = response.output["body"].as_str().unwrap().to_string();
            length = length.saturating_sub(opening.chars().count() + 14);
            response.output["body"] = json!(format!(
                "{opening}\n备注:S.Y.已归档,好...{}",
                varied_prose(length)
            ));
            return Ok(response);
        }
        if writes {
            let length = *self
                .body_lengths
                .get(renders)
                .unwrap_or_else(|| self.body_lengths.last().unwrap());
            if capability == "ADJUST_CHAPTER_LENGTH" && input["patchOnly"] == true {
                response.output = fixture_length_insertions(input, length);
                return Ok(response);
            }
            let motif = format!(
                "{}{}",
                MOTIF.repeat(self.motifs.get(renders).copied().unwrap_or(0)),
                self.inject.get(renders).map_or("", String::as_str)
            );
            let body = format!("{}{motif}", response.output["body"].as_str().unwrap());
            let filler = length.saturating_sub(
                ai_novel_production_system_core::chapter_length::character_count(&body) as usize,
            );
            // Keep the artificial filler above humanity.r5's spoken-roughness
            // floor (a spoken dialogue paragraph carrying oral particles) so
            // these review/run-limit tests exercise their own paths instead of
            // a human-tone safety rewrite.
            const ORAL: &str = "吧呢啊嘛呗咋啥甭嘞呀哦嗯得嘞行吧说白了谁知道反正吧呢啊嘛呗咋啥甭嘞呀哦嗯";
            let oral_chars = ORAL.chars().count();
            let filler = if self.unbroken_filler {
                varied_prose(filler.saturating_sub(oral_chars)).replace('\n', "丁")
            } else if filler >= oral_chars + 2 {
                let spoken_len = 650.min(filler);
                let rest_len = filler - spoken_len;
                let mut spoken = String::new();
                let mut used = 0usize;
                let mut cursor = 0usize;
                while used < spoken_len {
                    let remaining = spoken_len - used;
                    let target = remaining.min(80);
                    let content_len = target.saturating_sub(2);
                    let mut content: Vec<char> = (cursor..cursor + content_len)
                        .map(|n| char::from_u32(0x6000 + n as u32).unwrap())
                        .collect();
                    cursor += content_len;
                    if content_len >= 2 {
                        content[content_len - 1] = '。';
                        content[content_len / 2] = '吧';
                    }
                    let content: String = content.into_iter().collect();
                    spoken.push_str(&format!("“{content}”"));
                    used += 2 + content_len;
                    if used < spoken_len {
                        spoken.push_str("\n\n");
                    }
                }
                if rest_len > 0 {
                    format!("{spoken}\n{}", varied_prose(rest_len))
                } else {
                    spoken
                }
            } else {
                varied_prose(filler)
            };
            response.output["body"] = json!(format!("{body}\n{filler}"));
            if let Some(ending) = self.ending {
                response.output["body"] = json!(format!(
                    "{}\n{ending}",
                    response.output["body"].as_str().unwrap()
                ));
            }
        }
        Ok(response)
    }
}

fn produce(
    gateway: Arc<CraftGateway>,
    project_id: &str,
) -> (
    tempfile::TempDir,
    KernelState,
    String,
    Result<Value, String>,
) {
    produce_with_policy(gateway, project_id, "balanced")
}

fn produce_with_policy(
    gateway: Arc<CraftGateway>,
    project_id: &str,
    quality_policy: &str,
) -> (
    tempfile::TempDir,
    KernelState,
    String,
    Result<Value, String>,
) {
    let temp = tempfile::tempdir().unwrap();
    let state = KernelState::with_production_gateway(AppPaths::new(temp.path()), gateway);
    let connection = state.manager.create(project_id, "Craft v2", NOW).unwrap();
    let chapter_id = seed_chapter_and_gate(&connection, project_id);
    connection
        .execute(
            "INSERT INTO project_settings(project_id,setting_key,setting_value,updated_at) VALUES (?1,'qualityPolicy',?2,?3) ON CONFLICT(project_id,setting_key) DO UPDATE SET setting_value=excluded.setting_value,updated_at=excluded.updated_at",
            libsql_rusqlite::params![project_id, json!(quality_policy).to_string(), NOW],
        )
        .unwrap();
    drop(connection);
    let result = execute_command_impl(
        &state,
        json!({
            "type":"production_start","commandId":format!("cmd:{project_id}"),
            "idempotencyKey":format!("key:{project_id}"),"projectId":project_id,
            "expectedRevision":0,"requestedAt":NOW,
            "payload":{"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","entityIds":["entity:actual:linzhou"]}
        }),
    );
    (temp, state, chapter_id, result)
}

fn skill_ids(guidance: &Value) -> Vec<String> {
    guidance["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|skill| skill["skillId"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn craft_v2_guidance_reaches_the_planner_and_the_writer() {
    let gateway = Arc::new(CraftGateway::new(vec![good_plan()], &[2500]));
    let (_temp, _state, _chapter_id, result) = produce(gateway.clone(), "p-craft-guidance");
    result.unwrap();
    let plan_input = &gateway.inputs("PLAN_STRATEGY")[0];
    assert_eq!(plan_input["chapterNumber"], 1);
    assert_eq!(plan_input["recentChapters"], json!([]));
    assert_eq!(
        plan_input["chapterRoleOptions"].as_array().unwrap().len(),
        7
    );
    let plan_skills = skill_ids(&plan_input["craftGuidance"]);
    assert!(plan_skills.contains(&"S26".to_string()), "{plan_skills:?}");
    assert!(plan_skills.contains(&"S13".to_string()), "{plan_skills:?}");
    let render_input = &gateway.inputs("RENDER_CHAPTER")[0];
    assert!(render_input.get("creativeEnrichment").is_none());
    assert_eq!(render_input["craftGuidance"]["stage"], "render");
    assert!(render_input.get("beatTargets").is_none());
    let render_skills = skill_ids(&render_input["craftGuidance"]);
    assert!(
        render_skills.contains(&"S27".to_string()),
        "{render_skills:?}"
    );
    assert!(
        render_skills.contains(&"S30".to_string()),
        "{render_skills:?}"
    );
    assert!(
        render_skills.contains(&"S28".to_string()),
        "{render_skills:?}"
    );
}

#[test]
fn craft_v2_plan_without_a_role_is_replanned_once_with_the_reason() {
    let no_role = json!({"sceneExecution":good_plan()["sceneExecution"].clone()});
    let gateway = Arc::new(CraftGateway::new(vec![no_role, good_plan()], &[2500]));
    let (_temp, state, _chapter_id, result) = produce(gateway.clone(), "p-craft-replan");
    result.unwrap();
    let plans = gateway.inputs("PLAN_STRATEGY");
    assert_eq!(plans.len(), 2);
    assert!(plans[0].get("planFeedback").is_none());
    assert_eq!(
        plans[1]["planFeedback"]["rejectedFor"],
        "B08_PLAN_ROLE_INVALID"
    );
    // 2026-12-27 S0-B (A-07): the rejected first draft and its reasons are
    // recorded in production_events, not only in the next prompt.
    let events = state
        .manager
        .with_read_connection("p-craft-replan", NOW, |connection| {
            let mut statement = connection
                .prepare("SELECT payload_json FROM production_events WHERE event_type='PLAN_ROUND_REJECTED' ORDER BY rowid")
                .map_err(|error| {
                    ai_novel_production_system_core::project_db::ManagerError::ProjectCommand(
                        error.to_string(),
                    )
                })?;
            let rows = statement
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|error| {
                    ai_novel_production_system_core::project_db::ManagerError::ProjectCommand(
                        error.to_string(),
                    )
                })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|error| {
                ai_novel_production_system_core::project_db::ManagerError::ProjectCommand(
                    error.to_string(),
                )
            })
        })
        .unwrap();
    assert_eq!(events.len(), 1, "{events:?}");
    let event: Value = serde_json::from_str(&events[0]).unwrap();
    assert_eq!(event["round"], 1);
    assert_eq!(event["rejectedFor"], "B08_PLAN_ROLE_INVALID");
    assert_eq!(event["chapterId"], _chapter_id);
    assert_eq!(event["capability"], "PLAN_STRATEGY");
    assert!(event["instruction"].is_string(), "{event}");
    assert_eq!(event["planDigest"].as_str().map(str::len), Some(64));
}

#[test]
fn craft_v2_a_chapter_is_written_once_and_sized_by_one_adjustment() {
    let gateway = Arc::new(CraftGateway::new(vec![good_plan()], &[1800, 2500]));
    let project_id = "p-craft-adjust";
    let (_temp, state, chapter_id, result) = produce(gateway.clone(), project_id);
    result.unwrap();
    let renders = gateway.inputs("RENDER_CHAPTER");
    assert_eq!(renders.len(), 1);
    assert!(renders[0].get("part").is_none() && renders[0].get("beatTargets").is_none());
    let adjust = gateway.inputs("ADJUST_CHAPTER_LENGTH");
    assert_eq!(adjust.len(), 1);
    assert_eq!(adjust[0]["currentChars"], 1800);
    assert_eq!(adjust[0]["targetChars"], 2024);
    assert_eq!(adjust[0]["patchOnly"], true);
    assert_eq!(committed_word_count(&state, project_id, &chapter_id), 2500);
}

#[test]
fn craft_v2_a_chapter_in_range_needs_no_adjustment_and_one_still_outside_is_not_committed() {
    let in_range = Arc::new(CraftGateway::new(vec![good_plan()], &[2500]));
    let (_temp, _state, _chapter_id, result) = produce(in_range.clone(), "p-craft-in-range");
    result.unwrap();
    assert!(in_range.inputs("ADJUST_CHAPTER_LENGTH").is_empty());

    let mut too_long = CraftGateway::new(vec![good_plan()], &[3600, 3400]);
    too_long.unbroken_filler = true;
    let too_long = Arc::new(too_long);
    let (_temp, _state, _chapter_id, result) = produce(too_long.clone(), "p-craft-too-long");
    assert!(result
        .unwrap_err()
        .starts_with("B08_RENDER_LENGTH_OUT_OF_RANGE"));
    // Past the opening, all that is left is the ending, which is never cut;
    // the second round cuts nothing and the chapter is not committed.
    assert_eq!(too_long.inputs("CUT_CHAPTER").len(), 2);
    assert!(too_long.inputs("ADJUST_CHAPTER_LENGTH").is_empty());
}

#[test]
fn ld4_a_chapter_too_long_is_cut_by_the_sentences_the_writer_chooses() {
    // Real run 2026-11-01: asked to compress, the writer cut 0-10% of
    // chapters a third too long; it now only chooses the sentences.
    let mut gateway = CraftGateway::new(vec![good_plan()], &[3400]);
    gateway.inject = vec![distinct_cuttable_sentences()];
    let gateway = Arc::new(gateway);
    let project_id = "p-ld4-cut";
    let (_temp, state, chapter_id, result) = produce(gateway.clone(), project_id);
    result.unwrap();
    let cut = gateway.inputs("CUT_CHAPTER");
    assert_eq!(cut.len(), 1);
    assert_eq!(cut[0]["currentChars"], 3400);
    assert_eq!(cut[0]["cutChars"], 400);
    assert_eq!(cut[0]["sentences"][0]["n"], 0);
    assert!(cut[0]["sentences"][0]["chars"].as_i64().unwrap() > 0);
    assert!(gateway.inputs("ADJUST_CHAPTER_LENGTH").is_empty());
    let committed = committed_word_count(&state, project_id, &chapter_id);
    assert!((2000..=3300).contains(&committed), "{committed}");
}

#[test]
fn round75_a_draft_far_too_long_is_written_again_instead_of_cut() {
    // Owner decision 2026-11-25: a 5202-character draft was cut to 2201 and
    // half of each conversation was gone.
    let gateway = Arc::new(CraftGateway::new(vec![good_plan()], &[4400, 2500]));
    let project_id = "p-too-long-again";
    let (_temp, state, chapter_id, result) = produce(gateway.clone(), project_id);
    result.unwrap();
    let renders = gateway.inputs("RENDER_CHAPTER");
    assert_eq!(renders.len(), 2);
    assert!(renders[1]["outputFeedback"]["instruction"]
        .as_str()
        .unwrap()
        .contains("4400"));
    assert!(gateway.inputs("CUT_CHAPTER").is_empty());
    assert_eq!(committed_word_count(&state, project_id, &chapter_id), 2500);

    let gateway = Arc::new(CraftGateway::new(vec![good_plan()], &[4400]));
    let (_temp, _state, _chapter_id, result) = produce(gateway.clone(), "p-too-long-twice");
    assert!(result
        .unwrap_err()
        .starts_with("B08_RENDER_LENGTH_OUT_OF_RANGE:4400"));
    assert!(gateway.inputs("CUT_CHAPTER").is_empty());
}

#[test]
fn round110_a_draft_far_off_the_range_is_written_again_with_its_count() {
    // Real run round 11: a draft 25% short was padded with insertions that
    // repeated a conversation, and one 25% long was cut to orphaned lines.
    for (first, kept_out) in [(1200, "ADJUST_CHAPTER_LENGTH"), (3600, "CUT_CHAPTER")] {
        let gateway = Arc::new(CraftGateway::new(vec![good_plan()], &[first, 2500]));
        let project_id = format!("p-far-off-{first}");
        let (_temp, state, chapter_id, result) = produce(gateway.clone(), &project_id);
        result.unwrap();
        let renders = gateway.inputs("RENDER_CHAPTER");
        assert_eq!(renders.len(), 2, "{first}");
        assert!(renders[1]["outputFeedback"]["instruction"]
            .as_str()
            .unwrap()
            .contains(&first.to_string()));
        assert!(gateway.inputs(kept_out).is_empty(), "{first}");
        assert_eq!(committed_word_count(&state, &project_id, &chapter_id), 2500);
    }
}

#[test]
fn round130_a_redraw_still_far_too_long_is_shortened_by_the_writer_then_cut() {
    // Round 11 (owner 2026-11-26): one redraw only. A second draft still past
    // 1.2 times the ceiling is not cut down and fails; one within that band is
    // cut to the range.
    let gateway = Arc::new(CraftGateway::new(vec![good_plan()], &[3600, 3500]));
    let project_id = "p-compressed";
    let (_temp, state, chapter_id, result) = produce(gateway.clone(), project_id);
    result.unwrap();
    let renders = gateway.inputs("RENDER_CHAPTER");
    assert_eq!(renders.len(), 2);
    let feedback = &renders[1]["outputFeedback"];
    assert!(feedback["instruction"].as_str().unwrap().contains("3600"));
    // The redraw is either shortened by the rewrite or cut to the range; the
    // committed chapter must land inside it.
    let committed = committed_word_count(&state, project_id, &chapter_id);
    assert!((2000..=3300).contains(&committed), "{committed}");
    // The writer aims for the range's minimum: it runs past what it aims for.
    assert_eq!(gateway.inputs("RENDER_CHAPTER")[0]["aimChars"], 2000);
    // One still past 1.2 times the ceiling is not cut down (owner 2026-11-25).
    let gateway = Arc::new(CraftGateway::new(vec![good_plan()], &[3600, 4400]));
    let (_temp, _state, _chapter_id, result) =
        produce(gateway.clone(), "p-compressed-far-too-long");
    assert!(result
        .unwrap_err()
        .starts_with("B08_RENDER_LENGTH_OUT_OF_RANGE:4400"));
    assert!(gateway.inputs("CUT_CHAPTER").is_empty());
}

#[test]
fn round130_a_redraw_left_in_long_paragraphs_is_broken_before_it_is_kept() {
    // Review 2026-11-27: only the first draft was checked for paragraphs.
    let mut gateway = CraftGateway::new(vec![good_plan()], &[3600, 2500]);
    // The redraw holds one paragraph of 60 sentences.
    gateway.inject = vec![
        String::new(),
        distinct_cuttable_sentences().replace('\n', ""),
    ];
    let gateway = Arc::new(gateway);
    let project_id = "p-redraw-unbroken";
    let (_temp, state, _chapter_id, result) = produce(gateway.clone(), project_id);
    result.unwrap();
    assert_eq!(gateway.inputs("RENDER_CHAPTER").len(), 2);
    let body = committed_body(&state, project_id);
    assert!(
        !ai_novel_production_system_core::chapter_craft::is_unbroken(&body),
        "{body}"
    );
}

fn distinct_cuttable_sentences() -> String {
    (0..60)
        .map(|n| {
            (0..17)
                .map(|i| char::from_u32(0x9f00 - n * 17 - i).unwrap())
                .chain(std::iter::once('。'))
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn ld4_a_cut_that_leaves_the_chapter_too_long_is_followed_by_one_more() {
    // Real run 2026-11-01 (round 10): the writer chose sentences for 70% of
    // what had to go.
    let mut gateway = CraftGateway::new(vec![good_plan()], &[3440]);
    gateway.inject = vec![distinct_cuttable_sentences()];
    gateway.first_cut = Some(5);
    let gateway = Arc::new(gateway);
    let project_id = "p-ld4-cut-twice";
    let (_temp, state, chapter_id, result) = produce(gateway.clone(), project_id);
    result.unwrap();
    let cut = gateway.inputs("CUT_CHAPTER");
    assert_eq!(cut.len(), 2);
    // Five sentences of 18 characters.
    assert_eq!(cut[1]["currentChars"], 3350);
    let committed = committed_word_count(&state, project_id, &chapter_id);
    assert!((2000..=3300).contains(&committed), "{committed}");
}

#[test]
fn ld7_an_expansion_that_leaves_the_chapter_too_short_is_followed_by_one_more() {
    // Real run 2026-11-01 (round 11): one expansion added 100-300
    // characters to chapters 300-600 short.
    let gateway = Arc::new(CraftGateway::new(vec![good_plan()], &[1750, 1900, 2500]));
    let project_id = "p-ld7-expand-twice";
    let (_temp, state, chapter_id, result) = produce(gateway.clone(), project_id);
    result.unwrap();
    let adjust = gateway.inputs("ADJUST_CHAPTER_LENGTH");
    assert_eq!(adjust.len(), 2);
    assert_eq!(adjust[1]["currentChars"], 1900);
    assert_eq!(committed_word_count(&state, project_id, &chapter_id), 2500);
}

fn committed_word_count(state: &KernelState, project_id: &str, chapter_id: &str) -> i64 {
    state
        .manager
        .open(project_id, "Craft v2", NOW)
        .unwrap()
        .query_row(
            "SELECT CAST(json_extract(p.payload_json,'$.wordCount') AS INTEGER) FROM chapters c JOIN artifact_payloads p ON p.artifact_id=c.final_artifact_id AND p.version=c.final_version WHERE c.project_id=?1 AND c.chapter_id=?2",
            [project_id, chapter_id],
            |row| row.get(0),
        )
        .unwrap()
}

#[test]
fn craft_v2_retry_expands_the_saved_draft() {
    let gateway = Arc::new(CraftGateway::new(
        vec![good_plan()],
        &[1750, 1750, 1750, 2500],
    ));
    let project_id = "p-craft-retry";
    let (_temp, state, chapter_id, result) = produce(gateway.clone(), project_id);
    assert!(result
        .unwrap_err()
        .starts_with("B08_RENDER_LENGTH_OUT_OF_RANGE"));
    let connection = state.manager.open(project_id, "Craft v2", NOW).unwrap();
    let failed_job: String = connection
        .query_row(
            "SELECT job_id FROM jobs WHERE project_id=?1 AND status='FAILED'",
            [project_id],
            |row| row.get(0),
        )
        .unwrap();
    connection
        .execute(
            "UPDATE chapter_production_budgets SET hard_max_model_runs=20 WHERE project_id=?1",
            [project_id],
        )
        .unwrap();
    let revision = state.manager.overview(project_id).unwrap().1;
    drop(connection);
    execute_command_impl(&state, json!({
        "type":"production_start","commandId":"cmd:craft:retry","idempotencyKey":"key:craft:retry",
        "projectId":project_id,"expectedRevision":revision,"requestedAt":NOW,
        "payload":{"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","entityIds":["entity:actual:linzhou"],"retryOfJobId":failed_job}
    }))
    .unwrap();
    assert_eq!(gateway.inputs("RENDER_CHAPTER").len(), 1);
    assert_eq!(
        gateway.inputs("ADJUST_CHAPTER_LENGTH")[2]["currentChars"],
        1750
    );
}

#[test]
fn craft_v2_long_form_plan_compile_gets_guidance_and_replans_a_rejected_plan() {
    let temp = tempfile::tempdir().unwrap();
    let no_role =
        json!({"chapterRole":null,"sceneExecution":good_plan()["sceneExecution"].clone()});
    let gateway = Arc::new(CraftGateway::new(vec![no_role, good_plan()], &[2500]));
    let state = KernelState::with_production_gateway(AppPaths::new(temp.path()), gateway.clone());
    let project_id = "p-craft-long";
    let connection = state.manager.create(project_id, "Craft long", NOW).unwrap();
    let chapter_id = seed_chapter_and_gate_long_form(&connection, project_id);
    let volume_id =
        StableIdentityFactory::from_command(StableIdKind::Volume, "b08-volume").unwrap();
    connection
        .execute(
            "UPDATE volumes SET chapter_end=4 WHERE project_id=?1 AND volume_id=?2",
            libsql_rusqlite::params![project_id, volume_id],
        )
        .unwrap();
    drop(connection);
    let result = execute_command_impl(
        &state,
        json!({
            "type":"planning_compile_chapter_plan","commandId":"cmd:craft:long","idempotencyKey":"key:craft:long",
            "projectId":project_id,"expectedRevision":0,"requestedAt":NOW,
            "payload":{"chapterId":chapter_id,"chapterLengthRange":{"min":2000,"max":3000},"scopeSelection":{"taskRefs":["task:actual"],"responsibilityRefs":[],"reservationRefs":[],"entityRefs":["entity:actual:linzhou"]}}
        }),
    );
    assert_eq!(result.unwrap()["finalStatus"], "committed");
    let plans = gateway.inputs("PLAN_STRATEGY");
    assert_eq!(plans.len(), 2);
    assert!(plans[0]["chapterNumber"].is_number());
    assert!(skill_ids(&plans[0]["craftGuidance"]).contains(&"S25".to_string()));
    assert_eq!(
        plans[1]["planFeedback"]["rejectedFor"],
        "B08_PLAN_ROLE_INVALID"
    );
}

#[test]
fn craft_v2_manual_quota_reset_lets_an_exhausted_chapter_be_retried() {
    use ai_novel_production_system_core::repositories::production::ProductionRepository;
    let gateway = Arc::new(CraftGateway::new(vec![good_plan()], &[900, 900, 2500]));
    let temp = tempfile::tempdir().unwrap();
    let state = KernelState::with_production_gateway(AppPaths::new(temp.path()), gateway.clone());
    let project_id = "p-craft-quota";
    let connection = state
        .manager
        .create(project_id, "Craft quota", NOW)
        .unwrap();
    let chapter_id = seed_chapter_and_gate(&connection, project_id);
    connection
        .execute(
            "UPDATE chapter_production_budgets SET hard_max_model_runs=3 WHERE project_id=?1 AND chapter_id=?2",
            [project_id, chapter_id.as_str()],
        )
        .unwrap();
    drop(connection);
    let start = |command: &str, retry_of: Option<&str>, revision: i64| {
        let mut payload = json!({"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","entityIds":["entity:actual:linzhou"]});
        if let Some(job_id) = retry_of {
            payload["retryOfJobId"] = json!(job_id);
        }
        execute_command_impl(
            &state,
            json!({
                "type":"production_start","commandId":format!("cmd:{command}"),"idempotencyKey":format!("key:{command}"),
                "projectId":project_id,"expectedRevision":revision,"requestedAt":NOW,"payload":payload
            }),
        )
    };
    assert!(start("craft:quota:first", None, 0).is_err());
    let connection = state.manager.open(project_id, "Craft quota", NOW).unwrap();
    assert_eq!(
        ProductionRepository::chapter_quota(&connection, project_id, &chapter_id).unwrap(),
        Some(json!({"used":3,"limit":3,"allowance":16}))
    );
    let center = ProductionRepository::center_projection(&connection, project_id).unwrap();
    assert_eq!(center["nextChapter"]["id"], chapter_id.as_str());
    assert_eq!(
        center["nextChapter"]["quota"],
        json!({"used":3,"limit":3,"allowance":16})
    );
    drop(connection);

    let revision = state.manager.overview(project_id).unwrap().1;
    execute_command_impl(&state, json!({
        "type":"production_reset_chapter_quota","commandId":"cmd:craft:quota:reset","idempotencyKey":"key:craft:quota:reset",
        "projectId":project_id,"expectedRevision":revision,"requestedAt":NOW,"payload":{"chapterId":chapter_id}
    }))
    .unwrap();
    let connection = state.manager.open(project_id, "Craft quota", NOW).unwrap();
    assert_eq!(
        ProductionRepository::chapter_quota(&connection, project_id, &chapter_id).unwrap(),
        Some(json!({"used":3,"limit":19,"allowance":16}))
    );
    let decisions: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM decisions WHERE project_id=?1 AND decision_type='CHAPTER_QUOTA_RESET'",
            [project_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(decisions, 1);
    let blocked_job: String = connection
        .query_row(
            "SELECT job_id FROM jobs WHERE project_id=?1 AND chapter_id=?2 ORDER BY created_at DESC, job_id DESC LIMIT 1",
            [project_id, chapter_id.as_str()],
            |row| row.get(0),
        )
        .unwrap();
    drop(connection);

    let revision = state.manager.overview(project_id).unwrap().1;
    let result = start("craft:quota:retry", Some(&blocked_job), revision).unwrap();
    assert_eq!(result["finalStatus"], "committed");
}

#[test]
fn craft_v2_writing_and_audit_use_their_step_models() {
    let gateway = Arc::new(CraftGateway::new(vec![good_plan()], &[2500]));
    let project_id = "p-craft-writer-model";
    let (_temp, state, _chapter_id, result) = produce(gateway, project_id);
    result.unwrap();
    let connection = state.manager.open(project_id, "Craft v2", NOW).unwrap();
    let models = |capability: &str| {
        connection
            .prepare("SELECT DISTINCT model FROM model_runs WHERE project_id=?1 AND capability=?2")
            .unwrap()
            .query_map([project_id, capability], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    assert_eq!(models("RENDER_CHAPTER"), vec!["writer-model"]);
    assert_eq!(models("AUDIT_EXTRACT"), vec!["audit-model"]);
    let plan_models = models("PLAN_STRATEGY");
    assert!(!plan_models.contains(&"writer-model".to_string()));
    assert!(!plan_models.contains(&"audit-model".to_string()));
}

#[test]
fn craft_v2_a_chapter_that_uses_exactly_its_run_limit_still_commits() {
    let gateway = Arc::new(CraftGateway::new(vec![good_plan()], &[2500]));
    let temp = tempfile::tempdir().unwrap();
    let state = KernelState::with_production_gateway(AppPaths::new(temp.path()), gateway);
    let project_id = "p-craft-exact-limit";
    let connection = state
        .manager
        .create(project_id, "Craft limit", NOW)
        .unwrap();
    let chapter_id = seed_chapter_and_gate(&connection, project_id);
    // Plan, the chapter, the prose review and the audit: four runs (a
    // chapter in range needs no adjustment, a clean review no rewrite).
    connection
        .execute(
            "UPDATE chapter_production_budgets SET hard_max_model_runs=4 WHERE project_id=?1",
            [project_id],
        )
        .unwrap();
    drop(connection);
    let result = execute_command_impl(
        &state,
        json!({
            "type":"production_start","commandId":"cmd:craft:exact","idempotencyKey":"key:craft:exact",
            "projectId":project_id,"expectedRevision":0,"requestedAt":NOW,
            "payload":{"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","skillsEnabled":false,"entityIds":["entity:actual:linzhou"]}
        }),
    );
    assert_eq!(result.unwrap()["finalStatus"], "committed");
}

#[test]
fn craft_v2_committed_prose_uses_chinese_punctuation() {
    let gateway = Arc::new(CraftGateway {
        punctuation_sample: true,
        ..CraftGateway::new(vec![good_plan()], &[2500])
    });
    let project_id = "p-craft-typography";
    let (_temp, state, chapter_id, result) = produce(gateway, project_id);
    result.unwrap();
    let connection = state.manager.open(project_id, "Craft v2", NOW).unwrap();
    let body: String = connection
        .query_row(
            "SELECT json_extract(p.payload_json,'$.body') FROM chapters c JOIN artifact_payloads p ON p.artifact_id=c.final_artifact_id AND p.version=c.final_version WHERE c.project_id=?1 AND c.chapter_id=?2",
            [project_id, chapter_id.as_str()],
            |row| row.get(0),
        )
        .unwrap();
    assert!(body.contains("备注：S．Y．已归档，好……"));
    assert!(!body.contains(':') && !body.contains(','));
}

#[test]
fn craft_v2_a_failed_audit_is_retried_on_the_same_saved_prose() {
    let gateway = Arc::new(CraftGateway {
        fail_first_audit: true,
        ..CraftGateway::new(vec![good_plan()], &[2500])
    });
    let project_id = "p-craft-retry-audit";
    let (_temp, state, chapter_id, result) = produce(gateway.clone(), project_id);
    assert!(result.unwrap_err().starts_with("P01_MODEL_OUTPUT_SPEC"));
    let connection = state.manager.open(project_id, "Craft v2", NOW).unwrap();
    let failed_job: String = connection
        .query_row(
            "SELECT job_id FROM jobs WHERE project_id=?1 AND status='FAILED'",
            [project_id],
            |row| row.get(0),
        )
        .unwrap();
    connection
        .execute(
            "UPDATE chapter_production_budgets SET hard_max_model_runs=20 WHERE project_id=?1",
            [project_id],
        )
        .unwrap();
    let revision = state.manager.overview(project_id).unwrap().1;
    drop(connection);
    execute_command_impl(&state, json!({
        "type":"production_start","commandId":"cmd:craft:retry-audit","idempotencyKey":"key:craft:retry-audit",
        "projectId":project_id,"expectedRevision":revision,"requestedAt":NOW,
        "payload":{"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","entityIds":["entity:actual:linzhou"],"retryOfJobId":failed_job}
    }))
    .unwrap();
    assert_eq!(gateway.inputs("RENDER_CHAPTER").len(), 1);
    let audits = gateway.inputs("AUDIT_EXTRACT");
    assert_eq!(audits.len(), 3);
    assert_eq!(audits[0]["body"], audits[2]["body"]);
}

#[test]
fn craft_v2_long_form_plan_with_too_short_a_horizon_is_replanned() {
    let temp = tempfile::tempdir().unwrap();
    // A real chapter 7 plan (2026-10-19) previewed two chapters where the
    // volume had room for 29.
    let mut short_horizon = good_plan();
    short_horizon["horizonPreview"] = json!([
        {"objective":"潜入外围","tentative":true},
        {"objective":"被迫交手","tentative":true}
    ]);
    let gateway = Arc::new(CraftGateway::new(vec![short_horizon, good_plan()], &[2500]));
    let state = KernelState::with_production_gateway(AppPaths::new(temp.path()), gateway.clone());
    let project_id = "p-craft-long-horizon";
    let connection = state.manager.create(project_id, "Craft long", NOW).unwrap();
    let chapter_id = seed_chapter_and_gate_long_form(&connection, project_id);
    let volume_id =
        StableIdentityFactory::from_command(StableIdKind::Volume, "b08-volume").unwrap();
    connection
        .execute(
            "UPDATE volumes SET chapter_end=10 WHERE project_id=?1 AND volume_id=?2",
            libsql_rusqlite::params![project_id, volume_id],
        )
        .unwrap();
    drop(connection);
    let result = execute_command_impl(
        &state,
        json!({
            "type":"planning_compile_chapter_plan","commandId":"cmd:craft:long-horizon","idempotencyKey":"key:craft:long-horizon",
            "projectId":project_id,"expectedRevision":0,"requestedAt":NOW,
            "payload":{"chapterId":chapter_id,"chapterLengthRange":{"min":2000,"max":3000},"scopeSelection":{"taskRefs":["task:actual"],"responsibilityRefs":[],"reservationRefs":[],"entityRefs":["entity:actual:linzhou"]}}
        }),
    );
    assert_eq!(result.unwrap()["finalStatus"], "committed");
    let plans = gateway.inputs("PLAN_STRATEGY");
    assert_eq!(plans.len(), 2);
    assert_eq!(
        plans[1]["planFeedback"]["rejectedFor"],
        "ROLLING_HORIZON_CAPACITY_INVALID"
    );
}

#[test]
fn craft_v2_receipt_records_the_skills_each_step_received() {
    let gateway = Arc::new(CraftGateway::new(vec![good_plan()], &[2500]));
    let project_id = "p-craft-skill-receipt";
    let (_temp, state, _chapter_id, result) = produce(gateway.clone(), project_id);
    result.unwrap();
    let receipt = receipt_craft(&state, project_id);
    let ids = |value: &Value| {
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|id| id.as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ids(&receipt["chapterPlan"]),
        skill_ids(&gateway.inputs("PLAN_STRATEGY")[0]["craftGuidance"])
    );
    assert_eq!(
        ids(&receipt["render"]),
        skill_ids(&gateway.inputs("RENDER_CHAPTER")[0]["craftGuidance"])
    );
    assert_eq!(receipt["skillsVersion"], "2.0.0");
}

fn committed_body(state: &KernelState, project_id: &str) -> String {
    state
        .manager
        .open(project_id, "Craft v2", NOW)
        .unwrap()
        .query_row(
            "SELECT json_extract(p.payload_json,'$.body') FROM chapters c JOIN artifact_payloads p ON p.artifact_id=c.final_artifact_id AND p.version=c.final_version WHERE c.project_id=?1",
            [project_id],
            |row| row.get(0),
        )
        .unwrap()
}

fn receipt_craft(state: &KernelState, project_id: &str) -> Value {
    let raw: String = state
        .manager
        .open(project_id, "Craft v2", NOW)
        .unwrap()
        .query_row(
            "SELECT json_extract(p.payload_json,'$.craftSkills') FROM artifacts a JOIN artifact_payloads p ON p.artifact_id=a.artifact_id AND p.version=a.version WHERE a.project_id=?1 AND a.artifact_type='ProductionReceipt'",
            [project_id],
            |row| row.get(0),
        )
        .unwrap();
    serde_json::from_str(&raw).unwrap()
}

#[test]
fn craft_v2_review_findings_are_rewritten_in_place_with_the_rewrite_skills() {
    let gateway = Arc::new(CraftGateway {
        rewrite_ending: Some("他收好钥匙，转身离开。".into()),
        ..CraftGateway::new(vec![good_plan()], &[2500])
    });
    let project_id = "p-craft-review";
    let (_temp, state, _chapter_id, result) = produce(gateway.clone(), project_id);
    result.unwrap();
    let reviews = gateway.inputs("REVIEW_CHAPTER");
    assert_eq!(reviews.len(), 1);
    assert_eq!(reviews[0]["craftGuidance"]["stage"], "review");
    assert!(skill_ids(&reviews[0]["craftGuidance"]).contains(&"S37".to_string()));
    assert!(reviews[0]["findingCodes"]
        .as_array()
        .unwrap()
        .contains(&json!("prose_wordy")));
    let rewrites = gateway.inputs("REWRITE_PASSAGES");
    assert_eq!(rewrites.len(), 1);
    let rewrite_skills = skill_ids(&rewrites[0]["craftGuidance"]);
    for expected in ["S40", "S46", "S32"] {
        assert!(
            rewrite_skills.contains(&expected.to_string()),
            "{rewrite_skills:?}"
        );
    }
    // The audit reads the rewritten chapter, which is what commits.
    let audited = gateway.inputs("AUDIT_EXTRACT")[0]["body"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(audited.ends_with("他收好钥匙，转身离开。"));
    assert_eq!(committed_body(&state, project_id), audited);
    let craft = receipt_craft(&state, project_id);
    assert!(craft["review"].as_array().unwrap().contains(&json!("S37")));
    assert!(craft["rewrite"].as_array().unwrap().contains(&json!("S32")));
    assert_eq!(craft["proseReview"]["editsApplied"], 1);
}

#[test]
fn craft_v2_a_chapter_without_review_findings_is_not_rewritten() {
    let gateway = Arc::new(CraftGateway::new(vec![good_plan()], &[2500]));
    let project_id = "p-craft-review-clean";
    let (_temp, state, _chapter_id, result) = produce(gateway.clone(), project_id);
    result.unwrap();
    assert_eq!(gateway.inputs("REVIEW_CHAPTER").len(), 1);
    assert!(gateway.inputs("REWRITE_PASSAGES").is_empty());
    assert_eq!(
        receipt_craft(&state, project_id)["proseReview"]["findings"],
        0
    );
}

#[test]
fn craft_v2_a_rewrite_that_leaves_the_length_range_is_discarded() {
    let gateway = Arc::new(CraftGateway {
        rewrite_ending: Some("长".repeat(2000)),
        ..CraftGateway::new(vec![good_plan()], &[2500])
    });
    let project_id = "p-craft-review-long";
    let (_temp, state, _chapter_id, result) = produce(gateway.clone(), project_id);
    result.unwrap();
    assert_eq!(gateway.inputs("REWRITE_PASSAGES").len(), 1);
    assert!(!committed_body(&state, project_id).contains("长长长"));
    let craft = receipt_craft(&state, project_id);
    assert_eq!(craft["proseReview"]["editsApplied"], 0);
    assert_eq!(craft["proseReview"]["discarded"], "LENGTH_OUT_OF_RANGE");
}

#[test]
fn craft_v2_a_phrase_that_survives_the_rewrites_does_not_reach_audit() {
    // The chapter uses the image three times, as a real code label did
    // on 2026-10-19.
    let gateway = Arc::new(CraftGateway {
        motifs: vec![3],
        ..CraftGateway::new(vec![good_plan()], &[2500])
    });
    let project_id = "p-craft-review-repeat";
    let (_temp, state, chapter_id, result) = produce(gateway.clone(), project_id);
    assert!(result
        .unwrap_err()
        .starts_with("B08_RENDER_SIGNING_REPETITION"));
    let rewrites = gateway.inputs("REWRITE_PASSAGES");
    // RP-1: the fixture rewrite leaves the repeat, so the repeat alone is
    // rewritten once more. The third pass is the in-chapter copied-sentence
    // check: the same image appears three times, so the duplicate is handed
    // to its own rewrite after the phrase passes.
    assert_eq!(rewrites.len(), 3);
    for rewrite in &rewrites[..2] {
        assert!(rewrite["repeatedPhrases"][0]
            .as_str()
            .unwrap()
            .contains("蓝莓籽"));
    }
    assert!(rewrites[1]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .all(|finding| finding["code"] == "word_repetition"));
    assert!(rewrites[2]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .all(|finding| finding["code"] == "copied_sentence"));
    assert!(gateway.inputs("AUDIT_EXTRACT").is_empty());
    let handle = state.manager.open(project_id, "", NOW).unwrap();
    let persisted: (String, Option<String>) = handle
        .query_row(
            "SELECT c.status, json_extract(k.boundary_json,'$.body') FROM chapters c
         JOIN jobs j ON j.chapter_id=c.chapter_id JOIN job_checkpoints k USING(job_id)
         WHERE c.chapter_id=?1 AND k.stage='RENDER'",
            [&chapter_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(persisted.0, "PLANNED");
    assert!(persisted
        .1
        .as_deref()
        .is_some_and(|body| body.matches(MOTIF).count() == 3));
}

#[test]
fn craft_v2_a_repeat_that_would_fail_signing_is_the_first_rewrite_finding() {
    // Real run 2026-10-25: the rewrite applies at most eight edits and the
    // repeat came after eight other findings. It leads the review's too.
    let gateway = Arc::new(CraftGateway {
        motifs: vec![3],
        inject: vec!["他喉结滚动。她没说话。他的喉结又动了一下。门外喉结般的石钮微响。".into()],
        // A review finding, with a rewrite the length check discards.
        rewrite_ending: Some("长".repeat(2000)),
        ..CraftGateway::new(vec![good_plan()], &[2500])
    });
    let project_id = "p-craft-repeat-first";
    let (_temp, _state, _chapter_id, result) = produce(gateway.clone(), project_id);
    assert!(result
        .unwrap_err()
        .starts_with("B08_RENDER_SIGNING_REPETITION"));
    let findings = gateway.inputs("REWRITE_PASSAGES")[0]["findings"].clone();
    let findings = findings.as_array().unwrap();
    assert!(findings.len() > 1, "{findings:?}");
    assert!(
        findings[0]["quote"].as_str().unwrap().contains("蓝莓籽"),
        "{findings:?}"
    );
}

#[test]
fn craft_v2_rule_findings_go_to_the_rewrite_with_the_review() {
    let gateway = Arc::new(CraftGateway {
        // One MEDIUM repetition finding is reported to the rewrite and leaves
        // the repetition dimension at 80 (pass); with two or more the hold
        // reports B08_QUALITY_NOT_PASS instead (RV-01).
        inject: vec!["他喉结滚动。她没说话。他的喉结又动了一下。门外石钮微响。".into()],
        ..CraftGateway::new(vec![good_plan()], &[2500])
    });
    let project_id = "p-craft-rule-findings";
    let (_temp, state, _chapter_id, result) = produce(gateway.clone(), project_id);
    result.unwrap();
    let rewrites = gateway.inputs("REWRITE_PASSAGES");
    assert_eq!(rewrites.len(), 1);
    let findings = rewrites[0]["findings"].as_array().unwrap();
    assert!(findings
        .iter()
        .any(|finding| finding["code"] == "word_repetition" && finding["source"] == "rule"));
    let review = &receipt_craft(&state, project_id)["proseReview"];
    assert!(review["ruleCodes"]
        .as_array()
        .unwrap()
        .contains(&json!("word_repetition")));
}

#[test]
fn rv01_remaining_medium_repetition_holds_through_the_quality_gate() {
    // Two or more remaining MEDIUM repetition findings drop the repetition
    // dimension below 70; the production path must forward them so the gate
    // can hold instead of leaving the dimension permanently at 100.
    let gateway = Arc::new(CraftGateway {
        inject: vec!["他喉结滚动。她没说话。他的喉结又动了一下。门外喉结般的石钮微响。".into()],
        ..CraftGateway::new(vec![good_plan()], &[2500])
    });
    let (_temp, _state, _chapter_id, result) = produce(gateway.clone(), "p-rv01-repetition-hold");
    let error = result.unwrap_err();
    assert!(
        error.starts_with("B08_QUALITY_NOT_PASS"),
        "unexpected error: {error}"
    );
}

#[test]
fn owner_20261227_strict_policy_holds_a_weak_ending_and_keeps_a_readable_report() {
    let gateway = Arc::new(CraftGateway {
        ending: Some("他终于明白，这一切都是注定。"),
        ..CraftGateway::new(vec![good_plan()], &[2500])
    });
    let project_id = "p-craft-strict-quality";
    let (_temp, state, chapter_id, result) = produce_with_policy(gateway, project_id, "strict");
    let error = result.unwrap_err();
    assert!(error.starts_with("B08_QUALITY_NOT_PASS:"), "{error}");
    let center = ai_novel_production_system_core::commands::query_production_center_impl(
        &state,
        json!({"projectId":project_id}),
    )
    .unwrap();
    let held = &center["heldDraft"];
    assert_eq!(held["review"], "qualityReview");
    let report = &held["qualityReport"];
    assert_eq!(report["qualityPolicy"], "strict");
    assert_eq!(report["verdict"], "REVIEW");
    assert_eq!(report["policy"]["softGate"], "HOLD");
    let soft_reason = report["verdictReasons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|reason| reason["code"] == "SOFT_WEAK_ENDING_HOOK")
        .expect("weak ending hook reason");
    assert_eq!(soft_reason["blocking"], true);
    assert!(soft_reason["evidence"]
        .as_str()
        .unwrap()
        .contains("结尾钩子偏弱"));
    let findings = report["findings"].as_array().unwrap();
    assert!(findings
        .iter()
        .any(|finding| finding["findingId"] == "quality:ending_hook"
            && finding["blocking"] == true
            && finding["policyAction"] == "HOLD"));
    assert!(held["findings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|finding| finding["problem"]
            .as_str()
            .is_some_and(|problem| problem.contains("结尾停在"))));
    let connection = state.manager.open(project_id, "Craft v2", NOW).unwrap();
    let committed = connection
        .query_row(
            "SELECT COUNT(*) FROM artifacts WHERE project_id=?1 AND artifact_type='FinalChapter' AND scope_key=?2",
            libsql_rusqlite::params![project_id, json!({"chapterId":chapter_id}).to_string()],
            |row| row.get::<_, i64>(0),
        )
        .unwrap();
    assert_eq!(committed, 0);
}

#[test]
fn quality_retry_carries_the_held_report_as_output_feedback() {
    let gateway = Arc::new(CraftGateway {
        ending: Some("他终于明白，这一切都是注定。"),
        ..CraftGateway::new(vec![good_plan()], &[2500])
    });
    let project_id = "p-craft-quality-feedback";
    let (_temp, state, chapter_id, result) =
        produce_with_policy(gateway.clone(), project_id, "strict");
    let error = result.unwrap_err();
    assert!(error.starts_with("B08_QUALITY_NOT_PASS:"), "{error}");
    let connection = state.manager.open(project_id, "Craft v2", NOW).unwrap();
    let held_job: String = connection
        .query_row(
            "SELECT job_id FROM jobs WHERE project_id=?1 ORDER BY rowid DESC LIMIT 1",
            [project_id],
            |row| row.get(0),
        )
        .unwrap();
    connection
        .execute(
            "UPDATE chapter_production_budgets SET hard_max_model_runs=20 WHERE project_id=?1",
            [project_id],
        )
        .unwrap();
    let revision = state.manager.overview(project_id).unwrap().1;
    drop(connection);
    let retry = execute_command_impl(
        &state,
        json!({
            "type":"production_start","commandId":"cmd:craft:quality-retry",
            "idempotencyKey":"key:craft:quality-retry","projectId":project_id,
            "expectedRevision":revision,"requestedAt":NOW,
            "payload":{"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","entityIds":["entity:actual:linzhou"],"retryOfJobId":held_job}
        }),
    );
    assert!(retry.is_err(), "same fixture draft still fails strict quality");
    let renders = gateway.inputs("RENDER_CHAPTER");
    assert_eq!(renders.len(), 2);
    let feedback = &renders[1]["outputFeedback"];
    assert!(
        feedback["rejectedFor"]
            .as_str()
            .is_some_and(|code| code.starts_with("B08_QUALITY_NOT_PASS:")),
        "{feedback}"
    );
    assert!(
        feedback["verdictReasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason["code"] == "SOFT_WEAK_ENDING_HOOK"),
        "{feedback}"
    );
    assert_eq!(feedback["endingHook"]["status"], "weak", "{feedback}");
    assert!(feedback["styleNotes"].is_array(), "{feedback}");
}

#[test]
fn craft_v2_production_no_longer_runs_the_v12_enrichment_quality_report_or_s40_repair() {
    // Owner decision (2026-10-24): v1.2 is retired from chapter writing.
    let gateway = Arc::new(CraftGateway::new(vec![good_plan()], &[2500]));
    let project_id = "p-craft-no-v12";
    let (_temp, state, _chapter_id, result) = produce(gateway.clone(), project_id);
    result.unwrap();
    assert!(gateway.inputs("REPAIR_CANDIDATE").is_empty());
    let connection = state.manager.open(project_id, "Craft v2", NOW).unwrap();
    let count = |sql: &str| -> i64 {
        connection
            .query_row(sql, [project_id], |row| row.get(0))
            .unwrap()
    };
    // Batch 44: the v1.2 enrichment and its taste profile stay retired; the
    // chapter quality report is now produced by the deterministic measurement.
    assert_eq!(
        count("SELECT COUNT(*) FROM artifacts WHERE project_id=?1 AND artifact_type='NarrativeTasteProfile'"),
        0
    );
    assert_eq!(
        count("SELECT COUNT(*) FROM artifacts WHERE project_id=?1 AND artifact_type='NarrativeQualityReport'"),
        1
    );
    assert_eq!(
        count("SELECT COUNT(*) FROM artifacts a JOIN artifact_payloads p ON p.artifact_id=a.artifact_id AND p.version=a.version WHERE a.project_id=?1 AND a.artifact_type='ChapterCandidate' AND json_extract(p.payload_json,'$.creativeEnrichment') IS NOT NULL"),
        0
    );
}
