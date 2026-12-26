# 实机记录

实机测试与逆向得到的结论。每条写明日期、设备、固件和结果；协议线值见 `protocol.md`，由此得出的设计见 `architecture.md`。新的结论加到对应主题下，结论被推翻时改写原条目。

常用设备简称：

| 简称 | 设备 |
|---|---|
| i5 | ROSE EarFree / EarFeel i5，固件 125，经典 MAC `D1:02:03:04:14:87`，多点关 |
| 小米 14 | Xiaomi 14（houji，23127PN0CC），Android 17，HyperOS `OS4.0.0.27.XNCCNXM`，LSPosed v2.2.2 (7958)，Zygisk Next 1.5.0，KernelSU |
| Linux 主机 | CachyOS（`cachyos-x8664`），BlueZ 5.87（2026-11-30）/ 5.88（2026-12-02 起），PipeWire + WirePlumber |

## 协议

### ZT（i5）

- **2026-11-30 · Linux 主机 / i5**：13 条初始化查询 2.3 s 内完成，进入 `Loaded`，无未解码回包。降噪 → ANC、EQ → ROCK、游戏模式 → 开，回读一致，用户确认 ANC 生效；恢复为抗风、HIFI、游戏关，均 `confirmed`。设置后先回 10 字节写入应答，切换降噪后多一帧长度字段写错的空 `0602`（`protocol.md` 4 节）。
- **2026-11-30 · Linux 主机 / i5**：耳机出盒、手机断开后读到左 100%、右 100%、盒未上报，回包 `09ff00000101011100000164640000ffe4`。此前读不到是耳机未唤醒或被手机占用。
- **2026-12-01 · 小米 14 / i5**：读取与 Linux 一致；降噪 关闭 → 降噪（档位 5）两次均显示"设备已报告新值"，用户耳听确认。
- **2026-12-13 · 小米 14、Linux 主机 / i5 固件 125**：两只耳机在盒里充电时，从 ANC 切到 wind、normal 都是 `mismatch`：TX `08ee00000006820e00000001008d`（wind）后收到 `06 82` 写入应答，再查 `06 02` 回 `09ff00000106020e000100000020`（ANC），手机本地、电脑本地和远程控制三条路一样。取出耳机后用户在手机上切 wind、关闭均生效。
- **2026-12-13 · 用户实测 / EarFeel-i5 固件 125**：耳机入盒时 RoseLink 显示盒电量，取出后盒电量保持；当时 OpenRose 取出后显示"未提供"，已改为沿用缓存（`architecture.md` 3.3）。
- **控制连接独占**：i5 同时只接受一个 BLE 控制连接，被连上后不再广播。电脑上 i5 是 Trusted 的已配对设备时，耳机一出盒 BlueZ 就在广播窗口内自动连上 LE，手机的直连请求全部超时；断开电脑的 LE 后手机立即连通。手机的经典音频连接不妨碍 LE 控制连接（2026-12-01）。

### RS Common（SportFeel，固件 `0 1 2`，Android）

- **2026-12-07 · issue #17 原始日志**：RX 帧为 `DD SS LL TAG VALUE.. AA`，帧头 `DD`，`SS` 每帧递增，无校验。电量 `0c 50 64 00` = 左 80%、右 100%、盒 0（未回报）；`FA` 查询先回一帧 `01 FE`。
- **2026-12-09 · issue #18**：电量、固件、多点、游戏模式（`0e 01/00`）、空间音频（`33 01/00`）读写正常。触控开关发 `0e 02` 时耳机回 `0e 00`（游戏模式关），提示音量发 `5c 02` 后回查仍为 `2e 01`：7 个设置命令照抄了 Blutter 未还原的 Smi 常量，已改正（`protocol.md` 6 节）。每次查询或设置按键后回包序号缺一帧：按键记录约 21 字节超出默认 MTU，已改为连接后先协商 MTU。
- **2026-12-10 · issue #18 复测**（测试版构建自 `7570b9a`，CI run 48296583568）：报告者回复触控开关、手势显示、提示音量和查找设备全部正常；只有文字确认，没有新的原始日志。

