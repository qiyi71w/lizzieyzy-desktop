# 更新清单读取多个来源取最新，引擎包可从镜像下载

下载源偏好、R2 镜像范围和更新清单选择规则由 [ADR 0013](0013-download-sources-and-signed-manifests.md) 取代。以下保留原决定及其背景。

程序内置的更新地址写进每个已安装的副本，以后很难更改；本程序又要迁入 Java 版的仓库 `wimi321/lizzieyzy-next`，而那里的 `releases/latest` 和 `channel-beta` 属于 Java 版。因此更新清单从固定的指针 release 读取：**Official** 读 `tauri-stable`，**Test** 读 `tauri-beta`。程序读取 `wimi321/lizzieyzy-next` 和 `qiyi71w/lizzieyzy-desktop` 两个仓库的同名 release，取其中版本最新的一份，所以某一边的指针暂时没有更新时，用户也能看到新版本，迁入后也不需要发过渡版本。清单列出的每个包都带签名，签名绑定包的版本，下载后和安装前都要验证，多一个来源不会让未签名或冒充新版本的包被安装。在国内访问 GitHub 常常很慢，所以引擎包的清单每项可以有多个下载地址，并允许用户填写 GitHub 下载加速地址。

## Considered Options

- **沿用 `qiyi71w/lizzieyzy-desktop` 的 `releases/latest`**：迁仓库时要发一个改地址的过渡版本，`qiyi71w/lizzieyzy-desktop` 也必须一直保留，因此没有采用。
- **只从 GitHub 下载**：国内用户下载引擎包常常超时，因此没有采用。
- **用另开的 Cloudflare 账号做镜像**：需要先买一个域名，有年费，因此没有采用。

## Consequences

- 本程序在 Java 版仓库发布的 release 不设为 latest，以免改变 Java 版从 GitHub 读取的更新。
- 项目现有的 Cloudflare R2（`download.goagent.top`）在 `tauri/` 前缀下作为更新清单和引擎包的另一个来源，这需要项目所有者同意；同意之前只使用 GitHub。下载引擎包时，**Update source** 选 **Official site** 先试 R2，选 GitHub 先试 GitHub。权重和 NVIDIA 运行库不放进镜像：权重在国内可以正常下载，NVIDIA 运行库有自己的国内站点。
- 镜像地址由文件的 SHA-256 和文件名决定（`tauri/engines/<sha256>/<文件名>`），下载后仍按清单校验，所以镜像不改变安全性。`main` 上的引擎清单一变，CI 就把缺少的包同步到镜像；`main` 的清单和当前正式版、测试版的清单都不再引用的包才会删除。发布前检查镜像是否齐全。
- 网络设置中可以填写 GitHub 下载加速地址，用于引擎包和程序更新，程序不内置任何默认值。
- 连接失败、超时、下载停滞或 HTTP 错误时换下一个地址，从已下载的部分续传；校验失败则删除部分文件，换下一个地址重新下载。
- KataGo 发布新版本后，每周运行的工作流为 Windows 和 Linux 的官方包计算大小和摘要，开一个草稿 PR；各后端通过版本检查后再合并，macOS 的 Metal 包另行构建。
