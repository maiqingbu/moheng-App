# 逐模块 LLM 创作流程模拟记录（2026-12-22）

> **性质声明**：本文是**静态代码推演 + 既有夹具/隔离作品历史记录回放**，不是新一轮真实模型验收。本轮**未调用真实模型、未修改任何源码、无新增费用**。  
> **推演方法**：从立项入口开始，逐模块沿“前端页面/表单 → 命令 → 后端 owner → 模型能力/提示词 → 实际注入上下文（含 `provider_visible_input` 裁剪）→ 技能选择与预算 → 确定性规则/闸门 → 输出/提交 → 前端呈现”走一遍，再与 [PRODUCT_REQUIREMENTS_CURRENT.md](PRODUCT_REQUIREMENTS_CURRENT.md) 逐项核对。  
> **已有真实证据边界**：隔离作品《雾港失物簿 · 创作验收》已连续提交第 1–11 章，23,645 字，累计 ¥5.20，待决定 0；第 10–11 章为 WRITE-06 控制链审查前的真实运行记录，新白名单后的首批真模生产尚未重跑。  
> **配套地图**：[CODE_MAP_DETAILED.md](CODE_MAP_DETAILED.md)、[REQUIREMENTS_TASK_PROGRESS.md](REQUIREMENTS_TASK_PROGRESS.md)。  
> **P0 修复补记（2026-12-22 后续批次）**：P0-01 图谱修订契约（D-01）、P0-02 `PitchReview` 回执后跳转、P0-03 质量/计划落地口径统一（D-03/D-04）、P0-04 移除前端伪 `skillsEnabled`（D-02）已完成；本文件正文为修复前静态审查快照，当前状态以 [REQUIREMENTS_TASK_PROGRESS.md](REQUIREMENTS_TASK_PROGRESS.md) §12 与 [REPAIR_PLAN.md](REPAIR_PLAN.md) 的 P0 执行记录为准。

> **P1 修复补记（2026-12-22 后续批次）**：P1-01~P1-04、P1-07 已完成离线代码与测试（66 命令均有后端、Demo 未知命令失败、31 能力输入白名单、PLAN/RENDER 提示词 16,071/11,124 字符、RECONCILE/死分支清理、风格卡前后端校验、等待决定同口径、半接表冻结、3000 章记忆测试）；P1-05（WRITE-03 真实验收）与 P1-06（WRITE-05 朱雀）因真实作品条件/外部服务阻塞未完成，详见 [REPAIR_PLAN.md](REPAIR_PLAN.md) 与需求进度表 §12。

## 0. 总览：模块—模型—Skills—结果

| 模块 | 触发入口/主要命令 | 模型能力（是否计费） | Skills | 主要注入上下文 | 静态推演结果 | 需求核对 |
| --- | --- | --- | --- | --- | --- | --- |
| M0 启动/作品库 | `/projects`、项目生命周期命令 | 无 | 无 | catalog、项目 DB、运行投影 | 通过（Demo 不等于正式通道） | R1/R2/R10 已实现；待决定同口径待核 |
| M1 立项/市场/方向 | `CreationLaunch`、`MarketStrategy`、`PitchReview` | `GENERATE_STORY_DIRECTIONS`（真实计费）；市场抓取为外部 HTTP 非模型 | 无 v2；无 | 标题/创意/平台/长度/禁区/标签；官方样本或手工资料快照；来源摘要 | 代码路径闭合，输出候选+代次；确认回执与跳转已于 P0-02 对齐 | R2-03、R3-01 已实现；PitchReview 跳转已修 |
| M2 设定/底稿/风格 | `StorySetup`、`CraftSetup` | `GENERATE_STORY_BIBLE`（计费）；风格卡为确定性 | 无 v2（风格/故事合同为规则模板） | 故事核心/前提/角色/世界；范文；冲突检查结果 | 候选→作者确认→正式；未确认时写作使用 `derived:true` | R3-01/02、R4-12 已实现；风格确认弱校验 |
| M3 开篇准备/黄金三章 | `OpeningReady`、`opening_start_creating` | 同 M7（3 章生产，计费） | v2 按 stage/signals | 开篇承诺、主角、黄金三章压力合同、章纲、字数区间 | 第 1–3 章正式提交；首章重规划保留压力 | R3-03/06、R4-20 已实现 |
| M4 签约评估/平台确认 | `opening_evaluate`、`signing_confirm` | `OPENING_SIGNING_EVALUATION` 审核模型（计费）+ 确定性规则 | v1.2.0 S35 签约技能 | 当前开篇正式章/回执/版本、规则、合规/定位标准 | pass + 平台确认 → 才可长篇；否则逐项失败/证据 | R3-04/05/07、R7-04 已实现；全屏文案待复核 |
| M5 全书/卷规划 | `VolumeManager`、`production_start` 规划分支 | `PLAN_BOOK_DIRECTION`、`PLAN_VOLUME_DIRECTION`、（后续）`REPAIR_BOOK_PRESSURE`（计费） | v2 `book_plan`/`volume_plan` 预算 | 开篇现实、签约回执、当前书方向/卷事务/阶段/退出条件 | 书规划/卷意图/路线；重叠小步过滤 | R4-01/02 已实现；换卷/补方向待验收 |
| M6 章纲准备 | `VolumeWorkspace` → `planning_*` / 生产 PLAN | `PLAN_CHAPTER_CRAFT`（计费；旧 `PLAN_STRATEGY` 兼容）；`VERIFY_STAGE_STEP`（生产内后续） | v2 `chapter_plan` 预算 5000 | 卷路线、任务/线程、故事底稿（确认/派生）、创建台账、事实、事件时间线、纠正、近期章、horizonPreview | `fit_horizon_preview` 补齐后检查；中断/失败受控；不再重复预览 | R4-03、R4-20/21/25 已实现（口径 D-04） |
| M7 章节生产 | `production_start` | `RENDER_CHAPTER_CRAFT`、`REWRITE_PASSAGES`、`ADJUST_CHAPTER_LENGTH`、`CUT_CHAPTER`、`AUDIT_EXTRACT`、`CHECK_CONTINUITY`、`CONFIRM_NARRATIVE_CONTINUITY`、`SELECT_MAIN_EVENT`、`VERIFY_STAGE_STEP`、`REVIEW_CHAPTER`（参考）、`CHECK_PLAN_LANDING`（默认关） | v2 `render` 预算 4000（writing 指南）；rewrite/review 3000 等 | 见 §7 分阶段表；`provider_visible_input` 对 31 能力均有显式白名单（P1-02） | 章节可提交并生成回执/事实/记忆；扣章与重跑路径存在 | 多数已实现；D-03/D-04 已由 P0-03 统一；D-09 与朱雀待 P1 |
| M8 修订/影响清单 | `ManuscriptReader` | 同 M7 修订分支（计费） | 同 M7 | 原章纲/既有事实+修订意见、当前正文；影响清单比对后续章纲 | 新正式版本、旧版保留、剧情事实待确认、额度续跑 | R8-03~10 已实现；半途显示/过期决定有记录 |
| M9 工作记忆/纠正 | 提交后自动 + `memory_correction_add` + 设置页 | 无（派生/规则） | 无 | 正式回执、审计事实、作者纠正、时间线 | 细节≥2 章转正、写腻不召回、40/6000、人名精确 | R5-02~04 已实现；真实新正文影响待抽验 |
| M10 图谱/健康/完结/导出/备份 | 各页查询/命令 | 无（健康/导出/完结/备份均确定性；图谱修改无模型） | v1.2.0 终局相关能力供 B14/完结辅助 | 权威表+派生投影、正式章快照、完结六项检查 | 健康/导出/备份链路闭合；图谱修订 P0-01 已修；正式完结未跑 | R2-09 已实现（P0-01）；R8-11/12 待验收 |
| M11 项目助手 | `ProjectAssistantDock` | `CLASSIFY_ASSISTANT_INTENT`、`PLAN_ASSISTANT_QUERY`、`COMPOSE_ASSISTANT_ANSWER`、`CHECK_ASSISTANT_ANSWER`、`DRAFT_*`（配置模型可用时计费；否则确定性兜底） | v1.2.0 方法辅助（B10/S44/S45 查询） | 当前作品只读查询结果、引用、证据、17 问菜单/27 注册查询 | 有限查询→结果→组答→逐句核对；串作品防护；修复授权绑定 | R6-01~05、R9-03 已实现（真模回复仅显式开启） |
| M12 变更/Retcon/历史 | `HistoryCenter`、`CanonGraph`、阅读页变更 | 通常无模型（起草可经 `DRAFT_PLAN_CHANGE`/`DRAFT_SETUP_CHANGE`） | 无 v2 | 变更请求、目标 artifact/版本、依赖图/快照、影响清单 | 历史中心路径闭合；图谱快捷请求已于 P0-01 改用真实字段 | R5-05、R8-04/06 已实现；D-01 已解决 |

