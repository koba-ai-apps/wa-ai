package io.github.kobaaiapps.waai.core;

import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.Collections;
import java.util.Comparator;
import java.util.List;
import java.util.regex.Pattern;

/**
 * 会話のパネル（Android に頼らない）。PC のサーバー（caps に conv）が:
 *   「sessions <local_id>,<名前>,<最後に動いた ms>,<印 s|r|sr|->,<返事のカードの番号|->…」（無ければ「sessions -」）＝しまっていない会話の一覧
 *   「conv <local_id> <番> start」＝見ている会話の流れの始め（パネルを空にする）
 *   「cb <番> <通し> <u|a|t> <時刻 ms> <字>」＝塊（u＝利用者・a＝Claude の文・t＝道具の「名前<TAB>説明」）
 *   「cs <番> busy|idle|bad|gone」＝考え中か・読めない・しまった会話
 *   「fronted <local_id> <語>」＝「PC で前に出す」の訳
 * スマホは「sessions 1|0」「watch <local_id>|-」「front <local_id>」を送る。流れてきた塊はファイルに残さない（担当の中だけ）。
 */
public final class Conv {
    /** パネルが持つ塊の数（古い方から捨てる）。 */
    public static final int KEEP = 200;
    public static final int MAX_LIST = 24;
    /** sessions 4 の行のカードの数の上限（サーバーの SESSIONS_MAX と同じ）。 */
    public static final int MAX_LIST_V4 = 64;
    /**
     * 「proj 1」を言った接続の一覧のカードの数の上限＝300（PC 版と同じ）。サーバーは SESSIONS_MAX（64）＋入れた会話を件数の外へ足す PROJ_EXTRA_MAX（200）＝264 本までしか送らない
     * ＝余裕 36 本（余裕が 0 だと将来の増やしで一覧ごと捨てる）。言わない接続は今まで通り MAX_LIST_V4（サーバーは 64 までしか送らない）。
     */
    public static final int MAX_LIST_PROJ = 300;
    /** 6 つ目の欄（担当）の形＝知らない担当も捨てずに読む（次の担当を足す時に版を上げなくてよい）。 */
    private static final Pattern SRC = Pattern.compile("[a-z]{1,12}");
    private static final Pattern FLAGS_V4 = Pattern.compile("s?r?a?f?o?l?b?|-");   // l＝CLI の会話（sessions 7 の時だけ来る）・サーバー: b＝裏の会話で今送れる（clisay 1 を言った接続だけ・並びの最後）
    private static final Pattern LID = Pattern.compile("local_[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}");
    private static final Pattern NUM = Pattern.compile("\\d{1,18}");
    private static final Pattern GEN = Pattern.compile("\\d{1,9}");
    private static final Pattern B64 = Pattern.compile("[A-Za-z0-9_-]+|\\.");
    // a＝エージェントの会話（sessions 2 を言った時だけ来る）・f＝その会話へもファイルを送れる（sessions 3 を言った時だけ来る）
    private static final Pattern FLAGS = Pattern.compile("s?r?a?f?|-");
    private static final Pattern KIND = Pattern.compile("claude|gemini|codex|local");
    /** エージェントの種類と、選ぶボタンの字（サーバーの AGENT_LABEL と同じ）。 */
    public static final String[] AGENT_KINDS = {"claude", "gemini", "codex", "local"};
    public static final String[] AGENT_NAMES = {"Claude（裏）", "Gemini", "Codex", "ローカル LLM"};
    private static final Pattern STATE = Pattern.compile("busy|idle|bad|gone");
    private static final Pattern WORD = Pattern.compile("[a-z]{1,12}");

    private Conv() {
    }

    /** 一覧の1行。 */
    public static final class Item {
        public final String lid, title;
        public final long last, rid;
        public final boolean starred, recent, agent;
        /** エージェントの会話へもファイルを送れる（サーバーの印 f＝そのエージェントが受け取りの置き場を読める）。 */
        public final boolean files;
        /** どの担当の会話か（claude・codex・エージェントの種類・知らない担当はそのままの字）・読むだけ（サーバーの印 o）。 */
        public final String src;
        public boolean ro;
        /**
         * PC の CLI の会話（担当 claude・印 o・Claude のアプリのウィンドウではない）へ文字を送れる（caps に clisay を言うサーバーの時だけ markCliSay が立てる・
         * 立てると ro は外れる）。Claude のアプリのウィンドウの機能（モデル・「/」・📎・PC で前に出す）は出さない。
         */
        public boolean cliSay;
        /** サーバーの印 b（clisay 1 を言った接続の、CLI の会話のうち裏の会話で今送れる物）。入力欄を出すのはこのカードだけ。 */
        public boolean sendMark;
        /**
         * この接続で一度は印 b が付いた CLI の会話で、今は印 b が外れている（道具の実行待ちの途中など）。入力欄は出し続け（cliSay も立つ）、
         * 送った文はスマホが預かって印 b が付いたら送る（CliKeep が立てる）。
         */
        public boolean waiting;
        /** CLI の会話（サーバーの印 l＝PC の CLI を生きたまま動かしている会話・許可のボタン・止めるボタンが出る）。 */
        public boolean live;
        /**
         * サーバーが、Wa-Ai が起こした Claude の裏の会話（担当 claude・印 o）に
         * 許可・質問のフックの問いを出している間だけ印 a＋l を足したカード（印 a＋l＋o の担当 claude＝ほかのカードはこの形にならない）。
         * 許可・質問のカードは今まで通り印 l で描き、入力欄は CLI の会話のまま（markCliSay が送れるカードの預かりの形にする）。
         */
        public boolean hookAsk;
        /**
         * 考え中でも送ってよい裏の会話（印 b が今は無いが、この接続で一度は付いた・または can が send を言う）。
         * 入力欄は出したまま、スマホが預からずにサーバーへすぐ送る（Claude Code が預かって作業の区切りで読む＝csaid later）。waiting とは別（waiting はスマホが預かる）。
         */
        public boolean cliQb;
        /**
         * 会話ごとのオンライン・オフライン（{@link Presence}・サーバーが caps の語で言った時だけ入る＝今は印 r・l から決める）。
         * rc＝Remote Control のつながり・noWake＝起こし直せない訳（サーバーの字）。読むのは {@link Presence} だけ。
         */
        public int presence = Presence.AUTO, rc = Presence.RC_UNKNOWN;
        public String noWake;
        /** 止まっている会話で、送ると起こし直せる（サーバーの pres の起こし直し＝wake）。noWake＝起こし直せない訳の語（nodir・ro・running…）。 */
        public boolean wake;
        /** 「自動で再起動」（{@link KeepAlive}・NONE＝この会話では出さない・OFF・ON）。読み替えは KeepAlive の 1 か所。 */
        public int keepalive = KeepAlive.NONE;
        /** 利用者が付けた呼び名（Wa-Ai の表示だけ・{@link Alias}・無ければ null）。 */
        public String alias;

        Item(String lid, String title, long last, boolean starred, boolean recent, long rid, boolean agent) {
            this(lid, title, last, starred, recent, rid, agent, false);
        }

        Item(String lid, String title, long last, boolean starred, boolean recent, long rid, boolean agent, boolean files) {
            this(lid, title, last, starred, recent, rid, agent, files, "claude", false);
        }

        Item(String lid, String title, long last, boolean starred, boolean recent, long rid, boolean agent, boolean files, String src, boolean ro) {
            this.src = src;
            this.ro = ro;
            this.lid = lid;
            this.title = title;
            this.last = last;
            this.starred = starred;
            this.recent = recent;
            this.rid = rid;
            this.agent = agent;
            this.files = files;
        }

        /** Claude のアプリの会話（PC の Claude のウィンドウ＝モデル・「/」・📎・灰色の候補が出る）。 */
        public boolean pcWin() {
            return !agent && "claude".equals(src) && !cliSay;
        }

        /**
         * サーバーが言った、このカードのできる事（Can・caps に clicap の接続の can の行）。その語を許すか。
         * 印と can が食い違えば厳しい方（呼び手は「印の判断 && can(語)」にする）。can が無いカード（古いサーバー・まだ来ていない）は true＝印だけで決める。
         */
        public boolean can(String word) {
            return Can.allows(lid, word) && kindAllows(word);
        }

        /**
         * 種類ごとの既定（できる事の表 Caps の mdl・stop・files・topen・sl）も許すか。会話ごとの can と並べて厳しい方。
         * サーバーが起こした CLI の会話（印 l・印 b）だけ＝その種類の表を引く（アプリの会話に CLI の種類の表は当てない）。表が無い・鍵が無い時は true（今のまま）。
         */
        private boolean kindAllows(String word) {
            return Caps.kindAllows(kind(), word);
        }

        /**
         * サーバーが起こした CLI の会話（印 l の生きた CLI の会話）と cliall のカード（cliSay＝印 b・フックの問い中）の種類（ccli 等・できる事の表の引き先）。
         * アプリの会話・種類が分からない時は null＝表は当てない。Antigravity のアプリの会話・Orca の Codex の会話が許可待ちの間だけ付く印 a＋l は、
         * 同じ行の形でも CLI の会話ではない＝サーバーの can が言う stop が無ければ除く（can が無いカード＝古いサーバー・まだ来ていないカードは今まで通り印だけで決める）。
         * 許可待ちの間だけ種類が出入りして、右のサイドバーの見出しがちらつくのを防ぐ。
         */
        public String kind() {
            if (cliSay) return kindForSrc(src);
            return live && Can.allows(lid, Can.STOP) ? kindForSrc(src) : null;
        }

        /**
         * 送れるカードか＝閲覧のみでなく、サーバーの can が send を言う（can が無いカードは印だけ）。
         * 印 b が外れている間の預かり（waiting）は「今送る」の主張ではない（印 b が付くまでスマホが預かり・送る時はサーバーが再検査する）ので can の send は見ない。
         */
        public boolean sendOk() {
            return !ro && (waiting || can(Can.SEND));
        }

        /** 📎 を出せる会話（印 f のエージェント・サーバー: clisay2 を言うサーバーの印 b の CLI の会話）。サーバーがファイルを受ける（caps に files）事は呼ぶ側で。can の files も。 */
        public boolean clipOk(boolean cliSay2) {
            return (pcWin() || agent && files || cliSay && cliSay2) && can(Can.FILES);
        }

        /**
         * 「/」の一覧を出せる会話か（一覧の中身は呼ぶ側で＝空でない時だけ）。印 l の CLI の会話は slash2 を言うサーバー。
         * 印 b の CLI の会話は clisay2 を言うサーバー（slash2 は要らない）。Claude のアプリの会話は一覧を待たない。
         */
        public boolean slashAllowed(boolean slash2, boolean cliSay2) {
            return slashAllowed(slash2, cliSay2, false);
        }

        /** 送れる Codex のアプリの会話は slash3 を言うサーバー（一覧はサーバーが返した時だけ・Antigravity のアプリは出さない）。 */
        public boolean slashAllowed(boolean slash2, boolean cliSay2, boolean slash3) {
            return (pcWin() || live && slash2 || cliSay && cliSay2 || slash3 && nativeSay() && "codex".equals(src)) && can(Can.SLASH);   // can の slash も
        }

        /** 送れる Codex・Antigravity Desktop の会話（サーバーが印 o を外した）。can の send も（sendOk）。 */
        public boolean nativeSay() {
            return !agent && sendOk() && ("codex".equals(src) || "gemini".equals(src));
        }

        /** Antigravity の PC と CLI の会話は、旧サーバーとの通信では gemini の印を使う。 */
        public String sourceGroup() {
            return "gemini".equals(src) && (live || !agent) ? "antigravity" : src;
        }

        /** 名前に ❓（利用者の返事・判断待ち）。判定は元の題で行う（表示の displayTitle では外れる）。 */
        public boolean asks() {
            return title.contains("❓");
        }

        /** 画面に出す題（頭の絵文字の並びと終わりの「＠漢字1字」を外した物・判定は元の題）。 */
        public String displayTitle() {
            return alias != null && !alias.isEmpty() ? alias : Conv.displayTitle(title);   // 呼び名があればそれ（本当の名前は realTitle）
        }

        /** 本当の名前（呼び名を除いた表示用の題）。 */
        public String realTitle() {
            return Conv.displayTitle(title);
        }

        /** 呼び名が付いている（表示の題が本当の名前と違う）。 */
        public boolean hasAlias() {
            return alias != null && !alias.isEmpty();
        }
    }

    private static final Pattern TITLE_TAIL = Pattern.compile("[ \\u3000]*＠\\p{IsHan}[ \\u3000]*$");

    /**
     * 題の表示用（表示だけ。❓ などの判定は元の題）。セッション名の形「<色> <状態> <印> <作業>＠<略名>」から、
     * 頭の絵文字・記号の並び（🔴 ⏸️ 🟡 ❓ 🔄 📌 📷✅ 🔵 🔚 など）と空白、終わりの「＠」＋漢字1字（端末の略名）を外す。
     * 外すと空になる題（絵文字だけ）は元の題のまま。
     */
    public static String displayTitle(String title) {
        if (title == null) return "";
        String s = title;
        int i = 0;
        while (i < s.length()) {
            int cp = s.codePointAt(i);
            int ty = Character.getType(cp);
            boolean skip = Character.isWhitespace(cp) || cp == 0x3000 || cp == 0xFE0F || cp == 0x200D || cp == 0x20E3
                    || ty == Character.OTHER_SYMBOL || ty == Character.MODIFIER_SYMBOL;
            if (!skip) break;
            i += Character.charCount(cp);
        }
        String r = TITLE_TAIL.matcher(s.substring(i)).replaceFirst("").trim();
        return r.isEmpty() ? title.trim() : r;
    }

    /** 塊。 */
    public static final class Block {
        public final int gen;
        public final long seq, ms;
        public final char kind;
        public final String text;
        /** 物の塊（kind＝o）の欄。oid（12 桁の 16 進）・種類（i 画像・m md・h html・p pdf）・元の大きさ。text＝名前。物でなければ null・0。 */
        public final String oid;
        public final char okind;
        public final long osize;
        /**
         * 作業中に送った文（サーバーが「作業中に送った」の印を付けた利用者の発言）。吹き出しの下に小さく字を出す。
         * 印が無い・知らない印＝ふつうの発言。サーバーの「cbq &lt;番&gt; &lt;通し&gt;」の行（{@link Conv#cbq}）で付く（{@link Board#markQueued}）。
         */
        public boolean queued;
        /** プレビュー（種類 w）の物がアーティファクトか（co の印・{@link Objs#co}）。 */
        public boolean artifact;
        /** 覚えた中身が今の物かを照らす値（大きさ・種類 w は co の中身の印＝同じ大きさの書き直しも見分ける）。 */
        public long okey;

        Block(int gen, long seq, char kind, long ms, String text) {
            this.gen = gen;
            this.seq = seq;
            this.kind = kind;
            this.ms = ms;
            this.text = text;
            this.oid = null;
            this.okind = 0;
            this.osize = 0;
        }

        /** 物の塊（co の行）。 */
        Block(int gen, long seq, long ms, String oid, char okind, long osize, String name) {
            this.gen = gen;
            this.seq = seq;
            this.kind = 'o';
            this.ms = ms;
            this.text = name;
            this.oid = oid;
            this.okind = okind;
            this.osize = osize;
            this.okey = osize;
        }

