# 墨衡数据表地图与死表台账（Living Doc）

最后更新：2026-12-31（全项目只读审查地图核对，无表结构变化：迁移范围更正为 0002–0021；`production_events` 写者补 `repositories/zhuque.rs::record`，读者补 `ui_projection::history`/`repositories/work_report.rs`/`runtime::load_autopilot_events`；明确“107 张历史登记 / 现行 88 张（0021 删 19 张）”口径）— 原：2026-12-28（S1-A 无新增表/迁移；AutoPilot 审计复用既有 `production_events`，由 `repositories/runtime.rs::persist_autopilot_event/load_autopilot_events` 与 `repositories/ui_projection.rs::history` 读写，仅同步新鲜度头）
维护规则：每次新增迁移、改表、接/断读写前必须更新本文件；新增或修改表必须同时更新 `CODE_MAP.md` 的数据表所有者一节。行号会漂移，优先按“迁移文件 + 表名 + 仓储文件/函数”定位。本文状态以 2026-12-09 全量扫描为基线、2026-12-22 P1-07 冻结/回归核对为最新变更（`table-map-freeze.test.mjs`）。

相关文档：
- 代码与排查：`docs/development/CODE_MAP.md`
- 运行时架构权威：`docs/architecture/Narrative_Runtime_Architecture_Amendment_R1_FROZEN.md`
- 产品需求：`docs/development/PRODUCT_REQUIREMENTS_CURRENT.md`
- 健康政策：`docs/development/B13_HEALTH_POLICY_R1.md`
- 长期记忆：`docs/development/WORK_MEMORY_DESIGN.md`

---

## 0. 状态图例与硬规则

| 状态 | 含义 |
| --- | --- |
| ACTIVE | 运行时代码有写入（INSERT/UPDATE/DELETE）或迁移种子数据 + 读取 |
| HALF | 只读不写、只写不读，或写了但关键字段恒为空（半接） |
| GOVERNANCE | 迁移写入的“数据字典/治理目录”，运行时代码不读，供审计与 Copy-Project 治理参考 |
| DEAD | 迁移建表后，`src-tauri/src` 无任何 SQL 读写（死表） |
| DROPPED | T50 已由迁移 0021 删除（死表的最终处置） |

**硬规则（来自架构 §37 旧代码处理原则）：**
1. 冻结迁移 `0001–0006` 永不修改。
2. 数据库旧表不因“暂时不用”就删除；死表先登记，再决定“接通”或“长期保留为 RESERVED”。
3. 源码采用“先断流、再删除”：无新写入 → 架构测试禁止新引用 → 两个批次确认无生产依赖 → 才删纯旧实现。
4. 任何表的接通/改造必须服从 `Authority Matrix`（架构 §6）：投影可重建，不得反向成为第二权威。

---

## 1. 三十秒定位

| 症状 / 需求 | 先看这些表 |
| --- | --- |
| 作品打不开、库损坏 | 目录库 `projects`、项目库 `project_meta`、`migration_history` |
| 询问“作品到底记住了什么” | `work_memory` / `work_memory_sources` / `owner_corrections` / `canon_events` |
| 记忆没召回或张冠李戴 | `work_memory`（两章门槛）、`work_memory_sync_state`、`repositories/work_memory.rs` |
| 伏笔/义务没被后续章节处理 | `narrative_obligations`、`foreshadows`、`mystery_states`、`reader_desires` |
| 规划进度对不上 | `planning_state_ledger_index`、`volume_plan_index`、`volume_planning_state_projection`、`state_deltas` |
| 长篇健康红黄绿 | `0013` 系列 `health_*` 投影；旧的 `volume_health_projection` 等是死表 |
| 复制作品后数据错乱 | `copy_policy_registry`（COPY_REMAP / COPY_CLEAR） |
| 不知道某表是死表还是接了一半 | 第 11 节「死表与半接表台账」 |

---

## 2. 库的分层

墨衡有**两个 SQLite 库**，表分属两层，绝不能混写：

| 库 | 迁移 | 作用 | 权威 |
| --- | --- | --- | --- |
| 目录库（catalog） | `0001_catalog.sql` | 作品列表、目录设置、目录迁移历史 | 全机唯一 |
| 项目库（project） | `0002–0021`（含 0015/0016 索引迁移；0021 删 19 张预留表） | 单部作品的全部权威、投影、运行、记忆 | 每作品一份 |

项目库再分四层：**权威层 → 提交/回执层 → 运行/预算层 → 派生投影层**。投影层可重建，不得当权威。

---

## 3. 目录库（0001_catalog.sql）

| 表 | 作用 | 写入 | 读取 | 状态 |
| --- | --- | --- | --- | --- |
| `catalog_meta` | 目录库元信息 | `project_db/connection.rs` | — | ACTIVE |
| `catalog_migration_history` | 目录库迁移版本 | `project_db/connection.rs` | — | ACTIVE |
| `projects` | 作品清单：id、标题、库路径、状态 | `catalog/mod.rs` | `catalog/mod.rs` | ACTIVE |
| `catalog_settings` | 目录级设置（如默认模型） | `catalog/mod.rs` | `catalog/mod.rs` | ACTIVE |

---

## 4. 项目库权威层（0002 / 0003）

