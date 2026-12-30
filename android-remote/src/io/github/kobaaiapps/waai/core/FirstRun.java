package io.github.kobaaiapps.waai.core;

/**
 * 初めて開いた人の案内（3 手）と、QR を読めない・つながらない時の「次にする事」の決め
 * （Android に頼らない＝試験は FirstRunTest）。
 */
public final class FirstRun {
    private FirstRun() {
    }

    /**
     * 案内を画面に出すか。asked＝設定の「はじめに」から開いた（連携していても出す）・linked＝PC との連携がある・
     * later＝前に「あとで」を押した・covered＝設定・並べ替えが上に出ている間（下ろす）。
     */
    public static boolean show(boolean asked, boolean linked, boolean later, boolean covered) {
        return !covered && (asked || !linked && !later);
    }

    /** 回して作り直した時に設定の QR の頁を開き直すか。案内から来て、この読み取りで連携できていたら開き直さない（案内は済んだ）。 */
    public static boolean reopen(boolean fromWelcome, boolean linkedNow) {
        return !fromWelcome || !linkedNow;
    }

    /** PC に入れる物の入手先（GitHub の Releases）。repo＝組む時の既定の owner/repo・空なら null（出さない）。 */
    public static String downloadUrl(String repo) {
        return repo == null || repo.isEmpty() ? null : "https://github.com/" + repo + "/releases";
    }

    /** QR は読めたが PC につながらない時の字のキー。pc・ts＝QR に入っていた Wi-Fi と Tailscale の住所（無ければ null）。 */
    public static String noConnect(String pc, String ts) {
        if (pc == null) return "set.qr_no_lan";
        return ts == null ? "set.qr_no_connect_lan" : "set.qr_no_connect";
    }

    /** 読んだ字が連携の QR として使えない時の字のキー（この道具の形なのに中身が使えない／まるで別の QR）。 */
    public static String badQr(String s) {
        return s != null && s.startsWith(QrPair.MAGIC + " ") ? "set.qr_bad_ours" : "set.qr_not_tact";
    }
}
