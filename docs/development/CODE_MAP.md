# 墨衡代码地图与排查手册（Living Doc）

最后更新：2026-12-09（批次 50：表治理）
维护规则：每个批次结束前更新本文件；新增模型能力、闸门、错误码、数据表时必须补表。行号会漂移，优先按“文件 + 函数名/符号”定位；本文中的行号以 2026-12-08 为准。

相关文档：
- 数据表地图与死表台账：`docs/development/TABLE_MAP.md`（所有表的作用/读写/状态）
- 架构与分层：`docs/code-wiki/01-架构总览.md` ~ `07-模块索引与依赖规则.md`
- 运行时架构权威：`docs/architecture/Narrative_Runtime_Architecture_Amendment_R1_FROZEN.md`
- 生产与验收规则：`docs/development/PRODUCTION_RULES.md`
- 质量治理历史：`docs/development/QUALITY_CONTROL_DESIGN.md`
- 待办与批次：`docs/development/BACKLOG.md`

---

## 0. 30 秒定位

| 症状 | 先看这里 |
| --- | --- |
| 本章一直不通过、反复重试 | `production.rs` 的 `run_chapter_production_inner`，按错误码查第 4 节 |
| 正文和前章大段一样 | 写手输入 `recentCommittedProse`（第 2 节）+ `copied_prior_span` + 复核 `errors` |
| 字数总是不对 | `chapter_length` 区间、`ADJUST_CHAPTER_LENGTH` 轮次、`CUT_CHAPTER`、`B08_RENDER_LENGTH_OUT_OF_RANGE` |
| 质量分低但说不出哪里差 | `chapter_quality::evaluate` 只统计上游 finding code，见第 5 节 |
| 作者改了要求但正文没变 | 纠正的 `subject` 过滤，见第 2.3 节（已知缺陷 G2） |
| 十章验收“通过”但正文不能看 | 验收只证明流程与回执，正文质量是 `REVIEW_REQUIRED`，见第 5 节 |
| 章被扣下等人工 | `hold_continuity_candidate` + `B08_NARRATIVE_REVIEW_REQUIRED`，见第 4 节；若是 `repeated_event` 先看 G8（已修，见第 6 节） |
| 想知道作品到底记住了什么 | `query_memory_view`（只读），见第 10 节 |
| 记忆没生效 / 细节没召回 | `work_memory` 的两章门槛与写腻，见第 10 节 |
| 真实链路第一次调用就失败 | 钥匙串/接口配置，`provider-settings.json` 的 `secretStatus` |

---

## 1. 一章的生产链

入口与阶段（符号为准）：

| 阶段 | 入口/所有者 | 产物 | 关键校验 |
| --- | --- | --- | --- |
| 命令 | `commands.rs` 的 `production_start` 分支 → `production::run_chapter_production` | CHAPTER job | 幂等、项目修订号、章节可生产状态 |
| CONTEXT | `production.rs` `run_chapter_production_inner` 前段 | `ContextManifest` | 硬预算、必需资料完整 |
| PLAN | `craft_plan.rs` / `PLAN_CHAPTER_CRAFT` | `ChapterPlan`（r2） | `plan_problems`、`PLAN_STRUCTURE_ERROR`、方向长度、目标重复 |
| RENDER | `production.rs` 渲染段 / `RENDER_CHAPTER_CRAFT` | 正文初稿 | 字数区间、`copied_sentence_findings`、`copied_span_findings` |
| CANDIDATE | 正文 + 计划 + 审计上下文 | `ChapterCandidate` | 长度调整、删句、改写循环、连续性复核 |
| AUDIT | `AUDIT_EXTRACT` | `ReviewReport`、事实候选、`contractVerdicts` | 引文定位、契约核对、审计完整性 |
| GATE | `chapter_quality::evaluate` + 最终校验 | `NarrativeQualityReport` | 硬伤、连续性 blocker、分数阈值 |
| COMMIT | `CommitBundle` + `commit/final_gate.rs` | `FinalChapter`、`ProductionReceipt` | 正式版本、回执、质量状态 |
| RECONCILE | 运行时与投影 | 状态回读 | 进度可从库重开回读 |

