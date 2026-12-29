<picture>
  <source media="(prefers-color-scheme: dark)" srcset="design/readme/banner-dark.png">
  <img alt="OpenRose：ROSE / ROSESELSA 耳机的开源跨平台客户端" src="design/readme/banner-light.png">
</picture>

# OpenRose

<p>
  <a href="https://github.com/DOHEX/OpenRose/actions/workflows/check.yml"><img alt="check" src="https://github.com/DOHEX/OpenRose/actions/workflows/check.yml/badge.svg"></a>
  <a href="https://github.com/DOHEX/OpenRose/releases"><img alt="release" src="https://img.shields.io/github/v/release/DOHEX/OpenRose?include_prereleases&sort=semver&display_name=tag"></a>
  <a href="https://github.com/DOHEX/OpenRose/releases"><img alt="downloads" src="https://img.shields.io/github/downloads/DOHEX/OpenRose/total"></a>
  <a href="LICENSE"><img alt="license" src="https://img.shields.io/github/license/DOHEX/OpenRose"></a>
  <a href="https://dohex.github.io/OpenRose/"><img alt="website" src="https://img.shields.io/badge/website-dohex.github.io%2FOpenRose-1d7afc"></a>
  <img alt="platforms" src="https://img.shields.io/badge/platform-Android%20%7C%20macOS%20%7C%20Linux%20%7C%20Windows-555">
</p>

OpenRose 是 ROSE / ROSESELSA（弱水时砂）耳机的开源跨平台客户端：

- 常规耳机控制：电量、降噪、EQ、触控、多点连接等。
- 在 HyperOS 上通过 LSPosed 接入系统界面（连接弹窗、超级岛、快捷面板）。
- 自研的跨设备流转，同时支持局域网和跨网络。

官网和文档：<https://dohex.github.io/OpenRose/>

支持 Android、iOS、Windows、macOS 和 Linux。型号表覆盖 RoseLink 3.8.0 和 3.8.6 的 49 个耳机配置，每个型号的设置默认全部可用。目前只有 EarFeel / EarFree i5 做过系统的实机测试，其他型号的协议来自逆向；某项设置没生效时，App 会提示一键报告到 [Issues](https://github.com/DOHEX/OpenRose/issues/new?template=device-problem.yml)，并附上原始报文。

## 下载

安装包在 [Releases](https://github.com/DOHEX/OpenRose/releases)，每个版本的变化见 [`CHANGELOG.md`](CHANGELOG.md)。Windows 包尚未经过实机验证。

## 仓库结构

| 目录 | 内容 |
|---|---|
| `crates/` | Rust 核心：协议编解码、型号表、会话引擎、平台蓝牙后端、流转 |
| `cli/` | 命令行客户端 `openrose` |
| `app/` | NSH 应用（TSX 界面，`app/ext/openrose` 是它的 Rust 模块） |
| `android/` | Android Java 组件库和 LSPosed 模块，打包进 APK |
| `fixtures/` | 网站用的型号目录（由型号表生成） |
| `xtask/` | 代码生成、检查和 Android 打包 |
| `docs/` | 设计方案和实机验证记录 |
| `site/` | 官网和用户文档（Astro + Starlight，见 [`site/`](site/)） |

设计细节见 [`docs/architecture.md`](docs/architecture.md)（协议线值在 [`docs/protocol.md`](docs/protocol.md)，实机记录在 [`docs/hardware-log.md`](docs/hardware-log.md)，架构决策在 [`docs/adr/`](docs/adr/)），界面规范见 [`app/DESIGN.md`](app/DESIGN.md)。

## 开发

需要：

- [rustup](https://rustup.rs)：编译器版本和 targets 由 `rust-toolchain.toml` 固定。
- [mise](https://mise.jdx.dev)：`mise install` 安装 `.mise.toml` 固定版本的 `nsh` CLI、`lefthook` 和 `cog`。
- Android SDK 和 NDK：用于 Android 的 clippy 和打包。默认在 Android Studio 的安装位置查找，也可以设置 `ANDROID_HOME`。

提交前的 rustfmt 检查和注释检查（`cargo xtask comments`）由 `lefthook.yml` 定义，每个克隆启用一次：`lefthook install`（以前设置过 `core.hooksPath` 的话，先运行 `git config --unset core.hooksPath`）。

所有改动都通过 PR 进入 `main`，只用 squash 合并：PR 标题会成为 `main` 上的提交信息，所以标题要写成 [Conventional Commits](https://www.conventionalcommits.org/) 格式（例如 `fix(app): …`），CI 会检查。

常用命令：

```sh
cargo xtask check                   # 格式、clippy、测试，覆盖全部 Rust 和 TSX 代码，提交前运行
cargo run -p openrose-cli -- scan   # 命令行扫描附近的 ROSE 耳机
cargo xtask sandbox                 # 本机直接以演示模式运行（支持 --mobile / --tui）
cargo xtask android --dev --run     # 构建并安装开发版 Android APK（关于页连点 5 次版本号进出演示模式）
cargo xtask android --abi arm64-v8a # 构建正式版 Android APK（不含演示模式）
```

## 许可证

[GPL-3.0-or-later](LICENSE)
