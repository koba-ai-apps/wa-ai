package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.Collection;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.regex.Pattern;

/**
 * 会話の一覧の分け方と群の中の並べる順（PC 版 pc-client の ui/list_group.rs と同じ決め・Android に依らない・試験あり）。
 * <ul>
 * <li>分け方: 状態（要対応・作業中・済み＝{@link ConvSections}）／AI 別／日付別（今日・昨日・今週＝2〜6 日前・もっと前＝<b>日本時間の 0 時</b>で替わる）／
 *     作業フォルダ別（道の最後の名前・空と {@code ~} とホームは「Home」・素性の来ない会話は「場所不明」）。
 *     スマホは 1 台ずつつなぐので PC 別は無い。</li>
 * <li>状態以外の群の並び: 要対応の行を含む群が先 → 群の最新の動きが新しい順・空の群は出さない。日付別は新しい日が先。</li>
 * <li>並べる順（群の中）: 最近動いた順・要対応が先（スマホの状態で作れる段＝入力待ち・許可待ち → 作業中 → 済み）・名前順・作った順（作った時刻の無い会話は後ろ）。</li>
 * <li>星の会話は「★ 星」の群として一番上へ（入れてあれば・どの分け方でも）。</li>
 * <li>サーバーが {@code smeta} を言わない間は、作業フォルダ別・作った順は使えない（選びは捨てず、状態・最近動いた順で見せる＝{@link View#effective}）。</li>
 * </ul>
 * サーバーの素性の行 {@code sm <lid> <cwd b64url|~|-> <作った ms|-> <枝 b64url|->}（caps に smeta・{@code smeta 1} を言った接続へ）の読み {@link #sm} と持ち物 {@link Metas} もここ。
 */
public final class ListGroup {
    private ListGroup() {
    }

    // ---- 分け方・並べる順の選び

    /**
     * MANUAL＝手で分けるプロジェクト（鍵 {@code manual}・群の鍵 {@code mp:<id>}・未分類 {@code mp:-}）。
     * PROJECT（作業フォルダ別・鍵 {@code project}・群の鍵 {@code proj:}）は今のまま＝保存済みの選びと畳みの覚えの意味を変えない。
     */
    public static final int STATE = 0, AI = 1, DATE = 2, PROJECT = 3, MANUAL = 4;
    public static final String[] GROUP_KEYS = {"state", "ai", "date", "project", "manual"};
    public static final String[] GROUP_LABELS = {"状態", "AI 別", "日付別", "作業フォルダ別", "プロジェクト別"};

    public static final int RECENT = 0, URGENT = 1, NAME = 2, CREATED = 3;
    public static final String[] SORT_KEYS = {"recent", "urgent", "name", "created"};
    public static final String[] SORT_LABELS = {"最近動いた順", "要対応が先", "名前順", "作った順"};

    /** 覚える畳みの数の上限（PC 版と同じ）。 */
    public static final int COLLAPSED_MAX = 200;

    /** 「要対応」の群の鍵（畳めない）と星の群の鍵。 */
    public static final String URGENT_KEY = "state:urgent", STAR_KEY = "star";

    /** 畳める群か（要対応の群は畳めない＝畳みの覚えに鍵があっても無視する）。 */
    public static boolean canFold(String key) {
        return !URGENT_KEY.equals(key);
    }

    /** サーバーの素性（smeta）が要る分け方か。 */
    public static boolean groupNeedsMeta(int group) {
        return group == PROJECT;
    }

    /** サーバーの手で分けるプロジェクト（caps に proj）が要る分け方か。 */
    public static boolean groupNeedsProj(int group) {
        return group == MANUAL;
    }

    /** サーバーの素性（smeta）が要る並べる順か。 */
    public static boolean sortNeedsMeta(int sort) {
        return sort == CREATED;
    }

    /** 鍵から番号（知らない鍵・null は 0＝既定）。 */
    public static int indexOf(String[] keys, String key) {
        for (int i = 0; i < keys.length; i++) if (keys[i].equals(key)) return i;
        return 0;
    }

    /** 一覧の見方（分け方・並べる順・星を一番上に）。既定は 状態・最近動いた順・星 入。 */
    public static final class View {
        public final int group, sort;
        public final boolean starsFirst;

