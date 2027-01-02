import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Link;
import io.github.kobaaiapps.waai.core.Model;
import io.github.kobaaiapps.waai.core.Objs;
import io.github.kobaaiapps.waai.core.Out;
import io.github.kobaaiapps.waai.core.PcStore;
import io.github.kobaaiapps.waai.core.Pipe;
import io.github.kobaaiapps.waai.core.Proto;
import io.github.kobaaiapps.waai.core.Slash;
import io.github.kobaaiapps.waai.core.StatusLine;

/**
 * （サーバーの新しい口）の試験: 物の塊（co・oget・oput・odat・oend・oerr・sha256・記憶の上限・壊れた中身）・
 * sessions 11 と新しい caps（objs・slash2・agyboost）の出し分け・Antigravity の使用量・Link が行を受け手へ渡すか。javac と java だけ。
 */
public class ObjsTest {
    static int n;
    static final String A = "local_0000000a-0000-4000-8000-00000000000a";

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static String b64(String s) {
        return s.isEmpty() ? "." : Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    static String b64(byte[] b) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(b);
    }

    public static void main(String[] a) throws Exception {
        lines();
        openWait();
        client();
        store();
        gates();
        newConvTools();
        agyUsage();
        link();
        pcs();
        System.out.println("ObjsTest: " + n + " ok");
    }

    /** カードを押して「来たら開く」の待ち（Objs.Open）。 */
    static void openWait() {
        String o1 = oid(1), o2 = oid(2);
        Objs.Open w = new Objs.Open();
        ok(w.press(A, o1, true, Objs.State.LOADING), "頼めたら待ちに足す");
        ok(w.waiting(o1) && !w.waiting(o2), "待っているのは押した物だけ");
        ok(!w.arrive(o2, A), "別の物が届いても開かない");
        ok(w.waiting(o1), "別の物では待ちは変わらない");
        ok(w.arrive(o1, A), "押した会話を出している間に届けば開く");
        ok(!w.arrive(o1, A) && !w.waiting(o1), "同じ物は 1 回だけ開く");
        // 頼めなかったら足さない（張り付かない）
        ok(!w.press(A, o1, false, Objs.State.NONE), "頼めず運び中でもない＝足さない");
        ok(!w.press(A, o1, false, Objs.State.ERR), "頼めず前の失敗のまま＝足さない");
        ok(!w.waiting(o1), "足していない");
        ok(w.press(A, o1, false, Objs.State.LOADING), "もう運んでいる物（頼みは重ねない）は待ってよい");
        ok(!w.press(null, o1, true, Objs.State.LOADING), "会話が無ければ足さない");
        // 続けて押したら最後の 1 つだけ
        w.clear();
        w.press(A, o1, true, Objs.State.LOADING);
        w.press(A, o2, true, Objs.State.LOADING);
        ok(!w.waiting(o1) && w.waiting(o2), "最後に押した 1 つだけ");
        ok(!w.arrive(o1, A), "前に押した物は届いても開かない");
        ok(w.arrive(o2, A), "最後に押した物は開く");
        // 画面を離れたら開かない
        w.press(A, o1, true, Objs.State.LOADING);
        w.clear();
        ok(!w.arrive(o1, A), "板を閉じた・画面を離れた後は開かない");
        w.press(A, o1, true, Objs.State.LOADING);
        ok(!w.arrive(o1, "local_0000000b-0000-4000-8000-00000000000b"), "会話が替わっていれば開かない");
        ok(!w.waiting(o1), "替わっていれば待ちも空く");
        w.press(A, o1, true, Objs.State.LOADING);
        ok(!w.arrive(o1, null), "板が出ていなければ開かない");
        w.press(A, o1, true, Objs.State.LOADING);
        w.cancel(o2);
        ok(w.waiting(o1), "別の物の取り消しは待ちを変えない");
        w.cancel(o1);
        ok(w.oid() == null && !w.waiting(o1), "取れなかった物の待ちはやめる");
        // 本物の担当と: 頼みを入れられなかった時は足さない
        Objs.Client c = new Objs.Client();
        boolean q = c.want(A, o1, 'i', 100, true);
        ok(w.press(A, o1, q, c.status(o1, 100).state), "順番に入れた物は待てる");
        c.reset();
        eq(Objs.State.NONE, c.status(o1, 100).state, "つなぎ直したら順番待ちは無い（画面は NONE を見て待ちをやめる）");
    }

    static String oid(int i) {
        return String.format("%012x", 0xabc000L + i);
    }

