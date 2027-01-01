# 墨衡需求任务拆解与进度表

> 需求来源：[PRODUCT_REQUIREMENTS_CURRENT.md](PRODUCT_REQUIREMENTS_CURRENT.md)（基线 2026-11-27，含 2026-12-08 至 2026-12-22 负责人更新）。  
> 审计日期：2026-12-22。方法：只读静态审查源码、现有测试、验收记录与隔离作品库；**未修改源码，未调用真实模型**。  
> 状态口径：`已实现` = 代码落点、合同/测试或既有验收能对应；`部分/有缺口` = 有实现但存在明确缺口或开关失效；`待验收` = 代码与离线测试存在，但需求要求的真实同作/真实模型/正式条件尚未闭环；`未完成` = 尚无满足验收口径的结果。

## 1. 用户与界面（需求 §1）

| 编号 | 任务 | 状态 | 代码落点 | 证据/测试与缺口 |
| --- | --- | --- | --- | --- |
| R1-01 | 多部作品本机维护，独立项目数据库、备份与导出 | 已实现 | `project_db/mod.rs`、`catalog/mod.rs`、`export.rs`、`repositories/ops.rs` | `project_lifecycle.rs`、`project_copy.rs`、`b04_ops.rs`、`b_r2_04b_export.rs` |
| R1-02 | 作者负责方向/设定/签约平台/正式修改；模型只给候选与审核结果 | 已实现 | `commands.rs`、`project_entry.rs`、`craft_setup.rs`、`signing.rs`、`repair.rs` | 写操作均经 `execute_command` 与提交回执；`repair.rs` 授权绑定；`b11_project_entry.rs`、`b10_*` |
| R1-03 | 界面只呈现作者语言，不显示内部引用、摘要、字段名、规则版本/JSON | 已实现（验收页例外） | `src/ui/presentation/productLanguage.ts`、`chapterQuota.ts`、`healthLanguage.ts`、`projectLabels.ts` | 普通页面通过 presentation 映射；`RealLlmGate.vue` 为验收专用技术页面；**P2-02** 逐页代码审计并修复：普通模式隐藏 token/字节/原始范围、`CommandFeedback` 移除技术来源列表、`PitchReview` 隐藏规则版本、`ProductionCenter` 加载错误产品化、`Completion`/`LongFormHealth` 动态文本过滤；**P4-01** 清理剩余页面与共享组件开发词/原始字段，签约结果显示“通过/未通过”，真机逐屏核对作品库/记忆/写作/设置通过；2026-12-24 P4-07 复查修复 WorkMemory/OpeningReady/StorySetup/CraftSetup 加载错误直出与 WorkMemory/DecisionInbox/HistoryCenter/CanonGraph 动态文本过滤，verify-product-ux 新增 errorMessageLeaks 反测 |
| R1-04 | 枚举显示中文；"回执/证据"等内部词改为作者语言 | 已实现（离线+真机复核） | `productLanguage.ts`、`decisionWorkspaces.ts`、`assistantPresentation.ts`、`homeNextStep.ts`、`workMemoryPresentation.ts` | 页面文案集中映射；**P4-01** 清理运行时后端文案中的“回执”，旧签约步骤在界面映射为中文，`verify-product-ux` 全量扫描含共享组件/插值/中文开发词；开发文档内部术语不面向作者；2026-12-24 P4-07 修复 DecisionInbox 的 BookPlan/Retcon 等英文分类直出，全部映射中文并过滤动态说明 |
| R1-05 | 技术细节仅在高级模式或开发工具可见 | 已实现 | `src/ui/stores/projectStore.ts`（`advancedMode`）、`ProductionCenter.vue`、`LongFormHealth.vue`、`VolumeWorkspace.vue` | 高级条件、token/字节、引用、规则等受 `advancedMode` 控制；**P2-02** 修复 `NarrativeValidation`/`CommandFeedback` 普通视图泄露技术明细并在组件测试中断言仅 advanced 可见；**P4-03** 设置页提供“显示技术详情”显式开关（内存态，无 localStorage 权威）；2026-12-24 P4-07 普通视图隐藏记录版本/规划版本/规划压力/容量预算与原始模型标识，仅高级模式显示；移除普通视图当前作品版本数字 |

## 2. 作品库与工作区（需求 §2）

| 编号 | 任务 | 状态 | 代码落点 | 证据/测试与缺口 |
| --- | --- | --- | --- | --- |
| R2-01 | 作品库查看、筛选、搜索、章节/成本/状态摘要 | 已实现 | `ProjectLibrary.vue`、`projectLibraryStore.ts`、`commands.rs::query_project_library`、`repositories/ui_projection.rs` | 前端查询与后端投影对应；`b01_library_revision.rs` |
| R2-02 | 顶部「等待决定」按作品计数，卡片「待决定 N」按事项计数 | 已实现 | `commands.rs::query_project_library_impl`、`ProjectLibrary.vue`、`jarvis.ts` | 2026-12-30 A14。单作品两项决定时顶部计一部，卡片显示两项；`b01_library_revision`、`fx3-library-progress`。 |
| R2-03 | 从作者创意或市场机会创建作品，市场机会须来源可用可选 | 已实现 | `CreationLaunch.vue`、`project_entry.rs`、`market_source.rs`、`project_entry_semantic.rs` | `b_r2_04a_market.rs`、`b11_project_entry.rs`；来源不可用/过期有错误码 |
| R2-04 | 作品重命名、归档、恢复、复制、移至回收范围；复制为独立项目/数据库，不继承运行任务 | 已实现 | `commands.rs`、`project_db/mod.rs`、`projectLibraryStore.ts` | `project_lifecycle.rs`、`project_copy.rs`、`project_hardening.rs` |
| R2-05 | 首页按当前记录给一个下一步，列已写章节、待决定、快捷入口 | 已实现 | `ProjectOverview.vue`、`homeNextStep.ts`、`query_project_overview`、`ui_projection.rs` | 投影读取权威卷章记录；`P0-02` 记录与回归 |
| R2-06 | 写作区展示当前章、生产进度、开篇三章、调用/费用/规则/记录 | 已实现 | `ProductionCenter.vue`、`productionRunState.ts`、`query_production_center`、`repositories/production.rs` | `productionRuntimeSync.ts`；额度/费用/运行态来自正式投影 |
| R2-07 | 故事区：方向、市场定位、设定、风格、分卷、完结准备 | 已实现 | `src/app/router.ts`、`PitchReview.vue`、`MarketStrategy.vue`、`StorySetup.vue`、`CraftSetup.vue`、`VolumeManager.vue`、`Completion.vue` | 路由与页面齐全；各页命令见代码地图 |
| R2-08 | 稿件区按卷/章看正式正文、版本全文、逐句对照、版本导出、默认最新有正文章 | 已实现 | `ManuscriptReader.vue`、`readerRevision.ts`、`textDiff.ts`、`query_chapter_*`、`repositories/export.rs` | `b2_reader_history_provenance.rs`、`chapter_version_read.rs`、`b_r2_04b_export.rs` |
| R2-09 | 资料库：作品图谱、长篇健康、来源证据 | 已实现 | `CanonGraph.vue`、`LongFormHealth.vue`、`health/mod.rs`、`query_book_health*` | 健康页/只读投影有测试（`b13_*`）；图谱页修订入口 2026-12-22 P0-01 已改为真实 `change_request_create` 字段并经 `impact_preflight` 进入历史中心，`fx3-canon-graph` 5 项通过 |
| R2-10 | 项目助手侧栏、切换作品开启独立会话、旧结果不串作品 | 已实现（遗留页面未接线） | `ProjectAssistantDock.vue`、`assistantPresentation.ts`、`supportSession`、`commands.rs` | 助手会话按作品绑定；`ProjectAssistant.vue` 已被 `/assistant` 重定向且未使用 |

