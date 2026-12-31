package io.github.kobaaiapps.waai.core;

/**
 * 同じ PC につないでいた別のスマホと分かれた時の知らせ（Android に頼らない・試験できる）。
 * - サーバーの mates の行＝今この PC につながっている別の端末の名前と役（v＝映している・i＝1 分の内に操作した・-＝どちらでもない）。
 *   接続ごとの caps の後は、mates の行が来るまで「誰もいない」と見る（サーバーは誰もいないままなら送らない）。
 * - 自分が PC を替えた（switched）: 前の PC で映していた・操作していた端末を「残してきた」に（前の PC へ戻すボタン付き）。
 *   今の PC の並びを聞いて SETTLE_MS 経つまでは出さない（並びの行は鍵の後の見回りで来る＝ちらつかない）。
 * - 裏へ回るスマホはサーバーへ rest 1 を言い、サーバーは少しの間そのスマホを役 s で並びに残す＝s から消えても知らせない。
 * - 同じ PC で映していた・操作していた端末が並びから消えた: 「つながっていない」。GONE_GRACE_MS の内に戻れば出さない
 *   （そのスマホの道の切り替え・つなぎ直しの間・「一瞬の失敗では出さない」）。行き先は分からない。
 * - 並びに入った端末の知らせは消す（一緒になった）・✕ で消す・古くなったら消える（残した LEFT_MS・つながっていない GONE_MS）。
 */
public final class Mates {
    public static final long LEFT_MS = 10 * 60 * 1000L, GONE_MS = 3 * 60 * 1000L;
    public static final long SETTLE_MS = 1500, GONE_GRACE_MS = 12000;
    /** サーバーの mates の行に載せる名前の形（keys.json の端末の名前）。 */
    public static final java.util.regex.Pattern DEV = java.util.regex.Pattern.compile("[A-Za-z0-9_.-]{1,32}");
    /** 役: v＝映している・i＝操作した・-＝どちらでもない・s＝裏へ回った（休み・サーバーが少しの間だけ並びに残す）。s と - は知らせない。 */
    static final java.util.regex.Pattern ROLE = java.util.regex.Pattern.compile("v|i|vi|-|s");

    /** 知らせる役か（映していた・操作していた）。 */
    static boolean active(String role) {
        return role.contains("v") || role.contains("i");
    }

    /** 1つの知らせ。left＝自分が離れて残してきた（相手は pcId の PC のまま）・false＝相手がこの PC からいなくなった。 */
    public static final class Note {
        public final String dev, role, pcId, pcLabel;
        public final boolean left;
        public final long at;

        Note(String dev, String role, String pcId, String pcLabel, boolean left, long at) {
            this.dev = dev;
            this.role = role;
            this.pcId = pcId;
            this.pcLabel = pcLabel;
            this.left = left;
            this.at = at;
        }

        /** 映していた（でなければ操作していた）。 */
        public boolean viewing() {
            return role.contains("v");
        }

        @Override
        public String toString() {
            return (left ? "残した " : "いない ") + dev + ":" + role + (left ? "→" + pcId + "(" + pcLabel + ")" : "");
        }
    }

    private final java.util.LinkedHashMap<String, Note> notes = new java.util.LinkedHashMap<>();
    private java.util.Map<String, String> here = java.util.Collections.emptyMap();
    private long knownAt = -1;   // 今の接続の並びが分かった時刻（-1＝まだ）

    /** 今の PC につながっている別の端末と役（写し・まだ分からなければ空）。 */
    public synchronized java.util.Map<String, String> here() {
        return here;
    }

    /**
     * 新しい接続の caps を受けた（サーバーが mates を言わない古い物も）＝並びは「誰もいない」から数え直す
     * （前の接続の並びを持ち越さない＝その間にいなくなったスマホを持ち続けない）。
     */
    public synchronized void known(long now) {
        knownAt = now;
        here = java.util.Collections.emptyMap();
    }

    /** mates の行が来た（今の PC の別の端末）。並びに入った端末の知らせは消し、映していた・操作していて消えた端末は「いない」に。 */
    public synchronized void mates(java.util.Map<String, String> devs, long now) {
        java.util.Map<String, String> was = knownAt < 0 ? java.util.Collections.<String, String>emptyMap() : here;
        if (knownAt < 0) knownAt = now;
        here = java.util.Collections.unmodifiableMap(new java.util.TreeMap<>(devs));
        for (java.util.Iterator<Note> it = notes.values().iterator(); it.hasNext(); ) {
            if (devs.containsKey(it.next().dev)) it.remove();
        }
        for (java.util.Map.Entry<String, String> e : was.entrySet()) {
            if (!devs.containsKey(e.getKey()) && active(e.getValue())) {
                notes.remove(e.getKey());
                notes.put(e.getKey(), new Note(e.getKey(), e.getValue(), null, null, false, now));
            }
        }
    }

