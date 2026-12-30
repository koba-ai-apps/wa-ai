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
import io.github.kobaaiapps.waai.core.ListGroup;
import io.github.kobaaiapps.waai.core.Offline;
import io.github.kobaaiapps.waai.core.Proj;

/**
 * オフライン（今動いていない会話）を隠す・ピン留め（core/Offline）の試験。
 * 判定（印 r/l の組み合わせ・種類で分けない）・要対応/星でも隠れる・ピンと開いている会話は出る・件数・表示にすれば全部・
 * 「プロジェクト別」（空の見出しは残る・数は隠した物を除く）・ピンの覚え（読み書き・上限 200・90 日）。javac と java だけ。
 */
public class OfflineTest {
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

    static final long NOON = java.time.ZonedDateTime.of(2026, 12, 19, 12, 0, 0, 0, java.time.ZoneId.of("Asia/Tokyo")).toInstant().toEpochMilli();
    static final long DAY = 24L * 3_600_000L;

    /** sessions 4 の 1 行（flags は s r a f o l の並び・返事のカードの番号 rid は - か数）。 */
    static String sess(int i, String title, long last, String flags, String rid, String src) {
        return lid(i) + "," + b64(title) + "," + last + "," + (flags.isEmpty() ? "-" : flags) + "," + rid + "," + src;
    }

    static List<Conv.Item> items(String... rows) {
        List<Conv.Item> it = Conv.sessions("sessions " + String.join(" ", rows));
        ok(it != null && it.size() == rows.length, "一覧の行が読める");
        return it;
    }

    static Set<String> set(String... a) {
        return new HashSet<>(Arrays.asList(a));
    }

    static String lids(List<Conv.Item> l) {
        StringBuilder b = new StringBuilder();
        for (Conv.Item it : l) b.append(it.lid.substring(6, 14)).append(' ');
        return b.toString().trim();
    }

    public static void main(String[] a) throws Exception {
        judge();
        filter();
        listing();
        hiddenRids();
        project();
        pins();
        presence();
        keepAlive();
        queued();
        alias();
        System.out.println("OfflineTest ok（" + n + "）");
    }

    // ---- 判定（印 r・l）

    static void judge() {
        List<Conv.Item> it = items(
                sess(1, "止まった", NOON, "", "-", "claude"),                  // 印なし＝オフライン
                sess(2, "動いている", NOON, "r", "-", "claude"),               // 印 r
                sess(3, "生きたCLI", NOON, "al", "-", "claude"),              // 印 a＋l（live）
                sess(4, "星だけ", NOON, "s", "-", "claude"),                   // 星付きでも動いていなければオフライン
                sess(5, "要対応", NOON, "", "7", "claude"),                    // 返事のカードがあっても動いていなければオフライン
                sess(6, "星と動く", NOON, "sr", "-", "codex"),
                sess(7, "ACP止まり", NOON, "ao", "-", "gcli"),                // 種類を分けない
                sess(8, "Codex止まり", NOON, "o", "-", "codex"),
                sess(9, "Orca動く", NOON, "ral", "-", "codex"));
        boolean[] want = {true, false, false, true, true, false, true, true, false};
        for (int i = 0; i < want.length; i++) eq(want[i], Offline.offline(it.get(i)), "オフラインの判定 " + (i + 1));
        // 印 l だけ（a が無い）は読み取りで live にならない＝今の読みのまま（r も無ければオフライン）
        eq(true, Offline.offline(items(sess(10, "l だけ", NOON, "l", "-", "claude")).get(0)), "a の無い l は live でない");
    }

    // ---- 会話ごとの付け足し（pres・ka・al・cbq の行）と、オンライン・オフラインの印（Presence）