## 3. 设定、开篇和签约（需求 §3）

| 编号 | 任务 | 状态 | 代码落点 | 证据/测试与缺口 |
| --- | --- | --- | --- | --- |
| R3-01 | 选择市场平台/故事方向，填写/确认设定与风格；候选过合同并由正式命令采用 | 已实现 | `project_entry.rs`、`project_entry_semantic.rs`、`craft_setup.rs`、`style_card.rs`、`Generation` 能力 `GENERATE_STORY_DIRECTIONS`/`GENERATE_STORY_BIBLE` | `b11_project_entry.rs`、`craft_v3_setup.rs`、`craft_v3_style_card.rs`、`craft_v3_contracts.rs` |
| R3-02 | 写作风格记录可维护；范文留本地、用于提炼规则；模型输入/导出各用允许字段 | 已实现 | `style_card.rs`、`craft_setup.rs`、`repositories/craft.rs`、`CraftSetup.vue`、`ui/presentation/craftSetup.ts` | `craft_v3_style_card.rs`、`craft_v3_setup.rs`；**P1-04**：前端 `styleCardProblems` 在确认前校验名称/口吻/各目标 min≤max/结构/规则/禁用数量，后端 `checked_card` 拒绝反向区间 `STYLE_CARD_TARGET_RANGE_INVALID`；风格原型候选仍为确定性生成，不经过模型网关 |
| R3-03 | 开篇由写作区启动；每章经正常审计提交形成正式章和回执 | 已实现 | `opening_start_creating`、`production.rs::run_chapter_production_inner`、`OpeningReady.vue` | 隔离作品第 1–3 章与第 4–11 章正式提交；`b02_commit_bundle.rs`、真实运行记录 |
| R3-04 | 签约评估用当前开篇版本与规则；不含"模型生成与平台规则兼容"项，其余合规/禁区/定位保留 | 已实现 | `signing.rs`（`OPENING_SIGNING_EVALUATION`、`S35` skill、`core_rules`/`deterministic_results`） | `b02_opening_evaluation.rs`、`WRITE-02A/B` 记录；评估使用审核模型配置 |
| R3-05 | 签约通过后作者明确确认平台；长篇生产读当前开篇、签约回执、批准的书规划；依据变化旧回执可查但需当前有效依据 | 已实现 | `signing.rs`、`require_current_signing_for_long_form_if_present`、`production.rs` 启动闸门 | `WRITE-02A/B`、`b08_h03` 签约与生产闸门回归 |
| R3-06 | 黄金三章硬条件：前三章主角具体变化，第一章压力落到主角并含时间点，宽松通道不放行 | 已实现 | `signing.rs` 确定性规则、`book_direction.rs`、`craft_plan.rs`、`chapter_craft.rs` | `testing` 中的黄金三章/开篇合同回归；第 1 章重规划保留完整开篇压力（见 R4-20） |
| R3-07 | 评估未通过逐项列出失败项、原文证据、修订入口、字数缺口、无法验证项；正文变化后提示旧回执过期/重评无变化 | 已实现（待全量 UI 文案复核） | `ProductionCenter.vue`、`OpeningReady.vue`、`signing.rs` 输出、`productLanguage.ts` | 评估回执含失败项/证据；`WRITE-02B` 已验证重评与修订后重评；**P1-04** 补质量聚合测试覆盖签约未确认/证据缺失的拒绝；全量页面状态未逐屏实测 |

## 4. 全书、卷和章节生产（需求 §4）

### 4.1 规划与换卷

| 编号 | 任务 | 状态 | 代码落点 | 证据/测试与缺口 |
| --- | --- | --- | --- | --- |
| R4-01 | 签约满足后创建/批准全书规划，生成卷意图、卷路线（阶段/小步/任务/退出条件/预留/跨卷责任） | 已实现 | `planning.rs`、`book_direction.rs`（`PLAN_BOOK_DIRECTION`/`PLAN_VOLUME_DIRECTION`）、`planning_create_volume_*` | `b07_h02*`、`b03_volume_planning.rs`、`craft_v3_plan_checks.rs` |
| R4-02 | 后阶段与前阶段明显重叠小步由查重规则过滤，阶段约束仍检查 | 已实现 | `book_direction.rs`（`tidy`/`direction_problems`/route checks） | `b07_h02*`、`b03_volume_planning.rs` |
| R4-03 | 章纲按当前卷权威路线与既有叙事状态编译；近章计划事件用于重演检查；下一章事实取正式正文/证据投影 | 已实现 | `planning.rs`、`craft_plan.rs`（`ChapterPlanner`、`prompt_ledger`）、`chapter_craft.rs` | `craft_v3_planning.rs`、`craft_v3_plan_checks.rs`、`craft_v3_plan_r2.rs` |
| R4-04 | 关闭卷核对退出条件并提交卷退出记录 | 已实现/部分验收 | `volume_lifecycle.rs::close_volume`、`repositories/volume_lifecycle.rs`、`VolumeWorkspace.vue` | `b09_h04.rs`/`b09_h04_scale.rs` 离线覆盖；**P1-05（2026-12-23）**：隔离作品经真实 UI 续写至 46 章（96,122 字），卷 1 `closeReadiness=READY`（goal ch42、climax ch46 SATISFIED）并成功关卷，`volumes.status=CLOSED`，退出记录 `exit:vol:7985c899c31377dca7e5bcde`；随后真实交接创建卷 2（49–96，PLANNING）。卷 2 第 1 章被 `B08_PRIOR_COPY_SPAN` 拦截未提交，正式完结未达成，登记结构性未完成；2026-12-24 P1-05 进展：第49–55章提交后共53章/110,440字，卷1 CLOSED；卷2仍 PLANNING/BLOCKED（余约21项任务）；负责人指示完结真实验收暂缓，正式完结未验收 |
| R4-05 | 换卷记录来源/目标，已提交交接可重放；新卷方向失败保留交接；目标卷可重试方向；部分完成可续编译；已有阶段/章节无重试入口；成功回执复用 | 待验收 | `volume_lifecycle.rs::handoff_*`、`book_direction.rs`、`planning.rs`、`repositories/volume_lifecycle.rs` | `b09_h04.rs`、`b09_h04_scale.rs`、`project_command_recovery.rs`；`WRITE-03` 同作已续写至第 25 章，但卷 1 仍 `closeReadiness=BLOCKED`（exitConditionGap=9、requiredTasksRemaining=8、remainingChapterCapacity=11），尚未合法关卷，下一卷方向/第一章未触发；2026-12-24 随 P1-05 暂缓完结真实验收；卷2第49–55章已提交，卷2尚未关闭 |
| R4-06 | 尚无卷目标/路线时明确缺什么并给分卷页入口；其他查询错误维持各自处理 | 已实现 | `VolumeWorkspace.vue`、`VolumeManager.vue`、`presentation/productLanguage.ts` | `WRITE-02C` 记录修复并验收 |

### 4.2 章节生产与暂停