### RS Common V2（BudsFeel MK2，固件 2.0.3，Android）

- **2026-12-25 · issue #56 原始日志**：SPP 连接（113 ms），初始化查询 `fa 0d 0c 09 2a 0e 32 2b 01 07 2f 2e 36` 先回 `dd 00 01 fe dc aa`（空 `FE` 受理确认帧），50 ms 后回完整数据帧：固件 `02 00 03`（`203`）、电量 `60 5c ff`（左 96%、右 92%、盒无效）、降噪 `09 = 01`、低音增强 `2a 05 02`（3 档）、触控额外多出 `05 00` / `15 00` 两个槽位、寻机 `2f = 00`（未响铃）、ANC 循环 `01 01 00 00`。
- **降噪写入与回查**：每条 TX 均先回 `dd SS 01 fe CS aa`，写 `09 02` / `09 01` 后耳机不主动推送 `09`。1 s 后回查 `fa 09` 仍返回切换前的值（先写 `09 02` → 回查得 `01`；再写 `09 01` → 回查得 `02`；再写 `09 01` → 回查得 `01`），用户称耳机实际切换生效、App UI 判 `mismatch`。
- **2026-12-26 · issue #56 补测日志**（同一型号，固件 `203`，Android SPP）：确认是降噪切换本身耗时超过 1 s，而非回读固定滞后一步——从普通（`02`）→ 通透（`03`）在 +1 s 回查即读回 `03`（`+30322ms` TX `09 03` → `+31324ms` `fa 09` → `+31433ms` RX `09 03`）；抗风（`04`）→ 普通（`02`）、通透（`03`）→ 降噪（`01`）、降噪（`01`）→ 抗风（`04`）在 +1 s 回查仍分别返回旧值 `04`、`03`、`01`，但无其他设置命令介入、9–15 s 后手动刷新即读回新值 `02`、`01`、`04`（`+21955ms`、`+55532ms`、`+72803ms`）。
- **`FA` 查询越界读校验字节**：`ff 04 02 fa 09 08 aa` 的校验字节恰好为 `08`（佩戴检测 ID），耳机回复 `dd 04 02 09 02 02 08 01 f9 aa`，顺带返回了 `08 = 01`；补测日志中 `ff 05 02 fa 09 09 aa` 返回了两次 `02 09 03`，`ff 09 02 fa 09 0d aa` 顺带返回了固件 `04 0d 02 00 03`。

### 其他族

F8、HeadFeel 没有实机数据；待确认项标在 `protocol.md` 各族的 [待验证] 中。

## Linux（BlueZ）

- **只连 LE**（2026-11-30）：`Device1.Connect` 会把经典音频链路一起连上，耳机每次播报"connected"，经典与 LE 互相干扰，订阅通知卡在 `In Progress`。改用 `Bearer.LE1` 后用户确认不再播报。
- **`ServicesResolved`**（2026-11-30）：`LE1.Connect` 在链路刚建立时就返回，有 GATT 缓存时特征立即可见，但 `ServicesResolved` 为 true 之前写入报 `Not connected`。连接后等待 `ServicesResolved`（最多 10 s）后，连续 5 次读取全部 `Loaded`。
- **RSSI**（2026-12-01）：BlueZ 停止扫描时清掉 `Device1.RSSI`；先读设备列表再停止扫描后可读到。
- **首次写入 `NotConnected`**（2026-12-03）：`ServicesResolved` 是整台设备的属性，本机持有经典链路时早为 true，GATT 尚未附着到新建 LE 链路，首次写入报错后走重绑需约 16 s。首次写入改为每 200 ms 重试、最多 3 s（`FIRST_WRITE_WAIT`）后，约 0.5 s 成功，桌面 claim 稳定在约 12 s（此前 7.8–26.4 s）。
- **BlueZ 5.88 自动回连 LE**（2026-12-03，未启用 `-E`）：先连经典再新建 LE、随后释放时，约 2 s 后 `Bearer.LE1` 被内核重新连上，且与「新建 LE / `AlreadyConnected`」交替出现。源码（`src/device.c`、`src/bearer.c`、`src/adapter.c`）：双模设备默认 `PREFER_LAST_USED`，新建 LE 触发 `device_set_auto_connect(TRUE)`（`MGMT_OP_ADD_DEVICE`）；`Bearer.LE1.Disconnect` 不清 `auto_connect`，只有 `Device1.Disconnect` 在 `Trusted=false` 时清除。同时规避两处 BlueZ 缺陷（`crates/rose-platform/src/linux/bearer.rs`）：
  1. `Bearer.LE1.Disconnect` 返回后约 14–18 ms 内核的 `MGMT_EV_CMD_COMPLETE` 才到达并再次进入 `device_bonding_complete`；此时 `Trusted=false` 且 LE 未配对，BlueZ 会把整台设备标为 `temporary`，180 s 后删除配对。现在断链全程保持 `Trusted=true`，双承载下线后等 250 ms（`AUTO_CONNECT_SETTLE`），再临时 `Trusted=false` → `Device1.Disconnect()` → 恢复。实机：`Trusted=false` 只持续 11 ms，防回连有效，静置超过 4 分钟配对未丢。
  2. `Device1.Disconnect` 打断在途的 `Bearer.LE1.Connect` 时泄漏 `device->le->connect`，之后 `LE1.Connect` 一律 `InProgress`。遇到 `InProgress` 且 `BREDR1` 已连接时回退 `Device1.Connect`，实机可脱困。
