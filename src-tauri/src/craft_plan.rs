//! CRAFT v3 chapter plans (`chapter-plan.r2`, CRAFT_V3_DESIGN §4.2–4.3): the
//! deterministic plan checks, the creation ledger rebuilt from earlier
//! chapters' plans, and which skill bound which plan decision.

use crate::craft_setup::QUOTE_MARKS;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The planner capability of CRAFT v3 chapters (`chapter-plan.r2`).
pub const PLAN_CHAPTER_CRAFT: &str = "PLAN_CHAPTER_CRAFT";

/// The error prefix of a plan rejected by these checks; the planner gets the
/// problems and up to two more tries (see `chapter_craft::plan_feedback`).
pub const PLAN_CRAFT_ERROR: &str = "B08_PLAN_CRAFT";
/// Batch 43: the error prefix of a plan whose story spine, hook debt or
/// conflict is broken. The planner still gets the problems and the usual
/// replans, but the last lenient pass must not write the chapter anyway:
/// these are the defects that leave a book unreadable ten chapters later.
pub const PLAN_STRUCTURE_ERROR: &str = "B08_PLAN_STRUCTURE";
/// Batch 43: marks one problem inside a plan error whose whole error is
/// structural. `craft_result` moves the marked problems under
/// `PLAN_STRUCTURE_ERROR`; the marker itself is stripped from the message.
pub(crate) const STRUCTURAL_MARK: &str = "【硬】";
const MIN_DECISION_CHARS: usize = 6;
/// How many recent endings and losses the planner is shown; the checks
/// still compare against the whole ledger.
const PROMPT_LEDGER_RECENT: usize = 10;
/// Plan decisions each planning skill is bound to (CRAFT_V3_DESIGN §4.2).
const SKILL_FIELDS: &[(&str, &[&str])] = &[
    ("S10", &["endHook", "readerQuestions"]),
    ("S11", &["people"]),
    ("S13", &["protagonistWin", "bigTurn"]),
    ("S14", &["endHook"]),
    ("S20", &["situationChange", "newLosses"]),
    ("S21", &["bigTurn", "smallDiscovery"]),
    ("S22", &["smallDiscovery", "readerQuestions"]),
    ("S24", &["protagonistWin"]),
    ("S04", &["people"]),
    ("S05", &["people"]),
    ("S28", &["conflicts"]),
    ("S29", &["emotionalBeat"]),
    ("S47", &["warmth"]),
];

/// The plan's scene shape, as chapter-plan-r2 states it: the checks report
/// a plan off it and the last lenient pass fits a plan to it.
/// LD-5 (owner decision 2026-11-01): bounds only; how many scenes a chapter
/// has follows from what it has to do. Round 10 (owner decision
/// 2026-11-26): a scene is one event (a contest, a quarrel, an accident
/// dealt with), so a chapter has at most three events.
pub(crate) const SCENE_COUNT: std::ops::RangeInclusive<usize> = 1..=3;
/// LD-6: one person alone is a scene too (a search, a flight, reasoning).
pub(crate) const MIN_SCENE_PEOPLE: usize = 1;
/// Round 10: the plan is a direction, not an outline. A scene names its one
/// event; the writer decides the actions (real run round 10: four or five
/// listed actions a scene were written out to 3,000 characters and cut).
pub(crate) const SCENE_EVENTS: std::ops::RangeInclusive<usize> = 1..=1;
/// Round 10: the most characters an event or the ending is stated in; a
/// longer one is prose the writer would copy.
const DIRECTION_CHARS: usize = 50;
/// Round 13 (owner decision 2026-11-27): the most characters the chapter
/// goal is stated in (real run round 12: goals of 80-120 characters
/// scripted the place, the tool and what each step proves).
const GOAL_CHARS: usize = 40;
/// Batch 74: how long a scene's landmark action is: long enough to be a real
/// action, short enough that the prose can reuse it word for word. Owner
/// decision 2026-12-14: no longer enforced—the model judges landing on the
/// prose—but kept for the rule to restore if that judgment proves too loose.
#[allow(dead_code)]
const LANDMARK_CHARS: std::ops::RangeInclusive<usize> = 6..=24;
/// Round 13 remaining defect: how many telling pairs the shorter device use
/// must have before a near match counts, and how many in ten of them the
/// other must share. A changed prop (麻绳→木箱) still shares most pairs.
const DEVICE_USE_PAIRS: usize = 4;
const DEVICE_USE_TENTHS: usize = 6;

/// Whether `planned` uses the device much as `earlier` did: the same words,
/// or most of the same telling pairs. Comparing the words alone let a plan
/// change one prop and pass as a new use.
fn device_use_repeats(earlier: &str, planned: &str) -> bool {
    if earlier == planned {
        return true;
    }
    let earlier = crate::chapter_craft::telling_pairs(earlier);
    let planned = crate::chapter_craft::telling_pairs(planned);
    earlier.len().min(planned.len()) >= DEVICE_USE_PAIRS
        && crate::chapter_craft::pairs_overlap(&earlier, &planned, DEVICE_USE_TENTHS)
}

/// What is wrong with the device a plan uses, against the earlier uses.
fn device_problems(planned: &Value, ledger: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let device = text(&planned["name"]);
    let earlier_uses = ledger["devices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| text(&item["name"]) == device)
        .collect::<Vec<_>>();
    let used_before = !earlier_uses.is_empty();
    match text(&planned["status"]) {
        "NEW" if used_before => problems.push(format!(
            "异常手法「{device}」之前已经用过，标为新手法不对；要么换新手法，要么写清楚怎么升级"
        )),
        "ESCALATED" if !used_before => {
            problems.push(format!("异常手法「{device}」之前没用过，不能标为升级"))
        }
        "NEW" | "ESCALATED" => {}
        _ => problems.push("异常手法的 status 只能是 NEW 或 ESCALATED".into()),
    }
    if earlier_uses
        .iter()
        .any(|item| device_use_repeats(text(&item["howUsed"]), text(&planned["howUsed"])))
    {
        problems.push(format!(
            "异常手法「{device}」的用法和之前几乎一样，需要新的变化"
        ));
    }
    problems
}

/// Batch 43: a hook the plan names in closedLoopIds is paid off. If the model
/// also left it in openLoops, the closure wins and the stale open entry
/// leaves, so a correct plan is not rejected for saying both.
pub fn drop_closed_loops(plan: &mut Value) {
    let Some(craft) = plan.get_mut("craft").and_then(Value::as_object_mut) else {
        return;
    };
    let closed = craft
        .get("closedLoopIds")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|id| id.as_str().map(ToOwned::to_owned))
        .collect::<BTreeSet<String>>();
    if closed.is_empty() {
        return;
    }
    if let Some(loops) = craft.get_mut("openLoops").and_then(Value::as_array_mut) {
        loops.retain(|item| !item["id"].as_str().is_some_and(|id| closed.contains(id)));
    }
}

/// LD-6: a beat the model sent empty (blank text, null, an empty list or
/// an object of blanks) was not chosen, so it leaves the plan.
pub fn drop_unchosen_beats(plan: &mut Value) {
    fn blank(value: &Value) -> bool {
        match value {
            Value::Null => true,
            Value::String(text) => text.trim().is_empty(),
            Value::Array(items) => items.iter().all(blank),
            Value::Object(fields) => fields.values().all(blank),
            _ => false,
        }
    }
    if let Some(craft) = plan.get_mut("craft").and_then(Value::as_object_mut) {
        craft.retain(|beat, value| !(CHOSEN_BEATS.contains(&beat.as_str()) && blank(value)));
    }
}

/// LD-6 (owner decision 2026-11-01): the beats a plan chooses for its
/// chapter as it needs them; situationChange, scenes and endHook every
/// chapter has.
const CHOSEN_BEATS: [&str; 8] = [
    "bigTurn",
    "smallDiscovery",
    "protagonistWin",
    "protagonistChange",
    "device",
    "warmth",
    "emotionalBeat",
    "newLosses",
];

/// QC-1.2: what marks chapter 1's opening pressure in its first scene.
pub(crate) const OPENING_THREAT_MARK: &str = "开篇压力：";
/// QC-1.2: what marks the pressure's deadline and how the opening shows it.
pub(crate) const THREAT_DEADLINE: &str = "时限：";
pub(crate) const THREAT_ON_PAGE: &str = "呈现方式：";
/// Batch 36: plans written before the neutral wording still parse.
pub(crate) const LEGACY_OPENING_THREAT_MARK: &str = "迫近的威胁：";
pub(crate) const LEGACY_THREAT_DEADLINE: &str = "期限：";
pub(crate) const LEGACY_THREAT_ON_PAGE: &str = "开头写法：";
/// QC-1.2: within how many characters chapter 1 shows its threat (the
/// writer's prompt says 600 too).
pub(crate) const OPENING_THREAT_WITHIN: usize = 600;

/// QC-1 (acceptance 2026-10-26, fourth run: a scene without its
/// readerQuestion failed the plan contract): the text fields the plan
/// contract requires besides those `plan_problems` judges for substance,
/// each as `(pointer, what it is)`, scene and person fields included.
fn required_plan_texts(plan: &Value) -> Vec<(String, String)> {
    let mut fields = vec![(
        "/chapterGoal".to_string(),
        "本章目标（chapterGoal）".to_string(),
    )];
    if plan["craft"].get("device").is_some() {
        fields.push((
            "/craft/device/name".into(),
            "异常手法的名字（device.name）".into(),
        ));
    }
    for (index, scene) in scenes(&plan["craft"]).iter().enumerate() {
        let at = |field: &str| format!("/craft/scenes/{index}/{field}");
        let number = index + 1;
        fields.push((at("place"), format!("第 {number} 场的地点")));
        fields.push((at("conflict"), format!("第 {number} 场的冲突")));
        fields.push((
            at("readerQuestion"),
            format!("第 {number} 场留给读者的问题"),
        ));
        for (person_index, person) in scene["people"].as_array().into_iter().flatten().enumerate() {
            let name = text(&person["name"]);
            let who = if name.is_empty() {
                "一个人物".to_string()
            } else {
                format!("人物「{name}」")
            };
            for (field, label) in [
                ("name", "名字"),
                ("wants", "想要的"),
                ("hides", "隐瞒的"),
                ("whyHere", "在场理由"),
            ] {
                fields.push((
                    at(&format!("people/{person_index}/{field}")),
                    format!("第 {number} 场{who}的{label}"),
                ));
            }
        }
    }
    fields
}

/// Whether the plan's text at `pointer` is missing or empty.
fn blank(plan: &Value, pointer: &str) -> bool {
    plan.pointer(pointer).map(text).unwrap_or("").is_empty()
}

/// The required plan fields the planner left out or empty, as problems.
fn missing_plan_fields(plan: &Value) -> Vec<String> {
    required_plan_texts(plan)
        .into_iter()
        .filter(|(pointer, _)| blank(plan, pointer))
        .map(|(_, label)| format!("{label}没写"))
        .collect()
}

/// QC-1: the last lenient pass fills what the planner left out, so the
/// plan keeps its contract; returns what it filled, for the plan reminder.
pub(crate) fn complete_plan_fields(plan: &mut Value) -> Vec<String> {
    // Only an r2 plan has craft decisions to complete; indexing an r1 plan
    // mutably would add a `craft: null` its contract refuses.
    if !plan.get("craft").is_some_and(Value::is_object) {
        return Vec::new();
    }
    let mut filled = Vec::new();
    for (pointer, label) in required_plan_texts(plan) {
        if !blank(plan, &pointer) {
            continue;
        }
        let (parent, field) = pointer.rsplit_once('/').expect("a pointer has a parent");
        let fallback = match field {
            "chapterGoal" => match text(&plan["craft"]["bigTurn"]) {
                "" => text(&plan["craft"]["situationChange"]["after"]),
                turn => turn,
            },
            "readerQuestion" => text(&plan["craft"]["endHook"]),
            _ => "",
        };
        let value = Some(fallback)
            .filter(|fallback| !fallback.is_empty())
            .unwrap_or("（规划未写明）")
            .to_owned();
        if let Some(object) = plan.pointer_mut(parent).and_then(Value::as_object_mut) {
            object.insert(field.to_string(), json!(value));
            filled.push(label);
        }
    }
    filled
}

/// Words that make a deadline a point in story time on their own.
const DEADLINE_WORDS: [&str; 16] = [
    "今晚", "今天", "今夜", "明天", "明早", "明晚", "后天", "天亮", "天黑", "午夜", "凌晨", "黄昏",
    "月底", "周末", "日落", "日出",
];

/// Whether `deadline` names a point in story time: a number of days, hours
/// or the like (三天后, 十二点前, 两小时内) or a word such as 今晚.
fn names_a_time(deadline: &str) -> bool {
    let chars = deadline.chars().collect::<Vec<_>>();
    chars.windows(2).any(|pair| {
        crate::chapter_craft::is_numeral(pair[0]) && "天日时点分秒周月年刻小个".contains(pair[1])
    }) || DEADLINE_WORDS.iter().any(|word| deadline.contains(word))
}

/// Whether an `openingThreat` carries all three parts the chapter-1 check
/// needs: an event about the protagonist, a story-time deadline and how the
/// opening shows it. Shared by folding and by carrying a good threat across
/// replan rounds, so a complete one the planner already wrote is not lost.
pub(crate) fn opening_threat_complete(threat: &Value) -> bool {
    let event = match text(&threat["event"]) {
        "" => text(&threat["danger"]),
        event => event,
    };
    event.chars().count() >= MIN_DECISION_CHARS
        && text(&threat["onPage"]).chars().count() >= MIN_DECISION_CHARS
        && names_a_time(text(&threat["deadline"]))
}

