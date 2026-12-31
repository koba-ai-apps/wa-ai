import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.AskGuard;
import io.github.kobaaiapps.waai.core.PermGate;
import io.github.kobaaiapps.waai.core.AskLayout;
import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Squeeze;
import io.github.kobaaiapps.waai.core.StatusLine;
import io.github.kobaaiapps.waai.core.ToolKind;

/**
 * 許可・質問のカードの誤タップの守り（AskGuard）・カードの大きさ（AskLayout）・低いパネルの詰め方（Squeeze）・道具の行の種類と印（ToolKind）・
 * 使用量の字の長さの選び方（StatusLine.usageTier）の試験（javac と java だけ）。守りは「事象の列」（出る・打つ・押す・描き直す・替わる）で。
 */
public class AskTest {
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

    static Conv.Block blk(long seq, char k, String t) {
        return Conv.block("cb 1 " + seq + " " + k + " 1 " + b64(t));
    }

    public static void main(String[] a) {
        guardBasics();
        guardKeys();
        guardCards();
        guardTap();
        guardLog();
        layout();
        squeeze();
        idleSmall();
        kinds();
        changed();
        running();
        usageTier();
        gateLines();
        gateStays();
        gateMark();
        gateFull();
        gatePress();
        gateValues();
        gateRules();
        System.out.println("AskTest ok（" + n + "）");
    }

    static final long A = AskGuard.ARM_MS;

    static void guardBasics() {
        ok(A >= 400 && A <= 600, "守りの間は 0.4〜0.6 秒（" + A + "ms）");
        AskGuard g = new AskGuard();
        ok(!g.armed(0), "カードが出ていない間は押せない");
        eq(0L, g.remaining(0), "出ていない間の残りは 0");
        ok(!g.tap(1000), "出ていない間の押しは効かない");
        g.shown("c1", 1000);
        ok(!g.armed(1000), "出た瞬間は押せない");
        ok(!g.armed(1000 + A - 1), "出てから 499ms はまだ");
        ok(!g.tap(1000 + A - 1), "出てから 499ms の押しは効かない");
        eq(1L, g.remaining(1000 + A - 1), "残り 1ms");
        ok(g.armed(1000 + A), "出てから 500ms で押せる（境界）");
        eq(0L, g.remaining(1000 + A), "押せる時の残りは 0");
        ok(g.tap(1000 + A), "押せる");
    }

    static void guardKeys() {
        AskGuard g = new AskGuard();
        g.shown("c1", 0);
        ok(g.armed(2000), "出てから十分たてば押せる（キー入力なし）");
        g.key(2100);   // 打っている途中
        ok(!g.armed(2100), "キーを打った瞬間は押せない（出てから十分たっていても）");
        ok(!g.tap(2100 + A - 1), "直前のキー入力から 499ms は効かない");
        eq(1L, g.remaining(2100 + A - 1), "キーからの残り");
        ok(g.armed(2100 + A), "直前のキー入力から 500ms で押せる");
        g.key(2700);
        g.key(2900);   // 打ち続ける＝最後のキーから数える
        ok(!g.armed(2900 + A - 1), "最後のキーから数える（途中のキーでなく）");
        ok(g.armed(2900 + A), "最後のキーから 500ms で押せる");
        // キーが先で、カードが後に出た場合: 出てから数える
        AskGuard h = new AskGuard();
        h.key(100);
        h.shown("c9", 5000);
        ok(!h.armed(5000 + A - 1), "カードが出てから数える（キーは古い）");
        ok(h.armed(5000 + A), "出てから 500ms・キーは 4.9 秒前＝押せる");
        // 両方が要る: 出てから十分でもキーが近い・キーから十分でも出て間もない
        AskGuard k = new AskGuard();
        k.key(1000);
        k.shown("c2", 1200);
        ok(!k.armed(1200 + A - 1), "出てから 499ms（キーからは 699ms）＝出てからが足りない");
        AskGuard m = new AskGuard();
        m.shown("c3", 0);
        m.key(900);
        ok(!m.armed(900 + A - 1), "出てから 1.4 秒でも、キーから 499ms なら押せない");
        eq(1L, m.remaining(900 + A - 1), "残りは長い方");
        m.key(300000);
        ok(!m.armed(300000 + 1), "ずっと後のキーでも効く");
    }

