package io.github.kobaaiapps.waai;

import android.content.Context;

import java.util.Locale;

import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.update.Updater;

/**
 * 言葉の選び（⚙「言葉」）を字の表（core/Msg）へ当てる。選びは ui の lang（system・ja・en・既定は system＝端末の言語が日本語なら日本語・それ以外は English）。
 * 画面（RemoteActivity）の onCreate の頭と、通知を出す担当（RemoteService）の onCreate で呼ぶ。選びを替えたら画面を作り直す（recreate）。
 */
final class Lang {
    private Lang() {
    }

    static final String PREF = "lang";

    static void apply(Context c) {
        Msg.setMode(c.getSharedPreferences("ui", Context.MODE_PRIVATE).getString(PREF, Msg.SYSTEM), Locale.getDefault().getLanguage());
        Updater.language(c, Msg.mode());   // 更新の通知と画面も同じ言葉（公開のビルドだけ English になる）
    }
}
