# 墨衡代码地图与排查手册（Living Doc）

最后更新：2026-12-09（批次 52：全仓模块地图细化 + 段落渲染修复）
维护规则：每个批次结束前更新本文件；新增文件、模块、模型能力、闸门、错误码、数据表时必须补表。行号会漂移，优先按“文件 + 函数名/符号”定位；本文行号仅作参考，以符号为准。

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
| 想找某个模块/函数在哪 | 第 12 节（后端）、第 13 节（前端）、第 14 节（测试与脚本） |
| 正文平铺、没有段落 | `repositories/ops.rs::single_chapter` 的 `chapter_paragraphs`（批次 52） |
| 新项目建不出来 / 项目打不开 / 删除 | `catalog/mod.rs` + `project_db/mod.rs`（第 12.4 节） |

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
- 批次 52（2026-12-09）：阅读器正文段落修复——`repositories/ops.rs::single_chapter` 原先把整章 `body` 包成单元素数组，前端只渲染一个 `<p>`，HTML 折叠换行导致全文平铺；现按换行拆为段落数组（`chapter_paragraphs`），导出 TXT 仍保留原始 `\n\n`。同批：清空本机全部测试项目；`feature/work-memory-complete` 提交并与 `main` 合并；发布版重新编译；本文件新增 §12–§15 全仓文件级模块地图、前端地图、测试/脚本地图、影响范围与维护指南。
- 批次 53（2026-12-10）：修复长任务把界面锁死。现象：开篇第 2 章完成后页面仍显示“正在处理…”，无进度、无停止按钮，第 3 章从未发起。日志与 DB 证据：ch1（17:15–17:19）、ch2（17:23–17:25）均 COMMITTED，此后无命令、无 job、无模型调用；线程采样显示后端空闲。根因：同项目切页仍调用 `openProject`，`loadSequence` 递增使在途 `production_start` 的 binding 失效，回包被 `if (!isCurrentBinding()) return` 丢弃，命令状态永久停留在 `processing` 并锁住写操作。修复：`App.vue` 同项目已有概览时不再重开；`projectStore.executeCommand` 在 binding 失效时仍按回包结算该命令状态；`ProductionCenter` 的暂停/取消显示“已请求，当前模型调用返回后生效”。前端 314 项 store 测试与 typecheck 通过。
- 批次 54（2026-12-10，第一批质量修复）：①待决定事项去噪——`production.rs::audit_reminder` 只为 `plan` / `continuity` / 有具体 `missing` 的 `chapterGoalReview` 生成提醒，事实与认知未绑定、引文无法定位等内部审计记账不再生成（返回 `None`）；连续性提醒带原文片段；`ui_projection::decisions` 用 `json_each(payload_json,'$.heldBack')` 过滤历史已处理的同类提醒。②签约评估去掉 C0-1——`signing.rs::platform_matrix` 不再读平台 `compatibility`，合成状态改为 `[core,C0-2,E3-10]`，删除 `profile_compatibility`；`core.json` 同步移除 C0-1、`platformCompatibilityIsHardGate=false`。③文风收紧——`chapter_craft::rule_findings` 比喻上限改为每千字 1 个、整章至少 2 个；新增 `telling_not_showing`（叙述者用“之所以/是因为/这意味着/这说明/也就是说/换句话说/原因很简单”解释因果，对白不误报）；`provider.rs` 的 `RENDER_CHAPTER_CRAFT` 要求整章最多两个比喻、不得以比喻收尾，因果须用动作/物件/对白呈现，不得用“因为/所以/原来/这意味着”解释。④静默降级定位（未加门槛）——证据：本机作品 `prj:cd6a5e4f…` 的三章模型调用只有 `PLAN_STRATEGY`/`RENDER_CHAPTER`，计划均为 `chapter-plan.r1`（无 `craft`、无 `chapterTitle`），即无 `StoryBible` 时规划器自动降级。负责人 2026-12-10 否决“强制确认故事圣经”的硬门槛；替代方案见批次 55（CRAFT 与故事圣经解耦）。
- 批次 55（2026-12-10，方案 A）：CRAFT 与故事圣经解耦。`craft_plan::ChapterPlanner::for_chapter` / `WritingContext::for_chapter` 增加 `allow_derived_bible`；配置写手（`enforces_chapter_length`）在没有已确认 `StoryBible` 时调用 `derived_bible`，由 `StoryBlueprint` + `StoryConstitution.storyCore` 组装 `derived:true` 的最小上下文，规划能力固定为 `PLAN_CHAPTER_CRAFT`，不再退回 `PLAN_STRATEGY`。`PLAN_CHAPTER_CRAFT` / `RENDER_CHAPTER_CRAFT` 补充派生约束：`storyBible.derived` 为真时非空字段才是权威，空字段视为未知，不得编造世界规则、人物或背景，名字与事实须服从 `establishedFacts` / `recentCommittedProse`。确定性测试网关仍走旧 r1 路径，历史 r1 计划可读。新增 `derived_bible_from` 单测。
- 批次 56（2026-12-11，作者界面去工程化）：①`production.rs::author_plan_reminder` 把规划器返回的字段名（`openingThreat`/`deadline`/`onPage`）改写为作者要求句，待决定页不再出现字段名。②市场页来源只显示平台名、查看时间与样本数，隐藏 `sourceId`/`digest`；`project_entry.rs` 两组 `guardrails` 改为作者语言；创建页市场弹窗同步去掉来源 ID、摘要与政策版本。③写作页“新增约束”改为“本章新发现 N 件需要延续的事”，不再显示 `threadRef`、规则版本，级别改为“全书必须交代 / 后面必须接着写 / 先记下”，升级表单改为“下次要出现的人或物 / 什么情况下要出现”。④`presentation/continuity.ts::resumeConditionLabel` 遇到 `entity:`/`event:` 等内部引用时只说“相关人物”，不再把 ID 渲染给作者。⑤一致性规则不再展示 `GatePolicy` JSON、摘要、校验码与“停用/保存规则”编辑器，改为“系统会自动核对这一章有没有前后矛盾”的说明卡，仅保留旧规则更新按钮。⑥卷工作区删除 `Goal Contract` 引用 ID 列表，退出条件改为自然语言；成品导出不再显示校验码。⑦`ContinuityPanel` 状态、级别、来源改为作者词（进行中/暂缓、全书必须交代等）。相关 store 测试与快照同步更新。
- 批次 57（2026-12-11，资料库去工程化）：①`CanonGraph.vue` 把“角色知识差”改为“谁知道什么”，“已入库/还没入库”改为“已写进正式作品/还没写进正式正文”，“制作影响预览”改为“还没正式采用”，设定修订抽屉不再说“回执失效”，改为“可能需要重新评估开篇”；伏笔时间改为“埋设于/打算在”。②`LongFormHealth.vue` 的来源条目只显示来源类型，内部引用（`task:`/`volume:` 等）仅在高级模式显示；检查时间格式化为本地日期；删除“数据来源位置已转换为创作语言”这类说明文案。③`healthLanguage.ts` 把“上下文规模”改为“前文信息量”，“模型与成本”改为“写作成本”。
- 批次 58（2026-12-11，图谱投影去标识）：①`ui_projection::canon` 不再把库内代码直接交给界面：`entity_type` 经 `entity_type_label` 映射为人物/势力/地点/物件，关系谓词经 `relation_label` 映射为认识/拥有/所在等，时间线章节改用 `第N章`，事件类型经 `event_type_label` 映射为发现/决定/损失等；伏笔的埋设章与回收章改为 `第N章` 子查询；人物 `location`/`note` 不再输出占位文案。②“谁知道什么”按 `(人物, 认知状态)` 聚合计数，输出“共 N 条相关事实”，不再渲染 `visibility_scope`（`CHARACTER:...`）或重复卡片。③`CanonGraph.vue` 的伏笔空值显示“尚未埋设/尚未安排”，人物备注与地点为空时不渲染；知识卡以 `id` 为键并通过 `v-if` 隐藏空详情。④`ProjectAssistantDock.vue` 的“当前上下文/正在查看”改为“你正在看/正在看”。⑤`KnowledgeItem` 类型增加 `id`，浏览器演示数据同步。
- 批次 59（2026-12-11，设置/完结/卷工作区/健康去工程化）：①设置页把“接口地址（API Endpoint）/访问密钥（API Key）”改为中文标签，思考强度 `high`/`max` 改为“较高/最高”，去掉“token / JSON 模式”说明；平台偏好副标题不再说“开篇评估回执失效”，改为“换平台后需要按新平台重做开篇评估”；数据可靠性的“哈希验证/引用检查/只读恢复模式”改为作者可读的自动保存与备份校验说明。②完结页四处“正式回执”改为“操作已完成/操作已提交/提交结果”，保留“结果待确认”语义。③卷工作区：`PLAN/REALITY/PROJECTION/TENTATIVE` 徽标改为“本卷计划/实际进展/系统推算/暂定安排”；删除未使用的 `lifecycleOwner`、`frozenProjectionMarkers` 等常量；任务“依赖任务”按 `taskId` 解析成任务目标，未解析时只说“需先完成已记录的前置任务”；“完成条件”把 `completionPredicate.kind` 映射为作者句（此前直接渲染 `[object Object]`）；“证据”改为“依据 N 条记录”；路线约束里两条工程句（`Goal Contract`/`Task Reality`）改为作者语言，纯 ASCII 约束不渲染；硬预算超限面板的资料名改为“任务资料/剧情线资料/预留安排资料/人物与设定资料”，内部引用与 token/字节仅在高级模式显示。④`ContinuityPanel` 的“证据引文”改为“正文原话”，快照同步。⑤`health/mod.rs` 两处文案去掉“Provider”“规划投影”。测试：`b03-volume-planning`、`b07-h02-frontend`、`b04-b06-volume-workspace` 改为断言作者语言，`fx6-continuity-panel` 快照更新。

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
- 新增/删除/改名任何源文件、目录或模块（同时更新第 12–14 节对应表）
- 模型能力（`provider.rs` capability、提示词分段、温度、输出规范）
- 生产阶段与控制流（`production.rs`）
- 闸门与错误码（第 4 节表）
- 质量维度、权重、阈值（`contracts/rules/chapter-quality-*.json`）
- 数据表所有者（`repositories/*`）——同时更新 `TABLE_MAP.md` 的读写归属与状态
- 验收脚本与环境变量（`tests/real_provider_three_chapters.rs`）

