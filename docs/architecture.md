# OpenRose 架构

OpenRose 是 ROSE / ROSESELSA（弱水时砂）耳机的开源跨平台客户端：常规耳机控制（电量、降噪、EQ 等），HyperOS 上经 LSPosed 接入系统界面，以及自研的跨设备流转。

本文记录架构、不变量和各平台机制。相关文档：

- `protocol.md`：型号表和四个协议族的线值。
- `hardware-log.md`：实机测试与逆向结论（设备、固件、日期、结果）。
- `adr/`：架构决策及其理由。
- `research/`：选型调研。
- `app/DESIGN.md`：界面、文案与动效。

协议资料来自研究仓库 `~/Projects/rose_reverse`（`docs/`、`docs/models/`、`docs/families/`、`analysis/`，以及 RoseLink 3.8.0 / 3.8.6 / 3.8.7 的注册清单）。标 **[待验证]** 的内容需要实机或逆向确认，确认后改写原文，并把证据记进 `hardware-log.md`。

## 1. 目标与边界

| 维度 | 决定 |
|---|---|
| 型号 | RoseLink 3.8.7 的 51 个耳机配置，生成 54 条 spec（`protocol.md` 1 节），含仅 3.8.0 有的 Magician。AURAMIC 麦克风和 USB Audio 设备不在范围内 |
| 平台 | Android、iOS、Windows、macOS、Linux |
| 控制通道 | BLE GATT 和经典 SPP；配置允许 SPP 的型号在本机连着耳机音频时先走 SPP，否则先走 GATT，另一个作备选（`adr/0011-spp-first-with-audio.md`） |
| 实机覆盖 | EarFeel / EarFree i5（ZT，`Zt229Sender`）全面实测；SportFeel 有用户报告的实机日志；其余型号按用户报告修复（`adr/0003-live-by-default.md`） |
| Android 增强 | HyperOS 4 + root + LSPosed；LSPosed 模块和应用打在同一个 APK 里 |
| 流转 | 自研，局域网和跨网络都支持 |
| UI | NSH（Native Shell）mixed 模式（`adr/0001-nsh-shell.md`） |

## 2. 总体架构

```mermaid
flowchart TB
  subgraph Core["Rust 核心（所有平台共用）"]
    PRO[rose-proto<br/>型号表 + F8 / ZT / RSC / RSCv2 编解码]
    SES[rose-session<br/>会话核心、发送队列、补查、写入确认]
    HO[rose-handoff<br/>iroh、配对、名册、流转]
    SES --> PRO
    HO --> SES
  end
  PLAT[rose-platform<br/>Platform：扫描、控制通道、音频链路]
  PLAT --> SES
  subgraph Shell["外壳"]
    DESK[NSH mixed<br/>macOS / Windows / Linux / iOS]
    AND[Android：nsh package APK<br/>NSH + nshm + Java 组件 aar]
  end
  DESK --> Core
  DESK --> PLAT
  AND --> Core
  AND --> PLAT
```

箭头从依赖方指向被依赖方。rose-handoff 不依赖 rose-platform：流转经 app 的 `HubAudio`（7.5）使用 `Platform`。

不变量：

1. 业务逻辑全部在 Rust 里。平台层只实现 `rose-platform` 的私有后端；UI 只显示状态和发送语义命令，外壳可以整体替换。
2. **同一副耳机在同一时刻只有一个控制连接**，由该设备上的 OpenRose 会话持有。Hook、通知、快捷面板、主界面都经它读写耳机。
3. 控制通道与经典音频链路互不牵连（`adr/0008-control-link-without-audio.md`）。

### 2.1 仓库结构

```text
crates/
  rose-proto/        纯编解码，不做 IO；按协议族分模块；models 为 xtask 生成并入库的型号表；sim feature 为模拟耳机
  rose-session/      会话引擎：会话核心、tokio 驱动、Mac
  rose-handoff/      流转：身份、配对、名册、iroh 适配器、流转节点
  rose-platform/     Platform：Linux / Android / macOS / Windows 后端与 fake 后端
app/                 NSH TSX 界面（DESIGN.md、sandbox/Sandbox.tsx）
  ext/openrose/      nshm：hub、流转接线；Android 上同时提供 JNI 入口
cli/                 命令行客户端 openrose：scan、read、set、audio
android/rose-host/   Java 组件库（aar）：前台服务、快捷面板、CompanionDeviceService、BLE GATT、LSPosed 模块
fixtures/            网站用的型号目录 models.toml（由型号表生成）
xtask/               型号表代码生成、check、Android 构建、注释计数
site/                网站（Astro + Starlight）
```

网站的 `global.css` 同时给文档（Starlight 的 `customCss`）和落地页（`site/src/layouts/Base.astro`）用。落地页不经过 Starlight，没有它的基础样式，所以只有 `landing.css` 引入 Tailwind 的 Preflight 来重置。

`xtask check` 对 Android 目标跑 clippy 时设置 `CC_aarch64_linux_android` 等：`ring` 为目标编译 C，`nsh-platform-android` 是被 clippy 链接的 `cdylib`，两者都要 NDK 的 clang，不能用主机 `cc`。

## 3. Rust 核心

### 3.1 型号表

`rose_proto::models` 是由 `cargo xtask gen-models` 从 RoseLink 配置生成的 Rust 代码，运行时不解析 JSON。每条 spec 带识别前缀、协议族与族内 RoseLink 类、电量槽位语义、能力与选项列表、固件门槛、初始化序列和寻机目标。生成规则和各型号的能力细节见 `protocol.md` 1 节，codegen 见 `fixtures/README.md`。

### 3.2 编解码器

每个协议族一个编解码器（`Codec`）：`encode(&Command) -> Result<Vec<Frame>, EncodeError>`；`feed(&[u8]) -> Vec<Event>` 是带重组缓冲的流式分帧，另有 `transport`、`init_sequence`、`query` 和 `reset`。语义层类型与线值之间的映射来自型号表；帧格式与键表集中在各族的 `wire` 模块，`sim` 模块用同一份 `wire` 模拟耳机端。线值见 `protocol.md`；无法识别的值保留为 `Event::Unknown`（`adr/0004-keep-unknown-values.md`）。

### 3.3 rose-session：会话引擎

- 会话核心 `Session`（`session.rs`）不做 I/O：每次输入都带调用方给出的时刻，核心不读时钟、不休眠，只报告下一个期限；它持有编解码器、发送队列和节流、握手与补查轮次、待确认写入及其 Write outcome、Values 折叠、`admit` 和固件门槛。`engine.rs` 是 tokio 驱动：在通知、请求、进行中的写入和下一个期限之间选择，发布核心持有的状态，转发日志，并按请求 id 回复。`start()` 返回会话句柄和日志接收端，接收端在会话任务启动前订阅，握手最早几帧不会漏记。
- 规则测试（`session/tests.rs`）直接驱动 `Session`，以 `rose_proto::sim` 的模拟耳机作设备，其中一项让每个型号写入它提供的每个 setter 值，都以 `Confirmed` 结束；`tests/session.rs` 只保留经过 `start` 的驱动层测试。
- 一个 FIFO 发送队列：每条命令发出后先等底层写入完成，再留出发送间隔（i5 是 100 ms）。"写入完成"和"设备确认"分开建模。写入进行中核心不推进期限，所以每个平台把一次写入限定在 5 s 内，超时按写入失败结束（`FrameWriter`）。
- 初始化序列由型号表决定；RS Common V2 使用按型号生成的 `FA` 查询。缺失的可见字段每 1800 ms 补查一次，最多四轮。
- 写入：编码前依次检查型号是否提供该能力、写入值是否在型号的选项列表内（`admit`，由 `setting.rs` 的 Setting 表驱动）、固件门槛，编解码器只判断线格式能否表达该值。写入后 1 s 内等回包，未收到则回查；若回查仍返回旧值且该能力可读，则每隔 1 s 继续回查、最多 5 轮（覆盖约 5–6 s 的慢切换窗口）；若在首个等待窗口内收到不同值则不回查，窗口结束时按 `Mismatch` 结束；若某轮回查无应答则不再继续，按已有结论结束（`Mismatch` / `Unconfirmed`）。结果为 `Confirmed` / `Mismatch` / `Unconfirmed`；设置命令不自动重发。同一 Setting（触控/轻拍按键按同一槽位）尚在等待确认时收到新的写入，旧写入尚未发出的帧与确认回查一并取消，以 `Superseded` 结束。
- 连接状态分两层：hub 的 `LinkState`（connecting → connected，结束为 lost 或 failed；`Platform::open` 一并完成连接、发现服务和订阅），以及会话的 `Phase`（`Handshaking` 已订阅、等首个回包 → `Responding` 收到回包 → `Loaded` 各字段已加载，结束为 `Closed`）。断线后清空队列。
- 盒电量缓存（`ModelSpec::keeps_case_battery`）：RoseLink 的 RS Common V2、i3 / i5 和 RS Common（含单体 SWIFT、Cambrian）处理器在当前帧没有有效盒电量时显示本地缓存的盒电量；F8、HeadFeel 和单体 RS Common V2 整体替换快照。会话在回包缺少盒槽位或盒槽位没有百分比时沿用本会话上次的盒电量，本会话还没有时用 `start` 传入的 `saved_case`。保留的格子保持自己的 `at`，调用方看得出它比快照旧（`rose_reverse` `docs/families/rs-common-v2.md`「电池与仓缓存」、`analysis/3.8.7/zt-rx-audit.md` (e)）。
- RoseLink 的盒电量缓存按设备持久化（`LocalStorage.saveCaseBattery` / `getCaseBattery`，带时间戳），跨连接保留。App 对应的是 `app/ext/openrose/src/case_battery.rs`：数据目录下的 `case-battery.json`，键为控制地址（小写），值为盒电量和保存时刻（Unix 秒）；快照里与快照同一时刻的盒电量变化时写入，连接时载入为 `saved_case`，`at` 按保存至今的时长回推。命令行不保存。

