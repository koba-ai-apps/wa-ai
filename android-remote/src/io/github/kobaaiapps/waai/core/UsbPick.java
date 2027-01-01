package io.github.kobaaiapps.waai.core;

import java.util.List;

/**
 * USB の先の PC を決める・挿した PC へ相手を替えるかを決める（Android に頼らない＝試験できる）。
 * USB の先の PC は、PC のサーバーが adb の shell から知らせる（PairPcReceiver の「usb」＝今の鍵の送り直しか自動の登録・DUMP の許しの送り手だけ）。
 * 知らせが無い（抜いた・古いサーバー）間は 1台目（古い版通り）。本接続はいつもその PC の証明書の値で固定（知らせを偽っても握手で落ちる）。
 */
public final class UsbPick {
    private UsbPick() {
    }

    /** 手で相手の PC を選んでからこの間は、挿しても替えない。 */
    public static final long MANUAL_MS = 60_000;

    public enum Act { NONE, SWITCH, ASK }

    /**
     * 知らされた id（host）→ スマホのカードの id（1台目と同じ PC なら {@link PcStore#MAIN}・並びにあればその id・どちらでもなければ null＝分からない＝1台目扱い）。
     */
    public static String resolve(String host, PcStore.Main main, List<PcStore.Pc> list) {
        if (host == null) return null;
        if (PcStore.MAIN.equals(host)) return PcStore.MAIN;
        if (main != null && main.has() && host.equals(main.host)) return PcStore.MAIN;
        return PcStore.find(list, host) != null ? host : null;
    }

    /**
     * USB の先の知らせ（host・証明書の値・番号）がスマホの持つカードと合うか: 1台目（id が同じか、id の分からない古い1台目で証明書の値が同じ）か
     * 2台目の並びの同じ id で、証明書の値と番号も同じなら {カードの id（1台目は MAIN）, このスマホの名前}。合わなければ null（PC が新しい鍵を出す）。
     */
    public static String[] known(PcStore.Main main, List<PcStore.Pc> list, String host, String pin, int port) {
        if (host == null || pin == null) return null;
        if (main != null && main.has() && (host.equals(main.host) || main.host == null && pin.equals(main.pin))) {
            return pin.equals(main.pin) && port == main.port ? new String[] {PcStore.MAIN, main.dev} : null;
        }
        PcStore.Pc p = PcStore.find(list, host);
        return p != null && pin.equals(p.pin) && port == p.port ? new String[] {p.id, p.dev} : null;
    }

    /** USB の先のカード（null＝1台目）。 */
    public static PcStore.Pc pc(String usbId, List<PcStore.Pc> list) {
        return usbId == null || PcStore.MAIN.equals(usbId) ? null : PcStore.find(list, usbId);
    }

    /** USB の先が今の相手でないか（cur＝今の相手の id・null は 1台目）。 */
    public static boolean other(String cur, String usbId, List<PcStore.Pc> list) {
        PcStore.Pc u = pc(usbId, list);
        String a = cur == null ? PcStore.MAIN : cur, b = u == null ? PcStore.MAIN : u.id;
        return !a.equals(b);
    }

    /**
     * 挿した PC が知らされた時に今の相手をどうするか（替えるのは知らされた瞬間だけ＝周期の試しでは替えない）。
     * auto＝⚙「USB を挿したらその PC へ替える」・manualAt＝最後に手で選んだ時刻・busy＝映している・書いている（替えずに聞く）。
     */
    public static Act decide(String cur, String usbId, boolean auto, long now, long manualAt, boolean busy) {
        String a = cur == null ? PcStore.MAIN : cur;
        if (usbId == null || usbId.equals(a) || !auto) return Act.NONE;
        if (now - manualAt < MANUAL_MS) return Act.NONE;
        return busy ? Act.ASK : Act.SWITCH;
    }
}