## 1. M0 启动与作品库

- **触发/表单**：应用启动 `main.ts` → `App.vue`/`AppShell.vue`；`/projects` 读取作品库列表，支持筛选（全部/进行中/待处理/完结/暂停）、搜索、排序、重命名、归档、恢复、删除/回收、复制。表单字段来自 `ProjectLibrary.vue`/`projectLibraryStore.ts`。
- **命令/路径**：`frontendPort.ts` → `commands.rs` → `catalog/mod.rs`（目录与作品库投影）→ `project_db/mod.rs`（打开每作品 DB、单写锁、维护态）→ `repositories/ui_projection.rs`（摘要）。
- **模型/上下文/Skills**：无模型，无 Skills；仅项目路径/DB/运行状态投影。
- **模拟结果**：列表展示每作品章数、当前卷、累计成本、待决定数；重命名/归档/复制经命令回执。`project_copy` 复制为独立库且不继承在途任务（历史测试覆盖）。
- **需求核对与问题**：
  - R1-01/03/04/05、R2-01/04/05 静态闭合；成本卡与账本一致性要求已列入验收。
  - R2-02「顶部等待决定」与「作品卡待决定 N」是否完全同口径，本次未找到专门同口径断言（部分/有缺口）。
  - `demoPort.ts` 的 default 成功分支会掩盖缺失命令；正式排障必须以 Tauri 后端为准（D-05，P1-01）。

## 2. M1 立项、市场与故事方向

- **触发/表单**：
  - `CreationLaunch.vue`：标题、创意、模式、平台、长度、禁区、标签；市场模式选择官方机会或手工资料（source/material）。命令 `project_create_from_idea` / `project_create_from_market`。
  - `MarketStrategy.vue`：市场看板/刷新/选择机会，`market_refresh`、`market_opportunity_select`。
  - `PitchReview.vue`：三份方向卡、采用/组合/重生成，`story_directions_generate`、`pitch_regenerate`、`pitch_select`。
- **模型/能力**：`GENERATE_STORY_DIRECTIONS`（配置模型，计费）；市场页面抓取为公开页面 HTTP 适配器，不是模型生成。
- **注入上下文**：标题/创意/平台/目标长度/禁区/标签；市场机会的官方样本快照或手工资料；来源摘要与新鲜度。方向生成使用项目条目权威及作者选择。
- **Skills**：无 v2 skill；无 v1.2.0 直接调用。
- **确定性检查/闸门**：
  - 来源必须合法可用（`market_source.rs::ensure_opportunity_selectable`），过期/缺失不可提交；手工资料不完整提交禁用。
  - 方向候选代次绑定；重生成后前端清除旧代选择，后端 `pitch_select` 拒绝旧代候选。
  - `project_entry_semantic.rs` 的 `compile_pitch`/`merge_candidates` 做确定性输入-因果编译与候选合并。
- **模拟结果**：产出项目条目、来源快照、三份正式/候选方向；采用后得到正式 pitch，供故事设定/StoryBible 使用。历史记录：官方样本与手工来源分别立项，两组候选摘要在重启后与库一致（P1-03/R03）。
- **需求核对与问题**：
  - R2-03、R3-01 已实现；R2-02 待核。
  - 静态风险：`CreationLaunch` 市场创建未带可选 `marketSourceDigest`（后端能按项目条目/来源补，但摘要绑定弱于显式传入）。
  - `PitchReview` 已于 2026-12-22 P0-02 修复：仅当采用回执 `committed` 才跳转，失败/未确认保持本页，`pitch-regeneration-selection.test.ts` 2 项通过。
  - 来源依赖外部网页；服务不可用时只能走手工资料，需在正式验收记录中注明来源。

## 3. M2 故事设定、故事底稿与风格卡

- **触发/表单**：
  - `StorySetup.vue`：故事核心/前提/角色/世界等，`story_setup_save`。
  - `CraftSetup.vue`：故事底稿候选生成/编辑/确认、风格卡候选生成/确认、范文粘贴保存；命令 `story_bible_generate`、`story_bible_confirm`、`style_card_generate`、`style_card_confirm`、`style_sample_save`。
- **模型/能力**：`GENERATE_STORY_BIBLE`（计费）；风格卡与原型为确定性（`style_card.rs`），不走模型网关；`CHECK_SETUP_CONFLICTS`/`DRAFT_SETUP_CHANGE` 供设定冲突/助手草稿。
- **注入上下文**：故事核心/前提/角色/世界、市场定位与方向、平台/长度/禁区、范文；冲突检查输入既有设定与变更候选。范文只存本地 `style_samples`（迁移 0017，独立于 artifacts/commit）。
- **Skills**：无 v2 主链注入；v1.2.0 仅用于 B10 质量方法或变更辅助，不直接生成 StoryBible。
- **确定性检查/闸门**：
  - 候选必须作者显式确认；未确认故事底稿时生产使用 `derived_bible`（`derived:true`），空规则/人物/开篇弧线标未知不得编造；确认后以确认版为权威。
  - 故事合同/StoryConstitution 经 artifact/commit 保存；`story_setup_save` 有合同校验。
  - 风格卡正文引文可由 `strip_style_quotes` 清洗；预设原型候选固定三份。
- **模拟结果**：三份故事底稿候选 → 作者编辑/确认 → 正式 StoryBible；三份风格卡候选 → 确认后进入写作提示词 `styleCard`；范文保存在本地并用于测量/推荐。历史记录：真实模型生成故事底稿、作者编辑后有正式制品，本地范文八项测量并由该样本派生风格卡确认重开可读（P1-03/R04）。
- **需求核对与问题**：
  - R3-01/02、R4-12 已实现；作者确认闭环与 `derived:true` 均有测试（`craft_v3_*`）。
  - 前端 `CraftSetup.vue` 风格卡确认校验偏弱（模型/规则后端仍会拒无效输入，但前端可能提交后才报错）。
  - 风格卡的实际写作影响仍待真实新正文抽验（历史进展已列为待验项）。
  - 市场创建/故事合同字段的完整 UI 文案未全屏实测。