/// The plan's raw `openingThreat`, whether the planner put it at the plan root
/// or (batch 17) nested under `craft`.
pub(crate) fn plan_opening_threat(plan: &Value) -> Option<&Value> {
    plan.get("openingThreat")
        .filter(|value| !value.is_null())
        .or_else(|| {
            plan.get("craft")
                .and_then(|craft| craft.get("openingThreat"))
                .filter(|value| !value.is_null())
        })
}

/// QC-1.2 (owner decision 2026-10-26; fifth acceptance run: a threat that
/// was a state, "失去现实存在感", never reached the page): the planner's
/// `openingThreat` for chapter 1 is what happens to the protagonist
/// (`event`, or `danger` in earlier plans), by when (`deadline`, a point in
/// story time) and how the opening shows it (`onPage`: a notice, a call,
/// someone saying it). It joins the first scene's conflict, where the
/// writer reads it, so the plan keeps its contract; a threat missing any of
/// the three is left out, so the check sends the plan back for it.
pub fn fold_opening_threat(plan: &mut Value) {
    // Batch 17 acceptance: the planner sometimes nests `openingThreat` under
    // `craft` instead of the plan root, and the contract rejected the plan
    // twice for an unexpected property. Read it from either place.
    let Some(threat) = plan.as_object_mut().and_then(|object| {
        object.remove("openingThreat").or_else(|| {
            object
                .get_mut("craft")
                .and_then(Value::as_object_mut)
                .and_then(|craft| craft.remove("openingThreat"))
        })
    }) else {
        return;
    };
    let event = match text(&threat["event"]) {
        "" => text(&threat["danger"]),
        event => event,
    };
    if !opening_threat_complete(&threat) {
        return;
    }
    let (deadline, on_page) = (text(&threat["deadline"]), text(&threat["onPage"]));
    if let Some(conflict) = plan.pointer_mut("/craft/scenes/0/conflict") {
        let line = format!(
            "{OPENING_THREAT_MARK}{event}（{THREAT_DEADLINE}{deadline}；{THREAT_ON_PAGE}{on_page}）"
        );
        *conflict = json!(match text(conflict) {
            "" => line,
            before => format!("{before}；{line}"),
        });
    }
}

pub(crate) fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("").trim()
}

/// How many events a planned scene has.
pub(crate) fn event_count(scene: &Value) -> usize {
    scene["events"].as_array().map_or(0, Vec::len)
}

pub(crate) fn scenes(craft: &Value) -> &[Value] {
    craft["scenes"].as_array().map(Vec::as_slice).unwrap_or(&[])
}

pub(crate) fn scene_people(craft: &Value) -> impl Iterator<Item = &Value> {
    scenes(craft)
        .iter()
        .flat_map(|scene| scene["people"].as_array().into_iter().flatten())
}

/// The beats `craft` chose, in `CHOSEN_BEATS` order.
fn chosen_beats(craft: &Value) -> Vec<&'static str> {
    CHOSEN_BEATS
        .into_iter()
        .filter(|beat| craft.get(*beat).is_some())
        .collect()
}

/// The events a plan's scenes name, in order.
pub(crate) fn scene_events(craft: &Value) -> impl Iterator<Item = &str> {
    scenes(craft)
        .iter()
        .filter_map(|scene| scene["events"].as_array())
        .flatten()
        .filter_map(Value::as_str)
}

/// WM-G8: a planned scene event that restates one the work already recorded,
/// as a reminder for the planner (never a hard block: the plan may continue
/// with it and the reminder is committed). It stays conservative: the
/// planned sentence must share at least four telling pairs with the recorded
/// event and add fewer than three pairs of its own, so the same subject with
/// a new consequence is not flagged.
fn repeated_event_reminders(timeline: &[Value], plan: &Value) -> Vec<String> {
    const SAME_EVENT_PAIRS: usize = 4;
    const NEW_PAIRS: usize = 3;
    let mut reminders = Vec::new();
    for event in timeline {
        let outcome = text(&event["outcome"]);
        let recorded =
            crate::chapter_craft::telling_pairs(&format!("{}{}", text(&event["subject"]), outcome));
        if recorded.len() < SAME_EVENT_PAIRS {
            continue;
        }
        for planned in scene_events(&plan["craft"]) {
            let pairs = crate::chapter_craft::telling_pairs(planned);
            if pairs.intersection(&recorded).count() >= SAME_EVENT_PAIRS
                && pairs.difference(&recorded).count() < NEW_PAIRS
            {
                let reminder = format!(
                    "计划事件「{planned}」和第{}章已发生的「{outcome}」几乎是同一件事：若本章没有新的后果，改写这一段，别让同一事件再发生一次",
                    event["chapterNo"]
                );
                if !reminders.contains(&reminder) {
                    reminders.push(reminder);
                }
                break;
            }
        }
        if reminders.len() >= 2 {
            break;
        }
    }
    reminders
}

/// Round 13: whether a plan problem says the plan repeats an earlier
/// chapter (a device used the same way, an event done again, a goal or
/// ending like a recent one). Left on the last round, these reach the writer.
pub fn is_repetition_problem(problem: &str) -> bool {
    problem.contains("几乎一样")
        || problem.contains(REDONE_LIKE)
        || is_repeated_goal(problem)
        || (problem.starts_with(HOOK_LIKE) && problem.contains("太接近"))
}

/// The creation ledger (CRAFT_V3_DESIGN §4.3): what the committed chapters
/// already used, rebuilt from their r2 plans in chapter order.
/// `prior` holds `(chapter_no, craft)` pairs; r1 chapters have no craft and
/// are simply absent. Only story-bible people count as introduced: walk-ons
/// stay in their scene.
pub fn creation_ledger(prior: &[(i64, Value)], bible: &Value) -> Value {
    let bible_people = bible_people(bible);
    let mut devices = Vec::new();
    let mut endings = Vec::new();
    let mut spines = Vec::new();
    let mut open_loops = Value::Null;
    let mut last_signature = Value::Null;
    let mut people = BTreeSet::new();
    let mut losses = Vec::new();
    let mut last_places = Vec::new();
    let mut place_chapters = BTreeMap::<String, BTreeSet<i64>>::new();
    let mut shapes = Vec::new();
    for (chapter, craft) in prior {
        shapes.push(json!({"chapter":chapter,
            "beats":chosen_beats(craft),
            "scenes":scenes(craft).len()}));
        if craft.get("device").is_some() {
            devices.push(json!({"chapter":chapter,"name":text(&craft["device"]["name"]),"howUsed":text(&craft["device"]["howUsed"])}));
        }
        // Batch 26: the committed prose's canon events join the planned ones,
        // so a new plan cannot redo what the chapter actually wrote when the
        // plan said something else.
        let mut events = scene_events(craft)
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>();
        for written in craft["writtenEvents"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if !events.iter().any(|event| event == written) {
                events.push(written.to_string());
            }
        }
        endings.push(json!({"chapter":chapter,"goal":text(&craft["chapterGoal"]),"after":text(&craft["situationChange"]["after"]),"endHook":text(&craft["endHook"]),
            "events":events}));
        // Batch 41: the story spine and the hooks a chapter leaves open are
        // carried to the next plan; a chapter cannot change the goal or drop
        // a hook without saying so.
        if let Some(spine) = craft.get("spine") {
            spines.push(json!({
                "chapter":chapter,
                "goal":text(&spine["goal"]),
                "change":text(&spine["change"]),
                "cost":text(&spine["cost"])
            }));
        }
        if let Some(loops) = craft["openLoops"].as_array() {
            open_loops = json!({"chapter":chapter,"loops":loops});
        }
        if craft.get("conflictSignature").is_some() {
            last_signature = json!({"chapter":chapter,"signature":craft["conflictSignature"]});
        }
        people.extend(scene_people(craft).map(|person| text(&person["name"]).to_string()));
        losses.extend(
            craft["newLosses"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|loss| json!({"chapter":chapter,"loss":text(loss)})),
        );
        last_places = scenes(craft)
            .iter()
            .map(|scene| text(&scene["place"]).to_string())
            .collect();
        for scene in scenes(craft) {
            let place = text(&scene["place"]);
            if !place.is_empty() {
                place_chapters
                    .entry(place.to_string())
                    .or_default()
                    .insert(*chapter);
            }
        }
    }
    // A place the story keeps returning to is not an ending's picture.
    let recurring_places = place_chapters
        .into_iter()
        .filter(|(_, chapters)| chapters.len() > 1)
        .map(|(place, _)| place)
        .collect::<Vec<_>>();
    json!({
        "devices":devices,
        "endings":endings,
        "spines":spines,
        "openLoops":open_loops,
        "lastConflictSignature":last_signature,
        "introducedPeople":people.into_iter().filter(|name| bible_people.contains(name.as_str())).collect::<Vec<_>>(),
        "losses":losses,
        "lastChapterPlaces":last_places,
        "recurringPlaces":recurring_places,
        "shapes":shapes
    })
}

/// VD-1c: the last chapter in `prior` each story-bible antagonist and cast
/// member appeared in, or null when they have not appeared yet.
pub fn last_appearances(prior: &[(i64, Value)], bible: &Value) -> Value {
    let last_seen = prior
        .iter()
        .flat_map(|(chapter, craft)| {
            scene_people(craft).map(move |person| (text(&person["name"]), *chapter))
        })
        .collect::<BTreeMap<_, _>>();
    let antagonist = std::iter::once((&bible["antagonist"]["name"], "反派"));
    let cast = bible["cast"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|member| (&member["name"], "配角"));
    Value::Array(
        antagonist
            .chain(cast)
            .filter(|(name, _)| !text(name).is_empty())
            .map(|(name, role)| json!({"name":name,"role":role,"lastChapter":last_seen.get(text(name))}))
            .collect(),
    )
}

/// Everyone the story bible names: protagonist, antagonist and cast.
fn bible_person<'a>(bible: &'a Value, name: &str) -> Option<&'a Value> {
    std::iter::once(&bible["protagonist"])
        .chain(std::iter::once(&bible["antagonist"]))
        .chain(bible["cast"].as_array().into_iter().flatten())
        .find(|person| text(&person["name"]) == name)
}

fn bible_people(bible: &Value) -> BTreeSet<&str> {
    [&bible["protagonist"]["name"], &bible["antagonist"]["name"]]
        .into_iter()
        .chain(
            bible["cast"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|member| &member["name"]),
        )
        .map(text)
        .filter(|name| !name.is_empty())
        .collect()
}