| 表 | 作用 | 写入 | 读取 | 状态 |
| --- | --- | --- | --- | --- |
| `project_meta` | 单作品根：revision、维护状态 | `project_db/*`、`commit/*` | 广泛 | ACTIVE |
| `migration_history` | 项目库已应用迁移版本 | `project_db/connection.rs` | `project_db/connection.rs` | ACTIVE |
| `artifacts` | Artifact 头：类型/范围/版本/生命周期/hash | `repositories/artifacts.rs`、`narrative.rs`、`ops.rs`、`commit/*` | 广泛 | ACTIVE |
| `artifact_payloads` | Artifact 正文 JSON | 同上 | `artifacts.rs`、`production.rs` | ACTIVE |
| `artifact_dependencies` | Artifact 版本依赖边 | `repositories/artifacts.rs` | `artifacts.rs`、`narrative.rs` | ACTIVE |
| `canonical_heads` | 每 (类型,范围) 的当前正式版本指针 | `artifacts.rs`、`narrative.rs`、`endgame.rs` | 广泛 | ACTIVE |
| `commands` | 命令幂等记录 | `commit/mod.rs`、`project_db/mod.rs` | `project_db/mod.rs` | ACTIVE |
| `commit_receipts` | 提交回执（不可变证据） | `commit/mod.rs`、`project_db/mod.rs` | `narrative.rs`、`ops.rs`、`ui_projection.rs` | ACTIVE |
| `project_command_receipts` | 项目级命令回执 | `commit/mod.rs`、`project_db/mod.rs` | 同上 | ACTIVE |
| `copy_receipts` | 复制作品操作回执 | `project_db/mod.rs` | `project_db/mod.rs` | ACTIVE |
| `gc_receipts` | 候选清理回执 | `project_db/mod.rs`、`artifacts.rs` | `project_db/mod.rs` | ACTIVE |
| `authority_registry` | **治理目录**：声明每类数据的权威表与写者 | 迁移种子（0002–0014） | 代码不读 | GOVERNANCE |
| `table_family_registry` | **治理目录**：表→家族→权威→保留级别 | 迁移种子（0002–0014） | 代码不读 | GOVERNANCE |
| `receipt_taxonomy` | **治理目录**：回执类型是否 ACTIVE/RESERVED | 迁移种子（0002） | 代码不读 | GOVERNANCE |
| `retention_policies` | 预留：按 Artifact 类型的 TTL/保留策略 | 无 | 无 | DROPPED（预留位） |

> 说明：`authority_registry / table_family_registry / receipt_taxonomy` 是三张“把架构约束写成数据”的自描述表，迁移会持续补种子，但运行时代码不依赖它们（约束由 `FinalGate` 与代码硬编码保证）。保留它们是为了审计与 Copy-Project 语义可查，不作为权威。

---

## 5. 项目库长期结构（0004_project_longterm.sql，57 表）

`0004` 是 M0B 一次性铺开的 V2.1 §21.2 长期 schema，覆盖“目录/版本、Artifact 扩展、规划索引、Canon、义务/伏笔、依赖/变更、任务/模型/预算、搜索/投影”八大块。**很多表是当时为完整叙事运行时预留的，后续 R1 只实现了其中一个子集**，未实现的即为死表（见第 11 节）。

### 5.1 项目与版本结构

| 表 | 作用 | 写入 | 读取 | 状态 |
| --- | --- | --- | --- | --- |
| `project_runtime_state` | UI 级运行态快照（阶段、进度、当前章） | `repositories/ops.rs`、`production.rs`、`runtime.rs` | 多处 | ACTIVE |
| `project_settings` | 项目级键值设置 | `commit/mod.rs`、`change_retcon.rs`、`ops.rs`、`provider.rs` | 多处 | ACTIVE |
| `books` | 书层 | `endgame.rs`、`narrative.rs`、`ops.rs`、`project_entry.rs` | `project_entry.rs` | ACTIVE |
| `volumes` | 卷层 | `endgame.rs`、`narrative.rs`、`ops.rs`、`project_entry.rs`、`volume_lifecycle.rs` | 多处 | ACTIVE |
| `arcs` | 篇章层（Arc） | 无 | 无 | DEAD（Arc 在 R1 为 OPTIONAL，见架构 §32） |
| `chapters` | 章层（状态/字数/卷属） | `commit/mod.rs`、`narrative.rs`、`ops.rs`、`project_entry.rs` | 广泛 | ACTIVE |

### 5.2 Artifact 扩展

| 表 | 作用 | 写入 | 读取 | 状态 |
| --- | --- | --- | --- | --- |
| `artifact_schemas` | 每个 ArtifactType 的冻结 JSON Schema 描述 | 无 | 无 | DROPPED（改由 `contracts/*.schema.json` 文件承载） |

### 5.3 规划索引（派生投影）

| 表 | 作用 | 写入 | 读取 | 状态 |
| --- | --- | --- | --- | --- |
| `book_plan_index` | 书级规划投影 | 无 | 无 | DROPPED（规划直接读 Artifact/canonical_heads） |
| `volume_plan_index` | 卷路线当前版本投影 | `volume_lifecycle.rs`、`commands.rs`（B03 卷计划提交后写） | `health.rs`、`ui_projection.rs` | ACTIVE |
| `arc_plan_index` | Arc 规划投影 | 无 | 无 | DROPPED（Arc 非必需） |
| `chapter_plan_index` | 章规划投影 | 无 | 无 | DROPPED（章纲走 Artifact，实时编译） |
| `planning_state_ledger_index` | 卷运行进度投影（任务/覆盖/修复态；义务/伏笔 ID 字段留空） | `ops.rs`、`volume_lifecycle.rs` | `ops.rs`、`ui_projection.rs` | FROZEN（`obligation_ids_json`/`foreshadow_ids_json` 明确冻结为空数组，权威范围读义务/伏笔原表；见 §11.2） |

### 5.4 Canon 叙事状态（权威）