### 3.4 默认可用，按反馈修复

型号配置提供的每项能力在界面上默认全部可用，没有验证等级，也没有"实验性"标记（`adr/0003-live-by-default.md`）。

- 写入结果照实显示：设备报告了新值才说"已报告新值"；任何界面都不能把"写入成功"表述成"设备已执行"。
- 写入以 `mismatch`（设备报告了别的值）或 `unconfirmed`（没有回报）结束时，在该设置下方提示一次"报告"（每个型号的每项能力一次；寻找耳机和对时没有回读，不提示）。点它打开 GitHub 的 `device-problem` 表单，自动填好型号、固件、系统、版本和本次连接的原始报文（`app/src/state/report.ts`）。提示可以在"设置 → 反馈"里关闭；诊断页随时可以报告。
- 收到报告后按报文修复协议，实机结论记进 `hardware-log.md`。

## 4. 各平台方案

| 平台 | 外壳 | 控制通道 | 音频链路：连接 / 释放 | 后台常驻 |
|---|---|---|---|---|
| Android | `nsh package` APK + Java 组件 aar | Android BLE API（`RoseBle`，经 JNI） | 由 LSPosed Hook 在 `com.android.bluetooth` 里执行 profile 连接 / 断开 | 按需启动前台服务 |
| Linux | NSH mixed | btleplug（BlueZ）+ `Bearer.LE1`；SPP 经 `ProfileManager1` | `Bearer.BREDR1.Connect` / `Disconnect` | 托盘 |
| macOS | NSH mixed | btleplug（CoreBluetooth）+ IOBluetooth（已配对映射、RFCOMM） | `IOBluetoothDevice.openConnection` / `closeConnection` | 托盘 |
| Windows | NSH mixed | btleplug（WinRT）+ WinRT 已配对设备枚举；WinRT RFCOMM | [待验证] `KSPROPERTY_ONESHOT_RECONNECT` / `DISCONNECT` | 托盘 |
| iOS | NSH | 未实现（计划 CoreBluetooth） | 不能 | 受限 |

btleplug 的选型理由见 `adr/0009-btleplug-desktop.md`，它的限制和各平台钩子见 `research/btleplug-desktop.md`；Linux、macOS、Windows 共用 `src/btle.rs`。iOS 可以完整控制耳机、查看流转状态、远程让其他设备释放耳机，但不能主动抢占音频。[待验证] i5 被释放后若自动回连最近使用的设备，iOS 也能作为流转目标。

### 4.1 Android

APK 由 `nsh package --target android` 打出（`adr/0002-android-nsh-package.md`）：nshm 和 NSH 链接进同一个 `libnsh.so`，桌面端的 `openrose` 模块、hub 和 TSX 在 Android 上原样运行；系统必须用 Java 实现的部分在 `android/rose-host`，经 `nsh.json` 的 `android.libraries` 打进 APK。

- **打包约束**：aar 清单里的组件和权限合并进 App 清单，jar 里的 `META-INF/xposed/*` 放到 APK 根目录。`android.libraries` 只收 aar 路径，不解析 Maven 依赖，第三方 aar 由 `rose-host` 的 Gradle 任务复制到它旁边（`libxposed-interface.aar` 和 `libxposed-service.aar`）。`nsh-api` 是 `NshView` 的编译期替身，`compileOnly`，不进包。`nsh.json` 声明 `capabilities` 后未列出的能力一律拒绝，所以同时列出 `application`、`clipboard` 和 `windows`。
- **Android Lint**（`android/rose-host/lint.xml`）：`xposed/` 下的 Hook 运行在 HyperOS 的系统进程里，用反射访问这些进程的私有类，调用所 Hook 的 Android 版本的框架 API，所以那里不查 `PrivateApi`、`NewApi` 和 `InlinedApi`。APK 不经 Google Play 分发，没有按语言拆分的包，也不受 Play 政策约束，所以关掉 `AppBundleLocaleChanges` 和 `BatteryLife`；Gradle 和插件的版本由 Dependabot 升级，所以关掉 `AndroidGradlePluginVersion`。
- **JNI**：nshm 导出 `Java_…` 函数（`System.loadLibrary("nsh")` 后可用）；Rust 经 JNI 回调 Java 对象。`RoseInitProvider` 在进程启动时把 Context 交给 Rust，只有服务、没有 `NshView` 时后端也可用。
- **会话的归属**：hub 有自己的进程级 tokio runtime，前台服务在没有任何界面时也能启动 Rust 核心。主界面和快捷面板是同一进程里各自的 `NshView`，读写服务启动的那一份会话。每个 `NshView` 调用一次 `Rose.follow()`，它在该引擎上一直运行，把 hub 的 `watch` 最新值推给本引擎的监听者：NSH 的 `spawn` 只能在异步模块方法或组件里调用，同步方法和 bundle 顶层都不行，所以由 `follow` 这个异步方法充当推送任务。
- **`RoseHost`**：进程单例，接收每个快照；连接中 / 已连接时启动 `RoseService`（`connectedDevice` 前台服务），否则停止；画通知；记住"地址 → 型号"。最近快照字段只在主线程读写。后台启动前台服务可能被拒（没有豁免），会话在进程存活期间仍运行，只是没有通知；Android 14+ 没有「附近设备」权限时拒绝 `connectedDevice` 前台服务。
- **BLE**（`RoseBle`）：scan response 携带名称，广播包携带厂商数据，同一地址的两类回调合并成一条结果。连接后先 `requestMtu(512)`，在 `onMtuChanged` 里再发现服务，顺序与 RoseLink 一致（MTU → 服务发现 → 订阅）。控制特征没有 CCCD 时直接 ready。每次连接 20 s 超时、最多 3 次，超时不再重试（交给 `Platform` 换另一个通道）；写入等 `onWritten`，5 s 超时。
- **SPP**（`RoseSpp`）：与 GATT 连接共用 `RoseBle` 的 token、回调和 Rust 端的连接表。要求已配对；用经典地址 `createRfcommSocketToServiceRecord(spp_uuid)`，连接和读取在每条通道自己的线程上阻塞，写入排在单线程 executor 上，写完回 `onWritten`，读到的块经 `onNotify` 交给会话，关闭 socket 结束两者。每次连接 15 s 超时、最多 2 次（RoseLink 也试 2 次）。`audio_connected` 最多等 1 s 让 `RoseAudioLink` 的 profile 代理绑定：被在场事件拉起的进程一启动就连接，这时代理还没就绪。[待验证] 没有支持 SPP 的耳机实测。
- **音频链路**（`RoseAudioLink`）：状态来自 A2DP / HEADSET 的 profile 代理，区分 A2DP 已连、只连 HFP、都没连。连接和断开需要 `BLUETOOTH_PRIVILEGED`，交给 LSPosed 模块在 `com.android.bluetooth` 里执行（5 节）；协议栈立即受理请求、稍后才改变链路，所以 `connect_audio` 每 100 ms 轮询，等 A2DP 最多 10 s，`disconnect_audio` 等两路都断最多 5 s。暂停播放用 `AudioManager.dispatchMediaKeyEvent(KEYCODE_MEDIA_PAUSE)`；Android 自动把新连上的 A2DP 设备设为活动设备，`route_audio_output` 直接返回 true。
- **在场事件**（`RoseCompanionService`）：HyperOS 4 对同一次连接同时调用旧的 `onDeviceAppeared` / `onDeviceDisappeared` 和新的 `onDevicePresenceEvent`，`RoseHost` 按地址去重：同一次在场只连接一次。`onDevicePresenceEvent` 只认经典链路的 `EVENT_BT_CONNECTED` / `EVENT_BT_DISCONNECTED`，因为 i5 一被连上就停止广播，"BLE 消失"会随自己的连接一起到来。API 36+ 在 BLE 广播出现时也调用旧回调，会抢走空闲耳机的 LE 控制连接，所以 API 36+ 只处理 `onDevicePresenceEvent`。
- **省电冻结**（HyperOS）：只有前台服务的进程会被 GreezeManager 冻结（第 9 节）。"省电策略：无限制"就是 deviceidle 用户白名单，用公开的 `PowerManager.isIgnoringBatteryOptimizations` 判断，仅在 `Build.MANUFACTURER` 为 Xiaomi 时判断；伴随设备关联不会加入白名单。`RoseHost` 在进程启动和每个 Activity 回到前台时检测，变化时交给 hub（`Snapshot.batteryRestricted`）；受限时设备主页顶部显示引导，打开 `ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`（HyperOS 上由安全中心直接打开本 App 的省电策略页）。

### 4.2 Linux 后端：btleplug + BlueZ D-Bus