    static void presence() {
        List<Conv.Item> it = items(
                sess(1, "止まった", NOON, "", "-", "claude"),
                sess(2, "動いている", NOON, "r", "-", "claude"),
                sess(3, "生きたCLI", NOON, "al", "-", "codex"),
                sess(4, "ACP止まり", NOON, "ao", "-", "gcli"));
        eq(io.github.kobaaiapps.waai.core.Presence.OFFLINE, io.github.kobaaiapps.waai.core.Presence.of(it.get(0)), "行が来る前は印のまま: 印なし＝オフライン");
        eq(io.github.kobaaiapps.waai.core.Presence.ONLINE, io.github.kobaaiapps.waai.core.Presence.of(it.get(1)), "印 r＝オンライン");
        eq(io.github.kobaaiapps.waai.core.Presence.ONLINE, io.github.kobaaiapps.waai.core.Presence.of(it.get(2)), "印 a＋l＝オンライン（種類で分けない）");
        eq(io.github.kobaaiapps.waai.core.Presence.OFFLINE, io.github.kobaaiapps.waai.core.Presence.of(it.get(3)), "ACP の止まり＝オフライン");
        for (Conv.Item x : it) eq(Offline.offline(x), !io.github.kobaaiapps.waai.core.Presence.online(x), "隠す判定と同じ決め: " + x.lid);
        eq("オフライン", io.github.kobaaiapps.waai.core.Presence.label(it.get(0)), "名前（オフライン）");
        eq("オンライン", io.github.kobaaiapps.waai.core.Presence.label(it.get(1)), "名前（オンライン）");
        eq("オンライン（動いていて送れます）", io.github.kobaaiapps.waai.core.Presence.explain(it.get(1)), "オンラインの説明");
        eq("オフライン（止まっている会話です）", io.github.kobaaiapps.waai.core.Presence.explain(it.get(0)), "起こし直せるか分からない間は止まっているだけ");
        eq(null, io.github.kobaaiapps.waai.core.Presence.sendNote(it.get(0)), "分からない間は「起こし直す」と言わない");
        // pres の行の読み
        io.github.kobaaiapps.waai.core.Presence.Line l1 = io.github.kobaaiapps.waai.core.Presence.pres("pres " + lid(1) + " off wake 0");
        ok(l1 != null && !l1.on && "wake".equals(l1.why) && l1.rc == io.github.kobaaiapps.waai.core.Presence.RC_OFF, "off wake 0");
        io.github.kobaaiapps.waai.core.Presence.Line l2 = io.github.kobaaiapps.waai.core.Presence.pres("pres " + lid(2) + " on - 1");
        ok(l2 != null && l2.on && l2.why == null && l2.rc == io.github.kobaaiapps.waai.core.Presence.RC_ON, "on - 1");
        io.github.kobaaiapps.waai.core.Presence.Line l3 = io.github.kobaaiapps.waai.core.Presence.pres("pres " + lid(3) + " off nodir -");
        ok(l3 != null && !l3.on && "nodir".equals(l3.why) && l3.rc == io.github.kobaaiapps.waai.core.Presence.RC_UNKNOWN, "off nodir -");
        eq(null, io.github.kobaaiapps.waai.core.Presence.pres("pres " + lid(3) + " off nodir"), "欄が足りない行は読み飛ばす");
        eq(null, io.github.kobaaiapps.waai.core.Presence.pres("pres bad on - 1"), "番号の形の外は読み飛ばす");
        eq(null, io.github.kobaaiapps.waai.core.Presence.pres("pres " + lid(3) + " maybe - 1"), "on・off 以外は読み飛ばす");
        eq(null, io.github.kobaaiapps.waai.core.Presence.pres("pres " + lid(3) + " on - 2"), "rc の形の外は読み飛ばす");
        // カードへ写す（一覧は来るたび作り直される＝ConvExt が覚えて写す）
        io.github.kobaaiapps.waai.core.ConvExt ext = new io.github.kobaaiapps.waai.core.ConvExt();
        ok(ext.put(io.github.kobaaiapps.waai.core.Presence.pres("pres " + lid(1) + " off wake 0")), "新しい行は変わった");
        ok(!ext.put(io.github.kobaaiapps.waai.core.Presence.pres("pres " + lid(1) + " off wake 0")), "同じ行は変わらない");
        ext.put(io.github.kobaaiapps.waai.core.Presence.pres("pres " + lid(2) + " on - 1"));
        ext.put(io.github.kobaaiapps.waai.core.Presence.pres("pres " + lid(3) + " off running -"));
        ext.put(io.github.kobaaiapps.waai.core.Presence.pres("pres " + lid(4) + " on - -"));
        ext.apply(it);
        eq(io.github.kobaaiapps.waai.core.Presence.OFFLINE, io.github.kobaaiapps.waai.core.Presence.of(it.get(0)), "pres off＝オフライン");
        ok(it.get(0).wake && it.get(0).noWake == null, "wake＝起こし直せる");
        eq("止まっている会話です。送ると起こし直します", io.github.kobaaiapps.waai.core.Presence.sendNote(it.get(0)), "wake の会話へ送る時の一言");
        eq("オフライン（止まっている会話です。送ると起こし直します）", io.github.kobaaiapps.waai.core.Presence.explain(it.get(0)), "wake の説明");
        eq(io.github.kobaaiapps.waai.core.Presence.ONLINE, io.github.kobaaiapps.waai.core.Presence.of(it.get(1)), "pres on＝オンライン");
        eq("オンライン・Remote Control がつながっています", io.github.kobaaiapps.waai.core.Presence.explain(it.get(1)), "rc 1 は説明に出す");
        eq(io.github.kobaaiapps.waai.core.Presence.OFFLINE, io.github.kobaaiapps.waai.core.Presence.of(it.get(2)), "印 a＋l があっても pres off が決める（受け口の on・off を使う）");
        ok(Offline.offline(it.get(2)), "「オフラインを隠す」も pres を使う");
        eq("running", it.get(2).noWake, "起こし直せない訳の語");
        eq("オフライン（止まっています。起こし直せません: 別の場所で動いている会話です）", io.github.kobaaiapps.waai.core.Presence.explain(it.get(2)), "起こし直せない訳つきの説明");
        eq("止まっている会話で、起こし直せません: 別の場所で動いている会話です", io.github.kobaaiapps.waai.core.Presence.sendNote(it.get(2)), "起こし直せない訳つきの一言");
        eq(io.github.kobaaiapps.waai.core.Presence.ONLINE, io.github.kobaaiapps.waai.core.Presence.of(it.get(3)), "印の無い ACP も pres on ならオンライン");
        eq("オンライン（動いていて送れます）", io.github.kobaaiapps.waai.core.Presence.explain(it.get(3)), "rc - は何も足さない");
        ok(!Offline.offline(it.get(3)), "pres on の会話は隠さない");
        it.get(1).rc = io.github.kobaaiapps.waai.core.Presence.RC_OFF;
        eq("オンライン・Remote Control はつながっていません", io.github.kobaaiapps.waai.core.Presence.explain(it.get(1)), "rc 0");
        eq(null, io.github.kobaaiapps.waai.core.Presence.sendNote(it.get(1)), "オンラインは出さない");
        ext.clear();
        List<Conv.Item> again = items(sess(1, "止まった", NOON, "", "-", "claude"), sess(2, "動いている", NOON, "r", "-", "claude"));
        ext.apply(again);
        eq(io.github.kobaaiapps.waai.core.Presence.AUTO, again.get(0).presence, "つなぎ直したら受け口が送り直す＝それまでは印");
        // 読むだけの会話へは「起こし直す」を言わない
        Conv.Item ro = items(sess(5, "読むだけ", NOON, "o", "-", "codex")).get(0);
        ro.wake = true;
        eq(null, io.github.kobaaiapps.waai.core.Presence.sendNote(ro), "読むだけの会話には出さない");
        eq(io.github.kobaaiapps.waai.core.Presence.OFFLINE, io.github.kobaaiapps.waai.core.Presence.of(null), "null＝オフライン");
        // 一覧から消えた会話の分は捨てる
        io.github.kobaaiapps.waai.core.ConvExt e2 = new io.github.kobaaiapps.waai.core.ConvExt();
        e2.put(io.github.kobaaiapps.waai.core.Presence.pres("pres " + lid(9) + " on - -"));
        e2.retain(again);
        List<Conv.Item> nine = items(sess(9, "九", NOON, "", "-", "claude"));
        e2.apply(nine);
        eq(io.github.kobaaiapps.waai.core.Presence.AUTO, nine.get(0).presence, "一覧に無かった間に捨てた");
    }

