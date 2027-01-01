# 墨衡 App 详细可维护代码地图（CODE_MAP_DETAILED）

> **快照**：2026-12-31，全项目只读审查与地图补录（无代码改动；补录 `humanity.rs`/`revision_acceptance.rs`/`submission_batch.rs`/`autopilot/*`/`repositories/zhuque.rs`，同步后端 83 个 `.rs`、前端 84 个 `.ts/.vue`（41 `.vue`）、能力白名单、测试 103 文件/129 个前端测试、历史 lib 771 项）；原：2026-12-28，审查 5 问题修复（`projectStore` 暂停/取消前重查生产中心活动任务；`autopilot/kernel.rs` 状态投影过滤常规提醒；`autopilot/flow.rs` 卷末交接返回 Continue 并识别 CANCELLED 任务停止；`jarvis.ts` 模式切换指引更新；无新表/迁移/Engine/错误码）— 原：2026-12-28 S1-B 前端自动驾驶面板/模式切换/历史动作展示
> 原快照：2026-12-23，仓库 HEAD `0293dde7e6447010759c04b553e0868bfd6e7b9f`（含 P0/P1/P2-02/P3-01/P4 未提交改动；最后维护 2026-12-28 S1-A：新增 `src-tauri/src/autopilot/` 自动驾驶后端、`autopilot_run`/`query_autopilot_status`，无表结构变化）。  
> **编制方法**：采用 `source-command-update-codemaps` 的“可导航、token-lean、带新鲜度头”原则，并按要求扩充为全仓文件索引。所有行号是本次快照值，代码变更后应更新对应行。  
> **权威关系**：[PRODUCT_REQUIREMENTS_CURRENT.md](PRODUCT_REQUIREMENTS_CURRENT.md)（需求）、[Narrative_Runtime_Architecture_Amendment_R1_FROZEN.md](../architecture/Narrative_Runtime_Architecture_Amendment_R1_FROZEN.md)（架构）、[TABLE_MAP.md](TABLE_MAP.md)（107 表）。本文件是**导航地图**，不替代四份必读文档；发现冲突先改文档/对齐再改代码。  
> **配套文件**：[REQUIREMENTS_TASK_PROGRESS.md](REQUIREMENTS_TASK_PROGRESS.md)（需求进度表）、[MODULE_FLOW_SIMULATION_20261222.md](MODULE_FLOW_SIMULATION_20261222.md)（逐模块 LLM 流程模拟）。  
> **使用方法**：当正式验收某章/某页/某回执出错，先按 §1 症状-路径表定位模块，再用 §3 生产链、§4 文件表、§5 能力表、§7 表单-命令表、§9 错误码索引缩小到具体文件与函数。不要再次全仓 grep。

## 1. 30 秒排障索引（症状 → 代码路径）

| 症状/报错 | 优先查文件 | 关键函数/位置 | 下一步 |
| --- | --- | --- | --- |
| 点击生产无反应/命令未实现 | `src/application/contracts.ts` + `src-tauri/src/commands.rs` | `COMMAND_TYPES`、`production_start`、`execute_runtime_command` | 比对前端命令名与 Rust 注册；`IPC_UNSUPPORTED` 常是 Demo 假成功掩盖 |
| 第 N 章生产被扣/额度耗尽 | `src-tauri/src/production.rs`、`src-tauri/src/repositories/production.rs` | `run_chapter_production_inner`、`CHAPTER_RUN_ALLOWANCE=16`、`execute_production_model_with_profile_recorded` | 看 `job_checkpoints` 末次 capability/错误；区分输出合同重发、字数、质量、连续性扣章 |
| 模型收到错误上下文/上下文过大 | `src-tauri/src/craft_plan.rs`、`production.rs`、`planning.rs` | `WritingContext::extend_render_input`、`provider_visible_input`、`fit_horizon_preview` | 查输入键白名单；31 个模型能力均有显式白名单，未知能力 fail-closed（只放行 `prompt` 与 `*Feedback`，2026-12-27 S0-B） |
| 模型输出形状被判错重发 | `src-tauri/src/model_output.rs`、`provider.rs` | `normalize`、`normalization_context`、`check` | 先看该能力是否在 `SPECS`，是否等价形状可规范化 |
| 章纲重规划/第 1 章压力缺失 | `src-tauri/src/planning.rs`、`craft_plan.rs`、`chapter_contract.rs` | `fit_horizon_preview`、`check_craft_plan`、`derive` | 计划形态/horizonPreview/开篇压力分别定位 |
| 字数不在区间/超长裁剪 | `src-tauri/src/chapter_length.rs`、`production.rs` | `character_count`、`cut_options`、`CUT_CHAPTER` | 查 `chapterLengthRange`、硬限制与 `ADJUST_CHAPTER_LENGTH` |
| 章节被扣：连续性/事实冲突/AI 腔 | `src-tauri/src/chapter_craft.rs`、`advisory_diagnostics.rs`、`production.rs` | `body_integrity_findings`、`hard_fact_findings`、`rule_findings`、`CONFIRM_NARRATIVE_CONTINUITY` | `chapter_quality.rs::evaluate` 与 gate 原因码 |
| 质量分/维度与文档不一致 | `src-tauri/src/chapter_quality.rs`、`production.rs` 候选阶段 `chapter_quality::evaluate` 调用（`unfulfilled: None`） | `evaluate` | 当前 `unfulfilled:None` 时省略 `plan_fulfilled`，四维归一化（r2） |
| 修订找不到/版本错/影响清单错 | `production.rs`（`ChapterRevision`）、`commit/final_gate.rs`、`repositories/ops.rs`、`repositories/export.rs` | `confirm_chapter_revision`、版本查询 | 看旧决定过期与当前正式版本绑定 |
| 待决定项不消失/重复 | `repositories/production.rs`、`repositories/ui_projection.rs`、`DecisionInbox.vue` | `pending_decision_count`、`decisions` | 查 `DRAFT_ACCEPTED`/`RESOLVED`/`OUTDATED_REVISION_DECISION` |
| 换卷/关卷/完结失败 | `src-tauri/src/volume_lifecycle.rs`、`book_direction.rs`、`endgame.rs`、`repositories/volume_lifecycle.rs`、`repositories/endgame.rs` | `close_volume`、`handoff`、`evaluate_completion` | 对齐正式路线、退出记录、六项检查与作者确认 |
| 工作记忆漏召回/召回错人 | `src-tauri/src/work_memory.rs`、`repositories/work_memory.rs`、`craft_plan.rs` | `recall_within`、`established`、`worn`、`extend_planning_input` | 检查 40 条/6000 字、写腻过滤、人名精确匹配 |
| 签约/总纲顺序错误 | `src-tauri/src/signing.rs`、`book_direction.rs`、`commands.rs` | `execute_opening_evaluation`、`require_current_signing_for_long_form_if_present` | 必须签约 pass + 平台确认才允许正式总纲/长篇 |
| 助手答复没依据/串作品 | `assistant_answer.rs`、`assistant_intent.rs`、`ProjectAssistantDock.vue` | `checked_plan`、`grounded_answer`、`supportSession` | 查询必须来自当前作品注册查询；切换作品清会话 |
| 图谱/历史页变更失败 | `CanonGraph.vue`、`change_retcon.rs`、`HistoryCenter.vue`、`b12RetconFlow.ts` | `execute`、`validate_request` | 图谱页修订入口已于 2026-12-22 P0-01 改为真实 `change_request_create` 字段 + `impact_preflight` 进历史中心 |
| 备份恢复/维护态/重开异常 | `src-tauri/src/project_db/mod.rs`、`connection.rs`、`backupRestore.ts` | `ProjectManager`、`migrate_project`、恢复替换 | 备份散列/项目身份/临时过程识别 |
| 项目打不开/迁移失败 | `src-tauri/src/project_db/connection.rs`、`catalog/mod.rs` | `project_needs_migration`、`open_connection`、`migrate_catalog` | 查 `src-tauri/migrations` 与 catalog |
| 模型调用计费/预算异常 | `model_cost.rs`、`provider.rs`、`repositories/runtime.rs` | 预算预占/结算、`request_payload` | 作品月度保护 + 单章额度；`MODEL_*` 错误码 |

## 2. 总体分层与模块积木

```
Vue 页面(21) ──> Pinia store(projectStore/projectLibraryStore)
      │                │
      └─ presentation/flows ──> FrontendPort(Tauri) / runtimePort(E2E) / demoPort(内存夹具)
                                   │ invoke(command)
                                   ▼
src-tauri/src/commands.rs  (统一命令分发 execute_command / execute_command_impl / handler)
   ├─ project_entry / project_entry_semantic / market_source     立项、市场、方向
   ├─ craft_setup / style_card / signing / book_direction         设定、风格、开篇签约、书/卷方向
   ├─ planning / craft_plan / chapter_contract / chapter_length   卷路线、章纲、合同、字数
   ├─ production / chapter_craft / chapter_quality / model_output 章节生产编排、规则、质量、输出合同
   │     └─ provider(31 能力提示词、传输、凭据) + skills_v2(内嵌v2技能)
   ├─ creative_skills(v1.2.0技能包) / skill_deployment             B10/签约/助手技能方法
   ├─ commit/{mod,final_gate,deltas}                              提交包、终审、增量落库
   ├─ narrative / work_memory / change_retcon / repair            线程责任、记忆、变更/Retcon、修复授权
   ├─ health / endgame / export / gate_policy / canon_semantics   健康、完结、导出、闸门策略、语义规则
   ├─ assistant_answer / assistant_intent                         项目助手有限查询与逐句核对
   └─ repositories/* ──> project_db/* ──> 每作品独立 SQLite（107 表，见 TABLE_MAP）
```

**权威链**：需求/架构冻结文档 → 正式规则/合同（`contracts/`）→ 领域 owner（上列模块）→ `commit` + `generated/contracts` 校验 → `repositories/*` SQL；派生投影可重建，不能成为第二权威。模型只产出候选/审读，不直接写权威表。

**三条重要边界**：
1. `provider.rs` 只负责提示词/请求/凭据/错误分类；模型输出规范在 `model_output.rs`，领域校验在各自 owner。
2. `repositories/*` 主要放 SQL 与有界只读投影；关键 owner 文件（如 `production.rs`、`planning.rs`）负责规则与提交组装，不把规则写进 SQL。
3. 前端 `demoPort.ts` 的 default 分支会把未知命令伪装成成功；只在浏览器演示用，排查正式链路必须以 Tauri 后端为准。

## 3. 端到端创作链（入口 → 领域 → 产物）

| 阶段 | 前端入口/命令 | 后端 owner | 正式产物/状态 | 关键闸门与配置 |
| --- | --- | --- | --- | --- |
| 0 启动/作品库 | `/projects`，全命令经 `frontendPort.ts` | `commands.rs`、`catalog/mod.rs`、`project_db/mod.rs` | catalog、项目目录、每作品 DB | 初始化和迁移；Demo 分支；M0A 检查 |
| 1 新建/市场 | `CreationLaunch.vue` → `project_create_from_idea` / `project_create_from_market`、`market_refresh`、`market_opportunity_select` | `project_entry.rs`、`market_source.rs`、`project_entry_semantic.rs` | 项目条目、来源快照、机会选择回执 | 官方公开样本/手工资料必须完整可用；未知来源不提交 |
| 2 故事方向 | `PitchReview.vue` → `story_directions_generate`、`pitch_select`、`pitch_regenerate` | `commands.rs::story_directions*`、`provider.rs::GENERATE_STORY_DIRECTIONS` | 三份候选、正式 pitch 选择 | 旧代候选拒绝；确认后清除旧选择 |
| 3 故事设定/底稿/风格 | `StorySetup.vue` → `story_setup_save`；`CraftSetup.vue` → `story_bible_generate/confirm`、`style_card_generate/confirm`、`style_sample_save` | `craft_setup.rs`、`style_card.rs`、`repositories/craft.rs`、`provider.rs::GENERATE_STORY_BIBLE` | 故事合同、确认版故事底稿、风格卡、本地范文 | 未确认底稿用派生上下文 `derived:true`；确认后以确认版为准 |
| 4 开篇准备/黄金三章 | `OpeningReady.vue` → `opening_ready`、`opening_start_creating` | `project_entry.rs`、`production.rs`、`signing.rs` | 第 1–3 章正式章/回执/审计 | 开篇启动走正常章节生产与提交；`OPENING_CHAPTER_COUNT=3` |
| 5 签约评估 | `ProductionCenter.vue` / `OpeningReady.vue` → `opening_evaluate`、`signing_confirm` | `signing.rs`（确定性规则+`OPENING_SIGNING_EVALUATION`+S35 skill） | 签名评估回执、平台确认记录 | 评估使用当前开篇+规则；必须 pass 且平台确认后才可长篇 |
| 6 全书规划 | `ProductionCenter.vue` → `production_start`（规划分支）或规划命令 | `book_direction.rs`（`PLAN_BOOK_DIRECTION`）、`planning.rs::approve_book_plan` | `book-plan.r1`、卷意图/路线 | 检查当前签约绑定；阶段重叠小步过滤 |
| 7 卷规划/卷准备 | `VolumeManager.vue` → `planning_create_volume_intent` / `volume_plan` | `planning.rs`、`book_direction.rs::plan_volume` | 卷路线、阶段、小步、任务、退出条件 | 路线契约校验；部分完成可续编译 |
| 8 章纲准备 | `VolumeWorkspace.vue` → `planning_prepare_next_chapter`、`planning_confirm_interrupted`、`planning_compile_chapter_plan` | `planning.rs`、`craft_plan.rs`、`production.rs`（PLAN 阶段） | `chapter-plan.r2`、章纲预览/绑定 | `fit_horizon_preview` 自动补齐/截断；未确认中断需作者确认；同章已失败不得重发 |
| 9 章节生产 | `ProductionCenter.vue` → `production_start`（含修订/重试/额度参数） | `production.rs::run_chapter_production_inner` | `chapter-production-receipt`、正式章节 vN | 全阶段见 §4；默认单章额度 16；月度预算保护 |
| 10 提交/回执 | 生产内自动 `commit/mod.rs` | `commit/{mod,final_gate,deltas}.rs`、`generated/contracts` | `CommitBundleV2`、章节、回执、事实/记忆同步 | 原子提交；终审失败保留未完成状态；证据引用绑定 |
| 11 待决定处理 | `DecisionInbox.vue` → `decision_submit`、`chapter_revision_confirm`、`memory_correction_add` | `repositories/production.rs`、`commands.rs` | 决策 RESOLVED/OUTDATED、记忆纠正 | 只留作者可行动问题；同章新稿旧决定过期 |
| 12 阅读/修订 | `ManuscriptReader.vue` → `chapter_revision_confirm` / `change_request_create` / `production_start(revision)`、`create_export` | `production.rs`、`commit/final_gate.rs`、`export.rs`、`readerRevision.ts` | 新版本 vN、影响清单、TXT 文件与回执 | 只重写本章；影响清单只报告；修订额度不足可追加并继续原意见 |
| 13 记忆/图谱/健康 | 各页查询；`memory_correction_add`、`change_request_create` | `work_memory.rs`、`repositories/work_memory.rs`、`health/mod.rs`、`repositories/health.rs`、`change_retcon.rs` | 记忆表/纠正、图谱投影、健康 8 因子 | 记忆由回执派生；健康无模型；图谱修订入口 P0-01 已改用真实变更契约 |
| 14 变更/Retcon/历史 | `HistoryCenter.vue` → `change/impact/retcon/decide/apply/bootstrap` | `change_retcon.rs`、`repositories/change_retcon.rs`、`b12RetconFlow.ts` | 变更请求、影响依赖图、应用回执 | 依赖检查/版本绑定；旧决定刷新 |
| 15 关卷/换卷 | `VolumeWorkspace.vue` → `volume_close`、`volume_handoff`、`volume_retry_direction` | `volume_lifecycle.rs`、`repositories/volume_lifecycle.rs` | 卷退出/交接记录、下一卷方向/路线 | 退出条件满足；已交接可补方向；待真实验收 |
| 16 完结/导出/备份 | `Completion.vue` → `endgame_contract_create`、`complete_book`；`SettingsPage.vue` 备份恢复 | `endgame.rs`、`repositories/endgame.rs`、`export.rs`、`project_db/mod.rs` | 完结结论/正式状态、TXT/成品文件、备份恢复回执 | 六态与硬性待完成项；备份散列+项目身份；正式完结未验 |
| 17 项目助手 | `ProjectAssistantDock.vue` → `query_assistant_*`、`repair_plan_*`、`support_checkpoint_resume` | `assistant_answer.rs`、`assistant_intent.rs`、`repair.rs` | 查询计划、结论/引用（含作品记忆）、核对点、修复授权 | 仅注册只读查询（28 项/菜单 18 项）；修复授权绑定作品/版本；无模型时走确定性查询 |
| 18 设置/凭据/预算 | `SettingsPage.vue` → 设置/规则/纠正/备份/模型列表/测试 | `provider.rs`、`repositories/provider.rs`、`gate_policy.rs` | 设置、规则、预算、凭据绑定 | 基地址规范+服务商标识绑定密钥；切换接口清未保存密钥 |

## 4. 章节生产内部阶段（`production.rs`）

`STAGES = CONTEXT / PLAN / RENDER / CANDIDATE / AUDIT / GATE / COMMIT / COMPLETED`（`production.rs`；2026-12-22 P1-03 已删除未写入的 `RECONCILE`）。实际 `update_stage` 调用：CONTEXT、PLAN、RENDER、CANDIDATE、AUDIT、GATE、COMPLETED；`COMMIT` 在辅助路径；提交后的对账动作仍在 COMPLETED 提交事务内直接执行。

| 阶段 | 入口/关键函数 | 模型能力 | 确定性检查/状态 | 产物/下一步 |
| --- | --- | --- | --- | --- |
| CONTEXT | `run_chapter_production_inner`、`context_input_from_authority`、`craft_plan.rs` | 无（构建输入） | 正式章/审计/记忆/事件时间线/线程摘要；上下文硬预算；首章压力合同 | `WritingContext`、`contextManifest`；修订时沿用原章纲 |
| PLAN | `PLAN_CHAPTER_CRAFT`、`fit_horizon_preview`、`craft_plan::check_craft_plan`、`planning::normalize/compile_current_chapter_plan` | `PLAN_CHAPTER_CRAFT`（必要时 `PLAN_STRATEGY` 旧路径） | `planning.rs` 形态/水平预览补齐；plan 长度/事件/落地动作检查；`VERIFY_STAGE_STEP` 可核阶段步 | 绑定章纲版本；中断需作者确认；已失败不得重发 |
| RENDER | `RENDER_CHAPTER_CRAFT`（旧 `RENDER_CHAPTER` 兼容）、`writing_context.extend_render_input`、`skills_v2` guidance | `RENDER_CHAPTER_CRAFT` / `RENDER_CHAPTER` | 禁 JSON 外点评/第二版；字数目标；文风规则；版本草稿检查点写入 | 初稿正文、rendered 候选 |
| CANDIDATE 修正 | `REWRITE_PASSAGES`、`ADJUST_CHAPTER_LENGTH`、`CUT_CHAPTER`、`chapter_craft::apply_edits_that_fit`、`chapter_length`、`advisory_diagnostics`、`chapter_quality::evaluate` | `REWRITE_PASSAGES`、`ADJUST_CHAPTER_LENGTH`、`CUT_CHAPTER` | 长度阈值重写/压缩/删句；局部改写只采纳可定位且不新增邻接重复、不整句抹掉揭示句的替换；正文完整性/重复；质量分。质量 <75 或任一维 <70 扣章（当前四维：`unfulfilled:None`） | `candidateReport`、qualityReportRef；不通过则退回/重试 |
| AUDIT | `AUDIT_EXTRACT`、`production.rs` 审计对齐、`canon_semantics`、`chapter_craft::hard_fact_findings` | `AUDIT_EXTRACT` | 引文先对齐再应用谓词/主体/时间/证据；A 级物件引文须含物件名；缺物件候选及依赖不入正式；硬事实冲突；错填来源走复核 | 审计结果、待确认事实候选、硬伤项 |
| 连贯性/阶段/主事件 | `CHECK_CONTINUITY`、`CONFIRM_NARRATIVE_CONTINUITY`、`SELECT_MAIN_EVENT`、`VERIFY_STAGE_STEP`、`REVIEW_CHAPTER`、`CHECK_PLAN_LANDING` | 同左（`CHECK_PLAN_LANDING` 真实提供方关闭：`judges_plan_landing=false`） | 近名/重复/口癖/节奏；叙事确认点名 `confirmNarrativeIssues`；主事件选择；阶段步；计划落地仅观察；`REVIEW_CHAPTER` 审读参考 | 若不通过则 `hold_continuity_candidate`（显示原因/证据/重生成入口） |
| GATE | `commit/final_gate.rs::validate`、`production.rs` 终审、`gate_policy.rs` | 无 | 硬伤/字数/质量/证据/修订事实/叙事确认；终审不过保留未完成状态 | `finalGate` 证书、可提交决定 |
| COMMIT | `commit/mod.rs`、`commit/deltas.rs::apply_all`、`repositories/*` | 无 | 原子保存正式章、退出状态、审计、回执、事实、任务变化、记忆同步；证书摘要校验 | 正式 vN、回执、`COMPLETED`；待决定由后续投影读取 |
| 对账/COMPLETED | 提交事务尾段、`update_stage("COMPLETED")` | 无 | 对账动作在提交内直接执行（无 RECONCILE stage）；清除在途、回读核验 | 作品库/阅读页/卷更新 |

**修订分支要点**：`ChapterRevision`（`instruction/of_artifact_id/of_version/change_request_id`）沿用原章纲和既有事实；只重写正文并走同一质量门提交新正式版本；改变剧情事实/知情/任务/伏笔生成「剧情事实」待确认；同章新稿保存使旧稿未确认决定过期；停在半途继续按原意见续跑；影响清单只比较后续章纲逐字引用，不自动改后续。  
**额度与成本**：`CHAPTER_RUN_ALLOWANCE = 16`（`repositories/production.rs:223`）；`production_reset_chapter_quota` 由作者手动追加；月度保护在 `model_cost.rs`/运行时预算闸门；`provider_visible_input` 对全部 31 个模型能力做显式白名单裁剪（见 §5）。