    static void guardCards() {
        AskGuard g = new AskGuard();
        g.shown("c1", 0);
        g.shown("c1", 300);   // 描き直し（同じ鍵）は数え直さない
        g.shown("c1", 450);
        ok(g.armed(A), "同じ鍵の描き直しでは数え直さない");
        g.shown("c2", 10000);   // 別のカードが出た
        ok(!g.armed(10000 + A - 1), "別のカードが出たら出た時から数え直す");
        ok(g.armed(10000 + A), "新しいカードも 500ms で押せる");
        g.shown(null, 20000);   // 消えた
        ok(!g.armed(20000), "消えたら押せない");
        ok(!g.tap(20000 + 10 * A), "消えた後の押しは効かない");
        g.shown("c2", 30000);   // 同じ鍵でも、消えてから出直したら数え直す
        ok(!g.armed(30000 + A - 1), "消えて出直したら出た時から数え直す");
        ok(g.armed(30000 + A), "出直しも 500ms で押せる");
    }

    static void guardLog() {
        AskGuard g = new AskGuard();
        eq(-1L, g.shownFor(100), "出ていなければ -1");
        eq(-1L, g.keyAgo(100), "打っていなければ -1");
        g.shown("c1", 1000);
        g.key(1200);
        eq(300L, g.shownFor(1300), "出てからの経過");
        eq(100L, g.keyAgo(1300), "キーからの経過");
        g.shown(null, 2000);
        eq(-1L, g.shownFor(2100), "消えたら -1");
    }

    static void guardTap() {
        AskGuard g = new AskGuard();
        g.shown("c1", 0);
        ok(!g.tap(100), "早い押しは効かない");
        ok(g.tap(A), "押せる時の押しは効く");
        ok(!g.tap(A + 10), "受け付けた直後の二度押しは効かない");
        ok(!g.tap(A + A - 1), "受け付けてから 499ms は次を受けない");
        eq(1L, g.remaining(A + A - 1), "受け付けた後の残り");
        ok(g.tap(A + A), "受け付けてから 500ms で次を受ける");
        // 受け付けた後に別のカードが出たら、そのカードの出てからを数える
        g.shown("c2", 5000);
        ok(!g.tap(5000 + A - 1), "別のカードは出てから");
        ok(g.tap(5000 + A), "別のカードは 500ms で押せる");
    }

    static void layout() {
        // 本文の最大＝パネルの 4 割（部屋が十分ある時）
        eq(40, AskLayout.BODY_PCT, "4 割");
        eq(240, AskLayout.bodyMaxDp(600, 200), "板 600dp・他 200dp: 4 割の 240dp");
        eq(160, AskLayout.bodyMaxDp(600, 392), "部屋が足りない時は部屋まで（600-392-48）");
        eq(0, AskLayout.bodyMaxDp(300, 390), "部屋が無ければ 0（負にならない）");
        eq(0, AskLayout.bodyMaxDp(0, 0), "板の高さが 0 なら 0");
        ok(AskLayout.fits(AskLayout.MIN_BODY_DP), "ちょうど MIN_BODY_DP は収まる");
        ok(!AskLayout.fits(AskLayout.MIN_BODY_DP - 1), "それより小さければ収まらない");
        ok(!AskLayout.folded(200, false), "取れていれば畳まない");
        ok(AskLayout.folded(10, false), "取れなければ帯に畳む");
        ok(!AskLayout.folded(10, true), "使う人が開けば（取れなくても）開いたまま");
        ok(!AskLayout.folded(200, true), "開いて取れていれば開いたまま");
        // 縦 360×640dp・字 150%（頭 48・入力欄 150・状態 26・ステータス 40・題とボタンの行 110・余白 20）
        int other = 48 + 150 + 26 + 40 + 110 + 20;   // 394
        int board = 640 - 24 - 24;   // 状態バーとナビの分を引いたパネル 592
        int body = AskLayout.bodyMaxDp(board, other);
        ok(AskLayout.fits(body), "縦 640dp・字 150% でキーボードが無ければ本文が取れる（" + body + "dp）");
        ok(body <= board * 40 / 100, "本文は板の 4 割まで");
        // キーボードが出たパネル（約 300dp）は、字 150% では畳む
        ok(AskLayout.folded(AskLayout.bodyMaxDp(300, other), false), "キーボードが出た 300dp の板では帯に畳む");
        // 本文＋他＋流れの最低は、パネルに収まる（ボタンの行が切れない）
        for (int b = 200; b <= 900; b += 25) {
            int bm = AskLayout.bodyMaxDp(b, other);
            if (bm > 0) ok(bm + other + AskLayout.KEEP_FLOW_DP <= b, "板 " + b + "dp: 本文 " + bm + " ＋他 ＋流れの最低が板に収まる");
        }
        permBody();
    }

