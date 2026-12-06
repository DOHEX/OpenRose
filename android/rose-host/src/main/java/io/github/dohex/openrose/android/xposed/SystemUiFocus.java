package io.github.dohex.openrose.android.xposed;

import android.content.Context;
import android.util.Log;
import io.github.libxposed.api.XposedInterface;
import io.github.libxposed.api.XposedModule;
import java.lang.reflect.Method;
import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;

/**
 * In {@code com.android.systemui}: lets OpenRose's notification show as a focus notification
 * / super island without Xiaomi's review (docs/architecture.md 6.4). The check lives in the
 * SystemUI plugin ({@code miui.systemui.plugin}), which SystemUI loads with its own class
 * loader, so the hook goes on when SystemUI creates a plugin's context. There, a template
 * focus notification passes when {@code NotificationSettingsManager.canPassXMSPermission}
 * says so; it answers true for OpenRose's package only.
 *
 * <p>The notification plugin's class loader is kept ({@link RoseModule#kept}): after a hot reload
 * the plugin context already exists, so the hook goes straight into it.
 */
final class SystemUiFocus {
    private static final String PLUGIN_FACTORY = "com.android.systemui.shared.plugins.PluginInstance$PluginFactory";
    private static final String SETTINGS_MANAGER = "miui.systemui.notification.NotificationSettingsManager";
    private static final String PASS = "canPassXMSPermission";
    /** {@link RoseModule#kept}: the class loaders of the plugins that have the check. */
    private static final String KEPT_PLUGINS = "focus.plugins";

    private SystemUiFocus() {}

    @SuppressWarnings("unchecked")
    static void install(RoseModule module, ClassLoader loader) throws ReflectiveOperationException {
        Method create = Class.forName(PLUGIN_FACTORY, false, loader).getDeclaredMethod("createPluginContext");
        String app = module.getModuleApplicationInfo().packageName;
        List<ClassLoader> plugins = (List<ClassLoader>) module.kept()
                .computeIfAbsent(KEPT_PLUGINS, k -> new CopyOnWriteArrayList<ClassLoader>());
        module.hook(create)
                .setExceptionMode(XposedInterface.ExceptionMode.PROTECTIVE)
                .intercept(chain -> {
                    Object context = chain.proceed();
                    if (context instanceof Context) {
                        ClassLoader plugin = ((Context) context).getClassLoader();
                        if (passFocus(module, plugin, app) && !plugins.contains(plugin)) plugins.add(plugin);
                    }
                    return context;
                });
        for (ClassLoader plugin : plugins) passFocus(module, plugin, app);
        module.log(Log.INFO, RoseModule.TAG, "plugin watch installed");
    }

    /**
     * In one plugin's class loader; the plugins without the class are not the notification one.
     * True when the hook went on.
     */
    private static boolean passFocus(XposedModule module, ClassLoader plugin, String app) {
        Method pass;
        try {
            pass = Class.forName(SETTINGS_MANAGER, false, plugin).getDeclaredMethod(PASS, String.class);
        } catch (ReflectiveOperationException e) {
            return false;
        }
        module.hook(pass)
                .setId(PASS)
                .setExceptionMode(XposedInterface.ExceptionMode.PROTECTIVE)
                .intercept(chain -> app.equals(chain.getArg(0)) ? Boolean.TRUE : chain.proceed());
        module.log(Log.INFO, RoseModule.TAG, "focus notifications pass for " + app);
        return true;
    }
}
