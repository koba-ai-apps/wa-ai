package io.github.kobaaiapps.waai.core;

/**
 * apk の中の許諾の全文（設定の「ライセンス」）。全文は build.sh が apk に入れる（assets/licenses は
 * リポジトリの licenses から写す・書体は assets/fonts と res/raw）。部品を足したら、ここと build.sh と NOTICE.md に足す。
 */
public final class Licenses {
    private Licenses() {
    }

    /** res/raw の全文を指す頭（それ以外は assets の道）。 */
    public static final String RAW = "raw:";

    public static final class Part {
        public final String name, license, copyright, file;

        Part(String name, String license, String copyright, String file) {
            this.name = name;
            this.license = license;
            this.copyright = copyright;
            this.file = file;
        }
    }

    /**
     * 1 つ目はこのアプリ自身（全文は公開用の写しの根の LICENSE＝無い組みでは出さない）。
     * 名前・決まりの名前・著作権の行は固有の字＝訳さない。
     */
    public static final Part[] ALL = {
        new Part("Wa-Ai", "MIT License", "Copyright (c) 2026 Wa-Ai developers", "licenses/LICENSE.txt"),
        new Part("ZXing core 3.5.3", "Apache License 2.0", "https://github.com/zxing/zxing", "licenses/Apache-2.0.txt"),
        new Part("LobeHub Icons", "MIT License", "Copyright (c) 2023 LobeHub", "licenses/LobeHub-icons-MIT.txt"),
        new Part("Orca", "MIT License", "Copyright (c) 2026 Lovecast Inc.", "licenses/Orca-MIT.txt"),
        new Part("BIZ UDPGothic", "SIL Open Font License 1.1", "Copyright 2022 The BIZ UDGothic Project Authors", RAW + "ofl_bizudpgothic"),
        new Part("Klee One", "SIL Open Font License 1.1", "Copyright 2020 The Klee Project Authors", "fonts/OFL-KleeOne.txt"),
        new Part("Kaisei Opti", "SIL Open Font License 1.1", "Copyright 2020 The Kaisei Project Authors", "fonts/OFL-KaiseiOpti.txt"),
    };
}
