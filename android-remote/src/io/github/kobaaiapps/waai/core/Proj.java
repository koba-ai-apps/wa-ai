package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.Collection;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.regex.Pattern;

/**
 * 会話の一覧の「プロジェクト別」の分け方の元（Android に依らない・試験あり）。
 * 計画の正は{@code }・行の形の正は {@code pc-remote/README.md} の「手で分けるプロジェクト」。
 * <ul>
 * <li>サーバー → スマホ（署名つき・{@code proj 1} を言った接続だけ）: {@code projs begin <版>}・{@code pj <id> <順> <名前b64>}・{@code pa <lid> <id>}・{@code projs end <版>}（全部）／
 *     変わった時は差の行の最後に版を付ける＝{@code pj … <版>}・{@code pjx <id> <版>}・{@code pa <lid> <id|-> <版>}／版のない {@code pa}＝一覧に新しく出た会話・外れた会話の今の値。
 *     {@code projd <n> <語> [<id>]}＝命令の訳。</li>
 * <li>スマホ → サーバー: {@code proj 1}・{@code projs get}・{@code proj <n> new|ren|up|down|del|move|moveto …}（形の外はサーバーが接続ごと断る＝組み立ては必ずここを通す）。</li>
 * <li>種類（Claude・Codex・Antigravity・ACP・裏・CLI・Orca）ごとの分岐は無い＝一覧に出るカードならどれでも入れられる。</li>
 * </ul>
 */
public final class Proj {
    private Proj() {
    }

    /** サーバーの caps の語・スマホが接続ごとに 1 回言う語・全部を取り直す語。 */
    public static final String CAP = "proj", CMD_ON = "proj 1", CMD_GET = "projs get";
    /** プロジェクトの群を手で並べ替える命令 {@code proj <n> order <版> <id1>,<id2>,…} を受ける。 */
    public static final String CAP_ORDER = "projo";
    /** サーバー・caps {@code projpin}: ピン留めを番号 {@code pin} の 1 つのプロジェクトとして扱う（命令 {@code proj <n> pin|unpin <lid>}）。 */
    public static final String CAP_PIN = "projpin", PIN_ID = "pin";
    /** 名前の字数（コードポイント）・プロジェクトの数・入れた会話の数（サーバーと同じ上限）。 */
    public static final int NAME_MAX = 40, PROJECTS_MAX = 100, ASSIGN_MAX = 5000;
    /** 未分類の群の鍵（{@code mp:-}）・プロジェクトの群の鍵の頭。 */
    public static final String NONE = "-", KEY_NONE = "mp:-", KEY_HEAD = "mp:";
    public static String NONE_NAME() {
        return Msg.t("proj.none");
    }

    /** 番号がピン留めの群（{@code pin}）か。 */
    public static boolean isPin(String id) {
        return PIN_ID.equals(id);
    }

    /** ピン留めの群の表示名（日本語「ピン留め」・英語「Pinned」）。 */
    public static String PIN_GROUP_NAME() {
        return Msg.t("proj.pinned_group");
    }

    /** プロジェクトの表示名（番号 {@code pin} は言語の表から取る）。 */
    public static String displayName(Project pj) {
        return pj == null ? "" : isPin(pj.id) ? PIN_GROUP_NAME() : pj.name;
    }

    private static final Pattern ID = Pattern.compile("[A-Za-z0-9_-]{1,32}");
    private static final Pattern NUM = Pattern.compile("\\d{1,9}");
    private static final Pattern VER = Pattern.compile("\\d{1,15}");
    private static final Pattern ORDER = Pattern.compile("-?\\d{1,9}");
    private static final Pattern WORD = Pattern.compile("[a-z]{1,12}");

    // ---- 行（サーバー → スマホ）

    /** サーバーの 1 行（形の正しい物だけ）。kind は下の定数・使わない欄は null／-1。 */
    public static final class Ev {
        public static final int BEGIN = 0, END = 1, PJ = 2, PJX = 3, PA = 4, DONE = 5;
        public final int kind;
        /** 版（版のない行は -1）。 */
        public final long ver;
        /** pj・pjx＝プロジェクトの番号・pa＝割り当て先（null＝未分類）・projd＝作った（入れた）プロジェクトの番号（無ければ null）。 */
        public final String id;
        /** pa＝会話の番号。 */
        public final String lid;
        public final int order;
        public final String name;
        /** projd＝命令の番号・語。 */
        public final int n;
        public final String word;

