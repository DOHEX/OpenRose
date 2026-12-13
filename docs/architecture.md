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
    REG[rose-proto::models<br/>49 个型号的型号表，生成代码]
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
    rose-proto/        纯编解码，不做 IO；按协议族分模块；models 为由 rose_reverse 的 JSON
                       生成的型号表（xtask 生成后提交入库）
    rose-session/      会话引擎：发送队列、初始化序列、补查、状态仓库、能力判定
    rose-handoff/      流转：身份、配对、iroh 通信、仲裁状态机
    rose-platform/     BleTransport + AudioLink 的 bluez / winrt / apple 实现
  app/                 NSH TSX 界面（nsh.json、shadcn-nsh Apple 主题、页面、DESIGN.md）
    ext/openrose/      NSH 模块，把核心能力暴露给 TSX；Android 上同时提供 JNI 入口
  cli/                 命令行客户端（openrose）：扫描、读状态、改配置
  android/             Java 组件库（aar）：前台服务、快捷面板 Activity、
                       CompanionDeviceService、BLE GATT 封装、LSPosed 模块
  fixtures/            网站用的型号目录 models.toml（由型号表生成）
  xtask/               型号表代码生成、Android bundle 构建
  docs/                本文、平台验证记录、架构决策
```

`xtask check` 对 Android 目标跑 clippy 时设置 `CC_aarch64_linux_android` 等：`ring` 为目标编译 C，`nsh-platform-android` 是被 clippy 链接的 `cdylib`，两者都要 NDK 的 clang，不能用主机 `cc`。

## 3. Rust 核心

### 3.1 rose-proto::models：数据驱动的型号表

- 输入是 `supported-devices-3.8.7.json`；3.8.6 和 3.8.0 的数据只用于 `seen_in`，以及仅 3.8.0 有的 Magician。表由 `cargo xtask gen-models` 生成为 Rust 代码，每条 spec 同时是一个具名常量（如 `EARFREE_I5`、`OPENFREE_0B0A0A0D`），测试直接用它们；运行时不解析 JSON。型号表和编解码器在同一个 crate，协议族的测试用的就是发布的数据。
- 每个条目包含：
  - 识别前缀。按前 12、8、6 个十六进制字符依次做最长匹配。manufacturer 数据要按 company ID 加 payload 规范化，例如 i5 的 company ID 是 `0x5352`，payload 前缀是 `00010001`。
  - 协议族，以及族内的 RoseLink 类：ZT 的 Sender（`Zt219` / `Zt229` / `Zt231`），F8 的接收处理组（Agate / CeramicsX / Explorer），RS Common V2 的接收处理器（SpeakFeel 的 `SpeakfreeReceiveHandler` 只接受型号音频列表内的值）。编解码器按这个字段分支，不按型号 id。
  - 电量槽位语义：左、右、盒，或者单体设备复用 charge 槽。
  - 能力清单、枚举线值映射、固件门槛、初始化查询序列。
  - `sendInitCommands` 在握手查询之后的附加写入（`InitExtra`）：BudsFree 写死 `SS = 05` 的一帧，Cambrian、Cambrian S 和 RS1 500 ms 后重发 `getInfo`，OpenFeel 补查音频（`2B`），OpenLink 补查增益（`45`）。
  - 查找设备可用的目标（`find_targets`），按 RoseLink 3.8.7 寻机页 `NormalEarFindPageState` 生成：该页按 `CommonUtil.checkIsTws()`（`app_type` 是否为 `tws`）分支，TWS 型号可以分别响左耳、右耳或两只；其余型号（头戴和单体设备）只有一个响铃按钮，ZT 家族和初代 SWIFT 发 `setFindDeviceLeft`，其他发 `setFindDeviceBoth`。Cambrian S 的寻机组件本身也只有整机开始和停止。界面在只有一个响铃目标时显示一个"开始响铃"按钮。
- 同名的硬件分支各自是独立条目，例如 CERAMICS-MK2 的标准版、8912F 和 5736。
- 有自定义 EQ 的型号，EQ 预设表里由 xtask 补一项 `customCurve`：RS Common V2 是 4，HeadFeel 是 3，也就是 RoseLink `setEqCustom` 的第一帧（`2a 04` / `02 81 03`）。RoseLink 的预设表不含这一项，它的自定义曲线在单独页面里。曲线有固件门槛的型号，这一项用同样的门槛。[待验证] 切到别的预设再选回"自定义"时，耳机是否仍用之前写入的曲线。
- RoseLink 3.8.7 共 51 个配置（3.8.6 新增 6 个，Magician 仅 3.8.0 有；3.8.7 新增 EarFeel i7s 和 RS1，并保留 3.8.6 的全部配置）。OpenFeel 和 OpenFun 按前缀分支拆成多条 spec，每个前缀一条（来源 `rose_reverse` 的 `docs/3.8.6-model-delta.md`）。
- 识别向量：i5 广播 company ID `0x5352`，payload `00 01 00 01 …`（`rose_reverse` `docs/families/zt.md`）；HeadFeel 共用 company ID，payload 前缀是 `00 02 00 02`。OpenFeel 三个分支前缀是 `0b0a0a0b` / `0b0a0a0c` / `0b0a0a0d`（`docs/models/openfree-protocol.md`），相邻前缀属于其他型号（`0b0a0a0e` 是 OpenFun）。RS Common（`0a0b0a0b`）和 RS Common V2（`0a0b0a0c`）本身不入表，`0a0b0a0d` 属于 KY01。
- 初始化查询：RoseLink 默认 `getInfo` 查 29 个 id（升序）；Magician 仅 3.8.0；Hyacinth 把 `queryInfoByFeatures` 覆写为 false。其余型号的查询列表以固件查询（`0D`）开头。
- 能力细节（来自 RoseLink 配置，各自在 xtask 里注明来源）：
  - i5：EQ 预设 POP / HIFI / ROCK / LIGHT = 0..3；音频模式 AAC/SBC = 0、LDAC = 1；`useAudioModeNotMulDeviceMode=true`，音频模式与多点耦合（`docs/models/earfeel-i5-protocol.md`、`docs/families/zt.md`「音频、多点和寻机」）。
  - ZT 触控动作码：none = 6、vol− = 1、vol+ = 0、play = 5、prev = 2、next = 3、anc = 7、assistant = 4。HeadFeel 触控：电源键单 / 双 / 三击，ANC 键双 / 三击（`docs/models/headfeel-protocol.md`）。
  - OpenFeel：LDAC 在 b / d 分支，LHDC 在 c / d 分支，「无」触控动作只在 d 分支。OpenFun 的触控总开关只有 `0b0a0a10` 有。
  - Swift 2 的「功能 −/+」和 Cambrian 的「音量 −/+」是普通左右分组；F8 AGATE 两侧都是单击 / 双击 / 长按。
  - 3.8.6 去掉了 `CERAMICS_U_HSC_2710`、`CERAMICS_MK2_5736` 分支的固件门槛；自定义 EQ（154）同时门控「选自定义槽」；MK2 5736 没有充电槽（`rose_reverse` `analysis/v2_capabilities.md`）。
  - EarFeel iE2 的提示音 widget 自 3.8.7 起设 `supportClose`；SPEAKFEEL 有触控板但握手不含 `07`（没有总开关）；MK2 的音频列表在 RoseLink 里用代码构建，由 registry 解析。
- xtask 生成规则：
  - `controls` 对应 RoseLink 传给各控件的内容（`rose_reverse` `analysis/roselink/registry.py`）；RoseLink 运行时才构造的少数列表由 codegen 补，各自注明来源。
  - 只收 `kind == earphone` 的型号：排除 UNKNOWN、RS_COMMON、RS_COMMON_V2（kind 为 generic）、AURAMIC（microphone）、RZ_200GT（usb_audio）。
  - 固件：各族初始化都查固件（F8 `getVersion`、ZT `0d01`、RS Common / V2 在 `getInfo` 里的 `0D`），ZT i3 例外，它「没有 getVersion」（`docs/models/earfree-i3-protocol.md`「初始化」）。
  - 降噪：只有 ANC 的条是纯开关（`setNoiseModeAnc` / `setNoiseModeNormal`，`docs/families/rs-common-v2.md`「控件与命令」），没有列表，codegen 补 `anc` / `normal`。
  - 触控页总开关：仅当 RoseLink 的 `touchInfo` 以 `showSwitch` true 构造 `RTouchInfoModel` 时存在（注册表 `touch_show_switch`）；OpenFun 按前缀在运行时决定（null，见 `branch_variants`）。V2 握手随之去掉 `07` 查询。
  - 低音：bass-plus 条，或 OpenFeel MK2 的「响度增强」EQ 预设，各有自己的级数（`bassLoudnessBoostValue`）。
  - Astro X 在 `getInfo` 后需要主机时间（`docs/3.8.6-model-delta.md`：「Astro X 的初始化会在 getInfo 后发送时间」），故加 `TimeSync`。
  - 选择自定义槽位就是自定义 EQ，与它同一固件版本开放（`CustomEq` 阈值）。

### 3.2 rose-proto：协议族编解码

- 每个协议族实现同一套接口：`encode(Command) -> Frame` 和 `decode(&[u8]) -> Vec<Event>`。
- `Command` 和 `Event` 都是语义层的类型，例如 `SetAnc(Mode)`、`Battery { left, right, case }`。线值映射来自能力表。例如 i5 的开关 `00` 表示开、`01` 表示关；档位 1/3/5 对应线值 0/1/2；盒电量 `FF` 表示没有提供。
- 型号差异用覆写钩子处理，例如：
  - EXPLORER 的 ANC 映射；
  - EarFree i3 的隐藏搜索，写入值和回读值不对称；
  - HeadFeel 的寻机停止命令；
  - CERAMICS 的 ROCK 线值。
- 遇到无法识别的字段时保留原始字节，作为 `Event::Unknown` 上报，不能丢弃。
- 每个协议族目录下有一个 `wire` 模块，集中帧格式（主机帧与设备帧的构造和解析、校验和、序号、拆帧）和键表（各 Capability 的查询键与回报键、setter 键）；编解码器的 `encode`、`query`、握手和解码路由都从这里取值。
- `sim` feature 下，`rose_proto::sim::SimHeadphone` 为任意已登记型号模拟耳机端：各族的 `sim` 模块用同一个 `wire` 模块解析主机帧、构造回包，值怎样存进记录、何时回空确认、回包顺序只写在模拟端，推测之处在各自的模块文档里说明一次。每个 Capability 可设为 `Normal`、`Silent`（setter 生效，但这项能力在 setter 之后和查询时都不回报）或 `Ignored`（setter 不改值，回报旧值）；一条记录承载多项能力时，其中任一项为 `Silent` 即整条按 `Silent` 处理，否则任一项为 `Ignored` 即按 `Ignored` 处理。模拟端与编解码器共用键表，键写错时往返测试发现不了；能独立发现这类错误的只有实机抓包测试（i5 初始化回包、SportFeel issue #17/#18 的帧）。

以下线值以 RoseLink 3.8.7 为准；研究笔记在 `rose_reverse` 的 `docs/families/*.md`、`docs/models/*-protocol.md` 和 `analysis/`。

通用约定：

- 接收端按「十六进制文本当十进制数」读字节（RoseLink `int.parse`）：固件 `01 05 02` → `"152"`，`0x12` → `12`，i7 的门槛比较 `"304"`。`0x0A..=0x0F` 在 RoseLink 里会抛异常，这里保留为未知值。RS Common 固件每个组件只留一位十六进制数字，用空格连接。
- RoseLink 直接丢弃的通知（`AgateReceiveHandler` 回调是共享 thrower 的类型，F8 的 CERAMICS-X / 7034 触控开关回调同样路由到 thrower），即使解码器能解析也不解释，保持 raw。

#### ZT 族

初始化查询帧为 `(group, op)`，由各型号 `sendInitCommands` 的顺序决定：

| 型号 | 条数 | 查询 |
|---|---|---|
| i5（已实机验证） | 13 | `0101` getInfo、`0602` getAnc、`0201` getEq、`0603` getGameMode、`0801` getAudioLdac、`0D01` getVersion、`0401` getKey、`0A01` getTouch、`0605` getAncList、`0C01` getEarDetection、`0607` getAncLevel、`0604` getAncTransLevel、`0E03` getDingLevel |
| i3 | 8 | `0101`、`0602`、`0201`、`0603`、`0801`、`0401`、`0A01`，最后 `0B01` getHideSearch |
| HeadFeel | 17 | `0101`、`0602`、`0201`、`0202` getCustomEq、`0203` getGainLevel、`0603`、`0801`、`0D01`、`0401`、`0A01`、`0103` getBattery、`0801` getLoseLoss（与 getAudioLdac 同帧）、`0802` getConnectMul、`0803` getMulDeviceNameList、`0607` getAncTransLevel、`0E06` getDingLevel、`0605` getAncList |

HeadFeel 的档位（`06 07`）和提示音量（`0E 06`）查询取自 RoseLink 3.8.7 `Zt231Sender`，不在原协议笔记里。

| 主题 | 线值 |
|---|---|
| 降噪写入 | i3（`Zt219Sender`）载荷 3 字节（ANC、透传、普通），其 wind 方法只是 normal 的别名，所以 i3 编码不出 wind；i5 和 HeadFeel 4 字节：ANC、normal、wind、透传 |
| ANC 循环列表 `06 85` | 线序固定 normal、透传、wind、ANC，按各模式是否在循环里置 1 / 0 |
| 档位 | i5：`0607` 为 ANC 档，`0604` 为透传档；HeadFeel 的 `06 07` 一条记录回报两档（例：ANC 5 档、透传 1 档） |
| 音频与多点 | i3 / i5：多点与音频模式耦合在 `08 81` 同一帧，开 = AAC/SBC（`00`），关 = LDAC（`01`）；查询和上报共用 `0801`（父 `getConnectMul` 就是 `getAudioLdac`），`0802` 不在 i5 协议内，收到保留为 `Event::Unknown`。HeadFeel：多点独立，写 `08 82`（`01` = 开、`00` = 关），查询 / 上报 `0802`，`0801` 只含音频模式；LHDC 线值 `02`，App 值 8（LDAC+LHDC）的线值是 `03`（`setAudioLdacLhdc`）。RoseLink 丢弃 `0803` 多点设备名列表，这里保留为 `Event::Unknown` |
| EQ | HeadFeel 自定义 EQ：负增益 = `0x80 \| 幅值`（符号-幅值）。RoseLink 的自定义 EQ 页总是先发 `setEqCustom`（`02 81 03`）再发数据帧（`02 82`），所以单独选自定义预设就是那第一帧；注册表把它补为预设 3。自定义 EQ 和增益从固件 130 起提供 |
| 寻机 | 发送：3.8.7 `ZtSender.setFindDeviceLeft/Right` 只在 i5 类发 `0E 82`；HeadFeel（和 i3）用 `0E 02`，与 HeadFeel 的停止帧一致；`setFindDeviceBoth` 在 App 里直接调 `setFindDeviceLeft`，所以 Both = Left。接收：HeadFeel 的处理器没有实现 `findMeReceived`，`0E 02` 不上报；方向 3（停止）和 state > 1 App 不处理；左 / 右寻机状态与固件版本的对应表见 `rose_reverse` `docs/families/zt.md`「固件版本与寻机」 |
| 提示音量 | i5：写 `0E 83`，线值 = UI − 1，读 `0E 03`（低半字节 0..=4 加 1）。HeadFeel：写 `0E 03`（线值 = UI 原值，setter 没有 bit 7，所以没有确认帧），只在 `0E 06` 上报（11 字节帧取低半字节，否则取整字节），`0E 03` 与 RoseLink 一样被跳过。2 档时 i3 / i5 上报值减一 |
| 隐藏搜索（i3） | setter 发 `01` 表示开，上报却以 `00` 表示开（取反） |
| 触控记录 | 左耳单击 / 双击 / 三击 / 长按，再右耳 |
| 空帧同步 | i5 的空 `06 02`（10 字节）长度字段与实际不符（例如写 14）：分块恰在第 10 字节结束，或其后紧跟下一个帧头时，按 10 字节帧接受。它常和完整噪声报告相邻甚至合进同一次读取；校验和错误的 10 字节分块不当作应答 |

测试向量来源（均在研究仓库 `rose_reverse`，不在本仓库）：

- i5：`analysis/i5_live_read_2026-10-18.jsonl`（2026-10-18 的 i5 实机读取日志，TX / RX 行及解析字段）；`docs/families/zt.md`「初始化和读取」「合成 TX 示例」；`docs/models/earfeel-i5-protocol.md`；`tests/test_i5_protocol.py`（`A0` 用作高半字节哨兵；标志 0,0,1,0,1,0,0 → normal = True、wind = True）；`examples/i5_protocol.py` 的参考 `frame()` 生成期望帧。
- i3：`docs/models/earfree-i3-protocol.md`「初始化」；HeadFeel：`docs/models/headfeel-protocol.md`「初始化」。
- 电量向量：左 100 充电、右 50、盒 80；固件显示 `9A 0B 0C` → `[10, 11, 12]` → `"101112"`，第 12 字节忽略；`06 83 00`（游戏开）和 `02 81 02`（EQ ROCK）的应答帧用于空报告用例。
- i3 / i5 电量（`0101`）：byte 13 / 14 是左右入盒标志，RoseLink 界面把它显示为充电图标。盒电量仅当 byte 15 在 `1..=100` 且至少一只耳机在盒中时才算当前值，编解码器只在这时报告盒槽位；否则 RoseLink（`EarfreeI5ReceiveHandler.batteryDataReceived`，i3 继承）显示本地缓存的盒电量，会话同样处理（3.3）（`rose_reverse` `analysis/3.8.7/zt-rx-audit.md` (e)）。实机（EarFeel-i5，固件 125，2026-12-13，用户实测）：耳机放入盒中时 RoseLink 显示盒电量，取出后盒电量保持；修改前 OpenRose 取出后显示"未提供"。

#### F8 族

| 主题 | 线值 |
|---|---|
| 多点与音频耦合 | `getConnectMul` 复用 `getAudioLdac`，与音频模式同一帧（查询 id `0B`）。`setAudioMulDevice` 等同 `setConnectMulOn`，`setConnectMulOff` 等同 `setAudioAacSbc`。编码：开 = `2B 00`，关回落到 AAC/SBC = `2B 02`。解码见 12.3 的 F8 多点状态（`audioMode == 7`，`DeviceMulDevicePanelItemWidgetModel._checkValueIsOn`）。音频字节 `03` 在线路上是 LHDC，没有 F8 型号列出它，也不暗含多点 |
| 降噪 | EXPLORER：`ExplorerSender.setNoiseModeNormal` 委托给 `setNoiseModeWind`，所以 `normal` 发的是 wind 帧；UI 没有 wind 项；接收时线值 0 = normal，线值 3 不处理。CERAMICS-X 系沿用 F8 通用的 `normal` = `03` |
| 命令模板 | 模板里动作只有一位十进制数字（`10` 放不进去）；`F8Sender` 对档位类取值，列表之外、UI 没有的值原样透传；`setDingLevel` 在十进制数字前补字面 `0` |
| EQ | AGATE：`Rock(0)` → `setEqPop`（`01`），`HIFI(1)` → `setEqHifi`（`00`）；AGATE X：`Rock(0)` → `01`，`POP(1)` → `00`；CERAMICS：`POP(0)=01`、`HIFI(1)=00`、`ROCK(2)=02`。接收有第二个分支：`LEN` = 4（9 字节帧）的 RoseLink `0404` 分支，值在 byte 8 |
| 触控 | 发送帧 `00 22 01 00 03 SS 01 0A`，`SS`：左 / 右单击 `01/02`、双击 `03/04`、三击 `05/06`、长按 `07/08`（`rose_reverse` `docs/families/f8.md`）。接收（AGATE 组，六值紧凑记录）：byte `7..=12` 依次为 `1,2,3,4,5,6` 时，RoseLink 按 `7,9,11,8,10,12` 的顺序读成左单 / 双 / 长、右单 / 双 / 长；AGATE 组只显示两个槽位，byte 9 被忽略 |
| 电量 | 左 `0x5A` = 90 %，右 `0xD2` = 充电标志位 + `0x52`（82 %），仓 `0x32` = 50 %；仓 `FF` 表示「没有充电仓数据」，左 `FF` 不可用，右 `0x65`（101）不是百分比 |
| 初始化 | EXPLORER 组与 AGATE / CERAMICS 的 11 条查询相同，末尾追加 `getEarLanguage`（`docs/models/explorer-protocol.md`「初始化」） |
| SPP | 只有 CERAMICS-X-7034 和 EXPLORER 允许 |

#### RS Common 族

- 发送帧 `FF 00 LL BODY AA`，`LL` = `len(BODY)`。BudsFree-I 示例 `BODY FA 2A 09 0C 0E 07 01 2B`（8 字节），`SS` = `05`（`docs/models/budsfree-i-protocol.md`）。
- 命令（3.8.7 `RsCommonSender`）：降噪 `setNoiseModeAnc/Normal/Trans/Wind`；EQ：POP = `2A 01`、HIFI = `2A 00`、ROCK = `2A 02`（OpenFeel 的 BASS(0) 调 `setEqPop`，BALANCE(1) 调 `setEqHifi`）；查找 `2F 01` 左、`02` 右、`03` 双、`04` 关；空间音频 `33 01` / `33 00`；BudsFree 音量加 / 减线值是 `5/6`，没有 `4`。触控示例 `ff 00 03 01 01 01 aa`、`ff 00 03 01 14 01 aa`（目录示例，现在没有型号列出 Long）。issue #18 的原因见 12.2（SportFeel 曾把 `0E 02` 当游戏模式关）。
- 音频模式随型号 id 而异：OpenFeel `0b0a0a0d` 有 aacSbc、ldac、lhdc、lc3、mulDevice（7）；`0b0a0a0b` 有 LDAC 无 LHDC，`0b0a0a0c` 相反。
- 多点没有独立关闭帧：`setConnectMulOff` 就是 `setAudioAacSbc`，关多点同时选 AAC/SBC。
- 寻机与增益：Cambrian S 的寻机组件只整机开始（`03`）和停止（`04`）；`setGainLevel` 对 `0..=2` 以外不发送。OpenLink（3.8.7 `OpenlinkDeviceConfig`）回读按十进制 `0..=2`（RoseLink 画的三个选项），它对 `3..=9` 不检查直接存储，这里保留为 `Event::Unknown`。
- SPP 与初始化：BudsFree、SWIFT、OpenFeel 和通用配置设 `sppSupport="false"`（部分仍带 UUID，RS Common 型号带 SPP UUID），只有允许 SPP 的型号才暴露它。`OpenlinkDeviceConfig.sendInitCommands` = getInfo，然后 getGainLevel；SWIFT、OpenFun、SportFeel 与 RS Common 共用只调用 `getInfo` 的闭包（`docs/families/rs-common.md`）。
- 接收约定：
  - 开关极性：tag `07` / `08` 的值 `0` = 开（与写入 `07 00`、`08 00` 一致，RoseLink 向处理器传 `value == '0'`）；游戏模式和空间音频相反，`value == '1'` 为开。
  - 电量：BudsFree 左 `0xE4` = 标志位 + 100 %，右 `0x32` = 50 %，仓 `0xFF` = 无。只有左组放得下（RoseLink 会把其余报为 −2）；Cambrian、SWIFT 只有一个电量，放在盒字节里。
  - 盒电量（3.8.7 `RsCommonReceiveHandler.batteryDataReceived`，`rose_reverse` `analysis/3.8.7/notes/condensed/rs_common_receive_handler.il.txt` 0xfb9580–0xfb974c）：盒字节 `FF` 时不更新；至少一只耳机入盒（左右字节 bit 7）时显示并 `saveCaseBattery`；否则显示 `-` 并 `getCaseBattery` 读本地缓存。双耳型号的编解码器只在入盒且非 `FF` 时报告盒槽位。SWIFT、Cambrian 的处理器（`swift_receive_handler`、`cambrian_receive_handler`）在单体电量不在 `1..=100` 时同样读缓存；BudsFree 的处理器不读写缓存，它也没有盒槽位。
  - 字符串型值：`input[9,14) = "10205"` 按 `value[0,1) value[2,3) value[4,5)` 切分，只读 RoseLink 读取的单字符 `11, 15, 19, 31, 35, 39`。
  - Cambrian 降噪：`1` = ANC、`2` = 关、`3` = 通透、`4` = 风噪（`docs/models/cambrian-protocol.md`）；EQ：线值 `0` → HIFI / BALANCE (1)，`1` → POP / BASS (0)，`2` → ROCK (2)（`docs/families/rs-common.md`）。
  - 音频 handler：Cambrian `0` = AAC/SBC（多点关）、`1` = LDAC（关）、`4` = 多点，`2/3` 忽略；OpenFeel `4` → mulDevice（app 7），`0b0a0a0c` 没有 LDAC，线值 `1` 保持 raw；只有多点的型号只上报开关。
  - tag `12` 被查询但 RoseLink 从不处理；`5E` 寻机没有状态 tag。
  - 分帧：长度字节错位且缺 `AA` 时，下一帧到达后按 RoseLink 的偏移读取。issue #17：SportFeel 回 `DD SS LL TAG VALUE.. AA`，RoseLink 从不读 byte 0（见 12.2）。

#### RS Common V2 族

- 线序与极性：ANC 模式线序（TX 的 ANC 模式表、RX 的循环列表）为 ANC、wind、normal、透传；触控开关和入耳检测写入 `00` = 开，游戏和多点 `01` = 开。设置命令表见 `rose_reverse` `docs/families/rs-common-v2.md`「设置命令」，序号 `00`。
- 增益为符号-幅值：bit 7 = 负；`80` 是负零。自定义 EQ 先选「自定义」再发曲线，共两次写，各占一个序号。`3E` 文档示例体 `ff 00 0b 3e 86 83 81 00 01 02 03 04 05 06 e7 aa`（seq 00）；作第二次写入时 seq `01`、校验 `e8`。
- EQ：App 值 POP=0 / HIFI=1 在线路上互换；自定义曲线槽 `4`（`customCurve`，3.1）是 `setEqCustom` 的第一次写入。MOKA 3.8.6 POP / HIFI / ROCK = `0/1/2`；ASTROX BASS / BALANCE / BASS+ = `0/1/2` → `01/00/02`（`docs/models/astro-x-protocol.md`）；FIRST ANGEL 游戏 EQ `160` → `2A A0`（`setEqGame1`），接收时不互换；OpenFeel MK2 三段 → `2A 05 00/01/02`，值字节 `0..=4`；SpeakFeel 2 画两段低音（`2A 05 00/01`）。接收：单字节 `00` → HIFI (1)，双字节 `00 00` → POP (0)；`2A 05 n`：线路 level `n` → UI 段 `n+1`，没有 EQ 预设 5 的型号只上报 level。自定义 EQ `86 81 00 01 80` → `-6 -1 0 1 0`。
- 点按：只有双击和三击，左 `02/03`、右 `12/13`；tag `3B` 为点按开关（`00` 关、`01` 开），tag `3C` 为 (slot, action) 对，同一 slot 后出现者覆盖先出现者（与 RoseLink 的 map 一致）；未知 action 值保留，不映射为「无」。`3C` 示例 `01 08 / 02 01 / 03 03 / 04 04 / 11 05 / 12 06 / 13 07 / 14 00`（`L = 1 + 16 = 0x11`）。
- 独立麦克风：激活和模式是两次独立写，RoseLink 要求用户先激活再改模式。tag `49`：两字节是完整的 (activated, mode) 快照，未激活时 RoseLink 把模式报为关（`rose_reverse` `analysis/v2-spatial-and-microphone.md`）；四或六字节是扩展固件数据。发送 `49 00 01` / `49 01 01`（`analysis/i7_sender_commands.json`，seq 0）。
- 空间音频（3.8.7 `RsCommonV2Receiver`）：`_handleSpatialAudio`（`33`）和 `_handleEarAdaptiveMode`（`3A`）取 `00`/`01`，`01` = 开；`_handleSpatialAudioMode`（`38`）`00` 关、`01` 头部追踪、`02` 固定；`_handleSpatialAudioMusicMode`（`3D`）`00` TV、`01` 音乐、`02` 电影、`03` 游戏。其他值 RoseLink 记日志后跳过，保留为 `Unknown`；TX 字节与此对应。`33` 也是空间音频开关面板的查询（`DeviceSpatialSwitchPanelItemWidgetModel`）。其余开关：tag `0E` / `32` 值 `01` = 开；SpeakFeel（`speakfree`）RoseLink 只接受 `0`、`1`、`4`、`5`、`6`。开关帧 `ff 00 02 31 00 32 aa` / `ff 00 02 31 01 33 aa`（seq 0 然后 1）。
- 寻机为部分更新：`1` / `2` 开始左 / 右，`3` 开始双侧，`4` 停止双侧，`5` / `6` 停止左 / 右。
- 无语义事件的 tag：`34` MAC 对、`35` 时间同步、`FE`（RoseLink 忽略）以及各 SDK tag；`99` 不是 tag。
- 初始化（3.8.7 `Rs1DeviceConfig.sendInitCommands`）：先发 `getInfo`，500 ms 后再发一次，各占独立序号。带 `Capability::TimeSync` 的型号（Astro X）在 `getInfo` 后还要下发主机时间（`Command::SyncTime`，由会话发送）；每个 V2 面板都读电量和固件，注册表不用列出。
- 时间同步帧：`ff SS 08 35 <century> <yy> <month> <day> <hour> <minute> <second> CS aa`，`SS` 为长度，`CS` 为校验和；2026-11-20 09:05:08 → BODY `35 14 1a 0b 14 09 05 08`（`docs/models/astro-x-protocol.md`）。
- 接收帧 `DD HH [02 09 01] [02 0E 01] CS AA`（向量取自 `rose_reverse` `tests/test_i7_protocol.py`）：`dd 00 00 2a 01 2b aa` 的 `CS` 只对 LTV 部分求和；未知记录的 V 可含 `AA` / `DD`；`dd 00 02 09 01 e9 aa` 之后可紧跟第三帧起始；`dd009988` 后接有效帧；`ff00020901e9aa` 被拒。
- 电量：百分比取低 7 位，`FF` 和大于 100 表示不可用；耳机字节 bit 7 = 「在盒中」（`FF` 为无效标记），盒字节 bit 7 含义未知。盒电量仅当在 `1..=100` 且至少一只在盒耳机有真实读数时才算当前值，否则 RoseLink 显示缓存值，会话同样处理（3.3）。向量：`e4 32 50` → 左 100 在盒内、右 50、盒 80；`ff 32 50` → 左 `FF` 无效且无耳机在盒 → 盒读数不是当前值。

### 3.3 rose-session：会话引擎

- 会话核心 `Session`（`session.rs`）不做 I/O：每次输入都带调用方给出的时刻，核心不读时钟、不休眠，只报告下一个期限；它持有编解码器、发送队列和节流、握手与补查轮次、待确认写入及其 Write outcome、Values 折叠、`admit` 和固件门槛。`engine.rs` 是 tokio 驱动：在通知、请求、进行中的写入和下一个期限之间选择，发布核心持有的状态，转发日志，并按请求 id 回复。
- 规则测试（`session/tests.rs`）直接驱动 `Session`，以 `rose_proto::sim` 的模拟耳机作设备，其中一项让每个型号写入它提供的每个 setter 值，都以 `Confirmed` 结束；`tests/session.rs` 只保留经过 `start` 的驱动层测试：i5 实机回包走到 `Loaded`、写入进行中仍处理请求、断线与关闭。
- 一个 FIFO 发送队列。每条命令发出后，先等底层写入完成，再留出发送间隔（i5 是 100 ms）。"写入完成"和"设备确认"要分开建模。
- 初始化序列由能力表决定。RS Common V2 使用按型号生成的 `FA` 查询；缺失的可见字段每 1800 ms 补查一次，最多四轮。
- 连接状态分四级：链路已连接 → 已订阅通知 → 收到首个回包 → 各字段已加载。
- 断线后清空队列。设置命令不会自动重发。
- 盒电量缓存（`ModelSpec::keeps_case_battery`）：RoseLink 的 RS Common V2、i3 / i5 和 RS Common（含单体 SWIFT、Cambrian）处理器在当前帧没有有效盒电量时显示本地缓存的盒电量；F8、HeadFeel 和单体 RS Common V2 整体替换快照。会话在回包缺少盒槽位或盒槽位没有百分比时沿用本会话上次的盒电量，本会话还没有时用 `start` 传入的 `saved_case`。保留的格子保持自己的 `at`，使调用方看得出它比快照旧（`rose_reverse` `docs/families/rs-common-v2.md`「电池与仓缓存」、`analysis/3.8.7/zt-rx-audit.md` (e)）。
- RoseLink 的缓存是按设备持久化的（`LocalStorage.saveCaseBattery` / `getCaseBattery`，带时间戳），跨连接保留。App 对应的是 `app/ext/openrose/src/case_battery.rs`：数据目录下的 `case-battery.json`，键为控制地址（小写），值为盒电量和保存时刻（Unix 秒）；快照里与快照同一时刻的盒电量变化时写入，连接时载入为 `saved_case`，`at` 按保存至今的时长回推。命令行不保存。

### 3.4 默认可用，按反馈修复

（2026-12-05 起取代原来的四级验证分级和 `fixtures/validation.toml`。）型号配置提供的每项能力在界面上默认全部可用，不再按"型号 × 能力"标验证等级，也没有"实验性"标记。

- 写入的结果照实显示：设备报告了新值才说"已报告新值"；任何界面都不能把"写入成功"表述成"设备已执行"。
- 写入以 `mismatch`（设备报告了别的值）或 `unconfirmed`（没有回报）结束时，在该设置下方提示一次"报告"（每个型号的每项能力一次；寻找耳机和对时没有回读，不提示）。点它打开 GitHub 的 `device-problem` 表单，自动填好型号、固件、系统、版本和本次连接的原始报文（`app/src/report.ts`）。提示可以在"设置 → 反馈"里关闭；诊断页随时可以报告。
- 收到报告后按报文修复协议；实机结论照常记进本文档的硬件记录。

## 4. 各平台方案

| 平台 | 外壳 | BLE 控制 | 音频链路：主动连接 | 音频链路：释放 | 后台常驻 |
|---|---|---|---|---|---|
| Android | `nsh package` APK（同一个 `libnsh.so` 含 nshm）+ Java 组件 aar | Android BLE API，Rust 经 JNI 调用 | `BluetoothA2dp/Headset.connect`，由 Hook 在 `com.android.bluetooth` 里执行 | 断开，并临时把连接策略设为禁止 | 按需启动前台服务 |
| Linux | NSH mixed | btleplug（BlueZ） | `Device1.Connect` | `Disconnect`，OpenRose 拦截自动回连 | 托盘 |
| macOS | NSH mixed | btleplug（CoreBluetooth，共用 `src/btle.rs`）+ IOBluetooth（Classic、已配对映射） | `IOBluetoothDevice.openConnection` | `closeConnection` | 托盘 |
| Windows | NSH mixed | btleplug（WinRT，与 Linux 共用 `src/btle.rs`）+ WinRT 已配对设备枚举（`windows/paired.rs`） | [待验证] 音频端点 `KSPROPERTY_ONESHOT_RECONNECT` | [待验证] `KSPROPERTY_ONESHOT_DISCONNECT` | 托盘 |
| iOS | NSH | 未实现（计划 CoreBluetooth） | 不能 | 不能 | 受限 |

macOS 和 Windows 是否改用 btleplug，调研结论见 `docs/research/btleplug-desktop.md`。

iOS 可以完整控制耳机，也能查看流转状态、远程让其他设备释放耳机，但不能主动抢占音频。[待验证] 如果 i5 被释放后会自动回连最近使用的设备，iOS 也能作为流转目标。

### 4.1 Android：`nsh package` 加 Java 组件库

最初的方案是自建 Gradle 宿主、嵌入 `nsh.aar`、经 uniffi 调 Rust。`nsh.aar` 只能运行 TSX，不能加载我们自己的 nshm，那样 TSX 和 Kotlin 之间要多一层 `host.call` 桥，会话层还得为 Android 另抽一个 crate。2026-12-01 的 spike（`spikes/nsh-android-package/`，已删除，见 12.1）证明 `nsh package` 足以承担这些系统组件，所以改为：

- 用 `nsh package --target android` 打 APK。我们的 nshm 和 NSH 链接进同一个 `libnsh.so`，桌面端的 `openrose` 模块、hub 和 TSX 在 Android 上原样运行。
- 系统必须用 Java 实现的部分放在 `android/` 的 Java 组件库里，经 `nsh.json` 的 `android.libraries` 打进 APK：前台服务、CompanionDeviceService、快捷面板 Activity、BLE GATT 回调、LSPosed 入口。aar 清单里的组件和权限会合并进 App 清单，jar 里的 `META-INF/xposed/*` 会放到 APK 根目录。用 Java 而不用 Kotlin，免得再带上 `kotlin-stdlib`。`android.libraries` 只收 aar 路径，不解析 Maven 依赖，所以第三方 aar 由 `rose-host` 的 Gradle 任务复制到它旁边（目前只有 `libxposed-interface.aar`）。nsh 调用 d8 时不支持 record 脱糖（"global synthetic … without a global-synthetics consumer"），含 Java record 的库进不了 APK，`io.github.libxposed:service` 就是这样被排除的（12.5）。
- Java 调 Rust：nshm 导出 `Java_…` JNI 函数（`System.loadLibrary("nsh")` 后可用）。Rust 调 Java：用 JNI 回调 Java 对象。
- 前台服务可以在没有任何界面的情况下启动 Rust 核心。主界面和快捷面板是同一进程里各自的 `NshView`，读写的是服务启动的那一份会话，满足"唯一控制连接"。
- 快捷面板 Activity 自己创建 `NshView`，运行同一个 bundle，用 `host.params` 区分面板模式。
- Java 侧细节：
  - `nsh package` 不接 Maven 依赖，`copyXposedInterface` 把 LSPosed `interface` aar 放到 `rose-host` 旁边，一并列进 `android.libraries`；只依赖 `interface`、不用 `service` 库（它的 record 类 dex 不了，见上）。`nsh-api` 只是 NSH 类（`NshView`）的编译期替身，`rose-host` 以 `compileOnly` 依赖，不进包，APK 带的是 NSH 自己的类。
  - `RoseHost` 的最近快照字段（`link`、`address` 等）只在主线程读写。
  - 后台启动前台服务（`startForegroundService`）可能被拒（没有豁免）：会话在进程存活期间仍运行，只是没有通知。Android 14+ 没有「附近设备」权限时拒绝 `connectedDevice` 前台服务（`RoseService`）。
  - 扫描：scan response 携带名称，广播包携带厂商数据，同一地址的两类回调合并成一条结果。
  - 音频链路：状态来自 profile 代理；连接和断开需要 `BLUETOOTH_PRIVILEGED`，经 LSPosed 模块在 `com.android.bluetooth` 里执行（`RoseAudioLink`、`xposed/BluetoothAudioLink`）。协议栈立即受理请求、稍后才改变链路，所以状态靠轮询。

### 4.2 Linux 后端：btleplug + BlueZ D-Bus（Bearer / ProfileManager1）

- GATT：`rose-platform` 的 Linux 后端继续用 btleplug 做扫描和 GATT；btleplug 没有封装 `org.bluez.Bearer.LE1` / `Bearer.BREDR1`，相关调用由 `crates/rose-platform/src/linux/bearer.rs` 用 `dbus` + `dbus-tokio` 异步发出（btleplug 本身已依赖它们）。所有 D-Bus 调用、信号订阅和 `Profile1` 处理共用 `linux/bus.rs` 里的一条系统总线连接，断线后下次调用时重开。
- SPP / RFCOMM：`crates/rose-platform/src/linux/spp.rs` 在共享连接上按 UUID 懒注册 `org.bluez.ProfileManager1` 客户端 `Profile1`（`Role="client"`、`AutoConnect=false`），通过 `Device1.ConnectProfile(spp_uuid)` 让 BlueZ 完成 SDP 查通道并交出 RFCOMM `OwnedFd`，再用 `socket2` + Tokio `AsyncFd` 异步读写；不引入 `bluer` 或 `zbus`，保留已实机打磨的 BlueZ 5.88 GATT 路径。[待验证] 2026-12-11 改为异步 D-Bus 后尚未实机回归。
- 音频链路与 SPP 解耦：`audio_connected` 在 `bearer::audio_probe` 里优先查 `MediaControl1.Connected` / `MediaTransport1`，仅在 `Bearer.BREDR1.Connected` 为真且无 A2DP 对象时再查 PipeWire（`pw-dump` 蓝牙音频节点）以区分纯 HFP 与纯 SPP；`watch_classic` 同步监听 `MediaControl1` 与 `ObjectManager` 的 `MediaTransport1` 增删，避免纯 SPP 连接被流转误判为持有音频链路。
- 其他 BlueZ 行为：`Connect` 返回后 GATT 对象才可能发布，需重复 `discover_services`；`ConnectProfile` 进行期间 BlueZ 就会投递 `NewConnection`；多个 D-Bus 监听可能重叠（所有 BlueZ `PropertiesChanged` 和单设备的），需 `set_signal_match_mode(true)`，让每条匹配规则都收到信号，而不只是第一条。
- 各平台用哪个库，在 4.3 的接口定下来之后逐个平台决定；换库只影响该平台的适配器。
### 4.3 蓝牙后端接口（2026-12-03 已实现，Linux / Android 未实机回归）

原来的 `rose-platform` 是一组自由函数（`scan`、`connect`、`audio_connected`、`connect_audio`、`disconnect_audio`、`pause_playback`、`route_audio_output`），每个平台一个 `imp` 模块。要接入 macOS / Windows / iOS 和 SPP 型号，有四个问题：

1. **一个地址字符串身兼三职**：`Advert.address` 既是 BLE 连接句柄，又是经典音频链路的地址，还是流转里的设备标识（`Msg::Claim { device }`）。CoreBluetooth 不暴露 MAC，只给本机私有的外设 UUID，三者在 Apple 上必然分开。Linux / Android 上也已出问题：经典地址与 BLE 地址不同的型号会被当作"音频已断"（12.4）。
2. **SPP 进不来**：`connect` 写死 GATT，`Transport.spp_uuid` 没有使用方。`rose_session::Link` 本身不区分传输方式，会话层不用改。
3. **调用方换不了实现**：`hub.rs` 和 `cli` 直接调用 `rose_platform::*`，hub 只能连真耳机测试。
4. **能力差异只能在调用时靠 `Error::Unsupported` 发现**：iOS 不能连接音频，Windows 先只做释放方（第 11 节），UI 和流转需要事先知道。

#### 接口（`crates/rose-platform/src/lib.rs`）

```rust
/// 一台耳机在本机上的身份，由后端填写。Mac 在 rose-session（7.4）。
pub struct DeviceId {
    /// 本机连接控制通道的句柄：Linux / Android 为 BLE 地址，Apple 为 CoreBluetooth 外设 UUID。
    pub control: String,
    /// 经典蓝牙地址；对应不上时为 None，此时本机不能查询或控制音频链路，也不能参与流转。
    pub audio: Option<Mac>,
}
impl DeviceId { pub fn from_address(address) -> Self; }   // control 即经典地址（Linux / Android 现有型号）

pub struct Advert { pub device: DeviceId, pub name, pub rssi, pub manufacturer_hex, pub model, pub source }

/// 本后端能做什么；构造后不变。缺的能力对应的方法返回 Error::Unsupported。
pub enum ControlTransport { Auto, Gatt, Spp }
pub enum ActiveTransport { Gatt, Spp }
pub struct Capabilities { pub control: bool, pub spp: bool, pub audio_link: bool, pub audio_changes: bool }

#[derive(Clone)]
pub struct Platform(Arc<dyn Backend>); // Backend 是私有 trait，不对外

impl Platform {
    pub fn native() -> Self;
    #[cfg(feature = "fake")]
    pub fn fake(world: &FakeWorld) -> Self;   // 每次调用是世界里的另一台主机

    pub fn capabilities(&self) -> Capabilities;
    pub async fn scan(&self, duration: Duration) -> Result<Vec<Advert>>;
    pub async fn open(&self, device: &DeviceId, model: &'static ModelSpec) -> Result<Connected>;
    pub async fn open_with(&self, device: &DeviceId, model: &'static ModelSpec, transport: ControlTransport) -> Result<Connected>;
    pub async fn audio_connected(&self, mac: Mac) -> Result<bool>;
    pub async fn connect_audio(&self, mac: Mac) -> Result<()>;
    pub async fn disconnect_audio(&self, mac: Mac) -> Result<()>;
    pub async fn pause_playback(&self) -> Result<usize>;
    pub async fn route_audio_output(&self, mac: Mac) -> Result<bool>;
    /// 本机音频链路的变化，不论谁引起的；收到后再查 audio_connected。
    pub fn audio_changes(&self) -> Result<broadcast::Receiver<AudioChange>>;
}

pub struct Connected { pub device: DeviceId, pub model: &'static ModelSpec, pub transport: ActiveTransport, pub link: Link, pub handle: DeviceHandle }
```

和草案的差别：`Capabilities` 分四项（GATT 控制、SPP 控制、音频链路、音频链路事件）；`open` 默认 `ControlTransport::Auto`（BLE GATT 优先，GATT 失败且型号允许 SPP、后端支持时回退 SPP，两者都失败时返回 `Error::Fallback`，同时带两条错误），`open_with` 允许 CLI / 测试显式指定 `Gatt` 或 `Spp`；新增 `audio_changes()`（7.4 判断持有用）。
- **传输策略只在 `Platform` 里**：私有 `Backend` 只提供 `open_gatt` 和 `open_spp` 两个原语，`Auto` 的先后顺序、「型号是否允许 SPP」的判断和回退失败时的错误都在 `Platform::open_with` 里实现一次，本机后端和 fake 走同一套策略，`tests/fake.rs` 覆盖回退成功、两者都失败、型号不允许 SPP 三种情形。后端的音频函数直接接收 `Mac`，各平台不再自己解析地址字符串。
- **一个值，不是自由函数**：`hub.rs`、`cli` 和 `HubAudio`（`rose_handoff::Host` 的适配器）都持有 `Platform`。`Backend` 不公开，接口只有 `Platform` 的方法；适配器只有两种：本机后端和 fake。异步方法经 `Arc<dyn>` 和装箱 future 分发，开销相对蓝牙延迟可以忽略。
- **不变式**：控制通道只连 BLE（或 SPP），永远不顺带拉起经典音频链路（12.3）；音频链路只动经典链路，不碰控制通道（12.6）；没有能力时方法返回 `Error::Unsupported`，调用方应先查 `capabilities()`。
- **各平台的怪癖留在适配器里**：BlueZ 的 Bearer、`ServicesResolved` 等待和首帧重绑定，Android 的 status 133 重试，都不出现在接口上。

#### `DeviceId.audio` 的来源

| 平台 | `control` | `audio` |
|---|---|---|
| Linux / Android / Windows | BLE 地址 | 与 BLE 地址相同（`DeviceId::from_address`）；经典地址不同的型号，以后从已配对设备里按名称和型号对应（未做，还没有这样的型号） |
| macOS | CoreBluetooth 外设 UUID | 从 IOBluetooth 已配对设备列表里按名称和型号前缀对应；有多个候选时不猜，返回 None，由 UI 让用户选一次并记住 |
| iOS | CoreBluetooth 外设 UUID | 系统拿不到；只能由组内其他主机告知（流转协议需要新增消息，待设计） |

#### 各平台适配器

| 平台 | GATT | SPP | 音频链路 | 媒体 |
|---|---|---|---|---|
| Linux | 现为 btleplug + `Bearer.LE1`（4.2） | BlueZ RFCOMM（`bluer` 或 `Profile1`） | `Bearer.BREDR1`；变化来自 `PropertiesChanged`（`Bearer.BREDR1` / `Device1` 的 `Connected`），一个后台线程监听 | MPRIS + PipeWire |
| Android | `RoseBle`（JNI） | `BluetoothSocket` RFCOMM | Hook（`RoseAudioLink`）；变化来自 A2DP / HEADSET 的 `ACTION_CONNECTION_STATE_CHANGED`，经 `RoseAudioLink.onAudioChanged` 送进 Rust | `AudioManager` |
| macOS | btleplug（CoreBluetooth，共用 `src/btle.rs`；`macos/ble.rs`：进程级 adapter 单例，5 s 等上电，`control` 为大写 `PeripheralId`，每次连接用 `retrieve_peripherals` 取新句柄，已连接的耳机也由它补为 `Cache`）。[待验证] 2026-12-11 迁移后只在黑苹果（Intel 蓝牙 + IntelBluetoothFirmware）上跑过扫描，连接要在原生蓝牙的 Mac 上测（见 12.6 硬件记录） | IOBluetooth RFCOMM（`objc2-io-bluetooth`，独立 `CFRunLoop` 线程） | IOBluetooth 连接/断开 + CoreAudio 设备变化（排除纯 SPP） | CoreAudio 默认输出切换；`pause_playback` 保守返回 `Ok(0)` |
| Windows | btleplug（WinRT，共用 `src/btle.rs`；`add_peripheral` 按 MAC 建立，`control` 即 `PeripheralId`）+ WinRT 已配对 LE / Classic 枚举记为 `Cache`（`windows/paired.rs`）。[待验证] 2026-12-11 迁移后未实机测试；btleplug 在特征同时支持 Notify 和 Indicate 时订阅 Indicate | WinRT `RfcommDeviceService` + `StreamSocket` | WASAPI 端点 + `DeviceTopology`/`IKsControl`（`KSPROPERTY_ONESHOT_RECONNECT`/`DISCONNECT`，[待验证]）+ `IMMNotificationClient` | WinRT GSMTC 暂停；`IPolicyConfig::SetDefaultEndpoint` 切默认输出 |
| iOS | CoreBluetooth | 无（经典 SPP 需要 MFi） | 无 | 无 |

补充：

- Android：A2DP / Headset 的 `ACTION_CONNECTION_STATE_CHANGED` 是受保护广播，只有系统能发；任何来源的媒体或通话链路变化都经它进入 `Platform::audio_changes`。控制特征没有 CCCD 时，通知无需订阅写入即到达（`RoseBle` 直接 ready）。
- macOS：CoreAudio 只在 A2DP 或 HFP 激活时才列出蓝牙音频设备，所以纯 SPP RFCOMM 通道不会被误判为持有音频链路；已连到本机的耳机（例如正在承载本机音频）不再广播，要用 `retrieve_peripherals` 取回。
- Windows：设备 ID 在 `DEV_`、`BluetoothLE#BluetoothLE...`、`BTHHFENUM\...&<mac>_` 之后带 12 位十六进制 MAC，按它对应；`CoInitializeEx` 返回 `RPC_E_CHANGED_MODE` 表示本线程的 COM 已按其他模式（如 STA）初始化。btleplug 按特征属性选 CCCD 值，两者都允许时优先 Indicate，此前的 WinRT 实现总是写 Notify（`docs/research/btleplug-desktop.md` §2）。

#### Fake 后端

`fake` feature 下的 `Platform::fake(&FakeWorld)`（`crates/rose-platform/src/fake/`）：

- **模拟耳机**（`rose_proto::sim`，见 3.2）：`open` 可以打开任意型号；`FakeHeadphone::behaving` 设定某项能力的 `Behavior`，用来让写入以 `mismatch` 或 `unconfirmed` 结束。i5 的初值：电量 80/75/60（双耳在盒中）、固件 125、降噪 ANC，其余取实机抓包值。
- **音频链路**：按 12.6 的实测行为建模：同一时刻只有一台主机持有，被占用时其他主机连接失败（`br-connection-busy`），持有方变化时通知离开和到达的两台主机。
- **用途**：`tests/fake.rs` 用真实会话连各族的模拟耳机跑完握手，并在模拟 i5 上验证写入确认、`mismatch` 和 `unconfirmed`；`app/ext/openrose` 的 hub 测试用它跑扫描 → 连接 → 握手到 `Loaded` → 切换降噪 `Confirmed` → 断开。只有测试启用 `fake`（`[dev-dependencies]`），发布的 nshm 不带模拟后端；Sandbox 用纯 TS 的脚本场景调界面，不经过 `Platform`。`rose-handoff` 自己的 `Host` 假实现保留，它测的是流转节点，不经过 `Platform`。

#### 迁移（2026-12-03 完成）

- 调用方已全部改用 `Platform`：`hub.rs` 持有 `Platform::native()`（`Hub::platform()`），扫描和连接走它；`handoff.rs` 的 `HubAudio` 和持有状态发布走它，并订阅 `audio_changes()`；`cli` 的 `audio` 子命令参数改为 `Mac`。
- 待做：Linux / Android 实机回归（扫描、连接、读取、写入、流转双向、`audio_changes` 在系统设置里连断耳机时的触发），然后写 macOS 适配器。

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
- Hook 点用 DexKit 按方法签名和字符串常量定位，不写死混淆后的类名。每个 HyperOS 版本维护一份特征表（5.1）。
- Hook 失败时静默退出，并记录日志，不能导致系统组件崩溃。

### 5.1 HyperOS 4 调用链（2026-12-01 反编译）

测试机 Xiaomi 14，`OS4.0.0.27.XNCCNXM`（Android 17）。包版本：`com.android.bluetooth` CP2A.260605.016、`com.xiaomi.bluetooth` 17、`com.milink.service` 18.2.2.0、`com.android.systemui` 17.03.260226.r、`miui.systemui.plugin` 18.3.2.22.0。全部为静态分析结论，没有经过 Hook 实测。参考了 OppoPods（HyperOS 3 时期的同类模块）：它写死的类名在 OS4 上有一部分已经失效，下表"OS3 对照"一列记录了差异。

**小米给第三方耳机开了一条官方通路（OS4 新增）。** 耳机通过 HFP 厂商 AT 命令 `+XIAOMI`（公司 ID 911）上报，载荷是十六进制串 `FF 01020103 <n> 19 <TLV…> FF`，其中 `<n>` 是它后面的字节数，TLV 的格式为 `[长度][tag][值]`，长度包含 tag 这 1 字节：

| tag | 值 | `com.xiaomi.bluetooth` 的处理 |
|---|---|---|
| 1 | 3 字节电量，每字节低 7 位是百分比、最高位是充电标志 | `FragmentHandler.handleThirdPartyBattery(device, L=值[1], R=值[0], 盒=值[2])`（左右顺序以日志字段为准，[待实机验证]）：写入 `BATTERY_LEVEL_CACHED_CONFIG<addr>`，并回调 `THIRD_PARTY_BATTERY_STATE_CHANGE<addr>` |
| 2 | 2 字节型号 → deviceId `0101XXYY` | 保存 deviceId，写入 `third_party_type<addr>=1`，之后这个设备就被当作"第三方耳机" |
| ≥4 | 自定义功能状态 | 存起来，回调 `THIRD_PARTY_FEATURE_STATE_CHANGE<addr>`；反方向由 `setCommonCommand(129, "<tag>,<值>")` 组成同格式的 `+XIAOMI` 结果码发给耳机 |

融合设备中心（`com.milink.service`）对第三方耳机会显示卡片、电量、查找铃声，**不支持降噪**：`ThirdPartyHeadsetStrategy.getAncState` 固定返回 -1，`setAncStateBlock` 固定返回 205；它也不读 tag ≥4。所以按层分两条路线：

- **第三方路线**（识别、电量）：在 `com.android.bluetooth` 里伪造一条 i5 上报的 `+XIAOMI` 事件（tag 2 + tag 1），不改任何小米代码的返回值。**已放弃**（2026-12-02）：milink 只认写死的第三方 deviceId 白名单（索尼 `01013E04`、`01014000`–`01014003`，漫步者 `01014004`，`yg.b` 的 `r` / `u` 两张表），不在表里的设备 `isSupportEarphone` 为假、融合设备中心不出卡片；在表里就显示索尼或漫步者的图标。而且一旦上报过 tag 2，xbt 会写下 `third_party_type<地址>`，milink 随后优先走第三方策略，降噪就没了，两条路线不能共用一个地址。
- **伪装路线**（识别、电量、降噪）：把 i5 伪装成小米耳机，**已采用**（2026-12-02），设计见 5.2。

| 层 | Hook 点（OS4 名称，jadx） | 混淆 | DexKit 特征 | OS3 对照 |
|---|---|---|---|---|
| 唤醒 | `com.android.bluetooth.btservice.AdapterService.handleProfileConnectionStateChange(int profileId, BluetoothDevice, int prev, int new)`，after；`profileId` 1=HFP、2=A2DP；`this` 就是 Context | 否（AOSP） | 方法名 + 签名 | OppoPods 挂的是 `A2dpService.handleConnectionStateChanged(BluetoothDevice,int,int)`，OS4 上还在，但只做 `mHandler.post`，而且只管 A2DP。HFP 一侧对应的是 `HeadsetService.onConnectionStateChangedFromStateMachine`，`isVoipLeaWarEnabled` 时不会被调用，所以选汇总点 |
| 识别 / 电量（第三方路线） | `com.android.bluetooth.hfp.HeadsetStateMachine.broadcastVendorSpecificEventIntent(String cmd, int companyId, int cmdType, Object[] args, BluetoothDevice)`：在设备对应的状态机（`HeadsetService.mStateMachines`）上主动调用 `("+XIAOMI", 911, 2, {hex}, device)` | 否 | 签名 `(String,int,int,Object[],BluetoothDevice)` + 字符串 `"android.bluetooth.headset.action.VENDOR_SPECIFIC_HEADSET_EVENT"`；`hfpclient.VendorCommandResponseProcessor` 里有个同名方法，签名不同 | 新增。不要调 `processVendorSpecificAt` 注入，它最后会给耳机回一个 OK。调用时还会顺带让 `RemoteDevices` 按 `+XIAOMI` 更新系统电量 |
| 识别 / 电量（接收端，只读核对） | `com.xiaomi.bluetooth`：`BluetoothHeadsetService` 里的 `+XIAOMI` 解析方法（日志 `handleThirdPartyInfoAtCommandInternal`），由广播 `VENDOR_SPECIFIC_HEADSET_EVENT` 触发；开启"内存精简"（`DeviceUtils.isMemoryTrimEnabled`）的机型另有一条入口，binder `setCommonCommand(4098, {"raw":hex})`，只接受同 uid 调用，它把 hex 重新包成同样的 Intent 交给 `L1` / `I1` 处理 | 解析方法名混淆 | 字符串 `"handleThirdPartyInfoAtCommand"`、`"01020103"`、`"+XIAOMI"` | 新增。[待验证] 内存精简机型上，`com.android.bluetooth` 是否仍发广播，还是改为调 4098；测试机属于哪一种也要实机确认（看 `handleRealtimeAtEvent` 日志） |
| 识别 / 数据 / 指令（伪装路线） | `com.xiaomi.bluetooth`：AIDL `IMiuiHeadsetService` 的 Stub，`onTransact` 事务码 1–24 不变，新增 25 `checkIsThirdPartyHeadset`、26 `getThirdPartyBatteryState`、27 `ringFindForThirdPartyHeadset`、28 `getRingFindStateForThirdParty`；实现类 `BluetoothHeadsetService$HeadsetBinder`，AIDL 方法名没有混淆 | 接口名混淆为 `ble.app.q`，Stub 为 `q$a` | 描述符字符串 `"com.android.bluetooth.ble.app.IMiuiHeadsetService"`（`attachInterface`）；在 `BluetoothHeadsetService.onBind` 的返回值上取实现类 | OS3 的 `ble.app.headset.BinderC6776v` / `.v` 已不存在，OppoPods 的这两个类名在 OS4 上找不到 |
| 第三方接口调用方限制 | `HeadsetBinder` 的 25–28 号接口只认调用方包名 `com.milink.service`（`headset.p.h`），而且要求 `Settings.Secure THIRD_PARTY_HEADSET_ENABLE` 不为 0（默认 1） | — | — | 新增 |
| 数据（milink） | `com.miui.headset.runtime.AncBatteryController.findActiveStrategy(BluetoothDevice)`：先判 AirPods，再判第三方，都不是就走 MiTWS；`ThirdPartyHeadsetStrategy`、`ProfileContext`、`AncBatteryController`、`HeadsetInfo`、`MxBluetoothManager.getInstanceForIsMiTWS` 都没混淆 | 否 | 类名可直接用；字符串 `"THIRD_PARTY_BATTERY_STATE_CHANGE"`、`"RING_FIND_STATE_CHANGE"` | OppoPods 用到的 `ProfileContext` / `AncBatteryController` 各方法签名在 OS4 上都还在 |
| 融合设备中心设备列表 | `com.miui.circulate.api.protocol.bluetooth.BluetoothServiceClient`：`isCirculateDevice` / `getDeviceType` 的判断是 `isMiHeadset ‖ isAirPods ‖ isThirdPartDevice`，其中 `isThirdPartDevice` = `checkIsThirdPartyHeadset`（25 号）；`onDeviceFound` 生成 `CirculateServiceInfo(524288)` | 否 | 类名 | 第三方判断是新增的。走第三方路线时这一层不需要 Hook |
| 流转入口 | `com.miui.circulate.api.protocol.headset.HeadsetServiceClient.circulateService(List, List, CirculateParam)` → `HeadsetClient.circulateStart/circulateEnd` | 否 | 类名 | 外部调用方没有追（阶段 4 再看） |
| 焦点通知权限 | 见 6.4 | | | |

测试机不是"内存精简"机型（`settings get global mibt_memory_trim` 为 null，xbt 按 0 处理），`THIRD_PARTY_HEADSET_ENABLE` = 1。第三方路线下的小米弹窗没有再验证（路线已放弃）。

### 5.2 小米耳机伪装（2026-12-02）

App 把要伪装的地址和当前状态发布给 Hook，Hook 在 `com.xiaomi.bluetooth`（下称 xbt）和 `com.milink.service`（milink）里让这些地址成为一副小米耳机。耳机仍然只有 OpenRose 前台服务一个控制连接：小米自己会对"小米耳机"发起的控制连接（MMA，走 BLE GATT 或 SPP）全部拦掉，从不打开。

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

**伪装型号**：`01010906`（K76s，云端名"Redmi AirDots 3 Pro 原神版"）。它在 xbt 国内区的支持列表 `f4992d` 里，云端 `show_new_notification=true`；milink 里属于 `yg.b.i()`（小米耳机），降噪能力为 7（关闭 / 降噪 / 通透），不在 `f()`（只有降噪）、`g()`（空间音频）、`q()`（P75）、`a()`（截获降噪上报）里，所以没有空间音频、HD 音频等特殊分支。OppoPods 用的 `01010607`（Xiaomi Buds 3 Pro，K73）会进空间音频和 HD 音频分支，不用。型号由 App 发布（`RoseDisguise.DEVICE_ID`），以后可做成可选。

**App → Hook**：远端偏好组 `disguise`（`RoseDisguise`）：`addresses`（与 `wake/addresses` 相同的已知地址）、`device_id`、`state`（`地址,左,右,盒,降噪`，电量为小米字节：百分比、最高位为充电、255 为未上报；降噪为 0 关 / 1 降噪 / 2 通透 / -1 未知，i5 的抗风噪等都算 1）。`RoseHost` 在每个快照后比较，变了才写；没连接时写空串。Hook 用 `getRemotePreferences` 的变更监听拿到更新后立即推送。Rust 的快照多传一个充电位掩码（`onSnapshot` 的 `charging`）。

**Hook → App**：系统界面选了降噪模式时，Hook 发显式广播 `io.github.dohex.openrose.action.SET_NOISE`（`FLAG_RECEIVER_REGISTERED_ONLY | FLAG_RECEIVER_FOREGROUND`），`BroadcastOptions.setShareIdentityEnabled(true)`。App 运行时注册的接收器用 `getSentFromPackage()` 只认 `com.xiaomi.bluetooth` / `com.milink.service`（Android 14+；这两个进程没有可要求的权限），地址是当前连接的设备时调 `nativeSetNoise`。新模式由下一次快照经 `state` 回到系统界面。

**「关闭」对应风噪**（2026-12-12）：小米的三种模式里没有风噪。型号同时有普通和风噪时，用户可以在设备主页 `⋯` →「HyperOS 集成」里按设备把系统界面的「关闭」改成风噪。选择由 TSX 持有（`app/src/hyperos.ts`，`Storage` 里记风噪的地址表），启动时和每次修改时经 `Rose.setOffAsWind(addresses)`（API 版本 10）交给 `RoseHost.setOffAsWind`，存进 `settings` 的 `off_as_wind`，给 Hook 先于界面拉起的进程用。只在 App 这边映射，Hook 不变：`NoiseFromSystem` 收到 `normal` 时改发 `wind`（`RoseDisguise.fromSystem`）；`publishState` 里风噪报 0（关），普通也仍报 0，所以卡片上分不出这两种，但始终有一项亮着（报 -1 会让 `setAncStateBlock` 直接返回 207）。没打开时风噪照旧算 1。改了选择会立即重发 `state`。

**xbt Hook**（`xposed/XiaomiHeadset`，类名、方法名均未混淆）：

| Hook 点 | 对伪装地址的处理 |
|---|---|
| `android.app.SharedPreferencesImpl.getString` | xbt 所有读 `DeviceIdCached` 的地方（`s1.c.j`、`BluetoothEdr` 直接读等）都经这里。键为前缀 + 地址时内存应答：`saved` → deviceId，`feature` → `000000000000000010000000`（OppoPods 的值，第 21 位头部追踪为 0），`third_party_type` → 空，`BATTERY_LEVEL_CACHED_CONFIG` → `L,R,C`，`ANC_CACHED_CONFIG` → 模式，`ANC_LEVEL_CACHED_CONFIG` → `0000;0102;0200`。不写文件，关掉模块即恢复。`checkSupport`、`isMiTWS`、`checkIsMiTWS`（还要云端标志）、`getCachedInfos`（109）都由此成立 |
| `MiuiMMAService.registerMMAService`（两个重载） | 不执行：xbt 的 MMA 连接都经这里 |
| `HeadsetBinder.connect` / `getDeviceConfig` / `getCommonConfig` | 不执行（后两个经 msg 124 发 MMA 查询，没有连接判断） |
| `HeadsetBinder.changeAncMode(int, dev)` / `changeAncLevel(String "MMLL", dev)` | 取模式发给 App，不执行原方法；档位不传 |
| `HeadsetBinder.setCommonCommand` | 120（插件页）→ `"false"`，走原生页面；102（佩戴）→ `"1"`，否则设置页和 milink 都拒绝切降噪 |
| `MiuiBluetoothNotification.showConnectedToast` | 不执行：小米自己的连接弹窗不出（6.5） |
| 状态变化时 | `BluetoothHeadsetService.mBluetoothHeadsetService.mWorkHandler.callbackAll`：地址键 16 字段 `L,R,C,,,,,MMLL,,,,,,,,`（模式在第 7 位，字段数不对设置页直接丢弃），以及 `FIRST_INFOS<地址>` = `模式|档位表|L,R,C|` |

**milink Hook**（`xposed/MilinkHeadset`，SDK 和 headset runtime 都未混淆）。milink 的身份（`getDeviceId`、`checkIsMiTWS`、佩戴）经 binder 问 xbt，已由上表成立；电量和降噪来自它自己的 MMA 连接，在这里应答：

| Hook 点 | 对伪装地址的处理 |
|---|---|
| `MxBluetoothManager.registerCallback` | 记下 manager（`AncBatteryController` 每个实例都 new 一个，不是单例） |
| `MxBluetoothManager.connectMma` / `disconnectMma` | 返回 1，经 `mCallbackProxy.onConnectMmaStateChanged(dev, true/false)` 报告；`AncBatteryController` 只在 `pendingConnectMmaAddress` 等于该地址时建模型，它在调 `connectMma` 前已设好。连上后接着报一次电量和模式 |
| `MxBluetoothManager.getAncState` | 返回发布的模式（否则 -1，`setAncStateBlock` 直接 207） |
| `AncBatteryController.getHeadsetPropertyBlock` | 用 `batteryChange` 喂发布的电量，返回 100（原方法发 MMA 查询后等 5 s 超时，返回 202） |
| `AncBatteryController.setAncStateBlock(dev, 0/1/2)` | 发给 App，返回 100（跳过佩戴、能力检查和 5 s 等待） |
| 状态变化时 | 对每个记下的 manager 调 `mCallbackProxy.onBatteryLevel(dev, [L,R,C])` 和 `onReportAncState(dev, 模式)`，代理会投递到 manager 自己的线程 |

空间音频：`ProfileContext.getAudioSpatialEffectState` 对不在 `q()` 里的型号直接返回 -1，不会走 `getMiAudioEffect` 的 5 s 等待，不用 Hook。milink 包有多个进程（主进程、`:core`、`:audio`、`com.milink.runtime` 等），作用域按包，所有进程都会装 Hook；headset runtime 实测在 `:core`。

细节：`changeAncLevel` 的参数是 `"MMLL"`，先模式后档位，OpenRose 不从这里取档位。`callbackAll` 的状态串 16 个字段：[0..2] 左、右、盒；[3..6] 固件与各 id（空 = 未知）；[7] 降噪模式 `"MMLL"`；[8..15] 入耳状态与设置（空 = 不变）。milink 的 manager 集合（回调要通知伪装设备的那些）跨 LSPosed 热重载保留，重载前已注册的仍在；milink 代理按序投递到 manager 线程，所以先有型号、后有状态。

不做：设置里的小米耳机页（`com.android.settings`）能打开、能显示电量、能切三种模式，但它的降噪四档（第 1 档 / 轻度 / 均衡 / 深度，`0103/0101/0100/0102`）和通透两档（人声增强 / 通透，`0201/0200`）与 i5 的档位（降噪 1/3/5、通透 1/3/5、抗风噪）不一一对应，页面上档位始终显示 `0102` / `0200`。用户认为这个页面用不上，以融合设备中心卡片为准（2026-12-02），档位映射不做。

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

- **增强模式**：由常驻的系统进程负责拉起 OpenRose。已实现并实测（12.5）：`com.android.bluetooth` 里的 Hook 发显式广播，附带蓝牙栈自己的 20 s 临时白名单，MIUI 的"自启动"管控没有拦截。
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
| `miui.focus.pics` / `miui.focus.actions` | 耳机图标（深、浅两色矢量图）；焦点卡片按钮引用基础通知的「切换降噪」Action | 同上 |

超级岛内容（字段按[《小米超级岛模板库》](https://dev.mi.com/xiaomihyperos/documentation/detail?pId=2131)和 HyperOS 4 插件的解析代码；实现在 `RoseFocus`）：

- **状态**：模板库把岛分为**展开态**（焦点卡片，首次出现时浮出，`islandFirstFloat`）和**摘要态**。摘要态里本条通知单独存在时是**大岛**；和其他岛并存、被优先级更高的岛占据大岛位时，才收成**小岛**。小岛不会因为时间到了自动出现，实测音乐岛和我们并存时被收成小岛的是音乐岛。
- **大岛**：A 区是 `imageTextInfoLeft`（type 1），放耳机图标和「左 80%」；B 区是 `textInfo`，放「右 78%」。模板库建议每区不超过 4 个字，超长先缩小再裁切，所以两耳电量不能放进同一区（第一版这样做，被截成「左 90% · 右 92…」）。电量未到时，A 区显示连接状态。降噪模式只在焦点卡片和通知正文里。
- **小岛**：`combinePicInfo`，耳机图标加较低一侧电量的进度环，20% 及以下为红色。
- **展开态 / 焦点通知**：`baseInfo` type 1（标题为型号，正文为电量和降噪），「切换降噪」是 `actions` 里的文字按钮（type 2）。按钮必须写 `type`：缺省按 0（图标按钮）处理，会画 Action 自带的白色状态栏图标，在浅色卡片上看不见。流转按钮留到阶段 4。
- **属性**：`islandFirstFloat=true`，`updatable=true`；`islandTimeout` 默认 60 s，到时整个岛消失（不会变成小岛），设置里可选 30 秒 / 1 分钟 / 5 分钟 / 1 小时（6.5）。不设置 `filterWhenNoPermission`，这样没有权限时会降级为普通通知。

能力检测：目前只读 `Settings.System` 的 `notification_focus_protocol`（2 = 焦点通知，3 = 超级岛，测试机为 3），每个进程读一次。为 2 时只发焦点通知字段，不发 `param_island`；0 或没有这项时什么都不加。原计划还要查的 `persist.sys.feature.island` 和 provider `canShowFocus` 没有用上：前者只说明有没有岛，这项已经能区分；后者只反映用户开关，没有权限时系统本来就会降级为普通通知。

### 6.4 权限

第三方应用的焦点通知权限要经过小米审核，OpenRose 拿不到。没有装模块时，通知会自动降级为普通通知。

HyperOS 4 上的判断链（2026-12-01 反编译，第 1 条已实测）：

1. **SystemUI 插件鉴权**（`miui.systemui.plugin`，由 SystemUI 用单独的 ClassLoader 加载）：`miui.systemui.notification.focus.FocusNotificationController.fetchAuthResult`。模板通知（非自定义 RemoteViews）满足下面任一条件就放行：`persist.sys.feature.xms.switcher=true`（全局开关，测试机为空）；`NotificationSettingsManager.canPassXMSPermission(pkg)`（资源数组 `config_pass_xms_permission`）；国际版；`SignatureChecker.checkSignatures(pkg)`（与 SystemUI 同签名）。都不满足时，走 XMS 在线鉴权 `AuthManager.auth`。
2. **用户开关**：`FocusNotifUtils.canShowFocus` 调 SystemUI 的 provider `canShowFocus`，最终读 `NotificationSettingsManager.getFocusState(prefs, pkg + "_focus")`（`com.miui.systemui.notification`，SystemUI 本体）。没有记录时视为允许。

增强模式的做法（`xposed/SystemUiFocus`，已实测）：Hook `com.android.systemui.shared.plugins.PluginInstance$PluginFactory.createPluginContext`（after），拿到插件的 ClassLoader（HyperCeiler 用的是同一个点），再让插件里的 `miui.systemui.notification.NotificationSettingsManager.canPassXMSPermission(String)` 只对 OpenRose 包名返回 true。每个插件的 context 都会经过这里，只有带这个类的插件装 Hook，用固定 hook id 避免重复。特征：所在类同时有 `canShowFocus(Context,String)`、`isDynamicIslandLiveUpdateBlackList(String)`；方法签名 `(String)Z`。HyperCeiler 的 `FocusNotifLyric` 挂的是 `canShowFocus`，OS4 插件里这个方法只看 `config_canShowFocusPackages` 白名单，不在模板通知的鉴权路径上。

另外两条路线：

- **Live Update**：插件把 Android 16 的 promoted ongoing 通知（`PromotedNotificationParamUtils.isNotificationPromotedOngoing`，且包名不在 `isDynamicIslandLiveUpdateBlackList` 里）直接当作超级岛内容，不走上面的鉴权。[待验证] OpenRose 不装模块时，能否用这条路线显示超级岛，样式是否可控。
- **代发**：由 `com.xiaomi.bluetooth` 代为调用 `notify`，它自己的连接超级岛就是这样发的（`MiuiBluetoothNotification` 写 `miui.focus.param` / `miui.focus.pics`）。OppoPods 的"模块内建超级岛"也是在这个进程里发。代价是通知归在系统蓝牙名下，违背 6.1 的约定，只作为兜底。

### 6.5 与型号伪装的互斥

型号伪装生效后，系统可能会自己弹出小米耳机的连接弹窗或超级岛，和我们的通知重复。设置里提供「连接提示」选项：OpenRose 超级岛（默认）/ 系统原生弹窗 / 关闭。默认选 OpenRose，是因为它不依赖伪装。

会话靠前台服务维持，Android 要求前台服务一直挂着通知，所以 OpenRose 的通知不能不发。「关闭」的含义是：通知改用静默渠道 `connection_quiet`（`IMPORTANCE_LOW`），不弹出、不加焦点通知和岛的字段，只留在通知栏，内容和「切换降噪」按钮照旧。「系统原生弹窗」对 OpenRose 一侧的效果与「关闭」相同，区别只在伪装层是否放行小米自己的弹窗。伪装已做（5.2），但现在伪装层对伪装地址一律不放行小米的弹窗（`showConnectedToast`），这一项还没加，现在只有「超级岛 / 关闭」两项。

现行实现（2026-12-01）：设备主页「通知」卡片里，在系统有焦点通知时（`Snapshot.island` 不为空，由 `RoseHost` 启动时报告 `notification_focus_protocol`）显示「连接时弹出超级岛」（HyperOS 2 为「焦点通知」）开关，打开且有岛时再显示「超级岛停留时间」。两个值由 TSX 持有（`app/src/prompt.ts`，`Storage`），启动时和每次修改时经 `Rose.setConnectionPrompt(on, islandTimeout)`（API 版本 4）交给 `RoseHost.setPrompt`，后者存进 SharedPreferences，供界面之前就被系统拉起的进程使用，并立即重发通知。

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
- 背景模糊：Android 12（API 31）起，若 `WindowManager.isCrossWindowBlurEnabled()` 为真，面板窗口加 `FLAG_BLUR_BEHIND`，模糊半径随 Sheet 滑入动画到 32dp，面板开始关闭时（`panel.unblur`）收回到 0。通过 `host.params.blur` 告诉 bundle：遮罩减半、面板底色 0.72 半透明。NSH 的 `backdropFilter` 只能模糊同一窗口内的视图，模糊不到其他应用，所以这里改用窗口级模糊。打开面板期间若系统关掉跨窗口模糊（如进入省电模式），系统不再绘制模糊，面板仍保持半透明。实机：Xiaomi 14（houji，23127PN0CC）、Android 17、HyperOS OS4.0.0.27.XNCCNXM，2026-12-05，`supports_background_blur=1`，模糊正常显示，并随 Sheet 淡入淡出。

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
  B->>A: Claim(device)（同时发给组内所有设备）
  A-->>B: Releasing（不持有的设备答 NotHolding，正在流转中的答 Busy）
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

实现在 `crates/rose-handoff`，2026-12-02，组协议 v2 见 7.4（2026-12-03）：

- **节点**：`start(host, net, incoming, me, name, roster, config)` 返回 `Handle`，提供 `claim(mac)`、`events()` 以及 7.4 的组操作。每台设备同一时刻只参与一次流转，无论是作为 B 还是 A；这期间收到的 Claim 一律回 `Busy`。B 先问自称持有的成员，再问其余在线成员，一旦有设备回 `Releasing`，就不再等其他设备（连不上的和不回答的设备不会拖慢切换）；如果没有设备持有，B 直接连接。
  - 先问自称持有者的原因：成员发布的持有信息可能过期（一台主机只能从自己 App 发布的内容得知自己的链路），所以先问自称持有的成员，再问其余所有在线成员，每个持有者在释放前自行核对链路。
- **接口**：`Host` 有三个方法：`holding` 查是否持有音频，`release` 先暂停播放，再同时结束控制会话和断开音频，最后等进行中的控制连接收尾（最多 5 s，见 12.6），`acquire` 连接并设为默认输出。`Network` 有 `open(peer)`（返回一个有序的消息对话）和 `set_members`（接受哪些主机的连接）。测试用的是假实现：假耳机按 12.6 的实测行为建模，同一时刻只能连一台，被占用时其他设备连不上；网络在内存里转发，只接受对方节点列出的主机，并能切断某台主机。
- **超时**：首个回答 5 s，A 释放 12 s，B 连接 8 s，A 等 Done 的时间是"连接超时 + 5 s"，B 等 Restored 15 s。对话中断（例如 B 的进程退出）按 Failed 处理，A 会重新连回。
- **清理**：认领对话被丢弃（`drop`）时，持有方重新连回耳机。认领方的连接尝试超时后仍可能在寻呼耳机，所以失败后先 `release`，再通知持有方 `Failed`，让它恢复。Android 断开 profile 后再 `dropBrEdrAcl`，见 12.6「两端真机互切实测」。
- **事件**：`In(Switched)` 表示已切到本机，带上一个持有者和"释放 / 连接"的耗时；`Out` 表示已切走；`Restored` 表示对方没连上，本机已重新连回。通知文案（「已从 X 切到本机」）由这些事件生成。
- **仲裁**：第一期只有手动触发，所以先到的请求先处理，后到的回 `Busy`。时间戳、优先级和冷却时间留到第二期自动流转时再加。
- **控制连接跟随音频**：BLE 控制会话由当前持有音频的设备掌握。i5 同时只接受一个 BLE 控制连接（12.4），所以这条限制保留。持有者把状态同步给组内其他设备、接受远程命令，尚未实现，设计见 7.4。
- **i5 的音频链路行为**（2026-12-02 实测，见 12.6）：一端持有音频时，另一端的 `Device1.Connect` 失败（`br-connection-busy`），i5 不会被抢走，所以 B 必须等 `Released` 之后再连。任一端手动断开后，30–40 s 内 i5 不回连任何一端，所以第一期 A 释放时不做"锁定禁止回连"，只断开；如果以后观察到宿主自己回连（例如 Android 的自动重连），再加锁定。例外是 A 自己挂着的 LE 连接：Linux 持有经典链路时，BlueZ 的 `Bearer.LE1.Connect` 会一直挂起，经典链路一断就立刻连上，把 i5 从 B 手里抢走，而 `LE1.Disconnect` 和 `Device1.Disconnect` 都取消不了它。所以 A 要等这条连接连上再断开后才回 `Released`。
- **触发方式**：第一期只做手动触发，入口有托盘、全局快捷键、通知 Action、快捷面板、融合设备中心。第二期加入自动触发：本机开始播放、来电、用户在本机上操作时。
- 切换结果通过第 6 节的通知显示，例如「已从 MacBook 切到本机」。

### 7.3 组网：iroh

- **传输**：iroh 1.5（Rust，基于 QUIC），预设 `presets::N0`。只凭公钥拨号：n0 的 DNS 发现和中继负责找路径，同一局域网内直连，跨网络时先尝试 NAT 打洞，打洞失败再走中继。两台设备之间一条 QUIC 连接，每个对话（同步对话或一次 claim，见 7.4）是其中一条双向流，传带长度前缀的 JSON 消息（ALPN `openrose/handoff/2`）；只接受节点列出的主机的连接。
  - 一对主机之间只留一条连接，认领双向复用：对端会用同一条连接反向发起认领，所以出站连接同样接受对端的 bi-stream，与入站连接一视同仁（12.6）。邀请码带主机的全部地址（数百字符），QR 用最低纠错级别 `EcLevel::L`，矩阵才小到能在屏幕上扫描。
- **身份与配对**：每台设备有一个 ed25519 密钥（32 字节，由 App 保存），它的公钥就是设备 ID。配对用一次性票据，ALPN `openrose/pair/2`：发起方生成 `openrose-pair:<公钥><16 字节密钥>;r=<中继>;i=<地址>…` 并显示成二维码，有效 10 分钟，只能用一次；扫码方直接拨票据里的地址（不用等发起方的 DNS 记录，没有外网的局域网也能配对），双方交换名字后各自把对方写进名册，同步后两边的组合成一个。不需要账号系统。
- **中继**：开发阶段用 n0 的公共中继，发布时自己部署 `iroh-relay`。
- **约束**：iOS 进入后台后收不到请求；桌面端要常驻托盘；Android 开启流转后要保持前台服务。切换延迟主要来自蓝牙重连。

### 7.4 组协议 v2（2026-12-03，第 1–3 步和第 4 步的协议部分已实现）

v1 只有流转对话，组内设备之间没有共享状态，只在发起 claim 的那一刻临时询问。导致的问题：UI 不知道当前持有者（第 8 节）；没在本机连过耳机的设备不能 claim；成员只有两两配对、不会传递，`forget` 只删本机；不能远程控制。v2 推倒重来，不兼容 `openrose/handoff/1`；旧的 `handoff.json` 只保留密钥（设备 ID 不变），设备组作废，所有设备重新配对一次。crate 仍叫 `rose-handoff`：它对外做的就是流转，设备组只是手段。

**状态分两类，每条事实只有一个写入者，不需要共识：**

| 类别 | 内容 | 谁写 | 合并 |
|---|---|---|---|
| 名册（`Roster`） | 成员表、耳机表 | 任何成员 | 每个条目带 Lamport 时钟，时钟大的胜出，相同时按 `PeerId` 定先后；删除留墓碑 |
| 持有状态（`Vec<Held>`） | 本机持有的耳机及其会话快照 | 这台主机自己 | 同一条对话内按序到达，取最新；对话断开即作废 |

名册很小，每次变化推送全量。合并满足交换律、结合律和幂等，网络分区恢复和并发修改不用特殊处理。名册的时钟不上线：它总等于最大的条目时钟，收到时据此还原。

**同步对话**：每台设备主动拨名册里所有离线成员（启动时、名册变化时、每 30 s、以及 `redial()`，例如网络切换后），所以从 B 学到 C 之后，A 直接按公钥连 C。双方先互发 `Hello`，之后名册变化时发 `Roster`，持有状态变化时发 `Held`。在线就是这条对话还在。两台设备同时互拨时，双方都保留 `PeerId` 较小的一方拨出的那条。claim 每次另开一条对话，第一条消息区分用途。

```rust
enum Msg {                                       // 包在不透明的 Frame 里交给网络适配器
    Hello { roster: Roster, held: Vec<Held> },
    Roster(Roster),
    Held(Vec<Held>),
    Claim { mac }, Releasing, Released, NotHolding, Busy, Refused { reason }, Done, Failed { reason }, Restored { ok },
}
struct Roster { clock: u64, members: BTreeMap<PeerId, Entry<Member>>, headphones: BTreeMap<Mac, Entry<Headphone>> }
struct Entry<T> { at: Stamp { clock, peer }, value: Option<T> }   // None 为墓碑
struct Member { name: String }                              // 只由成员自己改
struct Headphone { model: ModelKey, name: String }          // 任一主机连上新耳机时登记
struct Held { mac: Mac, session: Option<SessionView> }      // 持有音频链路；有控制会话时带快照
```

消息仍是带长度前缀的 JSON。`SessionView` 是 `DeviceState` 的可序列化投影：型号用 `ModelKey { id, branch }`（`id` 不唯一，OpenFeel 等按广播前缀分支），不带上报时间（`Instant` 只在本机有意义，收到时记为接收时刻），`pending` 照传；收到后经 `state(at)` 还原成 `DeviceState`，远程模式直接复用 `view.rs`，本机不认识的型号还原为 `None`。serde 只加在这一层，`rose-proto` 的枚举在这里各有一份镜像，两个方向都用穷举 `match` 转换，新增变体会编译失败而不是在网上丢失。`Mac` 在 `rose-session`（`rose-platform` 和 `rose-handoff` 都依赖它），文本形式 `0A:1B:2C:3D:4E:5F`，不带 serde。

**流转**：先问自称持有的在线成员，它说不持有（发布的状态过期）再问其余在线成员，都没有就直接连；对话同 7.2。MAC 和型号取自耳机表，本机不必先连过。草案里的 `HolderOffline`（持有者已知但离线时直接报错）没有做：持有状态随对话断开作废，离线成员的持有状态无从得知。

**远程控制**（未实现）：B 打开在 A 上的耳机时，hub 进入远程模式：快照取自 A 的 `Held.session`，命令走新的请求对话 `Command { mac, command }`，A 用本机会话执行并回 `Applied(WriteOutcome)` / `NotHolding` / `Failed`。界面仍由 `ModelView` 驱动，另加"由 A 连接"的标识。

**成员**：配对沿用一次性票据，成功后双方各自写入对方，同步时合并名册（各自已有的组合成一个）。任何成员都能移除任何成员（包括退出），墓碑同步到全组；被移除的主机从名册看到自己的墓碑后清空名册、断开所有对话。被移除时离线的主机回来后照常拨号：成员仍接受名册里有墓碑的主机的连接，回它一份名册后挂断，它就知道自己被移除了。改名由成员自己写 `Member.name`。

**接口**：

```rust
pub fn start(host: impl Host, net: impl Network, incoming: mpsc::Receiver<(PeerId, Conversation)>,
             me: PeerId, name: String, roster: Roster, config: Config) -> Handle;

pub trait Host: Send + Sync + 'static {   // 取代 AudioLink；远程控制时加 command
    fn holding(&self, mac: Mac) -> impl Future<Output = Result<bool, String>> + Send;
    fn release(&self, mac: Mac) -> impl Future<Output = Result<(), String>> + Send;
    fn acquire(&self, mac: Mac) -> impl Future<Output = Result<(), String>> + Send;
}
pub trait Network: Send + Sync + 'static {   // iroh 和内存两个适配器
    fn open(&self, peer: PeerId) -> impl Future<Output = Result<Conversation, String>> + Send;
    fn set_members(&self, members: Vec<PeerId>);   // 名册里的全部主机，含已移除的
}

impl Handle {
    pub fn view(&self) -> watch::Receiver<GroupView>;   // 成员及在线、耳机、持有者及其会话快照
    pub fn roster(&self) -> watch::Receiver<Roster>;    // 应用落盘到 handoff.json
    pub fn events(&self) -> broadcast::Receiver<Event>;
    pub fn publish(&self, held: Vec<Held>);             // 应用在本机连上、切走、切来耳机时调用
    pub async fn claim(&self, mac: Mac) -> Result<Claimed, ClaimError>;
    pub fn add_member(&self, peer: PeerId, name: String);   // 配对成功后
    pub fn remove(&self, peer: PeerId);
    pub fn rename(&self, name: String);
    pub fn add_headphone(&self, mac: Mac, headphone: Headphone);
    pub fn forget_headphone(&self, mac: Mac);
    pub fn redial(&self);
}
```

配对仍在 iroh 适配器 `net::Net`（`invite` / `pair`），它只跟 iroh 有关；配对成功后应用调用 `add_member`。

名册的合并在 `roster.rs`，是纯函数，`tests/roster.rs` 用 proptest 随机操作序列测合并性质（交换、结合、幂等、全量交换后一致、本地新写入胜出）；`tests/handoff.rs` 用内存网络测传递发现、持有者显示、离线、移除传播（含移除时离线的主机）、分区恢复、定向 claim 与过期持有状态的回退，以及 7.2 的各种 claim 结局；`tests/net.rs` 在真实 iroh 网络上配对、同步、双向切换（需联网，`--ignored`）。

**能实现的功能**：显示当前持有者和成员在线状态；任何组内设备一键切到本机；持有者离线时明确提示；远程查看和控制（降噪、EQ 等，写入结果照常显示）；扫任一成员的码即加入全组；移除和改名全组生效；多副耳机各自流转；两个组合并。在此之上容易追加：自动流转（第二期）、跨设备的低电量和断开通知、远程让持有者释放（iOS 需要）、快捷面板和托盘里的远程控制、iOS 从耳机表拿到经典 MAC。做不到：持有者离线时的远程控制；iOS 在后台时被控制或被抢；不运行 OpenRose 的设备。

**持有状态的来源**：应用订阅 4.3 的 `Platform::audio_changes()`（Linux 监听 `Bearer.BREDR1` / `Device1` 的 `Connected`，Android 用 A2DP / HEADSET 的连接状态广播），任何来源的音频链路变化都重新发布；只发布本机最近连过的那副耳机。系统设置里连断耳机时是否及时触发，未实机验证。

**风险**：Android 每个成员多一条常驻连接，耗电要实测；任何成员都能移除别人，只适合"自己的设备"，组里有别人的设备时要换管理员模型；被移除的成员如果同时改了名，且它的时钟更大，改名会让它重新回到组里（概率很低，未处理）。

**顺序**：~~`roster.rs`、`Mac` 和 `SessionView`~~ → ~~节点的连接与同步、`view()`~~ → ~~claim 定向询问~~ → 应用侧：~~`handoff.json`、`publish`、名册接线、持有者与在线状态的界面~~（2026-12-03） → 远程命令和 hub 远程模式。

## 8. UI

- 桌面端、iOS 和 Android 都使用 NSH mixed 模式（TSX 界面 + Rust nshm）；Android 的系统组件在 Java 组件库里（4.1）。
- 页面：设备列表、设备主页（电量、降噪、EQ，按能力显示）、更多设置（触控、提示音、寻机）、流转（设备组、配对、当前持有者）、诊断（连接信息、问题报告、原始报文日志），以及 Android 快捷面板。
- 界面基础控件直接使用 `shadcn-nsh`（`github:aningdev/shadcn-nsh`）的 **Apple** 主题（`app/theme.json` 配启动时 `selectTheme(apple)`），图标使用 `nsh-icon` + `nsh-icon-lucide`；`app/src/ui/` 仅保留应用级辅助封装（`AppBar`、`Page`、`TabBar`、`Screen`、`confirm`、`motion`），设计规范记录在 `app/DESIGN.md`。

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
| 7 | 自动流转；按用户报告逐个修复其他型号 | — |

## 10. NSH 技术验证门槛

五项全部通过才正式采用 NSH，任何一项不通过就把外壳换成 Flutter：

1. Linux 上用 NSH mixed 模式加 btleplug 写的 nshm，能读到 i5 电量。
2. 一个 APK 同时包含 NSH 界面、前台服务和 LSPosed 入口，在 HyperOS 4 上能正常加载。
3. Windows 托盘和全局快捷键可用。
4. iOS 能配置 `bluetooth-central` 后台模式（已确认 NSH 0.8.0 `nsh.json` 支持 `ios.infoPlist` / `macos.infoPlist` 及 `infoPlistStrings`，已写入 `app/nsh.json` 并在 macOS `.app` 实测生效）。
5. 从点击通知到快捷面板内容画出来，冷启动 ≤ 300 ms [目标，按测试机实测]。超标时先试让面板 Activity 持有一个预热好的 `NshView`；仍然不行，就只把面板改用 Kotlin 原生实现。

## 11. 风险

| 风险 | 应对 |
|---|---|
| 49 个配置里只有 i5 有实机数据 | 设置默认全部可用；写入没生效时提示一键报告，附原始报文（3.4） |
| Windows 主动连接和释放音频依赖非公开路径 | Windows 在流转中先只做"释放方"，验证通过后再升级 |
| HyperOS 更新导致 Hook 点失效 | 按特征定位，按版本维护特征表，失败时静默退出；通知和面板不依赖 Hook，照常可用 |
| i5 被释放后的回连行为在更长时间、或入盒再出盒时未知 | 12.6 已测 30–40 s 内不回连；更长时间和入盒再出盒的情况，在阶段 4 实测时观察，结果回写第 7 节 |
| 焦点通知权限 Hook 失效（插件的鉴权位置随 SystemUI 插件版本变化） | 判断链见 6.4；备选 Live Update 或由 `com.xiaomi.bluetooth` 代发；最坏情况降级为普通通知 |
| 小米系统"自启动"管控拦截唤醒 | 增强模式由系统进程拉起；普通模式下引导用户授权 |
| HyperOS 冻结只有前台服务的进程：服务启动 3 s 后 SmartPower 判为 idle，GreezeManager 冻结整个 uid，Rust 线程停住，通知不再更新（2026-12-01 实测） | 普通模式下首次使用引导用户把省电策略设为"无限制"（已实现，见 12.4；实测解除）；增强模式由 LSPosed 模块免冻结 [待验证]；保持 BLE 连接时系统是否自动免冻结 [待验证] |

## 12. 当前进展（2026-12-02）

### 12.1 阶段 0：NSH 技术验证

下表引用的 `spikes/` 目录在 2026-12-01 阶段 5 开工后删除，代码可在提交 `23bf6dc` 中查看。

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
- `fixtures/validation.toml`：49 个型号 × 能力的验证等级；只有 i5 的 14 项为 `read`，其余为 `static`。（2026-12-05 移除，见 3.4；网站改读 `fixtures/models.toml`。）
- 跨 crate 测试（`crates/rose-registry/tests/codecs.rs`）：每个型号都能构建编解码器和握手；型号表里的每个选项都被对应编解码器接受；i5 实机回包端到端解码为左 100%、右 98%、盒缺失。

唯一有实机数据的是 i5 的 13 条初始化回包。其余族的接收布局都由 RoseLink 的解析偏移推得，下列问题需要实机确认：

| 族 | 待确认 |
|---|---|
| F8 | 没有任何真实 RX 样本；`LEN`（byte 3–4）是否等于 TYPE 起的字节数（RoseLink 不读它，我们靠它在字节流里分帧）；CERAMICS-X/EXPLORER 按键记录的槽位顺序 |
| ZT | i3 降噪回包尾部格式；HeadFeel ANC/通透档位写 01–03、读 00–02 的不对称；i3 隐藏搜索写读极性相反 |
| RS Common | 除 SportFeel 外各型号的 `LL` 语义；触控/佩戴检测 `0` 是否表示开启（与 OpenFun/SportFeel 文档冲突） |
| RS Common V2 | 空间音频、耳道自适应（`33/38/3A/3D`）的回包按 RoseLink 3.8.7 `RsCommonV2Receiver` 解码（只读第一个值字节，取值与发送相同），没有实机样本 |

RS Common 实机回包（SportFeel，固件 `0 1 2`，2026-12-07，issue #17 原始日志）：RX 帧为 `DD SS LL TAG VALUE.. AA`，帧头是 `DD` 而不是 TX 的 `FF`；`SS` 每帧递增，`LL` 含 tag，结尾有 `AA`，无校验。电量 `0c 50 64 00` = 左 80%、右 100%、盒 0（未回报）；`FA` 查询先回一帧 `01 FE`（RoseLink 也不处理，保留为 `Unknown`）。

RoseLink 3.8.7 接收端核对（2026-12-09，Blutter 静态分析，`libapp.so` SHA-256 `21e12efd…3aa0`）：每条通知（或 SPP 读到的一块）转成 hex 后整条交给 `receiver.process`，按固定偏移取字段，越界即抛异常、整条丢弃；RS Common、F8、ZT 都不缓冲、不拆多帧。各族实际检查的只有：RS Common 什么都不查（tag = byte 3）；F8 只查 byte 1 ∈ {`27`,`28`}；ZT 只读 byte 5–6 作 key，不查 `09 FF`、长度和校验；RS Common V2 有真正的分帧（`dd`/`ff` 头、LTV、两种校验和）。据此 RS Common 接收端不再认帧头，只用 `LL` 和它指向的 `AA` 分帧，分不出帧的字节等下一帧到来后按 RoseLink 偏移读取；F8 只要求 byte 1 为 `27`/`28`，仍用 `LEN` 分帧。ZT 保持 `09 FF` + 长度 + 校验，因为 i5 实机回包符合，且 SPP 字节流需要它找帧边界。

OpenLink 增益（同一次分析，`analysis/3.8.7/openlink-gain.md`）：3.8.7 的 `OpenlinkDeviceConfig` 有增益设置项，初始化在 `getInfo` 之后立即发 `ff 00 02 fa 45 aa`；设置为 `ff 00 02 45 <0|1|2> aa`，写后不回查；回报 tag `45`，取 byte 4 低半字节按十进制读，RoseLink 不查范围。其他 RS Common 型号都没有这一项。型号表现在由 rose_reverse 的 3.8.7 清单生成，增益控件直接来自 OpenLink 的配置。[待验证] 没有增益回包的实机样本。

SportFeel 实机写入（issue #18，2026-12-09，固件 `0 1 2`，Android）：电量、固件、多点、游戏模式（`0e 01/00`）、空间音频（`33 01/00`）读写正常。触控开关发 `0e 02` 时耳机回 `0e 00`（游戏模式关），提示音量发 `5c 02` 后回查仍为 `2e 01`。原因是 RS Common 有 7 个设置命令照抄了 Blutter 里未还原的 Dart Smi 常量（打印值是真实值的 2 倍，如 `r16 = 92` 实为 `0x2E`）。按 RoseLink 3.8.7 `RsCommonSender` 改为：触控 `07 00/01`、佩戴检测 `08 00/01`、降噪 `09 01..04`、ANC 档位 `2C`、通透档位 `2D`、提示音量 `2E`、查找 `2F 01..04`（与语言 `2F 00/01` 同一命令字）。另外每次查询或设置按键后回包序号恰好缺一帧：按键记录约 21 字节，Android 默认 ATT MTU 23 只容得下 20 字节的通知，耳机不发。`RoseBle` 现在连接后先 `requestMtu(512)`，在 `onMtuChanged` 里再发现服务，与 RoseLink 的顺序一致（MTU → 服务发现 → 订阅）。修复后复测（issue #18，2026-12-10，同一台 SportFeel，测试版构建自 `7570b9a`，CI run 48296583568）：报告者回复触控开关、手势当前设置显示、提示音量和查找设备"可全部正常显示和使用"；只有文字确认，没有附新的原始日志。

发送常量审计（RoseLink 3.8.7，`.re/tx-audit.md`）：RS Common V2 和 F8 没有 Smi 未还原的错误。ZT 只有 HeadFeel 与 RoseLink 不一致，已改：查找开始发 `0E 02`（`ZtSender.setFindDeviceLeft/Right` 按类分支，只有 i5 类发 `0E 82`）；提示音量查询 `0E 06`，回包也走 `0e06`（`ZTReceiver` 对 HeadFeel 跳过 `0e03`，长度 11 取 byte 9 低半字节，否则取整字节，不加 1）；档位查询 `06 07`，回包同时含两个档位（长度 12 时 byte 9 为 ANC、byte 10 为通透，否则对调）。HeadFeel 由配置构造 `ZTReceiver` 时 `field_13 = true` 区分。V2 查询空间音频时补上开关面板的 `33`。ZT `0101` 的 byte 13/14 在 RoseLink 日志里标为"入仓"而非充电，这里仍按充电显示，待定。[待验证] 没有 HeadFeel 实机数据。

编解码器有意偏离 RoseLink 的地方：

- RoseLink 会把无法识别的值强制归为默认值（F8 EQ 线值 `02` 折成 `0`；未识别的字节折成「关」），或在十进制解析 `0A..0F` 时抛异常丢掉整帧；这里一律保留为 `Unknown`（或不应用），不臆造取值，也不丢帧，原因是折叠会把设备的真实状态误报给界面。例如 AGATE 只列 Rock(0) / HIFI(1)，线值 `02` 保持 raw；OpenFeel 没有 ROCK，线值 `2` 保持 raw；V2 的越界值保留但不应用，长度错误按畸形帧处理；`2B 0A` 通不过 RoseLink 的十进制解析，这里保留记录。
- CERAMICS 的 ROCK 回读保留线值 2，不按 RoseLink 折叠为 0。
- RS Common V2 校验和不符的帧一律拒绝，比 RoseLink 更严格：校验和错误的帧内容不可信，宽松解析会把噪声当事件。

### 12.3 阶段 2：会话引擎与 Linux 客户端（进行中）

`cargo test --workspace` 全部通过（共 240 项，新增 rose-session 6 + 19、rose-platform 5）；NSH 应用 `nsh check`、`nsh build`（无警告）、`nsh test`（20/20）通过。

- `rose-session`：单任务持有编解码器和链路；FIFO 发送，写完成后等 `write_gap_ms`；握手、缺字段每 1800 ms 补查（最多 4 轮）；写入后 1 s 内等回包，没有就补查一次再等 1 s，结果为 一致 / 不一致 / 未确认；设置命令不自动重发；编码前依次检查机型是否提供该能力、写入值是否在机型的选项列表内（`admit`，由 `setting.rs` 的 Setting 表驱动）、固件门槛，编解码器只判断线格式能否表达该值。测试使用模拟链路和暂停时钟，i5 的实机回包可以走到 `Loaded`。
- `rose-platform`（Linux，btleplug）：`scan`、`connect`；移植了 BlueZ 的几个问题处理（重复 Connect 直到控制服务出现、首次写入 `NotConnected` 后重绑一次、断开两次）。
- `openrose` 命令行：`scan`、`read`、`set`，支持 `--json`、`--log`。
- NSH 桌面应用 `app/` + `app/ext/openrose/`：设备列表、设备主页、更多设置、诊断四个页面，界面按 `ModelSpec` 能力生成；写入显示等待中，再显示会话给出的结果。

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

F8 多点状态（2026-12-01 修复）：F8 解码器原来从不发出 `Event::Multipoint`，CERAMICS_X、CERAMICS_X_7034、EXPLORER 的多点开关一直显示"未回报"，补查用满 4 轮。现在对 `audio_multipoint_coupled` 的型号，音频模式回包同时给出多点状态：音频模式为 7 即开启，其他即关闭（RoseLink `_checkValueIsOn`：`audioMode == audioModeIsMulDeviceValue`，F8 配置用默认值 7）。没有实机数据。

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

未做 / 已知问题：通知没有操作按钮（「切换降噪」已在阶段 5 补上，见 12.5）；App 图标仍是 NSH 默认图标；在场去重（重复"出现"不重连）只有日志证据，没有构造出重复事件实测；控制连接断开而音频仍在的"真断开"提示没有实测（构造不出），只按逻辑；音频链路按控制地址查，经典地址与 BLE 地址不同的型号会被当作"音频已断"而不提示；电脑的 BlueZ 仍会在耳机出盒时抢 LE（i5 是电脑上 Trusted 的已配对设备），第 3 项实测时在电脑上用脚本随时断开它。省电引导只在小米系统上出现，其他厂商（华为、OPPO 等）的后台管控未处理；小米系统的"自启动"开关没有引导（伴随设备拉起在实测中不受它影响）。

### 12.5 阶段 5：HyperOS Hook（进行中）

**逆向**（2026-12-01）：结果见 5.1 和 6.4。识别、电量先走第三方路线（`+XIAOMI` 上报），降噪伪装放到最后。

**LSPosed 模块与唤醒**（2026-12-01）：

- 模块并进 `android/rose-host`（libxposed API 102，`compileOnly`）。入口 `xposed/RoseModule`；`META-INF/xposed/` 下 `minApiVersion=102`，静态作用域为 5 节表里的 4 个包，按包分发：`com.android.bluetooth`（唤醒）、`com.android.systemui`（焦点通知）、`com.xiaomi.bluetooth` 和 `com.milink.service`（伪装，5.2）。所有 Hook 用 `ExceptionMode.PROTECTIVE`，装不上就记日志跳过。
- **唤醒**（`xposed/BluetoothWake`）：Hook `AdapterService.handleProfileConnectionStateChange` 的返回之后。只看 HFP / A2DP，而且只看 App 发布过的地址。连上时显式广播给 `RoseWakeReceiver`（清单里声明，要求发送方持有 `BLUETOOTH_PRIVILEGED`），附带 `Util.getTempBroadcastBundle()`，这是蓝牙栈给自己广播用的前台服务临时白名单（蓝牙 App 持有 `START_FOREGROUND_SERVICES_FROM_BACKGROUND`）。断开时用 `FLAG_RECEIVER_REGISTERED_ONLY` 发，只送达正在运行的进程（`RoseHost` 运行时注册），App 再查音频链路，两个 profile 都断了才结束会话。
- **热重载**（2026-12-06）：`module.prop` 设 `autoHotReload=true`，App 更新时 LSPosed 在作用域里正在运行的进程中重载模块。此前 `RoseModule` 没覆盖 `onHotReloading`（默认返回 `false`），每次更新都拒绝重载，进程一直跑旧 Hook，只能强制停止或重启手机。现在旧一代在 `onHotReloading` 里注销它在 Hook 之外注册的东西（`BluetoothAudioLink` 在 `AdapterService` 上的 receiver、`Disguise` 的远端偏好监听），把 `kept` 交给新一代；新一代在 `onHotReloaded` 里 unhook 全部旧 Hook，再按 `kept` 里的包名和类加载器重装。包回调不会重放，所以已经存在的对象也放在 `kept` 里：正在运行的 `AdapterService`（receiver 直接注册上去）、SystemUI 通知插件的类加载器（直接 Hook 进去）、milink 已注册回调的 `MxBluetoothManager` 集合。`kept` 里只放框架和目标进程的对象，不放模块自己类的对象，否则旧一代释放不掉。从不支持热重载的版本升级上来那一次，旧代码仍会拒绝，要手动重启一次作用域。
- **重启作用域**（2026-12-06）：设置页顶栏的按钮（仅 Android，模块启用时才显示：LSPosed 给 App 递交了服务，`RoseHost` 经 `nativeSetLsposed` 报给 hub，即 `Snapshot.lsposed`）打开对话框，列出作用域里的应用（模块启用时取 `IXposedService.getScope()`，否则读 APK 里的 `scope.list`），默认全选，用户确认后由 `RoseScope` 经 `su -c` 按进程名结束这些包的全部进程（包括 `:core` 这类子进程，`kill -9`）。脚本随后等 2 s 再查一次进程，逐包报告：已重启（系统已拉起新进程，蓝牙和 SystemUI 这类常驻进程）、已结束（下次用到时启动）、未在运行、部分进程未能结束。启动 `su` 失败记为没有 su：KernelSU 和 APatch 对未授权的 App 隐藏 `su`，不会弹授权窗，对话框会引导用户去管理器授权；`su` 非零退出、没跑完脚本或 60 s 没回应记为被拒绝（Magisk 拒绝或授权窗无人处理）。脚本先在本机 `sh`、`bash --posix`、`dash` 下用假的 `ps` / `kill` 验证过，实机结果见下。
  - **输出协议**：脚本输出 `K <包名> <失败数> <已结束 PID…>`，随后 `A <包名> <等待后仍在运行的 PID…>`，最后 `END`；被拒绝的 `su` 不会输出 `END`。PID 用来区分新进程和撑过 kill 的旧进程。取 PID 的 `case` 模式带自己的括号，使 `$( )` 里的 `case` 在各种 sh 上都无歧义。输出只有几行，远小于管道缓冲；先 `waitFor` 再读，使未应答的 root 授权弹窗在超时处结束而不是卡住读取。
- 实机（Xiaomi 14 / HyperOS `OS4.0.0.27.XNCCNXM`，LSPosed v2.2.2 (7958)，Zygisk Next 1.5.0，KernelSU，2026-12-06）：
  - **重启作用域**：以 root 运行与 `RoseScope` 相同的脚本，4 个包的 8 个进程全部结束，`com.android.bluetooth`、`com.xiaomi.bluetooth`、`com.android.systemui` 和 milink 被系统立即拉起。之后新进程里的 Hook 全部装上（唤醒、音频链路控制、两处伪装、焦点通知）。注意：覆盖安装后，LSPosed 要过一会儿才发出"模块更新完成"通知（`lsposed_module_updated`）；在这之前重启的进程里不会加载模块。另外，用 `adb shell su -c <脚本>` 测试时，整段脚本要加引号，否则管道后面的部分以 shell 用户身份运行，`kill` 会报 `Operation not permitted`（App 里用 `ProcessBuilder` 传参，没有这个问题）。
  - **重启作用域，逐包结果与按钮**（2026-12-06，同一台手机、同一固件，Android 17）：设置页顶栏的按钮在模块启用时出现，停用模块后消失；对话框遮罩盖住状态栏。14:28:55 在 KernelSU 里撤销 OpenRose 的超级用户权限后重启，`RoseScope` 启动 `su` 直接失败（`no su`），没有授权窗，对话框显示"OpenRose 没有 Root 权限"，印证了 KernelSU 对未授权 App 隐藏 `su`。恢复授权后按 PID 核对的一次全选重启（14:36）：`com.android.bluetooth` 23281 → 29465、`com.android.systemui` 23233 → 29429、`com.xiaomi.bluetooth` 18766 → 28361，均为"已重启"；`com.milink.service` 结束了 27887 和 `:ui` 23245，2 s 内没有新进程，为"已结束"。对话框显示与日志一致。注意：这台手机上 `ps -o STIME` 不计休眠时间，熄屏过的进程启动时间会显示得偏早，不能拿来判断进程是不是新起的（一度把 14:29 重启后的小米蓝牙误判成没被结束）；要看 PID 或 LSPosed 的 Hook 安装日志。
  - **自动热重载**：新版装上并重启作用域后，再覆盖安装一次，约 25 s 后各进程（`com.android.bluetooth`、`com.xiaomi.bluetooth`、`com.android.systemui`、`com.milink.service:ui`、`com.milink.runtime`、`com.milink.crossdeviceservice`、`com.xiaomi.vtcamera`）都打出 `hooks of … reloaded`，进程号不变；蓝牙进程打出 `audio link control installed on the running service`，SystemUI 在保留下来的插件类加载器上重新打出 `focus notifications pass`，没有警告或错误。
- **地址白名单**：App 经 libxposed 的远端偏好发布，组 `wake`、键 `addresses`，内容是"地址 → 型号"表里的全部地址；只有新型号写入时才更新。LSPosed 在 App 的 uid 变为活跃时，调用 authority 为 `<applicationId>.XposedService` 的 provider 递交服务 binder。App 没用 `io.github.libxposed:service`，因为它含 record，nsh 打包不了（4.1）；改为自己的 `RoseXposedProvider`，直接调 `interface` aar 里的 `IXposedService.requestRemotePreferences` / `updateRemotePreferences`，diff 格式与 libxposed 的 `RemotePreferences` 相同。

实机（Xiaomi 14 / HyperOS 4，模块启用，两个 spike 模块已卸载，整机重启后）：

| 项 | 结果 |
|---|---|
| Hook 装入 | LSPosed 日志 `(com.android.bluetooth)[io.github.dohex.openrose,OpenRoseHook] audio link wake installed` |
| 白名单发布 | App 启动时收到服务 binder；LSPosed 的 `modules_config.db` 里出现 `io.github.dohex.openrose / wake / addresses` |
| Hook 单独唤醒 | 临时禁用 `RoseCompanionService`，杀掉进程，耳机入盒再出盒：21:36:17.392 `Start proc … for broadcast RoseWakeReceiver caller=com.android.bluetooth`，0.11 s 后发出通知，3 s 后电量到达；`RoseService` 前台运行，类型 `0x10`，没有前台服务启动被拒的记录。测完恢复组件 |
| 与伴随设备同时存在 | 两路"出现"都到达 `RoseHost`（companion 21:33:16.348，Hook 21:33:16.957 / 17.045，A2DP 和 HFP 各一次），由 `present` 按地址去重；断开时 Hook 也各报一次 |

之后每次进程启动（21:30:42、21:31:28、21:36:17）都收到了服务 binder。重启后第一次启动时，App 还是没有加日志的版本，那次有没有收到无法确认。

**超级岛与切换降噪按钮**（2026-12-01）：

- `RoseFocus` 给前台服务的通知加 `miui.focus.param` / `pics` / `actions`，内容见 6.3；`xposed/SystemUiFocus` 在 SystemUI 插件里只给 OpenRose 放行，见 6.4。
- 「切换降噪」：通知 Action → `RoseNotificationReceiver`（不导出）→ `RoseHost.nativeCycleNoise` → hub 的 `cycle_noise`。下一个模式由 `command::next_noise_mode` 决定：耳机回报的触控循环里有两个以上模式时在循环里轮转，否则在型号的全部模式里轮转，顺序都按型号表；当前模式不在其中时取第一个。只在已连接且降噪模式已知时显示按钮。

实机（同上设备，`notification_focus_protocol=3`）：

| 项 | 结果 |
|---|---|
| 权限 Hook | 结束 SystemUI 进程后自动重启，LSPosed 日志 `plugin watch installed`、`focus notifications pass for io.github.dohex.openrose`；插件日志里岛的 `tickerData` 就是我们发的 JSON |
| 大岛 | 耳机出盒：先浮出展开态，然后是大岛「🎧 左 90%　右 92%」，电量变化（92% → 91%）原地更新；60 s 后按 `islandTimeout` 消失 |
| 与音乐岛并存 | 网易云播放中连上：我们是大岛，音乐被收成小岛 |
| 切换降噪 | 第一版按钮看不见（缺 `type`，见 6.3）；改成文字按钮后，用户在焦点卡片里点击，模式从「风噪」切到「降噪关闭」，大岛和通知同步 |

未做：我们的小岛（电量环）没有实际看到，因为没有构造出优先级更高的岛挤压我们的情况；没装模块时的降级（应为普通通知，按代码推断）和 Live Update 路线（6.4）没有实测。

**「连接提示」设置**（2026-12-01，见 6.5）实机：卡片在浅色、深色下都正常；选「5 分钟」后通知里 `islandTimeout` 立即变为 300；关掉开关后通知立即换到 `connection_quiet`、去掉 `miui.focus.param`，停留时间一行收起；关着时耳机入盒再取出，用户确认没有弹出、没有岛，通知栏里有普通通知；再打开恢复 `connection` 渠道，停留时间保留 300。

**小米耳机伪装**（2026-12-02，设计见 5.2）实机（同上设备；装包后结束 xbt 和 milink 各进程，由系统重启）：

| 项 | 结果 |
|---|---|
| Hook 装入 | LSPosed 日志 `(com.xiaomi.bluetooth) xiaomi headset disguise installed`，milink 的 `com.milink.service`、`:core`、`:audio`、`:provider`、`com.milink.runtime` 等各一条 `milink headset disguise installed` |
| 发布 | `modules_config.db` 出现 `disguise / device_id`、`addresses`、`state` |
| 设置·耳机页 | 打开是小米原生耳机页（`MIUI_HEADSET_SUPPORT` = `01010906,…`），电量 98% / 99% / 盒"-"，与 App 一致；初始模式由 `getCachedInfos` 得到；在页里切降噪 / 关闭 / 通透，xbt 日志 `noise mode … sent to the app`，App `com.xiaomi.bluetooth sets the noise mode … to …`，耳机切换 |
| 设置页实时更新 | 第一版推送少一个逗号（15 个字段），设置页丢弃，只有重进才更新；已改为 16 字段，改后没有再在设置页实测 |
| 融合设备中心卡片 | 用户确认：电量与 OpenRose 一致；在卡片里切换模式耳机跟着切；卡片开着时从 OpenRose 通知切换，卡片即时更新 |
| 小米手环 | 用户报告（2026-12-03）：手环经它连接的手机控制耳机，在手环上切降噪，耳机跟着切换，但手环仍显示旧模式。抓日志（2026-12-03，Xiaomi 14 `houji` HyperOS OS4.0.0.27.XNCCNXM，Xiaomi Smart Band 9，i5）：**命令路径**为手环 → `com.mi.health:device`（`MilinkHelper.handleHeadsetControl` → `Cir_HeadsetServiceController.setNoiseCancelling`）→ milink `:core` `HeadsetLocalServiceImpl.updateHeadsetMode`（`caller= com.mi.health`）→ `setAncStateBlock` Hook → App。**状态路径**：小米运动健康是 milink headset 服务的 circulate 客户端，读 `DiscoveryHost` 推送的 `HeadsetInfo`，它来自 `AncBatteryController` 的模型，也就是 Hook 经 `mCallbackProxy.onReportAncState` 喂进去的那份；`HeadsetModeChanged` 推送随之发出，不需要另外的出口。**故障时**（13:29–13:38）App 每次切换都报「已写入，设备没有回报」，没有发布新 `state`（`modules_config.db` 里仍是旧模式），milink 收不到 `onReportAncState`，模型停在旧值，手环自然不变。另见：13:29 那个 `:core` 进程在 `connectMma` 后没有 `onBatteryLevel` / `onReportAncState`，模型一直是 `AncNotSupport`、电量 -1，原因未查（推测连接时 App 尚未发布 `state`）；结束 `:core` 让系统重启后，新进程连接时即报了电量和模式，13:38 起 App 每次发布都即时到达（连续 `onReportAncState` 和 `HeadsetModeChanged`），远端偏好监听正常。约 13:38 App 自行恢复确认（用户报告"突然都正常了"，没说是否重连），手环随之显示新值。结论：手环不回传是 App 会话收不到 i5 的上报所致，不是 Hook 缺出口；会话为何一段时间收不到上报（写入有 ACK、确认重查也无回应）未查明，当时没有协议日志 |
| 控制连接 | 整段日志里没有对 i5 的 `registerMMAService`、`checkAndConnect`、`connectGatt`、`connectBleDevice`、`connectSppDevice`、`MMA_CONNECTION_FAILED` |
| 指令延迟 | 广播第一版走后台队列，发出到 App 收到约 0.5 s；加 `FLAG_RECEIVER_FOREGROUND` 后约 1 ms |

未做：设置页的档位映射（5.2 末）；「系统原生弹窗」选项（6.5）；伪装型号可选；小米连接弹窗被拦后有没有其他系统弹窗冒出来，没专门看；模块关闭后 xbt 是否残留状态（按设计不写文件，未实测）。

构建注意：mise 的 `nsh` latest 已是 0.8.0，而 crate 依赖 0.7.2，`nsh package` 会拒绝；本次用 `mise exec github:longbridge/nsh@0.7.2 -- nsh package --target android` 打包。升级到 0.8.0 是单独的工作。

### 12.6 阶段 4：流转（进行中）

**实机摸底**（2026-12-02，电脑 BlueZ 5.88，手机 Xiaomi 14，i5 固件 125；两端都已配对，电脑上 Trusted）：

| 项 | 结果 |
|---|---|
| 手机持有音频（A2DP + HFP，正在播放）时，电脑 `Device1.Connect` | 失败：`bluetoothctl connect` 25 s 无结果；`busctl … Connect` 返回 `br-connection-busy`，bluetoothd 日志 `Unable to get Hands-Free Voice gateway SDP record: Host is down`。手机连接不受影响。推断 i5 当时多点关闭 |
| 手机在设置里断开后 | 15:51:00.3 断开，之后 40 s 内 i5 没有回连手机或电脑 |
| 电脑从空闲连接 | `Device1.Connect` 0.80 s 返回，PipeWire 出现 `bluez_card.D1_02_03_04_14_87` |
| 电脑 `Device1.Disconnect` 后 | 0.72 s 返回，之后 30 s 内 i5 没有回连任何一端 |
| 手机从空闲连接（用户在设置里点连接） | HFP 1.01 s、A2DP 1.34 s 后连上（从 `CONNECTING` 到 `CONNECTED`） |

按此推算，一次切换在蓝牙上的耗时下限约为 A 断开 0.7 s 加 B 连接 0.8–1.3 s。

**Linux 常驻**：用 NSH 桌面 App 的托盘常驻（用户决定）。NSH 0.7.2 的 Linux 平台有托盘（`nsh-platform-linux` 的 `tray.rs`）和系统通知（`notifications.rs`），窗口隐藏后应用可以继续运行（`nsh-core` 的 `runtime/desktop.rs`）；还没有实机验证。

**音频链路：Linux**（2026-12-02）：`rose-platform` 新增 `audio_connected`、`connect_audio`、`disconnect_audio`、`pause_playback`、`route_audio_output`；命令行新增 `openrose audio status|connect|release <地址>`。

- 连接和断开都通过 `org.bluez.Bearer.BREDR1`，只动经典链路，不碰 LE 控制连接（与 4.2 的 `Bearer.LE1` 对称）。没有这个接口的 BlueZ 退回 `Device1.Connect` / `Disconnect`，断开时会连 LE 一起断。
- 释放前通过 MPRIS 暂停所有处于 `Playing` 的播放器，避免声音转到扬声器外放。
- 连接后把耳机设为默认输出：本机用户以前手动选过默认输出（PipeWire 的 `default.configured.audio.sink` 是内置声卡），WirePlumber 不会因为新出现的蓝牙输出设备而切过去，连上 6 s 后声音仍然从扬声器出来。现在的做法是用 `pw-dump` 按 `api.bluez5.address` 找到 `Audio/Sink`（最多等 5 s），再执行 `wpctl set-default`，效果和在声音设置里手动选耳机一样。耳机断开后 PipeWire 退回其他输出，耳机再连上时会切回耳机。麦克风（默认输入）不动，免得 A2DP 被降级成 HFP。

实机：手机断开后，`audio connect` 用 0.41–0.57 s 连上链路，加上切换输出共 0.91 s，用户确认声音从耳机出来；`audio release` 0.73–0.74 s，浏览器从 `Playing` 变为 `Paused`，用户确认扬声器没有外放。

**流转核心 `rose-handoff`**（2026-12-02，设计见 7.2、7.3）：`cargo test -p rose-handoff` 共 10 项通过。其中 9 项用假耳机和内存网络，覆盖：正常切换、无持有者时直接连、本机已持有、B 连接失败后 A 连回、B 连接卡住超时后 A 连回、B 在 `Released` 后消失、两台设备同时抢（一台成功、另一台 `Busy`）、连不上和不回答的设备不拖慢切换、本机正在流转时再次请求；另 1 项是票据的文本往返。做过反向验证：把 A 的"重新连回"改成直接失败，3 项测试变红。真实网络测试（`--ignored`，需要外网）在同一台机器上起两个 iroh 端点：扫票据配对，第二次使用同一票据被拒，然后经 iroh 完成一次切换。`aarch64-linux-android` 的 clippy 通过（ring 用 NDK 的 clang 编译）。

**音频链路：Android**（2026-12-02）：`rose-platform` 的 Android 后端实现了 Linux 那 5 个函数。

- **状态**：A2DP / HFP 的 profile 代理从 `RoseHost` 移到新类 `RoseAudioLink`（`RoseHost` 判断"音频是否一起断了"时也调用它）。区分三种状态：A2DP 已连、只连了 HFP、都没连。`connect_audio` 等 A2DP 连上为止，最多 10 s；`disconnect_audio` 等两个链路都断开，最多 5 s；中间每 100 ms 查一次。
- **连接 / 断开**：需要 `BLUETOOTH_PRIVILEGED`，所以交给 LSPosed 在 `com.android.bluetooth` 里执行（`xposed/BluetoothAudioLink`）。`AdapterService.onCreate` 之后，在它里面注册一个接收器，要求发送方持有 App 声明的 signature 级权限 `<applicationId>.permission.AUDIO_LINK`，然后调用 `connectAllEnabledProfiles` / `disconnectAllEnabledProfiles`（也就是 `BluetoothDevice.connect()` / `disconnect()` 走的路径；HyperOS 的断开方法比 AOSP 多一个 reason 参数，用反射兼容两种签名）。只处理 App 发布过的地址（与唤醒共用 `wake / addresses`）。App 发有序广播，读取结果码：0 表示栈已受理；没有任何接收器回答说明模块没生效，返回"在 LSPosed 启用并重启蓝牙"的提示；`-2` 表示地址未发布；`-3` 表示 Hook 调用失败。
- **暂停**：如果有音乐在播放，`AudioManager.dispatchMediaKeyEvent` 发一次 `KEYCODE_MEDIA_PAUSE`。
- **输出**：Android 会自动把新连上的 A2DP 设备设为活动设备，`route_audio_output` 直接返回 true（实测见下）。

实机（Xiaomi 14，安装后用户同意结束 `com.android.bluetooth`，系统 8 s 内重启了它）：LSPosed 日志出现 `audio link control installed`。用 root 发同样的广播（root 能通过权限检查）：连接返回 `result=0`，广播后约 1.36 s A2DP 连上，dumpsys 显示该设备为 `ACTIVE`；断开返回 `result=0`，约 0.12 s 内 HFP 和 A2DP 都断开；未发布的地址返回 `-2`；用 shell uid（没有该权限）发送时，Hook 日志里没有对应记录，耳机也没被连上。App 一侧的有序广播和 Rust 轮询只编译通过，没有实机跑过，要等 hub 接线后才有调用方。

**App 接线**（2026-12-02，`app/ext/openrose/src/handoff.rs`）：

- **启动**：每个进程启动一次流转节点，跑在 hub 的 runtime 上。Android 由 `RoseHost.start` 调 `nativeStartHandoff(filesDir, 设备名)`，所以系统在没有界面的情况下唤起进程时，也能回应其他设备的 Claim；设备名取"设置 → 关于手机"里的名字，取不到就用 `Build.MODEL`。桌面由第一个界面的 `Rose.follow()` 启动，目录用 NSH 的数据目录，设备名用主机名。
- **状态文件** `handoff.json`（权限 0600，先写临时文件再改名）：本机密钥、设备组（id 和名字），以及 claim 要搬的耳机。耳机取本机最近一次连上的那副：`Hub::connect_model` 连上后调 `remember` 记下地址和型号；流转还没启动时先记在内存里，启动后补写。
- **AudioLink 适配**：release 依次暂停播放、结束本机的控制会话（`hub.disconnect`）、断开音频；acquire 先连音频，再设为默认输出，然后不等待地启动控制会话（`hub.connect_model`）。Android 的在场事件也会启动或结束会话，`connect_model` 遇到同一地址会直接跳过。
- **TSX 接口**（API 版本 6）：`handoffInvite`、`handoffPair(code)`、`handoffForget(id)`、`handoffClaim()`；状态在 `Snapshot.handoff`（本机名字和 id、设备组、耳机、是否正在 claim、最近一次流转 `last`，以及启动失败时的原因），随 `onState` 推送。`last.kind` 有四种：`in` 切到本机、`out` 已切走、`restored` 对方没连上而本机已连回、`failed` 本机 claim 失败；`in` 带释放和连接的耗时，供 20 次实测统计。

检查：`app/ext/openrose` 在 Linux 和 aarch64-linux-android 上 clippy 无警告；`nsh check` 通过；`nsh test` 47/47 通过（沙盒里的假 `Rose` 补了四个方法，调用时报"沙盒没有流转"）。另用一次性测试在临时目录里真实启动了流转：`Snapshot.handoff` 出现，`handoff.json` 权限是 600，生成了配对码，用本机自己的码配对被拒，没有耳机时 claim 返回"先在本机连一次耳机"。测完删掉了这个测试。配对码带上了本机所有地址（IPv4、IPv6、虚拟网卡），有 400 多个字符，二维码放得下，但手输不现实，所以配对界面只做扫码和粘贴。

**界面、托盘、Android 待机服务与扫码配对**（2026-12-02，API 版本 7）：

- **界面**：设备列表加入流转卡片（`HandoffCard`，展示最近一次切入/切走/回滚/失败文案）；设置页加入流转管理卡片（`HandoffControl`，本机名、设备组列表、移除确认）；新增添加设备页（`HandoffPair`，生成并渲染本机配对二维码、复制/换一个、粘贴并本地校验，对端用此码配对后原位切为完成提示）；未连接耳机时的快捷面板同样展示流转卡片。
- **桌面常驻与通知**（`app/src/desktop.ts`）：有已配对设备时启用 `Application.setQuitMode("explicit")`，关闭主窗口留在后台托盘（Noctalia StatusNotifier 实测可用；`nsh-platform-linux` 托盘图标按单色模板绘制，使用透明描边 SVG `icons.headphones`）；托盘菜单常驻「将 <型号> 切到本机」，流转结果通过系统通知提示。
- **Android 待机与通知**（`RoseHost.java`、`RoseNotificationReceiver.java`）：已配对且记住耳机但未连接时，`RoseService` 保持在静默渠道 `connection_quiet` 运行（不弹超级岛），通知附带「切到本机」按钮；流转完成后发 8 s 自动消失的结果通知；`handoffInvite`、`handoffPair`、`handoffClaim` 在 Android 上均会申请 `POST_NOTIFICATIONS`。
- **扫码与 URL scheme**：`app/nsh.json` 注册 `openrose-pair` scheme，系统扫码或外链拉起后自动跳至添加设备页并配对；Android 端同时提供应用内实时扫码（`Rose.handoffScanQr()`，Camera2 `ImageReader` 零拷贝传 Y 平面 `ByteBuffer` 给 Rust `rqrr` 解码，不引入 `image` crate），小米 14 实机扫描电脑屏幕二维码配对成功。

**两端真机互切实测与修复**（2026-12-02，Linux `cachyos-x8664` BlueZ 5.88 ↔ 小米 14 HyperOS 4，ROSE EARFREE i5 固件 125）：

- **Android BR/EDR ACL 滞留**：首次从 Android 切向 Linux 失败（`br-connection-page-timeout`），定位为仅调 `disconnectAllEnabledProfiles` 后，i5 与系统 `GattService` 的 GATT-over-BR/EDR L2CAP 通道仍拉住 `[ACL BR/EDR:Y]`。在 `BluetoothAudioLink` 断开 profile 后追加断开 BR/EDR ACL（HyperOS 经 `AdapterService.disconnectAllAcl` 触发 `btm_acl: disconnect_acl [BT_TRANSPORT_BR_EDR]`），并在 `crates/rose-platform/src/android.rs` 收到 `AUDIO_NONE` 后等待 250 ms。
- **iroh QUIC 连接复用不对称**：首次从 Linux 切回 Android 5 s 超时，定位为 `crates/rose-handoff/src/net.rs` 仅在入站连接上启动 `accept_bi()`，出站连接被缓存复用后无法接受对端反向打开的双向流。已为出站连接同样启动 `serve_streams`，并在入站缓存中替换已关闭的旧连接；`crates/rose-handoff/tests/net.rs` 补充了 `B -> A` 反向流转回归测试。
- **连续双向实测（5 轮共 10 次）**：**10/10 全部成功**。Linux → Android **5/5**，平均 **3.16 s**（2.97–3.31 s），Android 自动切回活跃通知 / 超级岛；Android → Linux **5/5**，平均 **2.10 s**（1.64–2.66 s，PipeWire A2DP sink 就绪另需 0.28–1.34 s），Android 每次均彻底断到 `[ACL BR/EDR:N]` 并退回 `connection_quiet` 待机通知。若前一次切到 Linux 的 `route_audio_output` 尚未结束即立即在手机端抢回，节点按设计返回 `Busy`。事后核对网络：当时手机连的是校园 Wi‑Fi（`10.103.x`），电脑在 ImmortalWrt 路由后（`192.168.1.x`），两端不在同一局域网。

**20 次稳定性统计**（2026-12-02，每次切换后间隔 3 s；计时由电脑轮询两端蓝牙状态，用手机 logcat 的"收到 claim → A2DP 可用"复核过）：

| 网络 | 代码 | Linux → Android | Android → Linux（蓝牙连上 / PipeWire 输出就绪） |
|---|---|---|---|
| 跨子网（同上，手机走校园网） | `ea33bc5` | 10/10，平均 4.99 s（3.13–6.29 s） | 10/10，平均 2.22 s（1.60–3.20 s）/ 2.60 s |
| 同一局域网（两端都连 ImmortalWrt） | `ea33bc5` | 8/10，平均 4.02 s（3.28–5.40 s） | 8/8，平均 3.02 s（1.72–9.72 s）/ 3.29 s |
| 同一局域网 | `2303305` | **10/10**，平均 **3.56 s**（2.56–4.84 s） | **10/10**，平均 **1.90 s**（1.52–3.20 s）/ 2.26 s |
| 跨网络（手机关 Wi‑Fi 走 5G，运营商内网 `10.22.x`，与电脑局域网不通） | `2303305` | **10/10**，平均 **3.23 s**（2.90–3.83 s） | **10/10**，平均 **1.94 s**（1.52–2.59 s）/ 2.30 s |

- **失败原因**：两次失败都是手机收到 claim 后连耳机，连续报 `PAGE_TIMEOUT`，最后 Linux 连回。补上流转日志后查明：Linux 拿到耳机后会在后台启动控制会话，而 BlueZ 在经典链路连着时 `LE1.Connect` 一直挂起；Linux 一放手，这条 LE 连接马上连上 i5，和手机抢耳机。这也解释了之前看到的"Linux 放手后约 0.45 s LE 又连上"。
- **修复**（`2303305`）：`release` 先暂停播放，再同时结束控制会话（LE）和断开经典链路，之后最多等 5 s，让被取代的控制连接连上并自己断开（`Hub::settled`），然后才回 `Released`。手机作为 A 时放手从约 2.5 s 降到 0.27–0.30 s；Linux 作为 A 从 `Releasing` 到 `Released` 为 0.7–1.2 s。第一版无限期等待，结果超过 12 s 的释放时限，同一测试只有 6/10，所以改成有上限。
- **日志**：`rose-handoff` 记录每一步及耗时（问了哪些对端、谁放手、放手和连接各多久、失败、回滚），`release` / `acquire` 记录暂停、控制会话、音频断开和连上、输出切换的时间点。成功记 `info`，失败和回滚记 `warn`。Android 在 logcat `nsh` 标签下可见；Linux 开发版（`nsh run`）只显示 `warn` 及以上，打包版用 `RUST_LOG` 才能看到 `info`。
- **跨网络**：从发出 claim 到电脑回 `Releasing` 0.37–0.61 s，和局域网相近；耗时主要在蓝牙（电脑放手约 0.7–0.8 s，手机连上 1.47–1.89 s，手机放手 0.27–0.29 s），所以跨网络并不比局域网慢。iroh 走的是打洞直连还是中继，日志里看不出来；手机上还开着代理 VPN（`tun0`），它也可能在中间转发。
- **验收进度**：第 9 节阶段 4 要求的"局域网和跨网络各切换 20 次"已在 `2303305` 上完成，两组都是 20/20。
- **切换结果通知**（2026-12-02 验收通过）：打开手机通知后互切 3 个来回共 6 次，每次两端都弹出结果通知。手机（通知 id 3，渠道 `connection`，8 s 后消失）显示「已从 cachyos-x8664 切到本机 · 3.0–6.8 秒」和「已切到 cachyos-x8664」，切走后常驻通知退回「流转待命」；Linux 的 `org.freedesktop.Notifications.Notify` 6 次都抓到，「已切到 Xiaomi 14」和「已从 Xiaomi 14 切到本机 · 2.5–3.5 秒」。遗留：Linux 通知的应用名是 `nsh`（NSH `Notifications.show` 的行为），手机通知图标仍是安卓默认图标。
- **网络切换后找不到对端**（验收中发现，`a95e7a4` 修复）：跨网络测试后手机从 5G 切回 Wi‑Fi，同一个 App 进程从此解析不了 `dns.iroh.link`（IPv4/IPv6 都超时），claim 时对端一律 `unreachable or silent`，手机以为没人持有耳机，直接连接 8 s 超时，3 次全失败；重启 App 后恢复。原因有两层：
  - Android 不让原生代码看到网络变化，iroh 一直用旧网络的 socket 和 DNS 服务器。现在 `RoseHost` 注册默认网络回调，经 `nativeNetworkChanged` → `handoff::network_changed` → `Net::network_change` 调用 iroh 的 `Endpoint::network_change()`（重绑 socket、重置 DNS）。Wi‑Fi 断开和恢复时各收到一次回调。
  - 只修第一层时，切换后第一次 claim 仍失败：手机复用 5G 时建的 QUIC 连接，Claim 送到了 Linux，Linux 也放手了，但回复走旧路径丢失，手机 5 s 后当作无人持有直接连接（Linux 日志 `restored: false`）。所以 `Net::network_change` 同时关闭缓存的连接，下一次对话重新拨号。
  - 实机（小米 14，同一个进程不重启）：Wi‑Fi 下 2 个来回，再"关 Wi‑Fi 走 5G → 开 Wi‑Fi"重复两次、每种网络各 2 个来回，共 **20/20**，每次换网后的第一次 claim 都成功（修复前 0/3）。
- **Android → Linux 变慢**（未查明）：修复验证时 Android → Linux 为 4.0–5.6 s，下午同一局域网是平均 1.90 s。手机放手仍是 0.28–0.32 s，dbus 显示 Linux 的 `BREDR1.Connected` 在 claim 后约 3.9 s 才变为 true，慢在 Linux 连经典链路这一步；这次修复不在 Linux 上执行，Linux 连接代码也没改。怀疑和耳机电量低（左 22%、右 18%）有关，未验证。

检查（最新，`a95e7a4`）：`cargo clippy --workspace --all-targets -- -D warnings`、`app/ext/openrose` 的 `aarch64-linux-android` clippy 无警告（host clippy 在 `2303305` 时跑过，本次只加了 Android 专用代码和 `net.rs`）；`cargo test -p rose-handoff`（10/10）通过，`--test net -- --ignored`（`A->B` 与 `B->A`）在 `ea33bc5` 时跑过；`app/ext/openrose` Rust 单元测试 16/16（`2303305`）；`nsh check` 与 `nsh test` **57/57**（`ea33bc5` 时跑过，此后没改 TSX）；`:rose-host:assembleRelease` 与 `nsh package --target android --abi arm64-v8a` 打包安装通过。

**组协议 v2**（2026-12-03，设计见 7.4）：`rose-handoff` 换成名册 + 同步对话 + 定向 claim，ALPN `openrose/handoff/2` / `openrose/pair/2`，与 v1 不互通；app 的 `handoff.json` 升到 `version: 2`（保留旧密钥，旧设备组作废），移除改为全组生效，claim 在本机没连过耳机时也能从名册取耳机。`cargo test -p rose-handoff`：名册 8、`SessionView` 3、内存网络节点 17 项通过；`--test net -- --ignored` 在真实 iroh 上配对、同步持有者、双向切换通过（释放约 0.70 s、连接约 0.50 s，假耳机）。一次性冒烟：临时目录放 v1 格式的 `handoff.json` 启动 app 侧流转，密钥保留、文件写成 v2 并含本机成员条目，用自己的码配对被拒，没有耳机时 claim 报"先在组里连一次耳机"。**尚未实机**：两台真机重新配对后的流转回归，以及持有者和在线状态的界面。

**蓝牙后端接口**（2026-12-03，设计见 4.3）：`rose-platform` 的自由函数换成 `Platform` 值（`native()` / `fake(&FakeWorld)`），`Advert.address` 拆成 `DeviceId { control, audio: Option<Mac> }`，新增 `Capabilities` 和 `audio_changes()`；hub、handoff、cli 全部迁移，`HubAudio` 和持有状态发布订阅 `audio_changes()`。Fake 后端的 ZT 模拟耳机（i5 / i3 / HeadFeel）单元测试 10 项，`tests/fake.rs` 2 项（真实会话连模拟 i5：握手到 `Loaded`、切换降噪 `Confirmed`、断开后会话 `Closed`；两台假主机争音频链路、双方都收到变化）。本机（Linux）一次性冒烟：扫描到已配对的 i5（`D1:02:03:04:14:87`，`control` 与 `audio` 相同）、`audio_connected` 查询、BlueZ 监听线程启动，均正常；测完删除。Java 侧 `RoseAudioLink` 新增连接状态广播接收器，`:rose-host:compileReleaseJavaWithJavac` 通过。**尚未实机**：Linux / Android 的连接、读写、流转回归，以及 `audio_changes` 在真实连断时的触发。

**实机回归：蓝牙后端与组协议 v2**（2026-12-03；i5 `D1:02:03:04:14:87` 固件 125、多点关；Linux：CachyOS，BlueZ 5.88，CLI 与 TUI 版 app；Android：Xiaomi 14（houji）HyperOS，新 APK 覆盖安装）：

- **Linux 后端**（`openrose` CLI）：扫描、读取到 `Loaded`（所有值都解码）、降噪 → 通透 → 风噪两次写入都 `confirmed` 且回读一致；`audio connect` 775 ms 建链并设为默认输出，`audio release` 752 ms 后回读为断开。耳机的经典和 LE 都在手机上时，Linux 的 `Bearer.LE1.Connect` 一直挂到 D-Bus 超时（与 12.6 的单主机行为一致，不是回归）。
- **Android 后端**：连接到加载完成、降噪写入两次都生效（用户观察）。启动时 `handoff.json` 从 v1 迁移：保留密钥，提示重新配对。
- **v2 配对**：桌面 TUI 复制配对码，手机用 `openrose-pair:` VIEW intent 打开，自动配对成功；设置页显示「在线 · 正在用 EarFeel-i5」，设备页卡片显示「在 Xiaomi 14 上」。
- **覆盖安装 APK 后 LSPosed 钩子失效**：手机释放返回 `UNHANDLED`（「模块没有在 com.android.bluetooth 里激活」），手机自己回连耳机（`reconnected: true`），桌面显示「Xiaomi 14 未释放耳机」。LSPosed 管理器提示模块已更新；重启蓝牙三次（进程换新）都没用，**重启手机后恢复**。以后覆盖安装之后要重启手机，才能测释放。
- **Linux ← 手机**：手机 309 ms 释放（暂停 1 ms、控制连接断开 6 ms、音频断开 309 ms），Linux 连上经典和 LE 后加载完成。
- **手机 ← Linux**：Linux 580 ms 开始释放，3033 ms 释放完成，手机 1692 ms 连上音频并加载完成。
- **`audio_changes`（Android）**：系统设置里断开 i5 → 钩子发出 `AUDIO_DROPPED`，配套设备随之消失；重连 → `AUDIO_CONNECTED`，持有状态回到本机（用户观察和日志一致）。
- **Android 16+ 抢占 LE 控制连接（已修）**：Android 16（API 36+）在耳机发出 BLE 广播时（`DevicePresenceEvent` 0 = `EVENT_BLE_APPEARED`）也会调用已弃用的 `onDeviceAppeared`/`onDeviceDisappeared`，导致手机在耳机空闲瞬间通过 `RoseHost.deviceAppeared` 抢走 LE 控制连接，使 Linux claim 的 `Bearer.LE1.Connect` 挂起或超时。改为 API 36+ 忽略旧回调、仅处理 `onDevicePresenceEvent`（`RoseCompanionService.java`）；实机重装验证手机不再抢连。
- **Linux 首次写入 `NotConnected` 触发 16 s 重连（已修）**：`Device1.ServicesResolved` 是整台设备的属性，本机持有经典链路时早为 `true`，`wait_resolved` 提前返回，GATT 尚未附着到新建 LE 链路时首次写入报 `NotConnected`，走 rebind 需约 16 s。改为 `Writer::write_frame` 首次写入遇 `NotConnected` 时先每 200 ms 重试、最多 3 s（`FIRST_WRITE_WAIT`），再回退 rebind；实机重试约 0.5 s 成功，桌面 claim 稳定在约 12 s（之前 7.8–26.4 s）。
- **Linux 释放后 BlueZ 自动连回 LE 与断链竞态（已查清并修复）**：实机（CachyOS，BlueZ 5.88，未启用 `-E`）复现表现为先连经典再新建 LE、随后释放时，约 2 s 后 `Bearer.LE1` 被内核重新连上，且与「新建 LE / `AlreadyConnected`」严格红绿交替。核对 BlueZ 5.88 源码（`src/device.c`、`src/bearer.c`、`src/adapter.c`）：双模设备默认策略为 `PREFER_LAST_USED`，经典先连将 `auto_connect` 置 `FALSE`，随后新建 LE 触发 `device_update_last_used(LE)` → `device_set_auto_connect(TRUE)` → 向内核下发 `MGMT_OP_ADD_DEVICE`（`action=0x02`）；而 BlueZ 5.88 的 `Bearer.LE1.Disconnect` 不清除 `auto_connect`（上游 master 的 `device_pause_auto_connect` 亦跳过 `Trusted=true` 设备），仅 `Device1.Disconnect` 在 `Trusted=false` 时调用 `device_set_auto_connect(FALSE)`（`MGMT_OP_REMOVE_DEVICE`）。此外还发现两处 BlueZ 5.88 自身缺陷并一并规避（`crates/rose-platform/src/linux/bearer.rs`）：
  1. **未配对 LE 承载断链期间 `Trusted=false` 触发 180 s 删配对**：`Bearer.LE1.Disconnect` 在收到 `MGMT_EV_DEVICE_DISCONNECTED` 后即返回，而内核的 `MGMT_EV_CMD_COMPLETE(MGMT_OP_DISCONNECT)` 约 14–18 ms 后到达并再次触发 `disconnect_complete` → `dev_disconnected` → `device_bonding_complete`（`src/adapter.c:9125`、`src/device.c:7556`）；此时若 `Trusted=false` 且 LE 未配对，BlueZ 会将整台已配对设备标记为 `temporary=true` 并在 180 s 后（或下次扫描结束时）从 `/var/lib/bluetooth` 删除配对。改为断链全程保持 `Trusted=true`，待 `Bearer.*.Disconnect` 返回且双承载均已下线后，先等待 `250 ms`（`AUTO_CONNECT_SETTLE`）让尾随的 `MGMT_EV_CMD_COMPLETE` 完成，再在互斥锁与 `Drop` 守卫下临时 `Trusted=false` → `Device1.Disconnect()` → 恢复 `Trusted`。实机时间戳验证 `No matching connection for device` 在 `.499`（`Trusted=true`）处理完毕，`.737` 才切 `Trusted=false`（持续 11 ms），防回连全绿且静置超 4 分钟无掉配对。
  2. **`Device1.Disconnect` 打断在途 `Bearer.LE1.Connect` 泄漏 `bearer->connect` 导致永久 `InProgress`**：`device_request_disconnect`（`src/device.c:2082-2101`）关掉 `att_io` 但未清理 `device->le->connect`，后续所有 `Bearer.LE1.Connect` 都会返回 `org.bluez.Error.InProgress`。`connect_inner` 在 `Bearer::Le` 遇到 `InProgress` 且 `BREDR1` 已连接时回退调用 `Device1.Connect`（`src/device.c:2901-2909` 不检查 `bearer->connect`、直接走 LE 并在 `btd_bearer_connected` 里清掉泄漏句柄），实机验证可自行脱困。
- **`audio_changes`（Linux）**：桌面 TUI 运行期间外部执行 `Bearer.BREDR1.Connect` → 流转卡片实时从「没有设备在用」更新为「在本机」；外部 `bluetoothctl disconnect` → 卡片实时回到「没有设备在用」。
- **端到端双向流转复验（桌面 TUI ↔ Xiaomi 14）**：合入上述修复后连续跑 2 轮完整双向流转均达「加载完成」并读出实时电量：第 1 轮手机 → Linux 5.83 s、Linux → 手机 10.41 s；第 2 轮手机 → Linux 9.40 s、Linux → 手机 15.50 s；两轮 Linux 释放后均连续 10 s 无 LE 自动回连，`Trusted=true`、`Paired=true` 保持正常。

**Linux SPP / RFCOMM 与全族流式分帧**（2026-12-03，无 SPP 真机，自动化测试验证）：

- `rose-proto`：`Zt`、`F8`、`RsCommon` 三族 `Codec::feed()` 统一改为带重组缓冲和上限的流式分帧（与 `RsCommonV2` 对齐，保留 i5 10 字节空 `06 02` 应答兼容），覆盖拆包、粘包、坏头重同步与 `reset()`。
- `rose-platform`：新增 `ControlTransport` / `ActiveTransport` / `Capabilities.spp` / `Platform::open_with`；Linux 新增 `linux/spp.rs`（`ProfileManager1` 懒注册客户端 `Profile1` + `ConnectProfile` + `AsyncFd` 读写 + `DisconnectProfile` 断开），要求设备已在 BlueZ 配对；Linux `audio_connected` / `watch_classic` 细化为优先查 `MediaControl1` / `MediaTransport1` 并在仅 `BREDR1` 在线时用 PipeWire 区分纯 HFP 与纯 SPP；`Fake` 后端同步覆盖 `Auto` 回退与显式 `Spp`。
- CLI / App：`openrose read/set` 新增 `--transport auto|gatt|spp` 并在输出与 JSON 中报告实际 `transport`；`Snapshot.transport` 与诊断页「连接 → 通道」只读展示当前通道。
- **尚未实机验证**：手头仅 EarFree i5（`spp_allowed = false`），Linux SPP 尚未经真实支持 SPP 的耳机（如 CERAMICS-MK2 / i7 / HeadFeel / EXPLORER）实机验证。

**macOS / Windows 后端与双 ID 贯通**（2026-12-03，无 macOS / Windows 真机，Linux 跨目标 `clippy -D warnings` 与单元测试验证）：

- `rose-platform`：`imp::connect` 改为接收完整 `&DeviceId`；新增 macOS 后端（`macos.rs` + `macos/{gatt,classic,audio}.rs`，纯 `objc2` 0.6 生态：CoreBluetooth GATT、IOBluetooth 已配对名称/型号唯一映射与 RFCOMM SPP、IOBluetooth + CoreAudio 音频链路与默认输出切换、`pause_playback` 保守返回 `Ok(0)`）与 Windows 后端（`windows.rs` + `windows/{gatt,spp,audio,media}.rs`，纯 `windows` 0.62：WinRT GATT、WinRT RFCOMM SPP、WASAPI + `DeviceTopology`/`IKsControl` 对称重连/断开 + `IMMNotificationClient`、GSMTC 暂停与 `IPolicyConfig` 默认输出切换）。
- 上游双 ID 贯通：`hub.rs` 保留完整 `DeviceId`；`handoff.rs` 在本地 `handoff.json` 兼容新增 `control_ids`（`Mac → control` 映射，不进组名册）、`release` 按 `audio` MAC 匹配、`follow_audio` 优先用本地映射并在 macOS 缺失时短扫描匹配；`desktop_name()` 补齐 POSIX `gethostname`；`cli` 支持按 `control` 或 `audio` 地址寻址并在扫描 JSON 输出 `audio_address`。
- `xtask check`：纳入 `rose-platform` 与 `openrose-cli` 在 `aarch64-apple-darwin` 和 `x86_64-pc-windows-msvc` 上的跨目标 `clippy -D warnings`。
- **macOS 真机验证与修复**（2026-12-03，Intel MacBook Pro i7-4770HQ / Broadcom `BCM_20703A1` / macOS 15.8.1 `x86_64` / SDK 15.5，ROSE EarFree i5 FW 125，Classic MAC `D1:02:03:04:14:87`，CoreBluetooth UUID `9F4D1D71-8CCD-23B4-8215-811F0C05DA4F`）：
  - 编测：`cargo test -p rose-platform -p openrose-cli`（20 单元 + 3 集成）、`app/ext/openrose` `cargo test`（19/19）与 `nsh check`（`nsh 0.8.0`）在 macOS `x86_64` 全部通过。
  - CoreBluetooth TCC：SSH 下未授蓝牙权限时 `openrose scan` 不会因缺 `Info.plist` 描述而 `SIGABRT`，干净返回 `CBManagerState::Unauthorized`；在「隐私与安全性 → 蓝牙」放行 `/usr/libexec/sshd-keygen-wrapper` 后可正常扫描与连接。
  - BLE 扫描与双 ID 映射：`openrose scan --json` 在广播 `name: null` 下通过 `manufacturer_hex`（`525300010001000b015100d10203041487`）识别 `EARFREE_I5`，并正确关联 IOBluetooth 已配对 `audio_address: D1:02:03:04:14:87`。
  - GATT 读写与回读：`openrose read` 按 `auto`、Classic MAC 与 CoreBluetooth UUID 三种寻址均达 `Loaded`（`pending: []`、`undecoded: []`）；`set noise transparency` 返回 `confirmed`，独立 `read` 回读为 `Transparency`，再 `set noise anc` 恢复 `confirmed`；`--transport spp` 对 `EARFREE_I5` 按能力拒绝。
  - 音频链路、CoreAudio 路由与 `audio_changes()`：`audio release`（4.39 s，`paused: 0`）与 `audio connect`（1.91–3.77 s，`routed: true`，CoreAudio 默认输出切换至 `ROSE EARFREE i5`）实测通过。
  - 实机暴露并修复 2 处 macOS 缺陷：（1）`macos/audio.rs` 未将 `kAudioHardwarePropertyRunLoop` 设为 `NULL`，在 Tokio 进程中 CoreAudio HAL 绑定到未泵送的主线程 `CFRunLoop`，导致订阅 `audio_changes()` 后进程内设备缓存冻结、`AudioObjectAddPropertyListenerBlock` 静默且 `disconnect_audio` 10 s 超时——补齐 `ensure_hal_runloop()` 后复验，断连/重连均触发 `AudioChange` 且 `disconnect_audio` / `connect_audio` / `route_audio_output` 全通；（2）`macos/classic.rs` `ConnectObserver::on_device_connected` 立即丢弃了 `registerForDisconnectNotification_selector` 返回的 `IOBluetoothUserNotification`——改为保留在 `disconnect_notes` 直到断开回调移除。
  - `.app` 打包、GUI 控制与跨设备流转：`app/nsh.json` 补齐 `macos`/`ios` `infoPlist`（`NSBluetoothAlwaysUsageDescription` 与 iOS `UIBackgroundModes: ["bluetooth-central"]`）及 `zh-Hans` `infoPlistStrings`。在 macOS `x86_64` 上 `nsh package --target macos` 打出 ad-hoc 签名的 `.nsh/out/OpenRose.app`，`Info.plist` 与 `zh-Hans.lproj/InfoPlist.strings` 均正确写入；桌面拉起 `OpenRose.app` 无崩溃，`tccd` 正常弹出 `kTCCServiceBluetoothAlways` 授权框并在允许后写入授权；GUI 内成功连接 `EarFeel-i5`（`HFP AVRCP A2DP BLE ACL` 同时在线），`handoff.json` 正确记录组内通用 Classic MAC `D1:02:03:04:14:87` 与本机私有 `control_ids` 映射 `9F4D1D71-8CCD-23B4-8215-811F0C05DA4F`；与 `Xiaomi 14` / `cachyos-x8664` 三端入组同步（Linux 旧 v2 `handoff.json` 无缝兼容且未混入 macOS UUID）并实测流转通过，释放后 MacBook 蓝牙干净断开。
  - 老机射频备注：该 Intel MacBook Pro 的 `BCM_20703A1` 在 `-83 ~ -86 dBm` 弱信号下会出现 Classic 约 13 s HCI `0x08`（`reason 328`）掉线重连与 LE 95–108 ms HCI `0x3E`（`reason 762`）建链失败；靠近机身提高信号后恢复正常。
- **btleplug macOS 后端，黑苹果上的结果**（2026-12-11，i7-14650HX 笔记本，SMBIOS `MacBookPro16,2`，macOS 26.7.3（25G342），Intel USB 蓝牙，`system_profiler` 报芯片 `THIRD_PARTY_DONGLE`、固件 `v13719 c13719`，驱动 `IntelBluetoothFirmware` 2.5.0 + `BlueToolFixup` 2.7.3 + Lilu 1.7.3；ROSE EarFree i5，Classic MAC `D1:02:03:04:14:87`，CoreBluetooth UUID `88AC6144-B0F4-29B7-D1B6-F1A5DFEAB918`）：
  - 扫描通过：广播 `name: null` 时按 `manufacturer_hex`（`525300010001000b016300d10203041487`）识别 `EARFREE_I5`，`audio_address` 为 `D1:02:03:04:14:87`，`control` 为大写 UUID。耳机连着本机经典音频时广播时有时无，8 s 扫描有时只剩已配对的 Classic 缓存项。
  - `read` 连接全部超时，迁移前的原生 CoreBluetooth 后端（`932475e`）同样 3/3 超时，与后端无关。手机 RoseLink 关闭后依旧。`bluetoothd` 日志：LE 链路 5 s 内建立（`Outgoing connection … was successful`），GATT 已连接，但用已存 LE 密钥加密失败（`TS_LE_EncryptionCompleteCb … STATUS 4803`），链路停在 `ready: wait-for-features … PHYReady:no`，耳机请求 MTU 220 时回"link is not ready"，CoreBluetooth 始终没有报告已连接，20 s 后取消。
  - 释放本机经典音频后再 `audio connect`，两次都 `IOReturn 0xe00002d6` 超时。
  - 判断：[INFERENCE] 卡在 CoreBluetooth 之下的控制器就绪流程，最可能是社区 Intel 蓝牙驱动的问题；这台机器的结果不能用来评价 btleplug 后端，macOS 连接相关的回归要在原生蓝牙的 Mac 上做。
- **[待验证]（仍需真机）**：macOS SPP 真机（需支持 SPP 的型号）；Windows WinRT GATT/SPP 实机读写、`KSPROPERTY_ONESHOT_RECONNECT` / `KSPROPERTY_ONESHOT_DISCONNECT` 蓝牙驱动兼容性、GSMTC 暂停与 `IPolicyConfig` 默认输出切换。

还没做：Linux/Windows/macOS 全局快捷键；macOS 多同型号耳机手动关联弹窗 UI；Android 融合设备中心流转入口；Linux SPP 真机验证；更长时间断开及入盒再出盒后的回连行为观察（第 11 节）。
