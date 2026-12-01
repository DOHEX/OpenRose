# nsh package Android spike

Checks that `nsh package --target android` can replace a Gradle host (docs/architecture.md 4.1, 12.1 item 2):

- `android/spike-host` is a Java library (aar) listed in `nsh.json` `android.libraries`: a connectedDevice
  foreground service, a second activity with its own `NshView`, and an LSPosed entry (`META-INF/xposed/*`).
- `ext/openrose-package-spike-native` is the app's nshm. It is linked into `libnsh.so`, and also exports the JNI
  function `SpikeService` calls to start a Rust core with no activity and no `NshView`.
- `App.tsx` reads the same Rust statics, in `AppActivity` and in `QuickPanelActivity` (`host.params.panel`).

```sh
export ANDROID_HOME=~/Android/Sdk ANDROID_NDK_HOME=~/Android/Sdk/ndk/28.2.13676358
(cd android && ./gradlew :spike-host:assembleRelease)
nsh package App.tsx --target android --abi arm64-v8a
adb install -r ".nsh/out/OpenRose Package Spike.apk"
adb shell am start-foreground-service -n io.github.dohex.openrose.spike/.host.SpikeService
```

On HyperOS the app's battery saver must be set to "no restrictions", or the uid is frozen 3 s after the service
starts.
