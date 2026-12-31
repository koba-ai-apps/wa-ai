package io.github.kobaaiapps.waai.core;

import java.nio.ByteBuffer;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.util.Base64;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.regex.Pattern;

/**
 * AI の種類ごとの表。
 * サーバーは caps に clicap を言い、スマホが接続ごとに「clicap 1」を言うと、「cli kinds」の行の直後に種類ごとに 1 行
 * 「cap <種類> <鍵>=<値> …」を送る（署名つき・名前と色は cli kinds が正本＝ここには持たない）。
 *
 * 文法（サーバーと PC 版と同じ約束）:
 * - 半角空白区切り・鍵と値は最初の「=」・鍵は [a-z][a-z0-9_]{0,15}・リストは「,」。
 * - 値の型＝真偽 0|1／語 [a-z0-9_-]{1,16}／数 0〜9999／文（鍵名が _t で終わる物だけ・b64url パディングなし・UTF-8・戻して 120 字まで）。
 * - 1 行 900 字・32 鍵・64 種類まで。**知らない鍵は捨てる**（PC 版とそろえる・段①）＝持つのは下の KNOWN（段①〜③の鍵）だけ。
 *   型の違う鍵は無し扱い（その鍵だけ）。行ごと捨てるのは種類名が Conv の種類の形に合わない時・上限を超えた時だけ
 *   （「cli kinds」の行ごと捨てる読み方とは違う）。同じ鍵が重なれば、先の、形の正しい物を残す。
 *
 * 持ち方: 知っている鍵の値は形（鍵の形・値の形）だけ確かめて取っておき、型は取り出す時に決める（真偽は bool・数は num…）。
 * 鍵ごとに取り得る語が決まっている物（login・usg・perm・pk・ask）は下で絞る。後の段の鍵は KNOWN へ足す。
 * 表は接続ごと（つなぎ直し・別のサーバーへ替えたら forget）。表が無い・鍵が無い時は null＝呼び手は今までの決め打ち（LEGACY）のまま。
 * login は覚えるだけ・usg は段②で下のバーの使用量の担当に使う・pd_*_t は段③で新しい会話の画面の権限の説明に使う・
 * perm・pk・ask は覚えるだけ（⑤で使う）。
 * 段⑤（種類ごとの決め打ちを表へ）: side（右のサイドバーの項目）・diff（変わったファイル）・plan（計画の承認）・topen（PC のターミナルで開く道）・
 * mdl（モデルの替え方 table|session|none）・sl（「/」を出す場所 new・conv）・cont（続き）・orch（オーケストラの語）・stop・files・q（預かり）。
 * 使う所＝orch は新しい会話のオーケストラ（NewConvLogic）・mdl は会話のモデルの替え方（Model.howOf）・side・diff は右のサイドバーの項目（Side.sections）・
 * sl は新しい会話の「/」（NewConvLogic.slashNew）・stop・files・topen・mdl・sl の conv は会話ごとの can と並べて厳しい方（Conv.Item.can）。
 * plan・cont・q は覚えるだけ（このスマホに計画の承認のカード・続きのボタン・預かりの切り替えの決め打ちは無い）。純粋な関数（Android に頼らない）。
 */
public final class Caps {
    private Caps() {
    }

    /** スマホが接続ごとに 1 回言う語（caps に clicap のサーバーだけ）。 */
    public static final String CMD_ON = "clicap 1";
    public static final int MAX_LINE = 900, MAX_KEYS = 32, MAX_KINDS = 64, TEXT_MAX = 120;

    private static final Pattern KEY = Pattern.compile("[a-z][a-z0-9_]{0,15}");
    private static final Pattern WORD = Pattern.compile("[a-z0-9_-]{1,16}");
    private static final Pattern NUM = Pattern.compile("[0-9]{1,4}");
    private static final Pattern B64 = Pattern.compile("[A-Za-z0-9_-]+");