    /** 中身が見えないまま許可を押せない（全部見えるか、3 行以上と「ほか N 行」）。 */
    static void permBody() {
        eq(AskLayout.BODY_FULL, AskLayout.permBody(1, 1, 0), "1 行が全部見えれば許可を置く");
        eq(AskLayout.BODY_FULL, AskLayout.permBody(5, 5, 4), "全部見える");
        eq(AskLayout.BODY_MORE, AskLayout.permBody(5, 4, 3), "3 行と印が出れば許可を置く");
        eq(AskLayout.BODY_OPEN, AskLayout.permBody(5, 3, 2), "印を出すと 3 行取れなければ置かない");
        eq(AskLayout.BODY_OPEN, AskLayout.permBody(2, 1, 0), "2 行の 2 行目が隠れるなら置かない");
        eq(AskLayout.BODY_OPEN, AskLayout.permBody(40, 0, 0), "中身が見えない");
        for (int total = 1; total <= 30; total++) {
            for (int fit = 0; fit <= 30; fit++) {
                int mark = Math.max(0, fit - 1), st = AskLayout.permBody(total, fit, mark);
                ok(st != AskLayout.BODY_FULL || total <= fit, "全部と言うのは全部見える時だけ");
                ok(st != AskLayout.BODY_MORE || mark >= 3 && total > fit, "一部は 3 行以上");
                ok(st != AskLayout.BODY_OPEN || mark < 3 && total > fit, "置かないのは足りない時だけ");
            }
        }
        ok(AskLayout.allows("y") && AskLayout.allows("allow_once") && AskLayout.allows("allow_always"), "許可する選び肢");
        ok(!AskLayout.allows("n") && !AskLayout.allows("reject_once") && !AskLayout.allows("reject_always") && !AskLayout.allows(null), "断る選び肢");
        eq("Bash", AskLayout.toolName("Bash", 24), "短い名前はそのまま");
        String s = AskLayout.toolName("mcp__claude-in-chrome__javascript_tool", 24);
        eq(24, s.length(), "長い名前は 24 字");
        ok(s.startsWith("mcp__") && s.endsWith("javascript_tool") && s.contains("…"), "後ろを残して中を省く: " + s);
    }

    static void squeeze() {
        ok(!Squeeze.compact(0), "高さ 0（まだ測っていない）は詰めない");
        ok(!Squeeze.compact(Squeeze.COMPACT_BELOW_DP), "ちょうどは詰めない");
        ok(Squeeze.compact(Squeeze.COMPACT_BELOW_DP - 1), "それより低ければ詰める");
        ok(Squeeze.compact(105), "横 812×375 でキーボードが出た板（約 105dp）は詰める");
        ok(!Squeeze.compact(540), "縦 411 でキーボードが出た板（約 540dp）は詰めない");
        // 頭: パネル 105dp・入力欄 56dp（詰めた 1 行）では頭を畳む／パネル 330dp なら残す
        ok(Squeeze.headerHidden(105, 48, 56 + 8), "板 105dp・入力欄 1 行＝頭を畳む（入力欄を見せる）");
        ok(!Squeeze.headerHidden(330, 48, 56 + 8 + 40), "板 330dp なら頭を残す");
        ok(!Squeeze.headerHidden(0, 48, 56), "高さ 0 は畳まない");
        // 境界: パネル = 頭 + 流れの最低 + 他 ちょうどは残す・1 足りなければ畳む
        int rest = 100;
        ok(!Squeeze.headerHidden(48 + Squeeze.MIN_FLOW_DP + rest, 48, rest), "ちょうど足りる＝残す");
        ok(Squeeze.headerHidden(48 + Squeeze.MIN_FLOW_DP + rest - 1, 48, rest), "1dp 足りない＝畳む");
        // 行ったり来たりしない: 頭が出ていても畳んでいても rest は同じ＝同じパネルの高さなら同じ答え
        for (int b = 80; b <= 500; b += 10) eq(Squeeze.headerHidden(b, 48, rest), Squeeze.headerHidden(b, 48, rest), "板 " + b + " は同じ答え");
        // パネルが高くなるほど畳まれにくい（単調）
        boolean prev = true;
        for (int b = 60; b <= 600; b++) {
            boolean h = Squeeze.headerHidden(b, 48, 90);
            ok(!(h && !prev), "板 " + b + "dp: 高くなって畳み直さない");
            prev = h;
        }
    }

