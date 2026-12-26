# 协议参考

`rose-proto` 的型号表与四个协议族的线值。线值以 RoseLink 3.8.7 为准，研究笔记在研究仓库 `rose_reverse` 的 `docs/families/*.md`、`docs/models/*-protocol.md` 和 `analysis/`。实机样本见 `hardware-log.md`，编解码器有意偏离 RoseLink 的地方见 `adr/0004-keep-unknown-values.md`。

## 1. 型号表（`rose_proto::models`）

- 输入是 `supported-devices-3.8.7.json`；3.8.6 和 3.8.0 的数据只用于 `seen_in`，以及仅 3.8.0 有的 Magician。`cargo xtask gen-models` 把表生成为 Rust 代码，每条 spec 同时是一个具名常量（如 `EARFREE_I5`、`OPENFREE_0B0A0A0D`），测试直接用它们；运行时不解析 JSON。
- 规模：RoseLink 3.8.7 共 51 个耳机配置（3.8.6 新增 6 个，3.8.7 新增 EarFeel i7s 和 RS1，Magician 仅 3.8.0 有），生成 54 条 spec：OpenFeel 按前缀拆 3 条、OpenFun 拆 2 条（`rose_reverse` `docs/3.8.6-model-delta.md`）。按协议族：F8 6、ZT 3、RS Common 11、RS Common V2 34。同名的硬件分支各自是独立条目，例如 CERAMICS-MK2 的标准版、8912F 和 5736。
- 每个条目包含：
  - 识别前缀。按前 12、8、6 个十六进制字符依次做最长匹配。manufacturer 数据按 company ID 加 payload 规范化。
  - 协议族，以及族内的 RoseLink 类：ZT 的 Sender（`Zt219` / `Zt229` / `Zt231`），F8 的接收处理组（Agate / CeramicsX / Explorer），RS Common V2 的接收处理器（SpeakFeel 的 `SpeakfreeReceiveHandler` 只接受型号音频列表内的值）。编解码器按这个字段分支，不按型号 id。
  - 电量槽位语义：左、右、盒，或者单体设备复用 charge 槽。
  - 能力清单、枚举线值映射、固件门槛、初始化查询序列。
  - `sendInitCommands` 在握手查询之后的附加写入（`InitExtra`）：BudsFree 写死 `SS = 05` 的一帧，Cambrian、Cambrian S 和 RS1 500 ms 后重发 `getInfo`，OpenFeel 补查音频（`2B`），OpenLink 补查增益（`45`）。
  - 查找设备可用的目标（`find_targets`），按 RoseLink 3.8.7 寻机页 `NormalEarFindPageState` 生成：该页按 `CommonUtil.checkIsTws()`（`app_type` 是否为 `tws`）分支，TWS 型号可以分别响左耳、右耳或两只；其余型号（头戴和单体设备）只有一个响铃按钮，ZT 家族和初代 SWIFT 发 `setFindDeviceLeft`，其他发 `setFindDeviceBoth`。Cambrian S 的寻机组件本身也只有整机开始和停止。
