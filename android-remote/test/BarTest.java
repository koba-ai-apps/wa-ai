import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Model;
import io.github.kobaaiapps.waai.core.StatusLine;
import io.github.kobaaiapps.waai.core.StopGuard;

/**
 * 止めるの誤タップの守り（StopGuard）と、ステータスバーに出す物の決め方（StatusLine）の試験（javac と java だけ）。
 * 守りは「事象の列」（出る・押す・消える・また出る）で。使用量はサーバーが送った行（usage …）を読んだ形で。
 */
public class BarTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static String b64(String s) {
        return s.isEmpty() ? "." : Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    static String lid(int i) {
        return String.format("local_%08x-0000-4000-8000-%012x", i, i);
    }

    static Conv.Item item(int i, String title, String flags, String rid) {
        return Conv.sessions("sessions " + lid(i) + "," + b64(title) + ",1000," + flags + "," + rid + ",claude").get(0);
    }

    public static void main(String[] a) {
        stopMode();
        stopGuard();
        link();
        urgent();
        usage();
        usageReal();
        usageEnglishAndSkins();
        System.out.println("BarTest ok（" + n + "）");
    }

    // 丸を「止める」にする条件: 考え中で、止める命令のある会話の時だけ
    static void stopMode() {
        eq(true, StopGuard.showStop(true, true), "考え中の CLI は止める");
        eq(false, StopGuard.showStop(true, false), "止める命令の無い会話（Claude のアプリ）は送信・後で送るのまま");
        eq(false, StopGuard.showStop(false, true), "考え中でなければ送信");
        eq(false, StopGuard.showStop(false, false), "どちらでもなければ送信");
    }

    static void stopGuard() {
        StopGuard g = new StopGuard();
        // 出ていない間は押せない
        eq(false, g.armed(0), "出る前は押せない");
        eq(false, g.tap(10_000), "出ていない間の押しは止めない");
        eq(0L, g.remaining(10_000), "出ていない時の残りは 0");
        // 出てから 0.8 秒は押せない（境界: 799ms 不可・800ms 可）
        g.shown(true, 1000);
        eq(false, g.armed(1000), "出た瞬間は押せない");
        eq(800L, g.remaining(1000), "出た瞬間の残りは 800ms");
        eq(false, g.tap(1001), "出て 1ms の押しは止めない（送信の二度押し）");
        eq(false, g.tap(1799), "出て 799ms の押しは止めない");
        eq(1L, g.remaining(1799), "799ms の残りは 1ms");
        // 続けて描いても出始めの時刻は動かさない
        g.shown(true, 1200);
        g.shown(true, 1799);
        eq(false, g.armed(1799), "描き直しで数え直さない");
        eq(true, g.armed(1800), "800ms で押せる");
        eq(0L, g.remaining(1800), "押せる時の残りは 0");
        eq(true, g.tap(1800), "出て 800ms の押しは止める");
        // 受け付けた押しの後も 0.8 秒は次の押しを受けない（連打）
        eq(false, g.tap(1900), "受け付けた直後の連打は受けない");
        eq(false, g.tap(2599), "受け付けて 799ms は受けない");
        eq(true, g.tap(2600), "受け付けて 800ms でまた受ける");
        // 消えたら忘れる＝また出たら出た時から数える
        g.shown(false, 5000);
        eq(false, g.armed(5000), "消えたら押せない");
        eq(false, g.tap(9000), "消えている間の押しは止めない");
        g.shown(true, 10_000);
        eq(false, g.tap(10_100), "また出て 100ms は押せない");
        eq(true, g.tap(10_800), "また出て 800ms で押せる");
        // 音声・「/」・添付に指が触れている間は、時間が過ぎても押せない。離れれば押せる
        g.shown(false, 19_000);
        g.hold(true);
        g.shown(true, 20_000);
        eq(false, g.armed(25_000), "指が残っている間は押せない");
        eq(false, g.tap(25_000), "指が残っている間の押しは止めない");
        eq(800L, g.remaining(25_000), "指が残っている間は少し後で見直す");
        g.hold(false);
        eq(true, g.tap(25_000), "指が離れれば押せる");
        // 描く間隔が空いた時（画面が裏に回っていた）: 出ている印が続いていれば、続きから
        StopGuard h = new StopGuard();
        h.shown(true, 0);
        h.shown(true, 60_000);
        eq(true, h.armed(60_000), "ずっと出ていれば、間が空いても押せる");
        // 消えて同じ時刻にまた出る＝新しく数える
        h.shown(false, 60_000);
        h.shown(true, 60_000);
        eq(false, h.armed(60_000), "消えてすぐ出たら数え直す");
    }

