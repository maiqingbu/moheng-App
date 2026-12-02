# P5 · 项目助手 Harness 能力核对与差距表

> 状态：进行中（2026-12-02）
> 依据：[现行产品需求 §6](../development/PRODUCT_REQUIREMENTS_CURRENT.md#6-项目助手)、[BACKLOG P5](../development/BACKLOG.md)、[Code Wiki 04](../code-wiki/04-叙事运行时与生产流水线.md)
> 范围：只读查询规划、执行/补查、答案生成与复核、来源展示、受限修复。不含全书/卷规划草案（BACKLOG 第 6 项）。

---

## 1. 结论

| 判断 | 说明 |
|---|---|
| 主流程 | 5 条需求均有实现，不是空壳。 |
| 能力注册 | 25 项只读能力全部有 `RepositoryReadAdapter` 实现。 |
| 模型规划菜单 | 15 项，限定模型只能从这 15 项中选。 |
| 确定性回退 | 没有可用模型或计划不可用时，按问题类型走固定查询。 |
| 复核 | 组合答案后再调用 `CHECK_ASSISTANT_ANSWER` 逐句复核；最终只展示有记录支持的句子。 |
| 受限修复 | 4 类登记修复全部可走“计划 → 授权 → 执行 → 回读核验”；另保留 B09 卷路线与变更请求的内部操作。 |
| 本轮补齐 | 修正 1 处能力契约、补 1 个步骤文案、增加跨语言一致性测试、补 `rebuild_fts` 修复集成测试、助手模型调用复用一次作品连接。 |
| 仍未验收 | 真实模型问答样本、能力/文案单一真源。 |

---

## 2. 25 项只读能力总表

注册表：[harness/mod.rs](../../src-tauri/src/harness/mod.rs#L70-L126)
规划菜单：[assistant_answer.rs](../../src-tauri/src/assistant_answer.rs#L48-L134)
适配器：[commands.rs](../../src-tauri/src/commands.rs#L4841)
前端步骤文案：[assistantPresentation.ts](../../src/ui/presentation/assistantPresentation.ts#L35-L43)

| # | capabilityId | 用途 | 15 项菜单 | 前端步骤文案 | 适配器 | 备注 |
|---:|---|---|:---:|---|:---:|---|
| 1 | `query_project_meta` | 作品目标与合同 | ✅ | 查作品目标 | ✅ | 确定性 `PROJECT_OVERVIEW` 也使用 |
| 2 | `query_canon` | 已确定事实 | ✅ | 查已确定的事实 | ✅ | |
| 3 | `query_relations` | 人物关系 | ✅ | 查人物关系 | ✅ | |
| 4 | `query_knowledge` | 人物知道/不知道什么 | ✅ | 查人物知道什么 | ✅ | 确定性 `KNOWLEDGE` 也使用 |
| 5 | `query_events` | 某章发生的事件 | ✅ | 查章节里发生的事 | ✅ | 需 `chapterId` |
| 6 | `query_evidence` | 正式正文原句 | ✅ | 查正文原句 | ✅ | 需 `references` |
| 7 | `query_obligations` | 未兑现剧情义务 | ✅ | 查还没兑现的剧情承诺 | ✅ | |
| 8 | `query_foreshadows` | 未回收伏笔 | ✅ | 查没回收的伏笔 | ✅ | |
| 9 | `query_mysteries` | 未解开谜团 | ✅ | 查没解开的谜团 | ✅ | |
| 10 | `query_task_states` | 全作品任务进度 | ✅ | 查任务进度 | ✅ | 本轮修正：不再宣称按卷过滤 |
| 11 | `query_dependency_edges` | 依赖边 | ❌ | — | ✅ | 内部诊断使用，不进入问答菜单 |
| 12 | `query_model_runs` | 模型运行记录 | ❌ | — | ✅ | 内部诊断使用 |
| 13 | `query_commit_receipts` | 提交回执 | ❌ | — | ✅ | 内部诊断使用 |
| 14 | `query_integrity_status` | 完整性状态 | ❌ | — | ✅ | 内部诊断使用 |
| 15 | `query_continuity` | 连续性线程 | ❌ | 查剧情线 | ✅ | 确定性 `CONTINUITY` 使用 |
| 16 | `query_volume_progress` | 卷进度 | ✅ | 查分卷进度 | ✅ | 需 `volumeId` |
| 17 | `query_context_manifest` | 当前章上下文 | ❌ | 查当前章节上下文 | ✅ | 确定性 `PROJECT_OVERVIEW` 使用；本轮补文案 |
| 18 | `query_plan_stale` | 计划是否过期 | ❌ | — | ✅ | 内部诊断使用 |
| 19 | `query_plan_route` | 卷路线 | ✅ | 查本卷路线 | ✅ | 需 `volumeId` |
| 20 | `diagnose_planning_constraints` | 规划限制诊断 | ✅ | 查规划限制 | ✅ | 需 `volumeId` |
| 21 | `diagnose_canon_evidence` | 事实是否有正文依据 | ✅ | 核对事实是否有正文依据 | ✅ | |
| 22 | `diagnose_knowledge_event` | 知情是否有事件依据 | ✅ | 核对人物知情是否有正文依据 | ✅ | |
| 23 | `diagnose_thread_evidence` | 线程证据诊断 | ❌ | — | ✅ | 内部诊断使用 |
| 24 | `diagnose_task_evidence` | 任务证据诊断 | ❌ | — | ✅ | 内部诊断使用 |
| 25 | `diagnose_projection_authority` | 投影权威诊断 | ❌ | — | ✅ | 内部诊断使用 |

> “❌ 菜单”不等于缺失：需求明确是“25 项注册能力、15 项问答菜单”。其余能力由 H01/H02 或确定性回退使用。

---

## 3. 15 项规划菜单

| # | capabilityId | 输入 | 必填 | 说明 |
|---:|---|---|---|---|
| 1 | `query_project_meta` | — | — | |
| 2 | `query_canon` | `entityIds` | — | 不传则按项目范围有界返回 |
| 3 | `query_relations` | `entityIds` | — | |
| 4 | `query_knowledge` | `entityIds` | `entityIds` | |
| 5 | `query_events` | `chapterId` | `chapterId` | |
| 6 | `query_evidence` | `references` | `references` | |
| 7 | `query_obligations` | `entityIds`、`references` | — | |
| 8 | `query_foreshadows` | `chapterId`、`references` | — | |
| 9 | `query_mysteries` | `references` | — | |
| 10 | `query_task_states` | — | — | 本轮修正：底层实现是全作品任务状态，不支持按卷过滤 |
| 11 | `query_volume_progress` | `volumeId` | `volumeId` | |
| 12 | `query_plan_route` | `volumeId` | `volumeId` | |
| 13 | `diagnose_planning_constraints` | `volumeId` | `volumeId` | |
| 14 | `diagnose_knowledge_event` | `entityIds`、`references` | `entityIds` | |
| 15 | `diagnose_canon_evidence` | `references` | `references` | |

模型计划约束（[assistant_answer.rs](../../src-tauri/src/assistant_answer.rs#L364-L478)）：

- `MAX_PLANNED_STEPS = 5`；补查最多 `MAX_FOLLOW_UP_STEPS = 2`。
- 只能从菜单中选能力；目录只能引用本作品的实体、章节、卷。
- 计划可跳过，但读失败会显式失败，不会伪装成“没查到”。

---

## 4. 需求逐条核对

| 需求 | 现状 | 差距/风险 | 证据 |
|---|---|---|---|
| 查询规划 | 有模型时 `PLAN_ASSISTANT_QUERY` 从 15 项菜单生成有限步查询；无模型/不可用时走 `plan_support_for_context` 确定性查询 | 真实模型计划质量未验收；模型调用会重新打开作品数据库 | [assistant_answer.rs 364-401](../../src-tauri/src/assistant_answer.rs#L364-L401)、[harness 451-491](../../src-tauri/src/harness/mod.rs#L451-L491) |
| 执行和补查 | `SupportRunner` 只调用注册能力；首次全空时最多补查一轮；未知能力/参数非法/读失败分别处理；UI 展示查询步骤 | 无阻断性缺口 | [commands.rs 5489-5714](../../src-tauri/src/commands.rs#L5489-L5714) |
| 生成和复核 | 首次组合答案是草稿；`CHECK_ASSISTANT_ANSWER` 逐句给出支持/推断/不支持；最终只保留有引用支持的句子 | 需求文档第 72 行“按支持状态处理”措辞可能有笔误，需负责人确认；真实模型复核样本未验收 | [assistant_answer.rs 403-479](../../src-tauri/src/assistant_answer.rs#L403-L479) |
| 来源展示 | 依据面板按最终回答实际引用的记录展示；证据只来自本次作品查询；支持程度标为复核判断 | 无阻断性缺口 | [assistantPresentation.ts](../../src/ui/presentation/assistantPresentation.ts)、[ProjectAssistantDock.vue](../../src/ui/components/ProjectAssistantDock.vue) |
| 受限修复 | 支持重建投影、重建全文索引、重新编译章纲、重新规划卷路线；计划绑定操作摘要，授权绑定作品/版本/摘要，执行后回读核验 | `rebuild_fts` 之前缺少集成测试；本轮补齐 | [repair.rs 145-250](../../src-tauri/src/repair.rs#L145-L250)、[commands.rs 6329-6360](../../src-tauri/src/commands.rs#L6329-L6360) |

---

## 5. 受限修复动作

| operation | 用途 | 生成入口 | 执行 Owner | 测试 |
|---|---|---|---|---|
| `rebuild_projection` | 重建页面投影 | `REBUILD_PROJECTION` 诊断 | `B04::ProjectionOwner` | ✅ `b11_project_entry.rs` |
| `rebuild_fts` | 重建全文索引 | `REBUILD_FTS` 诊断 | `B04::FTSMaintenanceOwner` | ✅ 本轮新增 `p5_rebuild_fts_repair_is_planned_authorized_and_verified` |
| `recompile_chapter_plan` | 重新编译章纲 | `RECOMPILE_CHAPTER_PLAN` | `B07::PlanningOwner` | ✅ `b08_h03.rs`、`b11_project_entry.rs` |
| `replan_volume_route` | 重新规划卷路线 | `REPLAN_VOLUME_ROUTE` | `B09::VolumeLifecycleOwner` | ✅ `b09_h04.rs`、`b08_h03.rs` |
| `rebuild_planning_state_projection` | B09 规划状态投影重建 | 内部/B09 路径 | `B09::VolumeLifecycleOwner` | ✅ `b09_h04.rs` |
| `refresh_runtime_projection` | 刷新运行时投影 | 内部/H03 路径 | 运行时 Owner | ✅ `b08_h03.rs` |
| `execute_change_request` | 执行已批准变更 | B12 路径 | `B12::ChangeRetconOwner` | ✅ `b12_change_retcon.rs` |
| `backup_restore_maintenance` | 备份恢复维护 | 内部路径 | 项目生命周期 Owner | ⚠️ 无直接测试 |

需求要求的 4 类修复均已覆盖；上表后 4 项是内部/后续批次能力。

---

## 6. 本轮已补齐

| 项 | 改动 | 验证 |
|---|---|---|
| `query_task_states` 契约 | 菜单移除 `volumeId`，描述改为“全作品任务进度”，前端文案改为“查任务进度” | 新增 Rust 单测 `p5_task_state_menu_matches_the_global_task_capability` |
| `query_context_manifest` 文案 | 前端补“查当前章节上下文” | 新增跨语言一致性测试 |
| 跨语言一致性 | 新增 `tests/p5-assistant-harness.test.mjs`，核对 25 项注册、15 项菜单、17 个可展示步骤文案 | `npm test` |
| 运行时兜底文案 | Vitest 增加“所有可规划能力都有中文步骤名”用例 | `tests/store/assistant-grounded-answer.test.ts` |
| `rebuild_fts` 覆盖 | 新增计划→授权→执行→核验集成测试 | `cargo test --test b11_project_entry p5_rebuild_fts...` |
| 助手连接复用 | `AssistantModelSession` 在 `support_session_impl` 与 `draft_setup_change` 中只打开一次作品写连接；PLAN/CLASSIFY/COMPOSE/CHECK 和检查点写入复用该连接，会话结束统一释放 | 新增 `p5_assistant_model_session_holds_and_releases_one_writer`；`cargo test --lib` 434 passed；`b06_h01` 16 passed；`b07_h02` 4 passed |

---

## 7. 仍未关闭

| 项 | 类型 | 说明 | 建议 |
|---|---|---|---|
| 真实模型问答样本 | 验收 | 需用真实模型验证：事实、知情、连续性、记录冲突、修复建议各至少一问，并核对步骤与引用 | 负责人提供密钥后按 BACKLOG 环境命令执行 |
| 能力/文案单一真源 | 维护性 | Rust `PLANNER_MENU`、`CapabilityRegistry`、前端 `STEP_LABELS` 三处 | 已用一致性测试兜底；彻底合并需合同/资源层设计 |
| 需求文档措辞 | 文档 | 第 72 行“按支持状态处理”与代码“无有效复核即不展示”可能不一致 | 请负责人确认后修订 |
| `backup_restore_maintenance` | 测试 | 内部操作无直接测试 | 归入备份恢复验收，不阻塞 P5 |

---

## 8. 验收清单

- [x] 25 项只读能力均有实现。
- [x] 15 项规划菜单均属于注册能力，且必填参数包含在 inputs 中。
- [x] 所有可规划能力都有前端中文步骤名。
- [x] `query_task_states` 不再宣称按卷过滤。
- [x] 4 类用户可发起修复均有集成测试。
- [x] 助手模型调用复用一次作品连接。
- [ ] 真实模型问答样本（事实 / 知情 / 连续性 / 冲突 / 修复建议）。
- [ ] 负责人确认需求文档第 72 行措辞。
