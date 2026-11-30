package org.openrose.spike.xposed

import android.util.Log
import io.github.libxposed.api.XposedModule
import io.github.libxposed.api.XposedModuleInterface

/** LSPosed (libxposed API 102) entry: only logs; scope is listed in META-INF/xposed/scope.list. */
class RoseModule : XposedModule() {
    override fun onModuleLoaded(param: XposedModuleInterface.ModuleLoadedParam) {
        log(Log.INFO, TAG, "module loaded in ${param.processName}")
    }

    override fun onPackageLoaded(param: XposedModuleInterface.PackageLoadedParam) {
        log(Log.INFO, TAG, "package loaded: ${param.packageName}")
    }

    private companion object {
        const val TAG = "OpenRoseXposed"
    }
}