- **GATT**：btleplug 做扫描和 GATT；btleplug 没有封装 `org.bluez.Bearer.LE1` / `Bearer.BREDR1`，这些调用由 `linux/bearer.rs` 用 `dbus` + `dbus-tokio` 异步发出。所有 D-Bus 调用、信号订阅和 `Profile1` 处理共用 `linux/bus.rs` 里的一条系统总线连接，断线后下次调用时重开。[待验证] 2026-12-11 改为异步 D-Bus 后尚未实机回归。
- **只连 LE**：控制连接经 `Bearer.LE1.Connect`（BlueZ 5.81+，没有该接口时退回 `Device1.Connect`），断开前先取消订阅，断开也只断 LE。连接后等 `Device1.ServicesResolved`（最多 10 s）再绑定；本机持有经典链路时 `ServicesResolved` 早已为 true，首次写入遇 `NotConnected` 时每 200 ms 重试、最多 3 s，再回退重绑。
- **释放时防回连**：BlueZ 5.88 新建 LE 后会把设备设为 `auto_connect`，`Bearer.LE1.Disconnect` 不清除；断链全程保持 `Trusted=true`，双承载下线后等 250 ms，再临时 `Trusted=false` → `Device1.Disconnect()` → 恢复。`LE1.Connect` 返回 `InProgress` 且 `BREDR1` 已连接时回退 `Device1.Connect`。原因和实测见 `hardware-log.md`「Linux（BlueZ）」。
- **SPP / RFCOMM**（`linux/spp.rs`）：在共享连接上按 UUID 懒注册 `ProfileManager1` 客户端 `Profile1`（`Role="client"`、`AutoConnect=false`），`Device1.ConnectProfile(spp_uuid)` 让 BlueZ 完成 SDP 查通道并交出 RFCOMM `OwnedFd`，再用 `socket2` + Tokio `AsyncFd` 读写；要求设备已配对。[待验证] 没有支持 SPP 的耳机实测。
- **音频链路**：连接和断开都经 `Bearer.BREDR1`，只动经典链路（没有该接口时退回 `Device1`，断开会连 LE 一起断）。释放前经 MPRIS 暂停所有 `Playing` 的播放器；连接后用 `pw-dump` 按 `api.bluez5.address` 找到 `Audio/Sink`（最多等 5 s）再 `wpctl set-default`，麦克风不动，免得 A2DP 降级成 HFP。`audio_connected` 优先查 `MediaControl1.Connected` / `MediaTransport1`，只在 `Bearer.BREDR1.Connected` 为真且无 A2DP 对象时用 PipeWire 区分纯 HFP 与纯 SPP；`watch_classic` 同步监听 `MediaControl1` 与 `MediaTransport1` 的增删，纯 SPP 连接不会被误判为持有音频链路。
- **其他 BlueZ 行为**：`Connect` 返回后 GATT 对象才可能发布，需重复 `discover_services`；BlueZ 停止扫描时清掉 `Device1.RSSI`，所以先读设备列表再停止扫描；`ConnectProfile` 进行期间就会投递 `NewConnection`；多个 D-Bus 监听可能重叠，需 `set_signal_match_mode(true)` 让每条匹配规则都收到信号。

### 4.3 蓝牙后端接口（`crates/rose-platform/src/lib.rs`）

调用方（`hub.rs`、`cli`、流转的 `HubAudio`）只持有一个 `Platform` 值：`Platform::native()` 或测试用的 `Platform::fake(&FakeWorld)`。私有 trait `Backend` 只提供原语，接口只有 `Platform` 的方法：`capabilities`、`scan`、`open` / `open_with`、`audio_connected`、`connect_audio`、`disconnect_audio`、`pause_playback`、`route_audio_output`、`audio_changes`。

- **设备身份 `DeviceId { control, audio: Option<Mac> }`**：一个地址字符串不能同时充当 BLE 连接句柄、经典音频链路地址和流转里的设备标识，CoreBluetooth 只给本机私有的外设 UUID。`control` 是本机连接控制通道的句柄，`audio` 是经典蓝牙地址；对应不上时为 `None`，此时本机不能查询或控制音频链路，也不能参与流转。`Mac` 在 `rose-session`，`rose-platform` 和 `rose-handoff` 都依赖它。
- **能力 `Capabilities { control, spp, audio_link, audio_changes }`**：构造后不变；缺的能力对应的方法返回 `Error::Unsupported`，调用方先查能力。
- **传输策略只在 `Platform` 里**：`Backend` 只提供 `open_gatt` 和 `open_spp`。型号允许 SPP、后端支持时，`ControlTransport::Auto` 先问 `audio_connected`：本机持有音频链路就先 SPP 后 GATT，否则先 GATT 后 SPP（`adr/0011-spp-first-with-audio.md`）；两者都失败返回带两条错误的 `Error::Fallback`。型号不允许 SPP 时只走 GATT。`open_with` 允许 CLI / 测试 / 诊断页显式指定 `Gatt` 或 `Spp`；`open_traced` 另外交回 `Trace`（是否持有音频，每次尝试的通道、耗时和错误），hub 把它写进原始报文（`LogKind::Link`）。本机后端和 fake 走同一套策略。
- **`audio_changes()`**：本机音频链路的变化，不论谁引起的；收到后再查 `audio_connected`。流转据此发布持有状态（7.4）。
- **各平台的怪癖留在适配器里**：BlueZ 的 Bearer、`ServicesResolved` 等待和首帧重绑定，Android 的 status 133 重试，都不出现在接口上。

`DeviceId.audio` 的来源：

| 平台 | `control` | `audio` |
|---|---|---|
| Linux / Android / Windows | BLE 地址 | 与 BLE 地址相同（`DeviceId::from_address`）；经典地址不同的型号以后从已配对设备里按名称和型号对应（还没有这样的型号） |
| macOS | CoreBluetooth 外设 UUID（大写） | 从 IOBluetooth 已配对设备列表里按名称和型号前缀对应；多个候选时不猜，返回 `None`，由 UI 让用户选一次并记住（UI 未做） |
| iOS | CoreBluetooth 外设 UUID | 系统拿不到；只能由组内其他主机告知（流转协议需要新增消息，待设计） |

各平台适配器：

| 平台 | GATT | SPP | 音频链路与变化 | 媒体 |
|---|---|---|---|---|
| Linux | btleplug + `Bearer.LE1` | `Profile1` RFCOMM | `Bearer.BREDR1`；`MediaControl1` / `MediaTransport1` 信号 | MPRIS + PipeWire |
| Android | `RoseBle`（JNI） | `BluetoothSocket` RFCOMM | Hook；A2DP / HEADSET 的 `ACTION_CONNECTION_STATE_CHANGED`（受保护广播，只有系统能发） | `AudioManager` |
| macOS | btleplug：进程级 adapter 单例，5 s 等上电；每次连接用 `retrieve_peripherals` 取新句柄，已连到本机的耳机不再广播，也由它取回 | IOBluetooth RFCOMM（`objc2-io-bluetooth`，独立 `CFRunLoop` 线程） | IOBluetooth 连接 / 断开 + CoreAudio 设备变化；CoreAudio 只在 A2DP 或 HFP 激活时列出蓝牙音频设备，纯 SPP 不算持有；`kAudioHardwarePropertyRunLoop` 设为 NULL | CoreAudio 默认输出；`pause_playback` 返回 `Ok(0)` |
| Windows | btleplug（`add_peripheral` 按 MAC 建立）+ WinRT 已配对 LE / Classic 枚举（`windows/paired.rs`）；特征同时支持 Notify 和 Indicate 时订阅 Indicate | WinRT `RfcommDeviceService` + `StreamSocket` | WASAPI 端点 + `DeviceTopology` / `IKsControl` + `IMMNotificationClient`；设备 ID 在 `DEV_`、`BluetoothLE#…`、`BTHHFENUM\…&<mac>_` 之后带 12 位十六进制 MAC | GSMTC 暂停；`IPolicyConfig::SetDefaultEndpoint` |
| iOS | CoreBluetooth | 无（经典 SPP 需要 MFi） | 无 | 无 |

[待验证] macOS 的 btleplug 后端（2026-12-11 迁移）只在黑苹果上跑过扫描，连接要在原生蓝牙的 Mac 上测；Windows 后端没有实机测试。

**Fake 后端**（`fake` feature，只在 `[dev-dependencies]` 启用）：

- 模拟耳机用 `rose_proto::sim`，`open` 可以打开任意型号；`FakeHeadphone::behaving` 设定某项能力的行为，让写入以 `mismatch` 或 `unconfirmed` 结束。i5 的初值：电量 80/75/60（双耳在盒中）、固件 125、降噪 ANC，其余取实机抓包值。
- 音频链路按 i5 多点关时的实测行为建模（`hardware-log.md`「蓝牙基线」）：同一时刻只有一台主机持有，被占用时其他主机连接失败（`br-connection-busy`），持有方变化时通知离开和到达的两台主机。
- `tests/fake.rs` 用真实会话连各族的模拟耳机跑完握手，并覆盖写入确认、`mismatch`、`unconfirmed` 和传输回退；`app/ext/openrose` 的 hub 测试跑扫描 → 连接 → `Loaded` → 切换降噪 `Confirmed` → 断开。Sandbox 用纯 TS 的脚本场景调界面，不经过 `Platform`；`rose-handoff` 的 `Host` 假实现测流转节点，也不经过 `Platform`。

## 5. HyperOS 集成（LSPosed）

```mermaid
flowchart LR
  SYS[HyperOS 耳机卡片 / 设置 / 融合设备中心] --> HK[Hook<br/>com.xiaomi.bluetooth<br/>com.milink.service<br/>com.android.bluetooth<br/>com.android.systemui]
  HK -->|广播，校验发送方| SVC[OpenRose 前台服务<br/>唯一控制连接]
  SVC --> CORE[Rust 核心]
  SVC -->|LSPosed 远端偏好| HK
```

