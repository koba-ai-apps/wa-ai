package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;

import io.github.kobaaiapps.waai.core.Caps;
import io.github.kobaaiapps.waai.core.Conv;

/**
 * 新しい会話の画面（Android 依存なし）: プリセット保存形式・★お気に入り・最近順・検索・モデル/エフォート/権限の整合・スキンID・文言。
 * Java 8 互換（build.sh の -source 8 -target 8 に合わせる）。
 */
public final class NewConvLogic {
    private NewConvLogic() {
    }

    // ---- 見た目（スキン・PC版と揃えた3スキン）
    public static final int SKIN_CLASSIC_RETRO = 0;
    public static final int SKIN_FLAT_WARM = 1;
    public static final int SKIN_CLASSIC_WARM = 2;

    // ---- SharedPreferences "ui" の鍵（仕様書どおり newPreset.*）
    public static final String PREF_PRESETS = "newPreset.list";
    public static final String PREF_FAV_DIRS = "newPreset.favDirs";
    public static final String PREF_RECENT_DIRS = "newPreset.recentDirs";
    /** 旧キー（新しい会話の画面だけのスキン）。アプリ全体のスキンは core/SkinTable.PREF（ここの値は引き継ぎにだけ読む）。 */
    public static final String PREF_SKIN = "newPreset.skin";

    public static final int MAX_PRESETS = 24;
    public static final int MAX_RECENT_DIRS = 40;

    public static int normSkin(int id) {
        return id >= 0 && id <= SKIN_CLASSIC_WARM ? id : SKIN_CLASSIC_RETRO;
    }

    public static int nextSkin(int id) {
        return (normSkin(id) + 1) % 3;
    }

    public static String skinLabel(int id) {
        switch (normSkin(id)) {
            case SKIN_FLAT_WARM: return Msg.t("skin.flat_warm");
            case SKIN_CLASSIC_WARM: return Msg.t("skin.classic_warm");
            default: return Msg.t("skin.classic_retro");
        }
    }

    /** プリセット1件。 */
    public static final class Preset {
        public final String id;
        public final String name;
        public final String kind;
        public final String dir;
        public final String model;
        public final String effort;
        public final String perm;

        public Preset(String id, String name, String kind, String dir, String model, String effort, String perm) {
            this.id = id == null ? "" : id;
            this.name = name == null ? "" : name;
            this.kind = kind == null ? "" : kind;
            this.dir = dir == null ? "" : dir;
            this.model = model == null || model.isEmpty() ? null : model;
            this.effort = effort == null || effort.isEmpty() ? null : effort;
            this.perm = "plan".equals(perm) || "auto".equals(perm) ? perm : "ask";   // 自動もプリセットに保存する（知らない型は ask）。使う時にその AI・その時の表に auto が無ければ毎回聞くへ落とす（presetPermNote）
        }
    }

    private static String esc(String s) {
        if (s == null) return "";
        return s.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n").replace("\r", "");
    }