关键事实：
- 一章的运行状态由 durable job 管理；失败会记 `FAILED` 与错误码，重试可复用与当前章纲匹配的检查点。
- 检查点结构是 `ChapterProseCheckpoint`（`input_digest / body / body_digest / renderer / prose_run_ids / craft_skills`）；只有 `input_digest` 相同、且没有连续性暂停时才复用。
- 暂停不是失败：连续性确证 blocker 或硬事实未修掉时，候选被保存为待复核，命令返回 `B08_NARRATIVE_REVIEW_REQUIRED`，由作者决定改写或批准变更。

---

## 2. 写手到底拿到了什么

渲染输入在 `production.rs` 组装，CRAFT 章节由 `craft_plan::WritingContext::extend_render_input` 与 `ChapterHistory::extend_continuation_input` 扩展。

### 2.1 关键字段

| 字段 | 来源 | 说明 |
| --- | --- | --- |
| `storyBible` | `StoryBible` | 人物、规则、设定；作者纠正之外的最高事实来源 |
| `chapterPlan` | `ChapterPlan` | 方向式章纲：目标、场景事件、处境变化、钩子 |
| `chapterContract` | `chapter_contract::derive` | 五项交接（批次 46）：任务、前文、本章必须变化、可选、回收与结案 |
| `chapterContract.priorExit` | 上一章 `ending` + 正文末 600 字 + 转场规则（批次 50） | 本章开场必须承接上一章结尾的时间/地点/未完成动作；跳转必须在前两段交代 |
| `recentActualEvents` | 已提交章的事件引用 | 已经发生的结果 |
| `recentCommittedProse` | 最近 3 章正文各取**末尾 2500 字** | 承接用；也是最大的复制来源（第 6 节 G1） |
| `recentChapters` | 最近章的目标与结尾 | 比正文短，用于延续语气与走向 |
| `avoidPhrases` / `avoidTics` / `avoidDetails` | 重复检测 | 负面清单，只是提示，不阻断 |
| `stateLedger` | 事实台账 + 事件 | 数字、日期、伤口、持有物、已披露信息 |
| `styleCard` / `openingPromise` | 签约确认内容 | 文风与开篇承诺 |
| `ownerCorrections` | `owner_corrections` | 作者纠正；有 subject 过滤，见 2.3 |
| `establishedFacts` | `work_memory` 召回 | 已定细节（两章门槛 + 写腻剔除），40 条 / 6000 字预算 |
| `establishedFactsOmitted` | 召回预算 | 本章预算裁掉的已定细节条数（`MEMORY_CONTEXT_BUDGET`） |
| `eventTimeline` | `canon_events` | 已发生事件（最近 40 条 + 章纲点名），规划与写手共用 |
| `craftGuidance` | 技能包 | 本章应使用的方法提示 |

### 2.2 提示词分层（批次 45）

`RENDER_CHAPTER_CRAFT` 与 `PLAN_CHAPTER_CRAFT` 的提示词按固定顺序分段：
`[PRIORITY]` → `[CONTRACT]` → `[CHAPTER TASK]` → `[SCENES AND PEOPLE]` → `[LEDGER AND CONTINUITY]` → `[WORLD STATE]` → `[DICTION]` → `[PROSE]` → `[PLAN AND FORBIDDEN]` → `[ENDING]` → `[FEEDBACK]`。

优先级：`ownerCorrections` > 本章任务 > 输出契约与检查 > `craftGuidance` > 风格偏好。

### 2.3 作者纠正的 subject 过滤（已知缺陷 G2）

`craft_plan::WritingContext::extend_render_input` 只把“`subject` 出现在本章章纲文本里”的纠正放进 `ownerCorrections`：

```
correction["subject"].is_none_or(|subject| planned.contains(subject))
```

后果：作品级指令如果随手填了 subject（例如“第 9 章作者批准的变更”），章纲里没有这个字符串，纠正会被静默丢弃，规划和写手都看不到。第十章验收中第 9 章的两条纠正就是这样失效的（当时误判为“没接进写手输入”）。
正确做法（待批次 48）：区分“作品级”和“对象级”纠正；作品级无条件下发，对象级再按 subject 匹配；被过滤掉的纠正至少留一条提醒。

---

## 3. 提示词与模型能力地图

