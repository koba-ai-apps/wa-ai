package io.github.kobaaiapps.waai;

import java.util.HashMap;
import java.util.Map;

import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.Order;
import android.app.Dialog;
import android.content.Context;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.GradientDrawable;
import android.text.InputFilter;
import android.view.Gravity;
import android.view.View;
import android.view.Window;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import io.github.kobaaiapps.waai.core.Arch;
import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Proj;

/**
 * プロジェクトの小さな板（会話の長押し・見出しの「⋯」・名前を聞く欄）。
 * 見た目は ListOpts（分け方のパネル）と同じ部品（色はスキンの役＝字は背景に 4.5:1・レトロウィンドウは立体の枠）。言葉は一般の用語（プロジェクト・移動・名前を変更・削除・未分類）。
 * サーバーへ送る・訳を出すのは画面（Host）。種類（Claude・Codex・Antigravity・ACP・裏・CLI・Orca）ごとの分岐は無い＝一覧に出るカードならどれでも入れられる
 * （古いサーバーのカードだけ、灰色＋訳）。
 */
final class ProjMenu {
    private ProjMenu() {
    }

    interface Host extends ListOpts.Look {
        /** 今のプロジェクトと割り当て。 */
        Proj.Snap snap();

        void touched();

        /** この会話はピン留め中か。 */
        boolean pinned(String lid);

        /** ピン留めを入れる／外す（projpin なら命令を送る・無ければ端末の覚えを変えて一覧を描き直す）。送れなければ訳・送れたら null。 */
        String togglePin(String lid);

        /** 会話をプロジェクトへ入れる・移す（pid が null＝未分類へ戻す）。送れなければ訳・送れたら null。 */
        String move(String lid, String pid);

        /** 新しいプロジェクト（lid があれば作ってそのまま入れる）。送れなければ訳・送れたら null。 */
        String create(String name, String lid);

        String rename(String id, String name);

        /** verb は up・down・del。 */
        String byId(String verb, String id);

        /** 短い訳を出す。 */
        void note(String s);

        /** サーバーが会話のアーカイブ（caps に arch）を言うか（言わない古いサーバーではアーカイブの項目を出さない）。 */
        boolean canArch();

        /** サーバーが会話の呼び名（caps に alias）を言うか（言わない古いサーバーには「名前を変更…」を出さない）。 */
        boolean canAlias();

        /** 呼び名を付ける・消す（alias が null か空＝消す）。送れなければ訳・送れたら null（訳は少し後に aliasd で出る）。 */
        String aliasSet(String lid, String alias);

        /** この会話に「自動で再起動」の入り切りを出すか（サーバーが keepalive を言い、カードの印がある）。 */
        boolean canKeep(Conv.Item it);

        /** 「自動で再起動」を入れる／外す。送れなければ訳・送れたら null（訳は少し後に kad で出る）。 */
        String keepToggle(String lid, boolean on);

        /** 会話をアーカイブする。送れなければ訳・送れたら null。 */
        String archive(String lid);

        /** アーカイブから戻す（元のプロジェクトがあればそこへ）。 */
        String unarchive(String lid);

        /** 元のプロジェクト名でまとめて戻す（null＝元のプロジェクトが無い会話を未分類へ）。 */
        String unarchiveProject(String name);

        /** プロジェクトを削除して会話をアーカイブする（ver＝件数を確かめた時のプロジェクトの版）。 */
        String deleteAll(String id, long ver);
    }

    /** 名前を聞く欄の答え（送れなければ訳・送れたら null）。 */
    interface NameDone {
        String done(String name);
    }

    static String WHY_OLD() {
        return Proj.OLD_SERVER();
    }

