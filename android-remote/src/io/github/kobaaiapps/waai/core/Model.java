package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.Calendar;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.TimeZone;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * 会話のパネルのモデル・エフォートと使用量の行。
 * サーバー（pc-remote）の行: 「cm <会話> <model|-> <effort|->」（見ている会話の今の値）・「cmsaid <会話> <語>」（替えた訳）・
 * 「usage <読んだ ms> <元> <名前 b64>,<%>,<戻る ms|->…」か「usage -」。スマホから: 「cmset <会話> <model|-> <effort|->」・「usage」。
 * 替える字（/model・/effort）はサーバーが表の名前から作る＝スマホは名前と段の番号だけを言う。
 */
public final class Model {
    private Model() {
    }

    /** 選べるモデル（サーバーの CM_MODELS と同じ並び）と画面の名前。 */
    public static final String[] MODELS = {"opus", "sonnet", "haiku", "fable"};
    public static final String[] MODEL_NAMES = {"Opus", "Sonnet", "Haiku", "Fable"};
    /** 選べるエフォート（サーバーの CM_EFFORTS と同じ並び）と画面の名前。 */
    public static final String[] EFFORTS = Words.EFFORT_VALUES;
    public static final String[] EFFORT_NAMES = Words.EFFORT_NAMES;   // 字は共通の言葉の表（Words）から
    /** Fable を選ぶ時の注意（CLAUDE.md・fleet.sh の決まり）。 */
    public static String FABLE_NOTE() {
        return Msg.t("model.fable_note");
    }
    /** 「最大」を選ぶ時の注意（Claude Code: 最大はこの会話だけ・使用量を多く使う）。 */
    public static String MAX_NOTE() {
        return Msg.t("model.max_note");
    }

    private static final Pattern LID = Pattern.compile("local_[0-9a-f-]{36}");
    private static final Pattern VAL = Pattern.compile("[a-z0-9][a-z0-9._\\[\\]-]{0,47}");
    private static final Pattern WORD = Pattern.compile("[a-z]{1,12}");

    /** 見ている会話の今の値（model・effort はサーバーのカードの値か打った値・分からなければ null）。 */
    public static final class Cur {
        public final String lid, model, effort;

        public Cur(String lid, String model, String effort) {
            this.lid = lid;
            this.model = model;
            this.effort = effort;
        }
    }

    /** 「cm <会話> <model|-> <effort|->」→ Cur（形が違えば null）。 */
    public static Cur cm(String body) {
        String[] a = body == null ? new String[0] : body.split(" ", -1);
        if (a.length != 4 || !"cm".equals(a[0]) || !LID.matcher(a[1]).matches()) return null;
        String m = val(a[2]), e = val(a[3]);
        if (m == null && !"-".equals(a[2]) || e == null && !"-".equals(a[3])) return null;
        return new Cur(a[1], m, e);
    }

    private static String val(String s) {
        return s != null && VAL.matcher(s).matches() ? s : null;
    }

    /** 「cmsaid <会話> <語>」→ {会話, 語}（形が違えば null）。 */
    public static String[] cmsaid(String body) {
        String[] a = body == null ? new String[0] : body.split(" ", -1);
        if (a.length != 3 || !"cmsaid".equals(a[0]) || !LID.matcher(a[1]).matches() || !WORD.matcher(a[2]).matches()) return null;
        return new String[]{a[1], a[2]};
    }

    /** スマホから送る行（mi・ei は MODELS・EFFORTS の番号・-1＝替えない）。両方 -1・番号の外は null。 */
    public static String set(String lid, int mi, int ei) {
        if (lid == null || !LID.matcher(lid).matches() || mi < -1 || mi >= MODELS.length || ei < -1 || ei >= EFFORTS.length
                || mi < 0 && ei < 0) return null;
        return "cmset " + lid + " " + (mi < 0 ? "-" : MODELS[mi]) + " " + (ei < 0 ? "-" : EFFORTS[ei]);
    }

    // ---- 会話ごとの替え方（cmt）と、どの AI の会話でも替える cmset2

