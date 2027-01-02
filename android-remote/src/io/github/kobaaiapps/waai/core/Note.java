package io.github.kobaaiapps.waai.core;

import java.util.regex.Pattern;

/**
 * 通知（PC のサーバーの監視が押し出す行）の読みと、通知に出す字（Android に頼らない）。
 * 行（署名を外した後）: 「nt &lt;id&gt; &lt;perm|ask|stop|login|qfail&gt; &lt;会話の lid|-&gt; &lt;題の base64url&gt; &lt;出始めの ms&gt;」＝出ている・「nx &lt;id&gt;」＝消えた・「ne」＝今の全部を送り終えた。
 * 形が違う行は null（読み飛ばす）。載るのは題（会話の名前）と種類だけ＝本文・問いの中身・道具の入力は来ない。
 */
public final class Note {
    private Note() {
    }

    public static final String PERM = "perm", ASK = "ask", STOP = "stop", LOGIN = "login";
    /** サーバーの預かり: 後で送る文を送れなかった・24 時間で取り消した（題は会話の名前だけ）。 */
    public static final String QFAIL = "qfail";

    private static final Pattern ID = Pattern.compile("[a-z0-9:._-]{1,40}");
    private static final Pattern LID = Pattern.compile("-|[A-Za-z0-9_.-]{1,80}");
    private static final Pattern NUM = Pattern.compile("[0-9]{1,15}");
    private static final Pattern KIND = Pattern.compile("perm|ask|stop|login|qfail");
    public static final int TITLE_MAX = 60;

    /** 出ている通知 1 つ。 */
    public static final class Item {
        public final String id, kind, lid, title;
        public final long since;

        public Item(String id, String kind, String lid, String title, long since) {
            this.id = id;
            this.kind = kind;
            this.lid = lid;
            this.title = title;
            this.since = since;
        }

        @Override
        public boolean equals(Object o) {
            if (!(o instanceof Item)) return false;
            Item x = (Item) o;
            return id.equals(x.id) && kind.equals(x.kind) && lid.equals(x.lid) && title.equals(x.title);
        }

        @Override
        public int hashCode() {
            return id.hashCode();
        }
    }

    /** 読んだ 1 行: type は 't'（出ている）・'x'（消えた）・'e'（送り終えた）。 */
    public static final class Msg {
        public final char type;
        public final Item item;   // 't' の時だけ
        public final String id;   // 't'・'x' の時

        Msg(char type, Item item, String id) {
            this.type = type;
            this.item = item;
            this.id = id;
        }
    }

    public static Msg parse(String body) {
        if (body == null) return null;
        String[] p = body.split(" ", -1);
        if (p.length == 1 && p[0].equals("ne")) return new Msg('e', null, null);
        if (p.length == 2 && p[0].equals("nx") && ID.matcher(p[1]).matches()) return new Msg('x', null, p[1]);
        if (p.length == 6 && p[0].equals("nt") && ID.matcher(p[1]).matches() && KIND.matcher(p[2]).matches()
                && LID.matcher(p[3]).matches() && NUM.matcher(p[5]).matches()) {
            String t = Conv.text(p[4]);
            if (t == null) return null;
            return new Msg('t', new Item(p[1], p[2], p[3].equals("-") ? "" : p[3], clean(t), Long.parseLong(p[5])), p[1]);
        }
        return null;
    }

    /** 題から制御文字・改行を外し、長ければ切る（通知に出す字）。 */
    static String clean(String t) {
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < t.length() && b.length() < TITLE_MAX; i++) {
            char c = t.charAt(i);
            b.append(c < 0x20 || c == 0x7f ? ' ' : c);
        }
        return b.toString().trim();
    }

    /** 通知の見出し（種類の短い言葉）。 */
    public static String head(String kind) {
        switch (kind) {
            case PERM:
                return io.github.kobaaiapps.waai.core.Msg.t("notify.perm");
            case ASK:
                return io.github.kobaaiapps.waai.core.Msg.t("notify.ask");
            case STOP:
                return io.github.kobaaiapps.waai.core.Msg.t("notify.stop");
            case QFAIL:
                return io.github.kobaaiapps.waai.core.Msg.t("notify.qfail");
            default:
                return io.github.kobaaiapps.waai.core.Msg.t("list.login_expired");
        }
    }

    /** 通知の中身（会話の名前と一言）。鍵・本文は載せない。 */
    public static String body(Item it) {
        String dt = Conv.displayTitle(it.title);   // 頭の絵文字と終わりの「＠略名」は表示だけ外す
        String t = dt.isEmpty() ? "" : io.github.kobaaiapps.waai.core.Msg.t("notify.q", "t", dt);
        switch (it.kind) {
            case PERM:
                return io.github.kobaaiapps.waai.core.Msg.t("notify.body_perm", "t", t);
            case ASK:
                return io.github.kobaaiapps.waai.core.Msg.t("notify.body_ask", "t", t);
            case STOP:
                return io.github.kobaaiapps.waai.core.Msg.t("notify.body_stop", "t", t);
            case QFAIL:
                return io.github.kobaaiapps.waai.core.Msg.t("notify.body_qfail", "t", t);
            default:
                return io.github.kobaaiapps.waai.core.Msg.t("notify.body_login", "t", dt);
        }
    }

    /** 同時に 2 件以上ある時のまとめの字（「許可待ち 1・返事待ち 2」）。 */
    public static String summary(int perm, int ask, int stop, int login) {
        return summary(perm, ask, stop, login, 0);
    }

    /** 同上（qfail＝後で送る文を送れなかった数も）。 */
    public static String summary(int perm, int ask, int stop, int login, int qfail) {
        StringBuilder b = new StringBuilder();
        String[] w = {io.github.kobaaiapps.waai.core.Msg.t("notify.perm"), io.github.kobaaiapps.waai.core.Msg.t("notify.ask"), io.github.kobaaiapps.waai.core.Msg.t("notify.s_stop"), io.github.kobaaiapps.waai.core.Msg.t("list.login_expired"), io.github.kobaaiapps.waai.core.Msg.t("notify.s_qfail")};
        int[] n = {perm, ask, stop, login, qfail};
        for (int i = 0; i < 5; i++) {
            if (n[i] == 0) continue;
            if (b.length() > 0) b.append(io.github.kobaaiapps.waai.core.Msg.t("usage.sep"));
            b.append(w[i]).append(' ').append(n[i]);
        }
        return b.toString();
    }
}