        Ev(int kind, long ver, String id, String lid, int order, String name, int n, String word) {
            this.kind = kind;
            this.ver = ver;
            this.id = id;
            this.lid = lid;
            this.order = order;
            this.name = name;
            this.n = n;
            this.word = word;
        }
    }

    /** この行は手で分けるプロジェクトの行か（頭だけ）。 */
    public static boolean isLine(String l) {
        return l != null && (l.startsWith("projs ") || l.startsWith("pj ") || l.startsWith("pjx ") || l.startsWith("pa ") || l.startsWith("projd "));
    }

    /** 署名を外した 1 行 → 行。形の外・範囲外は null。 */
    public static Ev parse(String body) {
        String[] p = body == null ? new String[0] : body.split(" ", -1);
        if (p.length < 2) return null;
        try {
            switch (p[0]) {
                case "projs":
                    if (p.length == 3 && (p[1].equals("begin") || p[1].equals("end")) && VER.matcher(p[2]).matches()) {
                        return new Ev(p[1].equals("begin") ? Ev.BEGIN : Ev.END, Long.parseLong(p[2]), null, null, 0, null, 0, null);
                    }
                    return null;
                case "pj": {
                    if ((p.length != 4 && p.length != 5) || !ID.matcher(p[1]).matches() || p[1].equals(NONE) || !ORDER.matcher(p[2]).matches()) return null;
                    long ver = -1;
                    if (p.length == 5) {
                        if (!VER.matcher(p[4]).matches()) return null;
                        ver = Long.parseLong(p[4]);
                    }
                    String raw = Conv.text(p[3]);
                    if (raw == null) return null;
                    // サーバーが確かめた名前＝字の判断の違い（新しい文字）で落とさない。掃除で空になる時だけ代わりの字
                    String nm = ListGroup.clean(raw, NAME_MAX);
                    return new Ev(Ev.PJ, ver, p[1], null, Integer.parseInt(p[2]), nm.isEmpty() ? Msg.t("conv.untitled") : nm, 0, null);
                }
                case "pjx": {
                    if ((p.length != 2 && p.length != 3) || !ID.matcher(p[1]).matches()) return null;
                    long ver = -1;
                    if (p.length == 3) {
                        if (!VER.matcher(p[2]).matches()) return null;
                        ver = Long.parseLong(p[2]);
                    }
                    return new Ev(Ev.PJX, ver, p[1], null, 0, null, 0, null);
                }
                case "pa": {
                    if ((p.length != 3 && p.length != 4) || !Conv.isLid(p[1]) || !ID.matcher(p[2]).matches()) return null;
                    long ver = -1;
                    if (p.length == 4) {
                        if (!VER.matcher(p[3]).matches()) return null;
                        ver = Long.parseLong(p[3]);
                    }
                    return new Ev(Ev.PA, ver, p[2].equals(NONE) ? null : p[2], p[1], 0, null, 0, null);
                }
                case "projd": {
                    if ((p.length != 3 && p.length != 4) || !NUM.matcher(p[1]).matches() || !WORD.matcher(p[2]).matches()) return null;
                    if (p.length == 4 && !ID.matcher(p[3]).matches()) return null;
                    return new Ev(Ev.DONE, -1, p.length == 4 ? p[3] : null, null, 0, null, Integer.parseInt(p[1]), p[2]);
                }
                default:
                    return null;
            }
        } catch (NumberFormatException e) {
            return null;
        }
    }

    // ---- 名前

    public static String NAME_EMPTY() {
        return Msg.t("proj.name_empty");
    }
    public static String NAME_LONG() {
        return Msg.t("proj.name_long", "n", String.valueOf(NAME_MAX));
    }

    /** 打った名前の掃除（制御の字・書式の字・未割り当ての字・行の区切りを除き、前後の空白を落とす・字数では切らない）。 */
    public static String cleanName(String raw) {
        return raw == null ? "" : ListGroup.clean(raw, Integer.MAX_VALUE);
    }

    /** 掃除した名前の訳（使えれば null）。 */
    public static String nameError(String cleaned) {
        if (cleaned == null || cleaned.isEmpty()) return NAME_EMPTY();
        if (cleaned.codePointCount(0, cleaned.length()) > NAME_MAX) return NAME_LONG();
        return null;
    }