- **经典链路挂起 LE 连接**（2026-12-02）：本机持有经典链路时 `Bearer.LE1.Connect` 一直挂起，经典链路一断开就立即连上；`LE1.Disconnect` 和 `Device1.Disconnect` 都取消不了它。耳机的经典和 LE 都在手机上时，`LE1.Connect` 挂到 D-Bus 超时（2026-12-03）。
- **默认输出**（2026-12-02）：用户手动选过默认输出时（`default.configured.audio.sink` 为内置声卡），WirePlumber 不会切到新出现的蓝牙输出，连上 6 s 后仍从扬声器出声；`wpctl set-default` 后正常。
- **音频链路**：2026-12-02，`audio connect` 0.41–0.57 s 连上，加切换输出共 0.91 s；`audio release` 0.73–0.74 s，浏览器从 `Playing` 变为 `Paused`，用户确认无外放。2026-12-03 回归：connect 775 ms，release 752 ms；TUI 运行时外部 `BREDR1.Connect` / `bluetoothctl disconnect` 都使流转卡片实时更新。
- **托盘**：Noctalia StatusNotifier 可用。

## Android 与 HyperOS（小米 14）

### 打包与启动

- **2026-12-01 · `nsh package` spike**：Java aar 经 `android.libraries` 合并进清单，`META-INF/xposed/*` 在 APK 根目录；进程冷启动、没有 Activity 时，前台服务 8–15 ms 拉起 Rust 核心，Rust 回调 Java 更新通知每次 13–25 ms；主界面和面板 Activity 与服务同进程，读到同一份状态；LSPosed 模块在 `com.xiaomi.bluetooth`、`com.milink.service`、`com.milink.runtime` 中加载。
- **快捷面板冷启动**（2026-12-01）：spike 中 `am start -W` 5 次 TotalTime 96–160 ms（WARM）。正式面板从通知点开，窗口首帧 49–58 ms（5 次 `Displayed`）；录屏逐帧看，约 123 ms 画出标题和"加载完成"，约 365 ms 上滑动画结束。通知只在前台服务运行时存在，所以不存在"进程不在时点通知"的冷启动。
- **面板背景模糊**（2026-12-05）：`supports_background_blur=1`，窗口级模糊正常显示，并随 Sheet 淡入淡出。
- **NSH 工具链**：首次 `nsh check` / `nsh test` 各需约 2 分钟编译，之后 0.1–0.5 s；debug APK 149 MB（`libnsh.so` 每 ABI 36–59 MB）。

### 前台服务、通知与在场事件（2026-12-01）

