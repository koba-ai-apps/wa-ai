package io.github.kobaaiapps.waai.core;

import java.util.List;
import java.util.Set;

/**
 * 会話・一覧の画面の下のステータスバー（1 行）に出す物の決め方（Android に依らない）。
 * 手本は PC 版の ui/status.rs＝左に「つながりの印と PC の名前」・中に使用量・右に「要対応 N」。
 * <ul>
 * <li>使用量は、サーバーが送ってきた時（{@link Model.Usage} に枠が入っている時）だけ。来ていなければ null＝バーに出さない（作り話の値を出さない）。</li>
 * <li>要対応は、返事の要る会話（{@link Conv#asking}）の数＝一覧の「要対応」の区分と同じ数え方。今読んでいる会話は
 *     流れの下に問いが出ている＝数えない（以前の要返事の丸と同じ決め）。</li>
 * </ul>
 */
public final class StatusLine {
    private StatusLine() {
    }

    /** つながりの様子（印の色の元）。 */
    public enum Link { UP, SEEK, DOWN }

    /** 道が上がっている＝UP・上がっていないが道を探している＝SEEK・道が無い＝DOWN。 */
    public static Link link(boolean up, boolean hasRoute) {
        return up ? Link.UP : hasRoute ? Link.SEEK : Link.DOWN;
    }

    /** 読み上げ・説明の言葉。 */
    public static String linkWord(Link l) {
        return l == Link.UP ? Words.CONNECTED() : l == Link.SEEK ? Words.RECONNECTING() : Words.CANT_CONNECT();   // 共通の言葉の表（PC 版と同じ）
    }

    /** 要対応の数（今読んでいる会話 exceptLid は数えない・null なら全部）。 */
    public static int urgent(List<Conv.Item> items, Set<Long> need, String exceptLid) {
        int n = 0;
        if (items == null) return 0;
        for (Conv.Item it : items) {
            if (exceptLid != null && exceptLid.equals(it.lid)) continue;
            if (Conv.asking(it, need)) n++;
        }
        return n;
    }

    /** 「要対応 3」（100 以上は 99+）。 */
    public static String urgentText(int n) {
        return Msg.t("status.urgent", "urgent", n > 99 ? "99+" : String.valueOf(Math.max(0, n)));
    }

    /** 使用量の枠を読む担当の番号（0＝Claude・1＝Codex・2＝Gemini）。一覧の間・知らない担当は Claude。 */
    public static int serviceOf(String src) {
        return "codex".equals(src) ? 1 : "gemini".equals(src) || "antigravity".equals(src) ? 2 : 0;
    }

    /** 担当を決められない（ローカルの会話・知らない担当・会話がまだ見つからない）＝使用量は出さない。 */
    public static final int NO_SERVICE = -1;

    /**
     * 下のバーの使用量をどの担当のにするか。
     * 一覧＝Claude（今まで通り）・新しい会話の画面＝選んだ種類の担当・会話を開いている間＝その会話の担当。決められない時は {@link #NO_SERVICE}
     * （別の担当の数を出さない）。src＝会話の担当（claude・codex・gemini・antigravity）・known＝その会話が一覧に見つかったか。
     */
    public static int usageService(boolean listing, String newKind, boolean known, String src) {
        if (listing) return 0;
        if (newKind != null) {
            String g = tableGroup(newKind);   // サーバーの表の使用量の群が先
            if (g != null) return groupService(g);
            switch (newKind) {
                case "ccli": case "claude": return 0;
                case "xcli": case "codex": return 1;
                case "gcli": case "gemini": return 2;
                default: return NO_SERVICE;
            }
        }
        if (!known) return NO_SERVICE;
        if (src == null || src.isEmpty()) return 0;
        String g = tableGroup(src);
        if (g != null) return groupService(g);
        if ("claude".equals(src)) return 0;
        if ("codex".equals(src)) return 1;
        if ("gemini".equals(src) || "antigravity".equals(src)) return 2;
        return NO_SERVICE;
    }

