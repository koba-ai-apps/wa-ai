package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Objects;
import java.util.Set;

/**
 * CLI の会話の「送れる」の覚えと、送れない間の文の預かり。
 * サーバーは印 b（今送れる）を会話の様子で付け外しする（道具の実行待ちの途中は外れ、番の終わりで付く）＝そのまま入力欄に写すと出たり消えたりする。
 * - 覚え: この接続（PC・道・接続の番が同じ間）で一度でも印 b が付いた CLI の会話は、印 b が外れても送れる会話として入力欄を出し続ける（Item.waiting を立てる）。
 *   接続・PC・道が替わったら捨てる（印 b が一度も付かない会話＝対話の会話・済んだ会話には出さない）。
 * - 預かり: 印 b が外れている間に送った文はサーバーへ送らず、会話ごとに 1 つだけここで預かる。印 b が付いたら送る（SEND）・HOLD_MAX_MS たっても付かなければ欄へ戻す（BACK）。
 * 主のスレッドだけで触る（画面と担当の毎秒の見回りと一覧の受け取りは、どれも主のスレッド）。
 */
public final class CliKeep {
    /** 預かってから、印 b が付かないまま欄へ戻すまで（10 分）。 */
    public static final long HOLD_MAX_MS = 10 * 60 * 1000L;
    /** 預かりの差し替えの 2 回押し: 1 回目から 0.4 秒は押しても決めない・3 秒たったら 1 回目に戻る（UI の決まり の確認は 2 回押し）。 */
    public static final long ARM_MIN_MS = 400, ARM_MAX_MS = 3000;

    /** 欄の下に出す字（預かっている間）。 */
    public static String WAIT_NOTE() {
        return Msg.t("cli.wait_note");
    }
    /** 10 分たっても送れなかった時の帯の字。 */
    public static String GIVE_UP_NOTE() {
        return Msg.t("cli.give_up");
    }
    /** 接続が替わって預かりをやめた時の帯の字。 */
    public static String LOST_NOTE() {
        return Msg.t("cli.lost");
    }

    /** 預かっている 1 件。 */
    public static final class Held {
        public final String pc, lid, text;
        public final long at;

        Held(String pc, String lid, String text, long at) {
            this.pc = pc;
            this.lid = lid;
            this.text = text;
            this.at = at;
        }
    }

    /** step の答え。NONE＝預かりが無い・KEEP＝待つ・SEND＝今送る・BACK＝やめて欄へ戻す。 */
    public enum Step { NONE, KEEP, SEND, BACK }

    private String pc;
    private int which = -1, conn = -1;
    private boolean scoped;
    private final Set<String> kept = new HashSet<>();
    private final LinkedHashMap<String, Held> held = new LinkedHashMap<>();

    /**
     * 一覧を受けた時（主のスレッド）。PC・道・接続の番が替わった（または clisay を言わない＝sayOk が偽）なら覚えと預かりを捨てる（捨てた預かりを返す＝呼んだ側が欄・書きかけへ戻す）。
     * そのうえで、items のうち一度でも送れた（cliSay が立った）会話は覚え、今は印 b の外れた同じ CLI の会話（印 o の担当 claude・印 l でない）に
     * 閲覧のみを外して cliSay と waiting を立てる。一覧に無い会話の覚えは捨てる。
     */
    public List<Held> apply(String pc, int which, int conn, List<Conv.Item> items, boolean sayOk) {
        return apply(pc, which, conn, items, sayOk, false);
    }