    private static Dialog make(Host h, LinearLayout box) {
        Context c = h.ctx();
        final Dialog d = new Dialog(c);
        d.requestWindowFeature(Window.FEATURE_NO_TITLE);
        Window w = d.getWindow();
        if (w != null) {
            w.setBackgroundDrawable(new ColorDrawable(0x00000000));
            w.setLayout(WindowManager.LayoutParams.MATCH_PARENT, WindowManager.LayoutParams.WRAP_CONTENT);
            w.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        }
        ScrollView sv = new MoreScroll(c, h.pal().panel, h.pal().muted);
        sv.setBackground(ListOpts.card(h, h.pal().panel, h.pal().line));
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(h.dp(6), h.dp(6), h.dp(6), h.dp(10));
        sv.addView(box, new android.widget.FrameLayout.LayoutParams(-1, -2));
        android.widget.FrameLayout wrap = new android.widget.FrameLayout(c);
        wrap.setPadding(h.dp(16), h.dp(16), h.dp(16), h.dp(16));
        wrap.addView(sv, new android.widget.FrameLayout.LayoutParams(-1, -2));
        d.setContentView(wrap);
        d.setCanceledOnTouchOutside(true);
        Style.keepBold(d);
        return d;
    }

    private static void closeButton(Host h, Dialog d, LinearLayout box) {
        box.addView(closeView(h, d));
    }