    static void link() {
        eq(StatusLine.Link.UP, StatusLine.link(true, true), "道が上がっている");
        eq(StatusLine.Link.UP, StatusLine.link(true, false), "上がっていれば道の有無に依らず UP");
        eq(StatusLine.Link.SEEK, StatusLine.link(false, true), "道はあるが上がっていない＝探している");
        eq(StatusLine.Link.DOWN, StatusLine.link(false, false), "道が無い");
        eq("接続済み", StatusLine.linkWord(StatusLine.Link.UP), "UP の言葉");
        eq("再接続中", StatusLine.linkWord(StatusLine.Link.SEEK), "SEEK の言葉");
        eq("接続できません", StatusLine.linkWord(StatusLine.Link.DOWN), "DOWN の言葉");
    }

    static void urgent() {
        List<Conv.Item> items = new ArrayList<>();
        items.add(item(1, "🔴 ❓ 見積書の様式を相談＠制", "-", "-"));      // 名前に ❓ ＝返事の要る会話
        items.add(item(2, "🔄 経理の監査＠制", "r", "-"));                  // 動いている・要対応でない
        items.add(item(3, "✅ 済んだ作業＠自", "-", "-"));
        items.add(item(4, "札の会話", "-", "7"));                            // 返事のカード 7 を持つ
        Set<Long> none = new HashSet<>();
        Set<Long> need = new HashSet<>();
        need.add(7L);
        eq(1, StatusLine.urgent(items, none, null), "❓ の会話だけ（札が要対応でない時）");
        eq(2, StatusLine.urgent(items, need, null), "返事の要る札のある会話も数える");
        eq(1, StatusLine.urgent(items, need, lid(1)), "今読んでいる会話は数えない（❓）");
        eq(1, StatusLine.urgent(items, need, lid(4)), "今読んでいる会話は数えない（札）");
        eq(2, StatusLine.urgent(items, need, lid(2)), "要対応でない会話を読んでいる時は数が変わらない");
        eq(0, StatusLine.urgent(null, need, null), "一覧がまだ無い");
        eq(0, StatusLine.urgent(new ArrayList<Conv.Item>(), need, null), "会話が無い");
        eq("要対応 0", StatusLine.urgentText(0), "0 件");
        eq("要対応 6", StatusLine.urgentText(6), "6 件");
        eq("要対応 99", StatusLine.urgentText(99), "99 件");
        eq("要対応 99+", StatusLine.urgentText(100), "100 件は 99+");
        eq("要対応 0", StatusLine.urgentText(-3), "負の数は 0");
    }

    /** サーバーの行「usage <読んだ ms> <元> <名前 b64>,<%>,<戻る ms|->…」から。 */
    static Model.Usage usageLine(String... wins) {
        StringBuilder s = new StringBuilder("usage 1765400000000 p");
        for (String w : wins) {
            String[] f = w.split("=");
            s.append(' ').append(b64(f[0])).append(',').append(f[1]).append(",-");
        }
        return Model.usage(s.toString());
    }

    static String show(List<StatusLine.Part> ps) {
        StringBuilder s = new StringBuilder();
        for (StatusLine.Part p : ps) s.append(s.length() > 0 ? "・" : "").append(p.name).append(' ').append(p.pct);
        return s.toString();
    }

    /** 読み上げの名前（期間つき）の並び。 */
    static String full(List<StatusLine.Part> ps) {
        StringBuilder s = new StringBuilder();
        for (StatusLine.Part p : ps) s.append(s.length() > 0 ? "・" : "").append(p.full).append(' ').append(p.pct);
        return s.toString();
    }

