# 固件刷写：自由升降级的可行性

问题：OpenRose 能否让用户自选任意固件版本（含旧版）刷入 ROSE / ROSESELSA 耳机。调研日期 2026-12-15。**结论：协议层面刷机本身大概率做得出来；"自由降级"目前被两件事挡住，都不是协议问题**：服务端只给每个型号当前这一个包，没有历史入口；设备端或包内是否有防回滚没有任何证据，只有杰理（JL）一家有文档，且只拒绝"版本相同"。实机只有 i5（WQ，固件 125，已是服务器上的最新版），没有旧包可降，没有其他方案的设备。

证据来源与状态用词沿用研究仓库：**实机**（真实设备上观察到）、**静态**（反汇编、反编译、离线分析包文件、服务端响应）、**推断**、**未知**。路径简写：

- `R/` = 研究仓库 `rose_reverse` 根目录。`A/` = `R/analysis/blutter/asm/roselink/`（RoseLink 3.8.0，Blutter），`A6/` = `R/analysis/3.8.6/blutter/asm/roselink/`（3.8.6）。
- OTA 的逐字节研究只做到 3.8.0（`R/docs/ota/{wq,bes,ab}.md`）。3.8.6 的 OTA 模块行数与 3.8.0 相比：`ota_controller.dart` 6345→10275，`ab.dart` 11122→15564，`jieli.dart` 4202→5688，`ab123a.dart` 3899→5829，`wq.dart` 4752→4887，`bes.dart` 8318→8358；3.8.6 新增 `plan/ab_v2.dart`（`AbOtaV2`，19245 行）、`controller/ota_preparation.dart`、`ota_entry.dart`、`ota_trace.dart`（`A6/modules/device_ota/`）。OpenRose 的线值以 3.8.7 为准（`../protocol.md`），本文没有读过 3.8.7，也没有读 3.8.6 新增的 OTA 文件内容，WQ、BES 变化小，AB、JL 变化大，用到时要重新核对。
- `jadx` 反编译 `R/analysis/extracted/classes*.dex`（3.8.0）得到杰理 Java 库 `com.jieli.jl_bt_ota`，下文写作"杰理库（dex）"。

## 1. 型号与 OTA 方案

方案名沿用 RoseLink 的 `DeviceOtaType`：`ab=0`、`ab123a=1`、`bes=2`、`wq=3`、`jieli=4`、`none=5`（`A/../objs.txt#L39881`，`R/analysis/ceramics_v2_protocol.md#L120`）。型号路由取自 `R/docs/00-supported-models-and-capabilities.md` 的 OTA 列和 `R/analysis/v2_capabilities.json`（3.8.0）。