数据表相关改动（新增表、死表转活、改复制策略、改健康/记忆投影）以 `TABLE_MAP.md` 为准，必须同批更新；本文只记录“表所有者变了”这一层。

---

## 12. 后端全仓模块地图（文件级）

> 位置：`src-tauri/src/`。共约 70 个 `.rs`、10.5 万行。下表按“入口与基础设施 / 生产链 / 规划与治理 / 数据层”分组；每个文件给出职责、关键符号、影响范围（谁受影响）与错误前缀。

### 12.1 顶层模块

| 文件 | 职责 | 关键符号 | 影响范围 / 错误前缀 |
| --- | --- | --- | --- |
| `lib.rs` | 模块注册表 + 全仓唯一规范化哈希 | `hash::sha256_canonical`、`normalize_json_newlines` | 所有 `payloadHash/requestDigest`；禁止各模块自算摘要 |
| `main.rs` | Tauri 启动壳 | `KernelState`、`recover_interrupted_restores`、`commands::handler` | 启动、技能包装载、恢复中断恢复 |
| `commands.rs` | 前端唯一 IPC 入口（约 1.18 万行） | `execute_command_impl`（约 40 个写命令）、`query_*`（约 58 个命令）、`handler` | 所有前端写/读；`IPC_INVALID:*`、`IPC_UNSUPPORTED:*`、`B08_CHAPTER_REQUIRED` |
| `production.rs` | B08 章节生产组合根（约 1.44 万行） | `run_chapter_production`、`run_chapter_production_inner`、`STAGES`、`execute_production_model`、`normalize_audit_model_output` | 一章从 CONTEXT 到 COMMIT/RECONCILE；`B08_*` |
| `craft_plan.rs` | CRAFT v3 章纲校验与写手上下文 | `ChapterPlanner`、`WritingContext`、`plan_problems`、`check_craft_plan`、`continuity_details` | PLAN/RENDER 输入与章纲；`B08_PLAN_CRAFT`、`B08_PLAN_STRUCTURE` |
| `craft_setup.rs` | 开篇工作台：故事底稿/风格卡候选与确认 | `GENERATE_STORY_BIBLE`、`save_style_sample`、候选→确认流程 | 开篇设定；`B11_ARTIFACT/B11_HEAD/B11_STORY_BIBLE_*` |
| `book_direction.rs` | 书/卷方向生成与确认 | `PLAN_BOOK_DIRECTION`、`PLAN_VOLUME_DIRECTION`、`plan()`、`plan_volume_for()`、`apply()` | B07 方向、卷阶段；`B07_DIRECTION` |
| `planning.rs` | B07 确定性规划权威（约 4580 行） | BookPlan/VolumePlan/ChapterPlan 校验、`compile_volume_*`、`task_ready`、`draft_plan_change` | 规划与卷路线；只组装 CommitBundle，不写 Canon |
| `chapter_contract.rs` | 章契约视图（r1） | `derive`、`with_prior_exit`、`review_verdicts`、`completeness_problems` | 写手五项契约、审计核对 |
| `chapter_length.rs` | 字数区间与平台目标 | `ChapterLengthRange`、`character_count`、`work_platform` | 长度闸门；番茄 2000–2300、付费 2500–3500 |
| `chapter_quality.rs` | 质量五维评分与通过判定 | `evaluate`、`chapter_passes`、`work_acceptance` | GATE/验收；`CHAPTER_NOT_COMMITTED/HARD_FACT/CONTINUITY_BLOCKER/...` |
| `chapter_craft.rs` | 规则与 finding 库（约 7880 行） | `guidance`、`plan_signals`、`copied_*_findings`、`hard_fact_findings`、`body_integrity_findings`、`normalize_typography` | PLAN/RENDER/复核；只产 finding，阻断由 `production.rs` 决定 |
| `advisory_diagnostics.rs` | 只读散文诊断（站位/物件/承诺/短语） | `evaluate`、`state_ledger_with_events`、`rewrite_findings` | 检查点 `craft_skills.advisoryDiagnostics`，不阻断 |
| `canon_semantics.rs` | 确定性 Canon 语义冲突 | `SemanticOutcome`、`CanonSemanticPolicy`、`parse_world_time` | 审计冲突判定；`B08_CANON_CONFLICT_CHANGE_REQUEST_REQUIRED` |
| `gate_policy.rs` | 版本化门策略资源 | `ensure_default_policy`、`require_long_form_policy_supported`、`execute_update` | 所有提交前置；`B08_GATE_POLICY_REQUIRED/STALE/INVALID`、`GATE_POLICY_UPGRADE_REQUIRED` |
| `model_output.rs` | 每能力输出规范 | `P01_MODEL_OUTPUT_SPEC`、`check`、`prompt_section` | 所有模型输出校验与一次回送 |
| `model_cost.rs` | 价格目录与成本快照 | `ModelPricingCatalog`、`ModelCostSnapshot`、`validate_entries` | 成本估算、预算 |
| `provider.rs` | 模型传输与提示词集中地 | `ProviderAdapter`、`OpenAiCompatibleProvider`、`structured_prompt`（约 25 个能力） | 所有模型调用；改能力必须同步 §3 |
| `skills_v2.rs` | CRAFT v2 方法库 | `catalog`、`select_for_step`、`stage_budget` | 写手技能注入 |
| `style_card.rs` | 风格卡测量与原型库 | `measure`、`recommend_archetypes`、`archetype_candidates` | 风格卡生成；范文不出本机 |
| `creative_skills.rs` | B10 创意技能边界 | `SkillRegistry`、`build_skill_task_context`、`normalize_skill_output` | 技能注入；不写权威、不开库 |
| `skill_deployment.rs` | 技能包部署校验 | `verify_source_package`、`read_verified_file`、包哈希 | 启动期资源安全 |
| `market_source.rs` | 有界真实市场素材 | `FanqieWriterZoneAdapter`、`parse_fanqie_writer_zone` | 市场页；标题/正文不进模型 |
| `project_entry.rs` | B11 入口提交/查询 | `EntryKind`、`commit_initial`、`commit_story_setup`、`commit_opening_ready` | 建项、设定、开篇；`B11_*` |
| `project_entry_semantic.rs` | 入口确定性语义编译 | `compile_pitch`、`compile_market_opportunity`、`merge_candidates` | 意图/市场候选 |
| `change_retcon.rs` | B12 变更/追溯所有者 | `bootstrap_dependency_summary`、`apply_approved_on_connection`、`apply_retcon_on_connection` | 变更历史；`B12_*` |
| `volume_lifecycle.rs` | B09 跨卷边界 | `RouteReplanRequest`、`VolumeLifecycleOwner`、关卷/交接 | 卷关闭/下一卷；`B09_*` |
| `signing.rs` | 开篇签约评估 | `OPENING_SIGNING_EVALUATION`、平台档案、`confirm_signing_platform` | 签约结论；`B02_*` |
| `repair.rs` | H03 授权修复 | `RepairPlan`、`issue_authorization`、`execute` | 修复工作流；`H03_*` |
| `endgame.rs` | B14 完本判定 | `CompletionStatus`、`evaluate_completion`、`relevant_state_digest` | 完结页；六种状态 |
| `export.rs` | 完结章导出 | `create_export`、`stream_final_chapter_body`、回执 | TXT 导出；`EXPORT_*` |
| `stable_id.rs` | 不透明稳定 ID | `StableIdentityFactory`、`mint`、`validate_scope_binding` | 所有实体/工件；标题/章号永不作为 ID |
| `assistant_intent.rs` | 助手意图与草稿 | `CLASSIFY_ASSISTANT_INTENT`、`draft_setup_change` | 助手入口 |
| `assistant_answer.rs` | 助手先查后答 | `PLANNER_MENU`、`checked_plan`、`grounded_answer` | 助手问答；模型不写 SQL |
| `work_memory.rs` | 长期记忆纯逻辑 | `Memory/Correction`、`established`、`worn`、`recall_within`、`timeline` | 写手记忆；派生可重建 |

