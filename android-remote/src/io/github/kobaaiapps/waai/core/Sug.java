package io.github.kobaaiapps.waai.core;

import java.nio.ByteBuffer;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.regex.Pattern;

/**
 * 入力欄の上に出す「候補」（サーバーが AI の返事の本文から台本で拾った選び肢）の決め（Android に依らない）。
 * <ul>
 * <li>約束（サーバーの caps に {@link #CAP}＝sug がある時だけ）: スマホ → 「sugv 1」（入力欄が見えている）・「sugv 0」（見えなくなった＝アプリが裏・画面オフ・会話を閉じた）＝{@link #viewLine}。
 *     サーバー → 「cli sug &lt;lid&gt; &lt;通し&gt; pick|ai &lt;b64url&gt;[,&lt;b64url&gt;…]」（最大 {@value #MAX_ITEMS} 件・1 件 {@value #MAX_CHARS} 字・署名は cli draft／cli perm と同じ型）・
 *     空（消す）は「cli sug &lt;lid&gt; &lt;通し&gt; - -」＝{@link #parse}。pick＝台本が返事の本文から拾った選び肢・ai＝AI の候補（Claude・Codex が作る次の文・1 件）。
 *     ai は枠＋小さく「AI」で出し分ける（{@link Got#ai}・{@link Store#ai}）。ほかの種類の語は行ごと捨てる。</li>
 * <li>出す会話は、サーバーの can が {@link Can#SUG} を言う会話だけ（can が来ていない会話には出さない＝{@link #allowed}）。</li>
 * <li>出し方: 欄が空で変換中でない時だけ・低いパネル（compact）では出さない・消すのは新しいユーザーの塊・送信・会話の切り替え・つなぎ直し（{@link Store}）。</li>
 * </ul>
 */
public final class Sug {
    private Sug() {
    }

    /** サーバーの caps の語。sugw＝「sugv 2」（見えていて、候補が出ない訳の行 cli sgw も読める）を受ける（sug と一緒に言う）。 */
    public static final String CAP = "sug", CAP_WHY = "sugw";
    /** 候補の数・1 件の字数（コードポイント）・1 行の長さの上限。 */
    public static final int MAX_ITEMS = 4, MAX_CHARS = 40, MAX_LINE = 1000;
    /** 種類（pick＝台本の選び肢・ai＝AI の候補）・「消す」の印。 */
    public static final String PICK = "pick", AI = "ai", NONE = "-";

    private static final Pattern SEQ = Pattern.compile("[0-9]{1,9}");
    private static final Pattern B64 = Pattern.compile("[A-Za-z0-9_-]+");

    /** スマホが言う「入力欄が見えているか」の行。 */
    public static String viewLine(boolean visible) {
        return visible ? "sugv 1" : "sugv 0";
    }

    /**
     * サーバーへ言う「入力欄が見えているか」の値（1＝見えている・0＝見えない）。画面が見えていると言い、かつ会話のパネルが開いている間だけ 1
     * （アプリが裏・画面オフ・会話を閉じた＝0）。
     */
    public static int viewWant(boolean visible, boolean convOpen) {
        return visible && convOpen ? 1 : 0;
    }

    /** サーバーが sugw を言う（whyOk）なら、見えている時は 2（候補が出ない訳の行 cli sgw も読める）。言わないサーバーには 1 のまま。 */
    public static int viewWant(boolean visible, boolean convOpen, boolean whyOk) {
        int v = viewWant(visible, convOpen);
        return v == 1 && whyOk ? 2 : v;
    }

    /** 「sugv 0|1|2」（want は {@link #viewWant}）。 */
    public static String viewLine(int want) {
        return "sugv " + (want == 2 ? 2 : want == 1 ? 1 : 0);
    }

    /**
     * sugv を今言うか。サーバーが sug を言わない（capsOk が偽）なら言わない（古いサーバーは知らない命令で切る）。
     * 言うのは、この道・接続でまだ言っていない時（接続ごとの最初の 1 回＝0 も言う）と、言った値が替わった時だけ。
     * said＊＝前に言った道・接続・値（言っていなければ -1）。
     */
    public static boolean viewDue(boolean capsOk, int saidWhich, int saidConn, int saidVal, int which, int conn, int want) {
        if (!capsOk) return false;
        return !(saidWhich == which && saidConn == conn && saidVal == want);
    }