    /**
     * 替え方の決まった語: claude＝MODELS・EFFORTS の表（Claude のアプリの会話・CLI の裏の会話）／no＝替えられない。
     * サーバーが起こした CLI の会話は、種類の名前（ccli・xcli・gcli とサーバーの表の新しい種類）がそのまま替え方＝その種類の cli opts の表。
     * 種類の名前は決め打ちで並べず（旧 HOWS の ccli・xcli・gcli）、種類の形（{@link Conv#isLive}）と
     * サーバーの表の mdl（none の種類は替えられない＝通さない）で決める。
     */
    public static final String[] HOWS = {"claude", "no"};

    /** その替え方を通すか: 決まった語（HOWS）か、CLI の種類のうちサーバーの表の mdl が none でない物（表が無い・鍵が無い種類は通す＝今のまま）。 */
    public static boolean howOk(String how) {
        if (how == null) return false;
        for (String h : HOWS) if (h.equals(how)) return true;
        return Conv.isLive(how) && !"none".equals(Caps.mdl(how));   // 表の種類の CLI の会話（その種類の cli opts の表）
    }

    /** 「cmt <会話> <替え方>」→ {会話, 替え方}（形が違えば null・mdl が none の種類の替え方も null）。 */
    public static String[] cmt(String body) {
        String[] a = body == null ? new String[0] : body.split(" ", -1);
        if (a.length != 3 || !"cmt".equals(a[0]) || !LID.matcher(a[1]).matches()) return null;
        return howOk(a[2]) ? new String[]{a[1], a[2]} : null;
    }

    /** どの AI の会話でも替える行（model・effort は表の値・null＝替えない）。両方 null・形の違う値は null。 */
    public static String set2(String lid, String model, String effort) {
        if (lid == null || !LID.matcher(lid).matches() || model == null && effort == null
                || model != null && val(model) == null || effort != null && val(effort) == null) return null;
        return "cmset2 " + lid + " " + (model == null ? "-" : model) + " " + (effort == null ? "-" : effort);
    }

    // ---- 会話の途中で権限（毎回聞く・自動・計画）も替える。サーバーは cmt と同じ時に「cmp <会話> <今|-> <選べる物をカンマで|->」を送る

    /** 選べる権限の語（画面の並び＝計画・毎回聞く・自動）。 */
    public static final String[] PERMS = {"plan", "ask", "auto"};   // 任せる度合いの弱い順（エフォートの 低→高 と同じ向き）

    /** 見ている会話の今の権限と、今選べる権限（空＝替えられない）。 */
    public static final class Perm {
        public final String lid;
        /** 今の権限（ask・auto・plan・分からなければ null）。 */
        public final String cur;
        /** 今選べる権限（PERMS の並び・知らない語と重なりは外す）。 */
        public final List<String> opts;

        Perm(String lid, String cur, List<String> opts) {
            this.lid = lid;
            this.cur = cur;
            this.opts = Collections.unmodifiableList(opts);
        }
    }

    private static final Pattern PWORD = Pattern.compile("[a-z]{1,16}");

    /** 権限の語か（ask・auto・plan）。 */
    public static boolean permOk(String perm) {
        for (String p : PERMS) if (p.equals(perm)) return true;
        return false;
    }

    /** 「cmp <会話> <今|-> <選べる物をカンマで|->」→ Perm（形が違えば null・知らない権限の語は選べる物から外す）。 */
    public static Perm cmp(String body) {
        String[] a = body == null ? new String[0] : body.split(" ", -1);
        if (a.length != 4 || !"cmp".equals(a[0]) || !LID.matcher(a[1]).matches()) return null;
        String cur = null;
        if (!"-".equals(a[2])) {
            if (!PWORD.matcher(a[2]).matches()) return null;
            cur = a[2];
        }
        List<String> have = new ArrayList<>();
        if (!"-".equals(a[3])) {
            for (String w : a[3].split(",", -1)) {
                if (!PWORD.matcher(w).matches()) return null;
                if (permOk(w) && !have.contains(w)) have.add(w);
            }
        }
        List<String> opts = new ArrayList<>();
        for (String p : PERMS) if (have.contains(p)) opts.add(p);
        return new Perm(a[1], cur, opts);
    }