### 12.2 `repositories/`（数据访问层）

| 文件 | 负责的表 | 关键函数 | 影响范围 |
| --- | --- | --- | --- |
| `artifacts.rs` | artifacts/artifact_payloads/artifact_dependencies/canonical_heads/gc_receipts | `insert_candidate`、`promote_head`、`commit_candidate`、`collect_expired_candidates` | 所有工件版本与 head |
| `narrative.rs` | canon_*、obligations、foreshadows、mystery_states、chapters/volumes、planning ledger、task states、receipts | `canonical_final_bodies`、`current_canon(_bounded)`、`active_obligations_for_relevance`、`task_states_by_ids` | 规划、审计、助手、完结（最大只读原语库） |
| `ops.rs` | search_documents(_fts)、backup/integrity/wal/vacuum、分页投影、`chapters` | `SearchService`、`BackupService`、`deep_integrity_check`、`single_chapter`、`chapter_paragraphs` | 搜索、备份恢复、阅读器正文（批次 52 段落） |
| `runtime.rs` | jobs/job_steps/job_leases/job_checkpoints、model_runs/usage/cost、budget、production_events | `DurableJobService`、`update_stage`、检查点/租约/暂停恢复 | 所有长任务与模型调用 |
| `production.rs` | jobs、model_*、budget、chapters、production_events、repair_* | `center_projection`、`chapter_quota` | 制作中心 |
| `project_entry.rs` | artifacts/heads、books/volumes/chapters、budgets | `latest_generation`、`canonical_head`、`opening_progress` | 建项/开篇 |
| `provider.rs` | project_settings + 全局 JSON | `read/write_global`、`read/write_project`、`chapter_length_range` | 模型配置、脱敏 |
| `support.rs` | support_checkpoints、domain_receipts、repair_* | `save/load_repair_plan`、`claim_repair_authorization` | H01/H03 |
| `ui_projection.rs` | volume_plan_index、planning_state_ledger_index、canon_*、history | `volume_detail`、`decisions`、`chapter_versions`、`canon`、`history` | 只读 UI |
| `volume_lifecycle.rs` | volumes、volume_plan_index、planning projection、replans、close/handoff | `with_planning_health_refresh`、`update_plan_index`、`record_route_replan` | B09 卷边界 |
| `work_memory.rs` | work_memory、sources、sync_state、owner_corrections、canon_entities | `refresh`、`earlier_memories`、`add/revoke_correction`、`sync_memory_entities` | 记忆视图/写手召回 |
| `health.rs` | health_projection_*、issue_projection、route_scope、model/budget 源 | `ensure_current`、`flush_dirty`、`issue_page`、`load` | 健康投影 |
| `endgame.rs` | volumes/chapters/books、canon_*、obligations、foreshadows、mystery、receipts | `read_completion_input_with_contract_and_threads`、`domain_digests` | 完结判定 |
| `export.rs` | artifacts/payloads/heads、chapters | `with_current_final_chapters`、`stream_final_chapter_body` | TXT 导出 |
| `change_retcon.rs` | change_requests/impact_*/retcon/stale_queue/dependency_edges | `expand_impact_batch`、`insert_decision`、`activate_stale_queue` | B12 持久化 |
| `craft.rs` | style_samples、artifact_payloads、canon_events/evidence | `save_style_sample`、`prior_plan_crafts` | 风格样本（本机私有） |
| `mod.rs` | - | 仅模块导出 | - |

