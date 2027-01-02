import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Base64;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.ConvSections;
import io.github.kobaaiapps.waai.core.Link;
import io.github.kobaaiapps.waai.core.ListGroup;
import io.github.kobaaiapps.waai.core.Out;
import io.github.kobaaiapps.waai.core.Pipe;
import io.github.kobaaiapps.waai.core.Proto;

/**
 * 一覧の分け方・並べる順（ListGroup）と、会話ごとの素性 sm（読み・持ち物・Link の受け渡し）・smeta 1 を caps に無いサーバーへ送らない試験。
 * 仕様の正は pc-client の ui/list_group.rs の試験（分け方 4×並べ順 4・星・smeta なし・JST の境・Home／場所不明・Windows の道）。javac と java だけ。
 */
public class ListGroupTest {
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

    static final long MIN = 60_000, HOUR = 60 * MIN, DAY = 24 * HOUR;
    static final long NOON = java.time.ZonedDateTime.of(2026, 12, 12, 12, 0, 0, 0, java.time.ZoneId.of("Asia/Tokyo")).toInstant().toEpochMilli();

    public static void main(String[] a) throws Exception {
        smLines();
        metas();
        views();
        sorts();
        dates();
        projects();
        stars();
        fold();
        noMeta();
        gate();
        link();
        System.out.println("ListGroupTest ok（" + n + "）");
    }

    // ---- 一覧の組み立て

    /** 1 行の一覧（sessions 4）。flags は s r a f o l の並び・title に ❓ があれば要対応。 */
    static String sess(int i, String title, long last, String flags, String src) {
        return lid(i) + "," + b64(title) + "," + last + "," + (flags.isEmpty() ? "-" : flags) + ",-," + src;
    }

    static List<Conv.Item> items(String... rows) {
        List<Conv.Item> it = Conv.sessions("sessions " + String.join(" ", rows));
        ok(it != null && it.size() == rows.length, "一覧の行が読める");
        return it;
    }

    static List<ListGroup.Group> build(List<Conv.Item> it, ListGroup.View v, boolean canMeta, Map<String, ListGroup.Meta> metas, long now) {
        List<ConvSections.Entry> es = new ConvSections().arrange(it, new HashSet<Long>(), now, false);
        return ListGroup.build(es, v, canMeta, metas, now);
    }

    static String names(List<ListGroup.Group> gs) {
        List<String> out = new ArrayList<>();
        for (ListGroup.Group g : gs) out.add(g.name + "(" + g.rows.size() + ")");
        return out.toString();
    }

    static String ids(ListGroup.Group g) {
        List<String> out = new ArrayList<>();
        for (ListGroup.Row r : g.rows) out.add(r.item.title);
        return out.toString();
    }

    static ListGroup.View view(int group, int sort) {
        return new ListGroup.View(group, sort, true);
    }

    static ListGroup.Meta sm(int i, String cwd, long made) {
        ListGroup.Meta m = ListGroup.sm("sm " + lid(i) + " " + (cwd == null ? "-" : cwd.equals("~") ? "~" : b64(cwd)) + " " + (made > 0 ? String.valueOf(made) : "-") + " -");
        ok(m != null, "sm が読める: " + cwd);
        return m;
    }

    static Map<String, ListGroup.Meta> map(ListGroup.Meta... ms) {
        Map<String, ListGroup.Meta> out = new HashMap<>();
        for (ListGroup.Meta m : ms) out.put(m.lid, m);
        return out;
    }

    /** a 済み 2 時間前・b ❓要対応 30 分前(codex)・c 作業中 5 分前・d 済み 昨日・e ❓ 3 日前(gemini)・f 済み 10 日前。 */
    static List<Conv.Item> sample() {
        return items(
                sess(1, "a", NOON - 2 * HOUR, "", "claude"),
                sess(2, "b❓", NOON - 30 * MIN, "", "codex"),
                sess(3, "c", NOON - 5 * MIN, "r", "claude"),
                sess(4, "d", NOON - DAY - 3 * HOUR, "", "claude"),
                sess(5, "e❓", NOON - 3 * DAY, "", "gemini"),
                sess(6, "f", NOON - 10 * DAY, "", "claude"));
    }

