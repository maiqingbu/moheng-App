# 墨衡代码地图与排查手册（Living Doc）

最后更新：2026-12-31（全项目只读审查与地图补录：无代码改动；补录 `command_contract.rs`/`humanity.rs`/`revision_acceptance.rs`/`submission_batch.rs`、`repositories/work_report.rs`/`zhuque.rs`、`autopilot/*`，同步后端 83 个 `.rs`（顶层 39）、前端 84 个 `.ts/.vue`（其中 `.vue` 41）、命令前端 68 / 合同 70 / Tauri 注册 65、测试 103（顶层 87）、迁移 0001–0021、`B08_REVISION_*` 错误码与质量策略软门口径）— 原：2026-12-28（S3-4 离线批量导出与投稿清单联动：新增 `submission_batch.rs`、`export_submission_batch` 命令、作品库「批量导出与投稿清单」面板与投稿门槛/一致性核对；无新表/迁移/Engine/错误码）— 原：2026-12-28（S3-1 本地多书自动队列：新增 `autopilot/queue.rs` 与 `run_autopilot_queue` 命令、作品库「多书自动队列」面板与 `projectLibraryStore` 队列驱动、两书隔离集成测试与队列单测；无新表/迁移/Engine/错误码）— 原：2026-12-28（S3-5 只读运行报告：新增 `repositories/work_report.rs`、`export::write_work_run_report_json`、`query_work_run_report`/`export_work_run_report`、生产中心「运行报告」面板与 JSON 导出、Jarvis 运行报告问答、本地任务/模型网关边界文档与契约测试；无新表/迁移/Engine/错误码）— 原：2026-12-28（S2 离线质量能力：S2-1 人味代理 `humanity.r2` 与回放集、S2-4 G1/G2/G3/G6/G7、S2-3 人味自修闭环）— 原：2026-12-28（审查 5 问题修复：自动驾驶运行中暂停/取消先重查活动任务、状态投影过滤常规提醒、卷末交接返回 Continue、识别 CANCELLED 任务停止、Jarvis 模式切换指引更新；无新表/迁移/Engine/错误码）— 原：2026-12-28（S1-B 自动驾驶前端界面：新增 `AutoPilotPanel.vue` 嵌入创作启动/写作/作品概览，`projectStore` 自动创作步进循环与暂停续写、模式切换与预算保存，历史中心「自动驾驶」筛选，`query_autopilot_status`/`autopilot_run` 前端接通；修复设置保存清空 `mode` 与分步审计事件 id 冲突；无新表/迁移/Engine/错误码）— 原：2026-12-28（S1-A 自动驾驶后端全套：新增 `autopilot/` 应用服务、`autopilot_run` 写命令与 `query_autopilot_status` 查询）——原：2026-12-24（P4-07 前端映射/工程字段收口、P8 LATER-01 导演/全自动模式真实化；P1-05 完结真实验收暂缓）——原：2026-12-23（P4-01~P4-06：作者语言收口、作品记忆页/助手记忆能力/死入口接入、正反测试与真实桌面验证通过；25 章作品记忆 56 条/事件 27 条；助手真模记忆问答 3 次调用/3 分；P1-05 第 25 章后卷 1 仍 BLOCKED，P1-06 待朱雀账号，P2-01 待打包环境，LATER-01~03 保留）
维护规则：每个批次结束前更新本文件；新增文件、模块、模型能力、闸门、错误码、数据表时必须补表。行号会漂移，优先按“文件 + 函数名/符号”定位；本文行号仅作参考，以符号为准。

相关文档：
- **详细可维护代码地图（2026-12-22 初版，2026-12-31 复核补录；全仓 83 个 Rust + 84 个 `.ts/.vue` 前端文件索引、能力/输入白名单/Skills/表单/排障树）**：`docs/development/CODE_MAP_DETAILED.md`
- 需求任务拆解与进度表（2026-12-22 只读审查）：`docs/development/REQUIREMENTS_TASK_PROGRESS.md`
- 逐模块 LLM 流程模拟记录（2026-12-22，静态推演未调真模）：`docs/development/MODULE_FLOW_SIMULATION_20261222.md`
- 数据表地图与死表台账：`docs/development/TABLE_MAP.md`（所有表的作用/读写/状态）
- 架构与分层：`docs/code-wiki/01-架构总览.md` ~ `07-模块索引与依赖规则.md`
- 运行时架构权威：`docs/architecture/Narrative_Runtime_Architecture_Amendment_R1_FROZEN.md`
- 生产与验收规则：`docs/development/PRODUCTION_RULES.md`
- 质量治理历史：`docs/development/QUALITY_CONTROL_DESIGN.md`
- 待办与批次：`docs/development/BACKLOG.md`

## 当前入口与分层（2026-12-17）

基线为 `0293dde7e6447010759c04b553e0868bfd6e7b9f` 加当前未提交改动。下列为源码定位，运行验证范围见[详细功能说明](./COMPLETED_FEATURES_VERIFIED_20261217.md)。下文保留既有批次记录，历史验收数据须按对应版本理解。

| 层 | 入口与职责 |
| --- | --- |
| 桌面 | `src-tauri/src/main.rs` 创建 Tauri 状态、配置数据根目录并注册命令 |
| 页面 | `src/main.ts` 挂载 Vue、Pinia、路由；`src/app/router.ts` 定义作品库、工作区及设置入口 |
| 状态 | `src/ui/stores/projectLibraryStore.ts` 管理作品库，`projectStore.ts` 管理当前作品投影和命令状态 |
| 传输 | `src/app/providers/runtimePort.ts` 选择桌面 IPC、显式验收桥或显式浏览器演示；`src/infrastructure/tauri/frontendPort.ts` 映射命令与查询 |
| 命令 | `src-tauri/src/commands.rs` 的 `handler`、`execute_command`、`execute_command_impl` 负责注册、分派和查询 |
| 生产 | `production.rs` 编排章节，`planning.rs` 与 `volume_lifecycle.rs` 管规划和换卷，`chapter_craft.rs` 与 `chapter_quality.rs` 执行检查 |
| 自动驾驶 | `autopilot/`（`policy.rs` 失败分类、`flow.rs` 投影驱动状态机、`gateway.rs` 接口、`kernel.rs` 生产适配、`queue.rs` 多书调度）；`autopilot_run` 写命令，`query_autopilot_status` 查询，`run_autopilot_queue` 每轮调度既有单书步骤，审计写既有 `production_events` |
| 批量导出与投稿清单 | `submission_batch.rs`（`submission-batch.r1`，复用 `export::create_export` 与 `signing.submissionChecklist`，原子写 `submission-batch.json`）；`commands.rs` 的 `export_submission_batch`；作品库 `SubmissionBatchPanel.vue` |
| 运行报告 | `repositories/work_report.rs`（`work-run-report.r1` 只读投影）；`commands.rs` 的 `query_work_run_report`/`export_work_run_report`；`export.rs::write_work_run_report_json`；写作页 `[data-work-run-report]` 与 Jarvis 摘要；边界见 `docs/architecture/LOCAL_TASK_MODEL_GATEWAY_BOUNDARY.md` |
| 写入 | `commit/mod.rs`、`commit/final_gate.rs` 管事务和终审；`repositories/` 负责领域读写 |
| 持久化 | `catalog/` 与 `project_db/` 管作品目录和独立数据库；`src-tauri/migrations/` 管迁移，表归属见 [TABLE_MAP](./TABLE_MAP.md) |
| 合同与服务 | `contracts/` 和两端 `generated/contracts/` 提供共享合同；`provider.rs`、`model_transport/` 管模型请求，`model_output.rs` 管输出约束 |
| 其他领域 | `signing.rs` 管签约，`change_retcon.rs` 管变更，`work_memory.rs` 管记忆，`health/` 管健康，`endgame.rs` 管完结，`export.rs` 管导出 |

桌面操作沿页面 → Store → Tauri Port → IPC → 命令或查询 → 领域逻辑与仓储 → SQLite → 投影回读。浏览器演示由 `browser-demo/` 的内存数据支撑。生产测试桥需显式配置，不能作为原生窗口的运行证据。

---

## 2026-12-22 修复记录（WRITE-04 / WRITE-05）

