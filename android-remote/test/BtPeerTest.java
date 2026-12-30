import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import io.github.kobaaiapps.waai.core.Out;
import io.github.kobaaiapps.waai.core.PcStore;
import io.github.kobaaiapps.waai.core.Router;

/**
 * Bluetooth の相手を PC ごとに持つ（PcStore の bt・Router の btOther）の試験（javac と java だけ）。引数＝リポジトリの根。
 * 前の形（2台目のカードは 9 欄・相手は "pair" の "bt" に 1 つ）を読めること、1台目にする・pair・QR・pair-import で相手がその PC と一緒に移ること。
 */
public class BtPeerTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static final String A = "AA:BB:CC:00:00:01", B = "AA:BB:CC:00:00:02", KEY = "11".repeat(32), PIN_A = "a1".repeat(32),
            PIN_B = "b2".repeat(32), PIN_C = "c3".repeat(32);

    static PcStore.Main main(String host, String pin, String bt) {
        return new PcStore.Main(host, host == null ? null : "親", "x7pro", KEY, 18777, pin, null, null, null, bt);
    }

    static PcStore.Pc pc(String id, String pin, String bt) {
        return new PcStore.Pc(id, "子", "x7pro", KEY, 18777, pin, null, null, null, bt);
    }

    public static void main(String[] args) {
        format();
        moves();
        route();
        wiring(args[0]);
        System.out.println("BtPeerTest: " + n + " 件 よし");
    }

    static void format() {
        String old = "pc-b|5a2Q|x7pro|" + KEY + "|18777|" + PIN_B + "|-|-|-";   // 前の版が書いた 9 欄
        List<PcStore.Pc> l = PcStore.load(old);
        eq(1, l.size(), "前の形を読める");
        eq(null, l.get(0).bt, "前の形は相手なし");
        eq(old, PcStore.save(l), "相手が無ければ前と同じ形で書く");
        String neu = PcStore.save(PcStore.upsert(l, l.get(0).withBt(B.toLowerCase(java.util.Locale.ROOT))));
        eq(old + "|" + B, neu, "相手は 10 番目の欄（大文字）");
        eq(B, PcStore.load(neu).get(0).bt, "新しい形を読める");
        List<PcStore.Pc> bad = PcStore.load(old + "|zz");
        eq(1, bad.size(), "相手の形が違っても札は失わない");
        eq(null, bad.get(0).bt, "形の違う相手は捨てる");
        eq(B, pc("pc-b", PIN_B, B).withAddrs("wifi=10.0.0.2").bt, "住所を覚えても残る");
        eq(B, PcStore.relabel(Collections.singletonList(pc("pc-b", PIN_B, B)), "pc-b", "加工").get(0).bt, "名前を合わせても残る");
        eq(A, main("pc-a", PIN_A, A).named("pc-a", "自宅").bt, "1台目の名乗りでも残る");
    }

    static void moves() {
        PcStore.Main m = main("pc-a", PIN_A, A);
        List<PcStore.Pc> l = Collections.singletonList(pc("pc-b", PIN_B, null));
        // 前の設定（相手は1台目の "bt" に 1 つ）: 1台目にする＝前の1台目のカードへ移る
        PcStore.Swap s = PcStore.promote(m, l, "pc-b");
        eq(null, s.main.bt, "新しい1台目は自分の相手（未設定）");
        eq(A, PcStore.find(s.list, "pc-a").bt, "前の1台目の相手は札へ移る");
        PcStore.Swap back = PcStore.promote(s.main, s.list, "pc-a");
        eq(A, back.main.bt, "戻せば相手も戻る");
        // 鍵の無い1台目で決めていた相手は、別の PC が 1台目になる時は引き継がない（QR と同じ）
        PcStore.Main bare = new PcStore.Main(null, null, null, null, 0, null, null, null, null, A);
        eq(null, PcStore.promote(bare, l, "pc-b").main.bt, "鍵なしの相手は引き継がない");
        eq(B, PcStore.promote(bare, Collections.singletonList(pc("pc-b", PIN_B, B)), "pc-b").main.bt, "札の相手はそのまま");
        eq(null, PcStore.qrPut(bare, l, pc("pc-b", PIN_B, null)).main.bt, "QR でも引き継がない");
        eq(A, PcStore.promote(main("pc-b", PIN_B, A), l, "pc-b").main.bt, "同じ PC の入れ替えは残る");

        // 相手を固定してよいのは、当てた時の PC を今も見ていて、当て直しが残っていない時だけ
        eq(true, PcStore.btMayPin("pc-b", "pc-b", 3, 3), "同じ PC のまま＝固定する");
        eq(false, PcStore.btMayPin("pc-b", "pc-c", 3, 3), "当てた後に PC が替わった＝固定しない");
        eq(false, PcStore.btMayPin("pc-b", "pc-b", 4, 3), "当て直しの途中＝固定しない");
        eq(false, PcStore.btMayPin(null, null, 0, 0), "持ち主が無い＝固定しない");

        // 1台目の中身が入れ替わると、id が "main" のままでも見分けが替わる（名乗りで名前が入るだけなら替わらない）
        String keyA = PcStore.btKey(m, l, PcStore.MAIN);
        eq(false, keyA.equals(PcStore.btKey(main("pc-c", PIN_C, null), l, PcStore.MAIN)), "1台目が別の PC に入れ替わった");
        eq(false, PcStore.btKey(bare, l, PcStore.MAIN).equals(keyA), "鍵なしの1台目に PC が入った");
        eq(keyA, PcStore.btKey(main(null, PIN_A, null), l, PcStore.MAIN), "名前・相手が替わるだけなら同じ");
        eq(false, keyA.contains(KEY), "鍵は含まない");
        eq(false, PcStore.btMayPin(keyA, PcStore.btKey(main("pc-c", PIN_C, null), l, PcStore.MAIN), 3, 3), "入れ替わった後は固定しない");
        eq("pc-b|" + PIN_B, PcStore.btKey(m, l, "pc-b"), "2台目は札の id と証明書の値");

        // 捨てた時は画面で設定し直しを頼む
        eq(true, PcStore.btDropped(bare, PcStore.promote(bare, l, "pc-b").main), "1台目にする: 鍵なしの相手が無くなる");
        eq(true, PcStore.btDropped(bare, PcStore.qrPut(bare, Collections.<PcStore.Pc>emptyList(), pc("pc-b", PIN_B, null)).main), "QR: 鍵なしの相手が無くなる");
        eq(false, PcStore.btDropped(bare, PcStore.promote(bare, Collections.singletonList(pc("pc-b", PIN_B, B)), "pc-b").main), "新しい1台目に相手がある");
        eq(false, PcStore.btDropped(m, PcStore.promote(m, l, "pc-b").main), "鍵のある1台目の相手は札へ移る＝捨てていない");
        eq(false, PcStore.btDropped(PcStore.EMPTY, PcStore.promote(PcStore.EMPTY, l, "pc-b").main), "決めていなければ何も言わない");

        // pair（USB）
        PcStore.Main other = main("pc-c", PIN_C, null);
        eq(null, PcStore.pairBt(m, other, l, null), "別の PC の相手は引き継がない");
        eq(A, PcStore.find(PcStore.afterPair(m, other, l), "pc-a").bt, "前の1台目の相手は札へ");
        eq(A, PcStore.pairBt(m, main("pc-a", PIN_A, null), l, null), "同じ PC の入れ直し");
        eq(B, PcStore.pairBt(m, other, l, B.toLowerCase(java.util.Locale.ROOT)), "PC が言った値が先");
        eq(B, PcStore.pairBt(m, main("pc-b", PIN_B, null), Collections.singletonList(pc("pc-b", PIN_B, B)), null), "2台目の札の相手");
        eq(A, PcStore.pairBt(bare, other, l, null), "鍵なしの相手は残る");
        // 並びに前の1台目と同じ PC がもうある: カードの相手が無ければ移す
        List<PcStore.Pc> dup = new ArrayList<>();
        dup.add(pc("pc-a", PIN_A, null));
        eq(A, PcStore.find(PcStore.afterPair(m, other, dup), "pc-a").bt, "同じ PC の札へ相手を移す");

        // pair-import
        eq(A, PcStore.importPc(m, l, pc("pc-a", PIN_A, null)).main.bt, "1台目と同じ PC の import は相手を残す");
        PcStore.Swap imp = PcStore.importPc(m, Collections.singletonList(pc("pc-b", PIN_B, B)), pc("pc-b", PIN_B, null));
        eq(B, PcStore.find(imp.list, "pc-b").bt, "2台目の入れ直しは相手を残す");
        eq(A, imp.main.bt, "1台目の相手はそのまま");
        // QR（1台目が無い）
        eq(B, PcStore.qrPut(PcStore.EMPTY, Collections.singletonList(pc("pc-b", PIN_B, B)), pc("pc-b", PIN_B, null)).main.bt, "QR で1台目にする");

        eq(A, PcStore.btOf(m, l, PcStore.MAIN), "1台目の相手");
        eq(null, PcStore.btOf(m, l, "pc-b"), "2台目は未設定＝前の PC の相手を使わない");
        eq("[" + A + "]", PcStore.btOthers(m, l, "pc-b").toString(), "ほかの PC の相手は勝手に相手にしない");
        eq("[]", PcStore.btOthers(m, l, PcStore.MAIN).toString(), "自分の相手は除かない");
        eq("[]", PcStore.btOthers(bare, l, "pc-b").toString(), "登録していない1台目の相手は数えない");
    }

    static void route() {
        Router.Status s = new Router.Status();
        s.btOk = true;
        s.wifiOk = false;
        s.otherPc = true;
        s.usbOther = true;
        s.btOther = false;   // 2台目で相手を決めている
        Router r = new Router();
        eq(Out.Route.BT, r.decide(0, Router.Mode.AUTO, s), "2台目でも相手があれば Bluetooth");
        eq(Out.Route.BT, new Router().decide(0, Router.Mode.BT, s), "固定の Bluetooth も使える");
        s.btOther = true;   // 相手を決めていない PC へ替えた
        eq(Out.Route.WIFI, r.decide(1, Router.Mode.AUTO, s), "相手の無い PC は Bluetooth に残らない");
        eq(Out.Route.WIFI, new Router().decide(0, Router.Mode.BT, s), "固定でも網の道");
        s.btOther = null;
        eq(Out.Route.WIFI, new Router().decide(0, Router.Mode.AUTO, s), "未指定は前と同じ（otherPc）");
    }

    /** 画面のつなぎ（ソースの読み）。 */
    static void wiring(String root) {
        String base = root + "/android-remote/src/io/github/kobaaiapps/waai/";
        String svc = read(base + "RemoteService.java"), hid = read(base + "BtHid.java");
        String re = svc.substring(svc.indexOf("private void retarget(PcStore.Pc next, String id, java.util.Map"));
        re = re.substring(0, re.indexOf("step();"));
        eq(true, re.indexOf("out.setRoute(null)") < re.indexOf("applyBtPeer()") && re.contains("applyBtPeer()"), "前の道で離してから相手を替える");
        eq(true, svc.contains("sideSnap = c;"), "BLE の自前の道は今の PC の鍵");
        eq(true, hid.contains("if (!usable() || data == null"), "当て直しの途中・休ませている間は送らない");
        eq(false, hid.contains("putString(\"bt\""), "相手の覚え先は PC ごと（\"pair\" へ直に書かない）");
        eq(true, hid.contains("hostKey = ownerKey;") && hid.contains("PcStore.btMayPin(hostKey, ownerKey, asked, applied)"), "当てた後に PC が替わった相手は固定しない");
        eq(true, hid.contains("cb.pinned(who, key, a)") && svc.contains("key.equals(PcStore.btKey(m, l, owner))"), "覚える前に PC が替わっていないか見る");
        String changed = svc.substring(svc.indexOf("if (Reply.pinChanged(seenMainPin, now)) {"));
        eq(true, changed.substring(0, changed.indexOf("notifyUi();")).contains("applyBtPeer();"), "1台目の PC が替わったら BtHid へ言う");
        eq(true, hid.contains("prev == BluetoothDevice.BOND_BONDING && bondStarted)"), "前の PC の画面で始まった bond は新しい相手と数えない");
    }

    static String read(String path) {
        try {
            return new String(java.nio.file.Files.readAllBytes(java.nio.file.Paths.get(path)), java.nio.charset.StandardCharsets.UTF_8);
        } catch (java.io.IOException e) {
            throw new AssertionError(e);
        }
    }
}
