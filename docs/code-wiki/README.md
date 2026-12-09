# 墨衡（Moheng）Code Wiki

> 本 Wiki 面向开发者，说明墨衡 AI 小说生产系统的整体架构、模块职责、关键类/函数、依赖关系与运行方式。
> 文档基于仓库当前源码事实整理，基线日期：2026-12-02。

---

## 1. 项目是什么

墨衡是一套**桌面端长篇小说生产系统**：

- 前端：Vue 3 + TypeScript + Pinia + Vue Router，构建工具 Vite。
- 桌面壳：Tauri 2（Rust）。
- 本地权威存储：SQLite（`libsql-rusqlite`），每部作品独立数据库。
- 模型接入：OpenAI 兼容接口，密钥保存在操作系统凭据存储。
- 核心能力：市场/方向 → 开篇三章 → 模拟签约 → 全书/卷路线 → 滚动章节生产 → 审读/导出 → 长篇健康 → 完结。

产品名「墨衡」，前端包名 `ai-novel-production-system-ui`，Rust crate 名 `ai-novel-production-system-core`。

---

## 2. 十条关键事实

| # | 事实 | 依据 |
|---|---|---|
| 1 | 前端只做投影与交互，不持有叙事权威 | [架构 Amendment §38A](../architecture/Narrative_Runtime_Architecture_Amendment_R1_FROZEN.md) |
| 2 | 所有正式写入必须经 `CommitBundle V2` + `FinalGate` 原子提交 | [commit/mod.rs](../../src-tauri/src/commit/mod.rs) |
| 3 | SQL 只允许出现在 `catalog/`、`commit/`、`project_db/`、`repositories/` | [架构 Amendment §19](../architecture/Narrative_Runtime_Architecture_Amendment_R1_FROZEN.md) |
| 4 | TS/Rust 共享合同由 JSON Schema 生成，禁止两侧手写同名 DTO | [contracts/README.md](../../contracts/README.md) |
| 5 | 每部作品独立 `project.db`，全局作品索引在 `catalog.db` | [project_db/paths.rs](../../src-tauri/src/project_db/paths.rs) |
| 6 | 生产按 `PLAN → RENDER → AUDIT → COMMIT` 四阶段执行 | [production.rs](../../src-tauri/src/production.rs) |
| 7 | 规划是“当前章可执行 + 未来 3–8 章软预览”，不预写全书章纲 | [ADR-026](../adr/ADR-026-goal-constrained-rolling-planning.md) |
| 8 | Continuity Thread 是可重建投影，不是第二套数据库权威 | [ADR-027](../adr/ADR-027-continuity-thread-is-a-projection.md) |
| 9 | 计划是否过期由“相关状态摘要 digest”判定，而非 revision 变化 | [ADR-029](../adr/ADR-029-relevant-state-digest-determines-plan-staleness.md) |
| 10 | 浏览器 Demo 与正式生产严格分流，正式运行缺失 Tauri 时失败关闭 | [runtimePort.ts](../../src/app/providers/runtimePort.ts) |

---

## 3. 文档索引

| 文档 | 内容 | 适合谁 |
|---|---|---|
| [01-架构总览](./01-架构总览.md) | 分层、运行时拓扑、核心数据流、Authority/Projection、部署形态 | 所有人先读 |
| [02-前端与UI层](./02-前端与UI层.md) | 入口、路由、页面、Pinia Store、FrontendPort、演示端口、表现层 | 前端开发 |
| [03-Rust内核与命令层](./03-Rust内核与命令层.md) | Tauri 入口、KernelState、IPC 命令族、ProjectManager、CommitService、Repositories | 后端开发 |
| [04-叙事运行时与生产流水线](./04-叙事运行时与生产流水线.md) | 规划、上下文编译器、连续性、章节生产、Gates、修复/变更/健康/完结 | 业务与算法开发 |
| [05-数据模型与合同体系](./05-数据模型与合同体系.md) | JSON Schema、代码生成、CommitBundle、SQLite 表族、迁移历史 | 数据/合同维护 |
| [06-开发与运行指南](./06-开发与运行指南.md) | 环境、安装、开发、构建、测试、校验、环境变量、排障 | 所有开发者 |
| [07-模块索引与依赖规则](./07-模块索引与依赖规则.md) | 文件级职责表、依赖矩阵、关键符号索引、术语表 | 查阅与 Code Review |
| [CODE_MAP（质量与排查）](../development/CODE_MAP.md) | 一章控制链、写手输入、提示词地图、闸门分级、质量口径、已知架构缺口、排查顺序 | 每次排查与改动前先读 |

---

## 4. 目录速查

```text
moheng-App/
├── src/                       Vue 前端
│   ├── app/                   路由与组合根（runtimePort）
│   ├── application/           FrontendPort 合同与 DTO
│   ├── infrastructure/        Tauri / Browser Demo 适配器
│   ├── ui/                    页面、组件、Store、表现层、流程
│   ├── production/            Skills 运行时元数据
│   ├── generated/contracts/   自动生成的 TS 合同
│   ├── domain/ services/      预留给领域/服务层（当前为空骨架）
│   └── main.ts App.vue
├── src-tauri/                 Rust / Tauri 后端
│   ├── src/commands.rs        全部 IPC 查询与命令分发
│   ├── src/project_db/        catalog + project.db 生命周期
│   ├── src/commit/            CommitBundle V2 / FinalGate
│   ├── src/repositories/      SQL 持久化唯一所有者
│   ├── src/narrative/         叙事运行时/上下文编译器
│   ├── src/planning.rs        确定性规划权威
│   ├── src/production.rs      章节生产组合根
│   ├── migrations/            0001–0019 SQLite 迁移
│   └── src/generated/contracts/ 自动生成的 Rust 合同
├── contracts/                 跨语言合同唯一真源
├── creative-skills/           v1.2.0（运行时包）/ v2.0.0（内嵌技能）
├── docs/                      架构、ADR、开发设计文档
├── scripts/                   合同生成、架构校验、验收证据脚本
└── tests/                     Node test / Vitest / E2E / 认证测试
```

---

## 5. 30 秒启动

```bash
# 前端依赖
npm ci

# 纯浏览器演示（不接真实数据库）
VITE_BROWSER_DEMO=true npm run dev

# 桌面开发（推荐；Tauri CLI 版本与 CI 一致）
npx --yes @tauri-apps/cli@2.10.1 dev

# 基础校验
npm run typecheck && npm run verify && npm test
cargo check --manifest-path src-tauri/Cargo.toml
```

完整说明见 [06-开发与运行指南](./06-开发与运行指南.md)。

---

## 6. 阅读路径建议

- **第一次接触项目**：01 → 02 → 03 → 04。
- **只改前端页面**：02 → 07（依赖规则）→ 05（DTO/查询）。
- **只改业务规则**：04 → 03（Commit/Repository 边界）→ 05。
- **排查生产失败**：06（测试与校验）→ 04（Gates 与错误码）→ 03（命令与回执）。
- **维护合同/Schema**：05 → 06（codegen 与 drift check）。

---

## 7. 文档维护约定

- 代码变更导致模块职责、命令、表结构或运行方式变化时，同步更新对应 Wiki 页面。
- 本 Wiki 属于长期维护文档，保留在 `docs/code-wiki/`；交付报告、临时证据与压缩包不得写入项目目录。
- 引用源码时优先使用仓库内相对链接，便于在 IDE 与代码托管平台中跳转。
