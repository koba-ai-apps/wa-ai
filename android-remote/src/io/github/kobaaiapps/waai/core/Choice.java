package io.github.kobaaiapps.waai.core;

import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.Collections;
import java.util.List;
import java.util.regex.Pattern;

/**
 * チャットの選択肢（PC のサーバーが ~/.claude のフックの choices.json から送る・Android に頼らない）。
 * 行の本文（印の前まで）:
 *   「choices <番号> <種類> <出した時刻 ms> <会話の名前> <問い> <選択肢 1〜4>」（字は UTF-8 の base64url・空は「.」）
 *   「choices <番号> none」＝出ている問いが無い（消えた・古い）＝重ねたパネルをフェードアウト。
 * 答えの訳「answer <番号> <n> ok|gone|old|window|bad」。
 */
public final class Choice {
    /** 出してからこれを過ぎた問いはスマホでも消す（サーバーと同じ 30 分）。 */
    public static final long MAX_AGE_MS = 30 * 60 * 1000L;
    public static final int MAX_OPTIONS = 4;
    /** パネルが出て（中身が替わって）からこれだけは押せない（パッドを触っていた指がそのままボタンに当たらない）。 */
    public static final long ARM_MS = 600;

    /** パネルが出た時刻 shownAt（中身が替わった時刻）から now で押せるか。 */
    public static boolean armed(long shownAt, long now) {
        return now - shownAt >= ARM_MS;
    }
    private static final Pattern NUM = Pattern.compile("\\d{1,18}");
    private static final Pattern KIND = Pattern.compile("[a-z_]{1,16}");
    private static final Pattern B64 = Pattern.compile("[A-Za-z0-9_-]+|\\.");

    public final long id;
    public final String kind;      // wrap_up・ask（none の時は null）
    public final long at;          // 出した時刻（PC の時計の ms）
    public final String title;     // どの会話の問いか（空のこともある）
    public final String question;
    public final List<String> options;   // 空＝none

    private Choice(long id, String kind, long at, String title, String question, List<String> options) {
        this.id = id;
        this.kind = kind;
        this.at = at;
        this.title = title;
        this.question = question;
        this.options = options;
    }

    public boolean none() {
        return options.isEmpty();
    }

    /** 押せない（無い・30 分を過ぎた）。now はスマホの時計（PC と ±30 秒までずれてよい＝分の粒で見る）。 */
    public boolean stale(long now) {
        return none() || now - at > MAX_AGE_MS;
    }

    /** 「choices …」の本文（印は外した物）。形が違えば null。 */
    public static Choice parse(String body) {
        if (body == null) return null;
        String[] p = body.split(" ", -1);
        if (p.length < 3 || !p[0].equals("choices") || !NUM.matcher(p[1]).matches()) return null;
        long id = Long.parseLong(p[1]);
        if (p.length == 3 && p[2].equals("none")) return new Choice(id, null, 0, "", "", Collections.<String>emptyList());
        if (p.length < 7 || p.length > 6 + MAX_OPTIONS || !KIND.matcher(p[2]).matches() || !NUM.matcher(p[3]).matches()) return null;
        String title = text(p[4]), q = text(p[5]);
        if (title == null || q == null) return null;
        List<String> opts = new ArrayList<>();
        for (int i = 6; i < p.length; i++) {
            String o = text(p[i]);
            if (o == null || o.isEmpty()) return null;
            opts.add(o);
        }
        return new Choice(id, p[2], Long.parseLong(p[3]), title, q, Collections.unmodifiableList(opts));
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

    /** 「answer <番号> <n> <訳>」の本文 → {番号, n, 訳}（形が違えば null）。 */
    public static Object[] answer(String body) {
        String[] p = body == null ? new String[0] : body.split(" ", -1);
        if (p.length != 4 || !p[0].equals("answer") || !NUM.matcher(p[1]).matches() || !p[2].matches("\\d")) return null;
        if (!p[3].matches("[a-z]{1,12}")) return null;
        return new Object[]{Long.parseLong(p[1]), Integer.parseInt(p[2]), p[3]};
    }

    /**
     * 訳の語 → カードの言葉。（0a）: PC の担当がカードの会話を開いて確かめ、日本語入力を切って打ち、読み返して同じ時だけ送る＝
     * 打たなかった・送らなかった訳を言葉で出す（古いサーバーの語もそのまま読める）。
     */
    public static String say(String code, String label) {
        if ("ok".equals(code)) return Msg.t("cho.ok", "label", label);
        if ("gone".equals(code)) return Msg.t("cho.gone");
        if ("old".equals(code)) return Msg.t("cho.old");
        if ("window".equals(code)) return Msg.t("cho.window");
        if ("nosession".equals(code)) return Msg.t("cho.nosession");
        if ("split".equals(code)) return Msg.t("cho.split");   // アプリの 2 画面でその会話を見分けられない
        if ("nowin".equals(code)) return Msg.t("cho.nowin");
        if ("nobox".equals(code)) return Msg.t("cho.nobox");
        if ("draft".equals(code)) return Msg.t("cho.draft");
        if ("ime".equals(code)) return Msg.t("cho.ime");
        if ("diff".equals(code)) return Msg.t("cho.diff");
        if ("dirty".equals(code)) return Msg.t("cho.dirty");
        if ("nosent".equals(code)) return Msg.t("words.csay_nosent");
        // 4択で選んだが「送信／次へ」は押していない（押す前に止まった）＝サーバーは押し直しを受ける
        if ("unsent".equals(code)) return Msg.t("cho.unsent");
        if ("stop".equals(code)) return Msg.t("cho.stop");
        if ("nopick".equals(code)) return Msg.t("cho.nopick");
        if ("noq".equals(code)) return Msg.t("cho.noq");
        if ("unsafe".equals(code)) return Msg.t("cho.unsafe");
        if ("busy".equals(code)) return Msg.t("cho.busy");
        if ("slow".equals(code)) return Msg.t("cho.slow");
        return Msg.t("words.ans_fail", "w", code);
    }

    /** 見るだけの間に、このカードで音・明るく戻すをまだしていないか（done＝済ませたカード・-1＝まだ無い）。 */
    public static boolean newFor(long id, long done) {
        return id >= 0 && id != done;
    }

    /** 何分前か（「今」・「N 分前」）。 */
    public static String ago(long at, long now) {
        return When.agoMin(at, now);
    }
}