    // ---- 鍵の名前
    /** ログインの印の担当（claude・codex・gemini・agy・-）。 */
    public static final String LOGIN = "login";
    /** 使用量の群（claude・codex・agy・acp・-）。 */
    public static final String USG = "usg";
    // ---- 鍵の名前
    /** 権限の型（ask・auto・plan の部分集合）・許可の種類の上限・問いの形（choice・text・multi の部分集合か -）。 */
    public static final String PERM = "perm", PK = "pk", ASK = "ask";
    /** 新しい会話の画面の権限の型ごとの説明（b64url・120 字まで）。 */
    public static final String PD_ASK = "pd_ask_t", PD_AUTO = "pd_auto_t", PD_PLAN = "pd_plan_t";
    private static final java.util.Set<String> LOGIN_GROUPS = set("claude", "codex", "gemini", "agy", "-");
    private static final java.util.Set<String> USG_GROUPS = set("claude", "codex", "agy", "acp", "-");
    private static final java.util.Set<String> PERM_WORDS = set("ask", "auto", "plan");
    private static final java.util.Set<String> PK_WORDS = set("allow_once", "allow_session", "allow_always", "reject_once", "reject_always");
    private static final java.util.Set<String> ASK_WORDS = set("choice", "text", "multi");
    // ---- 鍵の名前
    /** 右のサイドバーの項目（ctx・todo・term の部分集合か -）・変わったファイル（0|1）・計画の承認（0|1）。 */
    public static final String SIDE = "side", DIFF = "diff", PLAN = "plan";
    /** PC のターミナルで開く道（attach・resume・fork の部分集合か -）・モデルの替え方（table|session|none）・「/」を出す場所（new・conv の部分集合か -）・続き（resume|none）。 */
    public static final String TOPEN = "topen", MDL = "mdl", SL = "sl", CONT = "cont";
    /** オーケストラの語のリスト（か -）・止める（0|1）・ファイル（0|1）・預かり（srv|own|none）。 */
    public static final String ORCH = "orch", STOP = "stop", FILES = "files", Q = "q";
    private static final java.util.Set<String> SIDE_WORDS = set("ctx", "todo", "term");
    private static final java.util.Set<String> TOPEN_WORDS = set("attach", "resume", "fork");
    private static final java.util.Set<String> MDL_WORDS = set("table", "session", "none");
    private static final java.util.Set<String> SL_WORDS = set("new", "conv");
    private static final java.util.Set<String> CONT_WORDS = set("resume", "none");
    private static final java.util.Set<String> Q_WORDS = set("srv", "own", "none");
    /** オーケストラの語の形（「/」の後ろへそのまま付く＝英数字と _ だけ）。 */
    private static final Pattern ORCH_WORD = Pattern.compile("[a-z0-9_]{1,16}");
    /** 知っている鍵。これ以外の鍵は読んだ時に捨てる（後の段はここへ足す）。 */
    public static final java.util.Set<String> KNOWN = set(LOGIN, USG, PERM, PK, ASK, PD_ASK, PD_AUTO, PD_PLAN,
            SIDE, DIFF, PLAN, TOPEN, MDL, SL, CONT, ORCH, STOP, FILES, Q);

    private static java.util.Set<String> set(String... a) {
        return Collections.unmodifiableSet(new java.util.HashSet<>(java.util.Arrays.asList(a)));
    }

    /** 種類 1 つの表（変わらない）。値は形だけ確かめた物（文の鍵は戻した字）。 */
    public static final class Row {
        public final String kind;
        private final Map<String, String> vals;

        Row(String kind, Map<String, String> vals) {
            this.kind = kind;
            this.vals = Collections.unmodifiableMap(vals);
        }

        /** 持っている鍵の数（知っている鍵で、形が正しかった物だけ）。 */
        public int size() {
            return vals.size();
        }

        public boolean has(String key) {
            return vals.containsKey(key);
        }

        /** 真偽（0|1）。無い・型違いは null。 */
        public Boolean bool(String key) {
            String v = scalar(key);
            return "1".equals(v) ? Boolean.TRUE : "0".equals(v) ? Boolean.FALSE : null;
        }

        /** 語 1 つ。無い・リスト・型違いは null。 */
        public String word(String key) {
            String v = scalar(key);
            return v != null && WORD.matcher(v).matches() ? v : null;
        }

        /** 数（0〜9999）。無い・型違いは null。 */
        public Integer num(String key) {
            String v = scalar(key);
            return v != null && NUM.matcher(v).matches() ? Integer.valueOf(v) : null;
        }

