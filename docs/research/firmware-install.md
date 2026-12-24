# 固件安装：官方包怎么装进 i5，OpenRose 要实现什么

问题：一个官方固件包从 App 到耳机，端到端是怎么装上去的；OpenRose 要自己装，具体缺什么。调研日期 2026-12-15。范围：WQ 方案（EarFeel-i5，固件 125，OpenRose 唯一手上有的设备）逐帧到可实现；BES、AB、JL 只写安装生命周期与 WQ 不同的地方。**能不能自由升降级、谁拒绝降级、包从哪来、变砖与恢复**不在本文范围，见 `firmware-flashing.md`；本文直接引用它的章节（下称 `FF §N`），不重复。

**结论**：

- WQ 的安装是一条纯 BLE 的"设备拉取"流程：`C002` 查询 → `E1` → `E2` → `E3` → `E5` 循环 → `E6` → `E8` → `C003`（3.8.6 里明确标注为"重启指令"，随后 App 主动重连）。3.8.0 → 3.8.6 的帧字节不变，变的是外壳：前台任务、写入流控、失败原因、重连（第 2.6 节）。
- 包不是不透明的二进制：外层 18 字节头 + 116 字节载荷头 + 6 段 LZMA-alone 压缩镜像 + 4 字节 CRC32，24 个 WQ 包全部符合；设备按文件字节偏移把**压缩态的整个文件**拉过去，不是 App 解压后写入（第 5 节）。
- `FF §2.1` 的 `E2` 偏移缺口：设备给的偏移是文件字节偏移（设备固件证实：`E5` 把偏移 `bswap` 后减 18 当写入位置，剥掉外层头存载荷，第 13 节）；RoseLink 当字符下标用，只有偏移为 0 时正确。OpenRose 要按字节取。偏移是否恒为 0、长度多少，只能抓包定（第 7 节）。
- RoseLink 判定成功的依据只有 `E8` 回复状态 `00`，不在安装代码里读回版本；之后的版本由重连后的常规握手读出（推断，第 6 节）。
- 设备固件这一侧也还原了（第 13 节）：设备会校验帧头、外层头魔数 `07 6E 70 33`、剩余空间、每块 CRC32；**固件版本号是镜像里的常量 `0x7D`=125，E2 的版本比较只驱动"同镜像续传"、不拒绝任何版本**；设备侧支持断点续传；写 flash / 整包校验 / 解压由物奇 ROM 驱动完成，签名 / 防回滚 / 开机安装在不在包里的 SBL / ROM 里，无法判定。
- OpenRose 现有的 I/O 边界（`Link` 只带控制特征的一读一写、btleplug 写类型固定为"有响应优先"、没用 MTU、Android 只绑控制特征、Android 在场事件会因重启而结束会话）都不能直接承载安装，缺口清单见第 10 节。
- 3.8.7 的 OTA 代码与 3.8.6 相同（调用目标和字符串常量逐文件一致），本文按 3.8.6 得出的结论对 3.8.7 成立；3.8.7 新增的 EarFeel i7s 走 WQ，RS1 走杰理（第 8 节）。

证据状态沿用研究仓库：**实机**、**静态**（反汇编、反编译、离线解码包文件）、**推断**、**未知**。路径简写：

- `R/` = 研究仓库 `~/Projects/rose_reverse`；`A/` = `R/analysis/blutter/asm/roselink/`（RoseLink 3.8.0）；`A6/` = `R/analysis/3.8.6/blutter/asm/roselink/`（3.8.6）；`B/`、`B6/` = 同版本的 `…/asm/roselink_bluetooth/`（连接器包）。`A7/` = `R/analysis/3.8.7/blutter/asm/roselink/`（3.8.7），`B7/` 同理。
- `PK/` = 固件存档仓库 `~/Projects/rose-firmware-archive`；`JL/` = 杰理库 `com.jieli.jl_bt_ota`（`R/analysis/extracted/classes*.dex` 经 jadx 反编译，输出不入库，只引类名和方法名）。
- `FW/` = i5 固件 125 包按段解出的镜像（`FW/seg5` = 主程序，flash `0xE0000-0x146000`；`FW/seg4` = 音频 DSP；`FW/seg0` = 提示音），由 `PK/earfree-i5/zh/125-…` 按第 5.2 节逐段 LZMA-alone 解压得到，不入库；汇编地址以基址 `0x040E0000` 为准（第 13 节）。
- 汇编引用写 `文件#L行号` 加函数地址（`0x…`）；Blutter 输出里 `substring` 的**起点是原值，终点是 Smi（值×2）**：`A6/…/wq.dart#L1305-L1480` 里 `r2 = 49` 这样的奇数起点排除了"起点也被乘 2"的读法，字段位置据此换算，与 `R/docs/ota/wq.md` 一致。
- 文中 `H` = 去掉前 3 字节（`70 07 6E`）后的回复十六进制文本，`H[a:b]` 为字符区间；对应的帧字节下标（从第一个 `70` 起算）= 3 + a/2。

## 1. 对 `firmware-flashing.md` 的修正与补充

| `FF` 位置 | 原文 | 现在 | 状态 | 出处 |
|---|---|---|---|---|
| §2.1「重启」 | RoseLink 不发重启命令；`E8` 回 00 后只发 `C003`，不等应答；App 是否重连未知 | `C003`（`70076ec0030002000033`）在 3.8.6 的日志里叫"重启指令"，写失败也继续；发完后 `OtaReconnect.reconnect` 主动断开再重连。3.8.0 的 `wq.dart` 里没有任何重连，所以那一行只对 3.8.0 成立 | 静态 | `A6/modules/device_ota/plan/wq.dart#L2263-L2298`、`#L2373`；`A/modules/device_ota/plan/wq.dart`（无 `reconnect` 字样） |
| §2.1「超时」 | `C002` 失败最多重试 6 次，每次 2 s 后重新发现 OTA 服务 | 3.8.6 把这套换成 `BaseOta.ensureDeviceVersion` + `retryOtaPreparation`（3 次，第 2.1 节）；升级中的 1 s 计数（3 → 重发末片，>10 → 错误 03）不变 | 静态 | `A6/…/base_ota.dart#L2075-L2330`、`A6/…/wq.dart#L582-L768` |
| §4「载荷」 | 熵 ≈7.997，"压缩或加密" | 压缩：载荷头后是 6 段 LZMA-alone 流，逐段解开长度与表一致，没有加密 | 静态 | 第 5 节 |
| §4「载荷」 | 前 112 字节 zh / en 只有两个大小字段不同 | 这 112 字节是 16 字节头 + 6 条 16 字节表项；不同的两个字段是第 0 条（地址 `0x146000` 的镜像）的解压长度和压缩长度。另外第 1 段（224 字节布局表）、尾部 CRC 也随之不同 | 静态 | 第 5 节 |
| §5「WQ」 | 包里的 flash 地址表可能被设备用来拒绝不匹配的包：未知 | 固件的 `E2` 分派器只校验外层头魔数 `07 6E 70 33`，没看到按 `u32@8` 或地址表拒绝（第 13 节）；地址表随型号族不同（24 个包共 4 种，`u32@8` 随族变），但固件里没用它判型号。设备是否在别处（ROM / SBL）拒绝仍未知 | 推断（反向：分派器里未见拒绝） | 第 5.3、13 节 |
| §2.1「已知缺口」 | `E2` 偏移单位、`E1` 回复含义、状态位语义未验证 | 见第 7 节逐条结案 | — | 第 7 节 |
| `FF §3`「防回滚」 | 设备端 / 包内有没有防回滚，除杰理外没有证据 | i5 主程序镜像里**没有**：固件版本号是镜像常量 `0x7D`=125，`E2` 的版本比较只驱动"同镜像续传"、无任何版本拒绝分支，也无签名 / 哈希字符串（第 13 节）。开机安装侧的 SBL / ROM 不在包里，那一层仍未知 | 静态（主程序镜像）；SBL / ROM 未知 | 第 13 节 |

## 2. RoseLink 3.8.6 的安装生命周期（四种方案共用的外壳）

### 2.1 阶段