    /** 入力欄が休んでいる間の詰め方（縦も横も・focus 無し・字が空・付けたファイル無し・モデルのパネルを開いていない）。低いパネルの詰め方が優先。 */
    static void idleSmall() {
        ok(Squeeze.idleSmall(false, true, false, false), "focus 無し・空・ファイル無し・板を開いていない＝休んでいる（縦も横も同じ決め）");
        ok(!Squeeze.idleSmall(true, true, false, false), "focus が入れば広げる");
        ok(!Squeeze.idleSmall(false, false, false, false), "字があれば広げる（キーボードを閉じても 2 段のまま）");
        ok(!Squeeze.idleSmall(false, true, true, false), "付けたファイルがあれば広げる");
        ok(!Squeeze.idleSmall(false, true, false, true), "モデルの板を開いている間は縮めない");
        ok(!Squeeze.idleSmall(true, false, true, true), "どれも当てはまれば広い");
        // focus が外れて空ならまた詰める
        ok(Squeeze.idleSmall(false, true, false, false) && !Squeeze.idleSmall(true, true, false, false) && Squeeze.idleSmall(false, true, false, false), "詰める→広げる→また詰める");
        // 1 行の形: 休んでいる間・低いパネルのどちらでも
        ok(Squeeze.oneLine(375, true), "背の高い板でも休んでいれば 1 行");
        ok(!Squeeze.oneLine(375, false), "背の高い板で休んでいなければ 2 段");
        ok(Squeeze.oneLine(105, false), "低い板（キーボードが出た横画面）は休んでいなくても 1 行（今まで通り）");
        ok(Squeeze.oneLine(105, true), "低い板で休んでいても 1 行");
        ok(!Squeeze.oneLine(0, false), "高さ 0（まだ測っていない）は広いまま");
        // 低いパネルの詰め方（compact＝考え中の行・ステータスバーも畳む）は休んでいる事と無関係
        ok(!Squeeze.compact(375), "休んでいるだけでは板を低い板とは見ない");
        // 📎 🎤 「/」は休んでいる間の 1 行にも残す（畳むのは低いパネルだけ）
        ok(Squeeze.toolsShown(Squeeze.compact(375)), "休んでいる間の 1 行（背の高い板）でも 📎 🎤 / は残す");
        ok(Squeeze.oneLine(375, true) && Squeeze.toolsShown(Squeeze.compact(375)), "1 行の形でも道具の釦を残す");
        ok(!Squeeze.toolsShown(Squeeze.compact(105)), "低い板（キーボードが出た横画面）は今まで通り畳む");
        ok(Squeeze.oneLine(105, true) && !Squeeze.toolsShown(Squeeze.compact(105)), "低い板で休んでいても畳む（今まで通り）");
        ok(Squeeze.toolsShown(Squeeze.compact(0)), "高さ 0（まだ測っていない）は残す");
        ok(Squeeze.fieldFits(1000, 700, 300) && !Squeeze.fieldFits(1000, 701, 300), "1 行の形は字の欄に案内が入る時だけ");
        ok(Squeeze.fieldFits(0, 700, 300), "まだ測っていない間は 1 行のまま");
        // モデルのカード: 広がった時の下の段だけ・1 行の形（休んでいる間・低いパネル）では出さない
        ok(!Squeeze.modelBarShown(Squeeze.oneLine(375, true)), "休んでいる間（1 行）はモデルの札を出さない");
        ok(Squeeze.modelBarShown(Squeeze.oneLine(375, false)), "広がった 2 段の下の段にモデルの札を出す");
        ok(!Squeeze.modelBarShown(Squeeze.oneLine(105, false)), "低い板の 1 行にも出さない");
        // モデルのパネルを開いている間は縮めない＝1 行にならずカードも残る
        ok(Squeeze.modelBarShown(Squeeze.oneLine(375, Squeeze.idleSmall(false, true, false, true))), "モデルの板を開いている間は札が残る");
        // 道具と送るのかたまり（止めるは出す時だけ場所を取る）
        ok(!Squeeze.stopSlotKept(true) && !Squeeze.stopSlotKept(false), "止めるを出していない間は、1 行も 2 段も場所を取らない（道具と送るの間に空きを作らない）");
        ok(Squeeze.modelFits(254f, 254) && Squeeze.modelFits(100f, 197), "札の字が幅に収まれば長い字のまま");
        ok(!Squeeze.modelFits(254.5f, 254) && !Squeeze.modelFits(254f, 197), "収まらなければ「モデル: 」を略す");
        ok(Squeeze.modelFits(254f, 0), "まだ測っていない間は決めない（今の字のまま）");
        // キーボードを閉じたら（戻るキー等）、字が空・ファイルも無ければ focus を外して縮める
        ok(Squeeze.dropFocus(false, true, true, false, false), "キーボードが閉じて focus が残り・字が空・ファイル無し＝focus を外して縮める");
        ok(!Squeeze.dropFocus(false, true, false, false, false), "字があれば外さない（2 段のまま・下の段にモデルの札と送る）");
        ok(!Squeeze.dropFocus(false, true, true, true, false), "付けたファイルがあれば外さない");
        ok(!Squeeze.dropFocus(false, true, true, false, true), "モデルの板を開いている間は外さない");
        ok(!Squeeze.dropFocus(true, true, true, false, false), "キーボードが出ている間は外さない（打つのを邪魔しない）");
        ok(!Squeeze.dropFocus(false, false, true, false, false), "focus が無ければ何もしない");
        // 外した結果は休んでいる＝縮む／字があれば外さないので広いまま
        ok(Squeeze.idleSmall(false, true, false, false), "外せば 1 行へ戻る");
        ok(!Squeeze.idleSmall(true, false, false, false), "字があって focus が残れば 2 段のまま");
    }

