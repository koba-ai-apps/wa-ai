package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.regex.Pattern;

/**
 * PC 側のサーバーの預かり（caps に srvq）。Android に頼らない。
 * <p>
 * 「srvq 1」を言った接続の csay は、相手が作業中でも断られずにサーバーが預かる（csaid &lt;会話&gt; queued・いっぱいなら full）。スマホは自分で預からずにすぐ送る
 * （スマホを閉じても・つながりが切れても、区切りが付いたら PC が送る）。サーバーから来る行（署名付き・変わった時だけ・どの端末が預けた物も全部）:
 * <ul>
 * <li>「q &lt;会話&gt; &lt;番号 12 桁&gt; &lt;wait|send|fail&gt; &lt;預かった ms&gt; &lt;訳の語|-&gt; &lt;今すぐ送信できる 0|1（差し込める会話と、作業を止めて送る会話の両方）&gt; &lt;文の b64&gt;」＝1 件（その会話の並びの順に来る）</li>
 * <li>「qn &lt;会話&gt; &lt;番号,…|-&gt;」＝その会話の今の全部（無い番号は消えた・q の後に来る）</li>
 * <li>「qed &lt;番号&gt; &lt;語&gt;」＝qdel（取り消す）・qnow（今すぐ送信）・qstop（作業を止めて送信）の訳。qnow の訳 confirm＝作業を止めて送る会話（確かめてから qstop）</li>
 * </ul>
 * 「編集」はスマホが文を入力欄へ戻して qdel する。サーバーが srvq を言わない古い相手では今まで通りスマホが預かる。
 */
public final class SrvQ {
    private SrvQ() {
    }

    /** サーバーへ言う語。 */
    public static final String CMD_ON = "srvq 1";
    /** カードのボタン（PC 版の Wa-Ai と同じ字）。 */
    public static String EDIT() {
        return Msg.t("words.srvq_edit");
    }
    public static String NOW() {
        return Msg.t("words.srvq_now");
    }
    public static String CLOSE() {
        return Msg.t("words.srvq_close");
    }
    public static String GO() {
        return Msg.t("words.srvq_go");
    }
    /** 頼む種類（訳の字を決める）: 取り消す・今すぐ送信（差し込む）・止めた会話を戻す・作業を止めて送信（確かめた後）。 */
    public static final String ASK_DEL = "del", ASK_NOW = "now", ASK_GO = "go", ASK_STOP = "stopnow";
    /** 「今すぐ送信」の訳が confirm（作業を止めて送る会話）の時の確かめの字（PC 版の Wa-Ai と同じ字）。 */
    public static String STOP_ASK_TITLE() {
        return Msg.t("words.srvq_stop_title");
    }
    public static String STOP_ASK_BODY() {
        return Msg.t("words.srvq_stop_body");
    }
    public static String STOP_ASK_YES() {
        return Msg.t("words.srvq_stop_yes");
    }
    /** 訳の語: 作業を止めて送る会話（確かめてから qstop）。 */
    public static final String CONFIRM = "confirm";
    /** 止めるボタンで止めた会話の預かり（state hold）のカードの字。 */
    public static String HOLD_NOTE() {
        return Msg.t("words.srvq_held");
    }
    /** 待っている訳が inuse（Orca など PC の別の処理がその会話を開いている）の時のカードの字（PC 版の Wa-Ai と同じ字）。 */
    public static String INUSE_NOTE() {
        return Msg.t("words.srvq_inuse");
    }
    /** 今すぐ送信できない考え中の会話（PC のアプリ・裏で動く会話・許可待ち等・サーバーの訳が running・busy）の待ちのカードの字（PC 版の Wa-Ai と同じ字）。 */
    public static String LATER_NOTE() {
        return Msg.t("words.srvq_later");
    }
    /** 編集で入力欄へ戻した時の帯の字。 */
    public static String EDIT_NOTE() {
        return Msg.t("words.srvq_edited");
    }
    /** 1 つの会話に持つ数の上限（サーバーは 10・形の外の多い行は捨てる）。 */
    public static final int MAX = 50;

    private static final Pattern LID = Pattern.compile("local_[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}");
    private static final Pattern ID = Pattern.compile("[0-9a-f]{12}");
    private static final Pattern IDS = Pattern.compile("-|[0-9a-f]{12}(,[0-9a-f]{12}){0,49}");
    private static final Pattern WORD = Pattern.compile("[a-z]{1,12}");
    private static final Pattern NUM = Pattern.compile("\\d{1,15}");