    private static String b64(String name) {
        return java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(name.getBytes(java.nio.charset.StandardCharsets.UTF_8));
    }

    private static boolean idOk(String id) {
        return id != null && ID.matcher(id).matches();
    }

    // ---- 命令の組み立て（スマホ → サーバー・形の外は null＝送らない）

    /** {@code proj <n> new <名前b64> [<lid>]}。 */
    public static String newLine(int n, String name, String lid) {
        String c = cleanName(name);
        if (n < 1 || nameError(c) != null || lid != null && !Conv.isLid(lid)) return null;
        return "proj " + n + " new " + b64(c) + (lid == null ? "" : " " + lid);
    }

    /** {@code proj <n> ren <id> <名前b64>}。 */
    public static String renLine(int n, String id, String name) {
        String c = cleanName(name);
        if (n < 1 || !idOk(id) || nameError(c) != null) return null;
        return "proj " + n + " ren " + id + " " + b64(c);
    }

    /** {@code proj <n> up|down|del <id>}。 */
    public static String idLine(int n, String verb, String id) {
        if (n < 1 || !idOk(id) || !(verb.equals("up") || verb.equals("down") || verb.equals("del"))) return null;
        return "proj " + n + " " + verb + " " + id;
    }

    /** {@code proj <n> move <lid> <id|->}（id が null＝未分類へ戻す）。 */
    public static String moveLine(int n, String lid, String id) {
        if (n < 1 || !Conv.isLid(lid) || id != null && !idOk(id)) return null;
        return "proj " + n + " move " + lid + " " + (id == null ? NONE : id);
    }

    /** {@code proj <n> pin|unpin <lid>}（caps {@code projpin} のサーバーだけ）。 */
    public static String pinLine(int n, String lid, boolean on) {
        if (n < 1 || !Conv.isLid(lid)) return null;
        return "proj " + n + " " + (on ? "pin" : "unpin") + " " + lid;
    }

    /** 「proj … pin|unpin …」としてサーバーが受ける形か（Out の門が使う・caps に projpin のサーバーだけ）。 */
    public static boolean isPinCommand(String line) {
        if (line == null) return false;
        String[] p = line.split(" ", -1);
        return p.length == 4 && p[0].equals("proj") && NUM.matcher(p[1]).matches() && Integer.parseInt(p[1]) >= 1
                && (p[2].equals("pin") || p[2].equals("unpin")) && Conv.isLid(p[3]);
    }

    /** {@code proj <n> moveto <lid> <名前b64>}（その名前が無ければサーバーが作って入れる）。 */
    public static String movetoLine(int n, String lid, String name) {
        String c = cleanName(name);
        if (n < 1 || !Conv.isLid(lid) || nameError(c) != null) return null;
        return "proj " + n + " moveto " + lid + " " + b64(c);
    }

    /**
     * {@code proj <n> order <版> <id1>,<id2>,…}。id の集まりが今のプロジェクトの集まりとちょうど同じ時だけサーバーが受ける
     * （足りない・余る・重なる＝bad）。版が今と違えば stale。形の外（重なり・空・上限超え・字の外）は組まない（null）。
     */
    public static String orderLine(int n, long ver, List<String> ids) {
        if (n < 1 || ver < 0 || ver > 999_999_999_999L || ids == null || ids.isEmpty() || ids.size() > PROJECTS_MAX) return null;
        Set<String> seen = new HashSet<>();
        StringBuilder b = new StringBuilder("proj ").append(n).append(" order ").append(ver).append(' ');
        for (int i = 0; i < ids.size(); i++) {
            String id = ids.get(i);
            if (!idOk(id) || id.equals(NONE) || !seen.add(id)) return null;
            b.append(i > 0 ? "," : "").append(id);
        }
        return b.toString();
    }

    /** 「proj … order …」としてサーバーが受ける形か（Out の門が使う・caps に projo のサーバーだけ）。 */
    public static boolean isOrderCommand(String line) {
        if (line == null) return false;
        String[] p = line.split(" ", -1);
        if (p.length != 5 || !p[0].equals("proj") || !NUM.matcher(p[1]).matches() || !p[2].equals("order")
                || !VER.matcher(p[3]).matches() || p[3].length() > 12) return false;
        String[] ids = p[4].split(",", -1);
        if (ids.length < 1 || ids.length > PROJECTS_MAX) return false;
        Set<String> seen = new HashSet<>();
        for (String id : ids) if (!idOk(id) || id.equals(NONE) || !seen.add(id)) return false;
        return true;
    }