| 能力 | 用途 | 温度 | 输出规范 | 关键输入 |
| --- | --- | --- | --- | --- |
| `PLAN_CHAPTER_CRAFT` | 章纲 | 0.7 | `chapter-plan-r2.schema.json` | 方向、当前小步、前章结尾、事实台账、纠正 |
| `RENDER_CHAPTER_CRAFT` | 写正文 | 0.8 | `chapter-body.schema.json` | 第 2 节全部字段 |
| `ADJUST_CHAPTER_LENGTH` | 补长 | 0.7 | 补写/整章规范 | 正文、目标字数、可插入锚点、避免短语 |
| `CUT_CHAPTER` | 删到上限 | 0 | 删句规范 | 编号句子、目标字数 |
| `REVIEW_CHAPTER` | 编辑审读 | 0 | 审读规范 | 正文、章纲、finding 词表（CRAFT 章节不走此步） |
| `REWRITE_PASSAGES` | 局部改写 | 0.7 | 改写规范 | 正文、findings（引文 + 问题）、字数区间 |
| `CHECK_CONTINUITY` | 连续性复核 | 0 | `check-continuity.schema.json` | 正文编号句、前章摘录、复用候选、事实 |
| `CONFIRM_NARRATIVE_CONTINUITY` | 高置信确证 | 0 | `confirm-narrative-continuity.schema.json` | 候选重演/状态冲突、前后引文 |
| `AUDIT_EXTRACT` | 审计 | 0 | 审计规范 | 正文、章纲、契约、事实 |

提示词正文集中在 `provider.rs` 的 `structured_prompt(capability)`；输出规范由 `model_output.rs` 按能力加载；请求体由 `provider::request_payload` 拼装。

---

## 4. 闸门与错误码

### 4.1 阻断入库（必须修掉或人工放行）

| 检查 | 位置 | 条件 | 错误码 |
| --- | --- | --- | --- |
| 意外标手法/结构 | `craft_plan.rs` | 手法标 NEW 但用过、升级无依据、结构断裂 | `B08_PLAN_CRAFT` / `B08_PLAN_STRUCTURE` |
| 章目标重复/过长 | `craft_plan.rs` | 与近期目标重复、超 40 字 | `B08_PLAN_GOAL_REPEATED` / `B08_PLAN_DIRECTION_TOO_LONG` |
| 字数区间 | `production.rs` | 低于下限或高于上限（含 10% 浮动） | `B08_RENDER_LENGTH_OUT_OF_RANGE` |
| 整章复制 | `production.rs` `copies_prior_chapter` | 整章规范化后与已提交章完全相同 | `B08_RENDER_PRIOR_CHAPTER_COPY` |
| 跨章长片段（批次 47） | `chapter_craft::copied_prior_span` | 与最近 3 章连续重合 ≥80 字 | `B08_PRIOR_COPY_SPAN` |
| 章内重复（批次 47） | `duplicate_in_chapter` / `repeated_sentence_span` | 连续 100 字重复，或 ≥20 字整句第三次出现 | `B08_RENDER_DUPLICATE_SPAN` |
| 签约重复 | `production.rs` | 开篇 12 字片段三次 | `B08_RENDER_SIGNING_REPETITION` |
| 物件状态冲突 | `chapter_craft::planned_object_state_findings` | 计划说在某处、正文写在另一处 | `B08_OBJECT_STATE_CONFLICT` |
| 连续性确证 | `production.rs` | 改写后仍有 HIGH 且引文可定位（`repeated_event` 除外，见 4.3） | `B08_NARRATIVE_REVIEW_REQUIRED`（暂停，非失败） |
| 硬事实 | `chapter_craft::hard_fact_findings` | 格子/只数、断口新旧等自相矛盾 | `B08_NARRATIVE_REVIEW_REQUIRED` |
| 输出完整性（T50） | `chapter_craft::body_integrity_findings` | 正文仍含 JSON 花括号/方括号、代码围栏、`\n`/`\t` 转义或 `}，{` 拼接 | `B08_BODY_INTEGRITY` |
| 跨章已定事实冲突（T50） | `established_count/date_findings` + `lifespan_balance_findings` | 改写后仍与前文已定的数量/日期/寿元冲突 | `B08_ESTABLISHED_FACT_CONFLICT` |
| 额度 | `production.rs` | 剩余调用不够“本章 + 改写 + 压缩预留” | `B08_PRODUCTION_BUDGET_INSUFFICIENT` |

### 4.2 只送改写（不阻断）

