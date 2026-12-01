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
            if ("com.android.bluetooth".equals(param.getPackageName())) {
                BluetoothWake.install(this, param.getDefaultClassLoader());
            }
        } catch (Throwable e) {
            log(Log.ERROR, TAG, "hooks of " + param.getPackageName() + " skipped", e);
        }
    }
}