    /** {@code proj <n> arch|unarch <lid>}。 */
    public static String archLine(int n, String verb, String lid) {
        if (n < 1 || !Conv.isLid(lid) || !(verb.equals("arch") || verb.equals("unarch"))) return null;
        return "proj " + n + " " + verb + " " + lid;
    }

    /** {@code proj <n> unarchp <名前b64|->}（name が null＝元のプロジェクトが無い会話をまとめて未分類へ）。 */
    public static String unarchpLine(int n, String name) {
        if (n < 1) return null;
        if (name == null) return "proj " + n + " unarchp " + NONE;
        String c = cleanName(name);
        if (nameError(c) != null) return null;
        return "proj " + n + " unarchp " + b64(c);
    }

    /** {@code proj <n> delall <id> <版>}（版＝端末が確かめた時の projects.json の版）。 */
    public static String delallLine(int n, String id, long ver) {
        if (n < 1 || !idOk(id) || ver < 0 || ver > 999_999_999_999L) return null;
        return "proj " + n + " delall " + id + " " + ver;
    }

    /** 「proj …」のアーカイブの命令としてサーバーが受ける形か（Out の門が使う・caps に arch のサーバーだけ）。 */
    public static boolean isArchCommand(String line) {
        if (line == null) return false;
        String[] p = line.split(" ", -1);
        if (p.length < 4 || !p[0].equals("proj") || !NUM.matcher(p[1]).matches()) return false;
        switch (p[2]) {
            case "arch":
            case "unarch":
                return p.length == 4 && Conv.isLid(p[3]);
            case "unarchp":
                return p.length == 4 && p[3].length() <= 1200 && !p[3].isEmpty();
            case "delall":
                return p.length == 5 && idOk(p[3]) && VER.matcher(p[4]).matches() && p[4].length() <= 12;
            default:
                return false;
        }
    }

    /** 「proj …」の行としてサーバーが受ける形か（Out の門が使う）。 */
    public static boolean isCommand(String line) {
        if (line == null) return false;
        if (line.equals(CMD_ON) || line.equals(CMD_GET)) return true;
        String[] p = line.split(" ", -1);
        if (p.length < 4 || !p[0].equals("proj") || !NUM.matcher(p[1]).matches()) return false;
        switch (p[2]) {
            case "new":
                return p.length == 4 || p.length == 5 && Conv.isLid(p[4]);
            case "ren":
                return p.length == 5 && idOk(p[3]);
            case "up":
            case "down":
            case "del":
                return p.length == 4 && idOk(p[3]);
            case "move":
                return p.length == 5 && Conv.isLid(p[3]) && idOk(p[4]);
            case "moveto":
                return p.length == 5 && Conv.isLid(p[3]);
            default:
                return false;
        }
    }

    // ---- 命令の訳

    /** 訳の語 → 画面の短い言葉（成功＝null＝黙る）。bad は名前の訳（名前を送った命令の時）＝命令の動詞が分かる時は {@link #wordText(String, String)}。 */
    public static String wordText(String word) {
        if (word == null || word.equals("ok")) return null;
        switch (word) {
            case "same":
                return Msg.t("proj.name_same");
            case "limit":
                return Msg.t("proj.w_limit", "n", String.valueOf(PROJECTS_MAX));
            case "gone":
                return Msg.t("proj.w_gone");
            case "bad":
                return Msg.t("proj.w_bad_name", "n", String.valueOf(NAME_MAX));
            default:
                return Msg.t("proj.bad_server_short");
        }
    }

    /** サーバーが bad を返した時、名前を送らなかった命令（up・down・del・move）の訳（bad は「このサーバーは proj を使えない」時にも返る＝名前のせいにしない）。 */
    public static String BAD_SERVER() {
        return Msg.t("proj.bad_server");
    }

