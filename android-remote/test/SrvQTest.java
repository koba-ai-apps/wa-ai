import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Note;
import io.github.kobaaiapps.waai.core.Out;
import io.github.kobaaiapps.waai.core.SrvQ;

/**
 * PC 側のサーバーの預かり（caps srvq）: q・qn・qed の読み・会話ごとの今（並び・消えた物・別の端末の物）・qdel・qnow の行・帯とカードの字・
 * Out の門（srvq を言わないサーバーへは送らない）・作業中でもすぐ送る（canSendBusy）・通知の qfail・Link の受け渡しの試験（javac と java だけ）。
 */
public class SrvQTest {
    static int n;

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

    static final String A = "local_aaaaaaaa-0000-4000-8000-000000000001", B = "local_aaaaaaaa-0000-4000-8000-000000000002";
    static final String I1 = "0123456789ab", I2 = "0123456789ac", I3 = "0123456789ad";

    static String q(String lid, String id, String st, String why, int now, String text) {
        return "q " + lid + " " + id + " " + st + " 1700000000000 " + why + " " + now + " " + b64(text);
    }

    public static void main(String[] a) throws Exception {
        parse();
        store();
        words();
        gate();
        busy();
        note();
        link();
        dlg();
        System.out.println("SrvQTest ok（" + n + "）");
    }

    static void parse() {
        SrvQ.Item it = SrvQ.q(q(A, I1, "fail", "gone", 1, "あとで"));
        eq(A, it.lid, "会話");
        eq(I1, it.id, "番号");
        ok(it.failed() && "gone".equals(it.why) && it.now && it.at == 1700000000000L, "状態・訳・割り込める・時刻");
        eq("あとで", it.text, "文");
        eq("", SrvQ.q(q(A, I1, "wait", "-", 0, "x")).why, "訳の - は空");
        for (String bad : new String[]{q("local_x", I1, "wait", "-", 0, "x"), q(A, "zz", "wait", "-", 0, "x"), q(A, I1, "done", "-", 0, "x"),
                q(A, I1, "wait", "ＸＸ", 0, "x"), q(A, I1, "wait", "-", 2, "x"), "q " + A + " " + I1 + " wait 1 - 0", "q " + A + " " + I1 + " wait 1 - 0 !!"}) {
            eq(null, SrvQ.q(bad), "形の外は読まない: " + bad);
        }
        SrvQ.Did d = SrvQ.qed("qed " + I2 + " busy");
        ok(d != null && I2.equals(d.id) && "busy".equals(d.word), "qed");
        eq(null, SrvQ.qed("qed zz ok"), "番号の形");
        ok(SrvQ.isLine("q x") && SrvQ.isLine("qn x") && SrvQ.isLine("qed x") && !SrvQ.isLine("quit") && !SrvQ.isLine("qx 1"), "行の見分け");
        eq("qdel " + I1, SrvQ.del(I1), "取り消す行");
        eq("qnow " + I1, SrvQ.now(I1), "今すぐ送信の行");
        eq(null, SrvQ.del("../x"), "形の外は作らない");
        eq("srvq 1", SrvQ.CMD_ON, "受け口へ言う語");
    }