| 层 | 作用 | 所在进程 | 实现 |
|---|---|---|---|
| 唤醒 | 已知耳机的音频链路连上或断开时唤醒 OpenRose | `com.android.bluetooth` | `xposed/BluetoothWake` |
| 音频链路 | 代 OpenRose 执行 profile 连接和断开（需要 `BLUETOOTH_PRIVILEGED`） | `com.android.bluetooth` | `xposed/BluetoothAudioLink` |
| 识别、数据、指令 | 把弱水耳机伪装成小米耳机，系统读状态时应答 OpenRose 发布的值，系统下发的降噪交给 OpenRose | `com.xiaomi.bluetooth`、`com.milink.service` | `xposed/XiaomiHeadset`、`xposed/MilinkHeadset`（5.2） |
| 焦点通知权限 | 只对 OpenRose 包名放行焦点通知 / 超级岛 | `com.android.systemui` | `xposed/SystemUiFocus`（6.4） |
| 流转入口 | 融合设备中心的流转入口改为调用 OpenRose 流转 | `com.milink.service` | 未做 |

规则：

- Hook 不连接耳机，所有读写都经 OpenRose 前台服务完成。
- 所有 Hook 用 `ExceptionMode.PROTECTIVE`：装不上就记日志跳过，不能导致系统组件崩溃。
- 模块并在 `android/rose-host`（libxposed API 102，`compileOnly`）。入口 `xposed/RoseModule`，`META-INF/xposed/` 下 `minApiVersion=102`，静态作用域为上表 4 个包，按包分发。
- **App → Hook**：经 libxposed 远端偏好发布。组 `wake` 键 `addresses` 是"地址 → 型号"表里的全部地址，只有新型号写入时才更新；组 `disguise` 见 5.2。LSPosed 在 App 的 uid 变为活跃时调用 `io.github.libxposed:service` 提供的 `XposedProvider`（authority 为 `<applicationId>.XposedService`）递交服务 binder；`RoseHost` 经 `XposedServiceHelper.registerListener` 接收服务，并通过 `XposedService.getRemotePreferences` 读写远端偏好。
- **唤醒**：Hook `AdapterService.handleProfileConnectionStateChange` 返回之后，只看 HFP / A2DP 和 App 发布过的地址。连上时显式广播给 `RoseWakeReceiver`（清单要求发送方持有 `BLUETOOTH_PRIVILEGED`），附带 `Util.getTempBroadcastBundle()`，即蓝牙栈给自己广播用的前台服务临时白名单；断开时用 `FLAG_RECEIVER_REGISTERED_ONLY`，只送达正在运行的进程，App 再查音频链路，两个 profile 都断了才结束会话。
- **音频链路**：`AdapterService.onCreate` 之后在它里面注册接收器，要求发送方持有 App 声明的 signature 级权限 `<applicationId>.permission.AUDIO_LINK`，调用 `connectAllEnabledProfiles` / `disconnectAllEnabledProfiles`（HyperOS 的断开方法比 AOSP 多一个 reason 参数，用反射兼容两种签名）；断开 profile 后再断开 BR/EDR ACL（`disconnectAllAcl`），否则系统 `GattService` 的 GATT-over-BR/EDR 通道拉住 ACL，其他主机连不上。只处理 App 发布过的地址。App 发有序广播读结果码：0 栈已受理；无接收器回答说明模块没生效；`-2` 地址未发布；`-3` Hook 调用失败。
- **热重载**：`module.prop` 设 `autoHotReload=true`，App 更新时 LSPosed 在作用域里正在运行的进程中重载模块。旧一代在 `onHotReloading` 里注销它在 Hook 之外注册的东西（`BluetoothAudioLink` 在 `AdapterService` 上的 receiver、`Disguise` 的远端偏好监听），把 `kept` 交给新一代；新一代在 `onHotReloaded` 里 unhook 全部旧 Hook，再按 `kept` 里的包名和类加载器重装。包回调不会重放，所以已存在的对象也放进 `kept`：运行中的 `AdapterService`、SystemUI 通知插件的类加载器、milink 已注册回调的 `MxBluetoothManager` 集合。`kept` 里只放框架和目标进程的对象，不放模块自己类的对象，否则旧一代释放不掉。
- **重启作用域**（`RoseScope`）：设置页顶栏的按钮（仅 Android，模块启用时 `Snapshot.lsposed` 为真才显示）列出作用域里的应用（模块启用时取 `XposedService.getScope()`，否则读 APK 里的 `scope.list`；清单的 `<queries>` 声明这 4 个包，用来读它们的应用名），确认后经 `su -c` 按进程名 `kill -9` 这些包的全部进程（含 `:core` 这类子进程），等 2 s 再查，逐包报告已重启 / 已结束 / 未在运行 / 部分进程未能结束。脚本输出 `K <包名> <失败数> <已结束 PID…>`、`A <包名> <等待后仍在运行的 PID…>`，最后 `END`，PID 用来区分新进程和撑过 kill 的旧进程；先 `waitFor` 再读，未应答的 root 授权弹窗在超时处结束。启动 `su` 失败记为没有 su（KernelSU 和 APatch 对未授权 App 隐藏 `su`，对话框引导用户去管理器授权）；`su` 非零退出、没输出 `END` 或 60 s 没回应记为被拒绝。

### 5.1 HyperOS 4 调用链

2026-12-01 反编译。测试机 Xiaomi 14，`OS4.0.0.27.XNCCNXM`（Android 17）；包版本 `com.android.bluetooth` CP2A.260605.016、`com.xiaomi.bluetooth` 17、`com.milink.service` 18.2.2.0、`com.android.systemui` 17.03.260226.r、`miui.systemui.plugin` 18.3.2.22.0。参考了 OppoPods（HyperOS 3 时期的同类模块，`1812z/OppoPods` 提交 `c201e25`）：它写死的类名在 OS4 上有一部分已经失效，下表"OS3 对照"一列记录差异。

**第三方耳机通路（OS4 新增，未采用）**：耳机通过 HFP 厂商 AT 命令 `+XIAOMI`（公司 ID 911）上报，载荷是十六进制串 `FF 01020103 <n> 19 <TLV…> FF`，`<n>` 是其后的字节数，TLV 为 `[长度][tag][值]`，长度包含 tag。tag 1 是 3 字节电量（低 7 位百分比、最高位充电），`FragmentHandler.handleThirdPartyBattery` 写入 `BATTERY_LEVEL_CACHED_CONFIG<addr>`；tag 2 是 2 字节型号 → deviceId `0101XXYY`，写入 `third_party_type<addr>=1`；tag ≥4 是自定义功能状态，反方向由 `setCommonCommand(129, "<tag>,<值>")` 组成 `+XIAOMI` 结果码。融合设备中心对第三方耳机不支持降噪（`ThirdPartyHeadsetStrategy.getAncState` 固定 -1，`setAncStateBlock` 固定 205），且只认写死的 deviceId 白名单（索尼 `01013E04`、`01014000`–`01014003`，漫步者 `01014004`，`yg.b` 的 `r` / `u` 两张表），所以采用伪装路线（`adr/0005-hyperos-disguise.md`）。

| 层 | Hook 点（OS4 名称，jadx） | 混淆 | 特征 | OS3 对照 |
|---|---|---|---|---|
| 唤醒 | `com.android.bluetooth.btservice.AdapterService.handleProfileConnectionStateChange(int profileId, BluetoothDevice, int prev, int new)`，after；`profileId` 1=HFP、2=A2DP；`this` 就是 Context | 否（AOSP） | 方法名 + 签名 | OppoPods 挂 `A2dpService.handleConnectionStateChanged`，OS4 上只做 `mHandler.post` 且只管 A2DP；HFP 一侧的 `HeadsetService.onConnectionStateChangedFromStateMachine` 在 `isVoipLeaWarEnabled` 时不被调用，所以选汇总点 |
| 第三方上报（发送端） | `HeadsetStateMachine.broadcastVendorSpecificEventIntent(String cmd, int companyId, int cmdType, Object[] args, BluetoothDevice)`，可在设备对应的状态机上调用 `("+XIAOMI", 911, 2, {hex}, device)` | 否 | 签名 + 字符串 `"android.bluetooth.headset.action.VENDOR_SPECIFIC_HEADSET_EVENT"`；`hfpclient.VendorCommandResponseProcessor` 有同名不同签名的方法 | 新增。`processVendorSpecificAt` 注入会给耳机回 OK |
| 第三方上报（接收端） | `com.xiaomi.bluetooth` 的 `BluetoothHeadsetService` 里 `+XIAOMI` 解析方法（日志 `handleThirdPartyInfoAtCommandInternal`），由广播 `VENDOR_SPECIFIC_HEADSET_EVENT` 触发；"内存精简"机型（`DeviceUtils.isMemoryTrimEnabled`）另有 binder `setCommonCommand(4098, {"raw":hex})` 入口 | 解析方法名混淆 | 字符串 `"handleThirdPartyInfoAtCommand"`、`"01020103"`、`"+XIAOMI"` | 新增。测试机不是内存精简机型（`mibt_memory_trim` 为 null） |
| 识别 / 数据 / 指令 | AIDL `IMiuiHeadsetService` 的 Stub，事务码 1–24 不变，新增 25 `checkIsThirdPartyHeadset`、26 `getThirdPartyBatteryState`、27 `ringFindForThirdPartyHeadset`、28 `getRingFindStateForThirdParty`；实现类 `BluetoothHeadsetService$HeadsetBinder`，AIDL 方法名未混淆。25–28 号只认调用方 `com.milink.service`，且要求 `Settings.Secure THIRD_PARTY_HEADSET_ENABLE` 不为 0 | 接口混淆为 `ble.app.q`，Stub 为 `q$a` | 描述符 `"com.android.bluetooth.ble.app.IMiuiHeadsetService"`；在 `onBind` 返回值上取实现类 | OS3 的 `ble.app.headset.BinderC6776v` / `.v` 已不存在 |
| 数据（milink） | `com.miui.headset.runtime.AncBatteryController.findActiveStrategy(BluetoothDevice)`：先判 AirPods，再判第三方，都不是走 MiTWS；`ThirdPartyHeadsetStrategy`、`ProfileContext`、`AncBatteryController`、`HeadsetInfo`、`MxBluetoothManager.getInstanceForIsMiTWS` 未混淆 | 否 | 类名；字符串 `"THIRD_PARTY_BATTERY_STATE_CHANGE"`、`"RING_FIND_STATE_CHANGE"` | 方法签名与 OppoPods 所用一致 |
| 融合设备中心设备列表 | `com.miui.circulate.api.protocol.bluetooth.BluetoothServiceClient`：`isCirculateDevice` / `getDeviceType` 判断 `isMiHeadset ‖ isAirPods ‖ isThirdPartDevice`；`onDeviceFound` 生成 `CirculateServiceInfo(524288)` | 否 | 类名 | 第三方判断为新增 |
| 流转入口 | `com.miui.circulate.api.protocol.headset.HeadsetServiceClient.circulateService(List, List, CirculateParam)` → `HeadsetClient.circulateStart/circulateEnd` | 否 | 类名 | 外部调用方没有追 |
| 焦点通知权限 | 见 6.4 | | | |