    /** 命令の動詞つきの訳: bad は名前を送った命令（new・ren・moveto）だけ名前の訳、ほかは {@link #BAD_SERVER()}。それ以外の語は {@link #wordText(String)} と同じ。 */
    public static String wordText(String word, String verb) {
        if ("order".equals(verb)) {   // ok は黙る・stale（その間に別の端末が変えた）と bad（集まりが違う）は読み直して元の並びに戻す
            if (word == null || word.equals("ok")) return null;
            return Msg.t("stale".equals(word) ? "proj.order_stale" : "proj.order_bad");
        }
        if (Arch.isVerb(verb)) return Arch.wordText(word, verb);   // 会話のアーカイブの命令（成功も短く知らせる）
        if ("bad".equals(word) && !("new".equals(verb) || "ren".equals(verb) || "moveto".equals(verb))) return BAD_SERVER();
        return wordText(word);
    }

    /** 送れなかった時の訳。 */
    public static String DOWN() {
        return Msg.t("proj.down");
    }
    /** projo を言わないサーバー（並べ替えだけ使えない）の訳。 */
    public static String ORDER_OLD() {
        return Msg.t("proj.order_old");
    }
    /** 古いサーバーの訳。 */
    public static String OLD_SERVER() {
        return Msg.t("proj.old_server");
    }

    /** 頼んだ命令（番号で訳と結ぶ）。 */
    public static final class Cmd {
        public final int n;
        public final String verb, lid, id;

        Cmd(int n, String verb, String lid, String id) {
            this.n = n;
            this.verb = verb;
            this.lid = lid;
            this.id = id;
        }
    }

    /** 訳の扱い: text＝画面に出す短い言葉（無ければ null）・follow＝続けて送る行（new が same なら、その番号へ move）。 */
    public static final class Answer {
        public final Cmd cmd;
        public final String word, text, follow;

        Answer(Cmd cmd, String word, String text, String follow) {
            this.cmd = cmd;
            this.word = word;
            this.text = text;
            this.follow = follow;
        }
    }

    /** 頼んだ命令の控え（番号は 1 から・来ない訳で溜まらないよう古い物から捨てる）。主のスレッドだけで触る。 */
    public static final class Cmds {
        private static final int KEEP = 32;
        private final Map<Integer, Cmd> pending = new LinkedHashMap<>();
        private int next = 1;

        private int nextN() {
            int n = next;
            next = next >= 999_999_999 ? 1 : next + 1;
            return n;
        }

        private String keep(Cmd c, String line) {
            if (line == null) return null;
            pending.put(c.n, c);
            while (pending.size() > KEEP) pending.remove(pending.keySet().iterator().next());
            return line;
        }

        /** {@code new}（lid があれば作って入れる）。送る行（形の外は null）。 */
        public String create(String name, String lid) {
            int n = nextN();
            return keep(new Cmd(n, "new", lid, null), newLine(n, name, lid));
        }

        public String rename(String id, String name) {
            int n = nextN();
            return keep(new Cmd(n, "ren", null, id), renLine(n, id, name));
        }

        /** verb は up・down・del。 */
        public String byId(String verb, String id) {
            int n = nextN();
            return keep(new Cmd(n, verb, null, id), idLine(n, verb, id));
        }

        /** id が null＝未分類へ戻す。 */
        public String move(String lid, String id) {
            int n = nextN();
            return keep(new Cmd(n, "move", lid, id), moveLine(n, lid, id));
        }

        /** caps projpin: 会話をピン留めする（on）・外す（元のプロジェクトへ戻す）。 */
        public String pin(String lid, boolean on) {
            int n = nextN();
            return keep(new Cmd(n, on ? "pin" : "unpin", lid, null), pinLine(n, lid, on));
        }

        public String moveTo(String lid, String name) {
            int n = nextN();
            return keep(new Cmd(n, "moveto", lid, null), movetoLine(n, lid, name));
        }

        /** 全部の順を送る（ver＝持っている projects.json の版）。送る行（形の外は null）。 */
        public String order(long ver, List<String> ids) {
            int n = nextN();
            return keep(new Cmd(n, "order", null, null), orderLine(n, ver, ids));
        }

        /** 会話をアーカイブする。 */
        public String archive(String lid) {
            int n = nextN();
            return keep(new Cmd(n, "arch", lid, null), archLine(n, "arch", lid));
        }

        /** アーカイブから戻す（元のプロジェクトがあればそこへ）。 */
        public String unarchive(String lid) {
            int n = nextN();
            return keep(new Cmd(n, "unarch", lid, null), archLine(n, "unarch", lid));
        }