    static void store() {
        SrvQ.Store s = new SrvQ.Store();
        SrvQ.Did[] did = new SrvQ.Did[1];
        ok(!s.apply(q(A, I1, "wait", "-", 0, "一つ目"), did), "q だけでは並びは変わらない（qn を待つ）");
        ok(!s.apply(q(A, I2, "wait", "-", 0, "二つ目"), did), "2 件目");
        eq(0, s.items(A).size(), "qn の前は出さない");
        ok(s.apply("qn " + A + " " + I1 + "," + I2, did), "qn で並びが決まる");
        eq(Arrays.asList("一つ目", "二つ目"), texts(s.items(A)), "サーバーの並びの順");
        ok(s.pending(A) && !s.pending(B), "送る前の文がある");
        ok(!s.apply("qn " + A + " " + I1 + "," + I2, did), "同じ並び＝変わらない");
        // 1 件目を送った（q は来ずに qn だけ）・2 件目は送れなかった
        s.apply(q(A, I2, "fail", "gone", 0, "二つ目"), did);
        ok(s.apply("qn " + A + " " + I2, did), "外れた・状態が替わった");
        eq(1, s.items(A).size(), "送った文は消える");
        ok(s.items(A).get(0).failed() && !s.pending(A), "送れなかった文は残る（送る前ではない）");
        eq(s.items(A).get(0), s.find(I2), "番号で引く");
        // 別の会話・別の端末の預かり
        s.apply(q(B, I3, "wait", "-", 1, "べつの会話"), did);
        ok(s.apply("qn " + B + " " + I3, did), "別の会話");
        ok(s.items(B).get(0).now, "割り込める印");
        ok(s.apply("qn " + A + " -", did), "全部消えた");
        eq(0, s.items(A).size(), "- は空");
        ok(!s.apply("qn " + A + " -", did), "空のまま");
        ok(!s.apply("qn " + A + " zz", did) && !s.apply("qn local_x -", did), "形の外は読まない");
        ok(!s.apply("qn " + A + " " + I1, did), "q の来ていない番号は出さない");
        eq(null, did[0], "qed はまだ来ていない");
        s.apply("qed " + I3 + " ok", did);
        ok(did[0] != null && I3.equals(did[0].id), "qed を返す");
        s.clear();
        eq(0, s.items(B).size(), "PC・接続が替わったら捨てる");
        ok(s.items(null).isEmpty(), "会話が無ければ空");
    }

    static List<String> texts(List<SrvQ.Item> l) {
        List<String> out = new ArrayList<>();
        for (SrvQ.Item it : l) out.add(it.text);
        return out;
    }