- `copied_sentence_findings`：≥15 字整句与本章前文或最近 8 章重复（每次最多 4 条）。
- `copied_span_findings`：跨章长片段（批次 47，与阻断项同一检测，先给改写机会）。
- `replayed_passage_findings` / `replayed_transition_findings` / `replayed_dialogue_findings`：重演、重复过渡、重复对白。
- 口头禅、比喻过载、身体小动作、计划措辞入文、伪精确数字：`chapter_craft::rule_findings`。
- 连续性 `narrativeIssues`：复核模型报告、程序过滤后送改写；HIGH 才可能在改写失败后暂停。

### 4.3 只记提醒

- 审计 `qualityFindings`、契约未核对/未落地、伏笔推进缺引用、外貌回退提醒。
- 已确认的 `repeated_event`（重复事件/对白）：自 2026-12-09（批次 50，负责人决定）起只记提醒 `QC1_REPEATED_EVENT`，不再进入 `B08_NARRATIVE_REVIEW_REQUIRED` 的阻断项；改写阶段仍会收到这条 finding。章纲重复事件提醒（WM-G8）仍按原规则不阻断。
- WM-G8 章纲重复事件提醒：计划事件与已记录事件至少 4 组 telling pairs 重合、且计划新增不足 3 组时，作为 `B08_PLAN_CRAFT` 提醒交回规划者；不阻断，未改的计划带提醒入库。
- 质量报告的 `REVIEW` 结论不阻断入库，按 `PRODUCTION_RULES.md` §6 交人工复核。

### 4.4 复核容错（批次 47）

`CHECK_CONTINUITY` / `CONFIRM_NARRATIVE_CONTINUITY` 回包不合规范时，`chapter_craft::salvage_continuity_payload` 按合同字段重建并逐项校验：坏项去掉 `hardEvidence` 后保留，额外字段裁掉；一个有效项都没有才整份作废。原拒绝原因记为 `B08_CONTINUITY_PAYLOAD_SALVAGED`。这条修复针对第十章验收中 4/10 章复核被一条脏数据整份丢弃的问题。

---

## 5. 质量报告与验收口径

`chapter_quality::evaluate` 输出五个维度：

| 维度 | 权重 | 说明 |
| --- | --- | --- |
| plan_fulfilled | 35 | 计划事件/契约是否在正文落地 |
| continuity | 25 | 连续性 blocker 与提醒 |
| repetition | 15 | 重复类 finding 数量 |
| style | 15 | 文风、句式、口头禅 |
| pacing | 10 | 字数与节奏 |

阈值在 `contracts/rules/chapter-quality-r1.json`：`passScore 75`、`dimensionFloor 70`；硬伤或连续性 blocker 直接 `BLOCK`。

### 5.1 质量通过（负责人定义，2026-12-08）

单章通过由 `chapter_quality::chapter_passes` 判定（数据来自 `ChapterPassInputs`），十条全部通过才整体通过，见 `chapter_quality::work_acceptance`：

| 条件 | 失败码 |
| --- | --- |
| 已提交 | `CHAPTER_NOT_COMMITTED` |
| 无硬事实发现 | `HARD_FACT` |
| 无已确认连续性问题 | `CONTINUITY_BLOCKER` |
| 字数落在区间（含 10% 上限，`ChapterLengthRange::accepts`） | `LENGTH_OUT_OF_RANGE` |
| 正式章、回执、审计、章纲互相绑定且可回读 | `ARTIFACTS_NOT_BOUND` |
| 本章事实可回读 | `FACTS_UNREADABLE` |
| 本章记忆可从回执重建（投影已与回执同步即可；某章无新增细节时为空也算可读） | `MEMORY_UNREADABLE` |
| 作品级：签约 pass 且平台已确认 | `SIGNING_NOT_CONFIRMED` |

十章验收在 `tests/real_provider_three_chapters.rs` 的 `ten_chapter_acceptance` 里按上述条件聚合，输出 `overallStatus` 为 `PASS/FAIL`；`acceptance.json` 同时保留每章 `failures`。`NarrativeQualityReport` 另记 `hardFacts` / `continuityBlockers` 计数，供验收直接读取。

关键限制：
- `repetition` 只统计上游 finding code，不独立测文本重合；因此 63% 复用仍可能得 69 分。
- 质量分与 `proseQualityStatus`（恒为 `REVIEW_REQUIRED`）只作参考，不参与上面的 `overallStatus`；四条全满足才是 PASS。

