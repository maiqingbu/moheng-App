# 本地任务 / 模型网关接口边界（S3-5）

更新日期：2026-12-30
状态：本地离线边界已文档化并有契约测试；不做服务端重构，不把云端调度或第三方平台接入当作本轮范围。

## 目的

把「作品任务怎么跑」「模型怎么调」「本地结果怎么读」三件事收在三组稳定接口上，供未来云端调度或多端复用按同一合同接入，而不复制业务规则、不新增第二套账本或表结构。

## 边界一：章节生产任务入口

- UI/助手只通过既有项目命令入口发起任务（`production_start`、`production_continue`、`production_pause`、`production_cancel` 等），命令经 `CommandService`、项目锁、幂等键、事件与回执落库。
- 章节生产由 `production.rs` 的 `ChapterStage` 顺序编排（CONTEXT → PLAN → RENDER → CANDIDATE → AUDIT → GATE → COMMIT → COMPLETED），不提供绕过门禁或提交服务的旁路。
- 自动驾驶在 `autopilot/flow.rs` 只调用上述命令入口，按运行策略和重试上限推进，失败分类与动作都写入既有 `production_events`。
- 只有 `ProductionReceipt` 与 `CommitService` 的正式提交能改变作品正式状态；报告、导出、UI 投影全部只读。

## 边界一补充：多书队列调度（S3-1）

- `run_autopilot_queue`（`src-tauri/src/commands.rs` → `autopilot/queue.rs::run_autopilot_queue_impl`）只是既有单书 `autopilot_run` 的本地调度层，schema 为 `autopilot-queue.r1`、来源 `EXISTING_PROJECTIONS`，不新增队列表或持久化状态。
- 每轮按优先级排序、去重，从作品库与各作品 `query_autopilot_status` 读取资格：跳过导演模式、已归档、不可读取、有待作者决定、已暂停/取消、生产中占用与本月预算已用完的作品，再为每部合格作品调用一次既有 `autopilot_run(maxSteps=1)`；单轮上限 `maxProjects`（默认 4，最多 20）。
- `pausedProjectIds`/`cancelledProjectIds` 是请求作用域的队列项标记。作品库端按优先级和上次推进顺序轮转，逐书发出一步，在发出下一步前检查队列和单书控制。调度资格查询使用只读连接及正式运行时的当月额度口径。组合与失败隔离由 `autopilot::queue::tests` 与 `tests/b08_h03.rs::s3_1_autopilot_queue_advances_two_isolated_projects_and_keeps_pause_scoped` 锁定。

## 边界三补充：批量导出与投稿清单联动（S3-4 离线）

- `export_submission_batch`（`commands.rs` → `submission_batch.rs::export_submission_batch_impl`）每部作品复用既有 `export::create_export` 导出全书 TXT（沿用现有导出回执、原子写与校验值），不新增导出表、迁移、Engine 或错误码。
- 导出完成后读取既有 `signing.submissionChecklist` 投影，对照**实际导出**的章节数与无空白字符数：给出章节/字数是否与清单一致、各主流平台最低字数门槛、还差字数、章节门槛与 `readyForSubmission`；清单缺失时明确标记而非伪造。
- 批次结果保存在所选目录的 `submission-batch-<请求摘要>.json`。同一请求串行发布并可复用清单，其他请求各有路径与 SHA。过期开篇评估显示待核对，仍可按正式正文导出。清单继续使用 `submission-batch.r1` 与 `EXISTING_EXPORT_AND_SUBMISSION_PROJECTIONS`，单部失败可与其他成功项并存。
- 作品库「批量导出与投稿清单」面板展示导出路径、文件校验值、逐平台门槛与一致性；不修改正文、账本或投稿清单。测试：`submission_batch::tests`（2 项一致/不一致与缺口）、`tests/b08_h03.rs::s3_4_submission_batch_exports_full_book_and_links_submission_checklist`（真实夹具全书导出、清单一致、部分失败、清单文件与无残留临时文件）、`tests/store/s3-submission-batch.test.ts`（4 项）。

## 边界二：模型网关

- `ProductionModelGateway`（`src-tauri/src/production.rs`）是章节生产看到的唯一模型接口：`resolve_step_profile` 决定步骤档案，步骤调用经既有模型运行器落库（`model_runs`、`model_cost_ledger` 与事件）并受预算与路由约束。
- `ProviderAdapter`（`src-tauri/src/provider.rs`）是一次具体模型调用的最小 HTTP/协议适配接口（`invoke`），不接触提交、账本或故事状态。
- `ModelTransport`（`src-tauri/src/repositories/runtime.rs`）是运行器下层的传输边界（`send` 及可选诊断钩子），不得自行改写业务状态或跳过原始响应留档。
- 未来云端调度或多端若要复用，只实现这些 trait 或代理它们的请求/响应与既有命令合同，不复制 `ChapterStage`、质量门或提交逻辑。

## 边界三：只读运行报告与导出

- `query_work_run_report` / `export_work_run_report`（`src-tauri/src/commands.rs`）读取 `repositories/work_report.rs::work_run_report`，合同 schema 为 `work-run-report.r1`，来源固定标注 `LOCAL_READ_ONLY_PROJECTION`。
- 报告字段只由既有权威表投影：章节（`chapters`）、调用（`model_runs`）、费用（`model_cost_ledger`）、正式提交回执（`canonical_heads`/`artifact_payloads` 的 `ProductionReceipt`）、自动驾驶与失败/自愈/暂停事件（`production_events`）、待人工决定与变更申请（`decisions`、`change_requests`）。
- 导出使用 `export::write_work_run_report_json` 原子写出 `work-run-report.json`，不修改任何业务表。
- 生产中心展示（`data-work-run-report`）与 Jarvis 运行报告回答共用同一报告摘要；报告入口不新增错误码、不新增表、不成为第二权威。

## 契约测试

- `tests/s3_work_run_report.rs`：验证报告字段从权威表投影（调用/费用/首次过闸/质量与人味趋势/失败分类/自愈动作/待人工项）以及 JSON 导出文件可解析、无残留临时文件。
- `tests/interface-boundary.test.mjs`：校验本文档与源码同时保留三组边界符号、报告/队列 schema、只读命令/导出入口、队列调度命令及 UI 查询标记。