| 编号 | 任务 | 状态 | 代码落点 | 证据/测试与缺口 |
| --- | --- | --- | --- | --- |
| R4-10 | 写手按章纲、选定字数区间和适用写作 Skills 生成正文 | 已实现 | `production.rs::render_input`、`craft_plan.rs`、`skills_v2.rs::select_for_step`、`chapter_craft.rs::guidance`、`chapter_length.rs` | 字数与 v2 Skills 按 stage/signals 自动注入；2026-12-22 P0-04 已移除前端伪 `skillsEnabled` 字段并同步测试，明确无作者开关（D-02 已解决） |
| R4-11 | 初稿超阈值重写/压缩/按规则删句，超硬限制失败反馈 | 已实现 | `production.rs`（RENDER 长度检查、`ADJUST_CHAPTER_LENGTH`、`CUT_CHAPTER`）、`chapter_length.rs` | `craft_v3_writing.rs`、`b08_h03` 长度/字数回归 |
| R4-12 | 未确认故事圣经时用已选蓝图+故事核心组装派生上下文 `derived:true`；空规则/人物/开篇弧线为未知不得编造；确认后以确认版为准 | 已实现 | `craft_plan.rs`、`production.rs::render_input`、`chapter_contract.rs` | `craft_v3_contracts.rs`、`craft_v3_planning.rs`、`craft_v3_writing.rs` |
| R4-13 | 局部改写用唯一可定位引文，只采纳通过检查的替换；与紧邻正文重复时跳过该条、同批其他合格替换仍采纳 | 已实现 | `production.rs::apply_edits_that_fit`、`chapter_craft.rs`、`provider.rs::REWRITE_PASSAGES` | `craft_v3_writing.rs`、批次 3/FX-17 离线回放记录 |
| R4-14 | 每章保留模型调用、草稿检查点、必要检查与决策状态；暂停/取消/恢复按作业状态生效；结果不明可查回执或按提示决定 | 已实现 | `production.rs`、`repositories/runtime.rs`、`project_db/mod.rs`、`ProductionCenter.vue` | `b03_runtime.rs`、`b08_h03` 控制/恢复测试、`production_pause/resume/cancel` |
| R4-15 | 待决定只保留作者可行动问题；内部审计记账不生成提醒；历史同类提醒处理后不再出现 | 已实现 | `production.rs`、`repositories/production.rs`、`DecisionInbox.vue` | `write01_revision_decision.rs`、`b08_h03`、隔离作品待决定清零记录 |
| R4-16 | 复核绑定原句、出现章节、当前正式版本；来源章错填但旧章原文不在输入范围时仍独立检查当前正文证据 | 已实现 | `chapter_craft.rs`（引用定位/证据核对）、`production.rs`、`commit/final_gate.rs` | `WRITE-01`、`QC` 回归、`b08_h03` 证据绑定测试 |
| R4-17 | 生产提交原子保存正式章、退出状态、审计结果、回执、事实与任务变化；终审不过保留未完成状态 | 已实现 | `commit/mod.rs`、`commit/final_gate.rs`、`commit/deltas.rs`、`production.rs` 提交段 | `b02_commit_bundle.rs`、`commit_integration.rs`、`b08_h03` |
| R4-18 | 候选被扣下显示章、原因、问题清单/原文、待复核草稿，并提供重新生成（修订则继续原意见）入口 | 已实现 | `ProductionCenter.vue`、`production.rs`（`hold_continuity_candidate`、`B08_NARRATIVE_REVIEW_REQUIRED` 等）、`productionRunState.ts` | 第 11 章真实扣章与重跑记录；`b08_h03` 挂起回归 |
| R4-19 | `REVISION_CONFLICT` 时重读当前修订号并自动重发一次；第二次仍冲突才提示作者 | 已实现 | `projectStore.ts`（运行命令确认/重试）、`commands.rs`、`project_db/mod.rs` | `fx10_project_writer.rs`、`project_command_recovery.rs`、`WRITE-01` 记录 |
| R4-20 | 第 1 章重规划保留完整开篇压力（事件/时间点/纸面方式），缺失时回填；闸门拒空和不完整 | 已实现 | `production.rs`、`craft_plan.rs`、`chapter_contract.rs`、`chapter_length.rs` | `craft_v3_planning.rs`、`b02_opening_evaluation.rs`、`craft_v3_contracts.rs` |
| R4-21 | 分场不得有无交代地点/时间/因果跳跃；人物不得用未见信息；关键道具出现前须先写出取出/递交/找到；规划约束+正文最短交代 | 已实现（规则/测试） | `chapter_craft.rs`、`craft_plan.rs`、`chapter_contract.rs`、`provider.rs` 提示词 | `craft_v3_prose_rules.rs`、`craft_v3_writing.rs` 规则回归 |
| R4-22 | 质量报告不通过（总分<75 或任一维<70）扣章不提交，展示扣章与维度证据 | 已实现 | `chapter_quality.rs::evaluate`、`production.rs`（CANDIDATE 段）、`ProductionCenter.vue` | `chapter_quality.rs` 单测、`craft_v3_writing.rs`；2026-12-22 P0-03 已统一口径：观察模式下省略 `plan_fulfilled`、其余四维归一（`chapter-quality.r2`、`OBSERVATION_ONLY`），CODE_MAP 与注释已同步 |
| R4-23 | 正文可证伪残缺（冒号/开引号/`（`结尾无内容、引号不配对、连续重复段）先改写，仍在则扣章说明 | 已实现 | `production.rs`、`chapter_craft.rs`（`B08_BODY_INTEGRITY`/`B08_TEXT_INTEGRITY`） | `craft_v3_writing.rs`、`b08_h03` 残缺/重复测试 |
| R4-24 | 章纲事件/结局/永久改变落地的语义判定沿用 2026-12-14 业主决定与 2026-12-22 成本审查观察口径；形态检查仍必须通过 | 需求已更新/已实现 | `production.rs:6372-6380` 字面判定停用；`6507/6522` `unfulfilled:None`；`CHECK_PLAN_LANDING` 真实提供方默认关闭；`craft_plan`/`chapter_contract` 保留章纲形态/落地动作检查 | 2026-12-22 P0-03 已把需求 §4.2 的 2026-12-13 旧硬扣条目注明为被最新观察口径替代；代码、需求、CODE_MAP、注释一致（D-04 已解决） |
| R4-25 | 每场章纲带一条落地动作（`craft.landmarks`）；计划期只查形态；语义落地观察不阻断；2026-12-22 真实提供方默认不发起观察调用 | 需求已更新/已实现 | `craft_plan.rs`、`production.rs`（`judges_plan_landing=false`）、`provider.rs::CHECK_PLAN_LANDING` | 形态检查有测试；真实提供方不调用，确定性夹具保留契约；`REPAIR_PLAN` WRITE-06 |
| R4-26 | 改写揭示句不得整句换掉：替换后原句专有内容保留不到一半则拒绝 | 已实现 | `chapter_craft.rs`、`production.rs::apply_edits_that_fit` | `craft_v3_writing.rs`、RP/批次规则测试 |
| R4-27 | 正文有人工创作痕迹：口语、打断、口癖、节奏与长短错落，禁 AI 腔/对称解释/三连排比；改写与字数调整不得抹平；朱雀达阈值并留档 | 部分完成（2026-12-27 跨章复测未通过） | `provider.rs`（`RENDER_CHAPTER_CRAFT` v5、`REWRITE_PASSAGES`、`ADJUST_CHAPTER_LENGTH`）、`model_output.rs` 回归 | 2026-12-24 v5 第26章单章：人工 100%/疑似AI 0%/AI 0%（`verification/2026-12-24-p106-zhuque.json`）；但 2026-12-24 golden3 与 2026-12-27 跨章 6 章（应用当前 renderModelId=deepseek-v4.1-flash）均为人工 0–13%/疑似AI 87–100%，未达阈值（`verification/2026-12-27-real6-zhuque.json`） |
| R4-28 | 2026-12-22 成本/控制链更新：默认额度 16；规划预览自动补齐；真实模型按能力白名单；阶段步/叙事确认去无关上下文；只观察调用关闭 | 需求已更新/已实现（离线） | `repositories/production.rs:223`、`planning.rs::fit_horizon_preview`、`production.rs::provider_visible_input`、`provider.rs` | `cargo test --lib` 679 项、规划 horizon 2 项、`b08_h03` 额度 2 项通过；首次使用新白名单的真模生产未跑（无新增费用） |