        /** 元のプロジェクト名でまとめて戻す（name が null＝元のプロジェクトが無い会話を未分類へ）。 */
        public String unarchiveProject(String name) {
            int n = nextN();
            return keep(new Cmd(n, "unarchp", null, null), unarchpLine(n, name));
        }

        /** プロジェクトを消して中の会話をアーカイブする（ver＝持っている projects.json の版）。 */
        public String deleteAll(String id, long ver) {
            int n = nextN();
            return keep(new Cmd(n, "delall", null, id), delallLine(n, id, ver));
        }

        /** サーバーの訳（projd）。頼んでいない番号なら null。 */
        public Answer answer(Ev ev) {
            if (ev == null || ev.kind != Ev.DONE) return null;
            Cmd c = pending.remove(ev.n);
            if (c == null) return null;
            // 同じ名前がもう有る: 「新しいプロジェクトへ移動」は、その番号へ入れ直す（作らずに入れる）
            if (c.verb.equals("new") && c.lid != null && "same".equals(ev.word) && ev.id != null) {
                String f = move(c.lid, ev.id);
                if (f != null) return new Answer(c, ev.word, null, f);
            }
            // 並べ替えが stale・bad: 全部を読み直す（元の並びへ戻す）＋短い知らせ
            if (c.verb.equals("order") && !"ok".equals(ev.word)) return new Answer(c, ev.word, wordText(ev.word, c.verb), CMD_GET);
            return new Answer(c, ev.word, wordText(ev.word, c.verb), null);
        }

        public void clear() {
            pending.clear();
        }

        public int size() {
            return pending.size();
        }
    }

    // ---- 持ち物

    /** プロジェクト 1 つ。 */
    public static final class Project {
        public final String id, name;
        public final int order;

        Project(String id, String name, int order) {
            this.id = id;
            this.name = name;
            this.order = order;
        }
    }

    /** 画面が群を作る間に変わらない写し。can＝サーバーが proj を言っている。 */
    public static final class Snap {
        public final boolean can, ready;
        /** 並びの順（順・番号）。 */
        public final List<Project> projects;
        /** 会話の番号 → プロジェクトの番号（入っていない会話は無い）。 */
        public final Map<String, String> assign;
        /** この写しの projects.json の版（「プロジェクトを削除して会話をアーカイブ」が確かめた時の版として送る・全部を受けていなければ -1）。 */
        public final long ver;

        public Snap(boolean can, boolean ready, List<Project> projects, Map<String, String> assign) {
            this(can, ready, projects, assign, -1);
        }

        public Snap(boolean can, boolean ready, List<Project> projects, Map<String, String> assign, long ver) {
            this.can = can;
            this.ready = ready;
            this.projects = projects;
            this.assign = assign;
            this.ver = ver;
        }

        public static final Snap NONE_YET = new Snap(false, false, Collections.<Project>emptyList(), Collections.<String, String>emptyMap());

        public Project project(String id) {
            for (Project p : projects) if (p.id.equals(id)) return p;
            return null;
        }

        /**
         * 落とした順で見せるための写し（ids の順に 0,1,2…の order を振る・知らない id は捨て、ids に無いプロジェクトは後ろに元の順で付ける）。
         * ピン留めの群（{@code pin}）があればいつも先頭に残す。サーバーの答えが来るまでの仮の見せ方＝版・割り当ては今のまま。
         */
        public Snap reordered(List<String> ids) {
            List<Project> out = new ArrayList<>();
            Set<String> used = new HashSet<>();
            Project pin = project(PIN_ID);
            if (pin != null && used.add(PIN_ID)) out.add(new Project(pin.id, pin.name, 0));
            if (ids != null) for (String id : ids) {
                Project p = project(id);
                if (p != null && used.add(id)) out.add(new Project(p.id, p.name, out.size()));
            }
            for (Project p : projects) if (used.add(p.id)) out.add(new Project(p.id, p.name, out.size()));
            return new Snap(can, ready, Collections.unmodifiableList(out), assign, ver);
        }

        /** 「プロジェクトへ移動」や並べ替えに出すプロジェクト（番号 {@code pin} を除く）。 */
        public List<Project> moveTargets() {
            List<Project> out = new ArrayList<>();
            for (Project p : projects) if (!isPin(p.id)) out.add(p);
            return Collections.unmodifiableList(out);
        }