    static void views() {
        // 既定の見た目（状態・最近動いた順・星 入・星なし）は ConvSections そのまま
        List<ListGroup.Group> g = build(sample(), view(ListGroup.STATE, ListGroup.RECENT), false, map(), NOON);
        eq("[要対応(2), 作業中(1), 済み(3)]", names(g), "状態の 3 区分");
        eq("[b❓, e❓]", ids(g.get(0)), "最近動いた順");
        eq("[c]", ids(g.get(1)), "作業中");
        eq("[a, d, f]", ids(g.get(2)), "済み");
        eq("state:urgent", g.get(0).key, "鍵は PC 版と同じ");
        // 状態の群は、会話の ConvSections の並べ方と同じ並び
        List<ConvSections.Entry> es = new ConvSections().arrange(sample(), new HashSet<Long>(), NOON, false);
        StringBuilder want = new StringBuilder(), got = new StringBuilder();
        for (ConvSections.Entry e : es) if (!e.isHeader()) want.append(e.item.title).append(' ');
        for (ListGroup.Group x : g) for (ListGroup.Row r : x.rows) got.append(r.item.title).append(' ');
        eq(want.toString(), got.toString(), "既定の並びは今の 1.87.1 の一覧と同じ");
        // 空の群は出さない
        List<Conv.Item> one = items(sess(1, "x", NOON - MIN, "", "claude"));
        eq("[済み(1)]", names(build(one, view(ListGroup.STATE, ListGroup.RECENT), false, map(), NOON)), "空の群は出さない");
        // AI 別: 要対応を含む群（Codex の b・Gemini→Antigravity の e）が先・その中は最新の動きが新しい順・Claude は最後
        g = build(sample(), view(ListGroup.AI, ListGroup.RECENT), false, map(), NOON);
        eq("[Codex(1), Antigravity(1), Claude(4)]", names(g), "AI 別（gemini の係は Antigravity と呼ぶ）");
        // 要対応が無ければ、群の最新の動きが新しい順
        List<Conv.Item> calm = items(sess(1, "1", NOON - 10 * MIN, "", "codex"), sess(2, "2", NOON - 5 * MIN, "", "claude"), sess(3, "3", NOON - 20 * MIN, "", "gemini"));
        eq("[Claude(1), Codex(1), Antigravity(1)]",names(build(calm, view(ListGroup.AI, ListGroup.RECENT), false, map(), NOON)), "最新の動きが新しい順");
        eq("ai:claude", build(calm, view(ListGroup.AI, ListGroup.RECENT), false, map(), NOON).get(0).key, "AI 別の鍵");
        // スマホの分け方は 5 つ（PC 別は無い・手で分ける「プロジェクト別」manual を足した＝既存の 4 つの鍵は変えない）
        eq(5, ListGroup.GROUP_KEYS.length, "PC 別は作らない");
        eq("[state, ai, date, project, manual]", Arrays.toString(ListGroup.GROUP_KEYS), "分け方の鍵");
        eq("[recent, urgent, name, created]", Arrays.toString(ListGroup.SORT_KEYS), "並べ順の鍵");
        // 鍵 → 番号（知らない鍵は既定）
        ListGroup.View v = ListGroup.View.of("project", "created", false);
        eq(ListGroup.PROJECT, v.group, "鍵から分け方");
        eq(ListGroup.CREATED, v.sort, "鍵から並べ順");
        eq(new ListGroup.View(0, 0, true), ListGroup.View.of("???", null, true), "知らない鍵は既定");
    }

    static void sorts() {
        // 1 つの AI（Claude）の中の 4 つの並べ順
        List<Conv.Item> it = items(
                sess(1, "x-old-wait❓", NOON - 50 * MIN, "", "claude"),
                sess(2, "b-new-work", NOON - MIN, "r", "claude"),
                sess(3, "a-mid-ask❓", NOON - 20 * MIN, "", "claude"),
                sess(4, "c-done", NOON - 5 * MIN, "", "claude"));
        Map<String, ListGroup.Meta> ms = map(sm(1, "C:/a", NOON - 5 * DAY), sm(2, "C:/a", NOON - DAY), sm(4, "C:/a", NOON - 3 * DAY));   // 3 は作った時刻が分からない
        ListGroup.Group one;
        one = build(it, view(ListGroup.AI, ListGroup.RECENT), true, ms, NOON).get(0);
        eq("[b-new-work, c-done, a-mid-ask❓, x-old-wait❓]", ids(one), "最近動いた順");
        one = build(it, view(ListGroup.AI, ListGroup.URGENT), true, ms, NOON).get(0);
        eq("[a-mid-ask❓, x-old-wait❓, b-new-work, c-done]", ids(one), "要対応が先（入力待ち・許可待ち → 作業中 → 済み・同じ段は新しい順）");
        one = build(it, view(ListGroup.AI, ListGroup.NAME), true, ms, NOON).get(0);
        eq("[a-mid-ask❓, b-new-work, c-done, x-old-wait❓]", ids(one), "名前順");
        one = build(it, view(ListGroup.AI, ListGroup.CREATED), true, ms, NOON).get(0);
        eq("[b-new-work, c-done, x-old-wait❓, a-mid-ask❓]", ids(one), "作った順（新しい物が先・作った時刻の無い会話は後ろ）");
        // 名前順は頭の印と大小を見ない
        List<Conv.Item> nm = items(sess(1, "🟡 beta", NOON - MIN, "", "claude"), sess(2, "Alpha", NOON - MIN, "", "claude"));
        eq("[Alpha, 🟡 beta]", ids(build(nm, view(ListGroup.AI, ListGroup.NAME), false, map(), NOON).get(0)), "名前順は印と大小を無視");
        // 状態の分け方の中でも群ごとに並べ直す
        List<ListGroup.Group> g = build(it, view(ListGroup.STATE, ListGroup.NAME), false, map(), NOON);
        eq("[a-mid-ask❓, x-old-wait❓]", ids(g.get(0)), "状態の群の中も名前順");
    }

