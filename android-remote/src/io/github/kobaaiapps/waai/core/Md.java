package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * 返事の本文（Markdown）をスマホで読める塊に分ける（Android に頼らない・全部は描かない＝読みやすさが先）。
 * 塊: 見出し・段落・箇条（・）・番号の箇条・引用・コードの枠・表（1行ずつ「見出し：値」に直す＝スマホの幅で横に流さない）・横線・
 * 帯（返事の頭の区切り線 `| 🟦 **要約** 🟦 |` ＋ `|:---:|` の 2 行＝表でなく色の帯・PC 版 model.rs の separator_of と同じ見分け）。
 * 字の中: **太字**・`コード`・[字](住所)＝字だけ・~~消し~~＝字だけ。ほかの記号はそのまま。
 */
public final class Md {
    private Md() {}

    public static final int P = 0, H = 1, LI = 2, OL = 3, QUOTE = 4, CODE = 5, ROW = 6, HR = 7;
    /** 返事の頭の区切り線の帯。level＝左右の四角の codePoint（BAND_SQUARES のどれか）・text＝要約（** の中）。 */
    public static final int BAND = 8;

    public static final class Block {
        public final int type;
        public final int level;        // 見出しの段（1〜6）・箇条の深さ（0〜）・帯の四角の codePoint
        public final String text;      // 字の中の印はそのまま（inline で分ける）・コードの枠は生の字
        public final String num;       // 番号の箇条の番号（「3.」）
        public final List<String[]> pairs;   // 表の1行: {見出し, 値}（見出しが無ければ {"", 値}）

        Block(int type, int level, String text, String num, List<String[]> pairs) {
            this.type = type;
            this.level = level;
            this.text = text;
            this.num = num;
            this.pairs = pairs;
        }

        @Override
        public String toString() {
            StringBuilder b = new StringBuilder().append(type).append(':').append(level).append(':').append(text);
            if (num != null) b.append(':').append(num);
            if (pairs != null) for (String[] p : pairs) b.append('|').append(p[0]).append('=').append(p[1]);
            return b.toString();
        }
    }

    // 見出しは頭だけ式で取り、後ろの # と空白は headText で削る（前の「(.*?)\s*#*\s*$」は空白の多い行で n の 3 乗）
    private static final Pattern HEAD = Pattern.compile("^(#{1,6})\\s+(.*)$");
    private static final Pattern BULLET = Pattern.compile("^(\\s*)[-*+・]\\s+(.*)$");
    private static final Pattern NUMBERED = Pattern.compile("^(\\s*)(\\d{1,3})[.)．）]\\s+(.*)$");
    private static final Pattern RULE = Pattern.compile("^\\s*([-*_])(\\s*\\1){2,}\\s*$");
    private static final Pattern FENCE = Pattern.compile("^\\s*(`{3,}|~{3,}).*$");
    // 表の区切りは前後の空白を外してから見る（式の頭と尻の \s* が中の \s* と重なって n の 2 乗だった）
    private static final Pattern TABLE_SEP = Pattern.compile("^\\|?\\s*:?-{2,}:?\\s*(\\|\\s*:?-{2,}:?\\s*)*\\|?$");

