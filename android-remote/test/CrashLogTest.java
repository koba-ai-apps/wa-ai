import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;
import io.github.kobaaiapps.waai.core.CrashLog;

/** 落ちた記録の試験（本当にスレッドを落として見る）。args＝App.java・RemoteActivity.java・AndroidManifest.xml.in。 */
public class CrashLogTest {
    static int n;

    static void ok(boolean b, String what) {
        n++;
        if (!b) throw new AssertionError(what);
    }

    static String text(String path) throws Exception {
        return new String(Files.readAllBytes(Paths.get(path)), StandardCharsets.UTF_8);
    }

    static void crash(final RuntimeException e) throws Exception {
        Thread t = new Thread(new Runnable() {
            public void run() {
                throw e;
            }
        });
        t.start();
        t.join();
    }

    public static void main(String[] args) throws Exception {
        File f = File.createTempFile("crash", ".txt");
        ok(f.delete(), "空から");
        ok(CrashLog.read(f).isEmpty(), "無い時は空");
        final int[] passed = {0};
        Thread.setDefaultUncaughtExceptionHandler(new Thread.UncaughtExceptionHandler() {
            public void uncaughtException(Thread t, Throwable e) {
                passed[0]++;
            }
        });
        CrashLog.install(f, "1.0.17 / Android 16 / test");
        CrashLog.install(f, "二度目は効かない");
        crash(new IllegalStateException("ひみつの会話 D:/people/someone", new NullPointerException("ひみつの原因")));
        String s = CrashLog.read(f);
        ok(passed[0] == 1, "元の係へ 1 回だけ渡す");
        ok(s.contains("1.0.17 / Android 16 / test") && !s.contains("二度目"), "版と機種");
        ok(s.contains("java.lang.IllegalStateException") && s.contains("caused by java.lang.NullPointerException"), "例外の種類と原因");
        ok(s.contains("at CrashLogTest"), "落ちた場所");
        ok(!s.contains("ひみつ") && !s.contains("someone"), "例外の文は残さない");
        for (int i = 0; i < 4; i++) crash(new IllegalArgumentException("x" + i));
        s = CrashLog.read(f);
        ok(s.split("\n\n").length == 3, "新しい 3 回だけ");
        ok(!s.contains("IllegalStateException"), "古い物は消える");
        ok(f.delete(), "片付け");
        ok(text(args[0]).contains("CrashLog.install("), "入口で係を入れる");
        ok(text(args[1]).contains("CrashLog.read("), "アプリ情報に出す");
        ok(text(args[2]).contains("remote.App\"") || text(args[2]).contains(".App\""), "manifest が入口を使う");
        System.out.println("CrashLogTest ok（" + n + "）");
    }
}