    static void words() {
        eq("後で送ります（作業の区切りで PC が送信）", SrvQ.note(SrvQ.q(q(A, I1, "wait", "-", 0, "x"))), "待っている（まだ試していない・考え中の訳でない）");
        eq("作業中は差し込めないため、区切りで PC が送信します", SrvQ.note(SrvQ.q(q(A, I1, "wait", "running", 0, "x"))), "考え中で今すぐ送信できない会話＝訳を画面に出す");
        eq("作業中は差し込めないため、区切りで PC が送信します", SrvQ.note(SrvQ.q(q(A, I1, "wait", "busy", 0, "x"))), "busy も同じ");
        eq("後で送ります（PC が送れる状態になるのを待っています）", SrvQ.note(SrvQ.q(q(A, I1, "wait", "zzzz", 0, "x"))), "知らない語の待ちは語を見せない");
        eq("後で送ります（作業の区切りで PC が送信）", SrvQ.note(SrvQ.q(q(A, I1, "wait", "-", 1, "x"))), "待っている（今すぐ送信できる会話）");
        eq("PC の別のアプリ（Orca など）がこの会話を開いているため待っています（閉じると送信）", SrvQ.note(SrvQ.q(q(A, I1, "wait", "inuse", 0, "x"))), "待っている訳が inuse");
        eq("後で送ります（作業の区切りで PC が送信）", SrvQ.note(SrvQ.q(q(A, I1, "wait", "running", 1, "x"))), "ほかの訳の待ちは今の字");
        eq("送信中…", SrvQ.note(SrvQ.q(q(A, I1, "send", "inuse", 0, "x"))), "送っている最中は訳があっても今の字");
        eq("送信中…", SrvQ.note(SrvQ.q(q(A, I1, "send", "-", 0, "x"))), "送っている");
        eq("送れませんでした（会話がありません）", SrvQ.note(SrvQ.q(q(A, I1, "fail", "gone", 0, "x"))), "送れなかった");
        eq("PC でエラーが起きました（zzz）", SrvQ.why("zzz"), "知らない訳は語を添える");
        eq("PC や AI が途中で止まったため、届いたか分かりません", SrvQ.why("unsure"), "再起動・AI の停止");
        eq("作業中のため、PC が預かりました（区切りが付いたら送信します）", SrvQ.saidNote("queued"), "預かった");
        ok(SrvQ.saidNote("full").startsWith("PC の預かりがいっぱいです"), "いっぱい");
        eq(null, SrvQ.saidNote("ok"), "ほかの訳は今までの字");
        eq("取り消しました", SrvQ.didNote("ok", false), "取り消した");
        eq("今の作業に差し込みました", SrvQ.didNote("ok", true), "差し込んだ");
        eq("作業を止めて送信しました", SrvQ.didNote("ok", SrvQ.ASK_STOP), "止めて送った");
        eq("qstop " + I1, SrvQ.ask(SrvQ.ASK_STOP, I1), "確かめた後の止めて送る");
        eq("confirm", SrvQ.CONFIRM, "作業を止めて送る会話の訳の語");
        eq("送信中のため、今は変えられません", SrvQ.didNote("busy", false), "送っている最中");
        ok(SrvQ.didNote("no", true).startsWith("この会話は今は差し込めません"), "差し込めない");
        ok(SrvQ.didNote("no", SrvQ.ASK_STOP).startsWith("この会話は今は作業を止めて送れません"), "止めて送れない");
        SrvQ.Item h = SrvQ.q(q(A, I1, "hold", "-", 0, "止めた後"));
        ok(h != null && h.held() && !h.failed(), "止めた会話の預かり（hold）");
        eq("止めたので預かりを止めています（送る・キャンセル）", SrvQ.note(h), "止めた");
        eq("qgo " + I1, SrvQ.ask(SrvQ.ASK_GO, I1), "今すぐ送る＝預かりを戻す");
        eq("qdel " + I1, SrvQ.ask(SrvQ.ASK_DEL, I1), "取り消す");
        eq(null, SrvQ.ask("x", I1), "知らない種類は作らない");
        eq("預かりを戻しました（区切りで送信します）", SrvQ.didNote("ok", SrvQ.ASK_GO), "戻した");
        eq("今すぐ送る", SrvQ.GO(), "ボタンの字（PC 版と同じ）");
        eq("編集", SrvQ.EDIT(), "ボタンの字（PC 版と同じ）");
        eq("今すぐ送信", SrvQ.NOW(), "ボタンの字（PC 版と同じ）");
        eq("作業を止めて送信", SrvQ.STOP_ASK_YES(), "確かめの字（PC 版と同じ）");
    }

    static class FakeTcp implements Out.Tcp {
        final java.util.Set<String> caps;
        final List<String> sent = new ArrayList<>();

        FakeTcp(String... c) {
            caps = new java.util.HashSet<>(Arrays.asList(c));
        }

        public boolean up() { return true; }
        public boolean send(String line) { sent.add(line); return true; }
        public void move(int dx, int dy) { }
        public boolean choices() { return true; }
        public boolean conv() { return caps.contains("conv"); }
        public boolean convSay() { return caps.contains("convsay"); }
        public boolean srvQ() { return caps.contains("srvq"); }
        public boolean cliSay() { return caps.contains("clisay"); }
        public boolean cliDlg() { return caps.contains("clidlg"); }
    }

