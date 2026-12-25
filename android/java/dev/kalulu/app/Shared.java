package dev.kalulu.app;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileNotFoundException;

/** Dà alle altre app le immagini e i video che si condividono: solo quelle in `cache/condivisi`, solo da leggere. */
public final class Shared extends ContentProvider {
    static Uri of(File file) {
        return Uri.parse("content://dev.kalulu.app.condivisi/" + Uri.encode(file.getName()));
    }

    static String kind(String name) {
        return name.endsWith(".apk") ? "application/vnd.android.package-archive" : name.endsWith(".mp4") ? "video/mp4" : "image/png";
    }

    private File file(Uri uri) {
        // Conta solo il nome: niente cartelle, quindi non si esce da qui.
        return new File(new File(getContext().getCacheDir(), "condivisi"), new File(uri.getLastPathSegment()).getName());
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        return ParcelFileDescriptor.open(file(uri), ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public Cursor query(Uri uri, String[] columns, String where, String[] with, String order) {
        MatrixCursor rows = new MatrixCursor(new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE});
        rows.addRow(new Object[] {file(uri).getName(), file(uri).length()});
        return rows;
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public String getType(Uri uri) {
        return kind(uri.getLastPathSegment());
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        return null;
    }

    @Override
    public int delete(Uri uri, String where, String[] with) {
        return 0;
    }

    @Override
    public int update(Uri uri, ContentValues values, String where, String[] with) {
        return 0;
    }
}
