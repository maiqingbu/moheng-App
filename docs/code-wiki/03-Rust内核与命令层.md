# 03 · Rust 内核与命令层

> 相关：[架构总览](./01-架构总览.md) · [叙事运行时](./04-叙事运行时与生产流水线.md) · [数据模型](./05-数据模型与合同体系.md)

---

## 1. Crate 与特性

`src-tauri/Cargo.toml`：

| 项 | 值 |
|---|---|
| crate | `ai-novel-production-system-core` |
| lib | `ai_novel_production_system_core` |
| bin | `ai-novel-production-system` |
| edition | 2021 |
| Tauri | 2 |
| SQLite | `libsql-rusqlite`（bundled，含 backup/blob） |
| HTTP | `reqwest`（blocking + rustls） |
| 合同校验 | `jsonschema` 0.50 |
| 规范化哈希 | `serde_json_canonicalizer` + `sha2` |
| 其他 | `serde`, `serde_json`, `thiserror`, `uuid`, `hex` |

Feature：

| Feature | 用途 |
|---|---|
| `default` | 产品构建 |
| `custom-protocol` | Tauri 自定义协议 |
| `e2e-test` | E2E 测试辅助入口 |
| `e2e-webdriver` | WebDriver 插件 |
| `scale-bench` | 规模基准测试构造器 |

macOS 额外依赖 `security-framework`（系统钥匙串）。

---

## 2. 启动入口

### 2.1 [main.rs](../../src-tauri/src/main.rs)

启动顺序：

1. 生成 Tauri context。
2. 可选加载 `tauri-plugin-wdio-webdriver`（`e2e-webdriver`）。
3. `setup` 中：
   - 解析 `--diagnose-skill-resources`（仅 release）。
   - Debug 使用 `SkillBundleLoader::development_package()`。
   - Release 从应用资源 `creative-skills/v1.2.0` 加载并校验部署清单。
   - 数据目录：`MOHENG_REAL_APP_DATA_DIR` 或 Tauri `app_data_dir()`。
   - 构造 `KernelState`，注入 `FanqieWriterZoneAdapter` 市场来源。
   - `recover_interrupted_restores()` 修复中断的恢复操作。
   - `app.manage(state)`。
4. `invoke_handler(commands::handler())`。
5. `run(context)`。

### 2.2 [lib.rs](../../src-tauri/src/lib.rs)

- 声明 38 个模块（`assistant_answer` ～ `work_memory`）。
- 提供 `hash` 模块：
  - `normalize_json_newlines`：CRLF/CR → LF。
  - `canonical_bytes`：RFC 8785 规范化 JSON。
  - `sha256_canonical`：规范化 SHA-256，跨 TS/Rust 一致。
- `pub use repositories::runtime`。

---

## 3. KernelState

定义于 [commands.rs](../../src-tauri/src/commands.rs)：

```rust
pub struct KernelState {
    pub manager: ProjectManager,
    pub paths: AppPaths,
    pub(crate) skill_bundle_loader: SkillBundleLoader,
    pub(crate) production_gateway: Arc<dyn ProductionModelGateway>,
    pub(crate) market_source_adapter: Arc<dyn MarketSourceAdapter>,
}
```

职责：

- `manager`：作品创建/打开/写锁/提交/备份恢复。
- `paths`：catalog、projects、trash、staging。
- `skill_bundle_loader`：v1.2.0 Skills 注册表与选择。
- `production_gateway`：模型调用网关（桌面默认 `ConfiguredProductionGateway`）。
- `market_source_adapter`：市场来源（桌面默认番茄作家专区）。

构造方式：

- `KernelState::with_skill_bundle_loader(paths, loader)`
- `.with_market_source_adapter(adapter)`
- 测试可用 `KernelState::new(paths)` / `with_production_gateway(...)`。

---

## 4. IPC 命令（55 个注册项）

共 54 个查询/操作命令 + 1 个 `execute_command`，注册于 `commands::handler()`：