    /** 権限を替える行（「cmperm <会話> <ask|auto|plan>」）。表の外の語は null。 */
    public static String setPerm(String lid, String perm) {
        if (lid == null || !LID.matcher(lid).matches() || !permOk(perm)) return null;
        return "cmperm " + lid + " " + perm;
    }

    /** 権限を替えた時の cmsaid の語 → 帯の字（権限の言い方・知らない語は null＝呼ぶ側の今の字）。 */
    public static String permSaidNote(String word) {
        switch (word == null ? "" : word) {
            case "ok": return Msg.t("mod.perm_ok");
            case "ro": return Msg.t("mod.perm_ro");
            case "badopt": return Msg.t("mod.perm_badopt");
            case "deelev": return Msg.t("mod.perm_deelev");
            case "noadd": return Msg.t("mod.noadd");
            case "dialog": return Msg.t("mod.dialog");   // サーバー
            case "pcwait": return Msg.t("mod.pcwait");
            case "running": return Msg.t("mod.running");
            case "unknown": return Msg.t("mod.unknown");
            case "busy": return Msg.t("mod.busy");
            case "stop": return Msg.t("mod.stop");
            case "gone": return Msg.t("mod.gone");
            default: return Msg.t("mod.perm_fail", "w", word == null ? "" : word);
        }
    }

    /** 替え方が cli opts の表を使うか（その種類の名前を返す・ほかは null）。 */
    public static String howKind(String how) {
        return Conv.isLive(how) ? how : null;   // ccli・xcli・gcli とサーバーの表の種類
    }

    /** cmsaid の語のうち以前の版で増えた物の画面の字（ほかは null＝呼ぶ側の今の字）。 */
    public static String said2Note(String word) {
        return said2Note(word, null);
    }

    /** how＝その会話の替え方（cmt）。サーバーが起こした CLI の会話（ccli・xcli・gcli）の ok は、覚えた値で次の文から起こし直す。 */
    public static String said2Note(String word, String how) {
        if ("ok".equals(word) && Conv.isLive(how)) return Msg.t("mod.changed");
        switch (word == null ? "" : word) {
            case "ro": return Msg.t("mod.ro");
            case "badopt": return Msg.t("mod.badopt");
            case "noadd": return Msg.t("mod.noadd");
            case "dialog": return Msg.t("mod.dialog");   // 替えた後の確かめの画面を閉じ切れなかった／PC で画面が開いている
            case "pcwait": return Msg.t("mod.pcwait");
            case "unknown": return Msg.t("mod.unknown");
            default: return null;
        }
    }

    /** モデルの値（claude-opus-5-5・opus・claude-fable-5-2[1m] 等）→ MODELS の番号（分からなければ -1）。 */
    public static int family(String id) {
        if (id == null) return -1;
        for (int i = 0; i < MODELS.length; i++) {
            if (id.equals(MODELS[i]) || id.startsWith("claude-" + MODELS[i] + "-") || id.equals("claude-" + MODELS[i])) return i;
        }
        return -1;
    }

    private static final Pattern VER = Pattern.compile("claude-[a-z]+-(\\d{1,2})(?:-(\\d{1,2}))?(?:-\\d{8})?(?:\\[1m\\])?");

    /** 画面の名前（claude-opus-5-5 → Opus 5.5・opus → Opus・知らない名前はそのまま・null は「?」）。 */
    public static String modelName(String id) {
        int f = family(id);
        if (f < 0) return id == null ? "?" : id;
        Matcher m = VER.matcher(id);
        String v = m.matches() ? " " + m.group(1) + (m.group(2) != null ? "." + m.group(2) : "") : "";
        return MODEL_NAMES[f] + v;
    }

    public static int effortIndex(String e) {
        for (int i = 0; i < EFFORTS.length; i++) if (EFFORTS[i].equals(e)) return i;
        return -1;
    }

    public static String effortName(String e) {
        return Words.effort(e);   // Codex の none・minimal も（Claude には無い段）
    }

    /** Codex の会話の頭のカード（記録の turn_context の値・読むだけ）。まだ分からなければ「Codex」（「モデル」と出さない）。 */
    public static String codexChip(Cur c) {
        String s = chip(c);
        return s == null ? "Codex" : s;
    }

