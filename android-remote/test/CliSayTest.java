import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.CliAll;
import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Link;
import io.github.kobaaiapps.waai.core.Out;
import io.github.kobaaiapps.waai.core.Pipe;
import io.github.kobaaiapps.waai.core.Proto;

/**
 * 一覧に出す CLI の会話の日数（cliall・CliAll）と、CLI の会話へ文字を送る（clisay・markCliSay・訳）の試験（javac と java だけ）。
 * 新しい口は caps に cliallsel・clisay を言うサーバーだけ＝言わないサーバーへは送らない（送ると接続が切れる）・今まで通り閲覧のみ。
 */
public class CliSayTest {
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

    static String lid(int i) {
        return String.format("local_%08x-0000-4000-8000-%012x", i, i);
    }

    public static void main(String[] a) throws Exception {
        cliAll();
        gate();
        mark();
        notes();
        link();
        realLine();
        say2();
        sayNl();
        echo();
        stop();
        System.out.println("CliSayTest ok（" + n + "）");
    }

    // ---- clistop＝印 b の CLI の会話にも止める・止めるの訳・答え待ちの案内

    static void stop() {
        // caps: clisay と一緒に clistop を言うサーバーだけ
        Tcp t = new Tcp();
        Out o = new Out(t, new Tcp(), new Out.Bt() {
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
        o.setRoute(Out.Route.USB);
        t.cliSay = true;
        ok(!o.canCliStop(), "clistop を言わなければ偽");
        t.cliStop = true;
        ok(o.canCliStop(), "clisay と clistop で真");
        t.cliSay = false;
        ok(!o.canCliStop(), "clisay が無ければ clistop だけでは真にしない");
        // 止めるを出すカード: 印 l は今まで通り・印 b は clistop の時だけ・印 o だけのカードとアプリの会話は出さない
        List<Conv.Item> l = Conv.markCliSay(Conv.sessions("sessions " + lid(1) + "," + b64("裏") + ",1000,ob,-,claude " + lid(2) + "," + b64("読むだけ") + ",1000,o,-,claude "
                + lid(3) + "," + b64("アプリ") + ",1000,-,-,claude"));
        ok(l != null && l.size() == 3, "一覧が読める");
        ok(Conv.canStop(l.get(0), true) && !Conv.canStop(l.get(0), false), "印 b の札は clistop の時だけ");
        ok(!Conv.canStop(l.get(1), true), "印 o だけの札には出さない");
        ok(!Conv.canStop(l.get(2), true), "アプリの会話には出さない");
        ok(!Conv.canStop(null, true), "札が無ければ出さない");
        // 止めるの訳
        eq("止めています…", Conv.cliDidNote("stop", "slow"), "slow");
        ok(Conv.cliDidNote("stop", "noadd").startsWith("答え待ちのため止められません"), "noadd");
        eq("止めました", Conv.cliDidNote("stop", "ok"), "ok は今まで通り");
        ok(Conv.cliDidNote("stop", "idle").startsWith("止めるものがありません"), "idle は今まで通り");
        ok(!Conv.cliDidNote("perm", "slow").equals("止めています…"), "許可の訳には使わない");
        // 答え待ちの知らせ（サーバーの cb … n）が一番新しい塊の間だけ案内を出す
        Conv.Board bd = board(lid(1), 1, 1, -2);
        ok(!Conv.askWaiting(bd), "知らせが無い");
        ok(bd.add(Conv.block("cb 1 3 n 1000 " + b64("⏸ 許可か質問の答え待ちです。Wa-Ai では答えられないので、Claude のアプリ（Remote Control）か PC の画面で答えてください"))), "知らせの塊");
        ok(Conv.askWaiting(bd), "知らせが一番新しい");
        ok(bd.add(Conv.block("cb 1 4 a 1000 " + b64("続きの答え"))), "答えが来た");
        ok(!Conv.askWaiting(bd), "後ろに答えが来たら外れる");
        Conv.Board other = board(lid(1), 1, 1);
        ok(other.add(Conv.block("cb 1 2 n 1000 " + b64("⏳ 別の知らせ"))), "別の知らせ");
        ok(!Conv.askWaiting(other), "別の知らせでは出さない");
        ok(!Conv.askWaiting(null), "板が無い");
    }

    static void cliAll() {
        eq("cliall 0", CliAll.line(0), "既定は動いている会話だけ");
        eq("cliall 1", CliAll.line(1), "1 日");
        eq("cliall 3", CliAll.line(2), "3 日");
        eq("cliall 7", CliAll.line(3), "7 日");
        eq("cliall 30", CliAll.line(4), "30 日");
        eq("cliall 0", CliAll.line(99), "壊れた番号は既定");
        eq("cliall 0", CliAll.line(-1), "負の番号も既定");
        eq(5, CliAll.NAMES.length, "選び肢は 5 つ");
        for (int i = 0; i < 5; i++) ok(CliAll.valid(CliAll.line(i)), "言う行は許す表の中: " + i);
        for (String bad : new String[]{"cliall", "cliall ", "cliall 2", "cliall 31", "cliall -1", "cliall 07", "cliall 30 ", "cliall 3,7", "cliall x"}) {
            ok(!CliAll.valid(bad), "形・日数の外は許さない: " + bad);
        }
        ok(!CliAll.valid(null), "null は許さない");
        // 接続ごとに言う（別の道・別の接続で言った物を今の分と数えない）
        ok(!CliAll.needs(1, 5, 1, 5, 0, 0), "同じ接続・同じ選び＝言わない");
        ok(CliAll.needs(1, 6, 1, 5, 0, 0), "つなぎ直した（接続の番が替わった）＝言い直す");
        ok(CliAll.needs(0, 5, 1, 5, 0, 0), "別の道で言った物は今の道の分と数えない");
        ok(CliAll.needs(1, 5, -1, -1, 0, -1), "まだ言っていない（既定の 0 でも接続ごとに 1 回は言う）");
        ok(CliAll.needs(1, 5, 1, 5, 3, 0), "⚙ で選びを替えた＝言い直す");
    }

    // ---- 送る口: caps に cliallsel のサーバーだけ cliall を送る

    static class Tcp implements Out.Tcp {
        final List<String> sent = new ArrayList<>();
        boolean conv = true, cliAllSel, cliSay, cliSay2, cliSayNl, cliSayNl2, cliStop, convSay = true;

        public boolean up() {
            return true;
        }

        public boolean send(String cmd) {
            sent.add(cmd);
            return true;
        }

        public void move(int dx, int dy) {
        }

        public boolean choices() {
            return true;
        }

        public boolean conv() {
            return conv;
        }

        public boolean convSay() {
            return convSay;
        }

        public boolean cliAllSel() {
            return cliAllSel;
        }

        public boolean cliSay() {
            return cliSay;
        }

        public boolean cliSay2() {
            return cliSay2;
        }

        public boolean cliSayNl() {
            return cliSayNl;
        }

        public boolean cliSayNl2() {
            return cliSayNl2;
        }

        public boolean cliStop() {
            return cliStop;
        }
    }

    static void gate() {
        Tcp wifi = new Tcp();
        Out o = new Out(new Tcp(), wifi, new Out.Bt() {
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
        ok(!o.canCliAllSel() && !o.canCliSay(), "caps に無ければ偽");
        eq(Out.Res.DOWN, o.conv("cliall 0"), "cliallsel を言わない受け口へ cliall は送らない（送ると接続が切れる）");
        ok(wifi.sent.isEmpty(), "送りの列にも入らない");
        wifi.cliAllSel = true;
        ok(o.canCliAllSel(), "caps に cliallsel があれば真");
        for (int d : CliAll.DAYS) eq(Out.Res.OK, o.conv("cliall " + d), "cliallsel を言う受け口へは日数 " + d + " を送る");
        eq("[cliall 0, cliall 1, cliall 3, cliall 7, cliall 30]", wifi.sent.toString(), "行がそのまま届く");
        eq(Out.Res.DOWN, o.conv("cliall 2"), "表の外の日数は言わない");
        eq(Out.Res.DOWN, o.conv("cliall"), "引数の無い cliall は言わない");
        wifi.conv = false;
        ok(!o.canCliAllSel(), "会話の板（conv）を言わない受け口は偽");
        eq(Out.Res.DOWN, o.conv("cliall 0"), "conv の無い受け口へは送らない");
        wifi.conv = true;
        // CLI の会話へ送れるか（csay は今の口・caps の条件は canCliSay）
        ok(!o.canCliSay(), "clisay を言わなければ偽（今まで通り閲覧のみ）");
        wifi.cliSay = true;
        ok(o.canCliSay(), "clisay と convsay を言えば真");
        wifi.convSay = false;
        ok(!o.canCliSay(), "convsay が無ければ clisay だけでは真にしない");
        wifi.convSay = true;
        // 送れる印 b を言う clisay 1（caps に clisay のサーバーだけ・0 と 1 だけ）
        wifi.cliSay = false;
        eq(Out.Res.DOWN, o.conv("clisay 1"), "clisay を言わない受け口へ clisay 1 は送らない（送ると切れる）");
        wifi.cliSay = true;
        eq(Out.Res.OK, o.conv("clisay 1"), "clisay を言う受け口へは clisay 1");
        eq(Out.Res.OK, o.conv("clisay 0"), "戻す clisay 0");
        eq(Out.Res.DOWN, o.conv("clisay 2"), "0・1 以外は送らない");
        eq(Out.Res.DOWN, o.conv("clisay"), "引数の無い clisay は送らない");
        eq(Out.Res.DOWN, o.conv("clisay 01"), "形の違う値は送らない");
        wifi.sent.clear();
        eq(Out.Res.OK, o.conv("csay " + lid(1) + " " + b64("こんにちは")), "csay はそのまま送れる");
    }

    // ---- 一覧: 担当 claude で印 o のカードを送れるカードにする（clisay の接続だけ）

    static List<Conv.Item> list() {
        String line = "sessions " + lid(1) + "," + b64("CLI の会話") + ",1000,ob,-,claude"       // CLI の会話で、裏で今送れる（印 b）
                + " " + lid(6) + "," + b64("送れない CLI の会話") + ",1000,o,-,claude"          // CLI の会話だが印 b が無い（対話・済んだ・考え中＝閲覧のみのまま）
                + " " + lid(7) + "," + b64("動いた CLI の会話") + ",1000,rob,-,claude"          // 最近動いた物（rob）
                + " " + lid(2) + "," + b64("Codex の会話") + ",1000,o,-,codex"                     // 別の担当の読むだけ
                + " " + lid(3) + "," + b64("PC の Claude") + ",1000,-,-,claude"                    // Claude のアプリのウィンドウ
                + " " + lid(4) + "," + b64("電話で始めた CLI") + ",1000,al,-,claude"                // スマホで始めた CLI の会話（動いている）
                + " " + lid(5) + "," + b64("エージェント") + ",1000,a,-,claude";
        List<Conv.Item> l = Conv.sessions(line);
        if (l == null) throw new AssertionError("一覧が読めない");
        return l;
    }

    static void mark() {
        List<Conv.Item> l = list();
        ok(l.get(0).ro && !l.get(0).cliSay && l.get(0).sendMark, "言わない受け口（markCliSay を呼ばない）では印 b があっても閲覧のみ");
        ok(l.get(0).pcWin() && l.get(0).ro, "（今まで通り）");
        l = Conv.markCliSay(list());
        Conv.Item c = l.get(0);
        ok(c.cliSay && !c.ro, "clisay の受け口では印 o の claude の札を送れる札にする（閲覧のみを外す）");
        ok(!c.pcWin(), "Claude のアプリの窓の機能（モデル・「/」・📎）は出さない");
        ok(l.get(1).ro && !l.get(1).cliSay && !l.get(1).sendMark, "印 o だけの札（印 b が無い）は閲覧のみのまま");
        ok(!l.get(2).ro && l.get(2).cliSay && l.get(2).recent, "最近動いた物（rob）も印 b なら送れる");
        ok(l.get(3).ro && !l.get(3).cliSay, "別の係（codex）の読むだけの札は今まで通り");
        ok(!l.get(4).cliSay && !l.get(4).ro && l.get(4).pcWin(), "Claude のアプリの窓の札はそのまま");
        ok(!l.get(5).cliSay && l.get(5).live, "電話で始めた CLI の会話は今まで通り（印 l）");
        ok(!l.get(6).cliSay && l.get(6).agent, "エージェントの会話もそのまま");
        eq(null, Conv.markCliSay(null), "null はそのまま");
        // 一覧の字に「閲覧のみ」を出さない
        ok(!Conv.rowSub(c, true).contains("閲覧のみ"), "送れる札の行に閲覧のみを出さない");
        ok(Conv.rowSub(Conv.sessions("sessions " + lid(1) + "," + b64("t") + ",1000,o,-,claude").get(0), true).contains("閲覧のみ"), "言わない受け口は閲覧のみのまま");
        ok(Conv.sessions("sessions " + lid(1) + "," + b64("t") + ",1000,srafolb,-,claude") != null, "印の並び s r a f o l b が読める");
        eq(null, Conv.sessions("sessions " + lid(1) + "," + b64("t") + ",1000,bo,-,claude"), "並びの外（b が前）は読まない");
    }

    static void notes() {
        eq("CLI の会話に送りました（答えはこの画面に出ます）", Conv.cliSayNote("ok"), "ok");
        ok(Conv.cliSayNote("maybe").contains("確認できません"), "maybe は届いたか分からない");
        ok(Conv.cliSayNote("running").contains("考え中"), "running");
        ok(Conv.cliSayNote("noadd").contains("答え待ち"), "noadd");
        ok(Conv.cliSayNote("slow").contains("送れたか分かりません"), "slow（PC 版と同じ意味）");
        ok(Conv.cliSayNote("untrusted").contains("信頼されていない") && Conv.cliSayNote("untrusted").contains("送っていません"), "untrusted（止まっている会話を起こす時）");
        ok(Conv.cliSayNote("copy").contains("写しの会話") && Conv.cliSayNote("copy").contains("元の会話は止まったまま"), "copy（別の番号で起きた）");
        ok(Conv.cliSayNote("nodir").contains("作業フォルダ") && !Conv.cliSayNote("nodir").contains("動いていない"), "nodir（動いていないせいではない）");
        ok(Conv.cliSayNote("unsafe").contains("/ @ ! #") && Conv.cliSayNote("unsafe").contains("制御の字") && !Conv.cliSayNote("unsafe").contains("頭が"), "unsafe（行の頭と制御の字・改行の訳ではない）");
        ok(Conv.cliSayNote("unknown").contains("様子が分からない"), "unknown");
        for (String w : new String[]{"ok", "maybe", "stop", "ro", "newline", "unsafe", "unknown", "nohint", "busy", "gone", "running", "noadd", "deelev", "fail", "none", "slow", "error", "untrusted", "copy", "nodir"}) {
            String t = Conv.cliSayNote(w);
            ok(t != null && !t.isEmpty(), "語ごとに訳がある: " + w);
            for (String old : new String[]{"板", "札", "釦", "窓", "鍵", "道具", "見張り", "受け口"}) ok(!t.contains(old), "旧い言い方を使わない: " + w + "/" + old);
        }
        ok(Conv.cliSayNote("zzz") != null, "知らない語も何か返す");
        // 送ったか分からない（maybe）: 元の文を帯で見せて、PC の会話で確かめてもらう（欄は呼ぶ側が空にする）
        String mb = Conv.cliSayNote("maybe", "こんにちは\nさようなら");
        ok(mb.contains("PC の会話で届いたか確かめてください") && mb.contains("こんにちは さようなら"), "maybe は元の文を見せる（改行は空白に）");
        ok(Conv.cliSayNote("maybe", "あ".repeat(60)).contains("…"), "長い文は 40 字で切る");
        ok(!Conv.cliSayNote("maybe", null).contains("送った文"), "文が無ければ文の部分は出さない");
        // 一般の言葉（PC の裏・閲覧のみ…の言い回しを使わない）
        ok(Conv.cliSayNote("ro").contains("今は動いていないため送れません"), "ro は一般の言葉で");
        ok(!Conv.cliSayNote("ro").contains("裏"), "「裏」と言わない");
        ok(Conv.cliSayNote("newline").contains("改行は送れません"), "改行の訳");
        // 送る前に止める文（改行・空・頭が @ / !）
        eq("newline", Conv.cliSayBlock("a\nb"), "改行は止める（受け口が断る）");
        eq("newline", Conv.cliSayBlock("a\rb"), "CR も止める");
        eq("nohint", Conv.cliSayBlock(""), "空は止める");
        eq("unsafe", Conv.cliSayBlock("#メモ"), "頭が # は止める（受け口が断る）");
        eq("unsafe", Conv.cliSayBlock("＃メモ"), "全角の # も");
        eq("unsafe", Conv.cliSayBlock("＠a"), "全角の @ も");
        eq("unsafe", Conv.cliSayBlock("！ls"), "全角の ! も");
        eq("unsafe", Conv.cliSayBlock("／help"), "全角の / も");
        eq("unsafe", Conv.cliSayBlock("  /help"), "空白の後の頭が / も止める");
        eq("unsafe", Conv.cliSayBlock("\u3000#x"), "全角空白の後の # も");
        eq("unsafe", Conv.cliSayBlock("a\u007fb"), "DEL は止める");
        eq("unsafe", Conv.cliSayBlock("a\u0085b"), "C1 の字は止める");
        eq("unsafe", Conv.cliSayBlock("a\tb"), "制御の字（タブ）は止める");
        eq(null, Conv.cliSayBlock("あ # い"), "頭でない # は送れる");
        eq(null, Conv.cliSayBlock("a/b"), "文の途中の / は送れる");
        eq("unsafe", Conv.cliSayBlock("/help"), "頭が / は止める");
        eq(null, Conv.cliSayBlock("こんにちは"), "ふつうの 1 行は送れる");
        ok(Conv.cliSaySending().contains("30 秒"), "送っている間は 30 秒ほどかかると伝える");
        // 答えの行は今の csaid の形のまま
        Object[] r = Conv.csaid("csaid " + lid(1) + " maybe .");
        eq("maybe", r[1], "csaid の語はそのまま読める");
        eq(null, r[2], "頭は無し");
        // 頭が / @ ! の文は送る前に止める（今の Reply.unsafe）
        ok(io.github.kobaaiapps.waai.core.Reply.unsafe("/help"), "頭が / は止める");
        ok(io.github.kobaaiapps.waai.core.Reply.unsafe("@a"), "頭が @ は止める");
        ok(io.github.kobaaiapps.waai.core.Reply.unsafe("!ls"), "頭が ! は止める");
        ok(!io.github.kobaaiapps.waai.core.Reply.unsafe("こんにちは"), "ふつうの文は送れる");
    }

    // ---- Link: caps の出し分けと、一覧の印付け

    static void link() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 9);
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

            public void convList(List<Conv.Item> items) {
                synchronized (got) {
                    got.add(items.get(0).ro + "/" + items.get(0).cliSay);
                }
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "ping");
        String ses = "sessions " + lid(1) + "," + b64("CLI の会話") + ",1000,ob,-,claude";
        String sesO = "sessions " + lid(1) + "," + b64("CLI の会話") + ",1000,o,-,claude";
        // caps に clisay・cliallsel が無い接続: 今まで通り閲覧のみ
        StringBuilder w = new StringBuilder();
        for (String body : new String[]{"ok 1", "caps wheelf conv convsay", ses}) w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        long end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (got) {
                if (got.size() >= 1) break;
            }
            Thread.sleep(10);
        }
        ok(!link.cliSayOk() && !link.cliAllSelOk(), "caps に無ければ偽");
        synchronized (got) {
            eq("[true/false]", got.toString(), "clisay を言わない接続は閲覧のみのまま");
        }
        // clisay だけ（convsay が無い）は送れる扱いにしない
        w.setLength(0);
        for (String body : new String[]{"caps wheelf conv clisay", ses}) w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (got) {
                if (got.size() >= 2) break;
            }
            Thread.sleep(10);
        }
        ok(!link.cliSayOk(), "convsay が無ければ clisay だけでは偽");
        // clisay・convsay・cliallsel
        w.setLength(0);
        for (String body : new String[]{"caps wheelf conv convsay clisay cliallsel", ses}) w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (got) {
                if (got.size() >= 3) break;
            }
            Thread.sleep(10);
        }
        ok(link.cliSayOk() && link.cliAllSelOk(), "caps に clisay・cliallsel があれば真");
        synchronized (got) {
            eq("[true/false, true/false, false/true]", got.toString(), "clisay の接続は印 b の札を送れる札にする");
        }
        // 印 o だけのカードは、clisay の接続でも閲覧のみのまま
        w.setLength(0);
        w.append(sesO).append(' ').append(Proto.sign(key, "S\n" + nonce, sesO)).append('\n');
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (got) {
                if (got.size() >= 4) break;
            }
            Thread.sleep(10);
        }
        synchronized (got) {
            eq("true/false", got.get(3), "clisay の接続でも印 o だけの札は閲覧のみ");
        }
        link.stop();
    }

    // ---- サーバーが実際に送ったカードの行を、caps → clisay 1 の ok → sessions の順に
    // Link へ流し、画面が使うカード（一覧の最後の物）の ro が偽・cliSay が真になるか（順を入れ替えても）

    static final String REAL_LID = "local_d2e5178d-8032-43fa-9a80-4816a683ae9f";
    static final String REAL_B = REAL_LID + ",QUnpgKPmkLrjgr3jg5Xjg4jjga7op6PmnpDjgajoqIjnlLvvvKDoh6o,1797038420697,rob,-,claude";
    static final String REAL_O = REAL_LID + ",QUnpgKPmkLrjgr3jg5Xjg4jjga7op6PmnpDjgajoqIjnlLvvvKDoh6o,1797038420697,ro,-,claude";   // clisay 1 の前の一覧（印 b なし）
    static final String CAPS = "caps wheelf conv side mwatch smeta convsay files agents agentsro afiles slash slash2 model usage usage2 native cliallsel clisay nsay cxnote objs cxmodel clilive cliagy cliauth cliauth2 cliopts clinew2 agyboost";

    static void realLine() throws Exception {
        List<Conv.Item> l = Conv.sessions("sessions " + REAL_B);
        ok(l != null && l.size() == 1, "実物の行が読める");
        Conv.Item it = l.get(0);
        ok(it.ro && it.sendMark && it.recent && !it.agent && !it.live && "claude".equals(it.src), "実物の印 rob＝最近・読むだけ・送れる・係 claude");
        eq("AI連携ソフトの解析と計画＠自", it.title, "実物の名前");
        // caps → clisay 1 の ok → sessions（印 b）
        eq("false/true", lastOf(new String[]{"ok 1", CAPS, "ok 2", "sessions " + REAL_B}), "caps → ok → sessions（印 b）で送れる札");
        // caps → sessions（印 b なし＝clisay 1 より前の一覧）→ ok → sessions（印 b・サーバーが送り直す）
        eq("false/true", lastOf(new String[]{"ok 1", CAPS, "sessions " + REAL_O, "ok 2", "sessions " + REAL_B}), "印 b の無い一覧の後に印 b の一覧が来れば送れる札");
        // caps → sessions（印 b）→ ok（返事が一覧より後）
        eq("false/true", lastOf(new String[]{"ok 1", CAPS, "sessions " + REAL_B, "ok 2"}), "返事より先に印 b の一覧が来ても送れる札");
        // 印 b の一覧の後に、印 b の無い一覧が来たら閲覧のみへ戻る（サーバーが送れないと言った＝正しい戻り）
        eq("true/false", lastOf(new String[]{"ok 1", CAPS, "sessions " + REAL_B, "sessions " + REAL_O}), "印 b が外れた一覧では閲覧のみ");
    }

    // ---- caps の clisay2（印 b の CLI の会話にも 📎・「/」）・送る前の検査・出し分け

    static Out outOf(Tcp wifi) {
        Out o = new Out(new Tcp(), wifi, new Out.Bt() {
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

    static List<io.github.kobaaiapps.waai.core.Slash.Item> skills(String... names) {
        List<io.github.kobaaiapps.waai.core.Slash.Item> l = new ArrayList<>();
        for (String n : names) l.add(new io.github.kobaaiapps.waai.core.Slash.Item(n, "h", "k", 'u'));
        return l;
    }

    // ---- caps の clisaynl（改行をサーバーが空白につないで 1 行で打つ）・送る前の検査
    static void sayNl() throws Exception {
        Tcp t = new Tcp();
        Out o = outOf(t);
        t.cliSay = true;
        ok(!o.canCliSayNl(), "clisaynl を言わない受け口は偽（改行を止める）");
        t.cliSayNl = true;
        ok(o.canCliSayNl(), "clisay と clisaynl を言えば真");
        t.cliSay = false;
        ok(!o.canCliSayNl(), "clisay が無ければ clisaynl だけでは偽");
        t.cliSay = true;
        t.convSay = false;
        ok(!o.canCliSayNl(), "convsay が無ければ偽");
        lastOf(new String[]{"ok 1", CAPS, "sessions " + REAL_B});
        ok(!lastSayNl, "caps に clisaynl が無い接続は偽");
        lastOf(new String[]{"ok 1", CAPS + " clisay2 clisaynl", "sessions " + REAL_B});
        ok(lastSayNl && lastSay2, "caps に clisay・clisaynl があれば真（clisay2 とは別）");
        lastOf(new String[]{"ok 1", CAPS + " clisaynl", "sessions " + REAL_B});
        ok(lastSayNl && !lastSay2, "clisaynl だけでも真（clisay2 は偽のまま）");
        needSay = false;
        lastOf(new String[]{"ok 1", CAPS.replace(" clisay ", " ") + " clisaynl", "sessions " + REAL_B});
        needSay = true;
        ok(!lastSayNl, "clisay を言わず clisaynl だけの接続は偽");

        List<io.github.kobaaiapps.waai.core.Slash.Item> sk = skills("review");
        for (boolean say2 : new boolean[]{false, true}) {
            String w = " （say2=" + say2 + "）";
            eq(null, Conv.cliSayBlock("一行目\n二行目", say2, sk, true), "改行入りの文は通す" + w);
            eq(null, Conv.cliSayBlock("一\n\n三\n  四", say2, sk, true), "空行・字下げも通す" + w);
            eq("unsafe", Conv.cliSayBlock("見て\n/review", say2, sk, true), "2 行目の頭の / は止める" + w);
            eq("unsafe", Conv.cliSayBlock("見て\n  @x", say2, sk, true), "2 行目の空白の後の @ は止める" + w);
            eq("unsafe", Conv.cliSayBlock("見て\n！ls", say2, sk, true), "2 行目の全角の ! は止める" + w);
            eq("unsafe", Conv.cliSayBlock("見て\n\u3000#x", say2, sk, true), "2 行目の全角空白の後の # は止める" + w);
            eq("unsafe", Conv.cliSayBlock("見て\n\n\n／a", say2, sk, true), "空行の後の全角 / も止める" + w);
            eq("unsafe", Conv.cliSayBlock("#メモ\n見て", say2, sk, true), "1 行目の頭の # は止める" + w);
            eq("unsafe", Conv.cliSayBlock("a\u007fb\nc", say2, sk, true), "DEL は止める" + w);
            eq("unsafe", Conv.cliSayBlock("a\nb\u0001", say2, sk, true), "制御の字は止める" + w);
            eq("unsafe", Conv.cliSayBlock("a\r\nb", say2, sk, true), "CR は止める" + w);
            eq("unsafe", Conv.cliSayBlock("a\tb\nc", say2, sk, true), "タブは止める" + w);
            eq("unsafe", Conv.cliSayBlock("\n \n", say2, sk, true), "空白と改行だけは止める" + w);
            eq("nohint", Conv.cliSayBlock("", say2, sk, true), "空は nohint" + w);
            eq(null, Conv.cliSayBlock("見て\n添付: C:/a.png", say2, sk, true), "添付の行も通す" + w);
            eq(null, Conv.cliSayBlock("あ\nい # う\nえ/お", say2, sk, true), "行の途中の # / は通す" + w);
        }
        eq(null, Conv.cliSayBlock("/review src\n続き", true, sk, true), "1 行目の「/名前」は一覧にあれば通す（clisay2）");
        eq("unsafe", Conv.cliSayBlock("/nothing\n続き", true, sk, true), "一覧に無い名前は止める");
        eq("unsafe", Conv.cliSayBlock("/review\n続き", false, sk, true), "clisay2 を言わない受け口は 1 行目の / も止める");
        eq("unsafe", Conv.cliSayBlock(" /review\n続き", true, sk, true), "頭に空白のある / は止める");
        // 言わないサーバーは今まで通り改行を止める
        eq("newline", Conv.cliSayBlock("a\nb", true, sk, false), "clisaynl を言わない受け口（clisay2 あり）: 改行は止める");
        eq("newline", Conv.cliSayBlock("a\nb", false, sk, false), "clisaynl を言わない受け口（clisay2 なし）: 改行は止める");
        eq("newline", Conv.cliSayBlock("a\nb", true, sk), "3 引数は今まで通り");
        eq("newline", Conv.cliSayBlock("a\nb"), "1 引数は今まで通り");
        sayNl2(sk);
    }

    // ---- caps の clisaynl2（改行を保ったまま打つ＝各行の頭の止めは 1 行目だけ）
    static void sayNl2(List<io.github.kobaaiapps.waai.core.Slash.Item> sk) throws Exception {
        Tcp t = new Tcp();
        Out o = outOf(t);
        t.cliSay = true;
        t.cliSayNl = true;
        ok(!o.canCliSayNl2(), "clisaynl2 を言わない受け口は偽");
        t.cliSayNl2 = true;
        ok(o.canCliSayNl2(), "clisay・clisaynl・clisaynl2 を言えば真");
        t.cliSayNl = false;
        ok(!o.canCliSayNl2(), "clisaynl が無ければ偽");
        t.cliSayNl = true;
        t.cliSay = false;
        ok(!o.canCliSayNl2(), "clisay が無ければ偽");
        lastOf(new String[]{"ok 1", CAPS + " clisaynl", "sessions " + REAL_B});
        ok(lastSayNl && !lastSayNl2, "clisaynl だけの接続は clisaynl2 が偽");
        lastOf(new String[]{"ok 1", CAPS + " clisaynl clisaynl2", "sessions " + REAL_B});
        ok(lastSayNl && lastSayNl2, "clisaynl と clisaynl2 を言う接続は真");
        lastOf(new String[]{"ok 1", CAPS, "sessions " + REAL_B});
        ok(!lastSayNl2, "次の接続へは持ち越さない");
        lastOf(new String[]{"ok 1", CAPS + " clisaynl2", "sessions " + REAL_B});
        ok(!lastSayNl2, "clisaynl が無く clisaynl2 だけの接続は偽");

        for (boolean say2 : new boolean[]{false, true}) {
            String w = " （say2=" + say2 + "）";
            // clisaynl2 あり: 2 行目からの頭の / @ ! # は通す
            eq(null, Conv.cliSayBlock("見て\n/review", say2, sk, true, true), "2 行目の頭の / は通す" + w);
            eq(null, Conv.cliSayBlock("見て\n  @x", say2, sk, true, true), "2 行目の空白の後の @ は通す" + w);
            eq(null, Conv.cliSayBlock("見て\n！ls\n#メモ", say2, sk, true, true), "2・3 行目の全角 ! と # は通す" + w);
            eq(null, Conv.cliSayBlock("\n\n見て\n/x", say2, sk, true, true), "頭の空行の後の 1 行目が普通なら 2 行目の / は通す" + w);
            // 1 行目の頭は今まで通り止める
            eq("unsafe", Conv.cliSayBlock("#メモ\n見て", say2, sk, true, true), "1 行目の頭の # は止める" + w);
            eq("unsafe", Conv.cliSayBlock("@x\n見て", say2, sk, true, true), "1 行目の頭の @ は止める" + w);
            eq("unsafe", Conv.cliSayBlock("\n\n#メモ\n見て", say2, sk, true, true), "頭の空行の後の 1 行目の # も止める" + w);
            // 制御の字・空・CR は今まで通り
            eq("unsafe", Conv.cliSayBlock("見て\n/x\u007f", say2, sk, true, true), "DEL は止める" + w);
            eq("unsafe", Conv.cliSayBlock("a\r\n/b", say2, sk, true, true), "CR は止める" + w);
            eq("unsafe", Conv.cliSayBlock("\n \n", say2, sk, true, true), "空白と改行だけは止める" + w);
            eq("nohint", Conv.cliSayBlock("", say2, sk, true, true), "空は nohint" + w);
            // 「/」で始まる文はサーバーが 1 行につなぐ＝各行の頭を全部止める
            eq("unsafe", Conv.cliSayBlock("/review x\n/clear", true, sk, true, true), "「/」の文の 2 行目の / は止める" + w);
            eq("unsafe", Conv.cliSayBlock(" /x\n見て\n#a", say2, sk, true, true), "空白の後が / の文の 3 行目の # も止める" + w);
        }
        eq(null, Conv.cliSayBlock("/review src\n続き", true, sk, true, true), "「/名前」が一覧にあれば 2 行目が普通なら通す");
        eq("unsafe", Conv.cliSayBlock("/nothing\n続き", true, sk, true, true), "一覧に無い名前は止める");
        // clisaynl2 なし（clisaynl だけの古いサーバー）: 今まで通り全部の行を止める
        for (String bad : new String[]{"見て\n/review", "見て\n  @x", "見て\n！ls", "見て\n#メモ", "a\n\nb\n/c"}) {
            eq("unsafe", Conv.cliSayBlock(bad, true, sk, true, false), "clisaynl2 なし: " + bad.replace("\n", "\\n") + " は止める");
            eq(Conv.cliSayBlock(bad, true, sk, true), Conv.cliSayBlock(bad, true, sk, true, false), "5 引数の偽は 4 引数と同じ");
        }
        // 改行入りの文が空白に替わらず、そのままサーバーへ渡す行に入る（欄 → Reply.clean → 検査 → csay 行）
        String typed = "一行目\r\n/二行目\n\n  #四行目  ";
        String cleaned = io.github.kobaaiapps.waai.core.Reply.clean(typed);
        eq("一行目\n/二行目\n\n  #四行目", cleaned, "Shift＋Enter の改行（CRLF も）は \\n のまま残る");
        eq(null, Conv.cliSayBlock(cleaned, true, sk, true, true), "clisaynl2 の受け口へは送れる");
        String line = Conv.csayLine(REAL_LID, cleaned, false);
        String b64 = line.split(" ")[2];
        eq(cleaned, new String(java.util.Base64.getUrlDecoder().decode(b64), StandardCharsets.UTF_8), "csay の文は改行のまま（空白に替えていない）");
    }

    static void say2() throws Exception {
        // caps: clisay2 は clisay と一緒の時だけ
        Tcp t = new Tcp();
        Out o = outOf(t);
        t.cliSay = true;
        ok(o.canCliSay() && !o.canCliSay2(), "clisay だけ（clisay2 を言わない古い受け口）は 📎・「/」を出さない");
        t.cliSay2 = true;
        ok(o.canCliSay2(), "clisay と clisay2 を言えば真");
        t.cliSay = false;
        ok(!o.canCliSay2(), "clisay が無ければ clisay2 だけでは偽");
        t.cliSay = true;
        t.convSay = false;
        ok(!o.canCliSay2(), "convsay が無ければ偽");
        lastOf(new String[]{"ok 1", CAPS, "sessions " + REAL_B});
        ok(!lastSay2, "caps に clisay2 が無い接続は偽");
        lastOf(new String[]{"ok 1", CAPS + " clisay2", "sessions " + REAL_B});
        ok(lastSay2, "caps に clisay・clisay2 があれば真");
        needSay = false;
        lastOf(new String[]{"ok 1", CAPS.replace(" clisay ", " ") + " clisay2", "sessions " + REAL_B});
        needSay = true;
        ok(!lastSay2, "clisay を言わず clisay2 だけの接続は偽");

        // カードごとの出し分け: 📎・「/」は印 b の CLI の会話だけ・clisay2 のサーバーだけ
        List<Conv.Item> l = Conv.markCliSay(list());
        Conv.Item b = l.get(0), cl = l.get(4), live = l.get(5), ag = l.get(6);
        ok(b.cliSay && b.clipOk(true), "clisay2 の受け口: 印 b の CLI の会話に 📎");
        ok(!b.clipOk(false), "clisay2 を言わない受け口: 📎 を出さない（今まで通り）");
        ok(cl.clipOk(false) && cl.clipOk(true), "Claude のアプリの会話は今まで通り");
        ok(!ag.clipOk(true) && !ag.files, "印 f の無いエージェントの会話は今まで通り出さない");
        ok(b.slashAllowed(false, true) && !b.slashAllowed(true, false), "印 b の CLI の会話の「/」は clisay2（slash2 は要らない・slash2 だけでは出さない）");
        ok(live.live && live.slashAllowed(true, false) && !live.slashAllowed(false, true), "印 l の CLI の会話は今まで通り slash2");
        ok(cl.slashAllowed(false, false), "Claude のアプリの会話は一覧を待たない（今まで通り）");

        // 送る前の検査（clisay2）
        List<io.github.kobaaiapps.waai.core.Slash.Item> sk = skills("review", "init");
        eq(null, Conv.cliSayBlock("/review", true, sk), "一覧にある名前の「/名前」は通す");
        eq(null, Conv.cliSayBlock("/review src を見て", true, sk), "「/名前 引数」も通す");
        eq("unsafe", Conv.cliSayBlock("/nothing", true, sk), "一覧に無い名前は止める");
        eq("unsafe", Conv.cliSayBlock("/clear", true, sk), "壊す名前は一覧に無ければ止める");
        eq("unsafe", Conv.cliSayBlock("/review", true, null), "一覧が無ければ止める");
        eq("unsafe", Conv.cliSayBlock("/review", true, skills()), "一覧が空なら止める");
        eq("unsafe", Conv.cliSayBlock(" /review", true, sk), "頭に空白のある「 /名前」は止める");
        eq("unsafe", Conv.cliSayBlock("\u3000/review", true, sk), "全角の空白の後の / も止める");
        eq("unsafe", Conv.cliSayBlock("／review", true, sk), "全角の ／ は止める");
        eq("unsafe", Conv.cliSayBlock("@a", true, sk), "頭の @ は止める");
        eq("unsafe", Conv.cliSayBlock("!ls", true, sk), "頭の ! は止める");
        eq("unsafe", Conv.cliSayBlock("#メモ", true, sk), "頭の # は止める");
        eq("unsafe", Conv.cliSayBlock("  ", true, sk), "空白だけは止める");
        eq("nohint", Conv.cliSayBlock("", true, sk), "空は nohint");
        eq(null, Conv.cliSayBlock("こんにちは", true, sk), "ふつうの 1 行は通す");
        eq(null, Conv.cliSayBlock("a/b", true, sk), "途中の / は通す");
        eq(null, Conv.cliSayBlock("見て\n添付: C:/Users/x/a.png", true, sk), "文＋添付の行は通す");
        eq(null, Conv.cliSayBlock("添付: C:/Users/x/a.png", true, sk), "添付の行だけも通す");
        eq(null, Conv.cliSayBlock("見て\n添付: C:/a.png\n添付: C:/b.pdf", true, sk), "添付の行が複数でも通す");
        eq(null, Conv.cliSayBlock("添付: C:/a.png\n添付: C:/b.pdf", true, sk), "文が空で添付だけ複数も通す");
        eq(null, Conv.cliSayBlock("/review\n添付: C:/a.png", true, sk), "/名前＋添付の行は通す");
        eq("newline", Conv.cliSayBlock("a\nb", true, sk), "添付でない改行は止める");
        eq("newline", Conv.cliSayBlock("a\r\n添付: C:/a.png", true, sk), "CR は止める");
        eq("newline", Conv.cliSayBlock("見て\n添付: ", true, sk), "中身の無い「添付: 」は止める");
        eq("newline", Conv.cliSayBlock("見て\n 添付: C:/a.png", true, sk), "頭に空白のある「添付:」は止める");
        eq("newline", Conv.cliSayBlock("見て\n添付:C:/a.png", true, sk), "「添付:」の後に空白の無い行は止める");
        eq("unsafe", Conv.cliSayBlock("見て\n/review", true, sk), "2 行目の頭の / は止める");
        eq("unsafe", Conv.cliSayBlock("見て\n@x", true, sk), "2 行目の頭の @ は止める");
        eq("unsafe", Conv.cliSayBlock("見て\n!ls", true, sk), "2 行目の頭の ! は止める");
        eq("unsafe", Conv.cliSayBlock("見て\n#x", true, sk), "2 行目の頭の # は止める");
        eq("newline", Conv.cliSayBlock("見て\n添付: C:/a.png\nb", true, sk), "添付の後ろに普通の行が来たら止める");
        eq("unsafe", Conv.cliSayBlock("見て\n添付: C:/a.png\n/review", true, sk), "添付の後ろの / の行は止める");
        eq("unsafe", Conv.cliSayBlock("a\u007fb", true, sk), "DEL は止める");
        eq("unsafe", Conv.cliSayBlock("見て\n添付: C:/a\u0001.png", true, sk), "添付の行の制御の字は止める");
        // clisay2 を言わないサーバーは今まで通り
        eq("unsafe", Conv.cliSayBlock("/review", false, sk), "clisay2 を言わない受け口: 頭の / は止める");
        eq("newline", Conv.cliSayBlock("見て\n添付: C:/a.png", false, sk), "clisay2 を言わない受け口: 改行は止める");
        eq("nohint", Conv.cliSayBlock("", false, sk), "（同じ）空は nohint");
        eq(null, Conv.cliSayBlock("こんにちは", false, sk), "（同じ）ふつうの 1 行は通す");
        // 文字の言葉
        eq("CLI の会話へ送っています…", Conv.cliSaySending(true), "clisay2 は秒数の注意を付けない");
        eq(Conv.cliSaySending(), Conv.cliSaySending(false), "古い受け口は今まで通り");
        // サーバーの「/」の答えは印 b のカードの番号で今まで通りに読める
        io.github.kobaaiapps.waai.core.Slash.Got g = io.github.kobaaiapps.waai.core.Slash.parse("slash " + lid(1) + " 0123456789 review," + b64("見る") + "," + b64("/review") + ",u");
        ok(g != null && g.items != null && g.items.size() == 1 && "review".equals(g.items.get(0).name), "印 b の会話の一覧の答えが読める");
        ok(io.github.kobaaiapps.waai.core.Slash.ask(lid(1), null).startsWith("slash " + lid(1)), "一覧を頼む行は今まで通り");
    }

    // ---- 送った文を答えを待たずに流れの一番下へ出す（CliEcho）

    static Conv.Board board(String lid, int gen, long... seqKinds) {
        Conv.Board bd = new Conv.Board();
        bd.watch(lid);
        ok(bd.start(lid, gen), "板の始め");
        for (long sk : seqKinds) {
            char k = sk < 0 ? 'u' : 'a';
            long seq = Math.abs(sk);
            ok(bd.add(Conv.block("cb " + gen + " " + seq + " " + k + " 1000 " + b64("x" + seq))), "塊 " + seq);
        }
        return bd;
    }

    static void echo() {
        final String L = lid(1);
        long t0 = 100000;
        Conv.Board bd = board(L, 1, 1, -2, 3);   // 1 a・2 u・3 a
        io.github.kobaaiapps.waai.core.CliEcho e = new io.github.kobaaiapps.waai.core.CliEcho();
        ok(!e.showing(bd, t0), "送る前は出さない");
        e.sent(L, "こんにちは", bd, t0);
        ok(e.showing(bd, t0 + 10) && e.sending(), "送ったらすぐ出す（答えを待たない・薄く）");
        eq("こんにちは", e.text(), "送った文");
        e.ok(L, t0 + 3000);
        ok(e.showing(bd, t0 + 3001) && !e.sending(), "ok で普通の濃さ");
        // 本物の流れが来たら消える（重ならない）
        bd.add(Conv.block("cb 1 4 a 1000 " + b64("考え中")));
        ok(e.showing(bd, t0 + 3500), "答え（a）の塊だけでは消えない");
        bd.add(Conv.block("cb 1 5 u 1000 " + b64("こんにちは")));
        ok(!e.showing(bd, t0 + 4000), "本物の発言（u）が来たら消える");
        ok(!e.showing(bd, t0 + 4001) && !e.sending(), "消えたら持ち物も捨てる");
        // 本物が先に来ていても（送った後の u だけ数える）
        bd = board(L, 1, 1, -2);
        e.sent(L, "もう一つ", bd, t0);
        ok(e.showing(bd, t0 + 1), "送る前からあった u の塊は数えない");
        // 断られた
        e.clear(L);
        ok(!e.showing(bd, t0 + 2), "断られたら消す");
        e.sent(L, "もう一つ", bd, t0);
        e.clear(lid(9));
        ok(e.showing(bd, t0 + 3), "別の会話の clear では消えない");
        e.ok(lid(9), t0 + 4);
        ok(e.sending(), "別の会話の ok では濃くしない");
        // 期限: ok が来ないまま／ok の後に本物が来ないまま
        ok(!e.showing(bd, t0 + io.github.kobaaiapps.waai.core.CliEcho.SENDING_MAX_MS), "答えが来ないまま期限が来たら消す");
        e.sent(L, "三つ目", bd, t0);
        e.ok(L, t0 + 1000);
        ok(e.showing(bd, t0 + 1000 + io.github.kobaaiapps.waai.core.CliEcho.KEEP_MS - 1), "ok の後、期限の前は残す");
        ok(!e.showing(bd, t0 + 1000 + io.github.kobaaiapps.waai.core.CliEcho.KEEP_MS), "ok の後に本物が来ないまま期限が来たら消す");
        // 別の会話を見ている間は出さない（戻れば出る）・流れが送り直されたら消す
        e.sent(L, "四つ目", bd, t0);
        Conv.Board other = board(lid(2), 1, 1);
        ok(!e.showing(other, t0 + 1), "別の会話の板には出さない");
        ok(e.showing(bd, t0 + 2), "戻れば出る");
        Conv.Board again = board(L, 2, 1, -2, 3);
        ok(!e.showing(again, t0 + 3), "流れが送り直された（番が替わった）ら消す（本物が入っている）");
        // パネルが無い・空の文は何もしない
        e.sent(L, "x", null, t0);
        ok(!e.showing(bd, t0), "板が無ければ出さない");
        e.sent(L, "", bd, t0);
        ok(!e.showing(bd, t0), "空の文は出さない");
        Conv.Board fresh = new Conv.Board();
        fresh.watch(L);
        e.sent(L, "x", fresh, t0);
        ok(!e.showing(fresh, t0), "始めを受けていない板（番が来ていない）には出さない");
    }

    static boolean needSay = true;   // false＝clisay を言わない caps の接続も流す
    static boolean lastSay2, lastSayNl, lastSayNl2;   // lastOf の接続の cliSay2Ok・cliSayNlOk・cliSayNl2Ok

    /** サーバーの行を順に流し、最後に受けた一覧の実物のカードの「ro/cliSay」。 */
    static String lastOf(String[] bodies) throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 3);
        final String nonce = "00112233445566778899aabbccddeeff";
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
                return java.net.InetSocketAddress.createUnresolved("ts-side", 0);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }
        }, new Link.Creds() {
            public String dev() {
                return "f7";
            }

            public byte[] key() {
                return key;
            }
        }, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }

            public void convList(List<Conv.Item> items) {
                synchronized (got) {
                    for (Conv.Item x : items) if (x.lid.equals(REAL_LID)) got.add(x.ro + "/" + x.cliSay);
                }
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "ping");
        int lists = 0;
        StringBuilder w = new StringBuilder();
        for (String body : bodies) {
            if (body.startsWith("sessions ")) lists++;
            w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        long end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (got) {
                if (got.size() >= lists) break;
            }
            Thread.sleep(10);
        }
        ok(link.cliSayOk() || !needSay, "caps に clisay・convsay");
        lastSay2 = link.cliSay2Ok();
        lastSayNl = link.cliSayNlOk();
        lastSayNl2 = link.cliSayNl2Ok();
        link.stop();
        synchronized (got) {
            eq(lists, got.size(), "一覧を全部受けた");
            return got.get(got.size() - 1);
        }
    }
}