        /** 物の塊か。 */
        public boolean isObj() {
            return kind == 'o';
        }

        public String toolName() {
            int i = text.indexOf('\t');
            return i < 0 ? text : text.substring(0, i);
        }

        /** 説明（最初の改行まで）。Edit・Write の差分は説明の後ろに改行で続く。 */
        public String toolDesc() {
            int i = text.indexOf('\t');
            if (i < 0) return "";
            int e = text.indexOf('\n', i);
            return e < 0 ? text.substring(i + 1) : text.substring(i + 1, e);
        }

        /** 差分の行（「+新」「-旧」「 前後」「⋯」）。無ければ空。 */
        public List<String> diff() {
            List<String> out = new ArrayList<>();
            int e = text.indexOf('\n');
            if (e < 0) return out;
            for (String ln : text.substring(e + 1).split("\n", -1)) if (!ln.isEmpty()) out.add(ln);
            return out;
        }
    }

    static String text(String s) {
        if (s == null || !B64.matcher(s).matches()) return null;
        if (s.equals(".")) return "";
        try {
            return new String(Base64.getUrlDecoder().decode(s), StandardCharsets.UTF_8);
        } catch (IllegalArgumentException e) {
            return null;
        }
    }

    /**
     * caps に clisay を言い、clisay 1 を言った接続の一覧では、担当 claude で印 b のカード（PC の CLI の会話のうち裏で今送れる物）を
     * 「送れる」カードとして扱う（閲覧のみを外して入力欄を出す・送り方は今の csay）。印 o だけのカードは閲覧のみのまま。言わないサーバーは呼ばない。
     */
    public static List<Item> markCliSay(List<Item> items) {
        return markCliSay(items, false);
    }

    /**
     * qb＝考え中の裏の会話にも送ってよいサーバー。印 b が今無い担当 claude の CLI の会話（印 l でない）は、can がはっきり send を言う
     * （＝裏の会話・裏でない CLI の会話の can は send を言わない）なら、送れるカード（cliQb）にする＝考え中でも入力欄を開けてサーバーへすぐ送る。
     * 許可・質問のフックの問いの間（hookAsk）は今まで通り預かり（打つと問いへの答えになってしまう）。
     */
    public static List<Item> markCliSay(List<Item> items, boolean qb) {
        if (items == null) return null;
        for (Item it : items) {
            if (it.sendMark && it.ro && !it.agent && !it.live && "claude".equals(it.src)) {   // 印 b のカードだけ（o だけのカードは閲覧のみのまま）
                it.ro = false;
                it.cliSay = true;
            } else if (qb && it.ro && !it.hookAsk && !it.agent && !it.live && "claude".equals(it.src) && Can.of(it.lid) != null && Can.of(it.lid).has(Can.SEND)) {
                it.ro = false;
                it.cliSay = true;
                it.cliQb = true;
            } else if (it.hookAsk && it.ro) {
                // フックの問いの間（印 a＋l＋o・印 b は外れる）も送れる CLI の会話のまま。
                // 今は送れない＝印 b が外れている間と同じ預かり（waiting・CliKeep）。前は閲覧のみのままで入力欄が消えていた
                it.ro = false;
                it.cliSay = true;
                it.waiting = true;
            }
        }
        return items;
    }

    /** CLI の会話（記録から出た会話）へ送った訳 → 帯の字。送るのは数秒〜30 秒かかる（サーバーが PC の CLI を開いて打つ）。 */
    public static String cliSayNote(String word) {
        return cliSayNote(word, null);
    }

    /**
     * 同じ。sent＝送った文（maybe の時だけ使う＝欄は空にするので、元の文を帯で見せて「届いたか確かめてください」と伝える）。
     */
    public static String cliSayNote(String word, String sent) {
        switch (word == null ? "" : word) {
            case "ok": return Msg.t("cvs.cli_ok");
            case "later": return Msg.t("cvs.cli_later");   // 考え中の裏の会話の文を Claude Code が預かった（作業の区切りで読まれる）
            case "maybe": {
                String s = sent == null ? "" : sent.replace('\n', ' ').trim();
                if (s.length() > 40) s = s.substring(0, 40) + "…";
                return Msg.t("cvs.cli_maybe") + (s.isEmpty() ? "" : Msg.t("cvs.cli_sent_text", "s", s));
            }
            case "stop": return Msg.t("cvs.stop_send");
            case "ro": return Msg.t("cvs.cli_ro");
            case "newline": return Msg.t("cvs.newline");
            case "unsafe": return Msg.t("cvs.cli_unsafe");
            case "unknown": return Msg.t("cvs.cli_unknown");
            case "nohint": return Msg.t("cvs.cli_nohint");
            case "busy": return Msg.t("cvs.cli_busy");
            case "gone": return Msg.t("cvs.cli_gone");
            case "running": return Msg.t("cvs.cli_running");
            case "noadd": return Msg.t("cvs.cli_noadd");
            case "deelev": return Msg.t("cvs.cli_deelev");
            case "fail": return Msg.t("cvs.cli_fail");
            case "none": return Msg.t("cvs.cli_none");
            case "slow": return Msg.t("words.cli_slow");   // PC 版（words.rs）と同じ意味。止まっている会話を起こし直した時（番号が引けない）も同じ
            // 止まっている会話を送る時に起こし直す（claude --bg --resume）道の訳
            case "untrusted": return Msg.t("words.cli_untrusted");
            case "copy": return Msg.t("words.cli_copy");
            case "nodir": return Msg.t("cvs.cli_nodir");
            case "error": return Msg.t("cvs.cli_error");
            case "pcterm": return PCTERM_NOTE();   // サーバー: PC のターミナルで開いている間は Wa-Ai から送らない（ウィンドウを止めない）
            case "dialog": return Msg.t("cvs.cli_dialog");   // PC で画面（ダイアログ）が開いている（waitingFor＝dialog open）
            case "pcwait": return Msg.t("cvs.cli_pcwait");   // PC で答えが要る画面（input needed・sandbox request 等）
            default: return sayNote(word, false, null);
        }
    }

    /** サーバーの語 pcterm: その Claude の裏の会話を PC のターミナルで開いている間は Wa-Ai から送らない（PC 版の words::PCTERM と同じ字）。 */
    public static String PCTERM_NOTE() {
        return Msg.t("conv.pcterm");
    }

    /** 送る前に止める文か（改行はサーバーが断る＝送る前に止める・頭が @ / ! も）。止める時は訳の語・送ってよければ null。 */
    public static String cliSayBlock(String text) {
        if (text == null || text.isEmpty()) return "nohint";
        if (text.indexOf('\n') >= 0 || text.indexOf('\r') >= 0) return "newline";
        for (int i = 0; i < text.length(); i++) {   // 制御の字（DEL・C1 も）はサーバーが断る
            char c = text.charAt(i);
            if (c < 0x20 || c >= 0x7f && c <= 0x9f) return "unsafe";
        }
        if (Reply.unsafe(text)) return "unsafe";
        String head = text.replaceFirst("^[\\s\\u3000]+", "");   // 空白の後の頭が / @ ! #（全角も）はサーバーが断る
        if (!head.isEmpty() && "/@!#／＠！＃".indexOf(head.charAt(0)) >= 0) return "unsafe";
        return null;
    }

    private static final String ATTACH_HEAD = "添付: ";   // Files.PREFIX と同じ

    /**
     * サーバー（clisay2 を言うサーバー）の送る前の検査。止める時は訳の語・送ってよければ null。
     * 以前との違い: ① 頭の「/」は、頭に空白が無く、一覧（slash）にある名前の時だけ通す ② 2 行目からがどれも「添付: ＋中身」の時は改行を通す
     * （サーバーが空白で 1 行につないで打つ・📎 の送り方）。それ以外の改行・2 行目の頭の / @ ! #・制御の字は今まで通り止める。
     * say2 が偽（clisay2 を言わないサーバー）は 1 つ前の cliSayBlock(text) と同じ。
     */
    public static String cliSayBlock(String text, boolean say2, List<Slash.Item> slash) {
        return cliSayBlock(text, say2, slash, false);
    }

    /**
     * サーバー（clisaynl を言うサーバー）の送る前の検査。nl が真なら、改行は止めない（サーバーが空白につないで 1 行で打つ）。
     * 各行の頭（空白の後）の / @ ! #（全角も）・制御の字は今まで通り止める＝頭の「/」は 1 行目だけ一覧にある名前なら通す（say2 の時）。
     * nl が偽は 1 つ前の cliSayBlock(text, say2, slash) と同じ。
     */
    public static String cliSayBlock(String text, boolean say2, List<Slash.Item> slash, boolean nl) {
        return cliSayBlock(text, say2, slash, nl, false);
    }