    /** モデル名つきの週の枠は字では名前だけ（読み上げは期間つき）・期間が無いと見分けられない枠は変えない。 */
    static void usageModelNames() {
        Model.Usage recv = usageLine("5時間=1", "週=2", "Fable（週）=3", "Opus（週）=4", "Sonnet（週）=5");
        eq("5時間 1%・週 2%・Fable 3%・Opus 4%・Sonnet 5%", show(StatusLine.usageParts(recv, 0)), "受け口の日本語の名前");
        eq("5時間 1%・週 2%・Fable（週） 3%・Opus（週） 4%・Sonnet（週） 5%", full(StatusLine.usageParts(recv, 0)), "読み上げは期間つき");
        Model.Usage app = usageLine("Weekly · all models=6", "Weekly · Fable=7");
        eq("週 6%・Fable 7%", show(StatusLine.usageParts(app, 0)), "アプリの英語の名前");
        eq("週 6%・週 Fable 7%", full(StatusLine.usageParts(app, 0)), "読み上げは期間つき");
        eq("週 8%", show(StatusLine.usageParts(usageLine("Codex・週=8"), 1)), "Codex の週はそのまま");
        eq("週 9%・C/G 週 10%・C/G 週 11%", show(StatusLine.usageParts(usageLine("Gemini 週=9", "Claude/GPT 週=10", "外部 週=11"), 2)), "Gemini・Claude/GPT・外部の週はそのまま");
        for (String l : new String[] {"週", "Gemini 週", "Claude/GPT 週", "Codex・週", "外部 週", "5時間", "Weekly", "Weekly · all models", "5-hour limit · Opus", "週（目安）", "（週）", ""})
            eq(null, Model.weeklyModel(l), "モデル名つきでない: " + l);
        eq("Fable", Model.weeklyModel("Fable（週）（12/20 08:30 時点）"), "時点の印つき");
        io.github.kobaaiapps.waai.core.Msg.force(true);
        eq("Weekly 2%・Fable 3%", show(StatusLine.usageParts(usageLine("週=2", "Fable（週）=3"), 0)), "en 受け口の名前");
        eq("Weekly 2%・Fable (Weekly) 3%", full(StatusLine.usageParts(usageLine("週=2", "Fable（週）=3"), 0)), "en 読み上げ");
        eq("Weekly 6%・Fable 7%", show(StatusLine.usageParts(app, 0)), "en アプリの名前");
        eq("Weekly 6%・Weekly Fable 7%", full(StatusLine.usageParts(app, 0)), "en アプリの名前の読み上げ");
        io.github.kobaaiapps.waai.core.Msg.force(false);
    }

    static void usage() {
        usageModelNames();
        // サーバーが使用量を送っていない（行が来ていない・記録なし）＝出さない
        eq(0, StatusLine.usageParts(null, 0).size(), "行が来ていない＝出さない");
        eq(0, StatusLine.usageParts(Model.usage("usage -"), 0).size(), "「usage -」＝記録なしは出さない");
        // 旧い形（枠の並び・名前で担当に振り分け）
        Model.Usage u = usageLine("5-hour limit=42", "Weekly · all models=71", "Codex・5時間=12", "Gemini 目安=5");
        eq("5時間 42%・週 71%", show(StatusLine.usageParts(u, 0)), "Claude の枠（板と同じ言い方）");
        eq("5時間 12%",show(StatusLine.usageParts(u, 1)), "Codex は頭の Codex を外す");
        eq("目安 5%", show(StatusLine.usageParts(u, 2)), "1.86: Antigravity の会話は Gemini の枠を出す（頭の Gemini は係の名前として別に付く）");
        eq(0, StatusLine.level(0) + StatusLine.level(69.9), "70% 未満はふつう");
        eq(1, StatusLine.level(70), "70% で段 1");
        eq(1, StatusLine.level(89.9), "89.9% は段 1");
        eq(2, StatusLine.level(90), "90% で段 2");
        eq(2, StatusLine.level(100), "100% は段 2");
        List<StatusLine.Part> ps = StatusLine.usageParts(usageLine("5-hour limit=91", "Weekly · all models=72.5"), 0);
        eq("5時間 91%・週 72.5%", show(ps), "小数の割合");
        eq(2, ps.get(0).level, "91% は段 2");
        eq(1, ps.get(1).level, "72.5% は段 1");
        // 担当の番号・名前
        eq(0, StatusLine.serviceOf("claude"), "claude");
        eq(0, StatusLine.serviceOf(null), "一覧の間（無し）は Claude");
        eq(1, StatusLine.serviceOf("codex"), "codex");
        eq(2, StatusLine.serviceOf("gemini"), "gemini");
        eq("Claude", StatusLine.serviceName(0), "名前 0");
        eq("Codex", StatusLine.serviceName(1), "名前 1");
        eq("Gemini", StatusLine.serviceName(2), "名前 2");
        // 枠が 1 つも無い担当（Claude の枠だけ来ている時の Codex）は空
        eq(0, StatusLine.usageParts(usageLine("5-hour limit=42"), 1).size(), "その係の枠が無ければ空");
    }

