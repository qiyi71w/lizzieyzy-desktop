# LizzieYzy Next

LizzieYzy Next 是 [LizzieYzy Next（Java 版）](https://github.com/wimi321/lizzieyzy-next)（围棋复盘与分析程序）
的 Tauri 2 + Rust + TypeScript 迁移版。它保留 LizzieYzy Next（Java 版）的功能、默认值、快捷键和设置，以参考提交
`cb53acc55eda42c6c671b5f668cd3b597456bf07` 及较新的 next-2026-11-19.1 版为准。本程序有独立的应用身份和
数据目录：在 Windows 和 Linux 上可与 LizzieYzy Next（Java 版）并存安装；在 macOS 上两者的 app 同名，
安装本程序会替换 Java 版的 app（连同其中自带的引擎和权重），Java 版的设置和工作数据不受影响。本程序只在你
导入时读取 Java 版的设置。

## 迁移进度

下表中 LizzieYzy Next（Java 版）的功能已经迁移。尚未接通的 Java 菜单项、工具栏按钮或快捷键仍留在 Java 中的位置，
显示为灰色，使用时给出提示。本程序与 LizzieYzy Next（Java 版）行为不同之处列在
[与 LizzieYzy Next（Java 版）的差异](docs/differences-from-lizzieyzy-next.md)。

| 方面 | 包含 | 说明 |
| --- | --- | --- |
| 棋谱 | 打开 SGF 和 GIB 文件、浏览、编辑、保存、导出、剪贴板、存档与读档 | [棋谱](docs/records.md) |
| 界面 | 菜单、工具栏、按键、对话框、功能搜索、设置、外观、布局模式、面板、首次使用向导 | [界面](docs/interface.md) |
| 分析 | 本地 GTP 引擎分析、双引擎模式、自动快速分析、闪电分析、自动分析、批量分析、整盘精析、问题手、超级鹰眼、规则 | [分析](docs/analysis.md) |
| 引擎 | 引擎列表与参数、SSH 远程引擎、远程算力云引擎、GTP 控制台、引擎与模型下载、跑谱贡献 | [引擎](docs/engines.md) |
| 对弈与训练 | 人机对弈、引擎对战、AI 陪练（HumanSL）、棋力评估、AI 解说、死活题 | [对弈与训练](docs/play-and-training.md) |
| 五子棋与 Caro | 五子棋 / Caro 棋谱（有禁手、无禁手、Caro 规则），KataGomo 引擎分析、对弈和引擎对战，和棋率，开局库，智子云五子棋权重 | [引擎：五子棋与 Caro](docs/engines.md#gomoku-and-caro-engines-katagomo)、[对弈与训练](docs/play-and-training.md) |
| 在线与同步 | 野狐、腾讯和 OGS 棋谱，弈客直播，野狐 AI 直连，棋盘同步工具（Windows）与棋盘同步工具(简易版)（macOS、Linux），Web 旁观 | [在线棋谱与棋盘同步](docs/online-and-sync.md) |
| 设置与数据 | 导入 LizzieYzy Next（Java 版）设置、数据目录、凭据存储 | [设置、数据与 LizzieYzy Next（Java 版）导入](docs/settings-and-data.md) |
| 安装包 | Windows、macOS 和 Linux 安装包，程序内更新 | [安装](docs/installing.md)、[更新](docs/updates.md) |

尚未完成：

- 还没有发布正式版本。0.1.0 候选安装包（改名前构建，当时名为 LizzieYzy Tauri）已在 Windows 11、macOS 27 和 Ubuntu 24.04 / 26.04 上构建并安装；
  Windows 10、macOS 15、Intel Mac 和 Ubuntu 26.04 GNOME 尚未验证。见[平台验证](docs/platform-status.md)。
- 程序内更新需要用项目更新密钥签名的安装包。目前的构建没有签名，检查更新会说明这一点。
- 以下部分只对本地替身做过测试，没有连接真实服务：使用官方账号和客户端的野狐 AI 直连，弈客 Socket.IO
  房间和 huanle 直播，独立部署服务上的自建算力，以及智子 VIP 包月的启动和付费订单。
- Leela Zero / Sai 选项和 KataGoPda 对话框尚未用对应引擎运行过。
- 五子棋：智子云算力的服务器目前没有 bigboard 和 caro 权重，选这两种权重启动会失败。
- macOS 客户端工作集增长和 GTK 原生打开延迟仍超出性能预算。

## 文档

`docs/` 下的详细文档为英文。

- [产品定位](PRODUCT.md)和[设计规范](DESIGN.md)：程序面向谁、每次改动都要遵守的界面约束，以及视觉规则、
  设计令牌和组件。
- [安装](docs/installing.md)：安装包、各系统的首次启动、数据存放位置。
- [更新](docs/updates.md)：程序内更新和发布版本。
- [架构](docs/architecture.md)：源码结构、核心与 UI 的契约、保存与编辑。
- [开发](docs/development.md)：构建、测试、生成文件、验收通道和打包。
- [本地化](docs/localization.md)：六种界面语言的统一译名、英文大小写规则和修改界面文案的流程。

## 许可证

GPL-3.0-only（见 `LICENSE.txt`）。`ui/public` 中的图片、落子音效和胜率字体从 LizzieYzy Next（Java 版，GPL-3.0）原样复制，
例外是工作台壁纸以及日式榧木、胡桃木和云子主题，它们由本程序用 CC0 纹理生成；应用图标由 LizzieYzy Next（Java 版）的图标
生成；见 `ui/public/assets/SOURCE.txt` 和 `ui/public/fonts/SOURCE.txt`。`crates/lizzie-core/resources/strength/`
中的棋力模型和 HumanSL 40 策略配置从 LizzieYzy Next（Java 版）的 `src/main/resources/models/strength/`（GPL-3.0）原样
复制。Web 旁观页面（`src-tauri/web/index.html`、`board.js`、`board.css`）从 LizzieYzy Next（Java 版）的
`src/main/resources/web/`（GPL-3.0）原样复制。