- 有自定义 EQ 的型号，EQ 预设表里由 xtask 补一项 `customCurve`：RS Common V2 是 4，HeadFeel 是 3，也就是 RoseLink `setEqCustom` 的第一帧（`2a 04` / `02 81 03`）。RoseLink 的预设表不含这一项，它的自定义曲线在单独页面里。曲线有固件门槛的型号，这一项用同样的门槛。[待验证] 切到别的预设再选回"自定义"时，耳机是否仍用之前写入的曲线。
- 识别向量：i5 广播 company ID `0x5352`，payload `00 01 00 01 …`（`rose_reverse` `docs/families/zt.md`）；HeadFeel 共用 company ID，payload 前缀是 `00 02 00 02`。OpenFeel 三个分支前缀是 `0b0a0a0b` / `0b0a0a0c` / `0b0a0a0d`（`docs/models/openfree-protocol.md`），相邻前缀属于其他型号（`0b0a0a0e` 是 OpenFun）。RS Common（`0a0b0a0b`）和 RS Common V2（`0a0b0a0c`）本身不入表，`0a0b0a0d` 属于 KY01。
- 初始化查询：RoseLink 默认 `getInfo` 查 29 个 id（升序）；Hyacinth 把 `queryInfoByFeatures` 覆写为 false。其余型号的查询列表以固件查询（`0D`）开头。
- 能力细节（来自 RoseLink 配置，各自在 xtask 里注明来源）：
  - i5：EQ 预设 POP / HIFI / ROCK / LIGHT = 0..3；音频模式 AAC/SBC = 0、LDAC = 1；`useAudioModeNotMulDeviceMode=true`，音频模式与多点耦合（`docs/models/earfeel-i5-protocol.md`、`docs/families/zt.md`「音频、多点和寻机」）。
  - 音频与多点耦合（`ModelSpec::audio_multipoint_coupled`，即 RoseLink `useAudioModeNotMulDeviceMode`）：Blutter 配置里显式传 `true` 的 9 个型号为 EARFREE_I5、EARFREE_I3、SPORTFREE、OPENLINK、OPENFUN、OPENFREE、CERAMICS_X、CERAMICS_X_7034、EXPLORER（构造函数默认 `false`）。研究 JSON 没有控件参数，所以清单写在 xtask 里。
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

## 2. 编解码器的共同结构

- 每个协议族实现同一套接口：`encode(Command) -> Frame` 和 `decode(&[u8]) -> Vec<Event>`。`Command` 和 `Event` 是语义层的类型，例如 `SetAnc(Mode)`、`Battery { left, right, case }`；线值映射来自能力表。
- 型号差异用覆写钩子处理，例如 EXPLORER 的 ANC 映射、EarFree i3 的隐藏搜索（写入值和回读值不对称）、HeadFeel 的寻机停止命令、CERAMICS 的 ROCK 线值。
- 无法识别的字段保留原始字节，作为 `Event::Unknown` 上报。
- 每个协议族目录下有一个 `wire` 模块，集中帧格式（主机帧与设备帧的构造和解析、校验和、序号、拆帧）和键表（各 Capability 的查询键与回报键、setter 键）；编解码器的 `encode`、`query`、握手和解码路由都从这里取值。四个族的 `Codec::feed()` 都是带重组缓冲和上限的流式分帧，覆盖拆包、粘包、坏头重同步与 `reset()`，SPP 字节流同样适用。
- `sim` feature 下，`rose_proto::sim::SimHeadphone` 为任意已登记型号模拟耳机端：各族的 `sim` 模块用同一个 `wire` 模块解析主机帧、构造回包，值怎样存进记录、何时回空确认、回包顺序只写在模拟端，推测之处在各自的模块文档里说明一次。每个 Capability 可设为 `Normal`、`Silent`（setter 生效，但这项能力在 setter 之后和查询时都不回报）或 `Ignored`（setter 不改值，回报旧值）；一条记录承载多项能力时，其中任一项为 `Silent` 即整条按 `Silent` 处理，否则任一项为 `Ignored` 即按 `Ignored` 处理。模拟端与编解码器共用键表，键写错时往返测试发现不了；能独立发现这类错误的只有实机抓包（i5 初始化回包、SportFeel issue #17/#18 的帧）。

## 3. 通用约定

