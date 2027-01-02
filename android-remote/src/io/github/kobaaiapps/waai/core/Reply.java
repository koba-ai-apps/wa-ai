package io.github.kobaaiapps.waai.core;

import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.Collections;
import java.util.List;
import java.util.regex.Pattern;

/**
 * 返事のカード（Android に頼らない）。
 * PC のサーバー（caps に reply）が ~/.claude のフックの replies.json から送る:
 *   「reply <番号> <種類> <出した時刻 ms> <色> <会話の名前> <要約> <問い> <本文> <ボタン 0〜4>」（字は UTF-8 の base64url・空は「.」）
 *   「replies <番号…>」＝今出ているカードの並び（新しい順）・「replies -」＝無い。
 * スマホで書いた文は「say <番号> <ボタンの番号|-> <base64url>」・訳は「said <番号> <語>」。ボタンの言葉だけの時は以前の choose（訳は answer）でもよいが、
 * サーバーは say のボタンの言葉そのままを choose と同じ道で打つ＝スマホはいつも say で送る（訳は said に1つ）。
 */
public final class Reply {
    /** 出してからこれを過ぎたカードは出さない・送らない（サーバーと同じ 3 時間）。 */
    public static final long MAX_AGE_MS = 3 * 3600 * 1000L;
    /** スマホの欄の字数（UTF-16）＝サーバーの SAY_MAX。 */
    public static final int MAX_TEXT = 1000;
    public static final int MAX_OPTIONS = Choice.MAX_OPTIONS;
    public static final int MAX_LIST = 8;
    public static final String WRAP_UP = "wrap_up", ASK = "ask", REPLY = "reply";
    private static final Pattern NUM = Pattern.compile("\\d{1,18}");
    private static final Pattern KIND = Pattern.compile("wrap_up|ask|reply");
    private static final Pattern MARK = Pattern.compile("[a-z]|-");
    private static final Pattern B64 = Pattern.compile("[A-Za-z0-9_-]+|\\.");

    public final long id;
    public final String kind;
    public final long at;          // 出した時刻（PC の時計の ms）
    public final char mark;        // 区切り線の四角（g 緑・b 青・y 黄・o 橙・r 赤・p 紫・n 茶・w 白・k 黒・- 無し）
    public final String title, summary, question, body;
    public final List<String> options;
    /** ボタンごとの注釈（AskUserQuestion の各 option の description・options と同じ数・無い物は ""）。サーバーが rmeta を言わなければ空。 */
    public final List<String> notes;
    /**
     * カードの会話（サーバーの rmeta）＝アプリの会話のカードの番号（local_…）・""＝アプリの会話に見当たらない（会話のパネルにはボタンが出ない）・
     * null＝分からない（古いサーバー・会話のカードを見ないサーバー）。
     */
    public final String conv;
    /**
     * ボタンの外の自分の言葉も答えに受けるカード（サーバーの「rother <番号>」の行が前に来たカード）。
     * 質問のカードに「その他」の欄を出し、書いた字は「say <番号> - <字>」で返す。来ていなければ false（古いサーバー・自分の言葉を受けない問い）。
     */
    public final boolean other;

    private Reply(long id, String kind, long at, char mark, String title, String summary, String question, String body, List<String> options) {
        this(id, kind, at, mark, title, summary, question, body, options, Collections.<String>emptyList(), null);
    }

    private Reply(long id, String kind, long at, char mark, String title, String summary, String question, String body, List<String> options,
                  List<String> notes, String conv) {
        this(id, kind, at, mark, title, summary, question, body, options, notes, conv, false);
    }

    private Reply(long id, String kind, long at, char mark, String title, String summary, String question, String body, List<String> options,
                  List<String> notes, String conv, boolean other) {
        this.other = other;
        this.id = id;
        this.kind = kind;
        this.at = at;
        this.mark = mark;
        this.title = title;
        this.summary = summary;
        this.question = question;
        this.body = body;
        this.options = options;
        this.notes = notes;
        this.conv = conv;
    }

