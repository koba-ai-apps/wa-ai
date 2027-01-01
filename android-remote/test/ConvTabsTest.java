import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Base64;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.ConvSections;
import io.github.kobaaiapps.waai.core.ConvTabs;
import io.github.kobaaiapps.waai.core.ListGroup;
import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.Offline;
import io.github.kobaaiapps.waai.core.Proj;

/**
 * プロジェクトのタブ（core/ConvTabs）の試験。タブの中身（一覧の群と同じ並び・2 本以上・オフライン・ピン・今の会話はいつも出す・
 * 未分類と古いサーバーでは出ない・星付きも並ぶ・種類で分けない）・「開く」の会話の選び・隣のタブ（端で止まる）・スワイプの判定・
 * 切り替えで確かめを出さない／スワイプの確定で子へ CANCEL を渡す／自動で送る（ソースの読み）。
 * javac と java だけ。
 */
public class ConvTabsTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static String b64(String s) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    static String lid(int i) {
        return String.format("local_%08x-0000-4000-8000-%012x", i, i);
    }

    static final long NOON = java.time.ZonedDateTime.of(2026, 12, 20, 12, 0, 0, 0, java.time.ZoneId.of("Asia/Tokyo")).toInstant().toEpochMilli();

    static String sess(int i, String title, long last, String flags, String rid, String src) {
        return lid(i) + "," + b64(title) + "," + last + "," + (flags.isEmpty() ? "-" : flags) + "," + rid + "," + src;
    }

    static List<Conv.Item> items(String... rows) {
        List<Conv.Item> it = Conv.sessions("sessions " + String.join(" ", rows));
        ok(it != null && it.size() == rows.length, "一覧の行が読める");
        return it;
    }

    static Proj.Snap snap(boolean can, String... lines) {
        Proj.State st = new Proj.State();
        for (String l : lines) {
            Proj.Ev e = Proj.parse(l);
            ok(e != null, "読める: " + l);
            st.apply(e);
        }
        return st.snap(can);
    }

    static Set<String> set(String... a) {
        return new HashSet<>(Arrays.asList(a));
    }

    static String lids(List<ListGroup.Row> rs) {
        StringBuilder b = new StringBuilder();
        for (ListGroup.Row r : rs) b.append(r.item.lid.substring(6, 14).replaceFirst("^0+", "")).append(' ');
        return b.toString().trim();
    }

    static Map<String, List<ListGroup.Row>> proj(List<Conv.Item> it, Set<String> picked, boolean showOffline, Set<String> pinned, String open, int sort, Proj.Snap sn) {
        return ConvTabs.projects(it, picked, new HashSet<Long>(), showOffline, pinned, open, new ConvSections(), sort, false,
                new HashMap<String, ListGroup.Meta>(), NOON, sn);
    }

    // 設計＝1〜5・空き＝入っていない・6 は未分類
    static final String[] PJ = {"projs begin 5", "pj p1 0 " + b64("設計"), "pj p2 1 " + b64("空き"),
            "pa " + lid(1) + " p1", "pa " + lid(2) + " p1", "pa " + lid(3) + " p1", "pa " + lid(4) + " p1", "pa " + lid(5) + " p1", "projs end 5"};

    public static void main(String[] a) throws Exception {
        String root = a.length > 0 ? a[0] : "..";   // test.sh がリポジトリの根（android-remote の親）を渡す
        content();
        offlineAndPins();
        openAlways();
        none();
        strip();
        newest();
        swipe();
        noConfirm(root);
        System.out.println("ConvTabsTest ok（" + n + "）");
    }

    // ---- タブの中身（一覧の群と同じ並び・種類で分けない・星付きも並ぶ）

    static void content() {
        Proj.Snap sn = snap(true, PJ);
        List<Conv.Item> it = items(
                sess(1, "Claude アプリ", NOON - 5000, "r", "-", "claude"),
                sess(2, "Codex", NOON - 1000, "r", "-", "codex"),
                sess(3, "Antigravity", NOON - 3000, "r", "-", "gemini"),
                sess(4, "CLI の裏", NOON - 2000, "al", "-", "claude"),
                sess(5, "星付き", NOON - 4000, "sr", "-", "claude"),
                sess(6, "未分類", NOON, "r", "-", "claude"));
        Map<String, List<ListGroup.Row>> m = proj(it, null, false, null, null, ListGroup.RECENT, sn);
        eq("2 4 3 5 1", lids(m.get("p1")), "最近動いた順・種類の違う会話が全部入る・星付きも並ぶ");
        eq("", lids(m.get("p2")), "空のプロジェクトは 0 本");
        eq(2, m.size(), "プロジェクトは受け口の順の 2 つ（未分類は含めない）");
        eq("p1", m.keySet().iterator().next(), "受け口の順");
        // 一覧の「プロジェクト別」の群（星を一番上にしない見方）と同じ並び・同じ中身
        List<ConvSections.Entry> es = new ConvSections().arrange(Conv.pick(it, null), new HashSet<Long>(), NOON, false);
        for (ListGroup.Group g : ListGroup.build(es, new ListGroup.View(ListGroup.MANUAL, ListGroup.RECENT, false), false,
                new HashMap<String, ListGroup.Meta>(), NOON, sn)) {
            if (g.projId != null) eq(lids(g.rows), lids(m.get(g.projId)), "一覧の群と同じ " + g.name);
        }
        // 並べる順は一覧の選びのとおり（名前順）
        m = proj(it, null, false, null, null, ListGroup.NAME, sn);
        List<String> byName = new ArrayList<>();
        for (ListGroup.Row r : m.get("p1")) byName.add(r.item.displayTitle().toLowerCase());
        List<String> sorted = new ArrayList<>(byName);
        java.util.Collections.sort(sorted);
        eq(sorted, byName, "名前順を選んでいれば名前順");
        // AI の絞り込みも一覧と同じ（Codex だけ）
        m = proj(it, set("codex"), false, null, null, ListGroup.RECENT, sn);
        eq("2", lids(m.get("p1")), "絞り込み中は選んだ AI の会話だけ");
    }

    // ---- オフラインを隠す・ピン

    static void offlineAndPins() {
        Proj.Snap sn = snap(true, PJ);
        List<Conv.Item> it = items(
                sess(1, "動いている", NOON - 1000, "r", "-", "claude"),
                sess(2, "止まった", NOON - 2000, "", "-", "codex"),
                sess(3, "止まったピン", NOON - 3000, "", "-", "claude"),
                sess(4, "止まった要対応", NOON - 4000, "", "7", "claude"),
                sess(5, "生きた CLI", NOON - 5000, "al", "-", "gemini"));
        Map<String, List<ListGroup.Row>> m = proj(it, null, false, set(lid(3)), null, ListGroup.RECENT, sn);
        eq("1 3 5", lids(m.get("p1")), "オフライン（要対応でも）は隠れる・ピンは出る");
        m = proj(it, null, true, null, null, ListGroup.RECENT, sn);
        eq("1 2 3 4 5", lids(m.get("p1")), "表示にすれば全部");
        // 隠して 1 本だけになれば帯は出ない
        m = proj(it, null, false, null, lid(1), ListGroup.RECENT, sn);
        eq("1 5", lids(m.get("p1")), "ピンが無ければ 2 本");
        m = proj(items(sess(1, "動いている", NOON, "r", "-", "claude"), sess(2, "止まった", NOON - 1, "", "-", "claude"),
                sess(3, "止まった", NOON - 2, "", "-", "claude")), null, false, null, lid(1), ListGroup.RECENT, sn);
        ok(!ConvTabs.strip(m, sn, lid(1)).show(), "出る会話が 1 本なら帯は出ない");
    }

    // ---- 今開いている会話はいつも出す（オフラインでも・絞り込みで外れていても）。別のタブへ移るとその会話は隠れる

    static void openAlways() {
        Proj.Snap sn = snap(true, PJ);
        List<Conv.Item> it = items(
                sess(1, "動いている", NOON - 1000, "r", "-", "claude"),
                sess(2, "止まった・今開いている", NOON - 2000, "", "-", "codex"),
                sess(3, "動いている 2", NOON - 3000, "r", "-", "claude"));
        Map<String, List<ListGroup.Row>> m = proj(it, null, false, null, lid(2), ListGroup.RECENT, sn);
        eq("1 2 3", lids(m.get("p1")), "オフラインでも今開いている会話は一覧と同じ位置に出る");
        ConvTabs.Strip s = ConvTabs.strip(m, sn, lid(2));
        ok(s.show(), "帯が出る");
        eq(1, s.cur, "今の会話の位置");
        // 別のタブへ移る（開く会話が替わる）と、オフラインだった会話は隠れる
        m = proj(it, null, false, null, lid(1), ListGroup.RECENT, sn);
        eq("1 3", lids(m.get("p1")), "移った後は一覧と同じに隠れる");
        // 絞り込み（Claude だけ）で外れていても今の会話は出す
        List<Conv.Item> it2 = items(
                sess(1, "Claude 1", NOON - 1000, "r", "-", "claude"),
                sess(2, "Codex", NOON - 2000, "r", "-", "codex"),
                sess(3, "Claude 2", NOON - 3000, "r", "-", "claude"));
        m = proj(it2, set("claude"), false, null, lid(2), ListGroup.RECENT, sn);
        eq("1 2 3", lids(m.get("p1")), "絞り込みで外れた会話も、開いていれば出る");
        m = proj(it2, set("claude"), false, null, null, ListGroup.RECENT, sn);
        eq("1 3", lids(m.get("p1")), "開いていなければ外れる");
    }

    // ---- 未分類・古いサーバー・プロジェクトが消えた会話では出ない

    static void none() {
        Proj.Snap sn = snap(true, PJ);
        List<Conv.Item> it = items(
                sess(1, "a", NOON - 1, "r", "-", "claude"), sess(2, "b", NOON - 2, "r", "-", "claude"),
                sess(6, "未分類", NOON, "r", "-", "claude"), sess(7, "未分類 2", NOON - 3, "r", "-", "codex"));
        Map<String, List<ListGroup.Row>> m = proj(it, null, false, null, lid(6), ListGroup.RECENT, sn);
        ok(!ConvTabs.strip(m, sn, lid(6)).show(), "未分類の会話では帯は出ない");
        ok(ConvTabs.strip(m, sn, lid(1)).show(), "プロジェクトの会話では出る（2 本）");
        // 古いサーバー（proj を言わない）
        Proj.Snap old = snap(false, PJ);
        m = proj(it, null, false, null, lid(1), ListGroup.RECENT, old);
        eq(0, m.size(), "古い受け口では中身を作らない");
        ok(!ConvTabs.strip(m, old, lid(1)).show(), "古い受け口では帯は出ない");
        eq(0, ConvTabs.projects(it, null, new HashSet<Long>(), false, null, null, new ConvSections(), 0, false, null, NOON, null).size(), "snap が無ければ空");
        ok(!ConvTabs.strip(null, sn, lid(1)).show(), "中身が無い");
        ok(!ConvTabs.strip(m, sn, null).show(), "開いている会話が無い");
        // 一覧に無い会話
        ok(!ConvTabs.strip(proj(it, null, false, null, null, ListGroup.RECENT, sn), sn, lid(99)).show(), "一覧に無い会話では出ない");
        // 別のプロジェクト（割り当て先が消えた）は未分類と同じ
        Proj.Snap gone = snap(true, "projs begin 2", "pj p1 0 " + b64("設計"), "pa " + lid(1) + " p9", "pa " + lid(2) + " p1", "projs end 2");
        m = proj(it, null, false, null, lid(1), ListGroup.RECENT, gone);
        ok(!ConvTabs.strip(m, gone, lid(1)).show(), "消えたプロジェクトの会話は未分類");
    }

    // ---- 帯・隣のタブ

    static void strip() {
        Proj.Snap sn = snap(true, PJ);
        List<Conv.Item> it = items(
                sess(1, "一", NOON - 3000, "r", "-", "claude"), sess(2, "二", NOON - 1000, "r", "-", "codex"),
                sess(3, "三", NOON - 2000, "r", "-", "gemini"));
        Map<String, List<ListGroup.Row>> m = proj(it, null, false, null, lid(3), ListGroup.RECENT, sn);
        eq("2 3 1", lids(m.get("p1")), "並び");
        ConvTabs.Strip s = ConvTabs.strip(m, sn, lid(2));
        ok(s.show(), "帯が出る");
        eq("設計", s.projName, "プロジェクトの名前");
        eq(0, s.cur, "先頭");
        eq(null, s.neighbor(-1), "先頭で前へ行こうとしても止まる（回らない）");
        eq(lid(3), s.neighbor(1).item.lid, "次");
        s = ConvTabs.strip(m, sn, lid(3));
        eq(lid(2), s.neighbor(-1).item.lid, "前");
        eq(lid(1), s.neighbor(1).item.lid, "次");
        s = ConvTabs.strip(m, sn, lid(1));
        eq(null, s.neighbor(1), "末尾で次へ行こうとしても止まる（回らない）");
        eq(null, s.neighbor(0), "0 は動かない");
        ok(!s.structSig().equals(ConvTabs.strip(m, sn, lid(2)).structSig()), "今の会話が替われば印が変わる（見える所へ送り直す）");
        eq(ConvTabs.strip(m, sn, lid(2)).structSig(), ConvTabs.strip(m, sn, lid(2)).structSig(), "同じなら同じ印");
        eq(null, ConvTabs.Strip.NONE.neighbor(1), "帯が無い時は隣も無い");
        eq("名前 A", ConvTabs.label(items(sess(8, "名前 A", NOON, "r", "-", "claude")).get(0)), "題は一覧の行と同じ整形（displayTitle）");
        eq("一", ConvTabs.label(it.get(0)), "題");
        // ピン留めの群（番号 pin）のタブ帯: オフラインでもピン留めで出て、名前は言語に合わせる
        Proj.Snap pinSn = snap(true, "projs begin 2", "pj pin 0 " + b64("ピン留め"), "pa " + lid(1) + " pin", "pa " + lid(2) + " pin", "projs end 2");
        List<Conv.Item> pinIt = items(sess(1, "一", NOON - 2000, "", "-", "claude"), sess(2, "二", NOON - 1000, "", "-", "codex"));
        Map<String, List<ListGroup.Row>> pm = proj(pinIt, null, false, Proj.pinnedLids(true, pinSn, Offline.Pins.EMPTY), lid(1), ListGroup.RECENT, pinSn);
        try {
            Msg.force(false);
            ConvTabs.Strip ps = ConvTabs.strip(pm, pinSn, lid(1));
            ok(ps.show(), "pin 群のタブ帯が出る");
            eq("ピン留め", ps.projName, "日本語の pin 群の名前");
            Msg.force(true);
            eq("Pinned", ConvTabs.strip(pm, pinSn, lid(1)).projName, "英語の pin 群の名前は Pinned");
        } finally {
            Msg.force(false);
        }
    }

    // ---- 「開く」の会話の選び（一番新しく動いた会話・ピンでも並びの先頭でもない）

    static void newest() {
        Proj.Snap sn = snap(true, PJ);
        List<Conv.Item> it = items(
                sess(1, "古い・ピン", NOON - 9000, "r", "-", "claude"),
                sess(2, "新しい", NOON - 1000, "r", "-", "codex"),
                sess(3, "真ん中", NOON - 5000, "r", "-", "claude"));
        // 名前順なら先頭は「古い・ピン」だが、開くのは一番新しく動いた会話
        Map<String, List<ListGroup.Row>> m = proj(it, null, false, set(lid(1)), null, ListGroup.NAME, sn);
        ok(!lids(m.get("p1")).startsWith("2"), "並びの先頭は新しい会話ではない（名前順）");
        eq(lid(2), ConvTabs.newest(m.get("p1")), "一番新しく動いた会話を開く");
        eq(null, ConvTabs.newest(m.get("p2")), "0 本なら null（灰色）");
        eq(null, ConvTabs.newest(null), "null も null");
        // オフラインは隠れた後の中から選ぶ
        List<Conv.Item> it2 = items(sess(1, "動いている", NOON - 9000, "r", "-", "claude"), sess(2, "止まった・新しい", NOON, "", "-", "codex"));
        m = proj(it2, null, false, null, null, ListGroup.RECENT, sn);
        eq(lid(1), ConvTabs.newest(m.get("p1")), "隠れた会話は開かない");
        m = proj(it2, null, true, null, null, ListGroup.RECENT, sn);
        eq(lid(2), ConvTabs.newest(m.get("p1")), "表示にすれば全部の中の一番新しい会話");
        // 1 本だけでも開ける（帯は出ない）
        m = proj(items(sess(1, "ひとつ", NOON, "r", "-", "claude")), null, false, null, null, ListGroup.RECENT, sn);
        eq(lid(1), ConvTabs.newest(m.get("p1")), "1 本でも開ける");
        eq("開く", ConvTabs.OPEN(), "言葉");
    }

    // ---- スワイプ（画面の幅 400dp・密度 2 → 800px）

    static void swipe() {
        float d = 2f, w = 800f;
        eq(1, ConvTabs.swipe(-200, 10, 200, 400, w, d, false), "左へはらうと次のタブ");
        eq(-1, ConvTabs.swipe(200, -10, 200, 400, w, d, false), "右へはらうと前のタブ");
        eq(0, ConvTabs.swipe(-100, 0, 200, 400, w, d, false), "短い（72dp 未満）と動かない");
        eq(1, ConvTabs.swipe(-145, 0, 200, 400, w, d, false), "72dp ちょうど超えれば動く");
        eq(0, ConvTabs.swipe(-200, 150, 200, 400, w, d, false), "縦にも動いた（縦が横の 1/3 を超える）時は縦スクロールのまま");
        eq(0, ConvTabs.swipe(-200, 100, 200, 400, w, d, false), "縦が横の半分（旧条件の倍）でももう動かない");
        eq(0, ConvTabs.swipe(-200, 67, 200, 400, w, d, false), "縦が横の 1/3 をわずかに超えると動かない");
        eq(1, ConvTabs.swipe(-210, 70, 200, 400, w, d, false), "縦がちょうど横の 1/3 までは動く");
        eq(-1, ConvTabs.swipe(210, -70, 200, 400, w, d, false), "右へでも縦が横の 1/3 までは前のタブ");
        eq(0, ConvTabs.swipe(210, 80, 200, 400, w, d, false), "右へでも縦が 1/3 を超えると動かない");
        eq(0, ConvTabs.swipe(-200, 10, 600, 400, w, d, false), "長くかけた（長押しの選択など）は動かない");
        eq(0, ConvTabs.swipe(-200, 10, 200, 40, w, d, false), "左の端（24dp＝48px 以内）は動かない");
        eq(0, ConvTabs.swipe(-200, 10, 200, 770, w, d, false), "右の端も動かない");
        eq(1, ConvTabs.swipe(-200, 10, 200, 50, w, d, false), "端のすぐ内側は動く");
        eq(0, ConvTabs.swipe(-200, 10, 200, 400, w, d, true), "横に送れるコードの枠・表の上は動かない");
        eq(0, ConvTabs.swipe(-200, 10, 200, 400, 0, d, false), "幅が分からない時は動かない");
        eq(0, ConvTabs.swipe(0, 0, 50, 400, w, d, false), "ただのタップは動かない");
    }

    // ---- 確かめを出さない・CANCEL・自動で送る（ソースの読み・Android 側を動かさずに監視する）

    static void noConfirm(String root) throws Exception {
        String act = read(root, "android-remote/src/io/github/kobaaiapps/waai/RemoteActivity.java");
        int a = act.indexOf("private void switchConvTab(");
        int b = act.indexOf("private void doSwitchConv(", a);
        ok(a > 0 && b > a, "switchConvTab がある");
        String body = act.substring(a, b);
        ok(!body.contains("AlertDialog") && !body.contains(".show()") && !body.contains("needsConfirm"), "タブ・スワイプの切り替えで確かめのダイアログを出さない");
        ok(body.contains("doSwitchConv(lid);"), "そのまま切り替える（書きかけは会話ごとの setConvDraft に残る）");
        ok(act.contains("svc.setConvDraft(cvFieldLid, e.toString());"), "欄を打つたびに会話ごとの書きかけを覚える");
        ok(!act.contains("ConvTabs.CONFIRM") && !act.contains("ConvTabs.needsConfirm"), "確かめの言葉・判定を使っていない");
        String sw = read(root, "android-remote/src/io/github/kobaaiapps/waai/TabSwipe.java");
        int u = sw.indexOf("if (dir != 0) {");
        int h = sw.indexOf("host.swiped(dir);", u);
        ok(u > 0 && h > u, "はらいが決まった所がある");
        String dec = sw.substring(u, h);
        ok(dec.contains("setAction(MotionEvent.ACTION_CANCEL)") && dec.contains("super.dispatchTouchEvent(cancel)"), "決まった時は子へ ACTION_CANCEL を渡す");
        ok(!dec.contains("super.dispatchTouchEvent(e)"), "決まった時は ACTION_UP を子へ渡さない");
        int t = act.indexOf("private void tabLaidOut()");
        ok(act.contains("cvTabScroll.getViewTreeObserver().addOnGlobalLayoutListener(") && act.contains("if (cvTabPend) tabLaidOut();"),
                "置き直した後は寸法が同じでも配置の後に必ず今のタブへ送る（配置の最中には動かさない）");
        ok(t > 0 && !act.contains("cvTabRow.addOnLayoutChangeListener"), "寸法が変わった時だけ呼ぶ道は使わない");
        ok(act.contains("rbBand = text(\"\", Style.T_BODY + 1, p.roles.legacy ? 0xFFFFFFFF : p.fg);"), "和紙は要約の帯の字を元の白のまま");
    }

    static String read(String root, String rel) throws Exception {
        return new String(java.nio.file.Files.readAllBytes(new java.io.File(root, rel).toPath()), StandardCharsets.UTF_8);
    }
}
