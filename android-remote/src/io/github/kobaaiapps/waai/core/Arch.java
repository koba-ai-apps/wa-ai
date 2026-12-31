package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.regex.Pattern;

/**
 * 会話を Wa-Ai の一覧から外して後で戻せる「アーカイブ」の元（Android に依らない・試験あり）。
 * 計画の正は{@code }（0.5 章が最優先）・行の形の正は {@code pc-remote/README.md} の「会話のアーカイブ」。
 * <ul>
 * <li>サーバー → スマホ（署名つき・{@code arch 1} を言った接続だけ）: {@code archs begin <版>}・{@code ar <lid> <元のプロジェクト名b64|-> <at> <会話の名前b64|->}・{@code archs end <版>}（全部）／
 *     変わった時は差の行の最後に版を付ける＝{@code ar … <版>}・{@code arx <lid> <版>}。版は archived.json の版（プロジェクトの版とは別）。</li>
 * <li>スマホ → サーバー: {@code arch 1}・{@code proj <n> arch|unarch <lid>}・{@code proj <n> unarchp <名前b64|->}・{@code proj <n> delall <id> <版>}（組み立ては {@link Proj.Cmds}・
 *     訳は {@code projd <n> <語>}＝ok・gone・limit・bad・stale）。</li>
 * <li>隠すのはスマホ（一覧・タブ・要対応の数・返事待ちのバッジ・オフラインの件数から外す＝{@link Offline#filter}）。種類（Claude・Codex・Antigravity・ACP・裏・CLI・Orca）ごとの分岐は無い。</li>
 * </ul>
 */
public final class Arch {
    private Arch() {
    }

    /** サーバーの caps の語・スマホが接続ごとに 1 回言う語（言い直すと全部を送り直す）。 */
    public static final String CAP = "arch", CMD_ON = "arch 1";
    /** アーカイブの数の上限（サーバーと同じ）・名前の字数（コードポイント）。 */
    public static final int MAX = 5000, TITLE_MAX = 40;

    private static final Pattern VER = Pattern.compile("\\d{1,15}");
    private static final Pattern AT = Pattern.compile("\\d{1,15}");

    // ---- 言葉（一般の用語）

    public static String GROUP_NAME() {
        return Msg.t("arch.group");
    }
    public static String SHOW() {
        return Msg.t("arch.show");
    }
    public static String SHOW_NOTE() {
        return Msg.t("arch.show_note");
    }
    public static String DO() {
        return Msg.t("arch.archive");
    }
    public static String UNDO() {
        return Msg.t("arch.restore");
    }
    public static String RESTORE_ALL() {
        return Msg.t("arch.restore_all");
    }
    public static String DEL_ONLY() {
        return Msg.t("arch.del_only");
    }
    public static String DEL_ONLY_NOTE() {
        return Msg.t("arch.del_only_note");
    }
    public static String DEL_ALL() {
        return Msg.t("arch.del_all");
    }
    public static String DEL_ALL_OK() {
        return Msg.t("arch.del_all_ok");
    }
    public static String CLOSED_CONV() {
        return Msg.t("arch.closed");
    }
    public static String WHY_OLD() {
        return Proj.OLD_SERVER();
    }
    public static String WHY_CAN() {
        return Msg.t("arch.why_can");
    }
    public static String STALE_REASK() {
        return Msg.t("arch.stale");
    }
    public static String NOT_READY() {
        return Msg.t("arch.not_ready");
    }

    /** 「プロジェクトを削除して会話をアーカイブ」の確かめの文（件数つき）。 */
    public static String delAllMessage(String projName, int n) {
        return Msg.n("arch.del_msg", n, "name", projName);
    }

    // ---- 行（サーバー → スマホ）

    /** サーバーの 1 行（形の正しい物だけ）。 */
    public static final class Ev {
        public static final int BEGIN = 0, END = 1, AR = 2, ARX = 3;
        public final int kind;
        /** 版（版のない行は -1）。 */
        public final long ver;
        public final String lid;
        /** ar＝元のプロジェクト名（無ければ null）・会話の名前（無ければ null）・アーカイブした時刻 ms。 */
        public final String proj, title;
        public final long at;