## 5. 模型能力、提示词与实际输入矩阵（`provider.rs` + `model_output.rs` + `production.rs`）

`provider.rs::structured_prompt` 共 31 个能力。`production.rs::provider_visible_input(capability,input)` 对 **全部 31 个能力**（**15 个生产相关** + **16 个方向/底稿/签约/书卷/助手/变更/测试能力**）只下发提示词真正读取的字段，并保留 `prompt` 与所有 `*Feedback` 动态反馈字段；未知能力 fail-closed，只保留 `prompt` 与 `*Feedback`（2026-12-27 S0-B A-08，不再回退整份输入）。`serialize_provider_input` 把 `prompt` 放最前，余下字段作为 JSON 附后。`model_output.rs::SPECS` 为 14 组输出形状提供提示词附加段、`normalize/normalization_context` 与 `check`。

| 能力 | 调用方/用途 | 实际注入模型输入（裁剪后） | 输出约束/备注 |
| --- | --- | --- | --- |
| `RENDER_CHAPTER_CRAFT` | `production.rs` RENDER 主提示词 | 白名单：`chapterPlan, chapterContract, chapterLengthRange, aimChars, sceneBudgets, mustNotReplay, stageStep, avoidPhrases, avoidTics, avoidDetails, stateLedger, craftGuidance, storyBible, openingPromise, styleCard, humanityAnchor, ownerCorrections, chapterNumber, chapterRole, chapterGoal, openingArc, protagonist, volumeDirection, recentChapters, establishedFacts, establishedFactsOmitted, recentActualEvents, recentCommittedProse, priorNarrativeBrief, recentUnverifiedAttempts, revisionDraft`（+`*Feedback`） | `model_output` 处理正文形状；禁 JSON 外点评/第二版；文风与口语/口癖规则；skills_v2 guidance 在 `craftGuidance`；2026-12-28 起注入 `humanityAnchor`/`priorNarrativeBrief` |
| `PLAN_CHAPTER_CRAFT` | `production.rs` PLAN 主提示词 | 白名单：`projectId, chapterId, chapterNumber, executionMode, compiledFromProjectRevision, compiledFromStateDigest, contextManifestRef, activeTaskRefs, continuityThreadRefs, horizonPreviewCapacity, chapterLengthRange, aimChars, chapterRoleOptions, sceneTypeOptions, chapterGoalHint, chapterGoal, chapterRole, chapterTitle, storyBible, openingPromise, creationLedger, establishedFacts, establishedFactsOmitted, eventTimeline, ownerCorrections, stateLedger, craftGuidance, volumeDirection, protagonist, recentChapters, recentCommittedProse, priorNarrativeBrief, recentActualEvents, recentUnverifiedAttempts` | `planning.rs` 形态宽松规范化/`fit_horizon_preview`；`craft_plan` 必填检查；不再重复重发章纲预览 |
| `PLAN_STRATEGY` | 旧策略/规划兼容路径（production 内 3 处引用） | 白名单：`chapterId, chapterGoal, chapterGoalHint, chapterRole, chapterRoleOptions, compiledFromProjectRevision, compiledFromStateDigest, contextManifestRef, activeTaskRefs, continuityActions, requiredStateOutcomes, forbiddenTransitions, knowledgeBoundaries, reservationRefs, sceneExecution, horizonPreview, horizonPreviewCapacity, chapterLengthRange, sceneTypeOptions, recentChapters, craftGuidance, volumeDirection, stageStep`（+`*Feedback`；非“仅提示词字段”） | 保留兼容；主链已用 `PLAN_CHAPTER_CRAFT` |
| `RENDER_CHAPTER` | 旧正文提示词兼容（production 内 10 处引用） | 白名单：`chapterPlan, chapterLengthRange, craftGuidance, avoidPhrases, avoidTics, avoidDetails, authorityContext, stageStep, ownerCorrections, storyBible, styleCard, recentChapters, establishedFacts, establishedFactsOmitted, recentActualEvents, recentCommittedProse, priorNarrativeBrief, recentUnverifiedAttempts, stateLedger, chapterNumber, chapterRole, chapterGoal, openingArc, openingPromise, volumeDirection, protagonist, revisionDraft`（+`*Feedback`） | 主链已切 `RENDER_CHAPTER_CRAFT`；回归仍需覆盖 |
| `AUDIT_EXTRACT` | `production.rs` AUDIT 阶段 | 白名单：`chapterId, chapterPlan, chapterContract, authorityContext, auditPolicyContract, body, bodySentences, continuityDetailsWanted, openThreads` | 审计结果经 `model_output`/`canon_semantics`/证据绑定；引文先对齐 |
| `CHECK_CONTINUITY` | 连续性检查 | 白名单：`chapterNumber, earlierFacts, motifCandidates, priorChapters, possibleRepeatedTransitions, possibleReusedPassages, bodySentences, phraseCandidates` | 返回重复/衔接问题；"挽回"逻辑曾拿错响应壳，已修 |
| `CONFIRM_NARRATIVE_CONTINUITY` | 叙事确认（扣章复核） | 白名单：`chapterNumber, bodySentences, priorChapters, confirmNarrativeIssues` | 提示词点名 `confirmNarrativeIssues`；错误会导致"两个字/三个字"类扣章 |
| `VERIFY_STAGE_STEP` | 阶段步核验 | 白名单：`stageStep, bodySentences, priorStageSources`（已去掉无关 3 章旧正文） | 阶段步是否真实推进；不把旧章正文灌入 |
| `SELECT_MAIN_EVENT` | 选择本章主事件 | 白名单：`chapterId, bodySentences, chapterGoal, plannedChange, recentActualEvents, recentCommittedProse, allowedEventTypes` | 输出主事件结构化结果，供事件时间线/记忆 |
| `CHECK_PLAN_LANDING` | 计划落地语义观察 | 白名单（真实提供方默认不调用：`judges_plan_landing() = false`；仅确定性夹具保留） | 只观察不拦截；2026-12-22 P0-03 已统一需求/R4-24 观察口径，不再按字面硬扣 |
| `REWRITE_PASSAGES` | 局部改写/事实/残缺/连续性修复/人味定向改写 | 白名单：`body, findings, repeatedPhrases, chapterLengthRange, craftGuidance, rhythmNotes, continuityRepair, humanityNotes, humanityAnchor, humanityRewrite, humanityEditBudget` | 替换需唯一可定位引文、通过规则检查；整句揭示句不能被抹掉；同批部分采纳；人味改写每条按 `humanityEditBudget` 与守卫逐条采纳 |
| `ADJUST_CHAPTER_LENGTH` | 字数不足/超出调整 | 白名单：`body, bodySentences, chapterLengthRange, chapterPlan, sceneExecution, insertionAnchors, mode, patchOnly, min, max, targetChars, currentChars, avoidPhrases, craftGuidance, humanityAnchor, chapterId` | 补写/压缩不破坏文风与既有信息；`chapter_length` 提供锚点 |
| `CUT_CHAPTER` | 超长裁剪 | 白名单：`body, chapterPlan, chapterLengthRange, targetChars, cutChars, sentences, currentChars, chapterId` | 只允许删句候选，不能删不可删句 |
| `REVIEW_CHAPTER` | 审读参考（非硬门） | 白名单（仅提示词字段+动态反馈） | 质量分是参考，不替代四条硬验收；提示词回归已覆盖（D-07 已解决） |
| `REPAIR_CANDIDATE` | 旧候选修复（已退役） | 白名单（仅提示词字段+动态反馈） | 保留代码/测试兼容，不再新调用 |
| `TEST_PROVIDER` | 设置页测模型连接 | 极简探测提示 | 不写正式制品；不得把测试失败伪装成功 |
| `PLAN_BOOK_DIRECTION` | 签约后全书方向/卷方向 | 白名单（输入由 `book_direction.rs` 组装） | 检查紧凑完整 JSON、续写；阶段重叠小步过滤 |
| `PLAN_VOLUME_DIRECTION` | 卷方向/卷路线 | 白名单（仅提示词字段+动态反馈） | `book_direction::plan_volume*`、路线校验 |
| `CHECK_BOOK_CONTINUATION` | 完结/续写检查 | 白名单（仅提示词字段+动态反馈） | 结尾检查六项之一 |
| `CONFIRM_BOOK_CONTINUATION` | 续写条件确认 | 白名单（仅提示词字段+动态反馈） | 与完结六态相关 |
| `REPAIR_BOOK_PRESSURE` | 修复书级压力/方向 | 白名单（仅提示词字段+动态反馈） | 仅在有授权/触发条件时调用 |
| `GENERATE_STORY_DIRECTIONS` | 立项三份故事方向 | 白名单（仅提示词字段+动态反馈） | 当前代候选绑定；旧代拒绝 |
| `GENERATE_STORY_BIBLE` | 故事底稿候选 | 白名单（仅提示词字段+动态反馈） | 作者确认/编辑后为正式；未确认用派生上下文 |
| `OPENING_SIGNING_EVALUATION` | 签约评估（审核模型配置） | 白名单（含开篇正式现实与规则） | 确定性规则+模型审核+S35 skill；输出逐项失败/证据/无法验证 |
| `CLASSIFY_ASSISTANT_INTENT` | 助手意图分类/受限修复起草 | 白名单（仅提示词字段+动态反馈） | 绑定当前作品/版本/操作摘要 |
| `PLAN_ASSISTANT_QUERY` | 助手生成有限查询计划 | 白名单（`assistant_answer::menu_prompt_view`） | 只允许注册查询；未知能力/错参数明确失败 |
| `COMPOSE_ASSISTANT_ANSWER` | 助手基于查询结果组答 | 白名单（`result_prompt_view`、≤4000 字符） | 先组草稿，不等于最终结论 |
| `CHECK_ASSISTANT_ANSWER` | 助手逐句核对 | 白名单（仅提示词字段+动态反馈） | 支持/推断/不支持；相反陈述缺有效复核不能给支持结论 |
| `DRAFT_SETUP_CHANGE` | 助手起草设定/底稿变更 | 白名单（仅提示词字段+动态反馈） | 仅草稿，作者确认后正式 |
| `DRAFT_PLAN_CHANGE` | 助手起草规划改稿 | 白名单（仅提示词字段+动态反馈） | 作者核对影响范围/版本后决定 |
| `CHECK_SETUP_CONFLICTS` | 设定冲突检查 | 白名单（仅提示词字段+动态反馈） | 输出冲突候选，不自动改设定 |

**prompt/输入公共事实**：
- 提示词长度预算（2026-12-22 P1-02）：PLAN=16,071、RENDER=11,124 字符（分别由 17,961/13,067 缩短），`provider.rs` 回归锁定 PLAN≤16,300、RENDER≤11,400；`provider_visible_input` 负责字段白名单，提示词与数据字段分别控制。
- 上下文硬上限在 `narrative/runtime.rs`（`fit_context_hard_budget`）、`craft_plan.rs`、`chapter_contract.rs`、`chapter_length.rs`；开场章 3、近期章 3、召回原文最多 12 段/4800 字、记忆 40 条/6000 字、事件时间线 40 条、去重窗口 8 章、线程摘要 5 条（以 `craft_plan.rs`/`work_memory.rs` 常量为准，修改后更新本行）。
- 输出规范：`contracts/model-output/` 15 个文件 → `model_output::SPECS`；合同形状变化先改 contracts 后重新生成 `src-tauri/src/generated/contracts` 与 `src/generated/contracts`，禁止手改 generated 文件。
- 提示词回归：`every_structured_prompt_says_json_as_json_mode_requires` 已覆盖全部 31 个能力（2026-12-22 P1-03，D-07 关闭）；`cost_review_every_provider_capability_has_an_input_allowlist` 逐个校验 31 个能力输入白名单（P1-02）。

## 6. 后端全文件索引（2026-12-31 复核：83 个 `.rs` + 构建/测试支撑；顶层 39）

> 行号/符号为快照；文件路径均在 `src-tauri/src/` 下（除注明）。表中“调用/读写”说明积木连接关系。

### 6.1 入口、命令、项目生命周期

| 文件 | 职责/任务 | 关键符号 | 调用/读写 | 测试/备注 |
| --- | --- | --- | --- | --- |
| `main.rs` | Tauri 可执行入口/窗口构建、命令注册装配 | `main`、`run` 调用 `lib.rs` | 加载 `commands::handler()`、资源与路径 | 桌面启动/M0A |
| `lib.rs` | 模块导出、`hash` 规范化/SHA256 小工具、re-export `repositories::runtime` | `hash::{normalize_json_newlines,canonical_bytes,sha256_canonical}` | 全仓摘要/合同校验共用 | 单测在文件尾 |
| `command_contract.rs` | 写命令 payload 入参合同运行期校验（P1，ARCH-04） | `validate_command_payload(command_type, request)` | `include_str!` 读取 `contracts/schemas/command/command-payloads-r1.schema.json`，用 `jsonschema` Draft 2020-12 校验 `{commandType, payload}`；失败返回 `IPC_INVALID:payload.<字段路径>`；非合同内命令放行给分发器返回 `IPC_UNSUPPORTED` | 3 项单测（必填/类型、前向兼容字段与非法 payload、68 命令覆盖）；改命令先改 schema 与 manifest | 
| `commands.rs`（约 1.2 万行） | Tauri 统一命令入口与请求校验、读/写分发；注册全部 query/设置/助手/导出/生产命令（Tauri 注册 65 个，其中 `query_*` 50 个） | `execute_command`、`execute_command_impl`、`execute_runtime_command`、`handler()`、`production_start`（约 10289）、`query_b14_skill_runtime`、`create_export`、`complete_book_impl`；2026-12-28 起新增并注册 `run_autopilot_queue`、`export_submission_batch`、`query_work_run_report`、`export_work_run_report`、`zhuque_result_record` 等 | 调用所有领域 owner 和 repositories；`execute_command_impl` 在 match 前调用 `command_contract::validate_command_payload`；`production_start` 直接分支；不可达 `"production_start"` 分支与 `runtime_job_spec` 已于 2026-12-22 P1-03 删除（D-06 关闭） | `b04_b06_commands.rs`、`real_ipc_e2e.rs`；改命令/参数先对 `contracts/schemas/command` 与前端 contracts；2026-12-31 复核：`run_autopilot_queue`/`export_submission_batch`/`query_work_run_report`/`export_work_run_report` 已在 Rust 注册但不在命令合同枚举内 |
| `autopilot/`（7 个文件） | 单书/多书自动驾驶：`mod.rs`、`policy.rs`（失败分类/自动重试分类）、`flow.rs`（投影驱动状态机，每次 `maxSteps=1`）、`gateway.rs`（生产网关接口）、`kernel.rs`（生产适配 + 状态投影）、`queue.rs`（多书队列 `autopilot-queue.r1`）、`tests.rs` | `run_autopilot_command_impl`、`query_autopilot_status_impl`、`run_autopilot_queue_impl`、`classify_failure`、`step`、`KernelProbe` | 只经既有 production/runtime/回收命令驱动，审计写既有 `production_events`；2026-12-31 审查：`PLAN_STALE` 被写成 `BLOCKED` 且 `runState=PAUSED`，`flow.rs`/`queue.rs` 据 `PAUSED` 判为“作者暂停或取消”，`AUTO_REPLAN` 分支不可达 | `autopilot::tests`、`tests/store/s1b-autopilot.test.ts`、`s3-multi-book-queue.test.ts` |
| `catalog/mod.rs` | 作品库目录/全局 catalog 管理、项目登记与列表摘要投影 | catalog 读写函数 | 与 `project_db/mod.rs`、`project_db/paths.rs`、`projectLibraryStore.ts` 配合 | 目前该目录仅 `mod.rs`；catalog 投影语义见 `TABLE_MAP` |
| `project_db/mod.rs` | 每作品数据库生命周期、单项目写锁、维护态、备份/恢复/替换、控制锁、迁移入口 | `normalize_project_title`、`production_control_result`、`ProjectManager` | 管理 `project_db/connection.rs`、`paths.rs`、`read_pool.rs`；被所有写命令/恢复流程调用 | `project_hardening.rs`、`b04_ops.rs`、搜索/替换辅助文件可见 |
| `project_db/connection.rs` | SQLite 打开、PRAGMA、迁移（catalog+project）、完整性检查 | `open_connection`、`migrate_catalog`、`migrate_project`、`project_needs_migration`、`quick_check` | 读取 `src-tauri/migrations/`（0001–0021；冻结 0001–0006，0015/0016 索引迁移，0021 删 19 张预留表） | `TABLE_MAP` 登记 107 张、现行 88 张；改动迁移需同步表地图 |
| `project_db/paths.rs` | AppPaths/项目目录、数据库与备份路径解析 | `AppPaths` 等 | 被 `project_db/mod.rs`、`repositories/provider.rs`、`export` 使用 | 无 SQL |
| `project_db/read_pool.rs` | 只读连接池/读线程支持 | 读连接获取/释放 | 读投影使用，避免与写锁竞争 | 保持只读查询边界 |
| `project_entry.rs` | 立项领域 owner：创意/市场资料→候选→作者显式选择→初始提交包；市场机会选择/刷新 | `commit_initial`、`commit_initial_with_market_source`、`commit_market_opportunity_selection`、`commit_market_refresh`、`artifact`、`assistant_repair_plan` | 读 `project_entry_semantic.rs`、`market_source.rs`；写经 `commit`/`repositories/project_entry.rs` | `b11_project_entry.rs`、`b_r2_04a_market.rs` |
| `project_entry_semantic.rs` | 立项语义编译（无持久化/传输依赖）：市场机会、pitch、候选合并 | `compile_market_opportunity`、`compile_pitch`、`merge_candidates` | 被 `project_entry.rs` 调用；确定性输入-因果 | `b11_product_ux`/`b11_project_entry` 相关 |
| `market_source.rs` | 番茄官方公开作家区样本抓取/解析、新鲜度/来源校验、机会可选性 | `parse_fanqie_writer_zone`、`opportunity_value`、`freshness`、`ensure_opportunity_selectable`、`discovery_projection` | 显式作者动作读公开页面；不自动抓取；快照随后端立项保存 | `b_r2_04a_market.rs`、P1-03/R03 记录 |
| `stable_id.rs` | 不透明稳定 ID 创建/派生/作用域校验 | `StableIdentityFactory::{mint,derive}`、`validate_stable_id`、`validate_scope_binding` | 所有正式实体引用使用稳定 ID，禁止 rowid 跨边界 | `b01_stable_id.rs` |
| `gate_policy.rs` | 闸门策略默认制品、更新与长篇策略支持检查 | `default_policy_artifact`、`ensure_default_policy`、`execute_update`、`require_long_form_policy_supported` | 与 `canon_semantics.rs`、`production`/`signing` 闸门配合 | 策略规则版本可追溯；修改需同步 contracts/resources |
| `harness/mod.rs` | 只读诊断/规划诊断/授权修复阶段的支撑检查与诊断数据 | `READ_ONLY_STAGE`、`H02_READ_ONLY_STAGE`、`H03_REPAIR_STAGE`、`bounded_replan`、`diagnose_*` | 服务于助手/修复/验收诊断；不直接写权威 | `b06_h01.rs`、`b07_h02.rs` |

### 6.2 规划、章纲、合同、字数

| 文件 | 职责/任务 | 关键符号 | 调用/读写 | 测试/备注 |
| --- | --- | --- | --- | --- |
| `planning.rs` | 规划权威：书规划/卷意图/卷路线/章纲验证与编译、horizon 预览修补、计划修订 | `approve_book_plan`、`compile_volume_intent_from_authority`、`compile_volume_plan_from_authority`、`compile_current_chapter_plan`、`validate_chapter_plan`、`fit_horizon_preview`、`fit_lenient_plan_shape`、`normalize_chapter_plan_model_output`、`recompile_chapter_plan_owner_with_decisions`、`draft_plan_change` | 读卷路线/任务/线程权威；写规划制品经 commit；被 `production.rs` PLAN、`commands.rs`、`book_direction.rs` 调用 | `craft_v3_planning.rs`、`craft_v3_plan_checks.rs`、`craft_v3_plan_r2.rs`、`craft_v3_planning horizon`（2 项） |
| `book_direction.rs` | 签约后全书/卷方向与路线生成、卷方向恢复、压力修复 | `plan`、`plan_volume`、`plan_volume_for`、`apply`、`chapter_direction`、`for_chapter`、`input`、`prepare_previous_direction`、`hide_volume_end`、`has_first_volume_direction` | 模型能力 `PLAN_BOOK_DIRECTION`/`PLAN_VOLUME_DIRECTION`/`REPAIR_BOOK_PRESSURE`；写经 planning/commit | `b07_h02.rs`、`b07_h02_semantic_negative.rs`、`b07_scale.rs` |
| `craft_plan.rs` | CRAFT v3 章纲确定性检查、创建台账、写作上下文扩展、提示词账本、创建 Bible 派生/确认 | `check_craft_plan`、`complete_plan_fields`、`creation_ledger`、`confirmed_bible`、`derived_bible`、`WritingContext::{extend_render_input,extend_planning_input}`、`ChapterPlanner`、`prompt_ledger`、`MAX_ESTABLISHED_FACTS=40`、`MAX_ESTABLISHED_FACT_CHARS=6000` | 被 `production.rs` CONTEXT/PLAN/RENDER 调用；读 `work_memory`、`narrative`、`repositories/craft.rs` | `craft_v3_plan_*`、`craft_v3_style_card`、`craft_v3_contracts` |
| `chapter_contract.rs` | 章合同五要素派生/完整性/审读结论/承接前章退出状态 | `derive`、`completeness_problems`、`review_verdicts`、`with_prior_exit` | 被 planning/production/signing 引用；输出进入提示词与终审 | `craft_v3_contracts.rs`、`b02_opening_evaluation.rs` |
| `chapter_length.rs` | 每作品章字数区间解析、字数统计、计划字数/事件检查、可删句与裁剪执行 | `character_count`、`plan_estimate`、`planned_events`、`validate_plan_length`、`fit_plan_length`、`cut_options`、`cut_sentences`、`can_cut_sentence`、`work_platform` | 在规划/写作/质量/导出前使用；决定 `ADJUST/CUT` 参数 | `craft_v3_writing.rs`、`b08_h03` 字数测试 |
| `craft_setup.rs` | 开篇/故事底稿/风格卡候选创建、确认、冲突检查、范文保存、设定变更应用 | `commit_story_bible_candidates`、`commit_story_bible_confirmation`、`commit_style_card_candidates`、`commit_style_card_confirmation`、`save_style_sample`、`query_craft_setup`、`apply_typed_change`、`conflict_candidates`、`draft_setup_change`、`strip_style_quotes` | 模型 `GENERATE_STORY_BIBLE`/`DRAFT_SETUP_CHANGE`/`CHECK_SETUP_CONFLICTS`；存储经 `repositories/craft.rs`、artifacts/commit | `craft_v3_setup.rs`、`craft_v3_style_card.rs`、`b12_change_retcon` |
| `style_card.rs` | 文风测量、市场原型库、三份确定性风格卡候选、推荐 | `measure`、`archetype_candidates`、`sample_candidates`、`archetypes`、`recommend_archetypes`、`archetype` | 读 `contracts/resources/style-archetypes.r1`；无模型调用 | `craft_v3_style_card.rs`；前端风格选择弱校验待关注 |

