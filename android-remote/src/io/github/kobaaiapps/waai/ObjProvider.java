package io.github.kobaaiapps.waai;

import android.content.ContentProvider;
import android.content.Context;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;

import java.io.File;
import java.io.FileNotFoundException;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.regex.Pattern;

/**
 * 受け取った物（PDF・HTML）を端末のアプリへ渡すための読み出し専用の口（content://io.github.kobaaiapps.waai.objs/<oid>.<拡張子>）。
 * 渡すのは「開く」を押した時に ObjFiles が cacheDir/objs/ へ書いた物だけ・名前の形が決まっていて（12 桁の 16 進＋許す拡張子）、
 * 外へは公開しない（exported なし・開く先のアプリへは 1 回ごとの読む許し FLAG_GRANT_READ_URI_PERMISSION だけ）。
 */
public final class ObjProvider extends ContentProvider {
    static final String AUTH = io.github.kobaaiapps.waai.core.Defaults.APP_ID + ".objs";   // manifest の authorities（組む時のアプリ ID の頭）と同じ。私たちの組み方は前と同じ io.github.kobaaiapps.waai.objs
    private static final Pattern NAME = Pattern.compile("[0-9a-f]{12}\\.(png|jpg|jpeg|gif|webp|md|html|pdf|apk|zip|txt|csv|json|log)");
    /** ファイルの名前 → 相手のアプリに見せる名前（無ければファイルの名前）。 */
    private static final Map<String, String> SHOW = new ConcurrentHashMap<>();

    static void show(String file, String shownName) {
        SHOW.put(file, shownName);
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    private File file(Uri uri) throws FileNotFoundException {
        String seg = uri == null ? null : uri.getLastPathSegment();
        Context c = getContext();
        if (seg == null || c == null || !NAME.matcher(seg).matches() || uri.getPathSegments().size() != 1) throw new FileNotFoundException("name");
        File dir = new File(c.getCacheDir(), "objs");
        File f = new File(dir, seg);
        try {
            if (!f.getCanonicalPath().startsWith(dir.getCanonicalPath() + File.separator) || !f.isFile()) throw new FileNotFoundException("none");
        } catch (java.io.IOException e) {
            throw new FileNotFoundException("path");
        }
        return f;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        if (!"r".equals(mode)) throw new SecurityException("read only");
        return ParcelFileDescriptor.open(file(uri), ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection, String[] selectionArgs, String sortOrder) {
        try {
            File f = file(uri);
            String shown = SHOW.get(f.getName());
            MatrixCursor c = new MatrixCursor(new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE});
            c.addRow(new Object[]{shown == null ? f.getName() : shown, f.length()});
            return c;
        } catch (FileNotFoundException e) {
            return null;
        }
    }

    @Override
    public String getType(Uri uri) {
        String seg = uri == null ? "" : String.valueOf(uri.getLastPathSegment());
        if (seg.endsWith(".pdf")) return "application/pdf";
        if (seg.endsWith(".html")) return "text/html";
        if (seg.endsWith(".md")) return "text/markdown";
        if (!io.github.kobaaiapps.waai.core.Objs.fileExt(seg).isEmpty()) return io.github.kobaaiapps.waai.core.Objs.mime('f', seg);
        if (seg.endsWith(".jpg") || seg.endsWith(".jpeg")) return "image/jpeg";
        if (seg.endsWith(".gif")) return "image/gif";
        if (seg.endsWith(".webp")) return "image/webp";
        return "image/png";
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        throw new UnsupportedOperationException();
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