    /**
     * 会話のパネルの帯の字（Opus 5.5・中）。エフォートの無いカード（既定のまま）はモデルだけ。どちらも分からなければ null（カードを出さない）。
     * 値だけ（「・中」）でなく呼び名「エフォート」を付ける（共通の言葉の表・PC 版と同じ）。
     * 呼び名は付けない（帯に権限まで収まる・パネルの見出しには残す）。
     */
    public static String chip(Cur c) {
        if (c == null || c.model == null && c.effort == null) return null;
        return c.effort == null ? modelName(c.model) : modelName(c.model) + Msg.t("usage.sep") + effortName(c.effort);
    }

    /** パネルの「今 …」の字（無い時は既定）。 */
    public static String effortNow(String e) {
        return e == null ? Msg.t("ns.default") : effortName(e);
    }

    /** 替えた訳の語 → パネルの下の 1 行。 */
    public static String saidNote(String word) {
        switch (word == null ? "" : word) {
            case "ok": return Msg.t("mod.typed");
            case "half": return Msg.t("mod.half");
            case "running": return Msg.t("mod.running");
            case "noadd": return Msg.t("mod.noadd2");
            case "dialog": return Msg.t("mod.dialog");
            case "pcwait": return Msg.t("mod.pcwait");
            case "busy": return Msg.t("mod.busy");
            case "stop": return Msg.t("mod.stop");
            case "gone": return Msg.t("mod.gone");
            case "noq": case "nobox": return Msg.t("mod.noq");
            case "unsafe": return Msg.t("mod.unsafe");
            case "nowin": return Msg.t("mod.nowin");
            default: return Msg.t("mod.fail", "w", word);
        }
    }

    // ---- 使用量

    /** 枠（名前・%・戻る時刻 ms・-1＝分からない）。 */
    public static final class Win {
        public final String label;
        public final double pct;
        public final long reset;

        public Win(String label, double pct, long reset) {
            this.label = label;
            this.pct = pct;
            this.reset = reset;
        }
    }

    /** 使用量（at＝読んだ時刻 ms・0＝読めていない／元 p＝配布サーバー・t＝Linux サーバー・l＝この PC のアプリ）。 */
    public static final class Usage {
        public final long at;
        public final char src;
        public final List<Win> wins;
        private final List<Usage> groups;

        public Usage(long at, char src, List<Win> wins) {
            this(at, src, wins, Collections.<Usage>emptyList());
        }

        private Usage(long at, char src, List<Win> wins, List<Usage> groups) {
            this.at = at;
            this.src = src;
            this.wins = wins;
            this.groups = groups;
        }
    }

    private static final Pattern NUM = Pattern.compile("\\d{1,4}(\\.\\d{1,3})?");
    /**
     * 枠の名前（base64url）の長さの上限。サーバーは名前を 40 字までにする＝日本語（1 字 3 バイト）で 160 字まで来る（PC 版は 200 まで読む）。
     * 前は 64（＝48 バイトまで）で、配布サーバーの「Antigravity Gemini 5時間（1/20 08:52 時点）」（50 バイト）が 1 つ入っただけで
     * 行ごと捨てて使用量が何も出なかった。
     */
    static final int WIN_LABEL_B64_MAX = 200;
    public static final List<String> USAGE_SERVICES = Collections.unmodifiableList(java.util.Arrays.asList("Claude", "Codex", "Gemini"));

    /** 使用量の控えと問い合わせ間隔を、相手と接続ごとに分ける。 */
    public static final class UsageCache {
        private String pc;
        private int pcGen, route, conn;
        private long asked;
        private Usage value;

        public void clear() {
            pc = null;
            asked = 0;
            value = null;
        }

        private boolean same(String pc, int pcGen, int route, int conn) {
            return pc.equals(this.pc) && pcGen == this.pcGen && route == this.route && conn == this.conn;
        }

        public boolean shouldAsk(String pc, int pcGen, int route, int conn, long now, long interval) {
            return !same(pc, pcGen, route, conn) || now - asked >= interval;
        }