    /** 預かっている 1 件。state＝wait（待っている）・send（送っている最中）・fail（送れませんでした・why が訳の語）。now＝今すぐ割り込める。 */
    public static final class Item {
        public final String lid, id, state, why, text;
        public final long at;
        public final boolean now;

        Item(String lid, String id, String state, long at, String why, boolean now, String text) {
            this.lid = lid;
            this.id = id;
            this.state = state;
            this.at = at;
            this.why = why;
            this.now = now;
            this.text = text;
        }

        public boolean failed() {
            return "fail".equals(state);
        }

        /** 止めるボタンで止めた会話の預かり（送らずに待つ・「今すぐ送る」か次の文で戻る）。 */
        public boolean held() {
            return "hold".equals(state);
        }

        @Override
        public boolean equals(Object o) {
            if (!(o instanceof Item)) return false;
            Item x = (Item) o;
            return lid.equals(x.lid) && id.equals(x.id) && state.equals(x.state) && at == x.at && why.equals(x.why) && now == x.now && text.equals(x.text);
        }

        @Override
        public int hashCode() {
            return id.hashCode();
        }
    }

    /** qed の訳（番号・語）。 */
    public static final class Did {
        public final String id, word;

        Did(String id, String word) {
            this.id = id;
            this.word = word;
        }
    }

    /** q・qn・qed の行か（署名の付いた行の頭で見る）。 */
    public static boolean isLine(String l) {
        return l != null && (l.startsWith("q ") || l.startsWith("qn ") || l.startsWith("qed "));
    }

    /** 「q …」→ 1 件（形の外は null）。 */
    public static Item q(String body) {
        String[] p = body == null ? new String[0] : body.split(" ", -1);
        if (p.length != 8 || !p[0].equals("q") || !LID.matcher(p[1]).matches() || !ID.matcher(p[2]).matches()
                || !(p[3].equals("wait") || p[3].equals("hold") || p[3].equals("send") || p[3].equals("fail")) || !NUM.matcher(p[4]).matches()
                || !(p[5].equals("-") || WORD.matcher(p[5]).matches()) || !(p[6].equals("0") || p[6].equals("1"))) return null;
        String t = Conv.text(p[7]);
        if (t == null) return null;
        return new Item(p[1], p[2], p[3], Long.parseLong(p[4]), p[5].equals("-") ? "" : p[5], p[6].equals("1"), t);
    }

    /** 「qed &lt;番号&gt; &lt;語&gt;」→ 訳（形の外は null）。 */
    public static Did qed(String body) {
        String[] p = body == null ? new String[0] : body.split(" ", -1);
        if (p.length != 3 || !p[0].equals("qed") || !ID.matcher(p[1]).matches() || !WORD.matcher(p[2]).matches()) return null;
        return new Did(p[1], p[2]);
    }

    /** 取り消す行（番号の形が違えば null）。 */
    public static String del(String id) {
        return id != null && ID.matcher(id).matches() ? "qdel " + id : null;
    }

    /** 今すぐ送信の行（番号の形が違えば null）。 */
    public static String now(String id) {
        return id != null && ID.matcher(id).matches() ? "qnow " + id : null;
    }

    /** 頼む行（kind＝ASK_DEL・ASK_NOW・ASK_GO・ASK_STOP・番号の形が違えば null）。ASK_GO＝止めた会話の預かりを戻す（qgo）・ASK_STOP＝作業を止めて送る（qstop・確かめた後だけ）。 */
    public static String ask(String kind, String id) {
        if (id == null || !ID.matcher(id).matches()) return null;
        switch (kind == null ? "" : kind) {
            case ASK_DEL: return "qdel " + id;
            case ASK_NOW: return "qnow " + id;
            case ASK_GO: return "qgo " + id;
            case ASK_STOP: return "qstop " + id;
            default: return null;
        }
    }

    /**
     * 会話ごとの預かりの今（PC・接続が替わったら clear）。q の行は qn が来るまで溜め、qn で並びを決める（無い番号は消す）。主のスレッドだけで触る。
     */
    public static final class Store {
        private final Map<String, List<Item>> lids = new LinkedHashMap<>();
        private final Map<String, Map<String, Item>> incoming = new LinkedHashMap<>();
        /** 番号 → {訳の語, 同じ訳を最初に見た ms}（同じ理由が長く続いた知らせ用・消えた番号は捨てる）。 */
        private final Map<String, Object[]> since = new LinkedHashMap<>();
        /** 試験用の時計（負なら本物の時計）。 */
        public long clockMs = -1;

        private long now() {
            return clockMs >= 0 ? clockMs : System.currentTimeMillis();
        }