    private static String unesc(String s) {
        if (s == null || s.isEmpty()) return "";
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c == '\\' && i + 1 < s.length()) {
                char n = s.charAt(++i);
                if (n == 't') b.append('\t');
                else if (n == 'n') b.append('\n');
                else b.append(n);
            } else {
                b.append(c);
            }
        }
        return b.toString();
    }

    public static String encodePresets(List<Preset> list) {
        if (list == null || list.isEmpty()) return "";
        StringBuilder sb = new StringBuilder();
        int n = 0;
        for (Preset p : list) {
            if (p == null || p.name.trim().isEmpty() || p.kind.isEmpty()) continue;
            if (n++ >= MAX_PRESETS) break;
            if (sb.length() > 0) sb.append('\n');
            sb.append(esc(p.id)).append('\t')
                    .append(esc(p.name.trim())).append('\t')
                    .append(esc(p.kind)).append('\t')
                    .append(esc(p.dir)).append('\t')
                    .append(esc(p.model)).append('\t')
                    .append(esc(p.effort)).append('\t')
                    .append(esc(p.perm));
        }
        return sb.toString();
    }

    public static List<Preset> decodePresets(String raw) {
        List<Preset> out = new ArrayList<>();
        if (raw == null || raw.isEmpty()) return out;
        String[] lines = raw.split("\n", -1);
        for (String line : lines) {
            if (line.isEmpty()) continue;
            String[] f = line.split("\t", -1);
            if (f.length != 7) continue;
            String id = unesc(f[0]);
            String name = unesc(f[1]).trim();
            String kind = unesc(f[2]);
            String dir = unesc(f[3]);
            String model = unesc(f[4]);
            String effort = unesc(f[5]);
            String perm = unesc(f[6]);
            if (name.isEmpty() || kind.isEmpty()) continue;
            if (!model.isEmpty() && !Conv.optValueOk(model)) model = "";
            if (!effort.isEmpty() && !Conv.optValueOk(effort)) effort = "";
            if (!Conv.optPermOk(perm)) perm = "ask";
            if (id.isEmpty()) id = "p_" + (out.size() + 1);
            out.add(new Preset(id, name, kind, dir, model, effort, perm));
            if (out.size() >= MAX_PRESETS) break;
        }
        return out;
    }

    public static String encodeStrList(List<String> list) {
        if (list == null || list.isEmpty()) return "";
        StringBuilder sb = new StringBuilder();
        for (String s : list) {
            if (s == null || s.isEmpty()) continue;
            if (sb.length() > 0) sb.append('\n');
            sb.append(esc(s));
        }
        return sb.toString();
    }

    public static List<String> decodeStrList(String raw) {
        List<String> out = new ArrayList<>();
        if (raw == null || raw.isEmpty()) return out;
        Set<String> seen = new LinkedHashSet<>();
        for (String line : raw.split("\n", -1)) {
            if (line.isEmpty()) continue;
            String val = unesc(line);
            if (!val.isEmpty() && seen.add(val)) out.add(val);
        }
        return out;
    }

    public static List<String> bumpRecent(List<String> cur, String path) {
        List<String> out = new ArrayList<>();
        if (path != null && !path.isEmpty()) out.add(path);
        if (cur != null) {
            for (String s : cur) {
                if (s != null && !s.isEmpty() && !s.equals(path)) {
                    out.add(s);
                    if (out.size() >= MAX_RECENT_DIRS) break;
                }
            }
        }
        return out;
    }

    /** 作業フォルダ候補1行。 */
    public static final class DirEntry {
        public final String label;
        public final String path;
        public final boolean favorite;

        public DirEntry(String label, String path, boolean favorite) {
            this.label = label;
            this.path = path;
            this.favorite = favorite;
        }
    }

    /**
     * サーバーが送る cli dirs の中だけから絞り込み、★お気に入り → 最近使った順 → 元の順 で並べる。
     */
    public static List<DirEntry> filterAndSortDirs(List<String[]> rawDirs, Set<String> favs, List<String> recentOrder, String query) {
        List<DirEntry> out = new ArrayList<>();
        if (rawDirs == null || rawDirs.isEmpty()) return out;
        final Map<String, Integer> recentRank = new HashMap<>();
        if (recentOrder != null) {
            for (int i = 0; i < recentOrder.size(); i++) {
                String p = recentOrder.get(i);
                if (!recentRank.containsKey(p)) recentRank.put(p, i);
            }
        }
        final Map<String, Integer> origIndex = new HashMap<>();
        String q = query == null ? "" : query.trim().toLowerCase(Locale.ROOT);
        for (int i = 0; i < rawDirs.size(); i++) {
            String[] row = rawDirs.get(i);
            if (row == null || row.length < 2 || row[0] == null || row[1] == null) continue;
            String label = row[0];
            String path = row[1];
            if (!q.isEmpty()) {
                boolean hit = label.toLowerCase(Locale.ROOT).contains(q) || path.toLowerCase(Locale.ROOT).contains(q);
                if (!hit) continue;
            }
            origIndex.put(path, i);
            boolean fav = favs != null && favs.contains(path);
            out.add(new DirEntry(label, path, fav));
        }
        Collections.sort(out, new Comparator<DirEntry>() {
            public int compare(DirEntry a, DirEntry b) {
                if (a.favorite != b.favorite) return a.favorite ? -1 : 1;
                Integer ra = recentRank.get(a.path);
                Integer rb = recentRank.get(b.path);
                if (ra != null && rb != null) return Integer.compare(ra, rb);
                if (ra != null) return -1;
                if (rb != null) return 1;
                Integer ia = origIndex.get(a.path);
                Integer ib = origIndex.get(b.path);
                return Integer.compare(ia == null ? 0 : ia, ib == null ? 0 : ib);
            }
        });
        return out;
    }

    /** 今の表に対して正規化されたモデル・エフォート・権限（null＝既定）。 */
    public static final class ResolvedOpts {
        public final String model;
        public final String effort;
        public final String perm;

        public ResolvedOpts(String model, String effort, String perm) {
            this.model = model;
            this.effort = effort;
            this.perm = perm;
        }
    }

    /**
     * 選んだモデル・エフォート・権限をサーバーの表（cli opts）に照らして安全な値へ揃える。
     * - モデルを替えた時に前のモデルのエフォートが無効なら null（既定）へ戻す。
     * - 権限はサーバーの表（perms）にある ask・auto・plan だけ（auto は表に来た AI だけ＝表が無い間・auto の無い表では ask へ落とす。
     *   聞かずに走る型〈編集を許す・全部許す〉は表に来ても出さない）。既定はいつも ask。
     */
    public static ResolvedOpts resolveOpts(Conv.CliOpts opts, String wantModel, String wantEffort, String wantPerm) {
        String perm = resolvePerm(opts, wantPerm);
        if (opts == null || opts.models.isEmpty()) {
            return new ResolvedOpts(null, null, perm);
        }
        String model = null;
        if (wantModel != null && opts.model(wantModel) != null) {
            model = wantModel;
        }
        String effort = null;
        if (wantEffort != null && opts.effortsFor(model).contains(wantEffort)) {
            effort = wantEffort;
        }
        return new ResolvedOpts(model, effort, perm);
    }

    /**
     * プリセットの権限が「自動」なのに、使う時の表（種類・その時の PC の perms）に auto が無くて
     * 「毎回聞く」へ落ちた時の短い知らせ（落ちていなければ null）。
     */
    public static String presetPermNote(Preset pr, ResolvedOpts ro) {
        if (pr == null || ro == null || !"auto".equals(pr.perm) || "auto".equals(ro.perm)) return null;
        return Msg.t("ns.preset_auto_off");
    }

    /** 権限の選びの下の一言: 表が来ていて perms に auto が無い種類（Cursor・OpenCode 等）は「この AI には自動がありません」（表が来る前は出さない）。 */
    public static String noAutoNote(Conv.CliOpts opts) {
        return opts != null && !opts.perms.contains("auto") ? Msg.t("ns.no_auto") : null;
    }

    private static String resolvePerm(Conv.CliOpts opts, String wantPerm) {
        List<String> allowed = allowedPerms(opts);
        if (wantPerm != null && allowed.contains(wantPerm)) return wantPerm;
        if (allowed.contains("ask")) return "ask";
        return allowed.get(0);
    }

    /** 表の中の許可された権限（サーバーの表にあり、スマホが知っている ask・auto・plan・この並び）。無ければ ask だけ。 */
    public static List<String> allowedPerms(Conv.CliOpts opts) {
        List<String> out = new ArrayList<>();
        if (opts != null) {
            for (String want : PERM_ORDER) if (opts.perms.contains(want) && Conv.optPermOk(want)) out.add(want);
        }
        if (out.isEmpty()) out.add("ask");
        return out;
    }

    private static final String[] PERM_ORDER = io.github.kobaaiapps.waai.core.Model.PERMS;   // 会話のパネルと同じ並び

    public static String permLabel(String perm) {
        if ("plan".equals(perm)) return Msg.t("perm.plan");
        if ("auto".equals(perm)) return Msg.t("perm.auto");   // 中身は AI で違う（Codex は AI が判断しない）＝下の一言に任せる
        return Msg.t("perm.ask");
    }

    /**
     * 権限の型を選んだ時の一言（権限欄の下）。サーバーの表の説明が先・
     * 表が無い・その型の説明が無い時は今までの直書き（{@link #legacyNote}＝自動だけ・ask・plan は出さない）。型が知らない語なら null。
     */
    public static String permNote(String perm, String kind) {
        if (!"ask".equals(perm) && !"auto".equals(perm) && !"plan".equals(perm)) return null;
        Caps.Row r = Caps.of(kind);
        String t = r == null ? null : r.permText(perm);
        return t != null ? t : legacyNote(perm, kind);
    }

    /**
     * 「自動」を選んだ時の一言（権限欄の下・AI ごとに事実どおり＝サーバー README 以前の「各 AI の自動の中身」）の直書き（LEGACY）。
     * auto 以外は null（出さない）。知らない AI は頭の一文だけ（中身を言い切らない）。サーバーの表（pd_auto_t）が来れば表が先（{@link #permNote}）。
     */
    public static String legacyNote(String perm, String kind) {
        if (!"auto".equals(perm)) return null;
        if ("ccli".equals(kind)) return Msg.t("perm.auto_claude");
        if ("xcli".equals(kind)) return Msg.t("perm.auto_codex");
        if ("gcli".equals(kind)) return Msg.t("perm.auto_agy");
        return Msg.t("perm.auto_other");
    }

    // ---- Antigravity の新しい会話のオーケストラ（最初の文の頭へ /boost・/swarm を付ける）
    // どの種類に出すか・どの語かはサーバーの表（cap の orch）が先。表が無い・鍵が無い時は今までの決め打ち（Antigravity CLI の boost・swarm）。
    /** LEGACY（表が無い時）: オーケストラを出す種類とその語。 */
    private static final String LEGACY_ORCH_KIND = "gcli";
    private static final List<String> LEGACY_ORCH = Collections.unmodifiableList(java.util.Arrays.asList("boost", "swarm"));

    /** その種類のオーケストラの語（表の orch が先・無ければ gcli だけ boost・swarm・それ以外は空）。 */
    public static List<String> orchWords(String kind) {
        List<String> t = Caps.orch(kind);
        if (t != null) return t;
        return LEGACY_ORCH_KIND.equals(kind) ? LEGACY_ORCH : Collections.<String>emptyList();
    }

    /** オーケストラのボタンの並び（なし＝null が先頭）。 */
    public static List<String> orchOptions(String kind) {
        List<String> out = new ArrayList<>();
        out.add(null);
        out.addAll(orchWords(kind));
        return out;
    }

    /** オーケストラのボタンの字。知っている語（boost・swarm）は今までの字・知らない語は頭を大文字にした語。 */
    public static String orchLabel(String o) {
        if ("boost".equals(o)) return "Boost";
        if ("swarm".equals(o)) return Msg.t("orch.swarm");
        if (o == null || o.isEmpty()) return Msg.t("terms.effort.none");
        return Character.toUpperCase(o.charAt(0)) + o.substring(1);
    }

    /** その種類で使える語ならその語・それ以外（知らない値・その種類に無い語）は なし（null）。kind が null は LEGACY の語（boost・swarm）。 */
    public static String orchNorm(String o, String kind) {
        List<String> words = kind == null ? LEGACY_ORCH : orchWords(kind);
        return o != null && words.contains(o) ? o : null;
    }

    /** 知らない値は なし（null）。LEGACY の語（boost・swarm）だけ。 */
    public static String orchNorm(String o) {
        return orchNorm(o, null);
    }

    /** オーケストラを選んだ時、最初の文の頭へ付ける字（なし＝そのまま）。 */
    public static String withOrch(String orch, String text, String kind) {
        String o = orchNorm(orch, kind);
        return o == null || text == null ? text : "/" + o + " " + text;
    }

    /** LEGACY の語（boost・swarm）で付ける。 */
    public static String withOrch(String orch, String text) {
        return withOrch(orch, text, null);
    }

    /**
     * オーケストラを選んでいるのに最初の文が空（ファイルだけ付けた）＝始めない。文が空だと「/boost 」の後ろが
     * 添付の行（改行）になり、サーバーの照らし（「/boost 」の後ろに中身）が断る。
     */
    public static boolean orchNeedsText(String orch, String text, String kind) {
        return orchNorm(orch, kind) != null && (text == null || text.trim().isEmpty());
    }

    public static boolean orchNeedsText(String orch, String text) {
        return orchNeedsText(orch, text, null);
    }

    /** オーケストラを出す種類か（表の orch が先・無ければ Antigravity CLI だけ）。 */
    public static boolean orchKind(String kind) {
        return !orchWords(kind).isEmpty();
    }

    // ---- 新しい会話の「/」（表の sl の new が先・表が無い・鍵が無い時は今まで通り出す）
    /** 新しい会話の画面でその種類の「/」の一覧を出してよいか。 */
    public static boolean slashNew(String kind) {
        List<String> sl = Caps.sl(kind);
        return sl == null || sl.contains("new");
    }

    public static String errorText(String word, String kind) {
        if ("badopt".equals(word)) return Msg.t("ncl.badopt");
        if ("nodir".equals(word)) return Msg.t("ncl.nodir");
        return Conv.anewNote(word, kind);
    }
}
