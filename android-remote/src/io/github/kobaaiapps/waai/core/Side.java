package io.github.kobaaiapps.waai.core;

import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.regex.Pattern;

/**
 * 会話のサイドバー（→ 横画面は会話の右に並べる・
 * 縦画面は押した時だけ下から引き出す）。中身は PC 版 Wa-Ai の右のサイドバー（pc-client の ui/sidebar.rs）と同じ物。Android に頼らない。
 * <p>
 * サーバー（caps に side・サーバー）へ「side 1」を言った接続にだけ、見ている会話について変わった時に来る行（署名付き）:
 * <ul>
 * <li>「ctx &lt;local_id&gt; &lt;使った&gt; &lt;ウィンドウ|-&gt;」＝コンテキストの使用量（ウィンドウが - か 0 なら％は出さない）</li>
 * <li>「todo &lt;local_id&gt; &lt;JSON の base64url&gt;」＝[{"t":字,"s":"pending|in_progress|completed"}]（今の全部・空の配列＝無い）</li>
 * <li>「term &lt;local_id&gt; &lt;番&gt; &lt;JSON の base64url&gt;」＝{"c":命令,"o":結果,"ok":真偽,"ms":時刻}（番で重複を除き、番の順に並べる）</li>
 * </ul>
 * 読み方・字の掃除・上限は PC 版（pc-client の core/src/proto/side.rs）と同じ。変わったファイル・文書は会話の流れの道具の塊（Edit・MultiEdit・Write の差分）から、
 * 添付ファイルは物の塊から作る（PC 版の bridge/conv.rs と同じ）。サーバーが side を言わない古い相手ではサイドバーを出さない。
 */
public final class Side {
    /** サーバーへ言う語（PC 版の cmd_side(true) と同じ）。 */
    public static final String CMD_ON = "side 1";
    /** side 1 に加えて、ctx の行を広い形（ウィンドウの確かさ・圧縮後の不明）で受ける。 */
    public static final String CMD_WIDE = "side 2";
    /** JSON の行の base64 の長さの上限（サーバーは行を 6000 字までに収める＝それより長い行は偽物として捨てる）。 */
    public static final int B64_MAX = 8192;
    public static final int TODO_MAX = 50, TODO_TEXT_MAX = 200;
    public static final int TERM_CMD_MAX = 300, TERM_OUT_MAX = 4000;
    /** 持っておくターミナルの出力の数（古い方から捨てる）。 */
    public static final int TERM_KEEP = 200;
    /** 1 ファイルの差分の行の上限（長い会話で画面を重くしない）。 */
    public static final int FILE_DIFF_MAX = 400;

    public static final int PENDING = 0, IN_PROGRESS = 1, COMPLETED = 2;

    private static final Pattern LID = Pattern.compile("local_[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}");
    private static final Pattern NUM = Pattern.compile("\\d{1,18}");
    private static final Pattern B64 = Pattern.compile("[A-Za-z0-9_-]+");
    /** 消す幅の無い字（PC 版の ZERO_WIDTH と同じ）。 */
    private static final String ZERO_WIDTH = "ㅤᅟᅠ⠀឴឵᠎ﾠ­͏؜";

    private Side() {
    }

    /**
     * コンテキストの使用量。window が 0＝ウィンドウの大きさは分からない（％は出さない）。
     * used が -1＝使った量が不明（圧縮の直後・数字もバーも出さない）・estimated＝ウィンドウはモデル名からの推定（バーは出す・色は付けない灰色で「推定」を添える＝{@link CtxBar#isEstimate}。20 万を超えた 100 万の推定は確かな枠と同じ）。
     */
    public static final class Ctx {
        public final long used, window;
        public final boolean estimated;

        Ctx(long used, long window) {
            this(used, window, false);
        }

        Ctx(long used, long window, boolean estimated) {
            this.used = used;
            this.window = window;
            this.estimated = estimated;
        }

        /** 使った量が分かるか。 */
        public boolean usedKnown() {
            return used >= 0;
        }

        /** 使った割合（％）。ウィンドウが分からなければ -1。 */
        public double percent() {
            return window > 0 && used >= 0 ? used * 100.0 / window : -1;
        }
    }

    /** タスクの 1 つ。state＝PENDING・IN_PROGRESS・COMPLETED。 */
    public static final class Todo {
        public final String text;
        public final int state;

        Todo(String text, int state) {
            this.text = text;
            this.state = state;
        }
    }

    /** ターミナルの出力の 1 件。 */
    public static final class TermLine {
        public final long n, ms;
        public final String command, output;
        public final boolean ok;