## 5. 事实、作品记忆和人工修改（需求 §5）

| 编号 | 任务 | 状态 | 代码落点 | 证据/测试与缺口 |
| --- | --- | --- | --- | --- |
| R5-01 | 正式事实、事件、人物知情、关系、伏笔、谜题、任务进度独立记录与来源；图谱/版本/历史/健康读正式记录与派生投影 | 已实现（图谱页待修） | `repositories/narrative.rs`、`commit/deltas.rs`、`health/mod.rs`、`repositories/ui_projection.rs` | `b05_narrative.rs`、`b13_*`；图谱页提交变更载荷不匹配见 D-01 |
| R5-02 | 审计先对齐引文再应用谓词/主体/时间/证据/冲突；A 级物件持有引用必须含物件名；缺物件候选及依赖知识不入正式提交；已提交引用走更正流程 | 已实现 | `production.rs` AUDIT、`canon_semantics.rs`、`repositories/narrative.rs` | `craft_v3_facts.rs`、`b05_narrative.rs`、`b08_h03`；批次 10 数据审计一致 |
| R5-03 | 写作规矩与作者更正可保存/撤回 | 已实现 | `commands.rs`（`writing_rule_add`/`memory_correction_*`）、`repositories/work_memory.rs` | `wm2_owner_corrections.rs`、`A02`/`P2-01` 记录 |
| R5-04 | 作品记忆由正式回执派生；细节≥2 章才转正；写腻不召回；召回按人物/章纲分档，上限 40 条/6000 字，记录裁掉数；对象纠正须匹配设定/事件/人物；`query_memory_view`；时间线最近 40+点名；无向量检索 | 已实现 | `work_memory.rs`、`repositories/work_memory.rs`、`craft_plan.rs`、`production.rs` | `wm1_work_memory.rs`（含 3000 章性能）、`wm2_owner_corrections.rs`、`wm3_memory_view.rs`；**P1-07** 新增 `b14_memory_3000`（3000 章/18,002 条，debug 1533ms、release 210ms）；**P4-02** 新增“资料库 → 作品记忆”页与 `query_memory_view` 前端端口，助手新增 `query_work_memory`，真实 25 章作品页面/助手验收通过 |
| R5-05 | 正式设定修改走变更申请/确认；助手可起草故事底稿前后对照、承接写作规矩/伏笔调整；全书/本卷规划改稿由助手侧栏发起；作者核对影响范围/版本后决定 | 已实现 | `change_retcon.rs`、`assistant_intent.rs`、`HistoryCenter.vue`、`ProjectAssistantDock.vue`、`CanonGraph.vue` | `b12_change_retcon.rs`、`fx21_assistant_intent.rs`；助手/历史流程可用；图谱页快捷变更 2026-12-22 P0-01 已按真实字段创建提案并进入影响预检/历史中心（D-01 已解决） |

## 6. 项目助手（需求 §6）

| 编号 | 任务 | 状态 | 代码落点 | 证据/测试与缺口 |
| --- | --- | --- | --- | --- |
| R6-01 | 模型可用时从 18 项只读问答菜单生成有限步查询（注册表 28 项），匹配能力/参数/项目范围/章节或实体；无模型用确定性查询 | 已实现 | `assistant_answer.rs`（`PLANNER_MENU`、`checked_plan`、`MAX_*`）、`assistant_intent.rs`、`commands.rs` | `assistant_answer.rs`、`real_provider_assistant_answer.rs`（真模 ignored）；**P4-02** 新增记忆能力与意图正反测试 `p4_assistant_memory_plan.rs`、`wm3_memory_view.rs`；2026-12-23 真模记忆问答通过（3 次调用/3 分） |
| R6-02 | 只调用注册查询处理器；首次全空最多补查一轮；未知能力/错误参数/DB 错误分支明确；用户可看步骤 | 已实现 | `assistant_answer.rs::checked_plan`、`ensure_question_coverage`、`commands.rs` | `assistant_answer.rs`、`b05_narrative`/`b04_b06_commands` 查询回归 |
| R6-03 | 首次组合是草稿；另一模型调用逐句支持/推断/不支持；可展示结论随复核与引用有效性决定；证据不足/冲突提示继续核对 | 已实现 | `assistant_answer.rs`（`COMPOSE_ASSISTANT_ANSWER`/`CHECK_ASSISTANT_ANSWER`、`grounded_answer`） | `assistant_answer.rs`、`real_provider_assistant_answer.rs`（ignored）；`RESULT_PROMPT_CHARS=4000` |
| R6-04 | 展开依据按最终回答引用记录展示；证据仅来自本次作品查询；模型支持程度是判断，作者仍看原记录 | 已实现 | `assistantPresentation.ts`、`assistant_answer.rs`、`repositories/support.rs` | 前端展示与后端 grounding 对应；`assistant_answer.rs` |
| R6-05 | 受限修复：重建投影/索引、重编译章纲、重规划卷路线；授权绑定作品/版本/操作摘要；执行后回读核验既有回执 | 已实现 | `repair.rs`、`commands.rs`（`repair_plan_create/authorize/execute`、`query_assistant_repair_plan`）、`ProjectAssistantDock.vue` | `rp1_repetition.rs`、批次 5/7 验收记录（授权修复回执）；本轮仅静态核对 |

## 7. 模型服务、预算与凭据（需求 §7）

| 编号 | 任务 | 状态 | 代码落点 | 证据/测试与缺口 |
| --- | --- | --- | --- | --- |
| R7-01 | 七家预设+自定义接口；读取模型列表/手填模型；步骤可指定模型与思考设置 | 已实现 | `provider.rs`、`SettingsPage.vue`、`providerPresets.ts`、`commands.rs::provider_list_models/test_provider` | `p01_provider.rs`、批次 P1-03/R06 记录；其他六家缺真模凭据仍属外部环境 |
| R7-02 | 密钥存 OS 凭据存储，按服务商标识+规范化基地址绑定；列表/测试/正式调用同规则；改接口清未保存密钥；旧密钥需准确地址重输；诊断只返回配置状态 | 已实现 | `provider.rs`（凭据存储/地址绑定）、`SettingsPage.vue`、`project_db` | `p01_provider.rs` 脚本化/假传输测试，含密钥不泄漏与地址绑定；macOS Keychain 部分本机用例 |
| R7-03 | 模型调用与预算记账；作品查看章节成本/用量/预算状态；缺配置/额度不足/结果不明对应停止或复核 | 已实现 | `model_cost.rs`、`repositories/runtime.rs`、`production.rs` 预算闸门、`repositories/production.rs` | `b03_runtime.rs`、`b08_h03`、`WRITE-04/06`、隔离库 11 章费用核对 |
| R7-04 | 模拟签约用当前审核模型配置（未单选沿用默认）；调用前按实际服务商/模型查价格与作品预算，同一配置发送与记账 | 已实现 | `signing.rs::execute_opening_evaluation`、`provider.rs`、`model_cost.rs` | `WRITE-02A` 28 项签约/开篇回归；真实 Qwen 评估回执记账 |
| R7-05 | 单章默认额度 16；控制链固定开销受审查；真实模型只收提示词实际读取字段；上下文有硬上限，避免随章数线性膨胀 | 需求更新/已实现（离线） | `repositories/production.rs`、`production.rs::provider_visible_input`、`planning.rs::fit_horizon_preview`、`craft_plan.rs` 上限 | 679 库测试+horizon 2+额度 2 通过；系统提示词仍长（PLAN≈18k/RENDER≈13k 字符）；首次白名单真模生产待验 |

## 8. 阅读、导出、备份与完结（需求 §8）

