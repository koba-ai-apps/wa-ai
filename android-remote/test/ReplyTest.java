import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.Choice;
import io.github.kobaaiapps.waai.core.Md;
import io.github.kobaaiapps.waai.core.PcStore;
import io.github.kobaaiapps.waai.core.Reply;
import io.github.kobaaiapps.waai.core.Seen;

/** 返事のカード（Reply）と本文の読み（Md）の試験（javac と java だけ）。 */
public class ReplyTest {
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

    static String line(long id, String kind, char mark, String title, String sum, String q, String body, String... opts) {
        StringBuilder b = new StringBuilder("reply " + id + " " + kind + " 1700000000000 " + mark + " " + b64(title) + " " + b64(sum)
                + " " + b64(q) + " " + b64(body));
        for (String o : opts) b.append(' ').append(b64(o));
        return b.toString();
    }

    public static void main(String[] a) {
        parse();
        plan();
        colors();
        md();
        mdBand();
        mdSame();
        mdFast();
        cursor();
        seen();
        keepDraft();
        meta();
        other();
        System.out.println("ReplyTest OK（" + n + "件）");
    }

    /** rmeta（ボタンの注釈・カードの会話）。 */
    static void meta() {
        String lid = "local_0123abcd-0000-4000-8000-0123456789ab";
        Reply r = Reply.parse(line(7, "ask", 'b', "名前", "", "どれ", "", "甲", "乙"));
        ok(r.notes.isEmpty() && r.conv == null && !r.hasNotes() && !r.noConv(), "添えの無い札＝今まで通り");
        Object[] m = Reply.meta("rmeta 7 " + lid + " " + b64("甲の説明") + " .");
        Reply w = r.withMeta(m);
        eq(Arrays.asList("甲の説明", ""), w.notes, "注釈");
        eq(lid, w.conv, "会話");
        ok(w.hasNotes() && !w.noConv(), "注釈あり");
        eq("甲の説明", w.note(0), "1 番の注釈");
        eq("", w.note(5), "外の番号は空");
        ok(w.sig() != r.sig(), "注釈が付いたら描き直す");
        eq(r.options, w.options, "釦はそのまま");
        Reply z = r.withMeta(Reply.meta("rmeta 7 - . ."));
        ok(z.noConv() && !z.hasNotes(), "会話が無い（-）");
        eq(r.sig(), z.sig(), "空の注釈の並びでは印を変えない（査読 1.59 軽微）");
        ok(r.withMeta(Reply.meta("rmeta 7 ? . .")).conv == null, "分からない（?）");
        ok(r.withMeta(Reply.meta("rmeta 8 - . .")) == r, "番号が違えば付けない");
        ok(r.withMeta(Reply.meta("rmeta 7 - .")) == r, "注釈の数が釦と違えば付けない");
        ok(r.withMeta(null) == r, "添えが無い");
        ok(Reply.meta("rmeta 7 local_x . .") == null, "会話の形が違う");
        ok(Reply.meta("rmeta 7 - !! .") == null, "注釈の形が違う");
        ok(Reply.meta("rmeta x - .") == null && Reply.meta("rmeta 7") == null && Reply.meta(null) == null, "壊れた行");
        ok(Reply.meta("rmeta 7 - . . . . .") == null, "5 つ目の注釈");
        Reply plain = Reply.parse(line(9, "reply", '-', "", "", "", "本文"));
        eq(plain.sig(), plain.withMeta(null).sig(), "注釈の無い札は前の版と同じ印（済みが戻らない）");
    }

    /** rother（自分の言葉も受けるカードの印）と、問いが 2 つ以上の束の次の問い。 */
    static void other() {
        String lid = "local_0123abcd-0000-4000-8000-0123456789ab";
        Reply r = Reply.parse(line(900000000000000008L, "ask", 'b', "Claude の質問", "", "（1/2）様式は？", "", "A", "B"));
        ok(!r.other, "rother の来ていない札は自分の言葉を受けない（古い受け口）");
        eq(Reply.NOADD, r.plan("自由な答え", -1)[0], "4択に言葉は足せない（今まで通り）");
        eq(Long.valueOf(900000000000000008L), Reply.otherId("rother 900000000000000008"), "rother の番号（18 桁）");
        ok(Reply.otherId("rother x") == null && Reply.otherId("rother") == null && Reply.otherId("rother 1 2") == null && Reply.otherId(null) == null
                && Reply.otherId("reply 1") == null, "壊れた rother");
        Reply o = r.withOther(900000000000000008L);
        ok(o.other && o.isAsk() && o.options.equals(r.options), "rother を受けた札");
        ok(o.sig() != r.sig(), "印が付いた札は描き直す（質問のカードに欄が出る）");
        eq(Reply.SAY, o.plan("自由な答え", -1)[0], "自分の言葉を受ける問いは釦の外の字も送れる");
        eq("say 900000000000000008 - " + b64("自由な答え"), o.sayLine("自由な答え", -1), "釦の番号なしの say の行");
        ok(r.withOther(900000000000000009L) == r && r.withOther(null) == r, "番号が違う・来ていなければ付けない");
        Reply none = Reply.parse(line(9, "wrap_up", 'g', "", "", "", "x"));
        ok(none.withOther(9L) == none, "釦の無い札には付けない");
        // rmeta → rother の順でも rother → rmeta の順でも印は落ちない（Link は rother → rmeta → reply の順）
        Reply both = r.withMeta(Reply.meta("rmeta 900000000000000008 " + lid + " . .")).withOther(900000000000000008L);
        ok(both.other && lid.equals(both.conv), "会話の添えと自分の言葉の印が両方付く");
        ok(both.withMeta(Reply.meta("rmeta 900000000000000008 " + lid + " . .")).other, "あとから添えを付けても印は残る");
        // 1 問答えると次の問いのカード（番号が 1 大きい）。同じ会話（conv）の ask で、番号の大きい方が今の問い
        Reply q2 = Reply.parse(line(900000000000000009L, "ask", 'b', "Claude の質問", "", "（2/2）出力は？", "", "PDF", "Excel"))
                .withMeta(Reply.meta("rmeta 900000000000000009 " + lid + " . .")).withOther(900000000000000009L);
        ok(q2.id == both.id + 1 && lid.equals(q2.conv) && q2.isAsk() && q2.other && !q2.options.equals(both.options), "2 問目の札");
    }

