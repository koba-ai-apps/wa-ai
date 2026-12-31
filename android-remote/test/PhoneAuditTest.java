import io.github.kobaaiapps.waai.core.BtIdle;
import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.NotePerm;
import io.github.kobaaiapps.waai.core.PadDraft;
import io.github.kobaaiapps.waai.core.PcStore;
import io.github.kobaaiapps.waai.core.ShareIn;
import io.github.kobaaiapps.waai.core.SrvQ;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.util.Arrays;

/**
 * 通知の許可（NotePerm）・帯の欄の打ちかけと PC の切り替え（PadDraft）・Bluetooth の止め時（BtIdle）・
 * 字の共有（ShareIn）・後で送るの訳の字・画面に出る字に開発者の言葉が無い事。画面の部品は Android が無いと動かせないので、
 * つながりはソースを読んで確かめる。args＝android-remote の置き場。
 */
public class PhoneAuditTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static String read(String path) throws Exception {
        return new String(Files.readAllBytes(Paths.get(path)), StandardCharsets.UTF_8).replace("\r\n", "\n");
    }

    /** head で始まるメソッドの中身（次の 4 字下げの閉じ括弧まで・注釈は除く）。 */
    static String method(String src, String head) {
        int from = src.indexOf(head);
        if (from < 0) throw new AssertionError("無いメソッド: " + head);
        return src.substring(from, src.indexOf("\n    }", from)).replaceAll("(?s)/\\*.*?\\*/", "").replaceAll("(?m)(^|\\s)//.*$", "$1");
    }

    static void has(String body, String want, String what) {
        n++;
        if (!body.contains(want)) throw new AssertionError(what + ": 「" + want + "」が無い");
    }

    public static void main(String[] a) throws Exception {
        notePerm();
        padDraft();
        padReopen();
        padSkipped();
        btIdle();
        share();
        words();
        wiring(a[0]);
        System.out.println("PhoneAuditTest ok（" + n + "）");
    }

    static void notePerm() {
        eq(true, NotePerm.askOnOpen(33, true, true, false, false), "Android 13・連携あり・入・許可なし・まだ聞いていない＝聞く");
        eq(false, NotePerm.askOnOpen(33, true, true, false, true), "1 回聞いた（断られた）＝繰り返さない");
        eq(false, NotePerm.askOnOpen(33, false, true, false, false), "連携が無い");
        eq(false, NotePerm.askOnOpen(33, true, false, false, false), "通知の設定が切");
        eq(false, NotePerm.askOnOpen(33, true, true, true, false), "許可がある");
        eq(false, NotePerm.askOnOpen(32, true, true, false, false), "Android 12 以下は聞く物が無い");
        eq(true, NotePerm.shownOn(true, true), "入 かつ 許可あり＝入");
        eq(false, NotePerm.shownOn(true, false), "入でも許可が無ければ切に見せる");
        eq(false, NotePerm.shownOn(false, true), "切は切");
        eq(NotePerm.Fix.ASK, NotePerm.fix(34, false, false), "まだ聞いていない＝許可の画面");
        eq(NotePerm.Fix.ASK, NotePerm.fix(34, true, true), "1 回断った＝もう 1 回は画面が出る");
        eq(NotePerm.Fix.SETTINGS, NotePerm.fix(34, true, false), "もう出ない＝端末の設定");
        eq(NotePerm.Fix.SETTINGS, NotePerm.fix(32, false, false), "Android 12 以下");
    }

    static void padDraft() {
        PadDraft d = new PadDraft();
        d.changed(3, "a");
        eq(false, d.held("a"), "書いた時の相手のまま");
        eq(true, d.held("b"), "相手が替わった＝自動では送らない");
        d.changed(5, "b");
        eq(true, d.held("b"), "替わった後に書き足しても前の字がある間は送らない");
        eq(false, d.held("a"), "元の相手へ戻れば今まで通り");
        d.claim("b");
        eq(false, d.held("b"), "⏎・送信を押した＝今の相手へ");
        d.changed(0, "b");
        eq(false, d.held("c"), "欄が空になれば忘れる");
        eq(false, d.held(null), "欄が空なら相手が分からなくても何も控えない");
        d.claim("c");
        eq(null, d.owner(), "空の欄は押しても覚えない");
        d.restore("a");
        eq(true, d.held("b"), "作り直した画面にも持ち越す");
        eq(false, d.held("a"), "同じ相手へは今まで通り");
        eq(true, d.held(null), "今の相手が分からない（係がまだ無い）間は送らない");
        d.restore(null);
        eq(true, d.held("a"), "誰に書いたか分からない字は送らない");
        d.claim("a");
        eq(false, d.held("a"), "⏎ で今の相手へ");
        PadDraft u = new PadDraft();
        u.changed(2, null);
        eq(true, u.held("a"), "相手が分からない間に書いた字は送らない");
        eq(true, PadDraft.blocksSwitch(1, false), "欄に字がある間は自動で替えない");
        eq(true, PadDraft.blocksSwitch(0, true), "じかに打つ待ちの間は自動で替えない");
        eq(false, PadDraft.blocksSwitch(0, false), "何も無ければ今まで通り");
    }

    /**
     * 場面: 2 台（メイン a・2台目 b）で並びを手で a が上にしている。b へ替えて打ちかける → アプリを離れる → 開き直すと
     * 担当は並びの一番上（a）につなぐ（覚えた "cur" は b のまま）。本当の決め（PcStore.startId＝RemoteService.loadCur と同じ呼び方・
     * PadDraft.key・PadDraft）を通して、b 宛ての字が a へ自動で送られない事を見る。逆向きも。
     */
    static void padReopen() {
        java.util.List<String> ids = Arrays.asList(PcStore.MAIN, "b");
        String order = "main,b", savedCur = "b";   // 手で b へ替えた時の覚え
        String typed = PadDraft.key("b", "a");     // b につないでいる時の相手の印
        PadDraft before = new PadDraft();
        before.changed(4, typed);
        eq(false, before.held(typed), "書いた相手につないでいる間は送る");
        String saved = before.owner();             // 画面の控え（topOwner）

        String id = PcStore.startId(ids, order, savedCur);
        eq(PcStore.MAIN, id, "開き直すと並びの一番上（覚えの b ではない）");
        PadDraft after = new PadDraft();
        after.restore(saved);
        eq(true, after.held(null), "係がまだ無い間は送らない");
        String now = PadDraft.key(PcStore.MAIN.equals(id) ? null : id, "a");
        eq("a", now, "今の相手はメインの PC");
        eq(true, after.held(now), "b 宛ての字を a へ自動で送らない");

        PadDraft rev = new PadDraft();             // 逆: a 宛ての字・開き直すと b が一番上
        rev.changed(4, PadDraft.key(null, "a"));
        String id2 = PcStore.startId(ids, "b,main", PcStore.MAIN);
        eq("b", id2, "開き直すと b");
        PadDraft rev2 = new PadDraft();
        rev2.restore(rev.owner());
        eq(true, rev2.held(PadDraft.key(id2, "a")), "a 宛ての字を b へ自動で送らない");

        eq(PcStore.MAIN, PadDraft.key(null, null), "id の分からない古いメインの PC");
        eq(false, PadDraft.key(null, "a").equals(PadDraft.key(null, "c")), "メインの中身が替われば別の相手");
    }

    static void padSkipped() {
        PadDraft.Skipped s = new PadDraft.Skipped();
        eq(false, s.cleared(), "飛ばしていなければ試し直さない");
        eq(true, s.skip(), "最初の 1 度は知らせる");
        eq(false, s.skip(), "2 度目は知らせない");
        eq(true, s.cleared(), "欄が空になったら試し直す");
        eq(false, s.cleared(), "試し直すのは 1 回");
        s.skip();
        s.forget();
        eq(false, s.cleared(), "手で相手を替えた後は試し直さない");
    }

    static void btIdle() {
        BtIdle i = new BtIdle();
        long t = 1000;
        eq(false, i.step(t, false, true, false), "離れた直後");
        eq(false, i.step(t + BtIdle.IDLE_MS - 1, false, true, false), "10 分の手前");
        eq(true, i.step(t + BtIdle.IDLE_MS, false, true, false), "相手がいないまま 10 分＝止める");
        eq(false, i.step(t + BtIdle.IDLE_MS + 1, false, true, true), "つながっている間は止めない");
        eq(false, i.step(t + 3 * BtIdle.IDLE_MS, false, true, false), "切れた所から数え直す");
        eq(true, i.step(t + 4 * BtIdle.IDLE_MS, false, true, false), "切れて 10 分");
        eq(false, i.step(t + 9 * BtIdle.IDLE_MS, true, true, false), "前に出ている");
        eq(false, i.step(t + 9 * BtIdle.IDLE_MS, false, false, false), "Bluetooth が切");
        i.step(t, false, true, false);
        i.reset();
        eq(false, i.step(t + BtIdle.IDLE_MS, false, true, false), "戻したら数え直し");
    }

    static void share() {
        eq("題\nhttps://example.com/", ShareIn.text("題", "https://example.com/", false), "ブラウザ: 題と URL");
        eq("読んで 題", ShareIn.text("題", "読んで 題", false), "字に件名が入っていれば足さない");
        eq("a\nb", ShareIn.text(null, "a\r\nb\n", false), "改行をそろえる");
        eq("件名だけ", ShareIn.text("件名だけ", null, false), "件名だけ");
        eq(null, ShareIn.text("photo.jpg", null, true), "ファイルの共有の件名は足さない");
        eq(null, ShareIn.text(null, "  ", false), "空");
        eq("abc👨‍👩d", ShareIn.text(null, "a\u202Eb\u2066c\u200B\u0007👨\u200D👩\u061Cd\uFEFF", false), "向きを変える字・見えない字は落とす（絵文字の ZWJ は残す）");
        eq("a\nb", ShareIn.text(null, "a\u2028b", false), "行の区切りの字は改行");
        eq(null, ShareIn.text("\u200B", "\u202E", false), "見えない字だけは空");
        eq(true, ShareIn.askNow(true, false, false, true, true), "板を出したままつながった＝行き先を聞く");
        eq(false, ShareIn.askNow(true, false, false, true, false), "まだつながっていない");
        eq(false, ShareIn.askNow(true, true, false, true, true), "もう一覧を出した");
        eq(false, ShareIn.askNow(true, false, true, true, true), "起きた直後の待ちの間");
        eq(false, ShareIn.askNow(true, false, false, false, true), "板が出ていない＝開いた時に聞く");
        eq(false, ShareIn.askNow(false, false, false, true, true), "預かりが無い");
        eq("書きかけ\n足し", ShareIn.append("書きかけ", "足し"), "書きかけは消さず後ろへ");
        eq("足し", ShareIn.append("", "足し"), "空の欄");
        eq("a\nb", ShareIn.append("a\n", "b"), "改行で終わっていれば重ねない");
        eq("ab", ShareIn.cut("abc", 2), "上限で切る");
        eq("a", ShareIn.cut("a😀", 2), "絵文字の途中で切らない");
        eq(null, ShareIn.one(Integer.valueOf(1), String.class), "違う型は null（落ちない）");
        eq("x", ShareIn.one("x", String.class), "合う型");
        eq(Arrays.asList("x"), ShareIn.many(Arrays.<Object>asList("x", 1, null), String.class), "合う物だけ");
        eq(Arrays.asList(), ShareIn.many("並びでない", String.class), "並びでなければ空");
    }

    static void words() {
        Msg.force(false);
        eq("PC の入力欄に書きかけがあるため待っています", SrvQ.waitWhy("draft"), "待ち: draft");
        eq("PC の画面を切り替えられないため待っています", SrvQ.waitWhy("window"), "待ち: window");
        eq("PC で文字を変換中のため待っています", SrvQ.waitWhy("ime"), "待ち: ime");
        eq("連携し直したため送っていません", SrvQ.why("rekey"), "送れない: rekey");
        Msg.force(true);
        for (String w : new String[] {"draft", "window", "ime"}) {
            eq(false, SrvQ.waitWhy(w).equals(Msg.t("words.srvq_w_other")), "English の待ち: " + w);
        }
        eq("Not sent because the PC was linked again", SrvQ.why("rekey"), "English: rekey");
        Msg.force(false);
        // 画面の字に開発者の言葉（台本の名前・命令・内部の版や設定の名前）を出さない
        java.util.regex.Pattern dev = java.util.regex.Pattern.compile("\\.py\\b|\\bpair\\b|admin [^ ]+ on|conv (設定|is )|(サーバー|server) 1\\.[0-9]|[（(]admin\\b|(?<![0-9.])1\\.[0-9]+ (から|未満|以上|に）)");   // 2.1.280 のような他社の版は別
        for (String k : Msg.keys()) {
            if (k.startsWith("set.bt_")) continue;   // Bluetooth の「pair（ペアリング）」は一般の言葉
            for (String s : new String[] {Msg.ja(k), Msg.en(k)}) {
                n++;
                if (dev.matcher(s).find()) throw new AssertionError("開発者の言葉: " + k + " = " + s);
            }
        }
    }

    static void wiring(String root) throws Exception {
        String act = read(root + "/src/io/github/kobaaiapps/waai/RemoteActivity.java");
        String svc = read(root + "/src/io/github/kobaaiapps/waai/RemoteService.java");
        String manifest = read(root + "/AndroidManifest.xml.in");
        // 1. 通知の許可
        has(method(act, "protected void onResume() {"), "askNoteOnOpen();", "開いた時に聞く");
        has(method(act, "private void askNoteOnOpen() {"), "NotePerm.askOnOpen(", "聞く決め");
        has(method(act, "private void askNotePerm() {"), "putBoolean(NoteService.KEY_ASKED, true)", "聞いた事を覚える");
        has(method(act, "private void drawNote() {"), "NotePerm.shownOn(on, permitted)", "スイッチは許可も見る");
        has(method(act, "private void drawNote() {"), "fixNotePerm();", "許可が無い行を押すと許可の画面");
        // 2. 打ちかけと PC の切り替え
        has(act, "setOpen() || padWaiting();", "打ちかけの間は自動で替えない");
        has(method(act, "private void tryPendingDirect() {"), "cur != null && padDraft.held(cur)", "替わったら待ちを消す");
        has(act, "if (padDraft.held(padPc())) {", "替わったら自動で送らない");
        has(method(act, "private void directEnter() {"), "padDraft.claim(padPc());", "⏎ は送る");
        has(method(act, "private void directNewline() {"), "padDraft.claim(padPc());", "改行は送る");
        String padPc = method(act, "private String padPc() {");
        has(padPc, "svc.curPc()", "今の相手は係の curPc から");
        eq(false, padPc.contains("\"cur\""), "設定の覚え（cur）は見ない");
        has(method(svc, "private void runFallback(final int gen) {"), "fallbackBlocked(u)", "自動の切り替えを飛ばしたら知らせる");
        has(method(svc, "private boolean fallbackBlocked(Ui u) {"), "u.padKept();", "知らせ");
        has(act, "if (svc != null && !padWaiting()) svc.padCleared();", "欄が空になったら試し直す");
        // 3. 共有
        String take = method(act, "private void takeShare(Intent in) {");
        has(take, "Intent.EXTRA_TEXT", "字を受ける");
        has(take, "Intent.EXTRA_SUBJECT", "件名を受ける");
        has(take, "ShareIn.one(stream, android.net.Uri.class)", "型を確かめる");
        has(take, "ShareIn.many(stream, android.net.Uri.class)", "型を確かめる（複数）");
        has(take, "Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY", "最近の画面からは二度受けない");
        has(take, "ShareIn.cut(all, Reply.MAX_TEXT)", "受けた時に欄の上限で切る");
        has(method(act, "private void closeConv() {"), "if (shareArmed || convShown()) cancelShare(false);", "板を閉じたら取り消す");
        has(method(act, "private void shareCatchUp() {"), "ShareIn.askNow(", "つながったら行き先を聞く");
        has(act, "            shareCatchUp();\n", "毎秒の見回り");
        has(method(svc, "void setFront(boolean f) {"), "padSkip.forget();", "前に出たら控えた知らせを忘れる");
        has(method(act, "private boolean takeNote(Intent in) {"), "cancelShare(false);", "通知から別の会話へ行ったら取り消す");
        has(act, "if (shareArmed) cancelShare(true);", "一覧の戻るで離れたら取り消す");
        has(act, "ra.share_no_input", "打てない会話は訳を出す");
        has(act, "out.putBoolean(\"shareOpen\", true);", "待ちの間に回しても失わない");
        has(method(act, "private void openConv() {"), "if (pendingShareText != null) setConvListing(true);", "足す会話を選ぶ");
        has(method(act, "private void drawConvInput() {"), "h.post(shareTextStep);", "選んだ会話の欄へ");
        has(manifest, "<intent-filter android:label=\"@string/share_target\">", "共有先の名前は資源");
        has(read(root + "/res/values-ja/strings.xml"), "<string name=\"share_target\">PC の会話へ</string>", "日本語の名前");
        has(read(root + "/res/values/strings.xml"), "<string name=\"share_target\">", "English の名前");
        // 4. Bluetooth
        has(svc, "btIdle.step(SystemClock.elapsedRealtime(), front, ui.getBoolean(\"bt\", false), bt.connected())) parkBt();", "見回りで止め時を見る");
        has(method(svc, "private void parkBt() {"), "bt.stop();", "広告を止める");
        has(method(svc, "void maybeStop() {"), "!btParked", "止めたら係も残さない");
        has(method(svc, "void applyPrefs() {"), "&& !btParked", "裏で勝手に立て直さない");
        has(method(svc, "void setFront(boolean f) {"), "btParked = false;", "開いたら戻す");
    }
}
