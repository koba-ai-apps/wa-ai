package io.github.kobaaiapps.waai.core;

/**
 * 通知の許可（Android 13 以上の POST_NOTIFICATIONS）の決め（Android に頼らない＝試験できる）。
 * 新しく入れた端末は許可が無いまま＝聞かないと返事待ち・許可待ちの通知が 1 つも届かない。PC との連携があり通知の設定が入の時に、
 * アプリを開いた時に 1 回だけ聞く（断られたら繰り返さない）。設定の画面は「設定が入 かつ 許可あり」を入と見せる。
 */
public final class NotePerm {
    private NotePerm() {
    }

    /** アプリを開いた時に聞くか。asked＝前に聞いた。 */
    public static boolean askOnOpen(int sdk, boolean linked, boolean on, boolean permitted, boolean asked) {
        return sdk >= 33 && linked && on && !permitted && !asked;
    }

    /** 設定のスイッチの見せ方。 */
    public static boolean shownOn(boolean on, boolean permitted) {
        return on && permitted;
    }

    /** 許可が無い行・スイッチを押した時: 許可の画面を出す（ASK）か端末のアプリの設定を開く（SETTINGS＝もう画面が出ない）。 */
    public enum Fix { ASK, SETTINGS }

    /** rationale＝shouldShowRequestPermissionRationale（1 回断られて、もう 1 回は聞ける時だけ true）。 */
    public static Fix fix(int sdk, boolean asked, boolean rationale) {
        return sdk >= 33 && (!asked || rationale) ? Fix.ASK : Fix.SETTINGS;
    }
}