    /** i 番のボタンの注釈（無ければ ""）。 */
    public String note(int i) {
        return i >= 0 && i < notes.size() ? notes.get(i) : "";
    }

    /** 注釈が 1 つでもあるか。 */
    public boolean hasNotes() {
        for (String n : notes) if (!n.trim().isEmpty()) return true;
        return false;
    }

    /** アプリの会話に見当たらない（サーバーが「-」と言った）＝会話のパネルにはボタンが出ないカード。 */
    public boolean noConv() {
        return "".equals(conv);
    }

    /** サーバーの添え（meta の答え {番号, 会話, 注釈}）を付けたカード。番号が違う・ボタンの数と注釈の数が違えば元のまま。 */
    public Reply withMeta(Object[] meta) {
        if (meta == null || (Long) meta[0] != id) return this;
        @SuppressWarnings("unchecked")
        List<String> n = (List<String>) meta[2];
        if (n.size() != options.size()) return this;
        return new Reply(id, kind, at, mark, title, summary, question, body, options, n, (String) meta[1], other);
    }

    /** サーバーの「rother <番号>」を受けたカード（番号が違えば元のまま・ボタンの無いカードには付けない）。meta の後に呼んでも前に呼んでも印を落とさない。 */
    public Reply withOther(Long otherId) {
        if (otherId == null || otherId != id || other || options.isEmpty()) return this;
        return new Reply(id, kind, at, mark, title, summary, question, body, options, notes, conv, true);
    }