### 6.3 章节生产、规则、质量、提交

| 文件 | 职责/任务 | 关键符号 | 调用/读写 | 测试/备注 |
| --- | --- | --- | --- | --- |
| `production.rs`（约 1.8 万行） | B08 章生产组合根：上下文→章纲→写作→修正→审计→连续性→终审→提交；修订；暂停/恢复/取消；模型网关与输入裁剪 | `run_chapter_production`、`run_chapter_production_inner`、`run_context_stage`/`run_plan_stage`/`run_render_stage`/`run_audit_stage`/`run_candidate_stage`/`run_gate_stage`、`provider_visible_input`、`configured_production_gateway`/`ConfiguredProductionGateway`、`execute_production_model_with_profile_recorded`、`judges_plan_landing`、`confirm_chapter_revision`、`apply_edits_that_fit(_result)`、`apply_unique_edits_observed`、`hold_continuity_candidate` | 调 `planning/craft_plan/chapter_craft/chapter_length/chapter_quality/humanity/revision_acceptance/model_output/provider/commit/repositories`；`STAGES` 已移除 RECONCILE（P1-03）；`update_stage` 见 §4；`planned_scene_findings` 已注释、`unfulfilled:None`（P0-03 已统一为观察口径） | `craft_v3_*` 9 个、`b08_h03*`、`commit_integration`、`b12_revision`、`b12_scale`、`humanity_*`、`write01_revision_decision`；真模运行见 `real_provider_three_chapters`（ignored） |
| `chapter_craft.rs` | 确定性写作规则与 v2 skills 注入桥梁：措辞/重复/口癖/事实/出场/道具/正文完整性/连续段、无主句/占位名/分镜体、改写采纳、正文句切分、计划信号、技能机械审计 | `guidance`、`setup_guidance`、`rule_findings`、`craft_rule_findings`、`hard_fact_findings`、`body_integrity_findings`、`text_integrity_findings`、`subjectless_narrative_findings`、`paragraph_style_findings`、`placeholder_name_findings`、`audit_skills`、`repair_text_integrity`、`copied_prior_span`、`apply_edits_that_fit`、`apply_*`、`numbered_body_sentences`、`plan_signals`、`finding_vocabulary` | 被 `production.rs`、`craft_plan.rs`、`skills_v2.rs`、`humanity.rs` 调用；无 SQL | `craft_v3_prose_rules.rs`、`craft_v3_writing.rs`、`craft_v3_facts.rs` |
| `humanity.rs` | 确定性人味代理（`humanity.r4`）、写前锚点、技能审计与改写守卫（2026-12-27 新增） | `evaluate`、`style_anchor`、`audit_skills`、`does_not_worsen(_with_rough_edges)`、`improves_*`、`protected_fact_tokens`、`is_noncompliant`/`needs_directed_rewrite` | 由 `production.rs` RENDER/CANDIDATE 调用；注入 `humanityAnchor`；`RECORD_ONLY` 不扣章，仅触发一次有界定向改写；规则 `contracts/rules/humanity-r1.json` | `humanity_replay`、`humanity_repair`、`humanity_guard_replay`、`humanity::tests` |
| `revision_acceptance.rs` | 修订输入系统编译与旧句/事实硬校验（LIVE-CH01-07 新增） | `compile_acceptance`、`compile_scene_drafts`、`mandatory_old_quotes`、`retained_old_quotes`、`retained_old_quote_findings`、`old_quote_gate_error`、`revision_quotes` | 由 `production.rs::revision_render_payload` 调用；输出 `revisionDraft.acceptance`/`sceneDrafts`；残留旧句 `B08_REVISION_OLD_TEXT_RETAINED` | `write01_revision_decision.rs`、模块内单测（含 C 臂 fixture 回放） |
| `chapter_quality.rs` | 章质量评估/通过判定（作者参考 + 硬门槛）；质量策略 strict/balanced；人味与风格观察项 | `evaluate`、`chapter_passes`、`work_acceptance`、`rule_version`、`DEFAULT_QUALITY_POLICY`、`normalized_quality_policy`、`is_repetition_code`、`advisorySignals` | 由 `production.rs` CANDIDATE 调用并写质量报告；`unfulfilled:None` 时省略 `plan_fulfilled`、四维归一；`rule_version=chapter-quality.r2`；strict 扣时间线倒退/弱结尾钩子等软项，balanced 只记录；`style` 合同 `blocking=false` 但仍按权重进总分 | 单测在本文件；P0-03 已把 `CODE_MAP.md` 与注释对齐四维 r2 观察口径 |
| `advisory_diagnostics.rs` | 只读正文诊断（短语/日期/数量事实、计划布局、承诺/相对时间等），写入检查点 `craft_skills.advisoryDiagnostics` | `evaluate`、`count_phrases`、`date_phrases`、`established_count_facts`、`established_date_facts`、`parse_number`、`plan_layout_problems`、`promise_problems`、`relative_time_*` | 被 production 调用；仅诊断/提示，不直接写权威 | 对应 `advisory_diagnostics` 相关测试 |
| `canon_semantics.rs` | 版本化 Canon 语义冲突评估（谓词/主体/时间/对象） | `parse_world_time`、语义冲突评估函数 | 无 SQL、无写路径；由 gate/production/narrative 调用 | `craft_v3_facts.rs`、`b05_narrative.rs` |
| `model_output.rs` | 模型输出规范装载/提示词附加段/等价形状规范化/输出合同检查 | `SPECS`、`normalize`、`normalization_context`、`check`、`prompt_section`、`sentence_for_quote` | 读取 `contracts/model-output/`；被 `provider.rs`、`production.rs`、`assistant_answer.rs`、`signing.rs`、`book_direction.rs` 等调用 | `model_output::tests`（含提示词/等价形状回归）、`ld1_model_output.rs` |
| `commit/mod.rs` | CommitBundle V2 提交服务门面：校验/物化/回执/证书 | `CommitService` 及提交入口 | 调 `final_gate.rs`、`deltas.rs`、`generated/contracts::validate_*`、`repositories/*`、`work_memory` | `b02_commit_bundle.rs`、`commit_integration.rs`；表状态见 TABLE_MAP |
| `commit/final_gate.rs` | 提交前最终闸门：证据/质量/修订事实/连续性/终审条件 | `validate` | 由 `commit/mod.rs`/`production.rs` 调用；失败保留未完成 | `b02_commit_bundle`、`b08_h03`、`b12_revision` |
| `commit/deltas.rs` | 把权威增量（事实/事件/知情/关系/伏笔/任务/线程/卷进度等）落到 repositories，计算证书摘要 | `apply_all`、`certificate_digest`、`certificate_source_digest` | SQL 经 repositories/narrative/production；强原子事务 | `b05_narrative.rs`、`b08_h03` 数据面审计 |

### 6.4 叙事、记忆、助手、变更、修复

| 文件 | 职责/任务 | 关键符号 | 调用/读写 | 测试/备注 |
| --- | --- | --- | --- | --- |
| `narrative/mod.rs` | 叙事线程责任分类/晋升/任务进度语义校验 | `classify_thread_responsibility`、`decide_thread_promotion`、`validate_task_progress_semantics` | 被 planning/narrative runtime/repositories 使用 | `b09_h04`、线程相关测试 |
| `narrative/responsibility.rs` | 作者调整/撤回线程责任决定并形成提交 | `AdjustmentCommand`、`execute_adjustment`、`execute_withdraw_decision` | 经 `CommitService`/`NarrativeRepository` 写权威 | `thread_responsibility_adjust` 相关测试；前端 ProductionCenter 入口 |
| `narrative/runtime.rs` | 连续性线程摘要、卷进度构建、上下文硬预算/manifest、计划陈旧与续跑条件评估 | `compile_context_manifest`、`commit_context_manifest_owner`、`commit_opening_context_owner`、`fit_context_hard_budget`、`evaluate_plan_stale`、`evaluate_resume_condition`、`build_continuity_threads`、`build_volume_progress` | 被 `production.rs` CONTEXT、`commands.rs` 查询/恢复、planning 调用 | `b08_h03` 上下文/恢复、`b09_h04`、`craft_v3_planning` |
| `work_memory.rs` | 作品记忆纯逻辑：类型判定、细节≥2 章转正、写腻、召回（人物/章纲分档，40 条/6000 字）、时间线（40+点名） | `established`、`memory_type`、`recall`、`recall_within`、`worn`、`timeline` | 被 `craft_plan.rs::extend_*`、`production.rs`、`repositories/work_memory.rs` 调用；无 SQL | `wm1_work_memory.rs`（含 3000 章性能）、`wm2_owner_corrections.rs`、`wm3_memory_view.rs` |
| `change_retcon.rs` | B12 变更/Retcon 领域 owner：请求校验、依赖预检/扩张、应用/撤回、起草变更计划 | `execute`、`apply_approved_on_connection`、`apply_retcon_on_connection`、`bootstrap_dependency_summary`、`validate_request`（约 2395-2412 严格字段） | SQL 经 `repositories/change_retcon.rs`；影响图/快照；被 `HistoryCenter`/`CanonGraph`/助手调用 | `b12_change_retcon.rs`、`b12_*`；CanonGraph 已按真实字段调用（P0-01，`fx3-canon-graph` 5 项） |
| `repair.rs` | H03 授权修复编排：从发现生成计划、授权绑定（作品/版本/操作摘要）、执行、回读后置条件 | `generate_plan_from_findings`、`issue_authorization`、`validate_plan`、`save_plan`、`execute`、`operation_digest` | SQL 经 `repositories/support.rs`；被 `commands.rs` 的 `repair_plan_*` 与助手侧栏调用 | `rp1_repetition.rs`、批次 5/7 授权修复验收 |
| `assistant_intent.rs` | 助手语义意图：从配置模型选 17 问之一、起草设定/规划变更、运行模型适配 | `resolve_intent`、`resolve_intent_in_session`、`draft_setup_change`、`run_assistant_model`、`validate_model_output` | 模型 `CLASSIFY_ASSISTANT_INTENT`/`DRAFT_SETUP_CHANGE`/`DRAFT_PLAN_CHANGE`；经 `commands.rs` 调用 | `fx21_assistant_intent.rs`、`real_provider_assistant_intent.rs`（ignored） |
| `assistant_answer.rs` | 项目助手有限查询规划（18 菜单/28 注册查询，含 `query_work_memory`）、覆盖补查、结果组答、逐句核对/引用 grounding | `checked_plan`、`ensure_question_coverage`、`plan_with_model_in_session`、`compose_with_model_in_session`、`verify_with_model_in_session`、`grounded_answer`、`menu_prompt_view`、`result_prompt_view` | 只调用注册只读查询处理器；模型 `PLAN/COMPOSE/CHECK_ASSISTANT_ANSWER`；引用来当前作品 | `assistant_answer.rs`、`real_provider_assistant_answer.rs`（ignored）、批次 5/7 验收 |
| `signing.rs` | 开篇签约确定性规则+模型评估、平台确认、当前有效签约绑定校验 | `execute_opening_evaluation`、`confirm_signing_platform`、`require_current_signing_for_long_form_if_present`、`signing_evaluation_is_current_in_project`、`signing_receipt_is_current_and_confirmed_in_project`、`approved_book_plan_ref` | 调 `provider`/`model_cost`/`creative_skills`（S35）/`chapter_contract`；写经 commit/repositories | `b02_opening_evaluation.rs`、`WRITE-02A/B` 记录；签约后平台确认才可长篇 |

### 6.5 卷生命周期、健康、完结、导出、技能、模型、凭据

| 文件 | 职责/任务 | 关键符号 | 调用/读写 | 测试/备注 |
| --- | --- | --- | --- | --- |
| `volume_lifecycle.rs` | B09 跨卷生命周期 owner：关闭卷退出、交接、下一卷方向/路线、补生成、续编译、成功回执复用 | `validate_change_target_owner`、close/handoff/retry 系列函数 | 调 `book_direction`/`planning`/commit/repositories；写卷退出与交接记录 | `b09_h04.rs`、`b09_h04_scale.rs`、`project_command_recovery.rs`；真实同作换卷待验 |
| `health/mod.rs` | B13 长篇健康确定性投影：8 因子分类（上下文/成本/质量/连续性等），只读可重建，无模型 | `query_book_health`、`query_book_health_factor_sources`、`classify_context_growth`、`classify_cost_drift`、`classify_quality_drift` | 读冻结权威/投影表经 `repositories/health.rs`；前端 `LongFormHealth.vue` | `b13_*`（因子/产品 UX/架构）；不改数据 |
| `endgame.rs` | 全书完结评估：正式章/卷进度/责任/结尾检查六态与硬性待完成项 | `evaluate_completion`、`relevant_state_digest` | 读权威经 `repositories/endgame.rs`；写完结结论经命令/commit | `b14_endgame*.rs`、`b14_*`；正式完结待验 |
| `export.rs` | 全书/当前卷/运行报告 JSON 导出：正式章快照流式读取、范围/版本绑定、原子写、SHA 回执、凭据/canary 扫描 | `create_export`、`query_receipt`、`query_latest_receipt`、`write_chapter_version_text`、`write_work_run_report_json`、`query_capability` | 读 `repositories/export.rs`；文件落盘并记回执；被 `ManuscriptReader.vue`/`SettingsPage`/运行报告导出调用 | `b_r2_04b_export.rs`、P1-03/R07、导出移除文件不再展示测试、`s3_work_run_report.rs` |
| `provider.rs` | Provider 配置/预设/模型列表/密钥 OS 凭据绑定/地址规范化/31 能力提示词/请求载荷/错误分类/传输适配 | `structured_prompt`（414-507）、`request_payload`、`ProviderConfig`、`ProviderAdapter`、`SecretStore`、`TEST_PROVIDER` | 被 `production.rs`、`signing.rs`、`book_direction.rs`、`assistant_*`、`project_entry` 调用；配置存储经 `repositories/provider.rs` | `p01_provider.rs`、提示词回归覆盖 31/31（P1-03）、长度预算回归（P1-02）、`model_transport` 目录占位；真模调用受环境变量/价格约束 |
| `model_cost.rs` | 模型调用/预算记账、价格表、月度保护与入口校验 | `validate_entries`、价格/预算预占结算函数 | 被 provider 调用路径、`production.rs` 闸门、`signing.rs` 记账；读 `repositories/runtime.rs` | `b03_runtime.rs`、`b08_h03`、WRITE-04/06；默认月保护作者可调 |
| `creative_skills.rs` | B10 v1.2.0 技能包边界：技能选择/加载/方法指导/任务上下文/质量评估/候选修复（不直连 DB） | `SkillBundleLoader`、`select_creative_skills`、`load_selected`、`build_method_guidance`、`build_skill_task_context`、`build_endgame_skill_task_context`、`normalize_skill_output`、`evaluate_narrative_quality`、`repair_candidate` | 读 `creative-skills/v1.2.0` 经 `skill_deployment` 校验；真实调用：`commands.rs::query_b14_skill_runtime`（S44/S45）与 B10 测试；不直接进主章节写作 | `b10_*`、`b14_*`；45 个 skill 7 类 |
| `skill_deployment.rs` | 技能包清单/SHA256/路径安全/运行读取校验 | `load_runtime_manifest`、`verify_source_package`、`read_verified_file`、`is_safe_relative_path`、`sha256_hex` | 被 `creative_skills.rs`、打包/发布诊断使用 | 校验清单见 `creative-skills/v1.2.0/manifest`；资源诊断记录 |
| `skills_v2.rs` | v2.0.0 编译期嵌入技能（47 文件）：按 stage/signals 匹配、阶段预算（chapter_plan/book_plan 5000，render/volume_plan 4000，story_setup/review/rewrite 3000，其他 1500）、场景类型/发现词汇 | `select_for_step`、`stage_budget`、`match_skill`、`canonical_scene_type`、`finding_vocabulary`、`scene_type_vocabulary`、`catalog` | 被 `chapter_craft::guidance` → 注入 `craftGuidance`；主链实际生效；前端伪 `skillsEnabled` 已移除（P0-04），v2 Skills 始终按阶段/信号自动注入 | `craft_v3_writing.rs`、`craft_v3_planning.rs`、`b10_*` 技能测试 |
| `repositories/mod.rs` | 仓储模块导出 | 各子模块 re-export | 无逻辑 | — |
| `repositories/artifacts.rs` | 通用 artifact 存储/查找/验证/范围键 | `enum_string`、`scope_key`、artifact CRUD | 所有 owner 的制品读写基础；表 `artifacts` 等 | 表状态见 TABLE_MAP；合同 envelope 校验 |
| `repositories/change_retcon.rs` | B12 变更/Retcon SQL：依赖边/快照/请求详情/队列激活/引用检查 | `activation_stale_queue`、`change_request_detail`、`dependency_*`、`count_dependency_edges`、`current_fact`、`artifact_reference_exists` | 被 `change_retcon.rs` 调用；仅 SQL | `b12_change_retcon.rs`、规模矩阵 |
| `repositories/craft.rs` | 本地风格范文存储（迁移 0017，独立于 artifacts/commit）；前序计划 craft 查询 | `save_style_sample`、`style_sample`、`plan_crafts_before`、`prior_plan_crafts` | 被 `craft_setup.rs`/`craft_plan.rs` 调用 | 表 `style_samples`；`TABLE_MAP` |
| `repositories/endgame.rs` | 完结读取输入/状态/六项检查投影；测试种子 | 完结投影查询、`seed_fx8_ready_project` | 被 `endgame.rs`、`commands.rs` 调用 | `b14_endgame*` |
| `repositories/export.rs` | 导出读取正式章节快照流（分块，避免大正文全载） | `with_current_final_chapters`、`stream_final_chapter_body`、`current_final_chapter_count` | 被 `export.rs` 调用；只读权威 | `b_r2_04b_export.rs` |
| `repositories/health.rs` | B13 健康只读投影 SQL（限定行数 51/20 等） | 健康因子/趋势/来源查询 | 被 `health/mod.rs` 调用；只读权威/投影表 | `b13_*`；`quality_trend_projection` 只读不写（半接表） |
| `repositories/narrative.rs` | 正式叙事表 SQL：事实/事件/知情/关系/伏笔/谜题/任务/线程/连续性/证据 | `CanonEventRecord`、`EvidenceRecord`、`KnowledgeRecord`、`formal_payload_schema`、`parse_formal_payload`、`directed_relation_test_db` | 被 commit/deltas、change_retcon、planning、production、repositories/work_memory、health 等调用 | `b05_narrative.rs`、`b01_evidence.rs`、`b10_*` |
| `repositories/ops.rs` | 通用读/运营查询：阅读页章节、历史/版本、连续性锚点、时间线、依赖邻接、备份列表、WAL 检查、深度完整性 | `chapter_page`、`chapter_history`、`canon_current_page`、`event_timeline`、`continuity_chapters_*`、`dependency_adjacency_page`、`deep_integrity_check`、`inspect_wal`、`list_backups` | 被 commands/ui_projection/export/Settings 调用 | `b04_ops.rs`、`b04_scale.rs`、恢复/完整性验收 |
| `repositories/production.rs` | 生产中心有界只读投影；额度常量/决策状态常量；待决定/提醒/在途/进度 | `CHAPTER_RUN_ALLOWANCE=16`（223）、`OUTDATED_REVISION_DECISION`、`REVISION_DECISION_STALE_REASON`、pending/reminder/run 查询 | 被 `commands.rs`、`ProductionCenter.vue` 投影、`ui_projection.rs` 调用 | `b08_h03` 额度 2 项、`write01_revision_decision.rs` |
| `repositories/project_entry.rs` | B11 立项读写：artifact/canonical head/opening topology、立项回执/投影 | `artifact_by_id`、`artifact_ref`、`canonical_head`、`ensure_opening_topology`、`is_opening_chapter`、`latest_artifact_by_type` | 被 `project_entry.rs` 调用；`OPENING_CHAPTER_COUNT=3`（约 14） | `b11_project_entry.rs`、`b_r2_04a_market.rs` |
| `repositories/provider.rs` | Provider 设置/预设/预算/凭据元数据 SQL 与文件路径读写 | `ProviderSettingsError`、设置读写函数 | 被 `provider.rs`/`commands.rs` 设置命令调用；密钥本体不进 SQL | `p01_provider.rs`；跨接口密钥绑定 |
| `repositories/runtime.rs` | 运行/作业/预算/检查点/提醒/未完成计划/模型运行计数等 SQL | `load_checkpoint`、`save_checkpoint`、`acknowledge_audit_reminder`、`confirm_interrupted_chapter_plan`、`pending_decision_count`、`resolve_unknown_decision`、`record_model_craft_skills`、`chapter_model_runs_used`、`lease_expiry` | 被 production、commands、repair、conversation 调用 | `b03_runtime.rs`、`b08_h03`、中断恢复 |
| `repositories/support.rs` | 修复计划/授权/执行回执/领域回执/检查点持久化 | `SupportRepositoryError`、`save/load_repair_*`、`claim_repair_authorization`、`save/load_domain_receipt`、`backend_utc_now` | 被 `repair.rs`、`commands.rs`、`harness` 调用 | `rp1_repetition.rs`、批次 5/7 |
| `repositories/ui_projection.rs` | B11 页面只读投影聚合：canon 图、章节版本详情、当前卷摘要、待决定列表、历史、卷详情 | `canon`、`chapter_versions`、`chapter_version_detail`、`current_volume_summary`、`decisions`、`history`、`volume_detail` | 被 `commands.rs` 查询命令调用；只读有界，避免前端自己拼权威 | `b01_library_revision.rs`、`b2_reader_history_provenance.rs`、`b11_product_ux` |
| `repositories/volume_lifecycle.rs` | 卷退出/交接/下一卷/补方向持久化与投影 | 卷生命周期读写 | 被 `volume_lifecycle.rs`、commands 调用 | `b09_h04.rs` |
| `repositories/work_memory.rs` | 记忆表/纠正/来源刷新/召回 SQL | `refresh`、`earlier_memories`、`recent_events`、`all_memories`、`add_correction`、`corrections`、`revoke_correction`、`subject_known` | 被 `production.rs`（提交后同步）、`work_memory.rs`、commands 调用 | `wm1/wm2/wm3`；3000 章召回性能 |
| `repositories/work_report.rs` | 每书只读运行报告投影（schema `work-run-report.r1`，固定 `LOCAL_READ_ONLY_PROJECTION`） | `WORK_RUN_REPORT_SCHEMA`、`work_run_report` | 只读既有 `chapters`/`jobs`/`model_runs`/`model_cost_ledger`/`canonical_heads`/`artifact_payloads`/`production_events`/`decisions`/`change_requests`；被 `commands.rs` 查询与导出调用 | `s3_work_run_report.rs`（2 项）；不建表、不写业务数据；2026-12-31 审查：逐章 `calls` 用 `JOIN jobs` 会漏 `job_id IS NULL` 的 model_runs |
| `repositories/zhuque.rs` | 朱雀检测结果登记与当前结果（LIVE-CH01-14 新增） | `record`、`current_result` | 读/写既有 `production_events`；绑定 canonical head + 正文 SHA-256，新正式版自动 STALE；被 `commands::zhuque_result_record` 与 `ui_projection::chapter_version_detail` 调用 | 不参与任何门禁/导出（`submission_batch` 的 `readyForSubmission` 不含朱雀） |
| `submission_batch.rs`（顶层） | 批量导出与投稿清单联动（S3-4 新增） | `export_submission_batch_impl`、`SUBMISSION_BATCH_SCHEMA="submission-batch.r1"` | 复用 `export::create_export` 与 `signing.submissionChecklist`；逐书失败隔离，原子写 `outputDir/submission-batch.json`；被 `commands::export_submission_batch` 调用 | `submission_batch::tests` 2 项、`b08_h03` 1 项、`s3-submission-batch.test.ts` 4 项 |