        Ev(int kind, long ver, String lid, String proj, long at, String title) {
            this.kind = kind;
            this.ver = ver;
            this.lid = lid;
            this.proj = proj;
            this.at = at;
            this.title = title;
        }
    }

    /** この行はアーカイブの行か（頭だけ）。 */
    public static boolean isLine(String l) {
        return l != null && (l.startsWith("archs ") || l.startsWith("ar ") || l.startsWith("arx "));
    }

    /** 署名を外した 1 行 → 行。形の外・範囲外は null。 */
    public static Ev parse(String body) {
        String[] p = body == null ? new String[0] : body.split(" ", -1);
        if (p.length < 2) return null;
        try {
            switch (p[0]) {
                case "archs":
                    if (p.length == 3 && (p[1].equals("begin") || p[1].equals("end")) && VER.matcher(p[2]).matches()) {
                        return new Ev(p[1].equals("begin") ? Ev.BEGIN : Ev.END, Long.parseLong(p[2]), null, null, 0, null);
                    }
                    return null;
                case "ar": {
                    if ((p.length != 5 && p.length != 6) || !Conv.isLid(p[1]) || !AT.matcher(p[3]).matches()) return null;
                    long ver = -1;
                    if (p.length == 6) {
                        if (!VER.matcher(p[5]).matches()) return null;
                        ver = Long.parseLong(p[5]);
                    }
                    String proj = name(p[2], Proj.NAME_MAX);
                    String title = name(p[4], TITLE_MAX);
                    return new Ev(Ev.AR, ver, p[1], proj, Long.parseLong(p[3]), title);
                }
                case "arx": {
                    if (p.length != 2 && p.length != 3 || !Conv.isLid(p[1])) return null;
                    long ver = -1;
                    if (p.length == 3) {
                        if (!VER.matcher(p[2]).matches()) return null;
                        ver = Long.parseLong(p[2]);
                    }
                    return new Ev(Ev.ARX, ver, p[1], null, 0, null);
                }
                default:
                    return null;
            }
        } catch (IllegalArgumentException e) {
            return null;
        }
    }

    /** 名前の欄（- は無し・掃除して空になる物も無し・形の違う物は例外）。サーバーが確かめた名前＝字の判断の違いで落とさない。 */
    private static String name(String f, int max) {
        if (f.equals("-")) return null;
        String t = Conv.text(f);
        if (t == null) throw new IllegalArgumentException();
        t = ListGroup.clean(t, max);
        return t.isEmpty() ? null : t;
    }

    // ---- 命令の訳

    /** 命令の動詞（Proj.Cmds が使う）。 */
    public static boolean isVerb(String verb) {
        return "arch".equals(verb) || "unarch".equals(verb) || "unarchp".equals(verb) || "delall".equals(verb);
    }

    /** 訳の語 → 画面の短い言葉（成功も短く知らせる＝一覧から消える・アーカイブを表示が切れていると行き先が見えないため）。 */
    public static String wordText(String word, String verb) {
        boolean all = "delall".equals(verb);
        if (word == null) return Msg.t("arch.w_bad");
        switch (word) {
            case "ok":
                switch (verb == null ? "" : verb) {
                    case "arch":
                        return Msg.t("arch.w_ok_arch");
                    case "unarch":
                        return Msg.t("arch.w_ok_unarch");
                    case "unarchp":
                        return Msg.t("arch.w_ok_unarchp");
                    default:
                        return Msg.t("arch.w_ok_delall");
                }
            case "gone":
                return Msg.t(all ? "arch.w_gone_proj" : "arch.w_gone_chat");
            case "limit":
                return Msg.t("arch.w_limit", "n", String.valueOf(MAX));
            case "stale":
                return Msg.t("arch.w_stale");
            default:
                return Msg.t("arch.w_bad");
        }
    }

    // ---- 持ち物

    /** アーカイブした会話 1 本。 */
    public static final class Entry {
        public final String lid;
        /** 元のプロジェクトの名前（無ければ null）。 */
        public final String proj;
        public final long at;
        /** サーバーが言った会話の名前（カードが無い会話は null）。 */
        public final String title;

        Entry(String lid, String proj, long at, String title) {
            this.lid = lid;
            this.proj = proj;
            this.at = at;
            this.title = title;
        }
    }

