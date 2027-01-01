import java.util.Arrays;
import java.util.HashMap;
import java.util.Map;

import io.github.kobaaiapps.waai.core.Order;

/** 画面の並び（core/Order・持ち主が選んだ案・PC 版と同じ）の試験。 */
public class OrderTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static String all(String[] order, String... has) {
        Map<String, String> m = new HashMap<>();
        for (String k : has) m.put(k, k);
        return Order.arrange(order, m, "|").toString();
    }

    static String full(String[] order) {
        return all(order, order);
    }

    public static void main(String[] args) {
        eq("[model, attach, slash, voice, stop, send]", full(Order.INPUT), "入力の段");
        eq("[pin, move, rename, keep, |, archive, |, close]", all(Order.ROW, "pin", "move", "rename", "keep", "archive", "close"), "行の長押し");
        eq("[pin, move, |, close]", all(Order.ROW, "pin", "move", "close"), "無い群の区切りは入れない");
        eq("[pin, move, rename, keep, |, archive]", all(Order.ROW, "pin", "move", "rename", "keep", "archive"), "閉じるを下の段に置く時");
        eq("[urgent, prev, next, toc, side, |, front, terminal, handoff, |, rename, keep]",
                all(Order.CHAT, "urgent", "prev", "next", "toc", "side", "front", "terminal", "handoff", "rename", "keep"), "題の ⋯");
        eq("[toc, |, handoff]", all(Order.CHAT, "toc", "handoff"), "題の ⋯（少ない時）");
        eq("[rename, keep]", all(Order.CHAT, "rename", "keep"), "前の群が無ければ区切りなし");
        eq("[]", all(Order.CHAT), "何も無い");
        eq("[edit, close, now, cancel]", full(Order.QUEUED), "PC 預かりの行");
        eq("[state, logo, name, star, pin, restart, unread, pc, time]", full(Order.MARKS), "一覧の行の印");
        eq("[open, more]", full(Order.HEADER), "プロジェクトの見出し（並べ替えは見出しの長押し）");
        eq(false, io.github.kobaaiapps.waai.core.ProjOrder.slipped(6, 5, 8), "指の揺れは長押しのまま");
        eq(true, io.github.kobaaiapps.waai.core.ProjOrder.slipped(0, 9, 8) && io.github.kobaaiapps.waai.core.ProjOrder.slipped(-7, 7, 8), "動けばスクロール");
        System.out.println("OrderTest ok（" + n + "）");
    }
}