---

## 6. 已知架构缺口（按影响排序）

**G1 写手看到前章末段原文，复制靠事后拦截。**
`extend_continuation_input` 给最近 3 章各 2500 字原文；模型照抄后，系统先用短句清单和改写提示，最后才用 80 字窗口拦。第十章第 4 章曾整段复用 1193 字。
方向：把“前文”从原文改成结构化状态（`chapterContract.prior` + 事实台账 + 最后 800 字），复制检测保留为兜底。

**G2 作者纠正的 subject 过滤会静默丢作品级指令。**
见 2.3。方向：区分作品级/对象级；被过滤要留提醒。

**G3 质量是事后打分，不是构造约束。**
计划只给方向，正文靠模型自由发挥，再用规则和模型检查往回找问题；质量分只看 finding code。
方向：章纲阶段要求每个场景写“本章新增后果 + 证据”，写手按场景交付；把可测的质量条件前移。

**G4 验收粒度过粗、成本高。**
每次十章全链路真模，任何一层坏了都要等一小时；失败归因只能看末端。
方向：L0 单测/合同 → L1 录制回放（真实回包存一次，离线重放）→ L2 三章真模 → L3 十章真模。

**G5 复核与其他模型步骤仍是建议式。**
复核失败不阻断（合理），但此前连有效发现也一起丢（批次 47 已修容错）；审计与审读的失败仍可能让本章“看起来没问题”。
方向：把“未复核”与“复核无问题”分开记录，未复核不得计入证据通过。

**G6 文体与排版没有硬约束。**
`tidy_final_prose` 只做规范化和长段拆分，不合并一句一段；第十章第 9、10 章出现分镜体混入叙述体。
方向：段落风格规范化 + 写手提示明确段落形态。

**G7 占位人名与弱设定能进正文。**
第 5 章“保安甲”入库；章纲/写手没有校验人物名必须来自设定或至少不是甲/乙占位。
方向：章纲校验人物名；正文出现“甲/乙/某”时退回。

**G8 复核的“同一事件”确证只看引文是否真实，不看结果是否真的重复。——已修（2026-12-08）。**
`chapter_craft::same_completed_outcome` 在返回确证前比较 `priorOutcome` 与 `currentOutcome`：一方包含另一方，或 telling pairs 重合 ≥3（短结果按重叠过半且 ≥2）才算重演；
否则视为写出了新后果，不扣章。批次 47 仙侠第 8 章“三浅一深地引气，青线又往前爬”因此不再被 `repeated_event` 扣下；
round68（同结果原句重演）与 round69（同一擦除操作换说法）仍判重演，见 `round70_*` 用例。

---

## 7. 分级验收方案（建议）

| 级别 | 内容 | 成本 | 何时跑 |
| --- | --- | --- | --- |
| L0 | `cargo test --lib`、合同校验、前端类型检查 | 0 | 每次改动 |
| L1 | 录制回放：用已保存的真实模型回包重放写手/复核/审计，验证闸门与改写 | 0 | 每批改动 |
| L2 | 三章真模（`MOHENG_RUN_REAL_THREE_CHAPTERS`） | 明显低于十章 | 闸门或提示词改动后 |
| L3 | 十章真模 | 约 ¥1–2 | 发布前或架构改动后 |

当前只有 L0/L2/L3，缺 L1，是“每次都要等一小时”的根因。L1 需要把 `model_runs` 的持久化回包接到一个离线 transport，按能力回放。

---

## 8. 排查手册（按顺序）

1. **先看错误码**：`jobs.error_code` → 第 4 节定位是阻断、待复核还是额度。
2. **看本章回执**：`ProductionReceipt` 的 `qualityStatus/qualityScore`、`contractVerdicts`、`craftSkills.continuity.errors`、`auditIssues`。
3. **复核是否真的跑了**：`craftSkills.continuity.errors` 非空说明复核失败或被重建；`B08_CONTINUITY_PAYLOAD_SALVAGED` 表示用了可救部分。
4. **对比写入输入**：确认 `recentCommittedProse` 的长度、`chapterContract` 的 `mustChange`、`ownerCorrections` 是否为空（G2）。
5. **看改写是否生效**：`prose_run_ids` 数量、`rewriteSkipped`、`apply_edits_that_fit` 的拒绝原因（超字数/重复增加）。
6. **最后才怀疑模型**：同一输入换模型或重跑仍复现，才是模型问题；否则先查输入与闸门。

