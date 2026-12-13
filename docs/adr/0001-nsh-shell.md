# 0001 用 NSH 做界面外壳

业务逻辑都在 Rust 核心里，外壳只显示状态和发送语义命令，所以外壳可以整体替换。2026-11-30 至 12-01 先做了五项技术验证，任何一项不通过就改用 Flutter：Linux 上 nshm 读到 i5 电量、一个 APK 同时含 NSH 界面与前台服务与 LSPosed 入口、Windows 托盘与全局快捷键、iOS `bluetooth-central` 后台模式、快捷面板冷启动 ≤ 300 ms。除 Windows（当时没有机器）外全部通过（`hardware-log.md`「打包与启动」），因此采用 NSH mixed 模式（TSX 界面 + Rust nshm）。

考虑过的方案：Flutter，作为验证不通过时的备选。