/// LD-7, made a reminder by LD-8 (owner decision 2026-11-01, round 12:
/// sent back twice, the planner kept its shape anyway): a chapter shaped
/// exactly like the two before it, the same beats and as many scenes (one
/// event each), is noted for the owner instead of planned again.
pub fn shape_reminder(plan: &Value, ledger: &Value) -> Option<String> {
    let craft = &plan["craft"];
    let scene_count = scenes(craft).len();
    let beats = chosen_beats(craft);
    let shapes = ledger["shapes"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    (shapes.len() >= 2
        && shapes[shapes.len() - 2..].iter().all(|earlier| {
            earlier["beats"] == json!(beats) && earlier["scenes"] == json!(scene_count)
        }))
    .then(|| {
        let shape = if beats.is_empty() {
            "没有新的写法变化".to_owned()
        } else {
            format!("同样的 {} 个要素", beats.len())
        };
        format!("本章和前两章是同一个形状（{scene_count} 场，{shape}）")
    })
}

/// How many of the latest chapters' goals a new goal is compared with.
const RECENT_GOALS: usize = 3;

/// Whether a chapter goal says nearly what `earlier` said: most telling
/// character pairs of the shorter one also appear in the other.
pub(crate) fn goals_overlap(earlier: &str, goal: &BTreeSet<(char, char)>) -> bool {
    crate::chapter_craft::pairs_overlap(&crate::chapter_craft::telling_pairs(earlier), goal, 6)
}

/// How many of the latest chapters a plan may not nearly repeat.
const NEAR_CHAPTERS: usize = 2;
/// How many telling pairs two passages share before their overlap counts, so
/// the same names alone never do.
const NEAR_PAIRS: usize = 8;

/// Whether `current` covers much the same ground as `earlier`: 3 in 10 of the
/// telling pairs of the shorter one, and at least `NEAR_PAIRS` of them.
pub(crate) fn nearly_repeats(earlier: &str, current: &BTreeSet<(char, char)>) -> bool {
    nearly_repeats_pairs(&crate::chapter_craft::telling_pairs(earlier), current)
}

/// Whether the sentences `earlier` and `current` are nearly the same, from
/// their telling pairs, with the same rule as `nearly_repeats`.
fn nearly_repeats_pairs(
    earlier: &BTreeSet<(char, char)>,
    current: &BTreeSet<(char, char)>,
) -> bool {
    earlier.intersection(current).count() >= NEAR_PAIRS
        && crate::chapter_craft::pairs_overlap(earlier, current, 3)
}

/// The telling pairs of `text` outside the occurrences of `places`: a place
/// the story keeps returning to is not evidence that two endings repeat.
fn telling_pairs_without_places(text: &str, places: &[&str]) -> BTreeSet<(char, char)> {
    use crate::chapter_craft::{is_common, is_han};
    let chars = text.chars().collect::<Vec<_>>();
    let mut inside = vec![false; chars.len()];
    for place in places {
        let place = place.chars().collect::<Vec<_>>();
        if place.is_empty() || place.len() > chars.len() {
            continue;
        }
        for start in 0..=chars.len() - place.len() {
            if chars[start..start + place.len()] == place[..] {
                inside[start..start + place.len()].fill(true);
            }
        }
    }
    chars
        .windows(2)
        .enumerate()
        .filter(|(index, pair)| {
            !inside[*index]
                && !inside[*index + 1]
                && pair.iter().all(|c| is_han(*c) && !is_common(*c))
        })
        .map(|(_, pair)| (pair[0], pair[1]))
        .collect()
}

/// A full goal can look different after the planner appends a second beat.
fn shared_goal_passage(earlier: &str, current: &str) -> Option<String> {
    let chars = earlier.chars().collect::<Vec<_>>();
    chars
        .windows(12)
        .filter(|window| window.iter().copied().all(crate::chapter_craft::is_han))
        .map(|window| window.iter().collect::<String>())
        .find(|phrase| {
            current.contains(phrase) && crate::chapter_craft::telling_pairs(phrase).len() >= 5
        })
}

/// How the problems of a repeated goal or ending start.
const GOAL_LIKE: &str = "本章目标和第";
/// What a problem says after an event the last two chapters already did.
const REDONE_LIKE: &str = "章已经做完的「";
const GOAL_ACTION_LIKE: &str = "本章目标可能重复第";
const HOOK_LIKE: &str = "章末钩子和";

/// Whether a plan problem says the goal repeats an earlier chapter's.
pub(crate) fn is_repeated_goal(problem: &str) -> bool {
    problem.starts_with(GOAL_LIKE) || problem.starts_with(GOAL_ACTION_LIKE)
}

/// How the problems of scenes that need planning again start or read.
const PLACES_LIKE: &str = "本章的地点（";
const ONE_EVENT: &str = "一场只写一件事";

/// Whether a plan problem says the scenes have to be planned again: all at
/// places the last chapter went to, or a scene that lists actions.
pub(crate) fn is_scene_problem(problem: &str) -> bool {
    problem.starts_with(PLACES_LIKE) || problem.contains(ONE_EVENT)
}

/// Characters of moves and phrasing that make a three-character run an
/// action (抬起头, 推开门), not a thing; common words are left out too.
const NOT_THING: &str = "地得起头开站来去走看拿放推抬说想回出进转身吧呢吗啊";

/// The names of the people in `bible` and in the scenes of `craft`.
fn story_names<'a>(bible: &'a Value, craft: &'a Value) -> Vec<&'a str> {
    let mut names = bible_people(bible);
    names.extend(scene_people(craft).filter_map(|person| person["name"].as_str()));
    names.into_iter().filter(|name| !name.is_empty()).collect()
}

/// A thing (three Chinese characters, no one's name and no phrase words)
/// that both `earlier` and `current` name, leaving out runs that are part of
/// a recurring place: a chapter ending again at the same place is not the
/// same picture.
fn shared_thing_outside_places(
    earlier: &str,
    current: &str,
    names: &[&str],
    places: &[&str],
) -> Option<String> {
    let chars = current.chars().collect::<Vec<_>>();
    chars
        .windows(3)
        .filter(|window| {
            window.iter().all(|&c| {
                crate::chapter_craft::is_han(c)
                    && !crate::chapter_craft::is_common(c)
                    && !NOT_THING.contains(c)
            })
        })
        .map(|window| window.iter().collect::<String>())
        .find(|thing| {
            // A run holding most of a name is about that person, not a thing.
            earlier.contains(thing.as_str())
                && !places.iter().any(|place| place.contains(thing.as_str()))
                && !names.iter().any(|name| {
                    name.chars().filter(|c| thing.contains(*c)).count()
                        >= name.chars().count().min(2)
                })
        })
}

/// Whether a plan problem says the ending repeats an earlier chapter's.
pub(crate) fn is_repeated_hook(problem: &str) -> bool {
    problem.starts_with(HOOK_LIKE)
}

/// Batch 40: a plan that returns to the previous chapter's places and nearly
/// repeats one of its events is the same experiment run twice. It has to say
/// what changed — an escalated device or a new loss — or it is planned again.
fn experiment_repeat_problems(plan: &Value, ledger: &Value) -> Vec<String> {
    let Some(last) = ledger["endings"]
        .as_array()
        .and_then(|endings| endings.last())
    else {
        return Vec::new();
    };
    let last_places = ledger["lastChapterPlaces"]
        .as_array()
        .into_iter()
        .flatten()
        .map(text)
        .collect::<BTreeSet<_>>();
    let scene_list = scenes(&plan["craft"]);
    let places = scene_list
        .iter()
        .map(|scene| text(&scene["place"]))
        .collect::<BTreeSet<_>>();
    if last_places.is_empty() || places.is_empty() || !places.is_subset(&last_places) {
        return Vec::new();
    }
    let repeated = scene_list.iter().any(|scene| {
        let current = crate::chapter_craft::telling_pairs(text(&scene["events"][0]));
        last["events"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .any(|earlier| {
                crate::chapter_craft::pairs_overlap(
                    &crate::chapter_craft::telling_pairs(earlier),
                    &current,
                    5,
                )
            })
    });
    if !repeated {
        return Vec::new();
    }
    let escalated = plan["craft"]["device"]["status"].as_str() == Some("ESCALATED");
    let new_loss = plan["craft"]["newLosses"]
        .as_array()
        .is_some_and(|losses| !losses.is_empty());
    if escalated || new_loss {
        return Vec::new();
    }
    vec![format!(
        "本章和第 {} 章在同一地点做同一类事：若再试一次，把异常手法标为 ESCALATED 并写清新的条件，或写清这一章付出的新代价（newLosses）",
        last["chapter"]
    )]
}

/// Batch 43: mark a problem the lenient last pass must not wave through.
fn structural(problem: String) -> String {
    format!("{STRUCTURAL_MARK}{problem}")
}

/// Batch 41: the story spine, the hooks left open, and the chapter's conflict
/// signature. A plan that changes the goal without closing the old one, drops
/// a hook, leaves a due hook unpaid, or stages the same conflict again is not
/// accepted; the planner gets every problem in one pass.
fn spine_problems(plan: &Value, chapter: i64, ledger: &Value) -> Vec<String> {
    let craft = &plan["craft"];
    let mut problems = Vec::new();
    let spine = &craft["spine"];
    if !spine.is_object() {
        problems.push(structural(
            "缺少故事脊椎 spine：goal 写全书当前唯一的不可逆目标，change 写这一章永久改变了什么，cost 写主角为推进付出了什么"
                .into(),
        ));
    } else {
        for (key, label) in [("goal", "目标"), ("change", "改变"), ("cost", "代价")] {
            if text(&spine[key]).chars().count() < 4 {
                problems.push(structural(format!(
                    "spine.{key}（{label}）太短或为空：用一句具体的话写清{label}"
                )));
            }
        }
        if let Some(last) = ledger["spines"].as_array().and_then(|spines| spines.last()) {
            let prior_goal = text(&last["goal"]);
            let goal = text(&spine["goal"]);
            if prior_goal.chars().count() >= 6
                && goal.chars().count() >= 6
                && !crate::chapter_craft::pairs_overlap(
                    &crate::chapter_craft::telling_pairs(prior_goal),
                    &crate::chapter_craft::telling_pairs(goal),
                    4,
                )
            {
                let closed = plan["craft"]["closedLoopIds"]
                    .as_array()
                    .is_some_and(|ids| !ids.is_empty());
                if !closed {
                    problems.push(structural(format!(
                        "spine.goal 从「{prior_goal}」换成了「{goal}」：全书目标必须延续；若这一章确实结束了旧目标，用 closedLoopIds 明确回收它"
                    )));
                }
            }
            let role = plan["chapterRole"].as_str().unwrap_or_default();
            if matches!(role, "重要" | "升级" | "回报" | "高潮前" | "高潮")
                && text(&spine["cost"]) == text(&last["cost"])
            {
                problems.push(structural(format!(
                    "spine.cost 和第 {} 章相同：这一章要让主角付出新的、具体的东西，而不是重复上一章的代价",
                    last["chapter"]
                )));
            }
        }
    }

    let closed = craft["closedLoopIds"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    match craft["openLoops"].as_array() {
        None => problems.push(structural(
            "缺少 openLoops：把这一章结束时仍未回收的钩子列全（id、question、openedChapter、dueChapter），没有就写空数组"
                .into(),
        )),
        Some(loops) => {
            let mut ids = Vec::new();
            for item in loops {
                let id = text(&item["id"]);
                if id.is_empty() || text(&item["question"]).chars().count() < 4 {
                    problems.push("openLoops 的每一项都要有非空 id 和至少 4 个字的 question".into());
                    continue;
                }
                if ids.contains(&id) {
                    problems.push(format!("openLoops 的 id「{id}」重复"));
                }
                ids.push(id);
                let opened = item["openedChapter"].as_i64().unwrap_or_default();
                let due = item["dueChapter"].as_i64().unwrap_or_default();
                if opened < 1 || opened > chapter {
                    problems.push(format!(
                        "钩子「{id}」的 openedChapter={opened} 不在 1..={chapter} 内"
                    ));
                }
                if due <= chapter {
                    problems.push(structural(format!(
                        "钩子「{id}」的 dueChapter={due} 已到期：这一章必须在正文里回收它，并把 id 写进 closedLoopIds；不要把期限往后改"
                    )));
                }
                if closed.contains(&id) {
                    problems.push(format!(
                        "钩子「{id}」既在 openLoops 又在 closedLoopIds：回收的钩子不应继续挂着"
                    ));
                }
            }
            for prior in ledger["openLoops"]["loops"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let id = text(&prior["id"]);
                if id.is_empty() {
                    continue;
                }
                let is_closed = closed.contains(&id);
                if prior["dueChapter"].as_i64().unwrap_or_default() <= chapter && !is_closed {
                    problems.push(structural(format!(
                        "钩子「{id}」（{}）已到期却还挂着：这一章必须在正文里回收它，用 closedLoopIds 明确关闭；把 dueChapter 往后改不算兑现",
                        text(&prior["question"])
                    )));
                }
                if !ids.contains(&id) && !is_closed {
                    problems.push(structural(format!(
                        "钩子「{id}」（{}）被丢掉了：写进 openLoops 继续推进，或用 closedLoopIds 明确回收",
                        text(&prior["question"])
                    )));
                }
            }
        }
    }

    match craft.get("conflictSignature") {
        None => problems.push(structural(
            "缺少 conflictSignature：写这一章主冲突的 place、people、action，系统据此避免连续章重复同一冲突"
                .into(),
        )),
        Some(signature) => {
            let place = text(&signature["place"]);
            let action = text(&signature["action"]);
            let people = signature["people"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect::<Vec<_>>();
            if place.is_empty() || action.is_empty() || people.is_empty() {
                problems.push("conflictSignature 的 place、people、action 都不能为空".into());
            }
            if let Some(last) = ledger["lastConflictSignature"].get("signature") {
                let same_place = text(&last["place"]) == place;
                let same_action = crate::chapter_craft::pairs_overlap(
                    &crate::chapter_craft::telling_pairs(text(&last["action"])),
                    &crate::chapter_craft::telling_pairs(action),
                    3,
                );
                let same_people = last["people"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .any(|name| people.iter().any(|person| person == name));
                if same_place && same_action && same_people {
                    problems.push(structural(format!(
                        "这一章的主冲突和第 {} 章几乎相同（{}，{}）：换一个冲突类型，或让参与者和要争的东西发生实质变化",
                        ledger["lastConflictSignature"]["chapter"],
                        place,
                        action
                    )));
                }
            }
        }
    }
    problems
}

/// Batch 74: the plan lands on the page by one landmark per scene, an action
/// the reader can watch happen. Owner decision 2026-12-14: whether the prose
/// shows that action is a matter of meaning, judged by the model on the
/// finished body (CHECK_PLAN_LANDING); matching code cannot judge paraphrase,
/// expansion or reordering. So only the plan's shape is checked here: every
/// scene has a non-empty action. Length and quotation are not errors—a real
/// run's usable actions were 28 to 49 characters and carried quoted words.
pub(crate) fn landmark_problems(plan: &Value) -> Vec<String> {
    let scene_count = scenes(&plan["craft"]).len();
    if scene_count == 0 {
        return Vec::new();
    }
    let landmarks = plan["craft"]["landmarks"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    if landmarks.is_empty() {
        return vec![structural(
            "缺少 landmarks：每一场写一条新增后果（newConsequence）和读者能在正文里看到的落地动作（action），按场景给出 scene、newConsequence 和 action".to_string(),
        )];
    }
    let mut problems = Vec::new();
    let mut covered = BTreeSet::new();
    for item in landmarks {
        let scene = item["scene"].as_i64().unwrap_or_default();
        let action = text(&item["action"]);
        let new_consequence = text(&item["newConsequence"]);
        if scene < 1 || scene as usize > scene_count {
            problems.push(structural(format!(
                "landmarks 里的 scene 是 {scene}，本章只有 {scene_count} 场"
            )));
            continue;
        }
        if !covered.insert(scene) {
            problems.push(structural(format!("landmarks 里第 {scene} 场写了不止一条")));
        }
        if action.is_empty() {
            problems.push(structural(format!(
                "第 {scene} 场的 landmark 缺 action：写一条读者能在纸上看到的落地动作"
            )));
        }
        if new_consequence.is_empty() {
            problems.push(structural(format!(
                "第 {scene} 场的 landmark 缺 newConsequence：写清这一场让故事新增了什么后果"
            )));
        }
        // Owner decision 2026-12-14: length and quotation are no longer plan
        // errors; the model judges on the finished prose whether the action
        // landed. Kept commented as the rule to revisit if the model's
        // judgment proves too loose.
        // let length = action.chars().count();
        // if !LANDMARK_CHARS.contains(&length) { ... }
        // if action.contains(QUOTE_MARKS) { ... }
    }
    for scene in 1..=scene_count as i64 {
        if !covered.contains(&scene) {
            problems.push(structural(format!("landmarks 缺少第 {scene} 场")));
        }
    }
    problems
}

const IRREVERSIBLE_LOSS_MARKERS: &[&str] = &[
    "永久删除",
    "彻底删除",
    "已经删除",
    "已删除",
    "永久销毁",
    "彻底销毁",
    "已销毁",
    "永久抹除",
    "彻底抹除",
    "永久清除",
    "彻底清除",
    "烧毁",
    "撕毁",
];

/// A deterministic contradiction inside one plan: its loss or after-state says
/// an object was permanently deleted or destroyed, while its end hook still
/// shows that same object not yet gone. Real chapter 5 (2026-12-27) carried
/// the only photo as permanently deleted and its endHook still hovered over
/// the delete key for that photo, which made the renderer restate both. Only
/// this mutual negation is reported; wording that can coexist is left alone.
fn plan_self_consistency_problems(plan: &Value) -> Vec<String> {
    let craft = &plan["craft"];
    let hook = text(&craft["endHook"]);
    if hook.is_empty() {
        return Vec::new();
    }
    let pending_deletion = (hook.contains("删除") || hook.contains("删掉"))
        && [
            "悬", "停在", "正要", "准备", "还没", "尚未", "即将", "将要", "伸手", "按下",
            "指尖",
        ]
        .iter()
        .any(|marker| hook.contains(marker));
    let still_present = [
        "还留着",
        "仍留着",
        "还在",
        "仍在",
        "留着",
        "保存着",
        "攥着",
        "握在手里",
        "摊在",
        "放在",
    ]
    .iter()
    .any(|marker| hook.contains(marker));
    if !pending_deletion && !still_present {
        return Vec::new();
    }
    let mut objects = Vec::new();
    for source in [
        text(&craft["spine"]["cost"]),
        text(&craft["situationChange"]["after"]),
    ]
    .into_iter()
    .chain(
        craft["newLosses"]
            .as_array()
            .into_iter()
            .flatten()
            .map(text),
    ) {
        for clause in source.split(['，', ',', '；', ';', '。', '\n']) {
            let Some((marker, at)) = IRREVERSIBLE_LOSS_MARKERS
                .iter()
                .filter_map(|marker| clause.find(marker).map(|at| (*marker, at)))
                .min_by_key(|(_, at)| *at)
            else {
                continue;
            };
            let object = clause[at + marker.len()..]
                .trim_start_matches(['了', '掉', '：', ':', ' '])
                .trim_end_matches(['的', ' ']);
            if object.chars().count() >= 4 {
                objects.push(object.to_string());
            }
        }
    }
    let hook_pairs = crate::chapter_craft::telling_pairs(hook);
    let mut problems = Vec::new();
    let mut reported: Vec<BTreeSet<(char, char)>> = Vec::new();
    for object in objects {
        let pairs = crate::chapter_craft::telling_pairs(&object);
        if pairs.intersection(&hook_pairs).count() < 2
            || !crate::chapter_craft::pairs_overlap(&pairs, &hook_pairs, 4)
        {
            continue;
        }
        // The same lost object is usually repeated in newLosses, spine.cost
        // and situationChange.after with slightly different modifiers; report
        // it once.
        if reported
            .iter()
            .any(|earlier| crate::chapter_craft::pairs_overlap(&pairs, earlier, 7))
        {
            continue;
        }
        reported.push(pairs);
        let excerpt = hook.chars().take(60).collect::<String>();
        problems.push(format!(
            "结尾钩子和本章损失对不上：「{object}」已经写了永久删除或销毁，章末钩子却仍把它当成还在或等着删（{excerpt}）：失去的东西不能还在手里，钩子改成删除后的局面，或不要把这件事写成已经失去"
        ));
    }
    problems
}

/// The deterministic checks of an r2 plan (CRAFT_V3_DESIGN §4.2). Returns
/// every problem found, in Chinese, so the planner can fix them in one pass.
pub fn plan_problems(plan: &Value, chapter: i64, bible: &Value, ledger: &Value) -> Vec<String> {
    let craft = &plan["craft"];
    let mut problems = Vec::new();
    // LD-6 (owner decision 2026-11-01): a chapter always changes the
    // situation and ends on a hook; a chosen beat (`Some`) is checked only
    // when the plan has it, except the change chapters 1-3 take from their
    // opening arc.
    for (beat, path, label) in [
        (Some("bigTurn"), "/bigTurn", "大转折"),
        (Some("smallDiscovery"), "/smallDiscovery", "小发现"),
        (Some("protagonistWin"), "/protagonistWin", "主角的具体变化"),
        (Some("warmth"), "/warmth", "温度或幽默"),
        (Some("emotionalBeat"), "/emotionalBeat", "情感时刻"),
        (None, "/endHook", "章末钩子"),
        (None, "/situationChange/before", "处境变化（前）"),
        (None, "/situationChange/after", "处境变化（后）"),
        (Some("device"), "/device/howUsed", "异常手法的用法"),
    ] {
        let opening_change = beat == Some("protagonistWin") && chapter <= 3;
        if beat.is_some_and(|beat| craft.get(beat).is_none()) {
            if opening_change {
                // Owner decision 2026-12-12: the opening three chapters must
                // each say what changed for the protagonist. The lenient last
                // pass may not wave this through: the law is the reason the
                // opening is planned as one arc, not a suggestion.
                problems.push(structural(format!(
                    "{label}没写：前三章要写这一章的具体变化（不一定是胜利）"
                )));
            }
            continue;
        }
        if craft.pointer(path).map(text).unwrap_or("").chars().count() < MIN_DECISION_CHARS {
            let problem = format!(
                "{label}写得太空，需要具体到人和事（至少 {MIN_DECISION_CHARS} 个字）"
            );
            problems.push(if opening_change { structural(problem) } else { problem });
        }
    }
    // The plan shape, checked here rather than only by the contract so the
    // planner gets these back with the other problems.
    problems.extend(missing_plan_fields(plan));
    problems.extend(crate::chapter_craft::plan_placeholder_name_problems(plan));
    // Batch 46: the chapter contract (PRODUCTION_RULES §2) derives its five
    // items from these decisions; a chapter that names no change hands the
    // writer and auditor nothing to verify.
    problems.extend(crate::chapter_contract::completeness_problems(plan));
    let scene_list = scenes(craft);
    if chapter == 1
        && !scene_list.first().is_some_and(|scene| {
            let conflict = text(&scene["conflict"]);
            conflict.contains(OPENING_THREAT_MARK) || conflict.contains(LEGACY_OPENING_THREAT_MARK)
        })
    {
        problems.push(structural(
            "第一章需要开篇压力：openingThreat 写明 event（外面发生、落到主角身上的具体事，谁要对他做什么，不是身体或心里的状态）、deadline（具体到故事里的时间，如今晚十二点前、三天后）、onPage（开头怎么写出来：一则通知、一通电话或某人当面说出）"
                .into(),
        ));
    }
    if !SCENE_COUNT.contains(&scene_list.len()) {
        problems.push(format!(
            "需要 {} 到 {} 个场景，现在有 {} 个",
            SCENE_COUNT.start(),
            SCENE_COUNT.end(),
            scene_list.len()
        ));
    }
    for (index, scene) in scene_list.iter().enumerate() {
        let people = scene["people"].as_array().map_or(0, Vec::len);
        if people < MIN_SCENE_PEOPLE {
            problems.push(format!("第 {} 场没有人物", index + 1));
        }
        let events = event_count(scene);
        if !SCENE_EVENTS.contains(&events) {
            problems.push(format!(
                "第 {} 场写了 {events} 件事：{ONE_EVENT}（发生什么、谁和谁），动作和细节留给写手",
                index + 1
            ));
        } else {
            let length = text(&scene["events"][0]).chars().count();
            if length > DIRECTION_CHARS {
                problems.push(format!(
                    "第 {} 场的事件写成了细节（{length} 字）：{DIRECTION_CHARS} 字以内写清发生什么、谁和谁",
                    index + 1
                ));
            }
        }
    }
    // Batch 74: one landmark per scene is what the prose check holds the
    // chapter to word for word; without them the old fuzzy check runs.
    problems.extend(landmark_problems(plan));
    let goal_length = text(&plan["chapterGoal"]).chars().count();
    if goal_length > GOAL_CHARS {
        problems.push(format!(
            "本章目标写成了步骤（{goal_length} 字）：{GOAL_CHARS} 字以内只写这一章结束时故事停在哪里，在哪里、用什么、怎么做留给写手"
        ));
    }
    let hook_length = text(&craft["endHook"]).chars().count();
    if hook_length > DIRECTION_CHARS {
        problems.push(format!(
            "{HOOK_LIKE}正文一样写成了画面（{hook_length} 字）：只写一句留给读者的局面或悬念，{DIRECTION_CHARS} 字以内，怎么收尾留给写手"
        ));
    }
    if text(&craft["situationChange"]["before"]) == text(&craft["situationChange"]["after"]) {
        problems.push("处境变化前后相同，本章结束时主角的处境必须变了".into());
    }
    if let Some(planned) = craft.get("device") {
        problems.extend(device_problems(planned, ledger));
    }
    let last_places = ledger["lastChapterPlaces"]
        .as_array()
        .into_iter()
        .flatten()
        .map(text)
        .collect::<BTreeSet<_>>();
    // Owner decision (2026-10-25): earlier places may come back as long as
    // the chapter goes somewhere new.
    let places = scenes(craft)
        .iter()
        .map(|scene| text(&scene["place"]))
        .collect::<BTreeSet<_>>();
    if !last_places.is_empty() && places.is_subset(&last_places) {
        problems.push(format!(
            "{PLACES_LIKE}{}）上一章都去过，至少换一个新地点",
            places.into_iter().collect::<Vec<_>>().join("、")
        ));
    }
    // VD-1e (real run round 14): chapters 4-8 planned nearly the same goal
    // while their stage stayed open.
    let endings = ledger["endings"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let goal_text = text(&plan["chapterGoal"]);
    let goal = crate::chapter_craft::telling_pairs(goal_text);
    let near = &endings[endings.len().saturating_sub(NEAR_CHAPTERS)..];
    for ending in &endings[endings.len().saturating_sub(RECENT_GOALS)..] {
        let earlier = text(&ending["goal"]);
        if goals_overlap(earlier, &goal) {
            problems.push(format!(
                "{GOAL_LIKE} {} 章的目标几乎一样（{}）：从最近一章的结尾往前推，写这一阶段还没做到的事，前几章已经做到阶段目标时写它的段末转折",
                ending["chapter"],
                earlier
            ));
        } else if let Some(phrase) = shared_goal_passage(earlier, goal_text) {
            problems.push(format!(
                "{GOAL_ACTION_LIKE} {} 章的动作「{phrase}」。核对该章已提交的正文，承接已经发生的结果；若确有必要再次行动，写清状态怎样改变以及这次的不同后果",
                ending["chapter"],
            ));
        } else if near.contains(ending) && nearly_repeats(earlier, &goal) {
            problems.push(format!(
                "{GOAL_LIKE} {} 章的太接近（{earlier}）：那一章做到的当作已经发生，这一章写它带来的后果或下一步，不再做一次同类的试探、确认或取证",
                ending["chapter"],
            ));
        }
    }
    // Real run round 13: an event the last two chapters already carried out
    // is not done again; the plan builds on its result.
    for (index, scene) in scene_list.iter().enumerate() {
        let pairs = crate::chapter_craft::telling_pairs(text(&scene["events"][0]));
        let redone = near
            .iter()
            .flat_map(|ending| {
                ending["events"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(move |earlier| (&ending["chapter"], earlier))
            })
            .find(|(_, earlier)| nearly_repeats(earlier, &pairs));
        if let Some((chapter, earlier)) = redone {
            problems.push(format!(
                "第 {} 场的事件重做了第 {chapter} {REDONE_LIKE}{earlier}」：把它当作已经发生，写它带来的后果",
                index + 1
            ));
        }
    }
    // Batch 40: the same experiment at the same places needs a stated change.
    problems.extend(experiment_repeat_problems(plan, ledger));
    // Batch 41: the goal, the open hooks and the conflict itself must move.
    problems.extend(spine_problems(plan, chapter, ledger));
    // 2026-12-27 S0-B (A-07): a plan cannot permanently lose an object while
    // its end hook still holds it or waits to delete it.
    problems.extend(plan_self_consistency_problems(plan));
    let hook_text = text(&craft["endHook"]);
    // A place the story keeps returning to is not an ending's picture; the
    // plan check must not treat it as a repeated hook (round 9 leftover).
    let places = ledger["recurringPlaces"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    let hook = telling_pairs_without_places(hook_text, &places);
    let mut hook_repeats = BTreeSet::new();
    for ending in near {
        let earlier = text(&ending["endHook"]);
        let earlier_pairs = telling_pairs_without_places(earlier, &places);
        if earlier != hook_text && nearly_repeats_pairs(&earlier_pairs, &hook) {
            hook_repeats.insert(ending["chapter"].to_string());
            problems.push(format!(
                "{HOOK_LIKE}第 {} 章的太接近（{earlier}）：换一个动作、物件和画面，落在这一章新发生的事上",
                ending["chapter"],
            ));
        }
    }
    // Real run round 9: six chapters ended on the same notice board, each
    // hook otherwise different.
    let names = story_names(bible, craft);
    for ending in &endings[endings.len().saturating_sub(RECENT_GOALS)..] {
        let earlier = text(&ending["endHook"]);
        if earlier != hook_text && !hook_repeats.contains(&ending["chapter"].to_string()) {
            if let Some(thing) = shared_thing_outside_places(earlier, hook_text, &names, &places) {
                problems.push(format!(
                    "{HOOK_LIKE}第 {} 章的结尾用了同一个物件或画面「{thing}」：换一个动作、物件和画面，落在这一章新发生的事上",
                    ending["chapter"],
                ));
            }
        }
    }
    for ending in endings {
        if text(&ending["after"]) == text(&craft["situationChange"]["after"]) {
            problems.push("本章结束的局面和之前某章完全相同，需要新的局面".into());
        }
        if text(&ending["endHook"]) == text(&craft["endHook"]) {
            problems.push(format!("{HOOK_LIKE}之前某章完全相同"));
        }
    }
    // Owner decision (2026-10-24): walk-ons outside the bible may appear;
    // bible cast still waits for the chapter it is scheduled to appear in.
    let on_stage = scene_people(craft)
        .map(|person| text(&person["name"]))
        .collect::<BTreeSet<_>>();
    for member in bible["cast"].as_array().into_iter().flatten() {
        let first = member["firstAppears"].as_i64().unwrap_or(1);
        let name = text(&member["name"]);
        if first > chapter && on_stage.contains(name) {
            problems.push(format!(
                "人物「{name}」在故事底稿里安排到第 {first} 章才出场，本章不能提前出现；路人可以不在底稿里"
            ));
        }
    }
    if chapter == 3 {
        // Batch 41: the spine names the goal; it must not stand in for the
        // chapter actually staging the antagonist. Only the chapter's beats
        // and scenes count here.
        let mut all = Vec::new();
        for key in [
            "bigTurn",
            "smallDiscovery",
            "protagonistWin",
            "device",
            "situationChange",
            "scenes",
            "endHook",
        ] {
            if let Some(value) = craft.get(key) {
                crate::chapter_craft::collect_strings(value, &mut all);
            }
        }
        let antagonist = text(&bible["antagonist"]["name"]);
        if !antagonist.is_empty() && !all.iter().any(|item| item.contains(antagonist)) {
            problems.push(format!(
                "第 3 章要写明主角的具体行动以及他和对手「{antagonist}」的关系怎么变了"
            ));
        }
    }
    problems
}

/// Batch 1: the lenient last pass must not accept a plan whose chapter goal
/// is still a script. The normal rounds already send this back for replanning;
/// this is the hard stop after the planner had its chances.
pub fn direction_length_problem(plan: &Value) -> Option<String> {
    let goal_length = text(&plan["chapterGoal"]).chars().count();
    (goal_length > GOAL_CHARS).then(|| {
        format!(
            "本章目标写成了步骤（{goal_length} 字）：{GOAL_CHARS} 字以内只写这一章结束时故事停在哪里，在哪里、用什么、怎么做留给写手"
        )
    })
}

/// Acceptance 2026-12-02: the planner kept writing 46–53-character goals
/// ("…刻进老陈面馆灶台第三块青砖缝，确保…") even after two replans, and the
/// last pass then failed the whole chapter. The result is the clause before
/// the comma; the last pass keeps the clauses that fit the goal length and
/// drops the rest, still refusing a goal that cannot fit at a clause.
pub fn fit_chapter_goal(plan: &mut Value) {
    let goal = text(&plan["chapterGoal"]).to_string();
    if let Some(kept) = fit_clause_text(&goal, GOAL_CHARS) {
        plan["chapterGoal"] = json!(kept);
    }
}

/// Batch 76: keeps whole clauses up to `max` characters, so an overlong
/// direction field is shortened instead of being committed as a reminder on
/// every chapter. Returns None when even the first clause is too long.
fn fit_clause_text(value: &str, max: usize) -> Option<String> {
    if value.chars().count() <= max {
        return None;
    }
    let mut kept = String::new();
    for clause in value.split_inclusive(['，', '；', '。', '！', '？']) {
        if kept.chars().count() + clause.chars().count() > max {
            break;
        }
        kept.push_str(clause);
    }
    let kept = kept.trim_end_matches(['，', '；', '、', '。', '！', '？']).trim();
    (!kept.is_empty()).then(|| format!("{kept}。"))
}

/// Batch 76: the lenient last pass shortens a scene event and the ending hook
/// the same way it shortens a chapter goal, so direction length complaints no
/// longer repeat as author reminders on chapters that are otherwise accepted.
pub fn fit_direction_fields(plan: &mut Value) {
    if let Some(hook) = plan
        .pointer("/craft/endHook")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
    {
        if let Some(fitted) = fit_clause_text(&hook, DIRECTION_CHARS) {
            plan["craft"]["endHook"] = json!(fitted);
        }
    }
    if let Some(scenes) = plan
        .pointer_mut("/craft/scenes")
        .and_then(Value::as_array_mut)
    {
        for scene in scenes {
            if let Some(events) = scene.get_mut("events").and_then(Value::as_array_mut) {
                if let Some(first) = events.first_mut() {
                    if let Some(fitted) = first.as_str().and_then(|text| fit_clause_text(text, DIRECTION_CHARS)) {
                        *first = json!(fitted);
                    }
                }
            }
        }
    }
}

/// Takes the quote marks out of every craft value (owner decision
/// 2026-10-24): a planner quoting a word is not a reason to plan again.
pub fn strip_plan_quotes(plan: &mut Value) {
    fn strip(value: &mut Value) {
        match value {
            Value::String(text) if text.contains(QUOTE_MARKS) => {
                *text = text.replace(QUOTE_MARKS, "");
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            Value::Object(map) => map.values_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut plan["craft"]);
}

/// `Err(B08_PLAN_CRAFT:…)` listing every problem, or `Ok`.
pub fn check_craft_plan(
    plan: &Value,
    chapter: i64,
    bible: &Value,
    ledger: &Value,
) -> Result<(), String> {
    craft_result(plan_problems(plan, chapter, bible, ledger))
}

fn craft_result(problems: Vec<String>) -> Result<(), String> {
    if problems.is_empty() {
        return Ok(());
    }
    // Batch 43: a structural problem cannot be waved through by the lenient
    // last pass. The whole error is reported as structural and every other
    // problem rides along, so one replan still fixes all of them.
    let structural_count = problems
        .iter()
        .filter(|problem| problem.starts_with(STRUCTURAL_MARK))
        .count();
    let message = problems
        .into_iter()
        .map(|problem| problem.trim_start_matches(STRUCTURAL_MARK).to_string())
        .collect::<Vec<_>>()
        .join("；");
    if structural_count > 0 {
        Err(format!("{PLAN_STRUCTURE_ERROR}:{message}"))
    } else {
        Err(format!("{PLAN_CRAFT_ERROR}:{message}"))
    }
}

fn decision(craft: &Value, field: &str) -> Value {
    let collect = |key: &str| {
        scenes(craft)
            .iter()
            .map(|scene| scene[key].clone())
            .collect::<Vec<_>>()
    };
    match field {
        "readerQuestions" => json!(collect("readerQuestion")),
        "conflicts" => json!(collect("conflict")),
        "people" => json!(scene_people(craft).cloned().collect::<Vec<_>>()),
        other => craft[other].clone(),
    }
}

/// For the receipt: which selected planning skill decided which plan field,
/// with the decision the plan made (CRAFT_V3_DESIGN §4.2, "技能 → 字段决定").
pub fn skill_decisions(plan: &Value, skill_ids: &[String]) -> Value {
    let craft = &plan["craft"];
    json!(skill_ids
        .iter()
        .filter_map(|skill_id| {
            SKILL_FIELDS
                .iter()
                .find(|(id, _)| id == skill_id)
                .map(|(_, fields)| {
                    // LD-6: a beat the chapter did not choose was decided by no one.
                    fields
                        .iter()
                        .map(|field| (field.to_string(), decision(craft, field)))
                        .filter(|(_, decided)| !decided.is_null())
                        .collect::<serde_json::Map<_, _>>()
                })
                .filter(|decisions| !decisions.is_empty())
                .map(|decisions| json!({"skillId":skill_id,"decisions":decisions}))
        })
        .collect::<Vec<_>>())
}

/// The ledger as the planner sees it: each device once with its latest use,
/// the recent endings and losses, everyone introduced and the last places.
/// It stays bounded however long the book gets.
pub fn prompt_ledger(ledger: &Value, chapter: i64) -> Value {
    let recent = |key: &str| {
        let items = ledger[key].as_array().map(Vec::as_slice).unwrap_or(&[]);
        json!(items[items.len().saturating_sub(PROMPT_LEDGER_RECENT)..])
    };
    let mut devices: Vec<Value> = Vec::new();
    for item in ledger["devices"].as_array().into_iter().flatten() {
        devices.retain(|kept| kept["name"] != item["name"]);
        devices.push(item.clone());
    }
    let endings = recent("endings");
    // Batch 43: the hooks that are due by this chapter are told to the planner
    // in their own field, with the rule that they must be paid now. Before
    // this the planner only saw the open hooks and quietly moved the deadline.
    let due_loops = ledger["openLoops"]["loops"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["dueChapter"].as_i64().unwrap_or_default() <= chapter)
        .cloned()
        .collect::<Vec<_>>();
    json!({
        "sourceKind":"PRIOR_CHAPTER_PLANS",
        "devices":devices,
        "endings":endings.as_array().into_iter().flatten().map(|item| {
            json!({"chapter":item["chapter"],"plannedGoal":item["goal"]})
        }).collect::<Vec<_>>(),
        "introducedPeople":ledger["introducedPeople"],
        "losses":recent("losses"),
        "lastChapterPlaces":ledger["lastChapterPlaces"],
        "shapes":recent("shapes"),
        "spine":ledger["spines"].as_array().and_then(|items| items.last()).cloned().unwrap_or(Value::Null),
        "openLoops":ledger["openLoops"],
        "dueLoops":due_loops,
        "lastConflictSignature":ledger["lastConflictSignature"]
    })
}

/// The story-bible fields the planner reads; the rest is metadata.
const BIBLE_CONTENT: &[&str] = &[
    "normalWorld",
    "mechanism",
    "protagonist",
    "emotionalAnchor",
    "antagonist",
    "cast",
    "openingArc",
];

/// What a CRAFT v3 chapter is planned against: the confirmed story bible and
/// the ledger of the chapters before it.
struct CraftPlanning {
    bible: Value,
    /// Batch 33: the story core the opening promise is derived from.
    story_core: Value,
    ledger: Value,
    established_facts: Vec<Value>,
    /// WM-G5: how many established details the chapter's character budget
    /// left out.
    established_facts_omitted: usize,
    /// WM-2a: the owner's corrections.
    corrections: Vec<Value>,
    /// WM-2d: the recorded events this chapter must not plan as new.
    event_timeline: Vec<Value>,
}

/// WM-1: the established facts for a chapter, recalled from the work's
/// memory by `craft` (a chapter's craft decisions): its people and places
/// first, then what it brings back, then the newest of the rest, at most
/// `MAX_ESTABLISHED_FACTS` and `MAX_ESTABLISHED_FACT_CHARS` (WM-G5); with how
/// many established details the chapter's budget left out. An absent
/// person's own traits are left out only when `people` names who counts as a
/// person.
fn recall_for(
    memories: &[crate::work_memory::Memory],
    craft: &Value,
    people: &[String],
) -> (Vec<Value>, usize) {
    let on_stage = scenes(craft)
        .iter()
        .map(|scene| text(&scene["place"]).to_string())
        .chain(scene_people(craft).map(|person| text(&person["name"]).to_string()))
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>();
    let plan_text = if craft.is_null() {
        String::new()
    } else {
        craft.to_string()
    };
    let recalled = crate::work_memory::recall_within(
        memories,
        &crate::work_memory::RecallQuery {
            on_stage: &on_stage,
            people,
            text: &plan_text,
        },
        MAX_ESTABLISHED_FACTS,
        MAX_ESTABLISHED_FACT_CHARS,
    );
    (recalled.items, recalled.omitted)
}

/// How one chapter is planned: as r2 once the project has a confirmed story
/// bible, otherwise as r1. Both planning entry points use it the same way.
pub struct ChapterPlanner {
    craft: Option<CraftPlanning>,
    /// VD-1c: where this chapter stands in its volume's stages.
    direction: Option<Value>,
    chapter: u32,
}

/// The content fields of a confirmed project-level head, or `None` before one
/// is confirmed.
fn confirmed_content(
    connection: &libsql_rusqlite::Connection,
    project_id: &str,
    artifact_type: &str,
    fields: &[&str],
) -> Result<Option<Value>, String> {
    Ok(
        crate::repositories::project_entry::canonical_head(connection, project_id, artifact_type)
            .map_err(|error| error.to_string())?
            .map(|head| {
                Value::Object(
                    fields
                        .iter()
                        .map(|field| (field.to_string(), head.payload[*field].clone()))
                        .collect(),
                )
            }),
    )
}

/// Batch 33: the story core the opening promise comes from; null before one
/// is set.
fn story_core(connection: &libsql_rusqlite::Connection, project_id: &str) -> Result<Value, String> {
    Ok(crate::repositories::project_entry::canonical_head(
        connection,
        project_id,
        "StoryConstitution",
    )
    .map_err(|error| error.to_string())?
    .map(|head| head.payload["storyCore"].clone())
    .unwrap_or(Value::Null))
}

/// Batch 33: what this book's opening promises, derived from the story core
/// so planning and writing say what this work promises instead of a fixed
/// genre's beats. The author changes it in the story core.
pub fn opening_promise(story_core: &Value) -> Value {
    let reader_promise = text(&story_core["readerPromise"]);
    let first_pressure = text(&story_core["conflict"]);
    let desire = text(&story_core["desire"]);
    let three_chapter_turn = match (first_pressure, desire) {
        ("", _) => String::new(),
        (pressure, "") => format!(
            "前三章让「{pressure}」第一次真正压到主角身上，主角做出一个有代价的选择，处境不可逆。"
        ),
        (pressure, desire) => format!(
            "前三章让「{pressure}」第一次真正挡住主角想要的「{desire}」，主角做出一个有代价的选择，处境不可逆。"
        ),
    };
    json!({
        "readerPromise": reader_promise,
        "firstPressure": first_pressure,
        "threeChapterTurn": three_chapter_turn,
        "allowedChanges": [
            "关系推进：和某人的关系靠近、破裂或重新定义",
            "处境改变：进得去、出得来、有地方可去，或失去这些",
            "信息获得：知道一件此前不知道、能改变行动的事",
            "代价明确：答应、放弃、欠下或付出",
            "阶段性结果：暂时安全或暂时失败，不是全书的结局",
        ],
    })
}

/// Whether the story core gives the opening a promise to plan and write by.
fn has_opening_promise(promise: &Value) -> bool {
    !text(&promise["firstPressure"]).is_empty() || !text(&promise["readerPromise"]).is_empty()
}

/// The confirmed story bible's content, when there is one.
pub(crate) fn confirmed_bible(
    connection: &libsql_rusqlite::Connection,
    project_id: &str,
) -> Result<Option<Value>, String> {
    confirmed_content(connection, project_id, "StoryBible", BIBLE_CONTENT)
}

/// Owner decision 2026-12-10: a configured writer plans and writes with CRAFT
/// even before a story bible is confirmed. The facts the work already has
/// (selected blueprint and story core) become a minimal bible; unknown parts
/// stay empty and `derived` marks them, so planning never invents a rule, a
/// cast list or an opening arc that the work has not established.
pub(crate) fn derived_bible(
    connection: &libsql_rusqlite::Connection,
    project_id: &str,
) -> Result<Value, String> {
    let blueprint = crate::repositories::project_entry::canonical_head(
        connection,
        project_id,
        "StoryBlueprint",
    )
    .map_err(|error| error.to_string())?
    .map(|head| head.payload)
    .unwrap_or(Value::Null);
    Ok(derived_bible_from(
        &blueprint,
        &story_core(connection, project_id)?,
    ))
}

fn derived_bible_from(blueprint: &Value, story_core: &Value) -> Value {
    let pick = |primary: &str, fallback: &str| {
        let value = text(&blueprint[primary]);
        if value.is_empty() {
            text(&story_core[fallback]).to_owned()
        } else {
            value.to_owned()
        }
    };
    json!({
        "derived": true,
        "normalWorld": pick("coreConflict", "conflict"),
        "mechanism": pick("mechanismBoundary", "mechanism"),
        "protagonist": {
            "name": "",
            "desire": pick("protagonistDirection", "desire"),
            "innerVoiceStyle": "",
            "humorStyle": ""
        },
        "emotionalAnchor": {},
        "antagonist": {},
        "cast": [],
        "openingArc": {}
    })
}

/// WM-2a: the owner's corrections in force, as the planner and the writer
/// are told them.
fn owner_corrections(
    connection: &libsql_rusqlite::Connection,
    project_id: &str,
) -> Result<Vec<Value>, String> {
    Ok(
        crate::repositories::work_memory::corrections(connection, project_id)?
            .iter()
            .map(crate::work_memory::Correction::prompt_view)
            .collect(),
    )
}

/// The style-card fields the writer follows; the rest is metadata.
const STYLE_CARD_CONTENT: &[&str] = &[
    "narration",
    "targets",
    "openingStructure",
    "rules",
    "forbidden",
    "examples",
];

/// What a CRAFT v3 chapter is written with: the confirmed story bible and,
/// when confirmed, the style card (CRAFT_V3_DESIGN §4.4).
pub struct WritingContext {
    pub bible: Value,
    pub style_card: Option<Value>,
    /// Batch 33: the story core the opening promise is derived from.
    story_core: Value,
    memories: Vec<crate::work_memory::Memory>,
    /// WM-2a: the owner's corrections, as the writer is told them.
    corrections: Vec<Value>,
    chapter: u32,
}

impl WritingContext {
    /// QC-1.4/1.5: the people of the chapter's scenes, and everyone the
    /// story bible names besides.
    pub fn chapter_people(&self, plan: &Value) -> (Vec<String>, Vec<String>) {
        let present = scene_people(&plan["craft"])
            .map(|person| text(&person["name"]).to_string())
            .filter(|name| !name.is_empty())
            .collect::<BTreeSet<_>>();
        let everyone = bible_people(&self.bible)
            .into_iter()
            .map(ToOwned::to_owned)
            .chain(present.iter().cloned())
            .collect::<BTreeSet<_>>();
        (
            present.into_iter().collect(),
            everyone.into_iter().collect(),
        )
    }

    /// Batch 19 (B12): this chapter's recorded appearance returning to an
    /// older chapter's wording after a later chapter moved it on, as a
    /// reminder for the owner.
    pub fn appearance_regressions(&self, audit: &Value, body: &str) -> Vec<Value> {
        crate::chapter_craft::appearance_regression_findings(&self.memories, audit, body)
    }

    pub fn for_chapter(
        connection: &libsql_rusqlite::Connection,
        project_id: &str,
        chapter_id: &str,
        chapter_number: Option<u32>,
        allow_derived_bible: bool,
    ) -> Result<Self, String> {
        let bible = match confirmed_bible(connection, project_id)? {
            Some(bible) => bible,
            None if allow_derived_bible => derived_bible(connection, project_id)?,
            None => return Err("B08_STORY_BIBLE_REQUIRED".to_string()),
        };
        let style_card =
            confirmed_content(connection, project_id, "StyleCard", STYLE_CARD_CONTENT)?;
        Ok(Self {
            bible,
            style_card,
            story_core: story_core(connection, project_id)?,
            memories: crate::repositories::work_memory::earlier_memories(
                connection, project_id, chapter_id,
            )?,
            corrections: owner_corrections(connection, project_id)?,
            chapter: chapter_number.unwrap_or(1),
        })
    }

    /// Adds what the craft writer reads to a render request.
    pub fn extend_render_input(&self, input: &mut Value, recent_chapters: &[Value]) {
        input["storyBible"] = self.bible.clone();
        let promise = opening_promise(&self.story_core);
        if has_opening_promise(&promise) {
            input["openingPromise"] = promise;
        }
        if let Some(card) = &self.style_card {
            input["styleCard"] = card.clone();
        }
        // Match named characters through the scene cast. Other subjects,
        // such as objects and events, are named in the plan text.
        let (present, people) = self.chapter_people(&input["chapterPlan"]);
        let planned = input["chapterPlan"]["craft"].to_string();
        let corrections = self
            .corrections
            .iter()
            .filter(|correction| {
                correction["subject"]
                    .as_str()
                    .is_none_or(|subject| {
                        present.iter().any(|name| name == subject)
                            || (!people.iter().any(|name| name == subject)
                                && planned.contains(subject))
                    })
            })
            .collect::<Vec<_>>();
        if !corrections.is_empty() {
            input["ownerCorrections"] = json!(corrections);
        }
        input["chapterNumber"] = json!(self.chapter);
        input["recentChapters"] = json!(recent_chapters);
        // Who the story names as a person: their own traits come in only
        // when they are in the chapter.
        let (facts, omitted) = recall_for(&self.memories, &input["chapterPlan"]["craft"], &people);
        input["establishedFacts"] = json!(facts);
        if omitted > 0 {
            input["establishedFactsOmitted"] = json!({
                "count": omitted,
                "reason": "MEMORY_CONTEXT_BUDGET"
            });
        }
        // Round 10: looks and habits both latest chapters wrote are details
        // to stop dwelling on, not facts to bring in again.
        let mut details = input["avoidDetails"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        for detail in crate::work_memory::worn(&self.memories) {
            if !details.iter().any(|known| known == detail.as_str()) {
                details.push(json!(detail));
            }
        }
        if !details.is_empty() {
            input["avoidDetails"] = json!(details);
        }
        // Batch 38: each planned person carries the fixed pronoun and voice
        // the bible gives them, so the writer never cross-references the
        // bible mid-scene and misattributes a line.
        let mut plan = input["chapterPlan"].clone();
        for scene in plan["craft"]["scenes"].as_array_mut().into_iter().flatten() {
            for person in scene["people"].as_array_mut().into_iter().flatten() {
                let Some(name) = person["name"].as_str() else {
                    continue;
                };
                let Some(source) = bible_person(&self.bible, name) else {
                    continue;
                };
                if let Some(gender) = source["gender"].as_str() {
                    person["gender"] = json!(gender);
                }
                let voice = source["speechStyle"]
                    .as_str()
                    .or_else(|| source["innerVoiceStyle"].as_str());
                if let Some(voice) = voice {
                    person["voice"] = json!(voice);
                }
            }
        }
        input["chapterPlan"] = plan;
    }
}

impl ChapterPlanner {
    pub fn for_chapter(
        connection: &libsql_rusqlite::Connection,
        project_id: &str,
        chapter_id: &str,
        chapter_number: Option<u32>,
        allow_derived_bible: bool,
    ) -> Result<Self, String> {
        let chapter = chapter_number.unwrap_or(1);
        let mut direction = crate::book_direction::for_chapter(
            connection,
            project_id,
            chapter_id,
            i64::from(chapter),
        )?;
        let bible = match confirmed_bible(connection, project_id)? {
            Some(bible) => bible,
            None if allow_derived_bible => derived_bible(connection, project_id)?,
            None => {
                return Ok(Self {
                    craft: None,
                    direction,
                    chapter,
                });
            }
        };
        let prior =
            crate::repositories::craft::prior_plan_crafts(connection, project_id, chapter_id)
                .map_err(|error| error.to_string())?;
        let ledger = creation_ledger(&prior, &bible);
        if let Some(direction) = direction.as_mut() {
            direction["lastAppearances"] = last_appearances(&prior, &bible);
        }
        // WM-2d: what this chapter's stage and previous craft already name,
        // so the timeline can keep an older event that must not happen again.
        let focus = format!(
            "{}{}",
            direction.as_ref().map(Value::to_string).unwrap_or_default(),
            prior
                .last()
                .map(|(_, craft)| craft.to_string())
                .unwrap_or_default()
        );
        // The planner decides who appears, so everyone's traits may come in,
        // the last chapter's people first.
        let (established_facts, established_facts_omitted) = recall_for(
            &crate::repositories::work_memory::earlier_memories(
                connection, project_id, chapter_id,
            )?,
            prior.last().map_or(&Value::Null, |(_, craft)| craft),
            &[],
        );
        Ok(Self {
            craft: Some(CraftPlanning {
                corrections: owner_corrections(connection, project_id)?,
                bible,
                story_core: story_core(connection, project_id)?,
                ledger,
                established_facts,
                established_facts_omitted,
                event_timeline: crate::repositories::ops::event_timeline(
                    connection, project_id, chapter_id, 40, &focus,
                )
                .map_err(|error| error.to_string())?,
            }),
            direction,
            chapter,
        })
    }

    pub fn capability(&self) -> &'static str {
        if self.craft.is_some() {
            PLAN_CHAPTER_CRAFT
        } else {
            "PLAN_STRATEGY"
        }
    }

    /// Adds the story bible, the planner's view of the ledger and the chapter
    /// number to an r2 planning request.
    pub fn extend_input(&self, input: &mut Value) {
        if let Some(direction) = &self.direction {
            input["volumeDirection"] = direction.clone();
            // Before the last stage the direction holds no climax.
            if direction.get("climax").is_none() {
                let current = direction["currentStage"]["taskId"].as_str().unwrap_or("");
                crate::book_direction::hide_volume_end(input, current);
            }
        }
        if let Some(craft) = &self.craft {
            input["storyBible"] = craft.bible.clone();
            let promise = opening_promise(&craft.story_core);
            if has_opening_promise(&promise) {
                input["openingPromise"] = promise;
            }
            input["creationLedger"] = prompt_ledger(&craft.ledger, i64::from(self.chapter));
            input["establishedFacts"] = json!(craft.established_facts);
            if craft.established_facts_omitted > 0 {
                input["establishedFactsOmitted"] = json!({
                    "count": craft.established_facts_omitted,
                    "reason": "MEMORY_CONTEXT_BUDGET"
                });
            }
            if !craft.event_timeline.is_empty() {
                input["eventTimeline"] = json!(craft.event_timeline);
            }
            input["chapterNumber"] = json!(self.chapter);
            if !craft.corrections.is_empty() {
                input["ownerCorrections"] = json!(craft.corrections);
            }
        }
    }

    /// The r2 checks against the whole ledger, with the horizon count among
    /// the problems so one replan fixes all of them (a plan without craft
    /// decisions is sent back too); nothing for r1 planning. Run before the
    /// contract so shape problems reach the planner for a replan.
    pub fn check_craft(&self, plan: &Value, horizon_capacity: i64) -> Result<(), String> {
        let Some(craft) = &self.craft else {
            return Ok(());
        };
        if !crate::chapter_craft::is_craft_plan(plan) {
            return Err(format!(
                "{PLAN_CRAFT_ERROR}:计划缺少 craft 写作决定，请按 chapter-plan.r2 返回"
            ));
        }
        let prior = craft.ledger["endings"]
            .as_array()
            .into_iter()
            .flatten()
            .rev()
            .take(RECENT_GOALS)
            .filter_map(|chapter| chapter["goal"].as_str());
        if crate::chapter_craft::goal_repeats(text(&plan["chapterGoal"]), prior) {
            return Err("B08_PLAN_GOAL_REPEATED".into());
        }
        let mut problems =
            plan_problems(plan, i64::from(self.chapter), &craft.bible, &craft.ledger);
        // VD-1g: a young stage is not finished in one chapter.
        problems.extend(self.direction.as_ref().and_then(|direction| {
            crate::book_direction::stage_goal_problem(direction, text(&plan["chapterGoal"]))
        }));
        if crate::planning::validate_chapter_plan_horizon(plan, horizon_capacity).is_err() {
            let (minimum, capacity) = crate::planning::horizon_slot_range(horizon_capacity);
            problems.push(format!(
                "horizonPreview 要有 {minimum} 到 {capacity} 条，每条都是 {{\"objective\":string,\"tentative\":true}}，这一版有 {} 条",
                plan["horizonPreview"].as_array().map_or(0, Vec::len)
            ));
        }
        problems.extend(crate::advisory_diagnostics::plan_layout_problems(plan));
        craft_result(problems)
    }

    /// The reminders for an r2 plan, as plan problems so they go into the
    /// plan reminder: the LD-8 shape and the VD-1d direction reminders;
    /// none for r1 planning.
    pub fn reminders(&self, plan: &Value) -> Vec<String> {
        let Some(craft) = &self.craft else {
            return Vec::new();
        };
        let on_stage = scene_people(&plan["craft"])
            .map(|person| text(&person["name"]))
            .collect::<BTreeSet<_>>();
        shape_reminder(plan, &craft.ledger)
            .into_iter()
            .chain(self.direction.iter().flat_map(|direction| {
                crate::book_direction::reminders(direction, &on_stage, i64::from(self.chapter))
            }))
            .chain(repeated_event_reminders(&craft.event_timeline, plan))
            .map(|reminder| format!("{PLAN_CRAFT_ERROR}:{reminder}"))
            .collect()
    }

    /// Runs `r1_check` for r1 planning only.
    pub fn check_r1(&self, r1_check: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        if self.craft.is_some() {
            Ok(())
        } else {
            r1_check()
        }
    }
}

/// Kinds of continuity detail the audit records for CRAFT v3 chapters
/// (CRAFT_V3_DESIGN §4.3): what later chapters must keep the same.
pub const CONTINUITY_KINDS: &[&str] = &[
    "HABIT",
    "PREFERENCE",
    "APPEARANCE",
    "OBJECT",
    "PLACE",
    "RELATION",
];
const MAX_DETAILS_PER_CHAPTER: usize = 15;
/// How many established facts the planner and the writer are given.
pub const MAX_ESTABLISHED_FACTS: usize = 40;
/// WM-G5: how many characters of subject and detail the established facts
/// may take in a chapter's context, so a long book (design §3.5) fits its
/// recall to what the chapter can carry instead of only its count.
pub const MAX_ESTABLISHED_FACT_CHARS: usize = 6_000;
const PLACE_FOLLOWING_CONTEXT_CHARS: usize = 160;

/// The continuity details of an audit reply that are complete, of a known
/// kind and quoted from the chapter body (whitespace ignored).
pub fn continuity_details(audit: &Value, body: &str) -> Vec<Value> {
    let squeeze = |text: &str| {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
    };
    let body = squeeze(body);
    audit["continuityDetails"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| CONTINUITY_KINDS.contains(&text(&item["kind"])))
        .filter(|item| !text(&item["subject"]).is_empty() && !text(&item["detail"]).is_empty())
        .filter(|item| {
            let quote = squeeze(text(&item["quote"]));
            !quote.is_empty() && body.contains(&quote)
        })
        .take(MAX_DETAILS_PER_CHAPTER)
        .map(|item| {
            let mut detail = text(&item["detail"]).to_string();
            if text(&item["kind"]) == "PLACE" {
                let quote = squeeze(text(&item["quote"]));
                let mut matches = body.match_indices(&quote);
                if let (Some((start, _)), None) = (matches.next(), matches.next()) {
                    let following: String = body[start + quote.len()..]
                        .chars()
                        .take(PLACE_FOLLOWING_CONTEXT_CHARS)
                        .collect();
                    if !following.is_empty() {
                        detail.insert_str(0, "审计引用的状态（可能早于章末）：");
                        detail.push_str(
                            "；引文后续原文（忽略空白，最多160字，可能有省略；未确认章末状态）：",
                        );
                        detail.push_str(&following);
                    }
                }
            }
            json!({"subject":text(&item["subject"]),"kind":text(&item["kind"]),"detail":detail})
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_threat_needs_event_a_story_time_and_how_the_opening_shows_it() {
        let complete = json!({
            "event":"债主今晚带人上门收走面馆",
            "deadline":"今晚十二点前",
            "onPage":"伙计把催债单拍在柜台上"
        });
        assert!(opening_threat_complete(&complete));
        // A vague deadline is not a point in story time.
        let vague = json!({
            "event":"债主今晚带人上门收走面馆",
            "deadline":"很快",
            "onPage":"伙计把催债单拍在柜台上"
        });
        assert!(!opening_threat_complete(&vague));
        // How the opening shows it is missing.
        let no_show = json!({
            "event":"债主今晚带人上门收走面馆",
            "deadline":"今晚十二点前",
            "onPage":""
        });
        assert!(!opening_threat_complete(&no_show));
    }

    #[test]
    fn plan_opening_threat_reads_the_root_and_the_nested_place() {
        let at_root = json!({"openingThreat":{"event":"债主上门"}});
        let nested = json!({"craft":{"openingThreat":{"event":"债主上门"}}});
        assert!(plan_opening_threat(&at_root).is_some());
        assert!(plan_opening_threat(&nested).is_some());
        assert!(plan_opening_threat(&json!({"openingThreat":null})).is_none());
        assert!(plan_opening_threat(&json!({"craft":{}})).is_none());
    }

    #[test]
    fn wm_g8_a_planned_event_already_recorded_is_a_reminder() {
        let timeline = json!([{
            "chapterNo":4,
            "subject":"沈砚",
            "outcome":"沈砚当着众人的面砸开铜锁"
        }]);
        let timeline = timeline.as_array().unwrap();
        let plan = json!({"craft":{"scenes":[{"events":["沈砚当着众人的面砸开铜锁"]}]}});
        assert_eq!(repeated_event_reminders(timeline, &plan).len(), 1);
        // The same act with a new consequence is a new event, not a repeat.
        let changed = json!({"craft":{"scenes":[{
            "events":["沈砚当着众人的面砸开铜锁，锁芯里抖出一卷旧契"]
        }]}});
        assert!(repeated_event_reminders(timeline, &changed).is_empty());
    }

    #[test]
    fn wm_g8_a_different_event_of_the_same_subject_is_not_flagged() {
        let timeline = json!([{
            "chapterNo":4,
            "subject":"沈砚",
            "outcome":"沈砚当着众人的面砸开铜锁"
        }]);
        let plan = json!({"craft":{"scenes":[{"events":["沈砚在码头把铜锁交给老董"]}]}});
        assert!(repeated_event_reminders(timeline.as_array().unwrap(), &plan).is_empty());
    }

    #[test]
    fn batch33_the_opening_promise_comes_from_the_story_core() {
        let core = json!({
            "protagonist":"林秋",
            "desire":"保住父亲留下的修表铺",
            "conflict":"商场要在一个月内拆掉整条老街",
            "readerPromise":"看一个手艺人用旧手艺一点点守住街坊"
        });
        let promise = opening_promise(&core);
        assert_eq!(
            promise["readerPromise"],
            json!("看一个手艺人用旧手艺一点点守住街坊")
        );
        assert_eq!(
            promise["firstPressure"],
            json!("商场要在一个月内拆掉整条老街")
        );
        let turn = text(&promise["threeChapterTurn"]);
        assert!(turn.contains("商场要在一个月内拆掉整条老街"), "{turn}");
        assert!(turn.contains("保住父亲留下的修表铺"), "{turn}");
        assert!(promise["allowedChanges"]
            .as_array()
            .is_some_and(|items| items.len() >= 4));
    }

    #[test]
    fn batch33_a_story_without_a_core_promises_nothing() {
        let promise = opening_promise(&Value::Null);
        assert!(text(&promise["firstPressure"]).is_empty());
        assert!(!has_opening_promise(&promise));
    }

    #[test]
    fn batch40_the_same_experiment_needs_a_stated_change() {
        let plan = json!({
            "chapterGoal":"陆照再试一次铜钉",
            "craft":{
                "scenes":[{"place":"松风亭断桩","people":[{"name":"陆照"},{"name":"赵大锤"}],
                           "events":["陆照把铜钉按进坑里，赵大锤的手跟着抽动"]}],
                "device":{"name":"铜钉","status":"NEW","howUsed":"按进坑里试手"},
                "newLosses":[]
            }
        });
        let ledger = json!({
            "endings":[{"chapter":8,"goal":"陆照试铜钉","after":"坑亮了",
                        "events":["陆照把铜钉按进坑里，赵大锤的手跟着抽动"]}],
            "lastChapterPlaces":["松风亭断桩"]
        });
        assert_eq!(experiment_repeat_problems(&plan, &ledger).len(), 1);
        // A stated new loss or an escalated device is the change the check asks for.
        let mut changed = plan.clone();
        changed["craft"]["newLosses"] = json!(["一年寿元"]);
        assert!(experiment_repeat_problems(&changed, &ledger).is_empty());
        let mut escalated = plan.clone();
        escalated["craft"]["device"]["status"] = json!("ESCALATED");
        assert!(experiment_repeat_problems(&escalated, &ledger).is_empty());
    }

    #[test]
    fn batch41_the_goal_and_hooks_survive_the_next_plan() {
        let bible = json!({"protagonist":{"name":"林满"},"cast":[]});
        let first = json!({
            "chapterGoal":"林满揪出调包货单",
            "craft":{
                "situationChange":{"before":"只管码头记账的小账房","after":"被彭三的人盯上的账房"},
                "spine":{"goal":"林满要查清彭三调包的两箱货","change":"林满当众扣下调包货单","cost":"姑妈的面馆被贴上借据"},
                "openLoops":[{"id":"L1-1","question":"少的两箱货去了哪里","openedChapter":1,"dueChapter":1}],
                "closedLoopIds":[],
                "conflictSignature":{"place":"江边码头","people":["林满","老董"],"action":"为少了两箱货争起来"},
                "endHook":"面馆门板上贴了一张借据",
                "scenes":[{"place":"江边码头","people":[{"name":"林满"}],"events":["林满和老董为少了两箱货争起来"]}]
            }
        });
        let ledger = creation_ledger(&[(1, first["craft"].clone())], &bible);
        let next = json!({
            "chapterGoal":"林满去彭三的账房对账",
            "chapterRole":"重要",
            "craft":{
                "situationChange":{"before":"被彭三的人盯上的账房","after":"拿到彭三漏账的抄本"},
                "spine":{"goal":"林满要查清彭三调包的两箱货","change":"彭三漏账的抄本落到林满手里","cost":"林满交出了父亲留下的账本"},
                "openLoops":[],
                "closedLoopIds":["L1-1"],
                "conflictSignature":{"place":"彭三的账房","people":["林满","彭三"],"action":"拿账本逼彭三认下第一箱货"},
                "endHook":"账房后窗被人从外面钉死",
                "scenes":[{"place":"彭三的账房","people":[{"name":"林满"}],"events":["林满把账本摊在彭三面前"]}]
            }
        });
        let problems = plan_problems(&next, 2, &bible, &ledger);
        assert!(!problems
            .iter()
            .any(|problem| problem.contains("钩子「L1-1」")));
        // Leaving the hook open past its due chapter is rejected.
        let mut late = next.clone();
        late["craft"]["openLoops"] =
            json!([{"id":"L1-1","question":"少的两箱货去了哪里","openedChapter":1,"dueChapter":8}]);
        late["craft"]["closedLoopIds"] = json!([]);
        let problems = plan_problems(&late, 2, &bible, &ledger);
        assert!(problems.iter().any(|problem| problem.contains("已到期")));
        // Dropping the hook entirely is rejected.
        late["craft"]["openLoops"] = json!([]);
        let problems = plan_problems(&late, 2, &bible, &ledger);
        assert!(problems.iter().any(|problem| problem.contains("被丢掉了")));
        // Repeating the same conflict signature is rejected.
        let mut same = next.clone();
        same["craft"]["conflictSignature"] =
            json!({"place":"江边码头","people":["林满","老董"],"action":"为少了两箱货争起来"});
        let problems = plan_problems(&same, 2, &bible, &ledger);
        assert!(problems
            .iter()
            .any(|problem| problem.contains("主冲突和第 1 章几乎相同")));
        // A changed goal without closing the old one is rejected.
        let mut drifted = next.clone();
        drifted["craft"]["spine"]["goal"] = json!("林满改去查彭三的账本");
        drifted["craft"]["closedLoopIds"] = json!([]);
        let problems = plan_problems(&drifted, 2, &bible, &ledger);
        assert!(problems
            .iter()
            .any(|problem| problem.contains("spine.goal 从")));
    }

    #[test]
    fn opening_chapters_cannot_skip_the_change_or_the_first_pressure() {
        let plan = json!({
            "chapterGoal":"林满去码头对账",
            "chapterRole":"重要",
            "craft":{
                "situationChange":{"before":"只管码头记账的小账房","after":"被彭三的人盯上的账房"},
                "endHook":"门外响起第二遍敲门声",
                "scenes":[{"place":"江边码头","people":[{"name":"林满"}],"events":["林满把账本摊在彭三面前"]}]
            }
        });
        let problems = plan_problems(&plan, 2, &json!({}), &json!({}));
        assert!(problems
            .iter()
            .any(|problem| problem.starts_with(STRUCTURAL_MARK) && problem.contains("主角的具体变化")));
        // Later chapters do not take the opening change.
        let problems = plan_problems(&plan, 4, &json!({}), &json!({}));
        assert!(!problems
            .iter()
            .any(|problem| problem.contains("主角的具体变化")));
        // The first chapter must write its opening pressure on the page.
        let problems = plan_problems(&plan, 1, &json!({}), &json!({}));
        assert!(problems
            .iter()
            .any(|problem| problem.starts_with(STRUCTURAL_MARK) && problem.contains("开篇压力")));
        // Reported as structural, so the lenient last pass cannot write it.
        let error = check_craft_plan(&plan, 2, &json!({}), &json!({})).unwrap_err();
        assert!(error.starts_with(PLAN_STRUCTURE_ERROR), "{error}");
    }

    #[test]
    fn batch43_an_unpaid_due_hook_is_not_accepted_leniently() {
        let bible = json!({"protagonist":{"name":"林满"},"cast":[]});
        let first = json!({
            "chapterGoal":"林满揪出调包货单",
            "craft":{
                "situationChange":{"before":"只管码头记账的小账房","after":"被彭三的人盯上的账房"},
                "spine":{"goal":"林满要查清彭三调包的两箱货","change":"林满当众扣下调包货单","cost":"姑妈的面馆被贴上借据"},
                "openLoops":[{"id":"L1-1","question":"少的两箱货去了哪里","openedChapter":1,"dueChapter":2}],
                "closedLoopIds":[],
                "conflictSignature":{"place":"江边码头","people":["林满","老董"],"action":"为少了两箱货争起来"},
                "endHook":"面馆门板上贴了一张借据",
                "scenes":[{"place":"江边码头","people":[{"name":"林满"}],"events":["林满和老董为少了两箱货争起来"]}]
            }
        });
        let ledger = creation_ledger(&[(1, first["craft"].clone())], &bible);
        // The plan pushes the due hook to a later chapter instead of paying it.
        let mut late = json!({
            "chapterGoal":"林满去彭三的账房对账",
            "chapterRole":"重要",
            "craft":{
                "situationChange":{"before":"被彭三的人盯上的账房","after":"拿到彭三漏账的抄本"},
                "spine":{"goal":"林满要查清彭三调包的两箱货","change":"抄本落到林满手里","cost":"林满交出了父亲的账本"},
                "openLoops":[],
                "closedLoopIds":[],
                "conflictSignature":{"place":"彭三的账房","people":["林满","彭三"],"action":"拿账本逼彭三认下第一箱货"},
                "endHook":"账房后窗被人从外面钉死",
                "scenes":[{"place":"彭三的账房","people":[{"name":"林满"}],"events":["林满把账本摊在彭三面前"]}]
            }
        });
        late["craft"]["openLoops"] =
            json!([{"id":"L1-1","question":"少的两箱货去了哪里","openedChapter":1,"dueChapter":8}]);
        let error = check_craft_plan(&late, 2, &bible, &ledger).unwrap_err();
        assert!(error.starts_with(PLAN_STRUCTURE_ERROR), "{error}");
        assert!(error.contains("已到期"), "{error}");
    }

    #[test]
    fn batch43_a_closed_hook_leaves_the_open_list() {
        let mut plan = json!({
            "craft":{
                "closedLoopIds":["L1"],
                "openLoops":[{"id":"L1"},{"id":"L2"}]
            }
        });
        drop_closed_loops(&mut plan);
        let ids = plan["craft"]["openLoops"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|item| item["id"].as_str().unwrap_or_default())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        assert_eq!(ids, vec!["L2"]);
    }

    #[test]
    fn batch1_a_goal_still_written_as_steps_is_not_accepted_leniently() {
        let scripts = "沈砚先到旧库房，用改锥撬开第三块地板，取出藏着的U盘，再绕到后巷回到车里，逐页比对那份名单，确认之后才收起来。";
        assert!(direction_length_problem(&json!({"chapterGoal":scripts})).is_some());
        let direction = "沈砚拿到名单，却发现自己也在上面。";
        assert!(direction_length_problem(&json!({"chapterGoal":direction})).is_none());
    }

    #[test]
    fn round90_endings_on_the_same_thing_repeat_even_when_worded_differently() {
        let names = ["沈砚", "陈默"];
        let third = "沈砚站在B区旧库房通道口，把那截蓝丝带缠上左手小指。远处社区公告栏方向，陈默正踩着凳子贴新纸，喷漆枪又一次晃了。";
        let fourth = "沈砚把缠满蓝丝带的左手按在消防栓锈面上，七道浅痕与刮擦痕严丝合缝。远处公告栏方向，喷漆枪又晃了一下。";
        assert_eq!(
            shared_thing_outside_places(third, fourth, &names, &[]).as_deref(),
            Some("蓝丝带")
        );
        let other = "沈砚把U盘塞回口袋，抽出单子对着灯光，签字栏铝痕微微发亮。";
        assert_eq!(shared_thing_outside_places(third, other, &names, &[]), None);
        assert_eq!(
            shared_thing_outside_places("陈默正在门口", "陈默正在门口", &names, &[]),
            None
        );
        assert_eq!(
            shared_thing_outside_places("他抬起头，推开门", "她抬起头，推开门", &names, &[]),
            None
        );
    }

    #[test]
    fn wm2c_the_story_bible_reaches_a_chapter_far_into_the_book() {
        // World rules and identity live in the story bible, which every
        // planning request carries whole, so neither decays with distance.
        let planner = ChapterPlanner {
            craft: Some(CraftPlanning {
                bible: json!({"world":{"rule":"能力每次使用都会失去一段记忆"}}),
                story_core: Value::Null,
                ledger: json!({}),
                established_facts: Vec::new(),
                established_facts_omitted: 0,
                corrections: Vec::new(),
                event_timeline: Vec::new(),
            }),
            direction: None,
            chapter: 800,
        };
        let mut input = json!({});
        planner.extend_input(&mut input);
        assert_eq!(
            input["storyBible"]["world"]["rule"],
            "能力每次使用都会失去一段记忆"
        );
        assert_eq!(input["chapterNumber"], 800);
    }

    #[test]
    fn batch38_planned_people_carry_the_bible_gender_and_voice() {
        let writer = WritingContext {
            bible: json!({
                "protagonist":{"name":"林晚","gender":"女","innerVoiceStyle":"短句，爱反问"},
                "antagonist":{"name":"周维真","gender":"男"},
                "cast":[{"name":"老董","gender":"男","speechStyle":"慢，爱用旧词"}]
            }),
            style_card: None,
            story_core: Value::Null,
            memories: Vec::new(),
            corrections: Vec::new(),
            chapter: 4,
        };
        let mut input = json!({"chapterPlan":{"craft":{"scenes":[{"people":[
            {"name":"林晚","wants":"拿回账本","hides":"怕被认出","whyHere":"取东西"},
            {"name":"老董","wants":"拦住她","hides":"知道内情","whyHere":"守门"}
        ]}]}}});
        writer.extend_render_input(&mut input, &[]);
        let people = input["chapterPlan"]["craft"]["scenes"][0]["people"]
            .as_array()
            .unwrap();
        assert_eq!(people[0]["gender"], "女");
        assert_eq!(people[0]["voice"], "短句，爱反问");
        assert_eq!(people[1]["gender"], "男");
        assert_eq!(people[1]["voice"], "慢，爱用旧词");
    }

    #[test]
    fn batch74_every_scene_needs_one_landmark_the_prose_can_reuse() {
        let mut plan = json!({
            "chapterGoal":"林满拿到调包货单",
            "craft":{
                "situationChange":{"before":"只管码头记账的小账房","after":"被彭三的人盯上的账房"},
                "spine":{"goal":"林满要查清彭三调包的两箱货","change":"调包货单被当众揭开","cost":"姑妈的面馆被贴上借据"},
                "endHook":"面馆门板上贴了一张借据",
                "scenes":[
                    {"place":"江边码头","people":[{"name":"林满"}],"events":["林满和老董为少了两箱货争起来"]},
                    {"place":"姑妈的面馆","people":[{"name":"林满"}],"events":["林满在门板上发现一张借据"]}
                ],
                "landmarks":[
                    {"scene":1,"action":"把货单拍在老董面前的秤台上","newConsequence":"老董被当众揭开调包"},
                    {"scene":2,"action":"揭下门板上的借据折进袖口","newConsequence":"面馆被贴上借据，林满必须筹钱"}
                ]
            }
        });
        let problems = plan_problems(&plan, 4, &json!({}), &json!({}));
        assert!(
            !problems.iter().any(|problem| problem.contains("landmark")),
            "{problems:?}"
        );
        // A missing scene landmark is reported by scene number.
        plan["craft"]["landmarks"] = json!([{"scene":1,"action":"把货单拍在老董面前的秤台上","newConsequence":"老董被当众揭开调包"}]);
        let problems = plan_problems(&plan, 4, &json!({}), &json!({}));
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("landmarks 缺少第 2 场")),
            "{problems:?}"
        );
        // S2-4 G3: every scene states what permanently changes, not only the
        // on-page action; a missing consequence is a plan-shape error.
        plan["craft"]["landmarks"] = json!([
            {"scene":1,"action":"把货单拍在老董面前的秤台上"},
            {"scene":2,"action":"揭下门板上的借据折进袖口","newConsequence":"面馆被贴上借据"}
        ]);
        let problems = plan_problems(&plan, 4, &json!({}), &json!({}));
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("newConsequence")),
            "{problems:?}"
        );
        // S2-4 G7: placeholder names are rejected at plan time.
        plan["craft"]["landmarks"] = json!([
            {"scene":1,"action":"把货单拍在老董面前的秤台上","newConsequence":"老董被当众揭开调包"},
            {"scene":2,"action":"揭下门板上的借据折进袖口","newConsequence":"面馆被贴上借据"}
        ]);
        plan["craft"]["scenes"][0]["people"] = json!([{"name":"保安甲"}]);
        let problems = plan_problems(&plan, 4, &json!({}), &json!({}));
        assert!(
            problems.iter().any(|problem| problem.contains("占位人名")),
            "{problems:?}"
        );
        plan["craft"]["scenes"][0]["people"] = json!([{"name":"林满"}]);
        // Owner decision 2026-12-14: a vague or script-like action is judged
        // by the model on the finished prose, not rejected by character
        // count here, so it stays a plan problem only in shape.
        plan["craft"]["landmarks"] = json!([
            {"scene":1,"action":"他感到不对","newConsequence":"林满意识到货单被人动过"},
            {"scene":2,"action":"林满先把货单折好塞进内袋，再绕到后巷看清身后有没有人跟着，最后回到面馆才把借据揭下来","newConsequence":"面馆被贴上借据，林满必须筹钱保店"}
        ]);
        let problems = plan_problems(&plan, 4, &json!({}), &json!({}));
        assert!(
            !problems.iter().any(|problem| problem.contains("landmark")),
            "{problems:?}"
        );
        // No landmarks at all: the plan cannot be checked against.
        plan["craft"].as_object_mut().unwrap().remove("landmarks");
        let problems = plan_problems(&plan, 4, &json!({}), &json!({}));
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("缺少 landmarks")),
            "{problems:?}"
        );
    }

    #[test]
    fn owner_20261210_a_derived_bible_uses_the_blueprint_and_leaves_unknowns_empty() {
        let blueprint = json!({
            "coreConflict":"五国混战，礼崩乐坏",
            "mechanismBoundary":"身份沉浸的代价是记忆变淡",
            "protagonistDirection":"想爬到最高位"
        });
        let core = json!({"desire":"稳住日子","mechanism":"旧机制"});
        let bible = derived_bible_from(&blueprint, &core);
        assert_eq!(bible["derived"], true);
        assert_eq!(bible["normalWorld"], "五国混战，礼崩乐坏");
        assert_eq!(bible["mechanism"], "身份沉浸的代价是记忆变淡");
        assert_eq!(bible["protagonist"]["desire"], "想爬到最高位");
        assert_eq!(bible["protagonist"]["name"], "");
        assert!(bible["cast"].as_array().unwrap().is_empty());
        assert!(bible["openingArc"].as_object().unwrap().is_empty());

        // Without a selected blueprint the story core still supplies what it has.
        let bible = derived_bible_from(&Value::Null, &core);
        assert_eq!(bible["normalWorld"], "");
        assert_eq!(bible["mechanism"], "旧机制");
        assert_eq!(bible["protagonist"]["desire"], "稳住日子");
    }

    #[test]
    fn owner_20261227_a_plan_cannot_delete_what_its_end_hook_still_holds() {
        // Real chapter 5 sample: the loss and after-state say the only photo
        // was permanently deleted while endHook still hovers over its delete
        // key. The old check missed it and the renderer restated both.
        let plan = json!({
            "chapterGoal":"沈砚确认笔记末页撕痕可以触发可验证的音频片段。",
            "craft":{
                "endHook":"‘铅含量超标四十七倍’八个字落地，他指尖悬在手机相册删除键上方——那张姐姐抱着幼年自己的合影。",
                "newLosses":["手机中唯一一张姐姐怀抱幼年自己的合影"],
                "spine":{
                    "goal":"验证笔记来源",
                    "change":"沈砚第一次相信姐姐留下的记录指向活人",
                    "cost":"他永久删除了手机里唯一一张姐姐抱着幼年自己的合影，且无法再通过任何数字途径重建该图像"
                },
                "situationChange":{
                    "before":"沈砚手中有姐姐留下的旧物",
                    "after":"沈砚获得首段可验证音频片段；他永久删除手机中唯一一张姐姐怀抱幼年自己的合影；视野噪点增至五处"
                }
            }
        });
        let problems = plan_self_consistency_problems(&plan);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("结尾钩子和本章损失对不上"));

        // A hook after the deletion, or a loss that is not irreversible, is fine.
        let mut fixed = plan.clone();
        fixed["craft"]["endHook"] =
            json!("相册里那张姐姐抱着幼年自己的合影变成一块空白占位，他把手机扣在方向盘上。");
        assert!(plan_self_consistency_problems(&fixed).is_empty());

        let mut withheld = plan.clone();
        withheld["craft"]["spine"]["cost"] = json!("他犹豫要不要删掉那张合影");
        withheld["craft"]["situationChange"]["after"] = json!("他还没删掉那张合影，心里很乱");
        assert!(plan_self_consistency_problems(&withheld).is_empty());

        // An unrelated lasting object in the hook is not dragged into it.
        let mut unrelated = plan.clone();
        unrelated["craft"]["endHook"] =
            json!("父亲留下的怀表还在他口袋里，秒针停在离开码头的那一刻。");
        assert!(plan_self_consistency_problems(&unrelated).is_empty());
    }
}
