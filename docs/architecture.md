# OpenRose 设计方案

OpenRose 是 ROSE / ROSESELSA（弱水时砂）耳机的开源跨平台客户端。它提供三部分功能：

- 常规耳机控制，例如电量、降噪、EQ。
- 在 HyperOS 上通过 LSPosed 接入系统界面。
- 自研的跨设备流转。

协议资料来自研究仓库 `~/Projects/rose_reverse`，主要是 `docs/`、`docs/models/`、`docs/families/`，以及 3.8.0 和 3.8.6 两版的注册清单。本文中标 **[待验证]** 的内容需要实机或逆向确认。确认后要更新本文，并写明证据。

## 1. 目标与边界

| 维度 | 决定 |
|---|---|
| 型号 | RoseLink 3.8.0 和 3.8.6 两版的耳机配置合起来共 **49 个**。按协议族分：F8 6 个，ZT 3 个，RS Common 8 个，RS Common V2 32 个。3.8.6 移除的 Magician 也保留。AURAMIC 麦克风和 USB Audio 设备不在本期范围 |
| 平台 | Android、iOS、Windows、macOS、Linux |
| 控制通道 | 全部型号都以 BLE GATT 为主通道。配置里允许 SPP 的型号，可以把 SPP 作为备选。i5 只能用 BLE |
| 首发型号 | EarFeel / EarFree i5（ZT 协议，`Zt229Sender`）。它是唯一做过实机读取验证的型号 |
| Android 增强 | 测试机是 HyperOS 4，已 root，装了 LSPosed。LSPosed 模块和应用打在同一个 APK 里 |
| 流转 | 自研，同时支持局域网和跨网络 |
| UI | NSH（Native Shell）。先做技术验证，见第 10 节，通过后才正式采用 |

## 2. 总体架构

```mermaid
flowchart TB
  subgraph Core["Rust 核心（所有平台共用）"]
    REG[rose-registry<br/>49 个型号能力表，生成代码]
    PRO[rose-proto<br/>F8 / ZT / RSC / RSCv2 编解码]
    SES[rose-session<br/>队列、初始化、补查、状态仓库]
    HO[rose-handoff<br/>iroh、配对、仲裁、状态广播]
    REG --> SES
    PRO --> SES
    SES --> HO
  end
  subgraph Plat["平台适配（trait 实现）"]
    BT[BleTransport<br/>btleplug / Android BLE]
    AL[AudioLink<br/>主动连接、释放、拦截回连]
  end
  SES --> BT
  HO --> AL
  subgraph Shell["外壳"]
    DESK[NSH mixed<br/>macOS / Windows / Linux / iOS]
    AND[Android：nsh package APK<br/>NSH + nshm + Java 组件 aar]
  end
  DESK --> Core
  AND --> Core
```

基本原则：

1. 业务逻辑全部写在 Rust 里。平台层只实现 `BleTransport` 和 `AudioLink` 两个 trait。UI 只负责显示状态和发送语义命令。
2. **同一副耳机在同一时刻只能有一个控制连接。** 这个连接由该设备上的 OpenRose 会话持有。Hook、通知、快捷面板、主界面都必须通过它来读写耳机。
3. UI 外壳可以整体替换。如果 NSH 不合适，只需重写外壳，核心不受影响。

### 2.1 仓库结构

```text
openrose/
  crates/
    rose-proto/        纯编解码，不做 IO；按协议族分模块，留型号覆写钩子
    rose-registry/     由 rose_reverse 的 JSON 生成的型号表（xtask 生成后提交入库）
    rose-session/      会话引擎：发送队列、初始化序列、补查、状态仓库、能力判定
    rose-handoff/      流转：身份、配对、iroh 通信、仲裁状态机
    rose-platform/     BleTransport + AudioLink 的 bluez / winrt / apple 实现
  app/                 NSH TSX 界面（nsh.json、shadcn-nsh Apple 主题、页面、DESIGN.md）
    ext/openrose/      NSH 模块，把核心能力暴露给 TSX；Android 上同时提供 JNI 入口
  android/             Java 组件库（aar）：前台服务、快捷面板 Activity、
                       CompanionDeviceService、BLE GATT 封装、LSPosed 模块
  fixtures/            从 rose_reverse 提取的报文、期望状态向量、validation.toml
  xtask/               注册表代码生成、Android bundle 构建
  docs/                本文、平台验证记录、架构决策
```

## 3. Rust 核心

### 3.1 rose-registry：数据驱动的型号表

- 输入是 `supported-devices-3.8.6.json`，再加上 3.8.0 独有的 Magician。表由 xtask 生成为 Rust 代码，运行时不解析 JSON。
- 每个条目包含：
  - 识别前缀。按前 12、8、6 个十六进制字符依次做最长匹配。manufacturer 数据要按 company ID 加 payload 规范化，例如 i5 的 company ID 是 `0x5352`，payload 前缀是 `00010001`。
  - 协议族和 Sender 变体。
  - 电量槽位语义：左、右、盒，或者单体设备复用 charge 槽。
  - 能力清单、枚举线值映射、固件门槛、初始化查询序列。
- 同名的硬件分支各自是独立条目，例如 CERAMICS-MK2 的标准版、8912F 和 5736。

### 3.2 rose-proto：协议族编解码

- 每个协议族实现同一套接口：`encode(Command) -> Frame` 和 `decode(&[u8]) -> Vec<Event>`。
- `Command` 和 `Event` 都是语义层的类型，例如 `SetAnc(Mode)`、`Battery { left, right, case }`。线值映射来自能力表。例如 i5 的开关 `00` 表示开、`01` 表示关；档位 1/3/5 对应线值 0/1/2；盒电量 `FF` 表示没有提供。
- 型号差异用覆写钩子处理，例如：
  - EXPLORER 的 ANC 映射；
  - EarFree i3 的隐藏搜索，写入值和回读值不对称；
  - HeadFeel 的寻机停止命令；
  - CERAMICS 的 ROCK 线值。
- 遇到无法识别的字段时保留原始字节，作为 `Event::Unknown` 上报，不能丢弃。

### 3.3 rose-session：会话引擎