    static void kinds() {
        eq(ToolKind.Kind.READ, ToolKind.of("Read"), "Read");
        eq(ToolKind.Kind.READ, ToolKind.of("Grep"), "Grep");
        eq(ToolKind.Kind.READ, ToolKind.of("Glob"), "Glob");
        eq(ToolKind.Kind.READ, ToolKind.of("WebFetch"), "WebFetch");
        eq(ToolKind.Kind.READ, ToolKind.of("read"), "Codex・Antigravity の read");
        eq(ToolKind.Kind.READ, ToolKind.of("search"), "search");
        eq(ToolKind.Kind.WRITE, ToolKind.of("Edit"), "Edit");
        eq(ToolKind.Kind.WRITE, ToolKind.of("Write"), "Write");
        eq(ToolKind.Kind.WRITE, ToolKind.of("MultiEdit"), "MultiEdit");
        eq(ToolKind.Kind.WRITE, ToolKind.of("NotebookEdit"), "NotebookEdit");
        eq(ToolKind.Kind.WRITE, ToolKind.of("edit"), "Codex の edit（fileChange）");
        eq(ToolKind.Kind.WRITE, ToolKind.of("delete"), "delete");
        eq(ToolKind.Kind.RUN, ToolKind.of("Bash"), "Bash");
        eq(ToolKind.Kind.RUN, ToolKind.of("PowerShell"), "PowerShell");
        eq(ToolKind.Kind.RUN, ToolKind.of("shell"), "Codex・Antigravity の shell");
        eq(ToolKind.Kind.OTHER, ToolKind.of("Task"), "Task");
        eq(ToolKind.Kind.OTHER, ToolKind.of("TodoWrite"), "TodoWrite は書く道具ではない");
        eq(ToolKind.Kind.OTHER, ToolKind.of("think"), "think");
        eq(ToolKind.Kind.OTHER, ToolKind.of("ExitPlanMode"), "ExitPlanMode");
        eq(ToolKind.Kind.OTHER, ToolKind.of("知らない道具"), "知らない名前はその他");
        eq(ToolKind.Kind.OTHER, ToolKind.of(""), "空はその他");
        eq(ToolKind.Kind.OTHER, ToolKind.of(null), "null はその他");
        eq(ToolKind.Kind.READ, ToolKind.of(" Read "), "前後の空白は読まない");
        eq("読む", ToolKind.word(ToolKind.Kind.READ), "読む");
        eq("書く・直す", ToolKind.word(ToolKind.Kind.WRITE), "書く・直す");
        eq("命令を打つ", ToolKind.word(ToolKind.Kind.RUN), "命令を打つ");
        eq("その他", ToolKind.word(ToolKind.Kind.OTHER), "その他");
    }

    static void changed() {
        List<Conv.Block> t = new ArrayList<>();
        eq(0, ToolKind.changedFiles(t), "空は 0");
        eq(0, ToolKind.changedFiles(null), "null は 0");
        t.add(blk(1, 't', "Read\ta.csv"));
        eq(0, ToolKind.changedFiles(t), "読むだけは変更なし");
        t.add(blk(2, 't', "Edit\ta.csv\n-1\n+2"));
        eq(1, ToolKind.changedFiles(t), "Edit 1 件＝変更 1 件");
        t.add(blk(3, 't', "Edit\ta.csv\n-3\n+4"));
        eq(1, ToolKind.changedFiles(t), "同じファイルを 2 回直しても 1 件");
        t.add(blk(4, 't', "Write\tb.csv\n+x"));
        eq(2, ToolKind.changedFiles(t), "別のファイルで 2 件");
        t.add(blk(5, 't', "Bash\tテストを回す"));
        eq(2, ToolKind.changedFiles(t), "命令を打つ道具は数えない（何を触ったか分からない）");
        t.add(blk(6, 't', "edit"));
        eq(2, ToolKind.changedFiles(t), "ファイル名の無い書く道具は数えない（来ていない物は作らない）");
        t.add(blk(7, 'a', "文"));
        eq(2, ToolKind.changedFiles(t), "道具でない塊は数えない");
        eq("この中の変更 2 件", ToolKind.changeText(2), "字（点検 #37: 範囲を字に入れる）");
        eq("この中の変更 1 件", ToolKind.changeText(1), "字 1");
        eq("", ToolKind.changeText(0), "0 件は出さない");
    }

