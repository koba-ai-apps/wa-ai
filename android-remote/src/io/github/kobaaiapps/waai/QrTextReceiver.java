package io.github.kobaaiapps.waai;

import android.app.Activity;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

import java.nio.charset.StandardCharsets;
import java.util.Base64;

/**
 * 「QR で連携」の頁で、カメラが読んだ物として字を入れる（adb の shell からだけ＝manifest で DUMP の許し）。
 *   adb shell am broadcast -n io.github.kobaaiapps.waai/.QrTextReceiver -a io.github.kobaaiapps.waai.QR_TEXT --es b64 <QR の字の base64url>
 * 写している最中（カメラが開いている）だけ効く＝結果 -1。写していなければ 0。入れた後は読めた時と同じ道（形の確かめ・番号・PC のウィンドウ）。
 */
public final class QrTextReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context c, Intent i) {
        String b = i.getStringExtra("b64");
        String s = null;
        try {
            if (b != null && b.length() <= 600) s = new String(Base64.getUrlDecoder().decode(b), StandardCharsets.UTF_8);
        } catch (IllegalArgumentException e) {
            s = null;
        }
        boolean took = s != null && QrCam.inject(s);
        setResultCode(took ? Activity.RESULT_OK : 0);
        setResultData(took ? "ok" : "noscan");
    }
}
