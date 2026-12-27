# 项目协作入口与代码地图优先级

本文件是进入本仓库工作的首读提示。**任何代码审查、修复、功能开发或验收，动手前必须优先使用代码地图定位，不许凭记忆猜文件；改动后必须同步维护地图，不得把地图丢在一边。**

## 优先使用的代码地图

1. **总入口**：`docs/development/CODE_MAP.md`
   - 先按“症状 → 文件 → 函数/符号”定位，再看生产阶段、模型能力、命令、错误码、数据表与变更记录。
2. **详细地图**：`docs/development/CODE_MAP_DETAILED.md`
   - 查具体文件职责、调用关系、31 个模型能力与输入白名单、提示词/输出合同、前端页面与表单、排障树。
3. **数据表地图**：`docs/development/TABLE_MAP.md`
   - 查 107 张表的作用、读写归属、死表/半接表与 FROZEN/WRITE 归属；涉及 SQL 或表结构先查此表。
4. **任务与计划**：`docs/development/REPAIR_PLAN.md`、`docs/development/REQUIREMENTS_TASK_PROGRESS.md`、`docs/development/PROJECT_PROGRESS.md`
   - 先核对任务编号、需求状态、已有验收证据和阻塞条件，再决定下一步。

## 必读约束

- `AGENTS.md` 的四份改动前必读文档：需求文档、架构文档、`CODE_MAP.md`、`TABLE_MAP.md`。
- 需求：`docs/development/PRODUCT_REQUIREMENTS_CURRENT.md`
- 架构权威：`docs/architecture/Narrative_Runtime_Architecture_Amendment_R1_FROZEN.md`
- 涉及生产/闸门/提示词/记忆/健康/规划时，继续读 `PRODUCTION_RULES.md`、`WORK_MEMORY_DESIGN.md`、`B13_HEALTH_POLICY_R1.md` 等。

## 工作流程

1. 先读上述地图与需求/架构，按地图定位文件与符号，再读相关源码。
2. 修改前登记/核对 `REPAIR_PLAN.md` 与需求进度表；不调用真实模型默认测试，真模费用按负责人指示执行。
3. 修改后同步更新：
   - `CODE_MAP.md`（批次/变更记录，阶段、命令、能力、错误码头）
   - `CODE_MAP_DETAILED.md`（文件表、调用关系、能力输入白名单、前端页面/表单）
   - `TABLE_MAP.md`（新增/删除/冻结表或读写归属变化）
   - `PRODUCT_REQUIREMENTS_CURRENT.md`、`PROJECT_PROGRESS.md`、`REPAIR_PLAN.md`、`REQUIREMENTS_TASK_PROGRESS.md`（行为/验收/状态变化）
4. 跑对应类型检查、测试、架构/模块边界验证，诚实区分离线通过、真实模型通过、未运行与阻塞。

**禁止事项**：做完后不更新代码地图；新增/删除文件、命令、阶段、能力、错误码、表读写点后不同步地图；代码与地图冲突时绕过地图直接改代码。