### 12.3 子目录

| 目录 | 文件与职责 | 关键约束 |
| --- | --- | --- |
| `commit/` | `mod.rs`：`CommitService`（唯一提交/回执权威）；`deltas.rs`：`apply_all` 写 canon/obligation/foreshadow/knowledge/state/dependency/job/decision；`final_gate.rs`：提交前校验 | 事务内完成、回执摘要二次复算、B08 额外物化证据/事件 |
| `narrative/` | `mod.rs`：线程升级规则；`runtime.rs`：上下文编译器（8192 token/64KB 硬预算、`relevant_state_digest`）；`responsibility.rs`：责任调整/变更请求 | 上下文只读、预算裁剪顺序固定、线程状态未知即报错 |
| `health/` | `mod.rs`：8 因子健康投影与分页 | 只读、可重建、无模型调用；revision 前后复核 |
| `catalog/` | `mod.rs`：项目注册表、库级命令回执 | 项目生命周期唯一入口 |
| `harness/` | `mod.rs`：H01/H02/H03 只读诊断与授权修复执行器 | 能力白名单、输入摘要、结果上限 |
| `generated/` | `contracts/{types,validators,schema_versions}` | `// DO NOT EDIT`，由 contracts 生成 |
| `search/ jobs/ export/ integrity/ backup/ telemetry/ model_transport/` | 空占位（`.gitkeep`） | 真实实现分别在 `repositories::ops`、`repositories::runtime`、`src/export.rs` 等；新增模块前先确认是否应归入现有 owner |

