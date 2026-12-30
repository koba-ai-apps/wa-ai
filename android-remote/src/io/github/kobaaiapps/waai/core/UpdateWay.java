package io.github.kobaaiapps.waai.core;

/**
 * 更新の道（組む時の既定で決まる）。OFF＝切（更新の欄を出さない・確かめない）・HOSTS＝配布サーバー・GITHUB＝GitHub の Releases。
 * 公開のビルドは、Release のリポジトリが空の間は OFF。自分用のビルドは今までどおり（配布サーバーが無くても HOSTS）。
 */
public final class UpdateWay {
    private UpdateWay() {}

    public static final String OFF = "off", HOSTS = "hosts", GITHUB = "github";

    public static String of(boolean publicBuild, int hosts, String repo) {
        if (repo != null && !repo.isEmpty()) return GITHUB;
        return publicBuild && hosts == 0 ? OFF : HOSTS;
    }

    /**
     * 手で確かめた後の ⚙ の文。why＝失敗の訳（無ければ null）・complete＝更新の部品が作った訳（そのまま読める文）・away＝配布サーバーに届かない時の訳
     *（Updater.AWAY）・where＝その時に案内する網の言い方。GitHub の道は部品の訳をそのまま出す（「確かめられません（…）」で包むと二重の文になる）。
     */
    public static String checkText(String way, String why, boolean complete, String away, String where, boolean newer, String newName, String current) {
        if (why != null && why.equals(away)) return Msg.t("up.connect_first", "where", where);
        if (why != null) return complete && GITHUB.equals(way) ? why : Msg.t("up.cant_check", "e", why);
        return newer ? Msg.t("up.new_msg", "v", newName) : Msg.t("up.latest", "v", current);
    }

    public static String now() {
        return of(Defaults.PUBLIC, Defaults.UPDATE_HOSTS.length, Defaults.UPDATE_RELEASE_REPO);
    }
}
