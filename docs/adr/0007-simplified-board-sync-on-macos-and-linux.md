# macOS 与 Linux 恢复棋盘同步工具(简易版)，随包附带 Java 运行时

本程序按固定的 Java 版迁移，而 Java 维护线在 2026-06 删除了「棋盘同步工具(简易版)」，只留下 Windows 专用的原生棋盘同步工具，于是 macOS 与 Linux 没有任何棋盘同步手段。本产品在 macOS 与 Linux 上恢复删除前（`wimi321/lizzieyzy-next` `f718484e95d803247ea9a15b14e36de83595fa66`）的简易版：运行作者发布的同一个 jar（`yzyray/lizzieyzy` 提交 `fe0971259a20ea6ca52598f724297fd1c928a090` 中的 `readboard-1.6.2-shaded.jar`，源码 `yzyray/readboard_Boofcv`），由安装包附带的、用 jlink 为它裁剪的 Temurin 运行时启动；Windows 仍只提供原生工具。每个平台只有一种棋盘同步程序，核心按外壳声明的种类决定入口和启动方式，两种工具共用同一份协议解析和同步会话。

这是有意超出固定 Java 版范围的恢复：固定 Java 版不含简易版，其余棋盘同步行为仍以固定 Java 版为准。

## Considered Options

- **在本产品里重写识别**：用 Rust 或 WebView 自行实现截屏、棋盘识别和点击。实现量大，且会和原生工具、简易版形成第三套识别实现，结果各自分叉，因此没有采用。
- **等待原生棋盘同步工具跨平台**：原生工具何时、是否支持 macOS 与 Linux 尚未确定，这期间两个平台没有同步手段，因此没有采用。
- **使用系统里安装的 Java**：用户需要自行安装合适版本的 Java，版本和 `JAVA_HOME` 也不受控制，因此没有采用；首次使用时下载运行时同样没有采用。
- **在 Windows 上同时提供两个入口**：两个相近的入口容易选错，这也是 Java 维护线删除简易版的理由，因此 Windows 只保留原生工具。

## Consequences

- 许可：jar 由版权人在 GPL-3.0 仓库中分发，源码公开；本程序据此按 GPL-3.0 再分发，不修改、不重新编译 jar。安装包内的 `readboard_java/` 附来源说明、jar 内第三方库的许可证和运行时自带的 `legal/`。
- 打包：macOS 与 Linux 安装包因附带运行时变大；运行时和 jar 随应用内更新一并替换，不另设更新通道。固定输入（jar、帮助文档、Temurin 归档）按大小和 SHA-256 校验。
- 简易版不接收原生工具的日志契约参数，核心不向它询问版本、不声明托管更新；它不发浮动棋盘，也没有一键平台同步和后台模式。
- 工具自己的设置写在用户数据目录的 `readboard_java/`，升级后保留。
- 运行时用 Temurin 25；在 Linux 的 Wayland 会话中（`XDG_SESSION_TYPE` 为 `wayland`，或 `WAYLAND_DISPLAY` 非空），启动命令比 Java 版多一个 JVM 参数 `-Dawt.robot.screenshotMethod=dbusRemoteDesktop`：在 Ubuntu 24.04 GNOME 46 的 Wayland 会话里，按 Java 版参数启动时工具能截取原生 Wayland 窗口，但双向同步的点击只能落到 XWayland 窗口；Temurin 25 加这个参数后经桌面的远程桌面授权，点击能落到 Wayland 窗口。X11 会话与 macOS 的参数与 Java 版相同（该参数在 GNOME X11 会话里也会触发远程桌面授权，因此不加），jar 不变。
