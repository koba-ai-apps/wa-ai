package io.github.kobaaiapps.waai.core;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

/**
 * アプリが落ちた記録。端末の中にだけ残し、自分からは送らない（設定の「アプリ情報」で見て、写せる）。
 * 残すのは時刻・版・機種・例外の種類・落ちた場所だけ。例外の文（getMessage）は会話の中身や道が混ざりうるので書かない。
 */
public final class CrashLog {
    private CrashLog() {
    }

    /** 残す数（新しい順）。 */
    static final int KEEP = 3;
    static final int FRAMES = 14, CAUSES = 3;
    private static final String SEP = "\n\n";
    private static boolean installed;

    /** 落ちた時に file へ残してから、今までの担当（Android の「停止しました」）へ渡す。何度呼んでも 1 回だけ。head＝版と機種。 */
    public static synchronized void install(final File file, final String head) {
        if (installed) return;
        installed = true;
        final Thread.UncaughtExceptionHandler before = Thread.getDefaultUncaughtExceptionHandler();
        Thread.setDefaultUncaughtExceptionHandler(new Thread.UncaughtExceptionHandler() {
            public void uncaughtException(Thread t, Throwable e) {
                try {
                    write(file, entry(new SimpleDateFormat("yyyy-MM-dd HH:mm:ss Z", Locale.US).format(new Date()), head, e));
                } catch (Throwable ignored) {   // 記録の失敗で、元の落ち方を変えない
                }
                if (before != null) before.uncaughtException(t, e);
            }
        });
    }

    /** 1 回分の字。 */
    static String entry(String when, String head, Throwable e) {
        StringBuilder b = new StringBuilder(when).append('\n').append(head);
        Throwable c = e;
        for (int i = 0; c != null && i < CAUSES; i++, c = c.getCause()) {
            b.append('\n').append(i == 0 ? "" : "caused by ").append(c.getClass().getName());
            StackTraceElement[] st = c.getStackTrace();
            for (int k = 0; k < st.length && k < FRAMES; k++) b.append("\n  at ").append(st[k]);
        }
        return b.toString();
    }

    static void write(File file, String entry) throws IOException {
        String old = read(file);
        StringBuilder b = new StringBuilder(entry);
        String[] past = old.isEmpty() ? new String[0] : old.split(SEP);
        for (int i = 0; i < past.length && i < KEEP - 1; i++) b.append(SEP).append(past[i]);
        Files.write(file.toPath(), b.toString().getBytes(StandardCharsets.UTF_8));
    }

    /** 残っている記録（新しい順・無い／読めない＝空）。 */
    public static String read(File file) {
        try {
            return file.isFile() ? new String(Files.readAllBytes(file.toPath()), StandardCharsets.UTF_8) : "";
        } catch (IOException | RuntimeException e) {
            return "";
        }
    }
}