    /** usage2 の 1 群（「at:元:名前,%,-:…」）。 */
    static String grp(String... wins) {
        StringBuilder s = new StringBuilder("1797725000000:p");
        for (String w : wins) {
            String[] f = w.split("=");
            s.append(':').append(b64(f[0])).append(',').append(f[1]).append(",-");
        }
        return s.toString();
    }

    /**
     * 配布サーバー（元 p）の本物の名前。「Antigravity Gemini 5時間（1/20 08:52 時点）」は 50 バイト＝base64 で 67 字
     * ＞ 前の上限 64 で、1 つ入っただけで行ごと捨てて何も出なかった（サーバーは名前を 40 字まで＝base64 で 160 字まで来る・PC 版は 200 まで読む）。
     * Claude の 5時間が無く週だけの時も出す・Claude の群に混ざった Codex・Antigravity の枠は持ち主の担当へ。
     */
    static void usageReal() {
        String[] six = {"Weekly · all models=63", "Weekly · Fable=4", "Codex 5時間（12/20 08:30 時点）=6", "Codex 週（12/20 08:30 時点）=1",
                "Antigravity Gemini 5時間（12/20 08:52 時点）=4.6", "Antigravity Gemini 週（12/20 08:52 時点）=19.6"};
        // 本物の形: 旧 usage の 1 本（6 枠・Claude の群）
        Model.Usage one = usageLine(six);
        ok(one != null, "6 枠・長い名前の旧 usage 行を読める（前は null で何も出なかった）");
        eq("週 63%・Fable 4%", show(StatusLine.usageParts(one, 0)), "旧行 Claude: 週だけでも出す・Fable は名前だけ");
        eq("5時間（12/20 08:30 時点） 6%・週（12/20 08:30 時点） 1%", show(StatusLine.usageParts(one, 1)),
                "旧行 Codex: 頭の Codex を外す（空白の区切りも）・読んだ時刻は Claude のものなので「時点」の印は残す");
        // usage2: 配布サーバーは Claude の群に 6 枠まとめて持つ・Codex・Antigravity の群は読めていない（-）
        Model.Usage two = Model.usage("usage2 " + grp(six) + " - -");
        ok(two != null, "6 枠の usage2 を読める");
        eq("週 63%・Fable 4%", show(StatusLine.usageParts(two, 0)), "usage2 Claude: 混ざった他の AI の枠は出さない");
        eq("5時間 6%・週 1%", show(StatusLine.usageParts(two, 1)), "usage2 Codex: Claude の群にある Codex の枠を借りる");
        eq("5時間 4.6%・週 19.6%", show(StatusLine.usageParts(two, 2)), "usage2 Antigravity: 頭の Antigravity と時点の印を外す");
        eq("[0, 1, 2]", StatusLine.usageServices(true, two).toString(), "一覧の間は 3 つの AI を順番に出す");
        // 自分の群に枠があればそちらが先（借りない）
        Model.Usage own = Model.usage("usage2 " + grp(six) + " " + grp("Codex・5時間=77") + " -");
        eq("5時間 77%", show(StatusLine.usageParts(own, 1)), "Codex の群に枠があればそのまま");
        // 5時間が戻ってきた時も今まで通り
        Model.Usage back = Model.usage("usage2 " + grp("5-hour limit=42", "Weekly · all models=71", "Weekly · Fable=3") + " - -");
        eq("5時間 42%・週 71%・Fable 3%", show(StatusLine.usageParts(back, 0)), "5時間があれば 5時間も出る");
        // 週だけ（Claude の群に週の枠だけ）
        Model.Usage weekly = Model.usage("usage2 " + grp("Weekly · all models=61", "Weekly · Fable=4") + " - -");
        eq("週 61%・Fable 4%", show(StatusLine.usageParts(weekly, 0)), "週だけでも出す");
        eq("[0]", StatusLine.usageServices(true, weekly).toString(), "来ている係は Claude だけ");
        // 名前の形から読む・知らない形はそのまま
        eq("5時間", Model.winName("5-hour limit"), "5-hour limit");
        eq("週", Model.winName("Weekly · all models"), "Weekly · all models");
        eq("週 Fable", Model.winName("Weekly · Fable"), "Weekly · Fable");
        eq("週 Sonnet only", Model.winName("weekly - Sonnet only"), "区切りが - でも・大文字小文字を問わない");
        eq("5時間 Opus", Model.winName("5-hour limit · Opus"), "5時間にも範囲");
        eq("3時間", Model.winName("3-hour"), "N-hour");
        eq("Monthly pool", Model.winName("Monthly pool"), "知らない名前はそのまま");
        eq("目安 7日", Model.winName("目安 7日"), "日本語の名前もそのまま");
        // 名前の長さ: サーバーの上限（40 字）の日本語は base64 で 160 字＝読める・200 字を超えれば捨てる
        StringBuilder jp = new StringBuilder();
        for (int i = 0; i < 40; i++) jp.append('あ');
        ok(Model.usage("usage 1765400000000 p " + b64(jp.toString()) + ",5,-") != null, "40 字の日本語の名前も読める");
        StringBuilder big = new StringBuilder();
        for (int i = 0; i < 80; i++) big.append('あ');
        eq(null, Model.usage("usage 1765400000000 p " + b64(big.toString()) + ",5,-"), "200 字を超える名前は捨てる");
    }