    /**
     * qbOk＝考え中の裏の会話にも送ってよいサーバー。一度でも送れた会話の印 b が外れていても、預かり（waiting）にせず
     * 送れるカード（cliQb）のまま＝スマホは預からずサーバーへすぐ送る（Claude Code が預かって作業の区切りで読む）。許可・質問のフックの問いの間（hookAsk）は今まで通り預かり。
     */
    public List<Held> apply(String pc, int which, int conn, List<Conv.Item> items, boolean sayOk, boolean qbOk) {
        List<Held> lost = new ArrayList<>();
        if (!scoped || !Objects.equals(this.pc, pc) || this.which != which || this.conn != conn || !sayOk) {
            kept.clear();
            lost.addAll(held.values());
            held.clear();
            this.pc = pc;
            this.which = which;
            this.conn = conn;
            scoped = true;
        }
        if (!sayOk || items == null) return lost;
        Set<String> present = new HashSet<>();
        for (Conv.Item it : items) {
            present.add(it.lid);
            if (it.cliSay) kept.add(it.lid);
            else if (kept.contains(it.lid) && it.ro && !it.agent && !it.live && "claude".equals(it.src) && !it.sendMark) {
                it.ro = false;
                it.cliSay = true;
                if (qbOk && !it.hookAsk) it.cliQb = true;
                else it.waiting = true;
            }
        }
        kept.retainAll(present);
        return lost;
    }

    /** この会話は、この接続で一度でも送れた（覚えている）。 */
    public boolean kept(String lid) {
        return kept.contains(lid);
    }

    /** 預かる（その会話に既に預かりがあれば何もせず偽＝差し替えは replace で確かめてから）。 */
    public boolean hold(String lid, String text, long now) {
        if (lid == null || text == null || text.isEmpty() || held.containsKey(lid)) return false;
        held.put(lid, new Held(pc, lid, text, now));
        return true;
    }

    /** 預かっている文を差し替える（時刻も数え直す）。預かりが無ければ偽。 */
    public boolean replace(String lid, String text, long now) {
        if (lid == null || text == null || text.isEmpty() || !held.containsKey(lid)) return false;
        held.put(lid, new Held(pc, lid, text, now));
        return true;
    }

    public Held held(String lid) {
        return lid == null ? null : held.get(lid);
    }

    /** 預かりを外して返す（無ければ null）。 */
    public Held drop(String lid) {
        return lid == null ? null : held.remove(lid);
    }

    /** 預かりが 1 件でもある（裏へ回っても担当を止めない）。 */
    public boolean holding() {
        return !held.isEmpty();
    }

    /** 接続・PC を替えた・担当を作り直した時に全部捨てる（預かりは返す）。 */
    public List<Held> clear() {
        List<Held> lost = new ArrayList<>(held.values());
        held.clear();
        kept.clear();
        scoped = false;
        return lost;
    }

    /**
     * 預かりの判断（毎秒・一覧が替わるたび）。it＝その会話のカード（一覧に無ければ null）・boardState＝その会話のパネルの様子（見ていなければ null）。
     * 印 b が付いた（cliSay かつ sendMark）らすぐ SEND・しまった／読めないか HOLD_MAX_MS を過ぎたら BACK・それ以外は KEEP。
     */
    public Step step(String lid, Conv.Item it, String boardState, long now) {
        Held h = held(lid);
        if (h == null) return Step.NONE;
        if (now - h.at > HOLD_MAX_MS) return Step.BACK;
        if ("gone".equals(boardState) || "bad".equals(boardState)) return Step.BACK;
        if (it != null && it.cliSay && it.sendMark) return Step.SEND;
        return Step.KEEP;
    }

    /** 預かった文を欄へ戻す時の字（欄に書きかけがあれば預かった文の後ろに空白 1 つで足す）。 */
    public static String back(String heldText, String field) {
        String h = heldText == null ? "" : heldText;
        String f = field == null ? "" : field;
        return f.trim().isEmpty() ? h : h + " " + f;
    }

    /** 差し替えの 2 回押し: 0＝1 回目（今押した時刻を覚える）・1＝早すぎる（0.4 秒未満・無視）・2＝決める。armedAt が 0 以下・3 秒を過ぎていれば 0。 */
    public static int arm(long armedAt, long now) {
        if (armedAt <= 0 || now - armedAt > ARM_MAX_MS) return 0;
        return now - armedAt < ARM_MIN_MS ? 1 : 2;
    }
}