    static void dates() {
        List<ListGroup.Group> g = build(sample(), view(ListGroup.DATE, ListGroup.RECENT), false, map(), NOON);
        eq("[今日(3), 昨日(1), 今週(1), もっと前(1)]", names(g), "今日・昨日・今週・もっと前");
        eq("[c, b❓, a]", ids(g.get(0)), "最近動いた順");
        // 日本時間の 0 時で替わる（今は JST・23:59 は昨日・00:00 は今日）
        long now = NOON - 11 * HOUR - 30 * MIN;
        long mid = now - 30 * MIN;
        List<Conv.Item> edge = items(sess(1, "today", mid, "", "claude"), sess(2, "yesterday", mid - 1000, "", "claude"),
                sess(3, "week6", mid - 6 * DAY, "", "claude"), sess(4, "older7", mid - 6 * DAY - 1000, "", "claude"), sess(5, "week2", mid - 2 * DAY + 1000, "", "claude"));
        eq("[今日(1), 昨日(1), 今週(2), もっと前(1)]", names(build(edge, view(ListGroup.DATE, ListGroup.RECENT), false, map(), now)), "0 時の境（00:00:00 は今日・その 1 秒前は昨日・6 日前の 0 時は今週・その前は もっと前）");
        // 端末の時刻帯に依らない（UTC の 15:00 は JST の翌日 0 時）
        long utcNoon = java.time.ZonedDateTime.of(2026, 12, 11, 15, 0, 0, 0, java.time.ZoneId.of("UTC")).toInstant().toEpochMilli();
        List<Conv.Item> tz = items(sess(1, "a", utcNoon, "", "claude"), sess(2, "b", utcNoon - 1, "", "claude"));
        eq("[今日(1), 昨日(1)]", names(build(tz, view(ListGroup.DATE, ListGroup.RECENT), false, map(), utcNoon + HOUR)), "JST の 0 時で替わる");
    }