| 领域 | 命令 |
|---|---|
| 作品库/概览 | `query_project_library`, `query_project_overview`, `query_command_receipt` |
| 市场/方向/设定 | `query_market_strategy`, `query_market_opportunities`, `query_story_directions`, `query_story_setup`, `query_craft_setup`, `query_owner_corrections`, `query_opening_ready` |
| 助手 | `query_assistant_repair_plan`, `support_session`, `support_checkpoint_resume`, `classify_assistant_intent`, `draft_setup_change` |
| 生产 | `query_production_center` |
| 检索 | `search_fulltext` |
| 卷/章节 | `query_volume_list`, `query_volume_detail`, `query_reader_volumes`, `query_chapter_list`, `query_chapter`, `query_chapter_final`, `query_chapter_versions`, `query_decisions` |
| 导出 | `query_export_capability`, `create_export`, `query_export_receipt`, `query_latest_export_receipt` |
| Canon/历史 | `query_canon`, `query_retcon_context`, `query_history`, `query_change_request`, `query_dependency_summary_bootstrap` |
| 健康 | `query_book_health`, `query_book_health_factor_sources` |
| 叙事运行时 | `query_narrative_state`, `query_continuity`, `query_pending_withdraw_requests`, `query_volume_progress`, `query_context_manifest`, `query_plan_stale`, `query_plan_route`, `query_volume_lifecycle` |
| 完结 | `query_endgame_status`, `query_completion_status`, `query_endgame_mapping_options`, `query_endgame_advice`, `query_completion_quality` |
| 设置/Provider | `query_global_settings`, `query_project_settings`, `test_provider`, `provider_list_models` |
| 备份 | `query_backups` |
| 写入入口 | `execute_command` |

查询命令的共同特征：

- 入参为 `{ request: ProjectQueryRequest | NarrativeRuntimeQueryRequest }`。
- 只读，不推进 revision。
- 通过 `ProjectManager::read_connection` / `with_read_connection` 获取只读连接。
- 返回 Projection DTO；不得返回权威表行。

---

## 5. execute_command：命令分发

入口：

- IPC：`execute_command(state, request)`
- 同步实现：`execute_command_impl(state, request)`（供测试与内部调用）

执行骨架：

```text
required type / commandId / idempotencyKey / requestedAt
→ 可选 projectId
→ expectedRevision
→ requestDigest
→ match type
```

### 5.1 命令族与 Owner

| 命令族 | 代表命令 | Owner/实现 |
|---|---|---|
| 项目生命周期 | `project_create_from_idea`, `project_create_from_market`, `project_duplicate`, `project_archive`, `project_restore`, `project_delete`, `project_rename` | `project_db` / `catalog` / `project_entry` |
| 设置 | `settings_save`, `global_settings_save`, `model_pricing_save` | `repositories::provider`, `model_cost` |
| 市场 | `market_refresh`, `market_opportunity_select`, `market_pulse_refresh` | `project_entry`, `market_source` |
| 方向/设定/开篇 | `story_directions_generate`, `pitch_regenerate`, `pitch_select`, `story_setup_save`, `story_bible_*`, `style_*`, `opening_ready`, `opening_start_creating` | `project_entry`, `craft_setup`, `book_direction` |
| 签约 | `opening_evaluate`, `signing_confirm` | `signing.rs` |
| 规划 | `book_plan_create`, `book_plan_revise`, `planning_create_volume_intent`, `planning_create_volume_plan`, `planning_prepare_next_chapter`, `planning_compile_chapter_plan` | `planning.rs`, `book_direction` |
| 生产 | `production_start`, `production_pause`, `production_resume`, `production_cancel`, `production_reset_chapter_quota` | `production.rs`, `repositories::production` |
| 修复 | `repair_plan_create`, `repair_authorize`, `repair_execute` | `repair.rs`, `repositories::support` |
| 卷生命周期 | `volume_plan_build`, `volume_production_start`, `volume_production_pause`, `volume_replan_route`, `volume_close`, `volume_handoff`, `volume_retry_direction` | `volume_lifecycle.rs`, `planning.rs` |
| 决策 | `decision_submit` | `repositories::ops` / `commit` |
| 连续性责任 | `thread_responsibility_adjust`, `thread_withdraw_decide` | `narrative/responsibility.rs` |
| Gate 策略 | `gate_policy_update` | `gate_policy.rs` |
| 变更/Retcon | `change_request_create`, `impact_preflight`, `impact_expand`, `impact_resume`, `impact_cancel`, `change_request_decide`, `change_request_apply`, `retcon_plan_create`, `retcon_apply`, `dependency_summary_bootstrap` | `change_retcon.rs` |
| 版本 | `revision_request` | `repositories` + `commit` |
| 备份/完整性 | `backup_create`, `backup_restore`, `integrity_check_run` | `project_db`, `repositories::ops` |
| 完结 | `endgame_contract_create`, `complete_book` | `endgame.rs`, `planning.rs` |
| 记忆/写作规矩 | `writing_rule_add`, `memory_correction_add`, `memory_correction_revoke` | `work_memory.rs` |

> 实际分发分支位于 `execute_command_impl` 的 `match command_type`；新增命令必须同时更新 TS `CommandType`、前端 Port、Rust 分发、测试与文档。

### 5.2 回执与幂等

- 每个项目级命令先查 `project_command_receipts`（`idempotency_key`）。
- 命中且 `request_digest` 一致 → 返回 `Replayed(receipt)`。
- 未命中 → 在单事务内执行业务 + 写回执 + 推进 revision。
- 前端 `CommandReceipt` 关键字段：`commandId`、`projectId`、`finalStatus`、`beforeRevision`、`afterRevision`、`receiptId`、`requestDigest`、`result`/`receipt`。