        /** 語のリスト（1 つでもリスト）。無い・文の鍵・型違いは空。 */
        public java.util.List<String> list(String key) {
            String v = isText(key) ? null : vals.get(key);
            if (v == null) return Collections.emptyList();
            java.util.List<String> out = new java.util.ArrayList<>();
            for (String s : v.split(",", -1)) {
                if (!WORD.matcher(s).matches()) return Collections.emptyList();
                out.add(s);
            }
            return out;
        }

        /** 文（鍵名が _t で終わる物だけ）。無い・型違いは null。 */
        public String text(String key) {
            return isText(key) ? vals.get(key) : null;
        }

        /** ログインの印の担当（claude・codex・gemini・agy・-）。無い・知らない語は null（＝今までの決め打ち）。 */
        public String login() {
            String w = word(LOGIN);
            return w != null && LOGIN_GROUPS.contains(w) ? w : null;
        }

        /** 使用量の群（claude・codex・agy・acp・-）。無い・知らない語は null（＝今までの決め打ち）。 */
        public String usg() {
            String w = word(USG);
            return w != null && USG_GROUPS.contains(w) ? w : null;
        }

        /** 権限の型（ask・auto・plan の部分集合）。鍵が無い・型違いは null（＝今までの決め打ち）・知らない語は外す。 */
        public java.util.List<String> perm() {
            return only(PERM, PERM_WORDS);
        }

        /** 許可の種類の上限（allow_once 等の部分集合）。鍵が無い・型違いは null・知らない語は外す。 */
        public java.util.List<String> pk() {
            return only(PK, PK_WORDS);
        }

        /** 問いの形（choice・text・multi の部分集合）。鍵が無い・型違いは null・「-」は空（問いが無い）・知らない語は外す。 */
        public java.util.List<String> ask() {
            if ("-".equals(vals.get(ASK))) return Collections.emptyList();
            return only(ASK, ASK_WORDS);
        }

        /** 権限の型 perm（ask・auto・plan）の説明（pd_*_t）。鍵が無い・知らない型は null。 */
        public String permText(String perm) {
            return "ask".equals(perm) ? text(PD_ASK) : "auto".equals(perm) ? text(PD_AUTO) : "plan".equals(perm) ? text(PD_PLAN) : null;
        }

        /** 右のサイドバーの項目（ctx・todo・term の部分集合）。鍵が無い・型違い・知っている語が無い＝null（今までの決め打ち）・「-」＝空（どれも出さない）。 */
        public java.util.List<String> side() {
            return listOrNone(SIDE, SIDE_WORDS);
        }

        /** 変わったファイル（道具の差分）を出す種類か。無い・型違いは null。 */
        public Boolean diff() {
            return bool(DIFF);
        }

        /** 計画の承認のカードを出す種類か。無い・型違いは null。 */
        public Boolean plan() {
            return bool(PLAN);
        }

        /** PC のターミナルで開く道（attach・resume・fork の部分集合）。鍵が無い・型違い・知っている語が無い＝null・「-」＝空（開けない）。 */
        public java.util.List<String> topen() {
            return listOrNone(TOPEN, TOPEN_WORDS);
        }

        /** モデルの替え方（table＝その種類の cli opts の表・session＝会話の中のモデルの表・none＝替えられない）。無い・知らない語は null。 */
        public String mdl() {
            return pick(MDL, MDL_WORDS);
        }

        /** 「/」の一覧を出す場所（new＝新しい会話の画面・conv＝今の会話）。鍵が無い・型違い・知っている語が無い＝null・「-」＝空（どこにも出さない）。 */
        public java.util.List<String> sl() {
            return listOrNone(SL, SL_WORDS);
        }

        /** 続き（resume＝続きから・none＝無し）。無い・知らない語は null。 */
        public String cont() {
            return pick(CONT, CONT_WORDS);
        }

        /** オーケストラの語（先頭の「/」を除く・[a-z0-9_]{1,16}）。鍵が無い・型違い・使える語が無い＝null（今までの決め打ち）・「-」＝空（出さない）。 */
        public java.util.List<String> orch() {
            if ("-".equals(vals.get(ORCH))) return Collections.emptyList();
            if (!has(ORCH)) return null;
            java.util.List<String> out = new java.util.ArrayList<>();
            for (String w : list(ORCH)) if (ORCH_WORD.matcher(w).matches() && !out.contains(w)) out.add(w);
            return out.isEmpty() ? null : out;
        }