    static void projects() {
        List<Conv.Item> it = items(
                sess(1, "a", NOON - 50 * MIN, "", "claude"),
                sess(2, "b", NOON - 60 * MIN, "", "claude"),
                sess(3, "d❓", NOON - 90 * MIN, "", "codex"),
                sess(4, "e", NOON - 5 * MIN, "", "claude"),
                sess(5, "f", NOON - MIN, "", "claude"),
                sess(6, "g", NOON - 2 * MIN, "", "claude"));
        Map<String, ListGroup.Meta> ms = map(
                sm(1, "C:/Users/x/my-tools", NOON - DAY),
                sm(2, "C:\\Users\\x\\my-tools\\", NOON - 2 * DAY),   // Windows の道・末尾の区切り＝同じ場所
                sm(3, "~", NOON - 4 * DAY),
                sm(4, "C:/Users/x/keiri", 0),
                sm(5, "C:/Users/x", NOON));   // ホームの道＝「Home」（~ と同じ群）
        // 6 には sm が来ていない
        List<ListGroup.Group> g = build(it, view(ListGroup.PROJECT, ListGroup.RECENT), true, ms, NOON);
        // 要対応を含む Home（d・f）が先・その後は最新の動きが新しい順（keiri 5 分前 → my-tools 50 分前）・不明は最後
        eq("[Home(2), keiri(1), my-tools(2), 場所不明(1)]", names(g), "作業フォルダ別（道の最後の名前・~ とホームは Home・sm の無い会話は 場所不明）");
        eq("[f, d❓]", ids(g.get(0)), "Home の中は最近動いた順");
        eq("[a, b]", ids(g.get(2)), "\\ と / の違い・末尾の区切りは同じ場所");
        eq("proj:~", g.get(0).key, "Home の鍵");
        eq("proj:c:/Users/x/my-tools", g.get(2).key, "鍵は道（1.88.2: ドライブ文字は小文字）");
        eq("C:/Users/x/my-tools", g.get(2).hint, "補足は道");
        eq("proj:?", g.get(3).key, "場所不明の鍵");
        // 名前の使い方
        eq("Home", ListGroup.projectName(""), "空は Home");
        eq("Home", ListGroup.projectName("~"), "~ は Home");
        eq("Home", ListGroup.projectName("/home/user"), "/home/名前");
        eq("Home", ListGroup.projectName("/Users/user/"), "/Users/名前");
        eq("Home", ListGroup.projectName("D:\\Users\\user"), "Windows のホーム");
        eq("x", ListGroup.projectName("C:\\work\\x"), "Windows の道は最後の名前");
        eq("Documents", ListGroup.projectName("C:/Users/user/Documents"), "ホームの下は最後の名前");
        eq("work", ListGroup.projectName("/work"), "/work");
        // 同じ名前の別の場所は親の名前を添える
        List<Conv.Item> two = items(sess(1, "a", NOON - MIN, "", "claude"), sess(2, "b", NOON - 2 * MIN, "", "claude"));
        List<ListGroup.Group> dup = build(two, view(ListGroup.PROJECT, ListGroup.RECENT), true, map(sm(1, "C:/p/src", 0), sm(2, "C:/q/src", 0)), NOON);
        eq("[src ・ p(1), src ・ q(1)]", names(dup), "同じ名前の群は親の名前を添える");
        // 素性の来ていない（cwd が分からない）会話だけなら 場所不明 だけ
        eq("[場所不明(2)]", names(build(two, view(ListGroup.PROJECT, ListGroup.RECENT), true, map(sm(1, null, 0)), NOON)), "cwd の無い会話");
    }

    static void stars() {
        List<Conv.Item> it = items(
                sess(1, "a", NOON - 2 * HOUR, "s", "claude"),
                sess(2, "b❓", NOON - 30 * MIN, "", "codex"),
                sess(3, "c", NOON - 5 * MIN, "r", "claude"),
                sess(6, "f", NOON - 10 * DAY, "s", "claude"));
        int[] groups = {ListGroup.STATE, ListGroup.AI, ListGroup.DATE, ListGroup.PROJECT};
        for (int gp : groups) {
            List<ListGroup.Group> out = build(it, new ListGroup.View(gp, ListGroup.RECENT, true), true, map(sm(3, "C:/x", 0)), NOON);
            eq("star", out.get(0).key, "星の群が一番上: " + gp);
            eq("★ 星", out.get(0).name, "名前: " + gp);
            eq("[a, f]", ids(out.get(0)), "星の会話（最近動いた順）: " + gp);
            for (int i = 1; i < out.size(); i++)
                for (ListGroup.Row r : out.get(i).rows) ok(!r.item.starred, "星の会話は他の群に出ない: " + gp);
        }
        // 切れば、星も普通の群の中
        eq("[要対応(1), 作業中(1), 済み(2)]", names(build(it, new ListGroup.View(ListGroup.STATE, ListGroup.RECENT, false), false, map(), NOON)), "星を一番上にしない");
        // 星が無ければ星の群は出ない（既定の見た目は今まで通り）
        eq("[要対応(2), 作業中(1), 済み(3)]", names(build(sample(), view(ListGroup.STATE, ListGroup.RECENT), false, map(), NOON)), "星の無い一覧は今まで通り");
        // 要対応の会話は星付きでも星の群へ移さない（星の群は要対応でない星付きだけ）
        List<Conv.Item> mix = items(
                sess(1, "a", NOON - 2 * HOUR, "s", "claude"),
                sess(2, "u❓", NOON - 30 * MIN, "s", "claude"),
                sess(3, "c", NOON - 5 * MIN, "r", "claude"));
        for (int gp : groups) {
            List<ListGroup.Group> out = build(mix, new ListGroup.View(gp, ListGroup.RECENT, true), true, map(sm(3, "C:/x", 0)), NOON);
            eq("[a]", ids(out.get(0)), "星の群は要対応でない星付きだけ: " + gp);
            eq("star", out.get(0).key, "星の群の鍵: " + gp);
            boolean found = false;
            for (int i = 1; i < out.size(); i++) for (ListGroup.Row r : out.get(i).rows) if (r.item.title.equals("u❓")) found = true;
            ok(found, "星付きの要対応は星の群の外に残る: " + gp);
        }
        List<ListGroup.Group> sg = build(mix, view(ListGroup.STATE, ListGroup.RECENT), false, map(), NOON);
        eq("[★ 星(1), 要対応(1), 作業中(1)]", names(sg), "状態: 星付きの要対応は「要対応」の群に残る");
        eq("[u❓]", ids(sg.get(1)), "要対応の群の中身");
        ok(sg.get(0).isStar() && !sg.get(1).isStar(), "星の群の印");
        // 要対応が星付きだけなら、星の群は空＝出さない
        eq("[要対応(1)]", names(build(items(sess(2, "u❓", NOON - MIN, "s", "claude")), view(ListGroup.STATE, ListGroup.RECENT), false, map(), NOON)), "星付きの要対応だけなら星の群は出ない");
    }

