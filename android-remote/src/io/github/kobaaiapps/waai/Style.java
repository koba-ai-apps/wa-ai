package io.github.kobaaiapps.waai;

import android.content.Context;
import android.graphics.Typeface;

import java.io.IOException;

import io.github.kobaaiapps.waai.core.Face;
import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.SkinTable;
import io.github.kobaaiapps.waai.core.TextScale;
import io.github.kobaaiapps.style.Tokens;

/**
 * 色と大きさ（ここだけで決める）。拠点で手が汚れていても押せる＝押し場所は大きく（最低 TOUCH）・指1本が基本。
 * 明るい画面は和紙（別の自作アプリ と同じ #f3efe7）、暗い画面は明かりのアプリと同じ。
 * 1.2: 角を丸く・薄い影で浮かせ・押すと少し沈む（すっきりした今風の形）。
 * 字と色は android-common の役（io.github.kobaaiapps.style.Tokens）から。
 * 組（いまの形・UD すっきり・UD くっきり）を ⚙「画面」の「字と色の組」で選べる（既定はおすすめ＝UD すっきり）。init は onCreate の頭で。
 */
final class Style {
    private Style() {}

    static final class Pal {
        final int bg, panel, line, controlLine, fg, muted, faint, accent, onAccent, good, hot, pad, warn, pressed, accentText, hotText, goodText;
        /** 暗い画面か（以前は p == Style.DARK で比べていた）・地に和紙の画像を敷くか（今の見た目の明るい画面だけ）。 */
        final boolean dark, washi;
        /** 箱・ボタンの角（dp・平らなスキン）。和紙は本流のまま 20（Style.RADIUS）・フラット暖色は roles.radiusDp（12）。 */
        final int radius;
        /** スキンの役割の全部（新しい会話の画面・一覧の部品が同じ表から読む）。 */
        final SkinTable.Roles roles;

        Pal(SkinTable.Roles r) {
            Tokens.Colors c = r.colors;
            roles = r;
            dark = r.dark;
            washi = r.washi;
            radius = r.legacy ? Style.RADIUS : r.radiusDp;
            bg = c.bg;
            panel = c.card;
            line = c.line;
            controlLine = c.controlLine;
            fg = c.fg;
            muted = c.muted;
            faint = r.faint;
            accent = c.accent;
            accentText = c.accentText;
            onAccent = c.onAccent;
            good = c.good;
            hot = c.bad;
            hotText = c.badText;   // 地の上の赤い字（hot は帯の塗り・丸の色）
            goodText = c.goodText;   // 地の上の緑の字（差分の＋）
            pad = c.pad;
            warn = c.warn;
            pressed = c.pressed;
        }
    }

    /** Claude のカードの朱（全部のスキンで固定＝テーマの強めの字の色・スキンで変えない。クラシック原色で青くなるのを止める）。 */
    static int SRC_CLAUDE_LIGHT = Tokens.theme(Tokens.DEFAULT).light.accentText, SRC_CLAUDE_DARK = Tokens.theme(Tokens.DEFAULT).dark.accentText;

    static Pal LIGHT = new Pal(SkinTable.roles(SkinTable.DEFAULT, false, Tokens.theme(Tokens.DEFAULT)));
    static Pal DARK = new Pal(SkinTable.roles(SkinTable.DEFAULT, true, Tokens.theme(Tokens.DEFAULT)));

    // 字（sp・組で決まる）
    static int T_STATUS = 20;
    static int T_BUTTON = 22;
    static int T_KEY = 19;
    static int T_BODY = 17;
    static int T_SMALL = 14;
    static int T_HEADING = 19;
    static int T_RESULT = 22;   // カードの結果の大きな字
    static final float LEADING_MIN = 1.15f;   // PC 版の段 B（本文 1.6・補足 1.45 倍）に合わせた和文の行間の下限（Android の倍率は書体の行の高さに対して）
    static float LEADING = LEADING_MIN;  // 説明の字の行間（倍）
    static boolean BOLD_BUTTONS;
    /** 組の字の大きさ（倍率を掛ける前・コードやターミナルの字の元になる）と、5 種類の倍率（%）。 */
    static int B_BODY = 17, B_SMALL = 14;
    static int PCT_CODE = TextScale.DEFAULT;
    /** 縁取りの太さ（em・0＝足さない）と、太さの選びが SemiBold の側か。 */
    static float STROKE_EM;
    private static boolean semiNow;

