# 2026-12-27 导出路径改造实机验证（桌面 App）

验证对象：P0/P1 整改中的「导出路径改造」——每次导出先弹“选择导出位置”、首次必须确认并保存默认、支持另选文件夹、应用设置显示完整默认路径。

环境：

- macOS，项目 `/Users/mac/Desktop/moheng-App`。
- 重新构建的桌面二进制 `src-tauri/target/debug/ai-novel-production-system`（`--features e2e-webdriver`，含 `tauri-plugin-dialog 2`，`cargo build` Finished in 3m 26s）。
- 前端由运行中的 Vite dev server `http://localhost:1450` 提供。
- 数据：默认数据目录的隔离副本（仅 `/private/tmp/moheng-export-verify-20261227/data`），作品《吞名记》`prj:3541ba690e0fcf106620a176` 有 3 章已提交正文（6,989 字）。副本内 `catalog.db` 的 `project_path` 指向副本路径；原始数据目录未被修改。
- 全程未调用真实模型、无新增费用；`provider-settings.json` 的访问密钥沿用系统凭据存储，未出现在任何证据文件中。

## 一、首次导出 / 每次询问 / 默认位置（PASS）

驱动方式：WebDriver（`webdriverio`）连接真实桌面 App 窗口，真实点击界面元素并回调后端命令。

结果（摘自 `2026-12-27-export-directory-real.json` → `exportFlow`，`status=PASS`）：

1. 进入作品《吞名记》→ 稿件 → 阅读，点击「导出正式成品 TXT」：
   - 首次弹出「选择导出位置」弹窗；
   - 弹窗显示默认完整路径 `/Users/mac/Documents/墨衡导出`；
   - 首次提示“第一次导出需要先确认文件夹；确认后会把这个完整路径保存为默认导出位置，可在「应用设置 → 导出」里查看。”；
   - 弹窗副标题“每次导出都会先确认位置；选中的文件夹会记为默认导出位置。”
2. 点击「导出到默认位置」：
   - 导出完成，页面显示“正式成品已生成：book.txt · 3 章 · 6,989 字”；
   - 成品真实写入 `/Users/mac/Documents/墨衡导出/export-f7f1d433…/book.txt`（21,602 字节，文件存在）；
   - 副本 `provider-settings.json` 写入 `exportDirectory = "/Users/mac/Documents/墨衡导出"`。
3. 第二次点击导出：仍先弹出「选择导出位置」，显示已保存默认路径，提示改为“可以导出到默认位置，也可以另选一个文件夹；另选后会更新默认导出位置。”；点「取消」弹窗关闭且不影响后续；再次导出成功。
4. 应用设置页 `[data-export-directory-path]` 显示保存后的完整路径 `/Users/mac/Documents/墨衡导出`。
5. 作品设置页只显示入口提示“默认导出位置在「应用设置 → 导出」里统一查看和更改。”，不重复渲染路径输入。

截图：

- `2026-12-27-export-destination-modal-first.png`（首次弹窗与默认完整路径）
- `2026-12-27-export-destination-modal-saved.png`（第二次弹窗）

## 二、原生文件夹选择器与自定义路径（PASS）

驱动方式：WebDriver 点击界面按钮打开原生文件夹选择面板，再用 macOS System Events（`osascript`）在真实面板中输入路径并确认。

结果（`exportFlow` 之后的 `pickerFlow`，`status=PASS`）：

1. 应用设置 →「更改默认导出位置…」→ 原生文件夹选择面板打开（截图 `2026-12-27-export-picker-native-dialog.png` 为真实屏幕截图，面板停在新选文件夹）→ 确认后：
   - 设置页显示 `/private/tmp/moheng-export-verify-20261227/custom-export`；
   - 副本 `provider-settings.json` 的 `exportDirectory` 同步保存该路径。
2. 稿件阅读页再次导出：
   - 弹窗显示自选默认路径 `…/custom-export`；
   - 点「选择其他文件夹…」→ 原生面板选 `…/custom-export-2` → 立即保存新默认并导出；
   - 成品真实写入 `…/custom-export-2/export-a9f6030d…/book.txt`（21,602 字节，文件存在）；
   - 副本 `provider-settings.json` 更新为 `…/custom-export-2`。
3. 回到应用设置，`[data-export-directory-path]` 显示更新后的完整路径 `…/custom-export-2`。
4. 关闭并重开 App（`receipt-shot-result.json`，`status=PASS`）：阅读页仍能按保存的自定义目录找到最近导出回执，回执路径为 `…/custom-export-2/export-a9f6030d…/book.txt`（文件存在）。

截图：

- `2026-12-27-export-settings-custom-default.png`（应用设置 → 导出：自定义完整路径）
- `2026-12-27-export-reader-receipt-custom.png`（重开 App 后阅读页回执指向自定义目录）

## 三、范围与遗留

- 验证用桌面二进制与隔离副本均为本轮临时产物，未 commit/push。
- 因 App 进程使用真实 `HOME`，系统默认候选目录解析为 `/Users/mac/Documents/墨衡导出`，验证导出在该目录生成了测试成品（仅《吞名记》隔离副本的 TXT 导出目录）；原始数据目录本身未被修改。该目录是设置页显示的默认导出位置，可按需保留或由负责人自行清理。
- 真实三卷完结验收与真实模型下的跨章人味复测仍按负责人要求后置。

## 四、证据文件 SHA-256

```text
67885a980f77c3fd22ee94b060c1f6f284d57d1fc0880ac0c84d367b897cb83c  2026-12-27-export-directory-real.json
81f5a056feb7b7a9e596557672e618b748def7c3383f44919a5f23b2ccd99cc8  2026-12-27-export-destination-modal-first.png
b3ac8cea123904eee99bdd4be52902c831d1f3f8206706bad4934b252dd531c0  2026-12-27-export-destination-modal-saved.png
79e34fe2c1e99bb278c25d90ffc4254238eed9721de547f900b688de776d9db3  2026-12-27-export-settings-custom-default.png
27800671b4bfadee136812843840d30deb730b5180bbc88aed708c476f9e32f7  2026-12-27-export-reader-receipt-custom.png
3893644623d2bbc9e5fbdeb094aa0c1667296aa84e120eb7cfe93f525e10a011  2026-12-27-export-picker-native-dialog.png
```