| 验收项 | 结果 |
|---|---|
| 连接后 2 s 内出现通知 | 点连接后 0.11–0.12 s 出现"连接中"通知，`isForeground=true`、类型 `0x10` |
| 电量到达后原地更新 | 同一通知 ID 更新为"左 / 右电量 · 降噪模式"，电量变化也原地更新 |
| 面板切换降噪 | 面板显示"设备已报告新值"，用户耳听确认，通知 0.12 s 后同步 |
| 杀进程后重连仍弹通知 | 关联后，`am kill` 和 `am force-stop` 后耳机出盒，系统以 `bound-service RoseCompanionService` 拉起进程，0.1–0.17 s 后通知，1.5 s 内电量到达 |
| 关掉界面后会话继续 | 退到桌面后会话保持；再打开 App 直接是设备主页；手动断开后服务停止、通知消失 |

- **两路在场回调**：HyperOS 4 对同一次连接同时调用旧的 `onDeviceAppeared` / `onDeviceDisappeared` 和新的 `onDevicePresenceEvent`。耳机一直戴着时系统又发过一次"出现"（17:36:16），服务据此重连，撤销了用户的手动断开，所以按地址去重。只处理新回调的版本曾有一轮事件已投递却没有连接，原因未查明。
- **Android 16+ 的 BLE 出现事件**（2026-12-03）：API 36+ 在耳机发出 BLE 广播时（`EVENT_BLE_APPEARED`）也调用旧回调，手机在耳机空闲瞬间抢走 LE 控制连接；API 36+ 改为只处理 `onDevicePresenceEvent` 后不再抢连。
- **入盒后伴随服务绑定**：系统有时 30 s 以上不释放绑定，此时 `am kill` 杀不掉进程。
- **通知限流与重要性**：`IMPORTANCE_MIN` 的通知在 HyperOS 4 上完整显示；每秒超过约 5 条时 `NotificationService … Shedding` 丢弃，握手期间第一版连接通知因此 8 s 后才出现。
- **断开提示**：入盒时 LE 20:55:06.97 断开，音频 0.37 s 后断开，3 s 后判定"随音频一起断"，不提示；有关联时系统"离开"事件比音频断开早 0.12 s。
- **通知语言**：系统语言英文时，中文 `左 97% · 右 97% · 风噪`、渠道"耳机连接"；切到英文 `L 97% · R 97% · Wind`、"Headphone connection"；切回中文恢复。

### 省电冻结

- **2026-12-01**：只有前台服务的进程启动 3 s 后被 SmartPower 判为 idle，GreezeManager 冻结整个 uid，Rust 线程停住，通知不再更新。
- "省电策略：无限制"即 deviceidle 用户白名单（`dumpsys deviceidle whitelist` 出现 `user,<包名>`）；伴随设备关联不会加入白名单。`ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS` 在 HyperOS 上由安全中心 `PowerDetailActivity` 接管，直接打开本 App 的省电策略页。
- 设为无限制后，连着 i5 回到桌面 20 s：GreezeManager `triggerQuickFreezeMode … reason = quit` 之后 `updateFreezeOp … NO_RESTRICT_APP`，没有冻结，前台服务仍在。

### LSPosed 模块