    /**
     * 使用量の群の語 → 使用量の枠を読む担当の番号（0＝Claude・1＝Codex・2＝Gemini）。
     * 群の語 → 位置の表は端末が持つ（サーバーは番号を言わない）。acp（新しい ACP の種類）と - は枠が無い＝{@link #NO_SERVICE}。
     */
    public static int groupService(String group) {
        if ("claude".equals(group)) return 0;
        if ("codex".equals(group)) return 1;
        if ("agy".equals(group)) return 2;
        return NO_SERVICE;
    }

    /** 種類（ccli 等）か担当（claude・codex・gemini・antigravity）の、表の使用量の群。表が無い・鍵が無い時は null（＝今の決め打ち）。 */
    private static String tableGroup(String kindOrSrc) {
        String g = Caps.usg(kindOrSrc);
        if (g != null) return g;
        String kind = Conv.kindForSrc(kindOrSrc);
        return kind == null ? null : Caps.usg(kind);
    }

    /** 下のバーの使用量の決め。service＝{@link #NO_SERVICE} なら何も出さない・dash＝その担当の数が来ていない（「Codex —」と出す）。 */
    public static final class Bar {
        public final int service;
        public final String name;
        public final List<Part> parts;
        public final boolean dash;

        Bar(int service, String name, List<Part> parts, boolean dash) {
            this.service = service;
            this.name = name;
            this.parts = parts;
            this.dash = dash;
        }
    }

    /**
     * 下のバーの使用量。ok＝サーバーが使用量を言える・u＝今の控え（来ていなければ null）。その担当の枠が来ていない時は、
     * 会話を開いている間だけ「名前 —」（dash）＝別の担当の数は出さない・一覧は今まで通り何も出さない。
     */
    public static Bar usageBar(boolean listing, String newKind, boolean known, String src, boolean ok, Model.Usage u) {
        int s = usageService(listing, newKind, known, src);
        if (s == NO_SERVICE) return new Bar(NO_SERVICE, "", new java.util.ArrayList<Part>(), false);
        List<Part> parts = ok ? usageParts(u, s) : new java.util.ArrayList<Part>();
        return new Bar(s, serviceName(s), parts, parts.isEmpty() && !listing);
    }

    // ---- 一覧の間は、使用量の来ている
    //   AI（Claude・Codex・Gemini＝Antigravity）を順番に替えて出す（CYCLE_MS ごと・タップでも次へ）。来ていない AI は飛ばす。会話を開いている間は今まで通り。

    /** 一覧の間に 1 つの AI の使用量を出しておく間（ミリ秒）。 */
    public static final long CYCLE_MS = 5000;

    /** 使用量の来ている AI の番号（0＝Claude・1＝Codex・2＝Gemini の順・枠の無い AI は飛ばす）。ok が偽・u が無ければ空。 */
    public static List<Integer> usageServices(boolean ok, Model.Usage u) {
        List<Integer> out = new java.util.ArrayList<>();
        if (!ok || u == null) return out;
        for (int s = 0; s < Model.USAGE_SERVICES.size(); s++) if (!usageParts(u, s).isEmpty()) out.add(s);
        return out;
    }

    /** 並び avail の中で cur の次（最後の次は最初・cur が並びに無ければ cur より大きい最初＝無ければ最初）。avail が空なら {@link #NO_SERVICE}。 */
    public static int nextService(List<Integer> avail, int cur) {
        if (avail == null || avail.isEmpty()) return NO_SERVICE;
        for (int s : avail) if (s > cur) return s;
        return avail.get(0);
    }

    /** 一覧の間の使用量を順番に替える覚え（主のスレッドだけで触る）。 */
    public static final class Cycle {
        private int cur = NO_SERVICE;
        private long at;

        /** 今出す AI（毎秒の描きで呼ぶ）。今の AI が来なくなった・{@link #CYCLE_MS} たった時は次へ。avail が空なら {@link #NO_SERVICE}。 */
        public int pick(List<Integer> avail, long now) {
            return pick(avail, now, true);
        }

