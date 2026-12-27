# 2026-12-24 两项修复运行时证明

证明对象：

1. **P4-07 前端映射与工程字段收口**
2. **LATER-01（P8）导演模式 / 全自动模式真实化**

环境：macOS，项目 `/Users/mac/Desktop/moheng-App`；本轮未调用真实模型，无新增费用。证明全部来自可执行测试与运行时输出，不使用口头描述。

## 一、导演 / 全自动模式（LATER-01 / P8）

### 1. 模式落库 + 真实返回

执行：

```bash
cargo test --manifest-path src-tauri/Cargo.toml --test b11_project_entry \
  creation_mode_is_persisted_and_reported_by_project_projections -- --nocapture
```

运行时输出：

```text
[PROOF] AUTO persisted project_settings.mode="AUTO"
[PROOF] AUTO overview.mode="AUTO"
[PROOF] AUTO library.mode="AUTO" DIRECTOR library.mode="DIRECTOR"
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 34 filtered out; finished in 0.99s
```

证明点：

- 真实执行 `project_create_from_idea` 后，SQLite 既有 `project_settings` 表实际写入 `mode="AUTO"`；
- `query_project_overview_impl` 返回 `mode=AUTO`；
- `query_project_library_impl` 返回 AUTO 作品 `mode=AUTO`、DIRECTOR 作品 `mode=DIRECTOR`；
- 创建默认/未知模式作品的断言在测试中断言回退为 `DIRECTOR`。

### 2. 全自动模式自动确认常规提醒（后端实时决策对象）

执行：

```bash
cargo test --manifest-path src-tauri/Cargo.toml --lib \
  auto_mode_acknowledges_only_routine_audit_reminders -- --nocapture
```

运行时输出：

```text
[PROOF] DIRECTOR decisions=[{"decisionId":"d1","decisionType":"AUDIT_REMINDER","outcome":"OPEN","payloadJson":{"title":"有 1 条内容需要留意"}},{"decisionId":"d2","decisionType":"UNKNOWN_REMOTE_OUTCOME","outcome":"OPEN","payloadJson":{}},{"decisionId":"d3","decisionType":"AUDIT_REMINDER","outcome":"ACKNOWLEDGED","payloadJson":{}}]
[PROOF] AUTO decisions=[{"decisionId":"d1","decisionType":"AUDIT_REMINDER","outcome":"ACKNOWLEDGED","payloadJson":{"acknowledgedBy":"AUTO_MODE","autoAcknowledged":true,"title":"有 1 条内容需要留意"}},{"decisionId":"d2","decisionType":"UNKNOWN_REMOTE_OUTCOME","outcome":"OPEN","payloadJson":{}},{"decisionId":"d3","decisionType":"AUDIT_REMINDER","outcome":"ACKNOWLEDGED","payloadJson":{}}]
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 690 filtered out; finished in 0.00s
```

证明点：

- DIRECTOR 下 `AUDIT_REMINDER` 保持 `OPEN`；
- AUTO 下 `AUDIT_REMINDER` 被置为 `ACKNOWLEDGED`，并在 payload 写出 `autoAcknowledged=true`、`acknowledgedBy=AUTO_MODE`；
- `UNKNOWN_REMOTE_OUTCOME` 在 AUTO 下仍保持 `OPEN`，没有被错误自动化。

### 3. 页面真实挂载行为差异

执行：

```bash
npx vitest run tests/store/later01-mode-and-mapping-runtime.test.ts --reporter=verbose
```

实际通过：

- `runtime: AUTO mode pre-selects the recommended story direction while DIRECTOR waits`
  - AUTO：真实渲染出“全自动模式已采用系统推荐的故事方向”“当前选择：推荐方向”，确认按钮可用；
  - DIRECTOR：无提示横幅，显示“当前选择：尚未选择”，确认按钮禁用。
- `runtime: ProjectLibrary shows real mode labels for AUTO and DIRECTOR projects`
  - 作品卡片真实渲染“全自动 / 导演模式”，标签文本不含 `AUTO`/`DIRECTOR`。

## 二、前端映射与工程字段收口（P4-07）

### 1. 页面真实挂载断言

执行：

```bash
npx vitest run tests/store/later01-mode-and-mapping-runtime.test.ts tests/store/product-ux-presentation.test.ts --reporter=verbose
```

结果：**2 个文件、23 项测试全部通过**，其中运行时挂载断言覆盖：

