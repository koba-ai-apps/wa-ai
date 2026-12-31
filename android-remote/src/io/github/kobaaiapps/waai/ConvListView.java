package io.github.kobaaiapps.waai;

import java.util.HashMap;
import java.util.Map;

import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.Order;
import android.content.Context;
import android.graphics.Outline;
import android.graphics.Typeface;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.LayerDrawable;
import android.graphics.drawable.StateListDrawable;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.view.ViewOutlineProvider;
import android.widget.LinearLayout;
import android.widget.TextView;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.ConvSections;
import io.github.kobaaiapps.waai.core.ConvTabs;
import io.github.kobaaiapps.waai.core.GroupCard;
import io.github.kobaaiapps.waai.core.KeepAlive;
import io.github.kobaaiapps.waai.core.SkinTable;
import io.github.kobaaiapps.waai.core.StateMark;

/**
 * 会話の一覧の部品（枠なしの 1 行・区分の見出し・行の間の細い区切り線）。
 * 1 行の並び（左から）: 状態の印 → AI のロゴ → 会話の名前 → PC の短い名前（2 台以上混ざる時だけ）→ ★・ピン留め・自動で再起動 → 未読の数 → 時刻（幅を固定・右そろえ）。
 * 選んだ時と押した時だけ地の色・行の間に左 16dp インセットの細い区切り線。色はスキン（Style.Pal）から。
 */
final class ConvListView {
    private ConvListView() {
    }

    /** 行の最低の高さ（dp・44dp 以上を保つ）。fontScale が大きくても切れないよう固定の高さにせず minHeight で持つ。 */
    static final int ROW_MIN_DP = 48;
    /** 区切り線の左インセット（dp）。 */
    static final int INSET_DP = 16;

    private static int dp(Context c, float v) {
        return Math.round(v * c.getResources().getDisplayMetrics().density);
    }

    /**
     * 群の見出し・押すと畳む／開く。畳みの印は名前の<b>左</b>（見出しと同じ大きさ・fg の色の ▾＝開・▸＝閉）・件数は「要対応（2）」
     * （PC 版にそろえる）・畳めない群（要対応）は押しても畳まず印も出さない（名前の頭がそろうよう、見えない印の幅だけ空ける）。
     * 字の色は以前のまま（名前は fg・太字）＝強め（朱）の字にしない。
     * 押せる高さ（44dp 以上）・字は下寄せ（続く行に結びつけて見せる）。hint は作業フォルダの道（読み上げだけ）。
     */
    static View header(Context c, Style.Pal p, Typeface font, String name, int count, boolean foldable, boolean collapsed, String hint, View.OnClickListener click) {
        return header(c, p, font, name, count, foldable, collapsed, hint, click, null);
    }

    /**
     * プロジェクト別のプロジェクトの見出しには右端に「⋯」（名前を変更・上へ・下へ・削除のメニュー・more が null なら出さない）。
     * 押せる大きさは 44dp 角・見出しの畳む押しとは別（⋯ を押しても畳まない）。
     */
    static View header(Context c, Style.Pal p, Typeface font, String name, int count, boolean foldable, boolean collapsed, String hint, View.OnClickListener click,
                       View.OnClickListener more) {
        return header(c, p, font, name, count, foldable, collapsed, hint, click, more, null, false);
    }

    /**
     * プロジェクトの見出しには「⋯」の左に「開く」（open が null なら出さない）。押すとそのプロジェクトの
     * 一番新しく動いた会話を開く（見出しは畳まない・畳んだ見出しからも押せる）。「⋯」とは別の 44dp 角の押せる所。openOn が偽（出す会話が 0 本）なら灰色で押せない。
     */
    static View header(Context c, Style.Pal p, Typeface font, String name, int count, boolean foldable, boolean collapsed, String hint, View.OnClickListener click,
                       View.OnClickListener more, View.OnClickListener open, boolean openOn) {
        return header(c, p, font, name, count, foldable, collapsed, hint, click, more, open, openOn, false);
    }