    // ---- 「自動で再起動」（KeepAlive・ka の行）

    static void keepAlive() {
        List<Conv.Item> it = items(
                sess(1, "入っている", NOON, "alb", "-", "claude"),
                sess(2, "入れられる", NOON, "al", "-", "claude"),
                sess(3, "対象外", NOON, "alb", "-", "claude"),
                sess(4, "行なし", NOON, "", "-", "claude"));
        io.github.kobaaiapps.waai.core.ConvExt ext = new io.github.kobaaiapps.waai.core.ConvExt();
        String[] k1 = io.github.kobaaiapps.waai.core.KeepAlive.ka("ka " + lid(1) + " 1");
        ok(k1 != null && k1[0].equals(lid(1)) && k1[1].equals("1"), "ka の読み（1）");
        eq(io.github.kobaaiapps.waai.core.KeepAlive.ON, io.github.kobaaiapps.waai.core.KeepAlive.state("1"), "1＝入っている");
        eq(io.github.kobaaiapps.waai.core.KeepAlive.OFF, io.github.kobaaiapps.waai.core.KeepAlive.state("0"), "0＝入っていない");
        eq(io.github.kobaaiapps.waai.core.KeepAlive.NONE, io.github.kobaaiapps.waai.core.KeepAlive.state("-"), "-＝この会話では出さない");
        eq(null, io.github.kobaaiapps.waai.core.KeepAlive.ka("ka " + lid(1) + " 2"), "形の外の状態は読み飛ばす");
        eq(null, io.github.kobaaiapps.waai.core.KeepAlive.ka("ka " + lid(1)), "欄が足りない行は読み飛ばす");
        eq(null, io.github.kobaaiapps.waai.core.KeepAlive.ka("ka bad 1"), "番号の形の外は読み飛ばす");
        ext.put(lid(1), io.github.kobaaiapps.waai.core.KeepAlive.ON);
        ext.put(lid(2), io.github.kobaaiapps.waai.core.KeepAlive.OFF);
        ext.put(lid(3), io.github.kobaaiapps.waai.core.KeepAlive.state("-"));
        ok(!ext.put(lid(3), io.github.kobaaiapps.waai.core.KeepAlive.NONE), "同じ状態は変わらない");
        ext.apply(it);
        eq(io.github.kobaaiapps.waai.core.KeepAlive.ON, it.get(0).keepalive, "ka 1＝入っている");
        eq(io.github.kobaaiapps.waai.core.KeepAlive.OFF, it.get(1).keepalive, "ka 0＝入れられる");
        eq(io.github.kobaaiapps.waai.core.KeepAlive.NONE, it.get(2).keepalive, "ka -＝出さない");
        eq(io.github.kobaaiapps.waai.core.KeepAlive.NONE, it.get(3).keepalive, "行が来ていない会話は出さない");
        ok(io.github.kobaaiapps.waai.core.KeepAlive.on(it.get(0)) && !io.github.kobaaiapps.waai.core.KeepAlive.on(it.get(1)), "入っているか");
        ok(io.github.kobaaiapps.waai.core.KeepAlive.offered(it.get(1), true) && !io.github.kobaaiapps.waai.core.KeepAlive.offered(it.get(1), false)
                && !io.github.kobaaiapps.waai.core.KeepAlive.offered(it.get(2), true), "出すのは caps と ka の行の両方がある時だけ");
        // sessions の印（仮の k・K）はもう使わない＝今までの形の外は読み飛ばす
        eq(null, Conv.sessions("sessions " + lid(7) + "," + b64("x") + "," + NOON + ",rk,-,claude"), "仮の印 k は読まない（今までの印だけ）");
        eq("keepalive 1", io.github.kobaaiapps.waai.core.KeepAlive.CMD_ON, "接続ごとに言う語");
        eq("keepalive " + lid(1) + " on", io.github.kobaaiapps.waai.core.KeepAlive.line(lid(1), true), "入れる命令");
        eq("keepalive " + lid(1) + " off", io.github.kobaaiapps.waai.core.KeepAlive.line(lid(1), false), "外す命令");
        eq(null, io.github.kobaaiapps.waai.core.KeepAlive.line("x y", true), "形の外の番号は送らない");
        eq(null, io.github.kobaaiapps.waai.core.KeepAlive.line(null, true), "null は送らない");
        String[] k = io.github.kobaaiapps.waai.core.KeepAlive.kad("kad " + lid(1) + " ok");
        ok(k != null && k[0].equals(lid(1)) && k[1].equals("ok"), "kad の読み");
        eq(null, io.github.kobaaiapps.waai.core.KeepAlive.kad("kad " + lid(1)), "語が無い kad は読み飛ばす");
        eq(null, io.github.kobaaiapps.waai.core.KeepAlive.kad("kad bad ok"), "番号の形が違う kad は読み飛ばす");
        eq(null, io.github.kobaaiapps.waai.core.KeepAlive.kad("kad " + lid(1) + " OK"), "語の形が違う kad は読み飛ばす");
        eq("自動で再起動を入れました", io.github.kobaaiapps.waai.core.KeepAlive.note("ok", true), "訳 ok（入れた）");
        eq("自動で再起動を外しました", io.github.kobaaiapps.waai.core.KeepAlive.note("ok", false), "訳 ok（外した）");
        eq("この会話では切り替えられませんでした", io.github.kobaaiapps.waai.core.KeepAlive.note("refused", true), "訳 refused");
        eq("この PC では自動で再起動を使えません", io.github.kobaaiapps.waai.core.KeepAlive.note("nosh", true), "訳 nosh");
        eq("自動で再起動を切り替えられませんでした", io.github.kobaaiapps.waai.core.KeepAlive.note("error", true), "訳 error");
        ok(io.github.kobaaiapps.waai.core.KeepAlive.note("zzz", true).contains("zzz"), "知らない語はそのまま添える");
        eq("✓ 自動で再起動", io.github.kobaaiapps.waai.core.KeepAlive.menuLabel(true), "入っていれば印付き");
        eq("自動で再起動", io.github.kobaaiapps.waai.core.KeepAlive.menuLabel(false), "切なら印なし");
    }