    /** 「rother <番号>」→ 番号（形が違えば null）。 */
    public static Long otherId(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 2 || !p[0].equals("rother") || !NUM.matcher(p[1]).matches()) return null;
        return Long.parseLong(p[1]);
    }

    /**
     * 「rmeta <番号> <会話のカードの番号|-|?> <ボタンごとの注釈 0〜4>」（注釈は base64url・空は「.」）→ {番号, 会話（""＝無い・null＝分からない）, 注釈}。
     * 形が違えば null（そのカードは今まで通り）。
     */
    public static Object[] meta(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length < 3 || p.length > 3 + MAX_OPTIONS || !p[0].equals("rmeta") || !NUM.matcher(p[1]).matches()) return null;
        String conv;
        if (p[2].equals("-")) conv = "";
        else if (p[2].equals("?")) conv = null;
        else if (p[2].matches("local_[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")) conv = p[2];
        else return null;
        List<String> notes = new ArrayList<>();
        for (int i = 3; i < p.length; i++) {
            String t = text(p[i]);
            if (t == null) return null;
            notes.add(t);
        }
        return new Object[]{Long.parseLong(p[1]), conv, Collections.unmodifiableList(notes)};
    }

    /** 「reply …」の本文（印は外した物）。形が違えば null。 */
    public static Reply parse(String line) {
        if (line == null) return null;
        String[] p = line.split(" ", -1);
        if (p.length < 9 || p.length > 9 + MAX_OPTIONS || !p[0].equals("reply") || !NUM.matcher(p[1]).matches()
                || !KIND.matcher(p[2]).matches() || !NUM.matcher(p[3]).matches() || !MARK.matcher(p[4]).matches()) return null;
        String title = text(p[5]), summary = text(p[6]), question = text(p[7]), body = text(p[8]);
        if (title == null || summary == null || question == null || body == null) return null;
        List<String> opts = new ArrayList<>();
        for (int i = 9; i < p.length; i++) {
            String o = text(p[i]);
            if (o == null || o.isEmpty()) return null;
            opts.add(o);
        }
        if (REPLY.equals(p[2]) && !opts.isEmpty()) return null;
        return new Reply(Long.parseLong(p[1]), p[2], Long.parseLong(p[3]), p[4].charAt(0), title, summary, question, body,
                Collections.unmodifiableList(opts));
    }

    /** 「replies <番号…>」「replies -」→ 番号の並び（形が違えば null）。 */
    public static long[] order(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length < 2 || !p[0].equals("replies") || p.length - 1 > MAX_LIST) return null;
        if (p.length == 2 && p[1].equals("-")) return new long[0];
        long[] out = new long[p.length - 1];
        for (int i = 1; i < p.length; i++) {
            if (!NUM.matcher(p[i]).matches()) return null;
            out[i - 1] = Long.parseLong(p[i]);
        }
        return out;
    }

    /** 「said <番号> <語>」→ {番号, 語}（形が違えば null）。 */
    public static Object[] said(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 3 || !p[0].equals("said") || !NUM.matcher(p[1]).matches() || !p[2].matches("[a-z]{1,12}")) return null;
        return new Object[]{Long.parseLong(p[1]), p[2]};
    }

    /** 「hinted <語>」→ 語（形が違えば null）。 */
    public static String hinted(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 2 || !p[0].equals("hinted") || !p[1].matches("[a-z]{1,12}")) return null;
        return p[1];
    }

    /** 空の「送る」（灰色の候補）の訳の字（帯に出す）。候補の訳でない語は say と同じ。 */
    public static String hintSay(String code) {
        if ("ok".equals(code)) return Msg.t("words.csay_gray");
        if ("nohint".equals(code)) return Msg.t("rep.nohint");
        if ("notfront".equals(code)) return Msg.t("rep.notfront");
        if ("unsafe".equals(code)) return Msg.t("rep.unsafe");
        if ("noq".equals(code)) return Msg.t("rep.noq");
        // 書くパネルでは「前の画面が会話でない（新しい会話の画面など）・ウィンドウが2つ」も nosession。error は送った後のこともある
        if ("nosession".equals(code)) return Msg.t("rep.nosession");
        if ("error".equals(code)) return Msg.t("rep.error");
        return say(code);
    }

    /** 送った候補の頭の字数（UTF-16・サーバーの HINT_HEAD・切った時だけ末尾に …）。 */
    public static final int HINT_HEAD = 20;

    /** 「hinttext <base64url>」→ 送った候補の頭（空・長い・制御の字・改行・壊れた字は null）。 */
    public static String hintText(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 2 || !p[0].equals("hinttext") || p[1].length() > 128) return null;
        String t = text(p[1]);
        if (t == null || t.isEmpty() || t.length() - (t.endsWith("…") ? 1 : 0) > HINT_HEAD) return null;
        // 書式の字（FORMAT＝右から左・方向を囲む・タグの字等で帯の字を偽れる）も断る（サーバーの hint_head と同じ）
        for (int i = 0; i < t.length(); ) {
            int c = t.codePointAt(i);
            if (Character.isISOControl(c) || Character.getType(c) == Character.FORMAT || c == 0x2028 || c == 0x2029
                    || c == 0xFFFD) return null;   // FFFD＝UTF-8 でなかった
            i += Character.charCount(c);
        }
        return t;
    }

    /** 空の「送る」の訳の字に、送った候補の頭（head・無ければ今まで通り）を付ける＝送れた（ok）時だけ。 */
    public static String hintSay(String code, String head) {
        if (!"ok".equals(code) || head == null || head.isEmpty()) return hintSay(code);
        return hintSay(code) + ": " + head;
    }

    private static String text(String s) {
        if (!B64.matcher(s).matches()) return null;
        if (s.equals(".")) return "";
        try {
            return new String(Base64.getUrlDecoder().decode(s), StandardCharsets.UTF_8);
        } catch (IllegalArgumentException e) {
            return null;
        }
    }

    /** 中身の印（同じ番号のまま書き直されたカード・❓ になったカードを、済みにしたカードと見分ける）。 */
    public int sig() {
        // 新3: Bluetooth の道は本文を 1500 字で切って送る＝本文は頭の 1000 字だけ（道が替わっても同じ印）
        int h = java.util.Arrays.hashCode(new Object[]{kind, at, title, summary, question, body.substring(0, Math.min(body.length(), 1000)), options});
        // 注釈が付いた・替わったカードも描き直す。注釈が 1 つも無いカード（新しいサーバーはボタンのあるカードに空の注釈の並びを付ける）は前の版と同じ印
        // （軽微: 空の並びで印を変えない＝済みにしたカード・書きかけのカードが替わったと見なさない）
        if (hasNotes()) h = 31 * h + notes.hashCode();
        return other ? 31 * h + 1 : h;   // 自分の言葉を受ける印が付いた・消えたカードも描き直す（付かないカードは前の版と同じ印）
    }

    /** 出せない（3 時間を過ぎた）。now はスマホの時計（PC と ±30 秒までずれてよい）。 */
    public boolean stale(long now) {
        return now - at > MAX_AGE_MS;
    }

    /** ボタンを押せる（ボタンがあり、出してから 30 分＝Choice.MAX_AGE_MS の内）。 */
    public boolean buttonsLive(long now) {
        return !options.isEmpty() && now - at <= Choice.MAX_AGE_MS;
    }

    public boolean isAsk() {
        return ASK.equals(kind);
    }

    /** 利用者の返事が要る（判断の箱・4択のボタンがある・会話の名前に ❓）。足し 8 の一覧で上に並べる。 */
    public boolean needsAnswer() {
        return !options.isEmpty() || title.contains("❓");
    }

    /**
     * 一覧の並び＝返事が要る物を上に・新しい順、読むだけの返事（箱の無い本文）はその下に新しい順。
     * サーバーの並び（新しい順）を崩さずに分ける。
     */
    public static List<Reply> sortForList(List<Reply> in) {
        List<Reply> ask = new ArrayList<>(), read = new ArrayList<>();
        for (Reply r : in) (r.needsAnswer() ? ask : read).add(r);
        java.util.Comparator<Reply> newer = new java.util.Comparator<Reply>() {
            public int compare(Reply a, Reply b) {
                return Long.compare(b.id, a.id);
            }
        };
        Collections.sort(ask, newer);
        Collections.sort(read, newer);
        ask.addAll(read);
        return ask;
    }

    // ---- 欄と送り方

    /**
     * ボタンを押した: ボタンの言葉を欄の頭に入れる。前に入れたボタンの言葉（prev）が頭にあればそれと入れ替え、無ければ頭に足す
     * （後ろに字があれば改行で分ける）。返すのは新しい欄の字。
     */
    public static String withLabel(String field, String prev, String label) {
        String f = field == null ? "" : field;
        if (prev != null && !prev.isEmpty() && f.startsWith(prev)) f = f.substring(prev.length());
        else if (!f.isEmpty() && !f.startsWith("\n")) f = "\n" + f;
        if (f.trim().isEmpty()) f = "";
        return label + f;
    }

    /** 送り方: SAY＝文を送る（n は頭に入れたボタンの番号か -1）・NOADD＝4択に言葉を足した（送らない）・EMPTY＝空。 */
    public static final int SAY = 0, NOADD = 1, EMPTY = 2;

    /**
     * 欄の字を送る前にそろえる: 改行は \n に・タブは空白に・ほかの制御の字（貼った字の \u000B 等）は落とす
     * （サーバーの say_unsafe が断る＝違う訳になる）・行の後ろの空白と前後の空行を落とす。
     */
    public static String clean(String s) {
        if (s == null) return "";
        String u = s.replace("\r\n", "\n").replace('\r', '\n').replace('\t', ' ');
        StringBuilder c = new StringBuilder(u.length());
        for (int i = 0; i < u.length(); i++) {
            char ch = u.charAt(i);
            if (ch == '\n' || ch >= 0x20 && ch != 0x7F) c.append(ch);
        }
        String t = c.toString();
        StringBuilder b = new StringBuilder();
        for (String ln : t.split("\n", -1)) {
            int e = ln.length();
            while (e > 0 && Character.isWhitespace(ln.charAt(e - 1))) e--;
            if (b.length() > 0) b.append('\n');
            b.append(ln, 0, e);
        }
        String r = b.toString();
        int i = 0, j = r.length();
        while (i < j && r.charAt(i) == '\n') i++;
        while (j > i && r.charAt(j - 1) == '\n') j--;
        return r.substring(i, j);
    }

    /** {送り方, ボタンの番号}。text は clean した物。inserted＝頭に入れたボタンの番号（無ければ -1・欄の頭がその言葉でなくなっていれば無し扱い）。 */
    public int[] plan(String text, int inserted) {
        if (text == null || text.trim().isEmpty()) return new int[]{EMPTY, -1};
        int n = inserted >= 0 && inserted < options.size() && text.startsWith(options.get(inserted)) ? inserted : -1;
        if (n < 0) {   // 押さずに書いた・押した後に入れ替えた: 欄がボタンの言葉そのものならその番号
            for (int i = 0; i < options.size(); i++) if (text.equals(options.get(i))) n = i;
        }
        if (isAsk() && !other && !(n >= 0 && text.equals(options.get(n)))) return new int[]{NOADD, -1};   // 自分の言葉を受ける問い（other）はボタンの外の字も送れる
        return new int[]{SAY, n};
    }

    /** say の行（印の前まで）。 */
    public String sayLine(String text, int n) {
        String b = Base64.getUrlEncoder().withoutPadding().encodeToString(text.getBytes(StandardCharsets.UTF_8));
        return "say " + id + " " + (n >= 0 ? String.valueOf(n) : "-") + " " + b;   // 以前の b は Out.say が付ける（サーバーの caps を見て）
    }

    /**
     * 右下の「💬」のカードはやめ、
     * 数は「会話」のボタンの右上に {朱＝返事が要る数, 灰＝読むだけの数}。n＝今出せるカードの数・asks＝そのうち返事が要る数。合わなければ出さない。
     */
    public static int[] tabNums(int n, int asks) {
        if (n < 0 || asks < 0 || asks > n) return new int[]{0, 0};
        return new int[]{asks, n - asks};
    }

    /** ボタンの丸の字（0 以下は null＝描かない・99 で止める）。 */
    public static String badgeText(int n) {
        return n <= 0 ? null : String.valueOf(Math.min(n, 99));
    }

    /** 「会話」のボタンを押した時の行き先。 */
    public static final int TAB_CONV = 0, TAB_REPLIES = 1, TAB_WHY = 2;

    /** conv＝会話のパネルが使える（見るだけの間は押せば切って開く）・replies＝今出せる返事のカードの数。 */
    public static int tabAction(boolean conv, int replies) {
        if (conv) return TAB_CONV;
        return replies > 0 ? TAB_REPLIES : TAB_WHY;
    }

    /**
     * 会話の一覧の一番下の畳んだ行（押すと返事のパネルの一覧）。reads＝読むだけのカード・lone＝会話のパネルにボタンが出ない返事の要るカード。
     * どちらも無ければ null（行を出さない）。
     */
    public static String foldRow(int reads, int lone) {
        if (reads <= 0 && lone <= 0) return null;
        if (lone <= 0) return Msg.t("rep.fold_reads", "n", String.valueOf(reads));
        return Msg.t("rep.fold_lone", "n", String.valueOf(lone)) + (reads > 0 ? Msg.t("usage.sep") + Msg.t("rep.fold_reads_part", "n", String.valueOf(reads)) : "") + " ▸";
    }

    /**
     * 返事のパネルの書きかけ（欄の字）を残すか。seenPc・seenGen＝画面が前に見た相手の PC の印（draftPc）と担当の「PC を替えた数」、
     * nowPc・nowGen＝今の物、sameSvc＝前に見た時と同じ担当（RemoteService）か。PC の id が違えば捨てる（番号は PC ごとの続き番号）。
     * 同じ担当の中で数が進んだ（1台目の中身が替わった等＝id は同じ main）時も捨てる。担当が作り直された時（裏へ回って止まった＝数は 0 から）は
     * 数を比べない＝同じ PC なら残す。seenPc＝null（まだ見ていない）は残す。
     */
    public static boolean keepDraft(String seenPc, String nowPc, boolean sameSvc, int seenGen, int nowGen) {
        if (seenPc == null) return true;
        if (!seenPc.equals(nowPc)) return false;
        return !sameSvc || seenGen == nowGen;
    }

    /**
     * 書きかけを比べる時の相手の PC の印。1台目は id が いつも main＝中身（⚙ で別の PC を 1台目にする・USB の pair で
     * 書き替わる）が替わっても同じになるので、1台目の証明書の値も足す。2台目からは id のまま。
     */
    public static String draftPc(String id, String mainPin) {
        return PcStore.MAIN.equals(id) ? PcStore.MAIN + ":" + (mainPin == null ? "" : mainPin) : id;
    }

    /** 1台目の証明書の値が替わったか（USB の pair 等＝担当はパネルの様子・書きかけを捨てる）。null 同士は同じ。 */
    public static boolean pinChanged(String before, String now) {
        return before == null ? now != null : !before.equals(now);
    }

    /** 控え（Bundle）から書きかけを戻してよいか。相手の PC の控えが無ければ捨てる（分からない＝別の会話へ送らない方へ）。 */
    public static boolean keepSaved(String savedPc, String nowPc, boolean sameSvc, int savedGen, int nowGen) {
        return savedPc != null && keepDraft(savedPc, nowPc, sameSvc, savedGen, nowGen);
    }

    /** ⚙「送った後の画面」の名前（0＝今の会話のまま＝既定・1＝前の会話へ戻す）。 */
    public static final String[] AFTER_NAMES = {"今の会話のまま", "前の会話へ戻す"};

    /** ⚙ の値（知らない値は既定の 0）。 */
    public static int clampAfter(int v) {
        return v == 1 ? 1 : 0;
    }

    /** 送れない字（サーバーの say_unsafe と同じ）: 空・頭が @ / ! （PC の欄では候補・命令になる）。改行の外の制御の字は clean で落とす。 */
    public static boolean unsafe(String text) {
        String s = text == null ? "" : text.trim();
        if (s.isEmpty()) return true;
        char c = s.charAt(0);
        return c == '@' || c == '/' || c == '!' || c == '＠' || c == '／' || c == '！';
    }

    /** 訳の語 → 結果の帯の字。 */
    public static String say(String code) {
        if ("ok".equals(code)) return Msg.t("words.csay_ok");
        if ("gone".equals(code)) return Msg.t("words.said_gone");
        if ("old".equals(code)) return Msg.t("words.said_old");
        if ("noadd".equals(code)) return Msg.t("words.said_noadd");
        if ("noq".equals(code)) return Msg.t("words.said_noq");
        if ("unsafe".equals(code)) return Msg.t("words.said_unsafe");
        if ("nosent".equals(code)) return Msg.t("words.csay_nosent");
        return Choice.say(code, "");
    }

    // ---- 色（区切り線の四角＝状態の色・帯の塗りと上の字）

    /** 帯の塗り（明るい画面・暗い画面で同じ）。無し（-）は 0。 */
    public static int markColor(char m) {
        switch (m) {
            case 'g': return 0xFF2E7D32;   // 済み
            case 'b': return 0xFF1E63B5;   // 返事待ち・判断待ち
            case 'y': return 0xFFE8B500;   // 注意・未確認あり
            case 'o': return 0xFFE67E00;   // 作業中・途中経過
            case 'r': return 0xFFC62828;   // 失敗・止まった
            case 'p': return 0xFF6A3FA0;   // 報告・一覧・候補
            case 'n': return 0xFF7A5230;
            case 'w': return 0xFF8A8A8A;   // どれでもない
            case 'k': return 0xFF333333;
            default: return 0;
        }
    }

    /** 帯の上の字: 白が基本・白とのコントラスト比が 3.0 未満の明るい帯（黄・橙）は濃い字（「色の帯の上の字」）。 */
    public static int markText(char m) {
        int c = markColor(m);
        return c == 0 || contrast(0xFFFFFFFF, c) >= 3.0 ? 0xFFFFFFFF : 0xFF1A1A1A;
    }

    public static double luminance(int argb) {
        double r = lin((argb >> 16) & 0xFF), g = lin((argb >> 8) & 0xFF), b = lin(argb & 0xFF);
        return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    }

    private static double lin(int v) {
        double c = v / 255.0;
        return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
    }

    public static double contrast(int a, int b) {
        double la = luminance(a), lb = luminance(b);
        return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
    }
}