- **唤醒 Hook**（2026-12-01）：临时禁用 `RoseCompanionService`、杀进程、耳机入盒再出盒：`Start proc … for broadcast RoseWakeReceiver caller=com.android.bluetooth`，0.11 s 后通知，3 s 后电量到达，没有前台服务启动被拒。与伴随设备同时存在时，两路"出现"都到达（companion 一次，Hook 在 A2DP 和 HFP 各一次），按地址去重。每次进程启动都收到 LSPosed 递交的服务 binder，`modules_config.db` 出现 `wake / addresses`。
- **音频链路 Hook**（2026-12-02）：用 root 发同样的广播（root 能过权限检查）：连接 `result=0`，约 1.36 s 后 A2DP 连上且为 `ACTIVE`；断开 `result=0`，约 0.12 s 内 HFP 和 A2DP 都断开；未发布的地址返回 `-2`；shell uid 发送时 Hook 无记录、耳机未被连上。2026-12-03：系统设置里断开 / 重连 i5 分别产生 `AUDIO_DROPPED` / `AUDIO_CONNECTED`。
- **覆盖安装**：覆盖安装后，LSPosed 要过一会儿才发"模块更新完成"通知，之前重启的进程不加载模块。不支持热重载的版本（2026-12-03）覆盖安装后 Hook 失效，重启蓝牙三次无效，重启手机后恢复。
- **热重载**（2026-12-06）：`autoHotReload=true` 后再覆盖安装，约 25 s 后各进程打出 `hooks of … reloaded`，进程号不变；蓝牙进程打出 `audio link control installed on the running service`，SystemUI 在保留的插件类加载器上重新打出 `focus notifications pass`。
- **重启作用域**（2026-12-06）：以 root 运行脚本，4 个包的 8 个进程全部结束，蓝牙、小米蓝牙、SystemUI 和 milink 被系统立即拉起，Hook 全部装上。按 PID 核对：`com.android.bluetooth` 23281 → 29465、`com.android.systemui` 23233 → 29429、`com.xiaomi.bluetooth` 18766 → 28361 为"已重启"；`com.milink.service` 结束 27887 和 `:ui` 23245 后 2 s 内无新进程，为"已结束"。KernelSU 撤销授权后启动 `su` 直接失败、没有授权窗。
  - 这台手机上 `ps -o STIME` 不计休眠时间，判断进程是否新起要看 PID 或 Hook 安装日志。
  - `adb shell su -c <脚本>` 测试时整段脚本要加引号，否则管道后半段以 shell 用户运行。

### 超级岛（2026-12-01，`notification_focus_protocol=3`）

| 项 | 结果 |
|---|---|
| 权限 Hook | SystemUI 重启后 `plugin watch installed`、`focus notifications pass for io.github.dohex.openrose`；插件日志里岛的 `tickerData` 就是发出的 JSON |
| 大岛 | 耳机出盒先浮出展开态，然后是大岛「🎧 左 90%　右 92%」，电量变化原地更新；60 s 后按 `islandTimeout` 消失 |
| 与音乐岛并存 | 网易云播放中连上：OpenRose 为大岛，音乐被收成小岛 |
| 切换降噪 | 缺 `type` 时按钮不可见；改成文字按钮后点击，模式从「风噪」切到「降噪关闭」，大岛和通知同步 |
| 连接提示设置 | 选「5 分钟」后 `islandTimeout` 立即变为 300；关掉后换到 `connection_quiet`、去掉 `miui.focus.param`，入盒再取出无弹出、无岛；再打开恢复 |

未观察到：OpenRose 自己的小岛（没有构造出更高优先级的岛）；未装模块时的降级和 Live Update 路线。

### 小米耳机伪装（2026-12-02）

| 项 | 结果 |
|---|---|
| Hook 装入 | `com.xiaomi.bluetooth` 和 milink 各进程（`com.milink.service`、`:core`、`:audio`、`:provider`、`com.milink.runtime`）均打出 disguise installed |
| 发布 | `modules_config.db` 出现 `disguise / device_id`、`addresses`、`state` |
| 设置·耳机页 | 打开小米原生耳机页，电量与 App 一致；页内切降噪 / 关闭 / 通透，耳机切换 |
| 设置页实时更新 | 推送少一个字段（15 个）时设置页丢弃；改为 16 字段后未在设置页复测 |
| 融合设备中心卡片 | 电量一致；卡片里切换模式耳机跟着切；卡片开着时从通知切换，卡片即时更新 |
| 控制连接 | 整段日志里没有对 i5 的 `registerMMAService`、`connectGatt`、`connectSppDevice` 等 MMA 连接 |
| 指令延迟 | 广播走后台队列时约 0.5 s；加 `FLAG_RECEIVER_FOREGROUND` 后约 1 ms |

