import java.util.ArrayList;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Handoff;
import io.github.kobaaiapps.waai.core.Reply;

/**
 * 「引き継いで新しい会話」の最初の値と引き継ぎ書（core/Handoff）の試験。PC 版 pc-client の new_session_handoffs・handoff_text と同じ決め。
 * 同じ AI＝今のモデル・強さ・権限・作業フォルダ／別の AI＝既定／表に無い値は使える物へ（権限は広い方へ寄せない）／引き継ぎ書は 1000 字（UTF-16）以内。javac と java だけ。
 */
public class HandoffTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static Conv.CliOpts opts(String json) {
        String b64 = Base64.getUrlEncoder().withoutPadding().encodeToString(json.getBytes(java.nio.charset.StandardCharsets.UTF_8));
        Conv.CliOpts o = Conv.cliOpts("cli opts ccli " + b64);
        ok(o != null, "表が読める");
        return o;
    }

    static String b64(String s) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(java.nio.charset.StandardCharsets.UTF_8));
    }

    static Conv.Block blk(int seq, char kind, String text) {
        Conv.Block b = Conv.block("cb 1 " + seq + " " + kind + " " + (1000 * seq) + " " + b64(text));
        ok(b != null, "塊が読める");
        return b;
    }

    public static void main(String[] a) {
        Conv.CliOpts o = opts("{\"models\":["
                + "{\"id\":\"opus\",\"name\":\"Opus\",\"efforts\":[\"low\",\"medium\",\"high\"],\"def_effort\":\"medium\"},"
                + "{\"id\":\"haiku\",\"name\":\"Haiku\",\"efforts\":[],\"def_effort\":null}"
                + "],\"def_model\":\"opus\",\"perms\":[\"ask\",\"plan\"]}");
        // 同じ AI: 今の値がそのまま
        Handoff.Draft d = Handoff.initial(true, o, "opus", "high", "plan", "C:/work/a");
        eq("opus", d.model, "今のモデル");
        eq("high", d.effort, "今の強さ");
        eq("plan", d.perm, "今の権限");
        eq("C:/work/a", d.folder, "今の作業フォルダ");
        // サーバーの今の値（claude-opus-5-5）は表の id へ寄せる
        d = Handoff.initial(true, o, "claude-opus-5-5", "low", "ask", null);
        eq("opus", d.model, "claude-opus-… は表の opus へ");
        eq("low", d.effort, "強さはそのまま");
        eq("", d.folder, "作業フォルダが無ければ空");
        // 強さが表に無ければそのモデルの既定の強さ
        d = Handoff.initial(true, o, "opus", "max", "ask", "~");
        eq("medium", d.effort, "表に無い強さは既定の強さ");
        eq("", d.folder, "ホーム（~）は空");
        // 強さの無いモデル
        d = Handoff.initial(true, o, "haiku", "high", "ask", "");
        eq("haiku", d.model, "haiku");
        eq(null, d.effort, "強さの無いモデルは強さ無し");
        // 今のモデルが表に無い・分からない＝既定
        d = Handoff.initial(true, o, "gpt-9", "high", "ask", "");
        eq("opus", d.model, "表に無いモデルは既定");
        eq("medium", d.effort, "既定の強さ");
        d = Handoff.initial(true, o, null, null, null, null);
        eq("opus", d.model, "今の値が無ければ既定");
        eq("ask", d.perm, "権限が分からなければ毎回聞く");
        // 権限: 表に無い物は毎回聞く（広い方へ寄せない）
        d = Handoff.initial(true, o, "opus", "high", "auto", "");
        eq("ask", d.perm, "表に auto が無ければ毎回聞く");
        // 表がまだ無い
        d = Handoff.initial(true, null, "opus", "high", "plan", "C:/work/a");
        eq(null, d.model, "表が無ければ既定（null）");
        eq(null, d.effort, "表が無ければ強さも既定");
        eq("ask", d.perm, "表が無ければ毎回聞く");
        eq("C:/work/a", d.folder, "作業フォルダは表に依らない");
        // 別の AI: 全部既定
        d = Handoff.initial(false, o, "haiku", "high", "plan", "C:/work/a");
        eq("opus", d.model, "別の AI は既定のモデル");
        eq("medium", d.effort, "別の AI は既定の強さ");
        eq("ask", d.perm, "別の AI は毎回聞く");
        eq("", d.folder, "別の AI はフォルダ無し");

        // ---- 引き継ぎ書
        List<Conv.Block> src = new ArrayList<>();
        src.add(blk(1, 'u', "やって"));
        src.add(blk(2, 'a', "済み"));
        String t = Handoff.text("題", src, "");
        eq("（「題」から引き継ぎ）\n元の会話の最後の依頼: やって\nAI の最後の文: 済み", t, "短い時はそのまま");
        // 最後の発言・最後の AI の文を使う（道具の行は飛ばす）
        src.add(blk(3, 'u', "もう一つ\n改行あり"));
        src.add(blk(4, 't', "Bash\tls"));
        t = Handoff.text("題", src, "");
        ok(t.contains("元の会話の最後の依頼: もう一つ 改行あり") && t.contains("AI の最後の文: 済み") && !t.contains("Bash"), "最後の依頼は最後の u・改行は空白に");
        // 一言を付ける
        t = Handoff.text("題", src, "続きを頼む");
        eq("（「題」から引き継ぎ）\n続きを頼む", t.substring(0, t.indexOf("\n元の会話")), "一言は頭に");
        // 長い時は 1000 字（UTF-16）に収まる・頭は残る
        StringBuilder big = new StringBuilder();
        for (int i = 0; i < 900; i++) big.append('あ');
        List<Conv.Block> longSrc = new ArrayList<>();
        longSrc.add(blk(1, 'u', big.toString()));
        longSrc.add(blk(2, 'a', big.toString()));
        StringBuilder tt = new StringBuilder();
        for (int i = 0; i < 100; i++) tt.append('題');
        StringBuilder nn = new StringBuilder();
        for (int i = 0; i < 500; i++) nn.append('ね');
        t = Handoff.text(tt.toString(), longSrc, nn.toString());
        ok(t.length() <= Reply.MAX_TEXT, "1000 字以内: " + t.length());
        ok(t.startsWith("（「題"), "頭は引き継ぎの印");
        ok(!Reply.unsafe(t), "送れる字（頭が / @ ! でない）");
        // 絵文字（サロゲートペア）を真ん中で切らない
        StringBuilder em = new StringBuilder();
        for (int i = 0; i < 700; i++) em.append("😀");
        longSrc.clear();
        longSrc.add(blk(1, 'u', em.toString()));
        t = Handoff.text("題", longSrc, "");
        ok(t.length() <= Reply.MAX_TEXT, "絵文字でも 1000 字以内: " + t.length());
        for (int i = 0; i < t.length(); i++) if (Character.isHighSurrogate(t.charAt(i))) ok(i + 1 < t.length() && Character.isLowSurrogate(t.charAt(i + 1)), "サロゲートを割らない");
        // 会話が空
        eq("（「題」から引き継ぎ）", Handoff.text("題", null, ""), "塊が無ければ頭だけ");
        eq("（「題」から引き継ぎ）", Handoff.text("題", new ArrayList<Conv.Block>(), null), "空でも頭だけ");
        System.out.println("HandoffTest ok（" + n + "）");
    }
}