- 接收端按「十六进制文本当十进制数」读字节（RoseLink `int.parse`）：固件 `01 05 02` → `"152"`，`0x12` → `12`，i7 的门槛比较 `"304"`。`0x0A..=0x0F` 在 RoseLink 里会抛异常，这里保留为未知值。RS Common 固件每个组件只留一位十六进制数字，用空格连接。
- RoseLink 直接丢弃的通知（`AgateReceiveHandler` 回调是共享 thrower 的类型，F8 的 CERAMICS-X / 7034 触控开关回调同样路由到 thrower），即使解码器能解析也不解释，保持 raw。
- RoseLink 接收端（3.8.7，2026-12-09 Blutter 静态分析，`libapp.so` SHA-256 `21e12efd…3aa0`）：每条通知（或 SPP 读到的一块）转成 hex 后整条交给 `receiver.process`，按固定偏移取字段，越界即抛异常、整条丢弃；RS Common、F8、ZT 都不缓冲、不拆多帧。各族实际检查的只有：RS Common 什么都不查（tag = byte 3）；F8 只查 byte 1 ∈ {`27`,`28`}；ZT 只读 byte 5–6 作 key，不查 `09 FF`、长度和校验；RS Common V2 有真正的分帧（`dd`/`ff` 头、LTV、两种校验和）。据此：
  - RS Common 接收端不认帧头，只用 `LL` 和它指向的 `AA` 分帧，分不出帧的字节等下一帧到来后按 RoseLink 偏移读取。
  - F8 只要求 byte 1 为 `27`/`28`，仍用 `LEN` 分帧。
  - ZT 保持 `09 FF` + 长度 + 校验：i5 实机回包符合，且 SPP 字节流需要它找帧边界。
- 发送常量审计（RoseLink 3.8.7，`.re/tx-audit.md`）：Blutter 输出里未还原的 Dart Smi 常量打印值是真实值的 2 倍（如 `r16 = 92` 实为 `0x2E`）。RS Common 曾有 7 个设置命令照抄了这类值（issue #18，见 6 节），现已改正；RS Common V2 和 F8 没有此类错误；ZT 只有 HeadFeel 不一致，已按下文改正。

## 4. ZT 族

初始化查询帧为 `(group, op)`，由各型号 `sendInitCommands` 的顺序决定：

| 型号 | 条数 | 查询 |
|---|---|---|
| i5 | 13 | `0101` getInfo、`0602` getAnc、`0201` getEq、`0603` getGameMode、`0801` getAudioLdac、`0D01` getVersion、`0401` getKey、`0A01` getTouch、`0605` getAncList、`0C01` getEarDetection、`0607` getAncLevel、`0604` getAncTransLevel、`0E03` getDingLevel |
| i3 | 8 | `0101`、`0602`、`0201`、`0603`、`0801`、`0401`、`0A01`，最后 `0B01` getHideSearch |
| HeadFeel | 17 | `0101`、`0602`、`0201`、`0202` getCustomEq、`0203` getGainLevel、`0603`、`0801`、`0D01`、`0401`、`0A01`、`0103` getBattery、`0801` getLoseLoss（与 getAudioLdac 同帧）、`0802` getConnectMul、`0803` getMulDeviceNameList、`0607` getAncTransLevel、`0E06` getDingLevel、`0605` getAncList |

HeadFeel 的档位（`06 07`）和提示音量（`0E 06`）查询取自 RoseLink 3.8.7 `Zt231Sender`，不在原协议笔记里。HeadFeel 由配置构造 `ZTReceiver` 时 `field_13 = true` 区分。