    /** 画面が描く間に変わらない写し。can＝サーバーが arch を言っている。 */
    public static final class Snap {
        public static final Snap NONE_YET = new Snap(false, false, Collections.<String, Entry>emptyMap(), Collections.<String>emptySet());

        public final boolean can, ready;
        /** 会話の番号 → アーカイブ（新しくアーカイブした順＝at の大きい順・同じなら番号順）。 */
        public final Map<String, Entry> items;
        private final Set<String> lids;

        Snap(boolean can, boolean ready, Map<String, Entry> items, Set<String> lids) {
            this.can = can;
            this.ready = ready;
            this.items = items;
            this.lids = lids;
        }

        /** 隠す会話の番号（サーバーが arch を言わない間は空）。 */
        public Set<String> lids() {
            return can ? lids : Collections.<String>emptySet();
        }

        public boolean has(String lid) {
            return can && lid != null && items.containsKey(lid);
        }

        public int size() {
            return can ? items.size() : 0;
        }
    }

    /** {@link State#apply} の結果。 */
    public enum Res {
        /** 変わらない・読み飛ばした。 */
        NONE,
        /** 一覧が変わった（描き直す）。 */
        CHANGED,
        /** 版が飛んだ（{@code arch 1} を言い直して取り直す）。 */
        RESYNC
    }

    /**
     * サーバーが言ったアーカイブ（接続ごと・つなぎ直し・別の PC は {@link #clear}）。
     * 版は {@link Proj.State} と同じ規則: 持っている版 +1 か同じ版なら当てはめ・先へ飛んだら取り直し（RESYNC・取り直しの答えが来るまで版つきの行は読み飛ばす）・古ければ読み飛ばす。
     * 全部（begin〜end）は end で一度に差し替える（途中の物は見せない）。
     */
    public static final class State {
        private long ver = -1;
        private boolean building, getPending;
        private final Map<String, Entry> items = new HashMap<>();
        private Map<String, Entry> bi;
        private int rev;
        private Snap cached;
        private int cachedRev = -1;
        private boolean cachedCan;

        public synchronized Res apply(Ev e) {
            if (e == null) return Res.NONE;
            switch (e.kind) {
                case Ev.BEGIN:
                    building = true;
                    bi = new HashMap<>();
                    return Res.NONE;
                case Ev.END:
                    if (!building) return Res.NONE;
                    items.clear();
                    items.putAll(bi);
                    building = false;
                    getPending = false;
                    bi = null;
                    ver = e.ver;
                    rev++;
                    return Res.CHANGED;
                default:
                    break;
            }
            if (e.ver < 0) {   // 版のない行＝全部の途中の分だけ
                if (building && e.kind == Ev.AR && (bi.size() < MAX || bi.containsKey(e.lid))) bi.put(e.lid, new Entry(e.lid, e.proj, e.at, e.title));
                return Res.NONE;
            }
            if (building || getPending) return Res.NONE;   // 取り直しの答え（全部）が来れば、それが今の全部
            if (ver < 0 || e.ver > ver + 1) {
                getPending = true;
                return Res.RESYNC;
            }
            if (e.ver < ver) return Res.NONE;
            Res r = Res.NONE;
            if (e.kind == Ev.AR) {
                if (items.size() < MAX || items.containsKey(e.lid)) {
                    items.put(e.lid, new Entry(e.lid, e.proj, e.at, e.title));
                    r = Res.CHANGED;
                }
            } else if (items.remove(e.lid) != null) {
                r = Res.CHANGED;
            }
            ver = e.ver;
            if (r == Res.CHANGED) rev++;
            return r;
        }

        /** 全部忘れる（新しい接続・別の PC・つなげない時）。 */
        public synchronized void clear() {
            ver = -1;
            building = false;
            getPending = false;
            bi = null;
            items.clear();
            rev++;
        }

        /** 取り直しを頼めなかった（次の版つきの行でまた RESYNC を返す）。 */
        public synchronized void giveUpGet() {
            getPending = false;
        }

        public synchronized long ver() {
            return ver;
        }

        /** 変わるたびに上がる（一覧の描き直しの印）。 */
        public synchronized int rev() {
            return rev;
        }

        public synchronized boolean ready() {
            return ver >= 0;
        }

        public synchronized int size() {
            return items.size();
        }

