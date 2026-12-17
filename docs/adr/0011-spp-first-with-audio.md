# 0011 连着音频时先走 SPP

RoseLink 3.8.7 在 Android、Windows 和鸿蒙上，对允许 SPP 的型号走经典 SPP 控制（`ConnectManager._shouldUseSppControl`：平台在 SPP 名单里、型号 `sppSupport=true`、没有强制 BLE、音频不是 LE Audio），在 macOS 和 iOS 上走 BLE；强制 BLE 的开关（`DebugService.preferBle`）只在开发者调试模式里。OpenRose 原来一律先走 BLE GATT，Android 上还没有 SPP。用户报告锆势（Zircon，RS Common V2）出盒后已经有声音，App 却要连很久，有时连不上（2026-12-16，没有日志）。

决定：`ControlTransport::Auto` 对允许 SPP、后端支持 SPP 的型号，本机持有耳机的经典音频链路时先走 SPP、失败再走 GATT；其余情况先走 GATT、失败再走 SPP。规则在 `Platform` 里，四个平台一样（macOS 也是，与 RoseLink 不同；SPP 失败仍会退回 BLE）。SPP 复用音频已经建好的 ACL，不再在耳机连着音频时等 BLE 连接超时。

不给用户留选择通道的开关（`0003-live-by-default.md`）：普通用户分不清 BLE 和 SPP，开关会让问题不再被报告。诊断页提供"用 BLE 重连""用 SPP 重连"各一次，不保存；原始报文记下每次尝试的通道、耗时和失败原因，报告自动带上。某个型号确认只能用某个通道时，写进型号表或 `protocol.md`，不交给用户。