    static Out out(FakeTcp wifi) {
        Out o = new Out(new FakeTcp(), wifi, new Out.Bt() {
            public boolean up() {
                return false;
            }

            public boolean report(int id, byte[] data) {
                return false;
            }

            public void drop() {
            }
        }, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o.setRoute(Out.Route.WIFI);
        return o;
    }

    static void gate() {
        FakeTcp old = new FakeTcp("conv", "convsay");
        Out o = out(old);
        eq(Out.Res.DOWN, o.conv(SrvQ.CMD_ON), "srvq を言わない受け口へ srvq 1 を送らない（知らない命令で切られる）");
        eq(Out.Res.DOWN, o.conv(SrvQ.del(I1)), "qdel も");
        ok(!o.canSrvQ(), "言わない受け口＝今まで通りスマホが預かる");
        FakeTcp neu = new FakeTcp("conv", "convsay", "srvq");
        o = out(neu);
        ok(o.canSrvQ(), "使える");
        eq(Out.Res.OK, o.conv(SrvQ.CMD_ON), "srvq 1");
        eq(Out.Res.OK, o.conv(SrvQ.del(I1)), "qdel");
        eq(Out.Res.OK, o.conv(SrvQ.now(I1)), "qnow");
        eq(Out.Res.OK, o.conv(SrvQ.ask(SrvQ.ASK_GO, I1)), "qgo");
        eq(Out.Res.OK, o.conv(SrvQ.ask(SrvQ.ASK_STOP, I1)), "qstop");
        eq(Out.Res.DOWN, o.conv("srvq 0"), "1 だけ");
        eq("[srvq 1, qdel " + I1 + ", qnow " + I1 + ", qgo " + I1 + ", qstop " + I1 + "]", neu.sent.toString(), "送った行");
        ok(!out(new FakeTcp("conv", "srvq")).canSrvQ(), "打てない受け口（会話の板だけ）は使わない");
    }

    static void busy() {
        Conv.Board bd = new Conv.Board();
        bd.watch(A);
        bd.start(A, 3);
        bd.state(3, "busy");
        Conv.Item app = Conv.sessions("sessions " + A + "," + b64("アプリ") + ",5,r,-,claude").get(0);
        Conv.Item ro = Conv.sessions("sessions " + A + "," + b64("読むだけ") + ",5,ro,-,codex").get(0);
        ok(!Conv.canSendBusy(bd, A, A, app, true, false), "srvq の無い時は今まで通り（Claude のアプリは後で送る）");
        ok(Conv.canSendBusy(bd, A, A, app, true, true), "srvq なら作業中でもすぐ送る（サーバーが預かる）");
        ok(!Conv.canSendBusy(bd, A, A, ro, true, true), "閲覧のみの会話は送らない");
        ok(!Conv.canSendBusy(bd, A, B, app, true, true), "欄の会話が違えば送らない");
        bd.state(3, "idle");
        ok(!Conv.canSendBusy(bd, A, A, app, true, true), "作業中でなければ普通の送り（canSend）");
    }

    static void note() {
        Note.Msg m = Note.parse("nt sabc qfail " + A + " " + b64("直す仕事") + " 1700000000000");
        ok(m != null && Note.QFAIL.equals(m.item.kind), "qfail を読む");
        eq("送れませんでした", Note.head(Note.QFAIL), "見出し");
        eq("「直す仕事」へ後で送る文を送れませんでした（会話を開いて確かめてください）", Note.body(m.item), "本文（文は載せない）");
        eq("許可待ち 1・送れなかった 2", Note.summary(1, 0, 0, 0, 2), "まとめ");
        eq("許可待ち 1", Note.summary(1, 0, 0, 0), "前のまとめも同じ");
    }

    /** Link が q・qn・qed を受け手へ渡す（caps に srvq の接続だけ・署名の合わない行は切る）。 */
    static void link() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 9);
        final String nonce = "0f0e0d0c0b0a09080706050403020100";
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