| 编号 | 任务 | 状态 | 代码落点 | 证据/测试与缺口 |
| --- | --- | --- | --- | --- |
| R8-01 | 阅读页按卷/章加载正式正文，版本全部可读、对照上一版、版本导出 TXT；打开默认最新有正文章 | 已实现 | `ManuscriptReader.vue`、`repositories/ops.rs`、`repositories/export.rs`、`textDiff.ts` | `b2_reader_history_provenance.rs`、`chapter_version_read.rs`、先期 P1-04/R03 记录；**P2-02** 复核版本对照/导出 UI 无内部标识直出 |
| R8-02 | TXT 导出整部/当前卷按正式快照，报告进度，完成展示文件与回执；已移除文件不再显示为可用，可重导 | 已实现 | `export.rs`、`repositories/export.rs`、`ManuscriptReader.vue` | `b_r2_04b_export.rs`、P1-03/R07/R02 记录 |
| R8-03 | 修订沿用原章纲/事实重写并经同一质量门提交新正式版本；旧版保留；改变事实/知情/任务/伏笔生成「剧情事实」待确认，确认后才写入 | 已实现 | `production.rs`（`chapter_revision*`、`confirm_chapter_revision`）、`repositories/production.rs`、`DecisionInbox.vue` | `WRITE-01`、`write01_revision_decision.rs`、`b12_revision.rs` |
| R8-04 | 同章再次修订新稿保存时旧稿未确认剧情决定过期；旧决定仍在已处理记录；确认只采用当前正式稿事实，旧窗口提交提示刷新 | 已实现 | `commit/final_gate.rs`、`repositories/production.rs`、`DecisionInbox.vue` | `WRITE-01` 10 项 Rust+5 项前端定向与桌面双版本验证 |
| R8-05 | 阅读页先选「改这一章」或「只影响后面」；后者不改正文，记为往后章节写作要求，规划/写作遵守，可在设置撤销 | 已实现 | `readerRevision.ts`、`memory_correction_add`、`repositories/work_memory.rs`、`SettingsPage.vue` | `A02`、`wm2_owner_corrections.rs`、`P2-01` 回归 |
| R8-06 | 修订给出影响清单：比对后续章纲逐字引用本章改前原文的章/句/是否已提交；只报告不自动改；未定章纲明确说明 | 已实现 | `production.rs::revision_impacts`、`b12_revision.rs`、`readerRevision.ts` | `A03`/`P1-03/R07` 记录、`b12_revision.rs`；**P1-03** 新增 `b08_revision_impacts`（逐字引用正例/未定章纲负例/正文未变无影响） |
| R8-07 | 修订不是重新规划：章纲、卷路线、已完成前章不受影响；只重写本章并提交新版本 | 已实现 | `production.rs::run_chapter_production_inner` 修订分支、`commit/final_gate.rs` | `b12_revision.rs`、`WRITE-01` 记录 |
| R8-08 | 版本列表仅列正式正文版本（v1/v2/当前标记/初版或按修订重写版） | 已实现 | `ManuscriptReader.vue`、`query_chapter_versions`、`repositories/ui_projection.rs`、`repositories/endgame.rs` | `chapter_version_read.rs`、`b2_reader_history_provenance.rs`；**P1-04** 新增 `b08_quality_and_versions` 断言仅 FinalChapter 进入版本列表、v1 FIRST_VERSION/current=false、v2 REVISION/current=true 且排除 ChapterPlan |
| R8-09 | 首次写作消耗本章额度；修订需额度；阅读页直接说明并「为本章追加额度并重试」继续原修订、不重复生成请求；写作页显示被修订章额度 | 已实现 | `chapterQuota.ts`、`ManuscriptReader.vue`、`ProductionCenter.vue`、`production_reset_chapter_quota` | `WRITE-01/02`、`b12_revision.rs`、先期桌面修订加额验收 |
| R8-10 | 修订停半途（失败/阻断/暂停）写作页显示被修订章，主按钮按原意见继续修订，不转下一章 | 已实现 | `ProductionCenter.vue`、`projectStore.ts`、`productionRunState.ts` | `WRITE-01` 复现与桌面双版本验证；`b12_revision.rs` |
| R8-11 | 每作品独立数据库、可重建投影、本地备份；恢复前校验散列/项目身份，准备副本，维护态替换正式库；中断恢复识别记录并保留/清理；正式库未启用保留原库/辅文件 | 已实现 | `project_db/mod.rs`、`repositories/ops.rs`、`backupRestore.ts`、`SettingsPage.vue` | `project_hardening.rs`、`b04_ops.rs`、批次 1–2 A04 恢复中断验收 |
| R8-12 | 全书完结依据正式章、卷进度、责任、结尾检查形成结论；硬性待完成/证据缺失展示待处理状态 | 待验收 | `endgame.rs`、`repositories/endgame.rs`、`Completion.vue`、`b14_*` | `b14_endgame*.rs` 离线 6 态/约束覆盖；`WRITE-03` 同一作品已到第 25 章（53,911 字），卷 1 仍 `closeReadiness=BLOCKED`（gap=9、requiredTasksRemaining=8），未合法关卷，正式完结入口未触发；2026-12-24 随 P1-05 暂缓完结真实验收；隔离作品53章/110,440字、卷2仍 PLANNING/BLOCKED，未形成正式完结验收记录 |

## 9. 验收标准和证据（需求 §9）