    static void running() {
        List<Conv.Block> b = new ArrayList<>();
        eq(-1L, ToolKind.runningSeq(b, true), "空は無い");
        eq(-1L, ToolKind.runningSeq(null, true), "null は無い");
        b.add(blk(1, 'u', "お願いします"));
        eq(-1L, ToolKind.runningSeq(b, true), "道具が無ければ印は無い");
        b.add(blk(2, 't', "Read\ta"));
        b.add(blk(3, 't', "Bash\tb"));
        eq(3L, ToolKind.runningSeq(b, true), "動いている間の最後の道具");
        eq(-1L, ToolKind.runningSeq(b, false), "動いていなければ印は無い");
        b.add(blk(4, 'a', "終わりました"));
        eq(-1L, ToolKind.runningSeq(b, true), "最後が文なら道具の印は無い");
        b.add(blk(5, 't', "Edit\tc"));
        eq(5L, ToolKind.runningSeq(b, true), "また道具が来たら最後の道具");
        eq("実行中…", ToolKind.RUNNING(), "点検 #36: PC 版と同じ「実行中…」");
        ok(ToolKind.RUNNING_NOTE().contains("推測"), "推測の断りは読み上げだけ");
    }

    /** 行の下端（px）: 英字の行は 20・日本語の行（代わりの書体）は 26。 */
    static int[] rows(int... heights) {
        int[] b = new int[heights.length];
        for (int i = 0, y = 0; i < heights.length; i++) b[i] = y += heights[i];
        return b;
    }

    static int[] ja(int lines) {
        int[] h = new int[lines];
        java.util.Arrays.fill(h, 26);
        return rows(h);
    }

    static void gateLines() {
        eq(2, PermGate.fitLines(rows(20, 26, 26), 71), "高い行は 1px 足りなければ入らない");
        eq(3, PermGate.fitLines(rows(20, 26, 26), 72), "ちょうど");
        // 英字の行の高さ 20 で数えると 200px に 10 行入る勘定でも、日本語の 10 行は 260px
        PermGate.Plan p = PermGate.plan(ja(10), 6, 6, 212, 30);
        eq(AskLayout.BODY_MORE, p.state, "日本語 10 行は全部見えない");
        eq(6, p.shown, "印の分を引いて入る行");
        eq(6 + 6 * 26, p.px, "切る高さは行の下端");
        eq(AskLayout.BODY_FULL, PermGate.plan(ja(10), 6, 6, 272, 30).state, "全部入る");
        eq(AskLayout.BODY_OPEN, PermGate.plan(ja(10), 6, 6, 110, 30).state, "印と 3 行が入らない");
        PermGate g = new PermGate();
        PermGate.Plan full = PermGate.plan(ja(5), 6, 6, 300, 30);
        eq(AskLayout.BODY_FULL, g.decide(full, ja(5), 6, -1, 800), "置く前");
        eq(AskLayout.BODY_FULL, g.decide(full, ja(5), 6, 136, 800), "全部見えている");
        eq(AskLayout.BODY_OPEN, g.decide(full, ja(5), 6, 120, 800), "板に切られて 5 行目が見えない");
        PermGate.Plan more = PermGate.plan(ja(10), 6, 6, 212, 30);
        eq(AskLayout.BODY_OPEN, new PermGate().decide(more, ja(10), 6, more.px - 2, 800), "「ほか N 行」の手前が切れている");
        eq(AskLayout.BODY_MORE, new PermGate().decide(more, ja(10), 6, more.px, 800), "出すはずの行が見えている");
    }

    static void gateStays() {
        PermGate g = new PermGate();
        PermGate.Plan small = PermGate.plan(ja(10), 6, 6, 80, 30), big = PermGate.plan(ja(10), 6, 6, 300, 30);
        g.decide(small, ja(10), 6, small.px, 800);
        eq(true, g.open(), "足りない");
        eq(AskLayout.BODY_OPEN, g.decide(big, ja(10), 6, big.px, 800), "板の高さが同じ間は戻さない（行ったり来たりしない）");
        eq(AskLayout.BODY_FULL, g.decide(big, ja(10), 6, big.px, 1400), "板が替われば決め直す");
        eq(false, g.open(), "戻った");
        g.decide(small, ja(10), 6, small.px, 800);
        g.reset();
        eq(AskLayout.BODY_FULL, g.decide(big, ja(10), 6, big.px, 800), "別の問いは決め直す");
        AskGuard a = new AskGuard();
        a.shown("k", 1000);
        ok(a.armed(1000 + A), "出てから待てば押せる");
        AskGuard q = new AskGuard();   // 文と選択肢が同じ質問が続けて来た（鍵は同じ・番号だけ替わる）
        q.shown("a", 1000);
        q.card(7, 1000);
        q.shown("a", 5000);
        q.card(7, 5000);
        ok(q.armed(5000), "同じ番号の描き直しでは数え直さない");
        q.down(5050);
        q.shown("a", 5100);
        q.card(8, 5100);
        ok(!q.tap(5200), "番号が替わる前に押し始めた指は次の質問に効かない");
        ok(!q.armed(5599) && q.armed(5600), "番号が替われば 0.5 秒を数え直す");
        a.swapped(3000);
        ok(!a.armed(3000 + A - 1), "ボタンが入れ替わった直後は押せない");
        ok(a.armed(3000 + A), "待てば押せる");
    }