    /** 要対応の群は畳めない・畳みの覚えに要対応の鍵があっても畳まない・星の行に ★ を出さない・素性の使い道。 */
    static void fold() {
        eq(false, ListGroup.canFold("state:urgent"), "要対応は畳めない");
        eq(true, ListGroup.canFold("state:working"), "作業中は畳める");
        eq(true, ListGroup.canFold("star"), "星は畳める");
        eq(true, ListGroup.canFold("ai:claude"), "AI 別の群は畳める（要対応を含んでいても）");
        List<ListGroup.Group> g = build(sample(), view(ListGroup.STATE, ListGroup.RECENT), false, map(), NOON);
        ok(!g.get(0).foldable(), "要対応の群は foldable でない");
        ok(g.get(1).foldable() && g.get(2).foldable(), "作業中・済みは foldable");
        // 行の 2 行目: 星の群の中は ★ を出さない
        List<Conv.Item> st = items(sess(1, "a", NOON - HOUR, "sr", "claude"));
        eq("動いています・★", Conv.rowSub(st.get(0)), "群の外では ★ を出す");
        eq("動いています・★", Conv.rowSub(st.get(0), true), "star=true");
        eq("動いています", Conv.rowSub(st.get(0), false), "星の群の中は ★ を出さない");
        eq("", Conv.rowSub(items(sess(2, "b", NOON - HOUR, "s", "claude")).get(0), false), "★ だけなら空（呼ぶ側が PC・AI を出す）");
        // 素性を使う見方か（使わない時は sm が届いても描き直さない）
        ok(!view(ListGroup.STATE, ListGroup.RECENT).effective(true).usesMeta(), "状態・最近動いた順は素性を使わない");
        ok(view(ListGroup.PROJECT, ListGroup.RECENT).effective(true).usesMeta(), "作業フォルダ別は素性を使う");
        ok(view(ListGroup.AI, ListGroup.CREATED).effective(true).usesMeta(), "作った順は素性を使う");
        ok(!view(ListGroup.PROJECT, ListGroup.CREATED).effective(false).usesMeta(), "smeta なしでは状態・最近動いた順へ戻る＝素性を使わない");
        // 作業フォルダ別の鍵: ドライブ文字は小文字に畳む（見出しの字は元のまま）
        List<Conv.Item> dr = items(sess(1, "a", NOON - MIN, "", "claude"), sess(2, "b", NOON - 2 * MIN, "", "claude"), sess(3, "c", NOON - 3 * MIN, "", "claude"));
        List<ListGroup.Group> pg = build(dr, view(ListGroup.PROJECT, ListGroup.RECENT), true, map(sm(1, "C:/Work/Wa-Ai", 0), sm(2, "c:\\Work\\Wa-Ai", 0), sm(3, "/work/Wa-Ai", 0)), NOON);
        eq(2, pg.size(), "C: と c: は同じ群・Unix の道は別");
        eq(2, pg.get(0).rows.size(), "同じ群に 2 本");
        eq("proj:c:/Work/Wa-Ai", pg.get(0).key, "鍵のドライブ文字は小文字");
        eq("proj:/work/Wa-Ai", pg.get(1).key, "Unix の道は大文字小文字を畳まない");
        eq("C:/Work/Wa-Ai", pg.get(0).hint, "補足の字は元のまま");
        eq("proj:~", build(items(sess(1, "a", NOON, "", "claude")), view(ListGroup.PROJECT, ListGroup.RECENT), true, map(sm(1, "C:/Users/x", 0)), NOON).get(0).key, "ホームは今まで通り");
        eq("c:/p", ListGroup.foldDrive("C:/p"), "foldDrive");
        eq("c:", ListGroup.foldDrive("C:"), "foldDrive 短い");
        eq("/C:/p", ListGroup.foldDrive("/C:/p"), "先頭が / なら触らない");
    }

