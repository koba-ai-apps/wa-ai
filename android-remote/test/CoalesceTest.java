import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.List;

import io.github.kobaaiapps.waai.core.Coalesce;

/** 待ちの印（core/Coalesce）の試験: 待ちの間に画面を離れて積んだ処理が消えても、戻った後にまた走る。 */
public class CoalesceTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    /** 画面側の約束: 待ちの処理をまとめて消す onStop は、印も戻す（args[0]＝RemoteActivity.java）。 */
    static void screen(String source) throws Exception {
        String s = new String(Files.readAllBytes(Paths.get(source)), StandardCharsets.UTF_8);
        int from = s.indexOf("protected void onStop()");
        eq(true, from >= 0, "onStop がある");
        String body = s.substring(from, s.indexOf("\n    }", from));
        int clear = body.indexOf("h.removeCallbacksAndMessages(null)");
        eq(true, clear >= 0 && body.indexOf("emboldenLater.dropped()", clear) > clear, "onStop で待ちを消した後に emboldenLater.dropped()");
    }

    public static void main(String[] args) throws Exception {
        screen(args[0]);
        final Coalesce later = new Coalesce();
        final List<Runnable> queue = new ArrayList<>();   // Handler の代わり
        final int[] ran = {0};
        final Runnable work = new Runnable() {
            public void run() {
                later.ran();
                ran[0]++;
            }
        };
        Runnable layout = new Runnable() {
            public void run() {
                if (later.ask()) queue.add(work);
            }
        };
        layout.run();
        layout.run();
        eq(1, queue.size(), "待ちの間は 1 回だけ積む");
        queue.remove(0).run();
        eq(1, ran[0], "走った");
        layout.run();
        eq(1, queue.size(), "走った後はまた積める");
        queue.clear();        // onStop の removeCallbacksAndMessages(null) が待ちの間に当たった
        later.dropped();
        layout.run();
        eq(1, queue.size(), "戻った後もまた積める（印が残らない）");
        queue.remove(0).run();
        eq(2, ran[0], "また走る");
        System.out.println("CoalesceTest ok（" + n + "）");
    }
}