    /** 英語や狭いスキン（レトロの凹み枠）でも Claude のマークとバーが落ちにくいこと。 */
    static void usageEnglishAndSkins() {
        eq("Fable", Model.weeklyModel("Fable(週)"), "半角括弧の週");
        eq("Fable", Model.weeklyModel("Fable (Weekly)"), "英語括弧の週");
        eq("5h", StatusLine.compactName("5時間"), "compact 5時間");
        eq("5h", StatusLine.compactName("5-hour"), "compact 5-hour");
        eq("Wk", StatusLine.compactName("Weekly"), "compact Weekly");
        eq("7d", StatusLine.compactName("7-day"), "compact 7-day");
        eq("1d", StatusLine.compactName("Daily"), "compact Daily");
        eq("Mo", StatusLine.compactName("Monthly"), "compact Monthly");
        eq("Ext 5h", StatusLine.compactName("External 5-hour"), "compact External 5-hour");
        eq("週", StatusLine.compactName("週"), "compact 週は 1 字のまま");
        eq("Fable", StatusLine.compactName("Fable"), "compact モデル名はそのまま");

        io.github.kobaaiapps.waai.core.Msg.force(true);
        try {
            // Claude の半角・全角の時点印を外し、英語名でバーの数値を保つ
            Model.Usage en = Model.usage("usage2 " + grp("5-hour limit (12/20 08:30 時点)=42", "Weekly · all models(12/20 08:30 時点)=71", "Fable (Weekly)=4") + " - -");
            eq("5-hour 42%・Weekly 71%・Fable 4%", show(StatusLine.usageParts(en, 0)), "en Claude 時点印を外す");
            // External も Antigravity の外の枠（group 1）へ振り分ける
            Model.Usage ext = usageLine("External 5-hour=12");
            List<StatusLine.Part> eps = StatusLine.usageParts(ext, 2);
            eq(1, eps.size(), "External は Antigravity");
            eq(1, eps.get(0).group, "External は外の枠");
            eq("C/G 5-hour 12%", show(eps), "External の表示");
        } finally {
            io.github.kobaaiapps.waai.core.Msg.force(false);
        }

        // Claude の候補順: マークなし・バーなしへ落ちる前に、マーク＋短い表記のチップを試す
        List<StatusLine.Plan> plans = StatusLine.usagePlans(true);
        int compactWithMark = -1, firstNoMark = -1, firstPlainWithMark = -1, firstPlainNoMark = -1;
        for (int i = 0; i < plans.size(); i++) {
            StatusLine.Plan pl = plans.get(i);
            if (pl.withName && pl.compact && pl.chips && compactWithMark < 0) compactWithMark = i;
            if (!pl.withName && firstNoMark < 0) firstNoMark = i;
            if (!pl.chips && pl.withName && firstPlainWithMark < 0) firstPlainWithMark = i;
            if (!pl.chips && !pl.withName && firstPlainNoMark < 0) firstPlainNoMark = i;
        }
        ok(compactWithMark >= 0 && firstNoMark > compactWithMark, "マーク＋短い表記のチップをマーク落ちより先に試す");
        ok(firstPlainWithMark >= 0 && firstPlainNoMark > firstPlainWithMark, "平文でもマーク付きを先に試す");
        turns();
    }

