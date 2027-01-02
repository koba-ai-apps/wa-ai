package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.content.ActivityNotFoundException;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.os.Environment;
import android.provider.MediaStore;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.OutputStream;

import io.github.kobaaiapps.waai.core.Objs;

/**
 * 受け取った物を端末へ出す（開く＝端末のアプリへ渡す・保存＝写真の置き場）。どちらも押した時だけ・HTML はアプリの中で動かさない。
 */
final class ObjFiles {
    private ObjFiles() {
    }

    private static final int KEEP_FILES = 24;

    /** 開く用に cacheDir/objs/ へ書く（同じ物は上書き・多くなれば古い物から消す）。書けた File か null。 */
    static File stage(Context c, Objs.Entry e) {
        File dir = new File(c.getCacheDir(), "objs");
        if (!dir.isDirectory() && !dir.mkdirs()) return null;
        File[] old = dir.listFiles();
        if (old != null && old.length >= KEEP_FILES) {
            java.util.Arrays.sort(old, new java.util.Comparator<File>() {
                public int compare(File a, File b) {
                    return Long.compare(a.lastModified(), b.lastModified());
                }
            });
            for (int i = 0; i < old.length - KEEP_FILES + 1; i++) //noinspection ResultOfMethodCallIgnored
                old[i].delete();
        }
        File f = new File(dir, e.oid + "." + Objs.ext(e.kind, e.name));
        try (FileOutputStream o = new FileOutputStream(f)) {
            o.write(e.kind == 'h' ? Objs.htmlGuard(e.data) : e.data);   // HTML は頭にスクリプト・外への読み込みを止める CSP を差し込む
        } catch (IOException ex) {
            return null;
        }
        ObjProvider.show(f.getName(), Objs.saveName(e.kind, e.name));
        return f;
    }

    /** 結果（開けた＝null・開けない時は短い訳）を主のスレッドで受ける。 */
    interface Result {
        void done(String err);
    }

    /** 端末のアプリで開く（押した時だけ）。ファイルへ書くのは裏のスレッド（20MB の PDF でも画面を止めない）・アプリへ渡すのは主のスレッド。 */
    static void openAsync(final Context c, final Objs.Entry e, final Result r) {
        ObjImages.bg(new Runnable() {
            public void run() {
                final File f = stage(c, e);
                ObjImages.main(new Runnable() {
                    public void run() {
                        r.done(f == null ? Msg.t("objf.cant_place") : launch(c, e, f));
                    }
                });
            }
        });
    }

    /** 保存（写真の置き場）も裏のスレッドで。 */
    static void saveAsync(final Context c, final Objs.Entry e, final Result r) {
        ObjImages.bg(new Runnable() {
            public void run() {
                final String err = saveImage(c, e);
                ObjImages.main(new Runnable() {
                    public void run() {
                        r.done(err);
                    }
                });
            }
        });
    }

    /** ダウンロードの置き場（Download/Wa-Ai）へ保存する（裏のスレッドで書き込み、結果は主のスレッドで返す）。 */
    static void saveDocAsync(final Context c, final Objs.Entry e, final Result r) {
        ObjImages.bg(new Runnable() {
            public void run() {
                final String err = saveDoc(c, e);
                ObjImages.main(new Runnable() {
                    public void run() {
                        r.done(err);
                    }
                });
            }
        });
    }

    /** 書いた File を端末のアプリへ渡す（主のスレッド）。開けたら null・開けない時は短い訳。 */
    static String launch(Context c, Objs.Entry e, File f) {
        Uri u = new Uri.Builder().scheme(ContentResolver.SCHEME_CONTENT).authority(ObjProvider.AUTH).appendPath(f.getName()).build();
        Intent i = new Intent(Intent.ACTION_VIEW);
        i.setDataAndType(u, Objs.mime(e.kind, e.name));
        i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_ACTIVITY_NEW_TASK);
        try {
            c.startActivity(i);
            return null;
        } catch (ActivityNotFoundException ex) {
            return Msg.t("objf.no_app");
        } catch (SecurityException ex) {
            return Msg.t("objf.cant_open");
        }
    }

    /** Markdown を端末のダウンロード（Download/Wa-Ai）へ保存する（読む画面の「保存」）。保存できたら null・できない時は短い訳。 */
    static String saveDoc(Context c, Objs.Entry e) {
        ContentValues v = new ContentValues();
        v.put(MediaStore.MediaColumns.DISPLAY_NAME, Objs.saveName(e.kind, e.name));
        v.put(MediaStore.MediaColumns.MIME_TYPE, Objs.mime(e.kind, e.name));
        v.put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/Wa-Ai");
        v.put(MediaStore.MediaColumns.IS_PENDING, 1);
        ContentResolver r = c.getContentResolver();
        Uri u = null;
        try {
            u = r.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, v);
            if (u == null) return Msg.t("objf.cant_save");
            try (OutputStream o = r.openOutputStream(u)) {
                if (o == null) throw new IOException("none");
                o.write(e.data);
            }
            ContentValues done = new ContentValues();
            done.put(MediaStore.MediaColumns.IS_PENDING, 0);
            r.update(u, done, null, null);
            return null;
        } catch (IOException | RuntimeException ex) {
            if (u != null) try {
                r.delete(u, null, null);
            } catch (RuntimeException ignored) {
            }
            return Msg.t("objf.cant_save");
        }
    }

    /** 画像を写真の置き場（Pictures/Wa-Ai）へ保存する。保存できたら null・できない時は短い訳。 */
    static String saveImage(Context c, Objs.Entry e) {
        ContentValues v = new ContentValues();
        v.put(MediaStore.MediaColumns.DISPLAY_NAME, Objs.saveName(e.kind, e.name));
        v.put(MediaStore.MediaColumns.MIME_TYPE, Objs.mime(e.kind, e.name));
        v.put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_PICTURES + "/Wa-Ai");
        v.put(MediaStore.MediaColumns.IS_PENDING, 1);
        ContentResolver r = c.getContentResolver();
        Uri u = null;
        try {
            u = r.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, v);
            if (u == null) return Msg.t("objf.cant_save");
            try (OutputStream o = r.openOutputStream(u)) {
                if (o == null) throw new IOException("none");
                o.write(e.data);
            }
            ContentValues done = new ContentValues();
            done.put(MediaStore.MediaColumns.IS_PENDING, 0);
            r.update(u, done, null, null);
            return null;
        } catch (IOException | RuntimeException ex) {
            if (u != null) try {
                r.delete(u, null, null);
            } catch (RuntimeException ignored) {
            }
            return Msg.t("objf.cant_save");
        }
    }
}