| 编号 | 任务 | 状态 | 代码落点/证据 | 缺口 |
| --- | --- | --- | --- | --- |
| R9-01 | 跨接口切换时未绑定凭据地址不能用旧密钥；隔离测试检查前端传参与后端凭据命名 | 已实现 | `provider.rs`、`p01_provider.rs` | 仍需按发布环境凭据存储复核 |
| R9-02 | 恢复中断：正式库改名后、恢复副本启用前中断，重开读原库；失败路径保留复核状态 | 已实现 | `project_db/mod.rs`、`project_hardening.rs`、批次 1–2 A04 | — |
| R9-03 | 作品隔离和助手答复：切换作品不显示旧回答；错参数不转无效查询；相反陈述缺复核不支持；引用面板含实际记录 | 已实现 | `assistant_answer.rs`、`supportSession`、`ProjectAssistantDock.vue` | 真实模型回复仅显式开启，默认夹具验证 |
| R9-04 | 生产回归：跨阶段换措辞不直接传入后阶段；错填来源走复核；改写不加邻接重复；A 级物件候选须含对应引文 | 已实现 | `production.rs`、`chapter_craft.rs`、`canon_semantics.rs` | 相关集成/规则测试覆盖 |
| R9-05 | 换卷与导出：已交接卷可补生成方向且原交接有效；文件移除后导出页不显示为可用完成结果 | 待验收 | `volume_lifecycle.rs`、`export.rs` | 导出有测试；第 25 章后卷 1 仍未满足关卷条件（`closeReadiness=BLOCKED`、gap=9、requiredTasksRemaining=8、remainingChapterCapacity=11），补生成方向/换卷待同作关卷后验收（`WRITE-03` 尚未到换卷）；2026-12-24 随 P1-05 暂缓完结真实验收；卷2未关闭，导出与换卷真实验收继续待定 |
| R9-06 | 十章流程：正式章 1–10 存在，核验每章版本/回执/审计/章纲，流程、证据绑定、复核、质量状态输出 | 已实现（25 章真模样本） | 隔离作品已提交 1–25 章 53,911 字（全部 COMMITTED v1）；第 12–25 章 14 章 30,266 字 | 2026-12-22 当前构建真实模型续写：第 12–25 章新增 209 次调用、476 分（¥4.76），25 章累计 996 分（¥9.96）；逐章版本/回执/章纲/审计提醒与重开核对一致；真实关卷仍未满足（WRITE-03） |
| R9-07 | 质量通过四条：签约 pass 且平台确认；无明显硬伤；字数在区间；数据不丢不错乱 | 已实现（持续核验） | `chapter_quality.rs`、`production.rs`、`repositories/work_memory.rs` | 隔离 11 章数据审计一致、待决定 0；**P1-04** 新增 `b08_quality_and_versions`：签约未确认/硬伤/连续性阻断/字数越界/制品事实记忆不可读分别拒绝，全通过为 PASS |
| R9-08 | 人工创作特征（2026-12-22）：正文有人工节奏/口语/口癖，禁 AI 腔；朱雀达阈值并留档旧/新数值 | 部分完成（2026-12-27 跨章复测未通过） | `provider.rs` 提示词、`model_output.rs` 回归 | 2026-12-24 第26章单章人工100%/疑似AI0%（`verification/2026-12-24-p106-zhuque.json`）；2026-12-27 跨章6章全部未达阈值，人工13.14%/0%/0%/0%/0%/0%（`verification/2026-12-27-real6-zhuque.json`） |
| R9-09 | 发布：源码类型检查、项目关卡、回归通过；真实模型回答/真实换卷/当前 macOS/Windows 安装各有证据 | 待验收（发布后置） | 本轮 681 库测试+定向集成；历史 `P1` 记录；2026-12-22 25 章真实模型验收（第 12–25 章 209 次新调用、476 分）；2026-12-23 作品记忆真模问答（3 次调用/3 分） | 真实模型回答与记忆问答已有证据；Windows MSI、Apple Silicon、当前安装包重验与真实换卷（卷 1 仍 BLOCKED）为发布待办；2026-12-24 离线回归已恢复全绿（typecheck/verify/verify:product-ux、Node406里405通过1跳过0失败、Vitest63文件367项、Rust --lib 691项；运行时证明见 docs/development/verification/2026-12-24-p4-07-later01-runtime-proof.md）；P2-01安装包签名与P1-05完结真实验收仍未完成 |
| R9-10 | 默认测试不调用真实模型；真模需显式开关/ignored 并留脱敏证据 | 已实现 | `src-tauri/tests/real_provider_*`（`#[ignore]`+环境变量）、`fx17_real_replay` 离线回放 | 本轮零真模调用；`real_ipc_e2e` live 用例同样 ignored |
| R9-11 | 敏感信息与导出边界：凭据不泄漏；导出扫描私有 canary/凭据模式 | 已实现 | `provider.rs`、`export.rs`、`p01_provider.rs` | 导出测试含 canary 扫描；凭据路径有脚本化/假服务测试 |

## 10. 数据表治理与文档基线（需求 §10）

| 编号 | 任务 | 状态 | 代码落点/证据 | 缺口 |
| --- | --- | --- | --- | --- |
| R10-01 | 单作品库分权威层→提交/回执层→运行/预算层→派生投影层；投影可重建，不能成为第二权威；107 表登记在 TABLE_MAP | 已实现（需持续维护） | `project_db/mod.rs`、`src-tauri/migrations`、`TABLE_MAP.md` | 本轮新增文档未改表；半接表见 R10-03 |
| R10-02 | 死表治理：原 20 死表经 0021 删除 19 张，仅留 `arcs` 结构占位；冻结迁移 0001–0006 未改；清理复制策略/治理目录引用 | 已实现 | `src-tauri/migrations`、`project_db/connection.rs`、`TABLE_MAP.md` | 应以迁移文件与复制策略回归复核 |
| R10-03 | 半接表澄清：`canon_timepoints` 0 写入（时间在 `canon_events`）；`planning_state_ledger_index` 义务/伏笔 id 恒空；`quality_trend_projection` 只读不写 | 已实现（明确冻结） | `TABLE_MAP.md`、`repositories/narrative.rs`、`repositories/health.rs`、`repositories/volume_lifecycle.rs` | **2026-12-22 P1-07**：三表/字段在 TABLE_MAP 标 `FROZEN` 并注明回归；`narrative` 保留 `canon_timepoints` 只读兜底、`health` 仅 `NOT EXISTS current_receipts` 时读旧缓存、ledger 义务/伏笔占位 `[]` + 注释；`table-map-freeze.test.mjs` 与 `b14_memory_3000`（3000 章 18,002 条记忆召回）通过 |
| R10-04 | 十章硬伤：正文 JSON 花括号/围栏/转义/`}，{` 拼接阻断；改写后仍与前文数量/日期/寿元冲突阻断 | 已实现 | `production.rs`（`B08_BODY_INTEGRITY`、`B08_ESTABLISHED_FACT_CONFLICT`）、`chapter_craft.rs` | `b08_h03`、`craft_v3_facts.rs`、真实第 11 章扣章记录 |
| R10-05 | 十章数据面审计：正式章/回执/门证书/证据引用/模型账目对齐；事实对象键、记忆投影、job_steps、volume_plan_index、mystery_states、事件主体/时间等治理修复 | 已实现（隔离 11 章复核） | `repositories/*`、`production.rs`、`run_memory_sync` | 隔离 11 章 23,645 字、摘要/引用/原话范围/记忆同步一致；`TABLE_MAP` 仍登记半接项 |
| R10-06 | 任何审查/修改前读需求/架构/CODE_MAP/TABLE_MAP；表状态或架构变化同步文档；交付卫生按 AGENTS | 已实现（本轮遵从只读） | `AGENTS.md`、`docs/development/CODE_MAP.md`、`docs/development/CODE_MAP_DETAILED.md`、`TABLE_MAP.md` | 本轮未改源码；文档入口需保持同步 |

## 11. 本轮核对发现的明确问题（按严重度）