        public void requested(String pc, int pcGen, int route, int conn, long now) {
            if (!same(pc, pcGen, route, conn)) value = null;
            this.pc = pc;
            this.pcGen = pcGen;
            this.route = route;
            this.conn = conn;
            asked = now;
        }

        public boolean accept(String pc, int pcGen, int route, int conn, Usage u) {
            if (!same(pc, pcGen, route, conn)) return false;
            // 旧サーバーで一時的に読めなかった時は同じ接続の控えを残す。
            if (hasUsageGroups(u) || u.at > 0 || value == null) value = u;
            return true;
        }

        public Usage get(String pc, int pcGen, int route, int conn) {
            return same(pc, pcGen, route, conn) ? value : null;
        }
    }

    /** 「usage …」→ Usage（「usage -」は at 0・形が違えば null）。 */
    public static Usage usage(String body) {
        if (body != null && body.startsWith("usage2 ")) {
            String[] a = body.split(" ", -1);
            if (a.length != 4) return null;
            List<Usage> groups = new ArrayList<>();
            for (int i = 1; i < a.length; i++) {
                Usage group = usage("usage " + a[i].replace(':', ' '));
                if (group == null || (group.at == 0 && !"-".equals(a[i]))) return null;
                groups.add(group);
            }
            return new Usage(0, '-', Collections.<Win>emptyList(), Collections.unmodifiableList(groups));
        }
        if ("usage -".equals(body)) return new Usage(0, '-', Collections.<Win>emptyList());
        String[] a = body == null ? new String[0] : body.split(" ", -1);
        if (a.length < 4 || a.length > 10 || !"usage".equals(a[0]) || !a[1].matches("\\d{1,15}") || !a[2].matches("[ptl]")) return null;
        List<Win> w = new ArrayList<>();
        for (int i = 3; i < a.length; i++) {
            String[] f = a[i].split(",", -1);
            if (f.length != 3 || !NUM.matcher(f[1]).matches() || !("-".equals(f[2]) || f[2].matches("\\d{1,15}"))) return null;
            String lab = Proto.unb64Text(f[0], WIN_LABEL_B64_MAX);
            if (lab == null || lab.isEmpty()) return null;
            w.add(new Win(lab, Double.parseDouble(f[1]), "-".equals(f[2]) ? -1 : Long.parseLong(f[2])));
        }
        return new Usage(Long.parseLong(a[1]), a[2].charAt(0), w);
    }

    public static boolean hasUsageGroups(Usage u) {
        return u != null && !u.groups.isEmpty();
    }

    /**
     * 枠の名前から、持ち主の AI の番号（1＝Codex・2＝Antigravity〈Gemini・Claude/GPT・外部〉）。どちらとも分からない名前は -1
     * （Claude の「Weekly …」も「5時間 目安」のような名前も -1＝今いる群のまま）。
     */
    static int winOwner(String label) {
        String s = label == null ? "" : label;
        if (s.startsWith("Codex")) return 1;
        if (s.startsWith("Gemini") || s.startsWith("Antigravity") || s.startsWith("Claude/GPT") || s.startsWith("外部") || s.startsWith("External")) return 2;   // Antigravity の外の枠も 3 つ目
        return -1;
    }

    /**
     * 担当（0＝Claude・1＝Codex・2＝Antigravity）の枠。
     * 旧サーバー（usage 1 本）は名前で振り分ける（Claude 以外の時刻は共有しない）。
     * 新しいサーバー（usage2）は群のとおり。ただし配布サーバー（元 p）は 3 つの AI の枠を 1 本にまとめて持つ＝Claude の群に
     * 「Codex 5時間」「Antigravity Gemini 週」が混ざるので、名前から持ち主が分かる枠は持ち主の担当へ移す
     * （自分の群に持ち主の枠があればそちらが先・無ければほかの群にある持ち主の枠を借りる）。
     */
    public static Usage usageGroup(Usage u, int service) {
        if (u == null) return null;
        if (hasUsageGroups(u)) {
            Usage own = u.groups.get(service);
            List<Win> wins = new ArrayList<>();
            boolean mixed = false;
            for (Win w : own.wins) {
                int o = winOwner(w.label);
                if (o == -1 || o == service) wins.add(w);
                else mixed = true;
            }
            if (!mixed && hasOwned(wins, service)) return own;   // 混ざっていない（今まで通りそのまま）
            if (!hasOwned(wins, service)) {   // 自分の群に持ち主の枠が無い＝ほかの群から借りる（持ち主の名前の枠だけ）
                for (Usage g : u.groups) {
                    if (g == own) continue;
                    List<Win> got = new ArrayList<>();
                    for (Win w : g.wins) if (winOwner(w.label) == service) got.add(w);
                    if (!got.isEmpty()) return new Usage(g.at, g.src, got);
                }
            }
            return mixed ? new Usage(own.at, own.src, wins) : own;
        }
        List<Win> wins = new ArrayList<>();
        for (Win w : u.wins) {
            int o = winOwner(w.label);
            if ((o == -1 ? 0 : o) == service) wins.add(w);
        }
        return new Usage(service == 0 ? u.at : 0, u.src, wins);
    }

