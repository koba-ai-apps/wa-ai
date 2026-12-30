package io.github.kobaaiapps.waai.core;

import java.util.Collections;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.regex.Pattern;

/**
 * 会話のカードごとの「できる事」。
 * サーバーは caps に clicap を言い、スマホが接続ごとに「clicap 1」を言うと、会話のカードごとに署名つきの
 * 「can &lt;local_id&gt; &lt;語のリスト&gt;」（語が無ければ「-」）を、変わったカードだけ（初回は全部）送る。sessions の行・印（flags）は今のまま。
 *
 * 語: send（送れる）・via_orca／via_borrow（送る道の注記＝送れるかは send だけで決める）・slash（「/」の一覧）・model（モデルを替えられる）・
 * topen（PC のターミナルで開ける）・perm（許可のボタン）・stop（止める）・files（📎）・sug（入力欄の上の候補）・proj（プロジェクトへ移動）・arch（アーカイブ）。知らない語・形の外の語は捨てる（＝その語は無し＝偽）。
 *
 * 使い方（Conv.Item.can・sendOk 等）: <b>印と can が食い違えば厳しい方</b>（両方真の時だけ真）。can に無い語は偽・
 * can が無いカード（clicap を言わない古いサーバー・まだ来ていないカード）は今のまま（呼び手は印だけで決める）。許すかの最終はサーバー（csay 等で再検査）。
 * 持ち方は Caps と同じ（接続ごと・Caps.forget() と一緒に忘れる）。純粋な関数（Android に頼らない）。
 */
public final class Can {
    private Can() {
    }

    public static final String SEND = "send", VIA_ORCA = "via_orca", VIA_BORROW = "via_borrow", SLASH = "slash", MODEL = "model",
            TOPEN = "topen", PERM = "perm", STOP = "stop", FILES = "files",
            SUG = "sug",   // 入力欄の上の候補を出す会話（Sug.allowed・can が来ていない会話には出さない）
            PROJ = "proj",   // 「プロジェクトへ移動」ができる会話（サーバーが proj を言う時、一覧に出したカードの全種類に付く）
            ARCH = "arch";   // 「アーカイブ」ができる会話（サーバーが arch を言う時、一覧に出したカードの全種類に付く）
    /** 知っている語。 */
    private static final Set<String> KNOWN = Collections.unmodifiableSet(new HashSet<>(java.util.Arrays.asList(
            SEND, VIA_ORCA, VIA_BORROW, SLASH, MODEL, TOPEN, PERM, STOP, FILES, SUG, PROJ, ARCH)));

    /** 1 行の長さ（Caps と同じ）・覚えるカードの数（一覧の上限に合わせる＝proj を言う接続の一覧 Conv.MAX_LIST_PROJ・言わない接続は 64 までしか来ない）。 */
    public static final int MAX_LINE = 900, MAX_LIDS = Conv.MAX_LIST_PROJ;
    private static final Pattern WORD = Pattern.compile("[a-z0-9_]{1,16}");

    /** カード 1 つの「できる事」（変わらない）。 */
    public static final class Row {
        public final String lid;
        private final Set<String> words;

        Row(String lid, Set<String> words) {
            this.lid = lid;
            this.words = Collections.unmodifiableSet(words);
        }

        public boolean has(String word) {
            return words.contains(word);
        }

        /** 知っている語の数。 */
        public int size() {
            return words.size();
        }
    }

    /**
     * 「can &lt;local_id&gt; &lt;語のリスト&gt;」→ カード 1 つの行。行ごと捨てる（null）のは、頭が can でない・欄の数が 3 でない・
     * local_id の形が違う・1 行 900 字を超える時だけ。語（コンマ区切り・「-」だけなら無し）は、知らない語・形の外の語をその語だけ捨てる。
     */
    public static Row parse(String line) {
        if (line == null || line.length() > MAX_LINE) return null;
        String[] p = line.split(" ", -1);
        if (p.length != 3 || !p[0].equals("can") || !Conv.isLid(p[1]) || p[2].isEmpty()) return null;
        Set<String> w = new HashSet<>();
        if (!p[2].equals("-")) {
            for (String s : p[2].split(",", -1)) {
                if (WORD.matcher(s).matches() && KNOWN.contains(s)) w.add(s);
            }
        }
        return new Row(p[1], w);
    }

    // ---- 今の接続のカード → できる事。つなぎ直し・別のサーバーへ替えたら forget（Caps.forget が一緒に呼ぶ＝新しいサーバーが送り直す）
    private static final Map<String, Row> TABLE = new ConcurrentHashMap<>();
    /** 前の一覧の見直し（retain）から後に覚えたカード（一覧が後から来ても捨てない）。 */
    private static final Set<String> FRESH = new HashSet<>();

    /** カード 1 つを覚える（同じカードは上書き）。64 を超える新しいカードは覚えない（false）。 */
    public static synchronized boolean learn(Row r) {
        if (r == null) return false;
        if (!TABLE.containsKey(r.lid) && TABLE.size() >= MAX_LIDS) return false;
        TABLE.put(r.lid, r);
        FRESH.add(r.lid);
        return true;
    }

    /** 「can …」の 1 行を読んで覚える。覚えたら true。 */
    public static boolean learnLine(String line) {
        return learn(parse(line));
    }

    /**
     * 一覧が来た時に、一覧に無いカードを捨てる（会話が一覧から消えた＝覚えが溜まって上限に当たり、新しいカードが「can 無し」＝今のままになるのを防ぐ）。
     * ただし前の見直しから後に来たカードは一度だけ残す（can の行が sessions の行より先に来ても失わない）。
     */
    public static synchronized void retain(List<Conv.Item> items) {
        if (items == null) return;
        Set<String> lids = new HashSet<>();
        for (Conv.Item it : items) lids.add(it.lid);
        for (String k : TABLE.keySet()) {
            if (!lids.contains(k) && !FRESH.contains(k)) TABLE.remove(k);
        }
        FRESH.clear();
    }

    /** 覚えを全部忘れる（新しい接続・サーバーが替わった時・試験）。 */
    public static synchronized void forget() {
        TABLE.clear();
        FRESH.clear();
    }

    /** 覚えたカード（無ければ null＝今のまま）。 */
    public static Row of(String lid) {
        return lid == null ? null : TABLE.get(lid);
    }

    public static int size() {
        return TABLE.size();
    }

    /**
     * そのカードはその語を許すか。can が無いカード（古いサーバー・まだ来ていない）は true＝呼び手の印の判断のまま。
     * can があるカードは、語があれば true・無ければ false。知らない語を引いたら false（呼び手の間違い）。
     */
    public static boolean allows(String lid, String word) {
        if (!KNOWN.contains(word)) return false;
        Row r = of(lid);
        return r == null || r.has(word);
    }
}