        /** auto が偽（端末が「動きを減らす」）の時は、時間では替えない（タップだけ）。 */
        public int pick(List<Integer> avail, long now, boolean auto) {
            if (avail == null || avail.isEmpty()) return cur = NO_SERVICE;
            if (!avail.contains(cur) || auto && now - at >= CYCLE_MS) {
                cur = nextService(avail, cur);
                at = now;
            }
            return cur;
        }

        /** 見ている会話が替わった＝次は最初の番から。 */
        public void reset() {
            cur = NO_SERVICE;
        }

        /** タップ＝すぐ次へ（そこから {@link #CYCLE_MS} 出しておく）。 */
        public int tap(List<Integer> avail, long now) {
            cur = nextService(avail, cur);
            at = now;
            return cur;
        }
    }

    /** 一覧の間の下のバー（service＝{@link Cycle} が選んだ AI・{@link #NO_SERVICE} なら何も出さない・「—」は出さない）。 */
    public static Bar listBar(int service, boolean ok, Model.Usage u) {
        if (service == NO_SERVICE) return new Bar(NO_SERVICE, "", new java.util.ArrayList<Part>(), false);
        return new Bar(service, serviceName(service), ok ? usageParts(u, service) : new java.util.ArrayList<Part>(), false);
    }

    /** 割合の段（0＝ふつう・1＝70% 以上・2＝90% 以上＝PC 版の level_color と同じ）。 */
    public static int level(double pct) {
        return pct >= 90 ? 2 : pct >= 70 ? 1 : 0;
    }

    /** バーに出す使用量の 1 つ分（字と、使った割合の段）。 */
    public static final class Part {
        public final String name;   // 「5時間」「週」（モデル名つきの週の枠は「Fable」だけ）
        public final String full;   // 読み上げの名前（期間つき＝「週 Fable」「Fable（週）」・ほかは name と同じ）
        public final String pct;    // 「42%」
        public final int level;
        /** Antigravity だけ＝Gemini の枠（0）か、Claude/GPT など外の枠（1・「C/G」を頭に付けて見分ける）。Claude・Codex は 0。 */
        public final int group;
        /** 割合の数（pct の字から・数にならなければ 0）＝字の裏のバーの幅（{@link UsageBar}）。 */
        public final double value;

        Part(String name, String pct, int level) {
            this(name, pct, level, 0);
        }

        Part(String name, String pct, int level, int group) {
            this(name, pct, level, group, name);
        }

        Part(String name, String pct, int level, int group, String full) {
            this.name = name;
            this.full = full;
            this.pct = pct;
            this.level = level;
            this.group = group;
            double v = 0;
            try {
                v = Double.parseDouble(pct.replace("%", "").trim());
            } catch (RuntimeException e) {
                // 数にならない字は 0＝塗らない
            }
            this.value = v;
        }
    }

    /**
     * 使用量の枠の並び（「5時間 42%」「週 71%」…）。サーバーが割合を送っていない時（来ていない・記録なし）は空＝出さない。
     * 名前は使用量のパネルと同じ言い方（Model.winName）・Codex は頭の「Codex」を外す。
     * Antigravity（service 2）の会話は
     * 3 つ目の群（Gemini）の枠を全部出す＝「Gemini 5時間」「Gemini 週」は「5時間」「週」・「Claude/GPT …」「外部 …」（古いサーバー）は「C/G …」と頭に付ける（group 1）。
     */
    public static List<Part> usageParts(Model.Usage u, int service) {
        List<Part> out = new java.util.ArrayList<>();
        if (u == null) return out;
        Model.Usage g = Model.usageGroup(u, service);
        if (g == null) return out;
        if (service == 2) {
            for (Model.Win w : g.wins) out.add(agyPart(w, g.at > 0));
            return out;
        }
        for (Model.Win w : g.wins) {
            String raw = service == 1 ? Model.codexWinName(w.label) : w.label;
            if (g.at > 0 && raw != null) raw = raw.replaceFirst(Model.ASOF_TAG, "");
            String name = Model.winName(raw);
            name = Model.jaWinEn(name);
            if (name.isEmpty()) name = Msg.t("usage.used");
            String model = Model.weeklyModel(raw);
            out.add(new Part(model != null ? model : name, Model.pct(w.pct) + "%", level(w.pct), 0, name));
        }
        return out;
    }

