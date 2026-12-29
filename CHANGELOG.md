# Changelog

## [v1.0.4] - 2026-12-29

### 变更

- 版本号对齐发送端 `opendisplay-win` v1.0.4，发布首个优化后的 `--release` 构建（LTO thin + strip，体积显著缩小）。
- 补齐 `README.md`、`CHANGELOG.md` 与 `LICENSE`（GPL-3.0）。
- 配套 `install_start_menu.py` 改进：优先使用安装目录下的 GUI 可执行文件，开始菜单快捷方式指向正式安装目录。

## [v1.0.3] - 2026-12-29

### 新增

- 应用图标：`assets/icon-64.rgba` 与 `app.ico` 内嵌到 exe（`build.rs` 调用 `rc.exe` 嵌入图标和 VERSIONINFO）、无边框窗口任务栏/Alt-Tab 图标及系统托盘。
- 设备卡片新增发送端未运行识别：`processes_known` 状态避免把历史日志误判为正在连接；显示「发送端未运行」徽标并提供「启动并连接」按钮。
- 克隆提示卡新增「解克隆放右侧」一键按钮。

### 修复

- 修复右下角 toast 通知在 `Area` 内误用 `Layout::bottom_up` 撑满整窗高度的问题，改为紧凑 `top_down` 布局并固定在状态栏上方右对齐。
- 修复侧栏/状态栏布局、手绘窗口控制图标、模态背景不透明，以及一次性命令日志读取可靠性问题（`ODW_NO_CONSOLE=1`）。