## 4. M3 开篇准备与黄金三章

- **触发/表单**：`OpeningReady.vue` 展示开篇准备摘要与「开始创作开篇」；`opening_start_creating` 启动，随后在写作区逐章生产。开篇章数常量 `OPENING_CHAPTER_COUNT=3`（`repositories/project_entry.rs`）。
- **模型/能力**：3 章走与 M7 完全相同的章节生产链（CONTEXT→…→COMMIT），能力集合同 M7，真实调用计费。第 1 章会做开篇压力规划/重规划。
- **注入上下文**：
  - `PLAN_CHAPTER_CRAFT`：章纲白名单字段，含 `openingPromise`、`chapterRole`（开篇角色）、`protagonist`、`openingArc`、剧情底稿、创建台账、事实；首章强制完整开篇压力。
  - `RENDER_CHAPTER_CRAFT`：章纲、章合同、字数区间、`openingPromise`/`openingArc`/`protagonist`/`styleCard`、近期章、既定事实、记忆召回、`craftGuidance` 等。
- **Skills**：v2 `select_for_step` 按 stage/signals 选择；`chapter_plan` 预算 5000，`render` 预算 4000；确定性规则 `chapter_craft` 同时运行。
- **确定性检查/闸门**：
  - 黄金三章：前三章主角具体变化；第 1 章压力落到主角并含明确时间点；宽松通道不放行；第 1 章重规划回填完整压力，缺失/不完整由闸门拒。
  - 与普通章相同的长度、质量、正文完整性、事实、连续性、终审闸门；开篇章有专门契约检查。
  - 第 1 章重规划保留完整开篇压力（事件/时间点/纸面方式），由 `craft_v3_planning`/`b02_opening_evaluation`/`craft_v3_contracts` 覆盖。
- **模拟结果**：三章依次提交正式 v1、生产回执、审计与证据；故事核心/人物/开篇承诺被固定为后续签约与长篇依据。历史记录：隔离作品已完成第 1–3 章及后续第 11 章；批次 7 首轮新作品三章与开篇签约完成。
- **需求核对与问题**：
  - R3-03/06、R4-20 已实现；R4-10 已按 P0-04 移除前端伪技能开关，v2 Skills 始终按阶段/信号自动注入。
  - 首章压力回填逻辑与后续章纲形态约束共用 `fit_horizon_preview`/`craft_plan`；若修改规划形态，需同时回归 `craft_v3_planning` 与 `b02_opening_evaluation`。

## 5. M4 签约评估与平台确认

- **触发/表单**：`ProductionCenter.vue` / `OpeningReady.vue` 的「评估签约」与「确认平台」；命令 `opening_evaluate`、`signing_confirm`。评估只读当前开篇正式版本与规则，不读旧稿/候选。
- **模型/能力**：`OPENING_SIGNING_EVALUATION` 使用当前审核模型配置（未单选沿用默认，计费）+ 确定性规则；调用前按实际服务商/模型查价格与作品预算，同一配置发送与记账。
- **注入上下文**：开篇第 1–3 章正式正文/版本、正式章/回执、故事核心/合同、平台/定位、现行签约规则（核心合规、内容、定位标准）；确定性结果（字数、结构、硬条件）与模型审核分开；v1.2.0 S35 签约技能作为方法指导。
- **Skills**：v1.2.0 S35 签约技能；无 v2 章节技能。
- **确定性检查/闸门**：
  - 不包含「模型生成与平台规则兼容」项；其余核心合规、禁区、定位保留。
  - 评估必须 pass 且作者明确确认平台；`require_current_signing_for_long_form_if_present` 在长篇启动时再次校验当前开篇/签约回执/批准书规划；依据变化旧回执可查但需当前有效依据。
  - 输出逐项失败、原文证据、修订入口、字数缺口、无法验证项；正文变化后旧回执提示过期/重评无变化。
- **模拟结果**：评估回执（逐项）+ 平台确认记录；通过后解锁全书规划/卷规划/长篇生产；失败停在评估/修订，不进入总纲。历史记录：真实 Qwen 评估回执记账；隔离作品签约保持通用核心与番茄通过、平台已确认。
- **需求核对与问题**：
  - R3-04/05/07、R7-04 已实现；真实评估与平台确认有历史验收记录。
  - 代码中评估生成与审核使用同一审核配置，价格/预算校验已实现；若审核模型未配凭据会以明确错误停止。
  - 全量失败项/无法验证项的前端呈现未逐屏实测；`RealLlmGate` 与普通页面文案分开检查。

## 6. M5 全书规划与卷规划/换卷

- **触发/表单**：
  - 全书规划：签约通过+平台确认后，写作区生成正式总纲；`PLAN_BOOK_DIRECTION` 走 `book_direction.rs`；`planning.rs::approve_book_plan` 验证/批准。
  - 卷意图/路线：`VolumeManager.vue` → `planning_create_volume_intent`、`volume_plan`（`planning.rs`、`book_direction::plan_volume*`）。
  - 关卷/交接：`VolumeWorkspace.vue` → `volume_close`、`volume_handoff`、`volume_retry_direction`（`volume_lifecycle.rs`）。
  - 助手可起草规划改稿 `DRAFT_PLAN_CHANGE`，经作者核对影响范围/版本后提交 `book_plan_revise`。
- **模型/能力**：`PLAN_BOOK_DIRECTION`、`PLAN_VOLUME_DIRECTION`（真实计费）；后续压力修复 `REPAIR_BOOK_PRESSURE`；续写检查 `CHECK_BOOK_CONTINUATION`/`CONFIRM_BOOK_CONTINUATION`。均原样透传输入（不在 `provider_visible_input` 10 能力白名单内）。
- **注入上下文**：开篇现实（三章实际发生）、签约回执、故事核心/底稿/风格、平台/长度/禁区、当前书方向、卷事务/阶段/小步/任务/退出条件/跨卷责任、既有叙事状态与线索。书规划输入要求紧凑完整 JSON，经合同与续写检查。
- **Skills**：v2 `book_plan` 预算 5000、`volume_plan` 4000；匹配阶段/信号的技能片段注入 `craftGuidance`；v1.2.0 方法辅助不进此主规划。
- **确定性检查/闸门**：
  - `planning.rs` 校验 `book-plan.r1`、卷意图/路线契约、阶段/小步/退出条件/责任覆盖；后阶段与前阶段明显重叠的小步由查重规则过滤，阶段约束仍检查。
  - 换卷：卷退出条件满足才可 `volume_close`；`volume_handoff` 记录来源/目标，已有交接可重放；目标卷方向失败保留交接；可 `volume_retry_direction`；部分完成可续编译；已有阶段/章节无重试入口；成功回执复用；已交接卷可补生成方向且原交接保持有效。
  - 尚无卷目标/路线时明确缺什么并给分卷页入口。
- **模拟结果**：`book-plan.r1` 批准 → 卷意图/路线（阶段/小步/任务/退出条件）→ 章纲准备依据。关卷生成卷退出记录与交接记录，再生成下一卷方向/路线。历史记录：普通桌面已走通签约确认、总纲、卷路线、第 4/5 章；**同一作品合法关卷→下一卷正式一章→正式完结（WRITE-03）尚未验收**。
- **需求核对与问题**：
  - R4-01/02、R4-06 已实现；R4-04/05、R9-05 待验收。
  - 规划输入/模型输出均未做 `provider_visible_input` 裁剪（D-09），提示词与输入可能偏长；在受控真模验收前需按字段清单评估。
  - 全书/卷规划改稿的助手路径可用，但其草案绑定作品/版本与当前生效校验依赖 `assistant_intent`/`change_retcon`，建议与 M12 一起验收。