    // ---- 作業中に送った文の印（cbq の行・Block.queued）

    static void queued() {
        Conv.Board bd = new Conv.Board();
        bd.watch(lid(1));
        ok(bd.start(lid(1), 1), "板を始める");
        Conv.Block u = Conv.block("cb 1 5 u 1000 " + b64("普通の発言"));
        Conv.Block q = Conv.block("cb 1 6 u 1000 " + b64("作業中に送った文"));
        ok(u != null && q != null && u.kind == 'u' && q.kind == 'u' && !u.queued && !q.queued, "cb は今まで通り（u のまま・印なし）");
        ok(bd.add(u) && bd.add(q), "塊を足す");
        long[] c = Conv.cbq("cbq 1 6");
        ok(c != null && c[0] == 1 && c[1] == 6, "cbq の読み");
        eq(null, Conv.cbq("cbq 1"), "欄が足りない行は読み飛ばす");
        eq(null, Conv.cbq("cbq x 6"), "形の外は読み飛ばす");
        ok(bd.markQueued(1, 6), "印を付ける");
        ok(q.queued && !u.queued, "付いたのは直前の発言だけ");
        ok(!bd.markQueued(1, 6), "同じ印は変わらない");
        ok(!bd.markQueued(2, 6) && !bd.markQueued(1, 99), "番や通しが違えば何もしない");
        ok(bd.markQueued(1, 5) && u.queued, "別の発言に付ければそちらへ");
        // 前の方（cbo）の発言も印が付く（読み終えるまで溜めている塊も）
        Conv.Block o = Conv.olderBlock("cbo 1 -3 u 1000 " + b64("前の方の作業中の文"));
        ok(o != null && o.kind == 'u' && !o.queued, "cbo も u のまま");
        eq(null, Conv.block("cb 1 7 q 1000 " + b64("もう来ない種類")), "仮の種類 q は読まない（今までの種類だけ）");
        eq("作業中に送った", io.github.kobaaiapps.waai.core.Msg.t("conv.queued_note"), "吹き出しの下の字");
    }

    // ---- 会話の呼び名（Alias・al の行）

