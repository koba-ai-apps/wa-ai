package io.github.kobaaiapps.waai;

import android.app.Activity;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;

import java.nio.charset.StandardCharsets;
import java.util.Base64;

import io.github.kobaaiapps.waai.core.PcStore;
import io.github.kobaaiapps.waai.core.Proto;
import io.github.kobaaiapps.waai.core.UsbPick;

/**
 * USB の先の PC の知らせ。
 * PC のサーバー（usb_autopair が on・ask の PC）が、挿したスマホへ adb shell -T の標準入力で送る。DUMP の許しを持つ送り手（adb の shell）だけ（manifest）。
 * 受け取る物は秘密でない物だけ（host・label・port・pin・pc・ts）＝鍵は来ない。
 * この PC のカード（1台目か 2台目の並び）があり証明書の値と番号も同じなら「known <このスマホの名前>」と答え、USB の先をその PC にする
 * （RemoteService が USB の道をその PC の値でつなぎ、相手をその PC へ替える）。無ければ「none」（PC が許しの方針で新しい鍵を PairPcReceiver へ）。
 * 書くのは USB の先の印（"usb" の設定）だけ＝カード・鍵・名前は触らない。
 */
public final class UsbHelloReceiver extends BroadcastReceiver {
    static final String PREFS = "usb";
    /** KEY_ACTED＝担当が前に「替えるか」を決めた USB の先（起き直しても同じ PC へ替え直さない・抜くと印ごと消える）。 */
    static final String KEY_HOST = "host", KEY_AT = "at", KEY_ACTED = "acted";

    @Override
    public void onReceive(Context c, Intent i) {
        String host = i.getStringExtra("host");
        String pin = i.getStringExtra("pin");
        int port = i.getIntExtra("port", 0);
        if (host == null || !PcStore.HOST.matcher(host).matches() || PcStore.MAIN.equals(host) || Proto.unhex(pin) == null
                || pin.length() != 64 || !Proto.validPort(port) || !validLabel(i.getStringExtra("label"))) {
            setResultCode(0);
            setResultData("bad");
            return;
        }
        if (!RemoteService.usbPowered(c)) {   // USB（PC）から電気をもらっていない＝無線の adb の PC から＝USB の先にしない
            setResultCode(0);
            setResultData("nousb");
            return;
        }
        String id, dev;
        synchronized (PcStore.LOCK) {
            PcStore.Main m = PairReceiver.load(c.getSharedPreferences(PairReceiver.PREFS, Context.MODE_PRIVATE));
            java.util.List<PcStore.Pc> l = PcStore.load(c.getSharedPreferences(PairPcReceiver.PREFS, Context.MODE_PRIVATE)
                    .getString(PairPcReceiver.KEY_LIST, null));
            String[] k = UsbPick.known(m, l, host, pin, port);
            id = k == null ? null : k[0];
            dev = k == null ? null : k[1];
        }
        if (id == null) {
            setResultCode(Activity.RESULT_OK);
            setResultData("none");
            return;
        }
        if (!mark(c, id)) {
            setResultCode(0);
            setResultData("save");
            return;
        }
        setResultCode(Activity.RESULT_OK);
        setResultData("known " + dev);
    }

    /** USB の先の印を書く（id＝カードの id か main）。知らせ（RemoteService の聞き手）は時刻が替わるので毎回届く。 */
    static boolean mark(Context c, String id) {
        return c.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(KEY_HOST, id)
                .putLong(KEY_AT, System.currentTimeMillis()).commit();
    }

    private static boolean validLabel(String b) {
        if (b == null) return false;
        try {
            return PcStore.validLabel(new String(Base64.getUrlDecoder().decode(b), StandardCharsets.UTF_8));
        } catch (IllegalArgumentException e) {
            return false;
        }
    }
}