| 方案 | 芯片厂商 | 型号（3.8.0 路由） | 传输 | 协议逻辑在哪 |
|---|---|---|---|---|
| WQ | 物奇 WQ7033 系，**推断**：F8 / CERAMICS-U 的服务 UUID 是 `00007033-…`，i5 包头含 `70 33`，第三方 WQ7033 SDK 的 OTA 流程与步骤同构（[CSDN](https://blog.csdn.net/ccdehuiji/article/details/131578652)） | EarFeel-i5、EarFree-i3、CERAMICS-X、X-7034、EXPLORER、CERAMICS-U（`R/docs/ota/wq.md`） | i5 / i3 仅 BLE（`sppSupport=false`），服务 `65786365-6c70-6f69-6e74-2e636f6d0000`，读写通知共用 `…0001`；F8 / CERAMICS-U：`00007033-…` 服务，写 `00002001-…`，读 `00002002-…`，路由 UUID `00007034-…` | Dart（`A/modules/device_ota/plan/wq.dart`），可完整重写 |
| BES | 恒玄 Bestechnic，**静态**：i7 包文件名含 `BES2700IH`（`R/docs/ota-package-links.md`） | EarFeel i7、HeadFeel、CERAMICS-U [HSC-2710]（`R/docs/ota/bes.md`） | BLE 服务 `66666666-…`，写 / 通知 `77777777-…`（归类为**推断**）；SPP UUID `66666666-…` | Dart（`plan/bes.dart`），可完整重写 |
| AB | **未知**。不能当成络达 Airoha RACE：RoseLink 的 AB 帧是固定识别码 `CC AA 55 EE 12 19 E4` 加 `opcode,seq,payload`，RACE 的包头是 `05`/`15` + 类型 + 长度 + 命令（ERNW 白皮书 §4.2）；UUID `ff12/ff15/ff14` 与 ERNW 表里的 Airoha GATT `5052494D-…`、RFCOMM `00000000-0000-0000-0099-AABBCCDDEEFF` 都不同 | OpenFeel MK2、SWIFT 2、Cambrian、Astro X、Coral、KY01、OpenFeel L、SpeakFeel 2、Zircon、CERAMICS-MK2、MK2 [8912F]、FIRST ANGEL、MOKA、FURINA；Magician 仅 3.8.0（`R/docs/ota/ab.md`） | BLE `0000ff12-…` 服务，写 `ff15`，通知 `ff14`；SPP `0cf12d31-fac3-4553-bd80-d6832e7b3931`（SWIFT 2 用独立的 `…d32-…`）；FIRST ANGEL、MOKA、SpeakFeel 2 另有 USB-HID（AB123A） | Dart（3.8.0 `plan/ab.dart`；3.8.6 起 `ab_v2.dart`），可重写，但 3.8.6 的新协议未还原 |
| JL | 杰理 Jieli，**静态**：APK 内含 `com.jieli.jl_bt_ota`、`libjl_ota_auth.so`，Dart 层 MethodChannel `com.jieli.jl_ota/methods` | BudsFeel MK2（OTA 面板 `sinceVersion=200`，固件号 ≥200 才有入口）（`R/docs/models/budsfeel-mk2-protocol.md`） | BLE 服务 `0000ae00-…`，写 `ae01`，通知 `ae02`（杰理库常量 `BluetoothConstant.UUID_*` 相同）；SPP `00001101-…` | **不在 Dart 里**。Dart 的 `JieliOta` 只转发字节（`jieli.dart#L2854`、`#L968`），协议在闭源 aar（Java）和 arm64 原生认证库里 |
| AB123A | — | FIRST ANGEL、MOKA、SpeakFeel 2、AURAMIC 的 USB-HID 接收器 | USB | 不在范围 |
| 无 | — | `type=none` 面板：CERAMICS-MK2 [5736]、Jasmine、SpeakFeel [speakfree]；无入口：Hyacinth、Opal、Mirror、Luminous ×4；3.8.0 旧族（AGATE、CERAMICS、BudsFree、OpenFree、OpenFun、SportFeel、SWIFT）OTA 列为"—" | — | — |

3.8.6 新增的 6 个型号和 3.8.7 新增的 EarFeel i7s、RS1（`../protocol.md` 1 节）的 OTA 路由：**未知**（没有逐型号核对）。CERAMICS-MK2 的三个分支路由不同（标准版和 8912F 是 AB，5736 无 OTA），所以 5736 没有任何官方刷机路径可参照。

OpenRose 手里能刷的设备只有 i5（WQ，固件 125，`../hardware-log.md` 设备简称表）。i5 的 OTA GATT 服务在**实机**上与控制服务 `011bf5da-…` 出现在同一条 BLE 连接的服务表里，只枚举、没刷过（`R/analysis/i5_hardware_validation.md`）。

## 2. RoseLink 怎么刷

四种方案共用的外壳：`DeviceOtaController`（`A/modules/device_ota/controller/ota_controller.dart`）按型号配置里的 `otaType` 分派到 `WqOta` / `BesOta` / `AbOta` / `JieliOta`；元数据请求和下载入口（`getOtaContent`）由各方案共用；WQ、BES、AB 的启动函数都先调 `compareOtaDataWithEncodeData`（恒 true，`ota_controller.dart#L1723`），JL 的启动函数没有这一步，传给原生库的是字节数组，下载路径没有逐个核对。升级目标 `tag`：1 = 耳机自身，2 = dongle，3 = rx，4 = tx（`R/analysis/ota_history_api_findings.md`），**没有充电盒目标**（静态）。左右耳由一个包一次刷完，同步由设备完成（WQ 见第 5 节）。

### 2.1 WQ（i5 是实机能碰的唯一一款）

| 项 | 内容 | 状态 | 出处 |
|---|---|---|---|
| 帧 | `70 07 6E` + `C0`(发)/`00`(收) + 命令字 + 长度（BE16）+ 载荷 + `33`。与杰理 RCSP 的帧同构：`FE DC BA` + 标志 + 命令字 + 长度（BE16）+ 载荷 + `EF`（杰理库 `ParseHelper.packSendBasePacket`），WQ 只是换了三字节头和一字节尾 | 静态 + 推断（同构关系） | `R/docs/ota/wq.md`；杰理库 dex |
| 流程 | `C002` 查询（回复含两个版本字，App 取较小值）→ `E1` 开始 → `E2` 头部数据 → `E3` 开始块传输 → `E5` 块循环 → `E6` 完成传输（回 00 才继续，否则 500 ms 轮询）→ `E8` 完成升级（同上）→ `C003` 结束。命令字 `E1`、`E2`、`E3`、`E5`、`E6` 的编号和作用对得上杰理 RCSP OTA 的 225（读文件信息偏移）、226（询问可升级）、227（进入升级）、229（数据块）、230（查询升级状态）；回复码不同：WQ 的 `E2` 回复 `03` 才继续，杰理的询问码 0 才是可升级、3 是版本相同 | 静态 + 推断 | `wq.dart#L1380`、`#L2293`、`#L2499`；杰理库 `constant/Command` |
| 拉取式传输 | 设备在 `E1` / `E3` / `E5` 回复里给出 `offset`、`count`，App 回 `E5`：`len+9` + 序号 + 偏移 + 数据 + CRC32（只覆盖数据）；整帧按 217 字节切片连续写，无逐片 ACK；偏移 0 表示传完 | 静态 | `wq.dart#L3133`、`R/docs/ota/wq.md` |
| 超时 | 1 s 计数，到 3 重发最后一片，超过 10 报错 03；`C002` 失败最多重试 6 次，每次 2 s 后重新发现 OTA 服务 | 静态 | `wq.dart` `increaseTimeOutCount @0xacab38` |
| 重启 | RoseLink 不发重启命令；`E8` 回 00 后只发 `C003`，不等应答。设备何时重启、App 是否重连：未知。第三方 WQ7033 SDK 文章写的是传完后 App 下发 `OPCODE_OTA_REBOOT`，设备重启后由 SBL 解压覆盖旧固件（[CSDN](https://blog.csdn.net/ccdehuiji/article/details/131578652)），与 RoseLink 的做法对不上 | 未知 | `wq.dart#L2499` |
| 已知缺口 | `E2` 的偏移 `o`：RoseLink 直接用 hex 文本下标截取、没有乘 2。杰理库里同一个偏移是文件字节偏移（`BluetoothOTAManager.upgradeStep01/02`：先读设备给的 offset、len，再读文件对应字节发 `E2`），所以只有 `E1` 回复的 offset 为 0 时两者等价（**推断**）。MTU、前三字节含义、状态位语义、中断恢复：未验证 | 未知 | `R/docs/ota/wq.md`「未知与缺口」 |

### 2.2 BES

| 项 | 内容 | 状态 | 出处 |
|---|---|---|---|
| 帧 | `opcode(1) + 载荷长度(u32le) + 载荷`，魔数 `BEST` | 静态 | `R/docs/ota/bes.md` |
| 流程 | `99` 协议版本 → `97` → `8E BEST` 查版本（回复 `8F` 只触发下一步，版本不被读取）→ `9D` / `9B` / `7B` → `8C` 断点检查 → `80`（`BEST`+总长+整包 CRC32）→ `86` 配置（92 字节，含 `0x58` 头和 CRC32）→ `85` 数据片 + 每段 `82` 段 CRC，设备回 `83`（状态 1 才前进，NACK 整段重发 3 次，段 ACK 超时 5 s 仅重发 `82` 2 次）→ `88` 整包 CRC → `84` 状态 1 → `92 BEST` 覆盖镜像 | 静态 | `bes.dart#L5624`、`#L2664`、`#L4463` |
| 交叉印证 | 开源 BES 刷机器 [besota](https://github.com/nnonickreal/besota) 用同一套命令字：`8E`/`8C`/`80`/`86`/`85`/`82`/`83`/`88`/`84`/`92`、魔数 `BEST`、SPP 服务 `66666666-…`，ERASE（`86`）载荷也是 `0x58`(LE) + 4 字节 + 80 字节 0 + CRC32；在 bes2300p、bes1502x、bes1600 的第三方耳机上跑通，**不是** ROSE 设备 | 静态（第三方源码） | `besota_core.py`（`CMD_*` 常量、`build_erase_payload`） |
| 传输与 MTU | BLE 单包上限 `min(508, MTU-10)`，SPP 512；写完成后才发下一片，无额外间隔 | 静态 | `bes.dart#L1042` |
| 版本 | 线协议里没有"待刷版本号"字段，RoseLink 也不比较（`8F` 不读版本） | 静态 | `bes.dart#L1377` |
| 未知 | `86` 的第 2 个 u32：besota 里是 `OTA_BOOT` 地址，RoseLink 取自镜像末尾 4 字节（前 3 字节）；实测 i7 包的末尾是 ASCII `CRC32_OF_IMAGE=0x00000000\n`，取出来是 `"000"`，两边语义对不上（见第 4 节）。固件签名、复位后验证、断电恢复：均未验证 | 未知 | `R/docs/ota/bes.md`「未知与缺口」 |

### 2.3 AB

| 项 | 内容（3.8.0） | 状态 | 出处 |
|---|---|---|---|
| 握手 | 发 `CC AA 55 EE 12 19 E4`，等 200 ms；`8A` 设备回 target + 16 字节设备 GUID；App 发 32 字节固件 GUID（取自固件文件开头，文件至少 52 字节）；`8B` 状态 1 才继续，否则报 `GUID-mismatch` 终止 | 静态 | `ab.dart#L298`、`#L3235`、`#L3665` |
| 查询 | `91` type1 查设备版本文本；`91` type2 带 **16 位版本号 + 固件 MD5 前 4 字节**，设备回 `startAddress`、`blockSize`、`packetSize`、`allowedUpdate`；`92` 查全量 TLV | 静态 | `ab.dart#L8711`、`#L5250` |
| 传输 | `A0` 数据片，按设备给的 `blockSize` 分块；BLE 包长 `min(MTU-3, 设备建议)` 且 ≤ `MTU-10`，SPP 默认 240，USB 59；片间隔 BLE 50 ms、SPP / USB 25 ms；每块发完等 `90` 状态 `00`，5 s 超时重发该块最多 3 次；`40`（序号错）只重发一次；`FF` 最终成功；`80` 失败 | 静态 | `ab.dart#L6298`、`#L7420`、`#L4586` |
| 出仓门槛 | `needCheckWwsMode=true` 的 TWS 型号要求双耳都出仓，否则报 `Code[10000]`；头戴型号跳过 | 静态 | `ab.dart` `CommonUtil.checkWws` |
| 成功后 | 等 1 s，`OtaReconnect.reconnect` 主动重连 | 静态 | `ab.dart#L5479` |
| 3.8.6 | 新增 `AbOtaV2`（`AbRecoveryBudget`、`AbFirmwareMeta`、`AbTlv`、`AbAck`），字符串里出现 `firmware-type-mismatch`、`KEY 不匹配`、`OTA_VERSION`、"检查固件版本 => 耳机: X -> Y (可升级: …)"（`A6/modules/device_ota/plan/ab_v2.dart#L6078`、`#L7397`）。是否改成了新线协议、版本检查结果是否会中止升级：**未知**，没读 | 未知 | 同左 |

### 2.4 JL（BudsFeel MK2）

| 项 | 内容 | 状态 | 出处 |
|---|---|---|---|
| 分工 | Dart `JieliOta` 调 MethodChannel：`configure`（`useAuth=true`、`mtu=20`、`supportNewReconnectWay=true`）→ `bindDevice` → `startOta(固件字节)`；原生库产出待发字节（`outgoingData` 事件），Dart 经 `ConnectManager.writeOta` 写进 `ae01`；`ae02` 的通知再喂回原生库 | 静态 | `R/docs/models/budsfeel-mk2-protocol.md`「OTA」、`jieli.dart#L2854`、`#L968`、`#L3087` |
| 认证 | `RcspAuth`：随机数 + 原生函数 `getEncryptedAuthData`，库 `libjl_ota_auth.so`（arm64-v8a，14,968 字节，3.8.0 与 3.8.6 的 SHA-256 同为 `611234b1…b5f`）；APK 里的 `.so` 只有 arm64-v8a。固件是否开启认证必须与库一致，否则 `0x5001` | 静态 | 杰理库 `impl/RcspAuth`；[FAQ 2.5](https://doc.zh-jieli.com/Apps/Android/ota/zh-cn/master/other/qa.html) |
| 流程 | 查设备信息（版本、强制升级标志、是否双备份、是否要 loader）→ `E1` 读设备要校验的文件区（offset,len）→ `E2` 发这段文件头，设备回可升级码 → `E3` 进入升级 → `E5` 设备拉数据 → `E6` 查结果 → 复位。单备份：先下发 loader，设备重启为仅有 OTA 服务的 loader，App 按特殊广播（厂商 ID `0xD605`、标识 `ATOLJ`、带原 BLE 地址）回连后再刷固件；双备份：不断连，直接刷 | 静态 | 杰理库 `BluetoothOTAManager`；[开发说明 2.4](https://doc.zh-jieli.com/Apps/Android/ota/zh-cn/master/development/development_desc.html)、FAQ 1.1、3.10 |
| 设备返回码 | `E2`：1 低电量、2 文件校验失败、3 **版本相同**、4 TWS 未连接、5 耳机不在充电盒、6 升级进行中、7 设备双连；`E6`：加密 key 不匹配、升级类型不匹配、数据校验失败、相同文件等 | 静态 | 杰理库 `RcspOTA.convertCmdE2Error` / `convertCmdE6Error` |
| 双备份 / 单备份 | BudsFeel MK2 是哪种：**未知**（运行时由设备信息 `isSupportDoubleBackup` 决定）；`supportNewReconnectWay=true` 暗示单备份路径存在（**推断**，证据弱） | 未知 | 同上 |

## 3. 谁在决定"只能升级"

结论先行：**"只升不降"在 App 里，且只在界面层**；服务端不知道设备当前版本，传输层不比较版本；设备端和包内有没有防回滚，除杰理外没有证据。

| 层 | 证据 | 效果 | 状态 |
|---|---|---|---|
| 服务端 | 请求只有 `keyId`、`pid`、`tag`、`clientVersion`（App 构建号，不是固件版本）、`lang`，没有设备固件版本（`api_device_service.dart#L476`，`R/analysis/ota_request_findings.md`）。每个 (keyId, tag, lang) 只返回一个对象，字段 `version`、`versionDescribe`、`otaUrl`、`encodeData`、`minClientVersion`、`betaFlag`、`activeFlag`。唯一的服务端拦截是 App 构建号门槛：i7 用 4149 得 `version=1`、`Client Version is too low`、无 URL；4150 和 5310 都得 304 | 服务端无法按设备版本拒绝，也没有版本参数可选 | 静态（服务端响应，i7 只探了 3 个构建号，i5 没探） |
| App：可升级判断 | `hasNewVersion` / `hasNewVersionFor`：设备版本 >0、最新版本 >0 且设备版本 < 最新版本才为真（`ota_controller.dart#L589` 比较在 `0x8edeb0`，`#L4639` 比较在 `0xb84f8c`；设备版本取 `field_37`，最新取 `field_4b`，均 `int.tryParse`）。WQ、BES、AB、JL 四个页面和各 `checkOtaNewVersion` 都调它（`wq.dart#L4335`，`bes.dart#L7863`，`ab.dart#L9795`，`jieli.dart#L3499`），结果只决定 `OtaState` 是 `idle`（可升级）还是 `latest`（`ota_controller.dart#L902`，`wq_ota_page.dart#L2158`，枚举 `objs.txt#L39818`）和要不要弹提示 | 界面层 | 静态 |
| App：传输层 | WQ 页的开始按钮闭包直接调 `WqOta.otaC0E1`（`wq_ota_page.dart#L719`），该页里 `hasNewVersion` 只在 `L2158` 出现；`otaC0E1` 只调恒真的 `compareOtaDataWithEncodeData`（`wq.dart#L66`）。BES、AB 的启动函数同样只调它（`bes.dart#L85`，`ab.dart#L208`） | 传输层没有版本比较 | 静态 |
| App：同版本刷机的先例 | i5 的 OTA 页有"提示音语言切换"，用 `lang="zh"` / `"en"` 各请求一次元数据（`wq_ota_page.dart#L1203`、`#L1324`），两个包的 `version` 都是 125（`R/analysis/ota_links/i5-{zh,en}-client5310.json`）。设备版本 125 时这一路径刷的是**同版本号的另一个包**；设备是否接受、App 是否经过 `idle` 状态：待抓包 | 官方有一条等版本刷机路径 | 推断 |
| 包内 | i5：18 字节外层头 + CRC32，看不到版本字段（第 4 节）。BES：无版本字段。AB：`91` type2 上送 16 位版本号 + MD5 前 4 字节，设备回 `allowedUpdate`；版本号的来源没确认。JL：设备按文件头的标识比较 | 设备端可能有判断，策略未知 | AB 静态；其余未知 |
| 设备 / 引导 | **杰理**：`E2` 码 3"升级文件的版本号与当前设备的固件版本号一致, 不允许升级"、`E6` 的"相同文件"（[FAQ 3.7、3.9](https://doc.zh-jieli.com/Apps/Android/ota/zh-cn/master/other/qa.html)）；文档只列出相等被拒，没有列"低于被拒"（**推断**：降级不被这一层拒绝，但每个固件是否另有配置没有文档）。**WQ、BES、AB**：没有公开资料，RoseLink 反汇编里也没有版本拒绝码 | 杰理：同版本被拒；其余未知 | 杰理静态（厂商文档）；其余未知 |
| 安全启动 / 防回滚 | 没有任何一家的公开资料提到 ROSE 这些型号用了防回滚或签名校验。可参照的反例：besota 在三款 BES 芯片的耳机上刷机成功，README 写"带有一些检查，但**不防**第三方 BES 固件，99% 会变砖"（第三方源码，非 ROSE 设备）；ERNW 对 Airoha 的分析里，固件加密密钥是对称的且可从闪存读出，没有提到非对称签名（§5.3.2.1；这是另一家厂商的 RACE 设备，不能套到 RoseLink 的 AB） | 没有证据说明有防回滚；也没有证据说明没有 | 未知 |

## 4. 固件包能不能拿到

**只能拿到每个型号当前的那一个包，历史版本没有入口。**

| 项 | 内容 | 状态 | 出处 |
|---|---|---|---|
| 元数据接口 | `POST https://api-internal.rosetechnic.com/app/ota/v2/get-by-key-id-and-tag`，匿名可用（`token=false`）；请求体 `{"keyId","pid":"","tag":1,"clientVersion":"5310","lang"}`；3.8.6 里该路径字符串还在（`R/analysis/3.8.6/blutter/pp.txt#L47820`）。另一个 `/app/ota/v2/check-type` 只用于调音社区的型号名补全 | 静态 | `R/analysis/ota_request_findings.md`、`ota_history_api_findings.md` |
| 旧版 App 的接口（3.4.0） | 能拿到的最老安卓版是 APKPure 上的 3.4.0（构建号 4265，2025-05-13，XAPK SHA-1 `1144346bfdfb86b5d63d307d7dbadb84a0ef1e17`，与 APKPure 公布值一致）；APKPure 版本页只列到这一版，蒲公英按地区屏蔽，APKCombo 被 Cloudflare 拦，豌豆荚、酷安没有条目。3.4.0 的 `Api.getEarOta @0x696f6c` 发 `GET https://api-internal.rosetechnic.com/app/ota/v2/get?type=<型号名>&lang=<zh/en>&clientVersion=<构建号>`，带 `Authorization` 头（`LocalStorage.getUserToken`），i5 的 `type` 是 `"earfree-i5"`（`earfree-i5/ear_control_screen.dart` `0x6a05d8`），`clientVersion` 是 `int.parse(PackageInfo.buildNumber)`；响应只读 `data.otaUrl` 和 `data.version`。参数与 3.8 的 `keyId`/`lang`/`clientVersion` 一一对应，同样没有固件版本或历史参数；APK 内没有打包固件。2026-12-15 匿名请求一次（`type=earfree-i5`、`lang=zh`、`clientVersion=4265`、空 `Authorization`）：HTTP 200，返回与新接口同一条记录（`oid` 14、`fileId` `1865605042582433794`、版本 125、同一文件路径），说明两条路由读同一张表，旧路由不给旧包。响应比新接口多出 `updateUserId`、`updateTime`、`modifyRecords` 三个字段，值都是 `null`：后台有修改记录的字段，接口不返回内容。同日再探旧路由：`/app/ota/v1/get`、`/app/ota/get` 均回 `code "404"`（不存在）；`/v2/get` 带 `clientVersion=4149` 回 `version 1`、`otaUrl ""`、`versionDescribe "Client Version is too low"`，不带 `clientVersion` 回 `"Client Version is empty"`，两次的 `encodeData` 都还是 125 那条记录的 `00000008000000010000012500004150`：服务端先查到当前记录，再对低于 `minClientVersion` 的客户端清空地址，不会给旧客户端退回旧包 | 静态；服务端响应 | 3.4.0 Blutter `roselink/lib/api.dart` `getEarOta`；`roselink/route/route.dart` `0x635244` |
| 找过的入口 | APK 内没有历史列表、分页、按固件版本取包、beta 渠道的调用；`ota-beta` 只是在 `versionDescribe` 里出现就跳过新版本弹窗，不改变请求 | 静态 | `ota_history_api_findings.md`；`wq.dart#L4388` |
| 已有样本 | i5：版本 125（zh / en），文件 `2024-12-08/125.bin.txt…`，服务器 `Last-Modified` 2024-12-08；i7：版本 304（`V3.0.4`，2026-08-14）。2026-12-15 重发同样请求（i5 zh / en、i7 zh 三个），`fileId` 与 2026-10-14 记录完全相同（i5 zh `1865605042582433794`、i5 en `1865605264821825538`、i7 zh `2088197917412392961`）。2026-12-15 起由私有仓库 `DOHEX/rose-firmware-archive` 每日匿名轮询并下载存档（GitHub Actions 境外运行机可访问接口与 CDN）。候选 `keyId` 为 `model_registry.json` 的 46 个型号名小写，加 CERAMICS-X / CERAMICS-X-7034 / EXPLORER 的颜色后缀（`object_info.dart:6`），× `zh`/`en`，共 112 组；首轮 50 组有记录：CERAMICS-MK2 160、MK2-8912F 161（仅 zh）、CERAMICS-U 与 HSC-2710 83、i5 125、HeadFree 132（仅 zh）、i3 1313、Cambrian 74、OpenFeel MK2 23、Furina 27、Zircon 31、AstroX 171、Coral 51、SWIFT 2 122、i7 304、SpeakFeel 2 127、OpenFeel L 122、First Angel 512、Auramic 26、Moka 133、BudsFeel MK2 203、CERAMICS-X 41（四色各一包）、CERAMICS-X-7034 42（gray/black/white）、EXPLORER 11（pink/black）。BudsFeel MK2 的记录要求 `clientVersion` ≥ 5311，5310 只回 `Client Version is too low`。同日按 3.8.6 型号表（`R/docs/supported-devices-3.8.6.json` 的 `internal_name`）补入 7 个新型号，又有 Cambrian S 74、SportFeel [8912F] 30（仅 zh）、EarFeel iE2 101（仅 zh，JL 格式）。3.8.6 的 OTA 目标 `DeviceOtaTarget` 有 `self`（tag 1）、`dongle`（tag 2）、`rx`（tag 3）、`tx1`/`tx2`/`txBoth`（均为 tag 4），tag 5 回 `40000`（`R/analysis/3.8.6/blutter/objs.txt#L41881`）。接收器走 `DeviceService.fetchDeviceOtaDongle @0xbbfdc4`（tag 2 + `pid`）：服务端按 `pid` 选记录、忽略 `keyId`，`pid` 是 USB PID 的 4 位 hex（不分大小写；`1`、`0x0001`、`38ff0001` 都回 `40001`）。配置里的 USB 设备（VID `0x38ff`）：`0001` FIRST ANGEL 接收器 305、`dfba` SpeakFeel 2 接收器 118、`ea09` AURAMIC RxBattery 34（说明"电池底座测试"）、`753c` AURAMIC Charging Case 30（"充电盒测试"）、`3ada` RZ-200GT 与 `2824` RS-Common-v2 回 `40203`。同日在 GitHub Actions 上以 tag 2、`lang=zh` 匿名扫完 `pid` `0000`–`ffff`（65536 次，峰值 20 次/秒，延迟中位数约 0.25 秒，未见 429 或拦截页，仅 `b135` 一次读超时）：有固件的只有已知的 `0001`、`753c`、`dfba`、`ea09`；回 `40203` 的除 `2824`、`3ada` 外还有配置里没有的 `0006`、`15e1`、`55e2`、`5680`、`791c`、`9729`、`b927`，其余全部 `40001`。这些 PID 已并入每日轮询。官网 APK 由服务中心 `service.roseselsa.com` 前端给出：`/app/RoseLink-release.apk`，`token` 为 `GET /api/download/time` 的 `serverTimeSeconds` 换成毫秒后的 base64，国内源 `dl-nb.roseselsa.com`、境外源 `global-us1.roseselsa.cloud`，均匿名可取。2026-12-15 境外源给出 3.8.7（versionCode 5515，51,276,945 字节，签名证书与 3.8.0 / 3.8.6 相同）；把其 `libapp.so` 中 31633 个形似型号名的字符串小写后逐个当 `keyId` 查询（tag 1、`zh`），在已知 63 个之外又有 `earfeel-i7s` 与 `rs1` 回非 `40001`：`rs1` zh 有 JL 格式固件 103（`earType` 148，记录更新于 2026-12-10），`earfeel-i7s` 只回 `40203`。3.8.6 的同法提取得到 31471 个候选，型号表的 52 个 `internal_name` 全部在内。tag 3/4 按 `keyId` 选：AURAMIC rx 44、tx 46，其余型号回 `40203`。`lang` 只有 `zh`/`en` 有记录，`ja`、`ko`、`tw`、`zh-TW`、`fr`、空串都回 `40203`。App 里有 OTA 面板却没有记录的：RS-Common、CERAMICS-MK2-5736、SpeakFeel [speakfree]、Jasmine（OTA 类型均为 none）回 `40203`；KY01（AB）回 `40001`。首轮 112 组中没有记录的 62 组：50 组回 `40203 OTA固件不存在`；不带颜色的 `ceramics-x`、`ceramics-x-7034`、`explorer` 以及 `ky01`、`magician`、`rs-common-v2` 回 `40001 设备不存在`。每个颜色变体各有一个 `fileId`；CERAMICS-U、CERAMICS-X、CERAMICS-X-7034、EXPLORER 的 zh 与 en 共用同一 `fileId`，其余有双语记录的型号 zh、en 各一个 | 静态（服务端响应） | `R/docs/ota-package-links.{md,json}`、`analysis/ota_links/` |
| 包格式（存档 62 个包实测） | 除 JL 外都是无空白 hex 文本。**WQ**（24 个）：`07 6e 70 33 10 01` + BE32 载荷长（= 总长 −18）+ 4 字节 0 + BE32 CRC32（覆盖偏移 18 起）+ 载荷以 `43 65 cd ab` 开头，24 个全部重算一致。**AB**（30 个，含 Auramic 本体与 rx/tx、4 个 USB 接收器）：`POT\0` 或 `FOT\0` + LE32（= 总长 −8）+ `c9 ce c6 cf` + `30 00 00 00` + 4 字节 ASCII 项目标识 + `01 00 0x 00`，偏移 20–51 是 App 握手时发给设备的 32 字节固件 GUID；项目标识随硬件分支变化：CERAMICS-MK2、Coral、FIRST ANGEL、OpenFeel MK2、SpeakFeel 2 为 `JOYY`，MK2 [8912F] 与 OpenFeel L 为 `QULT`，Astro X、Zircon、FURINA 为 `QUEN`。包里没找到可重算的 CRC32。**BES**（4 个）：以 `ff ff ff ff` 开头，以 ASCII `CRC32_OF_IMAGE=0x<8 位>\n` 结尾；i7、HSC-2710 的值为 0，HeadFree 为 `0x804FAE68`，在偏移 0–8188、去尾 0–4096 字节的范围内与镜像 CRC32 都对不上。**JL**（4 个，含 RS1）：二进制，结尾 16 字节为 `JLUFW` + 11 个 0；BudsFeel MK2 的中英文是同一文件 | 静态（包内容） | `DOHEX/rose-firmware-archive` 的 `poll.py` `inspect` 与各包 `meta.json` 的 `check` |
| URL | `https://gd2-cdn.rosetechnic.com/data/<日期>/<文件名>-<UUID>.txt?e=<到期 Unix 秒>&token=<ak:sig>`，七牛私有下载 URL，`e` 为请求时刻 +24 h。路径含 UUID 和签名，不能凭版本号拼出；文件由元数据接口按次签发 | 静态 | `R/docs/ota-package-links.md` |
| 服务端记录里的暗示 | 响应带 `oid`、`betaFlag=false`、`activeFlag=1`、`minClientVersion="4150"`、`fileId`：库里很可能有非活动或 beta 记录，**推断**；没有任何参数能选中它们 | 推断 | `analysis/ota_links/i5-zh-client5310.json` |
| 取旧包的可能来源 | RoseLink 把包下载进内存字符串 `latestData`（未见落盘），手机上没有缓存。Wayback Machine 存了 `gd2-cdn.rosetechnic.com` 的 76 个 URL（2026-12-15 查 CDX），全是 2024-11 至 2025-11 的商城图片，没有 `.bin`、`OTA` 或固件文件名。旧 APK（下载站上有 3.6.2、3.7.8，APKPure 有历史版本）的接口是否不同、服务端是否还响应：**未知**。曾在升级时开着 HCI 抓包的人，抓包里有完整镜像（推断）。厂商售后：未问 | Wayback：静态；其余未知 | `wq.md`「固件来源与完整性」；`https://web.archive.org/cdx/search/cdx?url=gd2-cdn.rosetechnic.com/*` |

**包格式与完整性**（2026-12-15 下载了 i5 zh / en 和 i7 三个包，在独立目录里离线解码，不是刷机）：

| 项 | i5（WQ） | i7（BES） | 状态 |
|---|---|---|---|
| 文件 | 纯 hex 文本，zh 1,120,750 字符 → 560,375 字节；en 1,115,428 字符 → 557,714 字节 | 2,793,010 字符 → 1,396,505 字节 | 静态 |
| 头 | 18 字节外层头：`07 6e 70 33` + `10 01` + 载荷长度（BE32，= 总长 −18，zh 560357）+ 4 字节 0 + **CRC32（BE，zlib，覆盖偏移 18 起的全部载荷）**，两个包都重算核对一致（zh `0x2390fcfd`，en `0x2ef08724`） | 开头 `ff ff ff ff`，与 besota 的 BES 镜像头检查一致 | 静态 |
| 载荷 | 载荷头部是一张结构化表（魔数 `0xabcd6543`、flash 地址 `0x146000`、`0x164000`、`0xe0000`、`0x8d000` 等；前 112 字节 zh / en 只有两个大小字段不同），之后熵 ≈7.997 bit/字节，说明压缩或加密；找不到 ASCII 版本串，外层头里没有 125 | 熵 ≈7.997；末尾是 ASCII `CRC32_OF_IMAGE=0x00000000\n`（besota 认为是镜像内 CRC 标记，这里是全零，设备是否校验未知） | 静态 |
| 签名 / 哈希 | 外层只有 CRC32；载荷内部有没有签名：**未知** | 同左 | 未知 |
| 传输期校验 | 每个 `E5` 块带 CRC32 | 整包 CRC32 + 每段 CRC32 | 静态 |
| `encodeData`（API 字段） | i5：`00000008 0000000{1,2} 00000125 00004150`，zh=1、en=2，看起来是 [8, 语言序号, 版本 BCD, 最低构建号 BCD]，**推断**，不是签名；i7：`null` | App 不验证（`compareOtaDataWithEncodeData` 恒 true） | 推断 / 静态 |

AB 的完整性是 `91` type2 里的 MD5 前 4 字节 + 设备 GUID 校验，JL 的是设备端按文件头比对 + 可选 MD5 读取（`TargetInfoResponse.isSupportMD5`）。AB、JL 的包文件没有样本。

## 5. 刷错分支、变砖、恢复、双耳同步

| 方案 | 防错刷 | 变砖与恢复 | 双耳 / 盒 | 状态 |
|---|---|---|---|---|
| WQ | RoseLink 只靠 `keyId`（由型号 `trackingName` 决定，CERAMICS-X / X-7034 / EXPLORER 另加颜色后缀）选包，传输里不比较任何硬件 ID（`wq.md`）。第三方 WQ7033 文章写设备回 VID/PID 供手机判断，RoseLink 的 WQ 代码没有用这个（推断）。包里的 flash 地址表可能被设备用来拒绝不匹配的包：**未知** | 第三方文章称 WQ7033 OTA 把新固件放进 FOTA 区、校验后重启由 SBL 解压，失败可回退、不影响旧程序，i5 / i3 是否如此：**未知**。RoseLink 的 WQ 无中断续传逻辑，重发只补最后一片 | `E8` 对应第三方文章里的"获取双耳同步状态"（`OPCODE_OTA_GET_SYNC_STATE=0xE8`），两耳都校验成功才算成功（推断）；回复里的左右耳状态位语义未验证 | 推断 / 未知 |
| BES | RoseLink 没有任何校验（`compareOtaDataWithEncodeData` 恒真）；besota 在 README 里明说：刷了别家的 BES 固件会砖，只能 UART 焊线救回，工具自己的检查（头 4 字节、`OTA_BOOT` 前 100 字节不全为 `FF`、镜像 CRC）挡不住第三方固件 | 恢复：**未知**。`OTA_BOOT` 是否存在可恢复的引导：未知 | `7B` 选耳语义未证明（`bes.md`）；是否一包刷双耳：未知 | 静态（besota） / 未知 |
| AB | **设备端**有 GUID 握手（设备 GUID ↔ 文件头 32 字节 GUID，不符 `8B` 回失败），3.8.6 另有 `KEY 不匹配`、`firmware-type-mismatch`；这是目前唯一在传输里看得到的"设备参与型号校验"，对 MK2 标准版与 8912F 的跨支刷入应有拦截效果（**推断**，设备端实际判定逻辑没证实） | 3.8.6 有 `AbRecoveryBudget`、全量重启、"设备毫无响应判定失联"等 App 侧恢复；设备端恢复：未知 | TWS 断开 → `Code[TWS-80]`；双耳出仓门槛（`needCheckWwsMode`）；回复 `0x90` 的暂停 / 继续（`FD/FE`）App 未处理 | 静态 / 推断 |
| JL | 设备返回：加密 key 不匹配、升级类型不匹配、文件校验失败；官方说明不同芯片平台、甚至存储对齐方式不同（4K / 256）的升级文件都不能互刷（[FAQ 3.5、3.12](https://doc.zh-jieli.com/Apps/Android/ota/zh-cn/master/other/qa.html)） | 双备份：无变砖风险；单备份：中途断开会进"强制升级"loader，只要能再连上 OTA 服务（loader 只有 BLE、只有 OTA 服务）就能重新刷；`mandatoryUpgradeFlag` 用于发现这种状态（[开发说明 2.4.2](https://doc.zh-jieli.com/Apps/Android/ota/zh-cn/master/development/development_desc.html)）。BudsFeel MK2 是哪种：未知 | `E2` 码 4 TWS 未连接、码 5 `The headphones are not in the charging bin.`（设备要求在盒内；RoseLink 的 AB 路径要求双耳出仓，BudsFeel MK2 的 `needCheckWwsMode=true` 在 JL 路径下是否生效、设备要求哪一种：**未知**）；dex 里有 TWS 命令 `RequestAdvOp`、`NotifyAdvInfo` | 静态（厂商文档） |

## 6. OpenRose 的平台可行性

| 平台 | OTA 通道 | 现状与缺口 | 状态 |
|---|---|---|---|
| Android（`android/rose-host`） | `RoseBle`：连接后 `requestMtu(512)` 再发现服务（`RoseBle.java#L44`、`#L268`）；一次只写一帧，等 `onWritten`；写入类型由 Rust 侧按特征属性选有响应或无响应（`RoseBle.java#L366`，`crates/rose-platform/src/btle.rs#L151`）。OTA 服务与控制服务在同一条连接上（i5 实机服务表），不需要第二条连接。HyperOS 上耳机只有 OpenRose 前台服务一个控制连接，小米的 MMA 控制被 Hook 拦掉（`../architecture.md` 5、5.2 节），所以 OTA 也只能在这条连接上做，没有"另一个 App 同时连"的问题。RoseLink 的 OTA 页在整个升级期间开 `WakelockPlus`（`wq_ota_page.dart#L2022`，其余页同） | 缺：OTA 特征的订阅与写队列（`RoseBle` 只绑控制特征）、升级期间让 hub / 流转 / 重连让路、重启后重连。**杰理**：可以把 `jl_bt_ota` aar 放进 `rose-host`（仓库协议 Apache-2.0，`libs/` 内含 aar），实现抽象类 `BluetoothOTAManager` 的 `sendDataToDevice` / `getConnectedDevice`，收到的通知调 `onReceiveDeviceData`，OpenRose 的连接仍是唯一的；`libjl_ota_auth.so` 是 arm64 | 静态（读代码）；杰理集成**推断** |
| 桌面（btleplug） | btleplug 0.13.5 的 `Peripheral::mtu()` 在 BlueZ、CoreBluetooth、WinRT 都有实现（`btleplug-0.13.5/src/api/mod.rs#L336`，`bluez/peripheral.rs#L141`，`corebluetooth/peripheral.rs#L396`，`winrtble/peripheral.rs#L455`），OpenRose 的 `rose-platform` 没有调用。WQ i5 / i3 是纯 BLE，最适合桌面。写入类型用 `WriteType::WithoutResponse` 做队列 | WQ 帧按 217 字节切片，一次写入要 ATT MTU ≥220；MTU 实际值、通知是否会被截断：[待验证]（`btleplug-desktop.md` 2 节同样未验证） | 推断 |
| 桌面（SPP） | Linux `ProfileManager1`（`linux/spp.rs`）、macOS IOBluetooth RFCOMM、Windows `RfcommDeviceService`（`../architecture.md` 4.2、4.3 节）。BES、AB 允许 SPP；besota 的 BES 刷机走 SPP | Linux、macOS 的 SPP 没有真机实测，Windows 连 GATT 都没上过真机（`../architecture.md` 4.2 节、9 节，`btleplug-desktop.md` 4 节），OTA 的数据量会放大任何 SPP 不稳 | 未知 |
| 杰理桌面 | 认证在 arm64 的 `libjl_ota_auth.so`（14,968 字节），桌面没法直接用；要么逆向它（REA），要么只做 Android | 短期不可行 | 静态 |
| 吞吐 | i5 约 560 kB、i7 约 1.4 MB（上表）。WQ 无逐包等待；AB 的 BLE 写间隔固定 50 ms，若 MTU 247 每包约 244 字节，约 4.9 kB/s（算式，AB 包大小未知）；ERNW 实测 Airoha RACE 通过 RFCOMM 刷一个镜像需要 3–5 分钟，GATT 更慢（§5.3.2.1，另一家厂商）。杰理 RoseLink 配置 `mtu=20`，实际协商值未知 | 数十秒到十几分钟量级，**未知** | 推断 |
| 合规 | 包由 `api-internal.rosetechnic.com`（名字是内部域名）按次签发、24 h 失效；OpenRose 只能在运行时向它请求，不能分发包。匿名访问这个内部接口厂商是否允许：未知 | — | 推断 |

## 7. 可行性总表

"升级"指把设备当前的下一个官方版本刷上去；"降级"指把任意旧官方版本刷上去。

| 方案 | 升级 | 降级 | 证据状态 | 阻塞点 |
|---|---|---|---|---|
| WQ（i5、i3、F8、CERAMICS-U） | 可行，纯 BLE，协议已静态还原，Android 与桌面都能做 | **未知**。App 传输层不拦（静态），设备 / SBL 是否拒绝没有证据；官方语言切换会刷同版本不同内容的包（推断） | 协议、包头：静态；i5 OTA 服务：实机；刷写：无 | 没有旧包（i5 的 125 已是最新）；E1 回复、MTU、重启和重连、状态位都要抓包；i3、F8 的包和 keyId 没核对 |
| BES（i7、HeadFeel、HSC-2710） | 可行（有第三方实现交叉印证），BLE / SPP 都能走，风险最高：没有任何防错刷证据 | **未知**。线协议无版本字段，大概率不比较（推断） | 协议：静态 + 第三方源码；刷写：无 | 没有这三款设备；没有旧包；错包即砖，恢复要焊线（besota）；`86` 里的第 2 个 u32 语义矛盾 |
| AB（MK2、SWIFT 2、Cambrian 等十余款） | 3.8.0 的流程可还原；3.8.6 起 `AbOtaV2` 没读，要重做 | **未知**。设备参与：GUID 握手、`allowedUpdate`、3.8.6 的 key / type 校验，设备端逻辑看不到 | 3.8.0 协议：静态；3.8.6：未读；刷写：无 | 厂商和文档不明；没有设备、没有包样本；OpenRose 是否需要覆盖 3.8.7 的行为未知 |
| JL（BudsFeel MK2） | Android 可复用杰理库，桌面做不了（认证库） | 官方文档只拒绝"版本相同"和"相同文件"，**推断**低版本不被设备拒绝；key / 类型不匹配的包被拒 | 厂商文档 + dex；刷写：无 | 没有设备、没有包样本；认证库只有 arm64；单 / 双备份未知；"耳机必须在 / 不在盒内"与 RoseLink 门槛的冲突未知 |
| 全方案共同 | — | **用户自选版本的前提是有旧包**：服务端不给；唯一可行的"自由"形态是让用户自带包文件，OpenRose 负责校验（外层 CRC32 等）并刷入 | — | 取得旧包的渠道：未知 |

## 8. 未知项和最小实验

OpenRose 只有 i5，所以下面只有 WQ 能真做。顺序即风险递增，**每一步通过再做下一步**。

| # | 未知 | 最小实验 | 风险 |
|---|---|---|---|
| E0 | 包格式与完整性 | 已做：包下载后离线解码，外层 CRC32 与载荷一致（第 4 节）。继续：对比 zh / en 两个包载荷头表（只差各段大小），为 E3 的"同包重刷"准备校验 | 无 |
| E1 | WQ 线上的真实交互：`E1` 回复的 offset、`E2` 偏移单位、状态位、MTU、重启与重连、同版本包是否被接受 | 手机开 HCI 抓包（开发者选项 btsnoop），用 RoseLink **官方路径**把 i5 从 zh 语言固件切到 en（版本都是 125），再切回。耳机两只都出仓、电量充足 | 官方流程，风险同普通 OTA |
| E2 | 离线重放：用 E1 抓包逐字节核对 OpenRose 的 WQ 编码器（`C002`、`E1`–`E8` 的生成与解析） | 编码器对着抓包做单元测试，不连设备 | 无 |
| E3 | OpenRose 能否独立刷完一次 | 在 Linux 上经 btleplug 把**同一个 zh 包刷回 zh**（等于刷自己），之后读固件号应仍为 125，ANC 等设置仍可读。先确认桌面端 `Peripheral::mtu()` ≥220，再发写入 | 刷失败可能需要再刷一次，i5 是唯一的测试机，两个包都在服务器上，失败后能否用 RoseLink 救回取决于设备还能不能被连上（**推断**） |
| E4 | WQ 设备是否拒绝同版本 / 低版本 | 同版本：E1 的 zh↔en 抓包已能回答；低版本：需要旧的 i5 包，**目前无来源**。没有旧包就停在这里 | 低版本是第一次碰到防回滚逻辑，可能变砖 |
| E5 | 服务端是否按 `clientVersion` 返回不同记录（旧构建号可能对应旧包） | 只读、匿名：对 i5 / i7 用 4150、4500、5000、5310 等构建号各请求一次，比较 `fileId` / `version`。需要决定能不能对厂商接口做这类探测 | 无设备风险，有对厂商接口的使用边界问题 |
| E6 | 设备端有没有签名 / 回滚 | **没有安全的黑盒测试**（改包就是赌砖）。只能从 E1 抓包里看设备回复的错误码和拒绝时机，或者逆向设备固件 | — |
| E7 | BES、AB、JL 的任何一项 | 需要各一台真机（i7、MK2 或 SWIFT 2、BudsFeel MK2）加官方 App 的 HCI 抓包；AB 先读 3.8.6 的 `AbOtaV2` | 购置设备 |
| E8 | 3.8.7 的 OTA 有没有变化 | 取得 3.8.7 的 APK 重跑 Blutter，对比 `device_ota/` 与 3.8.6 | 无 |

建议的产品形态（仅作可行性结论，不是设计）：先做 WQ 的"升级 / 同版本重刷"，等有了抓包和旧包再谈降级；"自由选择版本"需要用户提供包文件，否则服务端只有一个选项。杰理只在 Android 上有现实路径。BES、AB 在没有设备和抓包前不应该在 OpenRose 里暴露刷机入口。