        /** サーバー側でピン留め中の会話の番号（割り当て先が {@code pin} で、プロジェクト {@code pin} がある物）。 */
        public Set<String> pinnedLids() {
            Set<String> out = new HashSet<>();
            if (project(PIN_ID) == null) return out;
            for (Map.Entry<String, String> e : assign.entrySet()) {
                if (PIN_ID.equals(e.getValue())) out.add(e.getKey());
            }
            return out;
        }

        /** その会話がサーバー側でピン留め中か。 */
        public boolean isPinned(String lid) {
            return isPin(projectOf(lid));
        }

        /** そのプロジェクトに入っている会話の数（一覧で隠れている会話も含む＝プロジェクトを削除して会話をアーカイブする時の件数）。 */
        public int countOf(String id) {
            if (id == null || project(id) == null) return 0;
            int n = 0;
            for (String v : assign.values()) if (id.equals(v)) n++;
            return n;
        }

        /** 会話が入っているプロジェクトの番号（無い・消えたプロジェクトなら null＝未分類）。 */
        public String projectOf(String lid) {
            String id = assign.get(lid);
            return id != null && project(id) != null ? id : null;
        }
    }

    /**
     * ピン留め中の会話の番号の集合（判定の 1 か所）。サーバーが {@code projpin} を言えばサーバー側の割り当て（番号 {@code pin}）、
     * 言わなければ端末ごとの覚え（{@link Offline.Pins}）を使う。
     */
    public static Set<String> pinnedLids(boolean canPin, Snap snap, Offline.Pins local) {
        if (canPin) return snap == null ? Collections.<String>emptySet() : snap.pinnedLids();
        return local == null ? Collections.<String>emptySet() : local.lids();
    }

    /** その会話がピン留め中か（{@link #pinnedLids(boolean, Snap, Offline.Pins)} と同じ決め）。 */
    public static boolean isPinned(boolean canPin, Snap snap, Offline.Pins local, String lid) {
        if (lid == null) return false;
        if (canPin) return snap != null && snap.isPinned(lid);
        return local != null && local.has(lid);
    }

    /** {@link State#apply} の結果。 */
    public enum Res {
        /** 変わらない・読み飛ばした。 */
        NONE,
        /** 一覧の分け方が変わった（描き直す）。 */
        CHANGED,
        /** 版が飛んだ（{@code projs get} で取り直す）。 */
        RESYNC
    }

    /**
     * サーバーが言ったプロジェクトと割り当て（接続ごと・つなぎ直し・別の PC は {@link #clear}）。
     * 版: 持っている版 +1 か同じ版なら当てはめ・先へ飛んだら取り直し（RESYNC・取り直しの答えが来るまで版つきの行は読み飛ばす）・古ければ読み飛ばす。
     * 版のない pa は状態をそのまま当てはめる。全部（begin〜end）は end で一度に差し替える（途中の物は見せない）。
     */
    public static final class State {
        private long ver = -1;
        private boolean building, getPending;
        private final Map<String, Project> projects = new HashMap<>();
        private final Map<String, String> assign = new HashMap<>();
        private Map<String, Project> bp;
        private Map<String, String> ba;
        /** 前の見直し（retain）から後に来た割り当て（一覧が後から来ても捨てない）。 */
        private final Set<String> fresh = new HashSet<>();
        private int rev;

        private void bump() {
            rev++;
        }

