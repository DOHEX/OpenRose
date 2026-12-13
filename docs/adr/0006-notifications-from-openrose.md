# 0006 通知只由 OpenRose 发送，且只有一条

电量和降噪必须经 BLE 私有协议读取，在系统进程里跑协议违反"唯一控制连接"，还可能让系统组件崩溃；点开通知的快捷面板本来就属于 OpenRose；通知归在 OpenRose 名下，用户可以单独管理，普通 Android 也能共用一套代码。所以被 Hook 的系统进程只负责唤醒 OpenRose，通知始终由 OpenRose 的前台服务发出，且只有前台服务自己的那一条。

考虑过的方案："服务通知 `IMPORTANCE_MIN` + 带超时的连接通知"两条（HyperOS 4 会完整显示 `IMPORTANCE_MIN` 通知，两条内容重复）；由 `com.xiaomi.bluetooth` 代发（通知归在系统蓝牙名下，只作为焦点通知权限失效时的兜底）。
