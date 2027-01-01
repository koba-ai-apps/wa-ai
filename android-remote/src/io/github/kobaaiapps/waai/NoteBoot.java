package io.github.kobaaiapps.waai;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/**
 * スマホの再起動・アプリの入れ替えの後に、通知の監視を起こす（⚙ で入にしていて、監視できる PC がある時だけ・NoteService.refresh が決める）。
 * 受けるのは Android の標準の知らせだけ（よそのアプリからは届かない）。
 */
public final class NoteBoot extends BroadcastReceiver {
    @Override
    public void onReceive(Context c, Intent i) {
        String a = i == null ? null : i.getAction();
        if (Intent.ACTION_BOOT_COMPLETED.equals(a) || Intent.ACTION_MY_PACKAGE_REPLACED.equals(a)) NoteService.refresh(c);
    }
}