    /** wins の中に、service が持ち主と名前で分かる枠があるか（Claude＝0 は名前に印が無い＝群に枠が 1 つでもあれば持っている）。 */
    private static boolean hasOwned(List<Win> wins, int service) {
        if (service == 0) return !wins.isEmpty();
        for (Win w : wins) if (winOwner(w.label) == service) return true;
        return !wins.isEmpty() && service == 2;   // Antigravity の群の「5時間 目安」のような名前のない枠は、群にある限りそのまま
    }

    /** 使用量のパネルの 1 枠分（name＝枠の正式な名前・pct＝割合の字〈「使い切りました」の行は null〉・reset＝戻る言葉〈無ければ null〉）。 */
    public static final class Row {
        public final String name, pct, reset;

        Row(String name, String pct, String reset) {
            this.name = name;
            this.pct = pct;
            this.reset = reset;
        }
    }

    public static List<Row> usageRows(Usage u, int service, long now, TimeZone tz) {
        List<Row> out = new ArrayList<>();
        if (u == null) return out;
        for (Win w : u.wins) {
            String r = resetWord(w.reset, now, tz);
            if (service == 2) {
                // 「Gemini 枠切れ」（agy の枠切れの記録＝使い切り）だけが「使い切りました」。agy の枠（Gemini 5時間・Claude/GPT 週…）は
                // 割合のある枠＝Claude と同じ「名前 N%（戻る時刻）」（戻る時刻が先にあるだけで使い切りと読み違えない）
                if (w.label.equals("Gemini 枠切れ")) {
                    if (w.reset > now) out.add(new Row(Msg.t("usage.exhausted", "r", r), null, null));
                } else if (!w.label.isEmpty()) {
                    String label = w.label.replaceFirst("^Antigravity\\s+", "");   // 配布サーバーの名前（Antigravity Gemini 5時間（…時点））
                    if (u.at > 0) label = label.replaceFirst(ASOF_TAG, "");
                    out.add(new Row(jaWinEn(label), pct(w.pct), r));
                }
            } else {
                String raw = service == 1 ? codexWinName(w.label) : w.label;
                if (u.at > 0 && raw != null) raw = raw.replaceFirst(ASOF_TAG, "");
                String name = winName(raw);
                name = jaWinEn(name);
                if (name.isEmpty()) name = Msg.t("usage.used");
                out.add(new Row(name, pct(w.pct), r));
            }
        }
        return out;
    }

    public static List<String> usageLines(Usage u, int service, long now, TimeZone tz) {
        List<String> out = new ArrayList<>();
        for (Row w : usageRows(u, service, now, tz)) {
            out.add(w.pct == null ? w.name : w.reset != null ? Msg.t("usage.line_r", "name", w.name, "pct", w.pct, "r", w.reset)
                    : Msg.t("usage.line", "name", w.name, "pct", w.pct));
        }
        return out;
    }

    /** 枠 1 つの 1 行（「週 89%（4時間17分後に戻る）」・English は「Weekly 89% (resets in 4 h 17 min)」）。r＝戻る言葉（無ければ null）。 */
    static String usageLine(String name, double pct, String r) {
        return r != null ? Msg.t("usage.line_r", "name", name, "pct", pct(pct), "r", r) : Msg.t("usage.line", "name", name, "pct", pct(pct));
    }