    static void parse() {
        Reply r = Reply.parse(line(7, "wrap_up", 'g', "⏸️ 🧮 経理＠開", "済んだ", "進めますか", "- 直した", "はい", "いいえ"));
        eq(7L, r.id, "番号");
        eq("wrap_up", r.kind, "種類");
        eq('g', r.mark, "色");
        eq("⏸️ 🧮 経理＠開", r.title, "名前");
        eq("済んだ", r.summary, "要約");
        eq("- 直した", r.body, "本文");
        eq(Arrays.asList("はい", "いいえ"), r.options, "釦");
        Reply p = Reply.parse(line(8, "reply", '-', "", "", "", "本文だけ"));
        ok(p != null && p.options.isEmpty() && p.title.isEmpty() && p.mark == '-', "釦の無い返事");
        ok(Reply.parse(line(9, "reply", 'g', "", "", "", "x", "釦")) == null, "返事（reply）に釦があれば形が違う");
        ok(Reply.parse(line(9, "other", 'g', "", "", "", "x")) == null, "知らない種類");
        ok(Reply.parse(line(9, "ask", 'G', "", "", "", "x", "A")) == null, "色の字の形");
        ok(Reply.parse("reply 9 ask 1 g . . . .") != null && Reply.parse("reply 9 ask 1 g . . .") == null, "欄の数");
        ok(Reply.parse(line(9, "ask", 'g', "", "", "", "x", "A", "B", "C", "D", "E")) == null, "釦は 4 つまで");
        ok(Reply.parse("reply 9 ask 1 g . . . !! A") == null, "base64 の形");
        eq("[1, 22, 3]", Arrays.toString(Reply.order("replies 1 22 3")), "並び");
        eq(0, Reply.order("replies -").length, "無い");
        ok(Reply.order("replies") == null && Reply.order("replies x") == null && Reply.order("replies 1 2 3 4 5 6 7 8 9") == null, "並びの形");
        Object[] s = Reply.said("said 12 ok");
        ok(s != null && (Long) s[0] == 12L && "ok".equals(s[1]), "said");
        ok(Reply.said("said 12") == null && Reply.said("said x ok") == null && Reply.said("said 1 OK") == null, "said の形");
        // 書くパネルの空の「送る」の訳
        eq("nohint", Reply.hinted("hinted nohint"), "hinted");
        ok(Reply.hinted("hinted") == null && Reply.hinted("hinted OK") == null && Reply.hinted("hinted ok x") == null
                && Reply.hinted("said 1 ok") == null, "hinted の形");
        ok(Reply.hintSay("ok").contains("候補を送りました") && Reply.hintSay("nohint").contains("出ていません")
                && Reply.hintSay("notfront").contains("Claude のアプリではありません"), "候補の訳の字");
        eq(Reply.say("draft"), Reply.hintSay("draft"), "候補の訳でない語は say と同じ");
        ok(Reply.hintSay("error").contains("送ったか分かりません") && Reply.hintSay("nosession").contains("会話でない"), "書く板の意味の訳");
        // 送った候補の頭（hinttext）と帯の字（サーバー・担当が 20 字で切った時だけ末尾に …）
        String d20 = "一二三四五六七八九十一二三四五六七八九十", emo = "😀".repeat(10);
        eq("はい、数えて", Reply.hintText("hinttext " + b64("はい、数えて")), "hinttext");
        eq(d20, Reply.hintText("hinttext " + b64(d20)), "20 字ちょうど");
        eq(d20 + "…", Reply.hintText("hinttext " + b64(d20 + "…")), "切った印の …");
        eq(emo, Reply.hintText("hinttext " + b64(emo)), "絵文字（UTF-16 で 20）");
        String bad = Base64.getUrlEncoder().withoutPadding().encodeToString(new byte[]{(byte) 0xff, 'a'});
        for (String l : new String[]{"hinttext", "hinttext .", "hinttext " + b64(""), "hinttext !!", "hinttext " + b64(d20 + "x"),
                "hinttext " + b64(d20 + "x…"), "hinttext " + b64(emo + "x"), "hinttext " + b64("はい\n進めて"), "hinttext " + b64("はい\tね"),
                "hinttext " + bad, "hinttext " + b64("はい") + " x", "hinted ok", "hinttext " + "QUFB".repeat(40)}) {
            ok(Reply.hintText(l) == null, "hinttext の形: " + l);
        }
        // 書式の字（右から左・方向を囲む・RLM・タグの字＝帯の字を偽れる）は断る（サーバーの hint_head と同じ）
        for (String f : new String[]{String.valueOf((char) 0x202E), String.valueOf((char) 0x2066), String.valueOf((char) 0x200F),
                new String(Character.toChars(0xE0067))}) {
            ok(Reply.hintText("hinttext " + b64("はい" + f + "えいい")) == null, "hinttext の書式の字: U+" + Integer.toHexString(f.codePointAt(0)));
        }
        eq("PC の灰色の候補を送りました: はい、数えて", Reply.hintSay("ok", "はい、数えて"), "帯: 頭の字");
        eq("PC の灰色の候補を送りました: " + d20, Reply.hintSay("ok", d20), "帯: 20 字ちょうど（… なし）");
        eq("PC の灰色の候補を送りました: " + d20 + "…", Reply.hintSay("ok", d20 + "…"), "帯: 切った（… あり）");
        eq("PC の灰色の候補を送りました: " + emo, Reply.hintSay("ok", emo), "帯: 絵文字");
        eq(Reply.hintSay("ok"), Reply.hintSay("ok", null), "帯: 頭の行が来ない（古い受け口）＝今まで通り");
        eq(Reply.hintSay("ok"), Reply.hintSay("ok", ""), "帯: 空");
        eq(Reply.hintSay("nohint"), Reply.hintSay("nohint", "はい"), "帯: ok 以外は字を出さない");
        long now = r.at;
        ok(r.buttonsLive(now) && !r.buttonsLive(now + Choice.MAX_AGE_MS + 1), "釦は 30 分");
        ok(!r.stale(now + Choice.MAX_AGE_MS + 1) && r.stale(now + Reply.MAX_AGE_MS + 1), "札は 3 時間");
        // 足し 8: 返事が要る物（ボタン・名前に ❓）を上に新しい順・読むだけの返事は下に新しい順
        List<Reply> l = Arrays.asList(Reply.parse(line(9, "reply", 'g', "読む9", "", "", "x")),
                Reply.parse(line(8, "reply", 'b', "❓ 🗼 組織", "", "", "x")),
                Reply.parse(line(7, "wrap_up", 'b', "経理", "", "q", "x", "はい")),
                Reply.parse(line(6, "reply", 'g', "読む6", "", "", "x")),
                Reply.parse(line(5, "ask", 'b', "家", "", "どれ", "x", "A")));
        StringBuilder ids = new StringBuilder();
        for (Reply x : Reply.sortForList(l)) ids.append(x.id).append(x.needsAnswer() ? "?" : "").append(' ');
        eq("8? 7? 5? 9 6 ", ids.toString(), "一覧の並び");
        // 右下の「💬」のカードはやめ、「会話」のボタンの右上に朱＝要返事・灰＝読むだけの数
        eq("[3, 2]", Arrays.toString(Reply.tabNums(5, 3)), "1.64: 要返事 3・読むだけ 2");
        eq("[0, 6]", Arrays.toString(Reply.tabNums(6, 0)), "1.64: 読むだけだけ（写しの形）");
        eq("[2, 0]", Arrays.toString(Reply.tabNums(2, 2)), "1.64: 全部が要返事");
        eq("[0, 0]", Arrays.toString(Reply.tabNums(0, 0)), "1.64: 無い");
        eq("[0, 0]", Arrays.toString(Reply.tabNums(1, 3)), "1.64: 数が合わない（壊れた入り）は出さない");
        eq(null, Reply.badgeText(0), "1.64: 0 は丸を描かない");
        eq("6", Reply.badgeText(6), "1.64: 数");
        eq("99", Reply.badgeText(250), "1.64: 99 で止める");
        // 押した時: 会話のパネルが使える＝会話のパネル（今の「🗨 会話」と同じ）・使えない（見るだけ以外の訳）でカードがある＝返事のパネル・どちらも無い＝訳
        eq(Reply.TAB_CONV, Reply.tabAction(true, 6), "1.64: 会話の板が使える＝会話の板");
        eq(Reply.TAB_CONV, Reply.tabAction(true, 0), "1.64: 札が無くても会話の板");
        eq(Reply.TAB_REPLIES, Reply.tabAction(false, 6), "1.64: 会話の板が使えない＝返事の板（右下の札の代わり）");
        eq(Reply.TAB_WHY, Reply.tabAction(false, 0), "1.64: どちらも無い＝出せない訳");
        // 会話の一覧の一番下の畳んだ行（会話のパネルに出ないカード＝読むだけ・会話に見当たらない要返事）
        eq(null, Reply.foldRow(0, 0), "1.64: 無ければ行を出さない");
        eq("確認のみの返信 6 ▸", Reply.foldRow(6, 0), "1.64: 読むだけ");
        eq("返信パネル 要返信 1・確認のみ 2 ▸", Reply.foldRow(2, 1), "1.64: 会話に見当たらない要返事を先に");
        eq("返信パネル 要返信 2 ▸", Reply.foldRow(0, 2), "1.64: 要返事だけ");
    }

