package io.github.kobaaiapps.waai.core;

/**
 * 「Ctrl」の列の開け閉めと Shift（Android に頼らない）。
 * <ul>
 * <li>Ctrl を軽く押す＝列が出る。字を 1 つ押すと送って閉じる。もう一度 Ctrl を押す・列の外を触ると閉じる。</li>
 * <li>Ctrl に指を置いたまま別の指で字を押す＝押している間は出たままで何回でも。指を離すと閉じる。</li>
 * <li>Shift は次の 1 回だけ（Ctrl を押さえている間は続く）。閉じると切る。</li>
 * </ul>
 */
public final class CtrlPad {
    /** これより短く押して字を押さなければ「軽く押した」。長く押さえて離すと閉じる。 */
    public static final long TAP_MS = 400;

    private boolean open, down, used, wasOpen, shift;
    private long downAt;

    public boolean open() {
        return open;
    }

    public boolean held() {
        return down;
    }

    public boolean shift() {
        return shift;
    }

    public void ctrlDown(long now) {
        down = true;
        wasOpen = open;
        open = true;
        used = false;
        downAt = now;
    }

    public void ctrlUp(long now) {
        if (!down) return;
        down = false;
        if (used || wasOpen || now - downAt >= TAP_MS) close();
    }

    /** 指を取り消された。 */
    public void ctrlCancel() {
        if (!down) return;
        close();
    }

    /** 読み上げの操作（指の上げ下げが無い）。 */
    public void ctrlClick() {
        if (open) close();
        else open = true;
    }

    /**
     * 字を押した。列が出ていなければ null（送らない）・出ていれば Shift を付けるか。
     * 押さえている間は出たまま、そうでなければ閉じる。
     */
    public Boolean key() {
        if (!open) return null;
        boolean s = shift;
        if (down) used = true;
        else close();
        return s;
    }

    public void shiftTap() {
        if (open) shift = !shift;
    }

    /** 列の外を触った（Ctrl を押さえている間は閉じない）。 */
    public void outside() {
        if (!down) close();
    }

    public void close() {
        open = false;
        down = false;
        used = false;
        wasOpen = false;
        shift = false;
    }
}