    public static String usageTime(Usage u, int service, long now, TimeZone tz) {
        if (u.at <= 0) return Msg.t("usage.time_unknown");
        long oldAfter = service == 0 ? 2 * 3600000L : 3600000L;
        return Msg.t("usage.recorded", "t", When.monthDayTime(u.at, tz), "old", now - u.at > oldAfter ? Msg.t("usage.stale") : "");
    }

    /** 配布サーバーが名前に添える「読んだ時刻」の印（「（1/20 08:30 時点）」・半角括弧も）。読んだ時刻が分かる群では外す。 */
    static final String ASOF_TAG = "\\s*[（(][^（）()]*\\s*時点[）)]$";

    /** Codex の枠の名前（頭の「Codex」と区切り〈・か空白〉を外す・「Codex・週」→「週」・「Codex 5時間」→「5時間」）。 */
    public static String codexWinName(String label) {
        return label == null ? "" : label.replaceFirst("^Codex(?:[・\\s]+|$)", "");
    }

    private static final Pattern JA_ASOF = Pattern.compile("\\s*[（(]([^（）()]*?)\\s*時点[）)]");
    private static final Pattern JA_HOURS = Pattern.compile("(\\d{1,3})\\s*時間");
    private static final Pattern JA_DAYS = Pattern.compile("(\\d{1,3})\\s*日間?");
    private static final Pattern JA_NUM = Pattern.compile("(約)?(\\d+(?:\\.\\d+)?)([千万億])");

    /**
     * サーバー・配布サーバーが日本語で送る枠の名前（「週」「Codex・5 時間」「Opus（週）」「外部 週」「7日間 1.2万/約50万」「（1/20 08:30 時点）」）を
     * English の時だけ字の表の言葉に置き換える（日本語の時はそのまま）。知らない語は残す。
     */
    public static String jaWinEn(String s) {
        if (s == null || !Msg.isEn()) return s == null ? "" : s;
        Matcher m = JA_ASOF.matcher(s);
        StringBuffer b = new StringBuffer();
        while (m.find()) m.appendReplacement(b, Matcher.quoteReplacement(Msg.t("usage.asof", "t", m.group(1).trim())));
        m.appendTail(b);
        s = b.toString();
        m = JA_NUM.matcher(s);
        b = new StringBuffer();
        while (m.find()) {
            double v = Double.parseDouble(m.group(2)) * (m.group(3).equals("千") ? 1e3 : m.group(3).equals("万") ? 1e4 : 1e8);
            String n = v >= 1e9 ? trim1(v / 1e9) + "B" : v >= 1e6 ? trim1(v / 1e6) + "M" : trim1(v / 1e3) + "k";
            m.appendReplacement(b, Matcher.quoteReplacement(m.group(1) != null ? Msg.t("usage.about", "n", n) : n));
        }
        m.appendTail(b);
        s = b.toString();
        m = JA_HOURS.matcher(s);
        b = new StringBuffer();
        while (m.find()) m.appendReplacement(b, Matcher.quoteReplacement(Msg.t("usage.n_hour", "n", m.group(1))));
        m.appendTail(b);
        s = b.toString();
        m = JA_DAYS.matcher(s);
        b = new StringBuffer();
        while (m.find()) m.appendReplacement(b, Matcher.quoteReplacement(Msg.t("usage.n_day", "n", m.group(1))));
        m.appendTail(b);
        s = b.toString();
        s = s.replace("（週）", " (" + Msg.t("usage.weekly") + ")").replace("週", Msg.t("usage.weekly"))
                .replace("外部", Msg.t("usage.external")).replace("・", " · ");
        return s.replaceAll("\\s{2,}", " ").trim();
    }

    private static String trim1(double v) {
        String t = String.format(Locale.ROOT, "%.1f", v);
        return t.endsWith(".0") ? t.substring(0, t.length() - 2) : t;
    }

    private static final Pattern WIN_PERIOD = Pattern.compile("(?i)(weekly|daily|\\d{1,3}-hour|\\d{1,3}-day)(?:\\s+limit)?(?:\\s*[·・-]\\s*(.+))?");