---

## 9. 变更记录

- 批次 46（2026-12-08）：章纲契约五项、质量规则合同、审计 `contractVerdicts`。
- 批次 47（2026-12-08）：跨章长片段 `B08_PRIOR_COPY_SPAN`、复核逐项容错、章内重复全章生效；勘误：作者纠正不是“没接进写手”，而是 subject 过滤丢作品级指令（G2）。
- 长期记忆（2026-12-08，分支 `feature/work-memory-complete`）：WM-G1..G8 全部补全（第 10 节），新增只读 `query_memory_view`；仙侠验收作品实测 35 条细节 / 9 条转正 / 26 条暂存（10.4）。
- 批次 47 仙侠十章验收（2026-12-08）：前 7 章提交，第 8 章被 `repeated_event` 确证扣下（`B08_NARRATIVE_REVIEW_REQUIRED`），按第 4.1 节与 G8 定位为复核判定缺口，非记忆问题。
- 批次 48（2026-12-08）：修 G8（结果比对，见第 6 节）；新增质量通过四条判定 `chapter_quality::chapter_passes` / `work_acceptance`（5.1），十章验收聚合输出 PASS/FAIL；质量报告补 `hardFacts` / `continuityBlockers` 计数。
- 批次 49（2026-12-08）：记忆投影在章节提交成功时刷新（`production.rs` 提交后调 `repositories::work_memory::refresh`，响应带 `memoryProjectionStatus`），使最新一章的细节在提交后即可从记忆视图回读；第十章验收的 `MEMORY_UNREADABLE` 由此修根。新增单测 `wm1_a_committed_chapter_is_in_the_memory_before_the_next_plan`。同批收口 G8：结果比对只用于前文正文内的重复，前引文绑定正式记录（`priorSource`）时按重演成立。
- 批次 50（2026-12-09，表治理）：新增 `docs/development/TABLE_MAP.md` 全量登记 107 张表；核查出 20 张死表、3 张治理目录表、3 张半接表（`canon_timepoints` / `planning_state_ledger_index` / `quality_trend_projection`）。按架构 §37 只登记不删表。仓库根 `AGENTS.md` 增加「改动前必读（强制）」四文档清单；架构文档新增 §40（死表处置与 advisory→阻断门槛）；需求文档新增第 10 节（表治理与文档基线）。
- 下一批（51）拟修复 G2、G6，并补 L1 录制回放。
- T50 代码收口（2026-12-09）：新增迁移 `0021_t50_drop_reserved_tables.sql`，删除 19 张从未接线的 §21.2 预留表（保留 `arcs` 作 `chapters.arc_id` 外键占位），并清理 `copy_policy_registry` 与治理目录中的对应行；`m0b_longterm_migration.rs`、`b08_h03.rs`、`b01_query_plans.rs`、`b13_health.rs` 同步。十章硬伤修复：`chapter_craft::body_integrity_findings`（新）+ 改写后仍存在的跨章数量/日期/寿元冲突，改为阻断（`B08_BODY_INTEGRITY` / `B08_ESTABLISHED_FACT_CONFLICT`）。
- T50 十章验收（2026-12-09）：4 次真模迭代后，第 4 次 10 章全部提交、签约 FANQIE PASS、回执绑定 10/10；唯一失败是第 6 章“没有新增细节”被 `memories > 0` 误判。核对该章 `work_memory_sources.receipt_hash` 与回执 `payload_hash` 一致后，验收改为“投影已与回执同步即可读”，零模型调用复核 `overallStatus=PASS`（`failedChapters=[]`）。同批：`repeated_event` 降为提醒 `QC1_REPEATED_EVENT`；章契约新增 `priorExit`（上一章结尾状态 + 转场规则）修复签约 R2-3/E3-3；补长闭环在一轮无增长时改整章扩写并接受插入格式，修复第 8 章 1667<1800。
- 批次 51（2026-12-09，十章数据面审计）：逐表核对十章节目的 90 张表（59 有数、31 空），修写入路径而非改历史数据。①`canon_facts` 按谓词规范对象键并在写入时关闭同主体旧 current/相同对象重复事实（`commit/deltas.rs`、`production.rs`）；②`work_memory` 重建剥离审计注解与未确认引文，并把记忆主体登记进 `canon_entities`（`repositories/work_memory.rs`，含污染自愈重投影）；③`job_steps` 回写阶段 RUNNING/COMPLETED、`model_runs.step_id` 由当前阶段派生（`repositories/runtime.rs`）；④B03 `VolumePlan` 提交事务内更新 `volume_plan_index`（`commands.rs`）；⑤`MYSTERY` 义务同步 `mystery_states`；⑥无法在章生产内执行的重规划动作记 `DEFERRED_CLOSED` + owner；⑦事件选择可带 `subject`/`storyTime`，映射实体并只接受可解析世界时间（schema + 提示词 + `commit/mod.rs`）。验证：634 lib、45 craft（1 ignored）、clippy 干净；十章复核因本机钥匙串不可用未能在沙箱内重跑，DB 证据（10/10 COMMITTED、回执/门证书齐全）未受写入路径改动影响。