    static void alias() {
        List<Conv.Item> it = items(sess(1, "本当の名前", NOON, "r", "-", "claude"), sess(2, "呼び名なし", NOON, "r", "-", "claude"),
                sess(3, "🔵 経理の作業＠机", NOON, "r", "-", "claude"));
        io.github.kobaaiapps.waai.core.ConvExt ext = new io.github.kobaaiapps.waai.core.ConvExt();
        String[] a1 = io.github.kobaaiapps.waai.core.Alias.al("al " + lid(1) + " " + b64("経理の呼び名"));
        ok(a1 != null && a1[0].equals(lid(1)) && "経理の呼び名".equals(a1[1]), "al の読み");
        String[] a2 = io.github.kobaaiapps.waai.core.Alias.al("al " + lid(1) + " -");
        ok(a2 != null && a2[1] == null, "- は消えた");
        eq(null, io.github.kobaaiapps.waai.core.Alias.al("al " + lid(1)), "欄が足りない行は読み飛ばす");
        eq(null, io.github.kobaaiapps.waai.core.Alias.al("al bad -"), "番号の形の外は読み飛ばす");
        ok(io.github.kobaaiapps.waai.core.Alias.al("al " + lid(1) + " !!!")[1] == null, "字の形の外は呼び名なし");
        StringBuilder big = new StringBuilder();
        for (int i = 0; i < 100; i++) big.append('あ');
        eq(60, io.github.kobaaiapps.waai.core.Alias.al("al " + lid(1) + " " + b64(big.toString()))[1].codePointCount(0, 60), "長い呼び名は 60 字で切る");
        eq("A", io.github.kobaaiapps.waai.core.Alias.al("al " + lid(1) + " " + b64("A\u0007"))[1], "制御の字は除く");
        ok(ext.putAlias(lid(1), "経理の呼び名"), "付いた");
        ok(!ext.putAlias(lid(1), "経理の呼び名"), "同じなら変わらない");
        ext.apply(it);
        eq("経理の呼び名", it.get(0).alias, "呼び名を札へ写す");
        eq("経理の呼び名", it.get(0).displayTitle(), "表示の題は呼び名");
        eq("本当の名前", it.get(0).realTitle(), "本当の名前は残る");
        ok(it.get(0).hasAlias() && !it.get(1).hasAlias(), "hasAlias");
        eq("呼び名なし", it.get(1).displayTitle(), "呼び名なしは本当の名前");
        eq("経理の作業", it.get(2).displayTitle(), "呼び名なしの題は今まで通り（絵文字と略名を外す）");
        ok(ext.putAlias(lid(1), null), "消えた");
        ext.apply(it);
        eq(null, it.get(0).alias, "消えたら本当の名前に戻る");
        eq("本当の名前", it.get(0).displayTitle(), "戻った題");
        eq("alias 1", io.github.kobaaiapps.waai.core.Alias.CMD_ON, "接続ごとに言う語");
        // 命令
        eq("alias " + lid(1) + " " + b64("経理"), io.github.kobaaiapps.waai.core.Alias.line(lid(1), "経理"), "付ける命令");
        eq("alias " + lid(1) + " -", io.github.kobaaiapps.waai.core.Alias.line(lid(1), null), "消す命令（null）");
        eq("alias " + lid(1) + " -", io.github.kobaaiapps.waai.core.Alias.line(lid(1), "  "), "消す命令（空）");
        eq(null, io.github.kobaaiapps.waai.core.Alias.line("x y", "経理"), "番号の形の外は送らない");
        eq(null, io.github.kobaaiapps.waai.core.Alias.line(null, "経理"), "null の番号は送らない");
        eq(null, io.github.kobaaiapps.waai.core.Alias.line(lid(1), "あ\u0007い"), "制御の字入りは送らない");
        eq(null, io.github.kobaaiapps.waai.core.Alias.line(lid(1), big.toString()), "61 字以上は送らない");
        StringBuilder ok60 = new StringBuilder();
        for (int i = 0; i < 60; i++) ok60.append('あ');
        ok(io.github.kobaaiapps.waai.core.Alias.line(lid(1), ok60.toString()) != null, "60 字は送れる");
        // 入力の訳
        eq(null, io.github.kobaaiapps.waai.core.Alias.nameError(""), "空は使える（消す）");
        eq(null, io.github.kobaaiapps.waai.core.Alias.nameError(ok60.toString()), "60 字は使える");
        eq("呼び名は 60 字までです", io.github.kobaaiapps.waai.core.Alias.nameError(big.toString()), "61 字以上の訳");
        eq("あい", io.github.kobaaiapps.waai.core.Alias.clean(" あ\u0007い "), "掃除");
        // 訳の行
        String[] k = io.github.kobaaiapps.waai.core.Alias.aliasd("aliasd " + lid(1) + " ok");
        ok(k != null && k[0].equals(lid(1)) && k[1].equals("ok"), "aliasd の読み");
        eq(null, io.github.kobaaiapps.waai.core.Alias.aliasd("aliasd " + lid(1)), "語が無い訳は読み飛ばす");
        eq(null, io.github.kobaaiapps.waai.core.Alias.aliasd("aliasd bad ok"), "番号の形の外は読み飛ばす");
        eq("呼び名を付けました", io.github.kobaaiapps.waai.core.Alias.note("ok", false), "訳 ok（付けた）");
        eq("元の名前に戻しました", io.github.kobaaiapps.waai.core.Alias.note("ok", true), "訳 ok（消した）");
        eq("この呼び名は使えません", io.github.kobaaiapps.waai.core.Alias.note("bad", false), "訳 bad");
        eq("会話が変わっていました。もう一度どうぞ", io.github.kobaaiapps.waai.core.Alias.note("stale", false), "訳 stale");
        ok(io.github.kobaaiapps.waai.core.Alias.note("zzz", false).contains("zzz"), "知らない語は添える");
        eq("名前を変更…", io.github.kobaaiapps.waai.core.Alias.RENAME(), "メニューの字");
        eq("本当の名前: 元", io.github.kobaaiapps.waai.core.Alias.real("元"), "本当の名前の行");
    }

    // ---- 隠す・ピン・開いている会話・件数