    static void lines() {
        String id = oid(1);
        Conv.Block b = Objs.co("co 3 17 1765400000000 " + id + " i 12345 " + b64("画像.png"));
        ok(b != null && b.isObj(), "co が読める");
        eq("o", String.valueOf(b.kind), "kind は o");
        eq(3, b.gen, "番");
        eq(17L, b.seq, "通し");
        eq(1765400000000L, b.ms, "時刻");
        eq(id, b.oid, "oid");
        eq("i", String.valueOf(b.okind), "種類");
        eq(12345L, b.osize, "大きさ");
        eq("画像.png", b.text, "名前");
        for (String bad : new String[]{
                "co 3 17 1 " + id + " x 5 " + b64("a"),                       // 知らない種類
                "co 3 17 1 ABCDEF123456 i 5 " + b64("a"),                      // 大文字の oid
                "co 3 17 1 " + id.substring(1) + " i 5 " + b64("a"),           // 短い oid
                "co 3 17 1 " + id + " i 5",                                    // 欄が足りない
                "co 3 17 1 " + id + " i 5 " + b64("a") + " x",                 // 欄が多い
                "co x 17 1 " + id + " i 5 " + b64("a"),                        // 番
                "co 3 17 1 " + id + " i -5 " + b64("a"),                       // 負の大きさ
                "co 3 17 1 " + id + " i 5 !!!",                                // base64 の外
                "cb 3 17 a 1 " + b64("a")}) {
            eq(null, Objs.co(bad), "形の違う co は読まない: " + bad);
        }
        String wl = "co 3 17 1 " + id + " w 540 " + b64("題");
        Conv.Block w1 = Objs.co(wl + " 0123456789abcdef"), w2 = Objs.co(wl + " a f123456789abcdef"), w0 = Objs.co(wl);
        eq(540L, w1.osize, "印があっても大きさはそのまま");
        ok(w1.okey != w2.okey && w1.okey > 0 && w2.okey > 0, "同じ大きさでも中身の印が違えば別の物");
        ok(!w1.artifact && w2.artifact, "印は「a」と取り違えない");
        eq(540L, w0.okey, "印の無い受け口では大きさで照らす");
        eq(5L, Objs.co("co 3 17 1 " + id + " m 5 .").okey, "ほかの種類は大きさ");
        ok(Objs.co("co 3 17 1 " + id + " m 5 .") != null, "名前が空（.）でも読める");
        eq("名前なし", Objs.co("co 3 17 1 " + id + " m 5 .").text, "空の名前");
        eq("a.png", Objs.co("co 3 17 1 " + id + " i 5 " + b64("C:\\x\\y/a.png")).text, "道の区切りより後ろだけ出す");
        eq("a b", Objs.co("co 3 17 1 " + id + " i 5 " + b64("a\u0007b")).text, "制御の字は空白");
        eq(100, Objs.co("co 3 17 1 " + id + " i 5 " + b64(new String(new char[300]).replace('\0', 'x'))).text.length(), "名前は 100 字まで");
        eq("oget " + A + " " + id, Objs.getLine(A, id), "oget の行");
        eq(null, Objs.getLine("local_x", id), "会話の形が違う");
        eq(null, Objs.getLine(A, "XYZ"), "oid の形が違う");
        eq(null, Objs.getLine(null, id), "null");

        Objs.Ev p = Objs.parse("oput " + A + " " + id + " 9 i " + b64("x.jpg"));
        ok(p != null && p.type == 'p' && p.size == 9 && p.kind == 'i' && "x.jpg".equals(p.name) && A.equals(p.lid), "oput");
        Objs.Ev d = Objs.parse("odat " + id + " 4500 " + b64(new byte[]{1, 2, 3}));
        ok(d != null && d.type == 'd' && d.pos == 4500 && d.data.length == 3, "odat");
        String sha = Objs.sha256(new byte[]{1, 2, 3});
        Objs.Ev e = Objs.parse("oend " + id + " " + sha.toUpperCase());
        ok(e != null && e.type == 'e' && sha.equals(e.sha), "oend（sha は小文字にそろえる）");
        Objs.Ev x = Objs.parse("oerr " + A + " " + id + " gone");
        ok(x != null && x.type == 'x' && "gone".equals(x.word), "oerr");
        for (String bad : new String[]{"oput", "oput " + A + " " + id + " 9 q " + b64("x"), "odat " + id + " 0 !!", "odat " + id + " 0 ",
                "odat " + id + " x " + b64(new byte[]{1}), "oend " + id + " 123", "oerr " + A + " " + id + " GONE", "oerr " + A + " " + id,
                "odat " + id + " 0 " + new String(new char[9000]).replace('\0', 'A'), "xyz 1", ""}) {
            eq(null, Objs.parse(bad), "形の違う行は読まない: " + bad.substring(0, Math.min(30, bad.length())));
        }
        eq("PDF", Objs.kindName('p'), "種類の名前");
        eq("ファイル", Objs.kindName('f'), "種類 f の名前");
        eq("画像", Objs.tag('i'), "1.87.1 札の字 画像");
        eq("MD", Objs.tag('m'), "札の字 MD");
        eq("HTML", Objs.tag('h'), "札の字 HTML");
        eq("PDF", Objs.tag('p'), "札の字 PDF");
        eq("FILE", Objs.tag('f'), "札の字 FILE");
        eq("ファイル", Objs.tag('x'), "種類の字 知らない種類");
        Conv.Block bf = Objs.co("co 3 18 1765400000000 " + id + " f 54321 " + b64("sample-1.0.17.apk"));
        ok(bf != null && bf.isObj() && bf.okind == 'f' && bf.osize == 54321L && "sample-1.0.17.apk".equals(bf.text), "種類 f の co が読める");
        Objs.Ev pf = Objs.parse("oput " + A + " " + id + " 12 f " + b64("sample-1.0.17.apk"));
        ok(pf != null && pf.type == 'p' && pf.kind == 'f' && "sample-1.0.17.apk".equals(pf.name), "種類 f の oput が読める");
        ok(Objs.isApk('f', "sample-1.0.17.apk") && Objs.isApk('f', "APP.APK"), "apk 判定");
        ok(!Objs.isApk('f', "archive.zip") && !Objs.isApk('p', "fake.apk") && !Objs.isApk('f', null), "apk 以外は偽");
        eq("application/vnd.android.package-archive", Objs.mime('f', "sample.apk"), "mime apk");
        eq("application/zip", Objs.mime('f', "a.zip"), "mime zip");
        eq("text/plain", Objs.mime('f', "a.txt"), "mime txt");
        eq("text/plain", Objs.mime('f', "a.log"), "mime log");
        eq("text/csv", Objs.mime('f', "a.csv"), "mime csv");
        eq("application/json", Objs.mime('f', "a.json"), "mime json");
        eq("application/octet-stream", Objs.mime('f', "a.exe"), "mime 未知の拡張子");
        eq("apk", Objs.ext('f', "sample-1.0.17.apk"), "ext apk");
        eq("bin", Objs.ext('f', "bad.exe"), "ext 未知の拡張子は bin");
        eq("sample-1.0.17.apk", Objs.saveName('f', "sample-1.0.17.apk"), "保存名 apk");
        eq("bad.bin", Objs.saveName('f', "bad.exe"), "保存名 未知の拡張子は bin");
        eq("0 B", Objs.sizeText(0), "大きさ 0");
        eq("12 KB", Objs.sizeText(12 * 1024), "KB");
        eq("1.5 MB", Objs.sizeText(1572864), "MB");
        eq("image/jpeg", Objs.mime('i', "a.JPG"), "mime jpg");
        eq("image/png", Objs.mime('i', "a"), "mime 既定");
        eq("application/pdf", Objs.mime('p', "a"), "mime pdf");
        eq("a.md", Objs.saveName('m', "a.txt"), "保存名の拡張子は種類に合わせる");
        eq("a_b.png", Objs.saveName('i', "a:b"), "保存名の使えない字");
        for (String w : new String[]{"stop", "busy", "gone", "deny", "big", "bad", "error", "timeout", "sha", "lost", "zzz"}) {
            ok(!Objs.errNote(w).isEmpty(), "訳 " + w);
        }
    }