    static void noMeta() {
        List<Conv.Item> it = items(sess(1, "a", NOON - MIN, "", "claude"));
        // smeta を言わないサーバーでは、作業フォルダ別・作った順は状態・最近動いた順で見せる（選びは捨てない）
        eq("[済み(1)]", names(build(it, view(ListGroup.PROJECT, ListGroup.CREATED), false, map(sm(1, "C:/x/y", NOON - DAY)), NOON)), "状態の分け方へ戻る");
        ListGroup.View sel = new ListGroup.View(ListGroup.PROJECT, ListGroup.CREATED, true);
        eq(new ListGroup.View(ListGroup.STATE, ListGroup.RECENT, true), sel.effective(false), "使えない選びは既定へ寄せる");
        eq(ListGroup.PROJECT, sel.effective(true).group, "smeta があれば選びのまま");
        eq(ListGroup.CREATED, sel.effective(true).sort, "並べ順も選びのまま");
        eq(ListGroup.AI, new ListGroup.View(ListGroup.AI, ListGroup.NAME, false).effective(false).group, "AI 別・名前順は素性が要らない");
        ok(ListGroup.groupNeedsMeta(ListGroup.PROJECT) && !ListGroup.groupNeedsMeta(ListGroup.AI) && ListGroup.sortNeedsMeta(ListGroup.CREATED) && !ListGroup.sortNeedsMeta(ListGroup.NAME), "素性が要る選び");
        // 素性を言うサーバーでも、sm がまだ 1 つも来ていなければ 場所不明 だけ
        eq("[場所不明(1)]", names(build(it, view(ListGroup.PROJECT, ListGroup.RECENT), true, map(), NOON)), "sm 待ちは 場所不明");
    }

    // ---- sm の読み・持ち物

    static void smLines() {
        String l = lid(1);
        ListGroup.Meta m = ListGroup.sm("sm " + l + " " + b64("C:/Users/x/proj") + " 1765400000000 " + b64("wt/pcr-185"));
        eq("C:/Users/x/proj", m.cwd, "cwd");
        eq(1765400000000L, m.created, "作った時刻");
        eq("wt/pcr-185", m.branch, "枝");
        m = ListGroup.sm("sm " + l + " ~ - -");
        eq("~", m.cwd, "ホームは生の ~");
        eq(0L, m.created, "作った時刻なし");
        eq(null, m.branch, "枝なし");
        m = ListGroup.sm("sm " + l + " - - -");
        eq(null, m.cwd, "分からない cwd");
        eq("日本語/道", ListGroup.sm("sm " + l + " " + b64("日本語/道") + " - -").cwd, "日本語の道");
        // 形の外・範囲外は読み飛ばす
        String ok = b64("x");
        for (String bad : new String[]{
                "sm " + l + " " + ok + " -",                                 // 欄が足りない
                "sm " + l + " " + ok + " - - -",                             // 欄が多い
                "sm local_xyz " + ok + " - -",                               // lid の形
                "sm " + l.toUpperCase() + " " + ok + " - -",                 // lid は小文字
                "sm " + l + " !!! - -",                                      // base64url でない
                "sm " + l + " " + ok + " 12a -",                             // 時刻が数字でない
                "sm " + l + " " + ok + " 1234567890123456789 -",             // 19 桁
                "sm " + l + " " + ok + " 1000000000000000 -",                // 10^15 以上
                "sm " + l + " " + ok + " -1 -",                              // 負
                "sm " + l + " " + ok + " - !!",                              // 枝が base64url でない
                "sm " + l + " " + "A".repeat(2401) + " - -",                 // cwd の欄が長すぎ
                "sm " + l + " " + ok + " - " + "A".repeat(2401),             // 枝の欄が長すぎ
                "sx " + l + " " + ok + " - -", "", null}) {
            eq(null, ListGroup.sm(bad), "形の外は読まない: " + bad);
        }
        // 字の掃除・上限
        eq("ab", ListGroup.sm("sm " + l + " " + b64("a\u0000\u202Eb") + " - -").cwd, "制御の字・向きを変える字は消す");
        eq(null, ListGroup.sm("sm " + l + " " + b64("  \u0007 ") + " - -").cwd, "空になる cwd は無し");
        eq(ListGroup.CWD_MAX, ListGroup.sm("sm " + l + " " + b64("x".repeat(900)) + " - -").cwd.length(), "cwd は 500 字で切る");
        eq(ListGroup.BRANCH_MAX, ListGroup.sm("sm " + l + " - - " + b64("y".repeat(900))).branch.length(), "枝は 200 字で切る");
        ok(ListGroup.sm("sm " + l + " " + b64("x".repeat(1800)) + " - -") != null, "base64 の長さ 2400 までの cwd は読める（切る）");
    }