- **小米手环**（2026-12-03，Xiaomi Smart Band 9）：命令路径为手环 → `com.mi.health:device` → milink `:core` `HeadsetLocalServiceImpl.updateHeadsetMode` → `setAncStateBlock` Hook → App；状态路径为 milink `AncBatteryController` 模型经 `DiscoveryHost` 推送的 `HeadsetInfo`，即 Hook 经 `onReportAncState` 喂入的数据，无需另外的出口。13:29–13:38 手环不更新：App 每次切换都"已写入，设备没有回报"，没有发布新 `state`；13:38 起恢复。会话为何一段时间收不到 i5 的上报未查明，当时没有协议日志。另有一个 `:core` 进程在 `connectMma` 后一直没有电量和模式，重启该进程后正常。

## 流转

### 蓝牙基线（2026-12-02，Linux 主机 ↔ 小米 14，i5，两端已配对）

| 项 | 结果 |
|---|---|
| 手机持有音频时电脑 `Device1.Connect` | 失败：`br-connection-busy`，`Unable to get Hands-Free Voice gateway SDP record: Host is down`；手机连接不受影响 |
| 手机在设置里断开后 | 40 s 内 i5 不回连任何一端 |
| 电脑从空闲连接 | 0.80 s 返回，PipeWire 出现 `bluez_card.D1_02_03_04_14_87` |
| 电脑 `Device1.Disconnect` 后 | 0.72 s 返回，30 s 内不回连 |
| 手机从空闲连接 | HFP 1.01 s、A2DP 1.34 s |

一次切换在蓝牙上的耗时下限约为 A 断开 0.7 s 加 B 连接 0.8–1.3 s。

### 双端互切（2026-12-02，组协议 v1）

- **Android BR/EDR ACL 滞留**：只调 `disconnectAllEnabledProfiles` 后，i5 与系统 `GattService` 的 GATT-over-BR/EDR L2CAP 通道仍拉住 ACL，Linux 连接报 `br-connection-page-timeout`。断开 profile 后再断开 BR/EDR ACL（`AdapterService.disconnectAllAcl`），收到 `AUDIO_NONE` 后等 250 ms，解决。
- **iroh 连接复用**：出站连接没有接受对端反向打开的双向流，Linux 切回 Android 5 s 超时；出站连接同样服务双向流后解决。
- **Linux 释放后的 LE 抢连**：手机 claim 后连续 `PAGE_TIMEOUT`、Linux 连回。原因是 Linux 挂起的 LE 连接在经典链路断开后立刻连上 i5（"放手后约 0.45 s LE 又连上"）。`release` 等被取代的控制连接连上并断开（最多 5 s）后再回 `Released`（`2303305`）：手机作为 A 放手从约 2.5 s 降到 0.27–0.30 s，Linux 作为 A 为 0.7–1.2 s。无上限等待时超过 12 s 释放时限，只有 6/10。
- **20 次统计**（每次间隔 3 s，电脑轮询两端蓝牙状态计时，用手机 logcat 复核）：

| 网络 | 代码 | Linux → Android | Android → Linux（蓝牙连上 / PipeWire 就绪） |
|---|---|---|---|
| 跨子网（手机校园 Wi‑Fi，电脑在 ImmortalWrt 后） | `ea33bc5` | 10/10，平均 4.99 s（3.13–6.29） | 10/10，平均 2.22 s（1.60–3.20）/ 2.60 s |
| 同一局域网 | `ea33bc5` | 8/10，平均 4.02 s | 8/8，平均 3.02 s / 3.29 s |
| 同一局域网 | `2303305` | 10/10，平均 3.56 s（2.56–4.84） | 10/10，平均 1.90 s（1.52–3.20）/ 2.26 s |
| 跨网络（手机 5G 运营商内网） | `2303305` | 10/10，平均 3.23 s（2.90–3.83） | 10/10，平均 1.94 s（1.52–2.59）/ 2.30 s |

  跨网络时从 claim 到 `Releasing` 0.37–0.61 s，与局域网相近，耗时主要在蓝牙。iroh 走直连还是中继，日志里看不出；手机当时开着代理 VPN。