### 12.4 `project_db/` 与迁移

- `paths.rs`：`AppPaths`（catalog.db、projects/、trash/、.staging/）；拒绝空/`..`/分隔符/越界项目 ID。
- `connection.rs`：只读连接 `query_only`；可写连接 `foreign_keys=ON`、`busy_timeout=5000`、WAL、`synchronous=FULL`；`migrate_catalog/migrate_project` 逐版本 `BEGIN IMMEDIATE`，失败回滚；迁移 SQL 用 `include_str!` 编译。
- `read_pool.rs`：全局 16、每项目 4 的只读连接池，LRU 驱逐与失效。
- `mod.rs`：`ProjectManager` 是项目读写仲裁层——单写者 + 3s 等待、维护门禁、读租约、创建（staging→迁移→健康→搜索→quick_check→原子 rename→注册）、打开（迁移前备份、失败标 RECOVERY）、备份/恢复（校验+`.pre-restore` 回退+崩溃恢复）、复制/删除/重命名/reconcile。
- 迁移 0001–0021：目录库、项目权威、命令幂等、长篇主干、提交增量、运维、B05 叙事、H01 检查点、H03 修复、B09 卷生命周期、B12 变更、B13 健康索引/投影、FX7/FX11 索引、风格样本、WM1/WM2/WM3 记忆、T50 删 19 张预留表。运行时核心表清单见 `TABLE_MAP.md`。