    static byte[] bytes(int n, int seed) {
        byte[] b = new byte[n];
        for (int i = 0; i < n; i++) b[i] = (byte) (i * 31 + seed);
        return b;
    }

    /** サーバーの運びを偽る: oput → odat（4500 ずつ）→ oend。 */
    static String feedAll(Objs.Client c, String lid, String oid, byte[] data, char kind, String name, long now) {
        String changed = c.feed(Objs.parse("oput " + lid + " " + oid + " " + data.length + " " + kind + " " + b64(name)), now);
        for (int off = 0; off < data.length; off += 4500) {
            int len = Math.min(4500, data.length - off);
            byte[] part = new byte[len];
            System.arraycopy(data, off, part, 0, len);
            String r = c.feed(Objs.parse("odat " + oid + " " + off + " " + b64(part)), now);
            ok(r == null, "途中は描き直さない");
        }
        String r = c.feed(Objs.parse("oend " + oid + " " + Objs.sha256(data)), now);
        return r != null ? r : changed;
    }

    static void client() {
        Objs.Client c = new Objs.Client();
        String id = oid(1);
        eq(Objs.State.NONE, c.status(id, 100).state, "頼む前は無し");
        ok(c.want(A, id, 'i', 100, false), "頼みが順番待ちに入る");
        eq(Objs.State.LOADING, c.status(id, 100).state, "順番待ち＝読み込み中");
        ok(!c.want(A, id, 'i', 100, false), "もう頼んだ物は重ねない");
        String line = c.nextLine(0);
        eq("oget " + A + " " + id, line, "送る行");
        eq(null, c.nextLine(0), "運んでいる間は次を送らない（1 接続に同時 1 本）");
        eq(Objs.State.LOADING, c.status(id, 100).state, "運び中");
        byte[] data = bytes(10000, 7);   // 4500・4500・1000 の 3 行
        eq(id, feedAll(c, A, id, data, 'i', "a.png", 10), "運び終えたら oid を返す");
        Objs.Status st = c.status(id, 100);
        eq(Objs.State.READY, st.state, "受け取れた");
        ok(java.util.Arrays.equals(data, st.entry.data), "中身が同じ");
        eq("a.png", st.entry.name, "名前");
        eq('i', st.entry.kind, "種類");
        eq(10000L, c.bytes(), "覚えた合計");
        eq(Objs.State.NONE, c.status(id, 101).state, "co の大きさが変わった＝古い物は使わない");
        eq(0L, c.bytes(), "古い物は捨てた");
        // 大きさが変わった co ＝頼み直せる
        ok(c.want(A, id, 'i', 101, false), "大きさが変わったら頼み直す");
        eq("oget " + A + " " + id, c.nextLine(20), "もう一度");
        eq(id, c.feed(Objs.parse("oerr " + A + " " + id + " gone"), 21), "oerr は描き直しの印を返す");
        eq(Objs.State.ERR, c.status(id, 101).state, "取れなかった");
        eq("gone", c.status(id, 101).word, "訳の語");
        ok(!c.want(A, id, 'i', 101, false), "取れなかった物は見える度に頼まない");
        ok(c.want(A, id, 'i', 101, true), "押した時はもう一度頼む");
        eq(Objs.State.LOADING, c.status(id, 101).state, "頼み直し");

        // sha256 が合わない・位置が飛ぶ・大きさが足りない
        Objs.Client d = new Objs.Client();
        String i2 = oid(2);
        d.want(A, i2, 'i', 5, false);
        d.nextLine(0);
        d.feed(Objs.parse("oput " + A + " " + i2 + " 3 i " + b64("x")), 1);
        d.feed(Objs.parse("odat " + i2 + " 0 " + b64(new byte[]{1, 2, 3})), 1);
        eq(i2, d.feed(Objs.parse("oend " + i2 + " " + Objs.sha256(new byte[]{9, 9, 9})), 1), "sha が違えば捨てる");
        eq("sha", d.status(i2, 5).word, "sha の違い");
        d.want(A, i2, 'i', 5, true);
        d.nextLine(2);
        d.feed(Objs.parse("oput " + A + " " + i2 + " 6 i " + b64("x")), 2);
        d.feed(Objs.parse("odat " + i2 + " 0 " + b64(new byte[]{1, 2, 3})), 2);
        eq(i2, d.feed(Objs.parse("odat " + i2 + " 5 " + b64(new byte[]{4})), 2), "位置が飛んだら壊れた運び");
        eq("bad", d.status(i2, 5).word, "bad");
        eq(null, d.nextLine(3), "壊れた後は受け口の残りを捨てるまで次を送らない");
        eq(null, d.feed(Objs.parse("odat " + i2 + " 3 " + b64(new byte[]{4, 5, 6})), 3), "残りは捨てる");
        eq(null, d.feed(Objs.parse("oend " + i2 + " " + Objs.sha256(new byte[0])), 3), "oend で捨て終わり");
        d.want(A, oid(9), 'i', 1, false);
        eq("oget " + A + " " + oid(9), d.nextLine(4), "捨て終えたら次の頼みへ進める");
        // 足りないまま oend
        Objs.Client f = new Objs.Client();
        String i3 = oid(3);
        f.want(A, i3, 'm', 1, false);
        f.nextLine(0);
        f.feed(Objs.parse("oput " + A + " " + i3 + " 4 m " + b64("x")), 1);
        f.feed(Objs.parse("odat " + i3 + " 0 " + b64(new byte[]{1, 2})), 1);
        eq(i3, f.feed(Objs.parse("oend " + i3 + " " + Objs.sha256(new byte[]{1, 2})), 1), "足りないまま oend");
        eq("bad", f.status(i3, 1).word, "足りない");
        // 大きさを越える
        Objs.Client g = new Objs.Client();
        g.want(A, i3, 'm', 1, false);
        g.nextLine(0);
        g.feed(Objs.parse("oput " + A + " " + i3 + " 2 m " + b64("x")), 1);
        eq(i3, g.feed(Objs.parse("odat " + i3 + " 0 " + b64(new byte[]{1, 2, 3})), 1), "宣言より多い");
        eq("bad", g.status(i3, 1).word, "多い");
        // 大きすぎる宣言
        Objs.Client h = new Objs.Client();
        h.want(A, i3, 'p', 1, false);
        h.nextLine(0);
        eq(i3, h.feed(Objs.parse("oput " + A + " " + i3 + " " + (Objs.MAX_ONE + 1) + " p " + b64("x")), 1), "大きすぎる宣言は断る");
        eq("big", h.status(i3, 1).word, "big");
        // 違う oid・頼んでいない物の行は捨てる
        Objs.Client j = new Objs.Client();
        eq(null, j.feed(Objs.parse("oput " + A + " " + i3 + " 1 m " + b64("x")), 0), "頼んでいない物の oput は捨てる");
        j.want(A, id, 'i', 1, false);
        j.nextLine(0);
        eq(null, j.feed(Objs.parse("oput " + A + " " + i3 + " 1 m " + b64("x")), 0), "別の oid の行は捨てる");
        eq(Objs.State.LOADING, j.status(id, 1).state, "頼んだ物は待ち続ける");
    }