            public void srvq(String body) {
                synchronized (got) {
                    got.add(body);
                }
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "ping");
        StringBuilder w = new StringBuilder();
        for (String body : new String[]{"ok 1", "caps wheelf conv convsay", "qn " + A + " -"}) {
            w.append(body).append(' ').append(io.github.kobaaiapps.waai.core.Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        long end = System.currentTimeMillis() + 3000;
        while (!link.capsSeen() && System.currentTimeMillis() < end) Thread.sleep(10);
        Thread.sleep(150);
        ok(!link.srvQOk(), "caps に無ければ偽");
        synchronized (got) {
            eq("[]", got.toString(), "srvq を言わない接続の行は使わない");
        }
        w.setLength(0);
        for (String body : new String[]{"caps wheelf conv convsay srvq", q(A, I1, "wait", "-", 0, "あとで"), "qn " + A + " " + I1, "qed " + I1 + " ok"}) {
            w.append(body).append(' ').append(io.github.kobaaiapps.waai.core.Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (got) {
                if (got.size() >= 3) break;
            }
            Thread.sleep(10);
        }
        ok(link.srvQOk(), "caps の srvq（conv・convsay と一緒）");
        synchronized (got) {
            eq(Arrays.asList(q(A, I1, "wait", "-", 0, "あとで"), "qn " + A + " " + I1, "qed " + I1 + " ok"), got, "q・qn・qed を渡す（署名を外して）");
        }
        link.stop();
    }

    /** 預かりの訳の言い方（dialog・pcwait 等）・長く続いた知らせ（10 分）・「閉じて送る」（clidlg）の行と関所・訳の字。偽の行で書く。 */
    static void dlg() {
        SrvQ.Item d = SrvQ.q(q(A, I1, "wait", "dialog", 0, "文"));
        eq("PC で画面（ダイアログ）が開いているため待っています（閉じると送ります）", SrvQ.note(d), "待ちの訳 dialog");
        eq("PC で答えが要る画面です（PC で答えると送ります）", SrvQ.note(SrvQ.q(q(A, I1, "wait", "pcwait", 0, "文"))), "待ちの訳 pcwait");
        eq("許可か質問の答え待ちです（答えると送ります）", SrvQ.note(SrvQ.q(q(A, I1, "wait", "noadd", 0, "文"))), "待ちの訳 noadd");
        eq("後で送ります（作業の区切りで PC が送信）", SrvQ.note(SrvQ.q(q(A, I1, "wait", "-", 0, "文"))), "理由の無い待ちは今までの字");
        ok(!SrvQ.note(SrvQ.q(q(A, I1, "wait", "zzzz", 0, "文"))).contains("zzzz"), "知らない語は見せない");
        eq("作業中は差し込めないため、区切りで PC が送信します", SrvQ.note(SrvQ.q(q(A, I1, "wait", "running", 0, "文"))), "running は今までの字");
        eq("送れませんでした（PC で画面（ダイアログ）が開いています）", SrvQ.note(SrvQ.q(q(A, I1, "fail", "dialog", 0, "文"))), "送れなかった dialog");
        ok(SrvQ.why("untrusted").contains("信頼") && SrvQ.why("copy").contains("写し") && SrvQ.why("nodir").contains("フォルダ"), "起こし直せない訳の言い方");
        // 閉じて送るボタンの出し分け
        ok(SrvQ.canClose(d, true), "dialog の待ちで clidlg を言う受け口＝出す");
        ok(!SrvQ.canClose(d, false), "clidlg を言わない受け口には出さない");
        ok(!SrvQ.canClose(SrvQ.q(q(A, I1, "wait", "pcwait", 0, "文")), true), "pcwait には出さない（PC で答える）");
        ok(!SrvQ.canClose(SrvQ.q(q(A, I1, "fail", "dialog", 0, "文")), true), "送れなかった物には出さない");
        // 10 分続いたら知らせ（時計を差し替える）
        SrvQ.Store st = new SrvQ.Store();
        st.clockMs = 1_000_000L;
        st.apply(q(A, I1, "wait", "dialog", 0, "文"), null);
        st.apply("qn " + A + " " + I1, null);
        SrvQ.Item it = st.items(A).get(0);
        st.clockMs = 1_000_000L + 9 * 60_000L;
        eq(null, st.longNote(it), "9 分では知らせない");
        st.clockMs = 1_000_000L + 10 * 60_000L;
        eq("10 分以上この状態です。PC の様子を確かめてください", st.longNote(it), "10 分で知らせる");
        // 訳が替われば数え直す
        st.apply(q(A, I1, "wait", "pcwait", 0, "文"), null);
        st.apply("qn " + A + " " + I1, null);
        it = st.items(A).get(0);
        eq(null, st.longNote(it), "訳が替われば数え直す");
        // 作業の区切りを待つだけの待ちは知らせない
        st.apply(q(A, I2, "wait", "running", 0, "文"), null);
        st.apply("qn " + A + " " + I1 + "," + I2, null);
        st.clockMs += 60 * 60_000L;
        eq(null, st.longNote(st.find(I2)), "running は長くても普通の待ち");
        ok(st.longNote(st.find(I1)) != null, "pcwait は長く続けば知らせる");
        // 行と関所
        eq("clidlg " + A + " close", Conv.cliDlgLine(A), "clidlg の行");
        eq(null, Conv.cliDlgLine("x y"), "形の外は作らない");
        ok(Conv.isCliDlgLine("clidlg " + A + " close") && !Conv.isCliDlgLine("clidlg " + A + " open") && !Conv.isCliDlgLine("clidlg local_x close"), "関所の形");
        FakeTcp old = new FakeTcp("conv", "convsay", "clisay");
        eq(Out.Res.DOWN, out(old).conv("clidlg " + A + " close"), "clidlg を言わない受け口へは送らない");
        FakeTcp neu = new FakeTcp("conv", "convsay", "clisay", "clidlg");
        Out o = out(neu);
        ok(o.canCliDlg(), "clidlg を言う受け口は使える");
        eq(Out.Res.OK, o.conv("clidlg " + A + " close"), "送れる");
        eq("clidlg " + A + " close", neu.sent.get(neu.sent.size() - 1), "送った行");
        // 接続の始めの「clidlg 1」（新しい訳の語を読むと言う）
        eq("clidlg 1", Conv.CLIDLG_ON, "言う語");
        ok(Conv.isCliDlgMode("clidlg 1") && Conv.isCliDlgMode("clidlg 0") && !Conv.isCliDlgMode("clidlg 2") && !Conv.isCliDlgMode("clidlg") && !Conv.isCliDlgMode("clidlg  1") && !Conv.isCliDlgMode(null), "1・0 だけ");
        eq(Out.Res.DOWN, out(old).conv(Conv.CLIDLG_ON), "clidlg を言わない受け口へは clidlg 1 を送らない（知らない命令で切られる）");
        eq(Out.Res.DOWN, out(new FakeTcp("conv", "convsay", "clidlg")).conv(Conv.CLIDLG_ON), "clisay の無い受け口へも送らない（受け口は clisay と一緒の時だけ受ける）");
        eq(Out.Res.OK, o.conv(Conv.CLIDLG_ON), "clidlg 1 を送れる");
        eq("clidlg 1", neu.sent.get(neu.sent.size() - 1), "送った行（clidlg 1）");
        eq(Out.Res.OK, o.conv(Conv.CLIDLG_OFF), "clidlg 0 も送れる");
        eq("clidlg 0", neu.sent.get(neu.sent.size() - 1), "送った行（clidlg 0）");
        eq(Out.Res.DOWN, o.conv("clidlg 2"), "0・1 の外は送らない");
        // 訳
        eq("画面を閉じました（送ります）", Conv.dlgDidNote("ok"), "閉じた");
        ok(Conv.dlgDidNote("no").contains("閉じられません"), "閉じられない");
        eq("画面を閉じました（送ります）", Conv.cliDidNote("dlg", "ok"), "cli did の dlg");
        eq(new String[]{A, "dlg", "ok"}[1], Conv.cliDid("cli did " + A + " dlg ok")[1], "cli did dlg を読む");
        ok(Conv.cliSayNote("dialog").contains("ダイアログ") && Conv.cliSayNote("pcwait").contains("答えが要る"), "送る時の訳 dialog・pcwait");
        ok(io.github.kobaaiapps.waai.core.Model.permSaidNote("dialog").contains("ダイアログ") && io.github.kobaaiapps.waai.core.Model.said2Note("pcwait") != null, "モデル・権限を替える時の訳");
    }
}
