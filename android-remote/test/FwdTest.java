import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.Can;
import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Fwd;
import io.github.kobaaiapps.waai.core.Out;

/**
 * （会話どうしのやり取り・段1「転送」）の試験（javac と java だけ）: 送る行（cfwd・csay と同じ検査）・訳の読み（cfwdd）・訳の帯の字・
 * 送り先の候補（can の send・今の会話を除く・今の一覧の並び）・Out の門（xfwd を言わないサーバーへは送らない）・Link の caps と受け渡し。
 */
public class FwdTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want [" + want + "] got [" + got + "]");
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static String b64(String s) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    static String lid(int i) {
        return String.format("local_%08x-0000-4000-8000-%012x", i, i);
    }

    static final String A = lid(1), B = lid(2), C = lid(3), D = lid(4);

    public static void main(String[] a) throws Exception {
        clean();
        line();
        parse();
        note();
        targets();
        gate();
        link();
        System.out.println("FwdTest ok（" + n + "）");
    }

    static void clean() {
        eq("a\nb", Fwd.clean("a\r\nb"), "CRLF は \\n");
        eq("a\nb", Fwd.clean("a\rb"), "CR は \\n");
        eq("a    b", Fwd.clean("a\tb"), "タブは空白 4 つ");
        eq("ab", Fwd.clean("a\u001B\u0007b\u007F"), "ほかの制御の字は外す");
        eq("本文\n  字下げ", Fwd.clean("\n\n本文\n  字下げ \n\n"), "前後の空行と後ろの空白を落とす・字下げは残す");
        eq(null, Fwd.clean(""), "空");
        eq(null, Fwd.clean(" \n\t "), "空白だけ");
        eq(null, Fwd.clean(null), "null");
        eq("👨‍👩‍👧 絵文字", Fwd.clean("👨‍👩‍👧 絵文字"), "絵文字は残す");
        ok(!Fwd.tooLong(Fwd.clean("あ".repeat(1000))), "1000 字ちょうどは送れる");
        ok(Fwd.tooLong(Fwd.clean("あ".repeat(1001))), "1001 字は長すぎ");
        ok(!Fwd.tooLong(null), "null は長くない");
        eq(1000, Fwd.MAX, "上限は csay の SAY_MAX");
    }

    static void line() {
        String t = "これを渡す\n二行目";
        String l = Fwd.line(A, B, t);
        eq("cfwd " + A + " " + B + " " + b64(t), l, "cfwd <元> <先> <b64url>");
        eq(4, l.split(" ").length, "欄は 4 つ");
        eq(Conv.csayLine(B, t, false).split(" ")[2], l.split(" ")[3], "字の符号は csay と同じ");
        eq(null, Fwd.line(A, A, t), "同じ会話へは送らない");
        eq(null, Fwd.line("local_xyz", B, t), "元の形の外");
        eq(null, Fwd.line(A, "xx", t), "先の形の外");
        eq(null, Fwd.line(null, B, t), "元が null");
        eq(null, Fwd.line(A, null, t), "先が null");
        eq(null, Fwd.line(A, B, ""), "空は送らない（csay の「.」にしない）");
        eq(null, Fwd.line(A, B, null), "null");
        eq(null, Fwd.line(A, B, "a\tb"), "制御の字（タブ）が入る＝csay と同じに断る");
        eq(null, Fwd.line(A, B, "a\u0007b"), "制御の字");
        ok(Fwd.line(A, B, "あ".repeat(1000)) != null, "1000 字ちょうど");
        eq(null, Fwd.line(A, B, "あ".repeat(1001)), "1001 字は送らない");
        String c = Fwd.clean("ま\tと\r\nめ");
        ok(Fwd.line(A, B, c) != null, "clean を通した字は通る");
    }

    static void parse() {
        eq(Arrays.asList(A, B, "ok"), Arrays.asList(Fwd.parse("cfwdd " + A + " " + B + " ok")), "ok");
        for (String w : new String[]{"ok", "queued", "full", "nocan", "same", "denied", "gone", "ro", "running", "nosession"}) {
            ok(Fwd.parse("cfwdd " + A + " " + B + " " + w) != null, "語 " + w);
        }
        eq(null, Fwd.parse(null), "null");
        eq(null, Fwd.parse("cfwdd " + A + " " + B), "欄が足りない");
        eq(null, Fwd.parse("cfwdd " + A + " " + B + " ok x"), "欄が多い");
        eq(null, Fwd.parse("cfwd " + A + " " + B + " ok"), "別の行");
        eq(null, Fwd.parse("csaid " + A + " ok -"), "csaid とは読み違えない");
        eq(null, Fwd.parse("cfwdd xx " + B + " ok"), "元の形の外");
        eq(null, Fwd.parse("cfwdd " + A + " yy ok"), "先の形の外");
        eq(null, Fwd.parse("cfwdd " + A + " " + B + " OK"), "語は小文字");
        eq(null, Fwd.parse("cfwdd " + A + " " + B + " " + "a".repeat(13)), "語が長すぎる");
        eq(null, Fwd.parse("cfwdd " + A + " " + B + " -"), "語の形の外");
    }

    static void note() {
        eq("調べもの へ転送しました", Fwd.note("ok", "調べもの"), "ok");
        eq("調べもの は作業中のため PC が預かりました", Fwd.note("queued", "調べもの"), "queued");
        eq("その会話 へ転送しました", Fwd.note("ok", ""), "題が空");
        eq("その会話 へ転送しました", Fwd.note("ok", null), "題が null");
        ok(Fwd.note("nocan", "x").contains("転送できません"), "nocan");
        ok(Fwd.note("same", "x").contains("同じ会話"), "same");
        ok(Fwd.note("denied", "x").contains("許可"), "denied");
        ok(Fwd.note("full", "x").contains("預かりがいっぱい"), "full は預かりの字");
        eq("調べもの へ転送しました（長いので末尾を切りました）", Fwd.note("cut", "調べもの"), "cut＝送ったが末尾を切った");
        eq("前の転送を送っています（少し待ってからもう一度）", Fwd.note("busy", "x"), "busy＝前の転送が走っている（csay の busy の字にしない）");
        for (String w : new String[]{"ok", "cut", "queued"}) ok(Fwd.sent(w), "成功の色: " + w);
        for (String w : new String[]{"busy", "nocan", "same", "denied", "gone", null}) ok(!Fwd.sent(w), "失敗の色: " + w);
        ok(Fwd.parse("cfwdd " + A + " " + B + " cut") != null && Fwd.parse("cfwdd " + A + " " + B + " busy") != null, "cut・busy も読める");
        // 送らない時の本当の訳（line が null の理由を分ける）
        eq(null, Fwd.refuse(A, B, "渡す"), "送れる字は訳なし");
        eq("同じ会話へは転送できません", Fwd.refuse(A, A, "渡す"), "同じ会話");
        eq("転送する字がありません", Fwd.refuse(A, B, ""), "空");
        eq("転送する字がありません", Fwd.refuse(A, B, null), "null");
        eq(Fwd.TOO_LONG(), Fwd.refuse(A, B, "あ".repeat(1001)), "長すぎ");
        ok(Fwd.refuse(A, B, "a\u0007b").contains("送れない字"), "制御の字");
        ok(Fwd.refuse("xx", B, "渡す").contains("特定できません"), "会話の指定が形の外");
        ok(Fwd.refuse(A, null, "渡す").contains("特定できません"), "送り先が null");
        ok(!Fwd.NO_ROUTE().equals(Fwd.DOWN()) && !Fwd.NO_ROUTE().contains("PC へ送れませんでした"), "つながっていない/未対応と、送れなかったは別の字");
        eq(Conv.sayNote("gone", false, null), Fwd.note("gone", "x"), "ほかは今の csay の訳");
        eq(Conv.sayNote("running", false, null), Fwd.note("running", "x"), "running");
        ok(Fwd.note("zzz", "x").contains("zzz"), "知らない語も字になる（csay の既定）");
        ok(Fwd.note(null, "x") != null, "null の語");
        ok(Fwd.TOO_LONG().contains("1000"), "長すぎの字に上限");
        eq("転送できる会話がありません", Fwd.NO_TARGET(), "候補が無い字");
    }

    static Conv.Item item(String id, String marks, String src) {
        List<Conv.Item> l = Conv.sessions("sessions " + id + "," + b64("題 " + id.substring(id.length() - 2)) + ",1000," + marks + ",-," + src);
        if (l == null || l.isEmpty()) throw new AssertionError("一覧が読めない");
        return l.get(0);
    }

    static List<String> lids(List<Conv.Item> l) {
        List<String> r = new ArrayList<>();
        for (Conv.Item it : l) r.add(it.lid);
        return r;
    }

    static void targets() {
        Can.forget();
        Conv.Item ia = item(A, "-", "claude"), ib = item(B, "-", "claude"), ic = item(C, "-", "codex"), id = item(D, "o", "claude");
        List<Conv.Item> all = new ArrayList<>(Arrays.asList(ia, ib, ic, id));
        eq(0, Fwd.targets(all, A, null).size(), "can が来ていなければ候補にしない（send と決めない）");
        ok(!Fwd.isTarget(ib, A), "can 無しは対象外");
        Can.learnLine("can " + A + " send");
        Can.learnLine("can " + B + " send,slash");
        Can.learnLine("can " + C + " send,files");
        Can.learnLine("can " + D + " send");
        eq(Arrays.asList(B, C), lids(Fwd.targets(all, A, null)), "今の会話（A）は除く・閲覧のみ（印 o）の D も除く");
        eq(Arrays.asList(A, C), lids(Fwd.targets(all, B, null)), "B から見れば A と C");
        Can.learnLine("can " + C + " files");
        eq(Arrays.asList(B), lids(Fwd.targets(all, A, null)), "send が無い会話は除く");
        Can.learnLine("can " + C + " send");
        // 並びは今の一覧の並び・一覧に出ていない会話（絞り込みで隠れている）は後ろへ
        eq(Arrays.asList(C, B), lids(Fwd.targets(all, A, Arrays.asList(D, C, A, B))), "一覧の並び（C が先）");
        eq(Arrays.asList(C, B), lids(Fwd.targets(all, A, Arrays.asList(C))), "一覧に出ていない B は後ろ");
        eq(Arrays.asList(B, C), lids(Fwd.targets(all, A, new ArrayList<String>())), "並びが空なら元の順");
        eq(Arrays.asList(B, C), lids(Fwd.targets(all, A, Arrays.asList(B, B, C, C))), "重なりは 1 つ");
        List<Conv.Item> dup = new ArrayList<>(Arrays.asList(ib, ib, ic));
        eq(Arrays.asList(B, C), lids(Fwd.targets(dup, A, null)), "同じ札は 1 つ");
        eq(0, Fwd.targets(null, A, null).size(), "null の一覧");
        eq(0, Fwd.targets(new ArrayList<Conv.Item>(), A, null).size(), "空の一覧");
        ok(!Fwd.isTarget(null, A), "null の札");
        // 送り元が null（見ている会話が無い）でも落ちない
        eq(Arrays.asList(A, B, C), lids(Fwd.targets(all, null, null)), "送り元が無ければ除かない");
        // 預かり（印 b が外れている間）の会話でも can の send が無ければ対象外
        Can.forget();
        Can.learnLine("can " + B + " -");
        eq(0, Fwd.targets(all, A, null).size(), "can の語が無ければ対象外");
        Can.forget();
    }

    static class Tcp extends ObjsTest.Tcp {
        boolean xfwd;

        public boolean xfwd() {
            return xfwd;
        }
    }

    /** caps に xfwd が無いサーバーへは cfwd を送らない（古いサーバーは知らない行を形の外として接続ごと切る）。 */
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
        String line = Fwd.line(A, B, "渡す");
        ok(!o.canFwd(), "xfwd が無ければ偽");
        eq(Out.Res.DOWN, o.conv(line), "xfwd を言わない受け口へは送らない");
        eq(0, wifi.sent.size(), "何も出ていない");
        eq(Out.Res.OK, o.conv(Conv.csayLine(B, "渡す", false)), "csay は今のまま通る");
        wifi.xfwd = true;
        ok(o.canFwd(), "xfwd があれば真");
        eq(Out.Res.OK, o.conv(line), "xfwd の受け口へは送る");
        ok(wifi.sent.contains(line), "行がそのまま届く");
        wifi.convSay = false;
        ok(!o.canFwd(), "convsay が無ければ偽");
        eq(Out.Res.DOWN, o.conv(line), "convsay が無ければ送らない");
        wifi.convSay = true;
        wifi.conv = false;
        ok(!o.canFwd(), "conv が無ければ偽");
        wifi.conv = true;
        // 古いサーバーの知らない行は、cfwdd の形も含め conv で他の命令と取り違えない
        eq(Out.Res.DOWN, o.conv("cfwdd " + A + " " + B + " ok"), "cfwdd（受け口の行）は電話から送らない");
    }

    static String sign(byte[] key, String nonce, String body) {
        return body + " " + io.github.kobaaiapps.waai.core.Proto.sign(key, "S\n" + nonce, body) + "\n";
    }

    /** Link: caps の xfwd（conv・convsay が前提・接続ごとに読み直す）と、cfwdd の受け渡し（署名つき・形の外は読み飛ばす・xfwd を言わない接続は使わない）。 */
    static void link() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 13);
        final String nonce = "1f1e1d1c1b1a19181716151413121110";
        final java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        final io.github.kobaaiapps.waai.core.Pipe[] cur = {null};
        final StringBuilder part = new StringBuilder();
        final io.github.kobaaiapps.waai.core.Pipe.Sink sink = new io.github.kobaaiapps.waai.core.Pipe.Sink() {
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
        io.github.kobaaiapps.waai.core.Link link = new io.github.kobaaiapps.waai.core.Link(new io.github.kobaaiapps.waai.core.Link.Dialer() {
            public java.net.Socket raw() {
                cur[0] = new io.github.kobaaiapps.waai.core.Pipe(sink);
                return cur[0];
            }

            public java.net.SocketAddress where() {
                return java.net.InetSocketAddress.createUnresolved("ble-side", 0);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }
        }, new io.github.kobaaiapps.waai.core.Link.Creds() {
            public String dev() {
                return "x7pro";
            }

            public byte[] key() {
                return key;
            }
        }, new io.github.kobaaiapps.waai.core.Link.Listener() {
            public void state(io.github.kobaaiapps.waai.core.Link.State s) {
            }

            public void released() {
            }

            public void cfwdd(String from, String to, String word) {
                synchronized (got) {
                    got.add(from + ">" + to + ":" + word);
                }
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "ping");
        StringBuilder w = new StringBuilder();
        w.append(sign(key, nonce, "ok 1")).append(sign(key, nonce, "caps wheelf conv convsay")).append(sign(key, nonce, "cfwdd " + A + " " + B + " ok"));
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        long end = System.currentTimeMillis() + 3000;
        while (!link.capsSeen() && System.currentTimeMillis() < end) Thread.sleep(10);
        Thread.sleep(150);
        ok(!link.xfwdOk(), "caps に xfwd が無ければ偽");
        synchronized (got) {
            eq("[]", got.toString(), "xfwd を言わない接続の cfwdd は使わない");
        }
        w.setLength(0);
        w.append(sign(key, nonce, "caps wheelf conv convsay xfwd"))
                .append(sign(key, nonce, "cfwdd " + A + " " + B + " ok"))
                .append(sign(key, nonce, "cfwdd " + A + " " + B + " queued"))
                .append(sign(key, nonce, "cfwdd xx " + B + " ok"))   // 形の外は読み飛ばす
                .append(sign(key, nonce, "cfwdd " + A + " " + C + " nocan"));
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (got) {
                if (got.size() >= 3) break;
            }
            Thread.sleep(10);
        }
        ok(link.xfwdOk(), "caps の xfwd（conv・convsay と一緒）");
        synchronized (got) {
            eq(Arrays.asList(A + ">" + B + ":ok", A + ">" + B + ":queued", A + ">" + C + ":nocan"), got, "cfwdd を渡す（形の外は読み飛ばす）");
        }
        // conv を言わなければ偽（xfwd だけでは使わない）
        w.setLength(0);
        w.append(sign(key, nonce, "caps wheelf xfwd convsay"));
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        Thread.sleep(200);
        ok(!link.xfwdOk(), "conv が無ければ偽");
        link.stop();
    }
}