    static void store() {
        // 記憶の上限（古い物＝使っていない順から捨てる）
        Objs.Client c = new Objs.Client(25000);
        for (int i = 0; i < 4; i++) {
            String id = oid(10 + i);
            c.want(A, id, 'i', i, false);
            ok(c.nextLine(i) != null, "頼む " + i);
            feedAll(c, A, id, bytes(9000, i), 'i', "n" + i, i);
        }
        ok(c.bytes() <= 25000, "上限を越えない（" + c.bytes() + "）");
        eq(Objs.State.NONE, c.status(oid(10), 0).state, "一番古い物は捨てた");
        eq(Objs.State.READY, c.status(oid(13), 3).state, "新しい物は残る");
        eq(2, c.cached(), "2 本（9000×2＝18000・3 本で 27000 は越える）");
        // 使うと新しい扱い
        Objs.Client u = new Objs.Client(25000);
        for (int i = 0; i < 2; i++) {
            String id = oid(20 + i);
            u.want(A, id, 'i', i, false);
            u.nextLine(i);
            feedAll(u, A, id, bytes(9000, i), 'i', "n", i);
        }
        eq(Objs.State.READY, u.status(oid(20), 0).state, "古い方を使った（見えた）");
        String id3 = oid(22);
        u.want(A, id3, 'i', 2, false);
        u.nextLine(5);
        feedAll(u, A, id3, bytes(9000, 2), 'i', "n", 5);
        eq(Objs.State.READY, u.status(oid(20), 0).state, "使った物は残る");
        eq(Objs.State.NONE, u.status(oid(21), 1).state, "使っていない物が捨てられる");
        // 時間切れ
        Objs.Client t = new Objs.Client();
        String id = oid(30);
        t.want(A, id, 'p', 1, false);
        t.nextLine(0);
        eq(null, t.tick(Objs.WORK_MS - 1), "用意の間は待つ");
        eq(id, t.tick(Objs.WORK_MS), "用意が長すぎたら時間切れ");
        eq("timeout", t.status(id, 1).word, "timeout");
        eq(null, t.nextLine(Objs.WORK_MS + 1), "遅れて来る行を捨てるまで次を送らない");
        eq(null, t.feed(Objs.parse("oerr " + A + " " + id + " timeout"), Objs.WORK_MS + 2), "受け口の oerr で捨て終わり");
        // busy は少し置いてもう一度・3 回で諦める
        Objs.Client bz = new Objs.Client();
        String bid = oid(31);
        bz.want(A, bid, 'i', 1, false);
        long now = 0;
        for (int k = 0; k < Objs.BUSY_TRIES; k++) {
            ok(bz.nextLine(now) != null, "頼む " + k);
            eq(bid, bz.feed(Objs.parse("oerr " + A + " " + bid + " busy"), now), "busy " + k);
            now += Objs.BUSY_RETRY_MS;
        }
        eq("busy", bz.status(bid, 1).word, "3 回 busy なら諦めて訳を出す");
        // busy の間は置く
        Objs.Client bw = new Objs.Client();
        bw.want(A, bid, 'i', 1, false);
        bw.nextLine(0);
        bw.feed(Objs.parse("oerr " + A + " " + bid + " busy"), 0);
        eq(null, bw.nextLine(Objs.BUSY_RETRY_MS - 1), "busy の後は少し置く");
        ok(bw.nextLine(Objs.BUSY_RETRY_MS) != null, "置いたらもう一度");
        // つなぎ直し
        Objs.Client r = new Objs.Client();
        r.want(A, oid(40), 'i', 1, false);
        r.want(A, oid(41), 'i', 1, false);
        r.nextLine(0);
        r.reset();
        eq(Objs.State.ERR, r.status(oid(40), 1).state, "運び中だった物はつなぎ直しで途切れた");
        eq("lost", r.status(oid(40), 1).word, "lost");
        eq(Objs.State.NONE, r.status(oid(41), 1).state, "順番待ちは捨てる");
        ok(r.want(A, oid(40), 'i', 1, false), "途切れた物は見える所に来たらまた頼む（押さなくても）");
        // 順番待ちの上限・送れなかった時は戻す
        Objs.Client q = new Objs.Client();
        int in = 0;
        for (int k = 0; k < Objs.QUEUE_MAX + 5; k++) if (q.want(A, oid(100 + k), 'i', 1, false)) in++;
        eq(Objs.QUEUE_MAX, in, "順番待ちは上限まで");
        String first = q.nextLine(0);
        q.sendFailed();
        eq(first, q.nextLine(0), "送れなかった頼みは先頭へ戻る");
    }

    // ---- 送る口

    static class Tcp implements Out.Tcp {
        final List<String> sent = new ArrayList<>();
        boolean conv = true, convSay = true, cliLive = true, cliAgy = true, cliAuth = true, cliAuth2 = true, objs, objFile, slash = true, slash2,
                cliOpts = true, cliNew2 = true, agyBoost, slash3, cliNew3;

        public boolean up() {
            return true;
        }

        public boolean send(String cmd) {
            sent.add(cmd);
            return true;
        }