        /** 止めるボタンを出す種類か。無い・型違いは null。 */
        public Boolean stop() {
            return bool(STOP);
        }

        /** 📎（ファイル）を出す種類か。無い・型違いは null。 */
        public Boolean files() {
            return bool(FILES);
        }

        /** 預かり（srv＝サーバー・own＝スマホ・none＝無し）。無い・知らない語は null。 */
        public String q() {
            return pick(Q, Q_WORDS);
        }

        private String pick(String key, java.util.Set<String> allowed) {
            String w = word(key);
            return w != null && allowed.contains(w) ? w : null;
        }

        /** {@link #only} と同じ。ただし「-」だけなら空（明示の「無し」）。 */
        private java.util.List<String> listOrNone(String key, java.util.Set<String> allowed) {
            if ("-".equals(vals.get(key))) return Collections.emptyList();
            return only(key, allowed);
        }

        private java.util.List<String> only(String key, java.util.Set<String> allowed) {
            if (!has(key)) return null;
            java.util.List<String> l = list(key);
            if (l.isEmpty()) return null;
            java.util.List<String> out = new java.util.ArrayList<>();
            for (String w : l) if (allowed.contains(w) && !out.contains(w)) out.add(w);
            return out.isEmpty() ? null : out;   // 知っている語が 1 つも無い＝無し扱い（今までの決め打ち）
        }

        private String scalar(String key) {
            String v = isText(key) ? null : vals.get(key);
            return v == null || v.indexOf(',') >= 0 ? null : v;
        }
    }

    private static boolean isText(String key) {
        return key != null && key.endsWith("_t");
    }

    /**
     * 「cap <種類> <鍵>=<値> …」→ 種類 1 つの表。行ごと捨てる（null）のは、頭が cap でない・種類名が Conv の種類の形でない・
     * 1 行 900 字を超える・鍵が 32 を超える時だけ（知らない鍵も数える）。知らない鍵・形の違う鍵（型違い・空）はその鍵だけ捨てる
     * （重なりは先の、形の正しい物を残す＝先が形の外なら後の形の正しい物を使う）。
     */
    public static Row parse(String line) {
        return parse(line, KNOWN);
    }

    /** 試験用: 知っている鍵を差し替えて読む（型ごとの読み方を、段の鍵に頼らず確かめる）。 */
    public static Row parse(String line, java.util.Set<String> known) {
        if (line == null || line.length() > MAX_LINE) return null;
        String[] p = line.split(" ", -1);
        if (p.length < 2 || !p[0].equals("cap") || !Conv.isLive(p[1])) return null;
        int n = 0;
        for (int i = 2; i < p.length; i++) if (!p[i].isEmpty()) n++;
        if (n > MAX_KEYS) return null;
        Map<String, String> vals = new LinkedHashMap<>();
        for (int i = 2; i < p.length; i++) {
            String t = p[i];
            int eq = t.indexOf('=');
            if (eq <= 0) continue;
            String k = t.substring(0, eq), v = t.substring(eq + 1);
            if (!KEY.matcher(k).matches() || !known.contains(k) || vals.containsKey(k)) continue;
            String ok = isText(k) ? decodeText(v) : listOk(v) ? v : null;
            if (ok != null) vals.put(k, ok);
        }
        return new Row(p[1], vals);
    }

    /** 語（または語のコンマ区切り）だけの値か。 */
    private static boolean listOk(String v) {
        for (String s : v.split(",", -1)) if (!WORD.matcher(s).matches()) return false;
        return true;
    }

    /** b64url（パディングなし）→ UTF-8 の字（戻して 120 字まで）。形が違えば null。 */
    private static String decodeText(String v) {
        if (!B64.matcher(v).matches()) return null;
        try {
            byte[] b = Base64.getUrlDecoder().decode(v);
            String s = StandardCharsets.UTF_8.newDecoder().onMalformedInput(CodingErrorAction.REPORT)
                    .onUnmappableCharacter(CodingErrorAction.REPORT).decode(ByteBuffer.wrap(b)).toString();
            if (s.isEmpty() || s.codePointCount(0, s.length()) > TEXT_MAX) return null;
            for (int i = 0; i < s.length(); i++) if (Character.isISOControl(s.charAt(i))) return null;   // 画面に出す字＝制御の字は無し
            return s;
        } catch (IllegalArgumentException | CharacterCodingException e) {
            return null;
        }
    }