## 7. M6 章纲准备

- **触发/表单**：`VolumeWorkspace.vue` → `planning_prepare_next_chapter`（准备下一章）、`planning_confirm_interrupted`（作者确认原调用已中断）、`planning_compile_chapter_plan`（编译/绑定章纲）；也由 `production_start` 内的 PLAN 阶段自动准备（同一权威路径）。表单含当前卷、章号、角色/场景类型选项、作者提示（如有）。
- **模型/能力**：`PLAN_CHAPTER_CRAFT`（主，计费）；旧路径 `PLAN_STRATEGY` 仅兼容；生产 PLAN 后续还会调用 `VERIFY_STAGE_STEP`（阶段步核验，计费）。`CHECK_PLAN_LANDING` 真实提供方默认不调用（`judges_plan_landing=false`）。
- **实际注入上下文（`provider_visible_input` 白名单）**：
  - 标识/绑定：`projectId, chapterId, chapterNumber, executionMode, compiledFromProjectRevision, compiledFromStateDigest, contextManifestRef, activeTaskRefs, continuityThreadRefs, horizonPreviewCapacity`。
  - 写作约束：`chapterLengthRange, aimChars, chapterRoleOptions, sceneTypeOptions, chapterGoalHint, chapterGoal, chapterRole, chapterTitle`。
  - 权威/记忆：`storyBible`（确认版或 `derived:true` 派生）、`openingPromise, creationLedger, establishedFacts, establishedFactsOmitted, eventTimeline, ownerCorrections, stateLedger, volumeDirection, protagonist`。
  - 近况/防重演：`recentChapters, recentCommittedProse, recentActualEvents, recentUnverifiedAttempts`。
  - Skills/规则：`craftGuidance`（v2 `chapter_plan` 技能片段+规则指引），以及动态 `*Feedback`。
  - **不会下发**：整份 `contextManifest`/`authorityContext` 等重复权威快照、未列入白名单的无关控制字段（由白名单剥离）；模型看不到整库。注意：白名单仍按输出合同保留 `projectId/chapterId/compiledFromProjectRevision/compiledFromStateDigest/contextManifestRef` 等标识/引用字段，这些字段在提示词合同中会被引用，不属于整库泄漏。
- **Skills 与预算**：v2 `select_for_step` 按 stage=`chapter_plan` + 信号匹配；预算 5000；`chapter_craft::guidance` 组装；2026-12-22 P0-04 已移除前端伪 `skillsEnabled` 字段，v2 Skills 始终按阶段/信号自动注入、无作者开关。
- **确定性检查/闸门**：
  1. `planning::fit_horizon_preview` 在检查前自动补齐/截断 `horizonPreview`，避免模型因预览条数不合合同反复重发（WRITE-06 修复）。
  2. `fit_lenient_plan_shape` 规范化模型输出等价形状；`check_craft_plan`/`plan_problems` 校验章纲形态、事件数、落地动作、字数估计、因果/道具/场次约束。
  3. 中断：未确认中断前同章不得重发，迟到回包不得覆盖确认状态（批次 7 记录）。
  4. 编译/绑定时写 `chapter-plan.r2`，与卷路线、任务/线程、当前修订绑定；计划可被后续重生覆盖/过期，但已提交章不被反向改写。
- **模拟结果**：得到绑定当前卷/章的正式章纲（含章目标、事件、结局、主角永久改变、场景类型/角色、落地动作/landmarks、字数估计与预览）。历史记录：第 5–9、11 章均先准备章纲；第 11 章首次叙事核对扣章后重跑，共 23 次调用其中章纲准备 3 次（包含中断/重试路径的历史记录）。
- **需求核对与问题**：
  - R4-03、R4-20/21/25 静态与夹具闭合；`horizonPreview` 重复调用已消除。
  - **D-04（2026-12-22 P0-03 已解决）**：需求 §4.2 的 2026-12-13 旧硬扣条目已注明被 2026-12-14 业主决定与 2026-12-22 成本审查的观察口径替代；代码 `planned_scene_findings` 停用、`unfulfilled:None`、`CHECK_PLAN_LANDING` 真实提供方关闭与最新口径一致，不改码恢复硬扣。
  - **D-07**：`provider.rs` 提示词回归列表漏 `VERIFY_STAGE_STEP`/`CONFIRM_NARRATIVE_CONTINUITY`/`CHECK_CONTINUITY`/`SELECT_MAIN_EVENT`/`CHECK_PLAN_LANDING`，后续改提示词容易漏测。
  - 规划/章纲提示词很长（PLAN≈18k 字符），白名单削减了数据字段但未缩系统提示词（D-09）。

## 8. M7 章节生产（逐阶段模拟）

- **触发/表单**：`ProductionCenter.vue`（或修订时 `ManuscriptReader.vue`/`readerRevision.ts`）调用 `production_start`；关键参数：`projectId`、`chapterNumber`/`chapterId`、`mode`、`chapterLengthRange`、`retry`/修订字段；由 `projectStore` 命令队列/写锁/幂等发送（2026-12-22 P0-04 前端已移除伪 `skillsEnabled` 字段）。
- **入口与恢复**：`commands.rs::production_start`（约 10289）直接分支 → `production.rs::run_chapter_production_inner`。暂停/恢复/取消/额度重置由 `production_pause/resume/cancel`、`production_reset_chapter_quota` 控制；`DurableJobService`/检查点/租约保证重启续跑。
- **模型能力总表**：见 [CODE_MAP_DETAILED.md](CODE_MAP_DETAILED.md) §4/§5；共 11 个可能能力（`CHECK_PLAN_LANDING` 默认关、`PLAN_STRATEGY`/`RENDER_CHAPTER` 旧兼容）。实际调用顺序与阶段：

