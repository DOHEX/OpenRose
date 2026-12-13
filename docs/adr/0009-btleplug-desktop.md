# 0009 桌面 GATT 用 btleplug，缺口用薄钩子补

2026-12-03 引入的 macOS（`objc2-core-bluetooth`）和 Windows（WinRT）原生 GATT 后端共约 1,400 行，需要单独维护；btleplug 0.13.x 已经处理的无响应写背压、Uncached 卡住后的退路、autorelease pool 等问题，原生代码都没有处理，Windows 后端也从未上过真机。2026-12-11 两个平台改用 btleplug，与 Linux 共用 `btle.rs`。btleplug 覆盖不到的部分由各平台钩子补上：Apple 的 adapter 单例与每次连接重取句柄、Windows 的配对设备枚举。macOS 的 IOBluetooth 经典地址映射也由钩子补上。细节见 `../research/btleplug-desktop.md`。

考虑过的方案：完全不留原生代码（btleplug 没有按配对状态枚举设备的接口，未广播、未连接的已配对耳机会从扫描结果里消失）；保留两套原生代码、只改文档。
