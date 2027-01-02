import io.github.kobaaiapps.waai.core.HintHold;

/**
 * 入力欄の案内文を替えてよいか（HintHold）の試験（javac と java だけ）。
 * 打っている間（変換中も）に会話の様子が替わる事象の列で、案内文＝欄の高さが動かないことを見る。
 */
public class HintHoldTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    public static void main(String[] a) {
        // 1 つずつ
        eq(true, HintHold.apply(true, false, false), "空の欄は今の様子の案内文");
        eq(false, HintHold.apply(false, false, false), "字がある間は替えない");
        eq(false, HintHold.apply(false, true, false), "変換中は替えない");
        eq(false, HintHold.apply(true, true, false), "変換中（空の扱いでも）は替えない");
        eq(true, HintHold.apply(false, false, true), "会話が替わった時は字があっても替える");
        eq(true, HintHold.apply(false, true, true), "会話が替わった時は変換中でも替える（前の会話の案内文を残さない）");

        // 事象の列: 空（案内文 A）→「あ」変換中 → PC が作業中に（案内文 B を出したい）→ 確定 → 送って空 → B
        String shown = "A";
        String want = "A";
        boolean empty = true, comp = false;
        if (HintHold.apply(empty, comp, false)) shown = want;
        eq("A", shown, "列1 空");
        empty = false;
        comp = true;   // 「あ」（未確定）
        if (HintHold.apply(empty, comp, false)) shown = want;
        eq("A", shown, "列2 変換中");
        want = "B";    // PC の会話の様子が替わった（毎秒の描き直し）
        if (HintHold.apply(empty, comp, false)) shown = want;
        eq("A", shown, "列3 変換中に様子が替わっても A のまま（欄の高さが動かない）");
        comp = false;  // 確定
        if (HintHold.apply(empty, comp, false)) shown = want;
        eq("A", shown, "列4 確定後も字がある間は A のまま");
        empty = true;  // 送った＝欄が空
        if (HintHold.apply(empty, comp, false)) shown = want;
        eq("B", shown, "列5 空になったら今の様子 B");
        System.out.println("HintHoldTest ok " + n);
    }
}