| 表 | 作用 | 写入 | 读取 | 状态 |
| --- | --- | --- | --- | --- |
| `canon_entities` | 人物/物件/地点实体 | `commit/deltas.rs`、`ops.rs`、`repositories/work_memory.rs`（记忆主体登记） | 广泛 | ACTIVE |
| `canon_aliases` | 实体别名 | 无 | 无 | DROPPED（按 `canon_entities.canonical_name` 直接匹配） |
| `canon_facts` | 规范化事实（主体-谓词-对象） | `commit/deltas.rs`、`narrative.rs`、`ops.rs` | 广泛 | ACTIVE |
| `canon_relations` | 人物关系 | `commit/deltas.rs`、`narrative.rs` | 多处 | ACTIVE |
| `canon_knowledge` | 谁知道什么 | `commit/deltas.rs` | 多处 | ACTIVE |
| `canon_events` | 已发生事件（含 story_time） | `commit/deltas.rs`、`commit/mod.rs`、`narrative.rs` | 广泛 | ACTIVE |
| `canon_evidence` | 事实/事件的正文证据 | `commit/mod.rs` | 多处 | ACTIVE |
| `canon_timepoints` | 独立世界时间点 | 无 | `narrative.rs`（仅 COALESCE 兼容兜底） | FROZEN（明确冻结：生产时间只走 `canon_events.story_time`，0 INSERT；见 §11.2） |

### 5.5 义务 / 伏笔 / 谜题 / 读者期待

| 表 | 作用 | 写入 | 读取 | 状态 |
| --- | --- | --- | --- | --- |
| `narrative_obligations` | 长期剧情义务 | `commit/deltas.rs`、`narrative.rs`、`ops.rs` | 多处 | ACTIVE |
| `obligation_dependencies` | 义务间依赖边 | 无 | 无 | DROPPED（依赖写在义务 payload / `dependency_edges`） |
| `obligation_evidence` | 义务完成/推进证据 | `commit/mod.rs` | — | ACTIVE（只写审计） |
| `foreshadows` | 伏笔（含回收窗口字段） | `commit/deltas.rs`、`ops.rs`、`production.rs`（章纲钩子 `foreshadow:plan:<sha16>`） | 多处、`ui_projection.rs::canon`（含历史章纲只读派生，不写库） | ACTIVE |
| `foreshadow_windows` | 伏笔 PLANT/REINFORCE/RECOVER 窗口表 | 无 | 无 | DROPPED（窗口内联在 `foreshadows` 字段） |
| `character_arc_states` | 人物弧状态 | 无 | 无 | DROPPED（依赖 `arcs`，Arc 非必需） |
| `mystery_states` | 谜题状态 | `commit/deltas.rs`（`MYSTERY` 义务写入/更新时同步） | `endgame.rs`、`narrative.rs` | ACTIVE |
| `reader_desires` | 读者期待（爽点/悬念） | `commit/deltas.rs`、`ops.rs` | `health.rs`、`ops.rs` | ACTIVE |
| `reader_desire_events` | 期待事件流水 | 无 | 无 | DROPPED（事件未接线） |
| `reader_desire_evidence` | 期待兑现证据 | 无 | 无 | DROPPED（证据未接线） |
| `narrative_taste_profile_index` | 口味画像投影 | 无 | 无 | DROPPED（文风走 `style_samples`） |

### 5.6 依赖 / 变更 / 修复

| 表 | 作用 | 写入 | 读取 | 状态 |
| --- | --- | --- | --- | --- |
| `dependency_edges` | 类型化依赖边（计划/事实/状态输入等） | `commit/deltas.rs`、`ops.rs` | 多处 | ACTIVE |
| `change_requests` | 设定变更申请 | `change_retcon.rs` | `change_retcon.rs`、`endgame.rs`、`ui_projection.rs` | ACTIVE |
| `impact_sets` | 变更影响集 | `change_retcon.rs` | `change_retcon.rs` | ACTIVE |
| `retcon_plans` | 追溯修订计划 | `change_retcon.rs` | `change_retcon.rs`、`endgame.rs` | ACTIVE |
| `stale_queue` | 待重算/失效队列 | `change_retcon.rs` | `change_retcon.rs`、`endgame.rs`、`health.rs` | ACTIVE |

### 5.7 任务 / 运行 / 模型 / 预算

| 表 | 作用 | 写入 | 读取 | 状态 |
| --- | --- | --- | --- | --- |
| `jobs` | durable 作业 | `commit/deltas.rs`、`production.rs`、`runtime.rs` | 同上 | ACTIVE |
| `job_steps` | 作业步骤 | `runtime.rs`（阶段进入时回写 RUNNING/COMPLETED，模型调用回写 `model_run_id`） | `runtime.rs` | ACTIVE |
| `job_leases` | 作业租约 | `runtime.rs` | `runtime.rs` | ACTIVE |
| `job_checkpoints` | 作业检查点 | `runtime.rs` | `runtime.rs` | ACTIVE |
| `production_events` | 生产事件日志（含自动驾驶审计与手动朱雀回执） | `runtime.rs`、`repositories/zhuque.rs::record` | `runtime.rs::load_autopilot_events`、`ui_projection.rs::history`、`repositories/work_report.rs`、`repositories/production.rs`（`JOB_RETRY_CREATED`） | ACTIVE（只写审计） |
| `model_runs` | 模型调用记录 | `ops.rs`、`runtime.rs` | 多处 | ACTIVE |
| `model_responses` | 原始回包 | `runtime.rs` | `runtime.rs` | ACTIVE |
| `model_parse_results` | 解析结果 | `runtime.rs` | `narrative.rs`、`runtime.rs` | ACTIVE |
| `model_usage` | token 用量 | `runtime.rs` | `health.rs` | ACTIVE |
| `budget_reservations` | 预算预留/结算 | `runtime.rs` | 多处 | ACTIVE |
| `prompt_registry` | 提示词版本登记 | 无 | 无 | DROPPED（提示词是 `provider.rs` 代码常量） |
| `chapter_production_budgets` | 每章调用/成本预算 | `narrative.rs`、`production.rs`、`project_entry.rs` | 多处 | ACTIVE |
| `model_cost_ledger` | 成本账本 | `runtime.rs` | `production.rs`、`runtime.rs` | ACTIVE |