    private static View closeView(final Host h, final Dialog d) {
        TextView close = new TextView(h.ctx());
        close.setText(Msg.t("set.close"));
        close.setTextSize(Style.T_BODY);
        close.setTextColor(h.pal().fg);
        close.setTypeface(Style.bold(h.ctx()));
        close.setGravity(Gravity.CENTER);
        close.setMinHeight(h.dp(48));
        close.setBackground(ListOpts.tonal(h, h.pal().pad));
        close.setContentDescription(Msg.t("lst.panel_close"));
        close.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                d.dismiss();
            }
        });
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.topMargin = h.dp(12);
        lp.leftMargin = h.dp(10);
        lp.rightMargin = h.dp(10);
        close.setLayoutParams(lp);
        return close;
    }

    // ---- 会話の長押し →「プロジェクトへ移動」

    /**
     * 会話の長押しのパネル。上＝会話の名前・「プロジェクトへ移動」（サーバーが proj を言わない・このカードが移せない時は灰色で訳）→ 押すと
     * プロジェクトの一覧（今入っている所に印）・「新しいプロジェクト」・「未分類に戻す」。
     * ok＝この会話を移せるか（呼ぶ側が「サーバーの caps に proj」かつ「カードの can に proj」で決める）。
     */
    static Dialog rowMenu(final Host h, final Conv.Item it, final boolean ok) {
        return rowMenu(h, it, ok, false);
    }

    /** archOk＝この会話をアーカイブできる（サーバーの caps に arch かつカードの can に arch）。サーバーが arch を言わない（{@link Host#canArch}）時は「アーカイブ」を出さない。 */
    static Dialog rowMenu(final Host h, final Conv.Item it, final boolean ok, final boolean archOk) {
        return rowMenu(h, it, ok, archOk, null);
    }

    /** detail＝行から外した補足（状態の説明・返事あり・閲覧のみ・PC の名前・AI の名前など）。 */
    static Dialog rowMenu(final Host h, final Conv.Item it, final boolean ok, final boolean archOk, final String detail) {
        final LinearLayout box = new LinearLayout(h.ctx());
        final Dialog d = make(h, box);
        fillRow(h, d, box, it, ok, archOk, detail, false);
        d.show();
        return d;
    }

    private static void fillRow(final Host h, final Dialog d, final LinearLayout box, final Conv.Item it, final boolean ok, final boolean archOk, final String detail, boolean list) {
        box.removeAllViews();
        String title = it.title.isEmpty() ? Msg.t("conv.untitled") : it.displayTitle();
        box.addView(ListOpts.heading(h, title));
        if (!list && it.hasAlias()) box.addView(ListOpts.heading(h, io.github.kobaaiapps.waai.core.Alias.real(it.realTitle())));   // 呼び名の会話は本当の名前も（Wa-Ai の表示だけを替えている）
        if (!list && detail != null && !detail.isEmpty()) {
            TextView sub = new TextView(h.ctx());
            sub.setText(detail);
            sub.setTextSize(Style.T_SMALL);
            sub.setTextColor(h.pal().muted);
            if (h.font() != null) sub.setTypeface(h.font());
            sub.setPadding(h.dp(12), h.dp(2), h.dp(12), h.dp(6));
            box.addView(sub, new LinearLayout.LayoutParams(-1, -2));
        }
        if (!list) {
            // ピン留め（オフラインでも一覧にいつも出す）。サーバーが古くても使える（端末だけの覚え）
            final boolean pin = h.pinned(it.lid);
            Map<String, View> m = new HashMap<>();   // 並びと区切り線は core/Order.ROW
            m.put("pin", ListOpts.line(h, "📌", pin ? Msg.t("proj.unpin") : Msg.t("proj.pin"), pin, pin ? null : Msg.t("lst.pin_note"), false, new View.OnClickListener() {
                public void onClick(View v) {
                    h.touched();
                    d.dismiss();
                    String why = h.togglePin(it.lid);
                    h.note(why != null ? why : Msg.t(pin ? "lst.unpinned" : "lst.pinned_done"));
                }
            }, pin ? Msg.t("proj.unpin") : Msg.t("proj.pin")));
            m.put("move", ListOpts.line(h, "▸", Msg.t("proj.move_to"), false, ok ? null : WHY_OLD(), !ok, new View.OnClickListener() {
                public void onClick(View v) {
                    fillRow(h, d, box, it, ok, archOk, detail, true);
                }
            }, Msg.t("proj.move_to") + (ok ? "" : Msg.t("lst.period") + WHY_OLD())));
            if (h.canAlias()) {   // 呼び名（Wa-Ai の表示だけ・空なら本当の名前に戻す）
                m.put("rename", ListOpts.line(h, "✎", io.github.kobaaiapps.waai.core.Alias.RENAME(), false, Msg.t("alias.note"), false, new View.OnClickListener() {
                    public void onClick(View v) {
                        h.touched();
                        d.dismiss();
                        aliasDialog(h, it);
                    }
                }, io.github.kobaaiapps.waai.core.Alias.RENAME()));
            }
            if (h.canKeep(it)) {   // 裏の会話の「自動で再起動」（入っていれば印付き・古いサーバーと対象外の会話は出さない）
                final boolean kon = io.github.kobaaiapps.waai.core.KeepAlive.on(it);
                m.put("keep", ListOpts.line(h, "↻", io.github.kobaaiapps.waai.core.KeepAlive.MENU(), kon, io.github.kobaaiapps.waai.core.KeepAlive.NOTE(), false, new View.OnClickListener() {
                    public void onClick(View v) {
                        h.touched();
                        d.dismiss();
                        said(h, h.keepToggle(it.lid, !kon));
                    }
                }, io.github.kobaaiapps.waai.core.KeepAlive.menuLabel(kon)));
            }
            if (h.canArch()) {   // 一覧から外す（アーカイブを表示で出す・「アーカイブから戻す」で戻せる）
                m.put("archive", ListOpts.line(h, "▣", Arch.DO(), false, archOk ? Msg.t("lst.arch_note") : Arch.WHY_CAN(), !archOk, new View.OnClickListener() {
                    public void onClick(View v) {
                        h.touched();
                        d.dismiss();
                        said(h, h.archive(it.lid));
                    }
                }, Arch.DO() + (archOk ? "" : Msg.t("lst.period") + Arch.WHY_CAN())));
            }
            m.put("close", closeView(h, d));
            View cut = new View(h.ctx());   // 区切り線の目印（入れる所ごとに線を作る）
            for (View v : Order.arrange(Order.ROW, m, cut)) {
                if (v != cut) {
                    box.addView(v, v.getLayoutParams() != null ? v.getLayoutParams() : new LinearLayout.LayoutParams(-1, -2));
                    continue;
                }
                View line = new View(h.ctx());
                line.setBackgroundColor(h.pal().line);
                LinearLayout.LayoutParams ll = new LinearLayout.LayoutParams(-1, Math.max(1, h.dp(1)));
                ll.setMargins(h.dp(12), h.dp(4), h.dp(12), h.dp(4));
                box.addView(line, ll);
            }
            return;
        }
        Proj.Snap sn = h.snap();
        String cur = sn.projectOf(it.lid);
        box.addView(ListOpts.heading(h, Msg.t("proj.move_to")));
        for (final Proj.Project pj : sn.moveTargets()) {
            final boolean here = pj.id.equals(cur);
            box.addView(ListOpts.line(h, here ? "●" : "○", pj.name, here, null, false, new View.OnClickListener() {
                public void onClick(View v) {
                    h.touched();
                    d.dismiss();
                    if (!here) said(h, h.move(it.lid, pj.id));
                }
            }, Msg.t(here ? "lst.proj_here" : "lst.proj_go", "name", pj.name)));
        }
        box.addView(ListOpts.line(h, "＋", Msg.t("proj.dlg_new"), false, null, false, new View.OnClickListener() {
            public void onClick(View v) {
                h.touched();
                d.dismiss();
                nameDialog(h, Msg.t("proj.dlg_new"), "", Msg.t("lst.create_move"), new NameDone() {
                    public String done(String name) {
                        return h.create(name, it.lid);
                    }
                });
            }
        }, Msg.t("lst.new_proj_move_desc")));
        final boolean none = cur == null;
        box.addView(ListOpts.line(h, none ? "●" : "○", Msg.t("proj.to_unsorted"), none, null, false, new View.OnClickListener() {
            public void onClick(View v) {
                h.touched();
                d.dismiss();
                if (!none) said(h, h.move(it.lid, null));
            }
        }, Msg.t("proj.to_unsorted") + (none ? Msg.t("lst.is_unsorted") : "")));
        closeButton(h, d, box);
    }

    private static void said(Host h, String why) {
        if (why != null) h.note(why);
    }

    // ---- 見出しの「⋯」

    /** プロジェクトの見出しの「⋯」のパネル（名前を変更・上へ・下へ・削除＝控えめに 2 回押し）。 */
    static Dialog headerMenu(final Host h, final String id) {
        final LinearLayout box = new LinearLayout(h.ctx());
        final Dialog d = make(h, box);
        fillHeader(h, d, box, id, false);
        d.show();
        return d;
    }

    private static void fillHeader(final Host h, final Dialog d, final LinearLayout box, final String id, final boolean armed) {
        box.removeAllViews();
        Proj.Snap sn = h.snap();
        final Proj.Project pj = sn.project(id);
        if (pj == null) {   // 開いている間に消えた（別の端末が消した）
            d.dismiss();
            h.note(Proj.wordText("gone"));
            return;
        }
        final boolean isPin = Proj.isPin(pj.id);
        box.addView(ListOpts.heading(h, Proj.displayName(pj)));
        if (!isPin) {
            java.util.List<Proj.Project> movable = sn.moveTargets();
            int idx = movable.indexOf(pj);
            box.addView(ListOpts.line(h, "✎", Msg.t("lst.rename"), false, null, false, new View.OnClickListener() {
                public void onClick(View v) {
                    h.touched();
                    d.dismiss();
                    nameDialog(h, Msg.t("lst.rename"), pj.name, Msg.t("objv.save"), new NameDone() {
                        public String done(String name) {
                            return h.rename(pj.id, name);
                        }
                    });
                }
            }, Msg.t("lst.rename_desc")));
            boolean first = idx <= 0, last = idx < 0 || idx >= movable.size() - 1;
            box.addView(ListOpts.line(h, "↑", Msg.t("proj.up"), false, null, first, new View.OnClickListener() {
                public void onClick(View v) {
                    h.touched();
                    d.dismiss();
                    said(h, h.byId("up", pj.id));
                }
            }, first ? Msg.t("lst.up_first") : Msg.t("proj.up")));
            box.addView(ListOpts.line(h, "↓", Msg.t("proj.down"), false, null, last, new View.OnClickListener() {
                public void onClick(View v) {
                    h.touched();
                    d.dismiss();
                    said(h, h.byId("down", pj.id));
                }
            }, last ? Msg.t("lst.down_last") : Msg.t("proj.down")));
            // 削除は控えめ（色を付けず・小さい字）・2 回押し（1 回目は「もう一度押すと削除」に替わる）
            // サーバーが arch を言う時は「プロジェクトだけ削除」（今の削除＝中の会話は未分類へ）と「プロジェクトを削除して会話をアーカイブ」（会話が 1 本以上ある時だけ）
            final boolean arch = h.canArch();
            final String delLabel = arch ? Arch.DEL_ONLY() : Msg.t("tool.v_delete");
            box.addView(ListOpts.line(h, "×", armed ? Msg.t("lst.del_armed") : delLabel, armed, armed ? null : Arch.DEL_ONLY_NOTE(), false,
                    new View.OnClickListener() {
                        public void onClick(View v) {
                            h.touched();
                            if (!armed) {
                                fillHeader(h, d, box, id, true);
                                return;
                            }
                            d.dismiss();
                            said(h, h.byId("del", pj.id));
                        }
                    }, armed ? Msg.t("lst.del_armed_desc") : Msg.t("lst.press_twice", "label", delLabel)));
            if (arch && sn.countOf(pj.id) > 0) {
                box.addView(ListOpts.line(h, "▣", Arch.DEL_ALL(), false, Msg.t("lst.del_all_note"), false, new View.OnClickListener() {
                    public void onClick(View v) {
                        h.touched();
                        d.dismiss();
                        delAllDialog(h, pj.id, false);
                    }
                }, Arch.DEL_ALL()));
            }
        }
        closeButton(h, d, box);
    }

    // ---- 「プロジェクトを削除して会話をアーカイブ」の確かめ（件数つき）

    /**
     * 件数つきの確かめ。件数は隠れている会話も含めたそのプロジェクトの全部（今の写しから数える）・送る版は数えた時の版（変わっていればサーバーが stale で断り、
     * 画面がここを stale=true で出し直す＝件数を数え直して聞き直す）。会話が 0 本・プロジェクトが無い時は出さない（訳だけ）。
     */
    static Dialog delAllDialog(final Host h, final String id, boolean stale) {
        Proj.Snap sn = h.snap();
        final Proj.Project pj = sn.project(id);
        if (pj == null) {
            h.note(Proj.wordText("gone"));
            return null;
        }
        final int n = sn.countOf(id);
        if (n <= 0) {
            h.note(stale ? Arch.wordText("stale", "delall") : Msg.t("lst.proj_empty"));
            return null;
        }
        final long ver = sn.ver;
        final LinearLayout box = new LinearLayout(h.ctx());
        final Dialog d = make(h, box);
        box.addView(ListOpts.heading(h, Arch.DEL_ALL()));
        if (stale) {
            TextView w = new TextView(h.ctx());
            w.setText(Arch.STALE_REASK());
            w.setTextSize(Style.T_SMALL);
            w.setTextColor(h.pal().hotText);
            w.setPadding(h.dp(14), h.dp(2), h.dp(14), h.dp(4));
            box.addView(w, new LinearLayout.LayoutParams(-1, -2));
        }
        TextView msg = new TextView(h.ctx());
        msg.setText(Arch.delAllMessage(pj.name, n));
        msg.setTextSize(Style.T_BODY);
        msg.setTextColor(h.pal().fg);
        if (h.font() != null) msg.setTypeface(h.font());
        msg.setPadding(h.dp(14), h.dp(4), h.dp(14), h.dp(8));
        msg.setContentDescription(Arch.delAllMessage(pj.name, n));
        box.addView(msg, new LinearLayout.LayoutParams(-1, -2));
        LinearLayout row = new LinearLayout(h.ctx());
        row.setOrientation(LinearLayout.HORIZONTAL);
        TextView cancel = button(h, Msg.t("common.cancel"), false);
        cancel.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                d.dismiss();
            }
        });
        TextView okB = button(h, Arch.DEL_ALL_OK(), true);
        okB.setContentDescription(Msg.n("lst.del_all_desc", n, "label", Arch.DEL_ALL()));
        okB.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                h.touched();
                d.dismiss();
                said(h, h.deleteAll(id, ver));
            }
        });
        LinearLayout.LayoutParams bl = new LinearLayout.LayoutParams(0, -2, 1);
        bl.leftMargin = h.dp(10);
        bl.rightMargin = h.dp(4);
        row.addView(cancel, bl);
        LinearLayout.LayoutParams br = new LinearLayout.LayoutParams(0, -2, 1);
        br.leftMargin = h.dp(4);
        br.rightMargin = h.dp(10);
        row.addView(okB, br);
        LinearLayout.LayoutParams rp = new LinearLayout.LayoutParams(-1, -2);
        rp.topMargin = h.dp(8);
        box.addView(row, rp);
        d.show();
        cancel.setFocusableInTouchMode(true);   // 取り返しがつかないので、外付けのキーボードの Enter で実行されないようキャンセルを選んで開く
        cancel.requestFocus();
        return d;
    }

    // ---- アーカイブの群の行の長押し →「アーカイブから戻す」

    /** アーカイブの群の会話（一覧に出ていない会話も）の長押しのパネル。proj＝元のプロジェクト名（無ければ null＝未分類へ戻る）。 */
    static Dialog archRowMenu(final Host h, final String lid, String title, String proj) {
        final LinearLayout box = new LinearLayout(h.ctx());
        final Dialog d = make(h, box);
        box.addView(ListOpts.heading(h, title));
        box.addView(ListOpts.line(h, "↩", Arch.UNDO(), false, proj == null ? Msg.t("lst.restore_unsorted") : Msg.t("lst.restore_to", "name", proj), false, new View.OnClickListener() {
            public void onClick(View v) {
                h.touched();
                d.dismiss();
                said(h, h.unarchive(lid));
            }
        }, Arch.UNDO()));
        closeButton(h, d, box);
        d.show();
        return d;
    }

    // ---- 名前を聞く欄

    /** 名前を聞くパネル。ok の字（作る・保存）を押すと done に掃除した名前を渡す（字の誤りはその場に出し、パネルは閉じない・送れない訳は短い言葉に出して閉じる）。 */
    /** 会話の呼び名の入力（Wa-Ai の表示だけ・空で保存すると本当の名前に戻す）。会話の頭の ⋯ からも使う。 */
    static Dialog aliasDialog(final Host h, final Conv.Item it) {
        return nameDialog(h, io.github.kobaaiapps.waai.core.Alias.RENAME(), it.hasAlias() ? it.alias : "", Msg.t("objv.save"), new NameDone() {
            public String done(String name) {
                return h.aliasSet(it.lid, name.isEmpty() ? null : name);
            }
        }, true);
    }

    static Dialog nameDialog(final Host h, String title, String initial, String okLabel, final NameDone done) {
        return nameDialog(h, title, initial, okLabel, done, false);
    }

    /** alias＝会話の呼び名（{@link io.github.kobaaiapps.waai.core.Alias#MAX} 字まで・空も保存できる＝消す）。 */
    static Dialog nameDialog(final Host h, String title, String initial, String okLabel, final NameDone done, final boolean alias) {
        final Context c = h.ctx();
        final LinearLayout box = new LinearLayout(c);
        final Dialog d = make(h, box);
        box.addView(ListOpts.heading(h, title));
        final EditText e = new EditText(c);
        e.setSingleLine(true);
        e.setTextSize(Style.T_BODY);
        if (h.font() != null) e.setTypeface(h.font());
        e.setTextColor(h.pal().fg);
        e.setHint(alias ? io.github.kobaaiapps.waai.core.Alias.HINT() : Msg.t("lst.name_hint", "n", String.valueOf(Proj.NAME_MAX)));
        e.setHintTextColor(h.pal().muted);
        e.setFilters(new InputFilter[]{new InputFilter.LengthFilter((alias ? io.github.kobaaiapps.waai.core.Alias.MAX : Proj.NAME_MAX) * 4)});   // 字の数の確かめは Proj（コードポイント）。ここは打ち込みすぎの歯止めだけ
        e.setImeOptions(EditorInfo.IME_ACTION_DONE | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        if (h.pal().roles.bevel) {   // レトロは凹みの入力欄
            e.setBackground(NewConvSkin.sunkenBox(h.pal().roles, h.ctx().getResources().getDisplayMetrics().density, h.pal().roles.bgInput, h.pal().roles.borderStrong));
        } else {
            GradientDrawable ib = new GradientDrawable();
            ib.setColor(h.pal().bg);
            ib.setCornerRadius(h.dp(h.pal().roles.legacy ? 10 : h.pal().roles.radiusDp - 2));
            ib.setStroke(h.dp(1), h.pal().controlLine);
            e.setBackground(ib);
        }
        e.setPadding(h.dp(12), 0, h.dp(12), 0);
        e.setText(initial);
        e.setSelection(e.getText().length());
        LinearLayout.LayoutParams ep = new LinearLayout.LayoutParams(-1, h.dp(48));
        ep.leftMargin = h.dp(10);
        ep.rightMargin = h.dp(10);
        ep.topMargin = h.dp(4);
        box.addView(e, ep);
        final TextView err = new TextView(c);
        err.setTextSize(Style.T_SMALL);
        err.setTextColor(h.pal().hotText);
        err.setPadding(h.dp(14), h.dp(4), h.dp(14), 0);
        err.setVisibility(View.GONE);
        box.addView(err, new LinearLayout.LayoutParams(-1, -2));
        final Runnable go = new Runnable() {
            public void run() {
                String name = Proj.cleanName(e.getText().toString());
                String bad = alias ? io.github.kobaaiapps.waai.core.Alias.nameError(name) : Proj.nameError(name);
                if (bad != null) {
                    err.setText(bad);
                    err.setVisibility(View.VISIBLE);
                    return;
                }
                h.touched();
                d.dismiss();
                said(h, done.done(name));
            }
        };
        LinearLayout row = new LinearLayout(c);
        row.setOrientation(LinearLayout.HORIZONTAL);
        TextView cancel = button(h, Msg.t("common.cancel"), false);
        cancel.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                d.dismiss();
            }
        });
        TextView okB = button(h, okLabel, true);
        okB.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                go.run();
            }
        });
        LinearLayout.LayoutParams bl = new LinearLayout.LayoutParams(0, h.dp(48), 1);
        bl.leftMargin = h.dp(10);
        bl.rightMargin = h.dp(4);
        row.addView(cancel, bl);
        LinearLayout.LayoutParams br = new LinearLayout.LayoutParams(0, h.dp(48), 1);
        br.leftMargin = h.dp(4);
        br.rightMargin = h.dp(10);
        row.addView(okB, br);
        LinearLayout.LayoutParams rp = new LinearLayout.LayoutParams(-1, -2);
        rp.topMargin = h.dp(12);
        box.addView(row, rp);
        e.setOnEditorActionListener(new TextView.OnEditorActionListener() {
            public boolean onEditorAction(TextView v, int actionId, android.view.KeyEvent ev) {
                if (actionId == EditorInfo.IME_ACTION_DONE) {
                    go.run();
                    return true;
                }
                return false;
            }
        });
        d.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE | WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE);
        d.show();
        e.requestFocus();
        return d;
    }

    private static TextView button(Host h, String label, boolean primary) {
        TextView b = new TextView(h.ctx());
        b.setText(label);
        b.setTextSize(Style.T_BODY);
        b.setGravity(Gravity.CENTER);
        b.setTypeface(Style.bold(h.ctx()));
        b.setMinHeight(h.dp(48));
        b.setClickable(true);
        Style.Pal p = h.pal();
        if (primary) {
            b.setTextColor(p.onAccent);
            b.setBackground(ListOpts.tonal(h, p.accent));
        } else {
            b.setTextColor(p.fg);
            b.setBackground(ListOpts.tonal(h, p.pad));
        }
        return b;
    }
}