    static void metas() {
        List<Conv.Item> listed = items(sess(1, "a", NOON, "", "claude"), sess(2, "b", NOON, "", "claude"));
        ListGroup.Metas ms = new ListGroup.Metas();
        eq(0, ms.ver(), "初めは版 0");
        ok(!ms.put(sm(9, "C:/x", 0), listed), "一覧に無い lid は捨てる");
        eq(0, ms.size(), "入っていない");
        ok(ms.put(sm(1, "C:/x", 5), listed), "一覧にある会話は入る");
        int v = ms.ver();
        ok(v > 0, "入れると版が上がる（描き直しの印）");
        ok(!ms.put(sm(1, "C:/x", 5), listed), "同じ物は何もしない");
        eq(v, ms.ver(), "同じ物では版が変わらない");
        ok(ms.put(sm(1, "C:/y", 5), listed), "変われば入れ替える");
        eq("C:/y", ms.get(lid(1)).cwd, "新しい分");
        ok(ms.put(sm(2, "~", 0), listed), "2 本目");
        // 一覧から消えた会話の分は捨てる
        ms.retain(items(sess(2, "b", NOON, "", "claude")));
        eq(null, ms.get(lid(1)), "消えた会話の分は捨てる");
        ok(ms.get(lid(2)) != null, "残る会話の分は残す");
        int v2 = ms.ver();
        ms.retain(items(sess(2, "b", NOON, "", "claude")));
        eq(v2, ms.ver(), "何も消えなければ版は変わらない");
        // つなぎ直し・別の PC へ替えたら全部消す
        ms.clear();
        eq(0, ms.size(), "全部消す");
        ok(ms.ver() > v2, "消すと版が上がる");
        int v3 = ms.ver();
        ms.clear();
        eq(v3, ms.ver(), "空のまま消しても版は変わらない");
        ok(!ms.put(sm(1, "C:/x", 0), null), "一覧が無ければ入れない");
        // 写しは後で変わっても変わらない
        ms.put(sm(1, "C:/x", 0), listed);
        Map<String, ListGroup.Meta> snap = ms.snapshot();
        ms.clear();
        eq(1, snap.size(), "写しは変わらない");
    }

    // ---- 送る口（smeta 1 は caps に smeta のサーバーだけ）

    static class Tcp implements Out.Tcp {
        final List<String> sent = new ArrayList<>();
        boolean conv = true, smeta, cliAcp;

        public boolean cliLive() {   // cliacp 1 の門（CLI の会話のサーバー・打てるサーバーと一緒の時だけ）
            return true;
        }

        public boolean convSay() {
            return true;
        }

        public boolean cliAcp() {
            return cliAcp;
        }

        public boolean up() {
            return true;
        }

        public boolean send(String cmd) {
            sent.add(cmd);
            return true;
        }

        public void move(int dx, int dy) {
        }

        public boolean choices() {
            return true;
        }

        public boolean conv() {
            return conv;
        }

        public boolean smeta() {
            return smeta;
        }
    }