### 5.2 小米耳机伪装

App 把要伪装的地址和当前状态发布给 Hook，Hook 在 `com.xiaomi.bluetooth`（xbt）和 `com.milink.service`（milink）里让这些地址成为一副小米耳机。耳机仍然只有 OpenRose 前台服务一个控制连接：小米对"小米耳机"发起的控制连接（MMA，走 BLE GATT 或 SPP）全部被拦，从不打开。

```mermaid
flowchart LR
  APP[OpenRose 前台服务] -->|LSPosed 远端偏好 disguise| XBT[xbt Hook]
  APP -->|同上| ML[milink Hook]
  XBT -->|refreshStatus 回调| SET[设置·耳机页]
  XBT -->|checkSupport 等 binder| ML
  ML -->|MMACallback| CARD[融合设备中心 / 控制中心卡片]
  XBT -->|SET_NOISE 广播，带发送方身份| APP
  ML -->|同上| APP
```

**伪装型号**：`01010906`（K76s，云端名"Redmi AirDots 3 Pro 原神版"）。它在 xbt 国内区的支持列表 `f4992d` 里，云端 `show_new_notification=true`；milink 里属于 `yg.b.i()`（小米耳机），降噪能力为 7（关闭 / 降噪 / 通透），不在 `f()`（只有降噪）、`g()`（空间音频）、`q()`（P75）、`a()`（截获降噪上报）里。型号由 App 发布（`RoseDisguise.DEVICE_ID`）。

**App → Hook**：远端偏好组 `disguise`（`RoseDisguise`）：`addresses`（与 `wake/addresses` 相同）、`device_id`、`state`（`地址,左,右,盒,降噪`；电量为小米字节：百分比、最高位为充电、255 为未上报；降噪为 0 关 / 1 降噪 / 2 通透 / -1 未知，i5 的抗风噪等都算 1）。`RoseHost` 在每个快照后比较，变了才写；没连接时写空串。Hook 用远端偏好的变更监听拿到更新后立即推送。

**Hook → App**：系统界面选了降噪模式时，Hook 发显式广播 `io.github.dohex.openrose.action.SET_NOISE`（`FLAG_RECEIVER_REGISTERED_ONLY | FLAG_RECEIVER_FOREGROUND`，后者把延迟从约 0.5 s 降到约 1 ms），`BroadcastOptions.setShareIdentityEnabled(true)`。App 运行时注册的接收器用 `getSentFromPackage()` 只认 `com.xiaomi.bluetooth` / `com.milink.service`（Android 14+；这两个进程没有可要求的权限），地址是当前连接的设备时执行。新模式由下一次快照经 `state` 回到系统界面。

**「关闭」对应风噪**：小米的三种模式里没有风噪。型号同时有普通和风噪时，用户可在设备主页 `⋯` →「HyperOS 集成」里按设备把系统界面的「关闭」改成风噪。选择由 TSX 持有（`app/src/state/hyperos.ts`），启动和每次修改时经 `Rose.setOffAsWind(addresses)` 交给 `RoseHost`，存进 `settings` 的 `off_as_wind`，供 Hook 先于界面拉起的进程使用。只在 App 这边映射，Hook 不变：收到 `normal` 时改发 `wind`；`state` 里风噪报 0（关），普通也仍报 0，卡片上分不出两者，但始终有一项亮着（报 -1 会让 `setAncStateBlock` 直接返回 207）。没打开时风噪照旧算 1。改了选择立即重发 `state`。

**xbt Hook**（`xposed/XiaomiHeadset`，类名、方法名均未混淆）：

| Hook 点 | 对伪装地址的处理 |
|---|---|
| `android.app.SharedPreferencesImpl.getString` | xbt 所有读 `DeviceIdCached` 的地方都经这里。键为前缀 + 地址时内存应答：`saved` → deviceId，`feature` → `000000000000000010000000`（第 21 位头部追踪为 0），`third_party_type` → 空，`BATTERY_LEVEL_CACHED_CONFIG` → `L,R,C`，`ANC_CACHED_CONFIG` → 模式，`ANC_LEVEL_CACHED_CONFIG` → `0000;0102;0200`。不写文件，关掉模块即恢复。`checkSupport`、`isMiTWS`、`checkIsMiTWS`（还要云端标志）、`getCachedInfos`（109）都由此成立 |
| `MiuiMMAService.registerMMAService`（两个重载） | 不执行：xbt 的 MMA 连接都经这里 |
| `HeadsetBinder.connect` / `getDeviceConfig` / `getCommonConfig` | 不执行（后两个经 msg 124 发 MMA 查询，没有连接判断） |
| `HeadsetBinder.changeAncMode(int, dev)` / `changeAncLevel(String "MMLL", dev)` | 取模式发给 App，不执行原方法；档位不传 |
| `HeadsetBinder.setCommonCommand` | 120（插件页）→ `"false"`，走原生页面；102（佩戴）→ `"1"`，否则设置页和 milink 都拒绝切降噪 |
| `MiuiBluetoothNotification.showConnectedToast` | 不执行：小米自己的连接弹窗不出（6.5） |
| 状态变化时 | `BluetoothHeadsetService.mBluetoothHeadsetService.mWorkHandler.callbackAll`：地址键 16 字段 `L,R,C,,,,,MMLL,,,,,,,,`（[0..2] 电量，[3..6] 固件与各 id，[7] 降噪模式 `"MMLL"`，[8..15] 入耳状态与设置，空 = 不变；字段数不对设置页直接丢弃），以及 `FIRST_INFOS<地址>` = `模式|档位表|L,R,C|` |

**milink Hook**（`xposed/MilinkHeadset`，SDK 和 headset runtime 都未混淆）。milink 的身份（`getDeviceId`、`checkIsMiTWS`、佩戴）经 binder 问 xbt，已由上表成立；电量和降噪来自它自己的 MMA 连接，在这里应答：

| Hook 点 | 对伪装地址的处理 |
|---|---|
| `MxBluetoothManager.registerCallback` | 记下 manager（`AncBatteryController` 每个实例都 new 一个，不是单例） |
| `MxBluetoothManager.connectMma` / `disconnectMma` | 返回 1，经 `mCallbackProxy.onConnectMmaStateChanged(dev, true/false)` 报告；`AncBatteryController` 只在 `pendingConnectMmaAddress` 等于该地址时建模型，它在调 `connectMma` 前已设好。连上后接着报一次电量和模式 |
| `MxBluetoothManager.getAncState` | 返回发布的模式（否则 -1，`setAncStateBlock` 直接 207） |
| `AncBatteryController.getHeadsetPropertyBlock` | 用 `batteryChange` 喂发布的电量，返回 100（原方法发 MMA 查询后等 5 s 超时，返回 202） |
| `AncBatteryController.setAncStateBlock(dev, 0/1/2)` | 发给 App，返回 100（跳过佩戴、能力检查和 5 s 等待） |
| 状态变化时 | 对每个记下的 manager 调 `mCallbackProxy.onBatteryLevel(dev, [L,R,C])` 和 `onReportAncState(dev, 模式)`，代理按序投递到 manager 自己的线程，所以先有型号、后有状态 |

- 小米手环等 circulate 客户端读 milink 推送的 `HeadsetInfo`，它来自上面喂入的模型，不需要另外的出口。
- 空间音频：`ProfileContext.getAudioSpatialEffectState` 对不在 `q()` 里的型号直接返回 -1，不走 `getMiAudioEffect` 的 5 s 等待，不用 Hook。
- milink 包有多个进程（主进程、`:core`、`:audio`、`com.milink.runtime` 等），作用域按包，所有进程都装 Hook；headset runtime 在 `:core`。
- 不做：设置里的小米耳机页（`com.android.settings`）能显示电量、切三种模式，但它的降噪四档和通透两档与 i5 的档位不一一对应，页面上档位始终显示 `0102` / `0200`；用户以融合设备中心卡片为准（2026-12-02），档位映射不做。

## 6. 连接通知、超级岛与快捷面板