        /** 同じ訳を見始めた時刻（無い・待ちでない時は -1）。 */
        public long since(Item it) {
            Object[] s = it == null ? null : since.get(it.id);
            return s != null && s[0].equals(it.why) && !it.failed() ? (Long) s[1] : -1;
        }

        /** 長く続いた時の知らせ（無ければ null）。 */
        public String longNote(Item it) {
            return SrvQ.longNote(it, since(it), now());
        }

        /** 1 行を読む。q・qn で並びが変わったら true。qed は did に返す（無ければ null のまま）。 */
        public boolean apply(String body, Did[] did) {
            if (body == null) return false;
            if (body.startsWith("q ")) {
                Item it = q(body);
                if (it == null) return false;
                Map<String, Item> m = incoming.get(it.lid);
                if (m == null) {
                    if (incoming.size() >= MAX) return false;
                    m = new LinkedHashMap<>();
                    incoming.put(it.lid, m);
                }
                if (m.size() < MAX || m.containsKey(it.id)) m.put(it.id, it);
                return false;
            }
            if (body.startsWith("qn ")) {
                String[] p = body.split(" ", -1);
                if (p.length != 3 || !LID.matcher(p[1]).matches() || !IDS.matcher(p[2]).matches()) return false;
                Map<String, Item> m = incoming.remove(p[1]);
                List<Item> old = lids.get(p[1]);
                List<Item> now = new ArrayList<>();
                if (!p[2].equals("-")) {
                    for (String id : p[2].split(",")) {
                        Item it = m == null ? null : m.get(id);
                        if (it == null && old != null) for (Item o : old) if (o.id.equals(id)) it = o;
                        if (it != null) now.add(it);
                    }
                }
                for (Item it : now) {   // 同じ訳を最初に見た時刻（訳が替われば数え直す）
                    Object[] s = since.get(it.id);
                    if (s == null || !s[0].equals(it.why)) since.put(it.id, new Object[]{it.why, now()});
                }
                if (old != null) for (Item o : old) {
                    boolean still = false;
                    for (Item it : now) if (it.id.equals(o.id)) still = true;
                    if (!still) since.remove(o.id);
                }
                if (now.isEmpty()) {
                    return lids.remove(p[1]) != null;
                }
                if (now.equals(old)) return false;
                lids.put(p[1], now);
                return true;
            }
            if (body.startsWith("qed ") && did != null && did.length > 0) did[0] = qed(body);
            return false;
        }

        /** その会話の預かり（並びの順・無ければ空）。 */
        public List<Item> items(String lid) {
            List<Item> l = lid == null ? null : lids.get(lid);
            return l == null ? Collections.<Item>emptyList() : Collections.unmodifiableList(l);
        }

        /** 番号の 1 件（無ければ null）。 */
        public Item find(String id) {
            for (List<Item> l : lids.values()) for (Item it : l) if (it.id.equals(id)) return it;
            return null;
        }

        /** その会話に送る前の文（待っている・送っている最中）があるか。 */
        public boolean pending(String lid) {
            for (Item it : items(lid)) if (!it.failed()) return true;
            return false;
        }

        public void clear() {
            lids.clear();
            incoming.clear();
            since.clear();
        }
    }

    /** カードの字（状態の 1 行）。 */
    public static String note(Item it) {
        switch (it.state) {
            case "send": return Msg.t("words.srvq_sending");
            case "fail": return Msg.t("words.srvq_failed", "why", why(it.why));
            case "hold": return HOLD_NOTE();
            default:
                if ("inuse".equals(it.why)) return INUSE_NOTE();
                // 考え中の会話（サーバーが「作業中」と見ている訳 running・busy）で今すぐ送信できない時だけ、差し込めない訳を出す
                if ("running".equals(it.why) || "busy".equals(it.why)) return !it.now ? LATER_NOTE() : Msg.t("words.srvq_wait");
                return waitWhy(it.why);
        }
    }

    /** 待っている訳の語（サーバーが q の行に付ける）→ 言い方。理由の無い待ち（作業の区切り）は今までの字。知らない語も今までの字（語は見せない）。 */
    public static String waitWhy(String w) {
        switch (w == null ? "" : w) {
            case "dialog": return Msg.t("words.srvq_w_dialog");
            case "pcwait": return Msg.t("words.srvq_w_pcwait");
            case "noadd": return Msg.t("words.srvq_w_noadd");
            case "unknown": return Msg.t("words.srvq_w_unknown");
            case "pcterm": return Msg.t("words.srvq_w_pcterm");
            case "draft": return Msg.t("words.srvq_w_draft");
            case "window": return Msg.t("words.srvq_w_window");
            case "ime": return Msg.t("words.srvq_w_ime");
            case "": return Msg.t("words.srvq_wait");
            default: return Msg.t("words.srvq_w_other");
        }
    }

