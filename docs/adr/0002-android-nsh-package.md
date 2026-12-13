# 0002 Android 用 `nsh package` 加 Java 组件库

最初的方案是自建 Gradle 宿主、嵌入 `nsh.aar`、经 uniffi 调 Rust；`nsh.aar` 只能运行 TSX，不能加载自己的 nshm，TSX 与 Kotlin 之间要多一层 `host.call` 桥，会话层也得为 Android 另抽一个 crate。2026-12-01 的 spike 证明 `nsh package` 能承载前台服务、CompanionDeviceService、快捷面板 Activity 和 LSPosed 入口，于是改为 `nsh package` 打 APK，nshm 与 NSH 链接进同一个 `libnsh.so`，系统组件放在 `android/rose-host` 的 Java 组件库里。组件库用 Java 而不用 Kotlin，避免带上 `nsh package` 不提供的 `kotlin-stdlib`。

考虑过的方案：Gradle 宿主 + `nsh.aar` + uniffi（2026-11-30 spike 可运行，已删除，代码在提交 `23bf6dc`）。