| # | 阶段 | 做什么 | 状态 | 出处 |
|---|---|---|---|---|
| 1 | 入口 | `openOtaPage` 先查是否已有该会话的准备任务（有则只记日志），解析 tx 合并目标，显示 loading，调 `DeviceOtaController.prepareOtaEntry`；失败弹 `ota-init-fail` toast | 静态 | `A6/modules/device_ota/controller/ota_entry.dart#L7`（0xd7b4e4）、`#L243-L287`、`#L384-L392` |
| 2 | 准入 | `prepareOtaEntry` 依次拒绝：已有升级任务在进行中；控制连接不是 `connected`；信息不完整或会话已切换；OTA 传输通道未就绪。全过才 `initOtaManager` 创建方案对象、`BaseOta.init`、拉取服务端元数据（`lang` 取 `zh`/`en`） | 静态 | `A6/…/ota_controller.dart#L5487`（0xbc479c）、`#L5628-L5634`、`#L5689-L5747`、`#L5950-L6029`、`#L6204-L6244` |
| 3 | 传输通道 | `ensureOtaTransportReady`：控制连接未就绪则失败；USB 型号直接复用控制通道；BLE 调 `ConnectManager.resetOtaServer`（重新发现服务、订阅 OTA 通知），**最多 3 次，每次 15 s 超时，次间隔 500 ms×次数** | 静态 | `A6/…/ota_transport.dart#L7`（0xbc5f0c）、`#L106-L166`、`#L318`、`#L417-L484`；`A6/…/ota_preparation.dart#L7`（0xbbeb58）、`#L218-L231`、`#L310`；超时常量 `A6/objs.txt` 的 `Duration@e9b3a1`（0xe4e1c0 µs） |
| 4 | 设备版本 | `ensureDeviceVersion`：`isDeviceVersionKnownFor` 为真且方案的一个虚判断为假时直接返回；否则先等"握手静默期"（见 2.3），再 `retryOtaPreparation`（**3 次，每次 20 s**），尝试体先 `await` 一个虚调用（**推断**为 `requestDeviceVersion`，WQ 的实现发 `C002`），再以 100 ms 轮询 `isDeviceVersionKnownFor`；超时抛 "Device version unavailable"。`BaseOta._init` 之后才进入 `idle` / `latest`。i5 的版本是否已被控制通道的 `0D01` 满足、因而 3.8.6 是否每次都发 `C002`：**未知** | 静态；虚调用与"是否每次发 `C002`"见左 | `A6/…/base_ota.dart#L2075-L2330`（`Duration@e9b691` = 20 s，`@e9b2a1` = 100 ms；虚调用在 0xbc5b68、0xbc5ba8）、`#L3051-L3257`；`A6/…/wq.dart#L876-L914` |
| 5 | 开始 | 用户点开始 → `WqOta.otaC0E1`：`canStartOta` → `acquireForegroundTask` → `compareOtaDataWithEncodeData`（仍恒 true）→ `getOtaContent` 下载 hex 文本 → 状态 `transferring` → 发 `E1` | 静态 | `A6/…/wq.dart#L113-L380`；`A6/…/ota_controller.dart#L7959-L7982` |
| 6 | 传输与收尾 | 第 4 节 | 静态 | 第 4 节 |
| 7 | 重启与重连 | `C003` → `OtaReconnect.reconnect` | 静态 | 第 6 节 |
| 8 | 释放 | 页面 `dispose`：释放前台任务、关 `WakelockPlus`、状态回 `resolvedStateFor` | 静态 | `A6/modules/device_ota/view/wq_ota_page.dart#L1877-L2110`、`A6/…/base_ota.dart#L147` |

`canStartOta` 只看四件事：没有进行中的会话、没有进行中的准备、设备版本已知、服务端信息已取得（`A6/…/base_ota.dart#L1792-L1860`）。**没有电量、入盒状态、TWS 状态的检查。**

### 2.2 状态与会话对象

- `OtaState` 九个值：`none`、`initing`、`preparing`、`idle`（可升级）、`latest`、`transferring`、`success`、`failed`、`canceled`（`A6/objs.txt#L41944-L42000`）。
- `OtaManager` 是单例，持有"当前方案对象 + 会话 id"；`attachSession` 遇到同一设备的进行中任务就复用，否则 `clear` 重建；`detachSession` 清理（`A6/…/ota_manager.dart#L26`、`#L78`、`#L478`）。会话 id 形如 `ota-<设备地址的十六进制片段，缺失时为 unknown>-…`，后面带时间戳（微秒的 radix 串）与方案类型（`A6/…/base_ota.dart#L1892-L2064`，各段顺序未逐条核对）。
- 控制连接在升级期间重建：`keepsTaskAcrossReconnect`（当前设备有进行中的任务）为真则日志"控制连接已恢复（OTA 任务继续）"，否则"控制连接重建，控制页 OTA 会话重新初始化"并 `outPage` → `enterPage`（`A6/…/ota_controller.dart#L48`、`#L127`、`#L8700-L8830`）。

### 2.3 前置条件（WQ / i5）

| 项 | RoseLink 做什么 | 状态 | 出处 |
|---|---|---|---|
| 电量阈值 | **没有预检**。只在 `E2` 被拒之后，把 `C002` 回复里读到的左右电量（`batteryMain` / `batterySubMain`）任一 <20 记为 `low-power:` 前缀，用于错误文案和失败上报 | 静态 | `A6/…/wq.dart#L3480-L3632`（比较在 #L3562、#L3576，操作数先经 `LoadInt32Instr` 解包，#L3558、#L3572，所以 20 是十进制原值）；`A6/…/ota_controller.dart#L2751-L2792` |
| 耳机在盒内 / 盒外 | OTA 面板入口**不检查**（i5 配置没有 `needCheckWwsMode`，`earfree_i5_device_config.dart` 中 0 次出现）；只有"发现新版本"提示被点开时，TWS 型号要求**双耳都已离仓**（`CommonUtil.checkWws`，否则 `showToastByWws`）。设备自己是否要求在盒内 / 盒外：**未知**（杰理库的 `E2` 码 5 要求在盒内，WQ 的回复码未知） | 静态；设备侧未知 | `A6/…/wq.dart#L4429-L4500`；`A6/lib/common_util.dart#L268-L506` |
| TWS 链路 | `C002` 回复里有 `twsFlag`、`earLeft`、`bothUpgrade` 三个字段，只写进日志，没有分支用到 | 静态 | `A6/…/wq.dart#L1817-L1872`（字段名字符串） |
| 连接类型 | OTA 与控制在同一条 BLE 连接上；`active()` 要求会话还在、当前设备与会话设备相同、连接状态为 `connected` | 静态 | `A6/…/ota_transport.dart#L497-L560` |
| 屏幕 / 页面 | 页面初始化成功后 `WakelockPlus.enable`，`dispose` 时 `disable`；页面存活标志 `field_2b`、升级进行标志 `field_3f` 同时为真，超时计数才继续 | 静态 | `A6/…/wq_ota_page.dart#L1814`、`#L2087`；`wq.md`「传输窗口」 |
| 前台任务 | `acquireForegroundTask` 以键 `ota:<会话>` 申请前台服务任务（通知文案 "Updating firmware"，类型 `connectedDevice`）；**App 必须可见时才能启动**（错误串 "Start the device task while the app is visible"，`background_start_not_allowed`）；申请失败 → `markFailed("foreground-task: …")` | 静态 | `A6/…/base_ota.dart#L364-L1130`；`A6/core/services/foreground/foreground_task_service.dart`（字符串 `foreground-task-ota`、`Updating firmware`） |
| 握手静默期 | `GlobalController.handshakeSilenceUntil` 按型号配置 `handshakeSilenceDuration`；i5 走 `BaseDeviceConfig` 默认，值为 **0**，只有 Auramic 为 3 s（`Duration@e9b331` = 0x2dc6c0 µs）。所以对 i5 没有额外等待 | 静态 | `A6/rose_bluetooth/config/base_device_config.dart#L2852`、`…/rs_common_v2/auramic_device_config.dart#L293`、`A6/lib/global_controller.dart#L2341-L2440`、`A6/objs.txt` |
| 服务端信息 | `compareOtaDataWithEncodeData` 在 3.8.6 仍恒返回 true | 静态 | `A6/…/ota_controller.dart#L7959-L7982`（0xbce0a4，函数体只有 `r0 = true`） |

### 2.4 升级期间对控制链路做了什么

- **队列作废，不是断线**：`ConnectManager` 订阅一个 OTA 状态量（`_ensureOtaStatusSubscription`），变化时 `_synchronizeOtaMode` 记下新值并调 `_invalidateQueuedCommands`：代次计数加一，销毁控制命令队列 `RQueueMamager`，清空 `CommandAckManager`，重置 `RsCommonV2FrameDecoder`，清观察者表和日志折叠计数。该状态量的名字在 Blutter 输出里没有还原，"OTA 进行中标志"是由函数名推断的。连接本身不断，OTA 写入走同一个串行化入口（`ConnectManager.writeOta` → `RQueueMamager.send` → `_serializeTransportWrite`）（`B6/connector/connect_manager.dart#L220-L443`、`#L5871-L5990`、`#L12509-L12766`）。**静态；"是名为 OTA 标志的量"为推断**。
- 没有找到"升级期间禁止控制写入"的闸门：`ConnectManager.write` / `writeForSession` 不读取 OTA 模式值（该字段 `field_83` 只在 `_synchronizeOtaMode` 里读写，`#L13-L220`、`#L234-L264`）。i5 是否会在升级中回应控制命令：**未知**。
- WQ 没有暂停设备端的功能：不发"退出同步""静音"一类帧（`wq.dart` 的常量表里只有 `C002 / E1 / E2 / E3 / E5 / E6 / E8 / C003` 八种帧，见第 4 节）。

### 2.5 目标、trace 与上报

- 目标 `DeviceOtaTarget`：`self`（tag 1）、`dongle`（2）、`rx`（3）、`tx1`、`tx2`、`txBoth`（都是 tag 4，序号 4/5/6）。**没有充电盒目标。** i5 只有 `self`（`A6/…/ota_target.dart#L8`、`A6/objs.txt#L41881-L41938`；与 `FF §2` 的 tag 1–4 一致）。
- `OtaTrace`：带级别（info / success ✔ / warn ⚠ / error ✖）和时间戳的**界面内事件日志**，由 `DeviceOtaController._appendOtaTrace` 收集，仅 `UserService.isAppDebug` 时启用；`_emit` 只写入控制器的列表，没有看到上传调用（`A6/…/ota_trace.dart#L16-L240`、`#L587-L642`）。
- 失败上报：`BaseOta.markFailed` 记一条 `[ota-failure] session=… plan=… reason=… status=… progress=…% device=…`，再调 `DeviceFailureReporter.otaFailed`，上报字段 `trigger=ota_failed`、`target`、`stage`（`entry` / `upgrade`）、`phase`、`device_type`、`plan`、`reason_code`、`device_status`、`low_power`、`failure_count`、`progress`、`session_id`、`device_version`、`latest_version`、`bt_address`（含设备蓝牙地址）。去向（接口、是否匿名）：**未读**（`A6/…/base_ota.dart#L1209-L1636`、`A6/logger/device_failure_reporter.dart#L2950-L3220`）。