- 一个 FIFO 发送队列。每条命令发出后，先等底层写入完成，再留出发送间隔（i5 是 100 ms）。"写入完成"和"设备确认"要分开建模。
- 初始化序列由能力表决定。RS Common V2 使用按型号生成的 `FA` 查询；缺失的可见字段每 1800 ms 补查一次，最多四轮。
- 连接状态分四级：链路已连接 → 已订阅通知 → 收到首个回包 → 各字段已加载。
- 断线后清空队列。设置命令不会自动重发。

### 3.4 验证分级

每个"型号 × 能力"组合都标一个验证等级：`静态` → `已读取` → `已写入` → `已确认生效`。等级记录在 `fixtures/validation.toml` 里，每次实测后升级。

- 只有 `静态` 等级的写操作，在 UI 上显示"实验性"标记。
- 第一次连接只有静态数据的型号时，提示用户打开原始报文日志，方便反馈。
- 任何界面都不能把"写入成功"表述成"设备已执行"。

当前状态：只有 i5 在 Linux 上完成了初始化读取。全部型号的设置命令都还停留在 `静态`。

## 4. 各平台方案

| 平台 | 外壳 | BLE 控制 | 音频链路：主动连接 | 音频链路：释放 | 后台常驻 |
|---|---|---|---|---|---|
| Android | `nsh package` APK（同一个 `libnsh.so` 含 nshm）+ Java 组件 aar | Android BLE API，Rust 经 JNI 调用 | `BluetoothA2dp/Headset.connect`，由 Hook 在 `com.android.bluetooth` 里执行 | 断开，并临时把连接策略设为禁止 | 按需启动前台服务 |
| Linux | NSH mixed | btleplug（BlueZ） | `Device1.Connect` | `Disconnect`，OpenRose 拦截自动回连 | 托盘 |
| macOS | NSH mixed | btleplug（CoreBluetooth） | `IOBluetoothDevice.openConnection` | `closeConnection` | 托盘 |
| Windows | NSH mixed | btleplug（WinRT） | [待验证] 音频端点 `KSPROPERTY_ONESHOT_RECONNECT` | [待验证] `KSPROPERTY_ONESHOT_DISCONNECT` | 托盘 |
| iOS | NSH | btleplug（CoreBluetooth） | 不能 | 不能 | 受限 |

iOS 可以完整控制耳机，也能查看流转状态、远程让其他设备释放耳机，但不能主动抢占音频。[待验证] 如果 i5 被释放后会自动回连最近使用的设备，iOS 也能作为流转目标。

### 4.1 Android：`nsh package` 加 Java 组件库

最初的方案是自建 Gradle 宿主、嵌入 `nsh.aar`、经 uniffi 调 Rust。`nsh.aar` 只能运行 TSX，不能加载我们自己的 nshm，那样 TSX 和 Kotlin 之间要多一层 `host.call` 桥，会话层还得为 Android 另抽一个 crate。2026-12-01 的 spike（`spikes/nsh-android-package/`）证明 `nsh package` 足以承担这些系统组件，所以改为：

- 用 `nsh package --target android` 打 APK。我们的 nshm 和 NSH 链接进同一个 `libnsh.so`，桌面端的 `openrose` 模块、hub 和 TSX 在 Android 上原样运行。
- 系统必须用 Java 实现的部分放在 `android/` 的 Java 组件库里，经 `nsh.json` 的 `android.libraries` 打进 APK：前台服务、CompanionDeviceService、快捷面板 Activity、BLE GATT 回调、LSPosed 入口。aar 清单里的组件和权限会合并进 App 清单，jar 里的 `META-INF/xposed/*` 会放到 APK 根目录。用 Java 而不用 Kotlin，免得再带上 `kotlin-stdlib`。
- Java 调 Rust：nshm 导出 `Java_…` JNI 函数（`System.loadLibrary("nsh")` 后可用）。Rust 调 Java：用 JNI 回调 Java 对象。
- 前台服务可以在没有任何界面的情况下启动 Rust 核心。主界面和快捷面板是同一进程里各自的 `NshView`，读写的是服务启动的那一份会话，满足"唯一控制连接"。
- 快捷面板 Activity 自己创建 `NshView`，运行同一个 bundle，用 `host.params` 区分面板模式。

### 4.2 Linux 后端：btleplug 与 bluer

- 现在：`rose-platform` 的 Linux 后端用 btleplug 做扫描和 GATT。btleplug 没有封装 `org.bluez.Bearer.LE1`，所以只连 BLE 的调用由 `crates/rose-platform/src/linux/bearer.rs` 用 `dbus` crate 直接发（btleplug 本身已依赖它）。
- 以后：换成 BlueZ 官方的 Rust 绑定 `bluer`。它支持 RFCOMM，SPP 型号需要；btleplug 只有 BLE。在开始做 SPP 型号时再换，现在只有 BLE 型号，换了没有收益。
- `bluer` 0.17.4 同样没有封装 `Bearer.LE1`，换过去后只连 BLE 仍要自己发 D-Bus 调用。`bluer` 也基于 `dbus` crate，`bearer.rs` 的做法可以照搬。
- 不引入 `zbus`，避免同一进程里出现第二套 D-Bus 栈。

## 5. HyperOS 集成（LSPosed）

```mermaid
flowchart LR
  SYS[HyperOS 耳机卡片 / 设置 / 融合设备中心] --> HK[Hook<br/>com.xiaomi.bluetooth<br/>com.milink.service<br/>com.android.bluetooth<br/>com.android.systemui]
  HK -->|AIDL，校验调用方 UID| SVC[OpenRose 前台服务<br/>唯一控制连接]
  SVC --> CORE[Rust 核心]
  CORE --> SVC
  SVC -->|状态回调| HK
```