    static void plan() {
        Reply w = Reply.parse(line(7, "wrap_up", 'g', "", "", "q", "", "はい、進めて", "いいえ"));
        eq("はい、進めて", Reply.withLabel("", null, "はい、進めて"), "空の欄に釦の言葉");
        eq("いいえ", Reply.withLabel("はい、進めて", "はい、進めて", "いいえ"), "前の釦の言葉を入れ替え");
        eq("いいえ\n直して", Reply.withLabel("はい、進めて\n直して", "はい、進めて", "いいえ"), "後ろの字は残す");
        eq("はい、進めて\n先に書いた字", Reply.withLabel("先に書いた字", null, "はい、進めて"), "先に書いた字の頭に（改行で分ける）");
        eq("はい、進めて", Reply.withLabel("  \n ", null, "はい、進めて"), "空白だけの欄");
        eq("a\n  b", Reply.clean("\n\na  \r\n  b\t \n\n"), "そろえる: 改行・行の後ろの空白・前後の空行（行の頭の字下げは残す）");
        eq("a b", Reply.clean("a\tb"), "タブは空白");
        eq("ab\nc", Reply.clean("a" + (char) 0x0B + "b\nc" + (char) 0x7F), "ほかの制御の字は落とす（査読 軽微8）");
        eq("[0, 0]", Arrays.toString(w.plan("はい、進めて", 0)), "釦の言葉だけ");
        eq("[0, 0]", Arrays.toString(w.plan("はい、進めて\n直して", 0)), "釦の言葉に足した");
        eq("[0, 1]", Arrays.toString(w.plan("いいえ", -1)), "押さずに釦の言葉と同じに書いた");
        eq("[0, -1]", Arrays.toString(w.plan("ちがう話", 0)), "釦の言葉を消して書き直した");
        eq("[2, -1]", Arrays.toString(w.plan("  ", -1)), "空");
        Reply k = Reply.parse(line(8, "ask", 'b', "", "", "どれ", "", "A案", "B案"));
        eq("[0, 1]", Arrays.toString(k.plan("B案", 1)), "4択は釦の言葉だけ");
        eq("[1, -1]", Arrays.toString(k.plan("B案\nただし", 1)), "4択に足した＝送らない");
        eq("[1, -1]", Arrays.toString(k.plan("自由な文", -1)), "4択に自由な文＝送らない");
        String say = w.sayLine("はい、進めて\n直して", 0);
        ok(say.startsWith("say 7 0 ") && new String(Base64.getUrlDecoder().decode(say.substring(8)), StandardCharsets.UTF_8).equals("はい、進めて\n直して"),
                "say の行");
        ok(w.sayLine("x", -1).startsWith("say 7 - "), "釦なしは -");
        ok(Reply.unsafe("/halt") && Reply.unsafe(" ＠x") && Reply.unsafe("") && !Reply.unsafe("はい"), "送れない字");
        ok(Reply.say("ok").contains("送りました") && Reply.say("noadd").contains("4択") && Reply.say("draft").contains("書きかけ"), "訳の字");
        ok(Reply.say("unsent").contains("もう一度押して"), "11/13: 選んだが送信は押していない（said の道も）");
    }

