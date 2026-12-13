# btleplug 后端（macOS / Windows / iOS）

macOS 和 Windows 的 BLE GATT 都用 btleplug，缺口由各平台的薄钩子补上，决策见 `../adr/0009-btleplug-desktop.md`。2026-12-11 迁移完成：Windows 在 `63d08ab`，macOS 在 `0ece1c7`；Windows 约 −769 / +569 行，macOS 约 −1,068 / +362 行。iOS 仍走 `unsupported.rs`（5 节）。macOS 和 Windows 迁移后都没有在原生蓝牙的机器上连过耳机（4 节）。

对照版本：锁定的 btleplug `0.13.5`（`crates/rose-platform/Cargo.toml`）。0.13.5 的发布 tag 与调研时（2026-12-11）的 `master` 都指向 [`1af8299`](https://github.com/deviceplug/btleplug/commit/1af8299c291f24fca68dfb6b7ef1b5c0475892e1)。下文的 `B/` 代表 `https://github.com/deviceplug/btleplug/blob/1af8299c291f24fca68dfb6b7ef1b5c0475892e1/`，后接源码路径。

## 1. 共用模块与平台钩子

`crates/rose-platform/src/btle.rs` 是各平台共用的部分：扫描事件收集、控制特征查找、写入类型选择、订阅、通知泵和 `GattHandle`。非 Linux 平台还共用 `btle::connect`：连接、发现、订阅，任何一步失败或超时都调用 `disconnect()`，顺带取消 OS 里挂起的连接。每个后端提供 `link_down` 和 `is_link_lost` 两个钩子。

| 钩子 | Linux（`linux.rs`） | macOS（`macos/ble.rs`） | Windows（`windows.rs`） |
|---|---|---|---|
| 取 adapter | 每次 `btle::adapter()` 新建，保持迁移前的行为 | 进程级 `OnceCell` 单例；`adapters()` 返回 `PermissionDenied` 时给出隐私设置提示；每次使用前等上电 5 s | 进程级 `OnceCell` 单例 |
| 扫描后补缓存设备 | `peripherals()` 里本轮不活跃的 ROSE 设备记为 `Cache` | `retrieve_peripherals { services: 全部型号的控制服务 }` 记为 `Cache`；再按 IOBluetooth 已配对列表和 `match_classic_mac` 填 `audio` | 丢掉 btleplug 的缓存项，改用 `windows/paired.rs` 的 WinRT 配对枚举（LE 和 Classic） |
| `control` 字符串 | `props.address` | `p.id()` 转大写 | `p.id()`（即 MAC） |
| 连接前找 `Peripheral` | `peripherals()` 查不到就扫描 | `retrieve_peripherals { identifiers }`，失败再短扫描，按 id 或已配对的经典地址匹配 | `add_peripheral(BDAddr::from(mac))` |
| 建链 / 拆链 | `Bearer.LE1`（`linux/bearer.rs`），首次写入 `NotConnected` 后重绑 | `btle::connect`；`link_down` 为限时 3 s 的 `disconnect()` | `btle::connect` |
| 写入错误当作断链 | `NotConnected` | `NotConnected` | `NotConnected`，以及文本恰为 `Windows UWP threw error on write: GattCommunicationStatus(1)`（`Unreachable`）的 `Error::Other` |

## 2. btleplug 0.13.5 的行为与限制

| 行为 | btleplug 0.13.5 | OpenRose 的处理 |
|---|---|---|
| Apple 上反复建 adapter | `Manager::adapters()` 每次都 `Adapter::new()`，每次新起一个不退出的线程和一个 `CBCentralManager`（`B/src/corebluetooth/manager.rs#L26-L27`，[#500](https://github.com/deviceplug/btleplug/issues/500)，修复 PR [#508](https://github.com/deviceplug/btleplug/pull/508) 未合并） | adapter 单例 |
| Apple 上断开后的句柄 | 断开时内部表删掉该外设（`B/src/corebluetooth/internal.rs#L1156-L1181`），旧 `Peripheral` 从此收不到通知，`peripherals()` / `peripheral(id)` 仍返回这个失效对象（[#413](https://github.com/deviceplug/btleplug/issues/413)） | 每次连接用 `retrieve_peripherals { identifiers }` 取新句柄，它为已删除的外设重新登记事件通道（`B/src/corebluetooth/adapter.rs#L83-L120`）；`add_peripheral` 在 Apple 上返回 `NotSupported` |
| Apple 的 `PeripheralId` | `PeripheralId(Uuid)`，`Display` 输出小写；`address()` 全 0（`B/src/corebluetooth/peripheral.rs#L46-L52`、`#L99`） | `control` 转大写，与原生后端存下的 `handoff.json` `control_ids` 和 hub 的精确比较保持一致；经典 MAC 仍由 IOBluetooth 映射 |
| Apple 的蓝牙状态 | `CentralState` 只有 `Unknown / PoweredOn / PoweredOff`，`Unsupported`、`Unauthorized`、重置中都折成 `Unknown`（`B/src/corebluetooth/adapter.rs#L30-L36`）；授权在建线程前检查，`Denied` / `Restricted` 返回 `PermissionDenied`（`internal.rs#L2019-L2024`） | 订阅 `StateUpdate` 等上电，5 s 仍为 `Unknown` 报 `NoAdapter`；只有 `PermissionDenied` 能给出权限提示，首次弹窗被拒后只表现为超时 |
| Apple 的运行时 | 自建串行队列 `CBqueue`，另起线程跑单线程 Tokio 消息循环，每轮套 autorelease pool（`internal.rs#L869-L875`、`#L2016-L2043`，0.13.5 修了 [#494](https://github.com/deviceplug/btleplug/issues/494)）；`Adapter::new` 调用 `tokio::task::spawn`，事件任务挂在第一次创建 adapter 的运行时上 | 不依赖主线程 run loop，GUI 和 CLI 都能跑；CLI 和 hub 各只有一个运行时，那个运行时退出后 adapter 收不到事件 |
| 连接超时 | `connect_with_timeout` 只包一层 `tokio::time::timeout`（`B/src/api/mod.rs#L371-L375`），超时后不取消 OS 里挂着的连接 | `btle::connect` 失败或超时后调用 `disconnect()` |
| 主动断开的日志 | 0.13.5 每次主动断开多打一条 `error!`（[#510](https://github.com/deviceplug/btleplug/issues/510)） | 不影响结果 |
| 订阅 CCCD | 按特征属性选值，同时支持 Notify 和 Indicate 时选 Indicate（`B/src/winrtble/utils.rs#L40-L52`）；先注册 `ValueChanged` 再写 CCCD，失败回滚 | [待验证] ROSE 的 notify 特征是否同时声明 Indicate；迁移前的 WinRT 实现总是写 Notify |
| Windows 写入错误 | 非 `Success` 的状态都变成 `Error::Other("Windows UWP threw error on write: …")`（`B/src/winrtble/ble/characteristic.rs#L68-L82`），btleplug 依赖的 `windows` 0.62 把状态打印成数字 | 按文本认出 `Unreachable`（1 节） |
| Windows 缓存模式 | `connect()` 用 Uncached 取服务；`discover_services()` 取服务用 Cached，特征先 Uncached，5 s 不返回退回 Cached（`B/src/winrtble/ble/device.rs#L112-L148`，修 [#325](https://github.com/deviceplug/btleplug/issues/325)） | 防住驱动卡死；#325 和 [#260](https://github.com/deviceplug/btleplug/issues/260) 有人报告退回后缓存为空、拿不到特征 |
| Windows 已配对设备 | 没有按配对状态枚举的接口：`retrieve_peripherals` 只返回已连接的设备，不碰 Classic `BluetoothDevice`（`B/src/winrtble/adapter.rs#L256-L300`，[#459](https://github.com/deviceplug/btleplug/issues/459) 未关闭） | 保留 WinRT 配对枚举（`windows/paired.rs`） |
| 按地址连接 | Windows `add_peripheral(&PeripheralId)` 从地址直接建 `Peripheral`（0.13.0 新增，`connect()` 内部调用 `FromBluetoothAddressAsync`） | 未广播的已配对设备也能连 |
| 无响应写背压 | Apple 在 `canSendWriteWithoutResponse` 为假时排队，等 `peripheralIsReadyToSendWriteWithoutResponse` 再发（`internal.rs#L1358-L1415`，0.13.0） | 写入类型由调用方选：特征带 `Write` 用有响应写，否则无响应写 |
| 掉线后重连 | 0.13.3 修了"掉线后 GATT 操作全部失败、要先 `disconnect()`"（[#484](https://github.com/deviceplug/btleplug/issues/484)） | 不自动重连，重连由 hub 发起 |
| 服务发现范围 | `discover_services()` 发现所有服务、特征和描述符 | [待验证] 实测耗时 |
| 厂商数据 | 前 2 字节小端拆成 `(u16, Vec<u8>)`，累计进 `properties.manufacturer_data`（`B/src/corebluetooth/central_delegate.rs#L452-L466`） | 直接使用 |
| 通知流 | 每个外设的通知进 `broadcast::channel(16)`，落后的接收者遇到 `Lagged` 被静默丢掉（`B/src/common/util.rs#L15-L19`）；Windows 和 CoreBluetooth 断开时都不关闭通知流 | 泵立刻把流转进 `mpsc(64)`，链路结束靠 `CentralEvent::DeviceDisconnected`；ROSE 回包是一问一答的低频流量 |
| 通知长度 | [#341](https://github.com/deviceplug/btleplug/issues/341) 报告通知最多 20 字节，原因是对端 MTU | 与 btleplug 无关；RS Common 按键记录超过 20 字节，Android 上靠协商 MTU 解决（`../protocol.md` 6 节），桌面端 [待验证] |

#500 合并、#413 修好后，可以去掉 Apple 的单例和每次 `retrieve` 的规避；Indicate 订阅若有问题，给上游提 PR 让调用方选择 CCCD 值（AGENTS.md「Upstream reports」）。btleplug 不暴露原始 `CBPeripheral` / `BluetoothLEDevice`，以后需要连接参数、L2CAP 之类的能力时，只能另写原生路径或提到上游。

## 3. 迁移前后的已知差异

- macOS 首次授权弹窗被拒、蓝牙不受支持、控制器重置中，都报 `NoAdapter`（迁移前分别有提示）。
- Windows 订阅可能从 Notify 变为 Indicate（2 节）。
- macOS 发现全部服务，迁移前只发现控制服务的特征。

## 4. 待做的实机回归

**macOS**（原生蓝牙的 Mac；黑苹果上的结果见 `../hardware-log.md`「macOS」）：

1. `openrose scan --json`：广播 `name: null` 时靠 `manufacturer_hex` 识别 `EARFREE_I5`，`audio_address` 对应到经典 MAC，`control` 是大写 UUID。
2. 耳机连着本机音频、不在广播时，扫描结果里出现 `source: cache`。
3. `openrose read` 按 `auto`、经典 MAC、CoreBluetooth UUID 三种寻址都到 `Loaded`；`set noise transparency` / `anc` 都返回 `confirmed`。
4. 同一进程内先断开再重连（hub 重连、流转 `follow_audio`），重连后通知照常到达（#413）。
5. 长时间运行时线程数不增长（#500）。
6. `.app` 首次启动：TCC 允许后能扫描；在系统设置里拒绝后报权限错误；关掉蓝牙后报"已关闭"。
7. 三端流转，`handoff.json` 的 `control_ids` 不被改写。

**Windows**（从未上过真机）：扫描广播；已配对但不广播的设备显示为 `cache`；按 MAC 连接不广播的已配对设备；读写和 `confirmed`；notify 特征的属性与实际订阅的是 Notify 还是 Indicate；关掉耳机后链路结束；掉线后重连（#484）；Uncached 卡住后的退路（#325）；GATT 失败时回退 SPP。

**Linux**（改为共用模块后）：扫描和 RSSI；`Bearer.LE1` 只连 LE；首次写入 `NotConnected` 后重绑；断开前先取消订阅；流转双向。

## 5. iOS

iOS 可以从 `unsupported.rs` 改走共用模块，复用 Apple 的钩子获得 GATT 控制。能力为 `Capabilities { control: true, spp: false, audio_link: false, audio_changes: false }`，`audio` 恒为 `None`（`../architecture.md` 4.3），后台运行依赖 `app/nsh.json` `ios` 段已配置的 `bluetooth-central`。首次实机要测扫描、`retrieve` 找回已连接的耳机、GATT 读写和后台运行。