| 层 | 作用 | 所在进程 |
|---|---|---|
| 唤醒 | 识别出弱水耳机的音频链路连接后，用显式 Intent 拉起 OpenRose 前台服务 | `com.android.bluetooth` |
| 识别 | 把弱水耳机伪装成受支持的小米耳机，映射到能力最接近的小米型号 | `com.xiaomi.bluetooth` |
| 数据 | 系统读电量、降噪状态时，返回 OpenRose 缓存的真实值 | `com.xiaomi.bluetooth` |
| 指令 | 拦截系统发给小米耳机的控制指令，翻译成语义命令，交给前台服务执行 | `com.xiaomi.bluetooth` |
| 流转入口 | 融合设备中心的流转入口改为调用 OpenRose 流转，不使用小米的后端 | `com.milink.service` |
| 音频链路 | 执行主动连接、释放，以及禁止回连 | `com.android.bluetooth` |
| 焦点通知权限 | 只对 OpenRose 包名放行焦点通知 / 超级岛权限 | `com.android.systemui` |

规则：

- Hook 不直接连接耳机，所有读写都通过 OpenRose 前台服务完成。
- Hook 点用 DexKit 按方法签名和字符串常量定位，不写死混淆后的类名。每个 HyperOS 版本维护一份特征表。
- Hook 失败时静默退出，并记录日志，不能导致系统组件崩溃。
- 以上调用链在 HyperOS 4 上都还没有验证。第一步工作是从测试机拉取这几个系统包，逆向出耳机识别、卡片数据、融合设备中心设备列表和焦点通知权限判断这四条调用链。

## 6. 连接通知、超级岛与快捷面板