    static void colors() {
        for (char m : "gbyorpnwk".toCharArray()) {
            int bg = Reply.markColor(m), fg = Reply.markText(m);
            ok(bg != 0, "色がある " + m);
            ok(Reply.contrast(bg, fg) >= 3.0, "帯の上の字が読める " + m + " " + Reply.contrast(bg, fg));
        }
        eq(0xFF1A1A1A, Reply.markText('y'), "黄は濃い字");
        eq(0xFFFFFFFF, Reply.markText('r'), "赤は白い字");
        eq(0, Reply.markColor('-'), "四角なし");
    }

    /** PC のカーソルの行と、画像の上の位置。 */
    static void cursor() {
        io.github.kobaaiapps.waai.core.Screen.Cur c = io.github.kobaaiapps.waai.core.Screen.cur("cur 5000 2500 ibeam");
        ok(c != null && "ibeam".equals(c.shape) && c.fx == 0.5f && c.fy == 0.25f, "カーソルの行");
        float[] at = c.at(new float[]{100, 50, 300, 250});
        ok(at[0] == 200 && at[1] == 100, "絵を描く所の上の位置（拡大・ずらしは dst に入っている）");
        io.github.kobaaiapps.waai.core.Screen.Cur h = io.github.kobaaiapps.waai.core.Screen.cur("cur - - none");
        ok(h != null && h.shape == null, "隠れている");
        for (String bad : new String[]{"cur 10000 0 arrow", "cur 1 2 ARROW", "cur 1 2", "cur - 2 none", "cur 1 2 arrow x", "cur x y arrow", null}) {
            ok(io.github.kobaaiapps.waai.core.Screen.cur(bad) == null, "形の違う行は読み飛ばす " + bad);
        }
        io.github.kobaaiapps.waai.core.Screen.View v = new io.github.kobaaiapps.waai.core.Screen.View();
        v.size(1000, 500);
        v.image(2000, 1000);
        float[] d = v.dst();
        float[] p = io.github.kobaaiapps.waai.core.Screen.cur("cur 2500 5000 arrow").at(d);
        int[] back = v.toImage(p[0], p[1]);
        ok(back != null && back[0] == 500 && back[1] == 500, "カーソルの所を叩くと PC のその所（toImage と逆）");
        v.pinch(500, 250, 500, 250, 2f);
        p = io.github.kobaaiapps.waai.core.Screen.cur("cur 2500 5000 arrow").at(v.dst());
        back = v.toImage(p[0], p[1]);
        ok(back != null && Math.abs(back[0] - 500) <= 1 && Math.abs(back[1] - 500) <= 1, "拡大しても同じ所");
    }

