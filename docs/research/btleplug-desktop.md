# macOS / Windows / iOS 是否改用 btleplug（2026-12-11 调研）

结论：**改用 btleplug，缺口用薄扩展补上**（第 5 节）。先换 Windows：它的 WinRT 后端从未上过真机，换掉不会丢失已验证的行为。macOS 在第 6 节的回归通过后再换。iOS 走同一条路径，可以顺带获得 GATT 控制。在迁移完成之前，`docs/architecture.md` 第 4 节总表里 macOS / Windows / iOS 写的"btleplug"与代码不符，要先改正（第 7 节）。

**进展（2026-12-11）**：Windows 和 macOS 已迁移，都没有连真机耳机测试（第 6 节各项待测）。共用部分在 `crates/rose-platform/src/btle.rs`（含 Windows / macOS 共用的 `btle::connect`：连接、发现、订阅，任何一步失败或超时都调用 `disconnect()`，顺带取消 CoreBluetooth 挂起的连接）。Windows 钩子在 `windows.rs`（进程级 adapter 单例、`add_peripheral`），`collect_paired` 移到 `windows/paired.rs`。macOS 钩子在 `macos/ble.rs`：adapter 单例（#500）、5 s 等上电、`control` 转大写、每次连接 `retrieve_peripherals { identifiers }`（#413）。Linux 仍然每次新建 adapter，这是有意保持原样。第 2 节的 `Unreachable`：btleplug 实际给出的文本是 `Windows UWP threw error on write: GattCommunicationStatus(1)`（btleplug 依赖的 `windows` 0.62 把状态打印成数字），现在映射为 `Disconnected`。

迁移后发现的限制：btleplug 把 CoreBluetooth 的 Unsupported 和首次提示之后的权限拒绝都报成 `Unknown`，这两种情况现在等 5 s 后报 `NoAdapter`；只有 `adapters()` 直接返回 `PermissionDenied` 时才给出原来的权限提示。btleplug 的事件任务挂在第一次创建 adapter 的 tokio 运行时上，那个运行时退出后 adapter 收不到事件（CLI 和 hub 各只有一个运行时，目前没问题）。实际行数：Windows 约 −769 / +569，macOS 约 −1,068 / +362。iOS 仍未迁移。

2026-12-11 的 macOS 实机尝试在黑苹果（Intel 蓝牙 + IntelBluetoothFirmware）上进行，只有扫描有效；连接在迁移前后的后端上同样卡在控制器层，记录见 `docs/hardware-log.md`「macOS」。第 6 节的 macOS 回归要在原生蓝牙的 Mac 上做。

