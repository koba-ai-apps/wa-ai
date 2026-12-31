package io.github.kobaaiapps.waai.core;

/**
 * 画面の選び肢の字の列（public static final String[]・試験や画面が配列のまま読む）を、言葉の選びに合わせて書き換える。
 * 言葉を替えた時（{@link Msg#setMode}）に呼ばれる＝配列の中身だけ替える（配列の数・並びは変わらない）。日本語の字は各 class に書いたまま（表も同じ字・MsgTest が確かめる）。
 */
final class Names {
    private Names() {
    }

    private static void fill(String[] a, String... keys) {
        for (int i = 0; i < a.length && i < keys.length; i++) a[i] = Msg.t(keys[i]);
    }

    static void refresh() {
        fill(ConvSections.NAMES, "list.g_urgent", "list.g_working", "list.g_done");
        fill(ListGroup.GROUP_LABELS, "list.by_state", "list.by_ai", "list.by_date", "list.by_folder", "list.by_project");
        fill(ListGroup.SORT_LABELS, "list.sort_recent", "list.sort_urgent", "list.sort_name", "list.sort_created");
        fill(Dim.NAMES, "dim.off", "dim.s30", "dim.m1", "dim.m2", "dim.m5", "dim.m10");
        fill(CliAll.NAMES, "cliall.0", "cliall.1", "cliall.3", "cliall.7", "cliall.30");
        fill(SkinTable.NAMES, "skin.washi", "skin.flat_warm", "skin.retro_window");
        fill(SkinTable.SHORT_NAMES, "skin.washi", "skin.flat_warm", "skin.retro");
        fill(Reply.AFTER_NAMES, "reply.after_keep", "reply.after_back");
        fill(Words.EFFORT_NAMES, "terms.effort.low", "terms.effort.medium", "terms.effort.high", "terms.effort.xhigh", "terms.effort.max");
        fill(Touch.ScrollAccel.NAMES, "level.off", "level.weak", "level.normal", "level.strong");
        fill(Touch.SCROLL_NAMES, "speed.slow", "speed.normal", "speed.fast");
        fill(Touch.SPEED_NAMES, "speed.slow", "speed.normal", "speed.fast");
        fill(Screen.Gest.ZOOM_NAMES, "speed.slow", "speed.normal", "speed.fast");
        fill(Screen.MODE_NAMES, "scr.mode_app", "scr.mode_full");
        fill(Screen.QUALITY_NAMES, "scr.q_light", "scr.q_normal", "scr.q_fine", "scr.q_max");
        fill(Edge.GRAB_NAMES, "edge.thin", "edge.normal", "edge.wide", "edge.xwide");
        fill(Conv.AGENT_NAMES, "agent.claude_bg", "agent.gemini", "agent.codex", "agent.local");
    }
}