    /** 今の接続が切れた（同じ PC へのつなぎ直しも）＝並びは分からない（次の caps・mates まで「残した」は出さない）。 */
    public synchronized void down() {
        knownAt = -1;
        here = java.util.Collections.emptyMap();
    }

    /**
     * 自分が PC を替えた（was＝前の PC の並び・oldId＝前の PC のカードの id（1台目は PcStore.MAIN）・oldLabel＝その名前）。
     * 前の知らせは全部捨て（自分が動いた）、前の PC で映していた・操作していた端末を「残してきた」に。
     */
    public synchronized void switched(java.util.Map<String, String> was, String oldId, String oldLabel, long now) {
        notes.clear();
        for (java.util.Map.Entry<String, String> e : was.entrySet()) {
            if (active(e.getValue())) notes.put(e.getKey(), new Note(e.getKey(), e.getValue(), oldId, oldLabel, true, now));
        }
        here = java.util.Collections.emptyMap();
        knownAt = -1;
    }

    /** ✕: その端末の知らせを消す。 */
    public synchronized void dismiss(String dev) {
        notes.remove(dev);
    }

    /**
     * 出す知らせ（新しい順）。古い物は捨てる。「残した」は今の PC の並びが分かって SETTLE_MS 経ってから・並びにいない時だけ。
     * 「いない」は GONE_GRACE_MS 経ってから（その間に戻れば mates が消す）。
     */
    public synchronized java.util.List<Note> shown(long now) {
        java.util.List<Note> l = new java.util.ArrayList<>();
        for (java.util.Iterator<Note> it = notes.values().iterator(); it.hasNext(); ) {
            Note n = it.next();
            if (now - n.at >= (n.left ? LEFT_MS : GONE_MS) || now < n.at) {
                it.remove();
                continue;
            }
            if (n.left && (knownAt < 0 || now - knownAt < SETTLE_MS)) continue;
            // 自分の道が切れている間・つなぎ直して並びを聞くまで（SETTLE_MS）は分からない
            if (!n.left && (now - n.at < GONE_GRACE_MS || knownAt < 0 || now - knownAt < SETTLE_MS)) continue;
            if (here.containsKey(n.dev)) continue;
            l.add(0, n);
        }
        return l;
    }

    /** 次に shown が替わりうる時刻までの ms（画面が待つ・無ければ -1）。 */
    public synchronized long nextChange(long now) {
        long best = -1;
        for (Note n : notes.values()) {
            long[] ts = {n.at + (n.left ? LEFT_MS : GONE_MS), knownAt >= 0 ? knownAt + SETTLE_MS : -1, n.left ? -1 : n.at + GONE_GRACE_MS};
            for (long t : ts) if (t > now && (best < 0 || t - now < best)) best = t - now;
        }
        return best;
    }

    /** mates の行の中身（"-"＝誰もいない・"a:v,b:i"）→ 名前と役。形が違えば null（読み飛ばす）。 */
    public static java.util.Map<String, String> parse(String s) {
        java.util.Map<String, String> out = new java.util.TreeMap<>();
        if (s == null) return null;
        if (s.equals("-")) return out;
        String[] p = s.split(",", -1);
        if (p.length > 16) return null;
        for (String d : p) {
            int c = d.lastIndexOf(':');
            if (c <= 0) return null;
            String n = d.substring(0, c), r = d.substring(c + 1);
            if (!DEV.matcher(n).matches() || !ROLE.matcher(r).matches() || out.containsKey(n)) return null;
            out.put(n, r);
        }
        return out;
    }

    /** 知らせの文（「x7pro は 自宅 を映したまま」「f7（操作していた）がこの PC につながっていません」）。 */
    public static String text(Note n) {
        String role = n.viewing() ? Msg.t("mate.role_view") : Msg.t("mate.role_op");
        if (n.left) return Msg.t(n.viewing() ? "mate.left_view" : "mate.left_op", "dev", n.dev, "pc", n.pcLabel);
        return Msg.t("mate.gone", "dev", n.dev, "role", role);
    }
}
