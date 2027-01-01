import io.github.kobaaiapps.waai.core.AgentMark;
import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.SkinTable;
import io.github.kobaaiapps.waai.core.StatusLine;
import io.github.kobaaiapps.waai.core.Model;
import io.github.kobaaiapps.waai.core.UsageBar;
import io.github.kobaaiapps.style.Tokens;

/**
 * 使用量の数字の裏の薄いバー（core/UsageBar の決め）の試験（javac と java だけ）。
 * 割合→幅（0%・最小・100%・範囲外）・色の段（79/80/94/95）・濃さの上限・字のコントラスト（3 スキン × 明暗 × ⚙ テーマ × 全部の段で 4.5:1）・
 * スキンごとの形・Part の数（字から）。
 */
public class UsageBarTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    public static void main(String[] a) {
        width();
        steps();
        colors();
        part();
        System.out.println("UsageBarTest ok（" + n + "）");
    }

    static void width() {
        eq(0, UsageBar.fillPx(0, 100, 3), "0% は塗らない");
        eq(3, UsageBar.fillPx(0.1, 100, 3), "0% 超は最小");
        eq(3, UsageBar.fillPx(1, 100, 3), "1%（1px）でも最小 3px");
        eq(4, UsageBar.fillPx(4, 100, 3), "4%＝4px は最小より大きいので幅のまま");
    }

    static void steps() {
        eq(0, UsageBar.step(0), "0%");
        eq(0, UsageBar.step(79.9), "79.9% はふつう");
        eq(1, UsageBar.step(80), "80% で注意");
        eq(1, UsageBar.step(94.9), "94.9% は注意");
        eq(2, UsageBar.step(95), "95% で上限間近");
        eq(2, UsageBar.step(100), "100%");
        eq(2, UsageBar.step(130), "100% 超");
        eq(100.0, UsageBar.clamp(250), "割合は 100 まで");
        eq(0.0, UsageBar.clamp(-5), "負は 0");
        eq(0.0, UsageBar.clamp(Double.NaN), "数でないは 0");
    }

    static void colors() {
        for (int skin : SkinTable.ORDER) {
            for (Tokens.Theme t : Tokens.THEMES) {
                for (boolean dark : new boolean[]{false, true}) {
                    SkinTable.Roles r = SkinTable.roles(skin, dark, t);
                    String w = SkinTable.name(skin) + (dark ? "・暗" : "・明") + "・" + t.id + ": ";
                    for (int step = 0; step <= 2; step++) {
                        ok(UsageBar.alpha(r, step) <= UsageBar.ALPHA_MAX + 1e-6f, w + "濃さの上限 35%");
                        ok(UsageBar.alpha(r, step) >= 0.15f, w + "薄すぎない（15% 以上）");
                        int tx = UsageBar.textColor(r);
                        eq(r.fg, tx, w + "字は段に関わらず本文の色");
                        eq(r.bgInput, UsageBar.base(r), w + "未達の地は bgInput");
                        if (skin != SkinTable.NOW || !dark) ok(UsageBar.base(r) != r.bgPanel, w + "未達の地はバー背景と別");
                        ok(Tokens.contrast(tx, UsageBar.fillColor(r, step)) >= 4.5, w + "段" + step + " 塗りの上の字 4.5:1");
                        ok(Tokens.contrast(tx, UsageBar.base(r)) >= 4.5, w + "段" + step + " 地の上の字 4.5:1");
                        ok(UsageBar.fillColor(r, step) != UsageBar.base(r), w + "段" + step + " 塗りは地と見分けがつく");
                    }
                    ok(UsageBar.alpha(r, 2) >= UsageBar.alpha(r, 0), w + "上限間近は通常より濃い");
                    eq(r.bad, UsageBar.borderColor(r, 2), w + "上限間近は枠も bad");
                    eq(r.borderSub, UsageBar.borderColor(r, 0), w + "ふつうは地の枠");
                    eq(r.accent, UsageBar.stepColor(r, 0), w + "ふつうは accent");
                    eq(r.warn, UsageBar.stepColor(r, 1), w + "注意は warn");
                    eq(r.bad, UsageBar.stepColor(r, 2), w + "上限間近は bad");
                }
                SkinTable.Roles lt = SkinTable.roles(skin, false, t), dk = SkinTable.roles(skin, true, t);
                ok(UsageBar.alpha(dk, 0) > UsageBar.alpha(lt, 0), SkinTable.name(skin) + ": 暗い画面は濃いめ（沈むため）");
            }
        }
        Tokens.Theme t = Tokens.NOW;
        eq(7f, UsageBar.radiusDp(SkinTable.roles(SkinTable.NOW, false, t)), "和紙は角が大きい");
        eq(5f, UsageBar.radiusDp(SkinTable.roles(SkinTable.FLAT_WARM, false, t)), "フラット暖色は中くらい");
        eq(0f, UsageBar.radiusDp(SkinTable.roles(SkinTable.CLASSIC_RETRO, false, t)), "レトロは角なし");
        ok(UsageBar.alpha(SkinTable.roles(SkinTable.NOW, false, t), 0) < UsageBar.alpha(SkinTable.roles(SkinTable.FLAT_WARM, false, t), 0), "和紙は地の風合いを残して薄め");
        // PC 版（skin.rs usage_fill_alpha）と同じ値
        Tokens.Theme nw = Tokens.NOW;
        for (int skin : SkinTable.ORDER) {
            SkinTable.Roles l = SkinTable.roles(skin, false, nw), d = SkinTable.roles(skin, true, nw);
            float want = skin == SkinTable.NOW ? 0.17f : 0.19f;
            eq(want, UsageBar.alpha(l, 0), SkinTable.name(skin) + " 明・通常は PC 版と同じ");
            eq(0.22f, UsageBar.alpha(l, 1), "明・注意");
            eq(0.24f, UsageBar.alpha(l, 2), "明・上限間近");
            eq(0.30f, UsageBar.alpha(d, 0), "暗・通常");
            eq(0.31f, UsageBar.alpha(d, 1), "暗・注意");
            eq(0.35f, UsageBar.alpha(d, 2), "暗・上限間近");
        }
        eq(3f, UsageBar.MIN_FILL_DP, "最小の塗りは 3dp");    }

    static String b64(String s) {
        return java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(java.nio.charset.StandardCharsets.UTF_8));
    }

    static void part() {
        Model.Usage u = Model.usage("usage2 1797725000000:p:" + b64("Weekly · all models") + ",61,-:" + b64("Weekly · Fable") + ",4.6,- - -");
        java.util.List<StatusLine.Part> ps = StatusLine.usageParts(u, 0);
        eq(2, ps.size(), "2 枠");
        eq(61.0, ps.get(0).value, "「61%」→ 61");
        eq(4.6, ps.get(1).value, "「4.6%」→ 4.6");
        eq(0, UsageBar.fillPx(0, 80, 6), "0% は幅 0");
        eq(6, UsageBar.fillPx(4.6, 80, 6), "4.6%（3.7px）でも最小 6px");
        eq(49, UsageBar.fillPx(61, 80, 6), "61% の 80px は 49px");
        eq(80, UsageBar.fillPx(100, 80, 6), "100% は全幅");
        eq(80, UsageBar.fillPx(180, 80, 6), "100% 超も全幅");
        eq(5, UsageBar.fillPx(50, 5, 6), "最小が全幅より大きければ全幅");
        // 英語でも Claude のマーク鍵と各枠のバー幅が出る
        Msg.force(true);
        try {
            Model.Usage en = Model.usage("usage2 1797725000000:p:" + b64("5-hour limit") + ",42,-:" + b64("Weekly · all models") + ",61,-:" + b64("Weekly · Fable") + ",4.6,- - -");
            java.util.List<StatusLine.Part> eps = StatusLine.usageParts(en, 0);
            eq(3, eps.size(), "en 3 枠");
            eq("claude", AgentMark.usageKey(0), "en Claude マーク鍵");
            eq("5-hour", eps.get(0).name, "en 5-hour");
            eq("Weekly", eps.get(1).name, "en Weekly");
            eq("Fable", eps.get(2).name, "en Fable");
            eq(42.0, eps.get(0).value, "en 42%");
            eq(61.0, eps.get(1).value, "en 61%");
            eq(4.6, eps.get(2).value, "en 4.6%");
            ok(UsageBar.fillPx(eps.get(0).value, 80, 6) > 0, "en 5-hour バーあり");
            ok(UsageBar.fillPx(eps.get(1).value, 80, 6) > 0, "en Weekly バーあり");
            ok(UsageBar.fillPx(eps.get(2).value, 80, 6) == 6, "en 4.6% は最小幅 6px");
        } finally {
            Msg.force(false);
        }
    }
}
