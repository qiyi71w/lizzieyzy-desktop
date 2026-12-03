# LizzieYzy Tauri

LizzieYzy Tauri is the Tauri 2 + Rust + TypeScript migration of
[LizzieYzy Next](https://github.com/wimi321/lizzieyzy-next), the Java Go (weiqi) review and
analysis program. It keeps LizzieYzy Next's features, defaults, shortcuts and settings, following
reference commit `cb53acc55eda42c6c671b5f668cd3b597456bf07` and the newer release
next-2026-11-19.1. It has its own application identity and data folders, installs next to
LizzieYzy Next, and reads the Java settings only when you import them.

## Migration progress

The LizzieYzy Next feature areas below have been migrated. A Java menu item, toolbar button or
shortcut that is not connected yet stays in its Java place, greyed out, and shows a notice when
used. Where this client behaves differently from LizzieYzy Next is listed in
[Differences from LizzieYzy Next](docs/differences-from-lizzieyzy-next.md).

| Area | Covers | Details |
| --- | --- | --- |
| Records | Opening SGF and GIB files, browsing, editing, saving, exports, clipboard, 存档与读档 | [Records](docs/records.md) |
| Interface | Menus, toolbars, keys, dialogs, function search, settings, appearance, layout modes, panels, the first-use guide | [Interface](docs/interface.md) |
| Analysis | Analysis with local GTP engines, 双引擎模式, automatic quick analysis, 闪电分析, 自动分析, 批量分析, 整盘精析, 问题手, 超级鹰眼, rules | [Analysis](docs/analysis.md) |
| Engines | Engine list and parameters, SSH remote engines, 远程算力 cloud engines, the GTP console, engine and model downloads, 跑谱贡献 | [Engines](docs/engines.md) |
| Games and training | 人机对弈, 引擎对战, AI 陪练 (HumanSL), 棋力评估, AI 解说, 死活题 | [Games and training](docs/play-and-training.md) |
| Online and sync | 野狐, 腾讯 and OGS records, 弈客直播, 野狐 AI 直连, 棋盘同步工具 (Windows), Web 旁观 | [Online records and board sync](docs/online-and-sync.md) |
| Settings and data | Importing LizzieYzy Next settings, data folders, credential storage | [Settings, data and LizzieYzy Next import](docs/settings-and-data.md) |
| Packages | Windows, macOS and Linux packages, in-program update | [Installing](docs/installing.md), [Updates](docs/updates.md) |

Still open:

- No release has been published yet. Release-candidate packages (0.1.0) were built and installed
  on Windows 11, macOS 27 and Ubuntu 24.04 / 26.04; Windows 10, macOS 15, Intel Macs and Ubuntu
  26.04 GNOME are not verified yet. See [Platform verification](docs/platform-status.md).
- In-program updates need packages signed with the project's update key. Current builds have none,
  and 检查更新 says so.
- Parts tried only against local stand-ins, not the live services: 野狐 AI 直连 with an official
  account and client, 弈客 Socket.IO rooms and huanle broadcasts, 自建算力 on an independently
  hosted service, and 智子 VIP 包月 starts and paid orders.
- The Leela Zero / Sai options and the KataGoPda dialog have not been run with those engines.
- macOS client working-set growth and GTK native-open latency are still over the performance budget.

## Documentation

- [Product](PRODUCT.md) and [Design system](DESIGN.md): who the program is for, the interface
  constraints every change keeps, and the visual rules, tokens and components.
- [Installing](docs/installing.md): packages, first start on each system, where data is kept.
- [Updates](docs/updates.md): in-program update and publishing a release.
- [Architecture](docs/architecture.md): source layout, the core and UI contract, saving and edits.
- [Development](docs/development.md): building, tests, generated files, the acceptance channel and
  packaging.

## License

GPL-3.0-only (see `LICENSE.txt`). The images, stone sounds and the winrate font in `ui/public` are
copied unchanged from LizzieYzy Next (GPL-3.0), except the workbench wallpapers and the 日式榧木,
胡桃木 and 云子 themes, which this program generates from CC0 textures; the application icons are
generated from LizzieYzy Next's icon; see `ui/public/assets/SOURCE.txt` and
`ui/public/fonts/SOURCE.txt`. The strength models and the
HumanSL 40 policy configuration in `crates/lizzie-core/resources/strength/` are copied unchanged
from LizzieYzy Next's `src/main/resources/models/strength/` (GPL-3.0). The Web 旁观 viewer page
(`src-tauri/web/index.html`, `board.js`, `board.css`) is copied unchanged from LizzieYzy Next's
`src/main/resources/web/` (GPL-3.0).