### 6.6 生成合同、构建与测试支撑

| 文件 | 职责/任务 | 备注 |
| --- | --- | --- |
| `generated/mod.rs` | 导出 generated 子模块 | 生成物，不手改 |
| `generated/contracts/mod.rs` | 生成合同模块导出 | 来源 `contracts/schemas`；重新生成脚本在 `scripts/`/`contracts/tools` |
| `generated/contracts/schema_versions.rs` | 生成合同 schema 版本常量 | 升级 schema 同步 |
| `generated/contracts/types.rs` | 生成 Rust 类型（ArtifactEnvelope、CommitBundle 等） | 所有 owner 引用 |
| `generated/contracts/validators.rs` | 生成校验器（artifact、plan、exit state、health、completion、budget 等） | `validate_*`；提交/读取前校验 |
| `src-tauri/build.rs` | Tauri 构建脚本/资源与权限编译 | 修改 `tauri.conf.json`/capabilities 时看 |
| `src-tauri/test-support/post_b14_ui_r4_bridge.rs` | 测试支撑的 UI R4 桥接夹具 | 仅测试使用 |
| `backup/ export/ integrity/ jobs/ model_transport/ search/ telemetry/` 下 `.gitkeep` | 预留目录占位 | 目前无实现文件，不要误认为已有模块（`commit/`、`catalog/`、`project_db/`、`repositories/`、`narrative/`、`health/`、`harness/`、`generated/`、`autopilot/` 均已有实现） |

## 7. 前端全文件索引（`src/`，2026-12-31 复核：84 个 `.ts/.vue`，其中 `.vue` 41 个：页面 21 + 组件 19 + 壳 1）

> 路由定义在 `src/app/router.ts`。页面通过 `useProjectStore()`/`useProjectLibraryStore()` 发命令；`FrontendPort` 在 Tauri 实现、`runtimePort` 提供 E2E 桥接、`demoPort` 为浏览器内存夹具。**注意**：`presentation/*` 负责作者语言映射；新页面不要直接显示内部错误码/JSON。  
> **页面表单/命令总览**见下表；`/assistant` 已重定向到首页，侧栏 `ProjectAssistantDock` 是正式助手入口。

### 7.1 页面（21 `.vue` + 1 夹具）与路由/表单/命令

| 文件 | 路由 | 任务/表单字段 | 发往命令 | 备注/问题 |
| --- | --- | --- | --- | --- |
| `app/router.ts` | 全部路由定义 | 懒加载页面、重定向 `/assistant`→`/` | — | 新增页面必须同步路由与 `workspaceAreas.ts` |
| `ui/pages/ProjectLibrary.vue` | `/projects` | 筛选(全部/进行中/待处理/完结/暂停)、搜索、排序、新建/导入/重命名/归档/恢复/删除/复制；S3-1 页首多书自动队列面板 `AutoPilotQueuePanel` | 作品库查询、`project_*` 生命周期、`run_autopilot_queue`（经 store 逐轮） | 卡片显示待决定/成本/章数；R2-02 口径需核对 |
| `ui/components/AutoPilotQueuePanel.vue` | 作品库内嵌 | S3-1 多书自动队列：勾选全自动作品、优先级上移/下移、目标章数/每轮上限/卷末交接、开始/暂停/继续/取消队列、单项暂停/恢复/移出、中文状态与失败原因 | `projectLibraryStore.prepareAutopilotQueue/startAutopilotQueue/pauseAutopilotQueue/resumeAutopilotQueue/cancelAutopilotQueue/*QueueRow` | `tests/store/s3-multi-book-queue.test.ts` 6 项；`verify-product-ux` 活动页面清单 |
| `ui/components/SubmissionBatchPanel.vue` | 作品库内嵌 | S3-4 批量导出与投稿清单：默认导出位置、勾选有正式提交章节的作品、导出全书、展示导出路径/校验值/逐平台门槛与一致性中文说明 | `projectLibraryStore.loadBatchExportDirectory/runSubmissionBatchExport/batchExportResult` | `tests/store/s3-submission-batch.test.ts` 4 项；`verify-product-ux` 活动页面清单 |
| `ui/pages/CreationLaunch.vue` | `/projects/new` | `title, idea, mode, platform, length, forbidden, tags`；市场模式选机会或手填 source/material；S1-B 全自动模式可勾选「创建后自动开始写作」、目标章数、卷末自动交接 | `project_create_from_idea`、`project_create_from_market`、市场查询/刷新；创建成功带 `autostart/targetChapters/autoHandoff` 进入写作页 | 市场创建可选 `marketSourceDigest` 未带；来源不完整时提交不可用 |
| `ui/pages/MarketStrategy.vue` | `/market` | 市场看板/平台机会列表、刷新、选定机会、手填资料入口 | `market_refresh`、`market_opportunity_select`、市场查询 | 机会来源/新鲜度由 `market_source.rs` 校验 |
| `ui/pages/PitchReview.vue` | `/directions` | 展示三份方向卡、采用/组合/重生成；确认采用 | `story_directions_generate`、`pitch_regenerate`、`pitch_select` | 2026-12-22 P0-02 已修：只有 `pitch_select` 回执 `committed` 才跳转，无 350ms 定时器 |
| `ui/pages/StorySetup.vue` | `/setup` | 故事核心/前提/角色/世界等字段，保存设定 | `story_setup_save` | 与故事合同/StoryBible 衔接；有 `presentation/craftSetup.ts` 辅助 |
| `ui/pages/CraftSetup.vue` | `/craft` | 故事底稿候选生成/编辑/确认；风格卡生成/确认；范文粘贴保存 | `story_bible_generate`、`story_bible_confirm`、`style_card_generate`、`style_card_confirm`、`style_sample_save` | 风格卡确认前端校验偏弱；后端 `craft_setup.rs` 为权威 |
| `ui/pages/OpeningReady.vue` | `/opening` | 开篇准备摘要、是否开始创作开篇 | `opening_ready`、`opening_start_creating` | 开篇三章走正常生产；`OPENING_CHAPTER_COUNT=3` |
| `ui/pages/ProductionCenter.vue` | `/production` | 写作区：S1-B 页首 `AutoPilotPanel`；当前章/进度/三章概览/费用/规则；`production_start` 可选 `chapterLengthRange`、重试/修订字段；暂停/恢复/取消/追加额度；签约评估/平台确认；总纲修订；线程责任调整；闸门策略/修复；带 `autostart=1` 进入时自动开始并清理查询参数 | `production_start`、`production_pause/resume/cancel`、`production_reset_chapter_quota`、`opening_evaluate`、`signing_confirm`、`book_plan_revise`、`thread_responsibility_adjust`、`gate_policy_update`、`repair_*`、`autopilot_run`（经 store 步进） | 2026-12-22 P0-04 已移除前端伪 `skillsEnabled`；修订续跑显示被修订章 |
| `ui/pages/VolumeManager.vue` | `/volumes` | 卷列表/卷意图/卷路线生成与查看；创建下一卷规划 | `planning_create_volume_intent`、`volume_plan` 等 | 无目标/路线时给分卷入口；部分完成续编译 |
| `ui/pages/VolumeWorkspace.vue` | `/volumes/:volumeId` | 卷工作区任务/退出条件/章节准备；重试方向；关卷/交接；准备下一章章纲、确认中断、编译章纲 | `volume_retry_direction`、`volume_close`、`volume_handoff`、`planning_prepare_next_chapter`、`planning_confirm_interrupted`、`planning_compile_chapter_plan` | 关卷/换卷待真实验收；`VolumePlanningProgress` 展示阶段 |
| `ui/pages/DecisionInbox.vue` | `/decisions` | 待决定列表：剧情事实确认、修订决定、认知知悉、记忆纠正；按关联跳阅读/写作 | `decision_submit`、`chapter_revision_confirm`、`memory_correction_add` 等 | 只保留作者可行动项；旧稿决定过期提示 |
| `ui/pages/ManuscriptReader.vue` | `/read` | 按卷/章读正式正文、版本切换/逐句对照、TXT 导出；写修订意见并选「改这一章」或「只影响后面」；影响清单；追加额度重试 | 阅读/版本查询、`change_request_create`（结构正确路径）、`chapter_revision_confirm`、`impact_preflight`、`production_start(revision)`、`memory_correction_add`、`create_export` | 默认落最新有正文章；修订额度不足直接说明 |
| `ui/pages/CanonGraph.vue` | `/graph` | 作品实体/关系图谱只读展示与布局；发起设定修订提案 | 图谱查询；真实 `change_request_create{changeRequestId,changeType:'CHANGE',scope:'PROJECT',summary,reason,requestedChange}` → `impact_preflight` → `/projects/:id/history` | 2026-12-22 P0-01 已修；失败保持抽屉；`fx3-canon-graph` 5 项通过 |
| `ui/pages/LongFormHealth.vue` | `/health` | 长篇健康 8 因子/来源/趋势只读页，按因素/严重度筛选 | `query_book_health`、`query_book_health_factor_sources` | 无模型；高级模式显示来源细节 |
| `ui/pages/WorkMemory.vue` | `/projects/:id/memory` | 作品记忆页：正式/暂存细节、写腻、写作规矩与更正、最近事件 | `projectStore.loadMemory`、`queryMemoryView`（`query_memory_view`） | 2026-12-23 P4 新增；原误列在 §7.3 |
| `ui/pages/Completion.vue` | `/completion` | 完结准备：逐项检查、六态、完结合同创建、正式完结 | `endgame_contract_create`、`complete_book`、完结状态查询 | 硬性待完成项显示待处理；正式完结未验 |
| `ui/pages/HistoryCenter.vue` | `/history` | 历史与变更中心：变更请求/影响预检/Retcon/决定/应用/依赖 bootstrap/已处理决定；S1-B 新增「自动驾驶」筛选与统计卡，展示自动动作与停下原因 | change/impact/retcon/decide/apply/bootstrap 查询与命令、`query_history(kind=AUTOPILOT)` | 与 `b12RetconFlow.ts` 配合；变更绑定作品/版本 |
| `ui/pages/SettingsPage.vue` | `/settings` | 模型服务商/密钥/模型列表/测试；写作规矩/纠正/撤销；预算/默认长度；备份/恢复/完整性/维护态 | 设置读写、`provider_list_models`、`provider_test`、规则/纠正命令、备份恢复/完整性查询 | 切换接口后未保存密钥清空；备份恢复经 `backupRestore.ts` |
| `ui/pages/ProjectOverview.vue` | `/projects/:id` | 首页概览：S1-B 嵌入 `AutoPilotPanel`；当前卷/进度/成本/待决定/下一步与快捷入口 | 作品概览查询、作品库查询、自动创作状态查询 | 下一步文案由 `homeNextStep.ts` |
| `ui/pages/RealLlmGate.vue` | `/real-llm-gate` | 验收专用：显式 `VITE_REAL_LLM_UI_GATE=true` 才展示，启动真实 UI 验收流程 | 调 `FrontendPort` 验收命令 | 不属作者日常页面；标题/技术字段可例外 |
| `ui/pages/realLlmGateFixture.ts` | — | 真模 UI 验收夹具数据/步骤辅助 | 被 `RealLlmGate.vue` 使用 | 仅验收测试 |
| `ui/pages/ProjectAssistant.vue` | `/assistant`（重定向） | 旧独立助手页：问题输入与呈现 | 助手查询 | 2026-12-22 P1-03：保留为 B11/B12 证据脚本的静态核对夹具，路由已重定向，正式入口为 `ProjectAssistantDock`；不重新挂载 |
| `ui/pages/UnavailableFeature.vue` | — | 未引用占位页 | — | 已于 2026-12-22 P1-03 删除；`verify-product-ux` 不再列该路径 |

### 7.2 组件（19 个，含 `AppShell.vue`）

| 文件 | 职责 | 连接 |
| --- | --- | --- |
| `ui/components/AppShell.vue` | 应用外壳/导航/当前作品/写入锁横幅/助手侧栏插槽 | `router.ts`、`projectStore`、`ProjectAssistantDock` |
| `ui/components/AutoPilotPanel.vue` | S1-B 自动创作面板：模式切换（全自动/导演）、目标章数与卷末交接配置、开始/继续/暂停/取消、进度与调用/花费、预算调整、停止原因与下一步、最近自动动作 | `projectStore`（`autopilotStatus`/自动创作循环/模式与预算保存）、`CommandFeedback`、`production_center`/`autopilot_run`/`settings_save` | 写作页与作品概览共用；每 5 秒只读刷新状态 |
| `ui/components/ProjectAssistantDock.vue` | 项目助手侧栏：问答、步骤/引用（含作品记忆）、核对点、切换作品清会话、受限修复授权 | `assistantPresentation.ts`、`assistantIntent.ts`、`projectStore`、助手/repair 命令 |
| `ui/components/ProjectSwitcher.vue` | 顶部切换作品弹窗 | `projectLibraryStore`、`projectStore`；2026-12-22 P1-03 已接入 `AppShell` 顶部标题入口 |
| `ui/components/BaseDrawer.vue` | 抽屉基础组件 | 页面高级面板/详情 |
| `ui/components/BaseModal.vue` | 模态框基础组件 | 确认类交互 |
| `ui/components/ChapterLengthPicker.vue` | 章节字数区间选择/显示 | `presentation/chapterLength.ts`、写作/设定表单 |
| `ui/components/CommandFeedback.vue` | 命令进度/成功/失败/回执统一反馈 | `projectStore` 命令状态、`productLanguage` |
| `ui/components/ContinuityPanel.vue` | 连续性/待确认问题列表与操作 | `presentation/continuity.ts`、写作/待决定 |
| `ui/components/LoadingBlock.vue` | 加载占位 | 各页 |
| `ui/components/MetricCard.vue` | 指标卡（章数/成本/字数/待决定等） | 作品库/概览/健康 |
| `ui/components/NarrativeValidation.vue` | 叙事确认/验证结果展示 | `productionRunState`、写作页 |
| `ui/components/PageHeader.vue` | 页面标题/返回/操作区 | 各页 |
| `ui/components/ResumeConditionFields.vue` | 续跑/恢复条件表单字段 | `presentation`、恢复/规划页 |
| `ui/components/RuntimeBanner.vue` | 运行中/暂停/失败/维护/写入锁横幅 | `productionRunState.ts`、`projectStore` |
| `ui/components/VolumePlanningProgress.vue` | 卷规划阶段进度/部分完成重试提示 | `volumePlanningOrchestration.ts`、卷页 |
| `ui/components/WriteLockBanner.vue` | 单写锁/命令重试冲突提示 | `projectStore` 写锁状态、`REVISION_CONFLICT` 重试提示 |

### 7.3 表现层/领域辅助（`ui/presentation`，19 个文件）

| 文件 | 职责 | 被谁使用 |
| --- | --- | --- |
| `productLanguage.ts` | 内部错误码/字段/状态→作者语言总映射 | 全部页面/组件 |
| `homeNextStep.ts` | 首页下一步决策（当前停点、入口） | `ProjectOverview.vue` |
| `productionRunState.ts` | 生产运行状态/当前章/候选挂起/主按钮语义 | `ProductionCenter.vue`、`RuntimeBanner.vue` |
| `chapterQuota.ts` | 单章额度/追加额度文案与状态 | 写作/阅读/Decision |
| `chapterLength.ts` | 字数区间解析/展示 | `ChapterLengthPicker.vue`、相关页 |
| `progress.ts` | 卷/章/任务进度格式化 | 作品库/概览/卷页 |
| `workspaceAreas.ts` | 工作区导航/区域入口定义 | `AppShell.vue`、路由相关 |
| `projectLabels.ts` | 作品/卷/状态标签 | 作品库/概览 |
| `healthLanguage.ts` | 健康因子/严重度/趋势作者文案 | `LongFormHealth.vue` |
| `assistantPresentation.ts` | 助手回答/步骤/引用/支持程度呈现（风险等级、草案对照、作品记忆依据） | `ProjectAssistantDock.vue`、旧助手页 |
| `workMemoryPresentation.ts` | 作品记忆页中文映射（类别/章节/主体/标题/空态） | `WorkMemory.vue` |
| `assistantIntent.ts` | 助手前端意图/快捷问题辅助 | 助手侧栏/旧页 |
| `jarvis.ts` | 全应用/作品双作用域 Jarvis 简报、确定性意图与导航、运行报告问答摘要 | `AppShell`/`ProjectAssistantDock.vue` |
| `decisionWorkspaces.ts` | 待决定分组/关联工作区/处理动作 | `DecisionInbox.vue` |
| `continuity.ts` | 连续性问题/证据展示格式 | `ContinuityPanel.vue`、叙事验证 |
| `craftSetup.ts` | 设定/底稿/风格卡表单视图模型 | `StorySetup.vue`、`CraftSetup.vue` |
| `providerPresets.ts` | 七家服务商预设/端点/模型提示 | `SettingsPage.vue` |
| `textDiff.ts` | 版本逐句/段落差异算法 | `ManuscriptReader.vue` |
| `canonGraphLayout.ts` | 图谱节点/边布局与筛选 | `CanonGraph.vue` |

### 7.4 其余前端基础设施/流程/状态/样式（含全部剩余文件）

