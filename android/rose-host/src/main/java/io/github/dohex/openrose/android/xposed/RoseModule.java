package io.github.dohex.openrose.android.xposed;

import android.util.Log;
import io.github.libxposed.api.XposedInterface;
import io.github.libxposed.api.XposedModule;
import io.github.libxposed.api.XposedModuleInterface;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.CopyOnWriteArrayList;

/**
 * The LSPosed entry (libxposed API 102; docs/architecture.md 5). Its scope is
 * META-INF/xposed/scope.list. A hook that cannot be placed is logged and skipped: the system
 * component keeps running as if the module were not there.
 *
 * <p>An app update reloads the module in the running processes ({@code autoHotReload} in
 * module.prop): the old generation undoes what it registered outside its hooks
 * ({@link #retire}) and hands {@link #kept} on; the new one drops the old hooks and installs its
 * own on the package and objects it was handed, since the package callbacks do not run again.
 */
public final class RoseModule extends XposedModule {
    static final String TAG = "OpenRoseHook";
    private static final String PACKAGE = "package";
    private static final String LOADER = "loader";

    /**
     * What one generation hands the next: framework and target-process objects only (the
     * package's class loader, objects of its classes, java.util collections of them), never an
     * object of the module's own classes, which would keep the old generation alive.
     */
    private Map<String, Object> kept = new ConcurrentHashMap<>();
    /** Undoes what this generation registered outside its hooks; run when it is retired. */
    private final List<Runnable> retire = new CopyOnWriteArrayList<>();

    @Override
    public void onPackageLoaded(XposedModuleInterface.PackageLoadedParam param) {
        if (!param.isFirstPackage()) return;
        kept.put(PACKAGE, param.getPackageName());
        kept.put(LOADER, param.getDefaultClassLoader());
        install(param.getPackageName(), param.getDefaultClassLoader());
    }

    @Override
    public boolean onHotReloading(XposedModuleInterface.HotReloadingParam param) {
        for (Runnable undo : retire) {
            try {
                undo.run();
            } catch (RuntimeException e) {
                log(Log.WARN, TAG, "not undone before the reload", e);
            }
        }
        retire.clear();
        param.setSavedInstanceState(kept);
        return true;
    }

    @Override
    public void onHotReloaded(XposedModuleInterface.HotReloadedParam param) {
        param.getOldHookHandles().forEach(XposedInterface.HookHandle::unhook);
        Object saved = param.getSavedInstanceState();
        if (saved instanceof Map) {
            Map<String, Object> restored = new ConcurrentHashMap<>();
            ((Map<?, ?>) saved).forEach((key, value) -> restored.put((String) key, value));
            kept = restored;
        }
        Object name = kept.get(PACKAGE);
        Object loader = kept.get(LOADER);
        if (!(name instanceof String) || !(loader instanceof ClassLoader)) return;
        install((String) name, (ClassLoader) loader);
        log(Log.INFO, TAG, "hooks of " + name + " reloaded");
    }

    /** Objects this process's hooks carry from one generation to the next ({@link #kept}). */
    Map<String, Object> kept() {
        return kept;
    }

    /** Runs {@code undo} when this generation is retired by a hot reload. */
    void retire(Runnable undo) {
        retire.add(undo);
    }

    private void install(String name, ClassLoader loader) {
        try {
            switch (name) {
                case "com.android.bluetooth":
                    try {
                        BluetoothWake.install(this, loader);
                    } catch (ReflectiveOperationException e) {
                        log(Log.ERROR, TAG, "audio link wake skipped", e);
                    }
                    BluetoothAudioLink.install(this, loader);
                    break;
                case "com.android.systemui":
                    SystemUiFocus.install(this, loader);
                    break;
                case "com.xiaomi.bluetooth":
                    XiaomiHeadset.install(this, loader, new Disguise(this));
                    break;
                case "com.milink.service":
                    MilinkHeadset.install(this, loader, new Disguise(this));
                    break;
                default:
                    break;
            }
        } catch (Throwable e) {
            log(Log.ERROR, TAG, "hooks of " + name + " skipped", e);
        }
    }
}