| 编号 | 问题 | 影响需求 | 证据 | 建议修复归属 |
| --- | --- | --- | --- | --- |
| D-01 | 图谱页 `change_request_create` 发 `{kind:'canon_revision',request}`，后端 `change_retcon.rs` 要求 `changeRequestId/changeType/scope/summary` 等；真实后端会拒绝，Demo 的 default 分支会伪装成功 | R2-09、R5-05 | `CanonGraph.vue` 已改；`fx3-canon-graph.test.ts` 5 项通过 | **已解决 2026-12-22 P0-01**：规范字段创建提案，成功后 `impact_preflight` 并跳转历史中心 |
| D-02 | 前端 `production_start` 带 `skillsEnabled`，但 Rust 全仓无读取；写作 Skills 依据阶段/信号总是注入，开关无法控制 | R4-10、R7-05 | `ProductionCenter.vue`、`readerRevision.ts`、`RealLlmGate.vue` 已移除该字段；`b10-ui`/reader 测试更新 | **已解决 2026-12-22 P0-04**：删除前端伪开关；v2 Skills 按 stage/signals 自动注入并在文档说明 |
| D-03 | 质量评分文档/口径：`CODE_MAP` 称五维固定权重，实际 `production.rs:6522` 传 `unfulfilled:None`，`chapter_quality.rs:177-186` 省略 `plan_fulfilled` 并四维归一；注释“scores 100”不准确 | R4-22、R10 文档基线 | `chapter_quality.rs` 12 项单测通过；`CODE_MAP.md`/`production.rs` 注释已同步 | **已解决 2026-12-22 P0-03**：统一观察口径四维 r2 文档与注释，保留单测契约 |
| D-04 | 计划事件/结局/永久改变落地：需求 §4.2 写“改写后仍未落地扣章”，代码 `planned_scene_findings`/`B08_PLAN_UNFULFILLED` 已注释，`unfulfilled:None`，模型判定只记录且真实提供方关闭 | R4-24、R9-07 | `PRODUCT_REQUIREMENTS_CURRENT.md` §4.2 已注明 2026-12-13 条目被 2026-12-14/2026-12-22 口径替代；`chapter_quality` 回归通过 | **已解决 2026-12-22 P0-03**：确认以最新业主观察口径为准，消除需求自相矛盾；不改码恢复硬扣 |
| D-05 | 前端契约声明 6 个命令类型无 Rust 实现：`market_pulse_refresh/book_plan_create/volume_plan_build/volume_production_start/volume_production_pause/revision_request`；Demo 可伪装处理，正式后端会 `IPC_UNSUPPORTED` | R2、R8、R10 | `src/application/contracts.ts`、`demoPort.ts`、`tests/b02-capability-coverage.test.mjs`、`tests/store/receipt-parity.test.ts` | **已解决 2026-12-22 P1-01**：6 个无后端声明已删除（CommandType 66 个，逐一有 Rust handler）；Demo 删除对应分支，未知命令返回 failed/不支持提示；新增静态覆盖与 `DEMO-UNKNOWN-COMMAND` 用例 |
| D-06 | `production.rs` 定义 `RECONCILE` 阶段但无 `update_stage("RECONCILE")`；提交后对账直接执行；`commands.rs` `execute_runtime_command` 保留不可达 `production_start` 分支 | 代码地图/维护性 | `production.rs`、`repositories/production.rs`、`repositories/runtime.rs`、`commands.rs`、`contracts.ts`、`ProductionCenter.vue` | **已解决 2026-12-22 P1-03**：删除 `RECONCILE` 阶段（过期规划阻断阶段改 `PLAN`，错误码仍 `PLAN_STALE`）；删除不可达 `production_start` 分支及 `runtime_job_spec`/`JobSpec`；相关测试同步 |
| D-07 | `provider.rs` 提示词回归列表未覆盖 5 个控制能力；`CODE_MAP` 能力清单只列 9 个生产能力，遗漏 20+ 个入口/助手/方向能力 | 文档基线/维护性 | `provider.rs`、`CODE_MAP.md`、`CODE_MAP_DETAILED.md` | **已解决 2026-12-22 P1-03**：提示词回归覆盖 31/31 能力（含 `VERIFY_STAGE_STEP`/`CONFIRM_NARRATIVE_CONTINUITY`/`CHECK_CONTINUITY`/`SELECT_MAIN_EVENT`/`CHECK_PLAN_LANDING`）；代码地图补全并同步 |
| D-08 | 前端 `production/skills/runtime.ts`（v1.2.0 技能封装）与 `generated/contracts/validators.ts` 未被生产引用；`ProjectAssistant.vue`/`ProjectSwitcher.vue`/`UnavailableFeature.vue` 未接线 | 维护性/死代码 | `AppShell.vue`、`ProjectSwitcher.vue`、`ProjectAssistant.vue`、`UnavailableFeature.vue`（已删）、`production/skills/runtime.ts`、`generated/contracts/validators.ts` | **已解决 2026-12-22 P1-03**：`ProjectSwitcher` 已接入 `AppShell`；删除 `UnavailableFeature.vue`；`ProjectAssistant.vue` 注明为 B11/B12 静态证据夹具（路由重定向）；`runtime.ts` 注明仅 B10 契约测试夹具；`validators.ts` 为生成合同校验资产（供工具/测试）；无未说明的接线死文件 |
| D-09 | 系统提示词本身很长（PLAN≈18k、RENDER≈13k 字符），且新 `provider_visible_input` 未覆盖非生产能力（方向/圣经/助手/签约等原样透传） | 成本/走偏风险（R7-05） | `provider.rs`、`production.rs::provider_visible_input`、`cost_review` 单测 | **已解决（离线）2026-12-22 P1-02**：31 个模型能力全部有显式字段白名单（保留 `prompt`/动态 `*Feedback`）；PLAN 17,961→16,071、RENDER 13,067→11,124 字符并锁定预算；`CHAPTER_RUN_ALLOWANCE` 保持 16；2026-12-22 P2-03 第 12–25 章真模验证完成：当前构建 14 章正式提交、209 次新增调用、476 分（25 章累计 996 分），提示词/白名单在真实运行生效，未见系统性跑偏；后续继续观察 |

## 12. 统计与结论

- 需求任务表共 **91 项**：已实现/已完成 **86 项**；部分验收 **1 项**（R4-04）；待真实验收 **4 项**（R4-05、R8-12、R9-05、R9-09，其中前 3 项随 P1-05 完结真实验收暂缓，R9-09 发布后置）。  
- 创作链本身第 1–25 章已在隔离作品真实跑通并核对数据一致（53,911 字，累计实际费用 996 分；第 12–25 章为当前构建新白名单/提示词下的真实新稿）；**P2-03 已完成**。**关卷/下一卷/完结（WRITE-03）和朱雀（WRITE-05）仍未闭环**：第 25 章后卷 1 `closeReadiness=BLOCKED`（exitConditionGap=9、requiredTasksRemaining=8、remainingChapterCapacity=11），不能合法关卷；朱雀待负责人注册账号后测试。  
- 9 个核对缺口状态（2026-12-22 P0 + P1 + P2-02 + P2-03 后）：D-01~D-09 全部已解决（D-09 已由第 12–25 章真模运行验证）；新增并修复 P0-02（`PitchReview` 确认方向只在 `pitch_select` 提交成功后跳转）。P1-05（WRITE-03 同作合法关卷→下一卷第一章→完结）仍未满足关卷条件并保持待验收；P1-06（WRITE-05 朱雀数值）待负责人注册账号后测试；均未以离线夹具替代。P3-01 地图/引用已同步；未打交付包（尚有 P1-05/P1-06/P2-01 未闭环）。

### 2026-12-22 P0 执行结果

| 编号 | 结果 | 修改/验证 |
| --- | --- | --- |
| P0-01 | 已解决 | `CanonGraph.vue` 用真实 `change_request_create` 字段创建提案，成功后 `impact_preflight` 并带 `changeRequestId` 跳 `/projects/:id/history`；失败保留抽屉；`fx3-canon-graph.test.ts` 5 项通过 |
| P0-02 | 已解决 | `PitchReview.vue` 仅在 `pitch_select` 回执 `committed` 后跳转，移除 350ms 定时器；`pitch-regeneration-selection.test.ts` 2 项通过（失败/未回执不跳转、成功跳一次） |
| P0-03 | 已解决 | 需求 §4.2 旧硬扣条目注明被 2026-12-14/22 观察口径替代；`CODE_MAP.md` 与 `production.rs` 注释对齐四维 r2 观察口径；`cargo test --lib chapter_quality` 12 项通过 |
| P0-04 | 已解决 | 移除 `ProductionCenter.vue`、`readerRevision.ts`、`RealLlmGate.vue` 的伪 `skillsEnabled` 字段；更新 `tests/b10-ui.test.mjs`、`b2-reader-capability.test.ts`；`npm run typecheck` 与相关测试通过 |

- P0 全量回归：`npm test` → Node 386 项中 385 通过/0 失败（1 跳过），Vitest 60 文件 342 项全部通过；`npm run verify` 架构与模块边界 PASS（87 源文件/79 文件扫描）；同步修正 `tests/b3b-signing-flow.test.mjs` 过时静态断言（不改业务逻辑）。未调用真实模型、无新增费用（见 [REPAIR_PLAN.md](REPAIR_PLAN.md) P0 执行结果）。
- 2026-12-22 P2-02/P3-01：P2-02 离线逐页代码审计与自动回归完成（普通界面作者语言、技术明细仅高级模式、动态文本过滤、常见错误文案补全），真机逐屏巡检并入负责人 25 章验收；P3-01 引用搜索与架构检查通过、地图新鲜度头更新；P2-01 发布打包待打包环境、P2-03 待负责人 25 章验收后置；P1-05/P1-06 按负责人决定后置，仓库仍不打交付包。