        TermLine(long n, String command, String output, boolean ok, long ms) {
            this.n = n;
            this.command = command;
            this.output = output;
            this.ok = ok;
            this.ms = ms;
        }
    }

    /** 読んだ 1 行。kind＝c（ctx）・t（todo）・r（term）。 */
    public static final class Ev {
        public final char kind;
        public final String lid;
        public final Ctx ctx;
        public final List<Todo> todos;
        public final TermLine term;

        Ev(char kind, String lid, Ctx ctx, List<Todo> todos, TermLine term) {
            this.kind = kind;
            this.lid = lid;
            this.ctx = ctx;
            this.todos = todos;
            this.term = term;
        }
    }

    /** 行の頭が side の行か（Link が振り分けに使う）。 */
    public static boolean isLine(String l) {
        return l != null && (l.startsWith("ctx ") || l.startsWith("todo ") || l.startsWith("term "));
    }

    /** 署名を外した行 → Ev（形の違う行・大きすぎる行は null）。 */
    public static Ev parse(String body) {
        if (body == null) return null;
        String[] p = body.split(" ", -1);
        if (p.length < 3 || !LID.matcher(p[1]).matches()) return null;
        switch (p[0]) {
            case "ctx": {
                if (p.length == 5) {   // ctx <番号> <使った|-> <ウィンドウ|-> <x|e|->（e＝ウィンドウは推定・使った量が - ＝不明）
                    long wu = p[2].equals("-") ? -1 : num(p[2]);
                    if (wu < 0 && !p[2].equals("-")) return null;
                    long ww = 0;
                    if (!p[3].equals("-")) {
                        ww = num(p[3]);
                        if (ww < 0) return null;
                    }
                    if (!p[4].equals("x") && !p[4].equals("e") && !p[4].equals("-")) return null;
                    return new Ev('c', p[1], new Ctx(wu, ww, p[4].equals("e") && ww > 0), null, null);
                }
                if (p.length != 4) return null;
                long used = num(p[2]);
                if (used < 0) return null;
                long w = 0;
                if (!p[3].equals("-")) {
                    w = num(p[3]);
                    if (w < 0) return null;
                }
                return new Ev('c', p[1], new Ctx(used, w), null, null);
            }
            case "todo": {
                if (p.length != 3) return null;
                Object root = json(p[2]);
                if (!(root instanceof List)) return null;
                List<Todo> items = new ArrayList<>();
                for (Object it : (List<?>) root) {
                    if (items.size() >= TODO_MAX) break;
                    if (!(it instanceof Map)) continue;
                    Map<?, ?> o = (Map<?, ?>) it;
                    Object s = o.get("s");
                    int st = "pending".equals(s) ? PENDING : "in_progress".equals(s) ? IN_PROGRESS : "completed".equals(s) ? COMPLETED : -1;
                    if (st < 0) continue;
                    Object t = o.get("t");
                    String text = cleanLine(t instanceof String ? (String) t : "", TODO_TEXT_MAX);
                    if (!text.isEmpty()) items.add(new Todo(text, st));
                }
                return new Ev('t', p[1], null, Collections.unmodifiableList(items), null);
            }
            case "term": {
                if (p.length != 4) return null;
                long n = num(p[2]);
                if (n < 0) return null;
                Object root = json(p[3]);
                if (!(root instanceof Map)) return null;
                Map<?, ?> o = (Map<?, ?>) root;
                Object c = o.get("c"), out = o.get("o"), ok = o.get("ok"), ms = o.get("ms");
                if (!(c instanceof String) || !(out instanceof String) || !(ok instanceof Boolean) || !(ms instanceof Double)) return null;
                double m = (Double) ms;
                if (m < 0 || m != Math.rint(m) || m > 9.0e15) return null;
                String cmd = cleanLine((String) c, TERM_CMD_MAX);
                if (cmd.isEmpty()) return null;
                return new Ev('r', p[1], null, null, new TermLine(n, cmd, cleanBlock((String) out, TERM_OUT_MAX), (Boolean) ok, (long) m));
            }
            default:
                return null;
        }
    }

    private static long num(String s) {
        return NUM.matcher(s).matches() ? Long.parseLong(s) : -1;
    }

    private static Object json(String b) {
        if (b.isEmpty() || b.length() > B64_MAX || !B64.matcher(b).matches()) return null;
        try {
            return MiniJson.parse(new String(Base64.getUrlDecoder().decode(b), StandardCharsets.UTF_8));
        } catch (IllegalArgumentException e) {
            return null;
        }
    }