### 5.8 搜索 / 投影

| 表 | 作用 | 写入 | 读取 | 状态 |
| --- | --- | --- | --- | --- |
| `chapter_index` | 章检索投影 | 无 | 无 | DROPPED（检索走 `search_documents`） |
| `entity_index` | 实体检索投影 | 无 | 无 | DROPPED（检索走 `search_documents`） |
| `volume_health_projection` | 卷健康投影 | 无 | 无 | DROPPED（被 0013 `health_*` 取代） |
| `book_health_projection` | 书健康投影 | 无 | 无 | DROPPED（同上） |
| `production_timeline_projection` | 生产时间线投影 | 无 | 无 | DROPPED（事件在 `production_events`/`jobs`） |
| `reader_desire_health_projection` | 期待健康投影 | 无 | 无 | DROPPED（同上，健康现算） |
| `quality_trend_projection` | 旧质量趋势样本兼容 | 无 | `health.rs`（仅当前回执无样本时兜底） | FROZEN（明确冻结：健康现读 `ProductionReceipt`；旧表只读兼容，不再写入；见 §11.2） |
| `copy_policy_registry` | 每表复制策略（REMAP/CLEAR） | 迁移种子（0004–0020） | `project_db/mod.rs` | ACTIVE |

---

## 6. 提交增量与回执（0005_m0c_commit_delta.sql）

| 表 | 作用 | 写入 | 读取 | 状态 |
| --- | --- | --- | --- | --- |
| `state_deltas` | 每次提交的状态增量（权威运行现实） | `commit/deltas.rs` | 多处 | ACTIVE |
| `decisions` | 决策记录 | `commit/deltas.rs`、`production.rs`、`change_retcon.rs`、`runtime.rs` | 多处 | ACTIVE；自批次 54 起 `repositories/ui_projection::decisions` 对已处理的内部审计提醒（`heldBack` 无 plan/continuity/具体 missing）做投影过滤，表内记录不删；批次 60 起 `CHAPTER_REVISION_FACT_REVIEW` 用本表承载修订的事实待确认清单（`payload_json.deltas`），确认后 `production::confirm_chapter_revision` 以独立 CommitBundle 结算 |
| `gate_certificates` | FinalGate 证书 | `commit/mod.rs` | `commit/*` | ACTIVE |
| `domain_receipts` | 领域回执 | `commit/mod.rs` | 多处 | ACTIVE |

---

## 7. 运维与支撑（0006 / 0008 / 0009）

| 表 | 作用 | 写入 | 读取 | 状态 |
| --- | --- | --- | --- | --- |
| `search_documents`（+FTS） | 全文检索 | `repositories/ops.rs` | `commit/mod.rs`、`ops.rs` | ACTIVE |
| `b04_runtime_profiles` | 运行时档位 | `ops.rs` | `ops.rs` | ACTIVE |
| `wal_governance_reports` | WAL 治理报告 | `ops.rs` | — | ACTIVE |
| `vacuum_reports` | VACUUM 报告 | `ops.rs` | — | ACTIVE |
| `backup_manifests` | 备份清单 | `ops.rs` | `ops.rs` | ACTIVE |
| `integrity_runs` | 完整性检查 | `ops.rs` | `narrative.rs` | ACTIVE |
| `support_checkpoints` | 助手会话检查点 | `repositories/support.rs` | `support.rs` | ACTIVE |
| `repair_plans` | 修复计划 | `support.rs` | `production.rs`、`support.rs` | ACTIVE |
| `repair_authorizations` | 修复授权 | `support.rs` | `support.rs` | ACTIVE |
| `repair_execution_receipts` | 修复执行回执 | `support.rs` | `support.rs` | ACTIVE |

---

## 8. 卷生命周期（0010 / 0011）

| 表 | 作用 | 写入 | 读取 | 状态 |
| --- | --- | --- | --- | --- |
| `volume_planning_state_projection` | 卷规划状态投影 | `volume_lifecycle.rs` | `health.rs`、卷工作区及项目助手经 `VolumeLifecycleOwner::read_planning_state` | ACTIVE |
| `volume_route_replans` | 卷路线重规划记录 | `volume_lifecycle.rs` | `health.rs`、`volume_lifecycle.rs` | ACTIVE |
| `volume_close_records` | 卷关闭记录 | `volume_lifecycle.rs` | `volume_lifecycle.rs` | ACTIVE |
| `volume_handoffs` | 跨卷交接 | `volume_lifecycle.rs` | `volume_lifecycle.rs` | ACTIVE |
| `impact_items` | 变更影响条目 | `change_retcon.rs` | `change_retcon.rs` | ACTIVE |
| `impact_frontier` | 影响前沿推进 | `change_retcon.rs` | `change_retcon.rs` | ACTIVE |

---

## 9. 长篇健康投影（0013 / 0014）

| 表 | 作用 | 写入 | 读取 | 状态 |
| --- | --- | --- | --- | --- |
| `health_projection_state` | 投影维护状态（含 project_meta 触发器初始化） | `repositories/health.rs` | `health.rs` | ACTIVE |
| `health_projection_dirty` | 待刷新脏标记 | `health.rs` | `health.rs` | ACTIVE |
| `health_route_scope_projection` | 卷路线健康投影 | `health.rs` | `health.rs` | ACTIVE |
| `health_task_scope_index` | 任务范围索引 | `health.rs` | `health.rs` | ACTIVE |
| `health_issue_projection` | 健康问题投影 | `health.rs` | `health.rs` | ACTIVE |
| `health_b09_rebuild_pending` | B09 重建待办 | `health.rs` | `health.rs` | ACTIVE |