- **网络切换**（`a95e7a4`）：手机 5G 切回 Wi‑Fi 后，同一进程解析不了 `dns.iroh.link`，claim 3 次全失败；只重绑 socket 时，第一次 claim 仍走旧 QUIC 路径丢失回复。改为网络变化时调用 `Endpoint::network_change()` 并关闭缓存连接后，同一进程在 Wi‑Fi / 5G 间往返共 20/20，换网后的第一次 claim 都成功。
- **Android → Linux 变慢**（未查明）：修复验证时为 4.0–5.6 s，Linux `BREDR1.Connected` 在 claim 后约 3.9 s 才为 true；怀疑与耳机电量低（左 22%、右 18%）有关，未验证。
- **结果通知**：互切 6 次，两端每次都弹出结果通知（手机 8 s 后消失，Linux `org.freedesktop.Notifications.Notify` 6 次）。Linux 通知的应用名为 `nsh`。
- **扫码配对**：小米 14 应用内扫描电脑屏幕二维码配对成功。

### 组协议 v2 回归（2026-12-03）

- 桌面 TUI 复制配对码，手机用 `openrose-pair:` VIEW intent 打开，自动配对成功；设置页显示「在线 · 正在用 EarFeel-i5」，设备页显示「在 Xiaomi 14 上」。`handoff.json` 从 v1 迁移时保留密钥。
- Linux ← 手机：手机 309 ms 释放（暂停 1 ms、控制连接断开 6 ms、音频断开 309 ms）。手机 ← Linux：Linux 3033 ms 释放完成，手机 1692 ms 连上音频。
- 合入 BlueZ 修复后两轮完整双向流转均到「加载完成」：手机 → Linux 5.83 s / 9.40 s，Linux → 手机 10.41 s / 15.50 s；Linux 释放后 10 s 内无 LE 自动回连，`Trusted`、`Paired` 保持。
- macOS（Intel MacBook Pro，见下）、小米 14、Linux 主机三端入组同步并流转通过。

### 本地网络权限（2026-12-13，小米 14 ↔ Linux 主机，同一 Wi‑Fi）

- OpenRose `targetSdk=37`、未声明 `ACCESS_LOCAL_NETWORK` 时，手机扫码配对后 iroh 反复向电脑 `192.168.1.101` 发 QUIC Initial，电脑端 iroh debug 日志里没有任何来自 `192.168.1.100` 的包；同一时刻 `adb shell`（`com.android.shell` 持有该权限）用 `nc` 双向收发 UDP 都正常。电脑上的 ufw 拦入站 UDP、ShellCrash（TProxy，`192.168.0.0/16` 直连）把 n0 中继和 `dns.iroh.link` 接进代理（`tls handshake eof`），中继这条路两端都没连上，所以只剩局域网直连。
- 只在 manifest 里声明后安装，`BLUETOOTH_CONNECT` 已授予，`ACCESS_LOCAL_NETWORK` 仍未授予；`nearby_devices_permission()` 申请后为 `granted=true`。之后配对一次成功：电脑收到 `192.168.1.100` 的直连，`pair/2` 以 `paired` 关闭，`handoff/2` 同步对话建立。

### 远程控制与缺失链路密钥（2026-12-13，小米 14 ↔ Linux 主机，i5，BlueZ 5.88）

- **远程控制**：电脑在远程设备页把降噪切到 ANC、EQ 切到 Rock，手机收到 `RemoteCommand` 后分别 105 ms、1.1 s 回 `Confirmed`，手机界面同步。持有方的控制会话没连上时（手机重装 APK 后，A2DP 一直连着，没有新的在场事件），电脑只显示「在 Xiaomi 14 上」，没有远程控制入口；手机点开耳机连上会话后入口出现。
- **i5 丢了电脑的链路密钥**：`Device1.Connect` 报 `br-connection-key-missing`，而 `Bearer.BREDR1.Connect` 0.59 s 返回成功，之后 `BREDR1.Connected` 一直为 false，HFP `ext_connect` 报 `Permission denied (13)`。电脑据此回 `Done`，手机已释放（280 ms）不再回连，耳机两端都没有音频。删除旧记录、耳机进配对模式、用注册了 `NoInputNoOutput` 代理的 `bluetoothctl` 重新配对后恢复；耳机进配对模式会断开手机。
- 重新配对后：手机 → 电脑 1.39 s（手机释放 277 ms），电脑 → 手机 3.52 s（电脑释放 2455 ms，手机连上 1062 ms）。