    /**
     * 群 1 枚のカード（{@link #card}）の見出しの帯。地の面（bgPanel）＋下に細い線・
     * 高さ 36dp・左に accent の縦線・字は題より 1 段小さい太字・件数は accentSoft の丸いバッジ・畳んだ群は字を少し落とし、中に作業中の会話があれば小さな点
     * （workingDot）。帯全体で畳む／開く・「⋯」と「開く」は別の押せる所（帯いっぱいの高さ・幅 44dp）。レトロはタイトルバー風（グラデーション・白い字）。
     * 決めは core/GroupCard（試験あり）。
     */
    static View header(Context c, Style.Pal p, Typeface font, String name, int count, boolean foldable, boolean collapsed, String hint, View.OnClickListener click,
                       View.OnClickListener more, View.OnClickListener open, boolean openOn, boolean workingDot) {
        return header(c, p, font, name, count, foldable, collapsed, hint, click, more, open, openOn, workingDot, null);
    }

    /**
     * 右の端の左側に並べ替えの印「≡」（sort が null なら出さない）。押して持ち上げて動かす（ProjSortDrag）＝
     * 見出し全体の長押しではない（スクロール・開閉と取り違えない）。押せる大きさは 44dp 角。
     */
    static View header(Context c, Style.Pal p, Typeface font, String name, int count, boolean foldable, boolean collapsed, String hint, View.OnClickListener click,
                       View.OnClickListener more, View.OnClickListener open, boolean openOn, boolean workingDot, View.OnTouchListener sort) {
        final SkinTable.Roles ro = p.roles;
        final float d = c.getResources().getDisplayMetrics().density;
        BandRow r = new BandRow(c);
        r.setGravity(Gravity.CENTER_VERTICAL);
        r.setMinimumHeight(dp(c, GroupCard.BAND_DP));
        int text = collapsed ? GroupCard.bandTextFolded(ro) : GroupCard.bandText(ro);
        if (!ro.bevel) {   // 左の accent の縦線（レトロはタイトルバーなので付けない）
            View stripe = new View(c);
            stripe.setBackgroundColor(ro.accent);
            r.addView(stripe, new LinearLayout.LayoutParams(dp(c, GroupCard.STRIPE_DP), -1));
        }
        r.setPadding(0, 0, dp(c, 4), 0);
        TextView ch = new TextView(c);
        ch.setText(collapsed ? "▸" : "▾");
        ch.setTextSize(Style.T_SMALL);
        ch.setTextColor(ro.bevel ? text : GroupCard.mutedText(ro));
        ch.setTypeface(Style.bold(c));
        ch.setPadding(dp(c, 10), 0, dp(c, 6), 0);
        if (!foldable) {
            ch.setVisibility(View.INVISIBLE);
            ch.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        }
        r.addView(ch, new LinearLayout.LayoutParams(-2, -2));
        TextView t = new TextView(c);
        t.setText(name);
        t.setTextSize(Style.T_SMALL);
        t.setTextColor(text);
        t.setTypeface(Style.bold(c));
        t.setMaxLines(1);
        t.setEllipsize(TextUtils.TruncateAt.END);
        r.addView(t, new LinearLayout.LayoutParams(-2, -2));
        r.name = t;
        TextView badge = new TextView(c);   // 件数の丸いバッジ
        badge.setText(String.valueOf(count));
        badge.setTextSize(Style.T_SMALL - 2);
        badge.setTextColor(GroupCard.badgeText(ro));
        badge.setTypeface(Style.bold(c));
        badge.setGravity(Gravity.CENTER);
        badge.setMinWidth(dp(c, 20));
        badge.setMinimumWidth(dp(c, 20));
        badge.setPadding(dp(c, 6), dp(c, 1), dp(c, 6), dp(c, 1));
        GradientDrawable bd = new GradientDrawable();
        bd.setColor(GroupCard.badgeBg(ro));
        bd.setCornerRadius(dp(c, 10));
        badge.setBackground(bd);
        LinearLayout.LayoutParams bl = new LinearLayout.LayoutParams(-2, -2);
        bl.leftMargin = dp(c, 8);
        r.addView(badge, bl);
        r.badge = badge;
        if (workingDot) {   // 畳んでいても動いている会話があると分かる小さな点
            View dot = new View(c);
            GradientDrawable od = new GradientDrawable();
            od.setShape(GradientDrawable.OVAL);
            od.setColor(ro.accent);
            dot.setBackground(od);
            LinearLayout.LayoutParams dl = new LinearLayout.LayoutParams(dp(c, 8), dp(c, 8));
            dl.leftMargin = dp(c, 6);
            dot.setContentDescription(Msg.t("lst.dot_desc"));
            r.addView(dot, dl);
            r.dot = dot;
        }
        View fill = new View(c);   // 名前と右のボタンの間を空ける（見出しの帯は全体が畳む押せる所）
        r.addView(fill, new LinearLayout.LayoutParams(0, 1, 1));
        Map<String, View> end = new HashMap<>();   // 右の端の並びは core/Order.HEADER（≡ → 開く → ⋯・PC 版と同じ）
        if (open != null) {
            TextView o = new TextView(c);
            o.setText(ConvTabs.OPEN());
            o.setTextSize(Style.T_SMALL);
            o.setTextColor(ro.bevel ? text : openOn ? p.accentText : p.faint);
            o.setTypeface(Style.bold(c));
            o.setGravity(Gravity.CENTER);
            o.setMinWidth(dp(c, GroupCard.TAP_DP));
            o.setMinimumWidth(dp(c, GroupCard.TAP_DP));
            o.setPadding(dp(c, 8), 0, dp(c, 8), 0);
            o.setMaxLines(1);
            o.setAlpha(openOn ? 1f : 0.6f);
            // 灰色の時も押しは受ける（受けないと見出しの畳むへ通って畳んでしまう）＝押すと「開ける会話がありません」の訳だけ出る
            o.setClickable(true);
            o.setContentDescription(openOn ? Msg.t("lst.open_chat", "name", name) : Msg.t("lst.open_none", "name", name, "why", ConvTabs.OPEN_NONE()));
            StateListDrawable ob = new StateListDrawable();
            if (openOn) ob.addState(new int[]{android.R.attr.state_pressed}, new ColorDrawable(GroupCard.pressedFill(p.roles, p.pressed)));
            ob.addState(new int[]{}, new ColorDrawable(0x00000000));
            o.setBackground(ob);
            o.setOnClickListener(open);
            end.put("open", o);
            r.open = o;
            r.openWord = o.getText().toString();
        }
        if (sort != null) {
            TextView s = new TextView(c);
            s.setText("≡");
            s.setTextSize(Style.T_BODY + 2);
            s.setTextColor(ro.bevel ? text : GroupCard.mutedText(ro));
            s.setTypeface(Style.bold(c));
            s.setGravity(Gravity.CENTER);
            s.setMinWidth(dp(c, GroupCard.TAP_DP));
            s.setMinimumWidth(dp(c, GroupCard.TAP_DP));
            s.setClickable(true);
            s.setContentDescription(Msg.t("proj.sort_desc", "name", name));
            s.setOnTouchListener(sort);
            end.put("sort", s);
        }
        if (more != null) {
            TextView m = new TextView(c);
            m.setText("⋯");
            m.setTextSize(Style.T_BODY + 2);
            m.setTextColor(ro.bevel ? text : GroupCard.mutedText(ro));
            m.setTypeface(Style.bold(c));
            m.setGravity(Gravity.CENTER);
            m.setMinWidth(dp(c, GroupCard.TAP_DP));
            m.setMinimumWidth(dp(c, GroupCard.TAP_DP));
            m.setClickable(true);
            m.setContentDescription(Msg.t("lst.menu_desc", "name", name));
            StateListDrawable mb = new StateListDrawable();
            mb.addState(new int[]{android.R.attr.state_pressed}, new ColorDrawable(GroupCard.pressedFill(p.roles, p.pressed)));
            mb.addState(new int[]{}, new ColorDrawable(0x00000000));
            m.setBackground(mb);
            m.setOnClickListener(more);
            end.put("more", m);
        }
        for (View v : Order.arrange(Order.HEADER, end, null)) r.addView(v, new LinearLayout.LayoutParams(-2, -1));   // 帯いっぱいの高さ
        String base = Msg.n("lst.count_desc", count, "name", name) + (hint == null ? "" : Msg.t("usage.sep") + hint);
        r.setBackground(bandBackground(c, ro, d, GroupCard.pressedFill(ro, p.pressed), foldable, collapsed));
        if (foldable) {
            r.setClickable(true);
            r.setOnClickListener(click);
            r.setContentDescription(base + Msg.t("usage.sep") + Msg.t(collapsed ? "lst.collapsed" : "lst.expanded"));
        } else {
            r.setContentDescription(base);
        }
        return r;
    }

