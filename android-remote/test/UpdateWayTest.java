import io.github.kobaaiapps.waai.core.Defaults;
import io.github.kobaaiapps.waai.core.UpdateWay;
import io.github.kobaaiapps.update.Release;
import io.github.kobaaiapps.update.Update;

/**
 * 更新の道の試験。空の設定＝切（公開のビルド）・リポジトリを入れた設定＝GitHub の Releases の偽の答えを受ける／断る
 * （タグ v&lt;版&gt;・waai-&lt;版&gt;.apk・本文の sha256・版・パッケージ名・署名）。test.sh が両方の組み方の Defaults で回す。
 */
public class UpdateWayTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static final String REPO = "koba-ai-apps/example-app";
    static final String SHA = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    static String latest(String tag, String name, String url, String body, boolean draft) {
        return "{\"tag_name\":\"" + tag + "\",\"draft\":" + draft + ",\"prerelease\":false,\"assets\":[{\"name\":\"" + name
                + "\",\"size\":1000,\"state\":\"uploaded\",\"browser_download_url\":\"" + url + "\"}],\"body\":\"" + body + "\"}";
    }

    static String url(String tag, String name) {
        return "https://github.com/" + REPO + "/releases/download/" + tag + "/" + name;
    }

    static boolean refused(String json) {
        try {
            Release.pick(json, Release.repo(), Release.app());
            return false;
        } catch (IllegalArgumentException ex) {
            return true;
        }
    }

    /** 画面の登録: 通知から開いた画面が上に重なって閉じても、下の画面が受け取れる（Updater.setScreen・clearScreen の中身）。 */
    static void screenSlot() {
        Update.Slot<String> s = new Update.Slot<String>();
        s.set("main");          // 下の画面の onStart
        s.set("fetch");         // 通知の画面が重なる
        s.clear("main");        // 下の画面の onStop（後から来る順）は他の登録を消さない
        eq("fetch", s.get(), "自分の物でなければ外さない");
        s.set("main");          // 下の画面の onResume で登録し直す
        s.clear("fetch");       // 閉じた通知の画面の onStop
        eq("main", s.get(), "通知の画面を閉じても下の画面の登録が残る");
        s.set("fetch");
        s.clear("fetch");
        eq(null, s.get(), "自分の物は外れる");
        s.set("main");
        eq("main", s.get(), "戻った画面が登録し直せば受け取れる");
    }

    /** 更新の部品の文の言葉。 */
    static void language() {
        eq(false, Update.englishFor(false, "en", "en"), "配り口の道（自分用のアプリ）は日本語のまま");
        eq(true, Update.englishFor(true, "", "en"), "公開の道・端末が English");
        eq(false, Update.englishFor(true, "", "ja"), "公開の道・端末が日本語");
        eq(true, Update.englishFor(true, "system", "de"), "公開の道・その他の言語は English");
        eq(false, Update.englishFor(true, "ja", "en"), "アプリの選びが日本語");
        eq(true, Update.englishFor(true, "en", "ja"), "アプリの選びが English");
        Update.Info i = new Update.Info(2, "1.0.1", SHA, 1);
        eq("別のアプリのファイルです", Update.verifyWhy("a.b", "c.d", 2, "1.0.1", i, 1, null, null), "何も言わなければ日本語");
        eq("空きが足りません（1 MB 要ります）", Update.spaceWhy(0, 1), "日本語の字は今のまま");
        Update.english(true);
        eq("The file is for a different app", Update.verifyWhy("a.b", "c.d", 2, "1.0.1", i, 1, null, null), "English");
        eq("The version doesn't match", Update.verifyWhy("a.b", "a.b", 1, "1.0.1", i, 1, null, null), "English の版");
        eq("Not enough storage (1 MB needed)", Update.spaceWhy(0, 1), "English の空き");
        eq(true, Update.cutWhy(new java.io.IOException("x")).startsWith("The download was interrupted"), "English の切断");
        Update.english(false);
    }

    /** 手で確かめた後の文: GitHub の道の失敗の訳は包まない・配布サーバーの道は今まで通り。 */
    static void checkText() {
        io.github.kobaaiapps.waai.core.Msg.force(false);
        String off = "インターネットに接続できません。接続を確かめてからもう一度お試しください", away = "家の Wi-Fi につないでから押してください（外では取れません）";
        eq(off, UpdateWay.checkText(UpdateWay.GITHUB, off, true, away, "x", false, null, "1.0.0"), "GitHub の道の圏外は訳のまま");
        eq("確かめられません（NullPointerException）", UpdateWay.checkText(UpdateWay.GITHUB, "NullPointerException", false, away, "x", false, null, "1.0.0"),
                "部品の訳でない物は包む");
        eq("確かめられません（取得エラー（500））", UpdateWay.checkText(UpdateWay.HOSTS, "取得エラー（500）", true, away, "x", false, null, "1.0.0"),
                "配り口の道は今まで通り");
        eq("工場か家の Wi-Fi につないでから押してください", UpdateWay.checkText(UpdateWay.HOSTS, away, true, away, "工場か家の Wi-Fi", false, null, "1.0.0"),
                "配り口に届かない時の案内");
        eq("新しいバージョン 1.0.1 があります（下のバーを押すと更新）", UpdateWay.checkText(UpdateWay.GITHUB, null, false, away, "x", true, "1.0.1", "1.0.0"), "新しい版");
        eq("このアプリは最新です（1.0.0）", UpdateWay.checkText(UpdateWay.GITHUB, null, false, away, "x", false, null, "1.0.0"), "最新");
    }

    public static void main(String[] args) {
        screenSlot();
        language();
        checkText();
        // ---- 道の選び
        eq(UpdateWay.OFF, UpdateWay.of(true, 0, ""), "公開の組み・リポジトリ空＝切");
        eq(UpdateWay.GITHUB, UpdateWay.of(true, 0, REPO), "公開の組み・リポジトリあり＝Releases");
        eq(UpdateWay.HOSTS, UpdateWay.of(false, 2, ""), "自分用の組み＝配り口");
        eq(UpdateWay.HOSTS, UpdateWay.of(false, 0, ""), "自分用の組みは配り口が無くても今までどおり");
        if (!Defaults.PUBLIC) {
            eq("", Defaults.UPDATE_RELEASE_REPO, "自分用の組みは Releases を使わない");
            eq(UpdateWay.HOSTS, UpdateWay.now(), "自分用の組みの道");
            System.out.println("UpdateWayTest（自分用の組み方）: " + n + " 件 ok");
            return;
        }
        eq("waai", Defaults.UPDATE_RELEASE_APP, "apk の名前の頭");
        eq(Defaults.UPDATE_RELEASE_REPO.isEmpty() ? UpdateWay.OFF : UpdateWay.GITHUB, UpdateWay.now(), "組む時の既定の道");
        // ---- 空の設定＝切
        Release.use("", Defaults.UPDATE_RELEASE_APP);
        eq(false, Release.on(), "空のリポジトリは切");
        // ---- 入の設定で偽の Release
        Release.use(REPO, Defaults.UPDATE_RELEASE_APP);
        eq(true, Release.on(), "入");
        String apk = "waai-1.0.1.apk";
        String body = SHA + "  " + apk;
        Update.Info i = Release.pick(latest("v1.0.1", apk, url("v1.0.1", apk), body, false), Release.repo(), Release.app());
        eq("1.0.1", i.name, "版");
        eq(SHA, i.sha256, "sha256");
        eq(url("v1.0.1", apk), i.url, "取る先");
        eq(true, Release.newer(i.name, "1.0.0"), "今より新しい");
        eq(false, Release.newer(i.name, "1.0.1"), "同じ版は入れない");
        eq(false, Release.newer(i.name, "1.1.0"), "古い版は入れない");
        eq(true, refused(latest("v1.0.1", "other-1.0.1.apk", url("v1.0.1", "other-1.0.1.apk"), SHA + "  other-1.0.1.apk", false)), "別の名前の apk");
        eq(true, refused(latest("v1.0.1", apk, "https://example.com/" + apk, body, false)), "別の取る先");
        eq(true, refused(latest("v1.0.1", apk, url("v1.0.1", apk), "no hash", false)), "sha256 の行が無い");
        eq(true, refused(latest("v1.0.1", apk, url("v1.0.1", apk), body, true)), "下書き");
        eq(true, refused(latest("1.0.1", apk, url("1.0.1", apk), body, false)), "タグの形");
        // ---- 取った apk の確かめ
        byte[][] mine = {{1, 2, 3}}, other = {{4, 5, 6}};
        String app = Defaults.APP_ID;
        eq(null, Update.verifyWhy(app, app, 2, "1.0.1", i, 1, mine, mine), "合えば入れる");
        eq(false, null == Update.verifyWhy(app, "com.example.other", 2, "1.0.1", i, 1, mine, mine), "別のパッケージ名");
        eq(false, null == Update.verifyWhy(app, app, 1, "1.0.1", i, 1, mine, mine), "版の番号が今と同じ");
        eq(false, null == Update.verifyWhy(app, app, 2, "1.0.2", i, 1, mine, mine), "版の名前がタグと違う");
        eq(false, null == Update.verifyWhy(app, app, 2, "1.0.1", i, 1, mine, other), "署名が違う");
        Release.use("", "");
        System.out.println("UpdateWayTest（公開の組み方）: " + n + " 件 ok");
    }
}