        /** 写し（can＝サーバーが arch を言う）。変わらなければ前の写しをそのまま返す。 */
        public synchronized Snap snap(boolean can) {
            if (cached != null && cachedRev == rev && cachedCan == can) return cached;
            List<Entry> l = new ArrayList<>(items.values());
            Collections.sort(l, NEWEST_FIRST);
            Map<String, Entry> m = new LinkedHashMap<>();
            Set<String> lids = new HashSet<>();
            for (Entry en : l) {
                m.put(en.lid, en);
                lids.add(en.lid);
            }
            cached = new Snap(can, ver >= 0, Collections.unmodifiableMap(m), Collections.unmodifiableSet(lids));
            cachedRev = rev;
            cachedCan = can;
            return cached;
        }
    }

    static final Comparator<Entry> NEWEST_FIRST = new Comparator<Entry>() {
        public int compare(Entry a, Entry b) {
            int c = Long.compare(b.at, a.at);
            return c != 0 ? c : a.lid.compareTo(b.lid);
        }
    };

    // ---- 一覧の最後の「アーカイブ」の群

    /** 群の中の 1 行。item＝一覧に出ている会話（無ければ null＝サーバーの名前で出す・開けない）。 */
    public static final class Line {
        public final String lid, title;
        public final Conv.Item item;
        public final long at;

        Line(String lid, String title, Conv.Item item, long at) {
            this.lid = lid;
            this.title = title;
            this.item = item;
            this.at = at;
        }

        /** 押して開ける会話か（一覧に無い会話は開けない）。 */
        public boolean openable() {
            return item != null;
        }
    }

    /** 元のプロジェクトごとの小見出し。name＝元のプロジェクトの名前（無ければ null＝「元のプロジェクト無し」）。 */
    public static final class Sub {
        /** 大文字小文字・前後の空白を区別しない鍵（元のプロジェクトが無ければ {@link Proj#NONE}）。 */
        public final String key;
        public final String name;
        public final List<Line> lines = new ArrayList<>();
        long newest;

        Sub(String key, String name) {
            this.key = key;
            this.name = name;
        }

        /** 小見出しの字（元のプロジェクトが無い会話は「未分類」）。 */
        public String label() {
            return name == null ? Proj.NONE_NAME() : name;
        }
    }

    /** 元のプロジェクト名の鍵（サーバーの「大文字小文字・前後の空白を区別しない」と同じ）。 */
    static String key(String name) {
        return name == null ? Proj.NONE : name.trim().toLowerCase(Locale.ROOT);
    }

    /**
     * アーカイブの群の中身。新しくアーカイブした順（小見出しも、その中の行も）・元のプロジェクト名ごと。
     * items はサーバーの一覧（アーカイブ済みでも一覧に出ていればその会話・無ければサーバーの名前の行）。「オフラインを隠す」は効かせない。
     */
    public static List<Sub> groups(Snap s, List<Conv.Item> items) {
        List<Sub> out = new ArrayList<>();
        if (s == null || !s.can || s.items.isEmpty()) return out;
        Map<String, Conv.Item> byLid = new HashMap<>();
        if (items != null) for (Conv.Item it : items) byLid.put(it.lid, it);
        Map<String, Sub> subs = new LinkedHashMap<>();
        for (Entry en : s.items.values()) {   // 新しい順
            String k = key(en.proj);
            Sub sub = subs.get(k);
            if (sub == null) {
                sub = new Sub(k, en.proj);
                subs.put(k, sub);
                out.add(sub);
            }
            Conv.Item it = byLid.get(en.lid);
            String title = it != null ? ConvTabs.label(it) : en.title != null ? en.title : Msg.t("conv.untitled");
            sub.lines.add(new Line(en.lid, title, it, en.at));
            sub.newest = Math.max(sub.newest, en.at);
        }
        Collections.sort(out, new Comparator<Sub>() {   // 小見出しは、新しくアーカイブした順
            public int compare(Sub a, Sub b) {
                return Long.compare(b.newest, a.newest);
            }
        });
        return out;
    }

    /** アーカイブ済みの会話の数（群の見出しの件数）。 */
    public static int count(List<Sub> subs) {
        int n = 0;
        if (subs != null) for (Sub s : subs) n += s.lines.size();
        return n;
    }
}