        public void move(int dx, int dy) {
        }

        public boolean choices() { return true; }
        public boolean conv() { return conv; }
        public boolean convSay() { return convSay; }
        public boolean cliLive() { return cliLive; }
        public boolean cliAgy() { return cliAgy; }
        public boolean cliAuth() { return cliAuth; }
        public boolean cliAuth2() { return cliAuth2; }
        public boolean objs() { return objs; }
        public boolean objFile() { return objFile; }
        public boolean slash() { return slash; }
        public boolean slash2() { return slash2; }
        public boolean slash3() { return slash3; }
        public boolean cliNew3() { return cliNew3; }
        public boolean cliOpts() { return cliOpts; }
        public boolean cliNew2() { return cliNew2; }
        public boolean agyBoost() { return agyBoost; }
    }

    /** 新しい会話の画面の「/」の一覧を頼む行・答えの読み・送る口の関所。 */
    static void newConvTools() {
        eq("new:ccli", Slash.newKey("ccli"), "新しい会話の一覧の鍵");
        eq(null, Slash.newKey("claude"), "CLI の会話でない種類は鍵なし");
        eq(null, Slash.newKey(null), "種類なし");
        String dir = "C:/Users/x/作業";
        String b = java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(dir.getBytes(StandardCharsets.UTF_8));
        eq("slash new:xcli - " + b, Slash.askNew("xcli", null, dir), "作業フォルダは base64url（詰め物なし）");
        eq("slash new:gcli 0123456789 -", Slash.askNew("gcli", "0123456789", ""), "作業フォルダ無しは -");
        eq("slash new:ccli - -", Slash.askNew("ccli", "zz", null), "形の違う印は -");
        eq(null, Slash.askNew("claude", null, dir), "CLI の会話でない種類は頼まない");
        eq(null, Slash.askNew("ccli", null, "x".repeat(401)), "長すぎる作業フォルダは頼まない（受け口が切る）");
        eq(null, Slash.ask("new:ccli", null), "新しい会話の鍵を 2 つの形で頼まない（受け口は形の外として切る）");
        Slash.Got g = Slash.parse("slash new:ccli 0123456789 handoff," + b64("引き継ぐ") + ",.,u");
        ok(g != null && "new:ccli".equals(g.lid) && g.items.size() == 1 && g.items.get(0).name.equals("handoff"), "答えの鍵は new:<種類>");
        ok(Slash.parse("slash new:claude 0123456789 =") == null, "知らない種類の答えは読まない");
        Slash.Got e = Slash.parse("slash new:gcli - -");
        ok(e != null && e.items.isEmpty(), "まだ知らない＝空の一覧");
        // 送る口: clinew3 を言わないサーバーへは新しい会話の一覧を送らない（古いサーバーは形の外として接続ごと切る）
        Tcp wifi = new Tcp();
        Out o = new Out(new Tcp(), wifi, new NullBt(), new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o.setRoute(Out.Route.WIFI);
        String line = Slash.askNew("ccli", null, dir);
        ok(!o.canCliNew3(), "clinew3 が無ければ偽");
        eq(Out.Res.DOWN, o.conv(line), "clinew3 を言わない受け口へは送らない");
        eq(Out.Res.OK, o.conv("slash " + A + " -"), "会話の一覧は今まで通り");
        wifi.cliNew3 = true;
        ok(o.canCliNew3(), "clinew3（と cli opts・cli new2・slash）があれば真");
        eq(Out.Res.OK, o.conv(line), "clinew3 の受け口へは送る");
        ok(wifi.sent.contains(line), "行がそのまま届く");
        wifi.slash = false;
        ok(!o.canCliNew3(), "slash が無ければ偽");
        eq(Out.Res.DOWN, o.conv(line), "slash が無ければ送らない");
        wifi.slash = true;
        wifi.cliNew2 = false;
        ok(!o.canCliNew3(), "cli new2 を受けない受け口は偽（ファイルの行は cli new2 の最初の文に付ける）");
        wifi.cliNew2 = true;
        wifi.cliLive = false;
        eq(Out.Res.DOWN, o.conv(line), "CLI の会話の無い受け口へは送らない");
    }

    static void gates() {
        Tcp wifi = new Tcp();
        Out o = new Out(new Tcp(), wifi, new NullBt(), new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o.setRoute(Out.Route.WIFI);
        String id = oid(1);
        eq(Out.Res.DOWN, o.conv("sessions 11"), "objs を言わない受け口へは sessions 11 を送らない（古い受け口は断って切る）");
        eq(Out.Res.DOWN, o.conv("oget " + A + " " + id), "objs を言わない受け口へは oget を送らない");
        ok(!o.canObjs(), "objs が無ければ canObjs は偽");
        eq(Out.Res.OK, o.conv("sessions 10"), "sessions 10 はそのまま通る");
        wifi.objs = true;
        ok(o.canObjs(), "objs を言えば canObjs");
        ok(!o.canObjFile(), "objfile が無ければ canObjFile は偽");
        eq(Out.Res.DOWN, o.conv(Objs.CMD_FILE_ON), "objfile を言わない受け口へは objfile 1 を送らない");
        wifi.objFile = true;
        ok(o.canObjFile(), "objs と objfile があれば canObjFile");
        eq(Out.Res.OK, o.conv(Objs.CMD_FILE_ON), "objfile を言う受け口へは objfile 1");
        eq(Out.Res.OK, o.conv(Objs.CMD_FILE_OFF), "objfile 0 も通る");
        ok(wifi.sent.contains(Objs.CMD_FILE_ON), "objfile 1 が届く");
        eq(Out.Res.OK, o.conv("sessions 11"), "objs を言う受け口へは sessions 11");
        eq(Out.Res.OK, o.conv("oget " + A + " " + id), "oget を送る");
        ok(wifi.sent.contains("oget " + A + " " + id), "oget の行がそのまま届く");
        wifi.cliAuth2 = false;
        eq(Out.Res.DOWN, o.conv("sessions 11"), "sessions 10 の全部（cliauth2）が無ければ 11 は送らない");
        wifi.cliAuth2 = true;
        wifi.convSay = false;
        eq(Out.Res.DOWN, o.conv("oget " + A + " " + id), "会話の板から打てない受け口へは oget を送らない");
        wifi.convSay = true;
        // slash2・agyboost
        ok(!o.canSlash2(), "slash2 が無ければ偽");
        wifi.slash2 = true;
        ok(o.canSlash2(), "slash と slash2 があれば真");
        wifi.slash = false;
        ok(!o.canSlash2(), "slash が無ければ偽");
        wifi.slash = true;
        ok(!o.canSlash3(), "slash3 が無ければ偽（受け口 1.86.8 より前）");
        wifi.slash3 = true;
        ok(o.canSlash3(), "slash と slash3 があれば真");
        wifi.slash = false;
        ok(!o.canSlash3(), "slash が無ければ slash3 だけでは偽");
        wifi.slash = true;
        ok(!o.canAgyBoost(), "agyboost が無ければ偽");
        wifi.agyBoost = true;
        ok(o.canAgyBoost(), "agyboost があれば真");
        wifi.cliOpts = false;
        ok(!o.canAgyBoost(), "cli opts を受けない受け口は偽（オーケストラは cli new2 の最初の文に付ける）");
        wifi.cliOpts = true;
        eq(Out.Res.OK, o.conv("slash " + A + " -"), "CLI の会話の「/」の一覧を頼む（slash の行はそのまま）");
        eq(Out.Res.OK, o.conv("cli opts gcli"), "gcli の表を頼む");
        String l = Conv.cliNew2Line("gcli", "C:/w", "m1", null, "plan", "/boost はじめ");
        ok(l != null && l.startsWith("cli new2 gcli "), "plan で始める行が作れる");
        eq(Out.Res.OK, o.conv(l), "cli new2 を送る");
        eq(null, Conv.cliNew2Line("gcli", "C:/w", null, null, "edits", "x"), "edits は作らない（聞かずに走る型は電話から言わない）");
        String la = Conv.cliNew2Line("gcli", "C:/w", null, null, "auto", "x");
        ok(la != null && la.startsWith("cli new2 gcli ") && la.contains(" - - auto "), "auto は 1.87 から作る（画面は表に auto が来た AI だけ出す）");
        eq(null, Conv.cliNew2Line("gcli", "C:/w", null, null, "yolo", "x"), "知らない権限は作らない");
    }

    static class NullBt implements Out.Bt {
        public boolean up() {
            return false;
        }

        public boolean report(int id, byte[] data) {
            return false;
        }

        public void drop() {
        }
    }

    static String usageLine(String... groups) {
        StringBuilder s = new StringBuilder("usage2");
        for (String g : groups) s.append(' ').append(g);
        return s.toString();
    }

    static String grp(String... wins) {
        StringBuilder s = new StringBuilder("1765400000000:p");
        for (String w : wins) {
            String[] f = w.split("=");
            s.append(':').append(b64(f[0])).append(',').append(f[1]).append(",-");
        }
        return s.toString();
    }

    static String show(List<StatusLine.Part> ps) {
        StringBuilder s = new StringBuilder();
        for (StatusLine.Part p : ps) s.append(s.length() > 0 ? "|" : "").append(p.name).append(' ').append(p.pct).append('/').append(p.group);
        return s.toString();
    }

    static void agyUsage() {
        Model.Usage u = Model.usage(usageLine(grp("5-hour limit=42", "Weekly · all models=71"), grp("Codex・5時間=12"),
                grp("Gemini 5時間=14", "Gemini 週=70", "Claude/GPT 5時間=0", "Claude/GPT 週=4.5")));
        ok(u != null, "usage2 が読める");
        eq("5時間 42/0|週 71/0", show(StatusLine.usageParts(u, 0)).replace("%", ""), "Claude は今のまま");
        eq("5時間 12/0", show(StatusLine.usageParts(u, 1)).replace("%", ""), "Codex は今のまま");
        eq("5時間 14/0|週 70/0|C/G 5時間 0/1|C/G 週 4.5/1", show(StatusLine.usageParts(u, 2)).replace("%", ""),
                "Antigravity は Gemini の枠を全部（Claude/GPT は C/G で見分ける）");
        eq(1, StatusLine.usageParts(u, 2).get(2).group, "外の枠は group 1");
        eq("5h", StatusLine.compactName("5時間"), "狭い画面の短い字");
        eq("C/G 5h", StatusLine.compactName("C/G 5時間"), "外の枠の短い字");
        eq("週", StatusLine.compactName("週"), "週はそのまま");
        // 古いサーバーの名前「外部」
        Model.Usage old = Model.usage(usageLine(grp("5-hour limit=1"), "-", grp("Gemini 5時間=3", "外部 5時間=4", "外部 週=5")));
        eq("5時間 3/0|C/G 5時間 4/1|C/G 週 5/1", show(StatusLine.usageParts(old, 2)).replace("%", ""), "古い受け口の「外部」も同じ");
        // Gemini の群が空・usage2 でない古い usage（名前で振り分け）
        Model.Usage none = Model.usage(usageLine(grp("5-hour limit=1"), "-", "-"));
        eq(0, StatusLine.usageParts(none, 2).size(), "Gemini の枠が無ければ出さない");
        Model.Usage legacy = Model.usage("usage 1765400000000 p " + b64("5-hour limit") + ",42,- " + b64("Gemini 枠切れ") + ",100,-");
        eq("枠切れ 100/0", show(StatusLine.usageParts(legacy, 2)).replace("%", ""), "古い usage の Gemini の枠");
        eq("5時間 42/0", show(StatusLine.usageParts(legacy, 0)).replace("%", ""), "Claude の枠は混ざらない");
        eq(0, StatusLine.usageParts(null, 2).size(), "来ていなければ出さない");
        eq(0, StatusLine.usageFit(new float[]{300, 200, 100}, 400), "長い字が入る");
        eq(1, StatusLine.usageFit(new float[]{300, 200, 100}, 250), "詰めた字");
        eq(2, StatusLine.usageFit(new float[]{300, 200, 100}, 150), "Gemini だけの字");
        eq(3, StatusLine.usageFit(new float[]{300, 200, 100}, 50), "どれも入らなければ出さない");
        eq(0, StatusLine.usageFit(new float[]{300, 200, 100}, 0), "幅が分からなければ長い字");
        eq(2, StatusLine.usageTier(300, 200, 100), "usageTier は今まで通り（出さない＝2）");
        eq(2, StatusLine.serviceOf("gemini"), "Antigravity の会話は係 2");
        eq(0, StatusLine.serviceOf("claude"), "Claude の会話は係 0");
        eq(1, StatusLine.serviceOf("codex"), "Codex の会話は係 1");
        // 外部の枠が Claude の群に混ざらない（古い usage）
        Model.Usage mix = Model.usage("usage 1765400000000 p " + b64("5-hour limit") + ",1,- " + b64("外部 週") + ",9,-");
        eq("5時間 1/0", show(StatusLine.usageParts(mix, 0)).replace("%", ""), "外部の枠は Claude の群に入れない");
    }

    /** 台（PC）のボタンの並び・手で直していない名前は PC の名乗りに合わせる・画面の名前から CLI を外す。 */
    static void pcs() {
        List<String> ids = java.util.Arrays.asList("main", "jitaku", "kakou");
        eq("[main, jitaku, kakou]", PcStore.order(ids, "").toString(), "覚えが無ければ登録の順");
        eq("[kakou, main, jitaku]", PcStore.order(ids, "kakou,main,jitaku").toString(), "覚えた並び");
        eq("[kakou, main, jitaku]", PcStore.order(ids, "kakou,gone,kakou").toString(), "消えた物・重なりは外し、残りは登録の順で後ろへ");
        eq("[main, jitaku, kakou]", PcStore.order(ids, null).toString(), "null");
        eq("main,kakou,jitaku", PcStore.move(ids, "", "kakou", -1), "上へ");
        eq("jitaku,main,kakou", PcStore.move(ids, "", "main", 1), "下へ");
        eq("main,jitaku,kakou", PcStore.move(ids, "", "main", -1), "一番上は上へ動かない");
        eq("main,jitaku,kakou", PcStore.move(ids, "", "kakou", 1), "一番下は下へ動かない");
        eq("main,jitaku,kakou", PcStore.move(ids, "", "zzz", 1), "知らない id は動かさない");
        eq("[main, jitaku, kakou, new]", PcStore.order(java.util.Arrays.asList("main", "jitaku", "kakou", "new"), "main,jitaku,kakou").toString(), "足した PC は後ろ");
        // 起動の最初の台と、つながらない時に探す順
        eq("jitaku", PcStore.startId(ids, "jitaku,main,kakou", "kakou"), "並びを決めていれば一番上");
        eq("kakou", PcStore.startId(ids, "", "kakou"), "並びを決めていなければ前の台");
        eq("kakou", PcStore.startId(ids, null, "kakou"), "null も前の台");
        eq("main", PcStore.startId(ids, "gone", "main"), "並びの字が古い物だけなら登録の順の一番上");
        eq("kakou", PcStore.startId(new java.util.ArrayList<String>(), "jitaku", "kakou"), "台が無ければ前の台");
        eq("[jitaku, kakou, main]", PcStore.sortBy(java.util.Arrays.asList("main", "kakou", "jitaku"), java.util.Arrays.asList("jitaku", "kakou", "main")).toString(), "並びの順に");
        eq("[kakou, x]", PcStore.sortBy(java.util.Arrays.asList("x", "kakou"), java.util.Arrays.asList("jitaku", "kakou")).toString(), "並びに無い物は後ろ");
        ok(PcStore.inCsv("a,b", "b") && !PcStore.inCsv("a,b", "c") && !PcStore.inCsv(null, "c"), "csv");
        eq("a,b", PcStore.csvAdd("a", "b"), "csv 足す");
        eq("a,b", PcStore.csvAdd("a,b", "b"), "csv 重ねない");
        eq("a", PcStore.csvAdd("", "a"), "csv 空へ");
        // 名前: 手で直していなければ名乗りに合わせる・手で直した物は守る
        PcStore.Main m = new PcStore.Main("kanri-pc", "開発", "x7", "00".repeat(32), 18777, "00".repeat(32), null, null, null);
        eq("管制", PcStore.learn(m, "kanri-pc", "管制", false).label, "手で直していなければ名乗りの名前に読み直す");
        eq("開発", PcStore.learn(m, "kanri-pc", "管制", true).label, "手で直した名前は守る");
        eq("開発", PcStore.learn(m, "kanri-pc", "管制", false) == m ? "開発" : PcStore.learn(m, "kanri-pc", "!!!!!!", false).label, "形の違う名乗りでは替えない");
        eq("開発", PcStore.learn(m, "kanri-pc", "管制", true).label, "hand");
        eq("開発", PcStore.learn(m, "other", "管制", false).label, "別の id の名乗りでは替えない");
        eq("開発", PcStore.learn(m, "kanri-pc", "管制").label, "今までの learn は上書きしない（互換）");
        PcStore.Main none = new PcStore.Main(null, null, "x7", "00".repeat(32), 18777, "00".repeat(32), null, null, null);
        eq("自宅", PcStore.learn(none, "jitaku", "自宅", true).label, "名前が無ければ手で直していても名乗りを使う");
        PcStore.Pc p = new PcStore.Pc("bravo", "pc-b", "x7", "00".repeat(32), 18777, "00".repeat(32), null, null, null);
        List<PcStore.Pc> l = new ArrayList<>();
        l.add(p);
        eq("加工", PcStore.relabel(l, "bravo", "加工").get(0).label, "2台目以降の名前も名乗りに合わせる");
        ok(PcStore.relabel(l, "bravo", "pc-b") == l, "同じ名前は何もしない");
        ok(PcStore.relabel(l, "bravo", "!!!!!!") == l, "形の違う名前は何もしない");
        ok(PcStore.relabel(l, "zzz", "加工") == l, "知らない id は何もしない");
        // 手で直した名前の印（印・最後に覚えた名前と違う）・1台目にする入れ替えの引き継ぎ
        ok(PcStore.isHand("a,kakou", "kakou", null, "加工"), "印があれば手で直した");
        ok(PcStore.isHand("", "kakou", "加工", "事務所"), "最後に覚えた名前と違えば手で直した");
        ok(!PcStore.isHand("", "kakou", "加工", "加工"), "同じなら手で直していない");
        ok(!PcStore.isHand("", "kakou", null, "加工"), "覚えた名前が無ければ印だけ（一度きりの移しで覚える）");
        eq("main,kanri", PcStore.swapMain("kakou,main", "kakou", "kanri"), "並び: 1台目にした 2台目は main へ・前の1台目は元の位置で新しい id");
        eq("main,kanri", PcStore.swapMain("kakou,kanri", "kakou", null), "前の1台目が無い時はそのまま");
        eq("kakou2,jitaku", PcStore.swapMain("main,jitaku", "kakou", "kakou2"), "main の位置に前の 1 台目の新しい id");
        eq("main", PcStore.swapMain("kakou", "kakou", "x"), "手で直した印の移り（2台目→main）");
        // HTML は頭に CSP・「.png」だけの名前
        String g = new String(Objs.htmlGuard("<html><script>alert(1)</script></html>".getBytes(StandardCharsets.UTF_8)), StandardCharsets.UTF_8);
        ok(g.startsWith("<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src data:\">"), "HTML の頭に CSP");
        ok(g.endsWith("</html>") && g.contains("<script>"), "元の中身は残る");
        byte[] bomHtml = new byte[]{(byte) 0xEF, (byte) 0xBB, (byte) 0xBF, '<', 'p', '>'};
        byte[] gb = Objs.htmlGuard(bomHtml);
        ok((gb[0] & 255) == 0xEF && gb[3] == '<' && new String(gb, StandardCharsets.UTF_8).contains("<p>"), "BOM は meta の前に残す");
        eq("tact.png", Objs.saveName('i', ".png"), "「.png」だけの名前は本体を tact に");
        eq("a.png", Objs.saveName('i', "a"), "拡張子が無い名前");
        eq("名前なし.md", Objs.saveName('m', "  "), "空白だけの名前");
        // 画面の名前に CLI を付けない
        eq("Claude|Codex|Antigravity", Conv.agentName("ccli") + "|" + Conv.agentName("xcli") + "|" + Conv.agentName("gcli"), "新しい会話の釦の字");
        eq("Claude|Codex|Antigravity", Conv.cliName("claude") + "|" + Conv.cliName("codex") + "|" + Conv.cliName("gemini"), "許可の問いの名前");
        eq("Claude（裏）", Conv.agentName("claude"), "前に作った裏の会話の名前はそのまま");
        ok(Conv.isLive("ccli") && Conv.isLive("gcli") && !Conv.isLive("claude") && !Conv.isLive("codex"), "新しい会話の釦に出すのは CLI の種類だけ");
    }

    // ---- Link: co・oput 以下の行を受け手へ（caps に objs の接続だけ）

    static void link() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 5);
        final String nonce = "0f0e0d0c0b0a09080706050403020100";
        final java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        final Pipe[] cur = {null};
        final StringBuilder part = new StringBuilder();
        final Pipe.Sink sink = new Pipe.Sink() {
            public boolean send(byte[] b) {
                synchronized (part) {
                    part.append(new String(b, StandardCharsets.UTF_8));
                    int i;
                    while ((i = part.indexOf("\n")) >= 0) {
                        fromPhone.add(part.substring(0, i));
                        part.delete(0, i + 1);
                    }
                }
                return true;
            }
        };
        final List<String> got = new ArrayList<>();
        Link link = new Link(new Link.Dialer() {
            public java.net.Socket raw() {
                cur[0] = new Pipe(sink);
                return cur[0];
            }

            public java.net.SocketAddress where() {
                return java.net.InetSocketAddress.createUnresolved("ble-side", 0);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }
        }, new Link.Creds() {
            public String dev() {
                return "x7pro";
            }

            public byte[] key() {
                return key;
            }
        }, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }

            public void convBlock(Conv.Block b) {
                synchronized (got) {
                    got.add(b.isObj() ? "co/" + b.oid + "/" + b.okind + "/" + b.osize : "cb/" + b.seq);
                }
            }

            public void obj(Objs.Ev ev) {
                synchronized (got) {
                    got.add("obj/" + ev.type + "/" + ev.oid);
                }
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "ping");
        String id = oid(7);
        String co = "co 2 5 1765400000000 " + id + " i 9 " + b64("a.png");
        // caps に objs が無い接続では co・oput 以下は使わない
        StringBuilder w = new StringBuilder();
        for (String body : new String[]{"ok 1", "caps wheelf conv", co, "oerr " + A + " " + id + " gone"}) {
            w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        long end = System.currentTimeMillis() + 3000;
        while (!link.capsSeen() && System.currentTimeMillis() < end) Thread.sleep(10);
        Thread.sleep(150);
        ok(!link.objsOk() && !link.objFileOk() && !link.slash2Ok() && !link.agyBoostOk() && !link.slash3Ok() && !link.cliNew3Ok(), "caps に無ければ偽");
        synchronized (got) {
            eq("[]", got.toString(), "objs を言わない接続の co・oerr は使わない");
        }
        w.setLength(0);
        String dat = b64(new byte[]{1, 2, 3});
        for (String body : new String[]{"caps wheelf conv objs objfile slash2 agyboost slash3 clinew3", co, "oput " + A + " " + id + " 3 i " + b64("a.png"),
                "odat " + id + " 0 " + dat, "oend " + id + " " + Objs.sha256(new byte[]{1, 2, 3}), "oerr " + A + " " + id + " gone",
                "co 2 6 1 " + id + " z 9 " + b64("x"), "odat " + id + " 0 !!"}) {
            w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        w.append("odat " + id + " 0 " + dat + " " + "0".repeat(64) + "\n");   // 署名が合わない行は接続ごと切る
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (got) {
                if (got.size() >= 5) break;
            }
            Thread.sleep(10);
        }
        ok(link.objsOk() && link.objFileOk() && link.slash2Ok() && link.agyBoostOk() && link.slash3Ok() && link.cliNew3Ok(), "caps の objs・objfile・slash2・agyboost・slash3・clinew3");
        synchronized (got) {
            eq("[co/" + id + "/i/9, obj/p/" + id + ", obj/d/" + id + ", obj/e/" + id + ", obj/x/" + id + "]", got.toString(),
                    "co は板の塊・oput 以下は運びの行（形の違う行は読み飛ばす）");
        }
        link.stop();
    }
}
