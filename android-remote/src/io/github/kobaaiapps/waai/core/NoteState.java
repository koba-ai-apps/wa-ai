package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * 通知の「出す・消す・まとめる・鳴らす」の決まり（Android に頼らない・試験できる）。
 * - 同じ事は 1 回: 出した通知の表（PC のカード×id）を持ち、再接続・サーバーの再起動・スナップショットで同じ id は 2 度鳴らさない。
 *   サーバーが「消えた」（nx）と言った・今の全部の送り終え（ne）に無かった物は表から外す＝同じ id がまた出れば新しい事として鳴る。
 * - 鳴るのは SOUND_GAP_MS に 1 回: その間の 2 つ目からは音なし（出しはする）。
 * - 2 件以上同時に出ている間はまとめの 1 件（Act 'S'）を添える（1 件以下は消す）。
 * 呼び手（NoteWatch・Android の通知）が Act を実行する。時刻は呼び手が渡す（試験できる）。
 * - 出さない・音を付けないの決めもここ（apply に画面の様子を渡す）。今開いている会話の通知は表に入れるだけで出さない
 *   （隠した物＝Act 'H'・音の数えを進めない・まとめの数と hasConv に入れない）・会話を開いたら出している通知を隠す（hide）・
 *   同じ PC を見ている間の許可待ち・返事待ちは音なし。
 * - ① 同じ会話の許可待ち・返事待ちは 1 つの通知に束ねる（鍵＝PC＋lid＋種類の組＝{@link #bundle}・
 *   中身の更新は静かに・音と帯は束ねごとに 1 回まで）。② 利用者が払った通知（{@link #dismiss}）は、同じ id では再び出さない（題が変わっただけで出し直さない）。
 *   ③ 画面が前の間は、別の会話・別の PC の許可待ち・返事待ち・止まったも音と帯にせず、通知の一覧へ静かに積むだけ（{@link NoteOpen#quiet}）。
 */
public final class NoteState {
    public static final long SOUND_GAP_MS = 60_000;
    public static final int MAX = 200;

    /**
     * 呼び手がすること: P＝この通知を出す（sound＝音と振動を付ける）・C＝この通知を消す・S＝まとめを出す（text が null ならまとめを消す）・
     * H＝表に入れた・書き換えただけ（出さない＝覚えを書き直すだけ）。
     */
    public static final class Act {
        public final char type;
        public final String key, pc;
        public final Note.Item item;
        public final boolean sound;
        public final String text;

        Act(char type, String key, String pc, Note.Item item, boolean sound, String text) {
            this.type = type;
            this.key = key;
            this.pc = pc;
            this.item = item;
            this.sound = sound;
            this.text = text;
        }
    }

    private static final class Rec {
        final String pc;
        Note.Item item;
        boolean hidden;   // 出していない（開いている会話の物・開いた会話の物）
        boolean dismissed;   // 利用者が通知を払った（同じ id では出し直さない）
        boolean sounded;     // この物で音と帯を出した（同じ束ねでは 2 度目を鳴らさない）

        Rec(String pc, Note.Item item) {
            this.pc = pc;
            this.item = item;
        }
    }

    private final LinkedHashMap<String, Rec> shown = new LinkedHashMap<>();   // カード×id → 出した通知（古い順）
    private final Map<String, Set<String>> snap = new HashMap<>();             // PC のカード → 今の接続のスナップショットで来た id
    private long lastSound = Long.MIN_VALUE / 2;

    public static String key(String pc, String id) {
        return pc + "/" + id;
    }

    /**
     * 通知の鍵（束ね）。会話の番号がある物は PC＋lid＋種類の組（許可待ちと返事待ちは同じ組 pa＝1 つの通知）・無い物（ログイン切れ等）は PC×id。
     * 同じ会話で問いが替わっても（id が替わっても）同じ通知へ書き換わる。
     */
    public static String bundle(String pc, Note.Item it) {
        if (it.lid.isEmpty()) return key(pc, it.id);
        String cls = Note.PERM.equals(it.kind) || Note.ASK.equals(it.kind) ? "pa" : it.kind;
        return pc + "/" + it.lid + "#" + cls;
    }

    private boolean visible(Rec r) {
        return !r.hidden && !r.dismissed;
    }

    /** その束ねの今の出し物（出ている物のうち一番新しく出始めた物・同じなら後から来た物）。無ければ null。 */
    private Rec best(String bk, String pc) {
        Rec b = null;
        for (Rec r : shown.values()) {
            if (!r.pc.equals(pc) || !visible(r) || !bundle(pc, r.item).equals(bk)) continue;
            if (b == null || r.item.since >= b.item.since) b = r;
        }
        return b;
    }

    /** その束ねの通知を出し直す（出ている物があれば P・無ければ C）。 */
    private Act refresh(String bk, String pc, boolean sound) {
        Rec b = best(bk, pc);
        return b == null ? new Act('C', bk, pc, null, false, null) : new Act('P', bk, pc, b.item, sound, null);
    }

    /** その束ねの、r 以外に出ている（隠していない・払われていない）物があるか。 */
    private boolean mateVisible(String bk, String pc, Rec r) {
        for (Rec o : shown.values()) if (o != r && o.pc.equals(pc) && visible(o) && bundle(pc, o.item).equals(bk)) return true;
        return false;
    }

    /** その束ねで、もう音と帯を出したか（払われた物・隠した物も含む）。 */
    private boolean bundleSounded(String bk, String pc, Rec r) {
        for (Rec o : shown.values()) if (o != r && o.sounded && o.pc.equals(pc) && bundle(pc, o.item).equals(bk)) return true;
        return false;
    }

    /** その PC につながった（次の ne までに来た id が今の全部）。 */
    public synchronized void connected(String pc) {
        snap.put(pc, new HashSet<String>());
    }

    private boolean viewFront;           // 画面が前か・見ている PC のカード・開いている会話（view で置く）
    private String viewPc, viewLid;

    /** 画面の様子を置く（画面が前に出た・離れた・会話を開いた・閉じた）。apply（3 つの引数）がこれで出さない・音なしを決める。 */
    public synchronized void view(boolean front, String pc, String lid) {
        viewFront = front;
        viewPc = pc;
        viewLid = lid;
    }

    /** サーバーの 1 行を適用して、呼び手がすることを返す（画面の様子は view で置いた物）。 */
    public synchronized List<Act> apply(String pc, Note.Msg m, long nowMs) {
        return apply(pc, m, nowMs, viewFront, viewPc, viewLid);
    }

    /**
     * 画面の様子（front＝前・viewPc＝見ている PC のカード・viewLid＝開いている会話・一覧なら null）付き。
     * 開いている会話の物は出さない（NoteOpen.suppress）・同じ PC を見ている間の許可待ち・返事待ちは音なし（NoteOpen.quiet）。どちらも音の数えを進めない。
     */
    public synchronized List<Act> apply(String pc, Note.Msg m, long nowMs, boolean front, String viewPc, String viewLid) {
        List<Act> out = new ArrayList<>();
        if (m == null) return out;
        if (m.type == 't') {
            Set<String> s = snap.get(pc);
            if (s != null) s.add(m.id);
            String k = key(pc, m.id);
            Rec r = shown.get(k);
            if (r == null) {
                r = new Rec(pc, m.item);
                shown.put(k, r);
                if (NoteOpen.suppress(front, viewPc, viewLid, pc, m.item.lid)) {
                    r.hidden = true;   // 表には入れる＝同じ物を後で鳴らし直さない・未読の印は画面が出す
                    out.add(new Act('H', k, pc, m.item, false, null));
                } else {
                    String bk = bundle(pc, m.item);
                    // 同じ束ね（同じ会話の許可待ち・返事待ち）に出ている物があれば、その通知を静かに書き換えるだけ・音と帯は束ねごとに 1 回まで
                    boolean sound = !mateVisible(bk, pc, r) && !bundleSounded(bk, pc, r)
                            && !NoteOpen.quiet(front, viewPc, pc, m.item.kind) && nowMs - lastSound >= SOUND_GAP_MS;
                    if (sound) {
                        lastSound = nowMs;
                        r.sounded = true;
                    }
                    out.add(refresh(bk, pc, sound));
                }
                trim(out);
            } else if (!r.item.equals(m.item)) {
                String before = bundle(pc, r.item);
                r.item = m.item;
                if (r.hidden || r.dismissed) {
                    out.add(new Act('H', k, pc, m.item, false, null));   // 題が変わっただけ＝出さない（隠した物は隠したまま・払われた物は出し直さない）
                } else {
                    String bk = bundle(pc, m.item);
                    out.add(refresh(bk, pc, false));   // 静かに書き換える
                    if (!before.equals(bk)) out.add(refresh(before, pc, false));
                }
            }
        } else if (m.type == 'x') {
            String k = key(pc, m.id);
            Rec old = shown.remove(k);
            if (old != null) out.add(refresh(bundle(pc, old.item), pc, false));   // 束ねの他の物が残れば、その物の通知へ書き換え・無ければ消す
        } else if (m.type == 'e') {
            Set<String> s = snap.remove(pc);
            if (s != null) {
                Set<String> gone = new java.util.LinkedHashSet<>();
                for (Iterator<Map.Entry<String, Rec>> it = shown.entrySet().iterator(); it.hasNext(); ) {
                    Map.Entry<String, Rec> e = it.next();
                    if (e.getValue().pc.equals(pc) && !s.contains(e.getValue().item.id)) {
                        gone.add(bundle(pc, e.getValue().item));
                        it.remove();
                    }
                }
                for (String bk : gone) out.add(refresh(bk, pc, false));
            }
        }
        if (!out.isEmpty()) out.add(summary());
        return out;
    }

    /** PC のカードが無くなった・監視を切った: その PC の通知を全部消す（pc が null なら全部）。 */
    public synchronized List<Act> drop(String pc) {
        List<Act> out = new ArrayList<>();
        Set<String> seen = new java.util.HashSet<>();
        for (Iterator<Map.Entry<String, Rec>> it = shown.entrySet().iterator(); it.hasNext(); ) {
            Map.Entry<String, Rec> e = it.next();
            if (pc == null || e.getValue().pc.equals(pc)) {
                String bk = bundle(e.getValue().pc, e.getValue().item);
                if (seen.add(bk)) out.add(new Act('C', bk, e.getValue().pc, null, false, null));
                it.remove();
            }
        }
        if (pc == null) snap.clear();
        else snap.remove(pc);
        if (!out.isEmpty()) out.add(summary());
        return out;
    }

    /** 上限を越えたら古い物から表だけ外す（通知は消さない＝画面の上の物は残る）。 */
    private void trim(List<Act> out) {
        while (shown.size() > MAX) {
            Iterator<String> it = shown.keySet().iterator();
            it.next();
            it.remove();
        }
    }

    private Act summary() {
        int[] n = new int[5];
        int all = 0;
        Map<String, Rec> top = new LinkedHashMap<>();   // 束ねは 1 件と数える（出し物の種類で）
        for (Rec r : shown.values()) {
            if (!visible(r)) continue;   // 出していない物（隠した・払われた）は数えない
            String bk = bundle(r.pc, r.item);
            Rec b = top.get(bk);
            if (b == null || r.item.since >= b.item.since) top.put(bk, r);
        }
        for (Rec r : top.values()) {
            all++;
            switch (r.item.kind) {
                case Note.PERM:
                    n[0]++;
                    break;
                case Note.ASK:
                    n[1]++;
                    break;
                case Note.STOP:
                    n[2]++;
                    break;
                case Note.QFAIL:
                    n[4]++;
                    break;
                default:
                    n[3]++;
            }
        }
        return new Act('S', null, null, null, false, all >= 2 ? Note.summary(n[0], n[1], n[2], n[3], n[4]) : null);
    }

    /** 出している通知の数。 */
    public synchronized int size() {
        return shown.size();
    }

    public synchronized boolean has(String pc, String id) {
        return shown.containsKey(key(pc, id));
    }

    /** その PC・その会話（lid・"" はどれか lid の無い物）の通知を出している（通知から来た行き先の確かめ＝ほかのアプリが作った行き先を受けない）。 */
    public synchronized boolean hasConv(String pc, String lid) {
        for (Rec r : shown.values()) if (visible(r) && r.pc.equals(pc) && r.item.lid.equals(lid)) return true;   // 隠した物・払われた物は出していない
        return false;
    }

    /**
     * その PC・その会話を開いた＝出しているその会話の通知を消す（表には残す＝同じ物を鳴らし直さない・まとめの数から外す）。
     * lid の無い通知（ログイン切れ等）は消さない。
     */
    public synchronized List<Act> hide(String pc, String lid) {
        List<Act> out = new ArrayList<>();
        if (pc == null || lid == null || lid.isEmpty()) return out;
        Set<String> seen = new java.util.LinkedHashSet<>();
        for (Map.Entry<String, Rec> e : shown.entrySet()) {
            Rec r = e.getValue();
            if (!r.hidden && r.pc.equals(pc) && r.item.lid.equals(lid)) {
                r.hidden = true;
                if (!r.dismissed) seen.add(bundle(pc, r.item));
            }
        }
        for (String bk : seen) out.add(new Act('C', bk, pc, null, false, null));
        if (!out.isEmpty()) out.add(summary());
        return out;
    }

    /**
     * 利用者が通知を払った（スワイプ・すべて消去）。その束ねの物は払われた印を付け、同じ id では出し直さない
     * （題が変わっても・つなぎ直しても。新しい問い＝新しい id だけが出る）。出している物が減るのでまとめを書き直す。
     */
    public synchronized List<Act> dismiss(String pc, String bk) {
        List<Act> out = new ArrayList<>();
        if (pc == null || bk == null) return out;
        boolean any = false;
        for (Rec r : shown.values()) {
            if (r.pc.equals(pc) && !r.dismissed && bundle(pc, r.item).equals(bk)) {
                r.dismissed = true;
                any = true;
            }
        }
        if (any) out.add(summary());
        return out;
    }

    // ---- 覚え（サービスが落ちて戻っても同じ物を鳴らし直さない）

    public synchronized String export() {
        StringBuilder b = new StringBuilder();
        for (Map.Entry<String, Rec> e : shown.entrySet()) {
            Note.Item i = e.getValue().item;
            b.append(e.getValue().pc.replace('\t', ' ').replace('\n', ' ')).append('\t').append(i.id).append('\t').append(i.kind).append('\t')
                    .append(i.lid.isEmpty() ? "-" : i.lid).append('\t').append(i.since).append('\t')
                    .append(i.title.replace('\t', ' ').replace('\n', ' '))
                    .append(flags(e.getValue())).append('\n');   // 隠した物だけ 7 つ目の欄・払われた物 d・音を出した物 s も
        }
        return b.toString();
    }

    private static String flags(Rec r) {
        String f = (r.hidden ? "h" : "") + (r.dismissed ? "d" : "") + (r.sounded ? "s" : "");
        return f.isEmpty() ? "" : "\t" + f;
    }

    public synchronized void load(String s) {
        shown.clear();
        if (s == null) return;
        for (String ln : s.split("\n")) {
            String[] p = ln.split("\t", 7);
            if (p.length < 6 || p[1].isEmpty()) continue;
            Note.Msg m = Note.parse("nt " + p[1] + " " + p[2] + " " + p[3] + " . " + p[4]);
            if (m == null || m.item == null) continue;
            Rec r = new Rec(p[0], new Note.Item(p[1], p[2], m.item.lid, p[5], m.item.since));
            r.hidden = p.length == 7 && p[6].indexOf('h') >= 0;
            r.dismissed = p.length == 7 && p[6].indexOf('d') >= 0;
            r.sounded = p.length == 7 && p[6].indexOf('s') >= 0;
            shown.put(key(p[0], p[1]), r);
        }
    }
}