| 阶段（`update_stage`） | 触发/代码 | 模型能力 | 实际注入上下文摘要 | 确定性检查/输出 |
| --- | --- | --- | --- | --- |
| CONTEXT（3651） | `production.rs` 组装 `WritingContext`；`craft_plan.rs::WritingContext::extend_*`、`narrative/runtime.rs` | 无 | 正式章/审计/记忆/事件时间线/线程摘要、近期章、已确认/派生故事底稿、风格卡、作者纠正、卷方向；按硬预算裁剪 | `contextManifest`、预算截断/省略计数（`establishedFactsOmitted` 等） |
| PLAN（3852） | `PLAN_CHAPTER_CRAFT` → `fit_horizon_preview` → `planning::normalize/validate/compile` | `PLAN_CHAPTER_CRAFT`（主） | 见 M6 白名单；不用整库 | `chapter-plan.r2` 检查；计划提醒（可「知道了」）不阻断；中断确认 |
| RENDER（4178） | `RENDER_CHAPTER_CRAFT` → `model_output` → 写入草稿检查点 | `RENDER_CHAPTER_CRAFT`（旧 `RENDER_CHAPTER` 兼容） | 白名单：`chapterPlan, chapterContract, chapterLengthRange, aimChars, sceneBudgets, mustNotReplay, stageStep, avoidPhrases, avoidTics, avoidDetails, stateLedger, craftGuidance, storyBible, openingPromise, styleCard, ownerCorrections, chapterNumber, chapterRole, chapterGoal, openingArc, protagonist, volumeDirection, recentChapters, establishedFacts, establishedFactsOmitted, recentActualEvents, recentCommittedProse, recentUnverifiedAttempts, revisionDraft` | 禁 JSON 外点评/第二版；文风/口语/口癖规则；输出形状经 `normalize`；不通过重发（16 额度） |
| CANDIDATE 修正（6287） | 长度修正、局部改写、质量评估、正文完整性 | `ADJUST_CHAPTER_LENGTH`、`CUT_CHAPTER`、`REWRITE_PASSAGES` | `ADJUST/CUT` 白名单含 `body, bodySentences, chapterLengthRange, chapterPlan, sceneExecution, insertionAnchors, mode/patchOnly/min/max/targetChars`；`REWRITE` 含 `body, findings, repeatedPhrases, chapterLengthRange, craftGuidance, rhythmNotes, continuityRepair` | 长度区间重写/压缩/删句；替换必须唯一可定位且不新增邻接重复、不整句抹掉揭示句；正文 JSON/围栏/引号残缺/连续重复阻断；质量 `chapter_quality::evaluate`（总分<75 或任一维<70 扣章；观察口径四维归一化，P0-03 已统一文档） |
| AUDIT（6561） | `AUDIT_EXTRACT` → `production.rs` 审计对齐/`canon_semantics`/`hard_fact_findings` | `AUDIT_EXTRACT` | `chapterId, chapterPlan, chapterContract, authorityContext, auditPolicyContract, body, bodySentences, continuityDetailsWanted, openThreads` | 引文先对齐再应用谓词/主体/时间/证据；A 级物件引文须含物件名；缺物件候选/依赖不入正式；数量/日期/寿元冲突硬伤 `B08_ESTABLISHED_FACT_CONFLICT`；错填来源走复核 |
| 连续性/叙事/主事件/阶段步 | 连贯性检查与候选挂起 | `CHECK_CONTINUITY`、`CONFIRM_NARRATIVE_CONTINUITY`、`SELECT_MAIN_EVENT`、`VERIFY_STAGE_STEP`、`REVIEW_CHAPTER`（参考）、`CHECK_PLAN_LANDING`（默认关） | 各能力白名单见 CODE_MAP §5：CONTINUITY 含 `earlierFacts, priorChapters, bodySentences, phraseCandidates...`；CONFIRM 含 `confirmNarrativeIssues`；MAIN_EVENT 含 `chapterGoal, plannedChange, allowedEventTypes...`；STAGE_STEP 仅阶段源+正文句；REVIEW 原样透传 | 重复/近名/口癖/节奏/阶段步/主事件；叙事确认不通过 `hold_continuity_candidate` 挂起并给重生成入口；计划落地仅观察（不扣章，P0-03 已统一口径） |
| GATE（7402） | `commit/final_gate.rs::validate` + `production.rs` 终审 + `gate_policy.rs` | 无 | — | 硬伤/字数/质量/证据/修订事实/连续性终审；失败保留未完成状态并记原因 |
| COMMIT（3059 辅助/提交段） | `commit/mod.rs`、`commit/deltas.rs::apply_all` | 无 | 正式章内容+回执+增量 | 原子保存正式章、退出状态、审计、回执、事实/任务/线程变化；摘要/证书绑定 |
| RECONCILE/COMPLETED（8366） | 对账动作直接执行；`update_stage("COMPLETED")` | 无 | — | 清除在途、回读核验、更新投影；`RECONCILE` 未单独 `update_stage`（D-06） |

- **Skills 与上下文**：
  - `chapter_craft::guidance` → `skills_v2::select_for_step`：`render` 预算 4000；`rewrite`/`review` 3000；按场景类型/信号匹配技能片段；固定文风/规则提醒同时进入 `craftGuidance`。
  - 近期章只带 3 章；记忆召回上限 40 条/6000 字、去重窗口 8 章、原文召回最多 12 段/4800 字、时间线 40 条（具体上限以 `craft_plan.rs`/`work_memory.rs` 常量与硬预算实现为准）。
- **模拟结果**：
  - 正常章：约 1 次章纲 + 6–10 次生产调用（WRITE-06 审查口径），得到正式 v1、生产回执、审计/质量报告、事实/记忆同步。
  - 第 5 章历史上因等价输出形状被误判重发耗尽 16 次；修复 `model_output::normalize`/挽回逻辑/预览后，第 10 章 15/16 次提交，第 11 章首次叙事冲突扣章、重跑共 23 次（旧构建额度 24）提交；11 章 23,645 字、¥5.20、待决定 0。
  - 扣章/重跑由 `hold_continuity_candidate`、`B08_NARRATIVE_REVIEW_REQUIRED` 等路径挂起；作者重跑入口与原地继续修订已实现。
- **需求核对与问题**：
  - R4-10~R4-28 大部分静态与夹具覆盖；R4-27 文风/朱雀未完成（`WRITE-05` 未取得数值，P1-06）；D-02 已由 P0-04 清理伪开关；D-03/D-04 已由 P0-03 统一口径。
  - D-06：`RECONCILE` 阶段声明未用；`commands.rs` 有不可达 `production_start` 分支；`eval` 维护时注意。
  - D-09：`provider_visible_input` 只裁剪 10 个生产能力；`REVIEW_CHAPTER` 未在白名单（当前走原样透传），其输入可能含多余字段。
  - 真模验收提醒：本轮没有重跑白名单后的真实章节；下一次真实运行应选隔离作品、先确认预算/额度，核对回执、待决定与月费用。

## 9. M8 修订、影响清单与版本

- **触发/表单**：`ManuscriptReader.vue` + `ui/flows/readerRevision.ts`：
  1. 选章/版本（只列正式 v1/v2…）；
  2. 写修订意见，选择「改这一章」或「只影响后面」；
  3. 改本章 → `chapter_revision_confirm` → `impact_preflight`/影响清单 → `production_start(revision)`；只影响后面 → `memory_correction_add` 记录为后续写作要求（不改已提交正文，可在设置撤销）；
  4. 额度不足在阅读页直接说明，用「为本章追加额度并重试」继续原修订；写作页显示被修订章额度。
- **模型/能力**：同 M7 的修订分支（原章纲+既有事实+正文重写，计费）。影响清单是确定性比对，不调用模型；事实变化候选由审计/修订差异生成，作者在待决定确认。
- **注入上下文**：沿用原章纲（不重新规划）、既有事实/设定/纠正、修订意见 `instruction`、当前正式版本正文、近期章/连续性；`RENDER_CHAPTER_CRAFT` 白名单中 `revisionDraft` 携带修订草稿（2026-12-31 LIVE-CH01-10：必换旧句硬校验已实现并在渲染后注入 `revision_old_text_retained`、最终残留则 `B08_REVISION_OLD_TEXT_RETAINED` 拒绝候选/提交；为验证已重新默认发送 `sceneDrafts` 分场旧稿，无法分场回退整段 `previousBody`；验证结果见 `PRODUCTION_RULES.md` LIVE-CH01-10 与报告补充 11）。未把后续章正文塞入上下文。
- **Skills**：同 M7（v2 stage/signals）；前端已于 P0-04 移除伪技能开关，修订同样按阶段/信号注入。
- **确定性检查/闸门**：
  - 修订沿用同一质量门、长度、事实、正文完整性、终审；只重写本章并提交新正式版本，旧版本保留；章纲、卷路线、已完结前章不受影响。
  - 若修订改变剧情事实/读者知情/任务进度/伏笔状态，生成「剧情事实」待确认；作者逐条确认后才写入；同章再次修订新稿保存时，旧稿未确认剧情决定过期（已处理记录可查）；旧窗口提交过期决定提示刷新，已确认事实走正常更正。
  - 影响清单只报告：逐章纲比对仍逐字引用本章改前原文的后续章（第几章、哪句、是否已提交），不自动改后续；后续未定章纲明确说「这些章还没有章纲、等规划后再比对」，不误报「已比对无引用」。
  - 半途停下（失败/阻断/暂停）：写作页显示被修订章，主按钮「按原意见继续修订第 N 章」，不转下一章。