    /** Antigravity の枠 1 つ → 部品（「Gemini 5時間」→「5時間」・「Claude/GPT 週」「外部 週」→「C/G 週」）。 */
    static Part agyPart(Model.Win w) {
        return agyPart(w, false);
    }

    /** asOfKnown＝読んだ時刻が分かる群（配布サーバーが名前に添える「（1/20 08:52 時点）」の印を外す）。「Antigravity Gemini 5時間」の頭の「Antigravity」は外す。 */
    static Part agyPart(Model.Win w, boolean asOfKnown) {
        String label = w.label == null ? "" : w.label.trim().replaceFirst("^Antigravity\\s+", "");
        if (asOfKnown) label = label.replaceFirst(Model.ASOF_TAG, "");
        int grp = 0;
        String rest = label;
        if (label.startsWith("Claude/GPT")) {
            grp = 1;
            rest = label.substring("Claude/GPT".length());
        } else if (label.startsWith("外部")) {
            grp = 1;
            rest = label.substring("外部".length());
        } else if (label.startsWith("External")) {
            grp = 1;
            rest = label.substring("External".length());
        } else if (label.startsWith("Gemini")) {
            rest = label.substring("Gemini".length());
        }
        rest = rest.replaceFirst("^[\\s・:：]+", "");
        String name = Model.winName(rest);
        if (name.isEmpty()) name = Msg.t("usage.used");
        return new Part(grp == 1 ? "C/G " + name : name, Model.pct(w.pct) + "%", level(w.pct), grp);
    }

    private static final java.util.regex.Pattern COMPACT_HOUR = java.util.regex.Pattern.compile("(?i)(\\d{1,3})(?:\\s*時間|-hour\\b)");
    private static final java.util.regex.Pattern COMPACT_DAY = java.util.regex.Pattern.compile("(?i)(\\d{1,3})(?:\\s*日間?|-day\\b)");
    private static final java.util.regex.Pattern COMPACT_WEEK = java.util.regex.Pattern.compile("(?i)\\bWeekly\\b");
    private static final java.util.regex.Pattern COMPACT_DAILY = java.util.regex.Pattern.compile("(?i)\\bDaily\\b");
    private static final java.util.regex.Pattern COMPACT_MONTHLY = java.util.regex.Pattern.compile("(?i)\\bMonthly\\b");
    private static final java.util.regex.Pattern COMPACT_EXT = java.util.regex.Pattern.compile("(?i)\\bExternal\\b");

    /** 狭い画面用の短い言い方（「5時間」「5-hour」→「5h」・「Weekly」→「Wk」・「N日」「N-day」→「Nd」）。全 AI で使う。 */
    public static String compactName(String name) {
        if (name == null) return "";
        String s = COMPACT_HOUR.matcher(name).replaceAll("$1h");
        s = COMPACT_DAY.matcher(s).replaceAll("$1d");
        s = COMPACT_WEEK.matcher(s).replaceAll("Wk");
        s = COMPACT_DAILY.matcher(s).replaceAll("1d");
        s = COMPACT_MONTHLY.matcher(s).replaceAll("Mo");
        s = COMPACT_EXT.matcher(s).replaceAll("Ext");
        return s;
    }

    /** その枠の並びが、下のバーの使用量の所に（一番詰めた形で）入るか。 */
    public interface Fits {
        boolean fits(List<Part> parts);
    }