| 主题 | 线值 |
|---|---|
| 降噪写入 | i3（`Zt219Sender`）载荷 3 字节（ANC、透传、普通），其 wind 方法只是 normal 的别名，所以 i3 编码不出 wind；i5 和 HeadFeel 4 字节：ANC、normal、wind、透传 |
| ANC 循环列表 `06 85` | 线序固定 normal、透传、wind、ANC，按各模式是否在循环里置 1 / 0 |
| 档位 | i5：`0607` 为 ANC 档，`0604` 为透传档。HeadFeel 的 `06 07` 一条记录回报两档：长度 12 时 byte 9 为 ANC、byte 10 为通透，否则对调 |
| 音频与多点 | i3 / i5：多点与音频模式耦合在 `08 81` 同一帧，开 = AAC/SBC（`00`），关 = LDAC（`01`）；查询和上报共用 `0801`（父 `getConnectMul` 就是 `getAudioLdac`），`0802` 不在 i5 协议内，收到保留为 `Event::Unknown`。HeadFeel：多点独立，写 `08 82`（`01` = 开、`00` = 关），查询 / 上报 `0802`，`0801` 只含音频模式；LHDC 线值 `02`，App 值 8（LDAC+LHDC）的线值是 `03`（`setAudioLdacLhdc`）。RoseLink 丢弃 `0803` 多点设备名列表，这里保留为 `Event::Unknown` |
| EQ | HeadFeel 自定义 EQ：负增益 = `0x80 \| 幅值`（符号-幅值）。RoseLink 的自定义 EQ 页总是先发 `setEqCustom`（`02 81 03`）再发数据帧（`02 82`），所以单独选自定义预设就是那第一帧；注册表把它补为预设 3。自定义 EQ 和增益从固件 130 起提供 |
| 寻机 | 发送：3.8.7 `ZtSender.setFindDeviceLeft/Right` 只在 i5 类发 `0E 82`；HeadFeel（和 i3）用 `0E 02`，与 HeadFeel 的停止帧一致；`setFindDeviceBoth` 在 App 里直接调 `setFindDeviceLeft`，所以 Both = Left。接收：HeadFeel 的处理器没有实现 `findMeReceived`，`0E 02` 不上报；方向 3（停止）和 state > 1 App 不处理；左 / 右寻机状态与固件版本的对应表见 `rose_reverse` `docs/families/zt.md`「固件版本与寻机」 |
| 提示音量 | i5：写 `0E 83`，线值 = UI − 1，读 `0E 03`（低半字节 0..=4 加 1）。HeadFeel：写 `0E 03`（线值 = UI 原值，setter 没有 bit 7，所以没有确认帧），只在 `0E 06` 上报（11 字节帧取 byte 9 低半字节，否则取整字节，不加 1），`0E 03` 与 RoseLink 一样被跳过。2 档时 i3 / i5 上报值减一 |
| 隐藏搜索（i3） | setter 发 `01` 表示开，上报却以 `00` 表示开（取反） |
| 触控记录 | 左耳单击 / 双击 / 三击 / 长按，再右耳 |
| 写入应答 | i5 收到设置后先回一帧 10 字节、与命令同 group/op、无数据的应答（如 `0281`、`0683`）。10 字节、校验和正确且 op 最高位为 1 的空帧解码为 `Event::Acknowledged`，其余保留为 `Unknown`；会话层不把应答当作状态 |
| 入盒时的降噪写入 | i5 两只耳机都在盒里（`0101` 入盒标志置位）时，切到 wind / normal 的 `06 82` 照常回写入应答，随后 `06 02` 仍报原模式（ANC），会话判为 `mismatch`；取出后同样的写入生效 |
| 空帧同步 | i5 切换降噪后多发一帧空 `06 02`（10 字节），长度字段与实际不符（例如写 14）：分块恰在第 10 字节结束，或其后紧跟下一个帧头时，按 10 字节帧接受。它常和完整噪声报告相邻甚至合进同一次读取；校验和错误的 10 字节分块不当作应答 |

电量（`0101`，i3 / i5）：byte 13 / 14 是左右入盒标志（RoseLink 日志标为"入仓"），编解码器同时报为入盒和充电；RoseLink 界面把它显示为充电图标，这里也按充电显示。盒电量仅当 byte 15 在 `1..=100` 且至少一只耳机在盒中时才算当前值，编解码器只在这时报告盒槽位；否则 RoseLink（`EarfreeI5ReceiveHandler.batteryDataReceived`，i3 继承）显示本地缓存的盒电量，会话同样处理（`architecture.md` 3.3；`rose_reverse` `analysis/3.8.7/zt-rx-audit.md` (e)）。

测试向量来源（均在 `rose_reverse`）：

- i5：`analysis/i5_live_read_2026-10-18.jsonl`（实机读取日志，TX / RX 行及解析字段）；`docs/families/zt.md`「初始化和读取」「合成 TX 示例」；`docs/models/earfeel-i5-protocol.md`；`tests/test_i5_protocol.py`（`A0` 用作高半字节哨兵；标志 0,0,1,0,1,0,0 → normal = True、wind = True）；`examples/i5_protocol.py` 的参考 `frame()` 生成期望帧。
- i3：`docs/models/earfree-i3-protocol.md`「初始化」；HeadFeel：`docs/models/headfeel-protocol.md`「初始化」。
- 电量向量：左 100 充电、右 50、盒 80；固件显示 `9A 0B 0C` → `[10, 11, 12]` → `"101112"`，第 12 字节忽略；`06 83 00`（游戏开）和 `02 81 02`（EQ ROCK）的应答帧用于空报告用例。