        public View(int group, int sort, boolean starsFirst) {
            this.group = group >= 0 && group < GROUP_KEYS.length ? group : STATE;
            this.sort = sort >= 0 && sort < SORT_KEYS.length ? sort : RECENT;
            this.starsFirst = starsFirst;
        }

        public static View of(String groupKey, String sortKey, boolean starsFirst) {
            return new View(indexOf(GROUP_KEYS, groupKey), indexOf(SORT_KEYS, sortKey), starsFirst);
        }

        /** サーバーが素性を言わない間は使えない選びを既定へ寄せた見方（選びそのものは変えない＝新しいサーバーにつながれば元に戻る）。 */
        public View effective(boolean canMeta) {
            return effective(canMeta, true);
        }

        /** サーバーが proj を言わない間の「プロジェクト別」も同じ（状態で見せる・選びは残す）。 */
        public View effective(boolean canMeta, boolean canProj) {
            int g = groupNeedsMeta(group) && !canMeta || groupNeedsProj(group) && !canProj ? STATE : group;
            return new View(g, sortNeedsMeta(sort) && !canMeta ? RECENT : sort, starsFirst);
        }

        /** この見方（effective を通した物）がプロジェクトの割り当てを使うか（使わない時は pa・pj が届いても一覧を描き直さない）。 */
        public boolean usesProj() {
            return groupNeedsProj(group);
        }

        /** この見方（effective を通した物）が作業フォルダ・作った時刻を使うか（使わない時は sm が届いても一覧を描き直さない）。 */
        public boolean usesMeta() {
            return groupNeedsMeta(group) || sortNeedsMeta(sort);
        }

        /** 描き直しの印。 */
        public String sig() {
            return GROUP_KEYS[group] + "/" + SORT_KEYS[sort] + "/" + starsFirst;
        }

        @Override
        public boolean equals(Object o) {
            return o instanceof View && ((View) o).group == group && ((View) o).sort == sort && ((View) o).starsFirst == starsFirst;
        }

        @Override
        public int hashCode() {
            return group * 31 + sort * 2 + (starsFirst ? 1 : 0);
        }
    }

    // ---- サーバーの素性（sm）

    /** 会話 1 本の素性。 */
    public static final class Meta {
        public final String lid;
        /** 作業フォルダ（ホームは {@code ~}・分からなければ null）。 */
        public final String cwd;
        /** 作った時刻 ms（分からなければ 0）。 */
        public final long created;
        /** git の枝（無ければ null）。 */
        public final String branch;

        Meta(String lid, String cwd, long created, String branch) {
            this.lid = lid;
            this.cwd = cwd;
            this.created = created;
            this.branch = branch;
        }

        @Override
        public boolean equals(Object o) {
            if (!(o instanceof Meta)) return false;
            Meta m = (Meta) o;
            return lid.equals(m.lid) && created == m.created && (cwd == null ? m.cwd == null : cwd.equals(m.cwd))
                    && (branch == null ? m.branch == null : branch.equals(m.branch));
        }

        @Override
        public int hashCode() {
            return lid.hashCode() * 31 + (int) created;
        }
    }

    /** cwd の字の上限（越える分は切る・PC 版と同じ）。 */
    public static final int CWD_MAX = 500;
    public static final int BRANCH_MAX = 200;
    /** base64 の長さの上限（サーバーは行を 6000 字までに収める＝それより長い欄は偽物として捨てる）。 */
    private static final int B64_MAX = 2400;
    private static final Pattern LID = Pattern.compile("local_[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}");
    private static final Pattern NUM = Pattern.compile("\\d{1,18}");
    /** 作った時刻の上限（サーバーは 10^15 未満だけ送る）。 */
    private static final long MADE_MAX = 1_000_000_000_000_000L;

