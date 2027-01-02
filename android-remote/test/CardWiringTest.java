import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;

/** 許可・質問・返事のカードの守り（core）が画面につながっているかの試験（画面の部品は Android が無いと動かせないので、ソースを読む）。args＝AskCard.java・RemoteActivity.java・RemoteService.java。 */
public class CardWiringTest {
    static int n;

    static String read(String path) throws Exception {
        return new String(Files.readAllBytes(Paths.get(path)), StandardCharsets.UTF_8).replace("\r\n", "\n");
    }

    /** head で始まるメソッドの中身（次の 4 字下げの閉じ括弧まで）。 */
    static String method(String src, String head) {
        int from = src.indexOf(head);
        if (from < 0) throw new AssertionError("無いメソッド: " + head);
        return code(src.substring(from, src.indexOf("\n    }", from)));
    }

    /** 注釈を除く（注釈の字で通ってしまわないように）。 */
    static String code(String body) {
        return body.replaceAll("(?s)/\\*.*?\\*/", "").replaceAll("(?m)(^|\\s)//.*$", "$1");
    }

    static void has(String body, String want, String what) {
        n++;
        if (!body.contains(want)) throw new AssertionError(what + ": 「" + want + "」が無い");
    }

    public static void main(String[] args) throws Exception {
        String card = read(args[0]), act = read(args[1]);
        has(method(card, "private void watch("), "s.guard.down(", "指で押し始めた問いを覚える");
        has(method(card, "private void buildPermButtons("), "watch(b, s)", "カードの許可・拒否");
        has(method(card, "private void openFull("), "watch(b, s)", "全文の窓の許可・拒否");
        has(method(card, "private void buildAskBody("), "watch(b, s)", "質問の選択肢");
        has(method(card, "private void buildOtherRow("), "watch(send, s)", "質問の送信");
        has(method(card, "private void buildPermButtons("), "s.rules = rulesText(kept)", "覚える内容はボタンのすぐ上");
        has(method(card, "private void buildPermBody("), "String d = s.perm.detail == null ? \"\" : s.perm.detail;\n", "カードの本文はいつも全部（切り分けない）");
        has(method(card, "private void buildPermBody("), "dt.setText(d);", "カードの本文に全部を出す");
        has(method(card, "private void openFull("), "body.setText(shown.detail);", "全文の窓の本文は全部");
        has(method(card, "private void openMenu("), "String detail = s.perm.detail == null ? \"\" : s.perm.detail;", "コピーも全部");
        has(method(card, "private void judge("), "!whole(s.rules)", "覚える内容が切れていれば許可を置かない");
        has(method(card, "private void openFull("), "PermGate.cut(shown.detail)", "全文の窓の省略の注意");
        has(method(card, "private void buildPermButtons("), "PermGate.cut(shown.detail)", "カードの省略の注意");
        has(method(card, "private void openFull("), "upper.addView(area, new LinearLayout.LayoutParams(-1, 0, 1))", "本文は注意とボタンの残り");
        has(method(card, "private void openFull("), "panel.addView(upper, new LinearLayout.LayoutParams(-1, 0, 1))", "上の塊が残りを取る");
        has(method(act, "private void cliAnswerTap("), "perm.key.equals(io.github.kobaaiapps.waai.core.AskKey.perm(it.lid, pm[0], pp[0], pp[1]))", "許可は送る直前に中身を照らす");
        has(method(act, "private void pickConvOptionTap("), "sameAsk(shown)", "質問の選択肢は送る直前に照らす");
        has(method(act, "private void pickConvOtherTap("), "sameAsk(shown)", "質問の送信は送る直前に照らす");
        has(method(act, "private Reply sameAsk("), "now.content.equals(shown.content)", "注釈の替わりも見る");
        has(method(act, "private void sendReply("), "!seen.equals(replyKey(", "返事の板は送る直前に照らす");
        has(method(act, "private void sendReply("), "at - rbArmedAt < Choice.ARM_MS", "返事の板は押し始めで守りを見る");
        has(method(read(args[2]), "boolean cliAnswerLine("), "out.canPermMark()) line = Conv.permMarked(line, cur[1]);", "許可の答えに見せた字の印");
        has(act, "rbPressKey = rbKey;", "返事の板は押し始めの札を覚える");
        has(act, "if (same && changed) armReply();", "返事の板は中身が替われば数え直す");
        String full = method(card, "private void openFull(");
        String fill = method(card, "private boolean fill(");
        has(fill, "s.guard.shown(key, now);\n        if (ask != null) s.guard.card(ask.id, now);", "番号だけ替わった質問も数え直す");
        has(fill, "s.gate.reset();\n            if (s.full != null) s.full.dismiss();", "ボタンの並びだけ替わっても全文の窓を閉じる");
        has(method(card, "private void buildAskBody("), "host.pickOption(s.ask, n);", "押した時の札へ答える");
        has(method(act, "private Reply sameAsk("), "now.id == shown.id", "送る直前に番号も照らす");
        has(fill, "if (same) {\n            s.ask = ask;", "番号だけ替わった質問は今の札を覚える");
        has(fill, "ask.id != s.ask.id && s.sentId == s.ask.id;", "送った字を次の同じ文の質問に残さない");
        has(fill, "if (same && key != null && (next || !content.equals(s.content))) {", "残さない時は欄を作り直す");
        has(method(card, "private void sendOther("), "s.sentId = s.ask.id;", "字を送った質問を覚える");
        String fetch = read(args[3]);
        has(method(fetch, "protected void onCreate("), "live = this;", "作り直された画面を今の画面にする");
        has(method(fetch, "protected void onCreate("), "show(ended, false);\n            fail();", "失敗の後に作り直されても取り直さない");
        has(method(fetch, "protected void onSaveInstanceState("), "b.putString(\"ended\"", "失敗の字を控える");
        has(method(fetch, "protected void onResume("), "if (started && !Updater.running()) retry.setVisibility(View.VISIBLE);", "離れている間に終わった時");
        has(method(fetch, "private static void post("), "if (live != null) live.put(text, percent, failed);", "更新の進みと失敗は今の画面へ");
        has(method(fetch, "public void installResult("), "fail();", "取りやめの後にやり直せる");
        has(method(fetch, "private void fail("), "retry.setVisibility(View.VISIBLE);", "失敗の後にやり直せる");
        has(read(args[4]), "--ks-pass env:", "署名の合言葉は引数に出さない");
        has(method(card, "void refresh(long now) {"), "PermGate.enabled(armed, busy, s.allow.contains(b), s.body)", "本文が見えるまで許可を押せない");
        has(method(card, "private void buildPermButtons("), "PermGate.place(s.perm.rows.get(ri), s.gate.open())", "足りない時は許可を置かない");
        has(method(card, "private void judge("), "s.guard.swapped(now);", "入れ替わりで守りを数え直す");
        has(method(card, "private void choose("), "if (!tap(s, \"許可の\" + label)) return;", "押しは守りを通す");
        has(method(card, "private boolean tap("), "s.guard.tap(now)", "守りの押し");
        has(method(card, "private void judge("), "s.scroll.getGlobalVisibleRect(r) ? r.height() : 0", "板で切れた高さを見る");
        has(method(card, "private void judge("), "PermGate.seen(s.scroll.getHeight(), visible, s.rules != null && !whole(s.rules))", "見えている高さの決め");
        has(method(card, "private void judge("), "s.gate.decide(plan, bottoms, top, seen, s.boardPx)", "決めに渡す");
        has(full, "PermGate.fullSeen(bottoms, body.getPaddingTop(), PermGate.fullVisible(h, body.getHeight(), sv.getHeight(), sv.coverPx()))", "全文の窓は 3 行見えるまで");
        has(full, "PermGate.known(rulesBox != null, rulesBox != null && whole(rulesBox), rulesBox != null && rulesBox.canScrollVertically(1))", "覚える内容を読むまで");
        has(full, "PermGate.fullArmed(opened, android.os.SystemClock.uptimeMillis())", "開いて 0.8 秒");
        has(full, "PermGate.full(allows, keeps, denies, armed, seen, known,", "全文の窓のボタンの決め");
        has(method(card, "private boolean fill("), "if (s.full != null) s.full.dismiss();", "問いが替わったら全文の窓を閉じる");
        has(method(card, "private void build(final Slot s) {"), "s.guard.swapped(android.os.SystemClock.uptimeMillis());", "組み直すたびに守りを数え直す");
        has(full, "host.windowTouch();", "全文の窓の指を「触った」と数える");
        has(method(act, "public void windowTouch() {"), "dim.touched(t);", "暗くする時計を戻す");
        has(method(act, "private boolean dimBusy() {"), "cvDock != null && cvDock.fullOpen()", "全文の窓が出ている間は暗くしない");
        has(method(act, "private boolean dimBusy() {"), "!hasWindowFocus()", "ほかの別の窓が出ている間も暗くしない");
        System.out.println("CardWiringTest ok（" + n + "）");
    }
}