### 扫码页转屏（2026-12-14，小米 14）

- 窗口设 `rotationAnimation = ROTATION_ANIMATION_SEAMLESS`（`dumpsys window` 显示 `rotAnim=SEAMLESS`）后转到 90°，录屏里 HyperOS 仍播放自己的旋转缩放动画；隐藏状态栏和导航栏、全屏后结果相同。在 Activity 的 manifest 上写 `android:rotationAnimation="seamless"`，窗口的 LayoutParams 里不会带上这个值。
- 系统相机 `com.android.camera`（targetSdk 36）：`requestedOrientation=SCREEN_ORIENTATION_PORTRAIT`，内屏为 `SCREEN_ORIENTATION_SENSOR`；相机开着时把系统方向强制设为 90°，屏幕仍停在 `ROTATION_0`，图标由相机自己转。
- 扫码页按同样方式改为手机锁竖屏、文字随方向传感器转动后，用户手持转到左右横屏：预览不动，"取消"、标题和提示转正，取景框位置和大小不变。

## macOS

- **2026-12-03 · Intel MacBook Pro（i7-4770HQ，Broadcom `BCM_20703A1`），macOS 15.8.1 x86_64 / i5，CoreBluetooth UUID `9F4D1D71-…DA4F`**，迁移到 btleplug 之前的原生后端：
  - SSH 下未授蓝牙权限时干净返回 `CBManagerState::Unauthorized`；放行 `sshd-keygen-wrapper` 后可扫描连接。
  - 广播 `name: null`，按 manufacturer 数据识别 `EARFREE_I5`，并关联 IOBluetooth 已配对的经典地址。`read` 按 `auto`、经典 MAC、CoreBluetooth UUID 三种寻址均到 `Loaded`；`set noise` 两次 `confirmed` 且回读一致。
  - `audio release` 4.39 s，`audio connect` 1.91–3.77 s，CoreAudio 默认输出切到耳机。
  - 两处缺陷已修：CoreAudio HAL 绑定到未泵送的主线程 `CFRunLoop`，订阅 `audio_changes()` 后设备缓存冻结（设 `kAudioHardwarePropertyRunLoop` 为 NULL）；IOBluetooth 断开通知对象被立即丢弃（改为保留到断开回调）。
  - `nsh package --target macos` 的 `.app` 写入 `Info.plist` 与 `zh-Hans.lproj/InfoPlist.strings`，`tccd` 弹出蓝牙授权框；GUI 内连接成功（HFP、AVRCP、A2DP、BLE 同时在线）。
  - `-83 ~ -86 dBm` 弱信号下 Classic 约 13 s 掉线重连，LE 建链失败；靠近后正常。
- **2026-12-11 · 黑苹果（i7-14650HX，SMBIOS `MacBookPro16,2`），macOS 26.7.3 (25G342)，Intel USB 蓝牙 `IntelBluetoothFirmware` 2.5.0 + `BlueToolFixup` 2.7.3 / i5**，btleplug 后端：扫描和识别正常。`read` 全部超时，迁移前的原生后端（`932475e`）同样 3/3 超时。`bluetoothd`：LE 链路 5 s 内建立，但用已存 LE 密钥加密失败（`STATUS 4803`），链路停在 `wait-for-features`，CoreBluetooth 始终未报告已连接。释放经典音频后 `audio connect` 两次 `IOReturn 0xe00002d6` 超时。卡在控制器就绪流程，最可能是社区 Intel 蓝牙驱动所致；macOS 连接回归需在原生蓝牙的 Mac 上做。

## Windows

没有实机数据：WinRT GATT / SPP 读写、`KSPROPERTY_ONESHOT_RECONNECT` / `DISCONNECT` 的驱动兼容性、GSMTC 暂停和 `IPolicyConfig` 默认输出切换均为 [待验证]。
