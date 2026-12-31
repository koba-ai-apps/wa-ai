package io.github.kobaaiapps.waai;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;

import io.github.kobaaiapps.waai.core.Msg;

/**
 * PC を USB から自動で登録した時の知らせ（持ち主が知らないうちに PC が増えない）。
 * 押すとアプリを開く（⚙ の「つなぐ PC」で消せる）。知らせの許しが無ければ出ない（カードは入っている＝PC の側の記録にも残る）。
 */
final class Notes {
    private Notes() {
    }

    static final String CH = "pcs";
    private static final int ID_ADDED = 4201;

    static void added(Context c, String label) {
        try {
            Lang.apply(c);
            NotificationManager nm = c.getSystemService(NotificationManager.class);
            if (nm == null) return;
            nm.createNotificationChannel(new NotificationChannel(CH, Msg.t("usb.channel"), NotificationManager.IMPORTANCE_DEFAULT));
            PendingIntent pi = PendingIntent.getActivity(c, 1, new Intent(c, RemoteActivity.class),
                    PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
            Notification n = new Notification.Builder(c, CH)
                    .setSmallIcon(R.drawable.ic_notify)
                    .setContentTitle(Msg.t("usb.added.title", "pc", label))
                    .setContentText(Msg.t("usb.added.body", "pc", label))
                    .setStyle(new Notification.BigTextStyle().bigText(Msg.t("usb.added.body", "pc", label)))
                    .setContentIntent(pi)
                    .setAutoCancel(true)
                    .build();
            nm.notify(ID_ADDED, n);
        } catch (RuntimeException e) {   // 知らせの許しが無い等＝カードは入っている
            android.util.Log.w("remote", "PC の登録の知らせを出せない: " + e);
        }
    }
}