| 文件 | 职责 | 连接/备注 |
| --- | --- | --- |
| `main.ts` | Vue 应用挂载、Pinia、router | 入口 |
| `App.vue` | 根组件/全局提示/壳 | `AppShell.vue` |
| `env.d.ts` | Vite 环境类型声明 | — |
| `app/router.ts` | 见 §7.1 路由表 | 新增页同步 |
| `app/providers/runtimePort.ts` | 运行时端口抽象：Tauri→E2E HTTP 桥→demo 回退选择 | 依据环境变量/宿主切换 |
| `infrastructure/tauri/frontendPort.ts` | `FrontendPort` 的 Tauri `invoke` 实现，前端命令↔后端命令映射；S1-B 新增 `query_autopilot_status` 与 `runAutopilot`；S3-1/S3-4/S3-5/LIVE-CH01-14 新增 `runAutopilotQueue`、`exportSubmissionBatch`、`queryWorkRunReport`、`exportWorkRunReport`、`zhuque_result_record` 及导出目录选择 | 正式桌面唯一真实通道；2026-12-31 复核：`run_autopilot_queue`/`export_submission_batch`/`query_work_run_report`/`export_work_run_report` 走 `invokeQuery` 无合同 schema 校验 |
| `infrastructure/tauri/README.md` | Tauri 适配说明 | 文档 |
| `infrastructure/browser-demo/demoPort.ts` | 浏览器内存 Demo 端口；未知命令 default 返回 failed 与不支持提示 | 2026-12-22 P1-01 已清理 6 个无后端命令分支（D-05 关闭）；P0-01 图谱载荷已修正 |
| `infrastructure/browser-demo/fixtures.ts` | Demo 内存夹具数据 | 仅演示/浏览器开发 |
| `application/contracts.ts` | 前端 **68** 种命令类型/载荷类型声明（含 `autopilot_run`、`run_autopilot_queue`、`export_submission_batch`、`zhuque_result_record`、导出目录选择等；合同枚举 70 项，多 `signing_retry`/`planning_finalize_book_plan` 内部别名） | 2026-12-22 P1-01 删除 6 个无 Rust 实现声明；`b02-capability-coverage` 校验每个命令存在后端 handler（D-05 关闭） |
| `application/endgameMapping.ts` | 完结状态/检查项映射 | `Completion.vue` |
| `generated/contracts/index.ts` | 生成合同导出 | 与 contracts/schemas 同步 |
| `generated/contracts/schemaVersions.ts` | 前端 schema 版本常量 | 改动 schema 重新生成 |
| `generated/contracts/types.ts` | 前端生成类型 | 业务类型以此为准 |
| `generated/contracts/validators.ts` | 前端生成的合同 Ajv 校验资产 | 2026-12-22 P1-03 明确保留为生成合同校验资产（供工具/测试，不冒充生产运行时），见 D-08 关闭记录 |
| `production/skills/runtime.ts` | 前端 v1.2.0 skills registry 封装 | 2026-12-22 P1-03 注明仅作 B10 契约测试夹具，未被生产 UI/store 引用；不代表主链 v2 技能（D-08 关闭） |
| `ui/flows/readerRevision.ts` | 阅读页修订流程：意见→改本章/影响后文→影响预检→修订生产→继续原意见→额度追加 | `ManuscriptReader.vue`、`projectStore` |
| `ui/flows/backupRestore.ts` | 备份恢复/维护态/完整性流程 | `SettingsPage.vue` |
| `ui/flows/b12RetconFlow.ts` | 变更/Retcon 历史中心流程（影响预检/决定/应用） | `HistoryCenter.vue` |
| `ui/flows/resumeCondition.ts` | 续跑/恢复条件 UI 流程辅助 | 写作/卷规划 |
| `ui/runtime/productionRuntimeSync.ts` | 生产运行时同步/状态投影刷新 | `ProductionCenter.vue`、`projectStore` |
| `ui/runtime/volumePlanningOrchestration.ts` | 卷规划多步编排（意图→路线→章节计划） | `VolumeManager.vue`、`VolumeWorkspace.vue` |
| `ui/runtime/volumePlanningRuntimeSync.ts` | 卷规划运行时同步 | 卷页面 |
| `ui/stores/projectStore.ts` | 当前作品状态、命令队列/幂等/写锁/自动重试（`REVISION_CONFLICT` 重读重发）、`advancedMode`、运行时同步入口；S1-B 新增自动创作状态/步进循环（`loadAutopilot`/`runAutopilot`/`pauseAutopilot`/`cancelAutopilot`）、暂停章节续写、模式切换与预算保存（经 `settings_save`），自动创作进行中纳入写锁并允许既有暂停/取消控制 | 几乎所有页面，`AutoPilotPanel.vue` |
| `ui/stores/projectLibraryStore.ts` | 作品库列表/筛选/创建/生命周期操作状态；S3-1 多书自动队列（逐轮循环/单项控制/全局暂停恢复取消）、S3-4 批量导出与投稿清单状态与导出目录读取 | 作品库/切换器/CreationLaunch/AutoPilotQueuePanel/SubmissionBatchPanel |
| `ui/projections/README.md` | 投影读取说明 | 文档 |
| `ui/styles/tokens.css` | 设计 token/颜色/间距/字体变量 | 全站 |
| `ui/styles/base.css` | 基础重置/排版 | 全站 |
| `ui/styles/components.css` | 通用组件样式 | 全站 |
| `ui/styles/pages.css` | 页面级样式 | 各页 |
| `ui/styles/prototype-shell.css` | 应用壳/导航/侧栏布局 | `AppShell.vue` |
| `ui/styles/responsive.css` | 响应式断点 | 全站 |
| `ui/styles/motion.css` | 动效/过渡 | 全站 |
| `ui/styles/index.css` | 样式汇总入口 | `main.ts` |

## 8. Skills 地图（两套并存，不要混淆）

| 套件 | 文件/加载 | 数量与结构 | 谁在用 | 注入点/预算 | 当前注意点 |
| --- | --- | --- | --- | --- | --- |
| v2.0.0（主章节链） | `creative-skills/v2.0.0/README.md` + `skills/<name>/SKILL.md`；**编译期嵌入**到 `skills_v2.rs`（`include_str!`） | 47 个 `SKILL.md`；front matter 含 `stage`/`signals`/场景类型等 | `skills_v2::select_for_step` 经 `chapter_craft::guidance` 进入 `PLAN_CHAPTER_CRAFT`/`RENDER_CHAPTER_CRAFT` 的 `craftGuidance` | 按 stage/signals 匹配；阶段预算：`chapter_plan`/`book_plan` 5000，`render`/`volume_plan` 4000，`story_setup`/`review`/`rewrite` 3000，其他 1500 | 2026-12-22 P0-04 已移除前端伪 `skillsEnabled`；v2 Skills 始终按阶段/信号注入，无作者开关；修改技能后需重新编译（嵌入） |
| v1.2.0（B10/签约/助手/终局） | `creative-skills/v1.2.0/`（清单/SHA/分类目录）→ `skill_deployment.rs` 校验 → `creative_skills.rs` 加载 | 45 个 skill，7 类；`SkillBundleLoader` | `query_b14_skill_runtime`（S44/S45）、B10 测试、`signing.rs`（S35 签约技能）、`endgame`/助手等方法辅助上下文；**不直连 DB** | `select_creative_skills` → `load_selected` → `build_method_guidance` / `build_skill_task_context` / `build_endgame_skill_task_context`；输出经 `normalize_skill_output`/`evaluate_narrative_quality` | `src/production/skills/runtime.ts` 只是前端封装，未被生产 UI/store 引用（D-08）；修改需同步 `scripts/generate-skill-deployment-manifest.mjs` 清单校验 |
| 前端旧运行时/残留 | `src/production/skills/runtime.ts`（测试夹具） | — | 无生产引用 | 仅前端封装，保留给 B10 契约夹具 | 原 `ProductionCenter`/`readerRevision`/`RealLlmGate` 伪 `skillsEnabled` 已于 2026-12-22 P0-04 移除；`runtime.ts` 已注明保留理由（P1-03） |

**技能相关的文件积木**：`skills_v2.rs`（v2 匹配/预算）← `chapter_craft.rs`（构造 `craftGuidance`、规则发现词汇）← `production.rs`（放入提示词输入，受 `provider_visible_input` 白名单保留 `craftGuidance`）。另一条：`skill_deployment.rs`（完整性）← `creative_skills.rs` ← `commands.rs`/`signing.rs`。

## 9. 表单/命令 → 后端 → 数据落点（高频索引）

| 页面/操作 | 前端命令 | 后端处理（`commands.rs` → owner） | 主要读写对象 |
| --- | --- | --- | --- |
| 新建作品（创意/市场） | `project_create_from_idea` / `project_create_from_market` | `project_entry::{commit_initial,commit_initial_with_market_source}` → commit | 项目条目、来源快照、catalog/项目 DB |
| 市场刷新/选机会 | `market_refresh`、`market_opportunity_select` | `market_source.rs` + `project_entry::commit_market_refresh/commit_market_opportunity_selection` | 市场机会/来源制品、选择回执 |
| 故事方向 | `story_directions_generate`、`pitch_regenerate`、`pitch_select` | `commands.rs` → `GENERATE_STORY_DIRECTIONS` + project_entry 语义 | 方向候选/正式 pitch、代次绑定 |
| 设定/底稿/风格 | `story_setup_save`、`story_bible_generate/confirm`、`style_card_generate/confirm`、`style_sample_save` | `craft_setup.rs`、`style_card.rs`、`repositories/craft.rs` | 故事合同、StoryBible 制品、风格卡、`style_samples` 本地表 |
| 开篇启动 | `opening_ready`、`opening_start_creating` | `project_entry.rs` + `production.rs` | 开篇 3 章生产作业/正式章 |
| 签约 | `opening_evaluate`、`signing_confirm` | `signing.rs`（规则 + `OPENING_SIGNING_EVALUATION` + S35 + `model_cost`） | 评估回执、平台确认、模型账本 |
| 规划 | `planning_create_volume_intent`、`volume_plan`、`planning_prepare_next_chapter`、`planning_compile_chapter_plan` | `planning.rs`、`book_direction.rs`、`production.rs` PLAN | `book-plan.r1`、卷意图/路线、`chapter-plan.r2` |
| 章节生产 | `production_start` | `production.rs::run_chapter_production_inner` → `commit/*` | 章节、候选/审计/质量报告、生产回执、事实/记忆同步 |
| 暂停/恢复/取消 | `production_pause`、`production_resume`、`production_cancel` | `production.rs` + `repositories/runtime.rs` + `project_db/mod.rs` 控制锁 | 作业状态/检查点/租约 |
| 追加本章额度 | `production_reset_chapter_quota` | `commands.rs` + `repositories/production.rs` | 本章额度状态/记录 |
| 待决定处理 | `decision_submit`、`chapter_revision_confirm`、`memory_correction_add` | `repositories/production.rs`、`commit/final_gate.rs`、`work_memory` | 决策状态 RESOLVED/OUTDATED、记忆纠正 |
| 阅读/修订 | 阅读/版本查询、`change_request_create`、`impact_preflight`、`production_start(revision)`、`create_export` | `repositories/ops.rs`、`repositories/export.rs`、`production.rs`、`change_retcon.rs` | 正式版本/历史、修订意见、影响清单、TXT 文件与回执 |
| 历史/Retcon | 变更/影响/决定/应用/bootstrap 查询与命令 | `change_retcon.rs` → `repositories/change_retcon.rs` | 变更请求、依赖边/快照、应用回执 |
| 图谱/健康 | canon 查询、`query_book_health*` | `repositories/ui_projection.rs::canon`、`health/mod.rs` | 只读投影；图谱修订入口 P0-01 已改用真实变更契约 |
| 关卷/换卷 | `volume_close`、`volume_handoff`、`volume_retry_direction` | `volume_lifecycle.rs` → `repositories/volume_lifecycle.rs` | 卷退出/交接记录、目标卷方向/路线 |
| 完结 | `endgame_contract_create`、`complete_book`、状态查询 | `endgame.rs` → `repositories/endgame.rs`、commit | 完结报告/状态、六项检查 |
| 备份/恢复/完整性 | 设置页查询/恢复命令 | `project_db/mod.rs`、`repositories/ops.rs`、`backupRestore.ts` | 备份文件、维护态、恢复回执 |
| 设置/凭据/模型测试 | 设置读写、`provider_list_models`、`provider_test` | `provider.rs`、`repositories/provider.rs` | 设置、凭据元数据（密钥在 OS 存储）、测试结果 |
| 项目助手 | 助手问答/会话查询、`repair_plan_create/authorize/execute` | `assistant_intent.rs`、`assistant_answer.rs`、`repair.rs` | 只读查询结果、回答引用、修复授权/回执 |

> 完整前端命令类型声明见 `src/application/contracts.ts`（66 种；P1-01 清理后），完整后端匹配见 `src-tauri/src/commands.rs` 的 `execute_command_impl`/`handler()`。`b02-capability-coverage` 静态校验声明与后端 handler 一一对应（D-05 已关闭）。

## 10. 数据、回执、错误码与表边界

- **每作品一库**：`src-tauri/migrations`（冻结 0001–0006，0021 删除 19 死表，仅留 `arcs` 占位）；107 张表状态/读写归属/死表半接表以 [TABLE_MAP.md](TABLE_MAP.md) 为唯一权威。写入表前先在 `TABLE_MAP` 查到对应 repositories；投影表不得反向成为权威。
- **权威层→回执层→运行预算层→投影层**：正式章/事实/设定/规划为权威；`CommitBundleV2` 回执/门证书/审计/质量报告为提交层；`jobs/job_checkpoints/model_runs/model_cost` 为运行预算层；`ui_projection`/健康/作品库为派生投影。
- **半接表**：`canon_timepoints`（0 写入，时间在 `canon_events`）、`planning_state_ledger_index`（义务/伏笔 id 恒空）、`quality_trend_projection`（只读不写）。改动这三处需先明确冻结或接通。
- **关键错误码索引**（在 `productLanguage.ts` 统一映射，不要在页面直接展示原始码）：

| 错误码/状态 | 来源 | 含义/排查 |
| --- | --- | --- |
| `B08_PROVIDER_NOT_CONFIGURED` | `production.rs` | 未配置模型/网关不可用；先查设置与凭据绑定 |
| `B08_BODY_INTEGRITY` / `B08_TEXT_INTEGRITY` | `production.rs` / `chapter_craft.rs` | 正文出现 JSON 花括号/围栏/转义/拼接、引号/括号残缺、连续重复段；回 CANDIDATE 修正 |
| `B08_ESTABLISHED_FACT_CONFLICT` | `production.rs` / `chapter_craft.rs` | 改写后仍与前文数量/日期/寿元冲突；看 `hard_fact_findings`/`priorChapters` |
| `B08_PLAN_UNFULFILLED` | `production.rs:6372-6380`（字面判定停用） | 计划落地观察口径：真实提供方不发起观察调用、不阻断提交；需求已于 P0-03 对齐 |
| `B08_NARRATIVE_REVIEW_REQUIRED` | `production.rs` | 叙事确认扣章，候选挂起；看 `confirmNarrativeIssues` 与原文 |
| `B12_INVALID` | `change_retcon.rs` | 变更请求字段/版本无效；图谱页已于 P0-01 按真实字段提交 |
| `REVISION_CONFLICT` | `project_db/mod.rs`/`commands.rs` | 修订号冲突；`projectStore` 重读当前修订号自动重发一次，二次仍冲突才提示作者 |
| `IPC_UNSUPPORTED` | `frontendPort`/Demo | 前端命令无后端处理；P1-01 后 Demo 未知命令明确失败，不再伪装成功，并已清除无后端声明；历史签名见 D-05 关闭记录 |
| `MODEL_*`（预算/额度/输出合同等） | `model_cost.rs`/`provider.rs`/`model_output.rs`/`production.rs` | 先看 `job_checkpoints` 的具体 capability 与错误，再查月度保护/单章 16 额度/合同重发 |

## 11. 测试地图（离线优先，真模显式开启）

| 范围 | 位置/文件 | 说明 | 本轮是否运行 |
| --- | --- | --- | --- |
| Rust 单元/库测试 | `src-tauri/src/**` 内 `#[cfg(test)]`；命令 `cargo test --lib` | 历史记录：679 项（WRITE-06）→ 691（2026-12-24）→ 707（2026-12-27）→ **771**（2026-12-31 LIVE-CH01-10 记录） | 未重新运行（本轮只读审查，未改代码） |
| 生产/规则夹具 | `src-tauri/tests/craft_v3_*`（9 个：planning/plan_checks/plan_r2/contracts/setup/style_card/prose_rules/writing/facts 等）、`b08_h03*`、`write01_revision_decision.rs`、`humanity_replay.rs`/`humanity_repair.rs`/`humanity_guard_replay.rs`、`s3_work_run_report.rs`、`p4_assistant_memory_plan.rs`、`chapter_version_read.rs` | 覆盖章纲、合同、风格、文风、事实、质量、额度、修订决定、人味代理/改写守卫、运行报告、助手记忆、版本读取 | 未运行 |
| 工作记忆 | `src-tauri/tests/wm1_work_memory.rs`、`wm2_owner_corrections.rs`、`wm3_memory_view.rs` | 派生/写腻/召回/纠正/视图/3000 章性能 | 未运行 |
| 批次集成 | `b01_*`（6）、`b02_*`（2）、`b03_*`（2）、`b04_*`（3）、`b05_narrative.rs`、`b06_h01.rs`、`b07_*`（3）、`b09_h04*`（2）、`b10_*`（2）、`b11_project_entry.rs`、`b12_*`（3）、`b13_*`（5）、`b14_*`（4）、`project_*`（4）、`rp1_repetition.rs`、`commit_integration.rs`、`assistant_answer.rs`、`ld1_model_output.rs`、`p01_provider.rs`、`xiaomi_app.rs`、`support` 等共 **103 个 `.rs`（顶层 87）** | B01–B14 离线验收门、规模/负向/恢复/合同/数据面 | 未运行 |
| 真实模型（显式、计费） | `real_provider_three_chapters.rs`、`real_provider_assistant_intent.rs`、`real_provider_assistant_answer.rs`（`#[ignore]` + 环境变量）；`real_ipc_e2e.rs` 的 live 用例 | 默认不跑；必须显式授权/配置，项目已花数百元，勿随手跑 | **禁止本轮运行** |
| 离线回放 | `fx17_real_replay.rs` | 录制回放，不产生模型费用 | 未运行 |
| Node/Vitest | `tests/` **129 个测试文件**（62 个 `.test.mjs` + 67 个 store `.ts`，2026-12-31 复核）；`package.json`：`npm test` = `node --test tests/*.test.mjs tests/contracts/*.test.mjs && vitest run tests/store`；`npm run verify` 架构/模块边界；`npm run verify:contracts` 合同夹具/哈希/drift；`npm run typecheck` | 前端 store/表现层/合同/产品 UX/架构门禁；2026-12-22 P0 后实测：Node 386 项中 385 通过/0 失败（1 跳过），Vitest 60 文件 342 项通过；`npm run verify` PASS；历史 384/325 记录作废 | 2026-12-22 P0 已验证（不含真模） |
| 证据/验收脚本 | `scripts/verify-*`、`scripts/run-*-evidence-gates.mjs`、`scripts/assemble-*`、`scripts/generate-*-acceptance.mjs` | 批次证据生成/打包；真实运行证据在 `docs/development/verification/`、`docs/development/baselines/` | 未运行 |

> **测试通过 ≠ 问题全部解决**：现有测试多为确定性夹具与离线契约，前端 Demo 会伪装命令成功；真实模型输出形状、文风与朱雀检测、GUI 真实点击与关卷/换卷/完结仍需正式验收。

## 12. 维护规范（所有 agent 必读）

### 12.1 改动前必读（AGENTS.md 强制）
1. `docs/development/PRODUCT_REQUIREMENTS_CURRENT.md`（需求与验收口径）
2. `docs/architecture/Narrative_Runtime_Architecture_Amendment_R1_FROZEN.md`（架构权威）
3. `docs/development/CODE_MAP.md`（现有摘要）→ 本文件（详细地图）
4. `docs/development/TABLE_MAP.md`（表台账）
5. 涉及生产/闸门/提示词/记忆/健康/规划时，再读 `PRODUCTION_RULES.md`、`WORK_MEMORY_DESIGN.md`、`B13_HEALTH_POLICY_R1.md` 等。

### 12.2 何时必须更新本文件
- 新增/删除/重命名 Rust 或前端文件；新增命令/路由/能力/输出合同/技能；修改闸门/错误码/阶段/额度/上下文上限；改变表读写归属或表状态；修复 D-01~D-09 或发现新的需求-代码偏移。
- 更新时最少同步：①本文件对应文件表/索引；②`CODE_MAP.md` 顶部保留指向本文件的指针与变更日期；③涉及表时同步 `TABLE_MAP.md`；④需求行为变化同步 `PRODUCT_REQUIREMENTS_CURRENT.md`；⑤进度/修复记录同步 `PROJECT_PROGRESS.md`/`REPAIR_PLAN.md`；⑥`REQUIREMENTS_TASK_PROGRESS.md` 状态。

### 12.3 重新采集快照的只读命令（不要靠记忆）
```bash
# 文件清单
find src-tauri/src -name '*.rs' | sort
find src -type f ! -name '.gitkeep' | sort
find src-tauri/tests -name '*.rs' | sort
find tests -type f \( -name '*.test.*' -o -name '*.spec.*' \) | sort

# 生产阶段/模型能力/额度/提示词回归
rg -n 'update_stage\(|CHAPTER_RUN_ALLOWANCE|provider_visible_input|judges_plan_landing' src-tauri/src
rg -n '^fn structured_prompt|\"(RE|PLAN|AUDIT|CHECK|CONFIRM|VERIFY|SELECT|REWRITE|ADJUST|CUT|REVIEW|GENERATE|OPENING|CLASSIFY|COMPOSE|DRAFT|TEST|REPAIR)_[A-Z_]+\"' src-tauri/src/provider.rs

# 前端命令/路由
rg -n 'path:|name:' src/app/router.ts
rg -n 'export type CommandType|interface Command' src/application/contracts.ts

# 合同漂移/技能资源（只读检查）
npm run contracts:drift-check
npm run verify:skill-resources
```
> 运行会写文件/产生费用的命令（如真实模型、证据打包、迁移）不属于只读检查；本轮不执行。

### 12.4 新增文件的接线清单（像拼积木）
- 新后端领域：`lib.rs` 声明 mod → `commands.rs` 校验/分发 → 调 owner → `repositories/*` SQL（先登记 `TABLE_MAP.md`）→ 合同 `contracts/schemas` → 重新生成 `generated/*`（`npm run contracts:generate`）→ 测试。
- 新前端页面：`routes` + `ProjectLibrary/AppShell` 入口 → 页面只通过 `projectStore`/`FrontendPort` 发命令 → 作者语言放 `presentation/*` → `frontendPort.ts` 映射 + `contracts.ts` 声明（若后端未实现，禁止让 Demo default 假成功）。
- 新模型能力：`contracts/model-output`（如结构化）→ `model_output.rs` → `provider.rs::structured_prompt` + 回归列表 → `provider_visible_input` 白名单（若生产链）→ 调用方输入/输出处理 → 测试与验收脚本。