        public synchronized Res apply(Ev e) {
            if (e == null) return Res.NONE;
            switch (e.kind) {
                case Ev.BEGIN:
                    building = true;
                    bp = new HashMap<>();
                    ba = new HashMap<>();
                    return Res.NONE;
                case Ev.END:
                    if (!building) return Res.NONE;
                    projects.clear();
                    projects.putAll(bp);
                    assign.clear();
                    assign.putAll(ba);
                    fresh.addAll(ba.keySet());
                    building = false;
                    getPending = false;
                    bp = null;
                    ba = null;
                    ver = e.ver;
                    bump();
                    return Res.CHANGED;
                case Ev.PJ:
                case Ev.PJX:
                case Ev.PA:
                    break;
                default:
                    return Res.NONE;
            }
            if (e.ver < 0) {   // 版のない行
                if (building) {
                    if (e.kind == Ev.PJ) {
                        if (bp.size() < PROJECTS_MAX || bp.containsKey(e.id)) bp.put(e.id, new Project(e.id, e.name, e.order));
                    } else if (e.kind == Ev.PA && e.id != null && (ba.size() < ASSIGN_MAX || ba.containsKey(e.lid))) {
                        ba.put(e.lid, e.id);
                    }
                    return Res.NONE;
                }
                return e.kind == Ev.PA ? setAssign(e.lid, e.id) : Res.NONE;   // 一覧に新しく出た・外れた会話の今の値
            }
            // 版つきの差の行
            if (building) return Res.NONE;
            if (getPending) return Res.NONE;   // 取り直しの答え（全部）が来れば、それが今の全部
            if (ver < 0 || e.ver > ver + 1) {
                getPending = true;
                return Res.RESYNC;
            }
            if (e.ver < ver) return Res.NONE;
            Res r = Res.NONE;
            switch (e.kind) {
                case Ev.PJ:
                    if (projects.size() < PROJECTS_MAX || projects.containsKey(e.id)) {
                        Project old = projects.get(e.id);
                        if (old == null || old.order != e.order || !old.name.equals(e.name)) {
                            projects.put(e.id, new Project(e.id, e.name, e.order));
                            r = Res.CHANGED;
                        }
                    }
                    break;
                case Ev.PJX:
                    if (projects.remove(e.id) != null) {
                        for (java.util.Iterator<Map.Entry<String, String>> it = assign.entrySet().iterator(); it.hasNext(); ) {
                            if (it.next().getValue().equals(e.id)) it.remove();
                        }
                        r = Res.CHANGED;
                    }
                    break;
                default:
                    r = setAssign(e.lid, e.id);
            }
            ver = e.ver;
            if (r == Res.CHANGED) bump();
            return r;
        }

        private Res setAssign(String lid, String id) {
            if (id == null) {
                if (assign.remove(lid) == null) return Res.NONE;
            } else {
                if (id.equals(assign.get(lid))) return Res.NONE;
                if (assign.size() >= ASSIGN_MAX && !assign.containsKey(lid)) return Res.NONE;
                assign.put(lid, id);
                fresh.add(lid);
            }
            bump();
            return Res.CHANGED;
        }

        /** 一覧が来た時に、一覧に無い会話の割り当てを捨てる（前の見直しから後に来た物は一度だけ残す＝pa が sessions より先に来ても失わない）。 */
        public synchronized void retain(Collection<Conv.Item> listed) {
            if (listed == null) return;
            Set<String> lids = new HashSet<>();
            for (Conv.Item it : listed) lids.add(it.lid);
            for (java.util.Iterator<String> it = assign.keySet().iterator(); it.hasNext(); ) {
                String k = it.next();
                if (!lids.contains(k) && !fresh.contains(k)) it.remove();
            }
            fresh.clear();
        }

        /** 全部忘れる（新しい接続・別の PC・つなげない時）。 */
        public synchronized void clear() {
            ver = -1;
            building = false;
            getPending = false;
            bp = null;
            ba = null;
            projects.clear();
            assign.clear();
            fresh.clear();
            bump();
        }

        /** 取り直しを頼めなかった（次の版つきの行でまた RESYNC を返す）。 */
        public synchronized void giveUpGet() {
            getPending = false;
        }

        public synchronized long ver() {
            return ver;
        }

        /** 変わるたびに上がる（一覧の描き直しの印）。 */
        public synchronized int rev() {
            return rev;
        }

        /** 全部（begin〜end）を一度でも受けたか。 */
        public synchronized boolean ready() {
            return ver >= 0;
        }

        public synchronized int size() {
            return projects.size();
        }

        public synchronized int assigned() {
            return assign.size();
        }

        /** 写し（can＝サーバーが proj を言う）。番号 {@code pin} はいつも先頭に並べる。 */
        public synchronized Snap snap(boolean can) {
            List<Project> l = new ArrayList<>(projects.values());
            Collections.sort(l, new Comparator<Project>() {
                public int compare(Project a, Project b) {
                    int c = Boolean.compare(isPin(b.id), isPin(a.id));
                    if (c != 0) return c;
                    c = Integer.compare(a.order, b.order);
                    return c != 0 ? c : a.id.compareTo(b.id);
                }
            });
            return new Snap(can, ver >= 0, Collections.unmodifiableList(l), Collections.unmodifiableMap(new HashMap<>(assign)), ver);
        }
    }
}