    /** 受け取った 1 行（署名を外した後）。items が空＝消す。 */
    public static final class Got {
        public final String lid;
        public final long seq;
        public final List<String> items;
        /** 元が AI の候補（ai）か。台本の選び肢（pick）・消す行は偽。 */
        public final boolean ai;

        Got(String lid, long seq, List<String> items, boolean ai) {
            this.lid = lid;
            this.seq = seq;
            this.items = Collections.unmodifiableList(items);
            this.ai = ai;
        }
    }

    /**
     * 「cli sug &lt;lid&gt; &lt;通し&gt; pick|ai &lt;b64url,…&gt;」か「cli sug &lt;lid&gt; &lt;通し&gt; - -」を読む。
     * 形の外は null（行ごと捨てる）: 欄の数・lid の形・通しが数字 9 桁まで・種類が pick・ai か「- -」の組でない・1 行 {@value #MAX_LINE} 字超・
     * 件数が {@value #MAX_ITEMS} 超・base64url でない・UTF-8 でない・空・制御の字を含む・{@value #MAX_CHARS} 字超（1 件でも）。同じ字の重なりは先の 1 つだけ残す。
     */
    public static Got parse(String line) {
        if (line == null || line.length() > MAX_LINE) return null;
        String[] p = line.split(" ", -1);
        if (p.length != 6 || !p[0].equals("cli") || !p[1].equals("sug") || !Conv.isLid(p[2]) || !SEQ.matcher(p[3]).matches()) return null;
        long seq = Long.parseLong(p[3]);
        if (p[4].equals(NONE)) return p[5].equals(NONE) ? new Got(p[2], seq, new ArrayList<String>(), false) : null;
        boolean ai = p[4].equals(AI);
        if (!ai && !p[4].equals(PICK)) return null;
        String[] bs = p[5].split(",", -1);
        if (bs.length > MAX_ITEMS) return null;
        List<String> out = new ArrayList<>();
        for (String b : bs) {
            String t = decode(b);
            if (t == null) return null;
            if (!out.contains(t)) out.add(t);
        }
        return new Got(p[2], seq, out, ai);
    }