    /** 「閉じて送る」を出す預かりか（待っていて訳が dialog・サーバーが clidlg を言う時）。 */
    public static boolean canClose(Item it, boolean dlgOk) {
        return dlgOk && it != null && "wait".equals(it.state) && "dialog".equals(it.why);
    }

    /** 同じ訳が続いて知らせる長さ（ms）= 10 分。 */
    public static final long LONG_MS = 10L * 60 * 1000;

    /** 長く続いた時の知らせの字（作業の区切りを待つだけの running・busy・理由の無い待ちは普通の待ち＝null）。 */
    public static String longNote(Item it, long sinceMs, long nowMs) {
        if (it == null || !"wait".equals(it.state) || sinceMs < 0 || nowMs - sinceMs < LONG_MS) return null;
        String w = it.why;
        if (w.isEmpty() || "running".equals(w) || "busy".equals(w)) return null;
        return Msg.t("words.srvq_long", "m", String.valueOf((nowMs - sinceMs) / 60000));
    }

    /** 送れなかった訳の語 → ふつうの言葉。 */
    public static String why(String w) {
        switch (w == null ? "" : w) {
            case "gone": return Msg.t("words.srvq_why_gone");
            case "ro": return Msg.t("words.srvq_why_ro");
            case "unsafe": return Msg.t("words.srvq_why_unsafe");
            case "stop": return Msg.t("words.srvq_why_stop");
            case "unsure": return Msg.t("words.srvq_why_unsure");
            case "nodir": return Msg.t("words.srvq_why_nodir");
            case "none": return Msg.t("words.srvq_why_none");
            case "noq": return Msg.t("words.srvq_why_noq");
            case "nohint": return Msg.t("words.srvq_why_nohint");
            case "slow": return Msg.t("words.srvq_why_slow");
            case "deelev": return Msg.t("words.srvq_why_deelev");
            case "badopt": return Msg.t("words.srvq_why_badopt");
            case "dialog": return Msg.t("words.srvq_why_dialog");   // （サーバー）
            case "pcwait": return Msg.t("words.srvq_why_pcwait");
            case "untrusted": return Msg.t("words.srvq_why_untrusted");
            case "copy": return Msg.t("words.srvq_why_copy");
            case "running": return Msg.t("words.srvq_why_running");
            case "noadd": return Msg.t("words.srvq_why_noadd");
            case "unknown": return Msg.t("words.srvq_why_unknown");
            case "pcterm": return Msg.t("words.srvq_why_pcterm");
            case "rekey": return Msg.t("words.srvq_why_rekey");
            case "inuse": return Msg.t("words.srvq_why_inuse");
            case "noresume": return Msg.t("words.srvq_why_noresume");
            case "login": return Msg.t("words.srvq_why_login");
            case "nomodel": return Msg.t("words.srvq_why_nomodel");
            default: return Msg.t("words.srvq_why_other", "w", w == null || w.isEmpty() ? "?" : w);
        }
    }

    /** csay の訳（queued・full）→ 帯の字。ほかは null（今までの字）。 */
    public static String saidNote(String word) {
        if ("queued".equals(word)) return Msg.t("words.csay_queued");
        if ("full".equals(word)) return Msg.t("words.csay_full");
        return null;
    }

    /** qed の訳 → 帯の字。now＝今すぐ送信の訳。 */
    public static String didNote(String word, boolean now) {
        return didNote(word, now ? ASK_NOW : ASK_DEL);
    }

    /** qed の訳 → 帯の字（kind＝頼んだ種類）。 */
    public static String didNote(String word, String kind) {
        switch (word == null ? "" : word) {
            case "ok": return ASK_NOW.equals(kind) ? Msg.t("words.qed_now") : ASK_STOP.equals(kind) ? Msg.t("words.qed_stop") : ASK_GO.equals(kind) ? Msg.t("words.qed_go") : Msg.t("words.qed_cancelled");
            case "gone": return Msg.t("words.qed_gone");
            case "busy": return Msg.t("words.qed_busy");
            case "no": return ASK_STOP.equals(kind) ? Msg.t("words.qed_no_stop") : Msg.t("words.qed_no");
            case "stop": return Msg.t("words.srvq_why_stop");
            case "unsafe": return Msg.t("words.srvq_why_unsafe");
            default: return Msg.t("words.pc_error", "w", word);
        }
    }
}
