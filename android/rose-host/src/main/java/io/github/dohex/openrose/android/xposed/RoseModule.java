package io.github.dohex.openrose.android.xposed;

import android.util.Log;
import io.github.libxposed.api.XposedModule;
import io.github.libxposed.api.XposedModuleInterface;

/**
 * The LSPosed entry (libxposed API 102; docs/architecture.md 5). Its scope is
 * META-INF/xposed/scope.list. A hook that cannot be placed is logged and skipped: the system
 * component keeps running as if the module were not there.
 */
public final class RoseModule extends XposedModule {
    static final String TAG = "OpenRoseHook";

    @Override
    public void onPackageLoaded(XposedModuleInterface.PackageLoadedParam param) {
        if (!param.isFirstPackage()) return;
        try {
            switch (param.getPackageName()) {
                case "com.android.bluetooth":
                    try {
                        BluetoothWake.install(this, param.getDefaultClassLoader());
                    } catch (ReflectiveOperationException e) {
                        log(Log.ERROR, TAG, "audio link wake skipped", e);
                    }
                    BluetoothAudioLink.install(this, param.getDefaultClassLoader());
                    break;
                case "com.android.systemui":
                    SystemUiFocus.install(this, param.getDefaultClassLoader());
                    break;
                case "com.xiaomi.bluetooth":
                    XiaomiHeadset.install(this, param.getDefaultClassLoader(), new Disguise(this));
                    break;
                case "com.milink.service":
                    MilinkHeadset.install(this, param.getDefaultClassLoader(), new Disguise(this));
                    break;
                default:
                    break;
            }
        } catch (Throwable e) {
            log(Log.ERROR, TAG, "hooks of " + param.getPackageName() + " skipped", e);
        }
    }
}