    static void filter() {
        List<Conv.Item> it = items(
                sess(1, "止まった", NOON, "", "-", "claude"),
                sess(2, "動いている", NOON - 1000, "r", "-", "claude"),
                sess(3, "生きたCLI", NOON - 2000, "al", "-", "codex"),
                sess(4, "星だけ", NOON - 3000, "s", "-", "claude"),
                sess(5, "要対応", NOON - 4000, "", "7", "claude"));
        Offline.Result r = Offline.filter(it, false, null, null);
        eq("00000002 00000003", lids(r.shown), "動いている物だけ残る（並びはそのまま）");
        eq(3, r.hidden, "隠した数（要対応・星付きも数える）");
        eq("3 件のオフラインを非表示", Offline.hiddenText(r.hidden), "最後の 1 行の言葉");
        eq(null, Offline.hiddenText(0), "0 件なら出さない");

        r = Offline.filter(it, false, set(lid(4)), null);
        eq("00000002 00000003 00000004", lids(r.shown),"ピン留めはオフラインでも出る（並びは一覧のまま）");
        eq(2, r.hidden, "ピンを除いた数");

        r = Offline.filter(it, false, null, lid(5));
        eq("00000002 00000003 00000005", lids(r.shown), "今開いている会話は出る");
        eq(2, r.hidden, "開いている会話を除いた数");

        r = Offline.filter(it, false, set(lid(1), lid(4)), lid(4));
        eq(1, r.hidden,"ピンと開いているが重なっても数え間違えない（隠すのは 5 だけ）");
        eq("00000001 00000002 00000003 00000004", lids(r.shown), "ピン・開いている・動いている");

        r = Offline.filter(it, true, null, null);
        eq(5, r.shown.size(), "表示にすれば全部");
        eq(0, r.hidden, "表示なら隠した数は 0");

        r = Offline.filter(new ArrayList<Conv.Item>(), false, null, null);
        eq(0, r.shown.size() + r.hidden, "空の一覧");
        r = Offline.filter(null, false, null, null);
        eq(0, r.shown.size() + r.hidden, "null の一覧");

        // 全部オフラインなら全部隠れる（一覧は空・言葉は「動いている会話はありません」）
        List<Conv.Item> dead = items(sess(1, "a", NOON, "", "-", "claude"), sess(2, "b", NOON, "s", "-", "codex"));
        r = Offline.filter(dead, false, null, null);
        eq(0, r.shown.size(), "全部オフライン");
        eq(2, r.hidden, "全部隠した数");
        eq("動いている会話はありません", Offline.NONE_ACTIVE(), "出る会話が無い時の言葉");
    }

    // ---- 一覧を出している間は開いている会話が無い（オフラインの会話を開いて「‹ 一覧」で戻ると隠れずに残った）

    static void listing() {
        List<Conv.Item> it = items(
                sess(1, "止まった", NOON, "", "-", "claude"),
                sess(2, "動いている", NOON - 1000, "r", "-", "claude"));
        String want = lid(1);   // 会話の番号はパネルを閉じても覚えている
        // 直す前の呼び方（覚えている番号をそのまま渡す）だとオフラインの会話が一覧に残る
        eq("00000001 00000002", lids(Offline.filter(it, false, null, want).shown), "再現: 覚えている番号をそのまま渡すと残る");
        // 直した呼び方: 一覧を出している間は開いている会話なし
        Offline.Result r = Offline.filter(it, false, null, Offline.openLid(true, want));
        eq("00000002", lids(r.shown), "一覧を出している間は、覚えている会話も隠す");
        eq(1, r.hidden, "隠した数");
        // パネルを開いている間は開いている会話は隠さない
        eq(want, Offline.openLid(false, want), "板を開いている間は番号をそのまま");
        eq(null, Offline.openLid(true, null), "番号が無ければ null");
        eq("00000001 00000002", lids(Offline.filter(it, false, null, Offline.openLid(false, want)).shown), "開いている会話は出る");
    }

    // ---- 隠した会話の返事のカード（返事待ちの丸に数えない・直接開く先にしない）

    static void hiddenRids() {
        List<Conv.Item> it = items(
                sess(1, "止まった要対応", NOON, "", "7", "claude"),
                sess(2, "動いている要対応", NOON - 1000, "r", "8", "claude"),
                sess(3, "止まった・ピン", NOON - 2000, "", "9", "codex"),
                sess(4, "止まった・開いている", NOON - 3000, "", "10", "claude"),
                sess(5, "止まった・札なし", NOON - 4000, "", "-", "claude"));
        eq(0, Offline.hiddenRids(it, true, null, null).size(), "表示にすれば隠した物は無い");
        Set<Long> h = Offline.hiddenRids(it, false, set(lid(3)), lid(4));
        eq(1, h.size(), "隠すのは止まっていて、ピンでも開いてもいない会話の札だけ");
        ok(h.contains(7L), "7 は隠れる");
        ok(!h.contains(8L) && !h.contains(9L) && !h.contains(10L), "動いている・ピン・開いている会話の札は数える");
        eq(2, Offline.hiddenRids(it, false, set(lid(3)), null).size(), "開いている会話が無ければ 7 と 10 が隠れる");
        eq(0, Offline.hiddenRids(null, false, null, null).size(), "null の一覧");
        // 隠した会話の分を除いて 1 本だけなら、その会話を直接開く（隠した会話は直接開く先にしない）
        Set<Long> need = new HashSet<>(Arrays.asList(7L, 8L));
        need.removeAll(Offline.hiddenRids(it, false, null, null));
        eq(lid(2), Conv.oneAsking(Offline.filter(it, false, null, null).shown, need), "隠した会話を除けば要返事は 1 本＝直接開く");
        eq(null, Conv.oneAsking(it, new HashSet<>(Arrays.asList(7L, 8L))), "隠さなければ 2 本＝一覧（今までの動き）");
    }

