import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.OpenAnchor;
import io.github.kobaaiapps.waai.core.ReadMarks;
import io.github.kobaaiapps.waai.core.Resume;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.List;

/**
 * 会話を開いたままアプリを離れて開き直したら同じ会話（core/Resume・OpenAnchor.resume）の試験（javac と java だけ）。
 * 引数＝android-remote の場所（画面のつなぎを字で確かめる）。
 */
public class ResumeTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static final String LID = "local_00000000-0000-0000-0000-000000000001";

    public static void main(String[] a) throws Exception {
        mark();
        screen();
        removed();
        blocked();
        found();
        pc();
        lost();
        offline();
        swap();
        anchor();
        wiring(a[0]);
        System.out.println("ResumeTest: " + n + " 件 OK");
    }

    static void mark() {
        Resume.Mark m = new Resume.Mark("main", "ab12", LID, "題\nの\r2 行目");
        Resume.Mark r = Resume.load(m.save());
        eq("main", r.pc, "PC");
        eq("ab12", r.pin, "pin");
        eq(LID, r.lid, "会話");
        eq("題 の 2 行目", r.title, "題は 1 行");
        eq("", Resume.load(new Resume.Mark("p2", null, LID, null).save()).pin, "pin なし");
        StringBuilder s = new StringBuilder();
        for (int i = 0; i < 199; i++) s.append('a');
        s.append("\uD83D\uDE00xx");   // 上限をまたぐ絵文字は切らない
        eq(199, new Resume.Mark("main", "", LID, s.toString()).title.length(), "題の上限");
        eq(null, Resume.load(null), "無い");
        eq(null, Resume.load(""), "空");
        eq(null, Resume.load("main\nab\n\nt"), "会話の番号なし");
        eq(null, Resume.load("main\nab\n../x\nt"), "形の違う番号");
        eq(null, Resume.load("main\nab\n" + LID), "欄が足りない");
    }

    static void screen() {
        eq(Resume.Keep.SAVE, Resume.screen(true, false, false, LID, true, "main", "main"), "会話を出している");
        eq(Resume.Keep.SAVE, Resume.screen(true, false, false, LID, false, "main", "main"), "つなぎ直し中でも会話を出している");
        eq(Resume.Keep.SAVE, Resume.screen(true, false, false, LID, false, "main", "p2"), "別の PC でも会話を出していれば覚え直す");
        eq(Resume.Keep.FORGET, Resume.screen(true, true, false, LID, true, "main", "main"), "一覧");
        eq(Resume.Keep.FORGET, Resume.screen(true, false, true, LID, true, "main", "main"), "新しい会話の画面");
        eq(Resume.Keep.FORGET, Resume.screen(false, false, false, LID, true, "main", "main"), "トラックパッド");
        eq(Resume.Keep.AS_IS, Resume.screen(true, true, false, null, false, "main", "main"), "一覧がまだ来ていない");
        eq(Resume.Keep.AS_IS, Resume.screen(false, false, false, LID, false, "main", "main"), "会話を出せない道のトラックパッド");
        eq(Resume.Keep.FORGET, Resume.screen(true, true, false, null, false, "main", "p2"), "PC を替えた先の一覧がまだでも忘れる");
        eq(Resume.Keep.FORGET, Resume.screen(false, false, false, null, false, "main", "p2"), "会話を見ていない・PC が違う");
        eq(Resume.Keep.AS_IS, Resume.screen(true, true, false, null, false, null, "p2"), "覚えなし");
    }

    static void removed() {
        String s = new Resume.Mark("p2", "ab", LID, "題").save();
        eq(true, Resume.forPc(s, "p2"), "その PC の覚え");
        eq(false, Resume.forPc(s, "main"), "別の PC の覚え");
        eq(false, Resume.forPc(null, "p2"), "覚えなし");
    }

    static void blocked() {
        Resume.Pending p = pending();
        eq(Resume.Step.HOLD, p.next(1000, true, "main", "ab", false, false, false, false, false, false, true, false), "設定の間は PC を切り替えない");
        eq(Resume.Step.SWITCH, next(p, 2000, "main", "ab", false, false, false, false, false, false, true, false), "閉じたら切り替える");
        p = pending();
        next(p, 2000, "p2", "ab", false, false, false, false, false, false, true, true);
        eq(Resume.Step.HOLD, p.next(20_000, true, "p2", "ab", false, false, false, false, false, false, true, true), "設定の間は出せない道でも板を閉じない");
        eq(Resume.Step.WAIT, next(p, 21_000, "p2", "ab", false, false, false, false, false, false, true, true), "閉じた後は数え直す");
        eq(Resume.Step.HOLD, p.next(60_999, true, "p2", "ab", false, false, true, true, true, false, true, false), "会話があっても替えない");
        eq(Resume.Step.EXPIRED, p.next(61_000, true, "p2", "ab", false, false, true, true, true, false, true, false), "持ち時間が過ぎたら黙ってやめる");
    }

    static Resume.Pending pending() {
        return new Resume.Pending(new Resume.Mark("p2", "ab", LID, "t"), 1000);
    }

    /** now・今の PC・登録の pin・自動切り替え・答え待ち・出せる・一覧あり・会話あり・アーカイブ・アーカイブ分かった・出せない */
    static Resume.Step next(Resume.Pending p, long now, String cur, String pin, boolean auto, boolean busy, boolean ready, boolean listed,
            boolean has, boolean arch, boolean known, boolean cant) {
        return p.next(now, false, cur, pin, auto, busy, ready, listed, has, arch, known, cant);
    }

    static Resume.Step on(Resume.Pending p, long now, boolean listed, boolean has) {
        return next(p, now, "p2", "ab", false, false, listed, listed, has, false, true, false);
    }

    static void found() {
        Resume.Pending p = pending();
        eq(Resume.Step.WAIT, on(p, 1000, false, false), "つないでいる");
        eq(Resume.Step.WAIT, on(p, 40_000, false, false), "長くつないでいる");
        eq(Resume.Step.DONE, on(p, 41_000, true, true), "一覧にある");
        p = pending();
        eq(Resume.Step.ASK_AGAIN, on(p, 2000, true, false), "無い＝頼み直す");
        eq(Resume.Step.WAIT, on(p, 3000, true, false), "頼み直して待つ");
        eq(Resume.Step.DONE, on(p, 4000, true, true), "後から来た");
        p = pending();
        eq(Resume.Step.WAIT, next(p, 2000, "p2", "ab", false, false, true, true, true, false, false, false), "アーカイブの一覧がまだ");
        eq(Resume.Step.ARCHIVED, next(p, 2500, "p2", "ab", false, false, true, true, true, true, true, false), "アーカイブ");
        p = pending();
        next(p, 2000, "p2", "ab", false, false, true, true, true, false, false, false);
        eq(Resume.Step.DONE, next(p, 9000, "p2", "ab", false, false, true, true, true, false, false, false), "アーカイブの一覧が来なければ済み");
    }

    static void pc() {
        Resume.Pending p = pending();
        eq(Resume.Step.SWITCH, next(p, 1000, "main", "ab", false, false, false, false, false, false, true, false), "別の PC＝切り替える");
        eq(Resume.Step.CANCEL, next(p, 2000, "main", "ab", false, false, false, false, false, false, true, false), "切り替えは 1 回");
        p = pending();
        on(p, 1000, false, false);
        eq(Resume.Step.CANCEL, next(p, 4000, "main", "ab", false, false, false, false, false, false, true, false), "覚えた PC の後で替わった");
        eq(Resume.Step.CANCEL, next(pending(), 1000, "main", "ab", true, false, false, false, false, false, true, false), "USB・自動の切り替えが先");
        eq(Resume.Step.WAIT, next(pending(), 1000, "main", "ab", false, true, false, false, false, false, true, false), "答え待ちは切り替えない");
        eq(Resume.Step.FAIL, next(pending(), 61_000, "main", "ab", false, true, false, false, false, false, true, false), "答え待ちが続く");
        eq(Resume.Step.PC_CHANGED, next(pending(), 1000, "p2", null, false, false, true, true, true, false, true, false), "登録から消えた");
        eq(Resume.Step.PC_CHANGED, next(pending(), 1000, "p2", "cd", false, false, true, true, true, false, true, false), "証明書の値が違う");
    }

    static void lost() {
        Resume.Pending p = pending();
        eq(Resume.Step.ASK_AGAIN, on(p, 2000, true, false), "無い");
        eq(Resume.Step.WAIT, on(p, 7999, true, false), "待つ");
        eq(Resume.Step.GONE, on(p, 8000, true, false), "やはり無い");
    }

    static void offline() {
        Resume.Pending p = pending();
        eq(Resume.Step.WAIT, on(p, 60_999, false, false), "60 秒までは接続中");
        eq(Resume.Step.FAIL, on(p, 61_000, false, false), "繋がらない");
        p = pending();
        eq(Resume.Step.WAIT, next(p, 2000, "p2", "ab", false, false, false, false, false, false, true, true), "出せない道（揺れ）");
        eq(Resume.Step.WAIT, next(p, 13_000, "p2", "ab", false, false, false, false, false, false, true, true), "15 秒までは待つ");
        eq(Resume.Step.CANT, next(p, 16_000, "p2", "ab", false, false, false, false, false, false, true, true), "出せない道");
        p = pending();
        next(p, 2000, "p2", "ab", false, false, false, false, false, false, true, true);
        on(p, 8000, false, false);
        eq(Resume.Step.WAIT, next(p, 17_000, "p2", "ab", false, false, false, false, false, false, true, true), "戻ったら数え直す");
    }

    static void swap() {
        eq(false, Resume.swap(false, false, 9999, 1500), "始めが来ていない");
        eq(false, Resume.swap(true, false, 100, 1500), "揃っていない");
        eq(true, Resume.swap(true, true, 0, 1500), "揃った");
        eq(true, Resume.swap(true, false, 1500, 1500), "待ちすぎ");
    }

    static void anchor() {
        String pc = "p", lid = LID;
        List<Conv.Block> bs = new ArrayList<>();
        for (int i = 1; i <= 4; i++) bs.add(Conv.block("cb " + i + " 1 a " + (1_700_000_000_000L + i) + " YQ"));
        for (Conv.Block b : bs) eq(true, b != null, "塊が読める");
        ReadMarks m = new ReadMarks();
        m.advance(pc, lid, ReadMarks.Anchor.of(bs.get(1)), 1);   // 2 つ目まで読んだ・一番下で離れた
        eq(OpenAnchor.Where.UNREAD, OpenAnchor.decide(bs, m.get(pc, lid), true).where, "ふつうは未読へ");
        eq(OpenAnchor.Where.BOTTOM, OpenAnchor.resume(bs, m.get(pc, lid)).where, "一番下で離れた＝一番下");
        eq(2, OpenAnchor.resume(bs, m.get(pc, lid)).firstUnread, "未読の線は付ける");
        m.setPos(pc, lid, ReadMarks.Anchor.of(bs.get(0)), 7);
        eq(OpenAnchor.Where.POSITION, OpenAnchor.resume(bs, m.get(pc, lid)).where, "上を読んでいた＝その場所");
        eq(OpenAnchor.Where.BOTTOM, OpenAnchor.resume(bs, null).where, "記録なし");
    }

    static String read(String dir, String f) throws Exception {
        return new String(Files.readAllBytes(Paths.get(dir, "src/io/github/kobaaiapps/waai", f)), StandardCharsets.UTF_8).replace("\r\n", "\n");
    }

    static int count(String src, String part) {
        int c = 0;
        for (int i = src.indexOf(part); i >= 0; i = src.indexOf(part, i + part.length())) c++;
        return c;
    }

    static void has(String src, String part, String what) {
        eq(true, src.contains(part), what);
    }

    static void wiring(String dir) throws Exception {
        String a = read(dir, "RemoteActivity.java");
        has(a, "resumeBegin();   // 開き直し", "前に出た時に始める");
        has(a, "resumeNote();    // 開き直し", "描くたびに覚える");
        has(a, "resumeNote();   // 開き直し", "離れる時に覚える");
        has(a, "resumeStep();    // 開き直し", "毎秒進める");
        has(a, "resumeStep();     // 開き直し", "一覧が来た時に進める");
        has(a, "&& cvNewKind == null && resume == null) setConvListing(true);", "開き直しの途中は一覧へそろえない");
        has(a, "if (resume != null || noteOpen != null || shareOpen", "通知・共有が先");
        eq(true, a.indexOf("resumeStep();   // 開き直し") < a.indexOf("&& resume == null) setConvListing(true);"), "一覧へそろえる前に言う");
        eq(true, Msg.t("ra.resume_pc").length() > 0, "訳の字");
        eq("アーカイブした会話です", Msg.t("ra.chat_archived"), "一般の言葉");
        // 手で PC を替える所は全部 userPickPc（svc.pickPc を直に呼ぶのは userPickPc の中・通知・開き直しの 3 つだけ）
        eq(3, count(a, "svc.pickPc("), "手で PC を替えると忘れる");
        eq(5, count(a, "userPickPc("), "定義と 4 か所");
        has(a, "if (svc.curPc() != before) resumeForget();", "替わったら忘れる");
        has(a, "svc.convListed(), was == null ? null : was.pc, curId);", "覚えの PC と今の PC を渡す");
        has(a, "if (resumePin(curId) == null) {", "連携を消した PC は覚え直さない");
        has(a, "boolean blocked = editing || setOpen() || writeOpen();", "設定・並べ替え・書く板の間は替えない");
        has(a, "r.next(SystemClock.elapsedRealtime(), blocked,", "それを判断へ渡す");
        eq(2, count(a, "resume = null;"), "やめる所は resumeCancel（ほかは済んだ時だけ）");
        has(a, "resume = null;\n        cvResumeLid = null;", "やめたら開き直しの置き方も戻す");
        String s = read(dir, "RemoteService.java");
        has(s, "resumeForgetPc(id);", "2 台目からの連携を消したら覚えも消す");
        has(s, "resumeForgetPc(PcStore.MAIN);", "1 台目も");
    }
}