    /** 帯の地。ふつうは bgPanel（和紙は半透明）＋下に borderSub の 1px 線（畳んだ群は線なし）・レトロはタイトルバー。押している間は pressed。 */
    private static android.graphics.drawable.Drawable bandBackground(Context c, SkinTable.Roles ro, float d, int pressed, boolean foldable, boolean collapsed) {
        android.graphics.drawable.Drawable normal;
        if (ro.bevel) {
            normal = NewConvSkin.titleBar(ro, d, false);
        } else {
            ColorDrawable line = new ColorDrawable(GroupCard.bandLine(ro));
            ColorDrawable face = new ColorDrawable(GroupCard.bandFill(ro));
            if (collapsed) {
                normal = face;
            } else {
                LayerDrawable ld = new LayerDrawable(new android.graphics.drawable.Drawable[]{line, face});
                ld.setLayerInset(1, 0, 0, 0, Math.max(1, Math.round(d)));
                normal = ld;
            }
        }
        if (!foldable) return normal;
        StateListDrawable s = new StateListDrawable();
        s.addState(new int[]{android.R.attr.state_pressed}, new ColorDrawable(pressed));
        s.addState(new int[]{}, normal);
        return s;
    }

    private static int withAlpha(int rgb, int alpha) {
        return (rgb & 0x00FFFFFF) | (alpha << 24);
    }