    static void gate() {
        Tcp wifi = new Tcp();
        Out o = new Out(new Tcp(), wifi, new Out.Bt() {
            public boolean up() {
                return false;
            }

            public boolean report(int id, byte[] data) {
                return false;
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
        o.setRoute(Out.Route.WIFI);
        ok(!o.canSmeta(), "caps に smeta が無ければ canSmeta は偽");
        eq(Out.Res.DOWN, o.conv("smeta 1"), "caps に smeta の無い受け口へ smeta 1 は送らない（送ると接続が切れる）");
        ok(wifi.sent.isEmpty(), "送りの列にも入らない");
        wifi.smeta = true;
        ok(o.canSmeta(), "caps に smeta があれば canSmeta");
        eq(Out.Res.OK, o.conv("smeta 1"), "smeta を言う受け口へは smeta 1 を送る");
        eq("[smeta 1]", wifi.sent.toString(), "行がそのまま届く");
        eq(Out.Res.DOWN, o.conv("smeta 0"), "smeta 1 以外は電話から言わない");
        eq(Out.Res.DOWN, o.conv("smeta"), "引数の無い smeta は言わない");
        wifi.conv = false;
        ok(!o.canSmeta(), "会話の板（conv）を言わない受け口は偽");
        eq(Out.Res.DOWN, o.conv("smeta 1"), "conv の無い受け口へは送らない");
        wifi.conv = true;
        eq(Out.Res.OK, o.conv("sessions 1"), "ほかの行はそのまま通る");
        // cliacp 1 は caps に cliacp のサーバーだけ（言わないサーバーは知らない命令で切る）
        wifi.sent.clear();
        ok(!o.canCliAcp(), "caps に cliacp が無ければ偽");
        eq(Out.Res.DOWN, o.conv("cliacp 1"), "cliacp の無い受け口へは送らない");
        wifi.cliAcp = true;
        ok(o.canCliAcp(), "caps に cliacp があれば真");
        eq(Out.Res.OK, o.conv("cliacp 1"), "cliacp を言う受け口へは送る");
        eq(Out.Res.DOWN, o.conv("cliacp 0"), "cliacp 1 以外は電話から言わない");
        eq("[cliacp 1]", wifi.sent.toString(), "行がそのまま届く");
    }

    // ---- Link: sm の行を受け手へ（caps に smeta の接続だけ）

    static void link() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 9);
        final String nonce = "0f0e0d0c0b0a09080706050403020100";
        final java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        final Pipe[] cur = {null};
        final StringBuilder part = new StringBuilder();
        final Pipe.Sink sink = new Pipe.Sink() {
            public boolean send(byte[] b) {
                synchronized (part) {
                    part.append(new String(b, StandardCharsets.UTF_8));
                    int i;
                    while ((i = part.indexOf("\n")) >= 0) {
                        fromPhone.add(part.substring(0, i));
                        part.delete(0, i + 1);
                    }
                }
                return true;
            }
        };
        final List<String> got = new ArrayList<>();
        Link link = new Link(new Link.Dialer() {
            public java.net.Socket raw() {
                cur[0] = new Pipe(sink);
                return cur[0];
            }

            public java.net.SocketAddress where() {
                return java.net.InetSocketAddress.createUnresolved("ble-side", 0);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }
        }, new Link.Creds() {
            public String dev() {
                return "x7pro";
            }

            public byte[] key() {
                return key;
            }
        }, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }

            public void convMeta(ListGroup.Meta m) {
                synchronized (got) {
                    got.add(m.lid.substring(6, 14) + "/" + m.cwd + "/" + m.created + "/" + m.branch);
                }
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "ping");
        String sm1 = "sm " + lid(1) + " " + b64("C:/w/p") + " 1765400000000 " + b64("main");
        // caps に smeta が無い接続では sm は使わない
        StringBuilder w = new StringBuilder();
        for (String body : new String[]{"ok 1", "caps wheelf conv", sm1}) w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        long end = System.currentTimeMillis() + 3000;
        while (!link.capsSeen() && System.currentTimeMillis() < end) Thread.sleep(10);
        Thread.sleep(150);
        ok(!link.smetaOk(), "caps に無ければ偽");
        synchronized (got) {
            eq("[]", got.toString(), "smeta を言わない接続の sm は使わない");
        }
        w.setLength(0);
        for (String body : new String[]{"caps wheelf conv smeta", sm1, "sm " + lid(2) + " ~ - -", "sm " + lid(3) + " !!! - -", "sm " + lid(4) + " - 12a -",
                "sm local_bad - - -"}) {
            w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (got) {
                if (got.size() >= 2) break;
            }
            Thread.sleep(10);
        }
        Thread.sleep(150);
        ok(link.smetaOk(), "caps の smeta");
        synchronized (got) {
            eq("[00000001/C:/w/p/1765400000000/main, 00000002/~/0/null]", got.toString(), "sm は受け手へ（形の違う行は読み飛ばす）");
        }
        // 署名が合わない行は接続ごと切る（受け手へは渡さない）
        cur[0].feed(("sm " + lid(5) + " ~ - - " + "0".repeat(64) + "\n").getBytes(StandardCharsets.UTF_8));
        Thread.sleep(300);
        synchronized (got) {
            eq(2, got.size(), "署名の合わない sm は渡さない");
        }
        link.stop();
    }
}