依据：[小米超级岛开发指南](https://dev.mi.com/xiaomihyperos/documentation/detail?pId=2131)（2026-11-24 版）。超级岛就是在普通 Android 通知上附加扩展字段。不支持超级岛的系统会忽略这些字段，按普通通知显示，所以所有 Android 共用一套代码。

### 6.1 发送方与唤醒

**通知始终由 OpenRose 发送。** 被 Hook 的应用只负责在耳机连上时唤醒 OpenRose。不让被 Hook 的应用发送通知，原因如下：

- 电量和降噪状态必须通过 BLE 私有协议读取。在系统进程里跑协议会违反"唯一控制连接"原则，还可能让系统组件崩溃；向 OpenRose 要数据的话，OpenRose 照样要启动。
- 点击通知打开的快捷面板本来就属于 OpenRose。
- 在系统通知设置里，通知应该显示在 OpenRose 名下，用户可以单独管理；普通安卓也能用同一套代码。

```mermaid
flowchart LR
  E[耳机音频链路连上] --> M{装了 LSPosed 模块?}
  M -->|是| H["com.android.bluetooth 中的 Hook<br/>识别为弱水耳机 → bindService / startForegroundService"]
  M -->|否| C["CompanionDeviceManager<br/>设备出现 → 系统绑定 CompanionDeviceService"]
  H --> S[OpenRose 前台服务<br/>发通知 → 建立 BLE → 原地更新通知]
  C --> S
  S --> D[耳机断开 → 停止前台服务，进程可被回收]
```

- **增强模式**：由常驻的系统进程负责拉起 OpenRose。[待验证] MIUI 的"自启动"管控是否会拦截。
- **普通安卓**：首次配对时建立 CompanionDeviceManager 关联，并调用 `startObservingDevicePresence`。关联过的应用可以从后台启动前台服务。在小米系统上没有装模块时，需要引导用户开启"自启动"。[待验证] 用经典蓝牙地址做 presence 检测是否可靠。
- 耳机断开后停止前台服务。只有开启"流转"且需要接收其他设备请求时，才保持常驻。
- 前台服务类型声明为 `connectedDevice`（Android 14+）。在 Android 13+ 上申请 `POST_NOTIFICATIONS`。

### 6.2 通知时序

```mermaid
sequenceDiagram
  participant BT as 系统蓝牙
  participant S as OpenRose 前台服务
  participant C as Rust 核心
  participant N as NotificationManager
  participant P as 快捷面板 Activity
  BT->>S: 音频链路已连接（经典 MAC 已映射到型号）
  S->>N: 通知 v1：连接中
  S->>C: 建立 BLE 会话，执行初始化查询
  C-->>S: 电量、降噪状态
  S->>N: 用同一个通知 ID 更新为 v2
  N->>P: 点击通知或超级岛
  P->>S: 读状态、下发命令（复用同一控制连接）
```

- 第一次通过 BLE 识别出型号后，把"经典 MAC → 型号"的映射保存下来，以后音频链路一连上就能识别。
- 只有一条通知：前台服务自己的通知，放在高优先级渠道 `connection`。连接开始时弹出一次（`onlyAlertOnce`），之后原地更新，不再提醒。连接失败时留一条 10 s 后自动消失的提示；控制连接断开时先等 3 s，只有音频链路（A2DP / HFP）仍然连着才提示，耳机入盒或走出范围时音频一起断，不提示。文字和渠道名跟随 App 内选的语言，不跟随系统语言。原方案是"服务通知 `IMPORTANCE_MIN` + 带超时的连接通知"两条，但 HyperOS 4 会把 `IMPORTANCE_MIN` 的通知完整显示出来，两条内容相同，重复（2026-12-01 实测）。
- 内容变化才更新，两次更新至少间隔 500 ms：Android 对每个 App 每秒约 5 条通知限流，超出的直接丢弃（`NotificationService: Package enqueue rate … Shedding`），会话握手期间的快照很密，第一版的连接通知就是这样被丢掉、8 s 后才出现的。

### 6.3 通知分层

| 层 | 内容 | 生效范围 |
|---|---|---|
| 基础通知 | 标题是型号名，正文是左、右、盒电量；Action 为「切换降噪」「流转到…」；点击打开快捷面板 | 所有 Android |
| `miui.focus.param` → `param_v2` | 焦点通知 `baseInfo` / `hintInfo`；`param_island` 里的大岛和小岛；`aodTitle`；HyperOS 2 用的 `ticker` | HyperOS 2：焦点通知；HyperOS 3+：超级岛 |
| `miui.focus.pics` / `miui.focus.actions` | 电量环图片（`Icon.createWithBitmap` 动态生成）；岛按钮复用基础 Action | 同上 |

超级岛内容 [字段以官方模板库为准]：

- **大岛**：A 区放耳机图标和「L 80% · R 78%」，B 区放降噪模式图标。
- **小岛**：电量较低一侧的电量环。
- **展开态 / 焦点通知**：左、右、盒电量，降噪和流转按钮。
- **属性**：`islandFirstFloat=true`，`updatable=true`；`islandTimeout` 默认 60 s，可在设置里修改。不设置 `filterWhenNoPermission`，这样没有权限时会降级为普通通知。

能力检测按下面顺序进行，结果缓存：

1. `persist.sys.feature.island`
2. `Settings.System` 的 `notification_focus_protocol`（2 = 焦点通知，3 = 超级岛）
3. `content://miui.statusbar.notification.public` 的 `canShowFocus`

### 6.4 权限

第三方应用的焦点通知权限要经过小米审核，OpenRose 拿不到。增强模式下改为在 `com.android.systemui` 里放行 OpenRose 包名，[待验证] HyperOS 4 上具体的判断位置。没有装模块时，通知会自动降级为普通通知。

**备选方案**：如果 SystemUI 的判断点难以 Hook，就由 `com.xiaomi.bluetooth` 代为调用 `notify`（[待验证] 它是否本身带有权限）。数据和 PendingIntent 仍由 OpenRose 提供。

### 6.5 与型号伪装的互斥

型号伪装生效后，系统可能会自己弹出小米耳机的连接弹窗或超级岛，和我们的通知重复。设置里提供「连接提示」选项：OpenRose 超级岛（默认）/ 系统原生弹窗 / 关闭。选「系统原生」时，OpenRose 不发连接通知。默认选 OpenRose，是因为它不依赖伪装。

### 6.6 快捷面板

- 独立的 `QuickPanelActivity`：透明主题，内容从底部以 Sheet 形式弹出，下拉或点击空白处关闭。设置 `excludeFromRecents`，并使用独立的 `taskAffinity`。通过 `PendingIntent.getActivity` 打开。
- 面板内容按能力表动态显示：
  1. 左、右、盒电量；
  2. 降噪分段选择，以及档位滑块；
  3. EQ 预设、游戏模式；
  4. 流转目标列表；
  5. 「打开完整设置」。
- 面板绑定前台服务，复用同一个控制连接。
- 面板与主界面共用 `shadcn-nsh` 与业务组件。NSH 冷启动性能见第 10 节第 5 项。

## 7. 自研流转

### 7.1 模式

| 模式 | 适用场景 | 切换方式 |
|---|---|---|
| 重连（默认） | 所有型号；i5 用此模式可以保留 LDAC | A 释放音频链路并拦截回连 → B 主动连接 |
| 多点（可选） | 有多点能力、用户愿意放弃 LDAC | 两台设备同时连接；A 暂停，B 播放 |

i5 的多点开关和音频编码耦合（`08 81`）：开启多点就只能用 AAC/SBC，关闭多点才能用 LDAC。用户切换流转模式时，UI 必须说明这一点。

### 7.2 切换时序（重连模式）

```mermaid
sequenceDiagram
  participant B as 目标 B
  participant A as 持有者 A
  participant H as 耳机
  B->>A: Claim(nonce, 时间戳)
  A->>A: 仲裁通过 → 暂停播放
  A->>H: 断开 A2DP/HFP，锁定禁止回连
  A-->>B: Released
  B->>H: 主动连接
  alt 成功
    H-->>B: 已连接
    B->>A: Done（A 解除锁定）
  else 超时（默认 8 s，待实测）
    B->>A: Failed → A 重新连回
  end
```

- **仲裁**：按"时间戳 + 设备优先级"决定，并设冷却时间，避免几台设备来回抢。
- **控制连接跟随音频**：BLE 控制会话由当前持有音频的设备掌握，它通过流转网络把电量等状态广播给组内其他设备。[待验证] i5 是否支持多个设备同时建立 BLE 连接；如果支持，可以取消这条限制。
- **触发方式**：第一期只做手动触发，入口有托盘、全局快捷键、通知 Action、快捷面板、融合设备中心。第二期加入自动触发：本机开始播放、来电、用户在本机上操作时。
- 切换结果通过第 6 节的通知显示，例如「已从 MacBook 切到本机」。

### 7.3 组网：iroh

- **传输**：iroh（Rust，基于 QUIC）。同一局域网内直连，跨网络时 NAT 打洞，打洞失败再走中继。
- **身份与配对**：每台设备有一个 ed25519 密钥。首次配对时扫二维码交换公钥，组成设备组，不需要账号系统。
- **中继**：开发阶段用 n0 的公共中继，发布时自己部署 `iroh-relay`。
- **约束**：iOS 进入后台后收不到请求；桌面端要常驻托盘；Android 开启流转后要保持前台服务。切换延迟主要来自蓝牙重连。

## 8. UI

- 桌面端、iOS 和 Android 都使用 NSH mixed 模式（TSX 界面 + Rust nshm）；Android 的系统组件在 Java 组件库里（4.1）。
- 页面：设备列表、设备主页（电量、降噪、EQ，按能力显示）、更多设置（触控、提示音、寻机）、流转（设备组、配对、当前持有者）、诊断（原始报文日志、验证等级），以及 Android 快捷面板。
- 界面基础控件直接使用 `shadcn-nsh`（`github:aningdev/shadcn-nsh`）的 **Apple** 主题（`app/theme.json` 配启动时 `selectTheme(apple)`）；`app/src/ui/` 仅保留应用级辅助封装（`AppBar`、`Page`、`AppIcon`、`confirm`、`motion`），设计规范记录在 `app/DESIGN.md`。

## 9. 路线图

| 阶段 | 内容 | 验收标准 |
|---|---|---|
| 0 | NSH 技术验证（第 10 节） | 五项全部通过，或者决定改用 Flutter |
| 1 | `rose-proto` 四个协议族、`rose-registry` 代码生成、fixtures | rose_reverse 的报文向量测试全部通过；49 个型号都能正确识别 |
| 2 | `rose-session` + Linux 外壳，完成 i5 读写 | 读到 i5 全部初始化字段；降噪、EQ、游戏模式写入后，回读结果和耳机实际行为都一致 |
| 3 | Android 宿主：前台服务、普通连接通知、快捷面板、CompanionDeviceService | i5 读写体验和 Linux 一致；连接后 2 s 内出现通知 [目标]，电量到达后原地更新；在面板里切换降噪，耳机生效、通知同步；杀掉 OpenRose 进程后重新连接耳机，通知仍然弹出 |
| 4 | 流转：配对、手动切换（Android ↔ Linux） | 局域网和跨网络各切换 20 次，记录成功率和耗时；切换结果在通知中显示 |
| 5 | HyperOS 4 Hook：唤醒、识别、电量、降噪、超级岛权限，以及流转入口 | 系统卡片电量与 App 一致；在系统界面切换降噪，耳机生效；显示超级岛大岛和小岛，点击能打开面板；关掉模块后自动降级为普通通知；"连接提示"互斥选项生效；装和不装模块两种情况下，杀掉进程后连接都能弹出通知 |
| 6 | macOS、Windows、iOS 外壳 | 各平台控制可用；完成 Windows 音频链路控制的验证 |
| 7 | 自动流转；按实机反馈逐个提升其他型号的验证等级 | — |

## 10. NSH 技术验证门槛

五项全部通过才正式采用 NSH，任何一项不通过就把外壳换成 Flutter：

1. Linux 上用 NSH mixed 模式加 btleplug 写的 nshm，能读到 i5 电量。
2. 一个 APK 同时包含 NSH 界面、前台服务和 LSPosed 入口，在 HyperOS 4 上能正常加载。
3. Windows 托盘和全局快捷键可用。
4. iOS 能配置 `bluetooth-central` 后台模式，[待验证] `nsh.json` 能否写入 Info.plist 的键。
5. 从点击通知到快捷面板内容画出来，冷启动 ≤ 300 ms [目标，按测试机实测]。超标时先试让面板 Activity 持有一个预热好的 `NshView`；仍然不行，就只把面板改用 Kotlin 原生实现。

## 11. 风险

| 风险 | 应对 |
|---|---|
| 49 个配置里只有 i5 有实机数据 | 验证分级；"实验性"标记；提供原始报文日志，方便用户反馈 |
| Windows 主动连接和释放音频依赖非公开路径 | Windows 在流转中先只做"释放方"，验证通过后再升级 |
| HyperOS 更新导致 Hook 点失效 | 按特征定位，按版本维护特征表，失败时静默退出；通知和面板不依赖 Hook，照常可用 |
| i5 的多设备 BLE 连接和被释放后的回连行为未知 | 阶段 2 / 4 实测，结果回写第 7 节 |
| 焦点通知权限判断位置未知 | 准备 `com.xiaomi.bluetooth` 代发的备选方案；最坏情况降级为普通通知 |
| 小米系统"自启动"管控拦截唤醒 | 增强模式由系统进程拉起；普通模式下引导用户授权 |
| HyperOS 冻结只有前台服务的进程：服务启动 3 s 后 SmartPower 判为 idle，GreezeManager 冻结整个 uid，Rust 线程停住，通知不再更新（2026-12-01 实测） | 普通模式下首次使用引导用户把省电策略设为"无限制"（已实现，见 12.4；实测解除）；增强模式由 LSPosed 模块免冻结 [待验证]；保持 BLE 连接时系统是否自动免冻结 [待验证] |

## 12. 当前进展（2026-12-01）

### 12.1 阶段 0：NSH 技术验证

| 项 | 结果 | 证据 / 剩余工作 |
|---|---|---|
| 1. Linux NSH mixed + btleplug 读 i5 电量 | **通过** | `spikes/nsh-linux-ble/`：`nsh check`、`nsh build`、`nsh test`（7/7）通过。2026-11-30 实机：耳机出盒、手机断开后，扫描到广播（`found_via: advertisement`，重连 1 次）；`cargo run --example read_battery` 读到左 100%、右 100%、盒未上报，回包 `09ff00000101011100000164640000ffe4`；`nsh test Live.test.tsx` 从 TSX 按钮经 nshm 读到同样结果（2.5 s）。此前失败是耳机未唤醒或被手机占用 |
| 2. APK（NSH 界面 + 前台服务 + LSPosed） | **通过** | 2026-11-30，Gradle 宿主 spike（`spikes/android-host/`）在 Xiaomi 14（houji，Android 17，HyperOS `OS4.0.0.27.XNCCNXM`）上：`adb install` 成功；NSH 界面正常绘制，TSX→Kotlin `ping` 往返显示 `pong=true sdk=37`；授予蓝牙和通知权限后前台服务运行（`isForeground=true`，类型 `0x10` connectedDevice，通知已发出）；LSPosed 模块在 scope 的四个系统包中都已加载：`com.android.bluetooth`、`com.xiaomi.bluetooth`、`com.android.systemui`（`am crash` 重启后捕获）、`com.milink.service`（含 `:core`、`:audio`、`:iot`、`crossdeviceservice`、`runtime` 子进程）。2026-12-01，`nsh package` spike（`spikes/nsh-android-package/`，现行方案，见 4.1）在同一台手机上：Java aar 经 `android.libraries` 合并进清单，`META-INF/xposed/*` 在 APK 根目录；进程冷启动、没有 Activity 时，前台服务 8–15 ms 拉起 Rust 核心，Rust 线程回调 Java 更新通知（每次 13–25 ms）；主界面和面板 Activity 与服务同进程，读到同一份 Rust 状态；LSPosed 模块在 `com.xiaomi.bluetooth`、`com.milink.service`、`com.milink.runtime` 中加载（`am crash` 重启后捕获）。HyperOS Hook 参考实现：本地 `~/Projects/OppoPods`（1812z/OppoPods，提交 `c201e25`，`app/src/main/java/moe/chenxy/oppopods/hook/`） |
| 3. Windows 托盘与全局快捷键 | **未验证** | 本机无 Windows |
| 4. iOS 蓝牙后台模式 | **文档确认可行** | NSH 打包文档：`nsh.json` 的 `ios.infoPlist` 可写任意非 NSH 保留键，`UIBackgroundModes` 数组会合并。待 Mac 上 `nsh package --target ios` 核对 |
| 5. 快捷面板冷启动 ≤ 300 ms | **通过** | 2026-12-01，`nsh package` spike：前台服务在运行，面板 Activity 自建 `NshView`，`am start -W` 5 次 TotalTime 96–160 ms（WARM）。同日正式面板（Xiaomi 14）：从通知点开，窗口首帧 49–58 ms（5 次 `Displayed`）；录屏逐帧看，通知栏响应点击后约 123 ms 面板标题和"加载完成"画出，约 365 ms 上滑动画结束。通知只在前台服务运行时存在，那时进程一定在，所以"进程不在时点通知"的冷启动不会发生 |

NSH 使用中的问题：首次 `nsh check` / `nsh test` 各需约 2 分钟编译，之后 0.1–0.5 s；真实 BLE 测试要显式加长 `test()` 和 `waitFor` 超时；debug APK 149 MB（`libnsh.so` 每 ABI 36–59 MB），发布时只打 arm64 或按 ABI 分包。

### 12.2 阶段 1：协议核心

`cargo test --workspace` 全部通过（rose-proto 180、rose-registry 26 + 跨 crate 4）。

- `rose-proto`：四个协议族编解码器（`families/{f8,zt,rs_common,rs_common_v2}`），统一的 `Codec` 接口，无 IO、无依赖。
- `rose-registry`：49 个配置生成 52 个 `ModelSpec`（OpenFeel 按前缀拆 3 个分支、OpenFun 拆 2 个），`identify` 按 12→8→6 最长前缀匹配。`cargo run -p xtask -- gen-registry` 可逐字节重现。
- `fixtures/validation.toml`：49 个型号 × 能力的验证等级；只有 i5 的 14 项为 `read`，其余为 `static`。
- 跨 crate 测试（`crates/rose-registry/tests/codecs.rs`）：每个型号都能构建编解码器和握手；型号表里的每个选项都被对应编解码器接受；i5 实机回包端到端解码为左 100%、右 98%、盒缺失。

唯一有实机数据的是 i5 的 13 条初始化回包。其余族的接收布局都由 RoseLink 的解析偏移推得，下列问题需要实机确认：

| 族 | 待确认 |
|---|---|
| F8 | 没有任何真实 RX 样本；CERAMICS-X/EXPLORER 按键记录的槽位顺序 |
| ZT | i3 降噪回包尾部格式；HeadFeel ANC/通透档位写 01–03、读 00–02 的不对称；i3 隐藏搜索写读极性相反 |
| RS Common | 帧内字段字节位置；触控/佩戴检测 `0` 是否表示开启（与 OpenFun/SportFeel 文档冲突） |
| RS Common V2 | 空间音频、耳道自适应（`33/38/3A/3D`）只有发送格式，回包仍按 `Unknown` 保留 |

编解码器有意偏离 RoseLink 的地方：RoseLink 会把无法识别的值强制归为默认值，这里保留为 `Unknown`；CERAMICS 的 ROCK 回读保留线值 2，不按 RoseLink 折叠为 0。

### 12.3 阶段 2：会话引擎与 Linux 客户端（进行中）

`cargo test --workspace` 全部通过（共 240 项，新增 rose-session 6 + 19、rose-platform 5）；NSH 应用 `nsh check`、`nsh build`（无警告）、`nsh test`（20/20）通过。

- `rose-session`：单任务持有编解码器和链路；FIFO 发送，写完成后等 `write_gap_ms`；握手、缺字段每 1800 ms 补查（最多 4 轮）；写入后 1 s 内等回包，没有就补查一次再等 1 s，结果为 一致 / 不一致 / 未确认；设置命令不自动重发；固件门槛在编码前检查。测试使用模拟链路和暂停时钟，i5 的实机回包可以走到 `Loaded`。
- `rose-platform`（Linux，btleplug）：`scan`、`connect`；移植了 BlueZ 的几个问题处理（重复 Connect 直到控制服务出现、首次写入 `NotConnected` 后重绑一次、断开两次）。
- `openrose` 命令行：`scan`、`read`、`set`，支持 `--json`、`--log`。
- NSH 桌面应用 `app/` + `app/ext/openrose/`：设备列表、设备主页、更多设置、诊断四个页面，界面按 `ModelSpec` 能力生成；`static` 等级的能力显示"实验性"；写入显示等待中，再显示会话给出的结果。

实机情况（2026-11-30，i5 固件 125）：

- 读取：`openrose read auto` 2.3 s 内完成 13 条初始化查询，进入 `Loaded`，无未解码回包。
- 写入：降噪 → ANC、EQ → ROCK、游戏模式 → 开，回读均与请求一致；用户确认 ANC 实际生效。随后恢复为抗风、HIFI、游戏模式关，三条均为 `confirmed`。i5 收到设置后先回一帧 10 字节的写入应答（`0281`、`0683`，与命令同 group/op，无数据），切换降噪后还会多发一帧 10 字节的空 `0602`（长度字段写 14，与实际不符）。ZT 编解码器现在把 10 字节、校验和正确的空帧中 op 最高位为 1 的解码为 `Event::Acknowledged`，其余保留为 `Unknown`；会话层不把应答当作状态。
- 连接方式：最初用 `Device1.Connect`，会把经典音频链路一起连上，耳机每次都播报"connected"，经典与 LE 链路互相干扰，BlueZ 订阅通知卡在 `In Progress`。现改为通过 `org.bluez.Bearer.LE1` 只连 BLE（BlueZ 5.81+，本机 5.87；没有该接口时退回 `Device1.Connect`），断开前先取消订阅，断开也只断 LE；用户确认耳机不再播报。
- 连续连接失败：`LE1.Connect` 在链路刚建立时就返回，有 GATT 缓存时特征立即可见，但在 `Device1.ServicesResolved` 变为 true 之前写入会报 `Not connected`。只在 LE 链路原本未连接时出现，所以表现为间隔很短的连续连接失败。现在连接后等待 `ServicesResolved`（最多 10 s）再绑定；修复后连续 5 次读取全部 `Loaded`，未再触发首帧重绑。

接口改进（2026-12-01 完成）：

| 问题 | 处理 |
|---|---|
| `start()` 返回后才订阅日志，握手最早几帧可能漏记 | `start()` 返回 `(SessionHandle, 日志接收端)`，接收端在会话任务启动前订阅，会话结束时关闭；`SessionHandle::log()` 删除 |
| 时间同步发送 UTC，不是本地时间 | 会话用 `chrono::Local` 取本地时间（Linux、Android、Apple、Windows 都支持），不另设平台接口 |
| V2 缓存的盒电量沿用新回包的时间戳 | `Battery` 每个电量单元是 `Reported<BatteryCell>`，保留的盒电量带原回包的 `at`；命令行在早于本次回包的单元后标 `(cached)`，JSON 带 `cached` 字段 |
| i5 音频模式与多点耦合由应用推断 | `ModelSpec::audio_multipoint_coupled`，即 RoseLink `useAudioModeNotMulDeviceMode`。Blutter 配置里显式传 `true` 的 9 个型号：EARFREE_I5、EARFREE_I3、SPORTFREE、OPENLINK、OPENFUN、OPENFREE、CERAMICS_X、CERAMICS_X_7034、EXPLORER（构造函数默认 `false`）。研究 JSON 没有控件参数，所以清单写在 xtask 里并注明证据。应用只在同时有音频模式和多点两项时显示联动提示，文案不再写死 LDAC / AAC |
| btleplug 在本机 BlueZ 下读不到 RSSI | 原因：BlueZ 停止扫描时会清掉 `Device1.RSSI`，而扫描结果是在 `stop_scan` 之后读的。现在先读设备列表再停止扫描 |

F8 多点状态（2026-12-01 修复）：F8 解码器原来从不发出 `Event::Multipoint`，CERAMICS_X、CERAMICS_X_7034、EXPLORER 的多点开关一直显示"未回报"，补查用满 4 轮。现在对 `audio_multipoint_coupled` 的型号，音频模式回包同时给出多点状态：音频模式为 7 即开启，其他即关闭（RoseLink `_checkValueIsOn`：`audioMode == audioModeIsMulDeviceValue`，F8 配置用默认值 7）。没有实机数据，验证等级仍为 `static`。

### 12.4 阶段 3：Android（完成）

按 4.1 的现行方案：`android/` Gradle 工程产出 Java 组件库 `rose-host-release.aar`，`nsh package` 经 `android.libraries` 合并进 APK（包名 `io.github.dohex.openrose`，targetSdk 37）。

- `RoseBle.java`：LE 扫描、已配对列表、GATT 连接 / 服务发现 / CCCD / 写入；静态方法返回 `null` 或失败原因，结果经 native 回调 `onScan`/`onReady`/`onWritten`/`onNotify`/`onClosed` 交给 Rust。`RoseInitProvider` 在进程启动时把 Context 交给 Rust（`RoseNative.init`），只有服务、没有 NshView 时后端也可用。
- `rose-platform` Android 后端（`android.rs`，`jni` 0.21）：与 Linux 相同的 `scan`/`connect`/`Handle`；连接每次 20 s 超时、最多 3 次；写入等 `onWritten`，5 s 超时。
- `app/ext/openrose`：scan / connect 前申请附近设备权限。

实机（2026-12-01，Xiaomi 14 / HyperOS 4，i5 固件 125）：读取与 Linux 一致；写入降噪 关闭 → 降噪（档位 5）两次均显示"设备已报告新值"，用户耳听确认关闭生效。

连接注意：i5 同时只接受一个 BLE 控制连接，且被连上后不再广播。电脑上 i5 是 Trusted 的已配对设备，耳机一出盒，BlueZ 就在广播窗口内自动连上 LE，手机的直连请求等不到广播，3 次全部超时；断开电脑的 LE 后手机立即连通。手机的经典音频连接不妨碍 LE 控制连接。

阶段 3 第二部分（2026-12-01）：前台服务、连接通知、快捷面板、CompanionDeviceService。

- **会话的归属**：hub 原来跑在主界面那个 NshView 的 tokio runtime 上，界面一关会话就停。现在 hub 有自己的进程级 runtime（2 个工作线程），`Rose` 的异步方法把工作交给它；三路推送改为 `tokio::sync::watch`，每个 NshView（主界面、快捷面板各有自己的引擎）调用一次 `Rose.follow()`，它在该引擎上一直运行，把每路的最新值推给本引擎的监听者。NSH 的 `spawn` 只能在异步模块方法或组件里调用，同步方法（`onState`）和 bundle 顶层都不行（"no reactive runtime"），所以由 `follow` 这个异步方法本身充当推送任务。
- **Java 宿主**（`android/rose-host`）：`RoseHost` 是进程单例，`RoseInitProvider` 在进程启动时创建它，Rust 把每个快照交给 `RoseHost.onSnapshot`；它在连接中 / 已连接时启动 `RoseService`（connectedDevice 前台服务），否则停止；画通知；记住"地址 → 型号"（SharedPreferences）。`QuickPanelActivity` 是透明 Activity，自建 NshView，`host.params.panel` 时 TSX 只挂快捷面板（`nsh/base` 的 `Sheet`，medium / large 两档），经 `host.post("panel.close" / "panel.openApp")` 关闭或打开完整设置。`nsh.json` 为此声明了 `capabilities`；声明后未列出的能力一律拒绝，所以同时列出 App 用到的 `application`（桌面主窗口）、`clipboard`（复制日志）和 `windows`。编译 `QuickPanelActivity` 用 `android/nsh-api` 里按 NSH 0.7.2 签名写的 `NshView` 桩（compileOnly，不进 APK）。
- **在场事件**（`RoseCompanionService`）：HyperOS 4（Android 17）上系统对同一次连接**两个回调都调**：旧的 `onDeviceAppeared` / `onDeviceDisappeared`（耳机以任一方式在场 / 全部离开，含 BLE 附近）和新的 `onDevicePresenceEvent`。两路都交给 `RoseHost`，按地址去重：同一次在场（中间没有"离开"）只连接一次。`onDevicePresenceEvent` 只认经典链路的 `EVENT_BT_CONNECTED` / `EVENT_BT_DISCONNECTED`：i5 一被连上就停止广播，"BLE 消失"会随我们自己的连接一起到来。去重的起因：耳机一直戴着时系统又发了一次"出现"（17:36:16），服务据此重连，撤销了用户在 App 里的手动断开。
- **关联入口**：设备主页"通知 → 连接时通知"开关（Android 13+ 才显示），打开时先申请通知权限，再弹系统确认框；开关显示系统回报的关联状态（`Snapshot.companion`），用户拒绝则保持关闭。
- **界面接上已有会话**：服务连着耳机时打开 App（新的 NshView），直接进入该设备主页，不再停在设备列表重新扫描。

实机（同上设备）：

| 验收项 | 结果 |
|---|---|
| 连接后 2 s 内出现通知 | App 内点连接后 0.11–0.12 s 出现"连接中"通知，前台服务 `isForeground=true`、类型 `0x10` |
| 电量到达后原地更新 | 同一通知 ID 更新为"左 / 右电量 · 降噪模式"，电量变化（89% → 88%）也原地更新 |
| 面板切换降噪，耳机生效、通知同步 | 点通知打开快捷面板；面板里降噪 → 关闭，面板显示"设备已报告新值"，用户耳听确认，通知 0.12 s 后变为"降噪关闭"；再切回降噪（档位 5），同样确认 |
| 杀进程后重连仍弹通知 | 关联后耳机入盒：音频断开，服务自停；结束进程；耳机出盒，系统以 `bound-service RoseCompanionService` 拉起进程。`am kill`（17:31:49.560 拉起，0.1 s 后通知）和更彻底的 `am force-stop`（17:53:24.855 系统事件 → 24.894 拉起 → 25.027 通知，两路回调都到、只连接一次，1.5 s 内电量到达）都通过。中间一轮（只处理新回调的版本）失败：事件已投递但没有连接，当时无日志，原因未完全确定；两路都处理并加日志后通过。入盒后系统对伴随服务的绑定有时 30 s 以上不释放，此时 `am kill` 杀不掉进程 |
| 关掉界面后会话继续 | 连接后按返回退到桌面，服务保持会话；再打开 App 直接是设备主页，电量是实时值；在 App 里手动断开，服务停止、通知消失 |

Linux 回归（hub 改为自有 runtime 后）：真实 nshm 的无界面测试在本机 BlueZ 上扫描、连接、`加载完成`（左 86% / 右 88%）、断开，8.8 s。

**首次使用引导：省电策略**（2026-12-01）

- **判断**：HyperOS 的"省电策略：无限制"就是把 App 加进 deviceidle 的用户白名单（`dumpsys deviceidle whitelist` 出现 `user,<包名>`），所以用公开的 `PowerManager.isIgnoringBatteryOptimizations` 判断。伴随设备关联（`REQUEST_COMPANION_RUN_IN_BACKGROUND`）在 HyperOS 上**不会**把 App 加进白名单（关联存在时实测不在名单里）。只在 `Build.MANUFACTURER` 为 Xiaomi 时判断，其他系统前台服务不会被冻结，快照里没有这个字段。
- **打开设置**：标准的 `ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`（`package:` URI，需声明 `REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`）在 HyperOS 上由安全中心的 `PowerDetailActivity`（优先级 999）接管，直接打开本 App 的省电策略页；普通安卓上是系统的"停止优化"确认框。无人处理时改开电池优化列表。
- **数据流**：`RoseHost` 在进程启动时和每个 Activity 回到前台时检测，结果有变化才经 `nativeSetBatteryRestricted` 交给 hub，进入 `Snapshot.batteryRestricted`，用户从设置页返回后 App 立刻更新。TSX 调 `Rose.openBatterySettings()`（API 版本 2）。
- **界面**：受限时设备主页顶部显示引导（"去设置" / "不再提示"，后者存在 `Storage` 的 `batteryGuideDismissed`）；"通知"卡片里常驻"后台运行"一行，显示当前状态，受限时带"设置"按钮。

实机（同上设备）：主页显示引导，点"去设置"打开 OpenRose 的省电策略页，用户选"无限制"后返回，引导消失，卡片显示"省电策略为无限制"，`deviceidle` 用户白名单里出现 `io.github.dohex.openrose`。连着 i5 回到桌面 20 s：GreezeManager 先触发 `triggerQuickFreezeMode … reason = quit`，随后 `updateFreezeOp: uid=10481 discarding … NO_RESTRICT_APP`，没有冻结；进程状态 `S`，前台服务仍在。

**收尾**（2026-12-01）：

- 断开提示：见 6.2。`RoseHost` 常驻 A2DP / HEADSET 的 profile 代理，控制连接 `lost` 后 3 s 查音频链路。实机（关掉"连接时通知"、没有关联时入盒）：LE 20:55:06.97 断，音频 0.37 s 后断，3 s 后判定"随音频一起断"，没有提示。有关联时系统的"离开"事件先到（音频断开前 0.12 s），会话正常结束，本来就不提示。
- 通知语言：TSX 在启动和切换语言时调 `Rose.setLanguage`（API 版本 3），`RoseHost` 存进 SharedPreferences（系统先于界面拉起进程时也用它），用 `createConfigurationContext` 取对应语言的字符串，并重建渠道改名。实机（系统语言英文）：中文 `左 97% · 右 97% · 风噪`、渠道"耳机连接"；切到英文 `L 97% · R 97% · Wind`、"Headphone connection"；切回中文恢复。
- 快捷面板冷启动：见第 10 节第 5 项。

未做 / 已知问题：通知没有操作按钮（「切换降噪」留到超级岛那一步）；App 图标仍是 NSH 默认图标；在场去重（重复"出现"不重连）只有日志证据，没有构造出重复事件实测；控制连接断开而音频仍在的"真断开"提示没有实测（构造不出），只按逻辑；音频链路按控制地址查，经典地址与 BLE 地址不同的型号会被当作"音频已断"而不提示；电脑的 BlueZ 仍会在耳机出盒时抢 LE（i5 是电脑上 Trusted 的已配对设备），第 3 项实测时在电脑上用脚本随时断开它。省电引导只在小米系统上出现，其他厂商（华为、OPPO 等）的后台管控未处理；小米系统的"自启动"开关没有引导（伴随设备拉起在实测中不受它影响）。