- `model_output::normalize`（`normalization_context`）在 `production.rs` 两处模型调用解析后、输出合同检查前运行：摘除显式 null 的 `stageStepProgress`/`sourceChapter`；在编号正文唯一匹配时补 `narrativeIssues[].sentence`；`impossibleTogether` 缺省 false；去掉 null `hardEvidence`；`AUDIT_EXTRACT.evidenceRanges` 缺省 `[]`，`unresolvedHard` 仅在 `COMPLETE_*`/`UNRESOLVED_HARD` 时推断。歧义与残缺项仍失败重发，`salvage_continuity_payload` 改为接收规范化后的业务对象。
- `repositories/production.rs::CHAPTER_RUN_ALLOWANCE` 曾 16 → 32 以覆盖当时强制检查；同日 WRITE-06 成本审查后回到 **16**：削减固定调用和上下文后，正常章约 1 次章纲 + 6–10 次生产，16 次留一次真实重试余量；取消/极端失败由作者按次追加额度，不再抬高全局默认。已有章预算保留原额度。
- `production.rs` 新增 `provider_visible_input(capability, input)`：`ConfiguredProductionGateway::invoke_provider_with_config` 只把 `prompt`、动态 `*Feedback` 与该能力提示词实际读取的字段序列化给模型；`RENDER_CHAPTER_CRAFT`/`PLAN_CHAPTER_CRAFT` 不再收到 `contextManifest`、`authorityContext`、`chapterPlanRef` 等未引用或重复的权威快照；`VERIFY_STAGE_STEP` 不再塞入 3 章旧正文（输入构造处也删除了 `extend_continuation_input`）；`CONFIRM_NARRATIVE_CONTINUITY` 只留 `chapterNumber/bodySentences/priorChapters/confirmNarrativeIssues`；`AUDIT_EXTRACT` 去掉内部引用字段；2026-12-22 P1-02 起 31 个模型能力全部有显式字段白名单（保留 `prompt` 与动态 `*Feedback`），仅未知能力回退完整输入。确定性测试网关看到的仍是完整输入。
- `production.rs`：`ConfiguredProductionGateway::judges_plan_landing` 改为 `false`，真实提供方不再为只观察不拦截、无下游消费者的 `CHECK_PLAN_LANDING` 多花一次调用；确定性夹具契约不变。`provider.rs` 的 `CONFIRM_NARRATIVE_CONTINUITY` 提示词点名 `confirmNarrativeIssues` 输入字段；`RENDER_CHAPTER_CRAFT` 明确禁止 JSON 外点评/道歉/第二版。
- `planning.rs` 新增 `fit_horizon_preview`：每轮规划检查前把 `horizonPreview` 规范化到 `horizon_slot_range` 允许的条数（丢弃空项、截断超量、补“待后续规划确定”占位），`fit_lenient_plan_shape` 复用；`production.rs` 的规划 `accept` 在检查前调用，消除隔离第 11 章同秒 3 次 PLAN 重发中的 2 次计数重发。`craft_v3_planning` 的短预览用例同步改为“自动补齐，只回传写作问题”。
- `provider.rs`：`RENDER_CHAPTER_CRAFT` 的 `[PROSE]` 加入人工节奏/口语/反 AI 腔与禁用词要求；`REWRITE_PASSAGES` 与 `ADJUST_CHAPTER_LENGTH` 保留毛边并禁止回加 AI 腔。`model_output` 测试包含提示词回归断言。
- 新验证记录见[修复计划](REPAIR_PLAN.md#2026-12-22-执行记录write-04--write-05--write-02-续写)与 [WRITE-06](REPAIR_PLAN.md#write-06-生产控制链与成本审查静态审阅--离线测试未调用真实模型)。

## P0 修复记录（2026-12-17）

- 首页 `query_project_overview_impl` 使用 `repositories/ui_projection.rs::current_volume_summary` 读取当前卷及正式章完成率。
- `chapter_quality::evaluate` 的字数评分使用 `ProductionModelGateway::enforces_chapter_length` 的同一适用条件。配置模型仍执行原有长度及质量门槛。
- 签约验收入口先检查正式评估与确认平台，再请求正式总纲。相关修复及剩余项见[修复计划](./REPAIR_PLAN.md)。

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
| 想知道作品到底记住了什么 | 作品页“资料库 → 作品记忆”，或项目助手记忆查询 `query_work_memory`；只读视图 `query_memory_view`，见第 10 节 |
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

关键事实：
- 一章的运行状态由 durable job 管理；失败会记 `FAILED` 与错误码，重试可复用与当前章纲匹配的检查点。
- 检查点结构是 `ChapterProseCheckpoint`（`input_digest / body / body_digest / renderer / prose_run_ids / craft_skills`）；只有 `input_digest` 相同、且没有连续性暂停时才复用。
- 暂停不是失败：连续性确证 blocker 或硬事实未修掉时，候选被保存为待复核，命令返回 `B08_NARRATIVE_REVIEW_REQUIRED`，由作者决定改写或批准变更。

### 1.1 已提交章的修订（批次 60，2026-12-11）

同一条 `production_start` 命令，payload 带 `revision` 即进入修订模式：

| 项 | 行为 | 校验/错误码 |
| --- | --- | --- |
| 入口 | 阅读页「按修订意见重写本章」→ `production_start` + `payload.revision{instruction, ofFinalRef?, changeRequestId?}` | 缺意见 `B08_REVISION_INSTRUCTION_REQUIRED` |
| 基线 | 章未提交 → 拒绝；`ofFinalRef` 省略时用 `chapters.final_artifact_id/final_version`；与当前正式版本不一致 → `B08_REVISION_STALE` | `B08_REVISION_NOT_COMMITTED` |
| 章纲 | 复用该章 canonical `ChapterPlan` + 原 `ContextManifest`，不重新规划；以「正式正文的 `chapterPlanRef` == 当前章纲」证明章纲有效，不比对 stale digest | `B08_REVISION_PLAN_MISMATCH` |
| 写手修订输入 | 默认 `revisionDraft.previousBody`，显式 `revision.sceneDrafts=true` 启用场景参考。两路均包含 `acceptance` | `production.rs::revision_render_payload` 与 `revision_acceptance.rs` |
| 提交 | 同一 CommitBundle：新 `FinalChapter` 版本写 `chapters.final_*`，旧版本留在 artifacts；`commit/mod.rs` 的 `replaced_finals` 重开依赖旧证据的 Stage Step | 质量门同正常章 |
| 事实 | Canon / Knowledge / Obligation / Foreshadow / State 增量写进 `CHAPTER_REVISION_FACT_REVIEW` 决策（`outcome=PENDING`），不进本次 bundle | `canonDelta` 等为空数组 |
| 确认 | 待决定页「确认写入事实 / 保持原样」→ `chapter_revision_confirm{decisionId, choice}` → 独立 CommitBundle 写 deltas 或仅关闭决策 | `B08_REVISION_DECISION_NOT_FOUND / _TYPE / _SETTLED` |
| 顺序 | 修订跳过 `B08_CHAPTER_ORDER_REQUIRED` / `B08_OPENING_ORDER_REQUIRED`；`executionMode` 可省略，给了就必须一致 | `B08_EXECUTION_MODE_MISMATCH` |
| 版本显示 | 修订的新正文是新 artifact（自身 version 从 1 开始），`ui_projection::chapter_versions` 与 `ops::single_chapter` 按「本章第几个正式版本」显示 v1/v2，`canonical_heads` 指向新版本标记 current | — |
| 影响清单（批次 63） | 提交前比对后续各章 canonical `ChapterPlan`：章的旧正文句子（≥10 字、按句切分）仍被后续章纲逐字引用、且新正文已不含该句，即列为影响项（章号/标题/是否已提交/引用原文），写入同一条 `CHAPTER_REVISION_FACT_REVIEW` 的 `payload.impacts` 与 `impactSummary{laterChapters,affected}`；只报告，不改后续正文或章纲 | — |
| 两条线路（批次 63） | 阅读页提交前选「改这一章」（上述修订）或「只影响后面」：后者不发修订，用 `memory_correction_add` 把这句意见记成往后章节的写作要求（`owner_corrections`，设置里可撤销），已提交正文不动 | `WM2_CORRECTION_CONTENT_REQUIRED` |
| 失败续跑（批次 63） | 修订停在半途时，production 投影给 `activeChapterId/activeChapterNumber/activeRevision{changeRequestId,instruction}`（取自该章的 `MANUSCRIPT_READER_REWRITE` 变更单）；写作页主按钮变「按原意见继续修订第 N 章」，按原意见带 `retryOfJobId` 重发 `production_start`，不生产下一章 | `B08_RETRY_JOB_*` |

实现：`production.rs`（`chapter_revision` / `revision_render_input` / `validate_revision_plan_binding` / `confirm_chapter_revision`）、`repositories/narrative.rs`（`committed_final_ref` / `artifact_payload_at`）、`repositories/production.rs`（`decision_record`）、前端 `src/ui/flows/readerRevision.ts` 与 `ManuscriptReader.vue` / `DecisionInbox.vue`。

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
| `priorNarrativeBrief` | `ChapterHistory::extend_continuation_input` | 最近 3 章结构化摘要：目标、角色、场次类型、结尾、实际事件与末段摘录（S2-4 G1，2026-12-28） |
| `recentCommittedProse` | 最近 3 章正文各取**末尾最多 600 字** | 承接语气与复制兜底；不再喂整章原文（S2-4 G1，2026-12-28） |
| `recentChapters` | 最近章的目标与结尾 | 比正文短，用于延续语气与走向 |
| `avoidPhrases` / `avoidTics` / `avoidDetails` | 重复检测 | 负面清单，只是提示，不阻断 |
| `stateLedger` | 事实台账 + 事件 | 数字、日期、伤口、持有物、已披露信息 |
| `styleCard` / `openingPromise` | 签约确认内容 | 文风与开篇承诺 |
| `humanityAnchor` | `humanity::style_anchor`（S2-3，2026-12-28） | 由 `humanity.r2` 合同派生的写前风格锚点与反 AI 腔硬约束；每次 RENDER 注入并随 `RENDER_CHAPTER_CRAFT` 白名单透传，改写输入同样附带 |
| `ownerCorrections` | `owner_corrections` | 作者纠正；有 subject 过滤，见 2.3 |
| `establishedFacts` | `work_memory` 召回 | 已定细节（两章门槛 + 写腻剔除），40 条 / 6000 字预算 |
| `establishedFactsOmitted` | 召回预算 | 本章预算裁掉的已定细节条数（`MEMORY_CONTEXT_BUDGET`） |
| `eventTimeline` | `canon_events` | 已发生事件（最近 40 条 + 章纲点名），规划与写手共用 |
| `craftGuidance` | 技能包 | 本章应使用的方法提示 |

### 2.2 提示词分层（批次 45）

`RENDER_CHAPTER_CRAFT` 与 `PLAN_CHAPTER_CRAFT` 的提示词按固定顺序分段：
`[PRIORITY]` → `[CONTRACT]` → `[CHAPTER TASK]` → `[SCENES AND PEOPLE]` → `[LEDGER AND CONTINUITY]` → `[WORLD STATE]` → `[DICTION]` → `[PROSE]` → `[PLAN AND FORBIDDEN]` → `[ENDING]` → `[FEEDBACK]`。

优先级：`ownerCorrections` > 本章任务 > 输出契约与检查 > `craftGuidance` > 风格偏好。

### 2.3 作者纠正的适用范围（P2-01）

`ChapterPlanner::extend_input` 读取全部活动纠正，给章纲保留对象与安排的选择空间。作品级写作规矩以空对象保存，写作阶段也会读取。写手按场景角色的完整姓名匹配故事底稿中的人物。物件和事件仍按章纲文本匹配。撤销或重开继续走现有写作规矩读写入口。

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

- 能力总数 **31**（生产相关 15：PLAN/RENDER_CHAPTER_CRAFT、PLAN_STRATEGY、RENDER_CHAPTER、ADJUST_CHAPTER_LENGTH、CUT_CHAPTER、REWRITE_PASSAGES、REPAIR_CANDIDATE、REVIEW_CHAPTER、AUDIT_EXTRACT、CHECK_CONTINUITY、CONFIRM_NARRATIVE_CONTINUITY、VERIFY_STAGE_STEP、SELECT_MAIN_EVENT、CHECK_PLAN_LANDING；其余 16：测试/助手/方向/签约/续写/设定类）。上表只列生产主链常用项，全量能力与输入白名单见 `CODE_MAP_DETAILED.md` §5 与 `production.rs::provider_visible_input`。
- 温度/采样实际值以 `provider.rs` 为准：`RENDER_CHAPTER_CRAFT` 0.8、`REWRITE_PASSAGES` 0.7、`ADJUST_CHAPTER_LENGTH` 0.7、`PLAN_CHAPTER_CRAFT` 0.7；`REWRITE_PASSAGES` 白名单已含 `humanityNotes`/`humanityAnchor`/`humanityRewrite`/`humanityEditBudget`。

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
| 连续性确证 | `production.rs` | 改写后仍有 HIGH 且引文可定位（含确认后的 `repeated_event`；2026-12-27 S0-B 起） | `B08_NARRATIVE_REVIEW_REQUIRED`（暂停，非失败） |
| 硬事实 | `chapter_craft::hard_fact_findings` | 格子/只数、断口新旧、日期钟点与所述时长算术矛盾等自相矛盾 | `B08_NARRATIVE_REVIEW_REQUIRED` |
| 输出完整性（T50） | `chapter_craft::body_integrity_findings` | 正文仍含 JSON 花括号/方括号、代码围栏、`\n`/`\t` 转义或 `}，{` 拼接 | `B08_BODY_INTEGRITY` |
| 文本完整性（批次 73；S2-4 G6/G7） | `chapter_craft::text_integrity_findings` | 正文以冒号/开引号/`（` 结尾且后面没有内容、引号不成对、连续两段完全相同；另含占位人名（保安甲/王某/某某等，`placeholder_name_findings`）与一句一段分镜体（至少 20 个叙述段、单句占比 >85%、平均 ≤25 字，`paragraph_style_findings`） | `B08_TEXT_INTEGRITY` |
| 计划未落地（批次 73/74，2026-12-14 起停用代码判定；2026-12-22 WRITE-06 关闭真实调用） | `CHECK_PLAN_LANDING`（模型语义判定）→ `candidate.payload.planJudgment` | 代码逐字/二字组判定已注释停用；模型判定结果只记录、不阻断且无下游消费者，真实提供方 `judges_plan_landing=false` 默认不再发起调用（确定性夹具契约保留） | 无（不再调用） |
| 质量未达标（批次 73，批次 75 校准） | `chapter_quality::evaluate` + `production::quality_hold_error` | 质量报告 `verdict != PASS`（总分 <75 或任一维 <70）；批次 75 起重复维只计 `severity=HIGH` 的剩余规则项，MEDIUM 风格项仍列在 `proseReview` 但不扣分（真机第 4 章 6 项、重试 9 项风格提醒曾把 `prose_review` 维压到 0 导致正常章节两投不中） | `B08_QUALITY_NOT_PASS:<score>` |
| 跨章已定事实冲突（T50） | `established_count/date_findings` + `lifespan_balance_findings` | 改写后仍与前文已定的数量/日期/寿元冲突 | `B08_ESTABLISHED_FACT_CONFLICT` |
| 额度 | `production.rs` | 剩余调用不够“本章 + 改写 + 压缩预留” | `B08_PRODUCTION_BUDGET_INSUFFICIENT` |
| 修订硬校验（LIVE-CH01-09~14） | `revision_acceptance.rs` + `production.rs::run_render_stage` | 修订必换/必保留旧句仍残留；明确关键事实缺失；修订重试与基线失配；旧任务缺修订证据；修订未提交 | `B08_REVISION_OLD_TEXT_RETAINED` / `B08_REVISION_KEY_FACT_MISSING` / `B08_REVISION_RETRY_MISMATCH` / `B08_REVISION_RETRY_BASE_REQUIRED` / `B08_REVISION_NOT_COMMITTED`（另有 `B08_REVISION_PLAN_MISMATCH`/`B08_REVISION_LATER_PLAN_INVALID`/`B08_REVISION_DECISION_STALE` 等决定校验码） |
| 质量策略软门 | `chapter_quality::evaluate` | `qualityPolicy=strict`（默认）下时间线倒退/弱结尾钩子等软项 `verdict=REVIEW` 可扣章；`balanced` 只记录；人味代理 2026-12-30 起 strict/balanced 均只记录并触发一次有界定向改写 | `B08_QUALITY_NOT_PASS:<score>` |

### 4.2 只送改写（不阻断）

- `copied_sentence_findings`：≥15 字整句与本章前文或最近 8 章重复（每次最多 4 条）。
- `copied_span_findings`：跨章长片段（批次 47，与阻断项同一检测，先给改写机会）。
- `replayed_passage_findings` / `replayed_transition_findings` / `replayed_dialogue_findings`：重演、重复过渡、重复对白。
- 口头禅、比喻过载、身体小动作、计划措辞入文、伪精确数字：`chapter_craft::rule_findings`。
- 连续性 `narrativeIssues`：复核模型报告、程序过滤后送改写；HIGH 才可能在改写失败后暂停。

### 4.3 只记提醒

- 审计 `qualityFindings`、契约未核对/未落地、伏笔推进缺引用、外貌回退提醒。
- 已确认的 `repeated_event`（重复事件/对白）：2026-12-27 S0-B 起重新进入 `B08_NARRATIVE_REVIEW_REQUIRED` 确认阻断项并保留草稿待作者复核（撤销批次 50 / 2026-12-09 仅提醒的例外，按 `PRODUCTION_RULES.md` §5 与需求 §4 已确认连续性问题口径）；只有未被前后原文确证的疑点才留在提醒 `QC1_NARRATIVE_CONTINUITY`。章纲重复事件提醒（WM-G8）仍按原规则不阻断。
- WM-G8 章纲重复事件提醒：计划事件与已记录事件至少 4 组 telling pairs 重合、且计划新增不足 3 组时，作为 `B08_PLAN_CRAFT` 提醒交回规划者；不阻断，未改的计划带提醒入库。
- 质量报告的 `REVIEW` 结论不阻断入库，按 `PRODUCTION_RULES.md` §6 交人工复核。

### 4.4 复核容错（批次 47）

`CHECK_CONTINUITY` / `CONFIRM_NARRATIVE_CONTINUITY` 回包不合规范时，`chapter_craft::salvage_continuity_payload` 按合同字段重建并逐项校验：坏项去掉 `hardEvidence` 后保留，额外字段裁掉；一个有效项都没有才整份作废。原拒绝原因记为 `B08_CONTINUITY_PAYLOAD_SALVAGED`。这条修复针对第十章验收中 4/10 章复核被一条脏数据整份丢弃的问题。

---

## 5. 质量报告与验收口径

`chapter_quality::evaluate` 的规则合同定义五个维度；**现行生产口径（2026-12-14 业主决定、2026-12-22 成本审查确认）下 `production.rs` 传入 `unfulfilled: None`，`plan_fulfilled` 维度被省略，其余四维按合同权重重新归一，输出 `rule_version = chapter-quality.r2`、`plan_fulfillment_measured = false`，不代表语义计划落地已评分 100**：

| 维度 | 权重 | 说明 |
| --- | --- | --- |
| plan_fulfilled | 35 | 计划事件/契约是否在正文落地 |
| continuity | 25 | 连续性 blocker 与提醒 |
| repetition | 15 | 重复类 finding 数量 |
| style | 15 | 文风、句式、口头禅 |
| pacing | 10 | 字数与节奏 |

阈值在 `contracts/rules/chapter-quality-r1.json`：`passScore 75`、`dimensionFloor 70`；硬伤或连续性 blocker 直接 `BLOCK`。
现状口径补充（2026-12-31 只读核对）：`style` 合同 `blocking=false`，不参与 floor，但仍按 15 权重进总分；`repetition` 仅统计 `severity=HIGH` 的剩余规则项，而所有重复类规则当前多为 `MEDIUM`，因此 `repetition` 实际恒为 100、四维归一后总分下界约 76.9，`OVERALL_BELOW_PASS` 实际不可达——除非 `continuity` 出现 hard/blocker（那时已先拦）。详见 §13（2026-12-31 审查记录）与 `REPAIR_PLAN.md`。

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

**G2 作者纠正的对象范围。** 作品级规矩始终进入写作输入。P2-01 修复已知人物近名误命中，真模正文效果按 A02 留待验收。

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

**G9 计划格式提醒反复、且只读计划文本。——已修（批次 76，2026-12-15）。**
批次 76 在 `production.rs::plan_chapter_with_feedback` 与 `commands.rs::compile_current_chapter_plan` 的 lenient 末轮里，把 `fit_lenient_plan_shape`/`fit_chapter_goal`/新增 `craft_plan::fit_direction_fields`（按整句截短超长的场事件与章末钩子）移到 `check_craft` 之前执行，已经修好的格式问题（本章目标超 40 字、`horizonPreview` 少于 3 条、事件/钩子超 50 字）不再落成提醒；`craft_plan::last_appearances` 与 `book_direction::reminders` 过滤空名人物（此前圣经无反派时生成空名「反派还没…」提醒）；`production::author_plan_reminder` 与 `ui_projection::author_reminder_text` 去掉 `horizonPreview` 等字段名和规划器口吻，`shape_reminder` 在无写法要素时改写为「没有新的写法变化」。真机第 11 章只留下 2 条真实提醒（钩子与前章重复、三场同形），无空名反派、无已修格式项。语义类提醒（地点重复、钩子复用、同形）仍以计划文本对照前章为信号，属业主「只记录不阻断」范围。

**G10 owner 命令回执需要端口层适配，后端形状不统一。——已修（批次 76，2026-12-15）。**
`commands.rs` 新增 `owner_committed_response`，B14 的 endgame/book 完成与回放路径、B07 的章节计划与规划 owner 路径统一返回扁平回执顶层字段（`commandId/projectId/finalStatus/message/acceptedAt/receiptId/beforeRevision/afterRevision/owner`）并保留嵌套 `receipt` 兼容既有测试；前端 `normalizeCommandReceipt` 继续兜底历史形状。`production.rs` 失败落库改为保留完整错误串（如 `B08_RENDER_LENGTH_OUT_OF_RANGE:3140:1800-2200`），不再只留冒号前缀；`jobs.error_code` 现可直接看到具体数值。

**G11 下一卷交接入口此前无界面触发点。——已补前端入口（批次 76），未做 36 章完成态真机演练。**
`VolumeWorkspace.vue` 在卷已关闭（`status=CLOSED`）、已有 `latestClose` 且尚无 `latestHandoff` 时显示「创建下一卷」按钮，按本卷章节容量沿用范围、随机生成合法 `vol:<24位hex>` 并调用既有 `volume_handoff` 命令；`query_project_overview_impl` 补齐 `currentVolume` 投影，首页当前阶段不再一直显示「还没有进入分卷写作」。B09 后端关闭/交接已有 `tests/b09_h04.rs` 覆盖；当前 Test Work 只写到第 11 章，卷退出条件未满足，未在真机走完卷关闭与下一卷交接。


---

## 7. 分级验收方案（建议）

| 级别 | 内容 | 成本 | 何时跑 |
| --- | --- | --- | --- |
| L0 | `cargo test --lib`、合同校验、前端类型检查 | 0 | 每次改动 |
| L1 | 录制回放：用已保存的真实模型回包重放写手/复核/审计，验证闸门与改写 | 0 | 每批改动 |
| L2 | 三章真模（`MOHENG_RUN_REAL_THREE_CHAPTERS`） | 明显低于十章 | 闸门或提示词改动后 |
| L3 | 十章真模 | 约 ¥1–2 | 发布前或架构改动后 |

FX-17 提供离线回放入口。批次 3 新增按能力、规范化输入摘要与调用顺序校验的清单。合成回放已通过，完整真模整章回放需要与开篇快照对应的全套回包记录。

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

- 批次 60（2026-12-11，已提交章可修订）：①`production_start` 支持 `payload.revision`：已提交章不再被 `B08_CHAPTER_ALREADY_COMMITTED` 挡死，改为校验 `ofFinalRef`（省略时取章行当前正式版本，不一致 `B08_REVISION_STALE`）；跳过下一章顺序检查；`executionMode` 可省略。②修订复用该章 canonical `ChapterPlan` + 原上下文（`revision.is_none()` 才走开篇重规划分支），以「正式正文 `chapterPlanRef` == 当前章纲」证明章纲有效（`validate_revision_plan_binding`），提交前复检也不比对 stale digest。③写手输入新增 `revisionDraft{instruction,basedOn,previousBody,rule}` 与一条 `source=CHAPTER_REVISION` 的 `ownerCorrections`。④提交仍走 `commit_b08_chapter_with_deferred_b09_projection`：新 `FinalChapter` 覆盖 `chapters.final_*`，旧版本留在 artifacts，`replaced_finals` 重开旧证据 Step。⑤修订带来的 Canon/Knowledge/Obligation/Foreshadow/State 增量不落库，写成 `CHAPTER_REVISION_FACT_REVIEW`（`PENDING`）决策并带 `allowedActions`；新增 `chapter_revision_confirm`（CONFIRM/DISCARD）用独立 CommitBundle 写入或关闭。⑥前端：阅读页按钮改为“按修订意见重写本章”（先留 change request 与影响预检，再发真实修订，`source=MANUSCRIPT_READER_REWRITE`），待决定页新增“剧情事实”分类与“确认写入事实/保持原样”。⑦版本显示：`ui_projection::chapter_versions` 与 `ops::single_chapter` 按本章正式版本序号显示 v1/v2（新正文是新 artifact，自身 version 从 1 开始）。测试：`b2-reader-capability` 改为断言新命令形状，新增 `chapter_revision` 解析单测。


- 批次 61（2026-12-11，修订可用性修复）：①`chapter_versions` 只返回本章 `FinalChapter`（正式版本），不再把章纲/候选/审读报告当“制作版本”列给作者；`reason` 改为 `FIRST_VERSION / REVISION`，前端映射成“最初提交的正式版本 / 按修订意见重写后的正式版本”，`current` 标“当前正文”。②修订额度：已提交章第一次写作已用掉本章模型调用额度，修订会撞 `B08_PRODUCTION_BUDGET_INSUFFICIENT`；阅读页把它映射成人话并提供「为本章追加额度并重试」（`production_reset_chapter_quota` 后沿用同一修订意见重试，不重复建变更单）。③失败归因：production 投影新增 `activeChapterId/activeChapterNumber`（最近一次 job 所属章），`RuntimeBanner` 的失败文案改为「第 N 章制作失败」，不再把上一章的失败挂到下一章头上。④窄窗口（821–1180px）阅读页工具列改为整行三列，不再挤进正文列。⑤`errorLabels` 补 `B08_PRODUCTION_BUDGET_INSUFFICIENT / B08_REVISION_STALE / B08_REVISION_NOT_COMMITTED` 的中文口径。

- 批次 62（2026-12-11，写作页按任务所属章显示）：production 投影新增 `activeChapterTitle`；`ProductionCenter.vue` 以 `heroChapter / progressChapterNumber` 显示「第 N 章 · 正在修订」，标题区不再渲染下一章。

- 批次 63（2026-12-11，修订的两条线路与影响清单）：①阅读页「不满意这章？」提交前二选一：「改这一章」走 `revision` 重写本章；「只影响后面」不发修订，用 `memory_correction_add` 把这句意见记成往后章节的写作要求（`owner_corrections`，设置里可撤销），已提交正文都不动。②`production.rs::revision_impacts`：修订提交时比对后续各章 canonical `ChapterPlan`，旧正文句子（≥10 字、按句切分）仍被章纲逐字引用且新正文已不含该句即列为影响项，写入同一条 `CHAPTER_REVISION_FACT_REVIEW` 的 `payload.impacts` 与 `impactSummary{laterChapters,affected}`；只报告，不改后续正文或章纲。③`ui_projection::decisions` 输出 `impacts / impactSummary`，待决定页直接列出受影响章与引用原文。④production 投影新增 `activeRevision{changeRequestId,instruction}`（取自该章的 `MANUSCRIPT_READER_REWRITE` 变更单）；写作页对停在半途的修订显示「按原意见继续修订第 N 章」，带 `retryOfJobId` 按原意见续跑，不再转去生产下一章；`planValidityLabel` 对修订显示「沿用这一章提交时的章纲」；修订完成后标题回到待写的那一章。测试：新增 `passages_quoted_by_plan` 单测。
- 批次 71（2026-12-13，实跑三章发现的两个卡死缺陷）：①P0-4 被扣章没有作者出口：`repositories/production.rs` 的 `heldDraft` 原先只匹配候选 payload 的 `continuityReview.jobId`，而硬事实 / 已确立事实 / 正文残缺三类 hold 把 `jobId` 写在自己的子键下，投影读不到草稿 → `quality_held=false` → `canRetry=false` → 写作页只有“制作暂时停止”，没有任何按钮，待决定页也没有条目。现四类 review 都读，草稿投影补 `chapterId`/`review`；新增 `heldReview{jobId,chapterId}`（草稿不可读时也给出被扣的任务，页面的重试必须把它作为 `retryOfJobId` 送回，否则 `production_start` 会以同一个 hold 拒绝）；`canRetry` 改为“存在被扣任务即可重试”，`gate.status/reason` 同步改判。前端：`ProductionCenter.vue` 新增“这一章被扣下了”卡片（原因、问题清单与原文、待复核草稿、“重新生成第 N 章”；修订态走“按原意见继续修订”并带被扣 `retryOfJobId`）；`contracts.ts` 的 `BlockReason` 补 `NARRATIVE_REVIEW_REQUIRED`、`heldDraft` 补 `chapterId/review`、新增 `heldReview`；`RuntimeBanner` / `projectLabels` 补中文口径；`homeNextStep` 修未映射原因渲染成 `undefined`。②P1-1 版本冲突让三个关键操作不可用：长任务结束后界面持有的 revision 过期，后端写入前返回 `REVISION_CONFLICT`，前端只显示“作品记录在提交前发生变化”，不刷新修订号，作者必须重启应用。`projectStore.executeCommand` 现在遇 `REVISION_CONFLICT` 先重读作品概览（`refreshProjectRevision`）拿新修订号，用同一请求重发一次；第二次仍冲突才报错（冲突路径不写回执，重发安全）。测试：草稿查询抽成 `held_review_draft` 并新增 2 例单测（四类 review 都交回草稿、别的任务的草稿不冒充）；`tests/store/b71-revision-and-review-exit.test.ts` 3 例（自动重发一次且用新修订号、二次冲突只重发一次、被扣原因不再是 `undefined`）；`r2-document-ui-alignment` 新增 1 例渲染（卡片显示原因/问题/原文/草稿与“重新生成第 N 章”按钮）。验证：`cargo clippy --lib` 干净、`cargo test --lib` 651 通过；`npm run build` 通过、`vitest tests/store` 322 通过。
- 批次 72（2026-12-13，实跑三章暴露的两类计划/正文断裂）：①第 1 章计划首投常被 `B08_PLAN_STRUCTURE` 判死、需人工重试：开篇压力（第 1 章必需的 `openingThreat{event,deadline,onPage}`）只在首轮计划里出现，重规划轮重建计划时丢掉它，闸门照旧拒绝空/不完整条款。修复：`craft_plan.rs` 抽出 `opening_threat_complete`（event ≥6 字、onPage ≥6 字、deadline 必须点出时间），新增 `plan_opening_threat`（兼容根级与 `craft.openingThreat` 两种放置）；`production.rs::plan_with_feedback` 新增 `carry_opening_threat`，第 1 章记下最近一次完整的开篇压力，后续反馈轮缺失时回填；`previous_plan()` 把上一版 `openingThreat` 一并交给重规划。闸门口径不变：空或不完整仍拒，只是不再因重规划丢字段而整章判死。②开篇评估 R2-3（前后脱节/动机断裂）连续两次 FAIL，断裂点随提示词加固从「地点跳跃」迁移到「信息跳跃」再到「道具跳跃」：`provider.rs` 的 `RENDER_CHAPTER_CRAFT` 追加三条硬规则——每场开头写出走到此地的当下动机与时间衔接；不得使用读者没看到其到达的信息/名字/记忆，缺失时补一两句传递过程；关键道具必须先出现被取出、递交或在已出现地点被找到，计划漏写时补一个来源分句而不是让它凭空出现在手里；`PLAN_CHAPTER_CRAFT` 同步要求连续场景可达、逐场写清信息经由谁传递、关键物件不得凭空出现，并要求第 1 章 `planFeedback.previousPlan` 已有 `openingThreat` 时必须保留。测试：`craft_plan` 新增 2 例（开篇压力完整性、根级与嵌套两种读取），`production` 新增 2 例（重规划丢字段后回填、被拒计划把开篇压力交回重规划）；`cargo test --lib` 655 通过，`cargo build --release --features custom-protocol` 通过。真机验证（`prj:0869c932843a0774f3b3ca40`，《雨夜怀表》）：三章 1804/1922/1935 字全部提交，三次 PLAN 全部首投通过、零 `B08_PLAN_STRUCTURE`、无需重试、零扣章；开篇评估 `coreStatus=PASS`，`R2-3 PASS`（理由：档案馆→修表铺→钟楼路径连贯、动机合理），`FANQIE` 平台 PASS，全 28 项中 24 PASS、仅 `E3-10` 四个非目标平台为 `NOT_VERIFIED`（历史遗留，不在本批次范围）。
- 批次 74（2026-12-13，计划落地判定对齐）：批次 73 的计划落地闸用「计划原句与正文的二字组重合」判断（`event_on_page`：hits≥3 且 ≥35%），而写手提示词明令 `Never copy wording from chapterPlan`，两边天然对不上：真机新作品第 1 章因此被判「章节结局/脊椎改变未落地」扣章，且计划 finding 的 `quote` 是计划原句，改写无法定位。本批次把判定改成可原样落地的结构化锚点：①章纲契约 `chapter-plan.r2` 的 `craft` 新增可选 `landmarks:[{scene:int, action:string}]`（`contracts/schemas/narrative/chapter-plan-r2.schema.json`，经 `node contracts/tools/generate-contracts.mjs` 重新生成 TS/Rust 类型与校验器，`contracts:drift-check` 通过）；②`planning::normalize_chapter_plan_model_output` 保留并清洗 `landmarks`（scene 取整、action trim、空项/非法项丢弃），`craft_plan::landmark_problems` 要求每场恰好一条、6–24 字、无引号，缺失/超长/重复作为可重规划反馈（非结构致命项）；③`chapter_craft::planned_scene_findings` 在计划含 landmarks 时改为逐字包含判定（去掉空白与标点后 `action` 必须连续出现在正文），缺一条即 `plan_scene_unfulfilled`，并跳过 `situationChange.after`/`spine.change` 的二字组判定（由末条 landmark 覆盖）；无 landmarks 的旧计划回退原判定，保证兼容；④提示词：`PLAN_CHAPTER_CRAFT` 契约 JSON 增加 `landmarks` 与写法规则（6–24 字、可见动作、不写心情/对白、末场落地本章改变），`RENDER_CHAPTER_CRAFT` 增加唯一照抄例外——`craft.landmarks` 的 action 必须原样出现在对应场景；⑤测试夹具同步：`craft_v3_support` 新增 `landmark_actions(chapter)`，规划/写作/ld1 夹具的计划与正文都带上落地动作，`craft_v3_plan_checks` 的合格计划补两条 landmark。测试：新增 4 例（normalize 清洗、landmark 覆盖/字数、原样命中与同义改写判未落地、两份提示词断言）；`cargo test --lib` 663 通过、`cargo clippy --lib` 干净、`contracts:drift-check` 通过。
- 批次 74 追加（2026-12-14，真机误杀后改由模型判定，观察期）：真机新作品 `prj:0d42f2cbd2af6665a48c25ee` 第 1 章的三条落地动作其实都写了，但正文插了字、分了两段、改了引号（例：计划「白发老妪用陶碗盛粥递来……」→正文「一个白发老妪从槐树后转出来，用陶碗盛粥递来……」），`planned_scene_findings` 的连续包含判定三次全部判未落地并扣章；同时 landmark 6–24 字的结构化校验把 49 字动作判成 `B08_PLAN_STRUCTURE`，两次重试后本章额度耗尽（`B08_PRODUCTION_BUDGET_INSUFFICIENT`）。业主决定 2026-12-14：**语义问题不再用代码判断**。改动：①`production.rs` 注释停用 `planned_scene_findings` 的扣章块与改写注入（保留函数与注释，便于回滚）；②`ProductionModelGateway` 新增 `judges_plan_landing`（默认 false，确定性夹具不受影响），`ConfiguredProductionGateway` 为 true；章节定稿后调用新能力 `CHECK_PLAN_LANDING`（`provider.rs` 新提示词：按语义判断每场动作/事件是否落地，明确允许扩写、插字、分段、改引号），结果写入 `candidate.payload.planJudgment`，观察期只记录不阻断；③`craft_plan::landmark_problems` 停用长度与引号判定（保留 `LANDMARK_CHARS` 注释与 `allow(dead_code)`），只保留缺失、空动作、场次越界、同场重复的形态检查；④`model_output` 的 `UNSPECIFIED_STEPS` 登记该能力“仅记录、畸形回包不影响章节”；⑤真机再暴露计划契约脆弱点：模型把 `craft.scenes[].events` 写成一句话而非数组，`normalize_chapter_plan_model_output` 未归一，三次尝试后整章失败（`B08_PLANNING_CONTRACT`）。现已在归一化时把“单句 events”包成一元素数组，并补单测 `a_scene_written_as_one_event_sentence_becomes_a_one_event_list`。测试：`cargo test --lib` 663 通过，`craft_v3_plan_checks` 48、`craft_v3_planning` 10、`ld1_model_output` 4、`craft_v3_writing` 45 全过，`cargo clippy --lib` 干净，`cargo build --release --features custom-protocol` 通过。
- 批次 74 真机验收（2026-12-14，模型判定落地 + 判定结果落库修复）：观察期新作品 Test Work（`prj:b693e8d3c194bf8128e8bfb6`）第 1 章《墨迹未干》2402 字、第 2 章《墨滴未落处》2014 字先后 `COMMITTED`，两章 PLAN 均首投通过，无 `B08_PLAN_STRUCTURE`、无 `B08_PLANNING_CONTRACT`、零扣章；第 2 章候选 payload 的 `planJudgment` 三场 `landed=true`、摘要与正文一致（沿排水沟追纸船 → 格栅看见蓝墨渗出处字迹褪色 → 血珠引墨聚成发光“林砚”），`modelRunId` 已记录。同时修复观察期暴露的自身缺陷：首次真机 run 的 `planJudgment` 恒为 `null`——直接 `gateway.invoke_typed` 拿不到配置型 provider 的回复（`ProductionModelResponse::output` 在这一层恒为 `Null`，回复只在 `DurableModelRunner` 持久化后才解析），等于花了一次调用却什么都没记下。现改为与其它步骤同路径的 `execute_production_model_with_profile_recorded`（独立 `{commandId}:planlanding` 运行、同一预算与上下文清单），判定连同 `modelRunId` 写入 `candidate.payload.planJudgment`，仍只记录不阻断。验证：`cargo test --lib` 664 通过、`cargo clippy --lib --all-features` 干净、`cargo build --release --features custom-protocol` 通过。
- 批次 73（2026-12-13，质量裁决与正文完整性四闸）：①质量裁决：`chapter_quality::evaluate` 的 `verdict` 此前只写进回执（验证作品三章 `REVIEW` 61/73/73 仍全部提交），现 `production.rs::run_chapter_production_inner` 在质量报告生成后判断 `verdict != PASS`，把候选连同 `qualityReview{report}` 写成待复核（`hold_continuity_candidate`），返回 `B08_QUALITY_NOT_PASS:<score>`，不再静默入库。②文本完整性闸：`chapter_craft::text_integrity_findings` 检测「正文以 `：`/`“`/`「`/`『`/`（` 结尾且其后无内容」「引号不成对」「连续两段完全相同（≥8 字）」，先随 `leadingFindings` 送改写，改写后仍在则扣章 `B08_TEXT_INTEGRITY`。③计划落地闸：`planned_scene_findings` 的 `unfulfilled` 不再只扣质量分，非空即扣章 `B08_PLAN_UNFULFILLED:<n>`（`candidate.payload.planReview` 记问题清单）；同时修复改写够不着计划项的问题——计划 finding 的 `quote` 是计划原句而非正文，改写无法定位，现将 `plan_outcome_unfulfilled`/`plan_change_unfulfilled` 的 `quote` 锚定到全章最后一句，`REWRITE_PASSAGES` 提示词允许在该句之后补一到两句、最多 +80 字，把结局落到纸面。④改写保留：`chapter_craft::reveal_lost` 在 `apply_unique_edits` 应用 edit 前判断——若被替换句本身是冒号/开引号引出的揭示句、或句内含「开引号+内容」而被替换成别的内容（专有汉字重合 <50%），拒绝该 edit；实跑证据（`prj:0869c932...` 第 2 章）显示原文「多了一行小字，笔画新得发亮：」后的揭示句被整句换成动作句，冒号从此引出空内容。测试：新增 4 例（文本完整性三类、揭示句整体替换被拒而润色放行、质量 REVIEW 映射为扣章、改写拒绝吞揭示句）；`cargo test --lib` 659 通过、`cargo clippy --lib` 干净、`cargo build --release --features custom-protocol` 通过。真机验证（新作品 `prj:cfb1016240a9ba6c686894d7`《借命人》第 1 章）：正文 2341 字、文本完整性通过，计划落地闸扣章（2 条：章节结局 + 脊椎改变未落地），写作页出现「这一章被扣下了 / 第 1 章还没有入库」卡片，`jobs.error_code=B08_NARRATIVE_REVIEW_REQUIRED`，候选未进正式章节；三章完整复跑因钥匙串重复授权由作者中止，未执行。
- 批次 69（2026-12-12，开篇章计划可通过黄金三章硬约束）：真机新作品第 1 章在 PLAN 阶段两次失败于 `B08_PLAN_STRUCTURE`——模型把本章变化只写进必填的 `craft.spine.change`，而硬约束只认可选的 `craft.protagonistWin`，宽松通道又不放行结构问题，导致新作品无法产出第一章。修复：①`planning::normalize_chapter_plan_model_output` 在第 1–3 章缺 `protagonistWin` 时用 `craft.spine.change` 补齐（变化本身就是硬约束要的内容，不要求胜利；第 4 章起不受影响）；②`PLAN_CHAPTER_CRAFT` 提示词明确前三章必须输出 `protagonistChange`（取 `openingArc` 对应章的具体变化）；③第 2 章连续 5 次卡在 PLAN：模型把三场估算写成 380/490/530（合计 1400，区间 1800–2200），`B08_PLAN_LENGTH_OUT_OF_RANGE` 直接判死；`chapter_length::fit_plan_length` 在验收前按原比例把场景估算缩放到区间中点，写手仍拿到可用的分场预算，不再因估算算术失败整章。测试：`craft_v3_plan_checks` 新增 2 例（开篇补齐、后续章不补）、`chapter_length` 新增 3 例（过短缩放、区间内不动、无估算不动）。
- 批次 68（2026-12-12，黄金三章硬约束与评估失败闭环）：①章节列表缓存与顺序：稿件页每次进入或切卷都 `loadChapterList(id, true)`，修完章后标题/字数不再停在“计划中”；`ops::chapter_page` 改为按 `chapter_no` 倒序、游标改用章号（原先按随机 `chapter_id` 排序，“最新在前”只是碰巧），默认仍落最新一章有正文。②黄金三章改硬约束：`craft_plan::plan_problems` 把前三章缺/写空「主角的具体变化」、第一章缺或写空「开篇压力」标成 `STRUCTURAL_MARK`，最后一遍宽松通道不再降级成提醒；`qc1_chapter_one_without_an_imminent_threat_is_not_written` 与 `qc1_a_vague_opening_threat_is_sent_back_and_not_written` 改为断言不产出章。③评估失败闭环：production 投影 signing 新增 `openingChanged`（用 `receipt_bound_opening_finals_are_current` 比对回执绑定的三章）；写作页把失败项证据按章聚合成「第 N 章 · 项目」并给「去修订第 N 章」直达阅读页（`?chapterId=`），另列三章字数缺口与无法验证项；正文改过显示“旧回执不再描述现在的三章”，没改过提示“重评结论会相同”。测试：`craft_plan` 单测 1 例、`craft_v3_planning` 2 例更新、`b04_ops` 1 例新增。
- 批次 67（2026-12-12，修订前后可对照）：修订提交新版本、旧正文一直保留，但此前版本列表点不开。①新增只读投影 `ui_projection::chapter_version_detail`（按 `<artifactId>:v<n>` 读该版全文，并带上紧邻的上一版正文与来源），命令 `query_chapter_version`；②新增 `export_chapter_version`（`export::write_chapter_version_text` 写入项目 `exports/versions/`，文件名用作者看到的章号/标题/版本）；③稿件页版本列表可点开任意一版，弹窗内「只看这一版 / 对照上一版」（`presentation/textDiff.ts` 句级 LCS，红删绿增），并可「导出这一版 TXT」。只读：不改正文、不写事实、不新增表。测试：`tests/chapter_version_read.rs`（3 例）、`tests/store/chapter-version-diff.test.ts`（3 例）。
- 批次 66（2026-12-12，作品库统计口径一致）：`commands::query_project_library_impl` 的 `totals.waitingDecision` 改为按「该项目有 PENDING/OPEN 决定」计数（与作品卡片角标「待决定 N」同口径），不再只看 runState；新增回归测试 `b01_library_revision.rs::library_waiting_decision_total_matches_pending_decisions`。
- 批次 65（2026-12-11，修订影响口径与写作页追加额度）：①`revision_impacts` 额外统计 `plannedLaterChapters`（后续章里已有 canonical 章纲的章数），写入 `impactSummary{laterChapters,plannedLaterChapters,affected}`；待决定页不再把「后面还没有章纲」说成「没有章纲引用」，改分三种口径：后面没有其他章节 / 后面 N 章都还没有章纲、等规划后再比对 / 已有章纲的 M 章都没有引用改前原文；影响清单里另注明「另有 X 章还没有章纲」。②production 投影新增 `activeChapterQuota`（最近任务所属章的额度）；写作页额度横幅按该章显示并可重置，修订因额度停住时按钮改为「追加额度并继续修订」，追加后按原意见续跑同一修订。
- 批次 77（2026-12-15，生产页当前章方向修正 + 第 12 章连续生产）：①`repositories/production.rs` 投影 `active_chapter_id` 时，最近任务若为 `COMPLETED`（上一章已提交），不再让该任务所属章覆盖 `next_chapter` 的 `chapterPlan`；此前第 12 章已准备并绑定计划时，写作页标题显示第 12 章却仍展示第 11 章方向，开始生产后才纠正。现在完成态优先指向下一章；运行中/失败中的修订仍归属原章。②真机第 12 章「十七张侧脸」：卷工作区准备第 12 章 → 生成计划（仅 1 条真实提醒：三场同形）→ 写作页开始生产，一次通过，提交 2005 字，质量 100 PASS，计划落点 3/3。③测试：`cargo test --lib` 664 通过、`cargo clippy --lib --all-features` 通过、`cargo build --release --features custom-protocol` 通过。
- 批次 76（2026-12-15，遗留 G9/G10 修复、渲染恢复与失败码、第 11 章连续生产、下一卷交接入口、首页当前卷投影）：①**G10 回执与错误码**：`commands.rs::owner_committed_response` 统一 B07/B14 owner 响应为扁平回执 + 嵌套 `receipt`；`production.rs` 失败落库保留完整 `error` 串，`B08_RENDER_LENGTH_OUT_OF_RANGE` 等带参数错误不再丢失 `<count>:<min>-<max>`。②**G9 计划提醒**：lenient 末轮先做形状/目标/方向字段（新增 `craft_plan::fit_direction_fields`，整句截短超长场事件与 `endHook`）修复再跑 `check_craft`，已修复项不再生成 `AUDIT_REMINDER`；`last_appearances`/`book_direction::reminders` 跳过空名反派；`author_plan_reminder` 去掉 `horizonPreview` 等英文/规划器措辞；`shape_reminder` 的「0 个要素」改为「没有新的写法变化」；`ui_projection::author_reminder_text` 复用同一改写；`craft_v3_planning` 的短 horizon 用例改为断言补齐且零过期提醒。③**渲染长度与重试**：`run_chapter_production_inner` 的 `reuse_checkpoint("RENDER")` 丢弃超过 `is_too_long_to_cut` 的旧草稿（重试改为重新渲染）；`render-too-long`/`render-too-short` 的 `outputFeedback` 明确硬上限/下限、`sceneBudgets` 逐场核对与「超过会被直接退回」。④**创作链路与首页**：真机重启后从卷工作区「准备下一章→生成当前章节计划→写作页开始第 11 章」，第 11 章已准备（`母字浮起`）、计划 v1 绑定、生产提交 2198 字、质量 100 PASS、`planJudgment` 3/3 落地，待决定只剩 2 条真实计划提醒（钩子复用「第七滴」、三场同形），验证第 10 章之后链路连续；`VolumeWorkspace.vue` 补「创建下一卷」入口（卷关闭后调用 `volume_handoff`）；`query_project_overview_impl` 补 `currentVolume{id,number,title,progress}` 投影。⑤测试：`cargo test --lib` 664 通过、`cargo clippy --lib --all-features` 通过、`cargo test --test craft_v3_writing --test craft_v3_planning --test craft_v3_plan_checks` 通过、`npm run build` 通过、`vitest run tests/store` 323 通过；`cargo build --release --features custom-protocol` 通过。
- 批次 75（2026-12-15，卷规划回执契约、章节额度入口、质量重复评分校准 + Test Work 第 4–10 章真机生产）：①**B07/B14 owner 回执信封导致前端误判 `PROJECT_BINDING_ERROR`**：`execute_planning_command_with_observer` 等 owner 路径把 `CommitReceipt` 嵌在 `{finalStatus,receipt,result}` 里返回，前端 `TauriFrontendPort.executeCommand` 只认扁平 `CommandReceipt`，`receipt.commandId` 为 `undefined` → `projectStore` 判绑定失效 → 建卷目标时 `planning_create_volume_intent` 虽已落库（VolumeIntent v3），紧随的 `planning_create_volume_plan` 永远发不出去，卷计划始终缺失，`query_plan_route` 返回 `VOLUME_PLAN_NOT_FOUND`，「下一章正式生产」被隐藏。修复：`src/infrastructure/tauri/frontendPort.ts` 新增 `normalizeCommandReceipt`（检测无顶层 `commandId` 且带 `receipt` 对象的信封，扁平化并补 `finalStatus/message/acceptedAt`，保留 `result`），`executeCommand` 统一过一遍；`tests/store/receipt-parity.test.ts` 新增 `RECEIPT-OWNER-ENVELOPE`。同批 `projectStore` 的 `COMMAND_RESULT_UNCONFIRMED` 分支补写失败状态（此前静默抛错、页面无提示）。真机：重建卷目标后 VolumeIntent v3（01:14）+ VolumePlan v1（01:14:33）落库，卷工作区无 `workspaceError`。②**质量重复评分校准**：`production.rs` 的 `final_finding_codes` 只收 `severity=HIGH` 的剩余规则项（`chapter_quality.rs` 证据文案改为「高危重复问题…风格类提醒不计入评分」）；`plan_fulfilled` 证据文案注明计划落点由 `CHECK_PLAN_LANDING` 单独记录、不参与质量评分（修复质量报告 100 分与候选稿 `planJudgment` 未落地并存的矛盾表述）。真机第 4 章两次被风格项（6/9 处：比喻、口头禅、界面词等 MEDIUM）压到重复维 0 分而扣章，校准后第 4 章重试 2399 字 PASS；第 5–10 章均一次通过（字数 2211/2227/2233/1930/2171/2159，质量 100，`planJudgment` 落地 1/3、1/1、1/3、3/3、3/3、3/3）。③**章节额度入口缺失**：`chapterQuota.ts::isChapterQuotaExhausted` 原先只在 `used >= limit` 时给「重置本章额度」，但后端 `reserve_chapter_runs` 在「剩余 < 本次预留（渲染+连续性+改名落地+改写）」时就返回 `B08_PRODUCTION_BUDGET_INSUFFICIENT`，真机第 4 章停在 12/16、界面无按钮也无处可去；现改为 `used >= limit || limit - used < MIN_CHAPTER_ATTEMPT_RUNS(8)`，横幅文案区分「额度已用完 / 只剩 N 次，不够再写一次」，`craft-chapter-quota.test.ts` 同步。真机重置后 12/16 → 28 上限，第 4 章重试提交。④真机第 6 章两次渲染长于上界（2292→3140 字，超 `is_too_long_to_cut` 上界 1.2×），`B08_RENDER_LENGTH_OUT_OF_RANGE`；`jobs.error_code` 只存错误码前缀（数字被截掉），`retryOfJobId` 重试沿用草稿进入扩缩循环后 2227 字提交。⑤运行中新增计划格式提醒反复出现（`AUDIT_REMINDER`）：本章目标写成步骤超 40 字、`horizonPreview` 仅 2 条（要求 3–8 条）、本章地点与上一章重复、末场钩子写成画面、三场同形、反派未在该章计划里正面出场（判定只读计划文本，不看已提交正文；ch8 陈砚已正面出场仍提示）。均已「知道了」确认，未写入作者规矩（仅第一条反派提醒在 ch4 写入 `owner_corrections`）。⑥测试：`cargo test --lib` 664 通过、`cargo clippy --lib --all-features` 干净、`craft_v3_writing` 45 通过、`npm run build` 通过、`vitest tests/store` 323 通过。
- 批次 64（2026-12-11，真机测试修复）：①`run_chapter_production_inner` 的 GATE 阶段对修订跳过 `validate_plan_is_current`——修订按设计沿用该章提交时的章纲，其 `compiledFromProjectRevision` 必然落后于当前作品版本，原逻辑会让每次修订都 `PLAN_STALE` 阻断在 GATE（真机已复现：RENDER/AUDIT 完成、GATE 卡死、无决策落库）；章纲有效性仍由 `validate_revision_plan_binding` 证明，提交路径早已同样跳过。②阅读页打开卷时默认选「有正文的最新一章」（`wordCount > 0`，列表新→旧），不再默认落在空的计划章上把整页渲染成 0 字。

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

- 召回函数 `work_memory::recall`：三档（本章人物/地点 → 规划点名的物与事 → 其余按新），上限 `MAX_ESTABLISHED_FACTS = 40`。WM-G5：`recall_within` 同时受 `MAX_ESTABLISHED_FACT_CHARS = 6000` 字符预算约束，裁掉条数由 `RecallSelection.omitted` 返回，输入里记 `establishedFactsOmitted`。同一档内，规划文本真正点名（≥2 组 telling pairs）的细节按重合强度排在前面，其余仍按新；只共享一个语义轴词或单组词的弱向量信号不改变档内顺序（2000 万字规模下防止旧细节被新细节挤出 40 条预算，见 2027-01-02 变更记录）。
- 两章门槛 `established`：外貌/习惯按 telling pairs 分组；其余同类细节也按 telling pairs 判断换措辞（WM-G2），短细节仍按完全相同措辞，至少两章才召回。
- 防张冠李戴：不在场人物的 HABIT/APPEARANCE/PREFERENCE/RELATION 不召回；其物件可召回但带原主人。
- 磨损 `worn`：任意相邻两章都写过的外貌/习惯，之后不再当事实召回，转成写手的 `avoidDetails`。
- 类型 `memory_type`：`RELATION` 优先于 `DETAIL`；铁律/身份/状态不在这张表，随 StoryBible 与 canon 另给。
- 接线：规划 `ChapterPlanner::extend_input`（拿到全部纠正 + `establishedFacts` + `eventTimeline`）；写手 `WritingContext::extend_render_input`（依据场景名单及章纲文本匹配对象级纠正 + `establishedFacts` + `avoidDetails`）。
- 事件时间线：`repositories::ops::event_timeline` → `work_memory::timeline`，最近 40 条 + 规划点名，进入规划输入；WM-G8 在 `ChapterPlanner::reminders` 里对“计划事件 ≈ 已发生事件”给保守提醒（≥4 组 telling pairs 重合且新增 <3 组），不硬拦。
- 只读视图：`query_memory_view`（`commands.rs` → `repositories::work_memory::{all_memories,recent_events,corrections}` + `work_memory::{established,worn}`）一次返回细节（含暂存/正式）、写腻名单、纠正、事件与计数；前端端口 `queryMemoryView` 已接入“作品记忆”页（P4-02）。

### 10.3 遗留问题（审查与处理，2026-12-08）

**WM-G1 对象级纠正的 subject 不校验、不报告未命中（高）——已修。**
写入时 `subject_known` 对照 canon 实体（精确名）、事件/StoryBible（2026-12-28 G2 起须至少两字，单字仅结构化字段精确值；拒绝近名扩展反向子串），未知对象返回 `WM2_CORRECTION_SUBJECT_UNKNOWN`。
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

> 位置：`src-tauri/src/`。共 **83 个 `.rs`**（顶层 39、子目录 44）、约 12.5 万行。下表按“入口与基础设施 / 生产链 / 规划与治理 / 数据层”分组；每个文件给出职责、关键符号、影响范围（谁受影响）与错误前缀。2026-12-31 复核补录见各行。

### 12.1 顶层模块

| 文件 | 职责 | 关键符号 | 影响范围 / 错误前缀 |
| --- | --- | --- | --- |
| `lib.rs` | 模块注册表 + 全仓唯一规范化哈希 | `hash::sha256_canonical`、`normalize_json_newlines` | 所有 `payloadHash/requestDigest`；禁止各模块自算摘要 |
| `main.rs` | Tauri 启动壳 | `KernelState`、`recover_interrupted_restores`、`commands::handler` | 启动、技能包装载、恢复中断恢复 |
| `commands.rs` | 前端唯一 IPC 入口（约 1.2 万行） | `execute_command_impl`、`query_*`、`handler`（Tauri 注册 65 个，其中 `query_*` 50 个）；前端 `CommandType` 68 种、命令合同枚举 70 项；分发前调用 `command_contract::validate_command_payload` | 所有前端写/读；`IPC_INVALID:*`、`IPC_UNSUPPORTED:*`、`B08_CHAPTER_REQUIRED`；写命令 payload 合同见 `contracts/schemas/command/command-payloads-r1.schema.json` |
| `command_contract.rs` | 写命令 payload 入参合同校验（ARCH-04） | `validate_command_payload`、`CommandPayloadsR1` | 所有写命令分发前校验；失败 `IPC_INVALID:payload.<路径>` |
| `production.rs` | B08 章节生产组合根（约 1.8 万行） | `run_chapter_production`、`run_chapter_production_inner`、`StageInput/Output`（`run_context_stage`/`run_plan_stage`/`run_render_stage`/`run_audit_stage`/`run_candidate_stage`/`run_gate_stage`）、`provider_visible_input`、`execute_production_model`、`normalize_audit_model_output` | 一章从 CONTEXT 到 COMPLETED（无 RECONCILE 阶段）；`B08_*`、`cost_review` |
| `humanity.rs` | 确定性人味代理与写前锚点（2026-12-27 新增，`humanity.r4`） | `evaluate`、`style_anchor`、`audit_skills`、`does_not_worsen(_with_rough_edges)`、`protected_fact_tokens` | RENDER 前注入 `humanityAnchor`、写后 `audit_skills` 与一次有界定向改写；`RECORD_ONLY`（不扣章），改写守卫拒改则记录原因 |
| `revision_acceptance.rs` | 修订输入系统编译（LIVE-CH01-07 新增） | `compile_acceptance`、`compile_scene_drafts`、`mandatory_old_quotes`、`retained_old_quote_findings`、`revision_quotes` | 修订 RENDER 输入 `revisionDraft.acceptance`/`sceneDrafts`；残留旧句/关键事实缺失硬闸门 |
| `submission_batch.rs` | 批量导出与投稿清单联动（S3-4 新增） | `export_submission_batch_impl`（`submission-batch.r1`，复用 `export::create_export` + `signing.submissionChecklist`） | 作品库批量导出；原子写 `outputDir/submission-batch.json`；`readyForSubmission` 不含朱雀结果 |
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
| `provider.rs` | 模型传输与提示词集中地 | `ProviderAdapter`、`OpenAiCompatibleProvider`、`structured_prompt`（**31 个能力**） | 所有模型调用；改能力必须同步 §3 与 `CODE_MAP_DETAILED.md` §5 |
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
| `runtime.rs` | jobs/job_steps/job_leases/job_checkpoints、model_runs/usage/cost、budget、production_events；`pending-model-responses/` 暂存文件（非表） | `DurableJobService`、`update_stage`、检查点/租约/暂停恢复、`DurableModelRunner::{register,send,record}` 三段式、`import_pending_responses` | 所有长任务与模型调用 |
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
| `work_report.rs` | jobs/model_runs/chapters/receipts/decisions/production_events 只读投影（S3-5 新增） | `work_run_report`（`work-run-report.r1`，summary/chapters/qualityTrend/autopilot/manualInterventions） | 生产中心运行报告与 JSON 导出；只读，不连 `jobs` 时漏无章调用（`job_id IS NULL`） |
| `zhuque.rs` | `production_events` 朱雀结果登记与当前结果查询（LIVE-CH01-14 新增） | `record`、`current_result` | 校验正文身份（canonical head + bodySha256），新正式版自动 STALE |
| `mod.rs` | - | 仅模块导出 | - |

### 12.3 子目录

| 目录 | 文件与职责 | 关键约束 |
| --- | --- | --- |
| `commit/` | `mod.rs`：`CommitService`（唯一提交/回执权威）；`deltas.rs`：`apply_all` 写 canon/obligation/foreshadow/knowledge/state/dependency/job/decision；`final_gate.rs`：提交前校验 | 事务内完成、回执摘要二次复算、B08 额外物化证据/事件；2026-12-31 审查确认 `canon_relations` 只 upsert 不 supersede、待确认/丢弃 bundle 仍会写 evidence/主事件（见 §13 审查记录） |
| `autopilot/` | `mod.rs`、`policy.rs`（失败分类/自动重试）、`flow.rs`（投影驱动状态机）、`gateway.rs`（接口）、`kernel.rs`（生产适配）、`queue.rs`（多书队列）、`tests.rs` | 只经既有 production/runtime/回收命令驱动，不新写权威；`PLAN_STALE` 系统阻断当前会被投影成 `PAUSED` 并被流程误判为“作者暂停/取消”（见 §13） |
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

> 2026-12-31 复核：`src/` 下 `.ts/.vue` 共 **84** 个（其中 `.vue` 41 个：页面 21 + 组件 19 + 壳 `AppShell.vue`），另含 `browser-demo/`、`app/`、`application/`、`infrastructure/`、`ui/`。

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
| `:id/graph`、`health`、`completion`、`history`、`memory`、`settings` | 图谱/健康/完结/历史/作品记忆/设置 | 对应只读投影（`:id/memory` 为 P4-02 新增的作品记忆页） |
| `/settings` | 全局设置（与项目设置同页不同 scope） | 全局设置查询/保存 |
| `:id/assistant` | 重定向到全页常驻助手 Dock（旧独立助手页已非正式入口） | - |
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
- 暂停/取消只在下一次步骤边界生效（FX-15），模型调用不会被中断；UI 必须显示“已请求、当前调用返回后生效”。自架构整改第八批（ADR-033）起，章节生产与 B14 助手在模型发送期间释放项目写入权（`ProjectHandle::pause_writer`/`resume_writer`），控制请求在等待模型回复期间仍按“运行中”受理；写入权只用于登记、落库与正式提交等短暂数据库阶段。`paused` 标记按句柄暂停令牌归属（A-01）：只有暂停句柄的恢复或释放能清除自己的标记，其它短命令打开/关闭作品或失败释放不再误清除；暂存回复在同会话重试时由 `complete_staged_response` 先补落库，已退出 `RUNNING` 的残留文件在启动导入时清理（A-05/A-06）。
- 仅 `Completion.vue`、`RealLlmGate.vue` 直接拿 port；其余页面只经 store。

### 13.3 页面职责

| 文件 | 职责 |
| --- | --- |
| `ProjectLibrary.vue` / `CreationLaunch.vue` | 库列表与新建（念头/市场） |
| `ProjectOverview.vue` | 首页阶段/进度/成本/健康/下一步 |
| `MarketStrategy.vue` / `PitchReview.vue` / `StorySetup.vue` / `CraftSetup.vue` / `OpeningReady.vue` | 开篇五步工作台 |
| `ProductionCenter.vue` | 运行态、阻塞、闸门策略、线程责任、修复授权、签约、暂停恢复、章配额；写作页底部只读运行报告面板（调用/费用/失败分类/质量与人味趋势/自愈动作/待人工项）与 JSON 导出 |
| `VolumeManager.vue` / `VolumeWorkspace.vue` | 分卷列表、卷意图/计划编排、章准备、关卷/交接 |
| `DecisionInbox.vue` | 待决定收件箱 |
| `ManuscriptReader.vue` | 卷→章→正文/版本、搜索、TXT 导出、读者修订 |
| `CanonGraph.vue` / `LongFormHealth.vue` / `Completion.vue` / `HistoryCenter.vue` / `WorkMemory.vue` | 图谱、健康、完结、变更/Retcon、作品记忆 |
| `SettingsPage.vue` | 项目/全局设置、Provider、备份/恢复、完整性、定价 |
| `ProjectAssistant.vue` | 路由重定向的旧独立助手页；仅保留为 B11/B12 证据脚本静态核对夹具，正式入口是全页常驻 `ProjectAssistantDock`（全局/作品双作用域，本地意图与简报在 `ui/presentation/jarvis.ts`）；`UnavailableFeature.vue` 已于 P1-03 删除 |

### 13.4 组件、展示、流程、运行时

- 壳与通用件（19 个组件 + 壳）：`AppShell`、`ProjectAssistantDock`、`CommandFeedback`、`RuntimeBanner`、`ContinuityPanel`、`NarrativeValidation`、`ChapterLengthPicker`、`ResumeConditionFields`、`WriteLockBanner`、`LoadingBlock`、`MetricCard`、`PageHeader`、`BaseModal`、`BaseDrawer`、`VolumePlanningProgress`、`ProjectSwitcher`、**`AutoPilotPanel`**（单书自动创作）、**`AutoPilotQueuePanel`**（多书自动队列）、**`SubmissionBatchPanel`**（批量导出与投稿清单）。
- 展示层（19 个文件）：`productLanguage`（用户文案/内部 token 清洗/错误码映射）、`projectLabels`、`homeNextStep`、`assistantPresentation`、`jarvis`（全应用 Jarvis 简报/确定性意图/页面指南与作品切换）、`workMemoryPresentation`、`healthLanguage`、`chapterLength/chapterQuota`、`continuity`、`productionRunState`、`progress`、`decisionWorkspaces`、`providerPresets`、`canonGraphLayout`、`workspaceAreas`、**`craftSetup`**、**`textDiff`**（版本对照句级 LCS）、**`assistantIntent`**。
- 流程：`flows/b12RetconFlow`、`readerRevision`、`backupRestore`、`resumeCondition`。
- 运行时：`runtime/productionRuntimeSync`（750ms 轮询）、`volumePlanningRuntimeSync/orchestration`。
- 创意技能：`production/skills/runtime.ts`（仅 B10 契约测试夹具；注册表、选择、加载、64KB/64refs 预算、输出规范化、10 维启发式质量；不参与生产 UI）。

### 13.5 `contracts/`

- `schemas/`：TS/Rust/持久化/IPC 唯一 JSON Schema 真源（artifact/commit/command/query/project/production/narrative/health/shared）。
- `model-output/`：每个模型步骤的输出形状，用于提示与一次重试校验。
- `resources/`：门策略、签约评估、风格原型（带清单与摘要）。
- `rules/`：`chapter-quality-r1.json`（75 分通过、维度 floor 70、五项权重）。
- `manifests/`：schema 清单、前端↔Tauri↔Rust 命令绑定。
- `fixtures/` 与 `tools/`：valid/invalid/golden 样例、合同生成与哈希校验。

---

## 14. 测试与校验脚本

### 14.1 `src-tauri/tests/`（2026-12-31 复核：103 个 `.rs`，其中顶层 87 个；含 `support/`、`craft_v3_support/`、`b08_h03/`、`fixtures/`）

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
| `humanity_replay` / `humanity_repair` / `humanity_guard_replay` | 人味代理回放集、定向改写与守卫回放（LIVE-CH01-06 起） |
| `s3_work_run_report` / `p4_assistant_memory_plan` / `write01_revision_decision` / `chapter_version_read` / `b2_reader_history_provenance` / `b3_rv13` / `b_r2_04a_market` / `b_r2_04b_export` / `m0a_hard_gates` / `m0b_longterm_migration` | 运行报告、助手记忆、修订决定、版本读取、阅读器溯源、市场/导出、硬门槛与迁移 |
| `project_*` / `commit_integration` | 项目生命周期、复制重映射、命令恢复、提交集成 |

### 14.2 `scripts/`

| 组 | 作用 |
| --- | --- |
| `verify-architecture` / `verify-module-boundaries` / `architecture-rules` | 分层导入矩阵、Demo ID 泄漏、临时目录泄漏 |
| `verify-b0x/b1x-*`、`verify-b13-*`、`verify-b14-*` | 各批次架构/证据真实性/冻结输入/路径约束 |
| `run-b*-evidence-gates` | 跑 cargo/契约/UX/架构门，产出证据目录 |
| `generate-b*-acceptance` / `assemble-b*-package` | 生成验收结论、组装唯一交付 zip 到桌面 `交付包` |
| `capture-*` | Playwright 截图证据 |
| `run-b13-r*-mutations` / `run-b14-r*-mutations` / `post-b14-ui-*`（bridge/certification 等） | 变异/负向证据与 B14 后 UI 认证脚本（2026-12-31 复核补录） |
| 辅助 | 包一致性、技能部署清单、签约资源、能力对齐、密钥扫描等；`scripts/` 共 143 个文件 |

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



### P0 续轮

续轮中，`production.rs` 将终审前退回原因写入 `ReviewReport.audit.normalization.heldBack`，并在更新审计摘要后绑定相关决策引用。`allows_derived_story_bible` 与字数约束分别表达。`PLAN_BOOK_DIRECTION` 使用紧凑输出和专门的截断重试指令。


### P1 续轮

- `commands.rs` 的助手故事前提查询在正式制品中读取故事核心。证据核对仍由助手原有逐句复核执行。`projectStore.ts` 的修复方案、授权与执行绑定发起作品，`ProjectAssistant.vue` 丢弃切换作品后返回的旧问答。
- `SettingsPage.vue` 在恢复提交及回执确认后刷新页内备份与写作规矩。`ProjectLibrary.vue` 的重命名复用 `project_rename`，删除入口明确显示移入可恢复的本地回收目录。
- 普通稿件页复验了正式修订、追加额度、版本读取、对照及导出。相关工作流和权威归属见[完整架构说明](baselines/2026-12-17/完整架构说明.md)和[本轮脱敏验收证据](verification/2026-12-18-p1.json)。

### P1-03 收口

- `PitchReview.vue` 在候选投影换代时清理旧选择。`project_entry.rs::commit_selection` 对齐正式候选的最新代次，拒绝旧代及混代输入。
- `ManuscriptReader.vue` 可请求全书或选中卷的正式 TXT。`commands.rs` 传递可选 `volumeId`，`repositories/export.rs` 在原正式版本快照内按卷过滤。`export.rs` 在回执中保存范围并核对请求编号的重放范围。旧全书回执可正常读取。

- `narrative/runtime.rs` 的连续性投影接受无触发条件的 C 级候选读取，正式有条件的记录仍严格验证。完结页沿用已有六项判定。

### 合并批次 1–2

- `production.rs` 在解码后的章纲文本字段中查找旧句，让英文引号等 JSON 转义字符参与逐字匹配。已提交后章的提示只声明章纲的引用。
- `repositories/ui_projection.rs` 根据未知模型结果的待处理或终态生成可识别的中文标题及说明。

### 批次 3

- `chapter_craft.rs` 识别使用阿拉伯和全角数字的独立序号，沿用现有改写建议。

### 批次 4 质量趋势

`repositories/health.rs::HealthRepository::load` 从当前正式章节的回执取质量分，历史缓存样本仍能参与。以正式分值优先消除同一章的重复样本，上层继续比较两组各十章。

### 批次 5 助手入口

- 常驻助手侧栏调用 `draft_setup_change` 生成书卷草案，编辑后的申请复用现有变更入口。版本与变更记录负责审批。
- 重编译建议读取正式待写章节与规划责任方确定的执行模式。当前没有章纲时返回明确的前置条件。卷路线建议读取当前卷。

### 批次 7/R01 项目助手读取关卷依据

作品级问答无章范围且模型查询计划为空时，回退只读取作品目标，避免构造不存在的章节上下文。卷工作区的常驻助手把当前卷 ID 带入 `support_session`。关卷问题复用 `diagnose_planning_constraints`，由 Rust 读取 B09 卷规划投影并核对正式卷路线。返回待补关闭条件、剩余路线任务和可回查引用。没有当前有效记录时显示待核对，当前卷的回复和跳转只在对应卷范围显示。模型可围绕该查询结果成答，回复无可核对句子时展示正式查询结论。空查询计划且无章节范围时只按证据不足答复。授权回执续用绑定作品、方案、摘要和修订号。

### 批次 7/R06 章纲中断处理

卷工作区的生命周期查询列出关联本卷、尚无最终结果的独立章纲模型调用。作者确认此前调用已中断后，planning_confirm_interrupted 通过项目命令事务保留预算责任并建立未知结果决定。原决定未处理时同章规划拒绝重发，处理后沿原章继续。迟到的模型响应不将已处置的独立章纲调用重新标为完成。

### 独立架构审查修复 · 生产可靠性与质量口径

- 桌面以数据根的进程锁保护启动恢复。启动时先处理备份还原，再由作业运行时恢复注册作品的中断生产。没有回包的在途请求进入待决定，已保存回包但未完成的请求保留原回复并显示有别于无回包的提示。重开不会重复建待办或发模型请求。
- B08 生产回执增加原请求摘要。早期重放沿旧回执指向的生产制品校验摘要；旧版回执仍能从正式回执查询入口读取。缺少原请求绑定时，防止用旧章回执承认变更后的请求。
- 生产质量不把观察中的计划落点算成满分。chapter-quality.r2 只加权实测维度，报告标明计划落点为观察项，当前生产口径通过回执进入健康趋势。同一趋势只比较同口径样本。
- 写作规矩用短 SQLite 事务保存，受作品维护和文件移动边界约束。该入口可在生产持有项目写入权时成功，保留当前作业。自架构整改第八批（ADR-033）起，章节生产的网络 I/O 不再持有项目写入权：模型发送期间写入权释放给作者保存，登记与落库各自短暂取回（落库冲突时先写 `pending-model-responses` 暂存并由重启恢复导入）。

### 2026-12-21 创作链 WRITE-01

- `production::confirm_chapter_revision` 以当前正式章头核对待决定对应的正文版本、制品和摘要，并用读到的作品修订号约束随后的提交事务。重放需匹配原决定和处理选择。
- `production::commit_chapter_after_revision_recheck` 将同章旧稿待决定的取消与新正文提交放在同一批写入中。历史数据库中已存在的旧决定由待决定投影识别，作品库总数与待处理列表采用同一判断。界面可以回当前稿或最新待决定。

### 2026-12-21 创作链 WRITE-02A

- `signing::execute_opening_evaluation_with_observer` 选择正式审核模型快照，由同一快照向运行时登记价格、检查作品费用并发出实际请求。保留签约模型回包的既定单次补查与正文引用约束。

### 2026-12-21 创作链 WRITE-02B

- 签约的同章逻辑或衔接失败引用两段非相邻正文时，使用原有的一次模型补查核对中间原文。保持失败，除非补查给出通过且引用可定位到原引文之间。非该类结果仍沿用先前的证据、引用和失败处理。


### 2026-12-22 P1-01~P1-07 执行记录

- **P1-01**：`contracts.ts` 删除 6 个无后端命令（`market_pulse_refresh/book_plan_create/volume_plan_build/volume_production_start/volume_production_pause/revision_request`），现存 66 个命令均有 Rust handler；`demoPort.ts` 删除对应分支并将未知命令改为明确失败；`b02-capability-coverage`、`receipt-parity` 锁定。
- **P1-02**：`production.rs::provider_visible_input` 覆盖全部 31 个模型能力（含 21 个非生产能力），保留 `prompt`/动态 `*Feedback`；`cost_review` 新增 31 能力表驱动测试；`provider.rs` 将 `PLAN_CHAPTER_CRAFT`/`RENDER_CHAPTER_CRAFT` 压缩至 16,071/11,124 字符并锁定预算；额度仍 16。
- **P1-03**：移除 `RECONCILE` 阶段（过期规划阻断阶段为 `PLAN`、错误码 `PLAN_STALE`）与 `commands.rs` 不可达 `production_start`/`runtime_job_spec`；提示词回归 31/31；`AppShell` 接入 `ProjectSwitcher`；删除 `UnavailableFeature.vue`；`ProjectAssistant.vue`、`production/skills/runtime.ts`、`generated/contracts/validators.ts` 明确夹具/生成资产定位；新增 `b08_revision_impacts`（正例引用与未定章纲负例）。
- **P1-04**：作品库 `waiting_decision` 按实际 `pending_decisions` 求和；风格卡前后端校验对齐（`styleCardProblems`、`STYLE_CARD_TARGET_RANGE_INVALID`）；新建作品透传并显示市场来源摘要/时间；新增 `b08_quality_and_versions` 覆盖质量四条与版本列表。
- **P1-05（按负责人决定后置）**：卷工作区未达关闭条件时补“继续写作下一章/查看分卷规划”作者出口；隔离作品 11 章（23,645 字）距 36 章卷计划与 19 项 required task 仍未满足（剩余任务引用 23 项）。负责人 2026-12-22 决定待全部程序修复后由其本人创建作品写到第 25 章之后交验收；本轮不执行真模关卷/下一卷第一章/完结。2026-12-22 后续按最新指令真模写至第 25 章后，卷 1 仍 `closeReadiness=BLOCKED`（exitConditionGap=9、requiredTasksRemaining=8、remainingChapterCapacity=11），未关卷，详见下节。
- **P1-06（按负责人决定后置）**：朱雀官方页面超时+匿名次数用尽；负责人 2026-12-22 决定待其注册账号后再测试；未取得数值，未用本地指标替代。
- **P1-07**：`canon_timepoints`/`planning_state_ledger_index`/`quality_trend_projection` 在 TABLE_MAP 标 `FROZEN` 并加 `table-map-freeze.test.mjs`；`b14_memory_3000` 以 3000 章/18,002 条记忆验证召回并打印耗时指标。

### 2026-12-22 P2-02 / P3-01 记录

- **P2-02**：`productLanguage.ts` 普通模式不再输出 token/字节/`chapter:3`/`volume:2`/`Plan`，技术明细仅 `{advanced:true}`（`NarrativeValidation`）与卷工作区高级区域；`CommandFeedback.vue` 移除技术来源列表，改为卷工作区资料勾选提示；`PitchReview.vue` 用“已确认/尚未确认”展示战略/约束状态，隐藏规则版本；`ProductionCenter.vue` 加载错误走 `productErrorMessage`；`SettingsPage.vue` 时间用 `productTimeLabel`、版本显示“第 N 版”；`LongFormHealth.vue`/`Completion.vue` 动态摘要/建议/详情经 `sanitizeProductText`；`productLanguage.ts` 补充入口/分卷/导出/签约/完结/设置常见错误文案。测试：更新 `product-ux-presentation`/`r2-document-ui-alignment`，新增 `product-ux-copy` 静态回归。
- **P3-01**：引用搜索确认无未说明的未引用 `src` 文件；保留资产（`ProjectAssistant.vue`、`production/skills/runtime.ts`、`generated/contracts/validators.ts`）理由见 §6/§7；`productLanguage.ts` legacy 硬上限错误解析保留为兼容旧载荷。同步 `CODE_MAP_DETAILED.md`/`TABLE_MAP.md` 新鲜度头与本节变更记录；`npm test` Node 390（389 通过/1 跳过）+ Vitest 346 通过、`npm run verify` 通过。

### 2026-12-22 P2-03 第 12–25 章真实模型验收记录

- **真实入口**：`cargo build --manifest-path src-tauri/Cargo.toml --features e2e-webdriver` 构建的桌面 App + Vite 1450 + Tauri WebDriver 插件；隔离数据目录 `/private/tmp/moheng-write-live-20261221/isolated`，项目库 `projects/prj:b21aa75ab920d022e5d19554/project.db`；真实 `qwen3.8-flash` / `deepseek-v4.1-flash`，月预算 20 元。本轮未改源码、未新增表/Engine/命令；生产链、闸门错误码与 `provider_visible_input` 31 能力白名单均沿用 P1/P2 构建。
- **正式结果**：第 1–25 章全部 `COMMITTED v1`，53,911 字；第 12–25 章 14 章 30,266 字，新增 209 次模型调用、476 分（¥4.76）；累计 `ACTUAL` 996 分（¥9.96，427 次调用）；重开 App 核对一致、待决定 0、无 RUNNING 作业；第 26 章 `PLANNED`。
- **真实闸门证据**：8 条 `AUDIT_REMINDER` 已确认、3 条 `THREAD_PROMOTION_RULE` 留 C 级；第 19 章 `B08_NARRATIVE_REVIEW_REQUIRED`（前文“两步”/本章“一步”事实冲突）经 UI 复核重试；第 22 章 `unpaired_quote` 后被拦、重试触发 `BUDGET_EXCEEDED`（16 次章节额度用满），经 UI `CHAPTER_QUOTA_RESET` 后重试提交；第 20/25 章 `B08_RENDER_LENGTH_OUT_OF_RANGE`（2927/4512 字）经 UI 重试提交。未改库绕过。
- **P1-05 阻塞与后续**：卷 1 计划 1–36 章，第 25 章后 `closeReadiness=BLOCKED`、`exitConditionGap=9`、`requiredTasksRemaining=8`、`remainingTaskIds=12`、`remainingChapterCapacity=11`；合法关卷→下一卷第一章→完结三连未执行，R4-04/R4-05/R8-12/R9-05 保持待验收；P1-06 待朱雀账号，P2-01 待打包环境。数据表未变化，TABLE_MAP 无新增/改状态表；本轮验收明细同步至 REPAIR_PLAN/PROJECT_PROGRESS/PRODUCT_REQUIREMENTS_CURRENT/REQUIREMENTS_TASK_PROGRESS 与 CODE_MAP_DETAILED 新鲜度头。


### 2026-12-23 P4 修复记录（作者语言/长期记忆/死入口/测试与真实验证）

- **作者语言**：`ProductionCenter.vue` 新增 `authorStepLabel`（旧签约步骤映射“提交正式签约结果”）、`signingVerdictLabel` 中文化（通过/未通过）、平台/执行模式/时间中文化；`ProjectAssistantDock.vue` 与 `assistantPresentation.ts` 增加风险等级/草案对照/记忆依据中文映射；`CreationLaunch`/`MarketStrategy`/`SettingsPage`/`VolumeWorkspace`/`HistoryCenter`/`NarrativeValidation`/`ContinuityPanel`/`LongFormHealth`/`CanonGraph`/`ProjectLibrary`/`VolumeManager`/`ManuscriptReader`/`RuntimeBanner` 清理开发词与原始字段；后端 `signing.rs`、`repositories/production.rs`、`repositories/ui_projection.rs`、`commands.rs`、`change_retcon.rs`、`narrative/responsibility.rs` 用户可见“回执”改“结果记录/结果”。
- **长期记忆产品化**：新增 `src/ui/pages/WorkMemory.vue`、`src/ui/presentation/workMemoryPresentation.ts`、路由 `/projects/:id/memory` 与资料库“作品记忆”入口；`contracts.ts` 新增 `WorkMemoryEntry/Event/View` 与 `queryMemoryView`，`frontendPort.ts` 映射 `query_memory_view`，`demoPort.ts` 提供示例；`projectStore` 增加 `memoryView/loadMemory`。助手新增 `query_work_memory`（注册表 28 项、`PLANNER_MENU` 18 项、`ReadCapabilityAdapter` 分支，默认 12 条、1..20 截断）；删除重复别名 `query_chapter` 与 5 个未用端口查询（后端内部查询白名单保留并测试锁定）。
- **死入口接线**：`SettingsPage` “显示技术详情” → `projectStore.setAdvancedMode`（内存态）；`VolumeWorkspace` “重新规划本卷路线” → `volume_replan_route`；`HistoryCenter` 取消态 → `impact_resume`；`ProjectAssistantDock` 核对点 → `support_checkpoint_resume`（`projectStore.resumeAssistantCheckpoint`，切换作品隔离）。
- **测试与扫描**：`scripts/verify-product-ux.mjs` 贪婪模板提取、覆盖共享组件/新页、中文开发词与原始表达式检查；新增 `tests/p4-surface-and-services.test.mjs`、`tests/store/p4-author-language.test.ts`、`src-tauri/tests/p4_assistant_memory_plan.rs`，扩充 `product-ux-gate`、`wm3_memory_view.rs`；正例通过+反例拦截。
- **验证**：离线 `typecheck`/`verify`（88/80）/`verify:product-ux`（39）通过；`npm test` Node 402（401 通过/1 跳过）+ Vitest 61 文件 355 项通过；Rust `--lib` 681 项与 P4/WM/FX21/助手/命令/开篇签约集成测试通过。真实桌面验证（25 章作品副本，原库未改）作品库/作品记忆/写作/设置/助手真模记忆问答（3 次调用、3 分、依据“作品记忆1..12”、核对点有效）/切换隔离全部通过，证据 [2026-12-23-p4-real.json](verification/2026-12-23-p4-real.json)。数据表无结构变化。

### 2026-12-23 P5 变更记录（卷章数扩展 / 路线派生修复 / 失败候选不复用 / LATER-02 / LATER-03）

- **卷路线与章数扩展**：`volume_lifecycle.rs` 的 `RouteReplanRequest` 新增 `additional_chapters`（命令 `volume_replan_route` payload `additionalChapters`）扩展到卷末章上限；卷工作区 `VolumeWorkspace.vue` 新增“本卷增加章数（可选）”与容量耗尽提示（`data-volume-capacity-exhausted`）、“本章目标提示（可选）”（`data-chapter-goal-hint`，payload `chapterGoalHint`，成功后清空）；`productLanguage.ts` 补全 `VOLUME_EXTEND_RANGE_INVALID`、`VOLUME_EXTEND_RANGE_CONFLICT`、`VOLUME_CHAPTER_RANGE_EXHAUSTED`、`B07_VOLUME_DIRECTION_ROUTE_REQUIRED` 作者文案。
- **重规划派生修复**：`derive_route_candidate` 保留 SATISFIED 任务；`restore_satisfied_direction_stage_tasks` 从当前/历史 route 版本恢复被丢弃的依赖任务与阶段任务（读取历史 payload 改用 `NarrativeRepository::artifact_payload_at_version`）；`derive_exit_conditions` 仅保留非 satisfied 且非 `task:optional:` 的 `TASK_SATISFIED` 条件；`derived_route_capacity` 保留总预算。
- **谜团与高潮判定**：`repositories/narrative.rs::open_candidate_threads` 优先返回所有 APPROVED/PROGRESSING 的 MYSTERY（`threadRef: thread:<id>`）；新增 `NarrativeRepository::mystery_is_resolved`（RESOLVED MYSTERY obligation）；`production.rs` 拆出纯函数 `mystery_resolved_in_audit(mystery_id, audit)`，`mystery_resolution_recorded` = 本章承诺 RESOLVE 或 DB 已记录 RESOLVED，`b03_completion_predicate_satisfied` 的 `CANON_EVENT_EXISTS` 在 `MYSTERY_RESOLVED` 事件上接受该记录。
- **失败候选不复用**：`production.rs::render_draft_is_resumable` 阻止 RENDER checkpoint 复用存在重复句/段落复制/`copied_prior_span` 的失败草稿，修复重试时复用导致 `B08_PRIOR_COPY_SPAN` 反复失败的问题。
- **LATER-02（无新表/Engine）**：`work_memory.rs` 新增固定 64 维本地可复现向量（8 语义轴 ×2 + 单字哈希 0.25 + 相邻双字哈希 1.0）、`cosine_similarity`、`local_vector_similarity`，`recall` 中查询语义轴预筛后以余弦≥0.35 进入 tier1，与关键词 telling_pairs 共同排序。
- **LATER-03**：`assistant_answer.rs::memory_answer_from_result` 由 `query_work_memory` 结果生成确定性中文回答（正式优先、最多 5 条、总条数、依据 call_id）；`commands.rs::support_session_impl` 无模型时走该分支并返回 SUPPORTED；`assistantPresentation.ts` 允许 `planner='DETERMINISTIC'`。
- **验证**：`npm run typecheck`、`npm run verify`（88/80）、`npm run verify:product-ux` 通过；`npm test` Vitest 62 文件 362 项通过；Rust `cargo test --lib` 687 项通过；受影响 8 个集成测试二进制共 113 项全部通过（0 失败），明细见 REPAIR_PLAN P5 记录。数据表无新增/改结构，TABLE_MAP 无表状态变更。真实运行证据 [2026-12-23-p1-05-real.json](verification/2026-12-23-p1-05-real.json)、[2026-12-23-zhuque.json](verification/2026-12-23-zhuque.json)。

### 2026-12-24 P6 完成记录（P1-06 朱雀人工特征达标）

- `provider.rs`：最终 `RENDER_CHAPTER_CRAFT`（11,396≤11,400 字符）改为口语短句/破碎句、约半章快对话与内心短句、每章至少两次生活化记忆或闲话、口癖/自我纠正/句首语气词、纳说明喻/AI套路/电影光色/套路动作/工整结尾；`REWRITE_PASSAGES`、`ADJUST_CHAPTER_LENGTH` 同步禁止抹平不规则节奏和新增比喻/套话/套路动作。新增单测 `p106_human_prose_prompts_add_anti_choppy_and_anti_cliche_rules_without_losing_voice`，`write05_render_and_rewrite_prompts` 与提示词长度预算回归通过。
- 真实朱雀验收：同一隔离作品 `prj:b21aa75ab920d022e5d19554` 的 25 章 P4 快照副本，经 `--features e2e-webdriver` 当前桌面构建真实生成并提交第 26 章（2,191 字），在已登录的朱雀官方页面（`https://matrix.tencent.com/ai-detect/`）上传实测：**人工特征 100%、疑似AI 0%、AI特征 0%，页面提示“人工创作特征显著”**；v2–v5 迭代与回退均留档。证据 [2026-12-24-p106-zhuque.json](verification/2026-12-24-p106-zhuque.json)、截图 [2026-12-24-p106-zhuque.png](verification/2026-12-24-p106-zhuque.png)。
- 无新增表/Engine；P1-05 第2卷第1章与正式完结、P2-01、LATER-01 保持未完成/后置。

### 2026-12-24 P6 后续（P1-05 第49章重试，未通过）

- 无代码变更；用 v5 提示词真实桌面重试第49章，章纲 PLANNED，生成在 CANDIDATE 被 `B08_PRIOR_COPY_SPAN` 拦截（逐字复用第45章中段），第49章未提交；主隔离 1734→1760 分，停止真模。证据合并至 `verification/2026-12-23-p1-05-real.json`。

### 2026-12-24 P4-07 变更记录（前端映射/工程字段收口 / 复制改写拆分 / 重复次数误报）

- `chapter_craft.rs`：`copied_span_findings` 按句把长复制段落拆为 ≤160 字改写块，修复长段引文被模型截断导致改写不生效（第49章提交）；`established_count_findings` 跳过 `遍`，动作重复次数不再当固定事实（第54章提交）；新增 `p105_p1_06_long_copied_passage_is_split_into_rewritable_findings`、`p105_action_repetition_counts_are_not_treated_as_fixed_facts`。
- 前端作者语言：`WorkMemory.vue`/`OpeningReady.vue`/`StorySetup.vue`/`CraftSetup.vue` 加载错误统一 `productErrorMessage`；`WorkMemory`、`ProductionCenter`、`DecisionInbox`、`HistoryCenter`、`CanonGraph` 动态文本统一 `sanitizeProductText`；`DecisionInbox` 新增 `decisionCategoryLabel`（`BookPlan`→全书规划、`Retcon`→事实修订等）；`VolumeWorkspace` 普通视图隐藏“记录版本/规划版本/规划压力/容量预算”，计划版本号与高级详情保留于 `advancedMode`；`ProductionCenter` 新增 `modelRunDetail`，普通模式只显示能力与状态、模型标识仅高级模式显示，移除普通视图“当前作品版本”数字。
- 验证器：`scripts/verify-product-ux.mjs` 新增 `rawErrorMessageLeaks`（`errorMessageLeaks`）与 `frontend_field_mapping`，敏感字段补 `model/routeVersion/generatedRevision/projectRevision/priorityScore/category`；`tests/product-ux-gate.test.mjs` 补错误直出与模型/版本直出反测；`REPAIR_PLAN.md` LATER-02 统一为“本地轻量向量召回（本地向量检索）”。
- 验证：`npm run typecheck`、`npm run verify`（88/80）、`npm run verify:product-ux` PASS；`npm test` Node 406（405 通过/1 跳过/0 失败）+ Vitest 63 文件 367 项全通过；`cargo test --lib` 691 项通过；运行时证明见 [2026-12-24-p4-07-later01-runtime-proof.md](verification/2026-12-24-p4-07-later01-runtime-proof.md)。
- 真实隔离作品：第49–55章提交后 53 章/110,440 字；卷1 CLOSED、卷2 PLANNING/BLOCKED（余约21项任务），第56章仅章纲；主隔离账本 ¥20.39，预算经设置页调至 ¥50；按负责人 2026-12-24 指示停止生产、完结真实验收暂缓。无新增表/Engine；LATER-01 延后、P2-01 未完成。

### 2026-12-24 P8 变更记录（LATER-01 导演/全自动模式真实化）

- 持久化：`project_create_from_idea`/`project_create_from_market` 读取 `payload.mode`，经 `ProviderSettingsRepository::write_mode` 写入既有 `project_settings(setting_key='mode')`；`project_db::normalized_project_mode` 统一为 `AUTO`/`DIRECTOR`，默认与非法值均回退 `DIRECTOR`。无新增表/Engine。
- 读投影：`ProjectManager::library_projection` 增加 `LibraryRuntimeProjection.mode` 并读取该设置；`query_project_library_impl` 与 `query_project_overview_impl` 返回真实 `mode`（降级不可读项目仍保守为 `DIRECTOR`）。
- 全自动行为：`production.rs::apply_auto_mode_to_decisions` 在章节提交时仅对 `AUDIT_REMINDER` 的 `OPEN/PENDING` 自动置 `ACKNOWLEDGED` 并记录 `payloadJson.autoAcknowledged=true`/`acknowledgedBy=AUTO_MODE`；`UNKNOWN_REMOTE_OUTCOME`、`CHAPTER_REVISION_FACT_REVIEW` 等保持等待作者；`plan_reminder_items` 不受 outcome 影响，写作提醒继续复用。
- 前端：`PitchReview.vue` 在 `project.mode==='AUTO'` 且未选择时自动预选 `recommended` 方向并显示横幅（可改选后确认）；`ProjectLibrary.vue` 使用 `projectModeLabel`；`ProjectOverview.vue` 标题行展示真实模式；`CreationLaunch.vue` 更新全自动/导演说明；`projectLabels.ts` 新增 `projectModeLabels`/`projectModeLabel`。
- 验证：`cargo test --lib` 691 项通过；`cargo test --test b11_project_entry` 35 项通过；`npm run typecheck`/`verify`/`verify:product-ux` 通过；`npm test` Node 406（405 通过/1 跳过/0 失败）+ Vitest 63 文件 367 项通过。运行时证明见 [2026-12-24-p4-07-later01-runtime-proof.md](verification/2026-12-24-p4-07-later01-runtime-proof.md)。未调用真实模型，P1-05 完结真实验收仍暂缓、P2-01 待打包。

### 2026-12-24 P9 证明补强记录（无新增表/Engine）

- `productLanguage.ts` 增 `camelCaseFieldPattern` 与 `[BP]\d{2}_[A-Z0-9_]+`，补齐 `payloadJson`、`projectRevision`、`B08_PRIOR_COPY_SPAN` 等工程字段/错误码拦截；新增单测 `treats camelCase field names and backend codes as internal tokens...`。
- 新增 `tests/store/later01-mode-and-mapping-runtime.test.ts`，以 happy-dom 真实挂载 `PitchReview`、`WorkMemory`、`DecisionInbox`、`ProjectLibrary`，验证 AUTO/DIRECTOR 行为差异与 DOM 不含工程字段。
- 证据文件：[2026-12-24-p4-07-later01-runtime-proof.md](verification/2026-12-24-p4-07-later01-runtime-proof.md)；最终门禁 Node 406（405 通过/1 跳过/0 失败）、Vitest 63 文件 367 项、Rust `--lib` 691 项、b11 35 项及 typecheck/verify/verify:product-ux 全部通过。

- **2026-12-24 P10（JARVIS-01）**：新增 `src/ui/presentation/jarvis.ts`（`buildJarvisBriefing`/`resolveJarvisIntent`/`jarvisContextFromProject`）：全应用与作品双作用域简报、当前页指南、确定性导航（`/projects`、`/projects/new`、`/settings` 及作品内 `/memory`、`/decisions`、`/production`、`/volumes`、`/graph`、`/read`、`/history`、`/completion`、`/health`、`/settings`、`/market`、`/directions`、`/craft`、`/setup`、`/opening`）、跨作品切换、状态/预算/健康/待决定/导出/模式/帮助问答；`ProjectAssistantDock` 增加 `scope`/`globalSummary`、Jarvis 简报/快捷指令/动作卡片并在全局作用域不调用模型，作品内未识别问题继续走原 `supportSession` 与修改确认流程；`AppShell` 全页常驻 Dock、派生作品库汇总并移除 `.no-assistant` 布局限制。新增 `tests/store/jarvis.test.ts` 6 项、扩展 `tests/store/later01-mode-and-mapping-runtime.test.ts` 真实挂载共 6 项；验证：`npm run typecheck`、`npm test` Node 406（405 通过/1 跳过/0 失败）+ Vitest 64 文件 375 项、`npm run verify`（89 源文件/81 模块边界）、`npm run verify:product-ux`（Node 49 + Vitest 40）、`cargo test --lib` 691 项均通过；无新增表/命令/错误码/Rust 变更，未调用真实模型。

- **2026-12-24 P11（JARVIS-02：APP 内真实验证与修复）**：真实桌面 WebDriver 32 项检查全部通过，发现并修复：`projectLabels.ts` 为旧阶段 `VOLUME_INTENT_READY`/`VOLUME_PLAN_READY` 增加中文映射及未知阶段/运行状态兜底（不再显示 `undefined`）；`ProjectAssistantDock.vue` 进入作品作用域时按需只读 `loadSettings()` 以显示月预算、补充 `project-settings` 上下文；`jarvis.ts` 增加“作品概览/作品设置”页面指南、项目设置显示“作品设置”、将“怎么设置预算”提前并排除导航动词、健康状态排除“打开/进入/去”等导航动词；补 `tests/store/product-ux-presentation.test.ts`、`tests/store/jarvis.test.ts`、`tests/store/later01-mode-and-mapping-runtime.test.ts` 回归。真实桌面 32/32 通过；`npm run typecheck`、`npm test` Node 406（405 通过/1 跳过/0 失败）+ Vitest 64 文件 377 项、`npm run verify`（89/81）、`npm run verify:product-ux`（Node 49 + Vitest 41）、`cargo test --lib` 691 项均通过；无新增表/命令/错误码/Rust 改动，副本禁用模型未产生费用，原隔离数据 SHA-256 未变。


- **2026-12-24 P12（GOLDEN3 真实验收与修复）**：`production.rs` 新增 `plan_loop_foreshadow_id`/`plan_loop_foreshadow_deltas`，章节提交时把 `craft.openLoops/closedLoopIds` 确定性写入/回收正式 `foreshadows`（`foreshadow:plan:<sha16>`）；`repositories/narrative.rs` 新增 `chapter_id_by_number`/`foreshadow_intent_exists`；`repositories/ui_projection.rs::canon` 对历史作品章纲钩子只读派生伏笔投影（`plan:<volume>:<loop>`）；`craft_setup.rs::genre_text` 汇总创意想法/故事核心/蓝图/选中 pitch 修复风格推荐；`jarvis.ts` 新增 `JarvisOperation`、创建/方向/开篇/创作动作解析与模块内存 `carryJarvisReply/takeJarvisReply`，`ProjectAssistantDock.vue` 真实调用对应 store/library 命令并跨 Dock 重挂载保留回复（不使用 sessionStorage）；`jarvis.test.ts` 扩展回归。证据 `verification/2026-12-24-golden3-acceptance.json`（同目录 6 张截图）；全量门禁 Node 406（405/1 skip/0 fail）、Vitest 64 文件 379、Rust `--lib` 694、typecheck/verify/verify:product-ux 通过；无新增表/Engine。


- **2026-12-27 P0/P1 整改**：新增 `src-tauri/src/humanity.rs`（确定性人味指标，规则 `contracts/rules/humanity-r1.json`，advisory 接入 `chapter_quality.rs` 与 `production.rs` CANDIDATE 定向改写回路）；`signing.rs` 新增 `ai_detection_signal` 写入回执/投影/UI，`contracts/resources/signing-eval.r1/platforms/{QIDIAN,JJWXC}.json` 移除 AI 政策否决并重算 `resource-manifest.json`；`export.rs`/`commands.rs` 导出支持 `outputDir` 与 `.location-<key>.json`，新增 `query_export_directory`/`set_export_directory`/`pick_export_directory`（tauri-plugin-dialog，Rust 端选文件夹）、全局设置 `exportDirectory`，`ManuscriptReader.vue` 每次导出弹位置选择、`SettingsPage.vue` 应用设置显示完整默认路径；`chapter_quality.rs` 新增 `advisorySignals`（endingHook/timeline/planLanding，`with_plan_judgment` 接入生产判定）；`repositories/production.rs` 新增 `signing.submissionChecklist` 与 `productionMetrics`；`b14_endgame_integration.rs` 新增三卷完结代码模拟测试。未新增表/Engine；全量门禁：Node 406（405/1 skip/0 fail）、Vitest 64 文件 380、Rust `--lib` 707、typecheck/verify/verify:product-ux/cargo check --bins 通过；未调真模、未 commit/push。

- **2026-12-27 架构整改第一批（ARCH-01/ARCH-02）**：`production.rs` 的 `STAGES` 常量升级为 `ChapterStage` 枚举（`ALL`/`as_str`，持久化标签不变）；GATE+COMPLETED 阶段拆为 `GateStageInput`/`run_gate_stage`（约 1,000 行迁出，`run_chapter_production_inner` 只做边界持久化与调用）；质量口径核对确认现行四维 r2 观察模式已省略 `plan_fulfilled`（见第 218 行），`production.rs` 传 `unfulfilled: None`，旧审查结论关闭；修复 `b08_h03` `missing-category` 夹具与 WRITE-04 规范化的冲突。无新表/Engine/错误码。

- **2026-12-27 架构整改第二批（ARCH-03）**：`production.rs` 新增 `CandidateStageInput`/`CandidateStageOutput`/`run_candidate_stage`，CANDIDATE 阶段（候选物化、连续性/硬事实/完整性/重复/质量扣留、质量报告）迁出调度函数；`signing_repetition` 与 `copies_prior_chapter` 闭包作为阶段参数传入；调度函数 4,109 → 3,867 行。无新表/Engine/错误码。

- **2026-12-27 架构整改第三批（ARCH-04，P1 命令面入参合同）**：新增 `contracts/schemas/command/command-payloads-r1.schema.json`（`CommandPayloadsR1`，68 命令枚举 + payload `$defs` 合同）并接入 `contracts/manifests/schema-manifest.json` 重新生成 `generated/contracts/*`；新增 `src-tauri/src/command_contract.rs::validate_command_payload`，在 `execute_command_impl` 分发前校验 payload，失败返回既有前缀 `IPC_INVALID:payload.<路径>`，未知命令仍 `IPC_UNSUPPORTED`；`b02-capability-coverage.test.mjs` 锁住前端 66 命令全部有合同。无新表/Engine；`commands.rs`/`command_contract.rs` 行与本表已同步。

- **2026-12-27 架构整改第四批（ARCH-05，PLAN 阶段处理器）**：`production.rs` 新增 `PlanStageInput`/`PlanStageOutput`/`run_plan_stage`，开篇 `OPENING_BOOTSTRAP` 的 PLAN 阶段（规划输入/`stateLedger`、`accept` 校验闭包、`plan_chapter_with_feedback`、提醒与规划 owner 提交）迁出调度函数；调度器保留 `update_stage(Plan)` 边界并绑定 `plan_ref`/`plan_payload`/`current_revision`；调度函数 3,867 → 3,694 行。无新表/Engine/错误码。

- **2026-12-27 架构整改第五批（ARCH-06，AUDIT 阶段处理器）**：`production.rs` 新增 `AuditStageInput`/`AuditStageOutput`/`run_audit_stage(input, save_prose, has_review_room)`，AUDIT 阶段（审计复用与反馈重跑、`prepare_audit`/`validate_audit`/`check_audit`、`VERIFY_STAGE_STEP`、`SELECT_MAIN_EVENT` 与目标复核、线程晋升、`ReviewReport` 绑定）迁出调度函数；调度器保留 `update_stage(Audit)`/`update_stage(Gate)` 并绑定 10 项输出；调度函数 3,694 → 2,921 行。无新表/Engine/错误码。

- **2026-12-27 架构整改第六批（ARCH-07，CONTEXT 阶段处理器）**：`production.rs` 新增 `ContextStageInput`/`ContextStageOutput`/`run_context_stage`，CONTEXT 阶段（开篇预检、卷与产物标识、长度区间、前章历史与签署重复检查，以及可复用开篇计划 / 新开篇上下文 + PLAN / 长篇计划上下文三条分支）迁出调度函数；调度器保留 `update_stage(Context)` 并重建 `signing_repetition` 闭包与绑定 17 项输出；调度函数 2,921 → 2,695 行。无新表/Engine/错误码。

- **2026-12-27 架构整改第七批（ARCH-08，RENDER 阶段处理器）**：`production.rs` 新增 `RenderStageInput`/`RenderStageOutput`/`run_render_stage`，RENDER 阶段（写作输入与章合同/账本/回避短语、检查点恢复、正文生成与截断重取、局部改写/长度调整、候选前检查、技能与 `stateLedger` 记录）迁出调度函数；`copies_prior_chapter`/`has_review_room` 移至调度器注入，`save_prose` 以 boxed 闭包返回给 AUDIT（用后 `drop`）；顺带删除重复的 AUDIT 阶段边界；调度函数 2,695 → 573 行；无新表/Engine/错误码。

- **2026-12-27 S0-B 质量链路（A-07/A-04/A-08/O-01 与第 5 章复现链）**：`craft_plan::plan_problems` 新增章纲自洽校验（仅拦互相否定的确定性矛盾：明确永久删除/销毁同一对象但 `endHook` 仍写其存在或等着删，保留宽松通道与作者确认）；`production.rs::plan_chapter_with_feedback_gated` 每轮拒绝写入 `production_events.PLAN_ROUND_REJECTED`（章节、模型运行、轮次、拒绝码、问题/指令、章纲摘要）；改写不再按固定 8 条静默截断；连续性问题收尾修复按实际 2 次调用预留余量（`room_for_repair`）；确认后的连续性阻断含 `repeated_event` 重新扣下候选（`B08_NARRATIVE_REVIEW_REQUIRED`，撤销 Batch 50 仅提醒例外，未确证疑点仍留 `QC1_NARRATIVE_CONTINUITY`）；`project_db` 支持旧数据根 app 布局路径重定位与 `reconcile` 修复、`signing` 语料失败按项目/错误码区分当前作品与其他作品；`provider` 持久化不再带派生 `secretStatus`/`capabilityStatus`；`provider_visible_input` 未知能力 fail-closed（仅 `prompt` + `*Feedback`）。详见 [CODE_MAP_DETAILED.md](CODE_MAP_DETAILED.md) 与 [REPAIR_PLAN.md](REPAIR_PLAN.md) 末节。
- **2026-12-27 S0-C 质量策略与质量报告**：`chapter_quality` 新增 `DEFAULT_QUALITY_POLICY="strict"`/`normalized_quality_policy`，`QualityInputs` 增加 `quality_policy` 与 `remaining_findings`；`evaluate` 输出 `qualityPolicy`、`policy.softGate`（strict=HOLD / balanced=RECORD_ONLY）、`verdictReasons`（中文可读证据与处置）与逐项 `findings`（`blocking`/`advisory`/`policyAction`/原文）。严格策略除硬门槛外扣确定性软项（无交代的时间线倒退，含传统时辰；弱结尾钩子）及 S2-3 起人味代理非 ok；平衡策略只记录；计划落地两策略均只记录。`ending_hook`/`timeline`/`quality:humanity` 在 strict 下 `blocking=true`；`production` 读取项目设置 `qualityPolicy`（默认 strict）并传入渲染/候选阶段，改写后仍在的重复动作/短语写入质量报告证据；`repositories/provider.rs` 将 `qualityPolicy` 存入 `project_settings`（未知值按 strict）；`settings_save` 设置页新增「质量策略」；`held_review_draft` 支持 `qualityReview` 并附带 `qualityReport`/可读问题，写作页展示策略、可读原因与证据。无新表/错误码。

- **2026-12-28 S1-B 自动驾驶前端界面**：新增 `src/ui/components/AutoPilotPanel.vue` 并嵌入 `CreationLaunch.vue`（创建后自动开始配置与参数跳转）、`ProductionCenter.vue`（写作区，支持 `autostart` 自动启动）与 `ProjectOverview.vue`（作品概览）。`application/contracts.ts` 新增自动创作状态/报告/动作类型、历史 `AUTOPILOT` 种类与 `stats.autopilot`、设置 `mode` 并把 `autopilot_run` 纳入前端命令类型（67）；`infrastructure/tauri/frontendPort.ts` 新增 `queryAutopilotStatus`（只读查询）与 `runAutopilot`（经既有 `execute_command` 发送 `autopilot_run` 并返回运行报告），`browser-demo/demoPort.ts` 同步实现；`tests/p4-surface-and-services.test.mjs` 将 `query_autopilot_status` 移出后端内部查询并加正反断言。`ui/stores/projectStore.ts` 新增 `loadAutopilot`/`runAutopilot`（每次 `maxSteps=1` 步进、步骤间可暂停/取消/切换项目即停）、`pauseAutopilot`/`cancelAutopilot`（调用既有 `production_pause`/`production_cancel`）、暂停/取消后先经既有 `production_start(retryOfJobId)` 补完被暂停章再继续、`switchProjectMode`/`saveAutopilotBudget`（经既有 `settings_save` 写 `mode`/预算）；自动创作进行中纳入写锁且保留既有暂停/取消控制。`ui/pages/HistoryCenter.vue` 新增「自动驾驶」筛选、统计卡与中文状态/种类文案。后端小修：`repositories/provider.rs` 修复设置保存时 `mode` 被 `sanitized` 清洗成 `null`（保存任意设置会把全自动作品降级为导演模式）并在读回时归一化；`autopilot/flow.rs` 审计事件 id 纳入稳定命令/目标与请求时间摘要，修复前端分步（每次 `steps=1`）或重复启动时后续章节动作事件被 `INSERT OR IGNORE` 去重丢弃、影响章节重试计数的问题；`p01_provider` 新增模式切换持久化正反测试，`autopilot::tests` 新增前端分步推进与审计事件唯一性测试，`tests/store/s1b-autopilot.test.ts` 新增 7 项步进/暂停/取消/模式/预算/暂停章续写测试。无新表/迁移/Engine/错误码；`TABLE_MAP` 不变。

- **2026-12-28 审查 5 问题修复**：`ui/stores/projectStore.ts` 新增 `freshProductionForControl`，暂停/取消前重查生产中心活动任务后再调用 `production_pause`/`production_cancel`；`autopilot/kernel.rs` 的 `query_autopilot_status` 只将非 `is_routine_auto_decision` 的待决定计入 `pendingDecisions`/`requiresAuthor`；`ProductionCenter.vue` 创建后自动开始改按自动投影的待决定拦截；`autopilot/flow.rs` 卷末 `volume_handoff` 成功后返回 Continue 并新增生产中心 `jobStatus=CANCELLED` 停止判断（兼容取消运行状态 FAILED）；`ui/presentation/jarvis.ts` 模式切换指引改为可在自动创作面板直接切换。测试：`s1b-autopilot.test.ts` +2、`autopilot::tests` +1 并更新交接用例、`b08_h03` +1、`jarvis.test.ts` 与 `p4-surface-and-services.test.mjs` 断言同步。无新表/迁移/Engine/错误码。

- **2026-12-28 S3-4 离线批量导出与投稿清单联动**：新增 `src-tauri/src/submission_batch.rs`（`SUBMISSION_BATCH_SCHEMA="submission-batch.r1"`、`source="EXISTING_EXPORT_AND_SUBMISSION_PROJECTIONS"`、`export_submission_batch_impl`），逐书复用 `export::create_export` 全书 TXT 导出并读取 `signing.submissionChecklist`，核对实际导出章节数/无空白字数、各平台最低字数门槛/还差字数/章节门槛/一致性与 `readyForSubmission`，逐书失败隔离，结果原子写入 `outputDir/submission-batch.json` 并返回 `manifestPath`/`manifestSha256`；`lib.rs` 导出模块，`commands.rs` 新增 `export_submission_batch_impl` 与异步 Tauri 命令 `export_submission_batch` 并注册。前端：`contracts.ts` 新增 `SubmissionPlatformReadiness`/`SubmissionChecklistLink`/`SubmissionBatchItem`/`SubmissionBatchReport` 与 `FrontendPort.exportSubmissionBatch`；`frontendPort.ts`/`demoPort.ts` 接通；`projectLibraryStore.ts` 新增导出目录读取、批量导出运行/错误/结果与清理；新增 `SubmissionBatchPanel.vue` 接入 `ProjectLibrary.vue` 并加入 `verify-product-ux.mjs` 活动页面清单。测试与文档：`submission_batch::tests` 2 项、`b08_h03::s3_4_submission_batch_exports_full_book_and_links_submission_checklist` 1 项、`tests/store/s3-submission-batch.test.ts` 4 项；接口边界文档/测试补充批量导出边界；无新表/迁移/Engine/错误码。
- **2026-12-28 S3-1 本地多书自动队列**：新增 `src-tauri/src/autopilot/queue.rs`（`AUTOPILOT_QUEUE_SCHEMA="autopilot-queue.r1"`、`source="EXISTING_PROJECTIONS"`、`run_autopilot_queue_impl`）：按优先级稳定排序并去重，经 `query_project_library_impl` + `query_autopilot_status_impl` 排除归档/不可读/导演模式/待作者决定/暂停取消/生产中占用/本月预算已用完，调用既有 `run_autopilot_command_impl(maxSteps=1)` 为每部合格作品推进一步，返回每书状态/原因/失败分类/是否继续/已提交章数；`pausedProjectIds`/`cancelledProjectIds` 仅跳过对应项，某书失败或停下不影响其他作品；`autopilot/mod.rs` 导出，`commands.rs` 新增并注册 `run_autopilot_queue`。前端：`contracts.ts` 新增队列请求/响应类型与 `FrontendPort.runAutopilotQueue`；`frontendPort.ts`/`demoPort.ts` 接通；`projectLibraryStore.ts` 新增队列行/控制状态、优先级排序、单项暂停恢复取消、全局暂停继续取消与逐轮循环；新增 `AutoPilotQueuePanel.vue` 并接入 `ProjectLibrary.vue`，加入 `verify-product-ux.mjs` 活动页面清单。测试与文档：`autopilot::queue::tests` 3 项、`tests/b08_h03.rs::s3_1_autopilot_queue_advances_two_isolated_projects_and_keeps_pause_scoped`、`tests/store/s3-multi-book-queue.test.ts` 6 项；接口边界文档补充多书队列边界。无新表/迁移/Engine/错误码。
- **2026-12-28 S3-5 只读运行报告与本地任务/模型网关边界**：新增 `src-tauri/src/repositories/work_report.rs`（`WORK_RUN_REPORT_SCHEMA="work-run-report.r1"`、`source="LOCAL_READ_ONLY_PROJECTION"`、`work_run_report`）并从既有表只读投影 summary/chapters/qualityTrend/autopilot/manualInterventions（章节、调用、费用与 token、正式回执与首次过闸、人味/质量趋势、失败分类/自愈动作/暂停、待决定与变更申请）；`export.rs` 新增 `write_work_run_report_json`（默认 `exports/work-run-report.json`，`.writing` 临时文件原子 rename）；`commands.rs` 新增 `query_work_run_report_impl`/`export_work_run_report_impl` 并注册两个 Tauri 命令。前端：`application/contracts.ts` 增加运行报告类型与 `queryWorkRunReport`/`exportWorkRunReport`，`frontendPort.ts`/`demoPort.ts`/`projectStore.ts` 接通，`ProductionCenter.vue` 增加 `[data-work-run-report]` 面板（总览/趋势/失败与自愈/待人工/刷新/导出）与 `[data-export-work-run-report]`；`jarvis.ts`/`ProjectAssistantDock.vue` 增加同摘要问答与写作页跳转。文档与契约：新增 `docs/architecture/LOCAL_TASK_MODEL_GATEWAY_BOUNDARY.md`、`tests/s3_work_run_report.rs`（2 项）、`tests/interface-boundary.test.mjs`；`jarvis.test.ts` 增加运行报告用例；`r2-document-ui-alignment.test.ts` 恢复区按钮统计排除运行报告面板。无新表/迁移/Engine/错误码。
- **2026-12-28 S2 离线质量能力（S2-1 人味代理对齐 + S2-4 G1/G3/G6/G7）**：①`contracts/rules/humanity-r1.json` 升版 `humanity.r2`，`humanity.rs` 新增指标 `narrationSingleSentenceShare`/`narrationAvgChars`/`oralMarkerPer1k`/`writtenParaphraseHits` 与三条查找（oralRoughnessMissing、storyboardParagraphs、writtenParaphrase），固定回放集 `src-tauri/tests/fixtures/humanity_replay/` 组成 `manifest.json`（2026-12-27 真实 6 章 + golden3 三章 + 合成正控，共 9 真实失败样本与 1 正控），`tests/humanity_replay.rs` 断言已知未达标全为 attention/risk 且稳定复现、正控通过并排在最前；p106 第 26 章 v5 正文未落盘，仅保留元数据说明，不伪造样本。②`repositories/ops.rs::extend_continuation_input` 新增结构化 `priorNarrativeBrief`，`recentCommittedProse` 从每章末尾 2500 字改为最多 600 字摘录并在 `production.rs` 白名单透传；`copies_prior_chapter` 统一规范化换行与排版后比较，保留整章复制兜底。③`chapter-plan-r2.schema.json` 的 `craft.landmarks` 增加必填 `newConsequence`，`planning.rs` 规范化保留并删除缺项，`craft_plan.rs` 形态校验拦截缺后果/缺动作，`provider.rs` 计划与写手提示要求按场交付后果+落地动作与文风/人名约束；生成契约已重生成。④`chapter_craft.rs` 新增 `placeholder_name_hits/findings`、`plan_placeholder_name_problems`（接入 `craft_plan::plan_problems`）与 `paragraph_style_findings`，并入 `text_integrity_findings` 走先改写、仍在则 `B08_TEXT_INTEGRITY` 扣章；`provider.rs` 写手提示禁止占位人名与全分镜体。测试：`humanity_replay` 1 项；lib 新增 `s2_g6_*`/`s2_g7_*` 与 `batch74_craft_plan_problems` 断言；更新计划/写作夹具与提示预算。无新表/迁移/Engine/错误码。
- **2026-12-28 S2-4 G2 作者纠正范围复核**：`repositories/work_memory.rs::subject_known` canon 实体查询改为 `canonical_name=?` 精确匹配，去掉反向/双向 `LIKE`；事件与 StoryBible 文本匹配要求 subject ≥2 字，单字仅接受 `canon_entities` 精确名或 StoryBible JSON 字符串值精确相等（新增 `json_has_exact_string`）。`wm2_owner_corrections.rs` 新增 `s2_g2_object_corrections_follow_the_plan_and_revoked_rules_leave_every_input` 与 `s2_g2_near_name_or_single_character_subject_fragments_are_refused`。无新表/错误码。
- **2026-12-30 去 AI 味五点修复（离线）**：`chapter_craft.rs::guidance` 增加 `enforcement`（MANDATORY/selfCheck/runtimeAudit/checkpoints），新增 `audit_skills(guidance, body)` 将 S27/S32 等技能映射为机械检查点并复用 `humanity.evaluate` 结果，输出每技能 status/checks/failedCodes/findings；`rhythm_notes` 移除 `shortParagraphPct` 下限提示。`humanity-r1.json` 升 `humanity.r4`，`humanity.rs` 新增 `shortSentenceShare`/`longSentenceShare`/`sentenceOpenerTopShare`/`adjacentSentenceChange`/`charBigramEntropy`/`fourGramRepeatShare` 指标与 `metrics.aiTrace` 分组，新增 `humanity_jagged_short_sentences`/`humanity_sentence_pattern_reuse`/`humanity_phrase_loop` 检查。`provider.rs` 删除强制碎短句约束、加入 `[SKILL ENFORCEMENT]` 自检与 `craftGuidance` 强制措辞（render/rewrite/adjust，render 预算仍 ≤11400 字符）。`production.rs` 保留 `render_guidance`、渲染后审计并把失败原文并入有界定向改写、写入 `craft_skills.skillAudit`，`ADJUST_CHAPTER_LENGTH` 与 continuity-leftover `REWRITE_PASSAGES` 透传 `craftGuidance`，ADJUST 白名单放行 `craftGuidance`/`humanityAnchor`。测试：`humanity::tests::ai_trace_proxies_record_metrics_and_flag_all_clipped_sentences`、`chapter_craft::tests::skills_are_mandatory_and_the_post_render_audit_checks_each_selected_method`、`model_output::write05` 增补断言；回放清单同步 `humanity.r4`。
- **2026-12-30 10 章重跑收尾（离线修复）**：`chapter_quality.rs` 人味代理在 strict/balanced 下均只记录（`advisory=true`/`RECORD_ONLY`，仍触发一次定向改写）；`chapter_craft.rs` 新增 `repair_text_integrity`（段末多余/缺失引号、连续重复段、结尾悬空引号确定性修复）；`production.rs` 候选评分前调用该修复，`held_candidate_payload` 读回扣章候选并分别生成质量/完整性/硬事实 `outputFeedback`；`autopilot/policy.rs` 把 `B08_TEXT_INTEGRITY`/`B08_BODY_INTEGRITY` 纳入 `FAILURE_AUTO_REGENERATE`；`tests/real_provider_three_chapters.rs` 事实可回读判定允许审计 `canonCandidates=0` 且事实表为空的一致情形，真人 10 章验收脚本重跑通过。
- **2026-12-30 审查缺陷 C1-C4 修复（离线）**：`chapter_craft.rs` 新增 `subjectless_narrative_findings(body,names)`（动作动词开头且首从句无人名/代词的叙述句）并升级 `repeated_sentence_span` 为同章 ≥20 字完整句相邻句位二连即阻断（≤20 字整句引号对白 refrain 与隔句重复除外，20 字以上三连仍阻断）；`audit_skills` 所有所选技能均有非空检查点并删除空审计分支。`production.rs` 在 `leadingFindings` 加入无主句、ADJUST 扩写同时检查无主句与整句重复、全部改写守卫拒绝新增无主句与重复句、候选 `textIntegrity` 增无主句（`B08_TEXT_INTEGRITY`）、候选入口新增最终字数硬断言 `B08_RENDER_LENGTH_OUT_OF_RANGE`、`skillAudit.stages` 审计 render/lengthAdjustment/rewrite/humanityRewrite 全部实际下发指引。`provider.rs` 删去诱导省略主语的“unmarked dialogue”措辞、改写/扩写明确必须保留主语且不得复用整句；`humanity.rs` 两条改写建议去掉“不要先点人名”的诱导并在 `style_anchor` 增主语与段末不解释规则；render 提示恢复短句口语+至少三分之一对白并维持 ≤11400 字符预算。
- **2026-12-29 第 5 章质量门校准与重试反馈**：`chapter_quality.rs` 的 `ending_hook_signal` 仅高置信叙述性总结/顿悟句判 weak，具体动作/物件/声音结尾 moderate（基线 60），`QualityReport` 增加 `style_notes`/`with_style_notes`，`DimensionRule` 增加 `blocking`（风格维度合同 `blocking=false`，不参与 floor 与扣章，finding 为 `advisory=true`/`RECORD_ONLY`），人味代理在 strict/balanced 下都只记录（`advisory=true`/`RECORD_ONLY`）并触发一次有界定向改写、不再扣章；`chapter_craft.rs::rhythm_notes` 补齐全部 8 项风格卡目标并写 `observations.styleNotes`；`humanity.rs` 合同升 `humanity.r3`（取消人味硬扣章）；`production.rs` 在 `retryOfJobId` 时用 `ProductionRepository::held_quality_report` 读回上一稿报告，经 `quality_retry_feedback` 注入 `outputFeedback`（阻塞原因、弱结尾证据、风格 notes、人味 notes）；`provider.rs` `[PROSE]` 对齐 `styleCard.targets` 与 `outputFeedback`。合同 `chapter-quality-r1.json` 升 `chapter-quality.r2`、`humanity-r1.json` 升 `humanity.r3`，回放清单版本同步。无新表/迁移/Engine/错误码。
- **2026-12-28 S2-3 人味自修闭环（离线）**：`humanity.rs` 新增 `style_anchor()`（由 `humanity.r2` 生成写前硬约束）、`is_noncompliant()`/`needs_directed_rewrite(policy)`、`improves_with_rough_edges`、`protected_fact_tokens`/`preserves_fact_tokens`（专名 + 数字 token），`HumanityMetrics` 记录 `oral_marker_hits`；`production.rs` RENDER 每次注入 `humanityAnchor` 并加入 `RENDER_CHAPTER_CRAFT` 白名单，写后 strict 对 attention/risk、balanced 对 risk 触发一次有界定向改写（`REWRITE_PASSAGES` 附带锚点），替换守卫同时要求长度范围、不增重复/重复句、分数提高且口语标记与对话语气词不回退、受保护人名与数字不丢；改写记录（策略/前后分数状态/应用条数/拒绝原因/守卫名）写入 `craft_skills.humanity.rewrite` 并经 `QualityReport::with_humanity_rewrite` 写入质量报告 `humanity.rewrite`。`chapter_quality.rs` 严格策略将人味非 ok 记为 `SOFT_HUMANITY`（`quality:humanity` `blocking=true`/`HOLD`），扣章仍走 `B08_QUALITY_NOT_PASS` 与既有自动驾驶有界重试；balanced 仍只记录。`chapter_quality` 新增 `s2_3_strict_policy_gates_humanity_and_balanced_keeps_it_advisory`，`tests/humanity_repair.rs` 覆盖非达标样本定向改写改善且事实/长度/专名保持、改数字/删专名被拒、锚点内容。无新表/迁移/Engine/错误码。

- **2026-12-30 全项目审查修复 A01–A14**。候选失败由 `DurableJobService::failed_candidate_error` 为原章重试提供终稿拒绝原因，`production::introduces_prose_defect` 比对所有新增问题。修复后的候选正文绑定 `craftSkills.skillAudit.bodyDigest`，记录最后连续性补修和代理检查范围。多书队列由 `projectLibraryStore.runQueueLoop` 在每次 IPC 间核对控制标志，预算与运行时共用月度核算；签约失效会刷新清单就绪状态。同步修复回执换版后的记忆投影、字符预算、修订链、全书调用报告、批次清单和作品库计数。

- **LIVE-CH01 第 1 章真模整改**。生产审读预留一次 `humanityRewrite`，可选审读和重复修补保留该位，普通改写按剩余额度决定是否可重发。定向人味改写只走一次正式模型调用。`chapter_craft::elapsed_deadline_countdown` 提供「次日离十二点还剩」和「深夜两点距离午夜截止还有」的原文证据，由渲染与改写提示处理。
- **LIVE-CH01-03**。`humanity::evaluate` 为人声问题选择有发话证据的原文。定向 `REWRITE_PASSAGES` 接收 `humanityEditBudget`，`production::scoped_humanity_edits` 只把与问题原文对应的编辑交给原有字数、正文和事实守卫。

- **2026-12-31 编辑守卫可观测性（离线）**。`production.rs` 的 `FittedEdits` 增加逐条结果 `decisions: Vec<Value>`；新增 `apply_edits_that_fit_result`（原 `apply_edits_that_fit` 保持原签名与原行为，内部转调结果版）与 `apply_unique_edits_observed`（原 `apply_unique_edits` 行为不变），每条候选编辑记录 `{index, accepted, reason}`，原因码含 `FITS_LENGTH`、`REPEATED_CHARS`、`DUPLICATE_IN_CHAPTER`、`PROSE_DEFECT`、`SCORE_ROUGHNESS`、`SKILL_AUDIT`、`FACT_TOKENS` 等；人味定向改写回执写入 `craftSkills.humanity.rewrite.editDecisions`。不改任何闸门、采纳条件或重试次数，只补证据。
- **2026-12-31 人味定向改写守卫口径（逐条不劣化，LIVE-CH01-06，离线）**。`humanity.rs` 新增 `HumanityReport::does_not_worsen`（分数不降、问题码不新增）与 `does_not_worsen_with_rough_edges`（再要求口语标记与对话语气词不回退），保留原 `improves_over`/`improves_with_rough_edges` 供历史回放与测试；`production.rs` 人味定向改写守卫改调新谓词，`SCORE_ROUGHNESS` 原因码与既有守卫串不变，`contracts/rules/humanity-r1.json` 阈值与版本不变。新增 `tests/humanity_guard_replay.rs` 6 项与夹具 `tests/fixtures/humanity_guard/`（v4/v5 与 BASE/A/C 复核时正文及真实回复），回归 v4 e1 等对白改写不再被整章同分吞掉，字数/事实/改数字/抹平口语仍被拒。
- **2026-12-31 修订输入系统编译验收（revisionDraft.acceptance，LIVE-CH01-07，离线）**。新增纯函数模块 `src-tauri/src/revision_acceptance.rs`：`compile_acceptance(instruction, old_body, plan, names, length_range, aim_chars)` 编译 `mustReplaceOldText`、`mustNotRetainOldText`、`perScene`、`globalRequirements`、`mustKeepFacts`（复用 `humanity::protected_fact_tokens`）、`targetLength`、`priority`、`checkBeforeReturn`；`production.rs::revision_render_input` 在修订输入写入 `revisionDraft.acceptance`，调用来自 `story_phrases` 的受保护名与 `length_range.to_json()/aim()`；不改 `ownerCorrections`、`chapterPlan`、白名单（`revisionDraft` 已允许）、提示词预算、表、账本、闸门或调用次数。模块内含 4 项单测（含用 `tests/fixtures/revision_acceptance/c-arm-input.json` C 臂真实日志输入回放并逐字段对比其验收 JSON），`production.rs` 新增接线单测 `revision_render_payload_carries_compiled_acceptance_without_touching_the_base`。
- **2026-12-31 修订路径真模复跑与 C 臂朱雀检测（无代码改动）**。用当前源码重建临时 driver（已删 bin），隔离副本 v5 快照跑默认 BASE 修订路径：16 次/94,319 tokens/¥0.16，`calls.jsonl` 全部 `variant=BASE`、`transformedChars==originalChars`；首条 RENDER 输入含产品自动生成的 `revisionDraft.acceptance`（4/4/3-0-1/0/15/1800–2200），终稿质量 76 PASS、1,948 字符、旧句 4 处全替换、事实零缺失、人味 48→48、3 条候选全采纳。与 C 臂 acceptance 仅 `perScene[].people` 少 `gender`/`voice`（`chapterPlan` 中仍有）。C 臂正文朱雀官方页面（已登录）自动提交：人工 0%/疑似 AI 85.87%/AI 特征 14.13%（按朱雀前端映射 `labels_ratio["1"]`=AI 特征/粉红、`["2"]`=疑似 AI/米色；补充 11 更正），判“未发现明显的人工创作特征”。
- **2026-12-31 验收章纲对齐与写前风格锚点一致性（LIVE-CH01-08，离线）**。`production.rs` 修订分支改为在 `extend_render_input` 之后取 `render_input["chapterPlan"]`（缺失回退 `plan_payload`）编译 `revisionDraft.acceptance`，使 `perScene[].people` 与写手输入一样带 `gender`/`voice`；接线单测断言人物字段保留。`humanity.rs::style_anchor()` 删除与风格卡上限 25 冲突的“平均段长≥25”无条件下限，改为按 `styleCard.targets.avgParagraphChars` 区间执行，并把 8 个 target 键名写进硬规则（冲突取更严区间）；新增单测 `style_anchor_defers_paragraph_length_to_the_style_card`。不改 RENDER 提示词预算、白名单、评分、闸门或调用次数。离线回归：lib 766、`craft_v3_writing` 47、`humanity_repair` 3、`write01_revision_decision` 5、`humanity_guard_replay` 6 全通过；本批 0 次真模。随后负责人批准真模复跑：临时重建 driver（验证后删除），隔离副本 v5 快照产品默认 BASE 修订 14 次/86,118 tokens/¥0.14；首条 RENDER 的 `acceptance` 与 C 臂 `expectedAcceptance` 逐字段一致、`humanityAnchor` 含新规则；终稿质量 82 PASS、风格未达成 3 项（段长 55.1/感叹 2.1‰/省略 1.1‰）、1,938 字符、旧句 4 处全替换、事实零缺失、人味 33→48（2 条采纳 1 条）；朱雀人工 0%/疑似 AI 70.23%/AI 特征 29.77%（上一版产品默认终稿 0%/28.23%/71.77%，AI 降 42.00pp；补充 11 更正切片映射）。
- **2026-12-31 修订输入保留场景级旧稿（B 重设计，LIVE-CH01-09，离线，待真模验收）**。`revision_acceptance.rs` 新增 `compile_scene_drafts(old_body, plan) -> Option<Vec<Value>>`：按场景 place/people/events/conflict/readerQuestion 的语义二字组（跨场唯一 3、共享 1）打分，保序 DP 切分连续非空段，目标长度为 `estimatedCharacters` 按旧稿字数缩放（缺失等分），长度偏差惩罚 0.05，输出每场 `scene/place/people/targetCharacters/events/oldDraft/oldChars`；无场景或段落不足返回 `None`。`production.rs::revision_render_payload` 有分场时以 `sceneDrafts` + `sceneDraftRule` + `previousBodyOmitted` 替代整段 `previousBody`，否则回退 `previousBody`；`acceptance` 仍由完整旧稿编译。真实 fixture 旧稿 27 段切为 607/497/794 字三场（首句/尾句语义正确，全量按序保留）；测试 lib 769、`craft_v3_writing` 47、`humanity_repair` 3、`write01_revision_decision` 5、`humanity_guard_replay` 6 全通过；未调用真实模型。**真模验证与回滚**：当前源码 B2 默认路径在隔离 v5 快照 13 次/81,353 tokens/¥0.13，长度 1,870 字/三场齐全/质量 82 PASS/风格未达成 3/人味 48→48，但 4 处必换旧句仅替换 3 处且朱雀 AI 72.41%（较锚点 previousBody 29.77% 升 42.64pp；补充 11 更正锚点切片映射）；按负责人决定 `revision_render_payload` 已回退默认发送 `previousBody`，`compile_scene_drafts`/sceneDrafts 代码与测试保留待后续加替换校验后再启用；回退后全量回归 lib 769 等全部通过。
- **2026-12-31 必换旧句硬校验与 sceneDrafts 重启验证（LIVE-CH01-10，已验证，未 commit/push）**。`revision_acceptance.rs` 新增 `mandatory_old_quotes`（`mustReplaceOldText[].quote` 与 `mustNotRetainOldText` trim/去重/保序）、`retained_old_quotes`、`retained_old_quote_findings`（HIGH finding `code=revision_old_text_retained`，唯一句引文兜底 `unique_quote_for_finding`）与 `old_quote_gate_error`；`production.rs` 在 render 的 `leading_findings` 注入残留旧句 finding 进入主 `REWRITE_PASSAGES`，所有改写结束后、`Ok(RenderStageOutput{...})` 前执行硬闸门，残留返回 `B08_REVISION_OLD_TEXT_RETAINED: 修订必换旧句仍原样保留 N 处：...`，对 previousBody 与 sceneDrafts 均生效。为验证 sceneDrafts，`revision_render_payload` 重新默认发送 `sceneDrafts`/`sceneDraftRule`/`previousBodyOmitted`（无法分场回退 `previousBody`）。离线：新增 2 项校验单测与更新 2 项 production 接线单测（fixture 旧稿 4 处全残留触发 4 findings+gate error；替换后 0；唯一句引文；sceneDrafts 无 previousBody 且 acceptance 与夹具一致）；全量回归 `cargo test --lib` **771**、`craft_v3_writing` **47**、`humanity_repair` **3**、`write01_revision_decision` **5**、`humanity_guard_replay` **6** 全部通过；真模（隔离 v5 快照，负责人批准）三次共 29 次调用/181,896 tokens/¥0.29：前两次 `b2-guard`/`b2-guard2` 被既有候选 `B08_TEXT_INTEGRITY` 的 `storyboard_paragraphs` 拦截（`b2-guard2` call 5 实际注入 `revision_old_text_retained` 且主改写清掉旧句）；第三次 `b2-guard3` 成功（`job:4e59cd0480e772bec31c7765`，11 次/73,606 tokens/¥0.11）：终稿 `art:801541281347a5fd98e0d74c` v1，1,856 字符（1808 词），质量 82 PASS，风格未达成 3 项（平均 72.3 字/感叹 2.2‰/省略 2.2‰），旧句 4/4 全替换，人味 33→33 risk（1/4 采纳），`keyFactsMissing=["十二点"]`；首条 RENDER 输入有 sceneDrafts 3 场 607/497/794、无 previousBody；朱雀人工 0%/疑似 AI 71.55%/AI 特征 28.45%（对比锚点 previousBody 0%/70.23%/29.77%，AI 降 1.32pp；对比无校验 B2 0%/27.59%/72.41%，AI 降 43.96pp）。遗留：2/3 作业分镜体候选闸门失败、成功稿漏 1 事实 token，sceneDrafts 默认去留待负责人决定。

### LIVE-CH01-11 至 14 当前接线

- `revision_acceptance::revision_quotes` 区分替换与保留。作者明确必换旧句仍在时，`production::run_render_stage` 返回 `B08_REVISION_OLD_TEXT_RETAINED`。明确关键事实仍掉落返回 `B08_REVISION_KEY_FACT_MISSING`。
- 修订绑定和拒绝反馈经 `DurableJobService` 保存到本章 job 的事件。`bound_retry_revision` 据此重用原章及基线。错误 `B08_REVISION_RETRY_MISMATCH` 和 `B08_REVISION_RETRY_BASE_REQUIRED` 是重试失配与旧任务缺证据的反馈。
- 主改写复用 `chapter_craft::paragraph_style_findings` 的分镜判定做不劣化采纳。关键事实的首稿与终稿证据进入 `craftSkills.revisionCriticalFacts`。
- `zhuque_result_record` 经正式项目命令登记朱雀结果。`repositories/zhuque.rs` 校验正文身份，`ui_projection::chapter_version_detail` 和稿件页版本窗显示当前结果及失效状态。

### 2026-12-31 全项目只读审查（仅文档补录，无代码改动）

- 地图复核：后端 83 个 `.rs`（顶层 39）、前端 84 个 `.ts/.vue`（41 `.vue`）、测试 103（顶层 87）、`scripts/` 143、迁移 0001–0021（0015/0016 索引迁移、0021 删 19 张预留表）、能力 31、命令前端 68 / 合同 70 / Tauri 注册 65；补录上文缺失文件与章节，`CODE_MAP_DETAILED.md` 同步。
- 正文反复被扣/质量偏低的已核实原因（证据见各源码行）：①质量分四维归一后总分下界 ≈76.9，`OVERALL_BELOW_PASS` 不可达（`chapter_quality.rs` + `production.rs` 仅收 HIGH，重复类规则均 MEDIUM）；②strict 时间线倒退把「深夜→凌晨/清晨」及对白里的明早判成倒退（`chapter_quality.rs:251-319,595-606`）；③弱结尾钩子只看末段 8 个总结词（`chapter_quality.rs:168,198-234`）；④无主句/分镜体/占位名仍按 HIGH 拦章（`chapter_craft.rs:2408-2470,4866-5123`），与人味锚点鼓励的残句/短句冲突；⑤写手提示要求原样使用 `craft.landmarks.action`，规则却把计划原句判为 `summary_where_scene_needed` HIGH（`chapter_craft.rs:931-941`）。另：风格卡合同 `blocking=false` 但仍按 15 权重进总分；CHECK/CONFIRM 失败会把已报重演降级为提醒放行（`production.rs:6982,8896-8913,9622-9628`）；修订晚确认会按旧快照回退后续章正史（`production.rs:3741-3748` + `commit/deltas.rs:158-169,390-410`）；`canon_relations` 永不 supersede；待确认/丢弃 bundle 仍写 evidence/主事件。
- 朱雀不过的已核实原因：人味代理分只反映禁用词表与少量句长指标（`humanity.r4`），15 项评分不使用 `aiTrace` 熵/相邻句变化；改写量仅约 5%（最多 8 条→前 6 条→每条引文 1 处编辑，`production.rs:6476`、`humanity.rs:1108-1115`）；提示词/锚点强制显式主语、每千字 8 个语气词与「至少三分之一快短对白」，同时排版清洗折叠重复感叹号、自动切长段（`chapter_craft.rs:579-609,710`）；默认走 deepseek-v4.1-flash、RENDER 温度 0.8；CRAFT v3 章跳过 `REVIEW_CHAPTER` 且 `humanityNotes` 分支未接线（`production.rs:5676,6501-6514`）。
- 架构/需求落地现状：Goal Contract、Volume Route、State Digest/PLAN_STALE、Plan–Reality 已实现；Planning Compiler/Continuity Gate/Task Scope Gate/Future Reservation Gate 部分落地（`activeTaskRefs` 被覆盖为编译范围、`reservationRefs` 被系统覆盖、提交侧仅信审计自报）；3 次调用预算未实现（`CHAPTER_RUN_ALLOWANCE=16`，真机约 16 次/章）；`book_direction` 阶段驱动与任务路线两套规划并存。
- 自动化/前端：`PLAN_STALE` 被写成 `BLOCKED + runState=PAUSED`，`autopilot/flow.rs` 与 `queue.rs` 误判为「作者暂停/取消」，自动重编分支不可达且队列永久剔除该书；取消后 `retryOfJobId` 重试被 `RetryJobInvalid` 拒；`run_autopilot_queue` 等 4 个命令不在命令合同枚举内。
- 结论：本轮不改代码；上述问题需负责人确定修复批次后按 `AGENTS.md` 登记 `REPAIR_PLAN.md` 再改。

### 2026-12-31 RV 第一批变更（RV-12 / RV-01 / RV-02 / RV-03 / RV-05，无新表/Engine）

- 质量口径与合同：`chapter_quality::is_repetition_code` 公开并补重复类码；总分只计 `chapter-quality-r1.json` 中 `blocking=true` 的维度（`style` 不入总分）；`chapter_quality::timeline_signal` 改 24 小时刻度、跨夜/对白忽略与过渡词补全；`ending_hook_signal` 仅最后一句纯总结判 weak 并给出 `suggestion`；`production.rs::final_finding_codes` 收 HIGH 与非 LOW 重复类 MEDIUM。
- 文本规则与提示词：`chapter_craft.rs` 无主句按上下文（`subjectless_sentence_entries`）跳过引号内对白、明确主语/对白后允许 3 句连续省略；`text_integrity_findings` 不再包含 `paragraph_style_findings`（仅改写线索）；`collect_plan_craft_strings` 排除 `craft.landmarks[].action/newConsequence`；`provider.rs` RENDER/PLAN 提示词改为语义交付 landmark 并允许单句段（预算 11600 字符内）；`same_completed_outcome` 对 `current.contains(prior)` 要求新增 telling pairs < 3。
- 连续性生产闸门：`production.rs` 在渲染阶段记录 `continuity_unverified`（非预算 CHECK/CONFIRM 失败或未确认项），候选阶段 HOLD 并写 `continuityReview.unverified=true`/`errors`；`repositories/production.rs::hold_continuity_candidate` 接受模型失败造成的 `FAILED` 任务并转为 `BLOCKED`。预算错误在 CHECK/CONFIRM 继续上抛。
- 验证：`cargo test --lib` 779 项通过；相关离线集成（b08_h03、qc1_continuity、rp1_repetition、craft_v3_*、humanity_*、write01、b10_*、s3_work_run_report、b14、b01、commit、m0a、fx17）通过；详情见 `REPAIR_PLAN.md` 第一批执行记录。

### 2027-01-01 RV 第二批变更（RV-04 / RV-06 / RV-07 / RV-08 / RV-09，无新表/Engine）

- 数据一致性（RV-04）：`commit/deltas.rs` 按 `chapters.chapter_no` 做章节时序合并；显式 supersede 只关闭 `valid_from<=当前章`，单值/重复事实若有更晚 current 则新晚确认事实自身标为被更晚事实 superseded；关系更新关闭旧 current 并做同样时序保护；`apply_state` 若已有更新章 `state_deltas` 则不回退；新增 `chapter_ordinal`。`commit/mod.rs` 在有 PENDING 修订事实决定时跳过 `materialize_b08_evidence`，替换旧 final 时清理该章旧 `canon_evidence`/`canon_events`，evidence/事件写入改幂等 upsert；新增 `materialize_confirmed_revision_evidence`，`production.rs::confirm_chapter_revision` 确认修订时在同一事务补写最终证据与主事件；新增只读 `diagnose_canon_temporal_anomalies`（不自动改库）。`production.rs` 重试指向 CANCELLED job 时清空 `retryOfJobId`，任务状态读取收归 `repositories/production.rs::job_status`（不在生产模块直写 SQL）。
- 自动化与合同/UI（RV-06/07）：PLAN_STALE 运行时写 `run_state='BLOCKED'`/`block_reason='PLAN_STALE'`，`autopilot/flow.rs`、`kernel.rs`、`queue.rs` 区分系统阻断与作者暂停/取消，允许重新编译且不永久剔除作品；`queue.rs` 透出 `errorCode`；重试上限按连续失败计并在成功提交后重置；`repositories/work_report.rs` 失败+stop 去重、pending 排除过期修订决定，逐章 calls/cost 纳入 `job_id IS NULL` 但 ContextManifest 归属本章的独立章纲调用；`ui_projection.rs` 决策项统一带 `payload.chapterId`；前端 CANCELLED 后继续不传 `retryOfJobId`，`ProductionCenter.vue` 仅在有 `heldReview.jobId` 时回传，失败分类空态改“暂无失败分类记录”，`contracts.ts`/labels/`RuntimeBanner.vue` 补 `PLAN_STALE`。命令合同增补 `run_autopilot_queue`、`export_submission_batch`、`query_work_run_report`、`export_work_run_report`（70→74）并重生成 TS/Rust 生成物；`autopilot/policy.rs` 自动确认排除“本章目标”类提醒并要求命中当前章。
- 人味代理与改写覆盖（RV-08/09）：`contracts/rules/humanity-r1.json` 升 `humanity.r5`：删除 `oralMarkerPer1kMin`，新增 `oralDialogueParagraphShareMin=0.4`、`adjacentSentenceChangeMin=1.0`、`charBigramEntropyMax=10.35` 及对应扣分（6/4）；`humanity.rs` 新增对白段口语分布、`humanity_adjacent_sentence_change` 与 `humanity_bigram_entropy_high`，`aiTrace` 参与扣分与改写触发但不扣章；`style_anchor` 去掉强制显式主语与每千字 8 语气词配额，保留低密度对白口气建议；新增 `evaluate_passage`（取消整章最小字数门槛用于段落局部评分）、`expand_quote_to_paragraph`（唯一段落且≤600 字才扩展）、`paragraph_edit_does_not_worsen`（只比较被改段落均分）；`chapter_craft.rs` 保留 `！！`/`？？` 等标点毛边，`BROKEN_PARAGRAPH_CHARS` 120→220 并改为句段贪心合并（单段仍≤300 字），`normalize_typography` 仅折叠重复 `。，；：`；`production.rs` 人味定向改写与普通改写输入均把 finding 引文扩展为段落，首次/第二轮输入接线 `humanityNotes`，第一轮有采纳且预算允许时允许第二轮定向改写，采纳同时需整章与段落级不劣化；CRAFT v3 的 `REVIEW_CHAPTER` 按 `CRAFT_V3_DESIGN.md §4.4` 与既有回归保持跳过（未启用）。
- 验证：`cargo test --lib` 790 项通过；`b08_h03` 194、`craft_v3_contracts` 4、`rv04_data_consistency` 4、`rv08_humanity` 5、`humanity_replay` 1、`humanity_repair` 3、`humanity_guard_replay` 6；其余离线集成与前端/架构/合同校验见 `REPAIR_PLAN.md` 第二批执行记录。未调用真实模型/朱雀，未 commit/push。

### 2027-01-01 RV 第三批变更（RV-10 / RV-11，无新表/Engine）

- 模型策略（RV-10）：`repositories/provider.rs` 清洗并持久化全局 `qualityMode`（默认关闭）；`production.rs` 新增 `QualityModeConfig`/`quality_mode_config`，`ResolvedProviderProfile.temperature`，`ConfiguredProductionGateway` 仅对 `render`（写正文/改写）覆盖质量模型与温度，新增 `quality_chapter_cost_limit_cents`/`quality_budget_fallback_profile`/`quality_failure_fallback_profile`；`DurableModelRunner::budget_actual_cost_cents` 汇总本章 `model_cost_ledger` ACTUAL 费用，达上限回退基础模型；`Timeout`/`Unavailable` 且允许回退时以 `follow_up_spec(":quality-fallback")` 新运行记录回退基础模型。`provider.rs` 新增 `request_payload_with_temperature`/`OpenAiCompatibleProvider::invoke_with_temperature`（Xiaomi 仍强制 1.0）；`contracts.ts` `QualityModeSettings`、`SettingsPage.vue` 全局配置区（`data-quality-mode`）。预算上限与 `CHAPTER_RUN_ALLOWANCE=16` 未改。
- 规划权威与提交校验（RV-11）：`planning.rs::bind_planner_scope_choices` 被 `recompile_chapter_plan_owner`、`production.rs` 规划闭包与 `commands.rs` 显式范围路径复用，保留规划器 `activeTaskRefs`/`reservationRefs` 并校验硬范围子集（`B08_TASK_SCOPE_VIOLATION`/`FUTURE_RESERVATION_VIOLATION`），仅原始模型输出缺字段或上下文硬范围本身无任务权威（如 opening bootstrap）时采用硬范围默认值；`commands.rs` 非显式范围路径继续按就绪任务约束活动任务并保留预留选择；`validate_reservation_actions_with_volume_numbers` 要求场景预留已在 `reservationRefs` 声明；新增 `validate_chapter_reservation_authority` 供 `production.rs::validate_actual_extraction` 提交侧重载权威校验（`B08_RESERVATION_VIOLATION`）；提交侧新增连续性动作处置必需（`B08_THREAD_DISPOSITION_REQUIRED:<threadRef>`）与 `TASK_SATISFIED` 必交后果确定性阻断（`B08_REQUIRED_OUTCOME_UNMET:<taskId>:<观察状态|MISSING>`，`MODEL_STATED` 等仅观察）；`planned_stage_step` 校验阶段任务属于 `VolumePlan` 路线；`repositories/production.rs::CHAPTER_RUN_ALLOWANCE` 注释注明保留 16 硬上限、3 次为软目标；`book_direction::for_chapter` 保持 `VolumePlan` 路线只读投影（既有测试锁定）。前端 `productLanguage.ts` 增两条阻断文案。
- 验证：见 `REPAIR_PLAN.md` 第三批执行记录。未调用真实模型/朱雀，未 commit/push。

### 2027-01-01 RV-13 审查缺陷修复（无新表/Engine）

- 正典一致性：`commit/deltas.rs` 关系 supersede 查询按 `(subject_id, predicate, object_id)` 定向关闭，避免同主语不同对象的关系被误折叠；`commit/mod.rs` 待定修订提交时保留旧 `canon_evidence`/`canon_events`，确认修订物化前再替换，丢弃决策保持旧正典不变；`production.rs` 取消任务重试先解析已保存的 `CHAPTER_REVISION_BOUND` 再清理重试谱系（`revision_retry_source_for_job`）。
- 质量链路：`production.rs` 将 `repair_text_integrity` 前置到长度调整/修订事实/质量评分与摘要之前；`chapter_craft.rs` 占位人名要求“姓+某”后接姓名边界，排除“由于某种原因”等普通词；`chapter_quality.rs` 平坦超长结尾扣分 -10→-15 使其落入 weak；`revision_acceptance.rs` 关键事实缺失 quote 按公告/上下文相似度选句，并保存旧句上下文 `context`。
- 外围：`submission_batch.rs` 项目库查询错误上抛、不写幂等失败清单；`autopilot/queue.rs` 缺省 `requestedAt` 用服务端当前 UTC 时间；`ProjectAssistantDock.vue` 摘要异步响应校验请求序号与当前项目。
- 验证：见 `REPAIR_PLAN.md` RV-13 执行记录。未新增表/列/迁移/Engine；未调用真实模型/朱雀；未 commit/push。

### 2027-01-02 RV-14 第二轮审查缺陷修复（无新表/Engine）

- 质量链路：`chapter_craft.rs` `placeholder_name_hits` 改用普通复合词排除表（某种/某事/某人/某处等），恢复动作/状态后续字的占位拦截；`chapter_quality.rs` `ending_hook_signal` 的 summary 仅按最后一句 `closing_question`/`closing_dialogue`/`closing_action` 判定，混合对白/问句段末的纯反思总结句恢复 weak；`production.rs` 第二轮人类化改写改以第一轮实际 `humanity_rewrite_applied > 0` 为条件（`should_run_second_humanity_round`）。
- 自动化与批量：`autopilot/flow.rs` `failure_count(None)` 只统计 target 为空的连续 FAILURE，并在已提交项目级动作处重置；`autopilot/queue.rs` 作品库读取失败改为返回“自动推进队列无法读取作品库”错误；`autopilot/queue.rs::current_utc_timestamp` 提升为 crate 内共享，`submission_batch.rs` 移除 `DEFAULT_NOW` 固定日期并在缺省 requestedAt 时使用当前 UTC。
- 验证：见 `REPAIR_PLAN.md` RV-14 执行记录。未新增表/列/迁移/Engine；未调用真实模型/朱雀；未 commit/push。

### 2027-01-02 RV-15 第三次审查缺陷修复（无新表/Engine）

- 质量链路：`chapter_craft.rs::placeholder_name_hits` 增加 `ORDINARY_MOU_PREFIXES`（于/向/任/余），只有功能词姓氏且后接普通复合词首字才排除；恢复“王某日程/李某时间/赵某地位/王某人”等占位拦截，补充单测正例。
- 修订验收：`revision_acceptance.rs` 新增 `DeadlineTime` 与 `parse_deadline_minutes`，日志截止时间支持半点、分钟和零点；`criticalFacts` 写入 `hour` 与 `minute`，`critical_fact_findings` 按分钟数比较；补充半点/十五分/零点与改期回归。
- 批量导出：`submission_batch.rs` 新增 `batch_export_failure_reason`，按 `ManagerError::ProjectCommand` 错误码映射 IO/路径/锁/源变化/安全扫描/分块/范围/维护等具体提示，仅 `NO_CURRENT_FINAL_CHAPTERS` 使用缺少正式章节提示；`demoPort.ts` 同步文案，补充单测。
- 验证：见 `REPAIR_PLAN.md` RV-15 执行记录。未新增表/列/迁移/Engine；未调用真实模型/朱雀；未 commit/push。

### 2027-01-02 RV-15 后真模三章验收（无源码/表/契约变更）

- 真模验收入口：`src-tauri/tests/real_provider_three_chapters.rs::configured_provider_generates_and_reloads_three_real_chapters`（ignored；隔离 `MOHENG_REAL_APP_DATA_DIR`，`MOHENG_RUN_REAL_THREE_CHAPTERS=1`、`MOHENG_REAL_CRAFT_SETUP=1`）。
- 结果：真实配置 `qwen3.8-flash`/`qwen-plus`/`deepseek-v4.1-flash` 完成 3 章 COMMITTED v1、3 份 ProductionReceipt 质量 PASS/100、字数 1806/1829/2316，重开核对一致；`model_runs` 36 条 COMPLETED，ledger 350315 tokens；详见 `REPAIR_PLAN.md` 验收记录。
- 本次仅更新开发文档与交付证据；生产链、提示词、闸门错误码、表/列/迁移/Engine 无变化。

### 2027-01-02 RV-16 正文时间跨度算术硬事实（无新表/Engine/错误码）

- 质量链路：`chapter_craft.rs` 新增 `duration_span_mismatch` HIGH finding，由 `hard_fact_findings` 统一产出；同段两个带日期+钟点锚点与带“从…到…”等跨度提示句中的精确时长（整整/足足/正好/恰好/刚好/总计/共计/一共/总共 + 小时/分钟）比较，实际跨度相差超过 1 分钟即命中，支持半/分/整、中文数字与 11→1 月跨年。
- 拦截链路：finding 先进入主改写 `leading_findings`；改写后仍在时沿用既有 `B08_NARRATIVE_REVIEW_REQUIRED` 扣留候选与 `hardFactReview`，不新增表/列/迁移/Engine/错误码。
- 验证：真模第 3 章原句命中 75 小时 30 分钟 vs 72 小时；正确 75.5 小时、同日 3.5 小时、约数和无跨度提示句不误报；`cargo test --lib` 805、`rv04` 4、`b08_h03` 197、npm/Vitest/typecheck/verify/contracts/product-ux 全 PASS。详见 `REPAIR_PLAN.md` RV-16 执行记录；未调用真实模型复验/朱雀；未 commit/push。

### 2027-01-02 交付整改 B1/B4（20M 规模认证、长程细节召回、发布打包）

- **规模夹具**：`src-tauri/src/repositories/ops.rs` 新增 `FixtureSpec::long_book_20m`（80 卷/8000 章/100 万产物/200 万事实/600 万依赖/20 万运行/2000 万目标字）；依赖夹具生成器的 `c` 取值扩到 0..5 以覆盖 600 万依赖。`tests/b09_h04_scale.rs` 参数化为 `certify_long_book`，新增 ignored 发布级 `b09_h04_long_book_20m_scale_certification_uses_real_shared_database`（evidence `docs/development/verification/2027-01-02-b09_h04_scale_20m.json`）。
- **读者修复**：`ops::final_version_ordinal` 的 `scope_key` 判定改为 `CASE WHEN json_valid(scope_key) THEN COALESCE(json_extract(scope_key,'$.chapterId'), scope_key) ELSE scope_key END`，兼容生产 JSON 与夹具/旧数据纯章号；回归 `b09_single_chapter_reads_a_plain_scope_key_and_a_json_scope_key`。
- **召回排序**：`work_memory::recall_within` 在同档内把规划文本真正点名（≥2 组 telling pairs）的细节按重合强度提前，弱向量/单组词不改变按新顺序；新探针 `tests/b14_memory_20m.rs`（8000 章/48,002 条记忆，第 100–101 章细节在第 8001 章召回，release 873ms）。
- **发布**：release 二进制启用 `custom-protocol` 嵌入前端；手工组装 `墨衡.app`（Info.plist + icon.icns + `creative-skills/v1.2.0` + deployment-manifest，ad-hoc `codesign --deep`）并打 `墨衡_0.1.0_x86_64.dmg`（hdiutil verify + 挂载 codesign 校验 + 启动冒烟通过）。无表/迁移/Engine/错误码变更。
- **真模回归**：RV-11 规划范围绑定在真模第 5 章因模型把 `reservationRefs` 返回为对象数组而硬失败（`FUTURE_RESERVATION_VIOLATION:reservationRefs`）；`planning::normalize_chapter_plan_model_output` 归一 `activeTaskRefs`/`reservationRefs` 数组项（字符串保留、对象取 ref/reservationId/reservationRef/taskId/id、丢弃其余并去重），回归 `rv11_reference_lists_returned_as_objects_are_kept_as_strings`。