    /** 1 件の b64url → 字（前後の空白を落とす）。形の外・空・制御の字・長すぎは null。 */
    static String decode(String b64) {
        if (b64 == null || !B64.matcher(b64).matches()) return null;
        byte[] raw;
        try {
            raw = Base64.getUrlDecoder().decode(b64);
        } catch (IllegalArgumentException e) {
            return null;
        }
        String s;
        try {
            s = StandardCharsets.UTF_8.newDecoder().onMalformedInput(CodingErrorAction.REPORT).onUnmappableCharacter(CodingErrorAction.REPORT)
                    .decode(ByteBuffer.wrap(raw)).toString();
        } catch (CharacterCodingException e) {
            return null;
        }
        int b = 0, e = s.length();   // 前後の空白（全角の空白も）を落とす（String.strip は API 34）
        while (b < e && Character.isWhitespace(s.charAt(b))) b++;
        while (e > b && Character.isWhitespace(s.charAt(e - 1))) e--;
        s = s.substring(b, e);
        if (s.isEmpty() || s.codePointCount(0, s.length()) > MAX_CHARS) return null;
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (Character.isISOControl(c) || c == '\u2028' || c == '\u2029') return null;
        }
        return s;
    }

    // ---- 候補が出ない訳（サーバーが「cli sgw <lid> <通し> <訳の語|->」で言う・文は端末が語から作る）
    /** 画面の頭の短い文（常に薄く出す 1 行・押すと {@link #whyFull}）。 */
    public static String WHY_HEAD() {
        return Msg.t("sug.why_head");
    }

    private static final Pattern WORD = Pattern.compile("[a-z]{1,16}");

    /** 受けた「cli sgw」の行。word が null＝消す（サーバーが「-」と言った）。seq＝その訳を言った時の最後の塊の通し（消す行は消す物の通し）。 */
    public static final class WhyGot {
        public final String lid;
        public final long seq;
        public final String word;

        WhyGot(String lid, long seq, String word) {
            this.lid = lid;
            this.seq = seq;
            this.word = word;
        }
    }

    /**
     * 「cli sgw &lt;lid&gt; &lt;通し&gt; &lt;訳の語&gt;」か「cli sgw &lt;lid&gt; &lt;通し&gt; -」を読む。形の外（欄の数・lid の形・通しが数字 9 桁まででない・
     * 語が小文字 16 字まででない・1 行 {@value #MAX_LINE} 字超）は null（行ごと捨てる）。
     */
    public static WhyGot parseWhy(String line) {
        if (line == null || line.length() > MAX_LINE) return null;
        String[] p = line.split(" ", -1);
        if (p.length != 5 || !p[0].equals("cli") || !p[1].equals("sgw") || !Conv.isLid(p[2]) || !SEQ.matcher(p[3]).matches()) return null;
        long seq = Long.parseLong(p[3]);
        if (p[4].equals(NONE)) return new WhyGot(p[2], seq, null);
        return WORD.matcher(p[4]).matches() ? new WhyGot(p[2], seq, p[4]) : null;
    }

    /** 訳の語 → 画面の文（一般の用語・短く）。知らない語は null（出さない）。設定で自分が選んだ off・own はサーバーが訳にしない（語が無い＝出さない）。 */
    public static String whyText(String word) {
        if (word == null) return null;
        switch (word) {
            case "agy": return Msg.t("sugw.agy");
            case "out": return Msg.t("sugw.out");
            case "noplan": return Msg.t("sugw.noplan");
            case "nocli": return Msg.t("sugw.nocli");
            case "login": return Msg.t("sugw.login");
            case "old": return Msg.t("sugw.old");
            case "unsafe": return Msg.t("sugw.unsafe");
            case "shell": return Msg.t("sugw.shell");
            case "paused": return Msg.t("sugw.paused");
            case "retry": return Msg.t("sugw.retry");
            case "quota": return Msg.t("sugw.quota");
            case "cver": return Msg.t("sugw.cver");
            case "nostop": return Msg.t("sugw.nostop");
            case "dead": return Msg.t("sugw.dead");
            case "missed": return Msg.t("sugw.missed");
            default: return null;
        }
    }

    /** 押すと出る詳しい 1 行「この会話では AI の候補は出ません：○○」。知らない語は null。 */
    public static String whyFull(String word) {
        String t = whyText(word);
        return t == null ? null : Msg.t("sug.why_full", "head", WHY_HEAD(), "t", t);
    }

    /** その会話はサーバーの can が sug を言う（can が来ていない会話は「言っていない」＝出さない）。 */
    public static boolean allowed(String lid) {
        Can.Row r = Can.of(lid);
        return r != null && r.has(Can.SUG);
    }

    /**
     * 候補の帯を使える会話か（候補があるかは見ない）。サーバーが sug を言い（capsOk）・普通の会話を見ていて（新しい会話の画面・一覧でない）・
     * 欄が開いていて・その会話の can が sug を言う時だけ。候補がある間（欄の字の有無に依らない）は Claude アプリの「空のまま送信すると…」の案内を出さない
     * （呼ぶ側の決め・字を打って帯が畳まれても案内を出し入れしない＝入力欄の下が動かない）。
     */
    public static boolean armed(boolean capsOk, boolean plainConv, boolean gateOpen, String lid) {
        return capsOk && plainConv && gateOpen && lid != null && allowed(lid);
    }

    /**
     * 帯を今見せるか。armed の上で、候補があり・欄が空で・変換中でなく（未確定の字を空と見ない）・書き換えられ・低いパネル（compact）でない時だけ。
     */
    public static boolean shown(boolean armed, int items, boolean fieldEmpty, boolean composing, boolean editable, boolean compact) {
        return armed && items > 0 && fieldEmpty && !composing && editable && !compact;
    }

    /** 候補が無くても、出ない訳（hasWhy）があれば帯の場所に 1 行出す（高さは候補の帯と同じ＝出し入れで増えない）。それ以外は {@link #shown} と同じ。 */
    public static boolean shown(boolean armed, int items, boolean hasWhy, boolean fieldEmpty, boolean composing, boolean editable, boolean compact) {
        return shown(armed, items + (items == 0 && hasWhy ? 1 : 0), fieldEmpty, composing, editable, compact);
    }

    /** 読み上げの字（見た目は字のまま）。 */
    public static String speak(String item) {
        return speak(item, false);
    }

    /** 読み上げの字。AI の候補（枠＋小さく「AI」）は「AI の候補: ○○」・台本の選び肢は「候補: ○○」。 */
    public static String speak(String item, boolean ai) {
        return Msg.t(ai ? "sug.ai_item" : "sug.item", "item", item);
    }

    /** 流れの中の一番新しいユーザーの発言の番（無ければ 0）。 */
    public static long lastUserSeq(List<Conv.Block> blocks) {
        long m = 0;
        if (blocks != null) {
            for (Conv.Block b : blocks) if (b.kind == Jump.USER && b.seq > m) m = b.seq;
        }
        return m;
    }

    /**
     * 今の接続で受けた候補（会話ごと）。主のスレッドだけで触る。覚える会話は {@value #KEEP} まで（古い方から捨てる）。
     * 消えるのは: サーバーの「消す」・{@link #dismiss}（送信・新しいユーザーの塊）・{@link #clear}（会話の切り替え・つなぎ直し・別の PC）。
     */
    public static final class Store {
        static final int KEEP = 16;

        private static final class Entry {
            final long seq;
            final List<String> items;
            final boolean ai;

            Entry(long seq, List<String> items, boolean ai) {
                this.seq = seq;
                this.items = items;
                this.ai = ai;
            }
        }

        private final Map<String, Entry> map = new LinkedHashMap<>();
        /** スマホが消した（送信・新しいユーザーの塊）候補の番。この番以下の行は受けない（遅れて来た古い行で出し直さない）。 */
        private final Map<String, Long> floor = new LinkedHashMap<>();
        /** 会話ごとの、見た一番新しいユーザーの発言の番。 */
        private final Map<String, Long> users = new LinkedHashMap<>();
        /** 会話ごとの、候補が出ない訳（サーバーの「cli sgw」＝通しと語）。 */
        private final Map<String, long[]> whySeq = new LinkedHashMap<>();   // 通し（1 要素）
        private final Map<String, String> whys = new LinkedHashMap<>();
        /** スマホが消した（送信・新しいユーザーの塊）訳の通し。この通し以下の訳の行は受けない（送った後に遅れて届いた古い訳が戻らない＝候補の床と同じ）。 */
        private final Map<String, Long> whyFloor = new LinkedHashMap<>();

        /**
         * 訳の行を受ける。見える物が変わったら true。word が null（サーバーの「-」）＝消す（通しに関わらず効く・床も下ろす）。
         * 消した通し以下の行・今の訳より古い通しの行は受けない。
         */
        public boolean applyWhy(WhyGot g) {
            if (g == null) return false;
            if (g.word == null) {
                whyFloor.remove(g.lid);
                whySeq.remove(g.lid);
                return whys.remove(g.lid) != null;
            }
            Long fl = whyFloor.get(g.lid);
            if (fl != null && g.seq <= fl) return false;
            long[] cur = whySeq.get(g.lid);
            if (cur != null && g.seq < cur[0]) return false;
            boolean same = g.word.equals(whys.get(g.lid));
            whys.remove(g.lid);
            whySeq.remove(g.lid);
            whys.put(g.lid, g.word);
            whySeq.put(g.lid, new long[]{g.seq});
            while (whys.size() > KEEP) {
                String old = whys.keySet().iterator().next();
                whys.remove(old);
                whySeq.remove(old);
            }
            return !same;
        }

        /** その会話の今の訳の語（無ければ null）。 */
        public String why(String lid) {
            return lid == null ? null : whys.get(lid);
        }

        /** 行を受ける。見える物が変わったら true。古い番の行・消した番以下の行は受けない。 */
        public boolean apply(Got g) {
            if (g == null) return false;
            if (g.items.isEmpty()) {   // サーバーの「消す」: 通しに関わらず効く（番の始め直しの前に必ず来る＝その会話の通しの振り直し）。床も下ろし、次の候補は小さい通しでも受ける
                floor.remove(g.lid);
                users.remove(g.lid);
                return map.remove(g.lid) != null;
            }
            Long fl = floor.get(g.lid);
            if (fl != null && g.seq <= fl) return false;
            Entry cur = map.get(g.lid);
            if (cur != null && g.seq < cur.seq) return false;
            if (cur != null && cur.seq == g.seq && cur.ai == g.ai && cur.items.equals(g.items)) return false;
            map.remove(g.lid);
            map.put(g.lid, new Entry(g.seq, g.items, g.ai));
            while (map.size() > KEEP) map.remove(map.keySet().iterator().next());
            return true;
        }

        /** その会話の今の候補（無ければ空）。 */
        public List<String> items(String lid) {
            Entry e = lid == null ? null : map.get(lid);
            return e == null ? Collections.<String>emptyList() : e.items;
        }

        /** その会話の今の候補が AI の候補（枠＋小さく「AI」で出す）か。無ければ偽。 */
        public boolean ai(String lid) {
            Entry e = lid == null ? null : map.get(lid);
            return e != null && e.ai;
        }

        /** その会話の候補を消す（送った・新しいユーザーの塊）。今ある番以下の遅れた行は受けない。見える物が変わったら true。 */
        public boolean dismiss(String lid) {
            boolean why = false;   // 送った・新しい発言＝番が替わる＝前の返事の訳も消し、その通し以下の遅れた訳の行は受けない（サーバーが次の番で言い直す）
            if (lid != null && whys.remove(lid) != null) {
                long[] q = whySeq.remove(lid);
                if (q != null) {
                    whyFloor.put(lid, Math.max(whyFloor.containsKey(lid) ? whyFloor.get(lid) : -1L, q[0]));
                    while (whyFloor.size() > KEEP) whyFloor.remove(whyFloor.keySet().iterator().next());
                }
                why = true;
            }
            Entry e = lid == null ? null : map.remove(lid);
            if (e == null) return why;
            floor.put(lid, Math.max(floor.containsKey(lid) ? floor.get(lid) : -1L, e.seq));
            while (floor.size() > KEEP) floor.remove(floor.keySet().iterator().next());
            return true;
        }

        /**
         * 流れの中の一番新しいユーザーの発言の番（{@link Sug#lastUserSeq}）を見る。その会話で前に見た番より大きければ（新しいユーザーの塊）候補を消して true。
         * 最初に見た時は覚えるだけ（開いた時に今ある候補を消さない）。番が小さくなっても（流れの送り直し・古い方の切り捨て）覚えは下げない。
         */
        public boolean userSeen(String lid, long userSeq) {
            if (lid == null) return false;
            Long prev = users.get(lid);
            if (prev == null || userSeq > prev) {
                users.remove(lid);
                users.put(lid, userSeq);
                while (users.size() > KEEP) users.remove(users.keySet().iterator().next());
            }
            return prev != null && userSeq > prev && dismiss(lid);
        }

        /** 番の始め直し（サーバーは通しを 1 から振り直す）: その会話の候補・床・見た発言の番を忘れる。見える物が変わったら true。 */
        public boolean restart(String lid) {
            if (lid == null) return false;
            floor.remove(lid);
            users.remove(lid);
            whyFloor.remove(lid);
            whySeq.remove(lid);
            boolean why = whys.remove(lid) != null;
            return map.remove(lid) != null || why;
        }

        /** 全部忘れる（会話の切り替え・つなぎ直し・別の PC）。 */
        public void clear() {
            map.clear();
            floor.clear();
            users.clear();
            whys.clear();
            whySeq.clear();
            whyFloor.clear();
        }

        public int size() {
            return map.size();
        }
    }
}