## 5. F8 族

| 主题 | 线值 |
|---|---|
| 多点与音频耦合 | `getConnectMul` 复用 `getAudioLdac`，与音频模式同一帧（查询 id `0B`）。`setAudioMulDevice` 等同 `setConnectMulOn`，`setConnectMulOff` 等同 `setAudioAacSbc`。编码：开 = `2B 00`，关回落到 AAC/SBC = `2B 02`。解码：对 `audio_multipoint_coupled` 的型号，音频模式回包同时给出多点状态，音频模式为 7 即开启，其他即关闭（RoseLink `DeviceMulDevicePanelItemWidgetModel._checkValueIsOn`：`audioMode == audioModeIsMulDeviceValue`，F8 配置用默认值 7）。音频字节 `03` 在线路上是 LHDC，没有 F8 型号列出它，也不暗含多点 |
| 降噪 | EXPLORER：`ExplorerSender.setNoiseModeNormal` 委托给 `setNoiseModeWind`，所以 `normal` 发的是 wind 帧；UI 没有 wind 项；接收时线值 0 = normal，线值 3 不处理。CERAMICS-X 系沿用 F8 通用的 `normal` = `03` |
| 命令模板 | 模板里动作只有一位十进制数字（`10` 放不进去）；`F8Sender` 对档位类取值，列表之外、UI 没有的值原样透传；`setDingLevel` 在十进制数字前补字面 `0` |
| EQ | AGATE：`Rock(0)` → `setEqPop`（`01`），`HIFI(1)` → `setEqHifi`（`00`）；AGATE X：`Rock(0)` → `01`，`POP(1)` → `00`；CERAMICS：`POP(0)=01`、`HIFI(1)=00`、`ROCK(2)=02`。接收有第二个分支：`LEN` = 4（9 字节帧）的 RoseLink `0404` 分支，值在 byte 8 |
| 触控 | 发送帧 `00 22 01 00 03 SS 01 0A`，`SS`：左 / 右单击 `01/02`、双击 `03/04`、三击 `05/06`、长按 `07/08`（`rose_reverse` `docs/families/f8.md`）。接收（AGATE 组，六值紧凑记录）：byte `7..=12` 依次为 `1,2,3,4,5,6` 时，RoseLink 按 `7,9,11,8,10,12` 的顺序读成左单 / 双 / 长、右单 / 双 / 长；AGATE 组只显示两个槽位，byte 9 被忽略 |
| 电量 | 左 `0x5A` = 90 %，右 `0xD2` = 充电标志位 + `0x52`（82 %），仓 `0x32` = 50 %；仓 `FF` 表示「没有充电仓数据」，左 `FF` 不可用，右 `0x65`（101）不是百分比 |
| 初始化 | EXPLORER 组与 AGATE / CERAMICS 的 11 条查询相同，末尾追加 `getEarLanguage`（`docs/models/explorer-protocol.md`「初始化」） |
| SPP | 只有 CERAMICS-X-7034 和 EXPLORER 允许 |

[待验证] 没有任何 F8 实机 RX 样本：`LEN`（byte 3–4）是否等于 TYPE 起的字节数（RoseLink 不读它，这里靠它在字节流里分帧）；CERAMICS-X / EXPLORER 按键记录的槽位顺序；多点状态解码。

## 6. RS Common 族