    static void gateMark() {
        final int[] sets = {0, 0};
        final String[] text = {""};
        final boolean[] on = {false};
        PermGate.Mark m = new PermGate.Mark() {
            public boolean shown() { return on[0]; }
            public String text() { return text[0]; }
            public void text(String s) { text[0] = s; sets[0]++; }
            public void shown(boolean v) { on[0] = v; sets[1]++; }
        };
        for (int i = 0; i < 5; i++) PermGate.mark(m, null);
        eq(0, sets[0] + sets[1], "隠れた印は触らない（触ると組み直しが走り続ける）");
        for (int i = 0; i < 5; i++) PermGate.mark(m, "ほか 2 行");
        eq(1, sets[0], "同じ字は 1 回だけ入れる");
        eq(1, sets[1], "出すのも 1 回");
        PermGate.mark(m, "ほか 3 行");
        eq(2, sets[0], "変われば入れる");
    }

    /** Android のボタンと同じ: 無効のうちはフォーカスが当たらない。 */
    static final class Fake implements PermGate.Btn {
        boolean on, focused;
        public void enable(boolean v) { on = v; }
        public void focus() { if (on) focused = true; }
    }

    static void gateFull() {
        eq(true, PermGate.fullSeen(ja(10), 6, 6 + 3 * 26), "3 行見える");
        eq(false, PermGate.fullSeen(ja(10), 6, 6 + 3 * 26 - 1), "3 行目が欠ける");
        eq(true, PermGate.fullSeen(ja(2), 6, 6 + 2 * 26), "短ければ全部");
        eq(false, PermGate.fullSeen(ja(2), 6, 6 + 26), "2 行の 2 行目が隠れる");
        eq(false, PermGate.fullSeen(ja(10), 6, -40), "本文の所が無い");
        Fake yes = new Fake(), keep = new Fake(), no = new Fake();
        java.util.List<Fake> allows = java.util.Collections.singletonList(yes), keeps = java.util.Collections.singletonList(keep), denies = java.util.Collections.singletonList(no);
        PermGate.full(allows, keeps, denies, false, true, true, no);
        ok(!yes.on && !keep.on && !no.on && !no.focused, "開いてすぐはどれも押せない");
        PermGate.full(allows, keeps, denies, true, false, true, no);
        ok(!yes.on && !keep.on && no.on, "本文が見えなければ許可は押せない（拒否はできる）");
        ok(no.focused, "焦点は有効にした後＝当たる");
        PermGate.full(allows, keeps, denies, true, true, false, null);
        ok(yes.on && !keep.on, "覚える内容が見えなければ、覚える許可だけ押せない");
        PermGate.full(allows, keeps, denies, true, true, true, null);
        ok(yes.on && keep.on && no.on, "見えていれば全部押せる");
        eq(true, PermGate.cut("echo\n…（以下 1234 字省略・PC で確かめてから許す）"), "受け口が切った（Claude・Codex・ACP）");
        eq(true, PermGate.cut("echo\n（以下 9 字省略）"), "受け口が切った（Orca・覚える内容）");
        eq(true, PermGate.cut("x\n…（以下 1,234 字省略）\n―― 覚える内容 ――\nBash"), "中ほどにあっても拾う");
        eq(false, PermGate.cut("echo 以下の字を省略"), "ふつうの字");
        eq(false, PermGate.cut(null), "中身なし");
    }

    static void gatePress() {
        AskGuard g = new AskGuard();
        g.shown("a", 1000);
        g.down(1000 + A);
        ok(g.tap(1000 + A + 3000), "明けた後に押し始めて長押し＝受ける");
        g.shown("a", 10000);
        g.shown("b", 20000);
        g.down(20000 + A - 1);
        ok(!g.tap(20000 + A + 100), "守りが明ける前に押し始めた押しは、離した時に明けていても受けない");
        g.down(30000);
        g.shown("c", 30100);   // 押している間に問いが替わった
        ok(!g.tap(30100 + A + 100), "押している間に問いが替わったら受けない");
        ok(g.tap(30100 + A + 200), "次の指でない押しは今の問いで受ける");
        g.shown("d", 40000);
        g.down(41000);
        g.cancel();
        g.shown("e", 42000);
        ok(g.tap(43000), "取り消した押しは残らない");
        g.shown("f", 50000);
        g.down(51000);
        g.swapped(51200);
        ok(!g.tap(51300), "押している間にボタンが入れ替わったら受けない");
    }