    /**
     * 枠の名前を短く。形は「<期間> [limit] [· <範囲>]」を読む＝期間（5-hour→5時間・Weekly→週・Daily→日・N-hour→N時間・N-day→N日）の後ろに範囲を付ける
     * （all models は範囲なし）。例: 5-hour limit → 5時間・Weekly · all models → 週・Weekly · Fable → 週 Fable。知らない形の名前はそのまま。
     */
    public static String winName(String label) {
        String s = label == null ? "" : label.trim();
        Matcher m = WIN_PERIOD.matcher(s);
        if (!m.matches()) return jaWinEn(s);
        String per = m.group(1).toLowerCase(Locale.ROOT);
        String head = per.equals("weekly") ? Msg.t("usage.weekly") : per.equals("daily") ? Msg.t("usage.daily")
                : per.endsWith("-hour") ? Msg.t("usage.n_hour", "n", per.substring(0, per.length() - 5)) : Msg.t("usage.n_day", "n", per.substring(0, per.length() - 4));
        String scope = m.group(2) == null ? "" : m.group(2).trim();
        if (scope.isEmpty() || scope.equalsIgnoreCase("all models")) return head;
        return head + " " + scope;
    }

    /**
     * モデル名つきの週の枠（「Fable（週）」「Weekly · Fable」）のモデル名。下の使用量の字は名前だけを出す（幅を取らない・PC 版の short_usage_label と同じ決め）。
     * 期間が無いと見分けられない枠（「週」「Gemini 週」「Weekly · all models」等）とほかの枠は null。
     */
    public static String weeklyModel(String label) {
        String s = label == null ? "" : label.trim().replaceFirst(ASOF_TAG, "");
        if (s.endsWith("（週）") || s.endsWith("(週)")) {
            String n = s.substring(0, s.length() - 3).trim();
            return n.isEmpty() ? null : n;
        }
        if (s.toLowerCase(Locale.ROOT).endsWith("(weekly)")) {
            String n = s.substring(0, s.length() - 8).trim();
            return n.isEmpty() ? null : n;
        }
        Matcher m = WIN_PERIOD.matcher(s);
        if (!m.matches() || !m.group(1).equalsIgnoreCase("weekly") || m.group(2) == null) return null;
        String scope = m.group(2).trim();
        return scope.isEmpty() || scope.equalsIgnoreCase("all models") ? null : scope;
    }

    /** 戻る時刻の言葉（1 日の内は「4時間17分後に戻る」・その先は「1/17(火) 19:59 に戻る」・過ぎていれば「戻った」・English は resets in 4 h 17 min）。決めは When.reset。 */
    public static String resetWord(long reset, long now, TimeZone tz) {
        return When.reset(reset, now, tz);
    }

    /** パネルに出す行（枠ごとに「週 89%（1/17(火) 19:59 に戻る）」）。 */
    public static List<String> lines(Usage u, long now, TimeZone tz) {
        List<String> out = new ArrayList<>();
        if (u == null) return out;
        for (Win w : u.wins) {
            String r = resetWord(w.reset, now, tz);
            out.add(usageLine(winName(w.label), w.pct, r));
        }
        return out;
    }

    static String pct(double p) {
        return p == Math.rint(p) ? String.valueOf((long) p) : String.format(Locale.ROOT, "%.1f", p);
    }

    /** 読んだ時刻と元の 1 行（「12 分前に読んだ・配布サーバー」）。読めていなければ null。 */
    public static String ageWord(Usage u, long now) {
        if (u == null || u.at <= 0) return null;
        String a = When.agoDay(u.at, now);
        // 公開のビルドは字の表（日本語・English）・自分用は組む時の既定
        String s = u.src == 'p' ? (Defaults.PUBLIC ? Msg.t("usage.src_p") : Defaults.USAGE_SRC_P)
                : u.src == 't' ? (Defaults.PUBLIC ? Msg.t("usage.src_t") : Defaults.USAGE_SRC_T) : Msg.t("usage.src_app");
        return Msg.t("usage.read", "ago", a, "src", s);
    }
}
