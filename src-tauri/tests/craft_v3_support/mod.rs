//! Shared fixtures of the CRAFT v3 end-to-end tests: a story bible, r2
//! plans that pass the checks, and a project taken through story-bible
//! confirmation.
#![allow(dead_code)]

use ai_novel_production_system_core::commands::{
    execute_command_impl, query_craft_setup_impl, query_story_directions_impl, KernelState,
};
use serde_json::{json, Value};

pub const NOW: &str = "2026-10-24T09:00:00Z";

pub fn bible() -> Value {
    json!({
        "angle":"侧重市井人情与代价",
        "normalWorld":"林满在江边码头记账，每天清点货单、和船老大讨价还价，傍晚去姑妈的面馆帮工。",
        "mechanism":{"experience":"触碰旧物时会先听见物主最后一次说话的声音。","rules":[
            {"rule":"每听一次旧物就忘掉自己一天的记忆","numbers":"一次一天，每日最多三次","howReadersSeeIt":"第二天对着账本想不起自己记过的一笔"},
            {"rule":"旧物离开原主超过一年就听不见","numbers":"一年为限","howReadersSeeIt":"当铺里的旧表一声不响"}]},
        "protagonist":{"name":"林满","gender":"男","personality":"嘴硬心软，算账极细","flaw":"凡事先算代价","wantsNow":"赎回姑妈的面馆","humorStyle":"一本正经地抠字眼","innerVoiceStyle":"像给自己记账，先列数再下结论"},
        "emotionalAnchor":{"object":"姑妈补过三次的围裙","memorySummary":"十岁发烧时姑妈守了他一夜"},
        "antagonist":{"name":"彭三","gender":"男","position":"码头放贷的二当家","wants":"吞下面馆那块地","method":"借据和打手"},
        "cast":[
            {"name":"阿秋","gender":"女","role":"面馆伙计","relation":"发小","privateAgenda":"想去城里学厨","speechStyle":"话少，开口就呛人","contrastWithProtagonist":"冲动","firstAppears":1},
            {"name":"老董","gender":"男","role":"船老大","relation":"主顾","privateAgenda":"欠彭三的钱","speechStyle":"满嘴俗语","contrastWithProtagonist":"认命","firstAppears":1}],
        "openingArc":[
            {"chapter":1,"direction":"账目里出现一笔对不上的货","protagonistWin":"当场揪出调包的货单"},
            {"chapter":2,"direction":"彭三上门催债","protagonistWin":"用旧物的声音找到借据漏洞"},
            {"chapter":3,"direction":"林满主动设局","protagonistWin":"让彭三的人当众认下假账"}]
    })
}

pub fn person(name: &str) -> Value {
    json!({"name":name,"wants":"把这笔账弄个明白","hides":"自己心里另有打算","whyHere":"每天这个时辰都在这里"})
}

/// Batch 74: the one action each scene must show, word for word; the prose
/// fixtures below carry these so the plan gate finds them on the page.
pub fn landmark_actions(chapter: i64) -> (String, String) {
    let chapter = chapter.rem_euclid(4);
    let pair = match chapter {
        1 => ("把调包的货单拍在老董的秤台上", "把借据从门板上揭下来折进袖口"),
        2 => ("把湿透的账本摊在灶台边上烘干", "把断掉的封条收进铁盒压住"),
        3 => ("把催债单折成小方块塞进灯座", "把钥匙丢进熬药的砂锅里"),
        _ => ("把旧照片反扣在柜台玻璃下", "把借据撕成两半丢进灶膛"),
    };
    (pair.0.to_owned(), pair.1.to_owned())
}

/// Batch 73/74: a body inside the chapter's length range that carries the
/// chapter's landmark actions. A short fixture body scores zero on pacing and
/// is held by the quality gate before the plan gate can be exercised.
pub fn ranged_body(input: &Value) -> String {
    let chapter = input["chapterNumber"].as_i64().unwrap_or(1);
    let minimum = input
        .pointer("/chapterLengthRange/min")
        .and_then(Value::as_i64)
        .unwrap_or(1800);
    let target = minimum + 200;
    let (first, second) = landmark_actions(chapter);
    let mut lines = vec![format!("林满{first}。"), format!("林满{second}。")];
    let mut index = 0i64;
    while lines
        .iter()
        .map(|line| line.chars().count() as i64)
        .sum::<i64>()
        < target
    {
        let base = 0x4e00 + (chapter - 1).rem_euclid(3) as u32 * 4000 + (index * 20) as u32;
        let filler = (0..18)
            .filter_map(|step| char::from_u32(base + step))
            .collect::<String>();
        lines.push(match index % 17 {
            0 => format!("{filler}？"),
            5 => format!("{filler}……"),
            11 => format!("{filler}！"),
            _ => format!("{filler}。"),
        });
        index += 1;
    }
    // Keep most short paragraphs for the style card, but make every fifth
    // paragraph carry two sentences so the fixture is not the all-storyboard
    // shape G6 rejects.
    let mut grouped = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        if index % 5 == 4 && index + 1 < lines.len() {
            grouped.push(format!("{}{}", lines[index], lines[index + 1]));
            index += 2;
        } else {
            grouped.push(lines[index].clone());
            index += 1;
        }
    }
    grouped.join("\n")
}