    /** 使用量の番: どの幅・字の大きさでも、どの枠もどこかの番に出る。 */
    static void turns() {
        Model.Usage u = Model.usage("usage2 " + grp("5-hour limit=42", "Weekly · all models=71", "Weekly · Fable=4") + " " + grp("Codex 5時間=12", "Codex 週=30")
                + " " + grp("Gemini 5時間=14", "Gemini 週=70", "Claude/GPT 5時間=0", "Claude/GPT 週=37"));
        for (int width : new int[]{320, 360, 411, 800}) {
            for (double scale : new double[]{1.0, 1.3, 2.0, 3.0}) {
                // 下のバーの使用量の所の幅の見立て: 画面から PC 名と要対応を引いた残り。チップ 1 つ＝字数×7dp×字の倍率＋10dp・アイコン 20dp
                final double room = width - 170;
                final double k = scale;
                StatusLine.Fits fits = new StatusLine.Fits() {
                    public boolean fits(List<StatusLine.Part> parts) {
                        double w = 20;
                        for (StatusLine.Part x : parts) w += (StatusLine.compactName(x.name).length() + x.pct.length() + 1) * 7 * k + 10;
                        return w <= room;
                    }
                };
                for (int service = 0; service < 3; service++) {
                    List<StatusLine.Part> all = StatusLine.usageParts(u, service);
                    for (int first = 0; first < 2; first++) {
                        List<List<StatusLine.Part>> t = StatusLine.turns(all, first, fits);
                        String where = "幅 " + width + " 倍 " + scale + " 係 " + service;
                        java.util.List<StatusLine.Part> seen = new java.util.ArrayList<>();
                        for (List<StatusLine.Part> one : t) {
                            ok(!one.isEmpty() && (fits.fits(one) || one.size() == 1), where + " 番は入るか 1 枠だけ");
                            seen.addAll(one);
                            if (t.size() > 1) for (StatusLine.Part x : one) eq(one.get(0).group, x.group, where + " 分ける時は群を混ぜない");
                        }
                        eq(all.size(), seen.size(), where + " どの枠も落ちない");
                        ok(seen.containsAll(all), where + " どの枠もどこかの番に出る");
                        if (fits.fits(all)) eq(1, t.size(), where + " 全部入れば 1 つの番");
                        else if (service == 2) eq(first, t.get(0).get(0).group, where + " 先に出す群");
                    }
                }
            }
        }
        eq(1, StatusLine.firstGroup("claude-sonnet-4-5"), "Claude のモデル");
        eq(1, StatusLine.firstGroup("GPT-OSS 120B"), "GPT のモデル");
        eq(0, StatusLine.firstGroup("gemini-3-pro"), "Gemini のモデル");
        eq(0, StatusLine.firstGroup(null), "分からなければ Gemini から");
        ok(StatusLine.turnKey(0, 3) < StatusLine.turnKey(1, 0) && StatusLine.turnKey(2, 0) < StatusLine.turnKey(2, 1), "番号は係の順・番の順");
        // 動きを減らす端末: 時間では替えない・タップと、番が無くなった時だけ
        StatusLine.Cycle c = new StatusLine.Cycle();
        java.util.List<Integer> keys = java.util.Arrays.asList(32, 33);
        eq(32, c.pick(keys, 0, false), "最初の番");
        eq(32, c.pick(keys, 100 * StatusLine.CYCLE_MS, false), "時間がたっても替えない");
        eq(33, c.tap(keys, 100 * StatusLine.CYCLE_MS), "タップで次");
        c.reset();
        eq(32, c.pick(keys, 100 * StatusLine.CYCLE_MS, false), "会話が替わったら最初の番から");
    }
}
