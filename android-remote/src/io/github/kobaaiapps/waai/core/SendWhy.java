package io.github.kobaaiapps.waai.core;

import java.util.Set;

/**
 * 送るボタン（↑）を押したが送れない時の理由の 1 行を決める（Android に依らない）。
 * ボタンは押せる見た目のまま（薄くするだけ）にして、押すとここで決めた理由を帯に出す（前は黙って何もしなかった 5 か所）。
 * 優先は つながり（PC が切れた・再接続中・閲覧のみ）→ AI のログイン切れ → 添付の準備中 → 送信中 → 読み込み中 → 答え待ち → 考え中で預かれない → しまった・読めない → 欄が空。
 */
public final class SendWhy {
    private SendWhy() {
    }

    /** 今の様子。 */
    public static final class In {
        public boolean uploading, sending, loading, askWait, busy, gone, bad, empty, loginExpired;
        /** つながり（UP・SEEK・DOWN）。 */
        public StatusLine.Link link = StatusLine.Link.UP;
        /** 会話を送れるサーバーか・会話のパネルが出せる（つながっている）サーバーか。 */
        public boolean sayOk = true, convOk = true;
    }

    /** 理由の 1 行（送れる時は null）。 */
    public static String why(In x) {
        if (x.link == StatusLine.Link.DOWN) return Msg.t("sendwhy.pc_off");
        if (x.link == StatusLine.Link.SEEK) return Msg.t("sendwhy.reconnecting");
        if (!x.sayOk) return x.convOk ? ComposerGate.PC_VIEW_ONLY() : ComposerGate.OFFLINE();
        if (x.loginExpired) return Msg.t("sendwhy.login");
        if (x.uploading) return Msg.t("sendwhy.uploading");
        if (x.sending) return Msg.t("sendwhy.sending");
        if (x.loading) return Msg.t("sendwhy.loading");
        if (x.askWait) return Msg.t("sendwhy.ask");
        if (x.busy) return Msg.t("sendwhy.busy");
        if (x.gone) return Msg.t("sendwhy.gone");
        if (x.bad) return Msg.t("sendwhy.bad");
        if (x.empty) return Msg.t("sendwhy.empty");
        return null;
    }

    /** その会話の AI（担当）のログインが切れているか（サーバーが言う「切れている種類」の中に、この会話の担当と同じ物がある）。 */
    public static boolean loginExpired(Set<String> expired, Conv.Item it) {
        if (expired == null || it == null || it.src == null) return false;
        for (String k : expired) if (it.src.equals(Conv.liveSrc(k))) return true;
        return false;
    }
}