    /** 消す字: 書式の字（向きを変える字・幅の無い字も）・決まった幅の無い字・置き換えの字・私用領域。 */
    private static boolean dropped(int c) {
        return ZERO_WIDTH.indexOf(c) >= 0 || Character.getType(c) == Character.FORMAT || c == 0xFFFD || c >= 0xE000 && c <= 0xF8FF;
    }

    private static String cut(String s, int max) {
        if (s.codePointCount(0, s.length()) <= max) return s;
        String head = s.substring(0, s.offsetByCodePoints(0, max));
        int e = head.length();
        while (e > 0 && Character.isWhitespace(head.charAt(e - 1))) e--;
        return head.substring(0, e) + "…";
    }

    /** 1 行の字: 消す字を消し・制御の字と空白は 1 つの空白に・前後の空白を落とす・max 字まで（PC 版の clean_line）。 */
    public static String cleanLine(String s, int max) {
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < s.length(); ) {
            int c = s.codePointAt(i);
            i += Character.charCount(c);
            if (dropped(c)) continue;
            if (Character.isISOControl(c) || c == 0x2028 || c == 0x2029 || Character.isWhitespace(c) || Character.isSpaceChar(c)) {
                if (b.length() > 0 && b.charAt(b.length() - 1) != ' ') b.append(' ');
            } else {
                b.appendCodePoint(c);
            }
        }
        int e = b.length();
        if (e > 0 && b.charAt(e - 1) == ' ') b.setLength(e - 1);
        return cut(b.toString(), max);
    }

    /** 複数行の字（結果）: 改行は \n・タブは空白・ほかの制御の字は消す・行の後ろの空白と前後の空行を落とす・max 字まで（PC 版の clean_block）。 */
    public static String cleanBlock(String s, int max) {
        String u = s.replace("\r\n", "\n").replace('\r', '\n').replace(' ', '\n').replace(' ', '\n');
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < u.length(); ) {
            int c = u.codePointAt(i);
            i += Character.charCount(c);
            if (dropped(c)) continue;
            if (c == '\t') b.append(' ');
            else if (c == '\n' || !Character.isISOControl(c)) b.appendCodePoint(c);
        }
        String[] lines = b.toString().split("\n", -1);
        StringBuilder o = new StringBuilder();
        for (int i = 0; i < lines.length; i++) {
            if (i > 0) o.append('\n');
            String l = lines[i];
            int e = l.length();
            while (e > 0 && Character.isWhitespace(l.charAt(e - 1))) e--;
            o.append(l, 0, e);
        }
        int a = 0, z = o.length();
        while (a < z && o.charAt(a) == '\n') a++;
        while (z > a && o.charAt(z - 1) == '\n') z--;
        return cut(o.substring(a, z), max);
    }

    /** 会話ごとに受けた物（ctx・todo・term）。 */
    public static final class Got {
        public Ctx ctx;
        public List<Todo> todos = Collections.emptyList();
        public final List<TermLine> terms = new ArrayList<>();

        /** 番で重複を除き番の順に入れる・TERM_KEEP を越えたら古い方から捨てる（PC 版の put_term）。 */
        void putTerm(TermLine t) {
            int lo = 0, hi = terms.size();
            while (lo < hi) {
                int mid = (lo + hi) >>> 1;
                if (terms.get(mid).n < t.n) lo = mid + 1;
                else hi = mid;
            }
            if (lo < terms.size() && terms.get(lo).n == t.n) terms.set(lo, t);
            else terms.add(lo, t);
            while (terms.size() > TERM_KEEP) terms.remove(0);
        }
    }

    /** 受けた物の置き場（会話ごと・新しい接続で side 1 を言い直す時に空にする＝サーバーは今の分を番 0 から送り直す）。 */
    public static final class Store {
        private static final int CONVS = 8;
        private final Map<String, Got> by = new LinkedHashMap<String, Got>(16, 0.75f, true) {
            protected boolean removeEldestEntry(Map.Entry<String, Got> e) {
                return size() > CONVS;
            }
        };
        private static final Got EMPTY = new Got();
        private long version;

        public synchronized void put(Ev ev) {
            if (ev == null) return;
            Got g = by.get(ev.lid);
            if (g == null) {
                g = new Got();
                by.put(ev.lid, g);
            }
            if (ev.kind == 'c') g.ctx = ev.ctx;
            else if (ev.kind == 't') g.todos = ev.todos;
            else g.putTerm(ev.term);
            version++;
        }

        /** その会話の物（無ければ空）。 */
        public synchronized Got of(String lid) {
            Got g = lid == null ? null : by.get(lid);
            return g == null ? EMPTY : g;
        }

        public synchronized void clear() {
            by.clear();
            version++;
        }

        /** 変わるたびに増える（画面が描き直すかを決める）。 */
        public synchronized long version() {
            return version;
        }
    }

    // ---- 項目と並び

    public static final int CHANGED = 0, TERMINAL = 1, FILES = 2, TASKS = 3, DETAILS = 4;

    /** 項目の並び: 変わったファイル・ターミナルの出力・ファイル・タスク（中身がある時だけ）・詳細。 */
    public static int[] sections(boolean hasTasks) {
        return sections(hasTasks, null);
    }

    /**
     * その種類の並び。サーバーの表が先＝変わったファイルは diff が 0 なら出さない・
     * ターミナルの出力は side に term が無ければ・タスクは side に todo が無ければ出さない（「-」はどれも出さない）。
     * kind が null・表が無い・鍵が無い時は今まで通り（上の並び）。ファイル・詳細は種類に関わらず出す。
     */
    public static int[] sections(boolean hasTasks, String kind) {
        Caps.Row r = Caps.of(kind);
        List<String> side = r == null ? null : r.side();
        Boolean diff = r == null ? null : r.diff();
        List<Integer> out = new ArrayList<>();
        if (diff == null || diff) out.add(CHANGED);
        if (side == null || side.contains("term")) out.add(TERMINAL);
        out.add(FILES);
        if (hasTasks && (side == null || side.contains("todo"))) out.add(TASKS);
        out.add(DETAILS);
        int[] a = new int[out.size()];
        for (int i = 0; i < a.length; i++) a[i] = out.get(i);
        return a;
    }

    /** 詳細の「コンテキスト使用量」のカードを出すか（表の side に ctx がある・表が無い・鍵が無い時は出す）。 */
    public static boolean ctxShown(String kind) {
        Caps.Row r = Caps.of(kind);
        List<String> side = r == null ? null : r.side();
        return side == null || side.contains("ctx");
    }

    /** 項目の見出し。 */
    public static String label(int s) {
        switch (s) {
            case CHANGED: return Msg.t("tab.files");
            case TERMINAL: return Msg.t("side.terminal_output");
            case FILES: return Msg.t("tab.docs");
            case TASKS: return Msg.t("tab.tasks");
            default: return Msg.t("tab.details");
        }
    }

    /** 既定で開いている項目（変わったファイルだけ）。 */
    public static boolean openByDefault(int s) {
        return s == CHANGED;
    }

    /** 残りのタスクの数（済みでない物）。 */
    public static int tasksLeft(List<Todo> todos) {
        int n = 0;
        for (Todo t : todos) if (t.state != COMPLETED) n++;
        return n;
    }

    // ---- 会話の流れから作る物（PC 版の bridge/conv.rs と同じ）

    /** 差分を出す道具か。 */
    public static boolean diffTool(String name) {
        return "Edit".equals(name) || "MultiEdit".equals(name) || "Write".equals(name);
    }

    /** 変わったファイル 1 つ（同じ道の直しはまとめる）。 */
    public static final class Change {
        public final String path;
        public int added, removed;
        public final List<String> diff = new ArrayList<>();

        Change(String path) {
            this.path = path;
        }
    }

    /** 流れの塊 → 変わったファイル（出た順・同じ道は 1 つにまとめ、差分は「⋯」で区切って続ける・差分は FILE_DIFF_MAX 行まで）。 */
    public static List<Change> changes(List<Conv.Block> blocks) {
        List<Change> out = new ArrayList<>();
        if (blocks == null) return out;
        for (Conv.Block b : blocks) {
            if (b.kind != 't' || !diffTool(b.toolName())) continue;
            String path = b.toolDesc();
            if (path.isEmpty()) continue;   // 名前が無い直しは数えない
            List<String> d = b.diff();
            Change c = null;
            for (Change x : out) if (x.path.equals(path)) c = x;
            if (c == null) {
                c = new Change(path);
                out.add(c);
            } else if (c.diff.size() < FILE_DIFF_MAX) {
                c.diff.add("⋯");
            }
            for (String l : d) {
                char k = l.charAt(0);
                if (k == '+') c.added++;
                else if (k == '-') c.removed++;
                if (c.diff.size() < FILE_DIFF_MAX) c.diff.add(l);
            }
        }
        return out;
    }

    /** 文書 1 つ（Write で書いた Markdown）。 */
    public static final class Doc {
        public final String title;
        public String body;

        Doc(String title, String body) {
            this.title = title;
            this.body = body;
        }
    }

    /** 流れの塊 → 文書（Write の .md・.markdown の「+」の行・同じ名前は新しい方で置き換える）。 */
    public static List<Doc> docs(List<Conv.Block> blocks) {
        List<Doc> out = new ArrayList<>();
        if (blocks == null) return out;
        for (Conv.Block b : blocks) {
            if (b.kind != 't' || !"Write".equals(b.toolName())) continue;
            String t = b.toolDesc();
            if (!(t.endsWith(".md") || t.endsWith(".markdown"))) continue;
            StringBuilder body = new StringBuilder();
            boolean cut = false;
            for (String l : b.diff()) {
                if (l.charAt(0) == '+') body.append(l, 1, l.length()).append('\n');
                else if (l.charAt(0) == '⋯') cut = true;
            }
            if (cut) body.append(Msg.t("side.cut")).append("\n");
            Doc d = null;
            for (Doc x : out) if (x.title.equals(t)) d = x;
            if (d == null) out.add(new Doc(t, body.toString()));
            else d.body = body.toString();
        }
        return out;
    }

    /**
     * サイドバーの中身を作り直すかの印。中身（変わったファイル・文書・添付）を決める塊（差分を出す道具・Write・物の塊）の
     * 番と字だけから作る＝ほかの塊（文・考え中・ほかのツール）が増えても変わらない（作り直すと選んだ字が消え、ちらつく）。時刻は入れない（何分前の字は別に直す）。
     */
    public static String contentSig(List<Conv.Block> blocks) {
        StringBuilder s = new StringBuilder();
        if (blocks == null) return "";
        for (Conv.Block b : blocks) {
            boolean use = b.isObj() || b.kind == 't' && (diffTool(b.toolName()) || "Write".equals(b.toolName()));
            if (!use) continue;
            s.append(b.seq).append(':').append(b.text == null ? 0 : b.text.hashCode()).append(',');
        }
        return s.toString();
    }

    /** 流れの塊 → 添付ファイル（物の塊・流れの順）。 */
    public static List<Conv.Block> attachments(List<Conv.Block> blocks) {
        List<Conv.Block> out = new ArrayList<>();
        if (blocks != null) for (Conv.Block b : blocks) if (b.isObj()) out.add(b);
        return out;
    }

    /** ファイルの道 → {名前, フォルダ}（/ も \ も区切り・末尾の区切りは無い物として・フォルダが無ければ ""）。 */
    public static String[] splitPath(String path) {
        String p = path;
        while (!p.isEmpty() && (p.endsWith("/") || p.endsWith("\\"))) p = p.substring(0, p.length() - 1);
        int i = Math.max(p.lastIndexOf('/'), p.lastIndexOf('\\'));
        if (i < 0) return new String[]{p, ""};
        String dir = p.substring(0, i);
        while (!dir.isEmpty() && (dir.endsWith("/") || dir.endsWith("\\"))) dir = dir.substring(0, dir.length() - 1);
        return new String[]{p.substring(i + 1), dir};
    }

    /** コンテキストの使用量の字（％が分かれば「42%（118400 / 200000）」・分からなければ「5 トークン（上限の大きさは不明）」）。 */
    public static String ctxText(Ctx c) {
        return CtxBar.text(c);   // 決めは CtxBar の 1 か所（％は四捨五入・枠が分からなければ「N トークン」だけ）
    }

    /** 作った時刻の字（端末の時間帯・「2026/12/12 14:05」）。0＝分からない＝null。 */
    public static String dateTime(long ms) {
        return When.full(ms, java.util.TimeZone.getDefault());
    }

    // ---- 向きでの出し方

    /** 横画面か（幅が高さより大きい＝会話の右に並べる・そうでなければ下から引き出す）。 */
    public static boolean wide(int w, int h) {
        return w > h;
    }

    /** 横画面の幅（画面の 40%・最小 280dp・画面の幅は越えない）。 */
    public static int rightWidth(int w, float density) {
        return Math.min(w, Math.max(Math.round(w * 0.4f), Math.round(280 * density)));
    }

    /** 縦画面の高さ（画面の 60%）。 */
    public static int sheetHeight(int h) {
        return Math.round(h * 0.6f);
    }

    /** 引き出しの開き具合を、向きが替わった後どうするか（横→縦・縦→横に回したら閉じた形・同じ向きのままなら今のまま）。 */
    public static boolean sheetAfterTurn(boolean wasWide, boolean nowWide, boolean sheetOpen) {
        return wasWide == nowWide && !nowWide && sheetOpen;
    }

    /** 今出しているか（サーバーが side を言い・会話を見ている間だけ・横は覚えた開き具合・縦は引き出した時だけ）。 */
    public static boolean shown(boolean sideOk, boolean inConv, boolean wide, boolean rightOpen, boolean sheetOpen) {
        return sideOk && inConv && (wide ? rightOpen : sheetOpen);
    }
}