    static void gateRules() {
        String head = "\n\u2015\u2015 「この会話の間は許可」で覚える内容 \u2015\u2015\n";
        java.util.List<java.util.List<String>> session = java.util.Arrays.asList(java.util.Arrays.asList("allow_once", "reject_once"), java.util.Collections.singletonList("allow_session"));
        java.util.List<java.util.List<String>> once = java.util.Collections.singletonList(java.util.Arrays.asList("n", "y"));
        eq(head.substring(1) + "Bash(git:*)", PermGate.rulesCopy("git status" + head + "Bash(git:*)", session), "覚える内容の写し（見出し付き）");
        eq(null, PermGate.rulesCopy("git status" + head + "Bash(git:*)", once), "「この会話の間は許可」を出さない問いは写しも出さない");
        eq(null, PermGate.rulesCopy("git status", session), "覚える内容が無い");
        eq(null, PermGate.rulesCopy(null, session), "中身なし");
        ok(PermGate.rulesCopy("echo" + head + "rm -rf 隠し" + head + "本物", session).endsWith("本物"), "受け口が足すのは一番後ろ");
        eq(true, PermGate.keeps("allow_session"), "この会話の間は許可");
        eq(true, PermGate.keeps("allow_always"), "いつも許可");
        eq(false, PermGate.keeps("allow_once"), "今回だけ");
        eq(false, PermGate.keeps("y"), "許可");
    }

    static void gateValues() {
        eq(false, PermGate.fullArmed(1000, 1000 + 799), "開いて 0.8 秒は押せない");
        eq(true, PermGate.fullArmed(1000, 1000 + 800), "0.8 秒たてば押せる");
        eq(false, PermGate.enabled(false, false, false, AskLayout.BODY_FULL), "守りの間は押せない");
        eq(false, PermGate.enabled(true, true, false, AskLayout.BODY_FULL), "忙しい間は押せない");
        eq(true, PermGate.enabled(true, false, true, AskLayout.BODY_FULL), "全部見えれば許可を押せる");
        eq(true, PermGate.enabled(true, false, true, AskLayout.BODY_MORE), "「ほか N 行」付きでも");
        eq(false, PermGate.enabled(true, false, true, AskLayout.BODY_OPEN), "足りない間は許可を押せない");
        eq(false, PermGate.enabled(true, false, true, -1), "まだ測っていない間は許可を押せない");
        eq(true, PermGate.enabled(true, false, false, -1), "拒否は押せる");
        java.util.List<String> row = java.util.Arrays.asList("reject_once", "allow_once", "allow_session");
        eq(row, PermGate.place(row, false), "足りていれば全部置く");
        eq(java.util.Collections.singletonList("reject_once"), PermGate.place(row, true), "足りない時は許可を置かない");
        eq(-1, PermGate.seen(0, 0, false), "置く前は分からない");
        eq(0, PermGate.seen(200, 0, false), "板の外");
        eq(150, PermGate.seen(200, 150, false), "板に切られた高さ");
        eq(0, PermGate.seen(200, 200, true), "覚える内容が切れている");
        eq(300, PermGate.fullVisible(300, 300, 300, 80), "続きが無ければそのまま");
        eq(220, PermGate.fullVisible(300, 900, 300, 80), "「▼ 続き」の分は見えていない");
        eq(true, PermGate.known(false, false, false), "覚える内容が無い");
        eq(true, PermGate.known(true, true, false), "全部見えて下まで送った");
        eq(false, PermGate.known(true, false, false), "切れている");
        eq(false, PermGate.known(true, true, true), "下に続きがある");
    }

    static void usageTier() {
        eq(0, StatusLine.usageTier(200, 120, 300), "長い字が入れば長い字");
        eq(0, StatusLine.usageTier(200, 120, 200), "ちょうどは長い字");
        eq(1, StatusLine.usageTier(200, 120, 199), "長いのが入らなければ名前を外した短い字");
        eq(1, StatusLine.usageTier(200, 120, 120), "短い字がちょうど");
        eq(2, StatusLine.usageTier(200, 120, 119), "短いのも入らなければ出さない（切れた数字を見せない）");
        eq(2, StatusLine.usageTier(200, 120, 1), "ほとんど幅が無ければ出さない");
        eq(0, StatusLine.usageTier(200, 120, 0), "幅が分からない時は長い字（測り直す）");
    }
}