## 10. 作品长期记忆（WM-1 / WM-2，2026-12-08 审查）

设计：`docs/development/WORK_MEMORY_DESIGN.md`；实现：`work_memory.rs` + `repositories/work_memory.rs` + 迁移 18/19/20。

### 10.1 数据与写入

| 表 | 内容 | 写入者 | 复制策略 |
| --- | --- | --- | --- |
| `work_memory` | 每章回执里的连贯细节（人物/物件、类别、内容、章号） | `repositories::work_memory::sync`，从 `ProductionReceipt.continuityDetails` 派生；章节提交成功后由 `refresh` 立即补齐（批次 49） | `COPY_CLEAR`（复制作品后从回执重建） |
| `work_memory_sources` | 每章取自已提交回执的 hash | 同上 | `COPY_CLEAR` |
| `owner_corrections` | 负责人纠正；`subject` 为空是作品级写作规矩 | `writing_rule_add` / `memory_correction_add` / `memory_correction_revoke` | `COPY_REMAP` |

- 每次取记忆前 `sync`：只补“新提交或回执 hash 变了”的章，删除不再提交的章；失败回滚。WM-G4：`work_memory_sync_state`（迁移 20）记下已提交章数、最大章号、最新 `updated_at` 与来源行数，四者都没变时跳过回执全量比对。
- 章节提交成功后立即 `refresh`（批次 49）：最新一章的细节不必等下一章规划就能从记忆视图回读；刷新失败只标记 `DEFERRED_REBUILDABLE`，不回滚已提交章节。
- 记忆是派生数据，可随时重建；纠正是手写数据，不随回执重建。

### 10.2 召回与接线

- 召回函数 `work_memory::recall`：三档（本章人物/地点 → 规划点名的物与事 → 其余按新），上限 `MAX_ESTABLISHED_FACTS = 40`。WM-G5：`recall_within` 同时受 `MAX_ESTABLISHED_FACT_CHARS = 6000` 字符预算约束，裁掉条数由 `RecallSelection.omitted` 返回，输入里记 `establishedFactsOmitted`。
- 两章门槛 `established`：外貌/习惯按 telling pairs 分组；其余同类细节也按 telling pairs 判断换措辞（WM-G2），短细节仍按完全相同措辞，至少两章才召回。
- 防张冠李戴：不在场人物的 HABIT/APPEARANCE/PREFERENCE/RELATION 不召回；其物件可召回但带原主人。
- 磨损 `worn`：任意相邻两章都写过的外貌/习惯，之后不再当事实召回，转成写手的 `avoidDetails`。
- 类型 `memory_type`：`RELATION` 优先于 `DETAIL`；铁律/身份/状态不在这张表，随 StoryBible 与 canon 另给。
- 接线：规划 `ChapterPlanner::extend_input`（拿到全部纠正 + `establishedFacts` + `eventTimeline`）；写手 `WritingContext::extend_render_input`（按 subject 过滤纠正 + `establishedFacts` + `avoidDetails`）。
- 事件时间线：`repositories::ops::event_timeline` → `work_memory::timeline`，最近 40 条 + 规划点名，进入规划输入；WM-G8 在 `ChapterPlanner::reminders` 里对“计划事件 ≈ 已发生事件”给保守提醒（≥4 组 telling pairs 重合且新增 <3 组），不硬拦。
- 只读视图：`query_memory_view`（`commands.rs` → `repositories::work_memory::{all_memories,recent_events,corrections}` + `work_memory::{established,worn}`）一次返回细节（含暂存/正式）、写腻名单、纠正、事件与计数。

