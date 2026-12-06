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
import java.util.Arrays;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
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
    /**
     * What {@link #restart} answers first when there is no su to run: no root, or a root that
     * hides su from apps it has not granted (KernelSU, APatch), which asks the user nothing.
     */
    static final String NO_SU = "nosu";
    /** What {@link #restart} answers first when su refused (Magisk's prompt denied) or did not answer. */
    static final String DENIED = "denied";
    /** How a package came out of a restart: its processes ended and the system started it again. */
    static final String RESTARTED = "restarted";
    /** Its processes ended; the system starts it when it is next needed. */
    static final String STOPPED = "stopped";
    /** It had no process to end: it loads the module when it next starts. */
    static final String NOT_RUNNING = "notRunning";
    /** Some of its processes could not be ended, or outlived a kill that reported success. */
    static final String PARTIAL = "partial";
    /** How long the system gets to start the ended packages again before they are looked for. */
    private static final int SETTLE_S = 2;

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
     * root, waits {@link #SETTLE_S} seconds and looks which of them the system started again: a
     * package is restarted only by a process it did not have before, and one whose killed
     * process is still there is {@link #PARTIAL}.
     * The first element is null when su ran the script, else {@link #NO_SU}, {@link #DENIED} or
     * why it failed; after a null come package and state pairs ({@link #RESTARTED},
     * {@link #STOPPED}, {@link #NOT_RUNNING}, {@link #PARTIAL}), flattened.
     */
    static String[] restart(String[] packages) {
        StringBuilder list = new StringBuilder();
        for (String name : packages) {
            // Into a shell script: anything but a package name stays out.
            if (!PACKAGE.matcher(name).matches()) return new String[] {"not a package name: " + name};
            if (list.length() > 0) list.append(' ');
            list.append(name);
        }
        if (list.length() == 0) return new String[] {null};
        // The PIDs of $p's processes, one a line. The pattern opens with its own parenthesis, which
        // keeps a case inside $( ) unambiguous to every sh.
        String pids = "ps -A -o PID,NAME | while read -r pid name; do case \"$name\" in (\"$p\"|\"$p\":*) echo \"$pid\";; esac; done";
        // K <package> <failed> <ended PIDs…>, then A <package> <PIDs running after the wait…>, then END:
        // a su that refused never prints END. The PIDs tell a new process from an old one that
        // outlived its kill.
        String script = "t=0; for p in " + list + "; do ended=''; bad=0; for pid in $(" + pids + "); do"
                + " if kill -9 \"$pid\" 2>/dev/null; then ended=\"$ended $pid\"; else bad=$((bad+1)); fi; done;"
                + " [ -n \"$ended\" ] && t=1; echo \"K $p $bad$ended\"; done;"
                + " [ \"$t\" -gt 0 ] && sleep " + SETTLE_S + ";"
                + " for p in " + list + "; do echo \"A $p\" $(" + pids + "); done; echo END; exit 0";
        Process su;
        try {
            su = new ProcessBuilder("su", "-c", script).redirectErrorStream(true).start();
        } catch (IOException e) {
            Log.w(TAG, "no su", e);
            return new String[] {NO_SU};
        }
        try {
            su.getOutputStream().close();
            // The output is a few lines, well within the pipe: the wait comes first, so a root
            // prompt left unanswered ends at the timeout rather than blocking the read.
            if (!su.waitFor(SU_TIMEOUT_S, TimeUnit.SECONDS)) {
                su.destroy();
                return new String[] {DENIED};
            }
            Map<String, Set<String>> ended = new HashMap<>();
            Map<String, Integer> failed = new HashMap<>();
            Map<String, Set<String>> after = new HashMap<>();
            boolean finished = false;
            try (BufferedReader lines = new BufferedReader(
                    new InputStreamReader(su.getInputStream(), StandardCharsets.UTF_8))) {
                for (String line; (line = lines.readLine()) != null; ) {
                    String[] words = line.trim().split("\\s+");
                    try {
                        if (words.length >= 3 && words[0].equals("K")) {
                            failed.put(words[1], Integer.parseInt(words[2]));
                            ended.put(words[1], new HashSet<>(Arrays.asList(words).subList(3, words.length)));
                        } else if (words.length >= 2 && words[0].equals("A")) {
                            after.put(words[1], new HashSet<>(Arrays.asList(words).subList(2, words.length)));
                        } else if (words.length == 1 && words[0].equals("END")) {
                            finished = true;
                        }
                    } catch (NumberFormatException e) {
                        // Not a line of the script's: su's own words.
                    }
                }
            }
            int exit = su.exitValue();
            if (exit != 0 || !finished) {
                Log.i(TAG, "scope restart: exit " + exit + ", finished " + finished);
                return new String[] {DENIED};
            }
            String[] out = new String[1 + packages.length * 2];
            StringBuilder log = new StringBuilder("scope restart:");
            for (int i = 0; i < packages.length; i++) {
                String name = packages[i];
                Set<String> killed = ended.getOrDefault(name, new HashSet<>());
                int refused = failed.getOrDefault(name, 0);
                Set<String> running = after.getOrDefault(name, new HashSet<>());
                Set<String> survived = new HashSet<>(running);
                survived.retainAll(killed);
                Set<String> started = new HashSet<>(running);
                started.removeAll(killed);
                String state;
                if (killed.isEmpty() && refused == 0) state = NOT_RUNNING;
                // A kill that reported success but left the process running counts as failed.
                else if (refused > 0 || !survived.isEmpty()) state = PARTIAL;
                else if (!started.isEmpty()) state = RESTARTED;
                else state = STOPPED;
                out[1 + i * 2] = name;
                out[2 + i * 2] = state;
                log.append(' ').append(name).append(" killed ").append(killed).append(" failed ").append(refused)
                        .append(" after ").append(running).append(" -> ").append(state).append(';');
            }
            Log.i(TAG, log.toString());
            return out;
        } catch (IOException e) {
            return new String[] {String.valueOf(e.getMessage())};
        } catch (InterruptedException e) {
            su.destroy();
            Thread.currentThread().interrupt();
            return new String[] {"interrupted"};
        }
    }
}