---

## 13. 前端地图（Vue 3 + Tauri）

### 13.1 入口与路由

`index.html → src/main.ts → src/App.vue → AppShell + RouterView`。路由在 `src/app/router.ts`，`meta.scope` 决定库级/项目级；左侧导航唯一真源是 `ui/presentation/workspaceAreas.ts`（五区：首页/写作/故事/稿件/资料库）。

| 路由 | 页面 | 后端主查询 |
| --- | --- | --- |
| `/projects`、`/projects/new` | ProjectLibrary、CreationLaunch | `query_project_library`、`query_market_opportunities` |
| `:id` | ProjectOverview | `query_project_overview` |
| `:id/market`、`directions`、`setup`、`craft`、`opening` | 市场/方向/设定/风格/开篇 | 对应 `query_*` |
| `:id/production` | ProductionCenter（核心台） | `query_production_center` + 轮询 |
| `:id/volumes[/:volumeId]` | VolumeManager / VolumeWorkspace | `query_volume_*`、`query_plan_route` |
| `:id/decisions` | DecisionInbox | `query_decisions` |
| `:id/read` | ManuscriptReader | `query_reader_volumes/chapter_*`、导出 |
| `:id/graph`、`health`、`completion`、`history`、`settings` | 图谱/健康/完结/历史/设置 | 对应只读投影 |
| `/real-llm-gate` | RealLlmGate（验收） | 全链路命令 |

### 13.2 Store → Port 架构

```
页面/组件 → Pinia store（projectStore / projectLibraryStore）
          → FrontendPort（src/application/contracts.ts）
          → app/providers/runtimePort（Tauri / R4 bridge / browser-demo）
          → __TAURI__.core.invoke('query_*' | 'execute_command')
```

