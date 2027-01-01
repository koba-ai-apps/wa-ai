package io.github.kobaaiapps.waai.core;

/**
 * CLI の会話へ送った文を、サーバーの答え（csaid）を待たずに会話の流れの一番下へすぐ出す。
 * 送っている間は薄く・ok で普通・断られた（ok 以外の語・時間切れ）ら消す（訳は帯へ）。
 * 本物の流れ（サーバーが会話の記録から送る cb の u）に自分の発言が来たら、重ならないよう消す＝送った後の u の塊が 1 つでも来たら終わり。
 * 来ないまま KEEP_MS たったら消す（流れの外の様子で送っただけの時）。1 件だけ持つ（サーバーは同時に 1 本しか送らせない）。主のスレッドだけで触る。
 */
public final class CliEcho {
    /** ok の後、本物の流れが来なくても残す長さ。 */
    public static final long KEEP_MS = 60_000;
    /** 答え（csaid）を待つ間に出す長さの上限（Turn.ANSWER_WAIT_MS の少し先まで・それを越えたら担当が時間切れにする）。 */
    public static final long SENDING_MAX_MS = Turn.ANSWER_WAIT_MS + 5_000;

    private String lid, text;
    private int gen;
    private long baseSeq, sentAt, okAt = -1;

    /** 送った（パネル bd の今の最後の塊の後に出す）。bd がパネルを持たない（番が来ていない）なら何もしない。 */
    public void sent(String lid, String text, Conv.Board bd, long now) {
        if (lid == null || text == null || text.isEmpty() || bd == null || bd.gen < 0 || !lid.equals(bd.lid)) return;
        this.lid = lid;
        this.text = text;
        this.gen = bd.gen;
        this.baseSeq = bd.lastSeq();
        this.sentAt = now;
        this.okAt = -1;
    }

    /** サーバーが ok と答えた（その会話の物だけ）。 */
    public void ok(String lid, long now) {
        if (this.lid != null && this.lid.equals(lid)) okAt = now;
    }

    /** 断られた・時間切れ・maybe・送り直し＝消す。 */
    public void clear() {
        lid = null;
        text = null;
        okAt = -1;
    }

    /** その会話の物を消す（lid が違う物は残す）。 */
    public void clear(String lid) {
        if (this.lid != null && this.lid.equals(lid)) clear();
    }

    /** 今このパネルの一番下に出すか。終わる形（番が替わった・本物が来た・期限）になったら持ち物も捨てる。 */
    public boolean showing(Conv.Board bd, long now) {
        if (lid == null) return false;
        if (expired(now)) {
            clear();
            return false;
        }
        if (bd == null || !lid.equals(bd.lid)) return false;   // 別の会話を見ている間は出さない（期限まで残す）
        if (bd.gen != gen || realCame(bd)) {   // 流れが送り直された（始めから来る＝本物が入っている）・本物の発言が来た
            clear();
            return false;
        }
        return true;
    }

    private boolean expired(long now) {
        return okAt >= 0 ? now - okAt >= KEEP_MS : now - sentAt >= SENDING_MAX_MS;
    }

    private boolean realCame(Conv.Board bd) {
        for (int i = bd.blocks.size() - 1; i >= 0; i--) {
            Conv.Block b = bd.blocks.get(i);
            if (b.seq <= baseSeq) return false;
            if (b.kind == 'u') return true;
        }
        return false;
    }

    /** 出す字（送った文）。 */
    public String text() {
        return text;
    }

    /** サーバーの答え（ok）がまだ＝薄く出す。 */
    public boolean sending() {
        return lid != null && okAt < 0;
    }
}