- `WorkMemory`：加载失败错误 `B08_PRIOR_COPY_SPAN payloadJson` 渲染后不含 `B08_PRIOR_COPY_SPAN` / `payloadJson` / `Error`；记忆原文/写法提醒/写作要求/事件经过中的 `payloadJson`、`projectRevision`、`B08_PRIOR_COPY_SPAN` 均不直接出现在 DOM。
- `DecisionInbox`：分类 `BookPlan` 渲染为“全书规划”，DOM 不含 `BookPlan`；标题、摘要、建议、影响说明中的工程字段名与错误码不再直出。
- `ProjectLibrary`：模式走中文映射。
- 展示语义单测：`treats camelCase field names and backend codes as internal tokens while mapping known codes to Chinese` 通过。

### 2. 证明过程中发现并补修的遗漏（非口头声明）

第一次运行上述运行时挂载测试时，`WorkMemory` 断言失败：证明 `sanitizeProductText` 当时没有覆盖 `payloadJson` 这类 camelCase 字段名，也没有覆盖 `B08_PRIOR_COPY_SPAN` 这类错误码形式。随后修复 [productLanguage.ts](../../../src/ui/presentation/productLanguage.ts)：

- 新增大小写敏感的 `camelCaseFieldPattern`，拦截 `payloadJson`、`projectRevision` 等字段名；
- `internalProductTokenPattern` 补充 `[BP]\d{2}_[A-Z0-9_]+` 错误码形式；
- 补回归测试后重新运行，23 项测试全部通过。

对应的静态扫描门禁也通过：

```text
npm run verify:product-ux
Node: tests 49 / pass 49 / fail 0
Vitest: Tests 40 passed (40)
```

## 三、完整离线门禁结果

| 检查 | 结果 |
| --- | --- |
| `npm run typecheck` | 通过（exit 0） |
| `npm test` Node | 406 项：405 通过 / 1 跳过 / 0 失败 |
| `npm test` Vitest | 63 文件 / 367 项全部通过 |
| `npm run verify` | 通过（88 源文件 / 80 模块边界） |
| `npm run verify:product-ux` | 通过（Node 49 项 + Vitest 40 项） |
| `cargo test --lib` | 691 项通过 |
| `cargo test --test b11_project_entry` | 35 项通过 |

## 四、被证明文件的 SHA-256

```text
49379806e15dd28825190a5016669eaa6a9f0388325e6e77a305e932fe5877ba  src/ui/presentation/productLanguage.ts
0627a798f55303f7ee383f0bde86848231b4217fc7a3367cf366179b93e05f6b  tests/store/later01-mode-and-mapping-runtime.test.ts
baa6c2a7dcefbdc18883af754f6c9169784bfdec164998cbb3c80d1893b7ca9b  tests/store/product-ux-presentation.test.ts
ce372956a1011c54847c0fbb9de7b812f4c535595a26a1c59e6109ad9498c166  src-tauri/tests/b11_project_entry.rs
732eebc04c515d7e5398095307e11d9dd2ab1ceb6b51a11c915301ef8b97704c  src-tauri/src/production.rs
38c1b99fea837aae9e7b8ec1736c24120d69856927881db57ac0bb22295b377e  src-tauri/src/project_db/mod.rs
27865c7fa5c62dabb1eb60e1a0163b2750b5fe246d2f7702f96121c966e81623  src-tauri/src/commands.rs
9fa32c1352e6a99920f242499e5694068aa91d9e5c734bac2fddf849ffefda45  src-tauri/src/repositories/provider.rs
187d180638210edc7c9d1908d54cb2072526c89fb142daba311be39f93a190c0  src/ui/pages/PitchReview.vue
366585a1062928a71fb49a450a6e8ed86155ae816cb1b44dd9636e85cc0162e7  src/ui/pages/WorkMemory.vue
f4124500636c06241ebfae5cc90940db75c4ba1c20bb0129be053753050cb0bb  src/ui/pages/DecisionInbox.vue
7f62c334fb1fc6a3ea2b3fac7992fd0d35737e45424998a4bf99a02394cfb80f  src/ui/pages/ProjectLibrary.vue
```

## 结论

两项修复均有可重复执行的运行时证据：模式落库/投影/自动行为通过真实 Rust 命令层与数据库断言；前端页面通过真实 Vue 组件挂载后的 DOM 断言；所有离线门禁通过。未调用真实模型，P1-05 完结真实验收仍按负责人指示暂缓，P2-01 待打包。
