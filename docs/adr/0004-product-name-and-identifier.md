# 产品名改为 LizzieYzy Next 2，应用标识为 cn.lizzieyzy.desktop

显示名、安装名称和与 Java 版同时安装的部分已由 [ADR 0009](0009-product-name-lizzieyzy-next.md) 取代；应用标识的部分仍然有效。

本程序以后要迁入 LizzieYzy Next 的仓库、接替 Java 版，但用户在一段时间内可能同时安装两者，并且测试版会在迁入之前发出。原名 LizzieYzy Tauri 只说明了技术栈，原标识 `io.github.qiyi71w.lizzieyzy-tauri` 又绑定了当前仓库的账号，因此在发布第一个安装包之前改名：显示名为 **LizzieYzy Next 2**（暂定），应用标识为 `cn.lizzieyzy.desktop`，验收版为 `cn.lizzieyzy.desktop.acceptance`。标识决定配置、数据目录和凭据条目，发布后再改就要迁移用户数据，所以它既不含账号，也不含暂定的名称。

## Considered Options

- **直接叫 LizzieYzy Next**：Java 版在 macOS 上的 app 也叫 *LizzieYzy Next*，拖进「应用程序」会替换掉它，Java app 内自带的引擎路径也会随之失效；在 Windows 的开始菜单和「应用和功能」里也会出现两个同名条目。这样无法同时安装两者，因此没有采用。
- **标识用 `cn.lizzieyzy.next`**：Java 版的钥匙串服务名使用这个前缀，本程序的服务名由标识派生，两者会混在一起，因此没有采用。
- **标识含账号或名称**（如 `com.wimi321.lizzieyzy.next2`、`cn.lizzieyzy.next2`）：仓库所有者或暂定名称以后变化时，标识就得跟着改，因此没有采用。

## Consequences

- 安装后的名称（macOS 的 *LizzieYzy Next 2.app*、Windows 默认安装目录 `%LOCALAPPDATA%\LizzieYzy Next 2`、可执行文件和 deb 命令 `lizzieyzy-next2`、诊断包的默认文件名）都与 Java 版不同，可以同时安装。
- 界面和文档里不带「2」的 LizzieYzy Next 只指 Java 版，例如 **Import settings from LizzieYzy Next**（从 LizzieYzy Next 导入设置）。
- 原标识下没有发布过安装包，所以不迁移旧标识的数据目录。
- 用户看不到的内部名称（crate 名、`LIZZIEYZY_TAURI_*` 环境变量、更新清单文件名、构建镜像名）以及仓库地址暂不改，等名称定稿、迁入目标仓库时再处理。
- 标识中的 `lizzieyzy.cn` 不是项目持有的域名，`cn.lizzieyzy` 前缀沿用 LizzieYzy Next 钥匙串服务名的写法。目前的发行方式（Windows 包不做代码签名，macOS 只做 ad-hoc 签名、不公证，不上架应用商店）都不校验标识的域名归属，因此保留这个标识。如果以后上架 Flathub 或应用商店，要重新评估：Flathub 要求应用 ID 的域名由提交者控制并通过验证，且 ID 不能以 `.desktop` 结尾。到时如果更换标识，已安装用户的配置、数据和凭据需要迁移。