- 发送帧 `FF 00 LL BODY AA`，`LL` = `len(BODY)`。BudsFree-I 示例 `BODY FA 2A 09 0C 0E 07 01 2B`（8 字节），`SS` = `05`（`docs/models/budsfree-i-protocol.md`）。
- 接收帧（SportFeel 实机）`DD SS LL TAG VALUE.. AA`：帧头 `DD`，`SS` 每帧递增，`LL` 含 tag，结尾 `AA`，无校验；RoseLink 从不读 byte 0。`FA` 查询先回一帧 `01 FE`（RoseLink 也不处理，保留为 `Unknown`）。
- 命令（3.8.7 `RsCommonSender`）：触控 `07 00/01`、佩戴检测 `08 00/01`、降噪 `09 01..04`（`setNoiseModeAnc/Normal/Trans/Wind`）、ANC 档位 `2C`、通透档位 `2D`、提示音量 `2E`、查找 `2F 01` 左 / `02` 右 / `03` 双 / `04` 关（与语言 `2F 00/01` 同一命令字）；EQ：POP = `2A 01`、HIFI = `2A 00`、ROCK = `2A 02`（OpenFeel 的 BASS(0) 调 `setEqPop`，BALANCE(1) 调 `setEqHifi`）；空间音频 `33 01` / `33 00`；游戏模式 `0E 01/00`；BudsFree 音量加 / 减线值是 `5/6`，没有 `4`。触控示例 `ff 00 03 01 01 01 aa`、`ff 00 03 01 14 01 aa`（目录示例，现在没有型号列出 Long）。
- 按键记录约 21 字节：Android 默认 ATT MTU 23 只容得下 20 字节的通知，耳机不发，所以控制连接先协商 MTU（Android `requestMtu(512)`，与 RoseLink 顺序一致：MTU → 服务发现 → 订阅）。
- 音频模式随型号 id 而异：OpenFeel `0b0a0a0d` 有 aacSbc、ldac、lhdc、lc3、mulDevice（7）；`0b0a0a0b` 有 LDAC 无 LHDC，`0b0a0a0c` 相反。
- 多点没有独立关闭帧：`setConnectMulOff` 就是 `setAudioAacSbc`，关多点同时选 AAC/SBC。
- 寻机与增益：Cambrian S 的寻机组件只整机开始（`03`）和停止（`04`）；`setGainLevel` 对 `0..=2` 以外不发送。OpenLink（3.8.7 `OpenlinkDeviceConfig`，`analysis/3.8.7/openlink-gain.md`）初始化在 `getInfo` 之后立即发 `ff 00 02 fa 45 aa`；设置为 `ff 00 02 45 <0|1|2> aa`，写后不回查；回报 tag `45`，取 byte 4 低半字节按十进制 `0..=2` 读，RoseLink 对 `3..=9` 不检查直接存储，这里保留为 `Event::Unknown`。其他 RS Common 型号都没有增益。[待验证] 没有增益回包的实机样本。
- SPP 与初始化：BudsFree、SWIFT、OpenFeel 和通用配置设 `sppSupport="false"`（部分仍带 UUID，RS Common 型号带 SPP UUID），只有允许 SPP 的型号才暴露它。`OpenlinkDeviceConfig.sendInitCommands` = getInfo，然后 getGainLevel；SWIFT、OpenFun、SportFeel 与 RS Common 共用只调用 `getInfo` 的闭包（`docs/families/rs-common.md`）。
- 接收约定：
  - 开关极性：tag `07` / `08` 的值 `0` = 开（与写入 `07 00`、`08 00` 一致，RoseLink 向处理器传 `value == '0'`）；游戏模式和空间音频相反，`value == '1'` 为开。[待验证] 除 SportFeel 外的型号上触控 / 佩戴检测 `0` 是否表示开启（与 OpenFun / SportFeel 文档冲突）。
  - 电量：BudsFree 左 `0xE4` = 标志位 + 100 %，右 `0x32` = 50 %，仓 `0xFF` = 无。只有左组放得下（RoseLink 会把其余报为 −2）；Cambrian、SWIFT 只有一个电量，放在盒字节里。
  - 盒电量（3.8.7 `RsCommonReceiveHandler.batteryDataReceived`，`rose_reverse` `analysis/3.8.7/notes/condensed/rs_common_receive_handler.il.txt` 0xfb9580–0xfb974c）：盒字节 `FF` 时不更新；至少一只耳机入盒（左右字节 bit 7）时显示并 `saveCaseBattery`；否则显示 `-` 并 `getCaseBattery` 读本地缓存。双耳型号的编解码器只在入盒且非 `FF` 时报告盒槽位。SWIFT、Cambrian 的处理器（`swift_receive_handler`、`cambrian_receive_handler`）在单体电量不在 `1..=100` 时同样读缓存；BudsFree 的处理器不读写缓存，它也没有盒槽位。
  - 字符串型值：`input[9,14) = "10205"` 按 `value[0,1) value[2,3) value[4,5)` 切分，只读 RoseLink 读取的单字符 `11, 15, 19, 31, 35, 39`。
  - Cambrian 降噪：`1` = ANC、`2` = 关、`3` = 通透、`4` = 风噪（`docs/models/cambrian-protocol.md`）；EQ：线值 `0` → HIFI / BALANCE (1)，`1` → POP / BASS (0)，`2` → ROCK (2)（`docs/families/rs-common.md`）。
  - 音频 handler：Cambrian `0` = AAC/SBC（多点关）、`1` = LDAC（关）、`4` = 多点，`2/3` 忽略；OpenFeel `4` → mulDevice（app 7），`0b0a0a0c` 没有 LDAC，线值 `1` 保持 raw；只有多点的型号只上报开关。
  - tag `12` 被查询但 RoseLink 从不处理；`5E` 寻机没有状态 tag。
  - 分帧：长度字节错位且缺 `AA` 时，下一帧到达后按 RoseLink 的偏移读取。