    static void md() {
        List<Md.Block> b = Md.parse("# 見出し\n本文の1行目\n2行目\n\n- 一つ目\n  続き\n  - 深い\n1. 番号\n> 引用\n> 二行\n\n```py\ncode **そのまま**\n```\n---\n"
                + "| 項目 | 値 |\n|---|---|\n| 速さ | **速い** |\n| 色 |  |\n");
        StringBuilder s = new StringBuilder();
        for (Md.Block x : b) s.append(x).append(" / ");
        eq("1:1:見出し / 0:0:本文の1行目\n2行目 / 2:0:一つ目\n続き / 2:1:深い / 3:0:番号:1. / 4:0:引用\n二行 / 5:0:code **そのまま** / 7:0: / "
                + "6:0:|項目=速さ|値=**速い** / 6:0:|項目=色 / ", s.toString(), "塊");
        eq("[B[太字], [と], C[コード **x**], [と字]]", Md.inline("**太字**と`コード **x**`と[字](https://x.example)").toString(), "字の中");
        eq("[[閉じない **印]]", Md.inline("閉じない **印").toString(), "閉じない印はそのまま");
        eq("消し線", Md.plain("~~消し線~~"), "消し線は字だけ");
        List<Md.Block> one = Md.parse("| 一つだけ |\n|:---:|");
        ok(one.size() == 1 && one.get(0).type == Md.P, "1列の表は段落");
        ok(Md.parse("").isEmpty() && Md.parse(null).isEmpty(), "空");
        List<Md.Block> open = Md.parse("```\n閉じないコード");
        ok(open.size() == 1 && open.get(0).type == Md.CODE && open.get(0).text.equals("閉じないコード"), "閉じないコードの枠");
        eq("a|b", Md.parse("| a\\|b | c |\n|---|---|\n| x | y |").get(0).pairs.get(0)[0], "表の \\|");
        List<Md.Block> one1 = Md.parse("```x``` の話\n続き");
        ok(one1.size() == 1 && one1.get(0).type == Md.P, "1 行の ```x``` はコードの枠にしない");
        List<Md.Block> py = Md.parse("```\na\n```python\nb\n```\n後");
        ok(py.size() == 2 && py.get(0).type == Md.CODE && py.get(0).text.equals("a\n```python\nb") && py.get(1).text.equals("後"),
                "閉じは印だけの行");
    }

    /** 返事の頭の区切り線（| 四角 **要約** 四角 | ＋ |:---:|）は帯・形に合わない表は今まで通り（PC 版 model.rs の separator_of と同じ見分け）。 */
    static void mdBand() {
        // 7 種の四角（補助面の字は codePoint で読む）
        String[] sq = {"🟩", "🟦", "🟨", "🟧", "🟥", "🟪", "⬜"};
        eq(sq.length, Md.BAND_SQUARES.length, "四角は 7 種");
        for (int k = 0; k < sq.length; k++) {
            eq(sq[k].codePointAt(0), Md.BAND_SQUARES[k], "四角の codePoint " + sq[k]);
            List<Md.Block> b = Md.parse("| " + sq[k] + " **要約です** " + sq[k] + " |\n|:---:|\n\n本文");
            ok(b.size() == 2 && b.get(0).type == Md.BAND && b.get(0).level == sq[k].codePointAt(0) && b.get(0).text.equals("要約です"), "帯 " + sq[k]);
            eq(Md.P, b.get(1).type, "帯の次は本文 " + sq[k]);
        }
        // 前後の空白・要約の中の空白・全角の字は許す・2 行目の前後の空白も許す
        List<Md.Block> w = Md.parse("  |🟦 **フックを入れた・試験164件通過** 🟦|  \n  |:---:|  ");
        ok(w.size() == 1 && w.get(0).type == Md.BAND && w.get(0).text.equals("フックを入れた・試験164件通過"), "空白は許す");
        // 形に合わない物は今まで通り（帯にならない）
        String[] bad = {
            "| 🟩 **要約** 🟦 |",     // 左右の四角が違う
            "| 🟩 要約 🟩 |",          // ** で挟んでいない
            "| 🟩 **** 🟩 |",          // 要約が空
            "| 🟩 ** ** 🟩 |",         // 空白だけ
            "| 🟩 **a** **b** 🟩 |",   // ** が 2 組
            "| 🔽 **要約** 🔽 |",      // 四角でない
            "🟩 **要約** 🟩",          // 表の枠が無い
            "| **要約** |",
            "| 🟩 **要約** 🟩 | 列 |",  // 列がもう 1 つ
            "| 🟩 **要約** 🟩",
            "| 名前 | 値 |",
        };
        for (String s : bad) {
            for (Md.Block x : Md.parse(s + "\n|:---:|")) ok(x.type != Md.BAND, "帯にしない: " + s);
        }
        // 2 行目が無い・違う時は帯にしない（1 行だけの表＝段落）
        List<Md.Block> one = Md.parse("| 🟩 **要約** 🟩 |");
        ok(one.size() == 1 && one.get(0).type == Md.P, "2 行目が無ければ段落");
        one = Md.parse("| 🟩 **要約** 🟩 |\n|---|");
        ok(one.size() == 1 && one.get(0).type != Md.BAND, "2 行目が |:---:| でなければ帯にしない");
        // 表の続き: 帯のあとの表は表のまま・表の直前の帯も帯
        List<Md.Block> t = Md.parse("| 🟨 **注意** 🟨 |\n|:---:|\n| 項目 | 値 |\n|---|---|\n| 速さ | 速い |");
        ok(t.size() == 2 && t.get(0).type == Md.BAND && t.get(1).type == Md.ROW && t.get(1).pairs.get(1)[1].equals("速い"), "帯のあとの表はそのまま表");
        t = Md.parse("| 項目 | 値 |\n|---|---|\n| 速さ | 速い |\n| 🟥 **失敗** 🟥 |\n|:---:|");
        ok(t.size() == 2 && t.get(0).type == Md.ROW && t.get(1).type == Md.BAND, "表の直後の帯は帯");
        // 畳み・行の見込み
        ok(Md.fold(Md.parse("| 🟩 **済み** 🟩 |\n|:---:|\n\n短い"), 14, 24) == null, "帯と短い本文は畳まない");
        // 一覧の 1 行: 帯の 2 行は要約の字だけ
        eq("済んだ\n\n本文です", Md.plainBody("| 🟩 **済んだ** 🟩 |\n|:---:|\n\n本文です"), "帯は要約だけ");
        eq("| 🟩 済んだ 🟩 |", Md.plainBody("| 🟩 **済んだ** 🟩 |"), "2 行目が無い物は今まで通り（印だけ外れる）");
        eq("", Md.plainBody(null), "null は空");
    }

