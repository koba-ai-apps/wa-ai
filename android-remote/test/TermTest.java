import java.nio.charset.StandardCharsets;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.Model;
import io.github.kobaaiapps.waai.core.Out;
import io.github.kobaaiapps.waai.core.Term;

/**
 * スマホから PC のターミナルへ打つ（サーバーの term2）と、どの AI の会話でもモデル・エフォートを替える（サーバーの cmany）の試験。
 * javac と java だけ。言わないサーバー（caps に term2・cmany が無い）へは行を送らない（送ると接続ごと切れる）。
 */
public class TermTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static byte[] u(String s) {
        return s.getBytes(StandardCharsets.UTF_8);
    }

    static String b64(byte[] b) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(b);
    }

    public static void main(String[] a) {
        lines();
        parse();
        screen();
        vtKeys();
        mods();
        pasteAndGrid();
        cursor();
        model();
        gate();
        auth();
        System.out.println("TermTest ok (" + n + ")");
    }

    static void lines() {
        eq("tnew 1 - 80 24", Term.newLine(1, 80, 24), "作業フォルダはホーム（-）");
        eq("tnew 2 - 500 200", Term.newLine(2, 9999, 999), "列・行は受け口の範囲へ詰める");
        eq("tsize 1 1 1", Term.sizeLine(1, 0, -3), "0 以下は 1");
        eq("tclose 3", Term.closeLine(3), "閉じる");
        eq("tin 1 " + b64(new byte[]{3}), Term.ctrlC(1), "Ctrl+C は 0x03");
        List<String> l = Term.inLines(1, "dir", true);
        eq(1, l.size(), "短い命令は 1 行");
        eq("tin 1 " + b64(u("dir\r")), l.get(0), "Enter は \\r を最後に");
        eq(0, Term.inLines(1, "", false).size(), "空は送らない");
        StringBuilder big = new StringBuilder();
        for (int i = 0; i < 3000; i++) big.append('あ');   // 9000 バイト
        l = Term.inLines(5, big.toString(), true);
        eq(3, l.size(), "4096 バイトずつ");
        StringBuilder back = new StringBuilder();
        for (String s : l) {
            byte[] b = Base64.getUrlDecoder().decode(s.substring("tin 5 ".length()));
            ok(b.length <= Term.IN_MAX, "1 行は 4096 バイトまで");
            back.append(new String(b, StandardCharsets.UTF_8));
        }
        eq(big + "\r", back.toString(), "字の途中で切らない（つなぐと元の字）");
    }

    static void parse() {
        Term.Ev e = Term.parse("tok 1 conpty");
        eq("tok/1/conpty", e.kind + "/" + e.num + "/" + e.word, "tok");
        e = Term.parse("terr 2 off");
        eq("off", e.word, "terr の語");
        e = Term.parse("tout 1 " + b64(u("PS C:\\> ")));
        eq("PS C:\\> ", new String(e.data, StandardCharsets.UTF_8), "tout のバイト列");
        e = Term.parse("tend 1 -2");
        eq(-2, e.code, "tend の終わりの番号（負の数も）");
        eq(7, Term.parse("tend 3 7").code, "exit 7");
        eq(null, Term.parse("tok 1 Conpty"), "語は小文字だけ");
        eq(null, Term.parse("tout x abc"), "番号の形");
        eq(null, Term.parse("tout 1 a+b"), "base64url でない");
        eq(null, Term.parse("tend 1"), "欄の数");
        eq(null, Term.parse("tnew 1 - 80 24"), "スマホから送る行は読まない");
        ok(Term.errNote("off").contains("受け付けていません"), "off の字");
        ok(Term.endNote(-1).contains("15 分"), "-1 の字");
        ok(Term.endNote(3).contains("終了コード 3"), "子の終わりの番号");
    }

    static void screen() {
        Term.Screen s = new Term.Screen(20, 5);
        s.feed(u("PS C:\\> dir\r\nfile1\r\nfile2\r\n"));
        eq("PS C:\\> dir\nfile1\nfile2", s.text(), "改行・後ろの空の行は落とす");
        s = new Term.Screen(20, 5);
        s.feed(u("\u001b[2J\u001b[H\u001b[?25l\u001b[32mgreen\u001b[0m\u001b]0;title\u0007 ok"));
        eq("green ok", s.text(), "色・カーソルの型・窓の題は捨てる");
        s = new Term.Screen(20, 5);
        s.feed(u("abcdef\u001b[3D\u001b[K"));
        eq("abc", s.text(), "戻ってから行の後ろを消す");
        s = new Term.Screen(20, 5);
        s.feed(u("line1\r\nline2\u001b[1;1Hzz"));
        eq("zzne1\nline2", s.text(), "位置へ動いて上書き");
        s = new Term.Screen(5, 3);
        s.feed(u("abcdefgh"));
        eq("abcde\nfgh", s.text(), "列で折り返す");
        s = new Term.Screen(10, 3);
        byte[] b = u("日本語\r\n");
        byte[] p1 = new byte[4], p2 = new byte[b.length - 4];
        System.arraycopy(b, 0, p1, 0, 4);
        System.arraycopy(b, 4, p2, 0, p2.length);
        s.feed(p1);
        s.feed(p2);
        eq("日本語", s.text(), "字が行の境で切れても続きとつないで読む");
        s = new Term.Screen(10, 2);
        for (int i = 0; i < 5; i++) s.feed(u("r" + i + "\r\n"));
        eq("r0\nr1\nr2\nr3\nr4", s.text(), "上へ流れた行も残す");
        s = new Term.Screen(10, 3);
        s.feed(u("ab\bc"));
        eq("ac", s.text(), "後退");
        mojibake();
        waiting();
        colors();
    }

    /** 色つきの写しを「字/文字色/背景色/太字」の並びにする（16 進・背景 0 は塗らない）。 */
    static String runs(Term.Screen s, Term.Theme th) {
        return runsOf(s.styled(th));
    }

    static String runsOf(Term.Styled st) {
        StringBuilder b = new StringBuilder();
        int end = 0;
        for (int i = 0; i < st.count; i++) {
            int o = i * 5;
            eq(end, st.runs[o], "続きは隙間なく並ぶ");
            end = st.runs[o + 1];
            if (b.length() > 0) b.append(" | ");
            b.append(st.text, st.runs[o], st.runs[o + 1]).append('/').append(Integer.toHexString(st.runs[o + 2]))
                    .append('/').append(Integer.toHexString(st.runs[o + 3])).append(st.runs[o + 4] != 0 ? "/B" : "");
        }
        eq(st.text.length(), end, "続きの終わりは字の長さ");
        return b.toString();
    }

    static Term.Screen fed(int cols, int rows, String s) {
        Term.Screen t = new Term.Screen(cols, rows);
        t.feed(u(s));
        return t;
    }

    /** PC の本物の ConPTY の最初の出力（oh-my-posh のプロンプト・pc-remote/term_timing_probe.py で控えた・ウィンドウの題の利用者名だけ替えた）。PC 版の screen.rs の OMP と同じ。 */
    static final String OMP = "\u001b[?9001h\u001b[?1004h\u001b[?25l\u001b[2J\u001b[m\u001b[38;2;254;245;237m\u001b[H\u001b[38;2;1;22;39m\u001b[48;2;254;245;237m  \u001b[38;2;254;245;237m\u001b[49m\u001b[7m\u001b[38;2;29;158;117m\u001b[27m\u001b[38;2;255;255;255m\u001b[48;2;29;158;117m  Host-PC \u001b[38;2;29;158;117m\u001b[49m\u001b[7m\u001b[38;2;254;245;237m\u001b[27m\u001b[38;2;1;22;39m\u001b[48;2;254;245;237m ♥ 10:49:58 \u001b[38;2;254;245;237m\u001b[49m\u001b[7m\u001b[38;2;81;107;235m\u001b[27m\u001b[38;2;255;255;255m\u001b[48;2;81;107;235m CPU: 64% | RAM: 20/31GB  \u001b[38;2;81;107;235m\u001b[49m\u001b[7m\u001b[38;2;87;86;86m\u001b[27m\u001b[38;2;214;222;235m\u001b[48;2;87;86;86m 0ms \u001b[38;2;87;86;86m\u001b[49m\u001b[38;2;255;175;210m\r\n  home  \u001b[38;2;0;255;21m \u001b]0;user\u0007\u001b[?25h";

    /** PowerShell の色・配色の組。 */
    static void colors() {
        Term.Theme d = Term.theme("default");
        String fg = Integer.toHexString(d.fg);
        // 16 色（普通・明るい・背景）・既定の色に戻す
        eq("R/ffc50f1f/0 | G/ff16c60c/0 | B/ff16c60c/ff0037da | M/ff16c60c/ffb4009e | D/" + fg + "/ffb4009e | N/" + fg + "/0",
                runs(fed(80, 5, "\u001b[31mR\u001b[92mG\u001b[44mB\u001b[105mM\u001b[39mD\u001b[49mN"), d), "16 色・39・49");
        // スキンの地・字を当てた組（tinted）でも 16 色は組のまま・基本の字は当てた字の色
        Term.Theme tin = d.tinted(0xFF191B1E, 0xFFEDEAE4);
        eq("R/ffc50f1f/0 | N/ffedeae4/0", runs(fed(80, 5, "\u001b[31mR\u001b[39mN"), tin), "スキンの色を当てても 16 色は組のまま");
        eq("default/ff191b1e/ffedeae4", tin.key + "/" + Integer.toHexString(tin.bg) + "/" + Integer.toHexString(tin.fg), "tinted は鍵を保ち地・字だけ替える");
        // 256 色・フルカラー
        eq("a/ffff0000/0 | b/ffff0000/ff0000ff | c/ff010203/ff0000ff | d/ff010203/fffafbfc",
                runs(fed(80, 5, "\u001b[38;5;196ma\u001b[48;5;21mb\u001b[38;2;1;2;3mc\u001b[48;2;250;251;252md"), d), "256 色・フルカラー");
        eq("g/ff080808/0 | h/ffeeeeee/0", runs(fed(80, 5, "\u001b[38;5;232mg\u001b[38;5;255mh"), d), "256 色のグレー");
        // 太字（0〜7 は明るい方）・反転・0 と引数なしで元に戻す
        eq("a/ffe74856/0/B | b/ffc50f1f/0 | c/ff0c0c0c/ffc50f1f | d/ffc50f1f/0 | e/" + fg + "/0 | f/ff13a10e/0 | g/" + fg + "/0",
                runs(fed(80, 5, "\u001b[1;31ma\u001b[22mb\u001b[7mc\u001b[27md\u001b[0me\u001b[32mf\u001b[mg"), d), "太字・反転・元に戻す");
        eq("u/ffc50f1f/0", runs(fed(80, 5, "\u001b[31;4;3;5mu"), d), "下線・斜体・点滅は読み捨てる");
        // 1 つの印に並べる・: で区切った形・範囲の外・欠けは読み捨てる
        eq("x/ffc19c00/ff090807/B | yz/ffe74856/ff040506/B",   // 反転＝背景の色が字・字の色が背景（48;5;3 と 48:5:9 は暗い組の黄・明るい赤）
                runs(fed(80, 5, "\u001b[1;7;38;2;9;8;7;48;5;3mx\u001b[38:2::4:5:6;48:5:9my\u001b[38;5;300;38;2;1;2mz"), d),
                "並べる・: の形・範囲の外");
        // 色は次の出力・次の行へ続く・CSI が出力の境で切れても
        byte[] all = u("\u001b[38;2;10;20;30;48;5;4mab\u001b[0mc");
        for (int cut = 1; cut < all.length; cut++) {
            Term.Screen t = new Term.Screen(20, 3);
            t.feed(java.util.Arrays.copyOfRange(all, 0, cut));
            t.feed(java.util.Arrays.copyOfRange(all, cut, all.length));
            eq("ab/ff0a141e/ff0037da | c/" + fg + "/0", runs(t, d), "切れ目 " + cut);
        }
        Term.Screen t = new Term.Screen(20, 3);
        t.feed(u("\u001b[33m"));
        t.feed(u("x\r\n"));
        t.feed(u("y"));
        eq("x\ny/ffc19c00/0", runs(t, d), "色は次の出力・次の行へ（改行は前の続きに入る）");
        // 消す印は今の背景色で（右の端まで）・字だけの写しは今まで通り
        t = fed(6, 3, "ab\u001b[44m\u001b[K\u001b[m");
        eq("ab/" + fg + "/0 |     /" + fg + "/ff0037da", runs(t, d), "背景色で右の端まで消す");
        eq("ab", t.text(), "字だけの写しは後ろの空白を落とす");
        eq("ab  /" + fg + "/0 |   /" + fg + "/ff0037da", runs(fed(6, 3, "ab\u001b[1;5H\u001b[44m\u001b[K"), d), "行の終わりより先から消す＝間は既定の空白");
        eq("  /" + fg + "/ffc50f1f | cdef/" + fg + "/0", runs(fed(6, 3, "abcdef\u001b[1;1H\u001b[41m\u001b[2X"), d), "X も背景色");
        eq("    /" + fg + "/ff13a10e | \n/" + fg + "/0 |     /" + fg + "/ff13a10e", runs(fed(4, 2, "\u001b[42m\u001b[2J\u001b[m"), d), "画面を消す");
        eq("abc/" + fg + "/0", runs(fed(6, 3, "abc\u001b[K"), d), "既定の背景は今まで通り縮める");
        // oh-my-posh のプロンプト: 私用の字は空白のまま、帯の背景色は残す
        t = fed(80, 30, OMP);
        eq("         Host-PC    ♥ 10:49:58     CPU: 64% | RAM: 20/31GB      0ms\n   home", t.text(), "字は今まで通り（私用の字は空白）");
        String r = runs(t, d);
        ok(r.contains("   Host-PC /ffffffff/ff1d9e75"), "アイコンの空白も帯の背景色: " + r);
        ok(r.contains(" | " + " /" + Integer.toHexString(d.bg) + "/ff1d9e75 | "), "反転の区切りは色の四角（字は組の背景）: " + r);
        ok(r.endsWith("   home/ffffafd2/0"), "2 行目（後ろの背景の無い空白は落とす）: " + r);
        // 配色の組
        eq("default", Term.theme("nope").key, "知らない鍵は既定");
        eq("default", Term.theme(null).key, "無い時も既定");
        eq(0xFF0C0C0C, d.bg, "既定は黒い背景");
        eq(0xFFCCCCCC, d.fg, "薄いグレーの字");
        eq(4, Term.themeIndex("light"), "白・黒の番号");
        eq(0, Term.themeIndex("pink"), "知らない鍵は 0");
        eq("黒・グレー,黒・白,黒・緑,黒・アンバー,白・黒,Solarized", String.join(",", Term.themeLabels()), "選択肢の字（PC 版と同じ並び）");
        eq("default,white,green,amber,light,solarized", keys(), "鍵（PC 版の THEMES と同じ）");
        Term.Screen y = fed(20, 3, "\u001b[33my\u001b[0mz");
        eq("y/ff8a6d00/0 | z/ff0c0c0c/0", runs(y, Term.theme("light")), "白い組の黄は暗く・既定の字は黒");
        eq("y/ffb58900/0 | z/ff839496/0", runs(y, Term.theme("solarized")), "Solarized の色");
        eq("y/ffc19c00/0 | z/ff33ff66/0", runs(y, Term.theme("green")), "緑の組の既定の字");
        eq("f/ff010203/0", runs(fed(20, 3, "\u001b[38;2;1;2;3mf"), Term.theme("amber")), "フルカラーは組に依らない");
        eq(0xFF6C6C6C, d.faint(), "薄い字＝文字色と背景色の中ほど");
        // 空の写し
        Term.Styled e = new Term.Screen(10, 3).styled(d);
        eq("", e.text, "空の写しは空");
        eq(0, e.count, "続きも無い");
        // @ の大きな数で落ちない
        eq("a", fed(10, 3, "a\u001b[1;1H\u001b[999999999@\u001b[1;1Ha").text(), "差し込みは列の数まで");
    }

    static String keys() {
        StringBuilder b = new StringBuilder();
        for (Term.Theme t : Term.THEMES) b.append(b.length() > 0 ? "," : "").append(t.key);
        return b.toString();
    }

    /** PC の本物の ConPTY の最初の出力（約 1 秒後の 16 バイト→14 秒後に初めて字）。 */
    static void waiting() {
        Term.Screen s = new Term.Screen(80, 30);
        s.feed(u("\u001b[?9001h\u001b[?1004h"));   // 最初に来るのは画面の型の印だけ
        eq("", s.text(), "型の印だけの間は写しの字が空（＝欄に「接続中…」が見える）");
        ok(Term.waitNote(1).startsWith("接続中…"), "開いている途中は案内");
        ok(Term.waitNote(2).startsWith("接続中…"), "開いた後も最初の表示まで案内");
        eq("", Term.waitNote(0), "閉じている時は出さない");
        eq("", Term.waitNote(3), "終わった・断られた時は出さない（訳は上の一言）");
        s.feed(u("\u001b[2J\u001b[m\u001b]0;C:\\Windows\\system32\\WindowsPowerShell\\v1.0\\powershell.exe\u0007\u001b[?25l"
                + "\u001b[38;2;238;128;18m\u001b[H \u001b[m\u001b[38;2;238;128;18m-\u001b[m"));
        eq(" -", s.text(), "画面を消す印・題の後の最初の字が出る（案内は消える）");
    }

    /** PC の本物の ConPTY の出力の形で。 */
    static void mojibake() {
        // 字の途中で tout が切れる（全部の切れ目で）＝日本語のフォルダ名の一覧
        byte[] all = u("Mode   Name\r\n----   ----\r\nd----- 日本語フォルダ\r\n-a---- 見積書_テスト.txt\r\n");
        for (int cut = 1; cut < all.length; cut++) {
            Term.Screen s = new Term.Screen(80, 30);
            s.feed(java.util.Arrays.copyOfRange(all, 0, cut));
            s.feed(java.util.Arrays.copyOfRange(all, cut, all.length));
            eq("Mode   Name\n----   ----\nd----- 日本語フォルダ\n-a---- 見積書_テスト.txt", s.text(), "切れ目 " + cut + " バイト");
        }
        Term.Screen s = new Term.Screen(80, 30);
        for (byte x : u("こんにちは世界 ABC")) s.feed(new byte[]{x});   // 1 バイトずつ
        eq("こんにちは世界 ABC", s.text(), "1 バイトずつ来ても");
        // oh-my-posh のプロンプト（Nerd Font のアイコン・Powerline の区切り＝私用の字）は □ に化けるので空白に（列は 1 つ）
        s = new Term.Screen(80, 30);
        s.feed(u("\u001b[38;2;254;245;237m\u001b[48;2;29;158;117m  Host-PC \u001b[7m\u001b[27m ♥ 17:11 \u001b[m\r\n"
                + "\u001b[29;1H\u001b[29;3Hchcp\r\n"));
        String[] got = s.text().split("\n", -1);
        eq("    Host-PC    ♥ 17:11", got[0], "私用の字は空白");
        eq("  chcp", got[got.length - 1], "短いプロンプトのアイコンの次の列に命令（列がずれない）");
        ok(!s.text().matches("(?s).*[-].*"), "私用の字は残らない");
        s = new Term.Screen(80, 3);
        s.feed(u("a󰆂b"));   // 面 15 の私用の字（Nerd Font v3 の md のアイコン）
        eq("a b", s.text(), "面 15 の私用の字も空白（? にしない）");
        // 右の端に字を置いた後の色の印（ConPTY は字ごとに色を出す）で、折り返し待ちを下ろさない
        s = new Term.Screen(10, 3);
        s.feed(u("123456(60%\u001b[m) - NTFS"));
        eq("123456(60%\n) - NTFS", s.text(), "色の印の後の字は次の行（右の端の % を潰さない）");
        s = new Term.Screen(10, 3);
        s.feed(u("123456789A\u001b[1;5HZ"));
        eq("1234Z6789A", s.text(), "動かす印は折り返し待ちを下ろす");
        s = new Term.Screen(10, 3);
        s.feed(u("123456789A\u001b[KZ"));
        eq("123456789Z", s.text(), "消す印（K）も下ろす＝右の端で消して書き直す");
        // 全角の字の片方だけへ書く
        s = new Term.Screen(10, 3);
        s.feed(u("日本\u001b[1;2Hx"));
        eq(" x本", s.text(), "右半分へ書くと左半分も消える");
        s = new Term.Screen(10, 3);
        s.feed(u("日本\u001b[1;3Hx"));
        eq("日x", s.text(), "左半分へ書くと右半分も消える");
        s = new Term.Screen(10, 3);
        s.feed(u("abc\u001b[1;2H語"));
        eq("a語", s.text(), "半角 2 つの上に全角");
        s = new Term.Screen(10, 3);
        s.feed(u("日本語\u001b[1;2H語"));
        eq(" 語 語", s.text(), "全角をずらして重ねる（両側の半分を消す）");
        // CSI の引数が行の境で切れても
        byte[] q = u("ab\u001b[38;2;1;2;3mcd\u001b[2;5He");
        for (int cut = 1; cut < q.length; cut++) {
            Term.Screen t = new Term.Screen(20, 5);
            t.feed(java.util.Arrays.copyOfRange(q, 0, cut));
            t.feed(java.util.Arrays.copyOfRange(q, cut, q.length));
            eq("abcd\n    e", t.text(), "CSI の切れ目 " + cut);
        }
    }


    static String k(Term.Key key) {
        return Term.keySeq(key, false, false, false, false);
    }

    /** キー → VT の印（PC 版の pc_core::keys と同じ字）。 */
    static void vtKeys() {
        eq("\u001b[A", k(Term.Key.UP), "↑＝履歴");
        eq("\u001b[B", k(Term.Key.DOWN), "↓");
        eq("\u001b[C", k(Term.Key.RIGHT), "→");
        eq("\u001b[D", k(Term.Key.LEFT), "←");
        eq("\u001b[H", k(Term.Key.HOME), "Home");
        eq("\u001b[F", k(Term.Key.END), "End");
        eq("\u001b[5~", k(Term.Key.PGUP), "PgUp");
        eq("\u001b[6~", k(Term.Key.PGDN), "PgDn");
        eq("\u001b[2~", k(Term.Key.INSERT), "Insert");
        eq("\u001b[3~", k(Term.Key.DELETE), "Delete");
        eq("\u001b", k(Term.Key.ESC), "Esc");
        eq("\t", k(Term.Key.TAB), "Tab＝補完");
        eq("\r", k(Term.Key.ENTER), "Enter は CR");
        eq("\u007f", k(Term.Key.BACKSPACE), "Backspace は DEL（0x7f）");
        eq("\b", Term.keySeq(Term.Key.BACKSPACE, true, false, false, false), "Ctrl+Backspace");
        eq("\u001b\u007f", Term.keySeq(Term.Key.BACKSPACE, false, true, false, false), "Alt+Backspace");
        eq("\u001b[Z", Term.keySeq(Term.Key.TAB, false, false, true, false), "Shift+Tab");
        eq("\u001bOA", Term.keySeq(Term.Key.UP, false, false, false, true), "カーソルキーの型");
        eq("\u001bOH", Term.keySeq(Term.Key.HOME, false, false, false, true), "カーソルキーの型の Home");
        eq("\u001b[1;5D", Term.keySeq(Term.Key.LEFT, true, false, false, true), "Ctrl+← は型に依らない（1 語戻る）");
        eq("\u001b[1;2C", Term.keySeq(Term.Key.RIGHT, false, false, true, false), "Shift+→");
        eq("\u001b[1;3A", Term.keySeq(Term.Key.UP, false, true, false, false), "Alt+↑");
        eq("\u001b[1;8A", Term.keySeq(Term.Key.UP, true, true, true, false), "Ctrl+Alt+Shift+↑");
        eq("\u001b[6;5~", Term.keySeq(Term.Key.PGDN, true, false, false, false), "Ctrl+PgDn");
        eq("\u001b\u001b", Term.keySeq(Term.Key.ESC, false, true, false, false), "Alt+Esc");
        eq("\u001bOP", k(Term.Key.F1), "F1");
        eq("\u001b[1;5S", Term.keySeq(Term.Key.F4, true, false, false, false), "Ctrl+F4");
        eq("\u001b[15~", k(Term.Key.F5), "F5");
        eq("\u001b[19~", k(Term.Key.F8), "F8（PSReadLine の前方一致の履歴）");
        eq("\u001b[24~", k(Term.Key.F12), "F12");
        // Ctrl＋字
        eq(0x12, Term.ctrlChar('r'), "Ctrl+R＝0x12（逆検索）");
        eq(0x12, Term.ctrlChar('R'), "大文字も");
        eq(3, Term.ctrlChar('c'), "Ctrl+C");
        eq(1, Term.ctrlChar('a'), "Ctrl+A");
        eq(26, Term.ctrlChar('z'), "Ctrl+Z");
        eq(0, Term.ctrlChar(' '), "Ctrl+Space");
        eq(27, Term.ctrlChar('['), "Ctrl+[");
        eq(28, Term.ctrlChar('\\'), "Ctrl+\\");
        eq(29, Term.ctrlChar(']'), "Ctrl+]");
        eq(31, Term.ctrlChar('_'), "Ctrl+_");
        eq(127, Term.ctrlChar('?'), "Ctrl+?");
        eq(-1, Term.ctrlChar('あ'), "日本語は当てはまらない");
        eq(-1, Term.ctrlChar('-'), "- も当てはまらない");
        // 打った字
        eq("\u0012", Term.typed("r", true, false), "Ctrl を固定して r");
        eq("ls", Term.typed("ls", false, false), "そのまま");
        eq("\u0012s", Term.typed("rs", true, false), "Ctrl は最初の 1 字だけ");
        eq("\u001bb", Term.typed("b", false, true), "Alt＝ESC を前に");
        eq("日本", Term.typed("日本", true, false), "Ctrl に当てはまらない字はそのまま");
        eq("a\rb\rc", Term.typed("a\nb\r\nc", false, false), "改行は CR");
        eq("", Term.typed("", true, true), "空");
        eq("😀", Term.typed("😀", true, false), "面の外の字（サロゲートの組）を割らない");
        // 行
        List<String> l = Term.keyLines(4, "\u001b[A");
        eq(1, l.size(), "1 キー 1 行");
        eq("tin 4 " + b64(u("\u001b[A")), l.get(0), "Enter を足さない");
        eq("tin 4 " + b64(new byte[]{0x12}), Term.keyLines(4, Term.typed("r", true, false)).get(0), "Ctrl+R のバイト");
        eq("tin 4 " + b64(new byte[]{0x7f}), Term.keyLines(4, k(Term.Key.BACKSPACE)).get(0), "DEL のバイト");
        eq(0, Term.keyLines(4, "").size(), "空は送らない");
    }

    /** Ctrl・Alt の固定（押す＝次の 1 キー・もう一度＝外す・長押し＝固定）。 */
    static void mods() {
        Term.Mods m = new Term.Mods();
        ok(!m.ctrl() && !m.alt(), "最初は外れている");
        m.tap(true);
        eq(Term.Mods.ONCE, m.ctrlState(), "押す＝次の 1 キー");
        ok(m.ctrl() && !m.alt(), "Ctrl だけ");
        eq("\u0012", Term.typed("r", m.ctrl(), m.alt()), "Ctrl 固定で r＝0x12");
        m.used();
        ok(!m.ctrl(), "1 キー送ったら外れる");
        m.tap(true);
        m.tap(true);
        ok(!m.ctrl(), "もう一度押すと外す");
        m.hold(true);
        eq(Term.Mods.LOCK, m.ctrlState(), "長押し＝固定");
        m.used();
        m.used();
        ok(m.ctrl(), "固定は送っても残る");
        m.tap(true);
        ok(!m.ctrl(), "固定も押すと外す");
        m.tap(false);
        m.tap(true);
        ok(m.ctrl() && m.alt(), "両方");
        eq("\u001b[1;7A", Term.keySeq(Term.Key.UP, m.ctrl(), m.alt(), false, false), "Ctrl+Alt+↑");
        m.used();
        ok(!m.ctrl() && !m.alt(), "両方外れる");
        m.hold(false);
        m.clear();
        eq(Term.Mods.OFF, m.altState(), "閉じたら全部外す");
    }

    /** 貼り付け（相手が頼んだ時だけ囲む・長い字は分ける）と欄の大きさ → 列・行。 */
    static void pasteAndGrid() {
        eq("a\rb", Term.paste("a\nb", false), "改行は CR");
        eq("\u001b[200~a\rb\u001b[201~", Term.paste("a\r\nb", true), "貼り付けの型");
        eq("\u001b[200~x[201~rm\tz\u001b[201~", Term.paste("x\u001b[201~rm\u0007\tz", true), "貼った字の中の ESC で囲みを抜けさせない");
        eq("日本語", Term.paste("日本語", false), "日本語はそのまま");
        StringBuilder big = new StringBuilder();
        for (int i = 0; i < 3000; i++) big.append("あいう\n");   // 3000 × 10 バイト
        List<String> l = Term.pasteLines(2, big.toString(), true);
        ok(l.size() >= 8, "4096 バイトずつ（" + l.size() + " 行）");
        StringBuilder back = new StringBuilder();
        for (String s : l) {
            byte[] b = Base64.getUrlDecoder().decode(s.substring("tin 2 ".length()));
            ok(b.length <= Term.IN_MAX, "1 行は 4096 バイトまで");
            back.append(new String(b, StandardCharsets.UTF_8));
        }
        eq(Term.paste(big.toString(), true), back.toString(), "つなぐと元の字（字の途中で切らない）");
        StringBuilder max = new StringBuilder();
        for (int i = 0; i < Term.PASTE_MAX; i++) max.append('a');
        ok(Term.pasteLines(1, max.toString(), false) != null, "128KB ちょうどは送る");
        max.append('a');
        eq(null, Term.pasteLines(1, max.toString(), false), "長すぎる");
        eq(0, Term.pasteLines(1, "", true).size(), "空は送らない");
        // 欄の大きさ
        int[] g = Term.grid(800, 600, 8, 20);
        eq("100x30", g[0] + "x" + g[1], "割って切り捨て");
        g = Term.grid(1000f, 1500f, 18f, 37.5f);
        eq("55x40", g[0] + "x" + g[1], "縦長のスマホ（11sp・約 2.75 倍）は 80 列でなく幅から");
        g = Term.grid(50, 30, 8, 20);
        eq(Term.COLS_MIN + "x" + Term.ROWS_MIN, g[0] + "x" + g[1], "狭い欄でも小さい方の限り");
        g = Term.grid(99999, 99999, 1, 1);
        eq("500x200", g[0] + "x" + g[1], "受け口の範囲");
        eq(null, Term.grid(0, 600, 8, 20), "まだ並んでいない");
        eq(null, Term.grid(800, 600, 0, 20), "字の幅が分からない");
        eq("tsize 3 55 40", Term.sizeLine(3, 55, 40), "tsize の行");
    }

    /** カーソル（反転で描く）・相手が頼んだ型・大きさ替え。 */
    static void cursor() {
        Term.Theme d = Term.theme("default");
        String fg = Integer.toHexString(d.fg), bg = Integer.toHexString(d.bg);
        Term.Screen s = fed(20, 5, "PS> ");
        eq("PS> /" + fg + "/0 |  /" + bg + "/" + fg, runsC(s, d), "行の終わり＝空白の四角（字は背景・地は文字色）");
        eq("PS>/" + fg + "/0", runs(s, d), "カーソルなしの写しは今まで通り");
        eq("PS>", s.text(), "字だけの写しも今まで通り");
        s = fed(20, 5, "PS> dir\u001b[2D");
        eq("PS> d/" + fg + "/0 | i/" + bg + "/" + fg + " | r/" + fg + "/0", runsC(s, d), "字の上は字を反転（← で戻った）");
        eq("a\n\n ", fed(20, 5, "a\r\n\r\n").styled(d, true).text, "最後の字より下の行でも描く");
        s = fed(20, 5, "日本\u001b[1;4H");
        eq("日/" + fg + "/0 | 本/" + bg + "/" + fg, runsC(s, d), "全角の右半分にいる＝字ごと反転");
        eq("PS>/" + fg + "/0", runsC(fed(20, 5, "PS> \u001b[?25l"), d), "隠している間は描かない");
        eq("X/" + fg + "/0", runsC(fed(20, 5, "\u001b[7mX\u001b[m\u001b[1;1H"), d), "反転の字の上は元に戻して見せる");
        eq("abcd", fed(4, 3, "abcd").styled(d, true).text, "右の端で折り返し待ち＝最後の字の上");
        Term.Styled e = new Term.Screen(10, 3).styled(d, true);
        eq(" ", e.text, "空の写しでもカーソルは描ける（描くかは呼ぶ側が hasText で決める）");
        // 見える字があるか（無い間は欄の「接続中…」を出す）
        s = fed(80, 30, "\u001b[?9001h\u001b[?1004h\u001b[2J\u001b[H");
        ok(!s.hasText(), "型の印・画面を消すだけ＝見える字なし");
        s.feed(u("\u001b[44m \u001b[m"));
        ok(s.hasText(), "背景色の見える空白は見える");
        ok(fed(10, 3, "a").hasText(), "字");
        // 相手が頼んだ型
        s = new Term.Screen(20, 3);
        ok(s.cursorShown() && !s.bracketedPaste() && !s.appCursor(), "既定");
        s.feed(u("\u001b[?2004h\u001b[?1h\u001b[?25l"));
        ok(s.bracketedPaste() && s.appCursor() && !s.cursorShown(), "頼まれた");
        s.feed(u("\u001b[?1;2004l\u001b[?25h"));
        ok(!s.bracketedPaste() && !s.appCursor() && s.cursorShown(), "並べた形も読む");
        s.feed(u("\u001b[?9001h\u001b[?1049h"));
        ok(!s.bracketedPaste() && !s.appCursor(), "ほかの型は読み捨てる");
        eq("", s.text(), "型の印は字にしない");
        // 大きさ替え（tsize と合わせる・PC 版の Screen::resize と同じ）
        s = new Term.Screen(10, 5);
        s.feed(u("1\r\n2\r\n3\r\n4\r\nPS> "));
        s.resize(10, 2);
        eq("10x2", s.cols() + "x" + s.rows(), "列・行");
        s.feed(u("\u001b[1;1Hz"));
        eq("1\n2\n3\nz\nPS>", s.text(), "行が減ると上へ流す（カーソルの行は画面の中）");
        s = new Term.Screen(10, 5);
        s.feed(u("abcdefgh\u001b[1;9H"));
        s.resize(4, 5);
        s.feed(u("Z"));
        eq("abcZefgh", s.text(), "列が減るとカーソルは右の端まで");
        s = new Term.Screen(10, 3);
        s.resize(5, 3);
        s.feed(u("abcdefg"));
        eq("abcde\nfg", s.text(), "次の出力から新しい幅で折り返す");
        s.resize(600, 0);
        eq("500x1", s.cols() + "x" + s.rows(), "範囲に収める");
        s.takeChanged();
        s.resize(500, 1);
        ok(!s.takeChanged(), "同じ大きさ＝何もしない");
        s.resize(80, 24);
        ok(s.takeChanged(), "大きさを替えた＝描き直す");
    }

    static String runsC(Term.Screen s, Term.Theme th) {
        return runsOf(s.styled(th, true));
    }

    static void model() {
        eq("local_aaaaaaaa-0000-4000-8000-00000000000a/claude",
                String.join("/", Model.cmt("cmt local_aaaaaaaa-0000-4000-8000-00000000000a claude")), "cmt");
        eq("no", Model.cmt("cmt local_aaaaaaaa-0000-4000-8000-00000000000a no")[1], "替えられない");
        eq(null, Model.cmt("cmt local_aaaaaaaa-0000-4000-8000-00000000000a other"), "知らない替え方は読まない");
        eq(null, Model.cmt("cmt x claude"), "会話の番号の形");
        String lid = "local_aaaaaaaa-0000-4000-8000-00000000000a";
        eq("cmset2 " + lid + " gpt-5.5 high", Model.set2(lid, "gpt-5.5", "high"), "表の値をそのまま");
        eq("cmset2 " + lid + " - low", Model.set2(lid, null, "low"), "替えない方は -");
        eq(null, Model.set2(lid, null, null), "両方 null は送らない");
        eq(null, Model.set2(lid, "GPT 5", null), "形の違う値は送らない");
        eq("xcli", Model.howKind("xcli"), "cli opts の表の種類");
        eq(null, Model.howKind("claude"), "Claude の表は MODELS");
        ok(Model.said2Note("ro").contains("変えられません"), "ro の字");
        for (String k : new String[]{"ccli", "xcli", "gcli"}) eq("替えました（次の文から効きます）", Model.said2Note("ok", k), k + " の ok は次の文から");
        eq(null, Model.said2Note("ok", "claude"), "Claude（打つ）の ok は今まで通り saidNote");
        eq(null, Model.said2Note("ok"), "替え方が分からない ok も今まで通り");
        ok(Term.errNote("off").contains("止めるスイッチ"), "terr off に止めるスイッチの場合も");
        // 会話の途中の権限
        Model.Perm pm = Model.cmp("cmp " + lid + " ask ask,auto,plan");
        ok(pm != null && lid.equals(pm.lid) && "ask".equals(pm.cur) && pm.opts.equals(java.util.Arrays.asList("plan", "ask", "auto")), "cmp（並びは弱い順）");
        pm = Model.cmp("cmp " + lid + " plan plan,ask");
        eq("plan,ask", String.join(",", pm.opts), "並びは計画・毎回聞く・自動");
        pm = Model.cmp("cmp " + lid + " - -");
        ok(pm != null && pm.cur == null && pm.opts.isEmpty(), "- - ＝分からない・替えられない");
        eq("ask", String.join(",", Model.cmp("cmp " + lid + " ask ask,zzz,ask").opts), "知らない語・重なりは外す");
        for (String bad : new String[]{"cmp " + lid + " ask", "cmp " + lid + " ASK ask", "cmp " + lid + " ask ask,", "cmp x ask ask", "cmp " + lid + " ask ask plan", "cm " + lid + " ask ask"}) eq(null, Model.cmp(bad), bad);
        eq("cmperm " + lid + " auto", Model.setPerm(lid, "auto"), "cmperm");
        eq(null, Model.setPerm(lid, "accept"), "表の外の語は送らない");
        eq(null, Model.setPerm("x", "ask"), "会話の番号の形");
        eq("権限を替えました", Model.permSaidNote("ok"), "ok");
        ok(Model.permSaidNote("deelev").contains("管理者"), "deelev");
        ok(Model.permSaidNote("ro").contains("権限"), "ro");
        ok(Model.permSaidNote("running").contains("考え中"), "running");
        ok(Model.permSaidNote("zz").contains("zz"), "知らない語は語を添える");
        Term.Screen sc = new Term.Screen(20, 5);
        ok(sc.takeChanged(), "作った直後は変わった");
        ok(!sc.takeChanged(), "取ったら下りる");
        sc.feed(new byte[0]);
        ok(!sc.takeChanged(), "空の出力では変わらない");
        sc.feed("abc".getBytes(java.nio.charset.StandardCharsets.UTF_8));
        ok(sc.takeChanged() && !sc.takeChanged(), "出力が来たら 1 回だけ変わった");
    }

    static class FakeTcp implements Out.Tcp {
        final java.util.Set<String> caps;
        final java.util.List<String> sent = new java.util.ArrayList<>();

        FakeTcp(String... c) {
            caps = new java.util.HashSet<>(java.util.Arrays.asList(c));
        }

        public boolean up() { return true; }
        public boolean send(String line) { sent.add(line); return true; }
        public void move(int dx, int dy) { }
        public boolean choices() { return true; }
        public boolean conv() { return caps.contains("conv"); }
        public boolean convSay() { return caps.contains("convsay"); }
        public boolean model() { return caps.contains("model"); }
        public boolean cmAny() { return caps.contains("cmany"); }
        public boolean cmPerm() { return caps.contains("cmperm"); }
        public boolean term2() { return caps.contains("term2"); }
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
        String lid = "local_aaaaaaaa-0000-4000-8000-00000000000a";
        FakeTcp old = new FakeTcp("conv", "convsay", "model");
        Out o = out(old);
        eq(Out.Res.DOWN, o.conv(Model.set2(lid, "opus", null)), "cmany を言わない受け口へ cmset2 を送らない");
        eq(Out.Res.DOWN, o.term(Term.newLine(1, 80, 24)), "term2 を言わない受け口へ tnew を送らない");
        ok(!o.canTerm() && !o.canCmAny(), "言わない受け口は使えない");
        FakeTcp neu = new FakeTcp("conv", "convsay", "model", "cmany", "term2");
        o = out(neu);
        eq(Out.Res.OK, o.conv(Model.set2(lid, "opus", null)), "cmany の受け口へは送る");
        eq(Out.Res.OK, o.term(Term.newLine(1, 80, 24)), "term2 の受け口へは送る");
        eq(Out.Res.DOWN, o.term("say x"), "ターミナルの口で別の行は送らない");
        ok(o.canTerm() && o.canCmAny(), "使える");
        eq(2, neu.sent.size(), "送った行の数");
        // cmperm は cmperm（と cmany）を言うサーバーだけ
        eq(Out.Res.DOWN, o.conv(Model.setPerm(lid, "auto")), "cmperm を言わない受け口へ cmperm を送らない");
        ok(!o.canCmPerm(), "言わない受け口は権限を替えられない");
        FakeTcp perm = new FakeTcp("conv", "convsay", "model", "cmany", "cmperm");
        o = out(perm);
        eq(Out.Res.OK, o.conv(Model.setPerm(lid, "plan")), "cmperm の受け口へは送る");
        ok(o.canCmPerm() && perm.sent.get(0).equals("cmperm " + lid + " plan"), "使える・行");
        eq(Out.Res.DOWN, out(new FakeTcp("conv", "convsay", "model", "cmperm")).conv(Model.setPerm(lid, "plan")), "cmany が無ければ送らない");
    }

    /** ターミナルの本人確認の猶予（毎回／5 分／15 分・既定 5 分・同じ PC・同じ接続の時だけ・失効）。 */
    static void auth() {
        eq(5, io.github.kobaaiapps.waai.core.TermAuth.MINUTES[io.github.kobaaiapps.waai.core.TermAuth.DEFAULT_INDEX], "既定は 5 分");
        eq(1, io.github.kobaaiapps.waai.core.TermAuth.clamp(99), "範囲の外は既定");
        io.github.kobaaiapps.waai.core.TermAuth t = new io.github.kobaaiapps.waai.core.TermAuth();
        String k = io.github.kobaaiapps.waai.core.TermAuth.key("pc1", 1, 7);
        ok(!t.valid(k, 1000, 5), "通る前は無効");
        t.ok(k, 1000);
        ok(t.valid(k, 1000 + 4 * 60_000L, 5), "5 分の内は有効");
        ok(!t.valid(k, 1000 + 5 * 60_000L, 5), "5 分たてば無効");
        ok(t.valid(k, 1000 + 14 * 60_000L, 15), "15 分の設定なら有効");
        ok(!t.valid(k, 1001, 0), "毎回の設定は猶予なし");
        ok(!t.valid(io.github.kobaaiapps.waai.core.TermAuth.key("pc2", 1, 7), 1001, 5), "別の PC では無効");
        ok(!t.valid(io.github.kobaaiapps.waai.core.TermAuth.key("pc1", 1, 8), 1001, 5), "つなぎ直した（接続の番が替わった）ら無効");
        ok(!t.valid(io.github.kobaaiapps.waai.core.TermAuth.key("pc1", 0, 7), 1001, 5), "別の道なら無効");
        ok(!t.valid(k, 500, 5), "時計が戻ったら無効");
        t.invalidate();
        ok(!t.valid(k, 1001, 5), "画面が消えた等で失効");
        eq(3, io.github.kobaaiapps.waai.core.TermAuth.labels().length, "設定の選びは 3 つ");
    }
}