> 这 6 张是 B13 真正的健康投影层；`0004` 里的 `volume_health_projection` 等是更早的占位设计，从未接线，属死表。

---

## 10. 文风与长期记忆（0017–0020）

| 表 | 作用 | 写入 | 读取 | 状态 |
| --- | --- | --- | --- | --- |
| `style_samples` | 文风样本文本 | `repositories/craft.rs` | `craft.rs` | ACTIVE |
| `work_memory` | 每章回执派生的连贯细节 | `repositories/work_memory.rs` | `work_memory.rs` | ACTIVE |
| `work_memory_sources` | 每章记忆来源 hash（防重算） | `work_memory.rs` | `work_memory.rs` | ACTIVE |
| `owner_corrections` | 作者纠正/写作规矩（设置页可撤销；阅读页「只影响后面」也写这里） | `work_memory.rs` | `work_memory.rs` | ACTIVE |
| `work_memory_sync_state` | 记忆同步状态（WM-G4 快筛） | `work_memory.rs` | `work_memory.rs` | ACTIVE |

---

## 11. 死表与半接表台账（本轮核查，2026-12-09）

扫描口径：对 `src-tauri/src/**/*.rs` 统计 `INSERT/UPDATE/DELETE/SELECT ... FROM <table>`，并排除 Rust 变量名与 JSON 字面量误报（`arcs`、`chapter_index` 已人工确认只是同名变量/JSON key）。原始结论：107 张表；20 张死表、3 张治理目录、3 张半接。**T50（2026-12-09）已删除 19 张死表，仅保留 `arcs` 作外键占位。** 口径说明：文中“107 张”指历史登记总数，现行项目库为 **88 张**（107 − 19 已删）。

### 11.1 死表（20 → 已删 19）——当初为何建、为何没用上、如何处置

这些表全部来自 **M0B `0004_project_longterm.sql`（提交 `7f9be5f` / `7ef60c5` / `91e5acb`，标题“B01 M0B: long-term schema, stable IDs, project-switch consistency”）**。当时按 V2.1 §21.2 一次性铺开完整叙事运行时的长期 schema，为尚未实现的规划/Canon/伏笔/健康/检索能力预留结构；后续 R1 只实现了子集并选了不同落地方式，于是留下一批“建了但没接线”的表。

架构 §37 的默认规则是“旧表不因暂时不用就删除，先断流再评估删除”。T50 经负责人明确授权，对从未接线的 19 张表执行了一次性删除（新增迁移 `0021`，冻结迁移 `0001–0006` 不改）；`arcs` 因 `chapters.arc_id` 冻结外键而保留为空占位。

| 表 | 当初的作用 | 未接线的现实原因 | 当前替代 | 处置建议 |
| --- | --- | --- | --- | --- |
| `arcs` | Book→Volume→**Arc**→Chapter 的篇章层 | R1 将 Arc 降为 OPTIONAL（架构 §32），无 Arc 也必须能生产 | 直接 Book→Volume→Chapter | 保留（外键占位：chapters.arc_id） |
| `arc_plan_index` | Arc 规划投影 | 依赖 `arcs` | — | 已删除（迁移 0021） |
| `book_plan_index` | 书级规划投影 | 规划直接读 Artifact + `canonical_heads`，不需要书级索引 | Artifact / canonical_heads | 已删除（迁移 0021） |
| `chapter_plan_index` | 章规划投影 | 章纲每章实时编译，不落静态索引 | 实时 `ChapterPlan` Artifact | 已删除（迁移 0021） |
| `artifact_schemas` | 每 ArtifactType 冻结 JSON Schema 入表 | schema 实际以 `contracts/*.schema.json` 文件承载并在构建期生成校验器 | `contracts/` + `generated/contracts` | 已删除（迁移 0021） |
| `canon_aliases` | 实体别名解析 | 实体按 `canon_entities.canonical_name` 直接匹配，暂无别名层 | `canon_entities` | 已删除（迁移 0021） |
| `obligation_dependencies` | 义务间依赖边 | 依赖写在义务 payload 并由 `dependency_edges` 承载 | `dependency_edges` | 已删除（迁移 0021） |
| `foreshadow_windows` | 伏笔 PLANT/REINFORCE/RECOVER 独立窗口表 | 窗口字段已内联进 `foreshadows`（`recover_window_end_chapter` 等） | `foreshadows` 内联字段 | 已删除（迁移 0021） |
| `character_arc_states` | 人物弧状态 | 依赖 `arcs`，Arc 非必需 | — | 已删除（迁移 0021） |
| `reader_desire_events` | 读者期待事件流水 | 期待本体 `reader_desires` 已接线，事件流水未接 | `reader_desires` | 已删除（迁移 0021） |
| `reader_desire_evidence` | 期待兑现证据 | 同上 | `reader_desires` | 已删除（迁移 0021） |
| `narrative_taste_profile_index` | 口味画像投影 | 口味画像 Artifact 从未产出，文风改用 `style_samples` | `style_samples` | 已删除（迁移 0021） |
| `prompt_registry` | 提示词版本登记入表 | 提示词是 `provider.rs` 的代码常量，随代码版本走 | `provider.rs` | 已删除（迁移 0021） |
| `chapter_index` | 章检索投影 | 检索统一走 `search_documents` + FTS | `search_documents` | 已删除（迁移 0021） |
| `entity_index` | 实体检索投影 | 同上 | `search_documents` | 已删除（迁移 0021） |
| `volume_health_projection` | 卷健康投影 | 健康改为 0013 的 `health_*` 投影 + 现算 | `health_*`（0013） | 已删除（迁移 0021） |
| `book_health_projection` | 书健康投影 | 同上 | `health_*`（0013） | 已删除（迁移 0021） |
| `reader_desire_health_projection` | 期待健康投影 | 同上 | `health_*`（0013） | 已删除（迁移 0021） |
| `production_timeline_projection` | 生产时间线投影 | 生产事件已在 `production_events` + `jobs` 可查 | `production_events` / `jobs` | 已删除（迁移 0021） |
| `retention_policies` | 按 ArtifactType 的 TTL/保留策略 | 无清理调度实现，候选清理走 `gc_receipts` | `gc_receipts` | 已删除（迁移 0021） |