    /** Md の読みが特定の入力で固まらない（見出し・表の区切り・リンクの式）。読みの結果は今まで通り。 */
    static void mdFast() {
        final String head = "# a" + " ".repeat(3000) + "b", sep = "|--" + " ".repeat(8000) + "x", brk = "[".repeat(8000);
        final Object[] got = new Object[4];
        Thread t = new Thread(new Runnable() {
            public void run() {
                got[0] = Md.parse(head);
                got[1] = Md.parse(sep);
                got[2] = Md.parse(brk);
                got[3] = Md.inline(brk + "](x)" + brk);
            }
        });
        t.setDaemon(true);   // 固まった時も試験は終われる
        t.start();
        try {
            t.join(1000);
        } catch (InterruptedException e) {
            throw new AssertionError(e);
        }
        ok(!t.isAlive(), "Md の見出し・表の区切り・リンクが 1 秒以内");
        @SuppressWarnings("unchecked") List<Md.Block> h = (List<Md.Block>) got[0];
        ok(h.size() == 1 && h.get(0).type == Md.H && h.get(0).text.equals("a" + " ".repeat(3000) + "b"), "空白の多い見出し");
        @SuppressWarnings("unchecked") List<Md.Block> s = (List<Md.Block>) got[1];
        ok(s.size() == 1 && s.get(0).type == Md.P && s.get(0).text.equals("--" + " ".repeat(8000) + "x"), "区切りでない表の 1 行は段落");
        @SuppressWarnings("unchecked") List<Md.Block> b = (List<Md.Block>) got[2];
        ok(b.size() == 1 && b.get(0).type == Md.P && b.get(0).text.equals(brk), "閉じない [ だけの段落");
        eq("[[" + "[".repeat(15999) + "]]", got[3].toString(), "[ の後ろに 1 つだけリンク＝最初の [ から ] までが字");
    }

    /** 式を直した後も読みは前の式と同じ（見出しの後ろの # と空白・表の区切り・リンク）。 */
    static void mdSame() {
        // 見出しの後ろの # と空白の削り方（前の式と同じ）
        String[][] hs = {{"## 見出し ##", "2", "見出し"}, {"# a#", "1", "a"}, {"# a # b", "1", "a # b"}, {"# C#  ###", "1", "C#"},
                {"#  ##", "1", ""}, {"#\tタブ", "1", "タブ"}, {"###### 六 #", "6", "六"}, {"# a ## \t#", "1", "a ##"}};
        for (String[] x : hs) {
            List<Md.Block> l = Md.parse(x[0]);
            ok(l.size() == 1 && l.get(0).type == Md.H && l.get(0).level == Integer.parseInt(x[1]) && l.get(0).text.equals(x[2]),
                    "見出し " + x[0] + " → " + (l.isEmpty() ? "" : l.get(0)));
        }
        ok(Md.parse("####### 七").get(0).type == Md.P && Md.parse("#見出しでない").get(0).type == Md.P, "7 つの # と空白の無い # は段落");
        // 表の区切りの行（前の式と同じ）
        List<Md.Block> tb = Md.parse("| a | b |\n| :-- | --: |\n| 1 | 2 |\n|---|---|x\n");
        eq(2, tb.size(), "区切りは読み飛ばす・形の違う区切りは行");
        eq("6:0:|a=1|b=2", tb.get(0).toString(), "表の行");
        eq("ここ と 字", Md.plain("[ここ](https://x.example) と ![字](a.png)"), "リンクと絵は字だけ");
        eq("[a [b](x y)", Md.plain("[a [b](x y)"), "住所に空白＝リンクでない");
        eq("a [b", Md.plain("[a [b](x)"), "最初の [ から次の ] まで");
        eq("!x", Md.plain("!![x]()"), "! が 2 つ");
        // mdFast と同じ形の短い物（前の式でも速い＝同じ答えかを前の式で確かめられる）
        eq("1:1:a" + " ".repeat(20) + "b", Md.parse("# a" + " ".repeat(20) + "b").get(0).toString(), "空白の多い見出し（短い）");
        eq("0:0:--" + " ".repeat(20) + "x", Md.parse("|--" + " ".repeat(20) + "x").get(0).toString(), "区切りでない表の 1 行（短い）");
        eq("[[" + "[".repeat(99) + "]]", Md.inline("[".repeat(50) + "](x)" + "[".repeat(50)).toString(), "[ の後ろに 1 つだけリンク（短い）");
    }