- 读：`projectId + scope + cursor + pageSize` 只读投影；Pinia 不是权威，事件只触发重查。
- 写：`CommandRequest{type,commandId,projectId,expectedRevision,idempotencyKey,requestedAt,payload}`；`accepted ≠ committed`；写锁、revision、`commandId/projectId` 绑定、未知结果只重查不重提。
- 同项目内切页不得重新 `openProject`（批次 53）：否则 `loadSequence` 递增会让在途命令的 binding 失效，命令状态永久停在 `processing`，全局写锁无法释放。`executeCommand` 在 binding 失效时也必须结算该命令状态。
- 暂停/取消只在下一次步骤边界生效（FX-15），模型调用不会被中断；UI 必须显示“已请求、当前调用返回后生效”。
- 仅 `Completion.vue`、`RealLlmGate.vue` 直接拿 port；其余页面只经 store。

### 13.3 页面职责

| 文件 | 职责 |
| --- | --- |
| `ProjectLibrary.vue` / `CreationLaunch.vue` | 库列表与新建（念头/市场） |
| `ProjectOverview.vue` | 首页阶段/进度/成本/健康/下一步 |
| `MarketStrategy.vue` / `PitchReview.vue` / `StorySetup.vue` / `CraftSetup.vue` / `OpeningReady.vue` | 开篇五步工作台 |
| `ProductionCenter.vue` | 运行态、阻塞、闸门策略、线程责任、修复授权、签约、暂停恢复、章配额 |
| `VolumeManager.vue` / `VolumeWorkspace.vue` | 分卷列表、卷意图/计划编排、章准备、关卷/交接 |
| `DecisionInbox.vue` | 待决定收件箱 |
| `ManuscriptReader.vue` | 卷→章→正文/版本、搜索、TXT 导出、读者修订 |
| `CanonGraph.vue` / `LongFormHealth.vue` / `Completion.vue` / `HistoryCenter.vue` | 图谱、健康、完结、变更/Retcon |
| `SettingsPage.vue` | 项目/全局设置、Provider、备份/恢复、完整性、定价 |
| `ProjectAssistant.vue` / `UnavailableFeature.vue` | 未被路由引用（助手由 Dock 承担）；保留但不要新增依赖 |

### 13.4 组件、展示、流程、运行时

- 壳与通用件：`AppShell`、`ProjectAssistantDock`、`CommandFeedback`、`RuntimeBanner`、`ContinuityPanel`、`NarrativeValidation`、`ChapterLengthPicker`、`ResumeConditionFields`、`WriteLockBanner`、`LoadingBlock`、`MetricCard`、`PageHeader`、`BaseModal`、`BaseDrawer`、`VolumePlanningProgress`、`ProjectSwitcher`。
- 展示层：`productLanguage`（用户文案/内部 token 清洗/错误码映射）、`projectLabels`、`homeNextStep`、`assistantPresentation`、`healthLanguage`、`chapterLength/chapterQuota`、`continuity`、`productionRunState`、`progress`、`decisionWorkspaces`、`providerPresets`、`canonGraphLayout`、`workspaceAreas`。
- 流程：`flows/b12RetconFlow`、`readerRevision`、`backupRestore`、`resumeCondition`。
- 运行时：`runtime/productionRuntimeSync`（750ms 轮询）、`volumePlanningRuntimeSync/orchestration`。
- 创意技能：`production/skills/runtime.ts`（注册表、选择、加载、64KB/64refs 预算、输出规范化、10 维启发式质量）。

### 13.5 `contracts/`

- `schemas/`：TS/Rust/持久化/IPC 唯一 JSON Schema 真源（artifact/commit/command/query/project/production/narrative/health/shared）。
- `model-output/`：每个模型步骤的输出形状，用于提示与一次重试校验。
- `resources/`：门策略、签约评估、风格原型（带清单与摘要）。
- `rules/`：`chapter-quality-r1.json`（75 分通过、维度 floor 70、五项权重）。
- `manifests/`：schema 清单、前端↔Tauri↔Rust 命令绑定。
- `fixtures/` 与 `tools/`：valid/invalid/golden 样例、合同生成与哈希校验。

---

## 14. 测试与校验脚本

### 14.1 `src-tauri/tests/`（77 个顶层测试）