### 11.2 半接表（3）

| 表 | 半接表现 | 影响 | 建议 |
| --- | --- | --- | --- |
| `canon_timepoints` | 0 INSERT；仅 `narrative.rs` 在取时间时 COALESCE 兜底 | 世界时间实际存于 `canon_events.story_time` | **已冻结（2026-12-22 P1-07）**：时间只走 `canon_events.story_time`；保留空表兼容旧查询；回归 `tests/table-map-freeze.test.mjs` 禁止新增写入 |
| `planning_state_ledger_index` | 两处 INSERT 的 `obligation_ids_json`/`foreshadow_ids_json` 恒为 `'[]'`（`volume_lifecycle.rs`、`ops.rs`） | 投影看不出本章挂了哪些义务/伏笔 | **已冻结（2026-12-22 P1-07）**：两字段仅为完整性检查兼容占位，不声称权威；义务/伏笔范围读取 `narrative_obligations`/`foreshadows` 原表；回归 `tests/table-map-freeze.test.mjs` |
| `quality_trend_projection` | 只读不写；`health.rs` 现算质量趋势 | 趋势不落表，无法跨进程复用 | **已冻结（2026-12-22 P1-07）**：健康质量以 `ProductionReceipt` 为唯一现行口径，旧表只在当前回执无样本时兼容兜底，不再写入；回归 `tests/table-map-freeze.test.mjs` |

### 11.3 治理目录（3，非死表）

`authority_registry`、`table_family_registry`、`receipt_taxonomy` 由迁移持续写入种子，代码不读。它们是“把 Authority Matrix 写成数据”的自描述目录，保留用于审计与 Copy-Project 语义核对；**不要**把它们当作运行时依赖，也不要删种子。

### 11.4 十章数据面审计后的接线状态（批次 51）

- `mystery_states`：`commit/deltas.rs` 在写入/更新 `MYSTERY` 义务时同步状态，不再是测试夹具专用；`endgame` 读到的即生产谜团。
- `volume_plan_index`：B03 卷计划提交事务内更新（`commands.rs`），与 `VolumePlan` 制品同版本。
- `job_steps`：阶段进入/结束回写 `RUNNING`/`COMPLETED`，模型调用回写 `model_run_id`；`model_runs.step_id` 由作业当前阶段派生。
- `canon_facts`：写入前按谓词规范化对象键（`alive/status/identity/faction/realm → value`、`location → location`、`owns_item → itemId`）；单值谓词的新事实关闭同主体旧 current 事实，完全相同的对象事实只保留最新一条。
- `work_memory`：重建时剥离审计注解与未确认引文，并把记忆主体登记进 `canon_entities`（已存在则不改定义）。
- `canon_events`：仅当审计选择给出 `subject`（且能映射到实体）与可解析世界时间时写 `subject_id`/`story_time`，其余事件仍为空；`canon_timepoints` 仍为半接表。
- `volume_route_replans`：只在实质重规划时写入；章生产内无法执行的重规划动作在 `production_events` 记 `DEFERRED_CLOSED` + owner，不再留下无主 `DEFERRED`。

---

## 12. 维护清单

新增/修改表时必须同步本文件：
- 新迁移：在对应域补行，写清作用、写入点、读取点、状态、来源迁移。
- 死表转活：把状态改为 ACTIVE 并补读写归属；若改变权威归属，必须同步架构 §6 Authority Matrix。
- 新增死表：登记到第 11.1，写“为何建、为何没用、替代、处置”，不得静默放着。
- 改复制策略：同步 `copy_policy_registry` 种子与第 5.8 行。
- 改健康投影：同步第 9 节与 `B13_HEALTH_POLICY_R1.md`。
- 改记忆表：同步第 10 节与 `WORK_MEMORY_DESIGN.md`、`CODE_MAP.md` 第 10 节。


## 13. 本次桌面取证补充（2026-12-17）

本次仅复核临时测试作品，没有修改迁移或表结构。数据表原有状态继续适用，以下记录本次实际观察范围。

| 表 | 写入与读取 | 本次观察 |
| --- | --- | --- |
| `projects` | `catalog/` 管目录，作品库查询读取 | 复制后有两个活动作品 |
| `project_meta` | `project_db/` 管作品库元数据 | 原作品修订号为 3，副本为 0 |
| `project_command_receipts` | `commit/mod.rs` 写入并核验回执 | 原作品五条回执的摘要均匹配 |
| `owner_corrections` | `repositories/work_memory.rs` 添加、撤销并查询活动规矩 | 留存一条记录，活动记录为零 |
| `commit_receipts` | `commit/mod.rs` 保存事务回执 | 原作品两条回执摘要匹配 |

操作步骤、证据范围与限制见[详细功能说明](./COMPLETED_FEATURES_VERIFIED_20261217.md)。


### P0-02 当前卷摘要读点（2026-12-17）

首页通过 `repositories/ui_projection.rs::current_volume_summary` 读取 `volumes` 及 `chapters` 中已正式提交的章。该查询只派生当前卷和进度。项目全部关卷时沿用现有选卷顺序。迁移、数据写入和表归属保持原设计。