/// A plan for `chapter` that passes the r2 checks; `vague` makes it fail.
/// VD-1e: each chapter moves past the goals before it.
const GOALS: [&str; 3] = [
    "林满揪出调包的货单",
    "林满在当铺找到借据的漏洞",
    "林满逼彭三的人当众认账",
];

pub fn craft_plan(input: &Value, chapter: i64, vague: bool) -> Value {
    let places = [
        ["江边码头", "姑妈的面馆"],
        ["当铺后院", "渡口"],
        ["彭三的账房", "江边码头"],
    ];
    let per_scene = input
        .pointer("/chapterLengthRange/min")
        .and_then(Value::as_i64)
        .map(|min| min / 2 + 50)
        .unwrap_or(950);
    let scene = |place: &str| {
        json!({"place":place,"people":[person("林满"),person("老董")],"conflict":format!("两人对第{chapter}笔账各执一词"),
            "events":[format!("林满和老董为第{chapter}笔账争到各退一步")],"readerQuestion":format!("第{chapter}章这笔账到底是谁做的手脚"),"estimatedCharacters":per_scene})
    };
    let (first_landmark, second_landmark) = landmark_actions(chapter);
    let mut plan = json!({
        "payloadSchema":"chapter-plan.r2",
        "chapterId":input["chapterId"],
        "chapterTitle":format!("假账第{chapter}次对不上"),
        "compiledFromProjectRevision":input["compiledFromProjectRevision"],
        "compiledFromStateDigest":input["compiledFromStateDigest"],
        "contextManifestRef":input["contextManifestRef"],
        "chapterGoal":GOALS[(chapter as usize - 1) % GOALS.len()],
        "activeTaskRefs":[],"continuityActions":[],"requiredStateOutcomes":[],"forbiddenTransitions":[],
        "knowledgeBoundaries":[],"reservationRefs":[],
        "horizonPreview":[
            {"slotNo":1,"objective":"推进当前行动","tentative":true},
            {"slotNo":2,"objective":"观察行动后果","tentative":true},
            {"slotNo":3,"objective":"准备下一冲突","tentative":true}],
        "craft":{
            "bigTurn":format!("第{chapter}章林满发现彭三的人动过货单"),
            "smallDiscovery":format!("第{chapter}章老董的账本上写着“欠彭三”"),
            "protagonistWin":format!("第{chapter}章林满当众把假账揪了出来"),
            "device":{"name":"听旧物","status":if chapter == 1 {"NEW"} else {"ESCALATED"},"howUsed":format!("第{chapter}次{}", ["摸到货箱上的麻绳，听见调包人的说话声","隔着一层木板，听见旧物里的回声","把旧物贴在耳边，听见三天前的脚步","握住旧物，看见上一任主人的手势","旧物压在掌心，听见船底的划水声"][((chapter - 1) as usize) % 5])},
            "warmth":if vague {"温暖".to_string()} else {format!("第{chapter}章姑妈在灶上给他留了一碗面")},
            "emotionalBeat":format!("第{chapter}章他看见姑妈围裙上又多了一块补丁"),
            "situationChange":{"before":format!("第{chapter}章开头只管记账"),"after":format!("第{chapter}章结尾被彭三盯上")},
            "scenes":[scene(places[(chapter - 1) as usize][0]),scene(places[(chapter - 1) as usize][1])],
            "newLosses":[format!("第{chapter}章失去一天的记忆")],
            // Batch 41: one stable goal, one hook per chapter, prior hooks
            // paid off, and a conflict signature that moves with the chapter.
            "spine":{
                "goal":"林满要查清彭三调包的两箱货",
                "change":format!("第{chapter}章林满追回第{chapter}箱货"),
                "cost":format!("第{chapter}章失去一段记忆")
            },
            "openLoops":[{"id":format!("L{chapter}"),"question":format!("第{chapter}章的账是谁做的手脚"),"openedChapter":chapter,"dueChapter":chapter + 2}],
            "closedLoopIds":(1..chapter).map(|prior| format!("L{prior}")).collect::<Vec<_>>(),
            "conflictSignature":{"place":places[(chapter - 1) as usize][0],"people":["林满","老董"],"action":format!("第{chapter}章为第{chapter}笔账争执")},
            "landmarks":[
                {"scene":1,"action":first_landmark,"newConsequence":format!("第{chapter}章第一场的局面被改变")},
                {"scene":2,"action":second_landmark,"newConsequence":format!("第{chapter}章第二场的局面被改变")}],
            // Each chapter ends on its own picture (real run round 9: the
            // same object at the end of chapter after chapter is a repeat).
            "endHook":format!("第{chapter}章{}", ["面馆门板上贴了一张新的借据", "码头栈桥下漂来半截船桨", "当铺柜台里多了一只铜秤砣", "祠堂供桌上的香灰被人划开", "渡口石阶上留着湿脚印"][((chapter - 1) % 5) as usize])
        }
    });
    // QC-1.2: chapter 1 names the danger closing in on the protagonist.
    if chapter == 1 {
        plan["openingThreat"] = json!({
            "event":"彭三要收走姑妈的面馆抵债",
            "deadline":"三天后的月底",
            "onPage":"彭三的伙计把催债单拍在面馆柜台上"
        });
    }
    plan
}