    static final Tokens.Theme[] THEMES = Tokens.THEMES;

    /** 組の名前（今の言葉で）。表に無い組（android-common に足された物）は組の持つ名前のまま。 */
    private static String themeText(Tokens.Theme t, String part, String fallback) {
        String k = "theme." + t.id + "." + part;
        String v = Msg.t(k);
        return v.equals(k) ? fallback : v;
    }

    static String[] themeNames() {
        String[] a = new String[THEMES.length];
        for (int i = 0; i < THEMES.length; i++) a[i] = themeText(THEMES[i], "name", THEMES[i].name);
        return a;
    }

    /** ⚙「テーマ」の説明（組ごとの 1 行＋再読み込みの一言）。 */
    static String themeNote() {
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < THEMES.length; i++) {
            b.append(i > 0 ? "\n" : "").append(themeText(THEMES[i], "name", THEMES[i].name)).append(Msg.isEn() ? ": " : "＝").append(themeText(THEMES[i], "note", THEMES[i].note));
        }
        return b + "\n" + Msg.t("disp.theme_reload");
    }

    private static Typeface regular, bold;
    /** 標準の書体（組の書体＝BIZ UDPGothic か端末の書体＝null）。書体の選びが無い時の regular・bold。 */
    private static Typeface stdRegular, stdBold;
    private static int loaded = -1;
    /** 選んだ書体（core/Face）。読めた物の鍵・本文の書体・太字。 */
    private static String faceKey = "?";
    private static Typeface faceRegular, faceBold;
    /** 選んだ書体を読めなかった（標準で出している）か。⚙ が一言添える。 */
    private static boolean faceFailed;

    /**
     * 今のスキン（アプリ全体・ui の skin）。既定は和紙（以前の「レトロウィンドウへ移す」は外した）。
     * 手で選んだ後はその選びを保つ。旧キー newPreset.skin がある時も引き継ぐ。
     */
    static final String PREF_SKIN_MIGRATED = "skinMigrated185";

    static int skin(Context c) {
        android.content.SharedPreferences ui = c.getSharedPreferences("ui", Context.MODE_PRIVATE);
        int cur = ui.getInt(SkinTable.PREF, -1);
        int skin = SkinTable.resolve(cur, ui.getInt(SkinTable.LEGACY_PREF, -1));
        if (!ui.getBoolean(PREF_SKIN_MIGRATED, false)) {
            // 既定は和紙。以前の「未選択・今の見た目→レトロウィンドウへ一度だけ移す」は外した（保存済みの選びは変えない・未選択は既定の和紙のまま）
            ui.edit().putInt(SkinTable.PREF, skin).putBoolean(PREF_SKIN_MIGRATED, true).apply();
        } else if (cur < 0 && ui.contains(SkinTable.LEGACY_PREF)) {
            ui.edit().putInt(SkinTable.PREF, skin).apply();   // 引き継ぎは1回で済む
        } else if (cur >= 0 && cur != skin) {
            ui.edit().putInt(SkinTable.PREF, skin).apply();   // 選べなくなったクラシック暖色（1）は和紙へ書き直す（1回で済む）
        }
        return skin;
    }

    /** 今の組の番号（ui の theme・既定はおすすめ）。 */
    static int theme(Context c) {
        int i = c.getSharedPreferences("ui", Context.MODE_PRIVATE).getInt("theme", Tokens.DEFAULT);
        return i >= 0 && i < THEMES.length ? i : Tokens.DEFAULT;
    }

    /** 組を当てる（色・字の大きさ・書体）。onCreate の頭で（作り直しの時も）。 */
    static void init(Context c) {
        int i = theme(c);
        Tokens.Theme t = THEMES[i];
        int skin = skin(c);
        SRC_CLAUDE_LIGHT = t.light.accentText;
        SRC_CLAUDE_DARK = t.dark.accentText;
        LIGHT = new Pal(SkinTable.roles(skin, false, t));   // 一覧・会話・⚙・新しい会話が同じスキンの表から
        DARK = new Pal(SkinTable.roles(skin, true, t));
        // 字の大きさは組の値に、⚙ の 5 つのスライド（80〜150%）の倍率を掛ける（組の値そのものは変えない）
        android.content.SharedPreferences sp = c.getSharedPreferences("ui", Context.MODE_PRIVATE);
        int pBody = sp.getInt(TextScale.KEYS[TextScale.BODY], TextScale.DEFAULT), pHead = sp.getInt(TextScale.KEYS[TextScale.HEAD], TextScale.DEFAULT),
                pSmall = sp.getInt(TextScale.KEYS[TextScale.SMALL], TextScale.DEFAULT), pButton = sp.getInt(TextScale.KEYS[TextScale.BUTTON], TextScale.DEFAULT);
        PCT_CODE = TextScale.clamp(sp.getInt(TextScale.KEYS[TextScale.CODE], TextScale.DEFAULT));
        B_BODY = t.type.name;
        B_SMALL = t.type.sum;
        T_HEADING = TextScale.scaleSp(t.type.head, pHead);
        T_BODY = TextScale.scaleSp(t.type.name, pBody);
        T_SMALL = TextScale.scaleSp(t.type.sum, pSmall);
        T_BUTTON = TextScale.scaleSp(t.type.button, pButton);
        T_KEY = TextScale.scaleSp(t.type.key, pButton);
        T_RESULT = TextScale.scaleSp(t.type.result, pHead);
        T_STATUS = TextScale.scaleSp(t.type.status, pHead);
        LEADING = Math.max(LEADING_MIN, t.type.leading);   // 和文の行間の下限（どの組でも詰めない）
        BOLD_BUTTONS = t.type.boldButtons;
        // 書体はテーマで決めない（テーマは配色・字の大きさ・行間・ボタンの太さだけ）。標準の書体はいつも BIZ UDPGothic
        if (loaded != 1) {
            loaded = 1;
            stdRegular = stdBold = null;
            try {   // BIZ UDPGothic（OFL・常用の字に絞った TTF・res/font）
                stdRegular = c.getResources().getFont(R.font.bizudp_regular);
                stdBold = c.getResources().getFont(R.font.bizudp_bold);
            } catch (RuntimeException e) {   // 読めなければ端末の書体
                stdRegular = stdBold = null;
            }
            faceKey = "?";
        }
        migrateFaceFromTheme(c, i);
        // 書体・太さ・大きさはスキンごと。初めては今の値を全部のスキンの始まりにする（上げただけでは何も変わらない）
        applyValues(sp, io.github.kobaaiapps.waai.core.SkinFonts.start(sp.getAll()));
        applyFace(c);
    }

    /**
     * 書体とテーマの重なりを無くした版への引き継ぎ（1回だけ）: 前は「標準（端末書体）」のテーマが端末の書体を決めていた。
     * そのテーマを選んでいて書体が標準のままの人は、書体を「端末の書体」へ移して見た目を変えない。
     */
    private static void migrateFaceFromTheme(Context c, int theme) {
        android.content.SharedPreferences ui = c.getSharedPreferences("ui", Context.MODE_PRIVATE);
        if (ui.getBoolean(PREF_FACE_MIGRATED, false)) return;
        android.content.SharedPreferences.Editor e = ui.edit().putBoolean(PREF_FACE_MIGRATED, true);
        if (Face.migrateFromTheme(theme, ui.getString(Face.PREF, Face.STANDARD))) e.putString(Face.PREF, Face.DEVICE);
        e.apply();
    }

    static final String PREF_FACE_MIGRATED = "faceMigrated1220b";

    /** 鍵と値の並び（null は消す）を設定に書く。 */
    static void applyValues(android.content.SharedPreferences sp, java.util.Map<String, Object> values) {
        if (values.isEmpty()) return;
        android.content.SharedPreferences.Editor e = sp.edit();
        for (java.util.Map.Entry<String, Object> v : values.entrySet()) {
            Object o = v.getValue();
            if (o == null) e.remove(v.getKey());
            else if (o instanceof Integer) e.putInt(v.getKey(), (Integer) o);
            else if (o instanceof Boolean) e.putBoolean(v.getKey(), (Boolean) o);
            else e.putString(v.getKey(), String.valueOf(o));
        }
        e.apply();
    }

    /** 書体を置いた場所（利用者が選んだ書体のファイルを写す所）。 */
    static java.io.File faceDir(Context c) {
        return new java.io.File(c.getFilesDir(), "fonts");
    }

    /**
     * 選んだ書体（ui の face）を regular・bold へ当てる（標準なら組の書体のまま＝和紙の見た目は変わらない）。
     * 選んだ書体の欠けた字は、標準の書体（BIZ UDPGothic）→ 端末の書体の順で出す（Typeface の予備＝字が欠けない）。
     * 読めなければ標準に戻して faceFailed を立てる。等幅（コード・ターミナル）は Typeface.MONOSPACE のまま触らない。
     */
    private static void applyFace(Context c) {
        android.content.SharedPreferences ui = c.getSharedPreferences("ui", Context.MODE_PRIVATE);
        String spec = Face.normalize(ui.getString(Face.PREF, Face.STANDARD));
        // 太さのスライド。Klee One は 50 を超えると SemiBold の字・縁取りは全部の書体に（Style.embolden が字ごとに当てる）
        int weight = TextScale.clampWeight(ui.getInt(TextScale.WEIGHT_KEY, TextScale.WEIGHT_DEFAULT));
        boolean semi = Face.KLEE.equals(spec) && TextScale.useSemiBold(weight);
        STROKE_EM = TextScale.strokeEm(weight, Face.KLEE.equals(spec));
        String key = semi ? spec + "+semi" : spec;
        if (!key.equals(faceKey)) {
            faceKey = key;
            semiNow = semi;
            faceRegular = faceBold = null;
            faceFailed = false;
            if (!spec.isEmpty() && !Face.DEVICE.equals(spec)) {
                try {
                    android.graphics.fonts.Font primary;
                    String asset = Face.asset(spec, semiNow);
                    if (asset != null) {
                        primary = new android.graphics.fonts.Font.Builder(c.getAssets(), asset).build();
                    } else {
                        java.io.File f = new java.io.File(faceDir(c), Face.fileName(spec));
                        if (!f.isFile() || f.length() > Face.MAX_BYTES) throw new IOException("no file");
                        primary = new android.graphics.fonts.Font.Builder(f).build();
                    }
                    faceRegular = faceTypeface(c, primary, false);
                    faceBold = faceTypeface(c, primary, true);   // 太い字: 同梱は Regular だけ＝太さの指定で作り（足りない太さは字の側で太く見せる）
                } catch (IOException | RuntimeException e) {
                    faceRegular = faceBold = null;
                    faceFailed = true;
                }
            }
        }
        if (Face.DEVICE.equals(spec)) {   // 端末の書体: 標準の BIZ UDPGothic も使わず Android の書体のまま
            regular = bold = null;
            return;
        }
        regular = faceRegular != null ? faceRegular : stdRegular;
        bold = faceBold != null ? faceBold : stdBold;
    }

    /** 選んだ書体（primary）に、標準の書体（BIZ UDPGothic）→ 端末の書体の予備を付けた Typeface。bold＝太い字の形（太さ 700）。 */
    private static Typeface faceTypeface(Context c, android.graphics.fonts.Font primary, boolean bold) throws IOException {
        Typeface.CustomFallbackBuilder b = new Typeface.CustomFallbackBuilder(new android.graphics.fonts.FontFamily.Builder(primary).build());
        if (stdRegular != null) {
            b.addCustomFallback(new android.graphics.fonts.FontFamily.Builder(
                    new android.graphics.fonts.Font.Builder(c.getResources(), R.font.bizudp_regular).build()).build());
        }
        b.setSystemFallback("sans-serif");
        if (bold) b.setStyle(new android.graphics.fonts.FontStyle(android.graphics.fonts.FontStyle.FONT_WEIGHT_BOLD, android.graphics.fonts.FontStyle.FONT_SLANT_UPRIGHT));
        return b.build();
    }

    /** 選んだ書体を読めずに標準で出しているか。 */
    static boolean faceFailed() {
        return faceFailed;
    }

    /** 選んだ書体を読み直させる（ファイルを選び直した時）。 */
    static void faceReload() {
        faceKey = "?";
    }

    /** コード・ターミナルの字の大きさ（sp）。base＝組の字の大きさ（B_BODY・B_SMALL）に「コードとターミナル」の倍率を掛ける。 */
    static int code(int baseSp) {
        return TextScale.scaleSp(baseSp, PCT_CODE);
    }

    /**
     * 縁取りで字を太くする（Paint の FILL_AND_STROKE と strokeWidth＝連続に微調整）。画面の木の中の字へ、字の大きさに合わせた太さを当てる。
     * 等幅（コード・ターミナル）と太字（ボタン・見出し＝太さ 600 以上）には足さない。同じ値なら何もしない（描き直さない）。
     */
    static void embolden(android.view.View v) {
        if (STROKE_EM <= 0f || v == null) return;
        if (v instanceof android.widget.TextView) {
            android.widget.TextView t = (android.widget.TextView) v;
            Typeface tf = t.getTypeface();
            boolean plain = tf == null || (tf != Typeface.MONOSPACE && tf.getWeight() < 600 && !tf.isBold());
            float w = plain ? STROKE_EM * t.getTextSize() : 0f;   // 使い回した行が太字に替わった時は、前に付けた縁取りを外す
            android.graphics.Paint pt = t.getPaint();
            android.graphics.Paint.Style want = plain ? android.graphics.Paint.Style.FILL_AND_STROKE : android.graphics.Paint.Style.FILL;
            if (pt.getStyle() != want || (plain && Math.abs(pt.getStrokeWidth() - w) > 0.01f)) {
                pt.setStyle(want);
                pt.setStrokeWidth(w);
                pt.setStrokeJoin(android.graphics.Paint.Join.ROUND);
                // 選べる字（以前の版で会話の本文も）は、描いた字の画像を作り置きしていて
                //   invalidate では描き直さない＝縁取りが出ない。字を入れ直して画像を作り直させる（縁取りが替わった最初の 1 回だけ）。
                if (t.isTextSelectable() && !t.hasSelection()) t.setText(t.getText());
                else t.invalidate();
            }
            if (!plain) return;
        }
        if (v instanceof android.view.ViewGroup) {
            android.view.ViewGroup g = (android.view.ViewGroup) v;
            for (int i = 0; i < g.getChildCount(); i++) embolden(g.getChildAt(i));
        }
    }

    /**
     * 別のウィンドウ（メニュー・パネル・ダイアログ・全画面）にも太さを当てる（{@link #embolden} は画面のウィンドウの木にしか届かない）。
     * 中身が替わって組み直すたびに当て直す。出す前後どちらで呼んでもよい。
     */
    static void keepBold(final android.view.View root) {
        if (STROKE_EM <= 0f || root == null) return;
        embolden(root);
        root.getViewTreeObserver().addOnGlobalLayoutListener(new android.view.ViewTreeObserver.OnGlobalLayoutListener() {
            public void onGlobalLayout() {
                embolden(root);
            }
        });
    }

    /** ダイアログ（システムの確かめのウィンドウも）にも太さを当てる。 */
    static <T extends android.app.Dialog> T keepBold(T d) {
        if (d.getWindow() != null) keepBold(d.getWindow().getDecorView());
        return d;
    }

    /** ふつうの字の書体（端末の書体なら null）。 */
    static Typeface regular(Context c) {
        return regular;
    }

    /** 太い字の書体（いつも何か返す）。 */
    static Typeface bold(Context c) {
        return bold != null ? bold : Typeface.DEFAULT_BOLD;
    }

    // 大きさ（dp）
    static final int TOUCH = 56;        // 押せる所の最低の高さ（本体のボタン）
    // ⚙ の中のボタンは小さく（行の右の小さな切り替え・文字だけのボタンの大きさ）。
    // 本体の大きな操作のボタンの大きさを ⚙ に持ち込まない
    static final int SET_CTL_H = 36;    // ⚙ の中のボタン・切り替え・区切りのボタンの高さ
    static final int SET_ROW_H = 48;    // ⚙ の行・まとまりの見出しの段の最低の高さ（押せる所）
    static final int SET_TOGGLE_W = 64; // 入／切の切り替えの幅
    static final int PAD = 12;          // 画面の端
    static final int GAP = 6;           // 部品の間（マス目の内側に取る）
    static final int RADIUS = 20;
    static final int STROKE = 1;
    static final int ELEV = 3;          // 影
    static final int SCROLL_STEP = 36;  // 帯・2本指をこれだけ動かすと1目盛り
    static final int HANDLE = 8;        // 並べ替えの四隅のつまみ（描く半径・以前の版で 16→8＝小さく）
    static final int HANDLE_HIT = 28;   // つまみの押せる半径（描くより広く・指で押せる）
    static final int CLOSE = 11;        // 並べ替えの「×」（隠す・描く半径）
}