### 10.3 遗留问题（审查与处理，2026-12-08）

**WM-G1 对象级纠正的 subject 不校验、不报告未命中（高）——已修。**
写入时 `subject_known` 对照 canon 实体、事件与 StoryBible，未知对象返回 `WM2_CORRECTION_SUBJECT_UNKNOWN`。
证据：`commands.rs` `execute_owner_correction`、`repositories/work_memory.rs` `subject_known`。

**WM-G2 非外貌/习惯细节用完全相同的措辞判“重复出现”（中）——已修。**
`established` 与召回去重都改用 telling pairs（≥3 组），短细节仍要求同一措辞。

**WM-G3 召回与磨损分组是 O(n²)（中，规模风险）——已修。**
`buckets` 按 `subject + kind`（外貌/习惯合为 LOOK 桶）分桶；桶内用 `SameDetails` 的 telling-pair 倒排索引找同组（每组只索引首见措辞，全员共有的词对单独计数），不再逐对比较。3000 章规模测试从 1857 秒降到 0.9 秒。

**WM-G4 `sync` 每次规划/写作都扫全部已提交章（中，规模风险）——已修。**
迁移 20 的 `work_memory_sync_state` 与 `chapters(project_id, status, chapter_no)` 索引；提交集未变时一次轻查询返回。重新入账更新 `updated_at`，不会被误跳过。

**WM-G5 召回上限固定 40，不跟本章预算联动（低）——已修。**
`recall_within` 增加字符预算，`establishedFactsOmitted` 记录裁掉条数。

**WM-G6 没有“统一记忆视图”的读取入口（低，架构取舍）——已修。**
新增只读 `query_memory_view`，四处记忆一次看全；铁律/身份/状态仍由 StoryBible 与 canon 提供，不合并表。

**WM-G7 文档漂移（低）——已修。**
`WORK_MEMORY_DESIGN.md` 新增第 9 节记录本轮补全；旧分期表保留为历史。

**WM-G8 事件重复检查仍是暂缓项（已知）——已补。**
章纲阶段给保守提醒（见 §10.2），不硬拦；未改的计划带提醒入库，写手另有 `mustNotReplay`/`eventTimeline` 约束。

### 10.4 仙侠作品实测（2026-12-08）

用批次 47 仙侠十章验收库（`prj:f4e82909a4747d41fdcbcd5a`，已提交 7 章）验证当前记忆代码：打开前先补迁移 20，随后 `earlier_memories` 从 7 章回执重建记忆并按第 8 章章纲召回。

| 指标 | 实测 |
| --- | --- |
| 记忆条数 | 35（第 1–7 章，逐章入库） |
| 两章转正 | 9 |
| 仍暂存 | 26 |
| 写腻 | 3（陆照左耳灰斑、左手灰白斑、赵砚生袖口红绳灰痕） |
| 第 8 章召回 | 1 条（陆照：耳垂灰斑边缘新起细颗粒，第 4 章） |
| 预算剔除 | 0 |

结论：回执重建、两章门槛、写腻剔除、按章纲召回都在真实作品上生效；召回少是因为第 8 章章纲点名的物件（灰丹、缸盖、东墙砖）多为单章暂存，尚未达到转正门槛，符合设计。同时验证了不在场人物的特质不会被召回。
复现：临时测试 `tests/xianxia_memory_probe.rs`（依赖该 /tmp 验收库，验收库清理后跳过）。

## 11. 维护清单

新增或修改以下内容时，必须更新本文件：
- 模型能力（`provider.rs` capability、提示词分段、温度、输出规范）
- 生产阶段与控制流（`production.rs`）
- 闸门与错误码（第 4 节表）
- 质量维度、权重、阈值（`contracts/rules/chapter-quality-*.json`）
- 数据表所有者（`repositories/*`）——同时更新 `TABLE_MAP.md` 的读写归属与状态
- 验收脚本与环境变量（`tests/real_provider_three_chapters.rs`）

数据表相关改动（新增表、死表转活、改复制策略、改健康/记忆投影）以 `TABLE_MAP.md` 为准，必须同批更新；本文只记录“表所有者变了”这一层。