    /** 字の掃除（制御の字・向きを変える字・書式の字・幅の無い字を消し、前後の空白を落として上限で切る）。 */
    static String clean(String s, int max) {
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < s.length(); ) {
            int cp = s.codePointAt(i);
            i += Character.charCount(cp);
            int t = Character.getType(cp);
            if (t == Character.CONTROL || t == Character.FORMAT || t == Character.UNASSIGNED || cp == 0x2028 || cp == 0x2029) continue;
            b.appendCodePoint(cp);
        }
        String r = b.toString().trim();
        if (r.codePointCount(0, r.length()) > max) r = r.substring(0, r.offsetByCodePoints(0, max));
        return r;
    }

    /** 字の欄（- は無し・形の違う物は例外）。 */
    private static String field(String f, int max) {
        if (f.equals("-")) return null;
        if (f.length() > B64_MAX) throw new IllegalArgumentException();
        String t = Conv.text(f);
        if (t == null) throw new IllegalArgumentException();
        t = clean(t, max);
        return t.isEmpty() ? null : t;
    }

    /** 「sm <local_id> <cwd b64url|~|-> <作った ms|-> <枝 b64url|->」（署名を外した後）。形の外・範囲外は null。 */
    public static Meta sm(String body) {
        String[] p = body == null ? new String[0] : body.split(" ", -1);
        if (p.length != 5 || !p[0].equals("sm") || !LID.matcher(p[1]).matches()) return null;
        try {
            // ホームそのものはサーバーが生の ~ で書く（base64url の字には ~ が無い）
            String cwd = p[2].equals("~") ? "~" : field(p[2], CWD_MAX);
            long made = 0;
            if (!p[3].equals("-")) {
                if (!NUM.matcher(p[3]).matches()) return null;
                made = Long.parseLong(p[3]);
                if (made >= MADE_MAX) return null;
            }
            String branch = field(p[4], BRANCH_MAX);
            return new Meta(p[1], cwd, made, branch);
        } catch (IllegalArgumentException e) {
            return null;
        }
    }

    /**
     * 会話ごとの素性の持ち物（一覧にある会話の分だけ・一覧から消えた会話の分・つなぎ直し・別の PC は捨てる）。
     * ver は変わるたびに上がる（一覧の描き直しの印）。
     */
    public static final class Metas {
        private final Map<String, Meta> m = new HashMap<>();
        private int ver;

        /** 一覧にある会話の分だけ入れる。変わったら true。 */
        public synchronized boolean put(Meta x, Collection<Conv.Item> listed) {
            if (x == null || listed == null) return false;
            boolean in = false;
            for (Conv.Item it : listed) {
                if (it.lid.equals(x.lid)) {
                    in = true;
                    break;
                }
            }
            if (!in || x.equals(m.get(x.lid))) return false;
            m.put(x.lid, x);
            ver++;
            return true;
        }

        /** 一覧から消えた会話の分を捨てる。 */
        public synchronized void retain(Collection<Conv.Item> listed) {
            Set<String> lids = new HashSet<>();
            if (listed != null) for (Conv.Item it : listed) lids.add(it.lid);
            if (m.keySet().retainAll(lids)) ver++;
        }

        public synchronized void clear() {
            if (m.isEmpty()) return;
            m.clear();
            ver++;
        }

        public synchronized Meta get(String lid) {
            return m.get(lid);
        }

        public synchronized int ver() {
            return ver;
        }

        public synchronized int size() {
            return m.size();
        }

        /** 今の分の写し（画面が群を作る間に変わらないように）。 */
        public synchronized Map<String, Meta> snapshot() {
            return new HashMap<>(m);
        }
    }

    // ---- 群

    /** 群の中の 1 行（会話と、その会話の今の区分＝ConvSections.ASK・WORK・DONE）。 */
    public static final class Row {
        public final Conv.Item item;
        public final int section;

        Row(Conv.Item item, int section) {
            this.item = item;
            this.section = section;
        }
    }

    /** 1 つの群。key は畳みの覚えの鍵（分け方つき＝別の分け方の同じ名前の群と混ざらない）。 */
    public static final class Group {
        public final String key, name;
        /** 見出しに添える補足（作業フォルダの道・無ければ null）。 */
        public final String hint;
        public final List<Row> rows = new ArrayList<>();
        /** 手で分けるプロジェクトの群＝プロジェクトの番号（未分類・ほかの分け方の群は null）。 */
        public String projId;
        /** 会話が無くても見出しを出す（プロジェクト別のプロジェクト＝入れる先として見える）。 */
        boolean keepEmpty;

        Group(String key, String name, String hint) {
            this.key = key;
            this.name = name;
            this.hint = hint;
        }

        /** プロジェクト別の群か（未分類も含む）。 */
        public boolean isManual() {
            return key.startsWith(Proj.KEY_HEAD);
        }

        /** 見出しの「⋯」を出す群か（プロジェクトの群だけ・未分類は出さない）。 */
        public boolean hasProject() {
            return projId != null;
        }

        boolean urgent() {
            for (Row r : rows) if (r.section == ConvSections.ASK) return true;
            return false;
        }

        /** 畳める群か（「要対応」の群は畳めない）。 */
        public boolean foldable() {
            return canFold(key);
        }

        /** 星の群か（中の行には ★ を出さない）。 */
        public boolean isStar() {
            return STAR_KEY.equals(key);
        }

        long newest() {
            long mx = Long.MIN_VALUE;
            for (Row r : rows) mx = Math.max(mx, r.item.last);
            return mx;
        }
    }

    private static String[][] stateGroups() {
        return new String[][]{{URGENT_KEY, Msg.t("list.g_urgent")}, {"state:working", Msg.t("list.g_working")}, {"state:done", Msg.t("list.g_done")}};
    }

    private static String[][] dateGroups() {
        return new String[][]{{"date:today", Msg.t("list.g_today")}, {"date:yesterday", Msg.t("list.g_yesterday")}, {"date:week", Msg.t("list.g_week")}, {"date:older", Msg.t("list.g_older")}};
    }
    private static final long DAY_MS = 86_400_000L;
    private static final long JST_MS = 9 * 3_600_000L;

    /** 日本時間の日の通し番号（0 時で替わる）。 */
    static long jstDay(long ms) {
        return Math.floorDiv(ms + JST_MS, DAY_MS);
    }

    static int dateGroupOf(long now, long last) {
        long days = Math.max(0, jstDay(now) - jstDay(last));
        return days == 0 ? 0 : days == 1 ? 1 : days <= 6 ? 2 : 3;
    }

    /** 道を群の鍵に使える形にする（\ は / へ・前後の空白と末尾の区切りは無い物）。 */
    static String normCwd(String cwd) {
        String s = cwd.trim().replace('\\', '/');
        while (s.endsWith("/")) s = s.substring(0, s.length() - 1);
        return s;
    }

    /** {@code X:} で始まる道はドライブ文字を小文字にした鍵にする（Windows は大文字小文字を区別しない＝C:/p と c:/p を分けない）。 */
    public static String foldDrive(String path) {
        if (path.length() >= 2 && path.charAt(1) == ':' && Character.isLetter(path.charAt(0)) && path.charAt(0) < 128) {
            return Character.toLowerCase(path.charAt(0)) + path.substring(1);
        }
        return path;
    }

    private static List<String> parts(String cwd) {
        List<String> out = new ArrayList<>();
        for (String x : normCwd(cwd).split("/")) if (!x.isEmpty()) out.add(x);
        return out;
    }

    /** 作業フォルダの道 → 群の名前（/ も \ も区切り）。空・~・ホームだけ（C:/Users/名前・/home/名前・/Users/名前）は「Home」。 */
    public static String projectName(String cwd) {
        String p = normCwd(cwd);
        if (p.isEmpty() || p.equals("~")) return "Home";
        List<String> ps = parts(cwd);
        if (ps.isEmpty()) return "Home";
        boolean home = false;
        if (ps.size() == 2) {
            String a = ps.get(0).toLowerCase(Locale.ROOT);
            home = a.equals("home") || a.equals("users");
        } else if (ps.size() == 3) {
            home = ps.get(0).endsWith(":") && ps.get(1).equalsIgnoreCase("users");
        }
        return home ? "Home" : ps.get(ps.size() - 1);
    }

    private static String nameKey(Conv.Item it) {
        return it.displayTitle().toLowerCase(Locale.ROOT);
    }

    private static long createdOf(Map<String, Meta> metas, Conv.Item it) {
        Meta m = metas.get(it.lid);
        return m == null ? 0 : m.created;
    }

    private static Comparator<Row> then(final Comparator<Row> a, final Comparator<Row> b) {
        return new Comparator<Row>() {
            public int compare(Row x, Row y) {
                int c = a.compare(x, y);
                return c != 0 ? c : b.compare(x, y);
            }
        };
    }

    /** 群の中を並べる。metas は作った順に使う。 */
    static void sortRows(List<Row> rows, int sort, final Map<String, Meta> metas) {
        Comparator<Row> byLast = new Comparator<Row>() {
            public int compare(Row a, Row b) {
                int c = Long.compare(b.item.last, a.item.last);
                return c != 0 ? c : a.item.lid.compareTo(b.item.lid);
            }
        };
        Comparator<Row> cmp;
        switch (sort) {
            case URGENT:
                cmp = then(new Comparator<Row>() {
                    public int compare(Row a, Row b) {
                        return Integer.compare(a.section, b.section);
                    }
                }, byLast);
                break;
            case NAME:
                cmp = then(new Comparator<Row>() {
                    public int compare(Row a, Row b) {
                        return nameKey(a.item).compareTo(nameKey(b.item));
                    }
                }, byLast);
                break;
            case CREATED:
                cmp = then(new Comparator<Row>() {
                    public int compare(Row a, Row b) {
                        long x = createdOf(metas, a.item), y = createdOf(metas, b.item);
                        if (x > 0 && y > 0) return Long.compare(y, x);
                        return x > 0 ? -1 : y > 0 ? 1 : 0;   // 作った時刻の分からない会話は後ろ（その中は最近動いた順）
                    }
                }, byLast);
                break;
            default:
                cmp = byLast;
        }
        Collections.sort(rows, cmp);
    }

    /** 状態以外の群の並び: 要対応の行を含む群が先 → 群の最新の動きが新しい順（同じなら鍵の順）。 */
    private static void orderByUrgency(List<Group> gs) {
        Collections.sort(gs, new Comparator<Group>() {
            public int compare(Group a, Group b) {
                int c = Boolean.compare(b.urgent(), a.urgent());
                if (c != 0) return c;
                c = Long.compare(b.newest(), a.newest());
                return c != 0 ? c : a.key.compareTo(b.key);
            }
        });
    }

    private static Group find(List<Group> gs, String key) {
        for (Group g : gs) if (g.key.equals(key)) return g;
        return null;
    }

    /**
     * 並べた一覧（ConvSections の区分と保ち）を、見方に合わせて群に分けて並べる。entries は {@link ConvSections#arrange} の戻り。
     * canMeta はサーバーが smeta を言うか（言わなければ作業フォルダ別・作った順は使わない）・metas は {@link Metas#snapshot}。
     * 状態の分け方・最近動いた順では entries の並び（触っている間の保ち）をそのまま使う。
     */
    public static List<Group> build(List<ConvSections.Entry> entries, View view, boolean canMeta, Map<String, Meta> metas, long now) {
        return build(entries, view, canMeta, metas, now, null);
    }

    /**
     * 手で分けるプロジェクト（{@link #MANUAL}）つき。proj はサーバーが言うプロジェクトと割り当て（{@link Proj.State#snap}・null＝サーバーが proj を言わない）。
     * プロジェクト別は、サーバーの並びのプロジェクトごとの群（会話が無くても見出しを出す）→ 最後に未分類（会話がある時だけ・鍵 {@code mp:-}）。
     * 星付き（要対応でない）の会話は今のまま「★ 星」の群にだけ出る（プロジェクトの群には出ない）。群の並びは手で決めた順（要対応の群を先にする並べ替えは使わない）。
     * 入っていない会話・割り当て先のプロジェクトが無い会話・古いサーバーの会話は未分類。
     */
    public static List<Group> build(List<ConvSections.Entry> entries, View view, boolean canMeta, Map<String, Meta> metas, long now, Proj.Snap proj) {
        View v = view.effective(canMeta, proj != null && proj.can);
        List<Row> all = new ArrayList<>();
        for (ConvSections.Entry e : entries) if (!e.isHeader()) all.add(new Row(e.item, e.section));
        List<Group> out = new ArrayList<>();
        List<Row> rest = all;
        if (v.starsFirst) {
            Group star = new Group(STAR_KEY, Msg.t("lst.star_group"), null);
            rest = new ArrayList<>();
            // 要対応の会話は星付きでも星の群へ移さない（「要対応」の群に残す＝星の群は要対応でない星付きだけ）
            for (Row r : all) (r.item.starred && r.section != ConvSections.ASK ? star.rows : rest).add(r);
            if (!star.rows.isEmpty()) {
                sortRows(star.rows, v.sort, metas);
                out.add(star);
            }
        }
        List<Group> gs = new ArrayList<>();
        switch (v.group) {
            case AI:
                for (Row r : rest) {
                    String k = r.item.sourceGroup();
                    Group g = find(gs, "ai:" + k);
                    if (g == null) gs.add(g = new Group("ai:" + k, Conv.srcName(k), null));
                    g.rows.add(r);
                }
                orderByUrgency(gs);
                break;
            case DATE:
                for (String[] d : dateGroups()) gs.add(new Group(d[0], d[1], null));
                for (Row r : rest) gs.get(dateGroupOf(now, r.item.last)).rows.add(r);
                break;
            case PROJECT: {
                List<Row> unknown = new ArrayList<>();
                for (Row r : rest) {
                    Meta m = metas.get(r.item.lid);
                    if (m == null || m.cwd == null) {
                        unknown.add(r);
                        continue;
                    }
                    String name = projectName(m.cwd);
                    String path = normCwd(m.cwd);
                    String key = name.equals("Home") ? "proj:~" : "proj:" + foldDrive(path);   // ~ もホームの道も 1 つの「Home」・C:/p と c:/p は 1 つの群（見出しの字は元のまま）
                    Group g = find(gs, key);
                    if (g == null) gs.add(g = new Group(key, name, name.equals("Home") ? "~" : path));
                    g.rows.add(r);
                }
                orderByUrgency(gs);
                // 同じ名前の群（別の場所の同じ名前）は、親のフォルダ名を添えて見分ける
                Map<String, Integer> seen = new HashMap<>();
                for (Group g : gs) {
                    Integer c = seen.get(g.name);
                    seen.put(g.name, c == null ? 1 : c + 1);
                }
                for (int i = 0; i < gs.size(); i++) {
                    Group g = gs.get(i);
                    if (seen.get(g.name) > 1) {
                        List<String> ps = parts(g.hint);
                        String parent = ps.size() >= 2 ? ps.get(ps.size() - 2) : "/";
                        Group n = new Group(g.key, g.name + Msg.t("common.dot_sep") + parent, g.hint);
                        n.rows.addAll(g.rows);
                        gs.set(i, n);
                    }
                }
                if (!unknown.isEmpty()) {
                    Group g = new Group("proj:?", Msg.t("lst.unknown_place"), null);
                    g.rows.addAll(unknown);
                    gs.add(g);
                }
                break;
            }
            case MANUAL: {
                List<Group> byId = new ArrayList<>();
                for (Proj.Project pj : proj.projects) {
                    Group g = new Group(Proj.KEY_HEAD + pj.id, Proj.displayName(pj), null);
                    g.projId = pj.id;
                    g.keepEmpty = true;
                    gs.add(g);
                    byId.add(g);
                }
                Group none = new Group(Proj.KEY_NONE, Proj.NONE_NAME(), null);
                for (Row r : rest) {
                    String id = proj.projectOf(r.item.lid);
                    Group g = null;
                    if (id != null) for (Group x : byId) if (id.equals(x.projId)) g = x;
                    (g == null ? none : g).rows.add(r);
                }
                gs.add(none);   // いつも最後（空なら下の仕上げで出さない）
                break;
            }
            default:
                for (String[] s : stateGroups()) gs.add(new Group(s[0], s[1], null));
                for (Row r : rest) gs.get(r.section).rows.add(r);
        }
        boolean keep = v.group == STATE && v.sort == RECENT;   // entries の並びのまま（触っている間は動かさない）
        for (Group g : gs) {
            if (g.rows.isEmpty() && !g.keepEmpty) continue;
            if (!keep) sortRows(g.rows, v.sort, metas);
            out.add(g);
        }
        return out;
    }

    /** 描き直しの印（群の鍵・並び）。 */
    public static String signature(List<Group> gs) {
        StringBuilder b = new StringBuilder();
        for (Group g : gs) {
            b.append('#').append(g.key).append(':').append(g.rows.size());
            if (g.projId != null) b.append('~').append(g.name);   // プロジェクトの名前が替わったら描き直す
            for (Row r : g.rows) b.append('|').append(r.item.lid);
        }
        return b.toString();
    }
}
