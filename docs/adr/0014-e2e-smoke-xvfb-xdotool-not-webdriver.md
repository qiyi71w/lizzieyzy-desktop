# 端到端 smoke 用 Xvfb＋xdotool＋验收通道驱动，不用 WebDriver

仓库内的端到端 smoke 是一套 TypeScript 测试框架（Node 内置测试运行器）：每个场景在私有 Xvfb 显示上启动一次全新的验收构建，由 openbox 管理窗口，用 xdotool 发出真实的键盘和鼠标输入，经验收通道观察核心视图和页面报告，失败时用 ImageMagick 截取应用窗口。它只在 Linux 上运行，场景只通过一层输入接口操作应用，这层接口是唯一调用 xdotool 的地方。

## 为什么不用 WebDriver

Tauri 的 WebDriver 方案（tauri-driver、WebdriverIO、应用内 WebDriver 插件）在本项目的需要上都有缺口：

- Linux：WebKitWebDriver 的输入在 WebKit 内部合成，不经过窗口系统，也操作不了 GTK 原生文件对话框，而打开、另存为都走原生对话框。WebKitGTK 2.52 的 send keys 有回归（[tauri#15871](https://github.com/tauri-apps/tauri/issues/15871)），多窗口句柄有未关闭的问题（[tauri#7415](https://github.com/tauri-apps/tauri/issues/7415)、[tauri#7550](https://github.com/tauri-apps/tauri/issues/7550)），而本程序有多个子窗口。
- Windows：托管 runner 上 WebView2 150 起的会话创建会超时（[wry#1782](https://github.com/tauri-apps/wry/issues/1782)），CI 上无法使用。
- macOS：需要在应用里加入 WebDriver 插件，或使用付费的第三方方案。

xdotool 的输入经 X 服务器和窗口管理器到达应用，和用户的键鼠一样经过焦点与快捷键处理；GTK 文件对话框也能用同样的方式操作（激活对话框，Ctrl+L 输入路径，回车）。验收通道本来就为私有验收 smoke 提供核心视图和页面报告，端到端 smoke 直接复用。

## 代价

- 只支持 X11：结果是 Linux Xvfb 上源码验收构建的证据，不覆盖 Windows、macOS、GNOME/Wayland 原生桌面、正式安装包和 GPU 引擎，这些仍由各自的原生验收承担。场景经输入接口调用，以后可以增加别的后端，但现在不实现。
- 控件位置要由页面报告给出：场景按控件键点击，页面报告里没有的控件要先在验收构建的报告中补上；正式构建不变。
- 不做像素比较、画面稳定检测或延迟测量，断言只看核心视图和页面报告。