## 13. 维护记录与已知地图缺口

- **2026-12-22**：创建本文件；基于全仓只读扫描（70 Rust 源文件、89 前端非空文件、95 Rust 测试文件、120 Node/Vitest 文件、147 contracts 文件、v1.2.0 45 技能/v2.0.0 47 文件）；未改源码、未调真实模型、无新增费用。
- 本轮发现的地图/实现缺口 D-01~D-09 详见 [REQUIREMENTS_TASK_PROGRESS.md](REQUIREMENTS_TASK_PROGRESS.md) §11。**2026-12-22 P0 已解决 D-01（图谱契约）、D-02（移除伪 skills 开关）、D-03（质量四维 r2 文档/注释）、D-04（需求改为观察口径）及 P0-02（PitchReview 确认方向只在提交后跳转）**。
- **2026-12-22 P1 已解决 D-05~D-09**：P1-01 清理 6 个无后端命令与 Demo 假成功；P1-02 为 31 个模型能力建立输入白名单并缩短 PLAN/RENDER 提示词（16,071/11,124 字符）；P1-03 清理 `RECONCILE`/不可达 `production_start`、提示词回归覆盖 31/31、`ProjectSwitcher` 接线、删除 `UnavailableFeature`、标注 `ProjectAssistant.vue`/`runtime.ts` 夹具保留理由；P1-04 完成等待决定同口径/风格确认校验/市场来源摘要/质量四条与版本列表测试；P1-07 明确冻结半接表并补 3000 章记忆测试。P1-05（WRITE-03 真实验收）与 P1-06（WRITE-05 朱雀）保留真实/外部条件，详见 REPAIR_PLAN 执行结果。

### 2026-12-22 P2-02 / P3-01 维护记录

- P2-02 页面映射：`PitchReview.vue` 战略/约束状态用 `setupStateLabel`（不显示 `currentBookPlanVersion/currentMainContractVersion`）；`ProductionCenter.vue` `productionLoadError` 经 `productErrorMessage`；`SettingsPage.vue` 时间经 `productTimeLabel`、版本“第 N 版”；`LongFormHealth.vue`/`Completion.vue` 动态文本经 `sanitizeProductText`；`CommandFeedback.vue` 普通视图无 token/字节/来源明细（`data-context-budget-hint` 替代）；`NarrativeValidation.vue` 的 token/字节/原始范围仅 `props.advanced`；`productLanguage.ts` 普通/高级 `contextBlockerMessage` 分流并补全 40+ 常见错误文案。
- P3-01：`src` 无未说明未引用文件；`ProjectAssistant.vue`（B11/B12 静态证据夹具）、`production/skills/runtime.ts`（B10 测试夹具）、`generated/contracts/validators.ts`（生成合同资产）保留理由已记录；`productLanguage.ts` legacy 硬上限解析保留兼容；地图新鲜度头已更新。验证：Node 390（389/1 skip）+ Vitest 346、`npm run verify`、`npm run verify:product-ux` 通过。
- **2026-12-23 P4**：新增 `WorkMemory.vue`/`workMemoryPresentation.ts`、路由 `/projects/:id/memory`、`queryMemoryView` 端口与 `query_work_memory` 能力（28/18）；删除 `query_chapter` 别名与 5 个未用端口查询；`SettingsPage` 高级开关、`VolumeWorkspace` 卷路线重规划、`HistoryCenter` 影响恢复、助手核对点接线；`verify-product-ux` 覆盖共享组件/新页与中文开发词；新增 P4 正反测试；真实桌面验证与离线全量通过（详见 REPAIR_PLAN 2026-12-23 P4 执行记录）。
- **P2-03 真模验证（2026-12-22）**：当前构建（`--features e2e-webdriver`）在隔离作品续写第 12–25 章，14 章全部正式提交（30,266 字），25 章共 53,911 字、实际费用 996 分（新增 476 分/209 次调用）；无源码/数据表/命令/错误码变化。验证了 P1-02 白名单与缩短提示词在真实运行生效，P1-03 阶段/提示词回归与 P1-04 误报/取舍路径未回归；真实闸门 `B08_NARRATIVE_REVIEW_REQUIRED`（第 19/22 章）、`B08_RENDER_LENGTH_OUT_OF_RANGE`（第 20/25 章）、`BUDGET_EXCEEDED` 章节额度（第 22 章，经 UI `CHAPTER_QUOTA_RESET`）与 8 条 `AUDIT_REMINDER` 均走真实 UI 处理。P1-05 因第 25 章后卷 1 `closeReadiness=BLOCKED`（gap=9、required=8、capacity=11）未执行关卷三连；P1-06 朱雀、P2-01 打包仍待外部条件。

- **2026-12-23 P5**：`volume_lifecycle.rs` 增 `additional_chapters` 扩卷、保留 satisfied 任务与依赖任务恢复、exit conditions 过滤 optional/satisfied；`repositories/narrative.rs` 增 `artifact_payload_at_version`、`mystery_is_resolved`，`open_candidate_threads` 优先核心谜团；`production.rs` 增 `render_draft_is_resumable`、`mystery_resolved_in_audit` 并接入 `MYSTERY_RESOLVED` 判定；`work_memory.rs` 增本地 64 维向量召回（LATER-02）；`assistant_answer.rs`/`commands.rs`/`assistantPresentation.ts` 增无模型确定性记忆回答（LATER-03）；`VolumeWorkspace.vue` 增扩卷/目标提示/容量提示，`productLanguage.ts` 增错误中文映射。新增测试：`p105_route_derivation_tests`、`p105_replan_restores_a_dropped_dependency_task_and_keeps_satisfied_tasks`、`p105_open_threads_always_include_book_mysteries_even_when_many_threads_are_open`、`p105_mystery_is_resolved_reads_the_recorded_obligation_lifecycle`、`p105_retry_does_not_resume_a_draft_blocked_by_the_copy_gate`、`p105_mystery_resolution_is_recognized_only_for_the_matching_mystery`、`p4-volume-extend.test.ts`（含目标提示正反测）及 LATER-02/03 单测。无表/Engine 变化；真实证据见 `verification/2026-12-23-p1-05-real.json` 与 `verification/2026-12-23-zhuque.json`。

- **2026-12-24 P6**：`provider.rs` 最终 `RENDER_CHAPTER_CRAFT` 改为口头叙事 v5（短句/口语/半章对话/生活化跑题/口癖；零比喻与套路动作；11,396 字符上限内），`REWRITE_PASSAGES`、`ADJUST_CHAPTER_LENGTH` 保留反抹平与反套话约束；新增 `p106_human_prose_prompts_*` 回归。朱雀官方页面实测第 26 章（COMMITTED 2191 字）人工特征 100%、疑似AI 0%、AI特征 0%（“人工创作特征显著”），证据 `verification/2026-12-24-p106-zhuque.json`；无表/命令/错误码变更。

- **2026-12-24 P6 后续**：P1-05 第49章以 v5 提示词真实重试，仍因模型复用第45章文本触发 `B08_PRIOR_COPY_SPAN`（CANDIDATE 失败，PLANNED），无代码变更；成本 1734→1760 分，停止真模。

- **2026-12-24 P4-07**：`chapter_craft.rs::copied_span_findings` 长段拆块（≤160 字）+ `established_count_findings` 跳过 `遍`；`WorkMemory/OpeningReady/StorySetup/CraftSetup` 错误走 `productErrorMessage`；`WorkMemory/ProductionCenter/DecisionInbox/HistoryCenter/CanonGraph` 动态文本 `sanitizeProductText`；`DecisionInbox` 新增 `decisionCategoryLabel`；`VolumeWorkspace` 普通视图隐藏记录版本/规划版本/规划压力/容量预算；`ProductionCenter` 新增 `modelRunDetail` 隐藏普通模型标识；`verify-product-ux.mjs` 增 `errorMessageLeaks`/`frontend_field_mapping` 与反测；P1-05 已提交 53 章/110,440 字后按负责人指示暂缓完结真实验收；无表/命令/错误码新增。

- **2026-12-24 P8（LATER-01）**：`project_db::normalized_project_mode` + `LibraryRuntimeProjection.mode` + `library_projection` 读取 `project_settings.mode`；`ProviderSettingsRepository::write_mode`/`read_project`/`write_project` 支持 `mode`；`commands.rs` 创建落库与 library/overview 返回真实 `mode`；`production.rs::apply_auto_mode_to_decisions` 自动确认常规 `AUDIT_REMINDER`；`PitchReview.vue` AUTO 自动预选推荐方向并保留改选；`projectLabels.ts::projectModeLabel` 与作品库/概览/创建页展示；Rust 单测/集成与 Node 正反测试补齐。

- **2026-12-24 P9**：`productLanguage.ts` 补 camelCase 字段名与 `[BP]\d{2}_...` 错误码内部 token 拦截；`tests/store/later01-mode-and-mapping-runtime.test.ts` 真实挂载四页验证 AUTO/DIRECTOR 与 DOM 无工程字段；证据 `docs/development/verification/2026-12-24-p4-07-later01-runtime-proof.md`；无新增表/命令/错误码。

- **2026-12-24 P10（JARVIS-01）**：`src/ui/presentation/jarvis.ts` 为全应用 Jarvis 提供纯函数上下文/简报/意图解析；`ProjectAssistantDock.vue` 增加 `scope`/`globalSummary`，全局作用域本地处理命令与当前页指南，作品作用域优先处理导航/状态/预算/健康/待决定/模式/帮助，未识别的叙事与证据问题仍调用原 `supportSession`；`AppShell.vue` 在所有页面常驻 Dock 并传入由 `projectLibraryStore` 投影/列表派生的作品库汇总，顶栏折叠按钮全局可用。新增/扩展测试 `tests/store/jarvis.test.ts`（6 项）与 `tests/store/later01-mode-and-mapping-runtime.test.ts` 真实 Vue 挂载（共 6 项）；无新表、无 Rust/命令/错误码变更，未调用真实模型。

- **2026-12-24 P11（JARVIS-02）**：APP 内真实验证（Tauri 桌面 WebDriver，副本隔离库、禁用模型）32/32 通过。修复 `projectLabels.ts` 旧阶段值 `VOLUME_PLAN_READY`/`VOLUME_INTENT_READY` 的 undefined 输出并加兜底；`ProjectAssistantDock.vue` 进入作品时只读加载设置补全月预算、补作品设置上下文；`jarvis.ts` 补概览/作品设置页面指南、项目设置标签改为“作品设置”、预算设置与健康状态的意图优先级/导航排除修正。新增/扩展回归测试，完整门禁与真实 APP 证据随交付包提供；无表/Engine/Rust 变更，无模型费用。


- **2026-12-24 GOLDEN3**：`production.rs` 章提交将章纲钩子写入/回收正式 `foreshadows`（`foreshadow:plan:<sha16>`，PLANTED/RECOVERED/REINFORCED）；`repositories/narrative.rs` 增 `chapter_id_by_number`、`foreshadow_intent_exists`；`repositories/ui_projection.rs::canon` 增历史章纲伏笔只读派生；`craft_setup.rs::genre_text` 扩充题材来源；`ui/presentation/jarvis.ts` 增创建/方向/开篇/创作动作与 `carryJarvisReply/takeJarvisReply`；`ProjectAssistantDock.vue` 接线真实命令并跨重挂载携带回复。证据与未修清单见 `verification/2026-12-24-golden3-acceptance.json`。

- **2026-12-27 架构整改第一批**：`production.rs` 新增 `ChapterStage` 枚举（Context/Plan/Render/Candidate/Audit/Gate/Commit/Completed，`ALL` 与 `as_str()`）与 `GateStageInput`/`run_gate_stage`（GATE+COMPLETED 阶段处理器，约 1,000 行）；调度函数 `run_chapter_production_inner` 负责各阶段 `update_stage` 边界并调用阶段处理器；`update_commit_stage` 用 `ChapterStage::Commit.as_str()`；质量口径 `chapter-quality.r2` 观察模式不变。

- **2026-12-27 架构整改第二批**：`production.rs` 增加 `CandidateStageInput`/`CandidateStageOutput`/`run_candidate_stage`（CANDIDATE 阶段处理器）；`run_chapter_production_inner` 保留 `update_stage(Candidate)` 并绑定 `candidate/candidate_ref/quality/quality_artifact`；`duplicate_in_chapter` 为阶段内局部导入。

- **2026-12-27 架构整改第三批（ARCH-04，P1 命令面入参合同）**：新增 `contracts/schemas/command/command-payloads-r1.schema.json`（标题 `CommandPayloadsR1`，68 个写命令 `commandType` 枚举 + `$defs` payload 合同：已知字段类型、5 项既有 `IPC_INVALID:payload.*` 必填字段、可选字段允许 `null`、`additionalProperties: true` 前向兼容），登记 `contracts/manifests/schema-manifest.json` 并重新生成 `generated/contracts/*`（含 TS `CommandPayloadsR1` 与校验器）；新增 `src-tauri/src/command_contract.rs`（`OnceLock` 编译一次 schema）并在 `commands.rs::execute_command_impl` 计算摘要后、`match command_type` 前调用 `validate_command_payload`，错误统一 `IPC_INVALID:payload.<路径>`（含 `required` 缺字段路径），未知命令保持 `IPC_UNSUPPORTED`；`tests/b02-capability-coverage.test.mjs` 新增前端 66 命令全部在合同枚举内的断言。无新表/Engine，表地图不变。

- **2026-12-27 架构整改第四批（ARCH-05，PLAN 阶段处理器）**：`production.rs` 新增 `PlanStageInput`/`PlanStageOutput`/`run_plan_stage`（PLAN 阶段：规划器档位与 `ModelRunSpec`、规划输入与 `stateLedger`、`accept` 合同/工艺/长度校验闭包、`plan_chapter_with_feedback`、`plan_reminder_decision`、`recompile_chapter_plan_owner_with_decisions`）；`run_chapter_production_inner` 保留 `update_stage(Plan)` 与 `plan_ref`/`plan_payload`/`current_revision` 绑定，调度函数 3,867 → 3,694 行；无新表/Engine/错误码。

- **2026-12-27 架构整改第五批（ARCH-06，AUDIT 阶段处理器）**：`production.rs` 新增 `AuditStageInput`/`AuditStageOutput`/`run_audit_stage(input, save_prose, has_review_room)`（审计输入与复用、`AUDIT_EXTRACT` 反馈重跑、`prepare_audit`/`validate_audit`/`check_audit`、`VERIFY_STAGE_STEP`、`SELECT_MAIN_EVENT` 与目标复核、线程晋升、`ReviewReport` 绑定）；`run_chapter_production_inner` 保留 `update_stage(Audit)`/`update_stage(Gate)` 并绑定 `audit`/`audit_payload`/`extraction`/`audit_run_id`/`outcome_run_ids`/`main_event`/`needs_main_event`/`verified_step`/`main_event_fact`/`thread_promotion_decisions`；调度函数 3,694 → 2,921 行；无新表/Engine/错误码。

- **2026-12-27 架构整改第六批（ARCH-07，CONTEXT 阶段处理器）**：`production.rs` 新增 `ContextStageInput`/`ContextStageOutput`/`run_context_stage`（开篇预检、卷与产物标识、长度区间、前章历史与签署重复检查，三条上下文分支：可复用开篇计划、新开篇上下文清单 + PLAN、长篇计划上下文引用）；`run_chapter_production_inner` 保留 `update_stage(Context)`、重建 `signing_repetition` 闭包并绑定 `current_revision`/`volume_id`/产物标识/`length_range`/`chapter_history`/`context*`/`plan*`/`authority_context`/`audit_contract`；调度函数 2,921 → 2,695 行；无新表/Engine/错误码。

- **2026-12-27 架构整改第七批（ARCH-08，RENDER 阶段处理器）**：`production.rs` 新增 `RenderStageInput`/`RenderStageOutput<'a>`/`run_render_stage<'a>`（写作输入与章合同/账本/回避短语、检查点恢复、正文生成与截断重取、局部改写与长度扩展/压缩、候选前检查、技能与 `stateLedger` 记录）；`copies_prior_chapter`/`has_review_room` 移至调度器定义并注入，`save_prose` 以 `Box<dyn Fn + 'a>` 返回供 AUDIT 使用（用后 `drop`），`enforce_opening_repetition` 作为显式输入；顺带删除 ARCH-06 引入的重复 AUDIT 阶段边界；`run_chapter_production_inner` 2,695 → 573 行，八个阶段处理器全部迁出；无新表/Engine/错误码。

- **2026-12-27 S0-A 可靠性地基（A-01/A-05/A-06，零费用）**：`project_db` 的 `WriterRegistry.paused` 从项目级集合改为 `HashMap<项目, HashSet<暂停令牌>>`，`ProjectHandle` 自带 `pause_token`；`pause_writer` 生成令牌，`resume_writer`/`try_resume_writer` 仅在成功取回写入权后清除自己的令牌，`Drop` 交回自己的令牌；`ProjectManager::release_writer` 只释放当前线程持有的写入权，不再无条件清除暂停标记（其它线程短命令 open→drop 或打开失败不再打断本章的“运行中”状态）。`repositories/runtime.rs` 的 `record_pending_response` 返回落库结果 `ModelRunOutcome`；新增 `DurableModelRunner::complete_staged_response`，同会话重试时若存在对应暂存回复且运行仍为 `RUNNING`，先补做落库、结算与解析并删除暂存文件，按重放结果返回，不再被 `register` 判为 `UNKNOWN_REMOTE_OUTCOME`；`import_pending_responses` 遇到已不在 `RUNNING` 的残留暂存文件记录 `PENDING_MODEL_RESPONSE_STALE_DISCARDED` 并清理。`production.rs::execute_model_run` 在 `register` 前先调用 `complete_staged_response`。无新表/迁移/Engine/错误码。
- **2026-12-27 S0-B 质量链路（A-07/A-04/A-08/O-01 与第 5 章复现链，零费用）**：
  - `craft_plan.rs`：`plan_problems` 增加 `plan_self_consistency_problems`（A-07a），只在损失/现状明确永久删除或销毁同一对象而 `endHook` 仍写其存在或等着删时给出写作问题；普通 `B08_PLAN_CRAFT` 路径保留宽松通道与作者确认覆盖。
  - `production.rs`：`plan_chapter_with_feedback_gated` 每轮拒绝写入既有 `production_events` 的 `PLAN_ROUND_REJECTED` 事件（章节、模型运行、轮次、`rejectedFor`、问题/指令、被拒章纲摘要；A-07b），`repositories/runtime.rs::persist_model_diagnostic_event` 改为 `pub(crate)`。
  - `production.rs`：删除 `MAX_EDITS=8` 固定截断，`apply_unique_edits`/`apply_edits_that_fit` 应用全部通过校验的改写编辑（第 5 章 11 条编辑不再丢结尾同步）；连续性收尾修复按实际 2 次调用 + `reserved.polish` 判余量（`room_for_repair`），不再按 2 步×2 重发预留 4 次。
  - `production.rs`：确认后的连续性阻断（含 `repeated_event`）重新计入 `confirmed_continuity_blockers` 并扣下候选（`B08_NARRATIVE_REVIEW_REQUIRED`），撤销 Batch 50 仅提醒例外；未确证疑点仍留 `QC1_NARRATIVE_CONTINUITY` 提醒。
  - `project_db/mod.rs`：`resolve_registered_project_path` 对 `<旧根>/projects/<id>` 或 `<旧根>/trash/<id>` 布局的迁移路径重定位到当前根规范目录（其它外部路径仍 `PathOutsideRoot`）；`reconcile` 将不在当前根内的旧记录视为失效并修复。`signing.rs`：`OriginalityCorpus` 增加 `failures`（项目/范围/错误码）并计入摘要；C0-3 区分当前作品/目录读取失败与其他作品不可读的中文原因，`details` 带 `currentProjectReadable` 与 `failures`。
  - `repositories/provider.rs`：`sanitized` 剥离 `secretStatus`/`capabilityStatus` 派生字段（O-01），落盘与仓储读回不再携带旧状态，查询命令仍按钥匙串实时计算。`production.rs::provider_visible_input` 未知能力 fail-closed（A-08）。
  - 无新表/迁移/Engine/错误码。
- **2026-12-27 S0-C 质量策略与质量报告（零费用）**：
  - `chapter_quality.rs`：新增 `DEFAULT_QUALITY_POLICY="strict"` 与 `normalized_quality_policy(Option<&str>)`；`QualityInputs` 增加 `quality_policy: &str` 与 `remaining_findings: &[Value]`；`QualityReport` 增加 `quality_policy`、`verdict_reasons`、`remaining_findings`。`evaluate` 先读取 `timeline`/`ending_hook`，`strict` 下把时间线倒退（`SOFT_TIMELINE_REGRESSION`）、弱结尾钩子（`SOFT_WEAK_ENDING_HOOK`）与 S2-3 人味非 ok（`SOFT_HUMANITY`）写入 `verdictReasons` 并令 `verdict=REVIEW`；`balanced` 下不改变 verdict。计划落地无论策略都只记录。`payload` 增加 `qualityPolicy`、`policy`（`softGate`）、`verdictReasons`；`findings` 每项带 `blocking`/`policyAction`，重复动作等改写后仍在的问题（`remaining_findings`）带原文进入报告；`TIME_OF_DAY` 补充子丑寅卯辰巳午未申酉戌亥时。
  - `production.rs`：`RenderStageOutput` 增加 `final_finding_details`（改写后仍在的非 LOW 问题：code/severity/quote/problem/suggestion，最多 8 条）；`CandidateStageInput` 传入详情并在 `run_candidate_stage` 内读取 `ProviderSettingsRepository::read_project` 的 `qualityPolicy`（缺省 strict）交给 `chapter_quality::evaluate`。
  - `repositories/provider.rs`：`default_projection` 增加 `qualityPolicy:"strict"`，`read_project` SELECT 增加 `qualityPolicy`，`write_project` 归一化保存到既有 `project_settings`（`qualityPolicy`），未知值 fail-closed 为 strict。`SettingsPage.vue`/`contracts.ts` 增加作品质量策略选择与说明。
  - `repositories/production.rs::held_review_draft`：候选匹配与 review 列表加入 `qualityReview`，把 `qualityReview.report.findings` 展平为可读 `problem`，返回 `qualityReport`。`ProductionCenter.vue` 显示策略标签、`verdictReasons`、逐项证据和扣章卡质量策略/分数。
  - `chapter_quality.rs` 测试：`owner_20261227_strict_holds_only_the_deterministic_soft_readings`（严格/平衡差异、人味/计划落地不阻断）、`owner_20261227_every_gate_is_covered_under_both_policies`（硬伤、连续性、字数、重复、风格、弱钩子、时间线两策略矩阵）、`owner_20261227_remaining_findings_are_named_in_the_report`（重复动作原文进入报告）、时辰时间线回归；`b08_h03::craft_v2` 增加 `owner_20261227_strict_policy_holds_a_weak_ending_and_keeps_a_readable_report`（严格策略扣章、质量报告与草稿一致、未提交正式章）；`p01_provider` 增加质量策略默认/保存/未知回退测试。旧合成夹具显式使用 balanced 以保持其机械契约。
  - 无新表/迁移/Engine/错误码；`TABLE_MAP` 不变。