### 2026-12-22 第 12–25 章真模验收结果

| 项目 | 实际结果 |
| --- | --- |
| 范围与入口 | 隔离作品 `prj:b21aa75ab920d022e5d19554`（`/private/tmp/moheng-write-live-20261221/isolated`），当前工作区 `--features e2e-webdriver` 构建桌面 App + 真实 UI 驱动；真实 `qwen3.8-flash`/`deepseek-v4.1-flash` |
| 章节 | 第 1–25 章全部 COMMITTED v1，共 53,911 字；第 12–25 章 14 章 30,266 字；第 26 章 PLANNED 未写；重开核对一致 |
| 费用 | 累计 ACTUAL 996 分（¥9.96）；本轮新增 476 分（¥4.76，209 次调用）；月预算 20 元，余 ¥10.04 |
| 真实闸门/恢复 | 8 条审计提醒确认、3 条推进规则保留 C 级；第 19/22 章叙事复核拦截后重试；第 20/25 章渲染长度合同拦截后重试；第 22 章运行额度 16 用满经 UI 重置后提交；待决定 0 |
| P1-05/WRITE-03 | 卷 1（1–36）第 25 章后 `closeReadiness=BLOCKED`、`exitConditionGap=9`、`requiredTasksRemaining=8`、`remainingTaskIds=12`、`remainingChapterCapacity=11`；未合法关卷，未执行下一卷第一章/完结，R4-04/R4-05/R8-12/R9-05 继续待验收 |
| 其他后置 | P1-06 朱雀待负责人注册账号后测试；P2-01 macOS/Windows 打包签名安装回归待打包环境 |

需求总数仍为 91 项：86 已实现、1 部分验收（R4-04）、4 待验收（R4-05、R8-12、R9-05、R9-09）；P1-06 随朱雀 100% 人工特征关闭 R4-27/R9-08；P1-05 完结真实验收按负责人 2026-12-24 指示暂缓，P2-01 保持后置。

**2026-12-23 P4 补记**：作者语言、作品记忆产品化、助手记忆能力与死入口处理已完成离线与真实桌面验证；需求总数与未完成项不变，后置项新增 LATER-03（无模型时助手记忆问题仍为保守兜底句），台账见 [REPAIR_PLAN.md](REPAIR_PLAN.md)。

**2026-12-23 P5 补记**：P1-05 卷 1 合法关卷与卷 2 创建真实验证通过，第 2 卷第 1 章未提交（`B08_PRIOR_COPY_SPAN`），正式完结结构性未完成；P1-06 朱雀旧/新稿数值留档但未达阈值；LATER-02/03 已完成并有正反测试。需求总数与状态口径按上述行更新，详见 [REPAIR_PLAN.md](REPAIR_PLAN.md) P5 记录。

**2026-12-24 P4-07 补记**：复查修复前端映射与工程字段直出（WorkMemory/Setup 页错误、DecisionInbox 分类、卷工作区规划元数据、生产模型标识、记忆/决策/历史/图谱动态文本），扩展 verify-product-ux 反测；复制段落拆分与重复次数误报修复后隔离作品提交至第 55 章（53 章/110,440 字，卷 2 仍 PLANNING/BLOCKED）；离线门禁全绿；LATER-01 继续延后，P1-05 完结真实验收暂缓，无新增费用。

**2026-12-24 LATER-01 补记（导演/全自动模式真实化）**：创建模式已落库并驱动真实差异——全自动模式自动预选系统推荐故事方向、章节提交自动确认常规审计提醒；导演模式保留人工方向选择与待处理提醒；作品库/作品概览读取真实模式。Rust `--lib` 691 项与 b11 35 项、Node 406（405 通过/1 跳过/0 失败）、Vitest 63 文件 367 项及 typecheck/verify/verify:product-ux 全部通过；运行时证明见 [2026-12-24-p4-07-later01-runtime-proof.md](verification/2026-12-24-p4-07-later01-runtime-proof.md)；无新增表/Engine、未调用真实模型；P1-05 完结真实验收暂缓、P2-01 待打包的状态不变。

**2026-12-24 JARVIS-01 补记（全应用 Jarvis 项目助手）**：项目助手升级为整个 App 常驻的 Jarvis，覆盖全局与当前作品两种上下文；支持真实局势简报、当前页指南、自然语言导航、跨作品切换、作品库/新建作品/应用设置入口，以及状态、预算、健康、待决定、导出、模式等确定性问答；作品内深度问答仍走原有依据的 `supportSession` 与修改方案确认。新增 `tests/store/jarvis.test.ts`（6 项）并扩展 `tests/store/later01-mode-and-mapping-runtime.test.ts` 真实挂载运行时（共 6 项）；`npm run typecheck`、`npm test` Node 406（405 通过/1 跳过/0 失败）+ Vitest 64 文件 375 项、`npm run verify`（89/81）、`npm run verify:product-ux`（Node 49 + Vitest 40）、`cargo test --lib` 691 项全部通过；无新增表/Engine、无 Rust 改动、未调用真实模型；P1-05 完结真实验收暂缓、P2-01 待打包状态不变。

**2026-12-24 P11 JARVIS-02 补记（APP 内真实验证与修复）**：在 Tauri 桌面 APP 中通过 WebDriver 对隔离库副本执行 32 项真实操作全部通过，发现并修复 4 个缺陷（旧阶段值显示 undefined、作品概览未加载月预算、概览/作品设置页面指南与标签缺失、设置预算/健康导航意图被通用分支拦截），并补充对应测试。验证：`npm run typecheck`、`npm test` Node 406（405 通过/1 跳过/0 失败）+ Vitest 64 文件 377 项、`npm run verify`（89/81）、`npm run verify:product-ux`（Node 49 + Vitest 41）、`cargo test --lib` 691 项全部通过；原隔离数据 SHA-256 未变，副本零模型调用/费用/修订变化；P1-05 与 P2-01 状态不变。

**2026-12-27 真模跨章人味/朱雀复测补记（R4-27、R9-08 回退为部分完成）**：隔离副本真模新写 3 章 + 续写 3 章共 6 章（12,069 字，COMMITTED v1，94 次调用实际 139 分）后朱雀检测：第 1 章人工 13.14%/疑似AI 86.86%（人工创作特征较弱），第 2、4、5、6 章人工 0%/疑似AI 100%，第 3 章人工 0%/疑似AI 87.02%/AI特征 12.98%（其余 5 章未发现明显的人工创作特征）；内部 humanity 规则分 77/82/82/92/92/92 判 ok 但未转化为朱雀人工特征。R4-27、R9-08 由“已完成”改回“部分完成”，待后续继续改提示词/渲染模型路由后复测；证据 [REPAIR_PLAN.md](REPAIR_PLAN.md) 2026-12-27 节与 `verification/2026-12-27-real6-zhuque.json`。全库只读审查问题 A-01~A-08 已登记在 REPAIR_PLAN（本轮未改源码）。

**2026-12-30 LIVE-CH01-03（R4-27、R9-08）**。隔离作品第 1 章 v3 朱雀人工特征 0%、疑似 AI 0%、AI 特征 100%。状态继续为部分完成。已复现定向改写超出定位范围、超出字数余量和对白取样误选。最新修复待真模和朱雀复验，第 2 章未启动。

**2026-12-31 独立审查整改（R4-21、R4-23、R4-26、R4-27、R9-08）**。修订默认回到完整旧稿，原章失败的实际基线与反馈可重试。分镜体与明确关键事实覆盖编辑前后，当前正式稿可以登记和读回版本绑定的朱雀结果。新实现的真模、朱雀和第 2 章保持待验，R4-27 与 R9-08 继续部分完成。