- [待验证] 除 SportFeel 外各型号的 `LL` 语义。

## 7. RS Common V2 族

- 线序与极性：ANC 模式线序（TX 的 ANC 模式表、RX 的循环列表）为 ANC、wind、normal、透传；触控开关和入耳检测写入 `00` = 开，游戏和多点 `01` = 开。设置命令表见 `rose_reverse` `docs/families/rs-common-v2.md`「设置命令」，序号 `00`。
- 增益为符号-幅值：bit 7 = 负；`80` 是负零。自定义 EQ 先选「自定义」再发曲线，共两次写，各占一个序号。`3E` 文档示例体 `ff 00 0b 3e 86 83 81 00 01 02 03 04 05 06 e7 aa`（seq 00）；作第二次写入时 seq `01`、校验 `e8`。
- EQ：App 值 POP=0 / HIFI=1 在线路上互换；自定义曲线槽 `4`（`customCurve`，1 节）是 `setEqCustom` 的第一次写入。MOKA 3.8.6 POP / HIFI / ROCK = `0/1/2`；ASTROX BASS / BALANCE / BASS+ = `0/1/2` → `01/00/02`（`docs/models/astro-x-protocol.md`）；FIRST ANGEL 游戏 EQ `160` → `2A A0`（`setEqGame1`），接收时不互换；OpenFeel MK2 三段 → `2A 05 00/01/02`，值字节 `0..=4`；SpeakFeel 2 画两段低音（`2A 05 00/01`）。接收：单字节 `00` → HIFI (1)，双字节 `00 00` → POP (0)；`2A 05 n`：线路 level `n` → UI 段 `n+1`，没有 EQ 预设 5 的型号只上报 level。自定义 EQ `86 81 00 01 80` → `-6 -1 0 1 0`。
- 点按：只有双击和三击，左 `02/03`、右 `12/13`；tag `3B` 为点按开关（`00` 关、`01` 开），tag `3C` 为 (slot, action) 对，同一 slot 后出现者覆盖先出现者（与 RoseLink 的 map 一致）；未知 action 值保留，不映射为「无」。`3C` 示例 `01 08 / 02 01 / 03 03 / 04 04 / 11 05 / 12 06 / 13 07 / 14 00`（`L = 1 + 16 = 0x11`）。
- 独立麦克风：激活和模式是两次独立写，RoseLink 要求用户先激活再改模式。tag `49`：两字节是完整的 (activated, mode) 快照，未激活时 RoseLink 把模式报为关（`rose_reverse` `analysis/v2-spatial-and-microphone.md`）；四或六字节是扩展固件数据。发送 `49 00 01` / `49 01 01`（`analysis/i7_sender_commands.json`，seq 0）。
- 空间音频（3.8.7 `RsCommonV2Receiver`）：`_handleSpatialAudio`（`33`）和 `_handleEarAdaptiveMode`（`3A`）取 `00`/`01`，`01` = 开；`_handleSpatialAudioMode`（`38`）`00` 关、`01` 头部追踪、`02` 固定；`_handleSpatialAudioMusicMode`（`3D`）`00` TV、`01` 音乐、`02` 电影、`03` 游戏。其他值 RoseLink 记日志后跳过，保留为 `Unknown`；TX 字节与此对应。`33` 也是空间音频开关面板的查询（`DeviceSpatialSwitchPanelItemWidgetModel`），查询空间音频时一并发出。其余开关：tag `0E` / `32` 值 `01` = 开；SpeakFeel（`speakfree`）RoseLink 只接受 `0`、`1`、`4`、`5`、`6`。开关帧 `ff 00 02 31 00 32 aa` / `ff 00 02 31 01 33 aa`（seq 0 然后 1）。[待验证] `33/38/3A/3D` 没有实机样本。
- 寻机为部分更新：`1` / `2` 开始左 / 右，`3` 开始双侧，`4` 停止双侧，`5` / `6` 停止左 / 右。
- 指令确认（`FE`）：RoseLink 3.8.7 `RsCommonV2Receiver._handleCommandAck` 与 `CommandAckManager` 按帧头第二字节 `HH` 关联发送序号 `SS`；空载荷 `01 FE` 为受理成功（`0`），解码为 `Event::Acknowledged`（不作为状态上报，不确认写入），非空载荷（1–2 字节错误码）保留为 `Event::Unknown`。BudsFeel MK2 实机每帧均先回 `DD SS 01 FE CS AA`。其余无语义事件的 tag：`34` MAC 对、`35` 时间同步以及各 SDK tag；`99` 不是 tag。
- 初始化（3.8.7 `Rs1DeviceConfig.sendInitCommands`）：先发 `getInfo`，500 ms 后再发一次，各占独立序号。带 `Capability::TimeSync` 的型号（Astro X）在 `getInfo` 后还要下发主机本地时间（`Command::SyncTime`，由会话用 `chrono::Local` 取时间发送）；每个 V2 面板都读电量和固件，注册表不用列出。
- 时间同步帧：`ff SS 08 35 <century> <yy> <month> <day> <hour> <minute> <second> CS aa`，`SS` 为长度，`CS` 为校验和；2026-11-20 09:05:08 → BODY `35 14 1a 0b 14 09 05 08`（`docs/models/astro-x-protocol.md`）。
- 接收帧 `DD HH [02 09 01] [02 0E 01] CS AA`（向量取自 `rose_reverse` `tests/test_i7_protocol.py`）：`dd 00 00 2a 01 2b aa` 的 `CS` 只对 LTV 部分求和；未知记录的 V 可含 `AA` / `DD`；`dd 00 02 09 01 e9 aa` 之后可紧跟第三帧起始；`dd009988` 后接有效帧；`ff00020901e9aa` 被拒。校验和不符的帧一律拒绝（`adr/0004-keep-unknown-values.md`）。
- 电量：百分比取低 7 位，`FF` 和大于 100 表示不可用；耳机字节 bit 7 = 「在盒中」（`FF` 为无效标记），盒字节 bit 7 含义未知。盒电量仅当在 `1..=100` 且至少一只在盒耳机有真实读数时才算当前值，否则 RoseLink 显示缓存值，会话同样处理（`architecture.md` 3.3）。向量：`e4 32 50` → 左 100 在盒内、右 50、盒 80；`ff 32 50` → 左 `FF` 无效且无耳机在盒 → 盒读数不是当前值。
