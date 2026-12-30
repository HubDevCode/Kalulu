package dev.kalulu.app;

import android.content.ContentResolver;
import android.content.Context;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Una cartella scelta da chi usa il telefono, dove portare le copie. Funziona anche a finestra chiusa. */
final class Folder {
    private static final int BOTH = Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION;

    private Folder() {}

    /** Il permesso resta anche riaccendendo il telefono. Risponde con indirizzo e nome. */
    static String keep(Context context, Uri tree) {
        try {
            context.getContentResolver().takePersistableUriPermission(tree, BOTH);
        } catch (SecurityException e) {
            android.util.Log.e("Kalulu", "tree", e);
            return "[]";
        }
        String name = null;
        try (Cursor row = context.getContentResolver().query(top(tree), new String[] {Document.COLUMN_DISPLAY_NAME}, null, null, null)) {
            name = row != null && row.moveToFirst() ? row.getString(0) : null;
        } catch (RuntimeException e) {
            android.util.Log.e("Kalulu", "tree", e);
        }
        return new JSONArray().put(tree.toString()).put(name == null ? tree.getLastPathSegment() : name).toString();
    }

    static String forget(Context context, String tree) {
        context.getContentResolver().releasePersistableUriPermission(Uri.parse(tree), BOTH);
        return "ok";
    }

    private static Uri top(Uri tree) {
        return DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree));
    }

    static String list(Context context, String text) throws JSONException {
        Uri tree = Uri.parse(text);
        Uri inside = DocumentsContract.buildChildDocumentsUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree));
        String[] about = {Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_SIZE, Document.COLUMN_LAST_MODIFIED, Document.COLUMN_MIME_TYPE};
        JSONArray all = new JSONArray();
        try (Cursor row = context.getContentResolver().query(inside, about, null, null, null)) {
            while (row != null && row.moveToNext()) {
                if (row.getString(1) != null && !Document.MIME_TYPE_DIR.equals(row.getString(4))) {
                    all.put(new JSONObject()
                            .put("uri", DocumentsContract.buildDocumentUriUsingTree(tree, row.getString(0)).toString())
                            .put("name", row.getString(1))
                            .put("size", row.getLong(2))
                            .put("at", row.getLong(3)));
                }
            }
        }
        return all.toString();
    }

    private static Uri find(Context context, String tree, String name) throws JSONException {
        JSONArray all = new JSONArray(list(context, tree));
        for (int i = 0; i < all.length(); i++) {
            if (all.getJSONObject(i).getString("name").equals(name)) {
                return Uri.parse(all.getJSONObject(i).getString("uri"));
            }
        }
        return null;
    }

    /** Una copia a metà non resta: sembrerebbe buona. */
    static String put(Context context, String tree, String from, String name) throws Exception {
        ContentResolver files = context.getContentResolver();
        Uri file = find(context, tree, name);
        if (file == null) {
            file = DocumentsContract.createDocument(files, top(Uri.parse(tree)), "application/zip", name);
        }
        if (file == null) {
            return "";
        }
        try (InputStream in = new FileInputStream(from); OutputStream out = files.openOutputStream(file, "wt")) {
            Main.copy(in, out);
        } catch (IOException | RuntimeException e) {
            DocumentsContract.deleteDocument(files, file);
            throw e;
        }
        return "ok";
    }

    static String remove(Context context, String tree, String name) throws Exception {
        Uri file = find(context, tree, name);
        return file != null && DocumentsContract.deleteDocument(context.getContentResolver(), file) ? "ok" : "";
    }

    /** Rust vuole un file vero: una nella nostra cache, sempre la stessa. */
    static String bring(Context context, String uri) throws IOException {
        File copy = new File(context.getCacheDir(), "copia.zip");
        try (InputStream in = context.getContentResolver().openInputStream(Uri.parse(uri)); OutputStream out = new FileOutputStream(copy)) {
            Main.copy(in, out);
        }
        return copy.getPath();
    }
}