    /** 読んだ読むだけのカード（Seen）: 1.5 秒より長く本文を出したカードだけ・‹ › で通り過ぎたカードは入れない・書きかけのカードは残す・一覧の間は数えない。 */
    static void seen() {
        Seen s = new Seen();
        s.showing(5, 0);
        eq("[5]", s.take(Seen.MIN_MS, -1).toString(), "1.5 秒出して閉じた＝読んだ");
        eq("[]", s.take(10_000, -1).toString(), "取ったら忘れる");
        s.showing(5, 0);
        s.showing(6, 300);                     // ‹ › で通り過ぎた
        s.showing(7, 2000);                    // 6 を 1.7 秒
        s.showing(-1, 2500);                   // 一覧を出した（7 は 0.5 秒）
        s.showing(8, 2600);
        eq("[6, 8]", s.take(9000, -1).toString(), "通り過ぎた 5・短い 7 は入れない");
        s.showing(5, 0);
        s.showing(5, 1000);                    // 毎秒呼んでも同じカードは数え直さない
        eq("[5]", s.take(1600, -1).toString(), "同じ札は最初から数える");
        s.showing(5, 0);
        s.showing(6, 2000);
        eq("[5]", s.take(5000, 6).toString(), "書きかけの札（6）は済みにしない");
        s.showing(9, 0);
        s.forget();
        eq("[]", s.take(5000, -1).toString(), "PC を替えた＝忘れる");
        s.showing(-1, 0);
        eq("[]", s.take(5000, -1).toString(), "何も出していない");
        // 返事の要るカードは数えない（画面は needsAnswer のカードを -1 で渡す）＝読むだけの見分けは Reply.needsAnswer
        Reply ask = Reply.parse(line(3, "wrap_up", 'b', "名前", "", "進めますか", "本文", "はい", "いいえ"));
        Reply q = Reply.parse(line(4, "reply", 'b', "❓ 判断待ち", "", "", "本文"));
        Reply read = Reply.parse(line(5, "reply", 'g', "名前", "要約", "", "本文"));
        ok(ask.needsAnswer() && q.needsAnswer() && !read.needsAnswer(), "釦あり・❓ は返事が要る・本文だけは読むだけ");
        done(read);
    }

    /** 返事のパネルの書きかけを残すか（PC を 1 回替えた後に離れて戻る＝担当が作り直されて数が 0 に戻っても、同じ PC なら残す）。 */
    static void keepDraft() {
        ok(Reply.keepDraft("bravo", "bravo", false, 1, 0), "同じ PC・係が作り直された（数が 1→0）＝残す");
        ok(Reply.keepDraft("main", "main", false, 3, 0), "1台目でも同じ");
        ok(!Reply.keepDraft("bravo", "home", false, 1, 0), "係が作り直されて PC が替わった＝捨てる");
        ok(!Reply.keepDraft("bravo", "home", true, 1, 2), "同じ係で PC を替えた＝捨てる");
        ok(!Reply.keepDraft("bravo", "home", true, 1, 1), "数が同じでも PC の id が違えば捨てる");
        ok(!Reply.keepDraft("main", "main", true, 1, 2), "同じ係の中で数が進んだ（1台目の中身が替わった）＝捨てる");
        ok(Reply.keepDraft("main", "main", true, 2, 2), "何も替わっていない＝残す");
        ok(Reply.keepDraft(null, "home", false, 0, 5), "まだ見ていない＝残す");
        // 1台目の中身が替わった（id は main のまま）＝1台目は証明書の値も入れて比べる
        String a = Reply.draftPc(PcStore.MAIN, "aa11"), b = Reply.draftPc(PcStore.MAIN, "bb22");
        ok(!a.equals(b), "1台目の証明書が替われば別の PC");
        ok(a.equals(Reply.draftPc(PcStore.MAIN, "aa11")), "同じ証明書なら同じ");
        eq("bravo", Reply.draftPc("bravo", "aa11"), "2台目からは id のまま");
        ok(!Reply.keepDraft(a, b, false, 0, 0), "手順 A: ⚙ で 1台目を替えて傾けた（控えは前の 1台目）＝捨てる");
        ok(!Reply.keepDraft(a, b, false, 3, 0), "手順 B: 係が止まって作り直された＋1台目が替わった＝捨てる");
        // 控え（Bundle）から戻す時: 相手の PC の控えが無ければ捨てる・同じ担当なら数も比べる
        ok(!Reply.keepSaved(null, a, false, 0, 0), "控えに相手の PC が無い＝捨てる");
        ok(Reply.keepSaved(a, a, false, 4, 0), "同じ PC・係が作り直された＝残す");
        ok(!Reply.keepSaved(a, a, true, 1, 2), "同じ係で数が進んだ＝捨てる");
        ok(Reply.keepSaved(a, a, true, 2, 2), "同じ係・同じ数＝残す");
        ok(!Reply.keepSaved(a, b, true, 2, 2), "1台目が替わった＝捨てる");
        // USB の pair で 1台目の証明書が替わった＝担当がパネルの様子を捨てる
        ok(Reply.pinChanged("aa11", "bb22"), "証明書が替わった");
        ok(!Reply.pinChanged("aa11", "aa11"), "同じ証明書");
        ok(Reply.pinChanged(null, "aa11") && Reply.pinChanged("aa11", null), "無い⇔ある");
        ok(!Reply.pinChanged(null, null), "どちらも無い");
    }