    // ---- プロジェクト別（空の見出しは残る・数は隠した物を除く）・状態の分け方・星の群

    static List<ListGroup.Group> build(List<Conv.Item> shown, ListGroup.View v, Proj.Snap snap) {
        List<ConvSections.Entry> es = new ConvSections().arrange(shown, new HashSet<Long>(), NOON, false);
        return ListGroup.build(es, v, false, new HashMap<String, ListGroup.Meta>(), NOON, snap);
    }

    static void project() {
        Proj.State st = new Proj.State();
        for (String l : new String[]{"projs begin 3", "pj p1 0 " + b64("設計"), "pj p2 1 " + b64("空き"),
                "pa " + lid(1) + " p1", "pa " + lid(2) + " p1", "pa " + lid(3) + " p1", "projs end 3"}) {
            Proj.Ev e = Proj.parse(l);
            ok(e != null, "読める: " + l);
            st.apply(e);
        }
        List<Conv.Item> it = items(
                sess(1, "止まった", NOON, "", "-", "claude"),
                sess(2, "動いている", NOON - 1000, "r", "-", "claude"),
                sess(3, "星の止まり", NOON - 2000, "s", "-", "claude"),
                sess(4, "未分類の止まり", NOON - 3000, "", "-", "codex"),
                sess(5, "未分類の動き", NOON - 4000, "r", "-", "codex"));
        ListGroup.View manual = new ListGroup.View(ListGroup.MANUAL, ListGroup.RECENT, true);
        Proj.Snap sn = st.snap(true);
        ok(sn.can, "プロジェクトが使える受け口");

        // 隠す前（今まで通り）
        eq("★ 星(1) 設計(2) 空き(0) 未分類(2)", desc(build(it, manual, sn)), "隠す前の群");

        // 隠した後: 数は隠した物を除く・空のプロジェクトの見出しは残る・星だけの止まりは星の群にも出ない
        Offline.Result r = Offline.filter(it, false, null, null);
        eq("設計(1) 空き(0) 未分類(1)", desc(build(r.shown, manual, sn)), "プロジェクト別でも隠す");
        eq(3, r.hidden, "隠した数");

        // ピンを付けるとその会話は出る（星の群へ＝今までの星の決めのまま）
        r = Offline.filter(it, false, set(lid(3)), null);
        eq("★ 星(1) 設計(1) 空き(0) 未分類(1)", desc(build(r.shown, manual, sn)), "ピンの会話はプロジェクト別でも出る");
        eq(2, r.hidden, "ピンを除いた数");
        r = Offline.filter(it, false, set(lid(4)), null);
        eq("設計(1) 空き(0) 未分類(2)", desc(build(r.shown, manual, sn)), "未分類の止まりもピンで出る");

        // 状態の分け方・AI 別でも同じに隠す
        r = Offline.filter(it, false, null, null);
        int rows = 0;
        for (ListGroup.Group g : build(r.shown, new ListGroup.View(ListGroup.STATE, ListGroup.RECENT, true), sn)) rows += g.rows.size();
        eq(2, rows, "状態の分け方でも動いている 2 本だけ");
        eq("Claude(1) Codex(1)", desc(build(r.shown, new ListGroup.View(ListGroup.AI, ListGroup.RECENT, true), sn)), "AI 別でも隠す");
        // 表示にすれば全部（5 本）
        r = Offline.filter(it, true, null, null);
        rows = 0;
        for (ListGroup.Group g : build(r.shown, new ListGroup.View(ListGroup.STATE, ListGroup.RECENT, true), sn)) rows += g.rows.size();
        eq(5, rows, "表示にすれば 5 本");
    }

    static String desc(List<ListGroup.Group> gs) {
        StringBuilder b = new StringBuilder();
        for (ListGroup.Group g : gs) {
            if (b.length() > 0) b.append(' ');
            b.append(g.name).append('(').append(g.rows.size()).append(')');
        }
        return b.toString();
    }

    // ---- ピンの覚え