/// The story-directions fixture output.
pub fn directions_output() -> Value {
    let pitches = (0..3)
        .map(|index| {
            let mut pitch = json!({"name":format!("方向 {index}")});
            for field in [
                "promise",
                "protagonistDesire",
                "mechanism",
                "worldConflict",
                "longArc",
                "openingHook",
                "volumeGoal",
                "commercialEdge",
                "originality",
                "difficulty",
                "failureRisk",
            ] {
                pitch[field] = json!(format!("{field} {index}"));
            }
            pitch
        })
        .collect::<Vec<_>>();
    json!({"pitches":pitches})
}

/// An audit that finds no change.
pub fn audit_no_change() -> Value {
    json!({
        "qualityFindings":[],"canonCandidates":[],"knowledgeCandidates":[],
        "continuityCandidates":[],"taskProgressCandidates":[],
        "revealedReservationRefs":[],"evidenceRanges":[],
        "auditCompleteness":"COMPLETE_NO_CHANGE","unresolvedHard":false
    })
}

pub fn command(
    state: &KernelState,
    project_id: &str,
    id: &str,
    kind: &str,
    payload: Value,
) -> Value {
    execute_command_impl(
        state,
        json!({
            "type":kind,"commandId":id,"idempotencyKey":format!("{id}:key"),"projectId":project_id,
            "expectedRevision":state.manager.project_revision(project_id).unwrap(),
            "requestedAt":NOW,"payload":payload
        }),
    )
    .unwrap_or_else(|error| panic!("{kind} failed: {error}"))
}

/// Creates a project and takes it through story directions, story core and
/// a confirmed story bible; returns its id.
pub fn project_with_confirmed_bible(state: &KernelState, prefix: &str) -> String {
    let created = execute_command_impl(state, json!({
        "type":"project_create_from_idea","commandId":format!("{prefix}:create"),
        "idempotencyKey":format!("{prefix}:create:key"),"requestedAt":NOW,
        "payload":{"title":"码头账房","idea":"码头账房能听见旧物的声音。","platform":"番茄小说","mode":"DIRECTOR","tags":["年代"]}
    }))
    .unwrap();
    let project_id = created["projectId"].as_str().unwrap().to_owned();
    command(
        state,
        &project_id,
        &format!("{prefix}:directions"),
        "story_directions_generate",
        json!({}),
    );
    let directions = query_story_directions_impl(
        state,
        json!({"projectId":project_id,"scope":"PROJECT","pageSize":10}),
    )
    .unwrap();
    command(
        state,
        &project_id,
        &format!("{prefix}:select"),
        "pitch_select",
        json!({"pitchIds":[directions["pitches"][0]["id"]]}),
    );
    command(
        state,
        &project_id,
        &format!("{prefix}:setup"),
        "story_setup_save",
        json!({"storyCore":{
        "protagonist":"林满","desire":"赎回姑妈的面馆","mechanism":"听旧物要付出记忆",
        "conflict":"彭三要吞面馆","readerPromise":"每章用账目和旧物赢一局","forbiddenReveals":[]}}),
    );
    command(
        state,
        &project_id,
        &format!("{prefix}:bible"),
        "story_bible_generate",
        json!({}),
    );
    let candidate = query_craft_setup_impl(state, json!({"projectId":project_id})).unwrap()
        ["storyBible"]["candidates"][0]
        .clone();
    command(
        state,
        &project_id,
        &format!("{prefix}:bible-confirm"),
        "story_bible_confirm",
        json!({"candidateId":candidate["id"],"bible":candidate}),
    );
    // S0-C: deterministic fixture prose has a plain ending; keep the legacy
    // balanced policy here so these flows test their own contracts. Strict
    // quality-policy behaviour is covered by dedicated tests.
    let connection = state.manager.open(&project_id, "craft-support", NOW).unwrap();
    connection
        .execute(
            "INSERT INTO project_settings(project_id,setting_key,setting_value,updated_at) VALUES (?1,'qualityPolicy','\"balanced\"',?2) ON CONFLICT(project_id,setting_key) DO UPDATE SET setting_value=excluded.setting_value,updated_at=excluded.updated_at",
            libsql_rusqlite::params![&project_id, NOW],
        )
        .unwrap();
    project_id
}
