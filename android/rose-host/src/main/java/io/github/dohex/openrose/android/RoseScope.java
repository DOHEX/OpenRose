package io.github.dohex.openrose.android;

import android.content.Context;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageManager;
import android.os.RemoteException;
import android.util.Log;
import io.github.libxposed.service.IXposedService;
import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.TimeUnit;
import java.util.regex.Pattern;

/**
 * Restarts the apps the LSPosed module is injected into (its scope), so they load the module
 * again: what force-stopping them in LSPosed's manager or rebooting does. For when a hot reload
 * did not take (docs/architecture.md 12.5). Ending another app's processes takes root, so the
 * processes are killed through {@code su}; the system starts the persistent ones (Bluetooth,
 * SystemUI) again at once and the others when they are next needed. Off the main thread: su
 * waits for the user to grant root.
 */
final class RoseScope {
    private static final String TAG = RoseHost.TAG;
    /** The module's static scope, in the APK root (META-INF/xposed/scope.list). */
    private static final String SCOPE_LIST = "META-INF/xposed/scope.list";
    private static final Pattern PACKAGE = Pattern.compile("[A-Za-z0-9_]+(\\.[A-Za-z0-9_]+)+");
    private static final long SU_TIMEOUT_S = 60;
    /** What {@link #restart} answers when su is missing or the user refused it. */
    static final String NO_ROOT = "root";

    private RoseScope() {}

    /**
     * The scope as package and label pairs, flattened: LSPosed's while its service is bound
     * (the user may have changed it), else the module's static one. A label is null where the
     * package is not visible to the app.
     */
    static String[] apps(Context app, IXposedService xposed) {
        List<String> packages = null;
        if (xposed != null) {
            try {
                packages = xposed.getScope();
            } catch (RemoteException | RuntimeException e) {
                Log.w(TAG, "LSPosed scope", e);
            }
        }
        if (packages == null) packages = staticScope();
        PackageManager pm = app.getPackageManager();
        List<String> out = new ArrayList<>();
        for (String name : packages) {
            if (name == null || name.equals(app.getPackageName()) || !PACKAGE.matcher(name).matches()) continue;
            String label = null;
            try {
                ApplicationInfo info = pm.getApplicationInfo(name, 0);
                label = String.valueOf(pm.getApplicationLabel(info));
            } catch (PackageManager.NameNotFoundException e) {
                // Not visible to the app, or not on this system: its package name stands in.
            }
            out.add(name);
            out.add(label);
        }
        return out.toArray(new String[0]);
    }

    private static List<String> staticScope() {
        List<String> out = new ArrayList<>();
        ClassLoader loader = RoseScope.class.getClassLoader();
        try (InputStream in = loader == null ? null : loader.getResourceAsStream(SCOPE_LIST)) {
            if (in == null) return out;
            BufferedReader lines = new BufferedReader(new InputStreamReader(in, StandardCharsets.UTF_8));
            for (String line; (line = lines.readLine()) != null; ) {
                line = line.trim();
                if (!line.isEmpty() && !line.startsWith("#")) out.add(line);
            }
        } catch (IOException e) {
            Log.w(TAG, "static scope", e);
        }
        return out;
    }

    /**
     * Kills every process of these packages (the package's own and its {@code :name} ones) as
     * root. Returns null when su ran the script, {@link #NO_ROOT} when there is no root or it was
     * refused, else why it failed. A package with no running process is not an error.
     */
    static String restart(String[] packages) {
        StringBuilder names = new StringBuilder();
        for (String name : packages) {
            // Into a shell script: anything but a package name stays out.
            if (!PACKAGE.matcher(name).matches()) return "not a package name: " + name;
            if (names.length() > 0) names.append('|');
            names.append(name).append('|').append(name).append(":*");
        }
        if (names.length() == 0) return null;
        String script = "ps -A -o PID,NAME | while read -r pid name; do case \"$name\" in "
                + names + ") kill -9 \"$pid\" && echo \"$name\";; esac; done; exit 0";
        Process su;
        try {
            su = new ProcessBuilder("su", "-c", script).redirectErrorStream(true).start();
        } catch (IOException e) {
            Log.w(TAG, "no su", e);
            return NO_ROOT;
        }
        try {
            su.getOutputStream().close();
            StringBuilder out = new StringBuilder();
            try (BufferedReader lines = new BufferedReader(
                    new InputStreamReader(su.getInputStream(), StandardCharsets.UTF_8))) {
                for (String line; (line = lines.readLine()) != null; ) out.append(line).append(' ');
            }
            if (!su.waitFor(SU_TIMEOUT_S, TimeUnit.SECONDS)) {
                su.destroy();
                return NO_ROOT;
            }
            int exit = su.exitValue();
            Log.i(TAG, "scope restart: exit " + exit + ", killed " + out.toString().trim());
            return exit == 0 ? null : NO_ROOT;
        } catch (IOException e) {
            return String.valueOf(e.getMessage());
        } catch (InterruptedException e) {
            su.destroy();
            Thread.currentThread().interrupt();
            return "interrupted";
        }
    }
}