- **模拟结果**：新正式 vN + 旧版历史 + 影响清单 + 修订事实待确认（如有）。历史记录：第 4 章按意见真模修订成功 v2（旧 v1 保留）；修订遇到额度后同页追加继续原修订；桌面双版本、五组正式引用复算一致；`WRITE-01` 10 Rust+5 前端定向通过。
- **需求核对与问题**：
  - R8-03~R8-10 已实现；R9-06 十条/11 章正式章验证已走通；人工编辑/证据复核仍需按批次记录。
  - 阅读页 `change_request_create` 的正式路径在 `ManuscriptReader`/`readerRevision` 中结构正确；CanonGraph 已于 P0-01 改为同一真实合同字段。
  - 影响清单「后文正例」历史上仍列为待补（P1-03/R07 备注），建议后续用夹具补一条正例与一条未定章纲负例。

## 10. M9 工作记忆、纠正与人工修改

- **触发/入口**：
  - 每次章节提交后由 `production.rs` 调 `repositories/work_memory.rs::refresh` 派生记忆投影（幂等，与回执同步）。
  - 作者在阅读页/设置页/待决定提交纠正：`memory_correction_add`；设置页可撤销（`revoke_correction`）；只影响后文的意见不改已提交正文。
  - 查询记忆视图 `query_memory_view`（`wm3_memory_view.rs` 覆盖）。
- **模型/能力**：无模型、无 Skills；纯确定性派生/筛选/召回（`work_memory.rs` + `repositories/work_memory.rs`）。
- **注入上下文的去向**：写作/规划时由 `craft_plan.rs` 的 `WritingContext::extend_planning_input`/`extend_render_input` 把召回结果写成 `establishedFacts`、`stateLedger`、`ownerCorrections`、`eventTimeline`、`recentActualEvents` 等字段，再受 `provider_visible_input` 白名单控制进入 PLAN/RENDER。
- **记忆规则**：
  - 细节需至少在 2 章稳定出现才转正；写腻（worn）不召回；按人物/章纲分档召回，最多 40 条/6000 字，记录裁掉数（`establishedFactsOmitted`）。
  - 对象纠正需匹配设定/事件/人物；人物纠正按场景出场姓名精确匹配，禁止子串误配；全书规矩照常下发；物件/事件沿用章纲内容。
  - 时间线最近 40 条+点名；无向量检索。3000 章规模召回性能有夹具验证（首次全量超时、单独复跑通过）。
- **模拟结果**：正式提交后记忆表可回读；第 1–11 章均有记忆同步；作者纠正能覆盖后续写作输入；写腻/低稳定性细节不污染召回。
- **需求核对与问题**：
  - R5-02~04、R8-05、R9-03 静态/夹具闭合；`wm1/wm2/wm3` 有覆盖。
  - 三千章记忆召回的 1 秒门槛曾在首次全量回归超时，单独复跑通过；仍需正式性能证据与真实新正文影响抽验（需求已列后续）。
  - 半接表 `canon_timepoints` 无写入（时间存 `canon_events`），查询时间线不要误查该表。

## 11. M10 图谱、健康、完结、导出、备份

### 11.1 图谱与健康
- **触发/入口**：`CanonGraph.vue`（`/graph`）读 canon 投影并按布局展示；修订入口已于 2026-12-22 P0-01 改为真实 `change_request_create` 字段，创建后 `impact_preflight` 并进入历史中心。`LongFormHealth.vue`（`/health`）按因素/严重度筛选健康因子与来源。
- **模型/Skills**：均无模型；健康 8 因子为确定性投影（`health/mod.rs`，无模型）；B14 质量/叙事评估方法由 v1.2.0 skills 供其他入口，不参与健康因子计算。
- **确定性/数据边界**：图谱/健康只读权威+派生投影，可重建，不能改权威；`repositories/health.rs` 限定行数；`health/mod.rs` 可解释每个因子来源。`quality_trend_projection` 只读不写（半接表）。
- **模拟结果**：健康页能给出 8 因子与来源；图谱展示实体关系。历史记录：P1-03/R08 修复完结页读不到正式检查的问题（空续接条件），两卷夹具/十章样本可读六项检查，状态 NEEDS_DECISION，作者勾选后仍无法提交的问题留待后续（记录在案）；本轮未改。
- **需求核对与问题**：R2-09 已实现（图谱修订 P0-01 已修，`fx3-canon-graph` 5 项通过）；健康页本身已实现但文案/因子无模型解释。

### 11.2 完结
- **触发/入口**：`Completion.vue`（`/completion`）→ `endgame_contract_create`、`complete_book`、状态查询。
- **模型/Skills**：无新模型调用（完结评估确定性；结尾检查输入来自既有正式章/审读/检查结果；B14 方法技能用于其他辅助入口）。
- **注入/读取**：正式章列表与版本、卷进度/退出/交接、线程责任、六项正式检查（含续接条件）、未决事项；`endgame.rs::evaluate_completion` 输出六态与硬性待完成项；证据缺失显示待处理。
- **模拟结果**：满足条件输出完结报告/正式状态；不满足列出硬性与证据缺失。历史记录：`b14_endgame*` 离线覆盖六态/约束；隔离两卷样本可读六项 NEEDS_DECISION；**正式完结（WRITE-03）尚未验收**。
- **需求核对与问题**：R8-12 待验收；完结合同/结束检查的前端确认流程在真实桌面仍需实测。

### 11.3 导出
- **触发/入口**：`ManuscriptReader.vue` 导出当前卷/全书 TXT；版本导出；`create_export`。
- **模型/Skills**：无模型；无 v2。
- **读取/上下文**：只读正式章快照（`repositories/export.rs` 流式分块）；请求绑定导出范围/版本，同一请求编号不能换范围（历史测试）；输出原子写文件、SHA 回执、凭据/canary 扫描。
- **模拟结果**：整部/当前卷 TXT、版本 TXT、回执可重开对照；已移除文件不再作为可用完成结果展示，可重新导出。历史记录：第 2 卷仅输出第 6–10 章，全书入口十章；文件摘要与排序、十章制品引用复算一致（P1-03/R07/R02、P1-04/R03）。
- **需求核对与问题**：R8-01/02、R9-11 已实现；多卷/版本导出与移除文件场景仍需持续回归；导出不调用模型。