    /**
     * 群 1 つ分のカード（縦の入れ物）。見出しの帯と中の会話の行をこの中へ入れる。地から切り離す＝面の色（bgCard・和紙は半透明）・角丸（和紙 6・フラット 11・
     * レトロは角なしの立体の縁）・和紙は薄い外枠・カードの間は 8dp。角は中身も切る（帯の上の角が丸く出る）。
     */
    static LinearLayout card(Context c, Style.Pal p) {
        final SkinTable.Roles ro = p.roles;
        final float d = c.getResources().getDisplayMetrics().density;
        LinearLayout card = new LinearLayout(c);
        card.setOrientation(LinearLayout.VERTICAL);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.leftMargin = dp(c, GroupCard.SIDE_DP);
        lp.rightMargin = dp(c, GroupCard.SIDE_DP);
        lp.topMargin = dp(c, GroupCard.gapDp(ro) / 2f);
        lp.bottomMargin = dp(c, GroupCard.gapDp(ro) / 2f);
        card.setLayoutParams(lp);
        if (ro.bevel) {
            card.setBackground(NewConvSkin.raisedBox(ro, d, ro.bgBase, ro.borderSub));   // 小さなウィンドウ（立体の縁）
            card.setPadding(dp(c, 2), dp(c, 2), dp(c, 2), dp(c, 2));
        } else {
            final float rad = GroupCard.radiusDp(ro) * d;
            GradientDrawable bg = new GradientDrawable();
            bg.setColor(GroupCard.cardFill(ro));
            bg.setCornerRadius(rad);
            card.setBackground(bg);
            if (GroupCard.outline(ro)) {
                GradientDrawable line = new GradientDrawable();
                line.setColor(0x00000000);
                line.setCornerRadius(rad);
                line.setStroke(Math.max(1, Math.round(d)), GroupCard.outlineColor(ro));
                card.setForeground(line);
            }
            card.setClipToOutline(true);
            card.setOutlineProvider(new ViewOutlineProvider() {
                @Override
                public void getOutline(View v, Outline o) {
                    o.setRoundRect(0, 0, v.getWidth(), v.getHeight(), rad);
                }
            });
        }
        return card;
    }