- **2026-12-27 架构整改第八批（ARCH-09，ADR-033 模型调用释放项目写入权）**：`repositories/runtime.rs` 新增 `DurableModelRunner::register`（阶段 A：幂等/预算/持久化 `RUNNING`）→ `send`（阶段 B：只做网络发送，不接触数据库）→ `record`（阶段 C：持久化原始回复、结算用量、解析），`execute` 保留为组合入口；`ModelRunSendPlan` 携带凭证与诊断时刻。新增 `pending-model-responses/<modelRunId>.json` 暂存（fsync + rename）、`record_pending_response` 补做落库、`import_pending_responses` 重启导入（已落库残留清理；无暂存的 `RUNNING` 仍转 `UNKNOWN_REMOTE_OUTCOME`）。`project_db` 新增 `ProjectHandle::pause_writer`/`resume_writer`/`try_resume_writer`、`WriterRegistry.paused` 标记（控制命令在模型发送期间仍识别为运行中）、按线程所有权的 `release_owned` 与 `ProjectManager::project_directory`；启动恢复在 `recover_after_restart` 前导入暂存回复。`production.rs` 新增 `ModelCallGate` 与 `execute_model_run`，CONTEXT/PLAN/RENDER/AUDIT/CANDIDATE 的模型调用全部经三段式；B14 完结助手同样释放写入权；正式写入仍只经 `CommitService + CommitBundle V2`。无新表/迁移/Engine/错误码。
- **2026-12-28 S1-B 自动驾驶前端界面**：新增 `src/ui/components/AutoPilotPanel.vue`（嵌入创作启动/写作/作品概览）；`application/contracts.ts` 接通 `queryAutopilotStatus`/`runAutopilot`/自动创作类型/历史 `AUTOPILOT`/设置 `mode`；`infrastructure/tauri/frontendPort.ts` 与 `browser-demo/demoPort.ts` 实现对应端口；`ui/stores/projectStore.ts` 新增步进式自动创作循环（`maxSteps=1`）、暂停/取消（复用既有 `production_pause`/`production_cancel`）、暂停章续写（复用 `production_start(retryOfJobId)`）、模式切换与预算保存（复用 `settings_save`）；`HistoryCenter.vue` 增加自动驾驶筛选/统计；`repositories/provider.rs` 修复设置保存清空 `mode`，`autopilot/flow.rs` 事件 id 加入稳定摘要避免分步调用丢审计/计数；测试 `s1b-autopilot.test.ts`、`p01_provider` 模式持久化、`autopilot::tests` 分步推进、`p4-surface-and-services` 与 `r2-document-ui-alignment` 同步。无新表/迁移/Engine/错误码。


- **2026-12-28 审查 5 问题修复**：`src/ui/stores/projectStore.ts` 新增 `freshProductionForControl`（暂停/取消时先查询生产中心获取活动任务号，再发既有 `production_pause`/`production_cancel`）；`src/ui/pages/ProductionCenter.vue` 的 `maybeStartAutopilotFromQuery` 改按 `autopilotStatus.requiresAuthor` 与过滤后的 `pendingDecisions` 拦截；`src-tauri/src/autopilot/kernel.rs` 的 `query_autopilot_status` 用 `policy::is_routine_auto_decision` 过滤常规审计提醒；`src-tauri/src/autopilot/flow.rs` 卷末 `volume_handoff` 成功返回 Continue，且 `execute_step` 每步查询生产中心并在 `jobStatus=CANCELLED` 时返回 `PAUSED_OR_CANCELLED`（兼容 `production_cancel` 写 FAILED）；`src/ui/presentation/jarvis.ts` 模式问答改为自动创作面板可切换并调整动作；测试 `s1b-autopilot.test.ts`（9 项）、`autopilot::tests`（交接三步断言 + 取消任务停止）、`b08_h03`（状态投影常规提醒过滤）、`jarvis.test.ts`、`p4-surface-and-services.test.mjs` 同步。无表结构变化。
- **2026-12-28 S2 离线质量能力（S2-1 + S2-4 G1/G3/G6/G7）**：
  - `contracts/rules/humanity-r1.json`：`ruleVersion=humanity.r2`，新增 `oralMarkers`/`writtenParaphraseMarkers` 与限额 `oralMarkerPer1kMin=8.0`、`storyboardNarrationShareMax=0.85`、`storyboardNarrationAvgCharsMax=25.0`、`writtenParaphraseMax=0`，新增罚分 `oralRoughnessMissing=20`、`storyboardParagraphs=12`、`writtenParaphrase=10`。`humanity.rs` 在 `metrics` 中输出 `narrationSingleSentenceShare`、`narrationAvgChars`、`oralMarkerPer1k`、`writtenParaphraseHits` 并新增三条检查；固定回放样本与 `manifest.json` 位于 `src-tauri/tests/fixtures/humanity_replay/`，`src-tauri/tests/humanity_replay.rs` 验证 9 个真实失败样本全部 attention/risk、正控 ok 且排最前、重复评分稳定；p106 ch26 v5 仅保留不可回放说明。
  - `src-tauri/src/repositories/ops.rs::extend_continuation_input`：新增 `priorNarrativeBrief`（最近章 `chapterNo/chapterGoal/chapterRole/sceneTypes/ending/lastParagraphExcerpt/actualEvents`）；`recentCommittedProse` 从每章末尾 2500 字改为最多 600 字摘录；`production.rs` 的 `PLAN_CHAPTER_CRAFT`/`RENDER_CHAPTER_CRAFT` 白名单放行 `priorNarrativeBrief`；`copies_prior_chapter` 比较前统一换行与两次排版规范化。
  - `contracts/schemas/narrative/chapter-plan-r2.schema.json`：`craft.landmarks[]` 新增必填 `newConsequence`；`planning.rs` 规范化保留并丢弃缺 `newConsequence` 项；`craft_plan.rs::landmark_problems` 检查 `newConsequence` 与 `action` 均非空；`provider.rs` 计划提示输出 `{"scene":number,"action":string,"newConsequence":string}` 并要求按场交付后果与落地动作，写手提示加入人名白名单、禁止占位人名与全分镜体；生成契约 `src/generated/contracts/*` 与 `src-tauri/src/generated/contracts/*` 同步。
  - `src-tauri/src/chapter_craft.rs`：新增 `placeholder_name_hits`/`placeholder_name_findings`/`plan_placeholder_name_problems`（拦截保安甲、路人乙、王某、某某等）与 `paragraph_style_findings`（≥20 叙述段、单句占比 >85%、平均 ≤25 字）；并入 `text_integrity_findings` 走改写与既有 `B08_TEXT_INTEGRITY` 扣章；`craft_plan::plan_problems` 接入章纲侧占位人名检查。无新表/迁移/Engine/错误码。
- **2026-12-28 S2-4 G2 作者纠正范围复核**：
  - `repositories/work_memory.rs::subject_known`：canon 实体仅 `canonical_name=?2` 精确匹配；删除 `?2 LIKE '%'||canonical_name||'%'`/`canonical_name LIKE '%'||?2||'%'` 子串判断；事件 `payload_json LIKE` 与 StoryBible `payload.to_string().contains` 仅对 ≥2 字 subject 生效；单字 subject 需 canon 实体精确名或 StoryBible 任意字符串值精确相等（`json_has_exact_string`），否则 `WM2_CORRECTION_SUBJECT_UNKNOWN`。
  - `tests/wm2_owner_corrections.rs`：新增 2 项 G2 夹具，覆盖物件纠正随章纲内容进出写手、作品级规矩始终下发、撤销后新构建规划/写手输入同时移除、近名/单字拒绝与精确名通过。无新表/迁移/Engine/错误码。
- **2026-12-28 S2-3 人味自修闭环（离线）**：
  - `src-tauri/src/humanity.rs`：新增 `style_anchor()`（写前风格锚点+反 AI 腔硬约束，含 `ruleVersion`/`hardRules`/`attentionBelow`/`rewriteBelow`）、`HumanityReport::is_noncompliant()`、`needs_directed_rewrite(policy)`（strict 对 attention/risk，balanced 仅 `deserves_rewrite`）、`improves_with_rough_edges`（分数提高且 `oral_marker_hits`/`dialogue_particles` 不回退）、`protected_fact_tokens`/`preserves_fact_tokens`（受保护专名 + ASCII/中文数字 token）；`HumanityMetrics` 增加 `oral_marker_hits`。
  - `src-tauri/src/production.rs`：`project_quality_policy` 统一读取作品策略；RENDER 输入注入 `humanityAnchor` 并加入 `RENDER_CHAPTER_CRAFT` 白名单；写后非 ok 触发一次 `REWRITE_PASSAGES` 定向改写（输入带 `humanityAnchor`），接受守卫合并长度范围、不增重复/重复句、`improves_with_rough_edges`、`preserves_fact_tokens`；结果写入 `craft_skills.humanity`（含 `policy`/`strictGate`/`rewrite` 前后分数状态与拒绝原因），无额度时记录 `NO_MODEL_RUNS_LEFT`；候选阶段通过 `QualityReport::with_humanity_rewrite` 附着到报告 `humanity.rewrite`。
  - `src-tauri/src/chapter_quality.rs`：`strict` 下 `humanity.is_noncompliant()` 生成 `SOFT_HUMANITY` 阻断原因并令 `verdict=REVIEW`（`quality:humanity` `blocking=true`、`severity=risk`、`advisory=false`、`policyAction=HOLD`）；`balanced` 保持只记录（`RECORD_ONLY`）；`QualityReport` 增加 `humanity_rewrite` 与 `with_humanity_rewrite`，payload `humanity` 增加 `policyAction`/`rewrite`。
  - 测试：`chapter_quality::tests::s2_3_strict_policy_gates_humanity_and_balanced_keeps_it_advisory`；新增 `src-tauri/tests/humanity_repair.rs` 3 项覆盖夹具定向改写改善且事实/长度/专名保持、改数字/删专名被拒、锚点内容。无新表/迁移/Engine/错误码。
- **2026-12-30 去 AI 味五点修复（离线）**：
  - 后端：`src-tauri/src/chapter_craft.rs` 新增 `enforcement_checkpoints(stage)`、`guidance` 输出 `enforcement`、`audit_skills(guidance, body)`（按 S32/S27 机械检查点映射 `humanity` findings，输出 `skills[].status/checks`、`failedChecks`、`failedCodes`、`findings`），`rhythm_notes` 移除 `shortParagraphPct` 下限提示。`src-tauri/src/humanity.rs` 新增 burstiness/perplexity/句式/重复代理指标与 `metrics.aiTrace`（burstiness/perplexity/sentencePattern/repetition），新增三条检查 `humanity_jagged_short_sentences`/`humanity_sentence_pattern_reuse`/`humanity_phrase_loop`；`style_anchor` 增补长短起伏说明。`contracts/rules/humanity-r1.json` 升 `humanity.r4`（新 limits `shortSentenceShareMax/sentenceOpenerTopShareMax/fourGramRepeatShareMax` 与 penalties），`tests/fixtures/humanity_replay/manifest.json` 同步 r4。`src-tauri/src/provider.rs` `RENDER_CHAPTER_CRAFT` 删除“mostly short, jagged sentences…at most one 35+ character sentence per scene”，加入 `[SKILL ENFORCEMENT]` 自检清单并要求 `craftGuidance.skills` 为强制规则；`REWRITE_PASSAGES`/`ADJUST_CHAPTER_LENGTH` 同样要求按 `craftGuidance` 强制自检；render 提示仍满足 ≤11400 字符预算。`src-tauri/src/production.rs` 捕获 `render_guidance`，在渲染后运行 `audit_skills` 并把失败原文并入既有 `REWRITE_PASSAGES` 一次有界定向改写（strict 下审计失败也触发；接受守卫增加失败检查数不增），写入 `craft_skills.skillAudit`（before/after/rewriteAttempted/rewriteApplied）；`ADJUST_CHAPTER_LENGTH` 预计算并透传 `craftGuidance` 记录 `craft_skills.lengthAdjustment`；continuity-leftover `REWRITE_PASSAGES` 补 `craftGuidance`；`provider_visible_input` 的 `ADJUST_CHAPTER_LENGTH` 放行 `craftGuidance`/`humanityAnchor`。无新表/迁移/Engine/错误码。
  - 测试：`humanity::tests::ai_trace_proxies_record_metrics_and_flag_all_clipped_sentences`；`chapter_craft::tests::skills_are_mandatory_and_the_post_render_audit_checks_each_selected_method`；`model_output::tests::write05_render_and_rewrite_prompts_keep_the_human_voice_requirements` 增补禁用碎短句/强制技能断言；`production.rs` 输入白名单测试补充 `craftGuidance`/`humanityAnchor`；`humanity_replay` 在 r4 下通过；`humanity_repair`、`b08_h03`、provider 提示预算回归通过。
- **2026-12-30 10 章重跑收尾**：`chapter_quality.rs` 移除 `SOFT_HUMANITY` 扣章与 `HumanityReport::blocks_chapter`，人味 findings 恒为 `advisory=true`/`RECORD_ONLY`；`humanity.rs` 删除 `strictGateBelow` 并保持 `humanity.r3`；`chapter_craft.rs::repair_text_integrity` 修复段末多余/缺失引号（含句中开引号补闭引号）、连续重复段与结尾悬空引号，并加单测；`production.rs` 候选阶段先修复再计算 `bodyDigest`，`held_candidate_payload` 取代 `held_quality_report` 并读取候选 payload，按 `qualityReview`/`textIntegrity`/`bodyIntegrity`/`hardFactReview` 生成 `outputFeedback`（新增 `integrity_retry_feedback`）；`autopilot/policy.rs` 将 `B08_TEXT_INTEGRITY`/`B08_BODY_INTEGRITY` 加入自动重试分类与测试矩阵；`tests/real_provider_three_chapters.rs` 的 `facts_readable` 允许审计 `canonCandidates=0` 且 `canon_facts=0` 的一致空事实，并保留 `work_memory`/`work_memory_sources` 投影核对。
- **2026-12-30 审查缺陷 C1-C4 修复（离线）**：`chapter_craft.rs` 新增 `subjectless_narrative_findings` 与无主句/话语标记表；`repeated_sentence_span` 改为 ≥20 字相邻句位二连即阻断、≤20 字整句引号 refrain 与隔句重复除外、20 字以上三连仍阻断，恢复 `REPEATED_SENTENCE_SPAN_CHARS=20` 常量；`audit_skills` 以 `RHYTHM/OPENERS/TEMPLATE/ROUGHNESS/PLAIN/SHOW/SCENE` 常量按技能映射并为全部其他技能回退到环节底线检查点，移除 `recorded` 假通过路径。`production.rs` 渲染 `leadingFindings` 加入无主句；ADJUST 每轮计算 `adjust_people`/`adjust_subjectless_before` 拒绝新增无主句与整句重复，`retain_nonduplicating_insertions` 同时拒绝整句重复；主改写/重复重试/复制句重试/人味改写守卫均要求 `repeated_sentence_span` 为空且无主句数不增；候选入口在质量评估前强制字数区间断言，候选 `textIntegrity` 合并无主句 findings；保存 `length_guidance_used`/`rewrite_guidance_used`/`humanity_guidance_used` 并在 `craft_skills.skillAudit.stages` 逐项审计。`provider.rs` 改写提示不再鼓励省主语、明确禁止把“沈砚低下头”改成“低下头”；ADJUST 明确补句必须有主语且不得复用整句；render 提示恢复短句口语/对白占比/段末不解释，`humanity.rs` 改写建议与 `style_anchor` 同步增主语硬规则。新增 3 项单测（二连整句/refrain、无主句/点名句、全技能非空检查点）。
- **2026-12-29 第 5 章质量门校准与重试反馈**：
  - 后端：`chapter_quality.rs`：`ending_hook_signal` 基线分改 60、总结句仅非对白叙述判 weak；`DimensionRule.blocking`（`style` 合同 `blocking=false`）跳过 floor/扣章并按 `advisory=true`/`RECORD_ONLY` 输出；`QualityReport.style_notes` + `with_style_notes` 写入 `payload.advisorySignals.styleNotes`；`humanity.r3` 取消人味硬扣章：strict/balanced 下 `quality:humanity` 都只记录（`advisory=true`/`RECORD_ONLY`）并仍触发一次有界定向改写。`chapter_craft.rs::rhythm_notes` 覆盖全部 8 项风格卡指标（含容差）。`production.rs`：`final_rhythm_misses: usize` 改 `final_rhythm_notes: Vec<String>` 并透传候选/质量报告；`quality_retry_feedback` 与 `retryOfJobId` 下调用 `ProductionRepository::held_quality_report` 注入 RENDER `outputFeedback`。`repositories/production.rs::held_quality_report` 查询上一稿 `ChapterCandidate` 的 `qualityReview.report`。`provider.rs` `[PROSE]` 对齐 `styleCard.targets` 与 `outputFeedback`。合同：`contracts/rules/chapter-quality-r1.json` `chapter-quality.r2`、`contracts/rules/humanity-r1.json` `humanity.r3`、`tests/fixtures/humanity_replay/manifest.json` 同步 r3。
  - 测试：`chapter_quality` 第 5 章真实结尾正例、style 非阻断记录、strict 仅扣 risk 人味；`humanity_repair` attention 不扣章断言；`craft_v2::quality_retry_carries_the_held_report_as_output_feedback`（首次扣章后重试输入含 `outputFeedback`）；`CraftGateway` 增加弱结尾夹具字段；`craft_v3_prose_rules` 覆盖扩充后的 `rhythm_notes`。无新表/迁移/Engine/错误码。
- **2026-12-28 S3-4 离线批量导出与投稿清单联动**：
  - 后端：新增 `src-tauri/src/submission_batch.rs`（`SUBMISSION_BATCH_SCHEMA="submission-batch.r1"`、`export_submission_batch_impl`）：逐书复用 `export::create_export` 输出全书 TXT；读取 `query_production_center_impl` 的 `signing.submissionChecklist`，按实际导出章数/无空白字数生成章节与字数一致性、逐平台最低字数/还差字数/章节门槛/`readyForSubmission`；单书失败隔离，批次状态 `COMPLETED`/`PARTIAL`/`FAILED`，原子写 `outputDir/submission-batch.json` 并返回 `manifestPath`/`manifestSha256`。`lib.rs` 声明模块，`commands.rs` 新增 `export_submission_batch_impl` 与 Tauri 命令 `export_submission_batch` 并注册。无新表/迁移/Engine/错误码。
  - 前端：`contracts.ts` 新增批量导出 DTO 与 `FrontendPort.exportSubmissionBatch`；`frontendPort.ts` 映射 `export_submission_batch`，`demoPort.ts` 提供演示结果；`projectLibraryStore.ts` 新增导出目录与批量导出状态/方法；新增 `SubmissionBatchPanel.vue` 接入 `ProjectLibrary.vue` 并加入 `verify-product-ux.mjs` 活动页面清单。
  - 文档/测试：`docs/architecture/LOCAL_TASK_MODEL_GATEWAY_BOUNDARY.md` 与 `tests/interface-boundary.test.mjs` 补充批量导出边界；`submission_batch::tests` 2 项、`b08_h03::s3_4_submission_batch_exports_full_book_and_links_submission_checklist` 1 项、`tests/store/s3-submission-batch.test.ts` 4 项。
- **2026-12-28 S3-1 本地多书自动队列**：
  - 后端：新增 `src-tauri/src/autopilot/queue.rs`（`AUTOPILOT_QUEUE_SCHEMA="autopilot-queue.r1"`、`source="EXISTING_PROJECTIONS"`、`run_autopilot_queue_impl`），按优先级排序去重，读作品库与各作品自动进度筛选资格并按轮调用既有 `autopilot_run(maxSteps=1)`；暂停/取消队列项、停下/失败隔离；`autopilot/mod.rs` 导出，`commands.rs` 新增 `run_autopilot_queue_impl` 与 Tauri 命令 `run_autopilot_queue` 并注册。无新表/迁移/Engine/错误码。
  - 前端：`contracts.ts` 新增 `AutopilotQueueItemInput`/`AutopilotQueueRequest`/`AutopilotQueueItemResult`/`AutopilotQueueReport` 与 `FrontendPort.runAutopilotQueue`；`frontendPort.ts` 映射 `run_autopilot_queue`，`demoPort.ts` 提供演示实现；`projectLibraryStore.ts` 新增 `queueRows`/`queueControl`/`queueRunning` 等状态与 `prepareAutopilotQueue`/`moveAutopilotQueueRow`/`startAutopilotQueue`/`pauseAutopilotQueue`/`resumeAutopilotQueue`/`cancelAutopilotQueue`/单项暂停恢复取消/清空；新增 `AutoPilotQueuePanel.vue`（多书勾选、优先级上移下移、目标章数/每轮上限/卷末交接、暂停/继续/取消队列、单项暂停恢复移出、中文状态与失败分类），接入 `ProjectLibrary.vue` 并加入 `verify-product-ux.mjs` 活动页面清单。
  - 测试/文档：`autopilot::queue::tests` 3 项、`tests/b08_h03.rs::s3_1_autopilot_queue_advances_two_isolated_projects_and_keeps_pause_scoped`（两套独立临时作品库隔离推进、暂停不产生事件）、`tests/store/s3-multi-book-queue.test.ts` 6 项；`docs/architecture/LOCAL_TASK_MODEL_GATEWAY_BOUNDARY.md` 与 `tests/interface-boundary.test.mjs` 补充队列边界与符号。
