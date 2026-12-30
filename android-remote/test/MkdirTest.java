import java.nio.charset.StandardCharsets;
import java.util.Base64;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Link;
import io.github.kobaaiapps.waai.core.Out;
import io.github.kobaaiapps.waai.core.Pipe;

/**
 * （サーバー caps climkdir）の試験: 新しい会話の作業フォルダを PC に作る。名前の検査（サーバーの mkdir_name_ok と同じ決まり）・
 * 「cli mkdir」の行・「cli mkdird」の読み・訳の字・送る口の関所（caps が無いサーバーへは送らない）・Link の caps の読み。javac と java だけ。
 */
public class MkdirTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static String b64(String s) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    static String rep(String s, int k) {
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < k; i++) b.append(s);
        return b.toString();
    }

    public static void main(String[] a) throws Exception {
        names();
        notes();
        lines();
        read();
        gate();
        caps();
        System.out.println("MkdirTest: " + n + " ok");
    }

    static void names() {
        for (String g : new String[]{"新しい物", "a", "work 2", "a.b", "a-b_c", "1", "日本語 フォルダ", rep("x", 100), "con_", "COM10", "AUXILIARY", "a b.c"}) {
            ok(Conv.mkdirNameOk(g), "使える名前 " + g);
        }
        for (String b : new String[]{"", " ", ".", "..", ".hidden", "a/b", "a\\b", "a<b", "a>b", "a:b", "a\"b", "a|b", "a?b", "a*b",
                "a\u0000b", "a\nb", "a\tb", "a\u007fb", "a\u0085b", "trail ", "trail.", "a. ", rep("x", 101), rep("あ", 101),
                "CON", "con", "PRN", "Aux", "NUL", "COM1", "com9", "LPT1", "lpt9", "CON.txt", "nul.tar.gz", "COM1 .x", "../x", "a/../b", "C:"}) {
            ok(!Conv.mkdirNameOk(b), "使えない名前 " + b.replace("\n", "\\n"));
        }
        ok(!Conv.mkdirNameOk(null), "null");
        ok(Conv.mkdirNameOk(rep("\uD83D\uDE00", 50)), "絵文字 50 個＝UTF-16 で 100");
        ok(!Conv.mkdirNameOk(rep("\uD83D\uDE00", 51)), "絵文字 51 個＝UTF-16 で 102");
        ok(Conv.mkdirNameOk("ı"), "トルコ語の点なし i も予約名ではない（Locale に依らない）");
    }

    static void notes() {
        eq(null, Conv.mkdirNameNote("新しい物"), "使える名前は一言なし");
        eq("フォルダ名を入れてください", Conv.mkdirNameNote(""), "空");
        eq("フォルダ名を入れてください", Conv.mkdirNameNote("   "), "空白だけ");
        eq("フォルダ名を入れてください", Conv.mkdirNameNote(null), "null");
        eq("フォルダ名は 100 文字までです", Conv.mkdirNameNote(rep("x", 101)), "長すぎ");
        ok(Conv.mkdirNameNote("a/b").startsWith("その名前は使えません"), "使えない字");
        ok(Conv.mkdirNameNote("CON").startsWith("その名前は使えません"), "予約名");
        ok(Conv.mkdirNameNote(".x").startsWith("その名前は使えません"), "頭の点");
        eq(null, Conv.mkdirNote("ok"), "ok は成功");
        eq(null, Conv.mkdirNote("exists"), "exists も成功（ok と同じに扱う）");
        eq("その名前は使えません", Conv.mkdirNote("bad"), "bad");
        eq("その場所には作れません", Conv.mkdirNote("noparent"), "noparent");
        eq("同じ名前のフォルダがもうあります（別の名前にしてください）", Conv.mkdirNote("taken"), "taken（元から有るフォルダは選ばせない）");
        // サーバーの cli_dir_skip が断る名前（temp・tmp・fleet-work…）はその場で断る
        for (String t : new String[]{"temp", "TEMP", "Tmp", "tmp", "fleet-work", "Fleet-Work2", "fleet-work-x"}) {
            eq("その名前は使えません（一時フォルダ用の名前です）", Conv.mkdirNameNote(t), "一時フォルダ用の名前 " + t);
            ok(Conv.mkdirNameTemp(t), "mkdirNameTemp " + t);
        }
        for (String t : new String[]{"temp2", "my-temp", "tmp1", "fleet", "fleetwork", "xfleet-work", "templates"}) {
            eq(null, Conv.mkdirNameNote(t), "使える名前 " + t);
        }
        // ホーム直下の AppData は断る（PC 版の check_folder_name_at と同じ・大文字小文字は問わない）
        eq("ホームの「AppData」は設定の置き場なので作れません", Conv.mkdirNameNote("AppData", true), "ホームの AppData");
        eq("ホームの「AppData」は設定の置き場なので作れません", Conv.mkdirNameNote("appdata", true), "小文字");
        eq(null, Conv.mkdirNameNote("AppData2", true), "AppData2 は使える");
        eq(null, Conv.mkdirNameNote("AppData", false), "選んだフォルダの下は受け口が決める");
        ok(Conv.mkdirNameNote("a/b", true).startsWith("その名前は使えません"), "名前の決まりが先");
        // 前後の空白は半角の空白だけ落とす（タブ・改行は落とさず使えない字として断る・PC 版と同じ）
        eq("x", Conv.mkdirTrim("  x  "), "半角の空白を落とす");
        eq("\tx", Conv.mkdirTrim(" \tx "), "タブは落とさない");
        eq("", Conv.mkdirTrim("   "), "空白だけ");
        eq(null, Conv.mkdirTrim(null), "null");
        eq(null, Conv.mkdirNameNote("  新しい  "), "前後の空白は落として見る");
        ok(Conv.mkdirNameNote("\tx").startsWith("その名前は使えません"), "頭のタブは使えない字");
        ok(Conv.mkdirNameNote("x\n").startsWith("その名前は使えません"), "末尾の改行は使えない字");
        eq("フォルダ名を入れてください", Conv.mkdirNameNote("  "), "半角の空白だけ＝空");
        eq("作れませんでした（PC で作れませんでした）", Conv.mkdirNote("fail"), "fail");
        eq("PC の設定で止めています", Conv.mkdirNote("stop"), "stop");
        ok(Conv.mkdirNote("none") != null, "none");
        eq("作れませんでした（zzz）", Conv.mkdirNote("zzz"), "知らない語も黙らない");
    }

    static void lines() {
        eq("cli mkdir - " + b64("新しい"), Conv.cliMkdirLine(null, "新しい"), "ホーム");
        eq("cli mkdir " + b64("C:\\Users\\x\\作業") + " " + b64("sub"), Conv.cliMkdirLine("C:\\Users\\x\\作業", "sub"), "親の道は base64url（詰め物なし）");
        eq(4, Conv.cliMkdirLine(null, "a").split(" ").length, "行は 4 つの欄");
        eq(null, Conv.cliMkdirLine(null, ".x"), "使えない名前は送らない");
        eq(null, Conv.cliMkdirLine(null, ""), "空は送らない");
        eq(null, Conv.cliMkdirLine("", "a"), "親が空");
        eq(null, Conv.cliMkdirLine(rep("d", 401), "a"), "親が長すぎる（受け口が切る）");
        ok(Conv.cliMkdirLine(rep("d", 400), "a") != null, "400 字ちょうどは通す");
        eq(null, Conv.cliMkdirLine(null, "temp"), "一時フォルダ用の名前は送らない");
        eq(null, Conv.cliMkdirLine("C:\\w", "Fleet-Work1"), "親があっても送らない");
        eq(null, Conv.cliMkdirLine(null, "AppData"), "ホーム直下の AppData は送らない");
        ok(Conv.cliMkdirLine("C:\\w", "AppData") != null, "選んだフォルダの下は受け口が決める");
    }

    static void read() {
        String path = "C:\\Users\\x\\新しい";
        String[] r = Conv.cliMkdird("cli mkdird ok " + b64(path));
        ok(r != null && r[0].equals("ok") && path.equals(r[1]), "ok と作った道");
        r = Conv.cliMkdird("cli mkdird exists " + b64(path));
        ok(r != null && r[0].equals("exists") && path.equals(r[1]), "exists も道つき");
        for (String w : new String[]{"bad", "noparent", "fail", "none", "stop", "taken"}) {
            r = Conv.cliMkdird("cli mkdird " + w + " -");
            ok(r != null && r[0].equals(w) && r[1] == null, w + " は道なし");
        }
        eq(null, Conv.cliMkdird("cli mkdird ok -"), "ok なのに道が無い");
        eq(null, Conv.cliMkdird("cli mkdird exists -"), "exists なのに道が無い");
        eq(null, Conv.cliMkdird("cli mkdird ok !!"), "道の形が違う");
        eq(null, Conv.cliMkdird("cli mkdird ok ."), "道が空");
        eq(null, Conv.cliMkdird("cli mkdird OK -"), "語は小文字");
        eq(null, Conv.cliMkdird("cli mkdird -"), "欄が足りない");
        eq(null, Conv.cliMkdird("cli mkdird ok " + b64(path) + " x"), "欄が多い");
        eq(null, Conv.cliMkdird("cli mkdir ok " + b64(path)), "別の行");
        eq(null, Conv.cliMkdird(null), "null");
        r = Conv.cliMkdird("cli mkdird newword -");
        ok(r != null && r[0].equals("newword"), "知らない語も読む（訳は『作れませんでした（語）』）");
        eq(null, Conv.cliDirs("cli mkdird ok " + b64(path)), "cli dirs とは読み違えない");
        eq(null, Conv.cliNewed("cli mkdird ok " + b64(path)), "cli newed とは読み違えない");
    }

    static class Tcp extends ObjsTest.Tcp {
        boolean cliMkdir;

        public boolean cliMkdir() {
            return cliMkdir;
        }
    }

    /** caps に climkdir が無いサーバーへは「cli mkdir」を送らない（古いサーバーは知らない行を形の外として接続ごと切る）。 */
    static void gate() {
        Tcp wifi = new Tcp();
        Out o = new Out(new Tcp(), wifi, new ObjsTest.NullBt(), new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o.setRoute(Out.Route.WIFI);
        String line = Conv.cliMkdirLine(null, "新しい");
        ok(!o.canCliMkdir(), "climkdir が無ければ偽");
        eq(Out.Res.DOWN, o.conv(line), "climkdir を言わない受け口へは送らない");
        eq(Out.Res.OK, o.conv("cli dirs"), "今の cli の行は通る");
        eq(Out.Res.OK, o.conv("cli new ccli abc def"), "cli new は今のまま通る");
        wifi.cliMkdir = true;
        ok(o.canCliMkdir(), "climkdir があれば真");
        eq(Out.Res.OK, o.conv(line), "climkdir の受け口へは送る");
        ok(wifi.sent.contains(line), "行がそのまま届く");
        wifi.cliLive = false;
        ok(!o.canCliMkdir(), "clilive が無ければ偽");
        eq(Out.Res.DOWN, o.conv(line), "clilive が無ければ送らない");
        wifi.cliLive = true;
        wifi.convSay = false;
        eq(Out.Res.DOWN, o.conv(line), "convsay が無ければ送らない");
        wifi.convSay = true;
        wifi.conv = false;
        ok(!o.canCliMkdir(), "conv が無ければ偽");
    }

    /** Link: caps の climkdir（clilive が前提・接続ごとに読み直す）。 */
    static void caps() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 21);
        final String nonce = "201112131415161718191a1b1c1d1e2f";
        Link.Listener ll = new Link.Listener() {
            public void state(Link.State s) {}
            public void released() {}
        };
        Pipe[] cur = {null};
        java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        Link link = NewCoreTest.pipeLink(key, cur, fromPhone, ll);
        NewCoreTest.upPipe(link, cur, fromPhone, key, nonce, "caps clilive cliagy clinew2 climkdir");
        ok(link.cliMkdirOk(), "caps の climkdir を読む");
        link.stop();
        Link link2 = NewCoreTest.pipeLink(key, cur, fromPhone, ll);
        fromPhone.clear();
        NewCoreTest.upPipe(link2, cur, fromPhone, key, nonce, "caps clilive cliagy clinew2");
        ok(!link2.cliMkdirOk(), "caps に無い（古い受け口）は false");
        link2.stop();
        Link link3 = NewCoreTest.pipeLink(key, cur, fromPhone, ll);
        fromPhone.clear();
        NewCoreTest.upPipe(link3, cur, fromPhone, key, nonce, "caps climkdir");
        ok(!link3.cliMkdirOk(), "clilive が無ければ読まない");
        link3.stop();
    }
}
