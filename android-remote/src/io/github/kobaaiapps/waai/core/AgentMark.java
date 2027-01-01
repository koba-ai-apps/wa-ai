package io.github.kobaaiapps.waai.core;

/**
 * AI の種類をアイコンで出す時の決め（Android に依らない）。会話の一覧の行・下のバーの使用量・会話の頭で使う。
 * 画像（ロゴ）は組む時に入れた版だけ（assets/logos/&lt;鍵&gt;.png・&lt;鍵&gt;.ink.png・build.sh）＝無い版と読めない時は、色の丸に頭文字。
 * 知らない種類（鍵が null）は今までの短い字のまま。名前（押すと出る・読み上げ）は {@link Conv#srcName}。
 */
public final class AgentMark {
    private AgentMark() {
    }

    /** 担当（一覧の 6 つ目の欄・{@link Conv.Item#sourceGroup}）→ アイコンの鍵。知らない担当・ローカル LLM は null。 */
    public static String key(String src) {
        switch (src == null ? "" : src) {
            case "":   // 担当の欄が無い古いサーバー＝Claude
            case "claude": return "claude";
            case "codex": return "codex";
            case "gemini": return "gemini";
            case "antigravity": return "antigravity";
            case "curcli": return "cursor";
            case "qwencli": return "qwen";
            case "opencli": return "opencode";
            case "goosecli": return "goose";
            case "kimicli": return "kimi";
            default: return null;
        }
    }

    /** 使用量の担当の番号（{@link StatusLine#serviceOf}）→ 鍵。2＝Antigravity の使用量（中の枠が Gemini と C/G）。 */
    public static String usageKey(int service) {
        return service == 0 ? "claude" : service == 1 ? "codex" : service == 2 ? "antigravity" : null;
    }

    /** 使用量のアイコンを押すと出る名前。 */
    public static String usageName(int service) {
        return service == 2 ? "Antigravity" : StatusLine.serviceName(service);
    }

    /** 画像が無い時の丸に入れる頭文字。 */
    public static String initials(String key) {
        switch (key) {
            case "claude": return "C";
            case "codex": return "X";
            case "gemini": return "G";
            case "antigravity": return "A";
            case "cursor": return "Cu";
            case "qwen": return "Q";
            case "opencode": return "O";
            case "goose": return "Go";
            case "kimi": return "K";
            default: return "?";
        }
    }

    /** 丸の色。0＝本文の色（黒の印の会社＝暗い画面でも見える）。 */
    public static int color(String key) {
        switch (key) {
            case "claude": return 0xFFD97757;
            case "gemini": return 0xFF3186FF;
            case "antigravity": return 0xFF7C4DCC;
            case "qwen": return 0xFF082DFF;
            case "opencode": return 0xFF6E6E6E;
            case "goose": return 0xFF7A5230;
            case "kimi": return 0xFF1783FF;
            default: return 0;
        }
    }
}
