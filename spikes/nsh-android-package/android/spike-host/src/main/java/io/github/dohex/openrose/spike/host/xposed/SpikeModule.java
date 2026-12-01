package io.github.dohex.openrose.spike.host.xposed;

import android.util.Log;
import io.github.libxposed.api.XposedModule;
import io.github.libxposed.api.XposedModuleInterface;

/** LSPosed (libxposed API 102) entry: only logs; scope is META-INF/xposed/scope.list. */
public final class SpikeModule extends XposedModule {
    private static final String TAG = "OpenRosePkgXposed";

    @Override
    public void onModuleLoaded(XposedModuleInterface.ModuleLoadedParam param) {
        log(Log.INFO, TAG, "module loaded in " + param.getProcessName());
    }

    @Override
    public void onPackageLoaded(XposedModuleInterface.PackageLoadedParam param) {
        log(Log.INFO, TAG, "package loaded: " + param.getPackageName());
    }
}