    static java.util.Map<Long, Integer> ord(Object... kv) {
        java.util.Map<Long, Integer> m = new java.util.HashMap<>();
        for (int i = 0; i < kv.length; i += 2) m.put(((Number) kv[i]).longValue(), (Integer) kv[i + 1]);
        return m;
    }

    static String due(io.github.kobaaiapps.waai.core.Done d, java.util.Map<Long, Integer> o, long now) {
        StringBuilder b = new StringBuilder();
        for (long[] x : d.due(o, now)) b.append(x[0]).append(':').append(x[1]).append(' ');
        return b.toString().trim();
    }

    /** 済みの表（Done）: 中身が替わった同じ番号は出し直す・届くまで言い直す・届いたら忘れる・回数で止める。 */
    static void done(Reply read) {
        io.github.kobaaiapps.waai.core.Done d = new io.github.kobaaiapps.waai.core.Done();
        int s = read.sig();
        d.mark(5, s, true, true);
        ok(d.hidden(5, s), "済み＝隠す");
        Reply rewritten = Reply.parse(line(5, "reply", 'g', "❓ 名前", "要約", "", "本文"));
        ok(!d.hidden(5, rewritten.sig()), "同じ番号で書き直された（❓ になった）＝出す（R1）");
        ok(read.sig() == Reply.parse(line(5, "reply", 'g', "名前", "要約", "", "本文")).sig(), "同じ中身は同じ印");
        eq("5:1", due(d, ord(5, s), 0), "並びにまだある＝言う");
        eq("", due(d, ord(5, s), 1000), "RETRY_MS の内は言い直さない");
        eq("5:1", due(d, ord(5, s), 2000), "届かない＝言い直す（R4）");
        eq("", due(d, ord(), 4000), "並びから消えた＝届いた＝忘れる");
        eq("", due(d, ord(5, s), 8000), "忘れた後は言わない");
        // 戻す: 並びに戻るまで言い直す（R2）
        d.mark(5, s, false, true);
        ok(!d.hidden(5, s), "戻した＝出す");
        eq("5:0", due(d, ord(), 0), "戻す");
        eq("5:0", due(d, ord(), 2000), "並びに戻らない＝言い直す（R2）");
        eq("", due(d, ord(5, s), 4000), "並びに戻った＝届いた");
        // 新1: 済みを言った直後（手元の並びにまだある）に戻す＝戻すを一度は言う
        d.mark(9, s, true, true);
        eq("9:1", due(d, ord(9, s), 0), "済みを言う");
        d.mark(9, s, false, true);
        eq("9:0", due(d, ord(9, s), 100), "並びにまだあっても戻すを一度は言う");
        eq("", due(d, ord(9, s), 2200), "言った後に並びにある＝届いた");
        ok(Reply.parse(line(5, "reply", 'g', "名前", "要約", "", "本文".repeat(800))).sig()
                == Reply.parse(line(5, "reply", 'g', "名前", "要約", "", "本文".repeat(750))).sig(), "本文は頭の 1000 字（Bluetooth で切られても同じ・新3）");
        // 中身が替わった＝済みを言い直さない（サーバーに新しい中身を済みにさせない）
        d.mark(6, s, true, true);
        eq("", due(d, ord(6, rewritten.sig()), 0), "中身が替わった＝言わない");
        // 断られ続ける＝TRIES 回で止める
        d.mark(7, s, true, true);
        int n = 0;
        for (int i = 0; i < 20; i++) n += due(d, ord(7, s), i * 2000L).isEmpty() ? 0 : 1;
        eq(io.github.kobaaiapps.waai.core.Done.TRIES, n, "TRIES 回で止める");
        // 言わない（送れたカード＝サーバーが自分で外す）
        d.mark(8, s, true, false);
        eq("", due(d, ord(8, s), 0), "tell 偽＝言わない");
        ok(d.hidden(8, s), "でも隠す");
        d.clear();
        ok(!d.hidden(8, s), "PC を替えた＝忘れる");
    }
}