### 11.4 备份/恢复/完整性
- **触发/入口**：`SettingsPage.vue` + `backupRestore.ts`；备份列表/创建、恢复预检、执行恢复、维护态、完整性/深度检查、WAL 检查。
- **模型/Skills**：无模型。
- **读取/写入**：`project_db/mod.rs` 校验备份散列与项目身份，准备新数据库副本，进入维护态替换正式库；识别已记录临时恢复过程；正式库未启用时保留原库及搬移的 SQLite 辅文件；正式库已启用后检查后清理临时状态。中断恢复测试覆盖正式库改名后/副本启用前。
- **模拟结果**：重启可读恢复后的正式库，失败路径保留可复核状态；维护态/写入锁阻止并发写。历史记录：批次 1–2 A04 断点恢复、旧库残留回收、隔离桌面启动数据库打开通过。
- **需求核对与问题**：R8-11、R9-02 已实现；正式库已启用之后的其他中断断点与长篇终局仍需后续实测（需求文档已列）。备份/恢复不做模型调用，不消耗费用。

## 12. M11 项目助手

- **触发/表单**：`ProjectAssistantDock.vue` 侧栏；问题输入、展开步骤/引用、修复授权按钮；`ProjectAssistant.vue` 为旧页（`/assistant` 重定向，未接线 D-08）。表单/命令：助手会话查询、`query_assistant_*`、`repair_plan_create/authorize/execute`。
- **模型/能力**：
  - `CLASSIFY_ASSISTANT_INTENT`：识别意图/修复草稿；
  - `PLAN_ASSISTANT_QUERY`：从 17 项只读问答菜单生成有限查询步骤（注册表 27 项）；
  - `COMPOSE_ASSISTANT_ANSWER`：根据结果组草稿（结果 prompt ≤4000 字符）；
  - `CHECK_ASSISTANT_ANSWER`：逐句支持/推断/不支持核对；
  - `DRAFT_SETUP_CHANGE`/`DRAFT_PLAN_CHANGE`：起草设定/规划改动（仅草稿）。
  - 模型未配置/不可用时走确定性查询兜底；配置模型可用时上述调用按模型配置计费。
- **注入上下文**：当前作品绑定、17 问菜单、注册查询能力/参数/作品范围/章节或实体；查询结果与证据记录；既有故事核心/故事合同（故事前提查询含 `StoryConstitution.storyCore`）；作者问题与上一轮计划/结果（用于逐句核对）。**不注入**其他作品数据；切换作品清会话/旧会话不串新作品。
- **Skills**：v1.2.0 方法技能用于 B10/助手辅助（`query_b14_skill_runtime` S44/S45），不进入查询规划主模型；无 v2 章节技能。
- **确定性检查/闸门**：
  - 只调用注册只读查询处理器；未知能力/错误参数/DB 错误明确分支，不转成无效查询。
  - 首次查询全空最多补查一轮（`ensure_question_coverage`）；证据不足/冲突提示核对，相反陈述缺少有效复核不能给「支持」结论；引用面板含实际记录。
  - 无模型返回空查询计划时走作品级兜底并明确提示证据不足，保留查看修改方案入口。
  - 受限修复绑定作品/版本/操作摘要，执行后回读核验既有回执；跨作品/版本权限保持原规则。
- **模拟结果**：得到带引用记录的答复/步骤/证据不足提示；修复计划只在作者授权后执行并留回执。历史记录：真实窗口验证待决定优先、待写第 4 章缺章纲跳转卷工作区、无正式卷路线提示、正式路线关卷条件/任务数量一致；修复授权回执重启可读；批次 7 中真实模型未形成可逐句核对答复时采用正式查询结论（说明真模答复仍需显式验收）。
- **需求核对与问题**：
  - R6-01~05、R9-03 静态/夹具闭合；真实模型助手回复仅 `real_provider_assistant_*` ignored 显式运行。
  - 旧页未接线/死代码 D-08；助手侧栏在 `AppShell` 中需确认所有路由可打开。
  - 助手修复/规划草稿与 M12 变更链路共享边界：草稿绑定版本，正式应用要再核对。

## 13. M12 变更、Retcon 与历史中心

- **触发/表单**：
  - `HistoryCenter.vue`（`/history`）查看变更请求、影响预检、决策、应用、bootstrap 依赖摘要；`ui/flows/b12RetconFlow.ts` 组织步骤。
  - 阅读页 `change_request_create` → `impact_preflight` → 作者决定 → 应用；待决定页修订事实确认。
  - `CanonGraph.vue` 修订入口（P0-01 已修，按真实合同进入历史中心）；助手 `DRAFT_SETUP_CHANGE`/`DRAFT_PLAN_CHANGE` 起草变更。
- **模型/能力**：变更/Retcon 校验、依赖图、应用为确定性（`change_retcon.rs` + `repositories/change_retcon.rs`）；助手起草可能调用 `DRAFT_*`（配置模型，计费）。
- **注入上下文**：变更请求字段（`changeRequestId, changeType, scope, summary, target/…` 等严格字段）、目标 artifact/版本、当前事实、依赖边/快照、影响范围、作者决定。图谱页已按真实字段提交（P0-01）。助手起草绑定当前作品与目标版本，切换作品需重新核对。
- **Skills**：无 v2；助手方法可走 v1.2.0 B10；不直接改权威。
- **确定性检查/闸门**：
  - `change_retcon.rs` 校验请求合法、版本/作品绑定、依赖预检/扩张；`repositories/change_retcon` 依赖边/快照；过期队列激活；作者确认后应用（`apply_approved_on_connection`/`apply_retcon_on_connection`），生成新事实并指向旧事实，旧事实保留来源。
  - 旧稿决定过期、已确认事实走正常更正；应用回执/计划可重查；不静默改写已定事实。
  - 只报告影响清单，不自动改写后续正文/章纲；后续章未定章纲时明确说明。
- **模拟结果**：变更请求/依赖影响清单/作者决定/应用回执；Retcon 后新事实当前、旧事实指向新事实，回执在库；历史中心可重建依赖摘要。历史记录：真实桌面读取正式事实与关联依据，作者确认一条 Retcon，重开计划与变更请求 APPLIED、新事实当前/旧事实指向新事实、回执在库（P1-03/R05）；桌面待决定页读取第 4 章修订事实变化与后续比较说明，确认后 RESOLVED、保留 CONFIRM 与一次提交回执（P1-03/R07）。
- **需求核对与问题**：
  - R5-05、R8-04/06/07 已实现；图谱入口 D-01 已修（P0-01）；`contracts.ts` 声明的 `revision_request` 无后端实现（D-05，P1-01），阅读页实际走 `production_start(revision)`/`change_request_create`，不是该死类型。
  - 后文确有章纲引用旧原文的正例仍待补（需求验收备注）；变更规模/依赖矩阵有离线测试（`b12_*`、`b12_scale`）。

## 14. 上下文注入专项核对（有没有给错/漏给）

### 14.1 当前已确认正确或已修复的上下文边界（静态核对 2026-12-22）

