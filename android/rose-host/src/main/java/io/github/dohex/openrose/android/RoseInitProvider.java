package io.github.dohex.openrose.android;

import android.app.Application;
import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.net.Uri;

/**
 * Runs when the process starts, before any activity or service: the one place that sees
 * every start of the process. Answers no queries.
 */
public final class RoseInitProvider extends ContentProvider {
    @Override
    public boolean onCreate() {
        Application app = (Application) getContext().getApplicationContext();
        RoseBle.attach(app);
        RoseNative.init(app);
        RoseHost.start(app);
        return true;
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection, String[] args, String sort) {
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
    public int delete(Uri uri, String selection, String[] args) {
        return 0;
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] args) {
        return 0;
    }
}