---

## 6. CommitBundle V2 与 FinalGate

### 6.1 [commit/mod.rs](../../src-tauri/src/commit/mod.rs)

`CommitService` 是唯一正式写入通道：

| 方法 | 作用 |
|---|---|
| `commit` | 校验并提交 `CommitBundle`，返回 `CommitReceipt` |
| `commit_without_revision` | 兼容性提交，不推进 revision |
| `commit_with_post_apply` | 同事务内执行提交后回调（作业状态、投影更新） |
| `commit_project_command` | 项目命令提交 + 回执 |
| `commit_project_command_with_control_result` | 返回控制结果（如生产暂停/恢复） |
| `commit_b08_chapter_with_deferred_b09_projection` | 章节提交，卷投影延迟构建 |
| `find_receipt` / `find_project_command_receipt` | 回执查询 |

`CommitBundle` 主要组成部分：

```text
commitId / projectId / commandId / idempotencyKey
expectedProjectRevision / contractVersion / createdAt
artifacts[]            ArtifactEnvelope
headUpdates[]          推进 canonical head
decisionUpdates[]
canonDelta
obligationDelta
foreshadowDelta
knowledgeDelta
stateDelta
dependencyEdges
```

### 6.2 FinalGate

`commit/final_gate.rs` 在事务内执行确定性检查：

- 合同/Schema 校验。
- Artifact 版本、scope、引用完整性。
- 证据引用可定位、绑定当前正文版本。
- Task/Continuity/Reservation 边界。
- 权限与 Owner 校验。
- 生成 `GateCertificate` 与 `DomainReceipt`。

失败时整个事务回滚，返回结构化错误；不允许“部分提交”。

### 6.3 回执与证书

| 表 | 内容 |
|---|---|
| `commit_receipts` | 提交回执 |
| `domain_receipts` | 领域回执 |
| `gate_certificates` | FinalGate 证书 |
| `commands` | 命令记录 |
| `project_command_receipts` | 幂等回执 |

---

## 7. ProjectManager：作品生命周期

定义于 [project_db/mod.rs](../../src-tauri/src/project_db/mod.rs)（约 1900 行）。

### 7.1 路径与连接

[paths.rs](../../src-tauri/src/project_db/paths.rs)：

```text
root/catalog.db
root/projects/<projectId>/project.db
root/trash/
root/.staging/
```

[connection.rs](../../src-tauri/src/project_db/connection.rs)：

- `open_connection(path, read_only)`
- `migrate_catalog(connection, now)`
- `migrate_project(...)`
- `quick_check(connection)`

[read_pool.rs](../../src-tauri/src/project_db/read_pool.rs)：只读连接池与读租约，避免读请求阻塞写。

### 7.2 关键方法

| 方法 | 说明 |
|---|---|
| `create(project_id, title, now)` | 在 `.staging` 建库/迁移/`quick_check`/WAL checkpoint，再原子 `rename`；失败清理；最后注册 catalog |
| `open(project_id, title, now)` | 校验 catalog 生命周期（ACTIVE/ARCHIVED），解析权威目录，打开写连接 |
| `read_connection` / `with_read_connection` | 只读租约 |
| `acquire_writer` / `writer_is_held` | 作品写锁 |
| `project_revision` / `overview` | revision 与概览 |
| `commit_project_command` | 命令 + 幂等回执 + 提交 |
| `find_project_command_receipt` | 查重 |
| `duplicate(source_id, new_id, now)` | 复制为新项目（不继承运行任务） |
| `set_lifecycle` | 归档/恢复 |
| `delete_to_trash` / `delete_registered_to_trash` | 移至回收目录 |
| `rename` | 重命名（不改变 stable ID） |
| `backup` / `restore_backup` / `recover_interrupted_restores` | 备份与崩溃恢复 |
| `reconcile(now)` | 对账 catalog 与磁盘目录，修复孤儿/缺失 |
| `library_projection` | 作品库投影 |
| `close(handle)` | 释放写锁与连接 |

### 7.3 打开/创建的安全顺序

```text
create:
  validate projectId
  → staging 建库 → migrate → ensure projections → quick_check
  → WAL checkpoint + journal_mode=DELETE
  → rename(staging → projects/<id>)
  → catalog.register_project
  → 打开正式 project.db

open:
  查 catalog 生命周期
  → 从 catalog 解析权威路径
  → 校验 project.db 存在
  → 需要时 migrate
  → 返回 ProjectHandle（含 writer lease）
```

---

## 8. Repositories：SQL 唯一所有者

[repositories/mod.rs](../../src-tauri/src/repositories/mod.rs)：

