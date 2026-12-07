# 产品名定为 LizzieYzy Next，版本号沿用 Java 版的日期格式

本程序接替 Java 版 LizzieYzy Next，是它的升级，因此显示名定为 **LizzieYzy Next**，与 Java 版相同，不再带「2」；应用标识仍为 `cn.lizzieyzy.desktop`（[ADR 0004](0004-product-name-and-identifier.md)），设置和数据与 Java 版分开。版本号沿用 Java 版的 `next-YYYY-MM-DD.N`，让用户按日期就能看出新旧；程序内部和安装包使用由它换算的 SemVer `YYMM.D.N`（例如 `next-2026-12-20.1` 为 `2612.20.1`），与 Java 版 macOS 包的版本写法相同，满足更新器的 SemVer 要求和 Windows 版本号每段不超过 65535 的限制。

## Considered Options

- **继续叫 LizzieYzy Next 2**：两个名字指同一条产品线，等 Java 版停止维护后仍要改名；那时已有带自动更新的安装，Windows 安装目录和开始菜单、macOS 的 app 名、deb 包名都要迁移，因此没有采用。
- **版本号用 `0.x`／`1.0.0`**：用户会把它读成比 Java 版的日期版本更旧，因此没有采用。
- **内部版本用 `YYYY.(月×100+日).N`**：同样可行，但与 Java 版已有的写法不同，因此没有采用。
- **发布 tag 与 Java 版同为 `next-…`**：本程序要在 Java 版的仓库发布，同名 tag 会与 Java 版的版本争用，Java 版的发布工作流也只接受 `next-…`，因此没有采用。

## Consequences

- 发布 tag 为 `tauri-next-YYYY-MM-DD.N`，界面和发布标题显示 `next-YYYY-MM-DD.N`；发布工作流随之改为由这种 tag 触发，并核对它与程序版本一致。
- 可执行文件和 deb 命令为 `lizzieyzy-next`；deb 包名随之改变，`0.1.0` 的 `lizzieyzy-next2` 包需要用户自行卸载。`0.1.0` 的设置和数据使用同一标识，新版直接沿用；卸载 `LizzieYzy Next 2` 时不能勾选删除应用数据，否则会删掉新版共用的数据。
- macOS 的 *LizzieYzy Next.app* 与 Java 版同名，拖入「应用程序」即替换 Java 版，Java app 内自带的引擎和权重随之消失；导入设置时把这些引擎标为缺失，并引导使用本程序的引擎包。Windows 和 Linux 的安装位置与 Java 版不同，仍可同时安装。
- 界面和文档称 Java 版为 **LizzieYzy Next (Java)**（LizzieYzy Next（Java 版）），例如 **Import settings from LizzieYzy Next (Java)**；不加限定的 LizzieYzy Next 指本程序。
- Java 版在检查更新的结果中、以及每个版本首次启动时介绍本程序并给出下载页链接，由用户另行安装；这项改动在 Java 版的仓库实施，从本程序第一个带更新公钥的正式版发布后开始。
- 本决定取代 ADR 0004 中关于显示名、安装名称和与 Java 版同时安装的部分；应用标识及其域名归属的说明仍然有效。