### P0 续轮

P0 续轮未新增数据表。审计拒绝原因保存在现有 `ReviewReport` 的制品负载中。作者待办仍通过 `decisions` 存放可执行提醒。


### P1 续轮

- 助手前提通过已有制品表读取已提交的故事核心。恢复后写作规矩沿 `owner_corrections` 的现有权威查询重读。设置的恢复和完整性检查有 `project_command_receipts` 记录。
- 隔离夹具复验 `volume_handoffs` 的 1→2 和 2→3 卷交接。终局夹具的 `books.status` 为 `COMPLETED`，正式制品含 `EndgameContract` 与 `BookCompletionReport`。
- 第 4 章两份 `FinalChapter` 保存在各自制品记录，`chapters` 指向当前正文。稿件页按该章正式历史显示 v1 和 v2。十章 `ProductionReceipt` 的正式正文、章纲、上下文、审读及质量报告引用已复算。见[本轮脱敏验收证据](verification/2026-12-18-p1.json)。

### P1-03 收口

- 故事方向选择检查正式候选的最新代次。方向、核心、底稿和风格仍从现有制品与权威头读取。
- 按卷导出在既有正式章快照中用 `chapters.volume_id` 限定。导出范围随文件回执存盘。
- 事实修订用真实桌面确认后，`retcon_plans` 与 `change_requests` 为 `APPLIED`。旧 `canon_facts` 记录经 `superseded_by` 指向新事实，正式提交凭证可从 `commit_receipts` 核对。

- `narrative_obligations.resume_condition_json` 的默认空对象可表示 C 级连续性候选尚无续接条件。投影兼容该存量状态，完结检查仍从已有权威表和正式制品读取。

### P2-01 作者纠正

- P2-01 沿用 `owner_corrections.subject` 与 `revoked_at`。写作阶段结合场景角色名单筛选对象级规则，作品级规矩仍以空对象保存。

### 合并批次 1–2

- 未知模型结果继续读取 `decisions.outcome`，已标记失败在投影中显示为对应作者语义。
- 修订影响清单读取后章权威 `ChapterPlan` 的载荷和已提交状态。实际样本核对了六份后续正文与章纲引用。

### 批次 4 治理结论

- `canon_timepoints` 兼容旧时间点记录，生产时间走正文证据关联的 `canon_events.story_time`。有关联的明确时间才进入知情投影。
- `planning_state_ledger_index` 的现行卷状态和更新时间由卷生命周期写入。义务、伏笔 ID 字段供完整性检查兼容，当前生产不生成列表。正式范围继续从义务、伏笔、任务及卷的原有权威记录读取。
- `quality_trend_projection` 保留旧样本兼容。长篇健康查询优先读取 `ProductionReceipt` 的当前正式质量分，按章去重并最多取 20 条。

### 批次 7/R06 独立章纲调用

model_runs 的章纲记录通过既有 context_manifest_ref 关联章节。作者确认中断时更新调用状态并使用 decisions 记录待处理事项，预算责任仍由 budget_reservations 跟踪。沿用现有表与所有者。

### 独立架构审查修复 · 运行读写点

- 启动恢复沿用 jobs、job_leases、model_runs、model_responses、budget_reservations 和 decisions，以一个事务登记待核对的结果。正式生产回执在既有制品载荷内保存原命令摘要和评分口径。
- quality_trend_projection 保留兼容读取。健康仓储从 ProductionReceipt 读取评分口径并使用同口径样本。owner_corrections 使用现有仓储与短事务，维护时不移动正在更新规矩的作品目录。本批未新增迁移。

### 2026-12-21 创作链 WRITE-01

- `decisions` 的修订事实项沿用 `CANCELLED` 记录被取代的旧稿及原因。新正文与旧待决定取消由同一 CommitBundle 保存。确认、待决定投影与作品待处理计数均检查 `chapters`、`canonical_heads` 及 `artifacts` 中的当前正文引用。保留旧决定的历史。

### 2026-12-21 创作链 WRITE-02A

- 签约评估的 `model_runs`、`budget_reservations`、`model_usage` 与 `model_cost_ledger` 使用实际审核模型身份，价格与正文生产共享目录库中同一价表，仍按现有作品预算扣减。

### 2026-12-21 创作链 WRITE-02B

- 签约的证据补查复用原模型运行、价格记录和签约回执表。每项签约结论沿用对应运行引用。没有改变权威表结构或章节范围。

### 2026-12-23 P5（无新增/无结构变更）

- 本轮未新增表、未改表结构；仍为冻结的 107 张表。卷章数扩展写入既有 `volumes`/`artifact_payloads`/`artifact_versions` 与 `volume_planning_state_projection`；谜团判定只读 `narrative_obligations`；LATER-02 向量计算完全在内存完成，不落库、不建向量表；LATER-03 只读记忆查询结果。验证记录见 `docs/development/verification/2026-12-23-p1-05-real.json`。

### 2026-12-24 P6（无新增/无结构变更）

- 本轮仅调整 `provider.rs` 正文/改写/字数提示词并通过朱雀官方页面复测，无新增表、无表结构或读写归属变化；仍为冻结的 107 张表。真实测试生成第 26 章使用既有作品副本库（`chapters`/`artifact_payloads`/`model_runs`/`model_cost_ledger`），主隔离库未改。证据 `docs/development/verification/2026-12-24-p106-zhuque.json`。

### 2026-12-24 P4-07（无新增/无结构变更）

- 本轮仅修改前端映射、验证器、测试与两处正文质量规则，无新增表、无表结构或读写归属变化；仍为冻结的 107 张表。真实作品第49–55章提交只写既有 `chapters`、`artifact_payloads`、`artifact_versions`、`model_runs`、`model_responses`、`model_cost_ledger`、`jobs`、`chapter_production_budgets` 与规划投影表；完结真实验收按负责人指示暂缓。