| 组 | 覆盖 |
| --- | --- |
| `b01_*` | 证据、库 revision、开篇生命周期、查询走索引、Stable ID、时间线 |
| `b02_*` | CommitBundle/回执/门证书、开篇评估与书级重规划 |
| `b03_*` / `b04_*` / `b08_h03/` | 运行时与卷规划、运维/市场/导出、B04 细则、修复边界 |
| `b05` / `b06_h01` / `b07_h02` / `b09_h04` | 叙事合同、上下文编译、语义闸门、任务真实性 |
| `b10_*` | 创意技能、质量分离、负例矩阵 |
| `b11` / `b12_*` / `b13_*` / `b14_*` | 入口、变更/Retcon、健康、终局 |
| `craft_v3_*` + `craft_v3_support/` | 底稿/风格卡/事实/计划检查/写作全链 |
| `fx2/fx10/fx17/fx21` | 卷容量、真实写作、离线 replay、助手意图 |
| `real_provider_*` / `real_ipc_e2e` / `tauri_ipc_smoke` | 真实模型与 IPC 端到端（需钥匙串/环境变量） |
| `wm1/wm2/wm3` / `qc1` / `rp1` / `plan_reminder_replay` | 记忆、纠错、连续性、重复、提醒回放 |
| `project_*` / `commit_integration` | 项目生命周期、复制重映射、命令恢复、提交集成 |

### 14.2 `scripts/`

| 组 | 作用 |
| --- | --- |
| `verify-architecture` / `verify-module-boundaries` / `architecture-rules` | 分层导入矩阵、Demo ID 泄漏、临时目录泄漏 |
| `verify-b0x/b1x-*`、`verify-b13-*`、`verify-b14-*` | 各批次架构/证据真实性/冻结输入/路径约束 |
| `run-b*-evidence-gates` | 跑 cargo/契约/UX/架构门，产出证据目录 |
| `generate-b*-acceptance` / `assemble-b*-package` | 生成验收结论、组装唯一交付 zip 到桌面 `交付包` |
| `capture-*` | Playwright 截图证据 |
| 辅助 | 包一致性、技能部署清单、签约资源、能力对齐、密钥扫描等 |

---

## 15. 影响范围与维护指南

### 15.1 改哪里，影响什么

| 改动位置 | 直接影响 | 必须同步 |
| --- | --- | --- |
| `provider.rs` 提示词/能力 | 所有模型步骤输出 | §3、`contracts/model-output/*`、`model_output.rs` |
| `production.rs` 阶段/重试 | 全部章节生产、预算、检查点 | §1、§4、`tests/craft_v3_*`、`real_provider_*` |
| `commit/deltas.rs` / `final_gate.rs` | 权威数据与回执 | `TABLE_MAP.md`、迁移、`b02/commit_integration` |
| `repositories/*` SQL | UI 投影/健康/记忆/导出 | `TABLE_MAP.md` 读写归属、对应单测 |
| `contracts/schemas/*` | TS/Rust 类型/IPC/持久化 | `npm run contracts:generate`、drift-check、golden |
| 前端 store/port | 页面数据与写命令 | `manifests/chapter_query_binding.json`、store 测试 |
| 迁移/表 | 项目打开与恢复 | `TABLE_MAP.md`、迁移测试、备份恢复测试 |

### 15.2 新增代码的放置规则

- 新的权威写入：只能进 `CommitService` + CommitBundle；不允许页面/技能/助手直写。
- 新的只读投影：放 `repositories/ui_projection.rs` 或对应 owner（健康→`repositories/health.rs`，记忆→`repositories/work_memory.rs`）。
- 新的 B09/B12/H0x 流程：生命周期在顶层 owner 文件，SQL 原语进对应 `repositories/*`。
- 新的长任务：走 `repositories/runtime.rs` 的 durable job；阶段名与 `STAGES` 对齐。
- 新的前端页面：路由 + `workspaceAreas` + store 方法 + port 查询 + `query_*` 命令 + 合同绑定，五处缺一不可。
- 新的表/迁移：先改 `TABLE_MAP.md` 与架构文档，再写迁移；禁止新增未接线预留表。

### 15.3 本地构建与运行

```bash
cd /Users/mac/Desktop/moheng-App
npm run dev                 # 前端热更新 :1450
cd src-tauri && cargo run   # 开发模式启动桌面端（加载 devUrl）

npm run build               # 类型检查 + 前端产物 dist/
cd src-tauri && cargo build --release --features custom-protocol   # 发布版（内嵌 dist）
```

> 必须带 `--features custom-protocol`。只跑 `cargo build --release` 会保留 `devUrl`，产物会去连 `http://localhost:1450`，Vite 未开时表现为白屏（批次 52 实踩）。正式打包入口仍是 `tauri build`，它自动启用该 feature。

发布版二进制：`src-tauri/target/release/ai-novel-production-system`。真实模型测试需要钥匙串中的 Provider 密钥，沙箱内会报 `SecretUnavailable`，应在系统终端运行。

