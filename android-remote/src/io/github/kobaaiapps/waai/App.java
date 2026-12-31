package io.github.kobaaiapps.waai;

import android.os.Build;
import java.io.File;
import io.github.kobaaiapps.waai.core.CrashLog;
import io.github.kobaaiapps.update.Updater;

/** アプリの入口（画面・サービス・受信・更新の確認のどれで起きても、最初に 1 回通る）。落ちた記録の担当だけを入れる。 */
public final class App extends android.app.Application {
    @Override
    public void onCreate() {
        super.onCreate();
        CrashLog.install(new File(getFilesDir(), "crash.txt"), Updater.currentName(this) + " / Android " + Build.VERSION.RELEASE + " / " + Build.MODEL);
    }
}