    static void pins() {
        Offline.Pins p = Offline.Pins.EMPTY;
        eq(0, p.size(), "最初は空");
        eq("", p.text(), "空の字");
        p = p.toggle(lid(1), NOON);
        ok(p.has(lid(1)), "留めた");
        eq(1, p.size(), "1 本");
        Offline.Pins back = Offline.Pins.parse(p.text());
        ok(back.has(lid(1)), "書いた字から読める");
        eq(p.text(), back.text(), "読み書きが元と同じ");
        p = p.toggle(lid(1), NOON);
        ok(!p.has(lid(1)), "もう一度で外れる");
        eq(0, p.size(), "外れて空");
        ok(p.toggle("bad", NOON) == p, "形の外の番号は無視");
        ok(Offline.Pins.parse(null).size() == 0, "null は空");
        eq(1, Offline.Pins.parse("garbage\n" + lid(2) + "\t5\n" + lid(3) + "\tx\n" + lid(4) + "\t-1\n" + lid(5)).size(), "形の外の行は読み飛ばす（正しいのは 1 行だけ）");

        // 上限 200: 見た時刻の一番古い物を捨てる
        Offline.Pins big = Offline.Pins.EMPTY;
        for (int i = 1; i <= Offline.Pins.MAX; i++) big = big.toggle(lid(i), 1000 + i);
        eq(200, big.size(), "200 本まで入る");
        big = big.toggle(lid(999), 5000);
        eq(200, big.size(), "201 本目で数は 200 のまま");
        ok(big.has(lid(999)) && !big.has(lid(1)) && big.has(lid(2)), "一番古い物（見た時刻の古い物）を捨てる");
        // 読む時も 200 を越えない
        StringBuilder many = new StringBuilder();
        for (int i = 1; i <= 250; i++) many.append(lid(i)).append('\t').append(i).append('\n');
        eq(200, Offline.Pins.parse(many.toString()).size(), "読む時も 200 まで");

        // 90 日: 一覧に無いまま 90 日たった物は捨てる・一覧にあれば時刻を書き直して残す
        Offline.Pins q = Offline.Pins.parse(lid(1) + "\t" + (NOON - 91 * DAY) + "\n" + lid(2) + "\t" + (NOON - 89 * DAY) + "\n" + lid(3) + "\t" + (NOON - 200 * DAY));
        Offline.Pins s = q.seen(Arrays.asList(lid(3)), NOON);
        ok(!s.has(lid(1)), "一覧に無いまま 91 日たったピンは捨てる");
        ok(s.has(lid(2)), "89 日ならまだ残す");
        ok(s.has(lid(3)), "一覧にあれば 200 日前でも残す");
        ok(s.text().contains(lid(3) + "\t" + NOON), "一覧にあった会話は見た時刻を書き直す");
        eq(2, s.size(), "残りは 2 本");
        // 何も変わらない時は同じ物を返す（書き込みを省く）
        Offline.Pins fresh = Offline.Pins.EMPTY.toggle(lid(7), NOON);
        ok(fresh.seen(Arrays.asList(lid(7)), NOON + 1000) == fresh, "1 日たたないうちは書き直さない");
        ok(fresh.seen(null, NOON + 30 * DAY) == fresh, "一覧が空でも 90 日までは残す（つなぎ直しの間に消さない）");
        ok(fresh.seen(Arrays.asList(lid(7)), NOON + 2 * DAY).text().contains(lid(7) + "\t" + (NOON + 2 * DAY)), "1 日以上たてば書き直す");
        ok(!fresh.seen(null, NOON + 91 * DAY).has(lid(7)), "一覧に出ないまま 91 日で捨てる");
        ok(!fresh.seen(new ArrayList<String>(), NOON + 91 * DAY).has(lid(7)), "空の一覧が届いても 91 日たった物は捨てる（呼び手は一覧が 1 度届いた時だけ呼ぶ）");
        // 時計が戻った（見た時刻が未来）時は今へ直す
        Offline.Pins fut = Offline.Pins.parse(lid(8) + "\t" + (NOON + 10 * DAY));
        ok(fut.seen(Arrays.asList(lid(8)), NOON).text().contains(lid(8) + "\t" + NOON), "未来の時刻は今へ直す");

        // 引っ越し用: 今の一覧にある分だけ取り出し、送った分だけ覚えから消す（一覧に無い分は残る）
        Offline.Pins mig = Offline.Pins.EMPTY.toggle(lid(1), NOON).toggle(lid(2), NOON).toggle(lid(3), NOON);
        List<Conv.Item> listed = items(sess(2, "二", NOON, "", "-", "claude"), sess(3, "三", NOON - 1000, "r", "-", "codex"));
        eq(Arrays.asList(lid(2), lid(3)), mig.inList(listed), "一覧にある分だけ覚えている順で取り出す");
        Offline.Pins afterMig = mig.removeAll(Arrays.asList(lid(2), lid(3)));
        ok(afterMig.has(lid(1)) && !afterMig.has(lid(2)) && !afterMig.has(lid(3)), "送った分だけ消えて、一覧に無い分は残る");
        ok(afterMig.removeAll(Arrays.asList(lid(9))) == afterMig, "無い番号を渡しても同じ物を返す");
        ok(afterMig.removeAll(Arrays.asList(lid(1))) == Offline.Pins.EMPTY, "全部消したら EMPTY");

        // サーバー側のピン（projpin）でもアーカイブが勝つ（アーカイブした会話はピン留めしていても出さない）
        Proj.State ps = new Proj.State();
        for (String l : new String[]{"projs begin 2", "pj pin 0 " + b64("ピン留め"), "pa " + lid(2) + " pin", "pa " + lid(3) + " pin", "projs end 2"}) {
            ps.apply(Proj.parse(l));
        }
        Set<String> srvPins = Proj.pinnedLids(true, ps.snap(true), afterMig);
        ok(srvPins.contains(lid(2)) && !srvPins.contains(lid(1)), "projpin ありは一覧に無い端末ピンを表示に使わない");
        Offline.Result ar = Offline.filter(listed, false, srvPins, null, set(lid(2)));
        eq("00000003", lids(ar.shown), "アーカイブした会話はサーバー側のピン留めでも出さない");
    }
}