- **2026-12-28 S3-5 只读运行报告与本地任务/模型网关边界**：
  - 后端：新增 `src-tauri/src/repositories/work_report.rs`（`WORK_RUN_REPORT_SCHEMA="work-run-report.r1"`、`work_run_report(connection, project_id)`，只读投影 summary/chapters/qualityTrend/autopilot/manualInterventions）；`repositories/mod.rs` 导出模块；`export.rs::write_work_run_report_json`（默认 `exports/work-run-report.json`，`.writing` 临时文件原子 rename、pretty JSON）；`commands.rs` 新增 `query_work_run_report_impl`/`export_work_run_report_impl` 与 Tauri 命令 `query_work_run_report`/`export_work_run_report`。
  - 前端：`application/contracts.ts` 新增 `WorkRunReportReceiptSummary`/`WorkRunReportChapter`/`WorkRunReport`/`WorkRunReportExport` 与 `queryWorkRunReport`/`exportWorkRunReport`；`infrastructure/tauri/frontendPort.ts` 映射两个新查询/命令；`browser-demo/demoPort.ts` 提供演示实现；`ui/stores/projectStore.ts` 新增同名方法与导出；`ProductionCenter.vue` 新增 `[data-work-run-report]` 只读面板（总览、质量与人味趋势、失败分类/自愈动作、待人工处理、刷新）及 `[data-export-work-run-report]` 导出与结果路径；`ui/presentation/jarvis.ts` 增加运行报告摘要类型、意图回答与 `/production` 路由词；`ProjectAssistantDock.vue` 加载当前项目运行报告摘要传入 Jarvis。
  - 文档/契约/测试：新增 `docs/architecture/LOCAL_TASK_MODEL_GATEWAY_BOUNDARY.md`（任务入口、`ProductionModelGateway`/`ProviderAdapter`/`ModelTransport`、只读报告三组边界）；新增 `src-tauri/tests/s3_work_run_report.rs` 2 项与 `tests/interface-boundary.test.mjs`；`tests/store/jarvis.test.ts` 增加运行报告问答；`tests/store/r2-document-ui-alignment.test.ts` 恢复区按钮统计排除 `[data-work-run-report]`。无新表/迁移/Engine/错误码，不调用真实模型、不产生费用。

### 2026-12-30 审查 A01–A14 定位

| 现象 | 当前入口与验证 |
| --- | --- |
| 终稿超区间或复制后停下 | `production::run_candidate_stage` 保留硬门，`DurableJobService::failed_candidate_error` 读取失败源，渲染收到 `outputFeedback` 重新写同章。断在扩写时仍可续写有效短稿。 |
| 技能执行声称超过证据 | `chapter_craft::audit_skill_signals` 输出文字检查、方法验证状态；`production::run_render_stage` 绑最终正文摘要，记录渲染、扩写、审读、改写、人味及连续性补修。 |
| 前置调度与本月预算 | `projectLibraryStore.runQueueLoop` 逐步发 IPC 和轮转；`autopilot::queue::KernelProbe` 通过只读连接与正式运行时共用月度预算计算。 |
| 签约重新评估与投稿 | `commands::query_production_center_impl` 刷新旧依据的就绪状态，`submission_batch::export_submission_batch_impl` 按请求号持久化清单和回放。 |
| 旧记忆、旧版本或汇总数字 | `repositories::work_memory::sync` 对齐回执，`work_memory::recall_within` 约束首条；`ui_projection::ordered_chapter_versions` 使用修订链；`work_report::work_run_report` 含无章调用。 |

### LIVE-CH01 原章复验定位

- 普通改写完成后仍有一个可用调用却未跑人味时，核对 `production::ReservedRuns`、`room_for_optional_polish`、`craft_call_with_resend` 与回执的 `craftSkills.humanity.rewrite`。
- 次日倒计时仍引用前夜，或午夜截止后凌晨场景仍称「距离截止还有」时，核对 `chapter_craft::number_time_findings` 和 `elapsed_deadline_countdown`。原期限未改变时用已过期衔接，有新期限必须先写清起点与依据。
- 定向改写回执中的 `returnedEdits`、`withinScopeEdits`、`applied` 可区分模型返回编辑、命中指定原文和通过正文守卫。`REWRITE_PASSAGES` 白名单允许 `humanityEditBudget`，其中净增减字数按当前正文和实际接受区间计算。

### LIVE-CH01-11 至 14 修订与登记

- RENDER 优先通过 `revisionDraft.previousBody` 取基线，测试请求的 `revision.sceneDrafts` 是顶层修订对象的布尔实验开关。
- 修改范围和关键事实检查见 `revision_acceptance.rs`。首稿、编辑前后和最终正文按同一个验收引用计算。拒绝通过原错误和 job 事件进入 `outputFeedback`，从而使同输入的旧坏稿检查点失配。
- 稿件页当前版本窗登记朱雀结果，经 `execute_command_impl` 到 `repositories::zhuque::record`。投影通过 `zhuque::current_result` 比较当前正式引用与正文 SHA-256。状态可读，现有生产质量报告保持自有口径。

### 2026-12-31 全项目只读审查（本文档复核，无代码改动）

- 本文档已补齐：后端 83 `.rs`（顶层 39）与新增文件 `humanity.rs` / `revision_acceptance.rs` / `submission_batch.rs` / `autopilot/*` / `repositories/zhuque.rs`；能力白名单按 `production.rs::provider_visible_input` 实值更新（含 `humanityAnchor`/`priorNarrativeBrief`/`humanityNotes`/`humanityRewrite`/`humanityEditBudget` 等）；前端 84 个 `.ts/.vue`（`.vue` 41：页面 21 + 组件 19 + 壳 1）、`WorkMemory.vue` 归位页面、`jarvis.ts` 补齐；命令前端 68 / 合同 70 / 注册 65；测试 103 文件（顶层 87）/ 前端 129 测试文件 / `scripts/` 143。
- 审查发现（详见 `CODE_MAP.md` 末节）：质量评分重复维恒 100、总分下界 ≈76.9 使总分闸不可达；strict 时间线/弱结尾钩子误伤；无主句/分镜体/占位名 HIGH 误拦；计划 landmark 原样引用与 `summary_where_scene_needed` 冲突；人味代理只看禁用词表与局部句长，改写量约 5%；`PLAN_STALE` 被自动驾驶误判为作者暂停；`run_autopilot_queue` 等 4 个命令未入命令合同；修订晚确认、`canon_relations` 不 supersede、待确认/丢弃 bundle 仍写 evidence/事件等数据一致性问题。

### 2026-12-31 第一批（RV-12/RV-01/RV-02/RV-03/RV-05）落地点

- `chapter_quality.rs`：`evaluate` 总分只按 `blocking=true` 权重归一；`is_repetition_code` 公开扩展；`timeline_signal` 小时刻度 + 跨夜容忍 + `strip_dialogue_text`；`ending_hook_signal` 末句纯总结 + `suggestion`。
- `production.rs`：`final_finding_codes` 纳重复类 MEDIUM；`benign_continuity_error`、`continuity_unverified`（结构字段/候选 HOLD `continuityReview.unverified`）；CHECK/CONFIRM 预算错误上抛；候选阶段 HOLD 位于确认重演阻断之后、硬事实阻断之前。
- `chapter_craft.rs`：`subjectless_sentence_entries`/`dialogue_sentence_mask`/`sentence_has_explicit_subject`；`text_integrity_findings` 去掉 `paragraph_style_findings`；`collect_plan_craft_strings`；`same_completed_outcome` 包含关系差异阈值。
- `provider.rs`：RENDER/PLAN 提示词改为 landmark 语义交付与单句段说明（RENDER 预算 11600 字符内）。
- `repositories/production.rs`：`hold_continuity_candidate` 的 job 状态允许集加 `FAILED`。
- 无表/列/迁移/Engine 变更；`TABLE_MAP.md` 不变。

### 2027-01-01 RV 第二批（RV-04/06/07/08/09）

- `commit/deltas.rs`：新增 `chapter_ordinal`；事实/关系 supersede 按章节号保护更晚 current，state 不覆盖更新章；`commit/mod.rs`：PENDING 修订决定跳过证据物化、替换旧 final 清理该章证据/事件、`materialize_confirmed_revision_evidence` 在确认事务内补写，新增只读 `diagnose_canon_temporal_anomalies`。
- `production.rs`：修订确认改走 `commit_with_post_apply` 并物化；重试源状态读取改调 `repositories/production.rs::job_status`（移除生产模块直写 SQL）；RV-08/09 引文扩段落、`humanityNotes`、段落级守卫、预算内第二轮；CRAFT v3 REVIEW_CHAPTER 按设计保持跳过。
- `humanity.rs` / `contracts/rules/humanity-r1.json`：`humanity.r5` 对白段口语分布（0.40）+ `adjacentSentenceChangeMin=1.0` + `charBigramEntropyMax=10.35` 扣分/触发；`style_anchor` 去掉显式主语与口癖配额；新增 `evaluate_passage`、`expand_quote_to_paragraph`、`paragraph_edit_does_not_worsen`。
- `chapter_craft.rs`：`normalize_typography` 保留重复感叹/问号毛边；`BROKEN_PARAGRAPH_CHARS=220`，`break_long_paragraphs` 改为句段合并并避免 201/402 字段落无法切分。
- `autopilot/{flow,kernel,queue,policy}.rs`、`repositories/{runtime,work_report,ui_projection}.rs`、前端 `projectStore.ts`/`ProductionCenter.vue`/labels/`RuntimeBanner.vue` 与命令合同 74 项：RV-06/07 自动化状态区分、CANCELLED 续跑、连续失败计数、错误码透出、报告口径与合同对齐。
- 测试新增/更新：`tests/rv04_data_consistency.rs`、`tests/rv08_humanity.rs`、`autopilot/tests.rs`、`autopilot/queue.rs`、`tests/s3_work_run_report.rs`、`tests/b08_h03/craft_v2.rs`、`tests/store/s1b-autopilot.test.ts`、`tests/humanity_guard_replay.rs` 及 5 个硬编码分值。
- 无表/列/迁移/Engine 变更；`TABLE_MAP.md` 仅补本批读写点说明。

### 2027-01-01 RV 第三批（RV-10/11）

- `repositories/provider.rs`：`sanitized`/`global_projection` 支持 `qualityMode` 清洗（默认关闭、`modelId` 去空、`temperature` 0–1.5、`chapterCostLimitCents` ≥0 整数、`fallbackToDefault` 默认 true）。
- `production.rs`：`QualityModeConfig`/`quality_mode_config`；`ResolvedProviderProfile.temperature`；`ConfiguredProductionGateway::resolve_step_profile` 仅 render 覆盖质量模型/温度；trait 默认 `quality_chapter_cost_limit_cents`/`quality_budget_fallback_profile`/`quality_failure_fallback_profile`；`execute_production_model_with_profile_once_inner` 按 `budget_actual_cost_cents` 达上限回退基础模型并保留失败运行，`Timeout`/`Unavailable` 以 `follow_up_spec(":quality-fallback")` 回退；`validate_actual_extraction` 增连续性处置必需、`TASK_SATISFIED` 必交后果阻断（`B08_REQUIRED_OUTCOME_UNMET:<taskId>:<观察状态|MISSING>`）与提交侧预留权威校验；`planned_stage_step` 校验阶段任务在 `VolumePlan` route 内。
- `planning.rs`：新增 `bind_planner_scope_choices`（`recompile_chapter_plan_owner`、`production.rs` 规划闭包、`commands.rs` 显式范围路径复用）保留规划器 `activeTaskRefs`/`reservationRefs` 并校验硬范围子集，仅原始模型输出缺字段或上下文硬范围无任务权威（如 opening bootstrap）时采用硬范围默认值；`validate_reservation_actions_with_volume_numbers` 要求场景预留需已声明；新增 `validate_chapter_reservation_authority`；`commands.rs` 非显式范围路径仍按就绪任务约束活动任务并保留预留选择。
- `provider.rs`：`request_payload_with_temperature`/`OpenAiCompatibleProvider::invoke_with_temperature`（仅有限覆盖替换温度，Xiaomi 保持 1.0）。
- `repositories/runtime.rs`：新增 `DurableModelRunner::budget_actual_cost_cents`（既有 `model_cost_ledger` 只读汇总）。
- `repositories/production.rs`：`CHAPTER_RUN_ALLOWANCE=16` 负责人保留注释。
- 前端：`src/application/contracts.ts` `QualityModeSettings`；`src/ui/pages/SettingsPage.vue` 全局 `data-quality-mode` 配置区与保存回写；`src/ui/presentation/productLanguage.ts` 新阻断文案；`tests/store/fx14-error-messages.test.ts` 断言；两个设置页下拉计数测试更新为 4。
- 测试：`production.rs`/`provider.rs` 新增 rv10 单测 4 项、`planning.rs` rv11 单测 1 项、`tests/p01_provider.rs` rv10 集成 2 项、`tests/b08_h03.rs` rv11 集成 2 项及默认夹具调整。
- 无表/列/迁移/Engine 变更；`TABLE_MAP.md` 仅补说明。

#### 2027-01-01 RV-13 审查缺陷修复（无新表/Engine）

- `commit/deltas.rs`：关系当前项查询与 supersede 增加 `object_id` 条件；诊断 `currentRelationConflicts` 按 subject/predicate/object 分组。
- `commit/mod.rs`：`FinalChapter` 重提交时的旧 `canon_evidence`/`canon_events` 清理仅在非待定修订时执行；`materialize_confirmed_revision_evidence` 在写入新证据前清理旧行，保证 DISCARD 保留旧正典。
- `production.rs`：`revision_retry_source_for_job` 在取消重试时读取已绑定的修订来源后再清除 `retry_of_job_id`；`repair_text_integrity` 移至修订事实/长度调整/质量评分与摘要之前。
- `chapter_craft.rs`：`placeholder_name_hits` 增加姓名后续边界判定；`chapter_quality.rs` 超长平坦结尾扣分调整；`revision_acceptance.rs` 新增 `fact_relevant_sentence` 并为 literal critical fact 保存 `context`。
- `submission_batch.rs`：`query_project_library_impl` 失败不再吞为 `{}`，直接返回错误、不落缓存失败 manifest；`autopilot/queue.rs` 移除硬编码 `DEFAULT_NOW`，新增 UTC 时间格式化函数；`ProjectAssistantDock.vue` 增加请求序号与 `currentProjectId` 复核。
- 测试：`chapter_craft`、`chapter_quality`、`revision_acceptance`、`production.rs::rv13_retry_revision_tests`、`autopilot/queue` 单测；`commit/deltas.rs` 关系回归；`rv04_data_consistency` 保留+丢弃证据回归；`b08_h03` 批次库错误回归；`tests/store/r2-document-ui-alignment.test.ts` 摘要竞态回归。无表/列/迁移/Engine 变更。

#### 2027-01-02 RV-14 第二轮审查缺陷修复（无新表/Engine）

- `chapter_craft.rs`：`placeholder_name_hits` 删除封闭 `NAME_FOLLOW` 白名单，改为排除 `ORDINARY_MOU_FOLLOW` 普通复合词；单测补 `王某突然说/王某皱眉/王某低声` 正例与 `向某个方向` 负例。
- `chapter_quality.rs`：`ending_hook_signal` 的 summary 条件改为只检查最后一句 `closing_question`/`closing_dialogue`/`closing_action`，不再被整段前文的对白或问号抑制；单测补混合对白+总结、问句+总结两种 weak 场景。
- `production.rs`：`should_run_second_humanity_round(first_round_applied, has_room)` 约束第二轮人类化改写只在第一轮实际应用编辑数 > 0 且仍有预留额度时运行；新增 `rv14d_second_humanity_round_needs_first_round_applied_edits` 单测。
- `autopilot/flow.rs`：`failure_count(None)` 只遍历 `target` 为空的失败事件，并在 `finalStatus == committed` 的非 STOP 项目级动作处重置；`tests.rs` FakeProject 增加 `fail_story_directions` 注入并新增 `rv14c_project_level_failure_count_ignores_chapter_history_and_resets`。
- `autopilot/queue.rs`：`run_autopilot_queue_impl` 的 `query_project_library_impl` 改为 `map_err` 上抛“自动推进队列无法读取作品库”；`current_utc_timestamp` 改为 `pub(crate)`；新增 `rv14e_queue_surfaces_library_error_without_skipping_books`。
- `submission_batch.rs`：删除 `DEFAULT_NOW`，缺省 requestedAt 复用 `crate::autopilot::queue::current_utc_timestamp`；`tests/b08_h03.rs` 第二个无 requestedAt 导出断言当前 UTC 格式且 manifest 同步记录。
- 无表/列/迁移/Engine 变更；无新错误码；未调用真实模型/朱雀。

#### 2027-01-02 RV-15 第三次审查缺陷修复（无新表/Engine）

- `chapter_craft.rs`：`placeholder_name_hits` 增加 `ORDINARY_MOU_PREFIXES` 条件，只有当上一字为功能词姓氏（于/向/任/余）且下一字为普通复合词首字时才排除；`s2_g7_placeholder_names_are_flagged_in_prose_and_plan` 补充 `王某日程/李某时间/赵某地位/王某人` 正例并保留普通词负例。
- `revision_acceptance.rs`：新增 `DeadlineTime { hour, minute }`、`parse_deadline_minutes`；`evening_deadline_hour` 支持半、分（需带“分”）、零点（按 24 点）及“整”；`compile_acceptance` 的 `criticalFacts` 增加 `minute`；`critical_fact_findings` 按分钟数比较；新增 `critical_deadline_supports_half_hour_quarter_and_zero_hour`。
- `submission_batch.rs`：新增 `batch_export_failure_reason(&ManagerError)`，按 `NO_CURRENT_FINAL_CHAPTERS`、`EXPORT_IO_ERROR`、`EXPORT_PATH_INVALID`、`EXPORT_ALREADY_RUNNING`、`EXPORT_FINALIZE_FAILED`、`EXPORT_SOURCE_CHANGED`、`EXPORT_SECURITY_SCAN_FAILED`、`EXPORT_CHUNK_BOUND_EXCEEDED`、`EXPORT_SCOPE_MISMATCH`、`RETRYABLE_MAINTENANCE_ERROR` 及 `ProjectNotFound`/`ProjectBusy` 映射具体提示；替换导出失败分支固定 reason；新增 `rv15c_batch_export_failure_reason_keeps_actionable_codes`；`src/infrastructure/browser-demo/demoPort.ts` 同步失败文案。
- 无表/列/迁移/Engine 变更；无新错误码；未调用真实模型/朱雀。

#### 2027-01-02 RV-15 后真模三章验收（无源码/表/契约变更）

- 验收使用既有 ignored 测试 `src-tauri/tests/real_provider_three_chapters.rs::configured_provider_generates_and_reloads_three_real_chapters`，隔离数据目录 `/private/tmp/moheng-real-rv15-3ch-20270102`，未改生产链/提示词/闸门/表结构。
- 3 章 COMMITTED v1（1806/1829/2316 字），3 份 ProductionReceipt（`PASS`/100，`chapter-quality.r2`），36 条 `model_runs` COMPLETED，`model_cost_ledger` 350315 tokens/`cost_cents=0`；测试 drop 后重开 `ProjectManager` 核对通过。
- 本次仅新增验收记录文档与归档证据；`CODE_MAP_DETAILED` 无代码位置变化。人工审读发现第 3 章 1 处时间算术叙述观察项（见 `REPAIR_PLAN.md`）。

#### 2027-01-02 RV-16 正文时间跨度算术硬事实（无新表/Engine/错误码）

- `chapter_craft.rs`：新增 `duration_span_findings`、`duration_span_finding`、`has_duration_span_cue`、`exact_duration_minutes`、`duration_unit_minutes`、`parse_spoken_number`、`dated_clock_anchors`、`clock_time_at`、`colon_time_at`、`apply_clock_period`、`dated_clock_span_minutes`/`dated_clock_absolute_minutes`、`format_dated_clock`/`format_duration_minutes`；`duration_span_mismatch`（HIGH）并入 `hard_fact_findings`。
- 行为：同段两个带日期+钟点锚点与带“从…到…”等跨度提示句中的精确时长（整整/足足/正好/恰好/刚好/总计/共计/一共/总共 + 小时/分钟，支持半/分/整、中文数字、跨年 11→1 月）比对，相差 >1 分钟即产出可定位 finding；顺带 `hard_fact_findings` 由 line 4873 附近扩展至含时间跨度检查（现入口行约 5373），finding 仍经 production.rs 主改写 `leading_findings`，残留走既有 `B08_NARRATIVE_REVIEW_REQUIRED`。
- 测试：`chapter_craft.rs::tests::rv16_dated_clock_span_must_match_the_stated_duration` 覆盖真模原句（75 小时 30 分钟 vs 72 小时）、正确 75.5 小时、同日 3.5 小时、无跨度提示、约数；`cargo test --lib` 805 passed、`rv04` 4 passed、`b08_h03` 197 passed。
- 无表/列/迁移/Engine/错误码变更；未调用真实模型/朱雀。