    /**
     * サーバー（clisaynl2 を言うサーバー）の送る前の検査。nl2 が真なら、各行の頭の / @ ! # を止めるのは 1 行目だけ
     * （サーバーは改行を保ったまま貼り付けの中で打つ＝2 行目からの頭は字のまま通る）。ただし 1 行目（空白の後）が「/」で始まる文は、
     * サーバーが今まで通り 1 行につなぐ＝各行の頭を全部止める。nl2 が偽は 1 つ前の cliSayBlock(text, say2, slash, nl) と同じ。
     */
    public static String cliSayBlock(String text, boolean say2, List<Slash.Item> slash, boolean nl, boolean nl2) {
        if (!nl) return cliSayBlockOld(text, say2, slash);
        if (text == null || text.isEmpty()) return "nohint";
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (c == '\n') continue;
            if (c < 0x20 || c >= 0x7f && c <= 0x9f) return "unsafe";   // CR・タブ等の制御の字（サーバーが断る）
        }
        if (text.trim().isEmpty()) return "unsafe";
        String[] lines = text.split("\n", -1);
        // clisaynl2: 「/」で始まらない文は、サーバーが改行を保ったまま打つ＝頭を止めるのは 1 行目（頭の空行を除いた先頭）だけ
        boolean firstOnly = nl2 && !text.replaceFirst("^[\\s\\u3000]+", "").startsWith("/");
        int firstLine = 0;
        while (firstLine < lines.length - 1 && lines[firstLine].isEmpty()) firstLine++;
        for (int k = 0; k < lines.length; k++) {
            String line = lines[k];
            if (firstOnly && k != firstLine) continue;
            if (k == 0 && say2 && line.startsWith("/")) {   // 頭に空白の無い「/名前 …」で、一覧にある名前だけ
                if (!Slash.ok(line, slash)) return "unsafe";
                continue;
            }
            String h = line.replaceFirst("^[\\s\\u3000]+", "");
            if (!h.isEmpty() && "/@!#／＠！＃".indexOf(h.charAt(0)) >= 0) return "unsafe";
        }
        return null;
    }

    private static String cliSayBlockOld(String text, boolean say2, List<Slash.Item> slash) {
        if (!say2) return cliSayBlock(text);
        if (text == null || text.isEmpty()) return "nohint";
        if (text.indexOf('\r') >= 0) return "newline";
        String first = text;
        int nl = text.indexOf('\n');
        if (nl >= 0) {
            first = text.substring(0, nl);
            for (String line : text.substring(nl + 1).split("\n", -1)) {
                if (line.startsWith(ATTACH_HEAD) && !line.substring(ATTACH_HEAD.length()).trim().isEmpty()) continue;   // 添付の行（中身のある物・頭に空白の無い物）
                String h = line.replaceFirst("^[\\s\\u3000]+", "");
                return !h.isEmpty() && "/@!#／＠！＃".indexOf(h.charAt(0)) >= 0 ? "unsafe" : "newline";
            }
        }
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (c == '\n') continue;
            if (c < 0x20 || c >= 0x7f && c <= 0x9f) return "unsafe";
        }
        if (first.startsWith("/")) return Slash.ok(first, slash) ? null : "unsafe";   // 頭に空白の無い「/名前 …」で、一覧にある名前だけ
        String head = first.replaceFirst("^[\\s\\u3000]+", "");
        if (!head.isEmpty() && "/@!#／＠！＃".indexOf(head.charAt(0)) >= 0) return "unsafe";
        if (first.trim().isEmpty()) return "unsafe";
        return null;
    }

    /** CLI の会話へ送っている間の欄の字。 */
    public static String cliSaySending() {
        return Msg.t("cvs.cli_sending_slow");
    }

    /** 同じ。サーバー（clisay2）は Enter を送れた所で答える＝秒数の注意は付けない。 */
    public static String cliSaySending(boolean say2) {
        return say2 ? Msg.t("cvs.cli_sending") : cliSaySending();
    }

    /** 「sessions …」→ 一覧（サーバーの並び＝新しく動いた順）。形が違えば null。 */
    public static List<Item> sessions(String line) {
        return sessions(line, false);
    }

    /** 同じ。proj＝サーバーが caps に proj を言う接続（一覧は MAX_LIST_PROJ 本まで）。 */
    public static List<Item> sessions(String line, boolean proj) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length < 2 || !p[0].equals("sessions") || p.length - 1 > (proj ? MAX_LIST_PROJ : MAX_LIST_V4)) return null;
        List<Item> out = new ArrayList<>();
        if (p.length == 2 && p[1].equals("-")) return out;
        boolean v4 = p[1].split(",", -1).length == 6;   // sessions 4 の行（どのカードも 6 欄）
        if (!v4 && p.length - 1 > MAX_LIST) return null;
        for (int i = 1; i < p.length; i++) {
            String[] f = p[i].split(",", -1);
            if (f.length != (v4 ? 6 : 5) || !LID.matcher(f[0]).matches() || !NUM.matcher(f[2]).matches()
                    || !(v4 ? FLAGS_V4 : FLAGS).matcher(f[3]).matches()
                    || !(f[4].equals("-") || NUM.matcher(f[4]).matches()) || v4 && !SRC.matcher(f[5]).matches()) return null;
            String t = text(f[1]);
            if (t == null) return null;
            Item it = new Item(f[0], t, Long.parseLong(f[2]), f[3].contains("s"), f[3].contains("r"),
                    f[4].equals("-") ? -1 : Long.parseLong(f[4]), f[3].contains("a"), f[3].contains("a") && f[3].contains("f"),
                    v4 ? f[5] : "claude", v4 && f[3].contains("o"));
            it.live = v4 && f[3].contains("a") && f[3].contains("l");
            it.sendMark = v4 && f[3].contains("b");   // サーバー
            it.hookAsk = it.live && it.ro && "claude".equals(it.src);   // 許可・質問のフックの問いの間の印 a＋l＋o（サーバー）
            out.add(it);
        }
        return out;
    }

    /**
     * 返事の要る会話（名前に ❓ か、返事の要るカード need の番号を持つ）がちょうど 1 本ならその番号、0 本か 2 本以上なら null
     * （「🗨 会話」の丸を押した時に、その会話を開くか一覧を開くか）。
     */
    public static String oneAsking(List<Item> items, java.util.Set<Long> need) {
        String one = null;
        for (Item it : items == null ? new ArrayList<Item>() : items) {
            if (!asking(it, need)) continue;
            if (one != null) return null;
            one = it.lid;
        }
        return one;
    }

    /** 返事の要る会話か（名前に ❓ か、返事の要るカード need の番号を持つ）。 */
    public static boolean asking(Item it, java.util.Set<Long> need) {
        return it != null && (it.asks() || it.rid >= 0 && need != null && need.contains(it.rid));
    }

    /** 一覧の並び: ❓ の会話を上・その中は新しく動いた順。 */
    public static List<Item> sortList(List<Item> l) {
        return sortList(l, null);
    }

    /** 返事の要る会話（asking）を上・その中は新しく動いた順。 */
    public static List<Item> sortList(List<Item> l, final java.util.Set<Long> need) {
        List<Item> out = new ArrayList<>(l);
        Collections.sort(out, new Comparator<Item>() {
            public int compare(Item a, Item b) {
                boolean x = asking(a, need), y = asking(b, need);
                if (x != y) return x ? -1 : 1;
                return Long.compare(b.last, a.last);
            }
        });
        return out;
    }

    /** 「conv <local_id> <番> start」→ {local_id, 番}。 */
    public static Object[] start(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 4 || !p[0].equals("conv") || !LID.matcher(p[1]).matches() || !GEN.matcher(p[2]).matches() || !p[3].equals("start")) return null;
        return new Object[]{p[1], Integer.parseInt(p[2])};
    }

    /**
     * 「cbq &lt;番&gt; &lt;通し&gt;」＝直前の cb／cbo の利用者の発言（種類 u のまま）は作業中に送った発言という印 → {番, 通し}。形が違えば null。
     * スマホは「cbq 1」を言った接続にだけ受ける。
     */
    public static long[] cbq(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 3 || !p[0].equals("cbq") || !GEN.matcher(p[1]).matches() || !NUM.matcher(p[2]).matches()) return null;
        return new long[]{Long.parseLong(p[1]), Long.parseLong(p[2])};
    }

    /** 「cb <番> <通し> <種類> <時刻> <字>」→ 塊。 */
    public static Block block(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 6 || !p[0].equals("cb") || !GEN.matcher(p[1]).matches() || !NUM.matcher(p[2]).matches()
                || !(p[3].equals("u") || p[3].equals("a") || p[3].equals("t") || p[3].equals("n"))   // n＝サーバーの知らせ（取り消した等）
                || !NUM.matcher(p[4]).matches()) return null;
        String t = text(p[5]);
        if (t == null) return null;
        return new Block(Integer.parseInt(p[1]), Long.parseLong(p[2]), p[3].charAt(0), Long.parseLong(p[4]), t);
    }

    /** 1 回の「もっと前を読む」で頼む塊の数（サーバーの CMORE_MAX と同じ）。 */
    public static final int MORE_ASK = 80;
    /** 前の方を読んだ後に持つ塊の数の上限（普段は KEEP・一番下を追い始めたら KEEP へ戻す）。 */
    public static final int KEEP_MORE = 1000;
    private static final Pattern SNUM = Pattern.compile("-?\\d{1,18}");
    private static final Pattern MORE_WORD = Pattern.compile("more|top|gone|bad|no");

    /** 「cbo <番> <通し> <種類> <時刻> <字>」（前の方の塊・通しは 0 以下もある）→ 塊。 */
    public static Block olderBlock(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 6 || !p[0].equals("cbo") || !GEN.matcher(p[1]).matches() || !SNUM.matcher(p[2]).matches()
                || !(p[3].equals("u") || p[3].equals("a") || p[3].equals("t")) || !NUM.matcher(p[4]).matches()) return null;
        String t = text(p[5]);
        if (t == null) return null;
        return new Block(Integer.parseInt(p[1]), Long.parseLong(p[2]), p[3].charAt(0), Long.parseLong(p[4]), t);
    }

    /** 「cme <番> <頼んだ通し> <語>」→ {番, 通し, 語}（語＝more・top・gone・bad・no）。 */
    public static Object[] moreEnd(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 4 || !p[0].equals("cme") || !GEN.matcher(p[1]).matches() || !SNUM.matcher(p[2]).matches()
                || !MORE_WORD.matcher(p[3]).matches()) return null;
        return new Object[]{Integer.parseInt(p[1]), Long.parseLong(p[2]), p[3]};
    }

    /** 「もっと前を読む」の失敗の訳（語 → ふつうの言葉）。 */
    public static String moreWhy(String word) {
        switch (word == null ? "" : word) {
            case "bad": return Msg.t("pc.more_bad");
            case "no": return Msg.t("pc.more_no");
            case "gone": return Msg.t("pc.more_gone");
            case "send": return Msg.t("pc.more_send");
            case "timeout": return Msg.t("pc.more_timeout");
            case "full": return Msg.t("cvs.more_full");
            default: return Msg.t("words.pc_error_more", "w", word);
        }
    }

    /** 「cs <番> <様子>」→ {番, 様子}。 */
    public static Object[] state(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 3 || !p[0].equals("cs") || !GEN.matcher(p[1]).matches() || !STATE.matcher(p[2]).matches()) return null;
        return new Object[]{Integer.parseInt(p[1]), p[2]};
    }

    /**
     * 「agents <種類>,<1|0> …」（無ければ「agents -」）→ 種類 → 使えるか（サーバーの並び順）。形が違えば null。
     * 値 2＝入っているがログインしていない（サーバーが cliauth を言い、スマホが sessions 9 を言った時だけ来る）＝使える物に数える
     * （どの種類がそうかは {@link #agentsNoLogin}）。
     * 値 3＝ログイン切れ（試せる・サーバーが cliauth2 を言い、スマホが sessions 10 を言った時だけ来る）＝使える物に数える
     * （どの種類がそうかは {@link #agentsExpired}）。
     */
    public static java.util.Map<String, Boolean> agents(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length < 2 || !p[0].equals("agents") || p.length > 2 + AGENT_KINDS.length) return null;
        java.util.Map<String, Boolean> out = new java.util.LinkedHashMap<>();
        if (p.length == 2 && p[1].equals("-")) return out;
        for (int i = 1; i < p.length; i++) {
            String[] f = p[i].split(",", -1);
            if (f.length != 2 || !KIND.matcher(f[0]).matches() && !"gcli".equals(f[0])
                    || !(f[1].equals("1") || f[1].equals("0") || f[1].equals("2") || f[1].equals("3"))) return null;
            out.put(f[0], !f[1].equals("0"));
        }
        return out;
    }

    /** 「agents …」の中で値が 2（入っているがログインしていない）の種類。形が違えば空。 */
    public static java.util.Set<String> agentsNoLogin(String line) {
        java.util.Set<String> out = new java.util.LinkedHashSet<>();
        if (agents(line) == null) return out;
        for (String s : line.split(" ", -1)) {
            String[] f = s.split(",", -1);
            if (f.length == 2 && f[1].equals("2")) out.add(f[0]);
        }
        return out;
    }

    /** 「agents …」の中で値が 3（ログイン切れ・そのまま試せる）の種類。形が違えば空。 */
    public static java.util.Set<String> agentsExpired(String line) {
        java.util.Set<String> out = new java.util.LinkedHashSet<>();
        if (agents(line) == null) return out;
        for (String s : line.split(" ", -1)) {
            String[] f = s.split(",", -1);
            if (f.length == 2 && f[1].equals("3")) out.add(f[0]);
        }
        return out;
    }

    /** 「anewed <種類> <local_id|-> <語>」→ {種類, local_id or null, 語}。ok なのに番号が無い・形が違えば null。 */
    public static Object[] anewed(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 4 || !p[0].equals("anewed") || !KIND.matcher(p[1]).matches() || !WORD.matcher(p[3]).matches()) return null;
        if (!(p[2].equals("-") || LID.matcher(p[2]).matches()) || p[3].equals("ok") == p[2].equals("-")) return null;
        return new Object[]{p[1], p[2].equals("-") ? null : p[2], p[3]};
    }

    /** 「anew <種類> <base64url>」（形の外・空・長すぎ・制御の字は null）。 */
    public static String anewLine(String kind, String text) {
        if (kind == null || !KIND.matcher(kind).matches()) return null;
        String l = csayLine("local_00000000-0000-4000-8000-000000000000", text, false);
        if (l == null || text.isEmpty()) return null;
        return "anew " + kind + " " + l.split(" ")[2];
    }

    /** エージェントの会話へ続けた訳 → 帯の字。 */
    public static String agentSayNote(String word) {
        switch (word) {
            case "ok": return Msg.t("cvs.ag_ok");
            case "later": return Msg.t("words.csay_later");   // サーバー
            case "busy": return Msg.t("cvs.ag_busy");
            case "none": return Msg.t("cvs.ag_none");
            case "nohint": return Msg.t("cvs.ag_nohint");
            case "gone": return Msg.t("cvs.ag_gone");
            default: return sayNote(word, false, null);
        }
    }

    // ---- CLI の会話。サーバー（caps に clilive）は
    //   「cli dirs <使える種類,…|-> <名前>,<道>…|-」＝始められる CLI と作業フォルダの候補（base64url）
    //   「cli newed <種類> <local_id|-> <語>」＝始めた訳・「cli did <local_id> perm|stop <語>」＝許す／断る・止めるの訳
    //   「cli perm <local_id> <番|-> <字|.>」＝見ている会話の許可の問い（字＝「道具<TAB>中身」・- は無し）
    //   「cli draft <local_id> <字|.>」＝見ている会話の書きかけ（少しずつの答え・止まった訳は ⚠ で始まる）
    // スマホは「cli dirs」「cli new <種類> <道> <文>」「cli perm <local_id> <番> y|n」「cli stop <local_id>」と、一覧は sessions 7（印 l）。
    /** CLI の会話の種類（サーバーの LIVE_KINDS と同じ）。gcli＝Antigravity CLI（サーバーが cliagy を言い、スマホが sessions 8 を言った時だけ来る）。 */
    public static final String[] LIVE_KINDS = {"ccli", "xcli", "gcli"};
    /**
     * CLI の会話の種類の形（サーバーの ACP_KIND_RE と同じ＝末尾が cli）。サーバーの表（ACP_AGENTS）の種類は
     * 「cliacp 1」を言った接続にだけ来る＝このスマホが知らない種類でも cli kinds の行で名前と色が付く（来る前は種類の字のまま・色は薄い字）。
     */
    private static final Pattern LIVE_KIND = Pattern.compile("[a-z][a-z0-9]{0,10}cli");
    private static final Pattern RID = Pattern.compile("p\\d{1,9}");
    /** 作業フォルダの候補の数の上限（サーバーの LIVE_DIRS と同じ）。 */
    public static final int MAX_DIRS = 16;

    public static boolean isLive(String kind) {
        return kind != null && LIVE_KIND.matcher(kind).matches();
    }

    /** 会話の番号（local_id）の形か（段④の can の行が使う）。 */
    public static boolean isLid(String lid) {
        return lid != null && LID.matcher(lid).matches();
    }

    // ---- 「cli kinds <種類>,<名前の b64>,<担当>,<明るい画面の色>,<暗い画面の色> …」＝サーバーが知っている
    // CLI の会話の種類の全部（並びは新しい会話の画面の並び・使えるかは cli dirs）。スマホは「cliacp 1」を言った接続でだけ受ける。
    /** サーバーの表で知った CLI の会話の種類 1 つ。色は ARGB。 */
    public static final class Kind {
        public final String kind, name, src;
        public final int light, dark;

        public Kind(String kind, String name, String src, int light, int dark) {
            this.kind = kind;
            this.name = name;
            this.src = src;
            this.light = light;
            this.dark = dark;
        }
    }

    private static final Pattern RGB = Pattern.compile("[0-9A-Fa-f]{6}");   // 担当の形は一覧の 6 つ目の欄と同じ SRC
    /** サーバーの表で知った種類（種類 → 中身）。どの PC のサーバーも同じ名前の種類は同じ物（サーバーの決まった表）＝PC をまたいで持つ。 */
    private static final java.util.Map<String, Kind> KINDS = new java.util.concurrent.ConcurrentHashMap<>();

    /** 「cli kinds …」→ 種類の並び（サーバーの並び）。形が違えば null。名前は 40 字まで・制御の字は無し。 */
    public static List<Kind> cliKinds(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length < 3 || !p[0].equals("cli") || !p[1].equals("kinds") || p.length - 2 > 64) return null;
        List<Kind> out = new ArrayList<>();
        for (int i = 2; i < p.length; i++) {
            String[] f = p[i].split(",", -1);
            if (f.length != 5 || !isLive(f[0]) || !SRC.matcher(f[2]).matches() || !RGB.matcher(f[3]).matches() || !RGB.matcher(f[4]).matches()) return null;
            String n = text(f[1]);
            if (n == null || n.isEmpty() || n.length() > 40) return null;
            for (int j = 0; j < n.length(); j++) if (Character.isISOControl(n.charAt(j))) return null;
            out.add(new Kind(f[0], n, f[2], 0xFF000000 | Integer.parseInt(f[3], 16), 0xFF000000 | Integer.parseInt(f[4], 16)));
        }
        return out;
    }

    /** サーバーの表で知った種類を覚える（同じ種類は上書き）。 */
    public static void learnKinds(List<Kind> ks) {
        if (ks != null) for (Kind k : ks) KINDS.put(k.kind, k);
    }

    /** 試験用: 覚えた種類を忘れる。 */
    public static void forgetKinds() {
        KINDS.clear();
    }

    /** その種類をサーバーの表で知っているか（中身・知らなければ null）。 */
    public static Kind knownKind(String kind) {
        return kind == null ? null : KINDS.get(kind);
    }

    /**
     * LEGACY: サーバーの表（cli kinds）が無い時（古いサーバー・cliacp を言わない接続・まだ届かない間）の ccli・xcli・gcli の
     * 決め打ち。表が届けば表が先（サーバーの cli kinds の名前・担当・色は今のこの値と同じ＝見た目は表があってもなくても同じ・ConvTest が見る）。
     * 色は 0＝その担当の色は端末の組（テーマ）が決める（Claude の朱は accentText＝サーバーの表の色 B5532A／F6A284 とは別の値なので使わない）。
     */
    private static final Kind[] LEGACY = {
        new Kind("ccli", "Claude", "claude", 0, 0),
        new Kind("xcli", "Codex", "codex", 0xFF1E6B47, 0xFF7FD3A8),
        new Kind("gcli", "Antigravity", "gemini", 0xFF2B57B8, 0xFF9DB8F5),
    };

    /** LEGACY の種類 1 つ（無ければ null）。 */
    private static Kind legacyOfKind(String kind) {
        for (Kind k : LEGACY) if (k.kind.equals(kind)) return k;
        return null;
    }

    /** LEGACY のうち、その担当の種類（無ければ null）。 */
    private static Kind legacyOfSrc(String src) {
        for (Kind k : LEGACY) if (k.src.equals(src)) return k;
        return null;
    }

    /**
     * その担当（一覧の 6 つ目の欄）の種類をサーバーの表で知っているか（知らなければ null）。ccli・xcli・gcli も表から引く。
     * 同じ担当の種類が複数なら、LEGACY の種類（claude＝ccli 等）を先に・無ければ種類の字が小さい物（毎回同じ物になる）。
     */
    static Kind kindOfSrc(String src) {
        if (src == null) return null;
        Kind lg = legacyOfSrc(src);
        Kind k = lg == null ? null : KINDS.get(lg.kind);
        if (k != null) return k;
        for (Kind c : KINDS.values()) if (src.equals(c.src) && (k == null || c.kind.compareTo(k.kind) < 0)) k = c;
        return k;
    }

    /** 担当（claude・codex・gemini・antigravity・新しい種類の担当）→ その担当の種類（ccli 等）。知らなければ null。表（段②の usg）を担当から引く時に使う。 */
    public static String kindForSrc(String src) {
        if (src == null) return null;
        String s = "antigravity".equals(src) ? "gemini" : src;
        Kind k = kindOfSrc(s);
        if (k == null) k = legacyOfSrc(s);
        return k == null ? null : k.kind;
    }

    /** 「cli dirs …」の中身。 */
    public static final class Dirs {
        public final java.util.Set<String> kinds = new java.util.LinkedHashSet<>();
        /** kinds のうち、入っているがログインしていない種類（種類の後ろの !）。 */
        public final java.util.Set<String> noLogin = new java.util.LinkedHashSet<>();
        /** kinds のうち、ログイン切れの種類（種類の後ろの ~・試せる）。 */
        public final java.util.Set<String> expired = new java.util.LinkedHashSet<>();
        public final List<String[]> dirs = new ArrayList<>();   // {短い名前, 道}
    }

    /** 「cli dirs <種類,…|-> <名前>,<道>…|-」→ Dirs。形が違えば null。! ＝ログインしていない。~ ＝ログイン切れ。 */
    public static Dirs cliDirs(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length < 4 || !p[0].equals("cli") || !p[1].equals("dirs") || p.length - 3 > MAX_DIRS) return null;
        Dirs d = new Dirs();
        if (!p[2].equals("-")) for (String k : p[2].split(",", -1)) {
            boolean bang = k.endsWith("!");
            boolean tilde = !bang && k.endsWith("~");
            if (bang || tilde) k = k.substring(0, k.length() - 1);
            if (!isLive(k)) return null;
            d.kinds.add(k);
            if (bang) d.noLogin.add(k);
            if (tilde) d.expired.add(k);
        }
        if (p.length == 4 && p[3].equals("-")) return d;
        for (int i = 3; i < p.length; i++) {
            String[] f = p[i].split(",", -1);
            if (f.length != 2) return null;
            String n = text(f[0]), path = text(f[1]);
            if (n == null || path == null || n.isEmpty() || path.isEmpty()) return null;
            d.dirs.add(new String[]{n, path});
        }
        return d;
    }

    /** 「cli newed <種類> <local_id|-> <語>」→ {種類, local_id or null, 語}。ok なのに番号が無い・形が違えば null。 */
    public static Object[] cliNewed(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 5 || !p[0].equals("cli") || !p[1].equals("newed") || !isLive(p[2]) || !WORD.matcher(p[4]).matches()) return null;
        if (!(p[3].equals("-") || LID.matcher(p[3]).matches()) || p[4].equals("ok") == p[3].equals("-")) return null;
        return new Object[]{p[2], p[3].equals("-") ? null : p[3], p[4]};
    }

    /** 「cli did <local_id> perm|stop <語>」→ {local_id, perm|stop, 語}。 */
    public static String[] cliDid(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 5 || !p[0].equals("cli") || !p[1].equals("did") || !LID.matcher(p[2]).matches()
                || !(p[3].equals("perm") || p[3].equals("stop") || p[3].equals("dlg")) || !WORD.matcher(p[4]).matches()) return null;   // dlg＝clidlg（画面を閉じて送る）の訳
        return new String[]{p[2], p[3], p[4]};
    }

    /** 「cli perm <local_id> <番|-> <字|.>」→ {local_id, 番 or null, 字}。 */
    public static String[] cliPerm(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 5 || !p[0].equals("cli") || !p[1].equals("perm") || !LID.matcher(p[2]).matches()
                || !(p[3].equals("-") || RID.matcher(p[3]).matches())) return null;
        String t = text(p[4]);
        if (t == null || p[3].equals("-") != t.isEmpty()) return null;
        return new String[]{p[2], p[3].equals("-") ? null : p[3], t};
    }

    /** 「cli draft <local_id> <字|.>」→ {local_id, 字}。 */
    public static String[] cliDraft(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 4 || !p[0].equals("cli") || !p[1].equals("draft") || !LID.matcher(p[2]).matches()) return null;
        String t = text(p[3]);
        return t == null ? null : new String[]{p[2], t};
    }

    /** 「cli new <種類> <道> <文>」（形の外・空・長すぎ・制御の字は null）。 */
    public static String cliNewLine(String kind, String dir, String text) {
        if (!isLive(kind) || dir == null || dir.isEmpty() || dir.length() > 400) return null;
        String l = csayLine("local_00000000-0000-4000-8000-000000000000", text, false);
        if (l == null || text.isEmpty()) return null;
        return "cli new " + kind + " " + Base64.getUrlEncoder().withoutPadding().encodeToString(dir.getBytes(StandardCharsets.UTF_8))
                + " " + l.split(" ")[2];
    }

    // ---- 新しい会話をモデル・強さ・計画だけで始める。サーバー（caps に cliopts・clinew2）は
    //   「cli opts <種類> <JSON の base64url>」＝選択肢の表（頼んだ接続へだけ・まだ作れていなければ空の表で返し、出来たら同じ行を送り直す）
    //     JSON ＝ {"models":[{"id","name","efforts":[…],"def_effort"}…],"def_model":…,"perms":["ask","plan"]}（知らない欄は読み飛ばす）
    //   「cli newed <種類> <local_id|-> <語>」に語 badopt（選んだ値が今の表の外）が増えた
    // スマホは「cli opts <種類>」「cli new2 <種類> <作業フォルダ b64> <model|-> <effort|-> <ask|auto|plan> <文 b64>」。
    // 値はサーバーと同じ形（CM_VALUE_RE）の照らしをもう一度かける＝頭は英数字（小文字）の短い字だけ。
    private static final Pattern OPT_VALUE = Pattern.compile("[a-z0-9][a-z0-9._\\[\\]-]{0,47}");
    private static final Pattern OPT_B64 = Pattern.compile("[A-Za-z0-9_-]+");
    /**
     * スマホが出す権限の型（サーバーの LIVE_PERM_FLAG と同じ・知らない型は表から捨てる）。
     * Antigravity CLI の表も同じ（聞かずに走る型 edits はスマホに出さない）。出すのはサーバーの表（perms）にある型だけ。
     * 「自動」auto を足した（選んだ時だけ・表に auto が来た AI だけ画面に出す・前回の値には覚えない）。
     */
    public static final String[] LIVE_PERMS = {"ask", "auto", "plan"};
    public static final int OPTS_MODELS_MAX = 16;
    public static final int OPTS_EFFORTS_MAX = 8;
    public static final int OPTS_NAME_MAX = 40;
    /** 表の行の base64 の長さの上限（サーバーは行を 6000 字までに収める）。 */
    public static final int OPTS_B64_MAX = 8192;

    /** 表の中の 1 つのモデル。 */
    public static final class OptModel {
        public final String id, name;
        public final List<String> efforts;
        /** そのモデルの既定の強さ（efforts の中の 1 つ）か null。 */
        public final String defEffort;

        OptModel(String id, String name, List<String> efforts, String defEffort) {
            this.id = id;
            this.name = name;
            this.efforts = Collections.unmodifiableList(efforts);
            this.defEffort = defEffort;
        }
    }

    /** 「cli opts …」の中身（種類ごとの選択肢の表）。 */
    public static final class CliOpts {
        public final String kind;
        public final List<OptModel> models;
        /** 既定のモデルの id（models の中の 1 つ）か null（表が空・読めない）。 */
        public final String defModel;
        /** 選べる権限の型（ask＝毎回聞く・auto＝自動・plan＝計画だけ）。 */
        public final List<String> perms;

        CliOpts(String kind, List<OptModel> models, String defModel, List<String> perms) {
            this.kind = kind;
            this.models = Collections.unmodifiableList(models);
            this.defModel = defModel;
            this.perms = Collections.unmodifiableList(perms);
        }

        public OptModel model(String id) {
            if (id != null) for (OptModel m : models) if (m.id.equals(id)) return m;
            return null;
        }

        /** そのモデル（null＝既定のモデル）で選べる強さ。モデルが表に無ければ空。 */
        public List<String> effortsFor(String modelId) {
            OptModel m = model(modelId != null ? modelId : defModel);
            return m == null ? Collections.<String>emptyList() : m.efforts;
        }

        /**
         * 選んだ値が表の中か（サーバーの opts_ok と同じ・null が「既定」）。表がまだ空の間は model・effort が null の時だけ通る。
         * 画面が「始める」を灰色にする目安に使える（最後に決めるのはサーバー＝外れは badopt）。
         */
        public boolean allows(String model, String effort, String perm) {
            if (perm == null || !perms.contains(perm)) return false;
            if (models.isEmpty()) return model == null && effort == null;
            if (model != null && model(model) == null) return false;
            return effort == null || effortsFor(model).contains(effort);
        }
    }

    /** 表示名 → 40 字まで・制御の字・向きを変える字・幅の無い字を消す（空白は 1 つに）。サーバーの opts_clean_name と同じ。 */
    static String optName(String s) {
        if (s == null) return "";
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < s.length(); ) {
            int cp = s.codePointAt(i);
            i += Character.charCount(cp);
            int t = Character.getType(cp);
            if ("ㅤᅟᅠ⠀឴឵᠎ﾠ­͏؜".indexOf(cp) >= 0
                    || t == Character.FORMAT || t == Character.PRIVATE_USE || t == Character.SURROGATE || t == Character.UNASSIGNED) continue;
            if (t == Character.CONTROL || t == Character.LINE_SEPARATOR || t == Character.PARAGRAPH_SEPARATOR || t == Character.SPACE_SEPARATOR) b.append(' ');
            else b.appendCodePoint(cp);
        }
        String r = b.toString().replaceAll(" +", " ").trim();
        if (r.codePointCount(0, r.length()) > OPTS_NAME_MAX) r = r.substring(0, r.offsetByCodePoints(0, OPTS_NAME_MAX)).trim();
        return r;
    }

    /** モデル・段の字の形（サーバーの CM_VALUE_RE と同じ）。 */
    public static boolean optValueOk(String v) {
        return v != null && OPT_VALUE.matcher(v).matches();
    }

    /** 権限の型（ask・auto・plan）か。 */
    public static boolean optPermOk(String v) {
        return v != null && java.util.Arrays.asList(LIVE_PERMS).contains(v);
    }

    private static String optValue(Object o) {
        return o instanceof String && OPT_VALUE.matcher((String) o).matches() ? (String) o : null;
    }

    /**
     * 「cli opts <種類> <JSON の base64url>」→ CliOpts。形が違えば null（種類・base64・JSON・最上位が object でない）。
     * 欄の値は照らし直す: 形の合わないモデル・段・権限は捨てる（行ごと捨てない）・重なりは先の物・数の上限を越える分は捨てる・
     * 知らない欄（どの深さでも）は読み飛ばす・def_model が models に無ければ null・def_effort が efforts に無ければ null。
     */
    public static CliOpts cliOpts(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 4 || !p[0].equals("cli") || !p[1].equals("opts") || !isLive(p[2])
                || p[3].length() > OPTS_B64_MAX || !OPT_B64.matcher(p[3]).matches()) return null;
        Object root;
        try {
            root = MiniJson.parse(new String(Base64.getUrlDecoder().decode(p[3]), StandardCharsets.UTF_8));
        } catch (IllegalArgumentException e) {   // base64 の崩れ・JSON の崩れ・深すぎ
            return null;
        }
        if (!(root instanceof java.util.Map)) return null;
        java.util.Map<?, ?> m = (java.util.Map<?, ?>) root;
        List<OptModel> models = new ArrayList<>();
        Object ms = m.get("models");
        if (ms instanceof List) {
            for (Object mo : (List<?>) ms) {
                if (models.size() >= OPTS_MODELS_MAX) break;
                if (!(mo instanceof java.util.Map)) continue;
                java.util.Map<?, ?> r = (java.util.Map<?, ?>) mo;
                String id = optValue(r.get("id"));
                if (id == null || modelIn(models, id)) continue;
                String name = r.get("name") instanceof String ? optName((String) r.get("name")) : "";
                List<String> efforts = new ArrayList<>();
                if (r.get("efforts") instanceof List) {
                    for (Object e : (List<?>) r.get("efforts")) {
                        String ev = optValue(e);
                        if (ev != null && !efforts.contains(ev) && efforts.size() < OPTS_EFFORTS_MAX) efforts.add(ev);
                    }
                }
                String de = optValue(r.get("def_effort"));
                models.add(new OptModel(id, name.isEmpty() ? id : name, efforts, de != null && efforts.contains(de) ? de : null));
            }
        }
        String dm = optValue(m.get("def_model"));
        if (dm != null && !modelIn(models, dm)) dm = null;
        List<String> perms = new ArrayList<>();
        if (m.get("perms") instanceof List) {
            for (Object o : (List<?>) m.get("perms")) {
                if (o instanceof String && java.util.Arrays.asList(LIVE_PERMS).contains(o) && !perms.contains(o)) perms.add((String) o);
            }
        }
        return new CliOpts(p[2], models, dm, perms);
    }

    private static boolean modelIn(List<OptModel> l, String id) {
        for (OptModel m : l) if (m.id.equals(id)) return true;
        return false;
    }

    /** 「cli opts <種類>」（選択肢の表を頼む）。種類が違えば null。 */
    public static String cliOptsAskLine(String kind) {
        return isLive(kind) ? "cli opts " + kind : null;
    }

    /**
     * 「cli new2 <種類> <作業フォルダ b64> <model|-> <effort|-> <ask|auto|plan> <文 b64>」。model・effort は null＝既定（-）。
     * 形の外（種類・値の形・権限・作業フォルダ・文）は null。作業フォルダと文は cliNewLine と同じ作り。
     */
    public static String cliNew2Line(String kind, String dir, String model, String effort, String perm, String text) {
        if (model != null && optValue(model) == null || effort != null && optValue(effort) == null) return null;
        if (perm == null || !java.util.Arrays.asList(LIVE_PERMS).contains(perm)) return null;
        String l = cliNewLine(kind, dir, text);
        if (l == null) return null;
        String[] q = l.split(" ");   // cli new <種類> <作業フォルダ b64> <文 b64>
        return "cli new2 " + q[2] + " " + q[3] + " " + (model == null ? "-" : model) + " " + (effort == null ? "-" : effort) + " " + perm + " " + q[4];
    }

    // ---- 新しい会話の作業フォルダを PC に作る。
    //   スマホ →「cli mkdir <親の道の b64url|-> <名前の b64url>」（- はホーム・親は今の候補かホームだけ）
    //   サーバー →「cli mkdird <語> <作った道の b64url|->」。語＝ok（作った）・exists（前に作った物か空の物がもう有った＝ok と同じに扱う）・
    //   taken（元から有る別のフォルダ＝選ばせない・別の名前にしてもらう）・bad（名前が使えない）・
    //   noparent（そこには作れない）・fail（PC で作れなかった）・none（このサーバーでは作れない）・stop（PC の設定で止めている）。
    //   ok・exists の後に新しい「cli dirs」が来る（作ったフォルダが候補に入っている）＝選ぶのは候補の行が来てから。

    /** 名前の字数の上限（UTF-16・サーバーの MKDIR_NAME_MAX と同じ）。 */
    public static final int MKDIR_NAME_MAX = 100;

    private static final String MKDIR_BAD_CHARS = "<>:\"|?*/\\";
    private static final java.util.Set<String> MKDIR_RESERVED = new java.util.HashSet<>(java.util.Arrays.asList(
            "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
            "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"));

    /**
     * 新しいフォルダの名前として使えるか（サーバーの mkdir_name_ok と同じ決まり）: 1 つの階層だけ（/ \ を含まない）・. で始まらない（.. も）・
     * < > : " | ? * と制御の字を含まない・末尾が空白か . でない・Windows の予約名（CON PRN AUX NUL COM1-9 LPT1-9・拡張子つきも）でない・UTF-16 で 1〜100 字。
     */
    public static boolean mkdirNameOk(String name) {
        if (name == null || name.isEmpty() || name.length() > MKDIR_NAME_MAX) return false;
        if (name.charAt(0) == '.' || name.endsWith(" ") || name.endsWith(".")) return false;
        for (int i = 0; i < name.length(); i++) {
            char c = name.charAt(i);
            if (MKDIR_BAD_CHARS.indexOf(c) >= 0 || Character.getType(c) == Character.CONTROL) return false;
        }
        int dot = name.indexOf('.');
        String stem = (dot < 0 ? name : name.substring(0, dot));
        int e = stem.length();
        while (e > 0 && stem.charAt(e - 1) == ' ') e--;
        return !MKDIR_RESERVED.contains(stem.substring(0, e).toUpperCase(java.util.Locale.ROOT));
    }

    /** 前後の半角の空白だけを落とす（Java の trim は タブ・改行などの制御の字も落とす＝PC 版の trim_matches(' ') とサーバーの見方に合わせる）。null は null。 */
    public static String mkdirTrim(String name) {
        if (name == null) return null;
        int b = 0, e = name.length();
        while (b < e && name.charAt(b) == ' ') b++;
        while (e > b && name.charAt(e - 1) == ' ') e--;
        return name.substring(b, e);
    }

    /** 一時フォルダ用の名前か（サーバーの cli_dir_skip が断る名前＝temp・tmp・fleet-work で始まる名前・大文字小文字は問わない）。 */
    public static boolean mkdirNameTemp(String name) {
        if (name == null) return false;
        String low = name.toLowerCase(java.util.Locale.ROOT);
        return low.equals("temp") || low.equals("tmp") || low.startsWith("fleet-work");
    }

    /** ホーム直下の AppData（設定の置き場・サーバーが bad で断る・大文字小文字は問わない）。 */
    public static boolean mkdirHomeDeny(String name) {
        return name != null && name.toLowerCase(java.util.Locale.ROOT).equals("appdata");
    }

    /** 名前が使えない時の一言（使える名前なら null）。置き場所の決まりは見ない（ホーム直下かは {@link #mkdirNameNote(String, boolean)}）。 */
    public static String mkdirNameNote(String name) {
        return mkdirNameNote(name, false);
    }

    /** 名前が使えない時の一言（使える名前なら null）。前後の半角の空白は落として見る。atHome＝ホームに直に作る（AppData は断る・PC 版の check_folder_name_at と同じ）。画面は送る前にこれで断る。 */
    public static String mkdirNameNote(String name, boolean atHome) {
        name = mkdirTrim(name);
        if (name == null || name.isEmpty()) return Msg.t("cvs.mk_empty");
        if (name.length() > MKDIR_NAME_MAX) return Msg.t("cvs.mk_long", "n", String.valueOf(MKDIR_NAME_MAX));
        if (!mkdirNameOk(name)) return Msg.t("cvs.mk_badname");
        if (mkdirNameTemp(name)) return Msg.t("cvs.mk_temp");
        if (atHome && mkdirHomeDeny(name)) return Msg.t("cvs.mk_appdata");
        return null;
    }

    /** 「cli mkdir <親の道の b64url|-> <名前の b64url>」。parent が null＝ホーム。名前が使えない（一時フォルダ用の名前・ホーム直下の AppData も）・親が空か長すぎる（サーバーは 400 字まで）なら null（送らない）。 */
    public static String cliMkdirLine(String parent, String name) {
        if (!mkdirNameOk(name) || mkdirNameTemp(name) || parent == null && mkdirHomeDeny(name)
                || parent != null && (parent.isEmpty() || parent.length() > 400)) return null;
        Base64.Encoder e = Base64.getUrlEncoder().withoutPadding();
        return "cli mkdir " + (parent == null ? "-" : e.encodeToString(parent.getBytes(StandardCharsets.UTF_8))) + " "
                + e.encodeToString(name.getBytes(StandardCharsets.UTF_8));
    }

    /** 「cli mkdird <語> <作った道の b64url|->」→ {語, 作った道 or null}。形が違う・ok／exists なのに道が無ければ null。 */
    public static String[] cliMkdird(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 4 || !p[0].equals("cli") || !p[1].equals("mkdird") || !WORD.matcher(p[2]).matches()) return null;
        String path = null;
        if (!p[3].equals("-")) {
            path = text(p[3]);
            if (path == null || path.isEmpty()) return null;
        }
        if ((p[2].equals("ok") || p[2].equals("exists")) && path == null) return null;
        return new String[]{p[2], path};
    }

    /** 作れなかった時の一言（ok・exists は null＝成功）。 */
    public static String mkdirNote(String word) {
        switch (word) {
            case "ok":
            case "exists": return null;
            case "taken": return Msg.t("words.mkdir_taken");
            case "bad": return Msg.t("words.mkdir_bad");
            case "noparent": return Msg.t("words.mkdir_noparent");
            case "fail": return Msg.t("cvs.mk_fail");
            case "none": return Msg.t("cvs.mk_none");
            case "stop": return Msg.t("cvs.pc_stop");
            default: return Msg.t("words.mkdir_fail_w", "w", word);
        }
    }

    /** 「cli perm <local_id> <番> y|n」。 */
    public static String cliPermLine(String lid, String rid, boolean yes) {
        return cliPermLine(lid, rid, yes ? "y" : "n");
    }

    // ---- Antigravity の CLI の会話の許可の選び肢。
    //   サーバーは問いの前に「cli permk <local_id> <番> <種類,…>」（その問いで選べる ACP の選び肢）を送る。スマホは出ている物だけボタンにし、
    //   「cli perm <local_id> <番> <種類>」で答える（y|n は今まで通り＝一回だけ）。permk の来ない問い・「いつも」の無い問いは今まで通り 2 つ（断る・許す）。

    /** ACP の選び肢の種類（サーバーの ACP_PERM_KINDS と同じ）。（サーバー）: Claude の裏の会話の許可のフックの「この会話の間は許可」（allow_session）。 */
    public static final String[] PERM_KINDS = {"allow_once", "allow_session", "allow_always", "reject_once", "reject_always"};

    static boolean permKind(String k) {
        for (String x : PERM_KINDS) if (x.equals(k)) return true;
        return false;
    }

    /** 「cli permk <local_id> <番> <種類,…>」→ {local_id, 番, 種類,…}（知らない種類は読み捨てる）。形が違えば null。 */
    public static String[] cliPermKinds(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 5 || !p[0].equals("cli") || !p[1].equals("permk") || !LID.matcher(p[2]).matches() || !RID.matcher(p[3]).matches()
                || p[4].isEmpty()) return null;
        List<String> out = new ArrayList<>();
        out.add(p[2]);
        out.add(p[3]);
        for (String k : PERM_KINDS) if (java.util.Arrays.asList(p[4].split(",", -1)).contains(k)) out.add(k);
        if (java.util.Arrays.asList(p[4].split(",", -1)).contains(PERM_NOTE)) out.add(PERM_NOTE);   // 断る一言を受ける印（選び肢ではない）
        return out.toArray(new String[0]);
    }

    /** permk の「断る一言を受ける」印（ボタンにはしない・答えの種類にも使わない）。 */
    public static final String PERM_NOTE = "note";
    /** 断る一言の字数の上限（サーバーの HOOKPERM_NOTE_MAX・UTF-16 の数）。 */
    public static final int PERM_NOTE_MAX = 200;
    /** 一言の欄を開いている間の拒否のボタンの字（PC 版と同じ）。 */
    public static String PERM_NOTE_SEND() {
        return Msg.t("perm.note_send");
    }
    /** 一言の欄の案内（空のまま送ってもよい）。 */
    public static String PERM_NOTE_HINT() {
        return Msg.t("perm.note_hint");
    }

    /** 断る一言を 1 行に（空白・改行はまとめて 1 つの空白・制御の字を除く・PERM_NOTE_MAX で切る・サロゲートの片割れを残さない）。 */
    public static String permNoteClean(String note) {
        if (note == null) return "";
        StringBuilder sb = new StringBuilder();
        for (String w : note.trim().split("\\s+")) {
            if (w.isEmpty()) continue;
            if (sb.length() > 0) sb.append(' ');
            for (int i = 0; i < w.length(); i++) if (!Character.isISOControl(w.charAt(i))) sb.append(w.charAt(i));
        }
        String s = sb.toString().trim();
        if (s.length() > PERM_NOTE_MAX) {
            int end = PERM_NOTE_MAX;
            if (Character.isHighSurrogate(s.charAt(end - 1))) end--;
            s = s.substring(0, end);
        }
        return s;
    }

    /**
     * 拒否に一言を付けた答え「cli perm <local_id> <番> reject_once <一言の b64>」（permk に note がある問いだけ使う）。
     * 一言が空なら choice のまま（一言なしの拒否）。choice が拒否（n・reject_once）でない・形の外なら null。
     */
    public static String cliPermNoteLine(String lid, String rid, String choice, String note) {
        if (!("n".equals(choice) || "reject_once".equals(choice))) return null;
        String n = permNoteClean(note);
        if (n.isEmpty()) return cliPermLine(lid, rid, choice);
        String base = cliPermLine(lid, rid, "reject_once");
        return base == null ? null : base + " " + Base64.getUrlEncoder().withoutPadding().encodeToString(n.getBytes(StandardCharsets.UTF_8));
    }

    /** 拒否の側のボタンで、一言の欄を開くか（その問いの permk に note があり、押したのが今回だけの拒否）。 */
    public static boolean permNoteOpens(List<String> kinds, String choice) {
        return kinds != null && kinds.contains(PERM_NOTE) && ("n".equals(choice) || "reject_once".equals(choice));
    }

    /** 押したカード（会話・問いの番）が、押した時の今の問い（会話 lid・cliPerm の {番, 字}）と同じか（違えば答えを送らない）。 */
    public static boolean permSame(String cardLid, String cardRid, String lid, String[] pm) {
        return cardLid != null && cardRid != null && cardLid.equals(lid) && pm != null && cardRid.equals(pm[0]);
    }

    /**
     * 許可のカードのボタンの並び（行ごと・左から）。kinds＝その問いで選べる種類（null＝permk が来ていない）。
     * 「いつも」が無ければ今まで通り [[n, y]]（断る・許す）。あれば 1 行目＝今回だけ拒否・今回だけ許可・2 行目＝いつも拒否・いつも許可（出ている物だけ）。
     * 今回だけ拒否が無い時は 1 行目の左に n（断る＝サーバーは取り消しで答える）を足す（いつも拒否があっても足す）。
     * 「この会話の間は許可」（allow_session）があれば 2 行目に出す（「いつも」と同じ行・設定に残らないので 1 回押し）。
     */
    public static List<List<String>> permRows(List<String> kinds) {
        List<List<String>> rows = new ArrayList<>();
        boolean always = kinds != null && (kinds.contains("allow_always") || kinds.contains("reject_always") || kinds.contains("allow_session"));
        if (!always) {
            rows.add(java.util.Arrays.asList("n", "y"));
            return rows;
        }
        List<String> once = new ArrayList<>(), alw = new ArrayList<>();
        if (kinds.contains("reject_once")) once.add("reject_once");
        else once.add("n");   // 今回だけ拒否が無い問いでも、今回だけ断る n（サーバーは取り消しで答える）を出す＝「いつも拒否」しか断る道が無い形にしない
        if (kinds.contains("allow_once")) once.add("allow_once");
        if (kinds.contains("reject_always")) alw.add("reject_always");
        if (kinds.contains("allow_session")) alw.add("allow_session");
        if (kinds.contains("allow_always")) alw.add("allow_always");
        if (!once.isEmpty()) rows.add(once);
        rows.add(alw);
        return rows;
    }

    /** ボタンの字。y・n も「許可」「拒否」＝共通の言葉の表（Words・PC 版と同じ）。 */
    public static String permLabel(String choice) {
        return Words.perm(choice);
    }

    /** 許す側のボタンか（色・止めるスイッチの間）。 */
    public static boolean permAllows(String choice) {
        return "y".equals(choice) || (choice != null && choice.startsWith("allow_"));
    }

    /**
     * 「いつも許可」の 1 回目に出す一言（2 回押しで決める）。何が覚えられるかは Antigravity が決める（文書では、命令は頭の語か全文の一致・
     * Windows の PowerShell・cmd は全文の一致）＝断定しない言い方にする。
     */
    public static String ALWAYS_NOTE() {
        return Msg.t("perm.always_note");
    }
    /** 「いつも拒否」の 1 回目に出す一言（これも 2 回押し）。 */
    public static String ALWAYS_NO_NOTE() {
        return Msg.t("perm.always_no_note");
    }

    /** 「いつも」の 1 回目の一言（許可・拒否）。 */
    public static String alwaysNote(String choice) {
        return "reject_always".equals(choice) ? ALWAYS_NO_NOTE() : ALWAYS_NOTE();
    }
    /** 「いつも許可」の 1 回目の後のボタンの字。 */
    public static String ALWAYS_ARMED() {
        return Msg.t("perm.always_armed");
    }

    /** 「cli perm <local_id> <番> <y|n|種類>」（choice が形の外なら null）。 */
    public static String cliPermLine(String lid, String rid, String choice) {
        if (lid == null || !LID.matcher(lid).matches() || rid == null || !RID.matcher(rid).matches()) return null;
        if (!("y".equals(choice) || "n".equals(choice) || permKind(choice))) return null;
        return "cli perm " + lid + " " + rid + " " + choice;
    }

    /**
     * caps permmark: 答えの行の最後に、見せた問いの字（サーバーが送った「道具<TAB>中身」そのまま）の印を付ける。
     * 印＝UTF-8 の SHA-256 の頭 16 桁（サーバーの perm_mark・PC 版の text_mark と同じ）。
     */
    public static String permMarked(String line, String text) {
        if (line == null || text == null) return line;
        try {
            byte[] h = java.security.MessageDigest.getInstance("SHA-256").digest(text.getBytes(StandardCharsets.UTF_8));
            StringBuilder s = new StringBuilder(line).append(" m:");
            for (int i = 0; i < 8; i++) s.append(String.format("%02x", h[i] & 0xff));
            return s.toString();
        } catch (java.security.NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);   // SHA-256 はどの Java にもある
        }
    }

    /** 「cli stop <local_id>」。 */
    public static String cliStopLine(String lid) {
        return lid != null && LID.matcher(lid).matches() ? "cli stop " + lid : null;
    }

    /**
     * 「止める」を出せる会話か。印 l の CLI の会話（今まで通り）と、サーバーが clistop を言う時の印 b の CLI の会話（裏の会話・
     * cliSay＝入力欄を出しているカード）。言わないサーバーの印 b のカードには出さない。
     */
    public static boolean canStop(Item it, boolean cliStopOk) {
        return it != null && (it.live || cliStopOk && it.cliSay) && it.can(Can.STOP);   // can の stop も
    }

    /** 許可のボタン（許す・断る）を出せる会話か＝印 l の CLI の会話（と裏の会話〈印 b〉）で、can の perm も。 */
    public static boolean canPerm(Item it) {
        if (it == null) return false;
        if (it.live) return it.can(Can.PERM);
        // 裏の会話（印 b・cliSay）は、サーバーが can に perm を言ったカードだけ許可のカード（全体のフックの許可＝サーバーが cli perm の行で送る・can が無いカードは今まで通り出さない）
        Can.Row r = it.cliSay ? Can.of(it.lid) : null;
        return r != null && r.has(Can.PERM) && it.can(Can.PERM);
    }

    /** サーバーが裏の会話の許可・問いの答え待ちに出す知らせ（cb … n）の頭。 */
    public static final String ASK_NOTE_HEAD = "⏸ 許可か質問の答え待ち";
    /** その間の入力欄の案内。 */
    public static String ASK_HINT() {
        return Msg.t("perm.ask_hint");
    }

    /** 見ているパネルの一番新しい塊が、サーバーの「答え待ち」の知らせか（後ろに発言・答えが来たら外れる）。 */
    public static boolean askWaiting(Board bd) {
        if (bd == null || bd.blocks.isEmpty()) return false;
        Block b = bd.blocks.get(bd.blocks.size() - 1);
        return b.kind == 'n' && b.text != null && b.text.startsWith(ASK_NOTE_HEAD);
    }

    /** 「clidlg &lt;local_id&gt; close」＝PC で開いている画面（ダイアログ）を閉じて、預かっている文を送らせる。 */
    public static String cliDlgLine(String lid) {
        return lid != null && LID.matcher(lid).matches() ? "clidlg " + lid + " close" : null;
    }

    /** 「clidlg &lt;local_id&gt; close」の形か（Out の関所）。 */
    public static boolean isCliDlgLine(String line) {
        return line != null && line.startsWith("clidlg ") && line.endsWith(" close") && line.equals(cliDlgLine(line.substring(7, Math.max(7, line.length() - 6))));
    }

    /** 「clidlg 1」＝この接続は新しい訳の語（dialog・pcwait・dlgclosed・rwhy の nodir・running 等）を読むと言う（接続ごと）。 */
    public static final String CLIDLG_ON = "clidlg 1";
    /** 「clidlg 0」＝読まない接続に戻す（今の画面は言わないが、関所は形を通す）。 */
    public static final String CLIDLG_OFF = "clidlg 0";

    /** 「clidlg 1」「clidlg 0」の形か（Out の関所）。 */
    public static boolean isCliDlgMode(String line) {
        return CLIDLG_ON.equals(line) || CLIDLG_OFF.equals(line);
    }

    /** 画面を閉じる頼みの訳（cli did &lt;lid&gt; dlg &lt;語&gt;）→ 帯の字。 */
    public static String dlgDidNote(String word) {
        switch (word == null ? "" : word) {
            case "ok": return Msg.t("words.srvq_close_ok");
            case "no": case "pcwait": case "noadd": return Msg.t("words.srvq_close_no");
            case "gone": case "idle": return Msg.t("words.srvq_close_gone");
            default: return Msg.t("words.srvq_close_fail", "w", word == null ? "?" : word);
        }
    }

    /** 許す／断る・止めるの訳 → 帯の字。 */
    public static String cliDidNote(String what, String word) {
        if ("dlg".equals(what)) return dlgDidNote(word);
        boolean perm = "perm".equals(what);
        if (!perm && "slow".equals(word)) return Msg.t("words.stop_slow");   // 裏の会話へ Esc を送ったが、まだ考え中
        if (!perm && "noadd".equals(word)) return Msg.t("words.stop_noadd");   // 許可・問いの答え待ち
        if (!perm && "pcterm".equals(word)) return Msg.t("words.stop_pcterm");   // サーバー
        switch (word == null ? "" : word) {
            case "ok": return perm ? Msg.t("cvs.perm_ok") : Msg.t("words.stop_ok");
            case "stop": return Msg.t("cvs.perm_stop");
            case "idle": return perm ? Msg.t("cvs.perm_idle") : Msg.t("cvs.stop_idle");
            case "noonce": return Msg.t("cvs.perm_noonce");   // Antigravity（「いつも許可」は選ばない）
            case "nokind": return Msg.t("cvs.perm_nokind");   // （サーバー）
            case "unsupported": return perm ? Msg.t("cvs.perm_unsupported") : Msg.t("words.stop_fail", "w", word);
            case "busy": return perm ? Msg.t("cvs.perm_busy") : Msg.t("words.stop_fail", "w", word);
            case "dry": return Msg.t("cvs.perm_dry");   // Antigravity のアプリの許可は、まだ押さない設定（サーバーの agyperm_live が切）
            case "changed": return Msg.t("ra.card_content");   // caps permmark: 印が今の問いと違う＝答えていない
            case "gone": return perm ? Msg.t("cvs.perm_gone") : Msg.t("cvs.ag_gone");
            default: return perm ? Msg.t("words.perm_fail", "w", word) : Msg.t("words.stop_fail", "w", word);
        }
    }

    /** 許可の問いの字（「道具<TAB>中身」）→ {道具, 中身}。 */
    public static String[] permParts(String text) {
        int i = text == null ? -1 : text.indexOf('\t');
        return i < 0 ? new String[]{text == null ? "" : text, ""} : new String[]{text.substring(0, i), text.substring(i + 1)};
    }

    /** CLI の会話の種類 → 担当（色・絞り込み・サーバーの LIVE_SRC と同じ）。 */
    public static String liveSrc(String kind) {
        Kind k = knownKind(kind);   // サーバーの表（cli kinds）が先（ccli・xcli・gcli も）・無ければ LEGACY・知らない種類は今まで通り claude
        if (k == null) k = legacyOfKind(kind);
        return k != null ? k.src : "claude";
    }

    /** 担当 → その担当の CLI の名前（許可の問いの字）。 */
    public static String cliName(String src) {
        return "gemini".equals(src) ? "Antigravity" : srcName(src);   // 画面には「CLI」を付けない
    }

    /** 種類 → ボタンの字。 */
    public static String agentName(String kind) {
        // 画面には「CLI」を付けない（新しい会話は全部 CLI だから）・gcli＝Antigravity
        Kind k = knownKind(kind);   // サーバーの表（cli kinds の名前）が先（ccli・xcli・gcli も）・無ければ LEGACY
        if (k == null) k = legacyOfKind(kind);
        if (k != null) return k.name;
        for (int i = 0; i < AGENT_KINDS.length; i++) if (AGENT_KINDS[i].equals(kind)) return AGENT_NAMES[i];
        return kind;
    }

    /** 種類の名前から「（裏）」の注記を外した短い名前（Claude（裏）→ Claude）。 */
    private static String shortName(String kind) {
        return agentName(kind).replaceAll("\\s*[（(].*?[）)]", "");
    }

    /** ログインしていない（灰色の）ボタンを押した時の一言。 */
    public static String loginNote(String kind) {
        return Msg.t("cvs.login", "ai", shortName(kind));
    }

    /** 灰色のボタンを押した時の一言（見立て違いの逃げ道＝長押しで始められる）。 */
    public static String loginTapNote(String kind) {
        return loginNote(kind) + Msg.t("cvs.long_press");
    }

    /** ログイン切れ（~ / 3）のボタンを押した時の一言。 */
    public static String expiredTapNote(String kind) {
        return Msg.t("cvs.expired", "ai", shortName(kind));
    }

    /** 一覧の描き直しの印の一部＝ログインしていない種類の集まり（順は決まった形・変われば印が変わる）。 */
    public static String noLoginSig(java.util.Set<String> kinds) {
        return kinds == null || kinds.isEmpty() ? "" : "/nl" + new java.util.TreeSet<>(kinds);
    }

    /** ログインしていない・ログイン切れの両方を含めた一覧描き直しの印。 */
    public static String authSig(java.util.Set<String> noLogin, java.util.Set<String> expired) {
        String nl = noLoginSig(noLogin);
        String ex = expired == null || expired.isEmpty() ? "" : "/ex" + new java.util.TreeSet<>(expired);
        return nl + ex;
    }

    // 一覧の行の担当（Claude・Codex・知らない担当はそのままの字）の名前と色・絞り込み・読むだけの訳。

    /** 担当の名前（一覧の印・絞り込みの丸カード・パネルの頭）。 */
    public static String srcName(String src) {
        switch (src == null ? "" : src) {
            case "claude":
            case "codex": {
                Kind k = kindOfSrc(src);   // サーバーの表（cli kinds の名前）が先・無ければ LEGACY（同じ名前）
                return k != null ? k.name : legacyOfSrc(src).name;
            }
            // gemini の担当は Gemini の会話も Antigravity の会話も入る＝担当の名前は今まで通り（サーバーの表の gcli の名前は Antigravity＝種類の名前）
            case "gemini": return "Gemini";
            case "antigravity": return "Antigravity";
            case "local": return Msg.t("agent.local");
            default:
                Kind k = kindOfSrc(src);   // サーバーの表の種類の担当（cli kinds の名前）
                return k != null ? k.name : src == null || src.isEmpty() ? "Claude" : src;
        }
    }

    /**
     * 担当の色（明るい画面・暗い画面）。Claude は強め（朱）の字の色をそのまま（accentText）・知らない担当は薄い字（muted）。
     * 意味のある色表（Codex＝緑・Gemini＝青）はここだけに置き、試験（ConvTest.srcColors）で地とのコントラストを監視する。
     * 地の色が分からない呼び方（試験など）は、サーバーの表の色もそのまま返す（確かめない）。
     */
    public static int srcColor(String src, boolean dark, int accentText, int muted) {
        return srcColor(src, dark, accentText, muted, false, 0, 0);
    }

    /**
     * サーバーの表（cli kinds）から来た色は、地（bg）の上でもカードの面（card）の上でも字の 4.5:1 に届かなければ、薄い字（muted）へ落とす
     * ＝サーバーが変な色を言っても読めなくならない（LEGACY の色と、それと同じ値の表の色は今まで通り確かめない＝見た目は今と同じ）。
     */
    public static int srcColor(String src, boolean dark, int accentText, int muted, int bg, int card) {
        return srcColor(src, dark, accentText, muted, true, bg, card);
    }

    private static int srcColor(String src, boolean dark, int accentText, int muted, boolean check, int bg, int card) {
        switch (src == null ? "" : src) {
            case "claude": return accentText;   // 端末の組（テーマ）の朱のまま（サーバーの表の ccli の色は使わない＝LEGACY の注）
            case "codex":
            case "gemini":
            case "antigravity": {
                // サーバーの表（cli kinds の色）が先・無ければ LEGACY（同じ色）。antigravity の担当は gemini の色
                Kind k = kindOfSrc("antigravity".equals(src) ? "gemini" : src);
                if (k != null) return tableColor(k, dark, muted, check, bg, card);
                k = legacyOfSrc("antigravity".equals(src) ? "gemini" : src);
                return dark ? k.dark : k.light;
            }
            default:
                Kind k = kindOfSrc(src);   // サーバーの表の種類の担当（cli kinds の色）
                return k != null ? tableColor(k, dark, muted, check, bg, card) : muted;
        }
    }

    /**
     * サーバーの表の色。確かめる呼び方なら、地・カードの面のどちらとも 4.5:1 に届かない時は muted。
     * ただし端末が元から持つ色（LEGACY の ccli・xcli・gcli）と同じ値なら確かめない＝端末が保証している色（見た目は今と同じ・
     * 例: レトロウィンドウの明るい画面の地 dad6ce の上で Codex の緑 1E6B47 は 4.46:1 だが、今まで通り緑のまま）。
     */
    private static int tableColor(Kind k, boolean dark, int muted, boolean check, int bg, int card) {
        int c = dark ? k.dark : k.light;
        if (!check) return c;
        Kind lg = legacyOfKind(k.kind);
        if (lg != null && c == (dark ? lg.dark : lg.light)) return c;
        return io.github.kobaaiapps.style.Tokens.contrast(c, bg) >= 4.5 && io.github.kobaaiapps.style.Tokens.contrast(c, card) >= 4.5 ? c : muted;
    }

    /** 担当の決まった並び（丸カードの位置が会話の新しさで入れ替わらない）。知らない担当はこの後に名前順。 */
    private static final String[] SRC_ORDER = {"claude", "codex", "gemini", "antigravity", "local"};

    /** 一覧にある担当（決まった並び）。 */
    public static List<String> srcs(List<Item> items) {
        return chipSrcs(items, java.util.Collections.<String, Boolean>emptyMap());
    }

    /**
     * 絞り込みの丸カードと行の担当の印を出すか。
     * Codex を読めるサーバー（native）なら担当が 1 つでも出す（PC ごとに出たり消えたりしない）・古いサーバーは今まで通り 2 つ以上の時だけ。
     */
    public static boolean showSrcs(List<Item> items, boolean nativeOk) {
        return nativeOk || srcs(items).size() >= 2;
    }

    /** 会話がある担当と、接続先で新しい会話を始められる担当を並べる。 */
    public static List<String> chipSrcs(List<Item> items, java.util.Map<String, Boolean> agents) {
        java.util.Set<String> sources = new java.util.TreeSet<>();
        if (items != null) for (Item it : items) sources.add(it.sourceGroup());
        for (java.util.Map.Entry<String, Boolean> e : agents.entrySet()) {
            if (!Boolean.TRUE.equals(e.getValue())) continue;
            String kind = e.getKey();
            sources.add("gcli".equals(kind) ? "antigravity" : isLive(kind) ? liveSrc(kind) : kind);
        }
        List<String> out = new ArrayList<>();
        for (String k : SRC_ORDER) if (sources.remove(k)) out.add(k);
        out.addAll(sources);
        return out;
    }

    /** その担当の会話が一覧にあるか（無い担当の丸カードは薄く・押せない）。 */
    public static boolean hasSrc(List<Item> items, String src) {
        for (Item it : items == null ? new ArrayList<Item>() : items) if (src.equals(it.sourceGroup())) return true;
        return false;
    }

    /** 全部の担当を選んだ形は「選んでいない」と同じ（保存する時に空へ戻す）。 */
    public static java.util.Set<String> normPick(java.util.Set<String> picked, List<Item> items) {
        java.util.Set<String> s = new java.util.HashSet<>(picked == null ? java.util.Collections.<String>emptySet() : picked);
        if (s.containsAll(srcs(items))) s.clear();
        return s;
    }

    /** 絞り込み中は選んだ担当だけを出す。 */
    public static List<Item> pick(List<Item> items, java.util.Set<String> picked, java.util.Set<Long> need) {
        return pick(items, picked);
    }

    /**
     * 絞り込み（「押した物だけを出す・複数選べる・誰も選んでいない時は全部」）。選んだ担当が一覧に 1 本も無い・担当が 1 つだけの時も全部
     * （覚えた絞り込みで戻すカードの無い空の一覧にしない）。
     */
    public static List<Item> pick(List<Item> items, java.util.Set<String> picked) {
        List<Item> all = items == null ? new ArrayList<Item>() : items;
        if (picked == null || picked.isEmpty() || srcs(all).size() < 2) return all;
        List<Item> out = new ArrayList<>();
        for (Item it : all) if (picked.contains(it.sourceGroup())) out.add(it);
        return out.isEmpty() ? all : out;
    }

    /** 読むだけの会話の訳（欄の代わりの 1 行）。 */
    public static String roNote(String src) {
        String n = srcName(src);
        return Msg.t("cvs.ro_note", "n", n);
    }

    /**
     * Codex の会話へ送った訳 → 帯の字（サーバーが Codex の順番待ちに積み、PC を使っていなければ会話を開いて届ける・5 分で読まれなければ取り消す）。
     */
    public static String nativeSayNote(String word) {
        switch (word == null ? "" : word) {
            case "ok": return Msg.t("cvs.cx_ok");
            case "wait": return Msg.t("cvs.cx_wait");
            case "stopped": return Msg.t("cvs.cx_stopped");
            case "pcask": return Msg.t("cvs.cx_pcask");
            case "unknown": return Msg.t("cvs.cx_unknown");
            case "maybe": return Msg.t("cvs.cx_maybe");
            case "running": return Msg.t("cvs.cx_running");
            case "nohint": return Msg.t("cvs.cx_nohint");
            case "busy": return Msg.t("cvs.cx_busy");
            case "error": return Msg.t("cvs.cx_error");
            case "old": return Msg.t("cvs.cx_old");
            // 読むだけだった Codex の会話をサーバーの Codex CLI で続ける時の訳
            case "inuse": return Msg.t("words.csay_inuse");
            case "nodir": return Msg.t("cvs.cx_nodir");
            case "none": return Msg.t("cvs.cx_none");
            default: return sayNote(word, false, null);
        }
    }

    /** Antigravity Desktop の会話へ送った訳 → 帯の字（"Codex" / "Claude" を混ぜない）。 */
    public static String agySayNote(String code) {
        return agySayNote(code, null);
    }

    /** head＝nomodel の時の元のモデルの名前。 */
    public static String agySayNote(String code, String head) {
        switch (code == null ? "" : code) {
            case "nomodel": return noModelNote(head);
            case "ok": return Msg.t("cvs.ag_g_ok");
            case "nohint": return Msg.t("cvs.ag_g_nohint");
            case "nowin": return Msg.t("cvs.ag_g_nowin");
            case "window": return Msg.t("cvs.ag_g_window");
            case "nosession": return Msg.t("cvs.ag_g_nosession");
            case "nobox": return Msg.t("cvs.ag_g_nobox");
            case "draft": return Msg.t("cvs.ag_g_draft");
            case "ime": return Msg.t("cvs.ag_g_ime");
            case "diff":
            case "dirty": return Msg.t("cvs.ag_g_dirty");
            case "busy": return Msg.t("cvs.cx_busy");
            case "error": return Msg.t("cvs.ag_g_error");
            case "pcterm": return PCTERM_NOTE();
            default: return sayNote(code, false, null);
        }
    }

    /** エージェントと始めた訳 → 帯の字。 */
    public static String anewNote(String word, String kind) {
        switch (word) {
            case "ok": return Msg.t("cvs.new_ok", "ai", agentName(kind));
            case "none": return Msg.t("cvs.new_none", "ai", agentName(kind));
            case "busy": return isLive(kind) ? Msg.t("cvs.new_busy_live")
                    : Msg.t("cvs.new_busy");
            case "stop": return Msg.t("cvs.pc_stop");
            case "unsafe": return Msg.t("cvs.new_unsafe");
            case "nodir": return Msg.t("cvs.new_nodir");
            case "badopt": return Msg.t("cvs.new_badopt");
            case "deelev": return Msg.t("cvs.new_deelev");   // 管理者の権限を外して起こせなかった（自動では始めない・黙って毎回聞くへ落とさない）
            case "error": return Msg.t("cvs.new_error", "ai", agentName(kind));
            default: return Msg.t("words.new_fail", "w", word);
        }
    }

    // ---- サーバー（caps topen）: 会話を PC の画面のターミナルのウィンドウで続ける。「topen <local_id> auto」→「topened <local_id> <語> <開き方|->」
    // （開き方＝attach・resume は同じ会話・fork は別の会話）。PC の画面にウィンドウを開くだけ（中身はスマホへ流れない）。

    /** 「topen <local_id> auto」の行。lid が形の外なら null（送らない）。 */
    public static String topenLine(String lid) {
        return lid != null && LID.matcher(lid).matches() ? "topen " + lid + " auto" : null;
    }

    /** 「topened <local_id> <語> <開き方|->」→ {local_id, 語, 開き方 or null}。形が違えば null。 */
    public static Object[] topened(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 4 || !p[0].equals("topened") || !LID.matcher(p[1]).matches() || !WORD.matcher(p[2]).matches()
                || !(p[3].equals("-") || p[3].equals("attach") || p[3].equals("fork") || p[3].equals("resume"))) return null;
        return new Object[]{p[1], p[2], p[3].equals("-") ? null : p[3]};
    }

    /** ターミナルで開いた訳 → パネルの下の一時の字（PC 版の words::topened と同じ言い方）。 */
    public static String topenNote(String word, String how) {
        switch (word == null ? "" : word) {
            case "ok": return "fork".equals(how) ? Msg.t("words.topen_fork") : Msg.t("words.topen_ok");
            case "nocli": return Msg.t("words.topen_nocli");
            case "stop": return Msg.t("words.topen_stop");
            case "gone": return Msg.t("words.topen_gone");
            case "none": return Msg.t("words.topen_none");
            case "busy": return Msg.t("words.topen_busy");
            case "deelev": return Msg.t("words.topen_deelev");
            default: return Msg.t("words.topen_fail", "w", word);
        }
    }

    /** 「fronted <local_id> <語>」→ {local_id, 語}。 */
    public static Object[] fronted(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 3 || !p[0].equals("fronted") || !LID.matcher(p[1]).matches() || !WORD.matcher(p[2]).matches()) return null;
        return new Object[]{p[1], p[2]};
    }

    // ---- 会話のパネルから打つ。
    // スマホは「csay <local_id> <base64url|.> [b]」（. ＝空の「送る」＝PC の灰色の候補）。サーバーはその会話のカードの番号そのものへカードの担当で打つ
    // （会話を開く→住所→その会話の記録の最後の Claude の文の頭が画面にある→欄が空→打つ→読み返す→送る）。訳は「csaid <local_id> <語> <候補の頭|.>」。

    /** 「csay …」の行（印の前まで）。lid が形の外・字が長すぎる・制御の字（改行の外）が入る時は null（送らない）。text が空＝灰色の候補。 */
    public static String csayLine(String lid, String text, boolean back) {
        if (lid == null || !LID.matcher(lid).matches() || text == null || text.length() > Reply.MAX_TEXT) return null;
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (c < 0x20 && c != '\n') return null;
        }
        String b = text.isEmpty() ? "." : Base64.getUrlEncoder().withoutPadding().encodeToString(text.getBytes(StandardCharsets.UTF_8));
        return "csay " + lid + " " + b + (back ? " b" : "");
    }

    /** 「csaid <local_id> <語> <候補の頭|.>」→ {local_id, 語, 頭 or null}。形が違えば null（頭だけ壊れていれば頭を null に）。 */
    public static Object[] csaid(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 4 || !p[0].equals("csaid") || !LID.matcher(p[1]).matches() || !WORD.matcher(p[2]).matches()) return null;
        String head = p[3].equals(".") ? null : Reply.hintText("hinttext " + p[3]);
        return new Object[]{p[1], p[2], "ok".equals(p[2]) || "nomodel".equals(p[2]) ? head : null};   // nomodel の head＝元のモデルの名前
    }

    /** 続きを元のモデルで動かせないので送っていない。 */
    public static String noModelNote(String name) {
        return name == null || name.isEmpty() ? Msg.t("words.csay_nomodel") : Msg.t("words.csay_nomodel_name", "m", name);
    }

    /** 打った訳 → 帯の字。empty＝空の「送る」（灰色の候補）。会話のパネルの言い方だけ替え、ほかは返事のパネルと同じ。 */
    public static String sayNote(String code, boolean empty, String head) {
        switch (code) {
            case "gone": return Msg.t("words.csay_gone");
            case "ro": return Msg.t("words.csay_ro");   // Codex 等の会話
            case "inuse": return Msg.t("words.csay_inuse");
            case "noresume": return Msg.t("words.csay_noresume");
            case "login": return Msg.t("words.csay_login");
            case "nomodel": return noModelNote(head);
            case "noadd": return Msg.t("cvs.ac_noadd");
            case "noq": return Msg.t("words.csay_noq");
            case "nosession": return Msg.t("words.csay_nosession");
            case "running": return Msg.t("cvs.ac_running");
            case "pcterm": return PCTERM_NOTE();   // サーバー: PC のターミナルで開いている裏の会話へは attach しない
            case "dialog": return Msg.t("cvs.cli_dialog");   // サーバー
            case "pcwait": return Msg.t("cvs.cli_pcwait");
            default: return empty ? Reply.hintSay(code, head) : Reply.say(code);
        }
    }

    /** 会話のパネルの下にボタンを出す返事のカードか（ボタンがあり・出してから 30 分の内＝サーバーの choices_live と同じ）。 */
    public static boolean showButtons(Reply r, long now) {
        return r != null && r.buttonsLive(now) && !r.stale(now);
    }

    /**
     * 欄から打ってよいか＝見たい会話・欄の書きかけの会話・パネルの流れの会話が全部同じで、流れの始めを受けていて、
     * しまった・読めない・考え中（番の途中＝許可の確かめが出ていることもある）でない時だけ。
     */
    public static boolean canSend(Board bd, String want, String fieldLid) {
        return bd != null && want != null && want.equals(fieldLid) && want.equals(bd.lid) && bd.gen >= 0
                && !"gone".equals(bd.state) && !"bad".equals(bd.state) && !"busy".equals(bd.state);
    }

    /**
     * 考え中（番の途中）で今は打てないが、終わったら送る予約はできるか
     * ＝canSend の考え中の外は全部満たす（同じ会話・始めを受けた・しまった・読めないでない）。考え中に打たない訳はそのまま＝
     * スマホが預かり、考え中が終わってから打つ。
     */
    public static boolean canLater(Board bd, String want, String fieldLid) {
        return bd != null && want != null && want.equals(fieldLid) && want.equals(bd.lid) && bd.gen >= 0 && "busy".equals(bd.state);
    }

    /**
     * 作業中でも今そのまま送れる会話か＝印 b の付いた CLI の会話
     * （サーバーは考え中の文を Claude Code の順番待ちへ打つ＝番の終わりに読まれる）。ほかの会話の作業中は「後で送る」（スマホが預かる）。
     * 印 b が外れている間（waiting）は CliKeep が預かる＝ここは偽。
     */
    public static boolean canSendBusy(Board bd, String want, String fieldLid, Item it) {
        return it != null && it.cliSay && (it.sendMark || it.cliQb) && !it.waiting && it.sendOk() && want != null && want.equals(it.lid) && canLater(bd, want, fieldLid);
    }

    /**
     * 上に加えて、考え中の CLI の会話（印 l）へもスマホで預からずにすぐ送る＝サーバーが今の番へ差し込む（Codex・csaid ok）か、
     * 番の終わりまでサーバーが預かる（Claude・Antigravity・csaid later）。スマホを閉じても送られる。
     */
    public static boolean canSendBusy(Board bd, String want, String fieldLid, Item it, boolean cliQ) {
        // フックの問いの間（hookAsk・waiting）は印 l でもサーバーへ送らない＝預かり（CliKeep）
        return canSendBusy(bd, want, fieldLid, it) || cliQ && it != null && it.live && it.sendOk() && !it.waiting && canLater(bd, want, fieldLid);
    }

    /**
     * PC 側のサーバーの預かり（caps に srvq・この接続で srvq 1 を言えた＝srvQ）: 閲覧のみでない会話なら作業中でもスマホで預からずにすぐ送る
     * （サーバーが預かって区切りで送る＝スマホを閉じても送られる）。印 b が外れている CLI の会話（waiting）も同じ。
     */
    public static boolean canSendBusy(Board bd, String want, String fieldLid, Item it, boolean cliQ, boolean srvQ) {
        return canSendBusy(bd, want, fieldLid, it, cliQ) || srvQ && it != null && it.sendOk() && canLater(bd, want, fieldLid);
    }

    /** 裏へ回っても担当（RemoteService）を止めずに持つ上限。 */
    public static final long HOLD_MS = 30 * 60 * 1000L;

    /**
     * 裏へ回った時に担当を止めずに持つか＝送っている途中・付けたファイル・後で送るの預かりがあり、持ち始めてから HOLD_MS の内。
     * （ファイルの選び・共有の元のアプリへ行って戻る間に、付けたカードが担当ごと消えていた）
     */
    public static boolean holdService(boolean uploading, int attached, boolean later, long heldMs) {
        return (uploading || attached > 0 || later) && heldMs < HOLD_MS;
    }

    /** 後で送るの判断（laterStep）。KEEP＝待つ・SEND＝今送る・DROP＝やめる（訳を出す）。 */
    public enum Later { NONE, KEEP, SEND, DROP }

    /** 考え中が終わってから送るまで待つ間（Stop のフックで番が続くことがある＝すぐには打たない）。 */
    public static final long LATER_SETTLE_MS = 2000;
    /** 預かってからこれを過ぎたら送らずにやめる（訳を出す・書いた文は欄に残る）。 */
    public static final long LATER_MAX_MS = 30 * 60 * 1000L;

    /**
     * 後で送るの判断（画面に頼らない＝試験で押さえる）。
     * later＝預かった会話・want＝パネルに出している会話（一覧・新しい会話の形・閉じている時は null）・sayOk＝今打てる道がある・
     * canSend＝今送れる（Conv.canSend）・asking＝その会話に答え待ちの問いのカードがある・idleMs＝考え中でなくなってからの間（考え中は -1）・
     * fieldEmpty＝欄が空。
     * - 会話を替えた・閉じた・しまった・読めない＝DROP（訳を出す）。
     * - つなぎ直し・裏へ回した間（sayOk が偽）・考え中・問いの答え待ち（サーバーは 4択を idle と言う）＝KEEP（預かりを残す）。
     * - 考え中でなくなって LATER_SETTLE_MS 続いたら SEND（欄が空なら DROP）。
     */
    public static Later laterStep(String later, String want, Board bd, boolean sayOk, boolean canSend, boolean asking, long idleMs, boolean fieldEmpty,
                                  long ageMs) {
        if (later == null) return Later.NONE;
        if (want == null || !later.equals(want) || bd == null || !later.equals(bd.lid)) return Later.DROP;
        if (ageMs > LATER_MAX_MS) return Later.DROP;   // 画面を消して何時間も後に開いた時に古い文を送らない
        if ("gone".equals(bd.state) || "bad".equals(bd.state)) return Later.DROP;
        // 送るのはサーバーが「idle」と言ってから（つなぎ直した直後の state null・考え中を言う前は待つ）
        if (!sayOk || bd.gen < 0 || !"idle".equals(bd.state) || asking || !canSend || idleMs < LATER_SETTLE_MS) return Later.KEEP;
        return fieldEmpty ? Later.DROP : Later.SEND;
    }

    /**
     * 会話ごとの書きかけ（パネルを閉じても・別の会話を見ても残す）。PC ごとに分けて持つ（PC のタブで行き来しても消さない・
     * 会話の番号は PC ごと＝別の PC の書きかけは出ない）。覚えるのは PC ごとに新しく書いた方から MAX_DRAFTS 本・PC は MAX_PCS 台まで。主のスレッドだけで触る。
     */
    public static final class Drafts {
        public static final int MAX_DRAFTS = 16, MAX_PCS = 6;
        private static final Pattern NEW_KEY = Pattern.compile("new:[a-z]{1,12}");
        private final java.util.LinkedHashMap<String, java.util.LinkedHashMap<String, String>> pcs = new java.util.LinkedHashMap<>();

        public String get(String pc, String lid) {
            java.util.LinkedHashMap<String, String> m = pc == null ? null : pcs.get(pc);
            String s = m == null || lid == null ? null : m.get(lid);
            return s == null ? "" : s;
        }

        public void put(String pc, String lid, String text) {
            if (pc == null || lid == null) return;
            java.util.LinkedHashMap<String, String> m = pcs.remove(pc);   // 書いた PC を新しい方へ
            if (m == null) m = new java.util.LinkedHashMap<>();
            m.remove(lid);
            if (text != null && !text.isEmpty()) m.put(lid, text);
            while (m.size() > MAX_DRAFTS) m.remove(m.keySet().iterator().next());
            if (!m.isEmpty()) pcs.put(pc, m);
            while (pcs.size() > MAX_PCS) pcs.remove(pcs.keySet().iterator().next());
        }

        /**
         * 打った文（sent）の訳 word が「送れた」（ok・queued・wait・later・maybe）で、欄の書きかけが送った字のままなら空にする。
         * 画面が閉じている間に答えが来ても残らない（画面の onCsaid だけが消していた）。待つ間に書き足した字・別の字は消さない。消したら true。
         */
        public boolean clearSent(String pc, String lid, String sent, String word) {
            if (sent == null || sent.isEmpty() || word == null) return false;
            switch (word) {
                case "ok": case "queued": case "wait": case "later": case "maybe": break;
                default: return false;
            }
            if (!Reply.clean(get(pc, lid)).equals(sent)) return false;
            put(pc, lid, "");
            return true;
        }

        /** 書きかけのある会話の数（その PC の）。 */
        public int count(String pc) {
            java.util.LinkedHashMap<String, String> m = pc == null ? null : pcs.get(pc);
            return m == null ? 0 : m.size();
        }

        /** 控え（画面の作り直し・プロセスの終わりの後に戻す）: [PC, 番号, 字, PC, 番号, 字…]。 */
        public String[] save() {
            java.util.List<String> out = new java.util.ArrayList<>();
            for (java.util.Map.Entry<String, java.util.LinkedHashMap<String, String>> p : pcs.entrySet())
                for (java.util.Map.Entry<String, String> e : p.getValue().entrySet()) {
                    out.add(p.getKey());
                    out.add(e.getKey());
                    out.add(e.getValue());
                }
            return out.toArray(new String[0]);
        }

        /** 控えから戻す（形の外の番号は捨てる・今ある書きかけは上書きしない）。 */
        public void restore(String[] s) {
            if (s == null) return;
            for (int i = 0; i + 2 < s.length; i += 3) {
                String pc = s[i], lid = s[i + 1], t = s[i + 2];
                // 新しい会話の書きかけ（new:種類）も戻す
                if (pc == null || pc.isEmpty() || lid == null || !(LID.matcher(lid).matches() || NEW_KEY.matcher(lid).matches()) || t == null
                        || !get(pc, lid).isEmpty()) continue;
                put(pc, lid, t.length() > Reply.MAX_TEXT ? t.substring(0, Reply.MAX_TEXT) : t);
            }
        }
    }

    /** 何分前（一覧の2行目）: 今・N 分前・N 時間前・N 日前。 */
    public static String ago(long at, long now) {
        return When.ago(at, now);
    }

    /** 一覧の2行目の様子（動いています・返事あり・★・読むだけを「・」でつなぐ）。何も無ければ空（呼ぶ側が「PC・AI」を出す）。 */
    public static String rowSub(Item it) {
        return rowSub(it, true);
    }

    /** star＝false なら ★ を出さない（星の群の中の行＝群の見出しで分かる）。 */
    public static String rowSub(Item it, boolean star) {
        StringBuilder b = new StringBuilder();
        if (it.recent) b.append(Msg.t("cvs.row_recent"));
        if (it.rid >= 0) b.append(b.length() > 0 ? Msg.t("usage.sep") : "").append(Msg.t("cvs.row_reply"));
        if (star && it.starred) b.append(b.length() > 0 ? Msg.t("usage.sep") : "").append("★");
        if (it.ro) b.append(b.length() > 0 ? Msg.t("usage.sep") : "").append(Msg.t("cvs.row_ro"));
        return b.toString();
    }

    /** 前に出した訳 → パネルの下の一時の字。 */
    public static String frontNote(String word) {
        switch (word) {
            case "ok": return Msg.t("words.front_ok");
            case "busy": return Msg.t("cvs.front_busy");
            case "gone": return Msg.t("cvs.front_gone");
            case "nowin": return Msg.t("words.front_nowin");
            case "nosession": return Msg.t("words.front_nosession");
            case "split": return Msg.t("words.front_split");   // サーバー
            case "window": return Msg.t("words.front_window");
            case "stop": return Msg.t("cvs.pc_stop");
            case "cli": return Msg.t("words.front_cli");
            default: return Msg.t("words.front_fail", "w", word);
        }
    }

    /** 見ている会話の流れ（主のスレッドだけで触る）。 */
    public static final class Board {
        public String lid;
        public int gen = -1;
        public String state;
        public final List<Block> blocks = new ArrayList<>();
        private int floor = -1;   // この接続で受けた一番大きい番（選び直した後は、それより大きい番の始めだけ受ける）
        // 「もっと前を読む」。moreAsked＝頼んだ通し（返事待ち・無ければ Long.MIN_VALUE）・moreAt＝頼んだ時刻（ms）・
        // moreTop＝会話の始めまで持っている・moreErr＝最後の失敗の語（無ければ null）・moreHeld＝前の方を読んだ（持つ数を KEEP_MORE まで広げる）・
        // moreIn＝cme が来るまで溜める前の塊（番が違えば捨てる）
        public long moreAsked = Long.MIN_VALUE, moreAt;
        public boolean moreTop, moreHeld;
        public String moreErr;
        private final List<Block> moreIn = new ArrayList<>();
        /** 返事を待つ長さ（これを過ぎたら頼み直せる＝timeout の訳）。 */
        public static final long MORE_WAIT_MS = 20_000;

        private void moreClear() {
            moreAsked = Long.MIN_VALUE;
            moreTop = moreHeld = false;
            moreErr = null;
            moreIn.clear();
        }

        /** 見る会話を替える（始めの行が来るまで塊を受けない）。null＝見ない。 */
        public void watch(String lid) {
            this.lid = lid;
            floor = Math.max(floor, gen);
            gen = -1;
            state = null;
            blocks.clear();
            moreClear();
        }

        /** 新しい接続（サーバーの番は 1 から数え直す）＝番の床を外す。 */
        public void fresh() {
            floor = -1;
            gen = -1;
            moreClear();
        }

        public boolean start(String l, int g) {
            if (lid == null || !lid.equals(l) || g <= floor || g <= gen) return false;
            gen = g;
            state = null;
            blocks.clear();
            moreClear();
            return true;
        }

        /** 持つ塊の数の上限（前の方を読んだ間は KEEP_MORE）。 */
        public int cap() {
            return moreHeld ? KEEP_MORE : KEEP;
        }

        /**
         * 「もっと前を読む」で頼む通し（今の一番古い塊）。頼めない（見ていない・塊が無い・始めまで持っている・返事待ち）時は Long.MIN_VALUE。
         * 返事待ちが MORE_WAIT_MS を過ぎていたら、待つのをやめて（訳 timeout）頼み直せる。
         */
        public long moreSeq(long now) {
            moreExpire(now);
            if (lid == null || gen < 0 || blocks.isEmpty() || moreTop || moreAsked != Long.MIN_VALUE) return Long.MIN_VALUE;
            if (blocks.size() >= KEEP_MORE) {   // 持ちきれない（一番下へ戻ると KEEP まで減る）
                moreErr = "full";
                return Long.MIN_VALUE;
            }
            return blocks.get(0).seq;
        }

        /** 返事待ちが MORE_WAIT_MS を過ぎた＝待つのをやめる（訳 timeout）。やめたか。 */
        public boolean moreExpire(long now) {
            if (moreAsked == Long.MIN_VALUE || now - moreAt < MORE_WAIT_MS) return false;
            moreAsked = Long.MIN_VALUE;
            moreIn.clear();
            moreErr = "timeout";
            return true;
        }

        /** 頼んだ（送れた）。 */
        public void moreSent(long seq, long now) {
            moreAsked = seq;
            moreAt = now;
            moreErr = null;
            moreIn.clear();
        }

        /** 頼めなかった（送れない）。 */
        public void moreFail(String word) {
            moreAsked = Long.MIN_VALUE;
            moreIn.clear();
            moreErr = word;
        }

        /** 流れの頭の行の字（読み込み中・始めまで読んだ・失敗の訳・もっと前を読む）。塊が無ければ null（行を出さない）。 */
        public String moreText() {
            if (gen < 0 || blocks.isEmpty()) return null;
            if (moreBusy()) return Msg.t("conv.more_loading");
            if (moreTop) return Msg.t("conv.more_top");
            if (moreErr != null) return moreWhy(moreErr) + ("no".equals(moreErr) || "full".equals(moreErr) ? "" : Msg.t("cvs.more_tap"));
            return Msg.t("conv.more_older");
        }

        /** 返事を待っている（読み込み中）。 */
        public boolean moreBusy() {
            return moreAsked != Long.MIN_VALUE;
        }

        /** cbo の塊（今の番・返事待ちの時だけ溜める）。 */
        public boolean older(Block b) {
            if (b == null || gen < 0 || b.gen != gen || moreAsked == Long.MIN_VALUE || moreIn.size() >= MORE_ASK * 2) return false;
            moreIn.add(b);
            return true;
        }

        /**
         * cme（頼んだ分の終わり）。溜めた塊のうち、今の一番古い塊より古い物を通しの順に頭へ足す（重なりは捨てる）。
         * 足した数（返事でなければ -1）。語 top＝始めまで読んだ・more＝まだある・ほか＝失敗の訳（moreErr）。
         */
        public int moreEnd(int g, long seq, String word) {
            if (gen < 0 || g != gen || moreAsked == Long.MIN_VALUE || seq != moreAsked) return -1;
            moreAsked = Long.MIN_VALUE;
            long first = blocks.isEmpty() ? Long.MAX_VALUE : blocks.get(0).seq;
            List<Block> add = new ArrayList<>();
            for (Block b : moreIn) if (b.seq < first) add.add(b);
            moreIn.clear();
            Collections.sort(add, new Comparator<Block>() {
                public int compare(Block a, Block b) {
                    return Long.compare(a.seq, b.seq);
                }
            });
            for (int i = add.size() - 1; i > 0; i--) if (add.get(i).seq == add.get(i - 1).seq) add.remove(i);
            if (!add.isEmpty()) moreHeld = true;
            if ("top".equals(word)) moreTop = true;
            moreErr = "more".equals(word) || "top".equals(word) ? null : word;
            int room = KEEP_MORE - blocks.size();   // 持つ数の上限を越える分は、足す物の古い方を捨てる（今見ている所を動かさない）
            if (room < add.size()) {
                add = add.subList(Math.max(0, add.size() - Math.max(0, room)), add.size());
                moreTop = false;
                moreErr = "full";
            }
            blocks.addAll(0, add);
            return add.size();
        }

        /** 一番下を追い始めた: 前の方を読んで増えた塊を KEEP まで減らす（古い方から・頼みは忘れる）。減らしたか。 */
        public boolean shrink() {
            if (!moreHeld || moreBusy()) return false;
            moreHeld = false;
            moreErr = null;
            if (blocks.size() <= KEEP) return false;
            blocks.subList(0, blocks.size() - KEEP).clear();
            moreTop = false;
            return true;
        }

        public boolean add(Block b) {
            if (b == null || gen < 0 || b.gen != gen || b.seq <= lastSeq()) return false;
            if (b.isObj()) {   // 同じ oid は 1 つ（大きさが同じなら何もしない・違えば前の行を外して新しい行を一番下へ＝置き換え）
                for (int i = 0; i < blocks.size(); i++) {
                    Block o = blocks.get(i);
                    if (!o.isObj() || !b.oid.equals(o.oid)) continue;
                    if (o.osize == b.osize && o.okey == b.okey && o.okind == b.okind) return false;
                    blocks.remove(i);
                    break;
                }
            }
            blocks.add(b);
            if (blocks.size() > cap()) {
                blocks.subList(0, blocks.size() - cap()).clear();
                moreTop = false;   // 始めの塊を捨てた＝また前を読める
            }
            return true;
        }

        /**
         * その番・その通しの利用者の発言は作業中に送った発言（直前の cb／cbo の後に来る）。持っている塊（前の方を読んで溜めている塊も）に印を付ける。
         * 付いたら true（呼び手が描き直す）。
         */
        public boolean markQueued(int g, long seq) {
            if (gen < 0 || g != gen) return false;
            for (int pass = 0; pass < 2; pass++) {
                for (Block b : pass == 0 ? blocks : moreIn) {
                    if (b.seq == seq && b.kind == 'u') {
                        boolean was = b.queued;
                        b.queued = true;
                        return !was;
                    }
                }
            }
            return false;
        }

        public boolean state(int g, String w) {
            if (gen < 0 || g != gen) return false;
            state = w;
            return true;
        }

        public long lastSeq() {
            return blocks.isEmpty() ? 0 : blocks.get(blocks.size() - 1).seq;
        }
    }

    /** パネルの1行: 発言・文の塊（block）か、続いた道具の束（tools）。 */
    public static final class Row {
        public final Block block;
        public final List<Block> tools;
        public final long key;

        Row(Block block, List<Block> tools) {
            this.block = block;
            this.tools = tools;
            this.key = block != null ? block.seq : tools.get(0).seq;
        }
    }

    /** 続いた道具を1つの束に畳む。 */
    public static List<Row> rows(List<Block> blocks) {
        List<Row> out = new ArrayList<>();
        List<Block> run = null;
        for (Block b : blocks) {
            if (b.kind == 't') {
                if (run == null) run = new ArrayList<>();
                run.add(b);
                continue;
            }
            if (run != null) {
                out.add(new Row(null, run));
                run = null;
            }
            out.add(new Row(b, null));
        }
        if (run != null) out.add(new Row(null, run));
        return out;
    }

    /** 道具の1行「名前: 説明」。 */
    public static String toolLine(Block b) {
        String d = b.toolDesc();
        return d.isEmpty() ? b.toolName() : b.toolName() + ": " + d;
    }

    /** 畳んだ束の字「道具 N 件（名前・名前…）」（名前は 3 つまで）。 */
    public static String toolsLabel(List<Block> t) {
        StringBuilder s = new StringBuilder(Msg.n("cvs.tools_head", t.size()));
        for (int i = 0; i < t.size() && i < 3; i++) s.append(i == 0 ? "" : Msg.t("usage.sep")).append(t.get(i).toolName());
        if (t.size() > 3) s.append("…");
        return s.append(Msg.t("cvs.tools_tail")).toString();
    }
}