### 2.6 WQ：3.8.0 → 3.8.6 的差别

| 项 | 3.8.0 | 3.8.6 | 状态 |
|---|---|---|---|
| 帧 | `C002 / E1 / E2 / E3 / E5 / E6 / E8 / C003` 固定帧与 E2、E5 构造 | 同一批十六进制常量，`E2`、`E5` 构造、1 s 计数（==3 重发末片，>10 失败）、217 字节切片逐字节不变 | 静态 |
| 准入 | 页面自己拼 | `canStartOta`、`prepareOtaEntry` 四道准入、前台任务、`resolvedStateFor` | 静态 |
| `C002` 重试 | 500 ms 检查，≤6 次，每次 2 s 后 `resetOtaServer` | 3 次 × 20 s（版本）+ 3 次 × 15 s（通道） | 静态 |
| 失败原因 | 数字码 | 命名原因 + 数字码：`firmware-start`、`firmware-type-mismatch`、`firmware-data-empty`、`block-rejected`（码 02）、`firmware-block`（码 01）、`command-timeout`（码 03）、`upgrade-rejected: …`（码 04）、`foreground-task: …` | 静态 |
| `E2` 被拒 | 直接码 04 | 先 `_upgradeRejectedReason`（电量标签） | 静态 |
| 成功后 | `C003`，不重连 | `C003`（日志"尝试重启"）→ `OtaReconnect.reconnect` | 静态 |
| BLE 写 | 按 `mtu-3` 切，`withoutResponse=true` | 每片查 `canSendWriteWithoutResponse`，遇 "must slow down" 或异常最多重发 6 次 | 静态 |

出处：`A6/…/wq.dart`（见各行行号）、`A6/…/ble_connector.dart` 对照 `B/connector/ble_connector.dart`。

## 3. WQ 传输层

| 项 | 内容 | 状态 | 出处 |
|---|---|---|---|
| GATT | 服务 `65786365-6c70-6f69-6e74-2e636f6d0000`，**一个特征 `…0001` 既写又收通知**（配置里读写 UUID 相同）。与控制服务 `011bf5da-…` 在同一条 BLE 连接上，不需要第二条连接 | 静态；服务枚举见实机 | `R/docs/ota/wq.md`「通道与 UUID」；`R/analysis/i5_hardware_validation.md#L12`（实机：OTA 服务出现在服务表里，**只枚举、没写过**） |
| 特征属性 | 写类型、CCCD 是通知还是指示：**未知**（没有记录过属性位）。RoseLink 的写路径全部走 `withoutResponse`，所以特征至少要有 Write Without Response | 推断 | 下一行 |
| 写类型 | `BluetoothCharacteristic.write(data, true)`（第 3 个参数为 `withoutResponse`）；3.8.0 日志里也固定打印 `withoutResponse=true`。写入前要求 OTA 读特征 `isNotifying`，否则先 `resetOtaServer`；GATT 恢复中（`send-skip-gatt-ota`）直接丢弃 | 静态 | `B6/connector/ble_connector.dart#L2942-L3189`（0xfcb49c）、`#L5719-L5722`（0xfcd908-0xfcd910）；`B/connector/ble_connector.dart#L3359-L3465` |
| 订阅 | `resetOtaServer`：确认控制通道就绪且设备仍连着 → 清 OTA 服务、特征引用与缓存 → `discoverServices` → 匹配 OTA 服务与读写特征 → 取消旧 `onValueReceived` 订阅，订新通知（`_setNotifyValueWithRetry` 打开通知）→ 标记 ready。通知经事件总线 `ble-callback-ota` 交给 `WqOta.process` | 静态 | `B6/…/ble_connector.dart#L165`、`#L358-L1049`；`A6/…/wq.dart#L928-L1042`；`R/docs/ota/wq.md`「通道与 UUID」 |
| MTU | 连接后 `requestMtu`（`flutter_blue_plus` 默认 512；OHOS 另有预延迟）；`_requestMtuForCurrentPlatform` 成功就用结果，失败用 `mtuNow` | 静态；默认值 512 来自库，**推断** | `B/connector/ble_connector.dart#L9321-L9500`；`B6/…#L10598` |
| 帧切片 | App 层把一个 E5 帧按 **217 字节**连续切片，用 `Timer.run` 排程，片间不等待回复 | 静态 | `A6/…/wq.dart#L2861-L3140`（434 字符常量在 #L3027-L3034）；`R/docs/ota/wq.md`「传输窗口」 |
| GATT 分片 | 3.8.0：一次写入超过 `mtu-3` 才切成 `mtu-3`；3.8.6：每片先查 `canSendWriteWithoutResponse`，为假且错误串含 "must slow down" 时按递增退避等待后重发同一片，累计 6 次失败即放弃（片失败时记 `ota-fragment-fail`）；连接断开则放弃重发 | 静态；具体退避毫秒数未解 | `B/…/ble_connector.dart#L3239-L3364`；`B6/…/ble_connector.dart#L5242-L5974` |
| 接收不拼包 | `process` 只对完整通知做 `substring`；`C002` 回复要求 `len(H) == 64`，即**单条通知 35 字节**，没有跨通知重组。所以 ATT MTU 必须 ≥ 38，否则 `C002` 回复永远对不上 | 静态；"MTU ≥ 38"为由此得出的**推断** | `A6/…/wq.dart#L1302`（`cmp w1, #0x80`） |
| 重复通知 | 与上一条内容相同且相隔 ≤20 ms 的通知被忽略；其余通知先把超时计数清零，再验证 | 静态 | `A6/…/wq.dart#L1138-L1189`（`cmp x3, #0x14`） |
| 控制流量 | 同一连接上控制命令不被协议禁止；RoseLink 只是作废队列（第 2.4 节）。i5 同时只接受一条 BLE 连接，所以安装必须复用那一条（`hardware-log.md`「控制连接独占」） | 静态 / 实机 | 第 2.4 节；`../hardware-log.md#L22` |

## 4. WQ 帧：逐帧布局与回复解析

统一帧：`70 07 6E | type(2) | len(2, BE) | payload(len) | 33`，主机 → 设备 `type = C0xx`，设备 → 主机 `00xx`。除 `E5` 的内层 CRC32 外没有校验字段（静态，`A6/…/wq.dart` 的全部发送常量）。前三字节与尾字节在设备端的含义、是否被校验：**未知**（`process` 收到时前三字节不看）。`E1/E2/E3/E6/E8` 载荷里那个单字节（`1D`、`1E`、`1F`、`C1`、`C1`）含义：**未知**，复现必须原样发。

回复的字节位置：下表"帧字节"列从第一个 `70` 起算，括号里是 `H` 字符区间。