    public static List<Block> parse(String md) {
        List<Block> out = new ArrayList<>();
        if (md == null) return out;
        String[] lines = md.replace("\r\n", "\n").replace('\r', '\n').split("\n", -1);
        StringBuilder para = null;
        int i = 0;
        while (i < lines.length) {
            String ln = lines[i];
            String t = ln.trim();
            Matcher m;
            if (t.isEmpty()) {
                para = flush(out, para);
                i++;
                continue;
            }
            m = FENCE.matcher(ln);
            // 1 行の「```x```」はコードの枠の始まりではない（段落の中の字＝下の段落へ）
            if (m.matches() && t.indexOf(m.group(1).substring(0, 3), m.group(1).length()) < 0) {
                para = flush(out, para);
                String close = m.group(1).substring(0, 3);
                StringBuilder code = new StringBuilder();
                i++;
                // 閉じは印だけの行（「```python」の行では閉じない）
                while (i < lines.length && !lines[i].trim().matches(java.util.regex.Pattern.quote(close) + "[`~]*")) {
                    if (code.length() > 0) code.append('\n');
                    code.append(lines[i]);
                    i++;
                }
                i++;   // 閉じの行（無ければ終わりまで）
                out.add(new Block(CODE, 0, code.toString(), null, null));
                continue;
            }
            if (t.startsWith("|")) {
                para = flush(out, para);
                Block bd = bandAt(lines, i);   // 区切り線の 2 行は表でなく帯（形に合わない表は今まで通り）
                if (bd != null) {
                    out.add(bd);
                    i += 2;
                    continue;
                }
                List<String[]> rows = new ArrayList<>();
                while (i < lines.length && lines[i].trim().startsWith("|") && bandAt(lines, i) == null) {
                    if (!TABLE_SEP.matcher(strip(lines[i])).matches()) rows.add(cells(lines[i]));
                    i++;
                }
                table(out, rows);
                continue;
            }
            if (RULE.matcher(ln).matches()) {
                para = flush(out, para);
                out.add(new Block(HR, 0, "", null, null));
                i++;
                continue;
            }
            m = HEAD.matcher(t);
            if (m.matches()) {
                para = flush(out, para);
                out.add(new Block(H, m.group(1).length(), headText(m.group(2)), null, null));
                i++;
                continue;
            }
            m = BULLET.matcher(ln);
            if (m.matches()) {
                para = flush(out, para);
                out.add(new Block(LI, depth(m.group(1)), m.group(2).trim(), null, null));
                i++;
                continue;
            }
            m = NUMBERED.matcher(ln);
            if (m.matches()) {
                para = flush(out, para);
                out.add(new Block(OL, depth(m.group(1)), m.group(3).trim(), m.group(2) + ".", null));
                i++;
                continue;
            }
            if (t.startsWith(">")) {
                para = flush(out, para);
                StringBuilder q = new StringBuilder();
                while (i < lines.length && lines[i].trim().startsWith(">")) {
                    String s = lines[i].trim().substring(1);
                    if (s.startsWith(" ")) s = s.substring(1);
                    if (q.length() > 0) q.append('\n');
                    q.append(s);
                    i++;
                }
                out.add(new Block(QUOTE, 0, q.toString(), null, null));
                continue;
            }
            // 段落: 続く行は改行のまま（返事の改行は読みやすさのための物が多い）。箇条の続きの字下げの行は前の箇条に足す
            if (para == null && !out.isEmpty() && (ln.startsWith("  ") || ln.startsWith("\t"))) {
                Block last = out.get(out.size() - 1);
                if (last.type == LI || last.type == OL) {
                    out.set(out.size() - 1, new Block(last.type, last.level, last.text + "\n" + t, last.num, null));
                    i++;
                    continue;
                }
            }
            if (para == null) para = new StringBuilder(t);
            else para.append('\n').append(t);
            i++;
        }
        flush(out, para);
        return out;
    }

    // ---- 返事の頭の区切り線（answer-format「最終回答の区切り線」・PC 版 model.rs の SEPARATOR_SQUARES・separator_of と同じ見分け）
    /** 左右の四角（🟩済み・🟦返事待ち・🟨注意・🟧作業中・🟥失敗・🟪報告・⬜どれでもない）の codePoint。⬜ 以外は補助面の字＝charAt では読めない。 */
    public static final int[] BAND_SQUARES = {0x1F7E9, 0x1F7E6, 0x1F7E8, 0x1F7E7, 0x1F7E5, 0x1F7EA, 0x2B1C};
    /** 区切り線の 2 行目。 */
    public static final String BAND_RULE = "|:---:|";

    private static boolean bandSquare(int cp) {
        for (int q : BAND_SQUARES) if (q == cp) return true;
        return false;
    }

    /**
     * 区切り線の 1 行目（`| 🟦 **要約** 🟦 |`）なら帯の塊・違えば null。左右の四角が同じ物でない・** で挟んでいない・要約が空・** が 2 組の時は null（表のまま）。
     * 2 行目が続くかは bandAt が見る。
     */
    static Block band(String line) {
        String s = strip(line);
        if (s.length() < 2 || s.charAt(0) != '|' || s.charAt(s.length() - 1) != '|') return null;
        s = strip(s.substring(1, s.length() - 1));
        if (s.isEmpty()) return null;
        int sq = s.codePointAt(0);
        if (!bandSquare(sq)) return null;
        int n = Character.charCount(sq);
        String rest = strip(s.substring(n));
        if (rest.length() < n || rest.codePointBefore(rest.length()) != sq) return null;
        rest = strip(rest.substring(0, rest.length() - n));
        if (rest.length() < 4 || !rest.startsWith("**") || !rest.endsWith("**")) return null;
        String sum = strip(rest.substring(2, rest.length() - 2));
        if (sum.isEmpty() || sum.contains("**")) return null;
        return new Block(BAND, sq, sum, null, null);
    }

