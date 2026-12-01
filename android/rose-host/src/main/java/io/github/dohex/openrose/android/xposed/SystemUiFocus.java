package io.github.dohex.openrose.android.xposed;

import android.content.Context;
import android.util.Log;
import io.github.libxposed.api.XposedInterface;
import io.github.libxposed.api.XposedModule;
import java.lang.reflect.Method;

/**
 * In {@code com.android.systemui}: lets OpenRose's notification show as a focus notification
 * / super island without Xiaomi's review (docs/architecture.md 6.4). The check lives in the
 * SystemUI plugin ({@code miui.systemui.plugin}), which SystemUI loads with its own class
 * loader, so the hook goes on when SystemUI creates a plugin's context. There, a template
 * focus notification passes when {@code NotificationSettingsManager.canPassXMSPermission}
 * says so; it answers true for OpenRose's package only.
 */
final class SystemUiFocus {
    private static final String PLUGIN_FACTORY = "com.android.systemui.shared.plugins.PluginInstance$PluginFactory";
    private static final String SETTINGS_MANAGER = "miui.systemui.notification.NotificationSettingsManager";
    private static final String PASS = "canPassXMSPermission";

    private SystemUiFocus() {}

    static void install(XposedModule module, ClassLoader loader) throws ReflectiveOperationException {
        Method create = Class.forName(PLUGIN_FACTORY, false, loader).getDeclaredMethod("createPluginContext");
        String app = module.getModuleApplicationInfo().packageName;
        module.hook(create)
                .setExceptionMode(XposedInterface.ExceptionMode.PROTECTIVE)
                .intercept(chain -> {
                    Object context = chain.proceed();
                    if (context instanceof Context) passFocus(module, ((Context) context).getClassLoader(), app);
                    return context;
                });
        module.log(Log.INFO, RoseModule.TAG, "plugin watch installed");
    }

    /** In one plugin's class loader; the plugins without the class are not the notification one. */
    private static void passFocus(XposedModule module, ClassLoader plugin, String app) {
        Method pass;
        try {
            pass = Class.forName(SETTINGS_MANAGER, false, plugin).getDeclaredMethod(PASS, String.class);
        } catch (ReflectiveOperationException e) {
            return;
        }
        module.hook(pass)
                .setId(PASS)
                .setExceptionMode(XposedInterface.ExceptionMode.PROTECTIVE)
                .intercept(chain -> app.equals(chain.getArg(0)) ? Boolean.TRUE : chain.proceed());
        module.log(Log.INFO, RoseModule.TAG, "focus notifications pass for " + app);
    }
}
