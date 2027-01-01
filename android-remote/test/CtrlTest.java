import io.github.kobaaiapps.waai.core.CtrlKeys;
import io.github.kobaaiapps.waai.core.CtrlPad;
import io.github.kobaaiapps.waai.core.CtrlRow;
import io.github.kobaaiapps.waai.core.Dock;
import io.github.kobaaiapps.waai.core.Hid;
import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.Out;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Base64;
import java.util.List;

/**
 * 画面共有の「Ctrl」の列（利用者）。キーの表と覚え・開け閉めと Shift・並びの幾何・PC へ送る行（Ctrl を押して字を打って離すがそろう）。
 * 画面の部品は Android が無いと動かせないので、つながりはソースを読んで確かめる。args＝android-remote の置き場。
 */
public class CtrlTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    public static void main(String[] a) throws Exception {
        Msg.force(false);
        keys();
        pad();
        row();
        send();
        why();
        dock();
        wiring(a[0]);
        System.out.println("CtrlTest ok（" + n + "）");
    }

    static String ids(List<CtrlKeys.Key> l) {
        return CtrlKeys.join(l);
    }

    static void keys() {
        eq("c,v,x,z,a,s,f,d", ids(CtrlKeys.parse(null)), "初期設定は 8 つ");
        eq("c,v,x,z,a,s,f,d", ids(CtrlKeys.parse("")), "空は初期設定");
        eq("c,v,x,z,a,s,f,d", ids(CtrlKeys.parse("??,tab")), "読めない覚えは初期設定");
        eq("v,c,1", ids(CtrlKeys.parse("v,c,1,c,??")), "覚えた順・重なりと知らない印は捨てる");
        eq(36, CtrlKeys.all().size(), "A〜Z と 0〜9");
        StringBuilder all = new StringBuilder();
        for (CtrlKeys.Key k : CtrlKeys.all()) all.append(all.length() > 0 ? "," : "").append(k.id);
        eq(16, CtrlKeys.parse(all.toString()).size(), "上限 16");
        List<CtrlKeys.Key> l = CtrlKeys.parse("c,v");
        eq("c,v,w", ids(CtrlKeys.toggle(l, "w")), "足すと末尾");
        eq("v", ids(CtrlKeys.toggle(l, "c")), "押すと外れる");
        eq("v", ids(CtrlKeys.toggle(CtrlKeys.parse("v"), "v")), "最後の 1 つは残す");
        eq(16, CtrlKeys.toggle(CtrlKeys.parse(all.toString()), "9").size(), "上限なら足さない");
        eq('c', CtrlKeys.of("c").send, "送る字は小文字（Shift が付かない）");
        eq("Ctrl+C", CtrlKeys.of("c").chord(false), "短い表示");
        eq("Ctrl+Shift+C", CtrlKeys.of("c").chord(true), "Shift");
        eq("Ctrl+C（コピー）", CtrlKeys.of("c").say(false), "読み上げ");
        eq(true, CtrlKeys.of("w").closes && CtrlKeys.of("q").closes, "W・Q は閉じる");
        eq(true, CtrlKeys.of("w").say(false).contains("ウィンドウが閉じます"), "閉じる事を言う");
        eq(false, CtrlKeys.of("c").closes, "C は閉じない");
        Msg.force(true);
        eq("Ctrl+V (Paste)", CtrlKeys.of("v").say(false), "English");
        for (CtrlKeys.Key k : CtrlKeys.all()) eq(false, k.say(false).contains("ck."), "訳がある: " + k.id);
        Msg.force(false);
    }

    static void pad() {
        CtrlPad p = new CtrlPad();
        eq(null, p.key(), "出ていなければ送らない");
        p.ctrlDown(0);
        eq(true, p.open(), "押すと出る");
        p.ctrlUp(100);
        eq(true, p.open(), "軽く押した＝出たまま");
        eq(Boolean.FALSE, p.key(), "字を押す");
        eq(false, p.open(), "送ったら閉じる");
        p.ctrlDown(0);
        p.ctrlUp(100);
        p.ctrlDown(200);
        p.ctrlUp(250);
        eq(false, p.open(), "もう一度押すと閉じる");
        p.ctrlDown(0);
        eq(Boolean.FALSE, p.key(), "押さえたまま 1 回");
        eq(Boolean.FALSE, p.key(), "押さえたまま 2 回");
        eq(true, p.open(), "押している間は出たまま");
        p.outside();
        eq(true, p.open(), "押さえている間は外を触っても閉じない");
        p.ctrlUp(100);
        eq(false, p.open(), "指を離すと閉じる");
        p.ctrlDown(0);
        p.ctrlUp(CtrlPad.TAP_MS);
        eq(false, p.open(), "長く押さえて何も押さずに離す＝閉じる");
        p.ctrlDown(0);
        p.ctrlUp(10);
        p.outside();
        eq(false, p.open(), "外を触ると閉じる");
        p.ctrlDown(0);
        p.ctrlCancel();
        eq(false, p.open(), "指の取り消しで閉じる");
        p.ctrlDown(0);
        p.ctrlUp(10);
        p.shiftTap();
        eq(Boolean.TRUE, p.key(), "Shift は付く");
        p.ctrlDown(0);
        eq(false, p.shift(), "閉じると切れる");
        p.shiftTap();
        eq(Boolean.TRUE, p.key(), "押さえている間の Shift は");
        eq(Boolean.TRUE, p.key(), "続く");
        p.shiftTap();
        eq(Boolean.FALSE, p.key(), "もう一度で切る");
        p.close();
        p.shiftTap();
        eq(false, p.shift(), "出ていない時は入らない");
        p.ctrlClick();
        eq(true, p.open(), "読み上げの操作で出す");
        p.ctrlClick();
        eq(false, p.open(), "もう一度で閉じる");
    }

    static void row() {
        float d = 2.625f;
        int w411 = Math.round(395 * d);
        CtrlRow.Plan p = CtrlRow.plan(w411, 8, d);
        eq(2, p.rows, "縦の電話に 8 個＋Shift は 2 段");
        eq(false, p.scroll, "滑らせない");
        eq(true, p.cell >= Math.round(44 * d), "44dp 以上");
        eq(true, p.width <= w411, "幅に収まる");
        CtrlRow.Plan land = CtrlRow.plan(Math.round(720 * d), 8, d);
        eq(1, land.rows, "横は 1 行");
        CtrlRow.Plan many = CtrlRow.plan(w411, 16, d);
        eq(true, many.scroll, "16 個は 2 段でも入らない＝滑らせる");
        eq(2, many.rows, "2 段");
        eq(Math.round(44 * d), many.cell, "滑らせる時も 44dp");
        eq(true, many.width <= w411, "列は幅の中");
        eq(1, CtrlRow.plan(w411, 1, d).rows, "1 個は 1 行");
        eq(Math.round(2 * 6 * d) + p.cell * 2 + p.gap, p.height, "高さ");
    }

    static final class Tcp implements Out.Tcp {
        final List<String> sent = new ArrayList<>();
        boolean mods = true, shiftOk = true;

        public boolean up() {
            return true;
        }

        public boolean send(String cmd) {
            sent.add(cmd.startsWith("text ") ? "text " + new String(Base64.getUrlDecoder().decode(cmd.substring(5)), StandardCharsets.UTF_8) : cmd);
            return true;
        }

        public void move(int dx, int dy) {
        }

        @Override
        public boolean mods() {
            return mods;
        }

        @Override
        public boolean shiftOk() {
            return shiftOk;
        }

        @Override
        public boolean paste() {
            return true;
        }
    }

    static Out out(Tcp t) {
        Out o = new Out(t, new Tcp(), new Out.Bt() {
            public boolean up() {
                return false;
            }

            public boolean report(int id, byte[] data) {
                return false;
            }

            public void drop() {
            }

            public int[] mult() {
                return new int[]{1, 1};
            }
        }, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o.setRoute(Out.Route.USB);
        return o;
    }

    static void send() {
        Tcp t = new Tcp();
        Out o = out(t);
        eq(Out.Res.OK, o.ctrlKey('c', false), "Ctrl+C");
        eq("[mod ctrl 1, text c, mod ctrl 0]", t.sent.toString(), "押す→字→離す（貼り付けにしない・Enter なし）");
        t.sent.clear();
        o.ctrlKey('v', true);
        eq("[mod ctrl 1, mod shift 1, text v, mod shift 0, mod ctrl 0]", t.sent.toString(), "Ctrl+Shift+V");
        t.sent.clear();
        o.ctrlKey('5', false);
        eq("[mod ctrl 1, text 5, mod ctrl 0]", t.sent.toString(), "数字");
        t.sent.clear();
        eq(Out.Res.DOWN, o.ctrlKey('!', false), "表に無い字は送らない");
        eq("[]", t.sent.toString(), "何も送らない");
        t.shiftOk = false;
        eq(Out.Res.DOWN, o.ctrlKey('c', true), "Shift を受けない受け口");
        t.mods = false;
        eq(Out.Res.DOWN, o.ctrlKey('c', false), "Ctrl を受けない受け口");
        eq("[]", t.sent.toString(), "何も送らない");
        // ボタンで Ctrl を固定している間は、押したまま（離さない）
        Tcp h = new Tcp();
        Out o2 = out(h);
        o2.setCtrl(Out.CTRL_LOCK);
        o2.click('l');   // 固定の Ctrl を実際に押す
        h.sent.clear();
        o2.ctrlKey('c', false);
        eq("[text c]", h.sent.toString(), "固定の Ctrl は離さない");
        // Bluetooth はキーボードの報告: Ctrl（と Shift）＋字の 1 打ち→全部離す
        final List<String> reps = new ArrayList<>();
        Out bt = new Out(new Tcp(), new Tcp(), new Out.Bt() {
            public boolean up() {
                return true;
            }

            public boolean report(int id, byte[] data) {
                if (id == Hid.KEYBOARD) reps.add(Arrays.toString(data));
                return true;
            }

            public void drop() {
            }
        }, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        bt.setRoute(Out.Route.BT);
        eq(Out.Res.OK, bt.ctrlKey('c', false), "Bluetooth の Ctrl+C");
        eq(Arrays.asList(Arrays.toString(Hid.keyboard(Hid.MOD_CTRL, 0x06)), Arrays.toString(Hid.keysUp())), reps, "押して全部離す");
        reps.clear();
        bt.ctrlKey('0', true);
        eq(Arrays.toString(Hid.keyboard(Hid.MOD_CTRL | Hid.MOD_SHIFT, 0x27)), reps.get(0), "Ctrl+Shift+0");
    }

    static void dock() {
        float d = 2.75f;
        String[] six = {"a", "b", "c", "d", "e", "f"}, seven = {"a", "b", "c", "d", "e", "f", "g"};
        int aw = 1080, ah = 2100;
        eq(false, Dock.portrait(aw, ah, d, six, 0, 0).compact, "393dp の電話の 6 個は字が出る");
        eq(false, Dock.portrait(aw, ah, d, seven, 0, 0).compact, "「Ctrl」を足した 7 個でも字が出る");
        eq(true, Dock.portrait(Math.round(360 * d), ah, d, seven, 0, 0).compact, "もっと狭ければアイコンだけ");
        eq(true, Dock.portrait(Math.round(320 * d), ah, d, seven, 0, 0) != null, "320dp でも置ける");
    }

    static void why() {
        eq(CtrlKeys.Why.OK, CtrlKeys.why(false, false, true, true), "送れる");
        eq(CtrlKeys.Why.VIEW_ONLY, CtrlKeys.why(true, false, true, true), "閲覧のみ");
        eq(CtrlKeys.Why.EDITING, CtrlKeys.why(false, true, true, true), "並べ替え中");
        eq(CtrlKeys.Why.DOWN, CtrlKeys.why(false, false, false, true), "つながっていない");
        eq(CtrlKeys.Why.OLD_PC, CtrlKeys.why(false, false, true, false), "古い受け口");
    }

    static void wiring(String root) throws Exception {
        String act = PhoneAuditTest.read(root + "/src/io/github/kobaaiapps/waai/RemoteActivity.java");
        PhoneAuditTest.has(PhoneAuditTest.method(act, "private String[] dockIds() {"), "if (!screenMode()) return base;", "映している間だけ");
        PhoneAuditTest.has(PhoneAuditTest.method(act, "private void ctrlKeyTap(CtrlKeys.Key k) {"), "o.ctrlKey(k.send, shift)", "送り");
        PhoneAuditTest.has(PhoneAuditTest.method(act, "private void ctrlKeyTap(CtrlKeys.Key k) {"), "ctrlWhy()", "送れない時は訳");
        PhoneAuditTest.has(PhoneAuditTest.method(act, "protected void onStop() {"), "closeCtrl();", "画面を離れたら閉じる");
        PhoneAuditTest.has(PhoneAuditTest.method(act, "public void onBackPressed() {"), "closeCtrl();", "戻るで閉じる");
        PhoneAuditTest.has(PhoneAuditTest.method(act, "private void syncCtrl() {"), "!screenMode() || convShown() || setOpen()", "映していなければ閉じる");
        PhoneAuditTest.has(PhoneAuditTest.method(act, "private void buildScreenPage() {"), "buildCtrlKeysCard(pg);", "設定で並びを替える");
        Msg.force(false);
        PhoneAuditTest.has(Msg.t("set.ht_share"), "「Ctrl」ボタン", "使い方の頁");
        Msg.force(true);
        PhoneAuditTest.has(Msg.t("set.ht_share"), "“Ctrl” button", "使い方の頁 English");
        Msg.force(false);
        n += PhoneAuditTest.n;
    }
}
