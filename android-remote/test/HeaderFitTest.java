import io.github.kobaaiapps.waai.core.HeaderFit;

/** 会話の頭が狭い時に畳む順（core/HeaderFit）の試験。長さは dp と同じ数で置く。 */
public class HeaderFitTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    /** 戻る 93/48・アイコン 24・状態 40・輪と「⋯」と「×」で 144・↑↓ 2 つで 96。 */
    static HeaderFit.Plan plan(int room, int need) {
        return HeaderFit.of(room, 93, 48, 24, 40, 144, 96, 96, 208, 144, need);
    }

    static void is(HeaderFit.Plan p, boolean fold, boolean small, boolean noState, boolean noMark, int title, String what) {
        eq(fold, p.foldActions, what + "（↑↓）");
        eq(small, p.compactBack, what + "（戻る）");
        eq(noState, p.hideState, what + "（状態の印）");
        eq(noMark, p.hideMark, what + "（アイコン）");
        eq(title, p.title, what + "（題の幅）");
    }

    public static void main(String[] args) {
        is(plan(800, 120), false, false, false, false, 800 - 93 - 24 - 40 - 144 - 96, "広い＝何も畳まない");
        is(plan(403, 100), true, false, false, false, 102, "↑↓ だけ畳む");
        is(plan(403, 120), true, true, false, false, 147, "足りなければ戻るを縮める");
        is(plan(352, 120), true, true, true, false, 136, "次に状態の印");
        is(plan(312, 120), true, true, true, true, 120, "最後にアイコン");
        is(plan(280, 120), true, true, true, true, 88, "全部畳んでも足りない時は残りが題");
        // 戻るが無い（一覧）・状態もアイコンも無い
        is(HeaderFit.of(320, 0, 0, 0, 0, 96, 96, 0, 160, 144, 120), true, false, false, false, 224, "戻るの無い画面");
        // 足したボタンが無ければ畳まない
        eq(false, HeaderFit.of(200, 48, 48, 0, 0, 144, 0, 0, 208, 144, 120).foldActions, "足した物が無い");
        System.out.println("HeaderFitTest ok（" + n + "）");
    }
}
