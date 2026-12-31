package io.github.kobaaiapps.waai.core;

import java.util.List;

/**
 * 「引き継いで新しい会話」の最初の値と、最初の文の元（Android に依らない・試験は HandoffTest）。
 * PC 版の決め（pc-client/app/src/bridge/pc.rs の new_session_handoffs と handoff_model・handoff_perm・handoff_folder・bridge/conv.rs の handoff_text）と同じ。
 * <ul>
 * <li>最初の値は、元の会話の今の状態＝モデル・強さ（cm）・権限（cmp）・作業フォルダ（sm の cwd）。同じ AI へ渡す時だけ（別の AI は既定のまま＝新しい会話の画面で選ぶ）。</li>
 * <li>その AI の表（cli opts）に無いモデル・権限は使える物へ落とす（広い方へは寄せない＝権限は無ければ毎回聞く）。</li>
 * <li>最初の文は引き継ぎ書（元の題・最後の依頼・AI の最後の文の頭）をサーバーの 1 回の字数（1000 字・UTF-16）に収めて欄に入れておく（送るのは利用者）。</li>
 * </ul>
 */
public final class Handoff {
    private Handoff() {
    }

    /** 最初の値（null＝既定）。perm はいつも入る（ask・auto・plan）・folder は無ければ空。 */
    public static final class Draft {
        public final String model, effort, perm, folder;

        Draft(String model, String effort, String perm, String folder) {
            this.model = model;
            this.effort = effort;
            this.perm = perm;
            this.folder = folder;
        }
    }

    /**
     * 最初の値を決める。sameAi＝新しい会話を始める AI が元の会話と同じ（違えば全部既定）。opts＝その AI の表（無ければ null）。
     * curModel・curEffort＝元の会話の今の値（cm・無ければ null）・curPerm＝今の権限（cmp・無ければ null）・cwd＝元の会話の作業フォルダ（sm・無ければ null）。
     */
    public static Draft initial(boolean sameAi, Conv.CliOpts opts, String curModel, String curEffort, String curPerm, String cwd) {
        if (!sameAi) return new Draft(defModel(opts), defEffort(opts, defModel(opts)), "ask", "");
        String model = null, effort = null;
        Conv.OptModel hit = null;
        if (opts != null && curModel != null) {
            for (Conv.OptModel x : opts.models) {
                // サーバーの今の値（claude-opus-5-5 など）は、表の id（opus）へ寄せる（PC 版の model_pick と同じ）
                if (curModel.equals(x.id) || curModel.startsWith("claude-" + x.id)) {
                    hit = x;
                    break;
                }
            }
        }
        if (hit != null) {
            model = hit.id;
            effort = curEffort != null && hit.efforts.contains(curEffort) ? curEffort : hit.defEffort != null ? hit.defEffort
                    : hit.efforts.isEmpty() ? null : hit.efforts.get(0);
        } else {
            model = defModel(opts);   // 今の値が無い・表に無い・表がまだ無い＝既定
            effort = defEffort(opts, model);
        }
        String perm = curPerm != null && opts != null && opts.perms.contains(curPerm) && Conv.optPermOk(curPerm) ? curPerm : "ask";
        String folder = cwd == null || cwd.isEmpty() || "~".equals(cwd) ? "" : cwd;
        return new Draft(model, effort, perm, folder);
    }

    private static String defModel(Conv.CliOpts opts) {
        if (opts == null || opts.models.isEmpty()) return null;
        return opts.defModel != null && opts.model(opts.defModel) != null ? opts.defModel : opts.models.get(0).id;
    }

    private static String defEffort(Conv.CliOpts opts, String model) {
        Conv.OptModel m = opts == null ? null : opts.model(model);
        if (m == null) return null;
        return m.defEffort != null ? m.defEffort : m.efforts.isEmpty() ? null : m.efforts.get(0);
    }

    // ---- 引き継ぎ書（最初の文）

    /** 字数の上限（UTF-16・サーバーの 1 回の字数）。 */
    public static final int MAX = Reply.MAX_TEXT;

    /** 元の会話の最後の発言と AI の最後の文の頭（PC 版 handoff_text と同じ形）。note＝利用者の一言（無ければ空）。 */
    public static String text(String title, List<Conv.Block> src, String note) {
        String head = Msg.t("handoff.head", "t", cut(title == null ? "" : title, 60));
        String n = note == null ? "" : note.trim();
        if (!n.isEmpty()) head += "\n" + cut(n, 300);
        java.util.ArrayList<String> parts = new java.util.ArrayList<>();
        parts.add(head);
        String user = last(src, 'u'), asst = last(src, 'a');
        if (user != null) {
            int room = Math.min(room(parts), 300);
            if (room > 20) parts.add(Msg.t("handoff.last_user", "t", cut(user.replace('\n', ' '), Math.max(0, room - Msg.t("handoff.last_user", "t", "").length()))));
        }
        if (asst != null) {
            int room = room(parts);
            if (room > 20) parts.add(Msg.t("handoff.last_ai", "t", cut(asst.replace('\n', ' '), Math.max(0, room - Msg.t("handoff.last_ai", "t", "").length()))));
        }
        String s = join(parts);
        return s.length() > MAX ? cut(s, MAX - 1) : s;   // 念のため（切り損ねてもサーバーの字数を越えない）
    }

    private static String join(List<String> parts) {
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < parts.size(); i++) {
            if (i > 0) b.append('\n');
            b.append(parts.get(i));
        }
        return b.toString();
    }

    private static int room(List<String> parts) {
        return Math.max(0, MAX - (join(parts).length() + 1));
    }

    private static String last(List<Conv.Block> src, char kind) {
        if (src == null) return null;
        for (int i = src.size() - 1; i >= 0; i--) {
            Conv.Block b = src.get(i);
            if (b != null && b.kind == kind && b.text != null) return b.text.trim();
        }
        return null;
    }

    /** UTF-16 の n 字に収める（越えたら「…」を付けて切る＝PC 版の cut と同じ）。 */
    static String cut(String s, int n) {
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < s.length(); ) {
            int cp = s.codePointAt(i);
            int len = Character.charCount(cp);
            if (out.length() + len > n) {
                out.append('…');
                break;
            }
            out.appendCodePoint(cp);
            i += len;
        }
        return out.toString();
    }
}