    /**
     * 使用量の枠を「番」に分ける（どの枠も落とさない）。全部入れば 1 つの番。入らなければ群（Antigravity の Gemini と Claude/GPT）ごとに分け、
     * それでも入らない群は入る分ずつに切る。first＝先に出す群（1＝Claude/GPT）。1 枠も入らない時もその枠だけの番にする（出し方は呼ぶ側が短くする）。
     */
    public static List<List<Part>> turns(List<Part> parts, int first, Fits fits) {
        List<List<Part>> out = new java.util.ArrayList<>();
        if (parts == null || parts.isEmpty()) return out;
        if (fits.fits(parts)) {
            out.add(parts);
            return out;
        }
        for (int g : first == 1 ? new int[]{1, 0} : new int[]{0, 1}) {
            List<Part> cur = new java.util.ArrayList<>();
            for (Part p : parts) {
                if (p.group != g) continue;
                List<Part> more = new java.util.ArrayList<>(cur);
                more.add(p);
                if (!cur.isEmpty() && !fits.fits(more)) {
                    out.add(cur);
                    more = new java.util.ArrayList<>();
                    more.add(p);
                }
                cur = more;
            }
            if (!cur.isEmpty()) out.add(cur);
        }
        return out;
    }

    /** 順番に替える番号（担当と、その担当の何番目の番か）。担当の順・番の順に大きくなる（{@link Cycle} の並び）。 */
    public static int turnKey(int service, int turn) {
        return service * 16 + turn;
    }

    /** Antigravity の会話のモデルが Claude／GPT の系なら 1（その群を先に出す）・Gemini や分からなければ 0。 */
    public static int firstGroup(String model) {
        String m = model == null ? "" : model.toLowerCase(java.util.Locale.ROOT);
        return m.contains("claude") || m.contains("gpt") || m.contains("opus") || m.contains("sonnet") || m.contains("haiku") ? 1 : 0;
    }

    /** ステータスバーの使用量の候補 1 段の決め（StatusBar と試験が同じ決めを使う）。 */
    public static final class Plan {
        public final boolean withName, compact, tight, chips;

        Plan(boolean withName, boolean compact, boolean tight, boolean chips) {
            this.withName = withName;
            this.compact = compact;
            this.tight = tight;
            this.chips = chips;
        }
    }

    /**
     * ステータスバーの使用量の候補の並び（長い順）。英語やレトロ等で幅が狭い時も、マークとバーを落とす前に短い表記（5h・Wk）・
     * 詰めたチップを試し、最後の平文でもマークを先に残す。枠は落とさない（入らない枠は {@link #turns} が次の番へ回す）。
     */
    public static List<Plan> usagePlans(boolean hasMark) {
        List<Plan> out = new java.util.ArrayList<>();
        out.add(new Plan(true, false, false, true));
        if (hasMark) out.add(new Plan(true, false, true, true));
        out.add(new Plan(true, true, true, true));
        out.add(new Plan(false, true, true, true));
        if (hasMark) out.add(new Plan(true, true, false, false));
        out.add(new Plan(false, true, false, false));
        return out;
    }

    /** 担当の名前（バーの使用量の頭に付ける）。 */
    public static String serviceName(int service) {
        return Model.USAGE_SERVICES.get(Math.max(0, Math.min(service, Model.USAGE_SERVICES.size() - 1)));
    }

    /**
     * 使用量の字をどの長さで出すか（幅が足りるかで決める）。0＝担当の名前つきの長い字・1＝名前を外した短い字・2＝出さない。
     * 切れた数字（「Claude 5…」）は見せない＝「切れるなら名前を外す→それでも入らなければ出さない」（字 150%・縦 360dp の以前の写真の直し）。
     * 幅が分からない（0 以下）時は長い字。
     */
    public static int usageTier(float fullW, float shortW, float availW) {
        return usageFit(new float[]{fullW, shortW}, availW);
    }

    /** 候補の字（長い順）のうち、幅に入る最初の番号。どれも入らなければ候補の数（＝出さない）。幅が分からない（0 以下）時は 0（長い字）。 */
    public static int usageFit(float[] widths, float availW) {
        if (availW <= 0) return 0;
        for (int i = 0; i < widths.length; i++) if (widths[i] <= availW) return i;
        return widths.length;
    }
}
