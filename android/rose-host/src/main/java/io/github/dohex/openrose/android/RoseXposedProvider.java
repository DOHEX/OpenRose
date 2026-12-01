package io.github.dohex.openrose.android;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.os.IBinder;
import android.util.Log;
import io.github.libxposed.service.IXposedService;

/**
 * Where the LSPosed framework hands the app its service when the module is enabled
 * (libxposed API 102: a {@code call} with {@link IXposedService#SEND_BINDER} on the authority
 * {@code <applicationId>.XposedService}), the way libxposed's own {@code XposedProvider} takes
 * it. {@link RoseHost} writes the hooks' remote preferences through it.
 */
public final class RoseXposedProvider extends ContentProvider {
    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public Bundle call(String method, String arg, Bundle extras) {
        if (!IXposedService.SEND_BINDER.equals(method) || extras == null) return null;
        IBinder binder = extras.getBinder("binder");
        RoseHost host = RoseHost.get();
        Log.i(RoseHost.TAG, "LSPosed service " + (binder == null ? "missing" : "received"));
        if (binder != null && host != null) host.xposedBound(IXposedService.Stub.asInterface(binder));
        return new Bundle();
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection, String[] selectionArgs, String sortOrder) {
        return null;
    }

    @Override
    public String getType(Uri uri) {
        return null;
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        return null;
    }

    @Override
    public int delete(Uri uri, String selection, String[] selectionArgs) {
        return 0;
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] selectionArgs) {
        return 0;
    }
}