| 步 | 主机 → 设备 | 设备 → 主机（被解析的字段） | 语义与处理 | 状态 | 出处（A6） |
|---|---|---|---|---|---|
| `C002` 查询 | `70076ec002000500ffffffff33`（载荷 `00 FF FF FF FF`） | `type=0002`，`len(H)=64`（35 字节）；字节 11–12 `versionMain`（`H[16:20]`）、13–14 `versionSubMain`（`H[20:24]`）、23 `batteryMain`（`H[40:42]`）、24 `batterySubMain`（`H[42:44]`）、27 的低半字节 `twsFlag`（`H[49:50]`）、30 `earLeft`（`H[54:56]`）、33 `bothUpgrade`（`H[60:62]`），全部按十六进制转整数 | 当前版本 = 两个版本字里**较小**的一个，转十进制字符串写入控制器；之后 `checkOtaNewVersion` 与服务端版本比较。**i5 固件 125 对应的字节应为 `00 7D`**（`int.tryParse` 后与服务端 `version=125` 比较），是推断。其余字节、各字段的取值含义：未知 | 静态（位置、顺序、名字）；取值未知 | `#L907`、`#L1291-L1480`、`#L1677-L1872` |
| `E1` 开始 | `70076ec0e100011d33` | `00e1`：整条 `H` 保存；字节 9–12（`H[12:20]`）= **偏移 o**（BE32），字节 13–14（`H[20:24]`）= **长度 n**（BE16） | 设备请求"文件里 `[o, o+n)` 这一段"。发送前置 `OtaState.transferring`、进行标志置真 | 静态 | `#L373`、`#L1902-L1920` |
| `E2` 头部数据 | `70076ec0e2` + `len = n+1`（BE16）+ `1E` + 文件数据 + `33` | `00e2`：字节 9（`H[12:14]`）**== `03`** 才继续；否则报"升级被拒"，错误码 04，附 `_upgradeRejectedReason` | **数据取法：RoseLink 取 `F[o : o+2n]`，`o` 没乘 2**（`F` 是整个文件的十六进制文本，含 18 字节外层头）。字节语义下应取 `bytes[o : o+n]`，两者仅 `o=0` 时相同（第 7 节） | 静态 | `#L3676-L3821`、`#L1928-L2027` |
| `E3` 开始块传输 | `70076ec0e300011f33` | `00e3`：按"块请求"解析 | — | 静态 | `#L3656`、`#L2034-L2053` |
| 块请求（`E3`/`E5` 的回复） | — | 字节 9（`H[12:14]`）**状态**，用**十进制** `int.parse`，必须为 0，否则错误码 02（`block-rejected`）；字节 10–13（`H[14:22]`）**偏移**（BE32，字节）；字节 14–15（`H[22:26]`）**数量**（BE16）。偏移 `00000000` = 传完，转 `E6` | 设备按自己的节奏拉取，顺序与块大小由设备决定；`count` 的上限、是否顺序：**未知** | 静态 | `#L2448-L2760` |
| `E5` 块数据 | `70076ec0e5` + `len = count+9`（BE16）+ `seq(1)` + `offset(4, 原样回显设备给的偏移)` + `数据` + `CRC32(数据)(4, BE)` + `33`；整帧按 217 字节切片写出 | `00e5`：App 先去掉 `H` 末尾一个字节再按块请求解析 | `seq` 从 1 起每块加 1、按 0xFF 回绕；CRC32 为 zlib 标准 CRC32（`A/lib/crc.dart#L107-L364`），**只覆盖数据**；数据限制到文件结尾。为什么先去掉末字节、`E5` 的回复比 `E3` 的多了什么：**未知** | 静态 | `#L2861-L3140`、`#L2061-L2085`；`R/docs/ota/wq.md`「E5」 |
| `E6` 完成传输 | `70076ec0e60001c133` | `00e6`：字节 9 **== `00`** → 记日志"升级完成 等待同步"，进度推到 100%，转 `E8` | 非 `00`：500 ms 后重发 `E6`，**没有次数上限**，只受 1 s 计数的"10 s 内无任何回复"约束，而每条回复都会把计数清零 | 静态 | `#L3460`、`#L2093-L2160` |
| `E8` 完成升级 | `70076ec0e80001c133` | `00e8`：字节 9 **== `00`** → 成功；否则 500 ms 后重发 | `E8` 对应第三方 WQ7033 SDK 的"获取双耳同步状态"（`OPCODE_OTA_GET_SYNC_STATE = 0xE8`，双耳都校验成功才算成功），是**推断**；设备侧"同步"需要多久：未知 | 静态；语义推断 | `#L2428`、`#L2165-L2394`；[WQ7033 OTA](https://blog.csdn.net/ccdehuiji/article/details/131578652) |
| `C003` 重启 | `70076ec0030002000033`（载荷 `00 00`） | 不等应答 | 3.8.6 日志"升级完毕 同步完毕 尝试重启"，写失败则记 "WQ 重启指令写入失败，继续尝试重连"；是否不发就不重启：**未知** | 静态 | `#L2263-L2298` |

**超时与重试**（`WqOta.increaseTimeOutCount`，`A6/…/wq.dart#L582-L768`）：每 1 s 计数加 1，**任何**通知（去重后）把它清零；计数 == 3 时重发保存的最后一次写入数据（`E5` 是末片）一次；计数 > 10 报"command-timeout"（码 03）。没有按偏移续传的逻辑：设备若重复请求同一偏移，App 就重发那一块。

**错误码（用户可见，`update-fail-restart` + `[Error Code] 0N`）**：01 `firmware-block`（解析块请求异常）、02 `block-rejected`（块请求状态非 0）、03 `command-timeout`、04 `E2` 回复非 `03`；`E1` 阶段的下载或内容问题走 `ota-data-fail`（`#L491-L568`）。**设备端自己的错误码表：未知**，WQ 的 `E2` 接受码 `03` 与杰理 RCSP 的 `E2` 码 3（版本相同，`JL/tool/RcspOTA.convertCmdE2Error`）数值相同、含义无关，不能套用。

**取消**：WQ 没有"取消 / 退出升级"帧；离开页面只释放本地资源（第 2.1 节第 8 行）。中断后设备端的状态与能否续传：**未知**。

## 5. 包 → 字节

### 5.1 文件如何变成发送的字节

RoseLink 把下载到的文本整个留在内存（`latestData`），所有偏移都按"整个文件十六进制文本"取，包括 18 字节外层头；设备请求的偏移因此是**文件字节偏移，从外层头的第一个字节算起**。解码只需 `bytes.fromhex`，文本里没有空白（`R/docs/ota/wq.md`「固件来源与完整性」；`FF §4`）。

### 5.2 包结构（24 个 WQ 包全部通过校验）

小端结构，`PK/earfree-i5/zh/125-1865605042582433794.bin` 为例（文件偏移含 18 字节外层头）：

| 文件偏移 | 内容 | 状态 |
|---|---|---|
| `0x00-0x11` | 外层头：`07 6E 70 33 10 01`、载荷长度 BE32（`0x88CE5` = 总长 − 18）、`00 00 00 00`、载荷 CRC32 BE32（`0x2390FCFD`） | 静态（`FF §4`） |
| `0x12-0x21` | 魔数 `0xABCD6543`、`1`、`u32@8`（i5 `0x1271`）、`0xFFFFFFFF` | 静态 |
| `0x22-0x81` | 6 条 16 字节表项 `(解压长度, 压缩长度, 区间起点或类型, 区间终点或 0)` | 静态 |
| `0x82-0x85` | 上面 96 字节的 CRC32（小端，zlib 标准） | 静态 |
| `0x86-0x19DAB` | 段 0：解压 114 764 B，起止 `0x146000-0x164000` | 静态 |
| `0x19DAB-0x19E1D` | 段 1：224 B 布局表，类型 2 | 静态 |
| `0x19E1D-0x1A1B5` | 段 2：1 781 B，类型 1，含 ASCII `WQ7033` | 静态 |
| `0x1A1B5-0x1A54D` | 段 3：1 781 B，类型 0，与段 2 同长、内容不同 | 静态 |
| `0x1A54D-0x50740` | 段 4：解压 325 912 B，起止 `0x8D000-0xE0000` | 静态 |
| `0x50740-0x88CF3` | 段 5：解压 413 540 B，起止 `0xE0000-0x146000` | 静态 |
| `0x88CF3-0x88CF7` | 段 0–5 压缩字节的 CRC32（小端） | 静态 |

- 每一段是独立的 LZMA-alone 流（`5D 00 80 00 00` 属性、8 字节解压长度、压缩数据），用标准 LZMA 解码得到的长度与表项一致，各段首尾相接，最后 4 字节是 CRC32。
- 三个大镜像的头 32 字节以魔数 `0xA4E49A17` 开头，紧跟镜像体长度（= 解压长度 − 0x20）；段 4 里有 `0xFECAFACE`。布局表（段 1）里记录了同样的"镜像体长度 / 区间大小"（例如 `0x4F8F8`/`0x53000`、`0x64F44`/`0x66000`、`0x1C02C`/`0x1E000`）。**静态**。
- zh 与 en 的差别只在段 0（`0x146000-0x164000` 的镜像）、段 1（布局表里的长度）、表项 0、两个 CRC；段 2–5 逐字节相同。i5 的"提示音语言 = 选另一个包再 OTA"（`A/rose_bluetooth/config/zt/earfree_i5_device_config.dart#L389`）因此只改这一个区间，**推断**为提示音资源。
- 24 个包（i5、i3、CERAMICS-X ×4 色、X-7034 ×3、EXPLORER ×2、CERAMICS-U；zh / en）的外层长度、外层 CRC、表项 CRC、各段解码长度、尾部 CRC 全部一致；地址表有 4 种：i5 `0x8D000-0x164000`；i3 `0x8A000-0x8E000` 与 `0xE3000-0x160000`；X `0x10000-0x274000`（含 `0xAC000-0xB0000` 小段）；7034、EXPLORER、U 共用 `0x10000-0x286000`；`u32@8` 取值 i3 `0x1269`、i5 `0x1271`、X `0x127D`、7034 与 EXPLORER `0x1275`、U `0x7F`，zh / en 相同。**静态**。

### 5.3 设备端安装

设备这一侧的 OTA 协议已由固件证实（第 13 节）；暂存区之后的开机安装（解压、写 FW 区、回退）在不在包里的 SBL / ROM 里，仍只能参照第三方 WQ7033 SDK 说明（升级文件经压缩，放进 **FOTA 区**，校验后重启，开机由 **SBL 解压复制到 FW 区**，失败可回退）[WQ7033 OTA](https://blog.csdn.net/ccdehuiji/article/details/131578652)。

| 结论 | 支撑 | 状态 |
|---|---|---|
| 设备把拉到的**压缩态载荷**（文件偏移 − 18、剥掉外层头）原样写进暂存区，不在传输时解压 | 第 13 节 `E5`：写入偏移 = `bswap(偏移) − 0x12`、按 512 步进、块 CRC32 只覆盖原始数据；包内是 LZMA 流 | 静态（固件） |
| `E2` 的"能否升级"看忙 / 空间 / TWS 对端，**不看版本** | 第 13 节 `E2`：码 1 忙、码 4 空间不足、码 `0x10`/`0x11` TWS 未就绪；版本比较只置续传标志 | 静态（固件） |
| 暂存区大于整包：布局表里有一条类型码 4 的区间，i5 为 `0x164000` 起 `0x8E000`（581 632 B ≥ 整包 560 375 B），i3 `0x160000` 起 `0x92000`，X `0x2B4000` 起 `0x13E000`，U `0x2C6000` 起 `0x12C000`，**四个型号族里都大于各自整包** | 段 1 的 5 字级记录 `(类型, 起点, ?, 已用, 大小)`；类型码含义是本文的读法；`E2` 里的空间检查用 `ota_free_space`（分区大小 − 0x1000），暂存区地址在固件里没有直接比对 | 推断 |
| 重启后由 SBL 把镜像解压写入各自的 `[起点, 终点)` 区间 | 表项地址与布局表里的"镜像体长度"一一对应；SBL 不在包里 | 推断 |
| 一个包给左右耳：包里没有左右之分；`E8` 状态来自 TWS 同步 | 第 13 节 `E8`：状态 = `ota_tws_sync_status`（对端耳机置位）；`C002` 的 TWS 位 | 静态（固件）+ 推断（转发机制） |
| 设备据型号字段拒绝不匹配的包 | `E2` 只校验外层头魔数 `07 6E 70 33`（第 13 节），`u32@8` / 地址表的跨型号拒绝在固件分派器里**没看到** | 推断（反向：未见拒绝） |
| 设备请求的 `E1` 区间偏移为 0 | 第 13 节 `E1` default 分支把偏移字段清 0；与杰理 `readUpgradeFileFlag` 同构，`n` 具体值仍需抓包 | 静态（偏移 0）+ 推断（n） |

## 6. 传完之后

| 问题 | 结论 | 状态 | 出处 |
|---|---|---|---|
| 设备自己重启吗 | **`C003` 子码 0 才重启**：设备收到后约 2 s 重启（`FUN_ram_040fc0a8(0x10,4,0,0,2000)`）；`E8` 只回同步状态、不安排重启，所以不发 `C003`、设备不自己重启（搜索边界：`ota_frame_dispatch`，第 13 节） | 静态（设备固件） | 第 13 节 C003 / E8 |
| App 何时重连 | `C003` 写完（或写失败）后：弹成功提示 → `OtaReconnect.reconnect`。流程：等 **2 s** → 当前设备若已换成别的设备则取消 → **主动 `ConnectManager.disconnect`** 并确认已断开（否则放弃重连）→ 最多 3 轮，轮前分别等 **5 s / 15 s / 30 s** → 每轮清 A2DP 自动连接抑制、排入连接生命周期、`waitForControlReady`（默认 **45 s** 超时）→ 任一轮成功即结束；全失败则 `_suppressA2dpAutoConnect` 并断开，日志"OTA 后重连失败"。最坏约 3 分钟 | 静态 | `A6/…/ota_reconnect.dart#L71-L1098`（`Duration@e9b2d1` = 2 s，列表 `[e9b401, e9b3a1, e9b441]` = 5 / 15 / 30 s，`B6/…/connect_manager.dart#L11103-L11127` 的 `Duration@e9b4c1` = 45 s） |
| 如何判定成功 | `E8` 回复状态 `00`。此时：拷贝当前 `EarObject`、把两个本地标志置假、移除"发现新版本"提示 `OTA_VERSION`、日志"升级完毕 同步完毕 尝试重启"、`OtaState.success`、弹 `update-success`。**没有任何一步校验新版本** | 静态 | `A6/…/wq.dart#L2200-L2394` |
| 何时读回版本 | 安装代码不读。重连后控制通道走常规握手，i5 的握手含 `0D01` 读固件（`../protocol.md` 4 节）；这是**推断**：新版本是否显示成功，靠的是这一次读取 | 静态 + 推断 | `../protocol.md` ZT 初始化表 |
| 用户看到什么 | 进度条（`_updateProcess` 按偏移推百分比，日志 `wq ota progress`）；`E6` 通过时 100%；成功提示；失败时对话框 "update-fail-restart" 加 `[Error Code] 0N`；升级期间有"Updating firmware"前台通知和屏幕常亮 | 静态 | `A6/…/wq.dart#L3155-L3330`、`#L2335-L2356` |
| 失败 / 取消 / 中断 | **App 侧**无续传：任一失败 → `markFailed` → `OtaState.failed` + 上报 + 弹窗，用户重走整个流程。但**设备侧有续传**：`E2` 记镜像标识、`E3` 若同镜像且已存进度则从保存偏移 `gp-0x15c` 续传（第 13 节），所以重连后重发同一个包设备不必从头收。中断后是否回退旧固件仍**未知**（在 SBL / ROM，`FF §5`） | App 静态；设备续传：静态（固件）；回退：未知 | `A6/…/base_ota.dart#L1209-L1636`；第 13 节 E3 |

## 7. `firmware-flashing.md` §2.1 缺口结案

| 缺口 | 结论 | 证据与理由 | 状态 |
|---|---|---|---|
| `E1` 回复里偏移 / 数量的含义 | 字节 9–12 = 偏移 o（BE32），字节 13–14 = 长度 n（BE16）；设备在说"请把文件 `[o, o+n)` 发给我" | `A6/…/wq.dart#L3697-L3717` 的取值位置；杰理库同构：`readUpgradeFileFlag` 得到 `FileOffset(offset, len)`，`upgradeStep02` 用 `OtaDataCache.readOtaData` 做 `System.arraycopy(file, offset, …, len)` 按**字节**取，`(0, 0)` 时只发 1 字节优先级（`JL/impl/BluetoothOTAManager.upgradeStep01/02`、`JL/thread/OtaDataCache.readOtaData`） | 静态 + 推断（同构） |
| `E2` 偏移单位与"没乘 2" | 偏移是字节，已由设备固件证实（第 13 节 E5：设备把文件偏移 `bswap` 后 **减 0x12** 作为写入位置，剥掉外层头存载荷，并按 512 步进）。RoseLink 把它当十六进制字符下标，所以**只有 o=0 时正确**。OpenRose 应按字节取并**断言 o 为 0 之外的情况先停下**，别照抄 RoseLink 的错位 | 设备侧：`FW/seg5` `ota_frame_dispatch` case 0xe5（第 13 节）；App 侧：`A6/…/wq.dart#L2564-L2583`（`lsl x3, x0, #1` 把偏移乘 2 再取文本）| 静态（设备 + App）；o 恒为 0 与 n 的数值仍未知 |
| 状态位语义（`C002` 回复） | 字段的构造已解（第 13 节：按请求位图拼 TLV，各字段来源见该表）；主版本是固件里的常量 `0x7D`=125，电量 / TWS 位读 ROM 全局。两个电量字节与各标志在"出盒 / 入盒"下的实际取值仍需抓包（H3） | `A6/…/wq.dart#L1677-L1872`；`FW/seg5`（第 13 节） | 静态；运行取值未知 |
| `E6` / `E8` 轮询 | 状态 `00` 才前进，否则每 500 ms 重发，没有次数上限；`E6` ↔ 杰理 `E6`（查询升级结果，0 = 成功，其余为各类错误），`E8` ↔ 双耳同步（杰理的 `0xE8` 是另一条命令"通知升级内容大小"，两家编号只有 `E1`–`E6` 同构，`E8` 不对应） | 第 4 节；`JL/impl/BluetoothOTAManager`（`queryUpdateResult` 回复 0 / 128 / 254 / 其他）、`JL/tool/RcspOTA.convertCmdE6Error` | 静态；非 `00` 的取值未知 |
| 错误码 | App 侧 01–04 已列（第 4 节）；设备侧 `E2`：1 忙 / 2 魔数不符 / 3 接受 / 4 空间不足 / `0x10`·`0x11` TWS 对端未就绪（第 13 节）；**无版本拒绝码** | `FW/seg5`（第 13 节） | 静态 |
| 超时 / 重试 | 第 2、4 节：准备 3 次、版本 3 次 × 20 s、升级中 1 s 计数、`E6`/`E8` 500 ms | — | 静态 |
| MTU | 通知需整条 35 字节；请求 512；写入按 `mtu-3`；实际协商值（Android / BlueZ / CoreBluetooth）：**未知** | 第 3 节 | 静态；实际值未知 |
| 前三字节 / 尾字节含义 | 设备**要校验**：`ota_frame_dispatch` 开头比较 `70 07 6E` 与尾字节 `0x33`，不符即丢（第 13 节）；三字节本身的语义仍只是固定帧头 | `FW/seg5`（第 13 节） | 静态 |
| 重启 / 重连 | 第 6 节 | — | 静态 |
| 中断恢复 | App 无续传；**设备端有续传**（`E3` 按"同镜像"标志 + 保存偏移 `gp-0x15c` 续传，第 13 节），重连后重发同一包不必从头 | 第 6、13 节 | 设备续传：静态 |

用真实包核对 `E2` 的错位（`PK/earfree-i5/zh/125-…`，静态）：设备若请求载荷头起点 `o = 0x12`（魔数 `43 65 CD AB`），按字节应发 `43 65 CD AB 01 00 00 00 71 12 …`；RoseLink 把 `0x12` 当字符下标，发出的是文件字节 9 起的 `E5 00 00 00 00 23 90 FC FD 43 65 CD AB …`，整体错 9 字节，长度不变，所以设备只会看到"内容不对"而不是"长度不对"。`n` 的候选边界（都是推测，不是证据）：18（外层头）、134 = `0x86`（外层头 + 载荷头，含表与表 CRC）、`0x19E1D`（布局表即段 1 的结束处）；真值只能抓包。

## 8. 3.8.7

**3.8.7 的 OTA 代码与 3.8.6 相同，第 2–7 节对 3.8.7 成立。** 静态。

- APK：官网链接要带令牌。令牌是 `service.roseselsa.com/api/download/time` 返回的服务器时间（毫秒）的 base64，下载源按响应头 `X-Client-Country` 选（`PK/roselink.py#L48-L57`）；不带令牌请求得到 HTTP 403 和 23 字节正文 `Hohohohoho Hello World`。2026-12-15 从 `dl-nb.roseselsa.com` 取得 51,276,945 字节，SHA-256 `9132aa46f1530934b58bbbd576054496ac86f1546a94a4e848389d81087e0f8b`，V2 签名证书 SHA-256 `fba937a0e228f0c0f23ee91d6afd42226827dc1a9b20f3c60fd8f23d4cc515e1`，与 `PK/roselink/releases.json` 一致；`aapt2 dump badging`：`cn.ikaile.ruoshui.client`，versionCode 5515，versionName 3.8.7。
- 反编译：Dart 3.11.4，Blutter 输出在 `R/analysis/3.8.7/blutter/`。
- 比较方法：`A6/modules/device_ota/` 与 `A7/` 的 22 个文件，去掉地址、池偏移、对象 id、类 id、寄存器号后逐行比较；有残差的文件再比较调用目标与字符串常量的多重集合。

| 文件 | 结果 |
|---|---|
| `controller/` 全部 9 个（`base_ota`、`ota_controller`、`ota_entry`、`ota_manager`、`ota_preparation`、`ota_reconnect`、`ota_target`、`ota_trace`、`ota_transport`） | 调用目标、字符串常量相同。`ota_controller` 归一化后仍有 1774 行残差，没有逐行读；调用与常量都不变，**推断**为指令重排与寄存器分配 |
| `plan/wq.dart`、`bes.dart`、`ab.dart`、`ab_v2.dart`、`ab_ota_plan.dart`、`jieli.dart` | 同上；`wq.dart` 只差栈检查常量（`r17 = -7068` → `-7000`），`jieli.dart` 有 68 行残差，性质同 `ota_controller` |
| `view/wq_ota_page.dart`、`bes_ota_page.dart`、`ab_ota_page.dart`、`jieli_ota_page.dart`、`widget/ota_panel.dart` | 同上，只差池偏移的取法 |
| `view/ab123a_ota_page.dart` | 唯一的实际改动：USB 接收器升级页把两个 `TextButton` 换成 `RButton` + `TButtonNormalStyle`，加了 `Container` / `Padding` / `Icon`，少两处 `.tr`。界面层，AB123A 不在本文范围 |
| `B7/connector/ble_connector.dart`、`connect_manager.dart` | 调用目标、字符串常量相同 |

3.8.7 新增型号的 OTA 路由（补 `FF §1` 的"未知"）。`DeviceOtaType` 实例：`ab=0`、`bes=2`、`wq=3`、`jieli=4`（`R/analysis/3.8.7/blutter/objs.txt#L38828-L38855`）。

| 型号 | `otaType` | 出处 |
|---|---|---|
| EarFeel i7s | `wq`，OTA 面板 `needCheckWwsMode=true` | `A7/rose_bluetooth/config/rs_common_v2/earfeel_i7s_device_config.dart#L26`（构造函数写入 `field_23`）、`#L957-L966` |
| RS1 | `jieli`，面板没有 `needCheckWwsMode` | `rs1_device_config.dart#L26`、`#L383-L392`；与存档里 RS1 包为 JL 格式一致（`FF §4`） |
| 对照：EarFeel i7 | `bes` | `earfeel_i7_device_config.dart#L29` |

i7s 和 i7 同属 RS Common V2 控制协议族，OTA 方案却不同（WQ 对 BES）。i7s 的 WQ 传输与 i5 不同，与 CERAMICS-U 相同（静态）：

| 项 | EarFeel i7s | EarFeel-i5（对照） | 出处 |
|---|---|---|---|
| OTA GATT 服务 / 写 / 读 | `7033` / `2001` / `2002`，在型号自己的 `customConfigEarObject` 里写入 `field_63/6b/77/7b` | `65786365-…0000` / `…0001` / `…0001`，经 `BaseDeviceConfig.normalBleOtaServiceConfig` 的第 2 个分支 | `A7/rose_bluetooth/config/rs_common_v2/earfeel_i7s_device_config.dart#L145-L151`；`zt/earfree_i5_device_config.dart#L165`；`base_device_config.dart#L1820-L1951` |
| SPP | `field_3b = "true"`，SPP UUID `0cf12d31-fac3-4553-bd80-d6832e7b3931` | `"false"`，无 SPP | 同上 `#L98-L151`；`earfree_i5_device_config.dart#L127-L177` |
| 路由 UUID（`field_37`） | `00007034-0000-1000-8000-00805f9b34fb`，与 CERAMICS-X、X-7034、EXPLORER、CERAMICS-U 相同 | 无 | 同上 |
| 芯片 | 配置里挂了 `WuQiOpusTestPage`（物奇） | — | `earfeel_i7s_device_config.dart#L1079-L1082` |

`normalBleOtaServiceConfig` 按某个枚举的序号分派：1 → `7033/2001/2002`，2 → `65786365-…`，≥3 → AB 的 `ff12/ff15/ff14`（`base_device_config.dart#L1820-L1951`）；这个枚举是哪一个没有追。存档里没有 i7s 的包，所以包格式、地址表是否与 CERAMICS-U 同类：**未知**。

## 9. 其他方案：安装生命周期与 WQ 不同的地方

共同点（3.8.6）：全部方案经 `BaseOta`：`canStartOta`、前台任务、`OtaReconnect.reconnect`、命名失败原因、页面唤醒锁（`A6/modules/device_ota/plan/*.dart`、`view/*_ota_page.dart` 中各有 1 次 `WakelockPlus::enable`）。BES 与 WQ 一样在 3.8.6 才有重连（`A/…/bes.dart` 无 `reconnect`，`A6/…/bes.dart#L5577` 调 `OtaReconnect.reconnect`）。

| 方案 | 与 WQ 的差别 | 状态 | 出处 |
|---|---|---|---|
| BES | 线协议、选耳、整包 CRC 见 `FF §2.2`；`checkWws` 在 `bes.dart#L8161` 的入口里拦截（与 WQ 的提示入口同一类）；3.8.6 新增重连 | 静态 | `A6/…/bes.dart#L5577`、`#L8161` |
| AB（`ab.dart`） | 开始前要求双耳出仓（`checkWws`，`ab.dart#L5997`、`#L11221`）；成功后重连在 3.8.0 已有 | 静态 | `A6/…/ab.dart` |
| AB V2（`AbOtaV2`） | **不是新线协议**：仍是 `CC AA 55 EE …` 帧与 `89/8A/8B/90/91/92`、`0x40/0x41`、`0xFF` 这套命令字（字符串 `GUID 校验…`、`0x41 一级重试`、`60s 内设备未上报升级完成（0xFF）`）；新增的是客户端恢复机制：`AbRecoveryBudget`、"全量重启"（先复位 OTA 服务）、"轻量重同步"、"N 次握手设备毫无响应，判定设备已失联"、固件缓存复用（不重复请求服务器）、`getOtaContentBytes`。**版本检查不终止升级**：`ab-ota: 检查固件版本 => 耳机: X -> Y (可升级: …)` 把 `hasNewVersionFor`（rx / tx1 / tx2 / dongle）的结果拼进日志，之后没有据此的中止分支（读到该日志之后的代码，未通读整个文件）；真正会终止的是设备侧的 GUID / KEY / 固件类型不匹配（`GUID-mismatch`、`KEY 不匹配`、`firmware-type-mismatch`）和 TWS 断开 | 静态；"没有中止分支"是读到日志段落后的结论，**推断** | `A6/modules/device_ota/plan/ab_v2.dart#L1505`、`#L6078`、`#L7330-L7700` |
| JL | 协议在闭源库里；单备份型号要先下发 loader，设备重启成只有 OTA 服务的 loader，App 按特殊广播回连；回连逻辑在 Dart 里有 31 处 `reconnect` 相关引用（3.8.0 为 20 处）；`checkWws` 在 `jieli.dart#L5436` 入口里 | 静态 | `A6/…/jieli.dart#L3899`、`#L5436`；`FF §2.4` |

## 10. 映射到 OpenRose：安装器的位置与缺口

**位置**：`Session` 是不做 I/O 的会话核心（`crates/rose-session/src/session.rs#L1-L10`），`engine.rs` 的任务独占 `Link`（写入器 + 通知流，`crates/rose-session/src/link.rs#L35-L49`）并在写入进行时继续处理通知与请求（`engine.rs#L107-L142`）。安装是另一个状态机（准备 → 查询 → 开始 → 设备拉取 → 校验 → 重启 → 重连），需要自己的 I/O 边界；它与控制会话不能同时持有同一条连接的写入（i5 只收一条 BLE 连接），所以安装期间控制会话要么关闭（`Request::Close`，`engine.rs#L154`），要么让出 `Link`。这是缺口，不是设计。

| # | 缺口 | 现状（file:line） | 状态 |
|---|---|---|---|
| G1 | **没有 OTA 通道的描述。** `Transport` 只有控制服务 / 写 / 通知三个 UUID 与写间隔；型号表里没有 OTA 方案、OTA 服务 UUID、`keyId` | `crates/rose-proto/src/codec.rs#L12-L19`；`families/zt/mod.rs#L204`（"ZT prompt language is only switched through OTA"，只有这一处提到 OTA） | 静态 |
| G2 | **平台层只绑定控制特征。** `control_characteristics` 只在控制服务里找一对特征；`subscribe` 只订阅一个特征；通知泵丢弃 `n.uuid != notify` 的通知 | `crates/rose-platform/src/btle.rs#L141-L149`、`#L186`、`#L349-L354` | 静态 |
| G3 | **写类型不适合安装。** `write_type`：特征有 `WRITE` 就用有响应，否则无响应；RoseLink 对 OTA 固定无响应并带流控。每次写入包一层 5 s 超时 | `btle.rs#L151-L166`、`#L266-L284`；`link.rs#L35-L40` | 静态 |
| G4 | **MTU 没被使用。** `rose-platform` 里没有任何 `mtu` 调用（只有 macOS SPP）；btleplug 0.13.5 的 `Peripheral::mtu()` 在 BlueZ / CoreBluetooth / WinRT 都有（`FF §6`）。`C002` 回复要求 MTU ≥ 38 | `grep mtu crates/rose-platform/src`：仅 `macos/classic.rs#L229-L486` | 静态 |
| G5 | **Android 只绑控制特征，且不上报 MTU。** `RoseBle` 连接后请求 512，`onMtuChanged` 只记日志并开始服务发现，协商值不保存、不上报 Rust；`onServicesDiscovered` 只取控制服务的写 / 通知特征并写 CCCD；写入一次一帧、等 `onWritten`；没有"可写"流控，也没有 OTA 特征 | `android/rose-host/src/main/java/io/github/dohex/openrose/android/RoseBle.java#L44`、`#L268`、`#L278-L290`、`#L295-L360`、`#L363-L377` | 静态 |
| G6 | **没有写队列与背压。** RoseLink 每帧 217 字节切片 + 每片 `canSendWriteWithoutResponse`；OpenRose 的 `FrameWriter` 是"一帧一个 future" | `link.rs#L40-L42` | 静态 |
| G7 | **控制会话与安装竞争同一条连接。** `Hub::connect_device` 开头就 `disconnect()` 已有连接，之后才连（`app/ext/openrose/src/hub.rs#L353-L361`）；`on_session_end` 把链路丢失当会话结束（`#L527-L541`）。安装期间需要一个"安装中"状态让这两处让路 | `hub.rs` | 静态 |
| G8 | **Android 在场事件会在重启时结束会话。** `RoseHost.deviceAppeared` 在音频链路出现时 `nativeConnect`；`deviceDisappeared` 与 LSPosed 的 `audioDropped` 在音频掉线时 `nativeDisconnect`。耳机重启会让音频先断后连，这条路径会杀掉安装会话又抢着重新连接 | `RoseHost.java#L331-L367`；`../architecture.md` 4.1「在场事件」、5「唤醒」 | 静态 |
| G9 | **流转要让出。** `HubAudio::release` 会 `hub.disconnect()`；节点只在自己处于流转时对 Claim 回 `Busy`（`rose-handoff/src/node.rs#L241`、`#L546`）；对远程命令按 `holding` 执行（`#L587-L603`，`app/ext/openrose/src/handoff.rs#L680-L746`）。安装期间别的主机 Claim 必须被拒绝，且持有者不能被"释放"（ADR 0010 的白名单本身不含安装，不需改） | 同左 | 静态 |
| G10 | **HyperOS 单一控制权不变。** Hook 不连耳机（`../architecture.md` 5、5.2），所以安装只会发生在 OpenRose 前台服务的那条连接上，没有第二个 App 抢连的问题；但伪装的小米耳机状态会随快照断开而被清空（`RoseHost` 在没连接时写空 `state`），安装期间系统卡片会显示断开 | `../architecture.md` 5.2 | 静态 |
| G11 | **后台与冻结。** RoseLink 安装期间持有前台任务 + 屏幕常亮，且要求 App 可见时启动。OpenRose 的 `RoseService` 在 `connecting` / `connected` 时运行（`RoseHost.java#L318-L323`），但 HyperOS 的 GreezeManager 冻结只含前台服务的进程（`../architecture.md` 9）：安装持续数分钟，被冻结时传输会停 | `RoseHost.java#L318-L323`；`../architecture.md` 9 | 静态；冻结影响**未知** |
| G12 | **Linux / BlueZ 服务缓存。** i5 在已有经典链路时首次 `Connect` 的 GATT 表可能为空，需要再 `Connect` 一次才出现 OTA 服务（`i5_hardware_validation.md`）；重启后 BlueZ 的缓存可能过期，重连要重新发现服务 | `R/analysis/i5_hardware_validation.md#L9-L16`；`../architecture.md` 4.2 | 实机（首次连接的服务表）；重启后的缓存：**未知** |
| G13 | **包的取得与校验。** 无存储、下载或解码；离线可做的预检：外层长度与 CRC32、表项 CRC32、各段 LZMA 解码长度、尾部 CRC32、魔数（第 5 节，全部不依赖设备）。服务端按次签发 24 h 链接（`FF §4`） | — | 静态 |
| G14 | **重启后的重连。** RoseLink 是"2 s → 主动断开 → 5/15/30 s 三轮，各 45 s 就绪等待"；OpenRose 的 `Platform::open` 没有这类退避，Hub 没有自动重连 | `hub.rs#L353-L408`；第 6 节 | 静态 |

## 11. 只能用实机回答的问题，与最小安全观察

对应并细化 `FF §8` 的 E1–E3，按风险从低到高。除 H6–H8 外都不会改动固件相关状态。

| # | 未知 | 最小安全观察 | 风险 |
|---|---|---|---|
| H1 | OTA 特征的属性（Write / Write Without Response / Notify / Indicate）、CCCD、协商 MTU（BlueZ、Android）、OTA 与控制通知是否同时可订阅 | 只读：连上后枚举 GATT，读属性位，记录 `Peripheral::mtu()`（Android 记 `onMtuChanged`）。不写任何特征 | 无 |
| H2 | OTA 通知订阅是否副作用地让耳机进入某种状态 | 订阅 OTA 特征（只写 CCCD），**不发任何 OTA 帧**，观察控制通道是否仍正常、耳机有无提示音 | 极低（RoseLink 每次打开升级页都这样做，之后用户可以直接退出） |
| H3 | `C002` 回复里电量两字节、`twsFlag` / `earLeft` / `bothUpgrade` 在"双耳出盒"与"入盒"下的**运行取值**，以及回复是否一条通知到齐（版本 `00 7D`=125 与各字段构造已由固件证实，第 13 节，不必实测） | 单独发 `70076ec002000500ffffffff33`，记录回复 | 极低：3.8.0 在 OTA 页初始化时就发 `C002`（`R/docs/ota/wq.md`「传输窗口」，查询发出 500 ms 后检查初始化），而 `E1` 要等用户点开始；3.8.6 里该调用在虚调用之后，是否在版本已知时仍发送：未知 |
| H4 | `E1` 回复的 `o`、`n`；`E2` 接受码；块请求的 `count`、顺序与总块数；`E6` / `E8` 的轮询次数与耗时；`C003` 之后的重启时长、广播恢复时间；重连后的 `0D01` 固件号；GATT 写类型（ATT Write Command 还是 Request）；通知是否被拆包 | 用 RoseLink 官方路径在手机上抓 HCI（btsnoop）：把 i5 从 zh 语言包切到 en（固件号都是 125），再切回；双耳出盒、电量充足。对应 `FF §8 E1`，本次只是明确要摘取的字段 | 低（官方流程） |
| H5 | 抓包与第 4 节编码逐字节一致 | 离线：把 OpenRose 的 `C002`–`C003` 编码器、`E5` 构造、CRC32 对着 H4 的抓包做单元测试，**不连设备**。对应 `FF §8 E2` | 无 |
| H6 | OpenRose 独立装完一次，且装完版本仍为 125、设置仍可读 | 同一个 zh 包刷回 zh。**前置：** H1–H5 全部通过；`o` 经 H4 确认；桌面端确认 `mtu() ≥ 38`；安装期间会话关闭、Android 在场事件与流转让路（G7–G9）。对应 `FF §8 E3` | 中：i5 是唯一测试机，失败后能否用 RoseLink 救回取决于设备还能不能被连上（推断）；设备有无回退机制：未知 |
| H7 | 中断、断连后能否续传已由固件证实（设备侧 `E3` 续传，第 13 节）；仍未知的是中断后设备会不会回退旧固件、暂存区的保留时长 | **没有安全的黑盒观察**：主动制造中断本身就是赌一次砖。只能从 H4 的抓包里看设备在 `E2` 被拒（低电量或在盒内）时的回复 | 高 |
| H8 | 已结案：不发 `C003` 设备不自行重启，`C003` 子码 0 约 2 s 后重启（第 13 节）。剩下只需在 H6 装完时顺带确认重启确实发生、以及重启到广播恢复的时长（喂给 G14 的重连退避） | 在 H6 的第二次实验里观察 `C003` 后的掉线与再出现时刻 | 中 |

## 12. 复核方法（不依赖设备）

- 包结构：按第 5.2 节的偏移读小端字段，对 6 段用 LZMA-alone（`lzma.FORMAT_ALONE`）逐段解码，核对长度；`CRC32(表项)` = 文件偏移 `0x82`，`CRC32(段 0–5 压缩字节)` = 尾 4 字节；三个镜像头前 4 字节为 `17 9A E4 A4`。
- RoseLink 侧：`A6/…/wq.dart` 的全部发送常量可用 `grep -o 'pp+0x[0-9a-f]*\] "[^"]*"'` 取出，只有第 4 节的八种帧；`substring` 起点 / 终点的读法见开头。
- 杰理库：`jadx --no-res` 反编译 `R/analysis/extracted/classes*.dex`，看 `impl/BluetoothOTAManager`（步骤 1–5）、`tool/RcspOTA`、`constant/Command`（`0xE1` 225 … `0xE7` 231 重启 … `0xE8` 232）。
- 设备固件（第 13 节）：从 `PK/earfree-i5/zh/125-…` 按第 5.2 节解出 6 段，主程序镜像（段 5，`0xE0000-0x146000`）是 RISC-V RV32（压缩指令），用 Ghidra 反汇编（基址 `0x040E0000`，见第 13 节）；段地址和日志模块号就是重核对象，重跑只需同样解包。

## 13. 设备固件里的 OTA 处理（i5 固件 125）

对 i5 固件 125 主程序镜像（`FW/seg5`）做了静态反汇编，回答设备这一侧怎么收包、怎么存、是否校验版本 / 签名。**只读了主程序镜像**：真正写 flash、校验、解压由物奇 WQ7033 的 ROM 驱动（`0x0200xxxx` 地址区）完成，不在固件包里；引导程序（SBL）也不在包里。

**加载**：段 5 是镜像体 `0x64F44` 字节，正好填 flash 区 `0xE0000-0x146000`；32 字节头 `+0x0C = 0x040E0020` = XIP 把 flash 映射到 `0x04000000` + 偏移 `0xE0000` + 头长 `0x20`。全部绝对指针落在 `0x0410xxxx-0x0414xxxx`（= 基址 + `0x20000..0x64000`），都在镜像范围内，基址 `0x040E0000` 据此确定。包成 ELF32 RV32 小端后用 Ghidra（2964 个函数）。字符串是 PC 相对引用（`auipc`/`addi`），不是绝对指针；格式化日志少，设备用的是按 ID 的日志器 `SUB_ram_02001c86(模块, 级别, 文件, 行, 参数数, …)`，**模块 `0xE0` = OTA**。段 4 是音频 DSP 镜像（`FECAFACE`、"dual mic dsp version"），段 0 是提示音资源（zh/en 只差这一段）。

**OTA 帧分派器**：`FUN_ram_040fd684`（`0x40fd684`）。校验 `*帧 == 0x6e0770`（即 `70 07 6E`）、长度 BE16、总长 = 长度 + 8、尾字节 `0x33`（否则 `halt_baddata`，确认第 4 节），再按操作码分派。

| 操作码 | 设备校验 / 动作 | 回复 | 出处（函数 @ 地址） |
|---|---|---|---|
| `02`（C002 查询） | 按请求位图逐项拼 TLV 回复，分配 34 字节缓冲（`SUB_ram_02005cec(0xe0,0x22)`），`FUN_ram_040fcf0a(2,…)` 发出 | 见下表 | `0x40fe2f8` 起 |
| `E1` | default 分支：把偏移类字段清 0，尾部填 `0x1200` | 8 字节，偏移 `0`、字段 `0x1200`（**推断**为块大小提示） | `0x40fdb60` default |
| `E2`（头部数据） | 依次：外层头魔数 `07 6E 70 33`（否则码 2）→ `ota_e2_busy`（`DAT_0200b6a1`，非 0 → 码 1）→ 剩余空间 `ota_free_space` 对比头里 BE32 大小（不足 → 码 4）→ TWS 模式下的对端就绪（`ota_flag_1818`、`FUN_ram_04105c64/5a`、`FUN_ram_04101d62`，失败 → 码 `0x10`/`0x11`）→ 记录两段区间（`gp-0x160`/`gp-0x164`）并与上次保存值比较，置"同镜像"标志 `gp-0x130`；成功码 **3** | 1 字节状态码 | `0x40fdc10` |
| `E3`（进入升级） | 分配两个 `0x211` 字节双缓冲（`SUB_ram_02005cec(0xe0,0x211)`）；**断点续传**：若 `gp-0x160`(总长) ≠ 0 且 `gp-0x130`(同镜像)=1 且保存的偏移 `gp-0x15c` 在 `(0, 总长)` 内 → 从 `gp-0x15c` 续传（`ota_resume_setup`）；否则偏移清 0 从头开始（`FUN_ram_040fd1ba`） | — | case 0xe3 |
| `E4`（设备侧复位，RoseLink 不发） | 清 `gp-0x164/0x160/0x15c/0x168`、`FUN_ram_040f4688(0)` | 码 3 | case 0xe4 |
| `E5`（块数据） | 块 = 载荷 `帧长-9` 字节，序号 @载荷首字节，文件偏移 BE32；先算 `crc32_calc(数据)` 比数据尾部 BE32（不符 → `FUN_ram_040fccd4` 不写、返回）；按序号去重（同序号只重发 ACK）；**写入偏移 = bswap(文件偏移) − `0x12`**（减 18，即剥掉外层头、存载荷），越界比总长（超出 → 码 5），`ota_flash_write` 入 ROM 队列，偏移步进 `0x200`（512） | 进度 / NACK | case 0xe5 |
| `E6`（完成传输 / 校验） | `gp-0x160`=0 → 码（无数据）；TWS / 低电量门（`gp-0x165`、`FUN_ram_0410182a`）；`ota_verify_image` 入 ROM 队列（cmd 3） | `FUN_ram_040fcf0a(0xe6,…,3)` | case 0xe6 |
| `E7`（RoseLink 不发） | `ota_flag_1818` 真 → 码 1；否则 `FUN_ram_040fc0a8(0x10,3,0,0,100)` | 码 3 | case 0xe7 |
| `E8`（完成升级 / 同步） | 状态 = TWS 模式下取 `ota_tws_sync_status`（`DAT_0200(gp-0x178)`，由对端耳机同步置位），否则 0 | 1 字节状态 | case 0xe8 |
| `03`（C003 重启） | 子码 @载荷首字节：**0 → TWS 下通知对端复位（`FUN_ram_040fcc78`）+ `FUN_ram_040fc0a8(0x10,4,0,0,2000)` 定时约 2 s 后重启**；1 → 只记日志、不重启 | 码 2 | `0x40fe2a0` |

**`C002` 回复字段来源（全部读 ROM/SRAM 全局，不读镜像头或段 2/3 配置块）**：

| 请求位 | 字段 | 来源 | 说明 |
|---|---|---|---|
| bit0 | 主版本 **`0x7D` = 125（硬编码常量）**、子版本 BE16 | 立即数 `0x7d`；`ota_subversion`=`DAT_0200de04` | 设备版本号是编译进镜像的字面量，不是从配置读；settles H3 的"`00 7D`" |
| bit1 | 标识 `07 6E 70 33` | 立即数 | 型号 / 工程标记 |
| bit2 | 两字节"电量 / 状态" | `DAT_0200b6a3`、`DAT_0200ddf9` | 第 4 节的两个电量字节 |
| bit3 | 两标志 | `ota_flag_1818`(`DAT_0200ddf0>3`)、`DAT_0200ddf1<2` | `twsFlag`/`earLeft` 一类 |
| bit4 | 一标志 | `DAT_0200ddf2==0` | `bothUpgrade` 一类 |
| bit5 | 常量 1 | — | — |

**`E2` 设备返回码**：1 = 忙 / 未就绪；2 = 外层头魔数不符；**3 = 接受**（对应第 4 节"回复 `03` 才继续"）；4 = 空间不足；`0x10`/`0x11` = TWS 对端未就绪。**没有基于版本的拒绝码**：E2 的版本比较只用于置"同镜像"续传标志，固件里也没有把"来者版本 < 当前"当错误的分支（搜索边界：`ota_frame_dispatch` 全函数 + 上述子函数）。

**完整性 / 签名**：段 5 里没有 `sha`/`ecc`/`rsa`/`sign`/`aes`/`md5`/`hmac`/`secp`/`ed25519` 任一字符串；传输期是每块 CRC32（`crc32_calc` @ `0x412c2f0`）+ 整包校验 `ota_verify_image`（下发 ROM 队列 cmd 3，算法在 ROM 里，未知）。**防回滚**：主程序镜像里没有。真正的写 flash / 校验 / 解压由 ROM 驱动在 OTA 任务里做：`ota_flash_write`/`ota_verify_image` 都只是把 `{cmd, 偏移, 长度, …}` 投进 OTA 任务邮箱（`FUN_ram_040fea20` → `SUB_ram_02008890`，邮箱由 `ota_resume_setup` 用 `SUB_ram_02008850(0x60,0x10,0xc)` 建、句柄 `gp-0x110`）。开机时怎么从暂存区解压安装、失败能否回退，取决于不在包里的 SBL / ROM，**无法从本镜像判定**。

**函数标签对照**（可读名是本文所起，Ghidra 默认显示 `FUN_ram_…` / `DAT_ram_…`；地址即镜像内绝对地址，基址 `0x040E0000`）：`ota_frame_dispatch`=`0x40fd684`，`ota_free_space`=`0x4131506`，`ota_flash_write`=`0x40feb96`，`ota_verify_image`=`0x40febe8`，`ota_tws_sync_status`=`0x40fccce`，`ota_subversion`=`0x4101d80`，`ota_e2_busy`=`0x410570e`，`ota_flag_1818`=`0x4101818`，`crc32_calc`=`0x412c2f0`，`ota_resume_setup`=`0x40fea4c`，存储后端 `FUN_ram_040fea20`；ROM 符号 `SUB_ram_02001c86`（日志）、`SUB_ram_02005cec`（分配）、`SUB_ram_02008850`/`02008890`（邮箱建 / 投递）都在 `0x0200xxxx` ROM 区。