    /** 行の間の区切り線（左 16dp インセット・1dp・line の色）。 */
    static View divider(Context c, Style.Pal p) {
        View v = new View(c);
        v.setBackgroundColor(GroupCard.rowDivider(p.roles, p.line));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, Math.max(1, dp(c, 1)));
        lp.leftMargin = dp(c, GroupCard.dividerInsetDp(p.roles, INSET_DP));
        lp.rightMargin = dp(c, GroupCard.dividerInsetDp(p.roles, INSET_DP));   // カードの外枠と重ならないよう右も空ける
        v.setLayoutParams(lp);
        return v;
    }

    /** 未読の印（-1＝点・1 以上＝数の丸薬）。色は強め（accent）の塗り＝押している間の地の上でも見える。 */
    static View unreadMark(Context c, Style.Pal p, int unread) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(p.accent);
        if (unread < 0) {
            g.setShape(GradientDrawable.OVAL);
            View v = new View(c);
            v.setBackground(g);
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(dp(c, 9), dp(c, 9));
            lp.leftMargin = dp(c, 6);
            v.setLayoutParams(lp);
            return v;
        }
        g.setCornerRadius(dp(c, 12));
        TextView t = new TextView(c);
        t.setText(unread > 99 ? "99+" : String.valueOf(unread));
        t.setTextSize(Style.T_SMALL - 1);
        t.setTextColor(p.onAccent);
        t.setTypeface(Style.bold(c));
        t.setGravity(Gravity.CENTER);
        t.setMinWidth(dp(c, 22));
        t.setMinHeight(dp(c, 20));
        t.setPadding(dp(c, 6), 0, dp(c, 6), 0);
        t.setBackground(g);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-2, -2);
        lp.leftMargin = dp(c, 6);
        t.setLayoutParams(lp);
        return t;
    }

    /** 状態の点の色（要対応＝強め・作業中＝緑・済み＝薄い字の色。プロジェクトのタブで使用）。 */
    static int dotColor(Style.Pal p, int section) {
        return section == ConvSections.ASK ? p.accent : section == ConvSections.WORK ? p.good : p.faint;
    }

    /** 時刻の欄の固定幅（全行で時刻の幅と題の右端がそろうように、今の書体・大きさ・言葉で出うる一番長い時刻を測る）。 */
    private static int timeWidth(Context c, TextView time) {
        android.text.TextPaint paint = time.getPaint();
        String[] samples = {
            Msg.t("ago.now"),
            Msg.n("ago.min", 59),
            Msg.n("ago.hour", 48),
            Msg.n("ago.day", 999),
        };
        float max = 0f;
        for (String s : samples) max = Math.max(max, paint.measureText(s));
        int want = Math.max(dp(c, 52), (int) Math.ceil(max) + time.getPaddingLeft() + time.getPaddingRight() + dp(c, 2));
        // 字が大きく幅が狭い時に時刻が会話の名前を押し出さないよう、画面の 3 割まで（超える分は「…」）
        return Math.min(want, c.getResources().getDisplayMetrics().widthPixels * 3 / 10);
    }

    /**
     * 会話の一覧の 1 行（必ず 1 行・高さ 48dp 以上）。
     * 左から（core/Order.MARKS）: 状態の印（押せる所 40×44dp・見た目の幅は増やさない）→ AI のロゴ → 会話の名前（余った幅を全部使い、入らなければ …）→
     * ★・ピン留め・自動で再起動（ある時だけ）→ 未読の数 → PC の短い名前（一覧に 2 台以上の PC の会話が混ざる時だけ・薄い小さな字）→ 時刻（幅を固定・右そろえ）。
     * 様子・返事あり・閲覧のみ・PC の名前・返事待ちの問いの頭は行から外し、読み上げ（detail）と長押しのパネルへ。
     */
    static View row(Context c, Style.Pal p, Typeface font, Conv.Item it, int section, StateMark mark, boolean cur, String ago, String detail,
                    String pcShort, View badge, int unread, boolean showStar, boolean pinned,
                    View.OnClickListener click, View.OnLongClickListener longClick, View.OnClickListener stateTap) {
        LinearLayout r = new LinearLayout(c);
        r.setOrientation(LinearLayout.HORIZONTAL);
        r.setMinimumHeight(dp(c, ROW_MIN_DP));
        r.setGravity(Gravity.CENTER_VERTICAL);
        // 左の余白は StateIcon（幅 40dp・中に 18dp の印＋右 6dp の空き＝左 16dp の位置）が持つ＝押せる幅 40dp 以上・見た目の幅は増やさない
        r.setPadding(dp(c, p.roles.bevel ? 4 : 0), dp(c, 2), dp(c, p.roles.bevel ? 14 : INSET_DP), dp(c, 2));
        if (p.roles.bevel) {
            float d = c.getResources().getDisplayMetrics().density;
            int stripe = Conv.srcColor(it.sourceGroup(), p.dark, p.dark ? Style.SRC_CLAUDE_DARK : Style.SRC_CLAUDE_LIGHT, p.muted, p.bg, p.panel);
            r.setBackground(NewConvSkin.retroListCard(p.roles, d, cur, stripe));
            LinearLayout.LayoutParams rlp = new LinearLayout.LayoutParams(-1, -2);
            rlp.leftMargin = dp(c, 10);
            rlp.rightMargin = dp(c, 10);
            rlp.topMargin = dp(c, 3);
            rlp.bottomMargin = dp(c, 3);
            r.setLayoutParams(rlp);
        } else {
            StateListDrawable bg = new StateListDrawable();
            bg.addState(new int[]{android.R.attr.state_pressed}, new ColorDrawable(GroupCard.pressedFill(p.roles, p.pressed)));
            bg.addState(new int[]{}, new ColorDrawable(cur ? p.pad : 0x00000000));
            r.setBackground(bg);
        }
        r.setClickable(true);
        r.setOnClickListener(click);
        if (longClick != null) r.setOnLongClickListener(longClick);

        String title = it.title.isEmpty() ? Msg.t("conv.untitled") : it.displayTitle();
        String sep = Msg.t("usage.sep");
        StringBuilder desc = new StringBuilder(title);
        if (it.hasAlias()) desc.append(sep).append(io.github.kobaaiapps.waai.core.Alias.real(it.realTitle()));
        if (detail != null && !detail.isEmpty()) desc.append(sep).append(detail);
        else desc.append(sep).append(StateMark.explain(mark, it));
        desc.append(sep).append(ago);
        if (unread != 0) desc.append(sep).append(unread < 0 ? Msg.t("list.unread_some") : Msg.t("list.unread_n", "n", String.valueOf(unread)));
        if (it.starred) desc.append(sep).append(Msg.t("list.starred"));
        if (pinned) desc.append(sep).append(Msg.t("list.pinned"));
        if (KeepAlive.on(it)) desc.append(sep).append(KeepAlive.MARK_DESC());
        r.setContentDescription(desc.toString());

        Map<String, View> m = new HashMap<>();   // 左からの並びは core/Order.MARKS
        // 状態の印（左端・押せる所 40×44dp・長押しは行と同じメニュー）
        View stateView = StateIcon.rowView(c, p, mark, StateMark.explain(mark, it), stateTap, longClick);
        stateView.setLayoutParams(new LinearLayout.LayoutParams(dp(c, StateIcon.ROW_TAP_W_DP), dp(c, StateIcon.ROW_TAP_H_DP)));
        m.put("state", stateView);

        // AI のロゴ（知らない AI は短い字のカード）
        if (badge != null) m.put("logo", badge);

        // 会話の名前（余った幅を全部使い、入らなければ …）
        TextView name = new TextView(c);
        name.setText(title);
        name.setTextSize(Style.T_BODY);
        name.setTextColor(p.fg);
        name.setTypeface(section == ConvSections.DONE && unread == 0 ? (font != null ? font : Typeface.DEFAULT) : Style.bold(c));
        name.setMaxLines(1);
        name.setEllipsize(TextUtils.TruncateAt.END);
        name.setLayoutParams(new LinearLayout.LayoutParams(0, -2, 1));
        m.put("name", name);

        // PC の短い名前（一覧に 2 台以上の PC の会話が混ざる時だけ・薄い小さな字）
        if (pcShort != null && !pcShort.isEmpty()) {
            TextView pc = new TextView(c);
            pc.setText(pcShort);
            pc.setTextSize(Style.T_SMALL - 2);
            pc.setTextColor(GroupCard.mutedText(p.roles));
            if (font != null) pc.setTypeface(font);
            pc.setMaxLines(1);
            pc.setEllipsize(TextUtils.TruncateAt.END);
            pc.setMaxWidth(dp(c, 64));
            pc.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
            LinearLayout.LayoutParams pcl = new LinearLayout.LayoutParams(-2, -2);
            pcl.leftMargin = dp(c, 6);
            pc.setLayoutParams(pcl);
            m.put("pc", pc);
        }

        // ★・ピン留め・自動で再起動の小さな印（ある時だけ）
        if (showStar && it.starred) {
            TextView st = new TextView(c);
            st.setText("★");
            st.setTextSize(Style.T_SMALL - 1);
            st.setTextColor(p.accentText);
            st.setMaxLines(1);
            st.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
            LinearLayout.LayoutParams sl = new LinearLayout.LayoutParams(-2, -2);
            sl.leftMargin = dp(c, 4);
            st.setLayoutParams(sl);
            m.put("star", st);
        }
        if (pinned) {
            TextView pin = new TextView(c);
            pin.setText("📌");
            pin.setTextSize(Style.T_SMALL - 1);
            pin.setMaxLines(1);
            pin.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
            LinearLayout.LayoutParams pl = new LinearLayout.LayoutParams(-2, -2);
            pl.leftMargin = dp(c, 4);
            pin.setLayoutParams(pl);
            m.put("pin", pin);
        }
        if (KeepAlive.on(it)) {
            TextView ka = new TextView(c);
            ka.setText(KeepAlive.MARK);
            ka.setTextSize(Style.T_SMALL);
            ka.setTextColor(p.accentText);
            ka.setMaxLines(1);
            ka.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
            LinearLayout.LayoutParams kl = new LinearLayout.LayoutParams(-2, -2);
            kl.leftMargin = dp(c, 4);
            ka.setLayoutParams(kl);
            m.put("restart", ka);
        }

        // 未読の数
        if (unread != 0) m.put("unread", unreadMark(c, p, unread));

        // 時刻（幅を固定・右そろえ）
        TextView time = new TextView(c);
        time.setText(ago);
        time.setTextSize(Style.T_SMALL);
        time.setTextColor(GroupCard.mutedText(p.roles));
        if (font != null) time.setTypeface(font);
        time.setSingleLine(true);
        time.setMaxLines(1);
        time.setEllipsize(TextUtils.TruncateAt.END);
        time.setGravity(Gravity.END);
        int tw = timeWidth(c, time);
        time.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        LinearLayout.LayoutParams tl = new LinearLayout.LayoutParams(tw, -2);
        tl.leftMargin = dp(c, 6);
        time.setLayoutParams(tl);
        m.put("time", time);
        for (View v : Order.arrange(Order.MARKS, m, null)) r.addView(v, v.getLayoutParams() != null ? v.getLayoutParams() : new LinearLayout.LayoutParams(-2, -2));
        return r;
    }

    // ---- 一覧の最後の「アーカイブ」の群の部品

    /**
     * 元のプロジェクトごとの小見出し（名前（件数）・右に「まとめて戻す」）。見出しの押しは無い（畳むのは「アーカイブ」の見出し）。
     * 「まとめて戻す」は 44dp 角の押せる所（restore が null なら出さない）。
     */
    static View subHeader(Context c, Style.Pal p, Typeface font, String name, int count, String actionLabel, View.OnClickListener restore) {
        LinearLayout r = new LinearLayout(c);
        r.setOrientation(LinearLayout.HORIZONTAL);
        r.setGravity(Gravity.CENTER_VERTICAL);
        r.setMinimumHeight(dp(c, 40));
        r.setPadding(dp(c, INSET_DP + 16), dp(c, 4), dp(c, INSET_DP), 0);
        TextView t = new TextView(c);
        t.setText(Msg.t("list.heading", "name", name, "n", String.valueOf(count)));
        t.setTextSize(Style.T_SMALL);
        t.setTextColor(GroupCard.mutedText(p.roles));
        if (font != null) t.setTypeface(font);
        t.setMaxLines(1);
        t.setEllipsize(TextUtils.TruncateAt.END);
        r.addView(t, new LinearLayout.LayoutParams(0, -2, 1));
        if (restore != null) {
            TextView a = new TextView(c);
            a.setText(actionLabel);
            a.setTextSize(Style.T_SMALL);
            a.setTextColor(p.accentText);
            a.setTypeface(Style.bold(c));
            a.setGravity(Gravity.CENTER);
            a.setMinHeight(dp(c, 44));
            a.setMinimumHeight(dp(c, 44));
            a.setMinWidth(dp(c, 44));
            a.setMinimumWidth(dp(c, 44));
            a.setPadding(dp(c, 8), 0, dp(c, 8), 0);
            a.setMaxLines(1);
            a.setClickable(true);
            a.setContentDescription(Msg.n("lst.restore_desc", count, "name", name, "action", actionLabel));
            StateListDrawable ab = new StateListDrawable();
            ab.addState(new int[]{android.R.attr.state_pressed}, new ColorDrawable(GroupCard.pressedFill(p.roles, p.pressed)));
            ab.addState(new int[]{}, new ColorDrawable(0x00000000));
            a.setBackground(ab);
            a.setOnClickListener(restore);
            LinearLayout.LayoutParams al = new LinearLayout.LayoutParams(-2, -2);
            al.rightMargin = -dp(c, 8);
            r.addView(a, al);
        }
        r.setContentDescription(Msg.n("lst.count_desc", count, "name", name));
        return r;
    }

    /**
     * アーカイブの群の 1 行（必ず 1 行・AI のロゴ → 題 → 右に時刻）。openable が偽（一覧に出ていない会話＝サーバーの名前で出した行）は灰色で、押しても開かない
     * （click は訳を出すだけ・長押しは「アーカイブから戻す」）。補足（sub）は行に出さず読み上げへ。点・未読・ピンは出さない。
     */
    static View archRow(Context c, Style.Pal p, Typeface font, String title, String ago, String sub, View badge, boolean openable, View.OnClickListener click,
                        View.OnLongClickListener longClick) {
        LinearLayout r = new LinearLayout(c);
        r.setOrientation(LinearLayout.HORIZONTAL);
        r.setMinimumHeight(dp(c, ROW_MIN_DP));
        r.setGravity(Gravity.CENTER_VERTICAL);
        r.setPadding(dp(c, p.roles.bevel ? 18 : INSET_DP + 16), dp(c, 6), dp(c, p.roles.bevel ? 14 : INSET_DP), dp(c, 6));
        if (p.roles.bevel) {
            float d = c.getResources().getDisplayMetrics().density;
            r.setBackground(NewConvSkin.retroListCard(p.roles, d, false, p.muted));
            LinearLayout.LayoutParams rlp = new LinearLayout.LayoutParams(-1, -2);
            rlp.leftMargin = dp(c, 10);
            rlp.rightMargin = dp(c, 10);
            rlp.topMargin = dp(c, 3);
            rlp.bottomMargin = dp(c, 3);
            r.setLayoutParams(rlp);
        } else {
            StateListDrawable bg = new StateListDrawable();
            bg.addState(new int[]{android.R.attr.state_pressed}, new ColorDrawable(GroupCard.pressedFill(p.roles, p.pressed)));
            bg.addState(new int[]{}, new ColorDrawable(0x00000000));
            r.setBackground(bg);
        }
        r.setClickable(true);
        r.setOnClickListener(click);
        if (longClick != null) r.setOnLongClickListener(longClick);
        String sep = Msg.t("usage.sep");
        r.setContentDescription(Msg.t("arch.group") + sep + title + sep + ago + (openable ? "" : sep + Msg.t("lst.cant_open"))
                + (sub == null || sub.isEmpty() ? "" : sep + sub)
                + (badge == null || badge.getContentDescription() == null ? "" : sep + badge.getContentDescription()));
        if (badge != null) r.addView(badge);
        TextView name = new TextView(c);
        name.setText(title);
        name.setTextSize(Style.T_BODY);
        name.setTextColor(openable ? p.fg : p.faint);
        if (font != null) name.setTypeface(font);
        name.setMaxLines(1);
        name.setEllipsize(TextUtils.TruncateAt.END);
        r.addView(name, new LinearLayout.LayoutParams(0, -2, 1));
        TextView time = new TextView(c);
        time.setText(ago);
        time.setTextSize(Style.T_SMALL);
        time.setTextColor(GroupCard.mutedText(p.roles));
        if (font != null) time.setTypeface(font);
        time.setSingleLine(true);
        time.setMaxLines(1);
        time.setEllipsize(TextUtils.TruncateAt.END);
        time.setGravity(Gravity.END);
        int tw = timeWidth(c, time);
        time.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        LinearLayout.LayoutParams tl = new LinearLayout.LayoutParams(tw, -2);
        tl.leftMargin = dp(c, 6);
        r.addView(time, tl);
        return r;
    }
}