| 项目 | 当前代码事实 | 结论 |
| --- | --- | --- |
| 生产输入裁剪 | `production.rs::provider_visible_input`（约 620 行）只对 10 个生产能力启用白名单，保留 `prompt` 与动态 `*Feedback` | RENDER/PLAN/AUDIT/连续性/确认/阶段步/主事件/改写/长度/裁剪不会收到未列入的整份快照；RENDER/PLAN 不再收到整份 `contextManifest`/`authorityContext` |
| 阶段步上下文 | `VERIFY_STAGE_STEP` 白名单仅 `stageStep, bodySentences, priorStageSources` | 不再白带 3 章旧正文（历史已修，当前验证通过） |
| 叙事确认字段 | `CONFIRM_NARRATIVE_CONTINUITY` 白名单含 `confirmNarrativeIssues`，提示词点名该数组 | 不再出现提示词未点名候选字段（历史已修） |
| 章纲预览 | `planning::fit_horizon_preview` 在检查前补齐/截断 `horizonPreview` | 不再因预览条数上下限被输出合同误判重发（历史已修） |
| 未确认故事底稿 | 未确认时用 `derived:true` 的派生上下文，空规则/人物/开篇弧线标未知不得编造；确认后以确认版为准 | 不会把未确认草稿伪装成权威 |
| 签约依据 | 签约评估/长篇启动读取当前开篇正式版本与当前有效签约绑定 | 不会用旧稿/旧回执冒充当前依据 |
| 助手上下文 | 只调用当前作品的注册只读查询；切换作品清会话；引用面板展示本次查询实际记录 | 不串作品；无依据不给支持结论 |
| 记忆/上下文硬上限 | 开场 3 章、最近 3 章、召回原文最多 12 段/4800 字、记忆 40 条/6000 字、事件 40 条、去重 8 章；省略量写入 `establishedFactsOmitted` 等 | 随章数不线性膨胀；裁掉信息有计数提示 |

### 14.2 当前仍存在/可能给错或漏给的上下文问题（未改代码）

| 序号 | 问题 | 影响模块 | 证据/说明 | 对应需求/缺口 |
| --- | --- | --- | --- | --- |
| C-01 | 【已按 P0-03 统一口径】计划落地语义仅观察，不进入改写/质量反馈 | M6/M7 | `unfulfilled: None`（6522）；`CHECK_PLAN_LANDING` 真实网关关闭；需求 §4.2 已注明旧硬扣条目被观察口径替代 | D-04 已解决；形态/落地动作检查仍在计划期保留 |
| C-02 | 【已解决 P0-04】前端伪 `skillsEnabled` 字段已移除 | M3/M6/M7/M8 | ProductionCenter、readerRevision、RealLlmGate 不再发送该字段；v2 Skills 始终按 stage/signals 注入 `craftGuidance` | D-02 已解决；文档明确 v2 Skills 无作者开关 |
| C-03 | `REVIEW_CHAPTER` 不在白名单，输入整体原样透传 | M7 审读（参考分） | `provider_visible_input` 10 个 match 分支不含 `REVIEW_CHAPTER` | 可能带入提示词未读取的字段/内部数据，D-09 |
| C-04 | 非生产 21 个能力输入原样透传 | M1/M2/M4/M5/M11/M12（方向/底稿/签约/书卷方向/助手/变更草稿） | `provider_visible_input` 的 `_ => return input.clone()` | 结构/引用/长历史可能进入模型，增加成本与偏题风险，D-09 |
| C-05 | 系统提示词本身较长（PLAN≈18k、RENDER≈13k 字符）且无可视化字段裁剪 | M6/M7 | `provider.rs::structured_prompt` | 本轮不改；后续需按“提示词字段—输入字段—输出合同”逐项收窄，D-09 |
| C-06 | 章纲白名单仍带内部标识/引用字段（`projectId/chapterId/contextManifestRef/compiledFrom*`） | M6 | 这些字段在 `PLAN_CHAPTER_CRAFT` 输出合同中会被引用 | 属合同必需字段，暂判可接受；若后续改合同需同步白名单与地图 |
| C-07 | Demo 端口 default 对未知命令假成功，可能让前端误以为命令/上下文已提交 | M0/M8/M12 及所有图表单 | `demoPort.ts` default 分支；正式后端才校验 | 掩盖 D-05；排障必须以 Tauri 后端结果为准（P1-01） |

**给错结论**：截至本次静态审查（并计入 2026-12-22 P0 修复），生产 10 个能力的实际输入白名单与提示词读取字段基本对齐；C-01 已按最新观察口径澄清、C-02 已移除伪技能开关；**仍存在 C-03/C-04 非白名单能力透传、C-05 提示词过长（D-09，P1-02）**。D-01 图谱契约已修（P0-01）、D-05 无后端契约/ Demo 假成功待 P1-01；没有发现生产主链把整库/其他作品数据下发给模型的路径。

## 15. 跨模块共性风险（模拟发现，未改代码）

1. **测试/夹具绿 ≠ 真实验收通过**：95 个 Rust 测试 + 120 个 Node/Vitest 文件多为确定性夹具；真实模型外呼默认 ignored；Demo default 会把缺失命令/错载荷伪装成功。正式验收必须用隔离作品走普通桌面真实入口并核对回执/重开。
2. **提示词与输入成本**：生产 10 能力已白名单裁剪，但 PLAN≈18k/RENDER≈13k 字符系统提示词仍长；方向/书目/签约/助手等 21 能力原样透传（D-09）。下一次真模验收前应评估是否继续收窄，不能无证据增加额度（默认 16 保持）。
3. **技能开关/前端死代码**：前端伪 `skillsEnabled` 已于 P0-04 移除，v2 Skills 明确按阶段/信号自动注入、无作者开关；`production/skills/runtime.ts`、`generated/validators.ts`、`ProjectAssistant.vue`、`ProjectSwitcher.vue`、`UnavailableFeature.vue` 未接线（D-08，P1-03）。
4. **需求-代码口径差**：D-04/D-03 已由 P0-03 统一：需求 §4.2 旧硬扣条目注明被观察口径替代，质量报告按观察模式四维 r2 归一并在文档/注释同步。
5. **前端契约缺口**：6 个命令类型无 Rust 实现（D-05，P1-01）；`CanonGraph` 载荷（D-01）与 `PitchReview` 跳转（P0-02）已在 P0 修复；`CraftSetup` 风格确认弱校验、`CreationLaunch` 未带可选来源摘要、Demo 默认成功路径等归 P1。
6. **真实闭环未完成**：同一作品第 1–11 章正式提交与数据一致已达成；WRITE-03（合法关卷→下一卷正式一章→正式完结）未验收（P1-05）；WRITE-05（朱雀旧稿/新稿数值留档、人工创作特征阈值）未完成（P1-06）。原静态审查轮零模型调用、零费用；2026-12-22 P0 修复仅代码/文档与离线测试。

## 16. 与需求核对的总结论

- 立项→方向→设定/底稿/风格→开篇→签约→全书/卷规划→章纲→章节生产→修订→记忆→助手→健康/导出/备份/历史/Retcon 的**代码路径、模型能力、提示词输入白名单、Skills 注入、表单命令与数据落点**已在本轮模拟中逐模块走通；绝大多数需求有实现与离线/历史证据。
- 尚未闭环或存在明确偏差的事项：D-05~D-09（D-01~D-04 已由 P0 解决；详见需求进度表 §11/§12）、WRITE-03 关卷/换卷/完结真实验收（P1-05）、WRITE-05 朱雀数值与旧稿对照（P1-06）、新白名单后的首批真实章节生产（P1-02/P2-03）、发布/跨平台安装复核（P2-01）、全屏 UI 文案与若干前端弱校验（P1-04/P2-02）。
- 下一步依据 [REPAIR_PLAN.md](REPAIR_PLAN.md) 的 P1 项依次推进：先处理真实完整性/成本/质量收尾（P1-01~P1-07），再做受控真模多章与收尾链路验收（P1-05/P2-03），最后发布与清理。