依据：[小米超级岛开发指南](https://dev.mi.com/xiaomihyperos/documentation/detail?pId=2131)（2026-11-24 版）。超级岛就是在普通 Android 通知上附加扩展字段，不支持的系统按普通通知显示，所以所有 Android 共用一套代码。

### 6.1 发送方与唤醒

通知始终由 OpenRose 发送，被 Hook 的应用只负责唤醒 OpenRose（`adr/0006-notifications-from-openrose.md`）。

```mermaid
flowchart LR
  E[耳机音频链路连上] --> M{装了 LSPosed 模块?}
  M -->|是| H["com.android.bluetooth 中的 Hook<br/>显式广播 RoseWakeReceiver"]
  M -->|否| C["CompanionDeviceManager<br/>设备出现 → 系统绑定 CompanionDeviceService"]
  H --> S[OpenRose 前台服务<br/>发通知 → 建立 BLE → 原地更新通知]
  C --> S
  S --> D[耳机断开 → 停止前台服务，进程可被回收]
```

- **增强模式**：`com.android.bluetooth` 里的 Hook 发显式广播，附带蓝牙栈自己的临时白名单（5 节），MIUI 的"自启动"管控不拦截。
- **普通安卓**：设备主页"通知 → 连接时通知"开关（Android 13+）先申请通知权限，再建立 CompanionDeviceManager 关联并 `startObservingDevicePresence`；开关显示系统回报的关联状态（`Snapshot.companion`）。关联过的应用可以从后台启动前台服务。[待验证] 用经典蓝牙地址做 presence 检测是否可靠。
- 耳机断开后停止前台服务；开启流转且已配对、记住耳机时保持待机（7.5）。
- 前台服务类型 `connectedDevice`（Android 14+）；Android 13+ 申请 `POST_NOTIFICATIONS`。

### 6.2 通知时序

```mermaid
sequenceDiagram
  participant BT as 系统蓝牙
  participant S as OpenRose 前台服务
  participant C as Rust 核心
  participant N as NotificationManager
  participant P as 快捷面板 Activity
  BT->>S: 音频链路已连接（地址已映射到型号）
  S->>N: 通知 v1：连接中
  S->>C: 建立 BLE 会话，执行初始化查询
  C-->>S: 电量、降噪状态
  S->>N: 用同一个通知 ID 更新为 v2
  N->>P: 点击通知或超级岛
  P->>S: 读状态、下发命令（复用同一控制连接）
```

- 第一次通过 BLE 识别出型号后，保存"地址 → 型号"映射，以后音频链路一连上就能识别。
- 只有一条通知：前台服务自己的通知，放在高优先级渠道 `connection`。连接开始时弹出一次（`onlyAlertOnce`），之后原地更新。连接失败时留一条 10 s 后自动消失的提示；控制连接断开时先等 3 s，只有音频链路（A2DP / HFP）仍连着才提示，耳机入盒或走出范围时音频一起断，不提示。
- 文字和渠道名跟随 App 内选的语言：TSX 在启动和切换语言时调 `Rose.setLanguage`，`RoseHost` 存进 SharedPreferences（系统先于界面拉起进程时也用它），用 `createConfigurationContext` 取字符串并重建渠道。
- 内容变化才更新，两次更新至少间隔 500 ms：Android 对每个 App 每秒约 5 条通知限流，超出的直接丢弃。

### 6.3 通知分层

| 层 | 内容 | 生效范围 |
|---|---|---|
| 基础通知 | 标题是型号名，正文是左、右、盒电量和降噪；Action「切换降噪」；点击打开快捷面板 | 所有 Android |
| `miui.focus.param` → `param_v2` | 焦点通知 `baseInfo` / `hintInfo`；`param_island` 里的大岛和小岛；`aodTitle`；HyperOS 2 用的 `ticker` | HyperOS 2：焦点通知；HyperOS 3+：超级岛 |
| `miui.focus.pics` / `miui.focus.actions` | 耳机图标：Lucide `headphones`，与 App 的 `nsh-icon-lucide` 一致；浅色版 `rose_stat_headphones` 兼作状态栏图标（状态栏会着色），深色描边版 `rose_focus_headphones` 给浅色主题的焦点通知（那里不着色）；焦点卡片按钮引用基础通知的「切换降噪」Action | 同上 |

超级岛内容（字段按《小米超级岛模板库》和 HyperOS 4 插件的解析代码；实现在 `RoseFocus`）：

- **状态**：展开态（焦点卡片，首次出现时浮出，`islandFirstFloat`）和摘要态。摘要态里本条通知单独存在时是大岛；和其他岛并存、被优先级更高的岛占据大岛位时才收成小岛，不会因为时间到了自动变成小岛。
- **大岛**：A 区 `imageTextInfoLeft`（type 1）放耳机图标和「左 80%」；B 区 `textInfo` 放「右 78%」。模板库建议每区不超过 4 个字，超长先缩小再裁切，所以两耳电量分在两区。电量未到时 A 区显示连接状态。降噪模式只在焦点卡片和通知正文里。
- **小岛**：`combinePicInfo`，耳机图标加较低一侧电量的进度环，20% 及以下为红色。
- **展开态 / 焦点通知**：`baseInfo` type 1（标题为型号，正文为电量和降噪），「切换降噪」是 `actions` 里的文字按钮（type 2）。按钮必须写 `type`：缺省按 0（图标按钮）处理，画的是 Action 自带的白色状态栏图标，在浅色卡片上看不见。
- **属性**：`islandFirstFloat=true`，`updatable=true`；`islandTimeout` 默认 60 s，到时整个岛消失，设置里可选 30 秒 / 1 分钟 / 5 分钟 / 1 小时（6.5）。不设置 `filterWhenNoPermission`，没有权限时降级为普通通知。
- **能力检测**：只读 `Settings.System` 的 `notification_focus_protocol`（2 = 焦点通知，3 = 超级岛），每个进程读一次。为 2 时只发焦点通知字段，不发 `param_island`；0 或没有这项时什么都不加。
- **「切换降噪」**：通知 Action → `RoseNotificationReceiver`（不导出）→ hub 的 `cycle_noise`。下一个模式由 `command::next_noise_mode` 决定：耳机回报的触控循环里有两个以上模式时在循环里轮转，否则在型号的全部模式里轮转，顺序按型号表；当前模式不在其中时取第一个。只在已连接且降噪模式已知时显示按钮。

### 6.4 权限

第三方应用的焦点通知权限要经过小米审核，OpenRose 拿不到；没有装模块时通知降级为普通通知。

HyperOS 4 上的判断链（2026-12-01 反编译）：

1. **SystemUI 插件鉴权**（`miui.systemui.plugin`，SystemUI 用单独的 ClassLoader 加载）：`miui.systemui.notification.focus.FocusNotificationController.fetchAuthResult`。模板通知（非自定义 RemoteViews）满足任一条件即放行：`persist.sys.feature.xms.switcher=true`；`NotificationSettingsManager.canPassXMSPermission(pkg)`（资源数组 `config_pass_xms_permission`）；国际版；`SignatureChecker.checkSignatures(pkg)`。都不满足时走 XMS 在线鉴权 `AuthManager.auth`。
2. **用户开关**：`FocusNotifUtils.canShowFocus` 调 SystemUI 的 provider `canShowFocus`，最终读 `NotificationSettingsManager.getFocusState(prefs, pkg + "_focus")`，没有记录时视为允许。

增强模式（`xposed/SystemUiFocus`）：Hook `com.android.systemui.shared.plugins.PluginInstance$PluginFactory.createPluginContext`（after）拿到插件的 ClassLoader，再让插件里的 `NotificationSettingsManager.canPassXMSPermission(String)` 只对 OpenRose 包名返回 true。每个插件的 context 都经过这里，只有带这个类的插件装 Hook，用固定 hook id 避免重复。特征：所在类同时有 `canShowFocus(Context,String)`、`isDynamicIslandLiveUpdateBlackList(String)`；方法签名 `(String)Z`。HyperCeiler 的 `FocusNotifLyric` 挂的 `canShowFocus` 在 OS4 插件里只看 `config_canShowFocusPackages` 白名单，不在模板通知的鉴权路径上。

备选路线：

- **Live Update**：插件把 Android 16 的 promoted ongoing 通知（`PromotedNotificationParamUtils.isNotificationPromotedOngoing`，且包名不在 `isDynamicIslandLiveUpdateBlackList` 里）直接当作超级岛内容，不走上面的鉴权。[待验证] 不装模块时能否用这条路线显示超级岛，样式是否可控。
- **代发**：由 `com.xiaomi.bluetooth` 代为 `notify`（它自己的连接超级岛就是这样发的）。通知归在系统蓝牙名下，只作为兜底。

### 6.5 连接提示与型号伪装

型号伪装生效后，系统可能自己弹出小米耳机的连接弹窗或超级岛，与 OpenRose 的通知重复。设置提供「连接提示」：OpenRose 超级岛（默认，不依赖伪装）/ 系统原生弹窗 / 关闭。

前台服务必须一直挂着通知，所以「关闭」的含义是：通知改用静默渠道 `connection_quiet`（`IMPORTANCE_LOW`），不弹出、不加焦点通知和岛的字段，只留在通知栏，内容和「切换降噪」按钮照旧。「系统原生弹窗」对 OpenRose 一侧的效果与「关闭」相同，区别只在伪装层是否放行小米自己的弹窗；伪装层目前对伪装地址一律拦截 `showConnectedToast`，所以现在只有「超级岛 / 关闭」两项。

实现：设备主页「通知」卡片里，系统有焦点通知时（`Snapshot.island` 不为空，由 `RoseHost` 报告 `notification_focus_protocol`）显示「连接时弹出超级岛」（HyperOS 2 为「焦点通知」）开关，打开且有岛时再显示「超级岛停留时间」。两个值由 TSX 持有（`app/src/state/prompt.ts`），启动和每次修改时经 `Rose.setConnectionPrompt(on, islandTimeout)` 交给 `RoseHost.setPrompt`，存进 SharedPreferences 并立即重发通知。

### 6.6 快捷面板

- 独立的 `QuickPanelActivity`：主题 `Rose.Panel` 让窗口透明、铺满屏幕、不暗化背景、没有自己的进出动画，遮罩和 Sheet 都由 bundle 画；自建 `NshView` 运行同一个 bundle，`host.params.panel` 时 TSX 只挂快捷面板（`nsh/base` 的 `Sheet`，medium / large 两档），经 `host.post("panel.close" / "panel.openApp")` 关闭或打开完整设置。设置 `excludeFromRecents` 和独立的 `taskAffinity`，通过 `PendingIntent.getActivity` 打开。
- 内容按能力显示：电量；降噪分段选择和档位；EQ 预设、游戏模式；流转卡片；「打开完整设置」。未连接耳机时同样显示流转卡片。
- 面板与主界面同进程，复用同一个控制连接；共用 `nsh-miuix` 与业务组件。
- 背景模糊：Android 12（API 31）起，若 `WindowManager.isCrossWindowBlurEnabled()` 为真，窗口加 `FLAG_BLUR_BEHIND`，模糊半径随 Sheet 滑入动画到 32dp，面板开始关闭时（`panel.unblur`）收回到 0；`host.params.blur` 告诉 bundle 遮罩减半、面板底色 0.72 半透明。NSH 的 `backdropFilter` 只能模糊同一窗口内的视图，所以用窗口级模糊。打开期间系统关掉跨窗口模糊（如省电模式）时，面板保持半透明。

## 7. 自研流转

### 7.1 模式

| 模式 | 适用场景 | 切换方式 |
|---|---|---|
| 重连（默认） | 所有型号；i5 用此模式可以保留 LDAC | A 释放音频链路 → B 主动连接 |
| 多点（可选，未做） | 有多点能力、用户愿意放弃 LDAC | 两台设备同时连接；A 暂停，B 播放 |

i5 的多点开关和音频编码耦合（`08 81`）：开启多点就只能用 AAC/SBC，关闭多点才能用 LDAC，用户切换流转模式时 UI 必须说明。

### 7.2 切换时序（重连模式）

```mermaid
sequenceDiagram
  participant B as 目标 B
  participant A as 持有者 A
  participant H as 耳机
  B->>A: Claim(mac)
  A-->>B: Releasing（不持有的答 NotHolding，正在流转中的答 Busy）
  A->>A: 暂停播放，结束控制会话
  A->>H: 断开经典音频链路
  A-->>B: Released
  B->>H: 主动连接，设为默认输出
  alt 成功
    B->>A: Done
  else 失败或超时（8 s）
    B->>H: 取消连接
    B->>A: Failed
    A->>H: 重新连接
    A-->>B: Restored(ok)
  end
```

实现在 `crates/rose-handoff`：

- **节点**：每台设备同一时刻只参与一次流转，无论作为 B 还是 A；这期间收到的 Claim 一律回 `Busy`。B 先问自称持有的在线成员，它说不持有（发布的状态可能过期，一台主机只能从自己 App 发布的内容得知自己的链路）再问其余在线成员；一旦有设备回 `Releasing` 就不再等其他设备，连不上和不回答的设备不拖慢切换；没有设备持有时 B 直接连接。MAC 和型号取自名册的耳机表，本机不必先连过。
- **`Host`**：`holding` 查是否持有音频；`release` 先暂停播放，再同时结束控制会话和断开音频，最后等被取代的控制连接连上并自己断开（最多 5 s），再回 `Released`：Linux 持有经典链路时挂起的 `Bearer.LE1.Connect` 会在经典链路断开后立刻连上 i5，把它从 B 手里抢走，而这条连接取消不了；`acquire` 连接并设为默认输出。`Network` 有 `open(peer)`（一条有序的消息对话）和 `set_members`（接受哪些主机的连接）。
- **超时**：首个回答 5 s，A 释放 12 s，B 连接 8 s，A 等 Done 为"连接超时 + 释放超时 + 5 s"，B 等 Restored 15 s。对话中断（例如 B 的进程退出）按 Failed 处理，A 重新连回；认领对话被丢弃时持有方同样连回。认领方的连接尝试超时后仍可能在寻呼耳机，所以失败后先 `release`，再通知持有方 `Failed`；A 的等待包含这次释放，不会在 B 断开期间开始重连。
- **事件**：`In(Switched)` 切到本机，带上一个持有者和释放 / 连接耗时；`Out` 已切走；`Restored` 对方没连上、本机已连回；`Failed` 本机 claim 失败。通知文案由这些事件生成。
- **仲裁**：只有手动触发，先到的请求先处理，后到的回 `Busy`。时间戳、优先级和冷却时间留到自动流转时再加。
- **控制连接跟随音频**：BLE 控制会话由当前持有音频的设备掌握；i5 同时只接受一个 BLE 控制连接，所以这条限制保留。
- **不锁定回连**：i5 在一端持有音频时拒绝另一端（`br-connection-busy`），任一端手动断开后 30–40 s 内不回连任何一端（`hardware-log.md`「蓝牙基线」），所以 A 释放时只断开，不禁止回连；若观察到宿主自己回连（例如 Android 的自动重连）再加锁定。
- **触发**：手动入口有托盘、通知 Action、快捷面板、设备列表的流转卡片；全局快捷键和融合设备中心入口未做。自动触发（本机开始播放、来电、用户在本机操作）留到第二期。

### 7.3 组网：iroh

- **传输**：iroh 1.5（QUIC），预设 `presets::N0`。只凭公钥拨号：n0 的 DNS 发现和中继负责找路径，同一局域网内直连，跨网络时先尝试 NAT 打洞，失败再走中继。两台设备之间一条 QUIC 连接，每个对话（同步对话或一次 claim）是其中一条双向流，传带长度前缀的 JSON 消息（ALPN `openrose/handoff/2`）；只接受名册里主机的连接。对端会用同一条连接反向发起对话，所以出站连接同样接受对端的双向流。拨号不持有连接缓存的锁，离线成员的拨号不阻塞其他对话；对同一成员同时发起的两次拨号各建一条连接，缓存保留后建的一条。
- **本地网络权限**：Android 17 起，targetSdk 37 的应用访问局域网地址（收发 UDP、TCP 连接）要有运行时权限 `ACCESS_LOCAL_NETWORK`，缺了系统直接丢包，iroh 的局域网直连没有回应，不报错。它在 `app/nsh.json` 的 `android.permissions` 里声明，与蓝牙同属 `NEARBY_DEVICES` 权限组；`nearby_devices_permission()` 在扫描、连接、配对和 claim 前与蓝牙权限一起申请，只在 API 37+ 上申请（更早的系统没有这个权限，一律答拒绝）。同组的蓝牙权限已授予时，安装后它仍是未授予，要申请一次，不弹窗。
- **网络变化**：Android 不让原生代码看到网络变化，iroh 会一直用旧网络的 socket 和 DNS 服务器。`RoseHost` 注册默认网络回调（要 `ACCESS_NETWORK_STATE` 权限），经 `handoff::network_changed` 调用 iroh 的 `Endpoint::network_change()`，同时关闭缓存的连接，下一次对话重新拨号（旧 QUIC 路径上的回复会丢失）。
- **身份与配对**：每台设备一个 ed25519 密钥，公钥即设备 ID。配对用一次性票据，ALPN `openrose/pair/2`：发起方生成 `openrose-pair:<公钥><16 字节密钥>;r=<中继>;i=<地址>…`，有效 10 分钟，只能用一次；扫码方直接拨票据里的地址（不等 DNS 记录，没有外网的局域网也能配对），双方交换名字后各自把对方写进名册。票据带本机全部地址，有数百字符，所以只做扫码和粘贴，二维码用最低纠错级别 `EcLevel::L`。
- **中继**：开发阶段用 n0 的公共中继，发布时自己部署 `iroh-relay`。
- **约束**：iOS 进入后台后收不到请求；桌面端要常驻托盘；Android 开启流转后要保持前台服务。切换延迟主要来自蓝牙重连。

### 7.4 组协议 v2

设计理由见 `adr/0007-handoff-group-protocol.md`。v2 与 `openrose/handoff/1` 不兼容；旧的 `handoff.json` 只保留密钥（设备 ID 不变），设备组作废，所有设备重新配对一次。

| 类别 | 内容 | 谁写 | 合并 |
|---|---|---|---|
| 名册 `Roster` | 成员表 `Member { name }`、耳机表 `Headphone { model, name }` | 任何成员（成员名只由成员自己改；任一主机连上新耳机时登记耳机） | 每个条目带 Lamport 时钟 `Stamp { clock, peer }`，时钟大的胜出，相同时按 `PeerId` 定先后；删除留墓碑 |
| 持有状态 `Vec<Held>` | 本机持有音频链路的耳机，以及它控制会话的快照 `session` | 这台主机自己 | 同一条对话内按序到达，取最新；对话断开即作废 |

- 名册很小，每次变化推送全量。合并满足交换律、结合律和幂等（`roster.rs` 是纯函数，`tests/roster.rs` 用 proptest 测这些性质）。名册的时钟不上线：它总等于最大的条目时钟，收到时据此还原。
- **同步对话**：每台设备主动拨名册里所有离线成员（启动时、名册变化时、某条同步对话断开时、每 30 s、以及网络切换后的 `redial()`），所以从 B 学到 C 之后，A 直接按公钥连 C。双方先互发 `Hello { roster, held }`，之后名册变化时发 `Roster`，持有状态变化时发 `Held`；在线就是这条对话还在。两台设备同时互拨时保留 `PeerId` 较小的一方拨出的那条。claim 每次另开一条对话，第一条消息区分用途。网络切换时缓存的连接先关闭，同步对话随后断开并在断开时重拨。
- **会话快照 `SessionView`**：`DeviceState` 的可序列化投影。型号用 `ModelKey { id, branch }`（`id` 不唯一，OpenFeel 等按广播前缀分支）；不带上报时间（`Instant` 只在本机有意义，收到时记为接收时刻），`pending` 照传；收到后经 `state(at)` 还原成 `DeviceState`，本机不认识的型号还原为 `None`。serde 只加在这一层，`rose-proto` 的枚举在这里各有一份镜像，两个方向都用穷举 `match` 转换，新增变体会编译失败而不是在网上丢失。`Mac` 文本形式 `0A:1B:2C:3D:4E:5F`，不带 serde。
- **成员**：任何成员都能移除任何成员（包括退出），墓碑同步到全组；被移除的主机从名册看到自己的墓碑后清空名册、断开所有对话。被移除时离线的主机回来后照常拨号：成员仍接受名册里有墓碑的主机的连接，回它一份名册（`Roster`）后挂断。
- **持有状态的来源**：应用订阅 `Platform::audio_changes()`，任何来源的音频链路变化都重新发布；只发布本机最近连过的那副耳机。会话状态每次变化也重新发布，`session` 填这副耳机控制会话的快照。节点在 200 ms 内合并推送，耳机增减或 `pending` 变化立即推送。
- **远程控制**（`adr/0010-remote-control.md`）：B 从 A 推送的 `Held.session` 读出 A 上耳机的状态；改设置时另开一条请求对话发 `Command { mac, command }`，A 用本机会话执行，回 `Applied { outcome, log }`（写入结果和写入期间的原始报文，最多 40 行）、`NotHolding` 或 `Busy`（A 正在流转）。B 等回答 10 s，超时按 `unconfirmed` 处理；对话没有回答就关闭，按对方版本过旧处理。可执行的命令只有 `RemoteCommand` 能表示的那些：降噪模式、降噪强度、通透强度、EQ 预设（含"自定义"槽，只选槽不写曲线）、低音增强、空间音频（开关、模式、内容）、游戏模式和寻机；从 `rose_proto::Command` 转换是穷举 `match`。A 的原始日志记下命令来自哪台设备。做不到：持有者离线时的远程控制；iOS 在后台时被控制或被抢；不运行 OpenRose 的设备。
- **风险**：Android 每个成员多一条常驻连接，耗电要实测；组里有别人的设备时要换管理员模型；被移除的成员如果同时改了名且时钟更大，改名会让它重新回到组里（概率很低，未处理）。

### 7.5 应用接线（`app/ext/openrose/src/handoff.rs`）

- **启动**：每个进程启动一次流转节点，跑在 hub 的 runtime 上。Android 由 `RoseHost.start` 启动，系统在没有界面的情况下唤起进程时也能回应 Claim；设备名取"设置 → 关于手机"里的名字，取不到用 `Build.MODEL`。桌面由第一个界面的 `Rose.follow()` 启动，目录用 NSH 的数据目录，设备名用主机名。
- **状态文件** `handoff.json`（权限 0600，先写临时文件再改名，`version: 2`）：本机密钥、名册，以及本机私有的 `control_ids`（`Mac → control` 映射，不进名册，macOS 用它把组内通用的经典 MAC 对应到 CoreBluetooth UUID；缺失时短扫描匹配）。
- **`Host` 适配**（`HubAudio`）：release 依次暂停播放、结束本机控制会话（`hub.disconnect`）、断开音频，并按 `audio` MAC 匹配会话；acquire 先连音频、设为默认输出，然后不等待地启动控制会话（`hub.connect_model`）。Android 的在场事件也会启动或结束会话，`connect_model` 遇到同一地址直接跳过。
- **TSX 接口**：`handoffInvite`、`handoffPair(code)`、`handoffForget(id)`、`handoffClaim()`、`handoffSend(command)`；状态在 `Snapshot.handoff`（本机名字和 id、成员与在线、耳机、持有者、离线的上一个持有者 `holderOffline`、持有者的会话快照 `remote`、是否正在 claim、最近一次流转 `last`、启动失败原因）。`handoffSend` 的结果是 `WriteReport`，另有 `switching`（持有者正在流转或已放手）、`offline`、`outdated` 三种结果，`log` 是持有者这次写入的原始报文。`app/nsh.json` 注册 `openrose-pair` scheme，系统扫码或外链拉起后跳到添加设备页并配对；应用内扫码是 TSX 的扫描配对码页（`app/src/pages/ScanPair.tsx`），相机和解码都来自 nshm `nsh-scanner`（Android Camera2、iOS AVFoundation，rxing 解码），只接受 `openrose-pair:` 开头的码，扫到后把码交给添加设备页配对；入口按 `Scanner.available()` 显示，桌面端没有。手机上（窗口短边 < 600）这一页用页面的 `supportedOrientations` 锁定打开时的方向（竖着进就锁竖屏，横着进就锁横屏），因为 NSH 在 Android 上用 `setRequestedOrientation` 实现页面方向，锁成别的方向会让整个窗口进出各转一次，而 HyperOS 会给每次转屏播放旋转缩放动画、忽略无缝旋转（`hardware-log.md`）；大屏上 Android 16 起会忽略应用的方向锁定，窗口跟着系统转，`nsh-scanner` 按显示旋转重新摆正预览。
- **桌面常驻**（`app/src/app/desktop.ts`）：有已配对设备时 `Application.setQuitMode("explicit")`，关闭主窗口后留在托盘；托盘菜单常驻「将 <型号> 切到本机」，流转结果用系统通知提示（Linux 上通知的应用名是 `nsh`）。
- **Android 待机**：已配对且记住耳机但未连接时，`RoseService` 在静默渠道 `connection_quiet` 运行（不弹超级岛），通知附带「切到本机」按钮；流转完成后发 8 s 自动消失的结果通知。
- **日志**：`rose-handoff` 记录每一步及耗时，`release` / `acquire` 记录暂停、控制会话、音频断开和连上、输出切换的时间点；成功记 `info`，失败和回滚记 `warn`。Android 在 logcat `nsh` 标签下可见；Linux 开发版（`nsh run`）只显示 `warn` 及以上，打包版用 `RUST_LOG` 才能看到 `info`。

## 8. UI

- 桌面端、iOS 和 Android 都使用 NSH mixed 模式（TSX 界面 + Rust nshm）；Android 的系统组件在 Java 组件库里（4.1）。
- 页面：设备列表、设备主页（电量、降噪、EQ，按能力显示）、更多设置（触控、提示音、寻机）、流转（设备组、配对、当前持有者）、诊断（连接信息、通道、问题报告、原始报文日志），以及 Android 快捷面板。
- 检查更新在 TSX（`app/src/state/update.ts`）：启动时每天最多一次查询 GitHub Releases，只提示不安装，渠道默认正式版，可选测试版或每日构建（`adr/0013-update-check.md`）。
- 界面基础控件和界面图标统一用 `nsh-miuix`（HyperOS 4 / Miuix 设计体系，`ThemeScope` 与内置 `miuix-icons-symbol` 可变符号），桌面托盘图标保留 `nsh-icon-lucide`；`app/src/ui/` 保留应用级封装。设计规范见 `app/DESIGN.md`。

## 9. 风险与未完成事项

| 风险 | 应对 |
|---|---|
| 大多数型号没有实机数据 | 设置默认全部可用；写入没生效时提示一键报告，附原始报文（3.4） |
| Windows 主动连接和释放音频依赖非公开路径 | Windows 在流转中先只做释放方，验证通过后再升级 |
| HyperOS 更新导致 Hook 点失效 | 按特征定位，失败时静默退出；通知和面板不依赖 Hook，照常可用 |
| i5 被释放后更长时间、或入盒再出盒时的回连行为未知 | 30–40 s 内已测不回连（7.2）；其余情况实测后回写 7.2 |
| 焦点通知权限 Hook 失效（鉴权位置随插件版本变化） | 判断链见 6.4；备选 Live Update 或代发；最坏降级为普通通知 |
| 小米"自启动"管控拦截唤醒 | 增强模式由系统进程拉起；伴随设备拉起在实测中不受它影响；普通模式下没有引导 |
| HyperOS 冻结只有前台服务的进程：服务启动 3 s 后 SmartPower 判为 idle，GreezeManager 冻结整个 uid，Rust 线程停住 | 首次使用引导用户把省电策略设为"无限制"（4.1，已实测解除）；[待验证] 增强模式由 LSPosed 模块免冻结；[待验证] 保持 BLE 连接时系统是否自动免冻结 |
| 其他厂商（华为、OPPO 等）的后台管控 | 未处理 |

未完成：

- 平台：macOS、Windows 的实机回归（清单见 `research/btleplug-desktop.md` 4 节）；Windows 托盘与全局快捷键；iOS 控制通道（`research/btleplug-desktop.md` 5 节）；macOS 多个同型号耳机的手动关联界面；SPP 真机验证（Android、Linux、macOS、Windows）。
- 流转：远程控制（7.4）；全局快捷键与融合设备中心入口（7.2）；自动流转与仲裁；iOS 的经典地址来源（4.3）。
- HyperOS：「系统原生弹窗」连接提示（6.5）；伪装型号可选（5.2）；模块关闭后 xbt 是否残留状态（按设计不写文件，未实测）。