    /** lines[i] が区切り線の 1 行目で、次の行（前後の空白を除いて）が `|:---:|` なら帯の塊。違えば null。 */
    private static Block bandAt(String[] lines, int i) {
        if (i + 1 >= lines.length || !strip(lines[i + 1]).equals(BAND_RULE)) return null;
        return band(lines[i]);
    }

    /** 帯の色（四角の色＝スキンの状態の色）。🟩 good・🟦 accent・🟨 warn・🟧 warn と bad の間・🟥 bad・🟪 accent と bad の間（紫系が無い）・⬜ 補足の字の灰。 */
    public static int bandFill(SkinTable.Roles r, int square) {
        switch (square) {
            case 0x1F7E9: return r.good;
            case 0x1F7E6: return r.accent;
            case 0x1F7E8: return r.warn;
            case 0x1F7E7: return SkinTable.mix(r.warn, r.bad, 0.5f);
            case 0x1F7E5: return r.bad;
            case 0x1F7EA: return SkinTable.mix(r.accent, r.bad, 0.5f);
            default: return r.muted;
        }
    }

    /** 帯の地は四角の色を下の面へこの割合で薄く混ぜる（PC 版 separator_band の 0.22）。字は本文の色のまま＝下の面に対して 4.5:1 を守る。 */
    public static final float BAND_TINT = 0.22f;

    /** 帯の地の色（下の面 under の上に重ねた結果・不透明）。 */
    public static int bandTint(int fill, int under) {
        return SkinTable.mix(fill, under, BAND_TINT);
    }

