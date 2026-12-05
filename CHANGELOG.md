# 更新记录

格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循 [语义化版本](https://semver.org/lang/zh-CN/)。每一节是对应 GitHub Release 的说明。

## [0.1.0] - 未发布

第一个预览版。实机验证只覆盖 ROSE EarFree / EarFeel i5（固件 125），其他型号的控制都标为"实验性"。

### 各平台状态

| 平台 | 安装包 | 实机验证 |
|---|---|---|
| Android | `OpenRose-0.1.0-android-{arm64,arm32,x86_64}.apk` 按处理器架构分包，`OpenRose-0.1.0-android-universal.apk` 三种架构都包含；不确定选哪个就用 universal | arm64 包在 Xiaomi 14 / HyperOS 4：连接、读写、前台服务通知、快捷面板、流转、LSPosed 增强（超级岛、系统耳机页、融合设备中心） |
| Linux | `OpenRose-0.1.0-linux-{x86_64,arm64}.{AppImage,deb,rpm,tar.gz}`、命令行 `openrose-cli-0.1.0-linux-{x86_64,arm64}.tar.gz` | x86_64 在 CachyOS / BlueZ 5.87–5.88 上验证过读写、流转；arm64 包只做过构建 |
| macOS | `OpenRose-0.1.0-macos-{arm64,x86_64,universal}.zip`（ad-hoc 签名，首次打开要右键选"打开"）、命令行 `openrose-cli-0.1.0-macos-{arm64,x86_64,universal}.tar.gz` | 源码构建版在 Intel MacBook Pro / macOS 15.8 上验证过读写、音频切换、流转；这几个安装包只做过构建 |
| Windows | 安装版 `OpenRose-0.1.0-windows-x86_64-setup.exe`、便携版 `OpenRose-0.1.0-windows-x86_64.zip`、命令行 `openrose-cli-0.1.0-windows-x86_64.zip` | **未经实机验证**：只做过编译和静态检查，蓝牙、音频链路和流转都可能不工作，欢迎反馈 |

iOS 本版不提供安装包。

### 功能

- 常规控制：电量、降噪模式与档位、EQ 预设、游戏模式、多点连接、触控、佩戴检测、提示音等，按型号能力显示。
- 型号表覆盖 RoseLink 3.8.0 / 3.8.6 的 49 个耳机配置。每项能力的验证等级可在"诊断"页查看；i5 的降噪、EQ、游戏模式写入已回读确认。
- Android：连接通知原地更新电量和降噪状态、通知按钮切换降噪、快捷面板、配套设备在场唤醒，以及小米系统的省电策略引导。
- HyperOS + LSPosed（可选）：音频连上时唤醒 OpenRose，超级岛，伪装成小米耳机后接入系统设置耳机页、融合设备中心和小米手环控制。
- 自研流转：扫码配对设备组，在局域网和跨网络之间把耳机切到另一台设备（实测各 20/20 次成功）。
- 诊断：原始报文日志，方便反馈未验证型号的问题。

### 已知问题

- 覆盖安装 APK 后，LSPosed 钩子要重启手机才会生效。
- 除 i5 外，其他型号的写入都没有实机数据，界面标为"实验性"；SPP 通道也还没在支持 SPP 的耳机上实测过。
- i5 同时只接受一个 BLE 控制连接。电脑上已配对的耳机出盒时，电脑的蓝牙可能抢先连上，手机就连不上了。
- 后台保活只处理了小米系统（省电策略引导）；华为、OPPO 等系统的后台管控还没处理。
- Linux 上的桌面通知显示的应用名是 `nsh`。