| 模块 | 负责表/领域 |
|---|---|
| `artifacts.rs` | `artifacts`, `artifact_payloads`, `artifact_dependencies`, `canonical_heads` |
| `narrative.rs` | canon_*、obligations、foreshadows、mystery、knowledge、events、evidence、planning index |
| `production.rs` | 章节生产预算、配额、生产控制 |
| `runtime.rs` | `jobs`, `job_steps`, `job_leases`, `job_checkpoints`, `model_runs`, `model_responses`, `model_usage`, `budget_reservations` |
| `ops.rs` | 运行时画像、搜索、WAL/VACUUM 报告 |
| `project_entry.rs` | 项目入口候选与决策 |
| `provider.rs` | Provider 设置与密钥状态（不存明文密钥） |
| `craft.rs` | CRAFT v3 故事圣经/风格/样本 |
| `change_retcon.rs` | `change_requests`, `impact_sets`, `retcon_plans`, `stale_queue` |
| `volume_lifecycle.rs` | 卷关闭/换卷/规划状态投影 |
| `health.rs` | 健康快照与来源分页 |
| `endgame.rs` | 完结契约与检查 |
| `export.rs` | 导出章节快照 |
| `support.rs` | 修复计划/授权/执行回执 |
| `work_memory.rs` | 作品记忆与作者更正 |
| `ui_projection.rs` | UI 只读投影查询 |

规则：

- 只有这些模块可以写 SQL。
- 上层 Owner 只能调用 typed API。
- 禁止把 rowid 暴露到合同边界。

---

## 9. Stable ID 与哈希

### 9.1 [stable_id.rs](../../src-tauri/src/stable_id.rs)

- `StableIdentityFactory`：
  - `mint`：UUID v4 生成永久创建身份。
  - `derive`：父 stable id + 不可变子 id。
- `StableIdKind`：Project、Book、Volume、Arc、Chapter、Entity、Job、ModelRun、Decision 等。
- 禁止用标题、章号、序号、路径、显示名生成 ID。
- 前缀编码实体类型，错误类型可在边界快速失败。

### 9.2 规范化哈希

`lib.rs::hash`：

- 规范化换行。
- RFC 8785 JSON canonicalization。
- SHA-256。
- 同一 fixture 在 TS 与 Rust 必须得到相同 hash（contracts golden 校验）。

---

## 10. 模型与 Provider

### 10.1 [provider.rs](../../src-tauri/src/provider.rs)

- OpenAI 兼容 Provider。
- `ProviderErrorKind`：Authentication、RateLimited、Timeout、Transport、ProviderRejected、MalformedResponse、UnknownRemoteOutcome、BudgetExceeded、Configuration。
- 密钥按 `providerId + 规范化 API base URL` 绑定系统钥匙串。
- 列表/测试/正式调用使用同一绑定规则。
- 不把密钥写入项目数据库。

### 10.2 [model_output.rs](../../src-tauri/src/model_output.rs)

- 每个模型步骤对应 `contracts/model-output/*.schema.json`。
- `check(capability, payload)` 校验回复；`prompt_section(capability)` 把规范附加到系统提示。
- 违规返回 `P01_MODEL_OUTPUT_SPEC`，最多回传 5 条违规并重试一次。

### 10.3 [model_cost.rs](../../src-tauri/src/model_cost.rs)

- 模型计价条目（输入/输出/缓存输入）。
- `model_pricing_save` 命令写入 catalog 设置。
- 生产按模型调用计费，写入 `model_cost_ledger`。

---

## 11. 错误模型

| 错误 | 来源 | 表现 |
|---|---|---|
| `ManagerError` | project_db | 项目不存在、写锁占用、路径非法、迁移失败 |
| `CommitError` | commit | 合同无效、Gate 拒绝、版本冲突 |
| `RuntimeError` | repositories::runtime | 作业租约、预算、模型运行 |
| `ProviderError` | provider | 远端错误分类 |
| `RepairError` | repair | 修复计划/授权/执行 |
| 字符串错误码 | 各 Owner | 形如 `B08_*`, `PLAN_STALE:*`, `IPC_INVALID:*`, `CONTEXT_*` |

UI 通过 `finalStatus` + `message` + 错误码展示；未知结果只能重查回执，不能重复提交。

---

## 12. Rust 修改约束

1. 新表/字段必须新增 migration（不得修改 0001–0006 冻结迁移）。
2. SQL 只写在允许的四个目录。
3. 正式写入必须走 `CommitService`。
4. 新 Artifact/Delta 必须扩展 `contracts/schemas` 并重新生成。
5. 新命令必须更新 `CommandType`、`handler()`、`execute_command_impl`、前端 Port 与测试。
6. 模块不得直接持有第二份权威状态或第二套调度器。
7. 修改后运行 `cargo fmt --check`、`cargo clippy -D warnings`、`cargo test`、`npm run verify`。