    /** 本文を 1 行の字にする時（一覧の見出し）: 帯の 2 行は要約の字だけ・あとは plain と同じ。 */
    public static String plainBody(String md) {
        if (md == null) return "";
        String[] lines = md.replace("\r\n", "\n").replace('\r', '\n').split("\n", -1);
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < lines.length; i++) {
            if (i > 0) b.append('\n');
            Block bd = bandAt(lines, i);
            if (bd != null) {
                b.append(bd.text);
                i++;
            } else {
                b.append(lines[i]);
            }
        }
        return plain(b.toString());
    }

    /** 式の \s と同じ字（空白・タブ・改行・縦タブ・改頁・復帰）。 */
    private static boolean ws(char c) {
        return c == ' ' || c == '\t' || c == '\n' || c == 0x0B || c == '\f' || c == '\r';
    }

    /** 前後の ws を外す（式の頭と尻の \s* の代わり）。 */
    static String strip(String s) {
        int a = 0, b = s.length();
        while (a < b && ws(s.charAt(a))) a++;
        while (b > a && ws(s.charAt(b - 1))) b--;
        return s.substring(a, b);
    }

    /** 見出しの字の後ろの「空白・# の並び・空白」を削る（前の式の「(.*?)\s*#*\s*$」と同じ答え・字の数に比べて 1 回なめるだけ）。 */
    static String headText(String s) {
        int e = s.length();
        while (e > 0 && ws(s.charAt(e - 1))) e--;
        while (e > 0 && s.charAt(e - 1) == '#') e--;
        while (e > 0 && ws(s.charAt(e - 1))) e--;
        return s.substring(0, e);
    }

    private static StringBuilder flush(List<Block> out, StringBuilder para) {
        if (para != null && para.length() > 0) out.add(new Block(P, 0, para.toString(), null, null));
        return null;
    }

    private static int depth(String indent) {
        int n = 0;
        for (char c : indent.toCharArray()) n += c == '\t' ? 4 : 1;
        return Math.min(3, n / 2);
    }

    /** 表の1行 → 枠の字（頭と尻の | を外し、\| はそのまま）。 */
    static String[] cells(String line) {
        String s = line.trim();
        if (s.startsWith("|")) s = s.substring(1);
        if (s.endsWith("|") && !s.endsWith("\\|")) s = s.substring(0, s.length() - 1);
        List<String> c = new ArrayList<>();
        StringBuilder cur = new StringBuilder();
        for (int i = 0; i < s.length(); i++) {
            char ch = s.charAt(i);
            if (ch == '\\' && i + 1 < s.length() && s.charAt(i + 1) == '|') {
                cur.append('|');
                i++;
            } else if (ch == '|') {
                c.add(cur.toString().trim());
                cur.setLength(0);
            } else {
                cur.append(ch);
            }
        }
        c.add(cur.toString().trim());
        return c.toArray(new String[0]);
    }

    /** 表を1行ずつの塊に: 見出しの行があれば「見出し：値」の組・1列や見出しだけの表は段落に。 */
    private static void table(List<Block> out, List<String[]> rows) {
        if (rows.isEmpty()) return;
        String[] head = rows.get(0);
        if (rows.size() == 1 || head.length < 2) {
            for (String[] r : rows) out.add(new Block(P, 0, join(r), null, null));
            return;
        }
        for (int k = 1; k < rows.size(); k++) {
            String[] r = rows.get(k);
            List<String[]> pairs = new ArrayList<>();
            for (int c = 0; c < r.length; c++) {
                if (r[c].isEmpty()) continue;
                pairs.add(new String[]{c < head.length ? head[c] : "", r[c]});
            }
            if (!pairs.isEmpty()) out.add(new Block(ROW, 0, "", null, Collections.unmodifiableList(pairs)));
        }
    }

    private static String join(String[] r) {
        StringBuilder b = new StringBuilder();
        for (String s : r) {
            if (s.isEmpty()) continue;
            if (b.length() > 0) b.append(" ｜ ");
            b.append(s);
        }
        return b.toString();
    }

    // ---- 字の中

    public static final class Run {
        public final String text;
        public final boolean bold, code;

        Run(String text, boolean bold, boolean code) {
            this.text = text;
            this.bold = bold;
            this.code = code;
        }

        @Override
        public String toString() {
            return (bold ? "B" : "") + (code ? "C" : "") + "[" + text + "]";
        }
    }

    /**
     * [字](住所)・![字](住所) → 字だけ（前の式「!?\[([^\]]*)\]\(([^)\s]*)\)」の replaceAll("$1") と同じ答え）。
     * 式は「[」の多い字で n の 2 乗だった＝次の ] と住所の終わりを先に表にして 1 回なめる。
     */
    static String links(String s) {
        int n = s.length();
        if (s.indexOf('[') < 0) return s;
        int[] close = new int[n + 1], stop = new int[n + 1];   // その所から先の最初の ]・最初の ) か空白（無ければ -1）
        close[n] = stop[n] = -1;
        for (int k = n - 1; k >= 0; k--) {
            char c = s.charAt(k);
            close[k] = c == ']' ? k : close[k + 1];
            stop[k] = c == ')' || ws(c) ? k : stop[k + 1];
        }
        StringBuilder b = new StringBuilder(n);
        int i = 0;
        while (i < n) {
            char c = s.charAt(i);
            int open = c == '[' ? i : c == '!' && i + 1 < n && s.charAt(i + 1) == '[' ? i + 1 : -1;
            if (open >= 0) {
                int j = close[open + 1];
                if (j >= 0 && j + 1 < n && s.charAt(j + 1) == '(') {
                    int e = stop[j + 2];
                    if (e >= 0 && s.charAt(e) == ')') {
                        b.append(s, open + 1, j);
                        i = e + 1;
                        continue;
                    }
                }
            }
            b.append(c);
            i++;
        }
        return b.toString();
    }

    /** 字の中の印を分ける: `コード`（中は印を見ない）・**太字**・[字](住所)＝字だけ・~~消し~~＝字だけ。閉じていない印はそのまま。 */
    public static List<Run> inline(String s) {
        List<Run> out = new ArrayList<>();
        if (s == null || s.isEmpty()) return out;
        int i = 0;
        StringBuilder plain = new StringBuilder();
        while (i < s.length()) {
            char c = s.charAt(i);
            if (c == '`') {
                int e = s.indexOf('`', i + 1);
                if (e > i + 1) {
                    add(out, plain);
                    out.add(new Run(s.substring(i + 1, e), false, true));
                    i = e + 1;
                    continue;
                }
            }
            plain.append(c);
            i++;
        }
        add(out, plain);
        List<Run> res = new ArrayList<>();
        for (Run r : out) {
            if (r.code) res.add(r);
            else bold(res, links(r.text).replace("~~", ""));
        }
        return res;
    }

    private static void add(List<Run> out, StringBuilder plain) {
        if (plain.length() > 0) out.add(new Run(plain.toString(), false, false));
        plain.setLength(0);
    }

    private static void bold(List<Run> out, String s) {
        int i = 0;
        while (i < s.length()) {
            int a = s.indexOf("**", i);
            int b = a < 0 ? -1 : s.indexOf("**", a + 2);
            if (a < 0 || b < 0) {
                if (i < s.length()) out.add(new Run(s.substring(i), false, false));
                return;
            }
            if (a > i) out.add(new Run(s.substring(i, a), false, false));
            if (b > a + 2) out.add(new Run(s.substring(a + 2, b), true, false));
            i = b + 2;
        }
    }

    /** 字だけ（印を外す・試験と目印の字に）。 */
    public static String plain(String s) {
        StringBuilder b = new StringBuilder();
        for (Run r : inline(s)) b.append(r.text);
        return b.toString();
    }

    // ---- 長い返事の畳み。会話のパネルの Claude の文が長い時（長い表・コードの枠・段落が続く）、頭の何行分だけを出して
    // 「続きを開く」にする。行の数はスマホの幅（全角 18 字ほど）での見込み。畳むのは全体が FOLD_OVER 行を超える時だけ（少し超える程度では畳まない）。

    /** 1 行の見込みの字数（スマホの幅・本文の字の大きさ）。 */
    static final int LINE_CHARS = 20;

    /** 畳んだ結果: 見せる塊（頭）と、隠した字の数。 */
    public static final class Fold {
        public final List<Block> head;
        public final int hiddenChars;

        Fold(List<Block> head, int hiddenChars) {
            this.head = head;
            this.hiddenChars = hiddenChars;
        }
    }

    private static int len(Block b) {
        int n = b.text == null ? 0 : b.text.length();
        if (b.pairs != null) for (String[] p : b.pairs) n += p[0].length() + p[1].length() + 1;
        return n;
    }

    /** 塊が占める行の見込み。 */
    static int lines(Block b) {
        switch (b.type) {
            case HR:
                return 1;
            case BAND:   // 左の縁と四角の分を引いた幅（18 字ほど）で折り返す
                return Math.max(1, (b.text.length() + 17) / 18);
            case CODE: {
                int n = 1;
                for (int i = 0; i < b.text.length(); i++) if (b.text.charAt(i) == '\n') n++;
                return n;
            }
            case ROW:
                return Math.max(1, b.pairs == null ? 1 : b.pairs.size());
            default:
                return Math.max(1, (b.text.length() + LINE_CHARS - 1) / LINE_CHARS);
        }
    }

    /**
     * 畳む。全体が overLines 行以内なら null（畳まない）。超える時は、頭から showLines 行分までの塊を返す
     * （1 つ目の塊が長い時と、枠・表が途中で切れる時は、その塊の中で切る。コードは行で・表は行で・字は LINE_CHARS×行で）。
     */
    public static Fold fold(List<Block> all, int showLines, int overLines) {
        int total = 0, chars = 0;
        for (Block b : all) {
            total += lines(b);
            chars += len(b);
        }
        if (total <= overLines || all.isEmpty()) return null;
        List<Block> head = new ArrayList<>();
        int used = 0, shown = 0;
        for (Block b : all) {
            int c = lines(b), left = showLines - used;
            if (left <= 0) break;
            if (c <= left) {
                head.add(b);
                used += c;
                shown += len(b);
                continue;
            }
            // この塊の途中で切る
            Block cut = null;
            if (b.type == CODE) {
                String[] ls = b.text.split("\n", -1);
                StringBuilder s = new StringBuilder();
                for (int i = 0; i < left && i < ls.length; i++) s.append(i == 0 ? "" : "\n").append(ls[i]);
                s.append("\n…");
                cut = new Block(CODE, b.level, s.toString(), b.num, null);
            } else if (b.type == ROW) {
                cut = new Block(ROW, b.level, b.text, b.num, new ArrayList<>(b.pairs.subList(0, Math.min(left, b.pairs.size()))));
            } else if (b.type != HR && left >= 2 || head.isEmpty() && b.type != HR) {
                int at = Math.max(1, left) * LINE_CHARS;
                cut = new Block(b.type, b.level, b.text.substring(0, Math.min(b.text.length(), at)) + "…", b.num, null);
            }
            if (cut != null) {
                head.add(cut);
                shown += Math.min(len(b), len(cut));
            }
            break;
        }
        if (head.isEmpty()) return null;
        return new Fold(head, Math.max(0, chars - shown));
    }
}