    // ---- 今の接続の表（種類 → 表）。つなぎ直し・別のサーバーへ替えたら forget（新しいサーバーが送り直す）
    private static final Map<String, Row> TABLE = new ConcurrentHashMap<>();

    /** 表を 1 つ覚える（同じ種類は上書き）。64 種類を超える新しい種類は覚えない（false）。 */
    public static synchronized boolean learn(Row r) {
        if (r == null) return false;
        if (!TABLE.containsKey(r.kind) && TABLE.size() >= MAX_KINDS) return false;
        TABLE.put(r.kind, r);
        return true;
    }

    /** 「cap …」の 1 行を読んで覚える。覚えたら true。 */
    public static boolean learnLine(String line) {
        return learn(parse(line));
    }

    /** 覚えた表を全部忘れる（新しい接続・サーバーが替わった時・試験）。 */
    public static void forget() {
        TABLE.clear();
        Can.forget();   // 会話のカードごとの can も接続ごと（同じ時機で忘れる）
    }

    /** 覚えた表（無ければ null＝今までの決め打ち）。 */
    public static Row of(String kind) {
        return kind == null ? null : TABLE.get(kind);
    }

    public static int size() {
        return TABLE.size();
    }

    /** その種類のログインの印の担当（表が無い・鍵が無い・知らない語は null）。段①は覚えるだけ。 */
    public static String login(String kind) {
        Row r = of(kind);
        return r == null ? null : r.login();
    }

    /** その種類の使用量の群（表が無い・鍵が無い・知らない語は null）。段①は覚えるだけ。 */
    public static String usg(String kind) {
        Row r = of(kind);
        return r == null ? null : r.usg();
    }

    // ---- 種類ごとの決め打ちを表へ（表が無い・鍵が無い・知らない語は null＝呼び手は今までの決め打ち）

    /** その種類のオーケストラの語（「-」＝空・表が無い・鍵が無い＝null）。 */
    public static java.util.List<String> orch(String kind) {
        Row r = of(kind);
        return r == null ? null : r.orch();
    }

    /** その種類のモデルの替え方（table・session・none）。表が無い・鍵が無い・知らない語は null。 */
    public static String mdl(String kind) {
        Row r = of(kind);
        return r == null ? null : r.mdl();
    }

    /** その種類の右のサイドバーの項目（ctx・todo・term）。表が無い・鍵が無い＝null・「-」＝空。 */
    public static java.util.List<String> side(String kind) {
        Row r = of(kind);
        return r == null ? null : r.side();
    }

    /** その種類は変わったファイルを出すか（表が無い・鍵が無い＝null）。 */
    public static Boolean diff(String kind) {
        Row r = of(kind);
        return r == null ? null : r.diff();
    }

    /** その種類は計画の承認のカードを出すか（表が無い・鍵が無い＝null）。 */
    public static Boolean plan(String kind) {
        Row r = of(kind);
        return r == null ? null : r.plan();
    }

    /** その種類の「/」を出す場所（new・conv）。表が無い・鍵が無い＝null・「-」＝空。 */
    public static java.util.List<String> sl(String kind) {
        Row r = of(kind);
        return r == null ? null : r.sl();
    }

    /**
     * 種類ごとの既定が、会話ごとの語（{@link Can} の語）を許すか。表が無い・鍵が無い・その語に当たる鍵が無い時は true（今のまま）。
     * model＝mdl が none でない・stop・files＝0 でない・topen＝「-」でない・slash＝sl に conv がある。会話ごとの can と並べて厳しい方にする（Conv.Item.can）。
     */
    public static boolean kindAllows(String kind, String word) {
        Row r = of(kind);
        if (r == null || word == null) return true;
        switch (word) {
            case Can.MODEL:
                return !"none".equals(r.mdl());
            case Can.STOP: {
                Boolean b = r.stop();
                return b == null || b;
            }
            case Can.FILES: {
                Boolean b = r.files();
                return b == null || b;
            }
            case Can.TOPEN: {
                java.util.List<String> l = r.topen();
                return l == null || !l.isEmpty();
            }
            case Can.SLASH: {
                java.util.List<String> l = r.sl();
                return l == null || l.contains("conv");
            }
            default:
                return true;
        }
    }
}
