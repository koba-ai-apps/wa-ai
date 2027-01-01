import io.github.kobaaiapps.waai.core.FirstRun;
import io.github.kobaaiapps.waai.core.Licenses;
import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.NotePerm;
import io.github.kobaaiapps.waai.core.TextScale;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;

/**
 * 初めての案内を出す決め・QR を読めない／つながらない時に言う事・apk の中の許諾の全文。画面の部品は Android が無いと
 * 動かせないので、つながりはソースを読んで確かめる。args＝android-remote の置き場。
 */
public class FirstRunTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void has(String body, String want, String what) {
        n++;
        if (!body.contains(want)) throw new AssertionError(what + ": 「" + want + "」が無い");
    }

    static String read(Path p) throws Exception {
        return new String(Files.readAllBytes(p), StandardCharsets.UTF_8).replace("\r\n", "\n");
    }

    public static void main(String[] a) throws Exception {
        // 案内を出すか
        eq(true, FirstRun.show(false, false, false, false), "初めて・連携なし");
        eq(false, FirstRun.show(false, true, false, false), "連携がある");
        eq(false, FirstRun.show(false, false, true, false), "「あとで」を押した");
        eq(true, FirstRun.show(true, true, true, false), "設定の「はじめに」から開いた");
        eq(false, FirstRun.show(true, false, false, true), "設定・並べ替えが上にある間");
        // 入手先は設定の 1 か所から
        eq(null, FirstRun.downloadUrl(""), "名前が空なら出さない");
        eq(null, FirstRun.downloadUrl(null), "名前が無い");
        eq("https://github.com/koba-ai-apps/wa-ai/releases", FirstRun.downloadUrl("koba-ai-apps/wa-ai"), "入手先");
        // つながらない時・別の QR
        eq("set.qr_no_lan", FirstRun.noConnect(null, "100.64.0.1"), "PC がこのネットワークを登録していない＝Wi-Fi の住所が無い");
        eq("set.qr_no_connect_lan", FirstRun.noConnect("192.168.1.2", null), "Wi-Fi だけ");
        eq("set.qr_no_connect", FirstRun.noConnect("192.168.1.2", "100.64.0.1"), "Wi-Fi と Tailscale");
        eq("set.qr_bad_ours", FirstRun.badQr("KR1 x y"), "この道具の形だが使えない");
        eq("set.qr_not_tact", FirstRun.badQr("https://example.com/"), "別の QR");
        eq("set.qr_not_tact", FirstRun.badQr(null), "読めない");
        Msg.force(false);
        for (String k : new String[] {"set.qr_no_lan", "set.qr_no_connect_lan", "set.qr_no_connect", "set.qr_bad_ours", "set.qr_not_tact"}) {
            eq(false, k.equals(Msg.t(k)), "字がある: " + k);
        }

        Path here = Paths.get(a[0]).toAbsolutePath().normalize(), root = here.getParent();
        // 許諾の全文: 表の部品の全文がリポジトリにあり、build.sh が apk に入れる
        String build = read(here.resolve("build.sh"));
        Path lic = Files.exists(root.resolve("licenses/Apache-2.0.txt")) ? root.resolve("licenses") : root.resolve("tact-public/licenses");
        Path noticeFile = Files.exists(root.resolve("NOTICE.md")) ? root.resolve("NOTICE.md") : root.resolve("tact-public/NOTICE.md");
        String notice = read(noticeFile);
        for (Licenses.Part p : Licenses.ALL) {
            if (p.file.startsWith(Licenses.RAW)) {
                eq(true, Files.exists(root.resolve("android-common/style/res/raw/" + p.file.substring(Licenses.RAW.length()) + ".txt")), "res/raw の全文: " + p.name);
            } else if (p.file.startsWith("fonts/")) {
                eq(true, Files.exists(here.resolve("assets/" + p.file)), "書体の全文: " + p.name);
            } else if (p.file.equals("licenses/LICENSE.txt")) {
                has(build, "\"$assets/licenses/LICENSE.txt\"", "このアプリの LICENSE を入れる");
                continue;
            } else {
                String f = p.file.substring("licenses/".length());
                eq(true, Files.exists(lic.resolve(f)), "全文: " + f);
                has(build, " " + f, "build.sh が入れる: " + f);
                if (!p.copyright.startsWith("https://")) has(read(lic.resolve(f)) + notice, p.copyright, "著作権の行: " + p.name);
            }
            has(notice, p.name.split(" ")[0], "NOTICE.md に部品がある: " + p.name);
        }
        // 画面のつなぎ
        String act = read(here.resolve("src/io/github/kobaaiapps/waai/RemoteActivity.java"));
        has(act, "root.addView(buildWelcome()", "案内の 1 枚を画面に置く");
        has(act, "FirstRun.show(welcomeAsked, linked,", "出す決め");
        has(act, "FirstRun.downloadUrl(io.github.kobaaiapps.waai.core.Defaults.UPDATE_RELEASE_REPO)", "入手先は更新の行き先と同じ 1 か所");
        has(act, "FirstRun.noConnect(o.pc, o.ts)", "つながらない時の字");
        has(act, "FirstRun.badQr(s)", "別の QR の字");
        has(act, "Settings.ACTION_APPLICATION_DETAILS_SETTINGS", "カメラを断った後は端末の設定へ");
        has(act, "buildLicensePage();", "設定の「ライセンス」");
        has(act, "welcomeStep();", "連携ができたら案内を下ろす");
        has(act, "Updater.atOpenNoAsk(this);", "最初の起動で通知の許可を聞かない（更新の部品にも聞かせない）");
        // 通知の案内の「あとで」は許可の画面を出した事にしない＝後から設定の行で許可の画面が出る
        String later = PhoneAuditTest.method(act, "private void closeNoteAsk() {");
        has(later, "NoteService.KEY_LATER", "「あとで」は別の印");
        eq(false, later.contains("KEY_ASKED"), "「あとで」で聞いた事にしない");
        eq(NotePerm.Fix.ASK, NotePerm.fix(34, false, false), "あとで の後は ASK");
        has(PhoneAuditTest.method(act, "private void askNoteOnOpen() {"), "NoteService.KEY_LATER", "「あとで」の後は案内を出し直さない");
        has(PhoneAuditTest.method(act, "private void askUpdateNotify(boolean on) {"), "fixNotePerm();", "更新の通知を入にした時に許可を聞く");
        has(act, "askUpdateNotify(on);", "スイッチから呼ぶ");
        has(PhoneAuditTest.method(act, "private void endEdit() {"), "syncWelcome();", "並べ替えの終わりで案内を戻す");
        has(act, "out.putBoolean(\"qrFromWelcome\", true);", "回しても案内からの流れを保つ");
        // 回した後の開き直し: 連携済みの端末でも、この読み取りで連携できていなければ続ける
        eq(true, FirstRun.reopen(true, false), "案内から・読み取りの途中（前から連携があっても）");
        eq(false, FirstRun.reopen(true, true), "案内から・この読み取りで連携できた");
        eq(true, FirstRun.reopen(false, true), "設定から来た時は今まで通り");
        has(act, "FirstRun.reopen(fromWelcome, b.getBoolean(\"qrLinked\", false))", "作り直しはこの印で決める（連携の有無ではない）");
        has(act, "out.putBoolean(\"qrLinked\", true);", "印を持ち越す");
        has(PhoneAuditTest.method(act, "private void qrStart() {"), "qrLinked = false;", "読み取りを始め直したら印を外す");
        has(PhoneAuditTest.method(act, "private void qrEnd("), "qrLinked = true;", "連携できたら印を付ける");
        // 版とボタンを縦に積むか（端末の字とアプリの字の両方）
        eq(false, TextScale.stack(360, 1f, 1f), "360dp・標準");
        eq(true, TextScale.stack(360, 1.5f, 1f), "端末の字 150%");
        eq(true, TextScale.stack(360, 1f, 26f / 17f), "アプリの字 150%");
        eq(false, TextScale.stack(411, 1f, 1f), "411dp・標準");
        eq(false, TextScale.stack(360, 1f, 0.8f), "アプリの字を小さくしても横のまま");
        has(act, "TextScale.stack(vc.screenWidthDp, vc.fontScale, grown)", "アプリ情報の行が使う");
        System.out.println("FirstRunTest ok（" + n + "）");
    }
}