### 2026-12-24 P8（LATER-01：无新增/无结构变更）

- 导演/全自动模式复用既有 `project_settings` 表，新增使用已有键 `mode`（值 `"AUTO"`/`"DIRECTOR"`，默认 `DIRECTOR`），不新增表、不修改表结构；全自动模式在既有 `decisions` 表把常规 `AUDIT_REMINDER` 的 `outcome` 写为 `ACKNOWLEDGED` 并在 `payload_json` 追加 `autoAcknowledged`/`acknowledgedBy`；仍为冻结的 107 张表。

### 2026-12-24 P9（证明补强：无新增/无结构变更）

- 本轮仅补强前端内部 token 过滤规则、运行时 DOM 回归测试与证明文件，无新增表、无结构/归属变更，仍为 107 张表。

### 2026-12-24 P10（JARVIS-01：无新增/无结构变更）

- 本轮 Jarvis 项目助手仅读取既有作品概览投影与作品库投影/列表（经前端 store，不新增查询或写入），无新增表、无结构/归属/读写点变更，仍为冻结的 107 张表；未调用真实模型，无费用记账。

### 2026-12-24 P11（JARVIS-02：无表结构变更）

- APP 内真实验证与缺陷修复仅涉及前端展示/意图与只读 `loadSettings()` 查询；未新增/修改表、归属或写入点，仍为冻结的 107 张表。临时副本禁用模型未产生费用记账；原隔离数据 SHA-256 未变。

### 2026-12-30 全项目审查修复 A01–A14

继续使用冻结的 107 张表。原章终稿重试由 runtime 读取 `jobs` 的候选失败码；队列只读复用 `project_settings`、`model_cost_ledger`、`budget_reservations` 和 `model_usage` 的月度规则。记忆投影复用 `work_memory_sources.receipt_hash` 对照 `canonical_heads`，修订顺序读取 FinalChapter 载荷的 `revision.basedOn`。运行报告的全书调用归集读取 `model_runs`，单章数据继续按 `jobs.chapter_id` 关联。批次清单保存在选择的导出目录。

- **LIVE-CH01**。人味改写仍沿 `model_runs`、`budget_reservations`、`chapter_production_budgets` 的既有运行时路径记账。每章额度上限、正式修订和追加额度使用既有所有者；本批没有增加表、字段、迁移或读写权限。
- **LIVE-CH01-03**。模型返回数和命中原文数写入既有 `ProductionReceipt` 载荷的 `craftSkills.humanity.rewrite`，随正式正文回执读回。

- **2026-12-31 RV 第一批（RV-12/01/02/03/05）**。无新增/删除表、列或迁移。`jobs` 写点调整：`repositories/production.rs::hold_continuity_candidate` 在连续性未确认 HOLD 时允许把因模型调用失败标成 `FAILED` 的本章任务改为 `BLOCKED` 并写 `error_code=B08_NARRATIVE_REVIEW_REQUIRED`，写入同一原子事务。

- **LIVE-CH01-11 至 14**。复用 `production_events` 存修订 job 的 `CHAPTER_REVISION_BOUND`、`CHAPTER_REVISION_REJECTED` 与当前正式稿手动朱雀回执 `ZHUQUE_RESULT_RECORDED`。朱雀验收与已提交的 `chapters`、`canonical_heads`、`artifact_payloads` 只读绑定，事件与项目命令回执同一事务登记。全批无新增表、列或迁移。

- **2027-01-01 RV 第二批（RV-04/06/07/08/09）**。无新增/删除表、列或迁移，仍为冻结的 107 张表。RV-04 仅调整既有 `canon_facts`、`canon_relations`、`canon_evidence`、`canon_events`、`state_deltas` 的时序合并/幂等 upsert 与修订确认同事务物化读写点，并新增只读诊断查询（不改库）；RV-06 仅调整既有 `jobs`（`run_state`/`block_reason`/`error_code`、`retryOfJobId` 解析）与 `production_events` 读取口径；RV-07 为既有 `work_report` 归集查询（`jobs`/`model_runs`/`model_usage`/`context_manifests`）与命令合同生成物；RV-08/09 仅改确定性规则/提示词/改写输入与 `ProductionReceipt` 载荷，不新增持久化表。
- **2027-01-01 RV 第三批（RV-10/11）**。无新增/删除表、列或迁移，仍为冻结的 107 张表。RV-10 的 `qualityMode` 存于既有全局 provider 设置文件（非数据库表），预算回退只读既有 `model_cost_ledger`（`budget_id`/`cost_type='ACTUAL'` 汇总），失败回退复用 `model_runs`/`budget_reservations` 既有记账（新 `:quality-fallback` 运行记录）；RV-11 仅调整既有 `VolumePlan`/`BookPlan`/`VolumeIntent` 制品读取校验与 `ProductionReceipt` 连续性/必交后果校验，不新增持久化表。
- **2027-01-01 RV-13 审查缺陷修复**。无新增/删除表、列或迁移，仍为冻结的 107 张表。`commit/deltas.rs` 仅把既有 `canon_relations` 的关闭查询限定到同 `subject_id`/`predicate`/`object_id`；`commit/mod.rs` 仅延迟既有 `canon_evidence`/`canon_events` 的替换删除到确认修订物化前，使 DISCARD 保留旧行；`autopilot/queue.rs` 时间基准仅在内存用于既有 `model_cost_ledger`/`budget_reservations` 月度查询；`submission_batch.rs` 仍只写导出文件，项目库查询失败不再落失败清单；`production_events` 仅读取既有 `CHAPTER_REVISION_BOUND`。