对照的版本：本仓库锁定的 btleplug `0.13.5`（`Cargo.lock`，`crates/rose-platform/Cargo.toml:28`）。0.13.5 的发布 tag 与当前 `master` 都指向 [`1af8299`](https://github.com/deviceplug/btleplug/commit/1af8299c291f24fca68dfb6b7ef1b5c0475892e1)（crate 包内 `.cargo_vcs_info.json`，也见 [#510](https://github.com/deviceplug/btleplug/issues/510)）。下文的 `B/` 代表 `https://github.com/deviceplug/btleplug/blob/1af8299c291f24fca68dfb6b7ef1b5c0475892e1/`，后面接源码路径。

## 1. 现状与文档出入

| 平台 | `docs/architecture.md` 第 4 节总表（`:121-123`） | 实际代码 |
|---|---|---|
| Linux | btleplug（BlueZ） | btleplug 0.13 + `dbus` 发 `Bearer.LE1`（`crates/rose-platform/src/linux.rs:1-12`） |
| macOS | btleplug（CoreBluetooth） | 手写 `objc2-core-bluetooth`，925 行（`crates/rose-platform/src/macos/gatt.rs`） |
| Windows | btleplug（WinRT） | 手写 `windows` WinRT，487 行（`crates/rose-platform/src/windows/gatt.rs`） |
| iOS | btleplug（CoreBluetooth） | 没有后端：`lib.rs:30-37` 把 iOS 归到 `unsupported.rs`，`CAPABILITIES` 全为 false（`unsupported.rs:13-14`） |

- 总表写于设计阶段（`aef233c`，2026-11-30）。引入两个原生后端的 `7e7c5f6`（2026-12-03）只改了第 4.3 节的适配器表（`docs/architecture.md:214-215`），把它们写成 `objc2-core-bluetooth` 和 WinRT，总表没有跟着改。提交说明和文档都没有写不用 btleplug 的理由（`git show 7e7c5f6`）。
- 第 4.3 节写的是 "`windows` 0.62"（`docs/architecture.md:215`、`:910`），`Cargo.toml` 已升到 `0.101`（`crates/rose-platform/Cargo.toml:52`，`e091717`）。
- 实机记录：macOS 原生后端在 2026-12-03 上过 Intel MacBook Pro（macOS 15.8.1）+ EarFree i5 FW 125，扫描、双 ID 映射、GATT 读写、`.app` TCC、三端流转都通过了（`docs/architecture.md:913-921`）。Windows 后端完全没有真机验证（`docs/architecture.md:922`）。

## 2. Windows：现有代码依赖的行为与 btleplug 的支持情况

| 行为 | 现有代码 | btleplug 0.13.5 | 结论 |
|---|---|---|---|
| 把已配对的 LE **和** Classic 设备列为 `Source::Cache` | `collect_paired` 用 `GetDeviceSelectorFromPairingState(true)` 分别查 `BluetoothLEDevice` 和 `BluetoothDevice`（`windows/gatt.rs:62-136`） | 没有按配对状态枚举的接口。`retrieve_peripherals` 只查**已连接**的设备：按 ID 查询时过滤掉 `ConnectionStatus != Connected` 的设备（`B/src/winrtble/adapter.rs#L256-L285`），按服务查询时用 `GetDeviceSelectorFromConnectionStatus(Connected)`（`#L290-L300`）。完全不碰 Classic `BluetoothDevice`。要求"不扫描就列出系统已配对设备"的 [#459](https://github.com/deviceplug/btleplug/issues/459) 仍未关闭，维护者只回复"好主意" | **缺口**：保留 `collect_paired`（约 75 行），连接时再用 `add_peripheral` 拿到 `Peripheral` |
| 按 MAC 连接未广播的设备 | `BluetoothLEDevice::FromBluetoothAddressAsync(mac)`（`windows/gatt.rs:242-249`） | `Central::add_peripheral(&PeripheralId)` 从地址直接建 `Peripheral`（`B/src/winrtble/adapter.rs#L385-L394`，0.13.0 新增）。`connect()` 内部的 `BLEDevice::new` 就调用 `FromBluetoothAddressAsync`（`B/src/winrtble/ble/device.rs#L47-L54`） | 支持 |
| `BluetoothCacheMode::Uncached` | 服务和特征都用 Uncached（`windows/gatt.rs:254`、`:298`） | `connect()` 用 Uncached 取服务来触发连接（`ble/device.rs#L112-L120`）；`discover_services()` 取服务用 **Cached**（`#L262-L264`），特征先 Uncached，5 s 不返回就退回 Cached（`#L33`、`#L129-L148`，修 [#325](https://github.com/deviceplug/btleplug/issues/325)） | 基本等价。退回 Cached 有两面：防住了驱动卡死，但 #325 和 [#260](https://github.com/deviceplug/btleplug/issues/260) 有人报告退回后缓存为空，或拿不到特征 |
| `PeripheralId` 格式 | `DeviceId.control` = MAC 字符串，`Mac` 显示为大写冒号格式（`crates/rose-session/src/mac.rs:11-15`） | `PeripheralId(BDAddr)`（`B/src/winrtble/peripheral.rs#L57`），`Display` 与 `BDAddr` 相同，都是大写冒号格式（`B/src/api/bdaddr.rs#L22-L26`），并实现了 `From<BDAddr>` | 与 Linux 一样，直接可用 |
| 有响应 / 无响应写 | 特征带 `Write` 就用有响应写，否则用无响应写（`windows/gatt.rs:337-342`） | `WriteType` 一一映射到 `GattWriteOption`（`B/src/winrtble/ble/characteristic.rs#L40-L47`）。选哪种由调用方决定，Linux 的 `write_type()` 已经这样选（`linux.rs:278-284`） | 支持 |
| 写入状态 `Unreachable` 当作断开 | 映射为 `TransportError::Disconnected`（`windows/gatt.rs:448-452`），会话层收到后直接结束（`crates/rose-session/src/engine.rs:131`） | 所有非 `Success` 的状态都变成 `Error::Other("Windows UWP threw error on write: …")`（`characteristic.rs#L68-L82`），不会返回 `NotConnected` | **小缺口**：断开仍由 `DeviceDisconnected` 事件结束链路（见下一行），写入只会先报一次 Write 错误。如果要保持原样，共用 writer 的 `transport_error` 要再认 `Unreachable` |
| 写 CCCD 订阅 | 固定写 `Notify`（`windows/gatt.rs:382-396`） | 按特征属性选值，**同时支持时选 Indicate**（`B/src/winrtble/utils.rs#L40-L52`）；先注册 `ValueChanged` 再写 CCCD，失败时回滚（`characteristic.rs#L114-L173`） | **行为可能变化** [待验证]：如果 ROSE 的 notify 特征同时声明了 Indicate，btleplug 会订阅 Indicate |
| 断开检测 | `ConnectionStatusChanged` 收到 `Disconnected` 后丢掉 `rx_tx`（`windows/gatt.rs:366-380`） | 同一个事件触发 `CentralEvent::DeviceDisconnected`（`B/src/winrtble/peripheral.rs#L494-L504`） | 支持，Linux 的 `pump` 已经按这个事件结束链路（`linux.rs:440-483`） |
| 掉线后重连 | 每次 `connect` 都新建 `BluetoothLEDevice` | 0.13.3 修了"掉线后所有 GATT 操作失败，要先 `disconnect()`"（[#484](https://github.com/deviceplug/btleplug/issues/484)，CHANGELOG 0.13.3） | 支持 |
| 主动扫描 | `SetScanningMode(Active)`（`windows/gatt.rs:141`） | 同样是 Active（`B/src/winrtble/ble/watcher.rs#L107`）；Coded PHY 从 0.13.4 起默认关闭 | 一致 |

## 3. macOS：现有代码依赖的行为与 btleplug 的支持情况

| 行为 | 现有代码 | btleplug 0.13.5 | 结论 |
|---|---|---|---|
| `retrieveConnectedPeripheralsWithServices`（已连到本机、不在广播的耳机，比如正在用的耳机） | 扫描结束后按注册表里所有服务 UUID 查询，记为 `Source::Cache`（`macos/gatt.rs:455-480`） | `retrieve_peripherals(RetrievePeripheralsOptions { services })` 直接调用它（`B/src/corebluetooth/internal.rs#L1688-L1709`，0.13.0 新增） | 支持 |
| `retrievePeripheralsWithIdentifiers`（按记住的 UUID 找设备，不扫描） | `resolve_peripheral_id` 先查保存的列表，再按 ID 查询，最后才短扫描（`macos/gatt.rs:538-592`） | `retrieve_peripherals(RetrievePeripheralsOptions { identifiers })`（`internal.rs#L1711-L1726`）；`add_peripheral` 在 Apple 上返回 `NotSupported`（`B/src/corebluetooth/adapter.rs#L222-L226`） | 支持，查找必须走 `retrieve_peripherals` |
| `PeripheralId` 等于 CBPeripheral UUID | `DeviceId.control` = `UUIDString`，**大写**（`macos/gatt.rs:147`） | `PeripheralId(Uuid)`，`Display` 输出**小写**（`B/src/corebluetooth/peripheral.rs#L46-L52`），实现了 `From<Uuid>`（`#L672`）；`address()` 和 `properties().address` 都是全 0（`#L99`、`#L392-L393`） | **要适配**：control 要用 `p.id()`，不能照 Linux 用 `address_of(&props)`（`linux.rs:66-68`）。输出时转成大写，否则已有 `handoff.json` 的 `control_ids` 会被改写一次（`app/ext/openrose/src/handoff.rs:422-425` 做精确比较），`hub.rs:327` 的 `==` 也是精确比较 |
| 把 UUID 对应到 Classic MAC | 扫描后用 IOBluetooth 已配对列表和 `match_classic_mac` 按名称或型号唯一匹配（`macos/gatt.rs:482-525`，`matching.rs` 的 `match_classic_mac`，`macos/classic.rs:342-361`、`:502-511`） | 不涉及：CoreBluetooth 本来就不暴露 MAC（`B/src/corebluetooth/adapter.rs#L250-L253`） | 与 btleplug 无关。`classic.rs` 和 `match_classic_mac` 原样保留，换的只是 BLE 这一侧 |
| GUI（AppKit）和 CLI 都能跑 | 自建串行 GCD 队列，`CBCentralManager` 的回调都在这个队列上（`macos/gatt.rs:1-7`、`:366-388`） | 同样自建串行队列 `CBqueue` 给 `CBCentralManager`（`internal.rs#L869-L875`），另起一个 `std::thread` 跑单线程 Tokio 消息循环，并且每轮都套 autorelease pool（`#L2016-L2043`；0.13.5 修了扫描时内存无限增长，[#494](https://github.com/deviceplug/btleplug/issues/494)）。`Adapter::new` 和 `Peripheral::new` 会调用 `tokio::task::spawn`（`adapter.rs#L59`、`peripheral.rs#L123`），所以必须在 Tokio 运行时里调用 | 支持，不依赖主线程 run loop |
| 每次调用都新建 adapter | 进程里只有一个 `LazyLock<Central>`（`macos/gatt.rs:111`） | `Manager::adapters()` 每次都 `Adapter::new()`（`B/src/corebluetooth/manager.rs#L26-L27`），每次都新起一个永不退出的线程和一个 `CBCentralManager`：[#500](https://github.com/deviceplug/btleplug/issues/500) 未关闭，修复 PR [#508](https://github.com/deviceplug/btleplug/pull/508) 还没合并 | **要适配**：Apple 上必须把 `Adapter` 缓存成进程级单例。Linux 现在的 `adapter()` 每次都新建（`linux.rs:55-64`），共用代码要改成缓存 |
| 等待蓝牙上电，并区分各种状态 | 用 `watch` 等 `PoweredOn`；`Unsupported` 报 `NoAdapter`，`PoweredOff` 和 `Unauthorized` 分别给出提示（`macos/gatt.rs:390-418`） | `Adapter::new` 只等第一次 `DidUpdateState`，不管是什么状态（`adapter.rs#L39-L55`）。`CentralState` 只有 `Unknown / PoweredOn / PoweredOff` 三种（`B/src/api/mod.rs#L469-L473`），`Unsupported`、`Unauthorized` 都折成 `Unknown`（`adapter.rs#L30-L36`）。授权在建线程前检查，`Denied` 或 `Restricted` 时返回 `Error::PermissionDenied`（`internal.rs#L2019-L2024`） | **小缺口**：上电等待改为订阅 `events()` 里的 `StateUpdate`，加 5 s 超时，约 20 行。权限被拒仍能区分出来（`PermissionDenied`），首次弹窗被拒后只会表现为 `Unknown` 超时。`Unsupported` 和 `Unknown` 区分不了，影响很小 |
| MTU 与写入类型 | 不读 MTU；有 `Write` 就用有响应写，否则无响应写（`macos/gatt.rs:794-798`）；无响应写不处理背压 | 服务发现完成后，`mtu()` 由 `maximumWriteValueLengthForType(WithoutResponse)` 推出（`internal.rs#L573`）；无响应写在 `canSendWriteWithoutResponse` 为假时进队列，等 `peripheralIsReadyToSendWriteWithoutResponse` 再发（`internal.rs#L1358-L1376`、`#L1394-L1415`，0.13.0 #464） | 支持，背压处理比现在的代码更好 |
| 厂商数据 | 原始 blob，用 `parse_manufacturer_blob` 拆成小端 company id 和 payload（`matching.rs`） | 同样按前 2 字节小端拆出 `(u16, Vec<u8>)`（`B/src/corebluetooth/central_delegate.rs#L452-L466`），并累计进 `properties.manufacturer_data` | 支持，`parse_manufacturer_blob` 可以删掉 |
| 扫描时机 | 只记录 `scanning == true` 时的回调（`macos/gatt.rs:169-172`） | 同样有门控（`internal.rs#L1776-L1784`，0.13.3） | 一致 |
| 断开后同一进程内重连 | 每次 `connect` 都重新解析 `CBPeripheral` | 断开时内部表删掉该外设（`internal.rs#L1156-L1181`），旧的 `Peripheral` 句柄从此收不到通知：[#413](https://github.com/deviceplug/btleplug/issues/413) 未关闭。`AdapterManager` 还留着旧句柄，`adapter.peripherals()` / `peripheral(id)` 会返回这个失效的对象 | **要适配**：Apple 上每次连接都要用 `retrieve_peripherals { identifiers }` 拿新句柄（它为已删除的外设重新登记事件通道，见 `adapter.rs#L83-L120`），不能照 Linux 的 `find_peripheral` 从 `peripherals()` 里找（`linux.rs:288-315`） |
| 显式断开 | `setNotifyValue(false)` 后 `cancelPeripheralConnection`（`macos/gatt.rs:826-851`） | `unsubscribe` 后 `disconnect()`。0.13.5 每次主动断开都会多打一条 `error!` 日志（[#510](https://github.com/deviceplug/btleplug/issues/510)），不影响结果 | 支持 |
| 连接超时 | 20 s 超时后 `cancelPeripheralConnection`（`macos/gatt.rs:637-652`） | `connect_with_timeout` 只是包了一层 `tokio::time::timeout`（`B/src/api/mod.rs#L371-L375`），超时后不会取消 CB 里挂着的连接 | **要适配**：超时后再调一次 `disconnect()`。Linux 的 `GattHandle::disconnect` 已经这样收尾（`linux.rs:355-376`） |
| 服务发现范围 | 只发现控制服务的特征（`macos/gatt.rs:683-741`） | `discover_services()` 发现所有服务、特征和描述符 | 多几次往返，[待验证] 实测耗时 |

## 4. 共通：通知流、重连与上游已知问题

- **通知流**：三个后端都把通知放进 `broadcast::channel(16)`（`B/src/corebluetooth/peripheral.rs#L111`、`B/src/winrtble/peripheral.rs#L119`），落后的接收者会遇到 `Lagged`，被 `filter_map(ok)` 静默丢掉（`B/src/common/util.rs#L15-L19`）。现有原生代码用 `mpsc(64)` 加 `try_send`，满了也会丢（`macos/gatt.rs:348`、`windows/gatt.rs:356`）。Linux 的 `pump` 会立刻把流转进 `mpsc(64)`（`linux.rs:440-483`），所以实际缓冲是 16 加 pump 的处理速度。ROSE 的回包是一问一答的低频流量，影响可以忽略。
- **流不会因断开而结束**：Windows 和 CoreBluetooth 在断开时都不关闭通知流，链路结束要靠 `CentralEvent::DeviceDisconnected`。Linux 的 `pump` 已经同时监听 `events`（`linux.rs:450-460`），这部分可以直接共用。
- **[#341](https://github.com/deviceplug/btleplug/issues/341)**：有报告说通知最多 20 字节，原因是对端 MTU，原生代码同样受影响。目前抓到的 ROSE 帧都不超过 20 字节，例如 i5 电量回包是 17 字节（`docs/architecture.md:623`）。
- **[#429](https://github.com/deviceplug/btleplug/issues/429)**（Windows 连不上 / 断不开）停在 0.11，0.13.3 的 #484 之后没有新报告。**[#260](https://github.com/deviceplug/btleplug/issues/260)** 和 **#325**：部分 Windows 驱动在 Uncached 下卡住或报 `0x8000FFFF`，原生代码只用 Uncached，同样会遇到。
- **重连**：btleplug 不自动重连。现在三个原生或 btleplug 后端也都不自动重连，重连由 hub 发起，所以行为不变。

## 5. 推荐方案：btleplug 加薄扩展

把 `linux.rs` 里与 BlueZ 无关的部分（扫描事件收集、`Uuids`、`control_characteristics`、`subscribe`、`pump`、`Writer` 的基本写入、`GattHandle`）提到一个共用模块，由 Linux / macOS / Windows / iOS 共用。各平台只在下面几处挂钩子：

| 钩子 | Linux | macOS / iOS | Windows |
|---|---|---|---|
| 取 adapter | 缓存单例（顺带避免反复建 D-Bus 连接） | 缓存单例（#500）；`StateUpdate` 等上电；`PermissionDenied` 映射成现在的提示 | 缓存单例 |
| 扫描后补缓存设备 | `peripherals()` 里不在本轮活跃集合中的设备（现有 `collect`） | `retrieve_peripherals { services: 注册表服务 }` 记为 `Cache`；macOS 再用 IOBluetooth 已配对列表和 `match_classic_mac` 填 `audio`（iOS 为 `None`） | 保留现有 `collect_paired`（WinRT 配对枚举）；也可以加上 `retrieve_peripherals { services }` 补上"已连接但未配对"的设备 |
| `control` 字符串 | `props.address` | `p.id()`，转成大写 | `p.id()`（即 MAC） |
| 连接前找 `Peripheral` | `peripherals()` 查不到就扫描（现有 `find_peripheral`） | `retrieve_peripherals { identifiers }`，失败再短扫描并按 `audio` 匹配（保留现有 `resolve_peripheral_id` 的两步逻辑） | `add_peripheral(BDAddr::from(mac.0))` |
| 建链 / 拆链 | `Bearer.LE1`（`bearer.rs`），以及首写 `NotConnected` 后重绑 | `connect_with_timeout`，超时后调用 `disconnect()` | 同左 |
| 写入错误映射 | `NotConnected` | `NotConnected` | 另外认 `Unreachable` |

不再需要：`macos/gatt.rs` 全部、`windows/gatt.rs` 中 `collect_paired` 以外的部分、`matching.rs` 里只有 macOS 用的 `canonical_uuid` 和 `parse_manufacturer_blob` 及其测试。依赖方面：`btleplug`、`futures-util` 从 Linux 专属移到 `cfg(any(linux, macos, ios, windows))`；`objc2-core-bluetooth` 可以删掉（`dispatch2` 还有 `macos/audio.rs` 在用）；`windows` 的 `Devices_Bluetooth_Advertisement`、`Devices_Bluetooth_GenericAttributeProfile` 两个 feature 可以删掉，`spp.rs` 和 `audio.rs` 仍然要用 `windows`。

**代码量估算** [INFERENCE，按上面的拆分估]：

| | 行数 |
|---|---|
| 删除：`macos/gatt.rs` | −925 |
| 删除：`windows/gatt.rs`（保留约 75 行 `collect_paired` 和 `read_buffer` 之外的部分） | 约 −400 |
| 删除：`matching.rs` 中的 `canonical_uuid`、`parse_manufacturer_blob` 及测试 | 约 −40 |
| 新增：共用模块的钩子与 cfg（从 `linux.rs` 移出的约 250 行不计） | 约 +80 |
| 新增：Apple 钩子（adapter 单例、上电等待、权限提示、扫描映射、`retrieve` 查找、大写 ID、超时取消） | 约 +130 |
| 新增：Windows 钩子（`add_peripheral`、`Unreachable` 映射、Cargo） | 约 +30 |
| **合计** | **约 −1,365 / +240，净减约 1,100 行** |

另外，iOS 可以从 `unsupported.rs` 改走共用模块，获得 GATT 控制。限制是 `Capabilities { control: true, spp: false, audio_link: false, audio_changes: false }`，`audio` 恒为 `None`（`docs/architecture.md:206`、`:216`），后台运行依赖已配置的 `bluetooth-central`（`app/nsh.json` 的 `ios` 段）。

**为什么不选另外两种**：
- 完全不留原生代码：Windows 的配对设备枚举（#459）在 btleplug 里没有对应接口，Classic 配对设备更不在它的范围内。删掉 `collect_paired` 会让未广播、未连接的已配对耳机从扫描结果里消失。
- 保留原生代码、只改文档：两套手写 GATT 共约 1,400 行，要单独维护。btleplug 0.13.x 已经修好的问题，原生代码都没有处理：无响应写背压、Uncached 卡住后的退路、发现错误后 future 不返回、autorelease pool。iOS 仍然没有后端。Windows 原生代码也没有真机验证过，留着它并不比换掉更稳。

**风险与对策**：
1. Apple 上 #413（断开后句柄失效）和 #500（线程泄漏）都靠钩子规避：每次连接都 `retrieve`，adapter 用单例。等 #508 合并、#413 修好后，可以去掉这部分规避。
2. Windows 订阅时会优先选 Indicate：要先确认 ROSE notify 特征的属性。如果它同时带 Indicate，并且 Indicate 订阅有问题，这里就是唯一要在 btleplug 外面补的地方。可以给上游提 PR 让调用方选择，按 AGENTS.md 上游报告的流程走。
3. btleplug 不暴露原始 `CBPeripheral` / `BluetoothLEDevice`。以后如果需要连接参数、L2CAP 之类的原生能力，只能另写一条原生路径，或者提到上游。

## 6. 需要的实机回归

**macOS**（建议沿用 `docs/architecture.md:913` 的 Intel MacBook Pro + EarFree i5 FW 125）：
1. `openrose scan --json`：广播 `name: null` 时仍能靠 `manufacturer_hex` 识别 `EARFREE_I5`，`audio_address` 仍对应到 `D1:02:03:04:14:87`；`control` 仍是大写 UUID。
2. 耳机连着本机音频、不在广播时，扫描结果里出现 `source: cache`（走 `retrieve_peripherals { services }`）。
3. `openrose read` 按 `auto`、Classic MAC、CoreBluetooth UUID 三种方式寻址都能到 `Loaded`；`set noise transparency` / `anc` 都返回 `confirmed`。
4. 同一进程内先断开再重连（hub 重连、流转 `follow_audio`），重连后通知照常到达（#413）。
5. 长时间运行时线程数不增长（#500）。
6. `.app` 首次启动：TCC 弹窗允许后能扫描；在系统设置里拒绝后报权限错误；关掉蓝牙后报"已关闭"。
7. 三端流转，以及 `handoff.json` 里 `control_ids` 不被改写。

**Windows**（从未上过真机，所以下面全部要测）：扫描广播；已配对但不广播的设备显示为 `cache`；对不广播的已配对设备按 MAC 连接；读写和 `confirmed`；看 notify 特征的属性，确认订阅的是 Notify 还是 Indicate；关掉耳机后链路结束；掉线后重连（#484）；Uncached 卡住后的退路（#325）；GATT 失败时回退到 SPP（`windows.rs:69-82`，不受这次改动影响，但要确认回退路径仍然正常）。

**Linux**（改为共用模块后的回归）：扫描和 RSSI（`docs/architecture.md:685`）；`Bearer.LE1` 只连 LE；首次写入 `NotConnected` 后重绑；断开前先 `unsubscribe`（`linux.rs:603-617`）；流转双向。

**iOS**（如果启用）：首次实机，测扫描、`retrieve` 找回已连接的耳机、GATT 读写、后台 `bluetooth-central`。

## 7. 文档要改的地方（交给集成方）

- `docs/architecture.md:121-123` 总表：迁移完成前，macOS / Windows 改写成"CoreBluetooth（`objc2`）/ WinRT（`windows`）"，iOS 改写成"未实现"；迁移完成后再改回 btleplug。
- `docs/architecture.md:215`、`:910` 的 "`windows` 0.62" 改为 `0.101`。
