package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * 画面の並び（Android に頼らない・以前の11）。
 * - 使える範囲（ナビのバー・切り欠きを除いた所）をマス目に割り、各部品をマス目の数で持つ＝**割合で覚える**（画面の大きさが違っても崩れない）。
 *   縦は 48×96・横は 96×48 のマス目（どちらもマス目がほぼ正方形になる）。動かすとマス目に吸い付く。
 * - 縦と横で別々に覚える。読む時に「範囲の中・重なりなし・下限（dp）・⚙ が出ている」を確かめ、だめなら最初の並びに戻す。
 * - ⚙（並べ替えと最初の並びに戻すの入口）は隠せない・画面の外へ出せない・小さくしすぎられない（失くすと戻せない）。
 */
public final class Layout {
    public static final String GEAR = "gear";
    /** 様子の丸（⚙ と同じく隠せない）。 */
    public static final String STATUS = "status";
    /** 部品（並べる順＝重なった時の上下は無い）。 */
    public static final String[] IDS = {"status", GEAR, "pad", "strip", "left", "hold", "right",
            "enter", "backspace", "esc", "zenkaku", "tab", "alttab", "k_left", "k_up", "k_down", "k_right", "text", "ctrl", "shift"};

    /** 部品の呼び名（画面と並べ替えに出す・以前の版で core へ＝字が収まるかを試験できる）。 */
    public static String label(String id) {
        switch (id) {
            case "status": return Msg.t("lay.status");
            case GEAR: return "⚙";
            case "pad": return Msg.t("lay.pad");
            case "strip": return Msg.t("lay.strip");
            case "left": return Msg.t("ra.tk_left");
            case "hold": return Msg.t("lay.hold");   // （前は「押したまま」）
            case "right": return Msg.t("ra.tk_right");
            case "enter": return "Enter";
            case "backspace": return Msg.t("lay.backspace");
            case "esc": return "Esc";
            case "zenkaku": return Msg.t("lay.zenkaku");
            case "tab": return "Tab";
            case "alttab": return Msg.t("lay.alttab");
            case "k_left": return "←";
            case "k_up": return "↑";
            case "k_down": return "↓";
            case "k_right": return "→";
            case "text": return Msg.t("lay.text");
            case "ctrl": return "Ctrl";
            case "shift": return "Shift";
            default: return id;
        }
    }

    /** ボタンの字の大きさの下限（sp）。これより小さくしないと入らない大きさにはさせない（試験で押さえる）。 */
    public static final float MIN_TEXT_SP = 9;

    // 返事のパネルの頭の行（dp）。‹ ›・カード・カードの後の間・数（「2/3 一覧」）・何分前・× は幅を決めておく（字の出入りで動かさない）
    public static final int RH_NAV = 40, RH_KIND = 64, RH_GAP = 6, RH_COUNT = 84, RH_AGO = 104, RH_CLOSE = 48;
    /** 会話の名前に要る幅（全角 6 字ほど）。1 段でこれが残らなければ 2 段にする。 */
    public static final int RH_NAME_MIN = 96;

    /**
     * 返事のパネルの頭の行の割り振り。rowDp＝行の幅。返す {段の数, 名前の幅, × の右端}（dp）。
     * 1 段＝‹ カード 名前 数 › 何分前 ×。名前に RH_NAME_MIN 残らない（縦のスマホ）時は 2 段＝上に カード 名前 ×・下に ‹ 数 › 何分前。
     */
    public static int[] replyHead(int rowDp) {
        int one = RH_NAV + RH_KIND + RH_GAP + RH_COUNT + RH_NAV + RH_AGO + RH_CLOSE;
        if (rowDp - one >= RH_NAME_MIN) return new int[]{1, rowDp - one, rowDp};
        int name = Math.max(0, rowDp - RH_KIND - RH_GAP - RH_CLOSE);
        return new int[]{2, name, RH_KIND + RH_GAP + name + RH_CLOSE};
    }

    /**
     * 字が w×h（dp）に収まる一番大きい字の大きさ（sp・maxSp まで）。
     * 幅は全角 1 字＝1em・半角＝0.6em・内側の余白 8dp、高さは 1.25em（推測の見積もり＝Android の自動の字の大きさと同じ考え）。
     */
    public static float fitTextSp(String s, float wDp, float hDp, float maxSp) {
        float em = 0;
        for (int i = 0; i < s.length(); i++) em += s.charAt(i) < 0x80 ? 0.6f : 1f;
        float byW = (wDp - 8) / Math.max(1f, em), byH = (hDp - 4) / 1.25f;
        return Math.max(0, Math.min(maxSp, Math.min(byW, byH)));
    }

    /** 下限（dp）: 手が汚れていても押せる大きさ。パネルは小さくしすぎない。 */
    public static int[] minDp(String id) {
        switch (id) {
            case "pad": return new int[]{140, 120};
            case "strip": return new int[]{48, 120};
            case STATUS: return new int[]{44, 44};   // 小さい丸（押すと詳しく）＝押せる大きさだけ
            case "text": return new int[]{160, 44};
            case GEAR: return new int[]{44, 44};
            case "hold": return new int[]{48, 40};   // 「押しまま」の4字が下限でも 9sp 以上で入る幅
            default: return new int[]{40, 40};
        }
    }

    public static final class Item {
        public final String id;
        public int x, y, w, h;
        public boolean shown = true;

        Item(String id, int x, int y, int w, int h) {
            this.id = id;
            this.x = x;
            this.y = y;
            this.w = w;
            this.h = h;
        }

        Item copy() {
            Item c = new Item(id, x, y, w, h);
            c.shown = shown;
            return c;
        }

        /** 試験用の写し。 */
        public Item copyForTest() {
            return copy();
        }

        public boolean hits(Item o) {
            return x < o.x + o.w && o.x < x + w && y < o.y + o.h && o.y < y + h;
        }
    }

    public final boolean land;
    public final int cols, rows;
    private final Map<String, Item> items = new LinkedHashMap<>();

    private Layout(boolean land) {
        this.land = land;
        this.cols = land ? 96 : 48;
        this.rows = land ? 48 : 96;
    }

    public Item get(String id) {
        return items.get(id);
    }

    public List<Item> all() {
        return new ArrayList<>(items.values());
    }

    public List<String> hidden() {
        List<String> out = new ArrayList<>();
        for (Item i : items.values()) if (!i.shown) out.add(i.id);
        return out;
    }

    private void put(String id, int x, int y, int w, int h) {
        items.put(id, new Item(id, x, y, w, h));
    }

    /** 最初の並び。縦＝今までの形（上に様子と ⚙・パネルと帯・左／押したまま／右・キー2段・文字）。
     *  横＝左に大きな板と帯、右に親指の届くボタン（横が主）。 */
    public static Layout defaults(boolean land) {
        Layout l = new Layout(land);
        if (!land) {
            // 縦（1.9）: 上に様子の丸・文字の欄・⚙、
            // その下にクリック・キー2段、下に大きな板とスクロールの帯（横の「ボタン・帯・パネル」と同じ考え）。保存した並びは変えない。
            l.put("status", 0, 0, 9, 7);
            l.put("text", 10, 0, 28, 7);
            l.put(GEAR, 39, 0, 9, 7);
            l.put("left", 0, 8, 15, 10);
            l.put("hold", 16, 8, 16, 10);
            l.put("right", 33, 8, 15, 10);
            // Enter の段を6つに（Shift を足した）
            l.put("enter", 0, 19, 7, 8);
            l.put("backspace", 8, 19, 7, 8);
            l.put("esc", 16, 19, 7, 8);
            l.put("zenkaku", 24, 19, 7, 8);
            l.put("shift", 32, 19, 7, 8);
            l.put("ctrl", 40, 19, 8, 8);
            l.put("tab", 0, 28, 7, 8);
            l.put("alttab", 8, 28, 7, 8);
            l.put("k_left", 16, 28, 7, 8);
            l.put("k_up", 24, 28, 7, 8);
            l.put("k_down", 32, 28, 7, 8);
            l.put("k_right", 40, 28, 8, 8);
            l.put("pad", 0, 37, 38, 59);
            l.put("strip", 39, 37, 9, 59);
        } else {
            // 横（1.5）: 左にボタンの塊（中の並び順は 1.4 と同じ）、
            // 右に帯と大きな板。保存した並びは変えない（⚙ の「最初の並びに戻す」でこれになる）。
            l.put("status", 0, 0, 7, 6);
            l.put("text", 8, 0, 26, 6);
            l.put(GEAR, 35, 0, 7, 6);
            l.put("left", 0, 7, 13, 17);
            l.put("hold", 14, 7, 14, 17);
            l.put("right", 29, 7, 13, 17);
            // Enter の段を6つに（Shift を足した）
            l.put("enter", 0, 25, 6, 10);
            l.put("backspace", 7, 25, 6, 10);
            l.put("esc", 14, 25, 6, 10);
            l.put("zenkaku", 21, 25, 6, 10);
            l.put("shift", 28, 25, 6, 10);
            l.put("ctrl", 35, 25, 7, 10);
            l.put("tab", 0, 36, 6, 12);
            l.put("alttab", 7, 36, 6, 12);
            l.put("k_left", 14, 36, 6, 12);
            l.put("k_up", 21, 36, 6, 12);
            l.put("k_down", 28, 36, 6, 12);
            l.put("k_right", 35, 36, 7, 12);
            l.put("strip", 43, 0, 8, 48);
            l.put("pad", 52, 0, 44, 48);
        }
        return l;
    }

    /**
     * 以前の最初の並びのままか（並べ替えていない＝新しい最初の並びへ移してよい）。欠けた部品（missing）は見ない。
     * 以前の最初の並び＝今の最初の並びから Shift を抜き、Enter の段を以前の位置に戻した物。
     */
    public boolean isDefaults110() {
        Layout d = defaults(land);
        if (!land) {
            d.put("enter", 0, 19, 9, 8);
            d.put("backspace", 10, 19, 10, 8);
            d.put("esc", 21, 19, 8, 8);
            d.put("zenkaku", 30, 19, 8, 8);
            d.put("ctrl", 39, 19, 9, 8);
        } else {
            d.put("enter", 0, 25, 8, 10);
            d.put("backspace", 9, 25, 8, 10);
            d.put("esc", 18, 25, 7, 10);
            d.put("zenkaku", 26, 25, 8, 10);
            d.put("ctrl", 35, 25, 7, 10);
        }
        for (String id : IDS) {
            if (id.equals("shift") || missing.contains(id)) continue;
            Item a = items.get(id), b = d.items.get(id);
            if (a.x != b.x || a.y != b.y || a.w != b.w || a.h != b.h || a.shown != b.shown) return false;
        }
        return true;
    }

    public Layout copy() {
        Layout c = new Layout(land);
        for (Item i : items.values()) c.items.put(i.id, i.copy());
        return c;
    }

    // ---- 覚える・読む（"v2|id:x,y,w,h,1;…"・v1＝1.2 までの並び＝読んだ時に様子の帯を丸へ移す）

    /** 1.2 までの並び（v1）を読んだ＝様子の帯を丸へ移す前（fitStatus で移す）。 */
    public boolean old;

    /** 読んだ並びに無かった部品（新しい版で増えた物）。addMissing で足す。 */
    public final List<String> missing = new ArrayList<>();

    /**
     * 読んだ並びに無かった部品を足す。最初の並びの場所が空いていれば出す、空いていなければ隠したまま
     * （並べ替えの「隠した物」から出せる）。⚙・丸は隠せないので、空いていなければ近い空きへ。返す: {出した物, 隠した物}。
     */
    public List<List<String>> addMissing(float wPx, float hPx, float dens) {
        List<String> shownNow = new ArrayList<>(), hiddenNow = new ArrayList<>();
        for (String id : missing) {
            Item i = items.get(id);
            i.shown = true;
            if (fits(i, wPx, hPx, dens)) {
                shownNow.add(id);
            } else if (GEAR.equals(id) || STATUS.equals(id)) {
                if (nearest(i, i.x, i.y, wPx, hPx, dens)) shownNow.add(id);
                else hiddenNow.add(id);   // 入らない＝check が落ちて最初の並びへ（呼ぶ側）
            } else {
                i.shown = false;
                hiddenNow.add(id);
            }
        }
        missing.clear();
        List<List<String>> r = new ArrayList<>();
        r.add(shownNow);
        r.add(hiddenNow);
        return r;
    }

    public String save() {
        StringBuilder sb = new StringBuilder("v2|");
        for (Item i : items.values()) {
            sb.append(i.id).append(':').append(i.x).append(',').append(i.y).append(',').append(i.w).append(',')
                    .append(i.h).append(',').append(i.shown ? 1 : 0).append(';');
        }
        return sb.toString();
    }

    /** 読む。形が違う・部品が欠けている時は null（呼ぶ側が最初の並びに戻して知らせる）。 */
    public static Layout load(String s, boolean land) {
        if (s == null || !(s.startsWith("v1|") || s.startsWith("v2|"))) return null;
        Layout l = new Layout(land);
        l.old = s.startsWith("v1|");
        for (String part : s.substring(3).split(";")) {
            if (part.isEmpty()) continue;
            int c = part.indexOf(':');
            if (c <= 0) return null;
            String id = part.substring(0, c);
            String[] v = part.substring(c + 1).split(",");
            if (v.length != 5) return null;
            if (!known(id)) continue;   // 知らない部品（先の版の物）は飛ばす＝並び全体を捨てない
            try {
                Item i = new Item(id, Integer.parseInt(v[0]), Integer.parseInt(v[1]), Integer.parseInt(v[2]), Integer.parseInt(v[3]));
                i.shown = "1".equals(v[4]);
                l.items.put(id, i);
            } catch (NumberFormatException e) {
                return null;
            }
        }
        // 新しい版で増えた部品（Ctrl 等）は、保存した並びを捨てずに足す。
        // ここでは最初の並びの場所に「隠して」置き、大きさが分かった所で addMissing が空いていれば出す。
        Layout d = defaults(land);
        int have = 0;
        for (String id : IDS) {
            if (l.items.containsKey(id)) {
                have++;
                continue;
            }
            Item i = d.items.get(id).copy();
            i.shown = false;
            l.items.put(id, i);
            l.missing.add(id);
        }
        if (have < 3) return null;   // ほとんど読めない＝別の物（最初の並びに戻す）
        // ⚙ と丸は隠せない部品＝欠けていたら出す（場所は addMissing で）
        return l;
    }

    /**
     * 1.2 までの並び（v1・上の大きな帯）の様子を、丸の大きさへ移す（1回だけ＝移したら old を下ろす・呼ぶ側が保存する）。
     * 大きさは丸の最初の大きさまで縮め、丸の下限（44dp）までは広げる（1.2 で帯を最小まで縮めていた人）。
     * 左上の角に置けなければ（隠していて、その場所にパネルを寄せていた等・1B）近い空きへ。どこにも入らなければ false（呼ぶ側が最初の並びに戻す）。
     * 1.3 で保存した並び（v2）は触らない（利用者が丸を大きくしていても縮めない）。
     */
    public boolean fitStatus(float wPx, float hPx, float dens) {
        if (!old) return true;
        Item s = items.get(STATUS), d = defaults(land).get(STATUS);
        s.w = Math.max(Math.min(s.w, d.w), minW(STATUS, wPx, dens));
        s.h = Math.max(Math.min(s.h, d.h), minH(STATUS, hPx, dens));
        s.x = Math.max(0, Math.min(cols - s.w, s.x));
        s.y = Math.max(0, Math.min(rows - s.h, s.y));
        s.shown = true;
        if (!fits(s, wPx, hPx, dens) && !nearest(s, s.x, s.y, wPx, hPx, dens)) return false;
        old = false;
        return true;
    }

    /**
     * 下限を上げた部品（押しまま 40→48dp）が、前の版で狭くしてあった時は、その場で下限まで広げる
     * （右へ・届かなければ左へ。重なる時は広げない＝呼ぶ側の check が落ちて最初の並びへ）。広げたら true。
     */
    public boolean growToMin(float wPx, float hPx, float dens) {
        boolean grew = false;
        for (Item i : items.values()) {
            if (!i.shown) continue;
            int mw = minW(i.id, wPx, dens), mh = minH(i.id, hPx, dens);
            if (i.w >= mw && i.h >= mh) continue;
            int ox = i.x, oy = i.y, ow = i.w, oh = i.h;
            i.w = Math.max(i.w, mw);
            i.h = Math.max(i.h, mh);
            boolean ok = false;
            for (int dx = 0; dx <= i.w - ow && !ok; dx++) {
                for (int dy = 0; dy <= i.h - oh && !ok; dy++) {
                    i.x = ox - dx;
                    i.y = oy - dy;
                    ok = fits(i, wPx, hPx, dens);
                }
            }
            if (ok) {
                grew = true;
            } else {
                i.x = ox;
                i.y = oy;
                i.w = ow;
                i.h = oh;
            }
        }
        return grew;
    }

    static boolean known(String id) {
        for (String k : IDS) if (k.equals(id)) return true;
        return false;
    }

    // ---- 確かめる（wPx・hPx＝使える範囲・dens＝1dp の px）

    /** マス目の数での下限（大きさ）。 */
    public int minW(String id, float wPx, float dens) {
        return (int) Math.ceil(minDp(id)[0] * dens / (wPx / cols) - 1e-4);
    }

    public int minH(String id, float hPx, float dens) {
        return (int) Math.ceil(minDp(id)[1] * dens / (hPx / rows) - 1e-4);
    }

    /** だめな訳（null＝よい）。 */
    public String check(float wPx, float hPx, float dens) {
        List<Item> shown = new ArrayList<>();
        for (Item i : items.values()) {
            if (i.id.equals(GEAR) && !i.shown) return "⚙ が隠れている";
            if (i.id.equals(STATUS) && !i.shown) return "様子の丸が隠れている";
            if (!i.shown) continue;
            String why = itemOk(i, wPx, hPx, dens);
            if (why != null) return why;
            for (Item o : shown) if (i.hits(o)) return i.id + " と " + o.id + " が重なっている";
            shown.add(i);
        }
        return null;
    }

    private String itemOk(Item i, float wPx, float hPx, float dens) {
        if (i.x < 0 || i.y < 0 || i.w < 1 || i.h < 1 || i.x + i.w > cols || i.y + i.h > rows) return i.id + " が画面の外";
        if (i.w < minW(i.id, wPx, dens) || i.h < minH(i.id, hPx, dens)) return i.id + " が小さすぎる";
        return null;
    }

    private boolean fits(Item cand, float wPx, float hPx, float dens) {
        if (itemOk(cand, wPx, hPx, dens) != null) return false;
        for (Item o : items.values()) if (o.shown && !o.id.equals(cand.id) && cand.hits(o)) return false;
        return true;
    }

    // ---- 並べ替え（だめな時は false で何も変えない）

    /** 動かす（マス目の数）。 */
    public boolean move(String id, int nx, int ny, float wPx, float hPx, float dens) {
        Item i = items.get(id);
        if (i == null || !i.shown) return false;
        Item c = i.copy();
        c.x = Math.max(0, Math.min(cols - c.w, nx));
        c.y = Math.max(0, Math.min(rows - c.h, ny));
        if (!fits(c, wPx, hPx, dens)) return false;
        i.x = c.x;
        i.y = c.y;
        return true;
    }

    /** 四隅のつまみで大きさを変える: corner 0＝左上・1＝右上・2＝左下・3＝右下。新しい角の位置（マス目）を渡す。 */
    public boolean resize(String id, int corner, int cx, int cy, float wPx, float hPx, float dens) {
        Item i = items.get(id);
        if (i == null || !i.shown) return false;
        int x0 = i.x, y0 = i.y, x1 = i.x + i.w, y1 = i.y + i.h;
        cx = Math.max(0, Math.min(cols, cx));
        cy = Math.max(0, Math.min(rows, cy));
        if (corner == 0 || corner == 2) x0 = cx; else x1 = cx;
        if (corner == 0 || corner == 1) y0 = cy; else y1 = cy;
        Item c = i.copy();
        c.x = x0;
        c.y = y0;
        c.w = x1 - x0;
        c.h = y1 - y0;
        if (!fits(c, wPx, hPx, dens)) return false;
        i.x = c.x;
        i.y = c.y;
        i.w = c.w;
        i.h = c.h;
        return true;
    }

    /** 隠す（⚙ と様子の丸は隠せない）。 */
    public boolean hide(String id) {
        Item i = items.get(id);
        if (i == null || GEAR.equals(id) || STATUS.equals(id)) return false;
        i.shown = false;
        return true;
    }

    /** 出す。元の場所が空いていなければ空いている所を探す（無ければ false）。 */
    public boolean show(String id, float wPx, float hPx, float dens) {
        Item i = items.get(id);
        if (i == null || i.shown) return false;
        Item c = i.copy();
        c.shown = true;
        c.w = Math.max(c.w, minW(id, wPx, dens));
        c.h = Math.max(c.h, minH(id, hPx, dens));
        if (!fits(c, wPx, hPx, dens)) {
            boolean found = false;
            int[][] sizes = {{c.w, c.h}, {minW(id, wPx, dens), minH(id, hPx, dens)}};
            for (int[] sz : sizes) {
                c.w = sz[0];
                c.h = sz[1];
                for (int y = 0; y + c.h <= rows && !found; y++) {
                    for (int x = 0; x + c.w <= cols && !found; x++) {
                        c.x = x;
                        c.y = y;
                        found = fits(c, wPx, hPx, dens);
                    }
                }
                if (found) break;
            }
            if (!found) return false;
        }
        i.x = c.x;
        i.y = c.y;
        i.w = c.w;
        i.h = c.h;
        i.shown = true;
        return true;
    }

    /**
     * どかして置く。
     * 置いた先に重なる物（どかす物）は、形（大きさ）を保ったまま、動かした物が空けた場所へ移る（入れ替え）。
     * どかす物が幾つでも、互いの位置関係を保ったまま空いた場所へ平行に移す＝右のボタンの塊はそのまま左へ。
     * そこに入らない物は近い空きへ。どこにも入らない時だけ断る。
     * @return null＝置けた。だめなら入らなかった部品の id（動かした物そのものが置けない時はその id）。何も変えない。
     */
    public String place(String id, int nx, int ny, float wPx, float hPx, float dens) {
        Item i = items.get(id);
        return i == null ? id : place(id, nx, ny, i.x, i.y, wPx, hPx, dens);
    }

    /**
     * fromX・fromY＝なぞり始めた場所（並べ替えでは途中まで動いてから重なる所で止まる＝空けた場所は始めた場所）。
     * 始めた場所は、途中で動いた分だけ空いている（ほかの物は入っていない）。
     */
    public String place(String id, int nx, int ny, int fromX, int fromY, float wPx, float hPx, float dens) {
        Item i = items.get(id);
        if (i == null || !i.shown) return id;
        Layout t = copy();
        Item m = t.items.get(id);
        int ox = fromX, oy = fromY;
        m.x = Math.max(0, Math.min(cols - m.w, nx));
        m.y = Math.max(0, Math.min(rows - m.h, ny));
        if (t.itemOk(m, wPx, hPx, dens) != null) return id;
        List<Item> moved = new ArrayList<>();
        for (Item o : t.items.values()) {
            if (o.shown && o != m && o.hits(m)) moved.add(o);
        }
        // まず塊ごと同じだけずらす（入れ替えの量に一番近いずらし）＝塊の中の並びと間をそのまま保つ
        lastWay = -1;
        if (moved.isEmpty() || t.shiftGroup(moved, ox - m.x, oy - m.y, wPx, hPx, dens)) {   // 重なる物が無い＝そのまま置ける
            if (t.check(wPx, hPx, dens) != null) return id;
            items.clear();
            items.putAll(t.items);
            lastWay = 0;
            return null;
        }
        // 塊ごとでは入らない＝どかす物を1つずつ空いた場所へ。置く順で入る・入らないが変わる＝
        // 大きい物から・並べる順・（5つまでなら）全部の順を試し、どれかで入れば置く。
        List<List<String>> orders = new ArrayList<>();
        List<String> ids = new ArrayList<>();
        for (Item o : moved) ids.add(o.id);
        List<String> big = new ArrayList<>(ids);
        java.util.Collections.sort(big, new java.util.Comparator<String>() {
            public int compare(String a, String b) {
                Item x = items.get(a), y = items.get(b);
                return Integer.compare(y.w * y.h, x.w * x.h);
            }
        });
        orders.add(big);
        if (ids.size() <= 5) perms(ids, new ArrayList<String>(), orders);   // 並べる順もこの中にある
        else orders.add(ids);
        String firstBad = null;
        // 置き方は2つ: 動かした物との位置関係を保つ所に一番近い空き → だめなら左上から詰める
        for (int way = 0; way < 2; way++) for (List<String> order : orders) {
            Layout u = t.copy();
            Item um = u.items.get(id);
            for (String oid : order) u.items.get(oid).shown = false;
            String bad = null;
            for (String oid : order) {
                Item o = u.items.get(oid);
                int px = way == 0 ? ox + (o.x - um.x) : 0, py = way == 0 ? oy + (o.y - um.y) : 0;
                o.shown = true;
                if (!u.nearest(o, px, py, wPx, hPx, dens)) {
                    bad = oid;
                    break;
                }
            }
            if (bad == null && u.check(wPx, hPx, dens) == null) {   // 念のため（重なり・下限・⚙・丸）
                items.clear();
                items.putAll(u.items);
                lastWay = 1;
                return null;
            }
            if (firstBad == null) firstBad = bad == null ? id : bad;
        }
        return firstBad;
    }

    private static void perms(List<String> rest, List<String> head, List<List<String>> out) {
        if (rest.isEmpty()) {
            out.add(head);
            return;
        }
        for (int k = 0; k < rest.size(); k++) {
            List<String> r = new ArrayList<>(rest), hd = new ArrayList<>(head);
            hd.add(r.remove(k));
            perms(r, hd, out);
        }
    }

    // ---- 1.9: クリックのボタンをしまう

    /** クリックのボタン（パネルで叩く＝左・2本で叩く＝右・2回叩いて引く＝押したまま、ができる）。Enter・Tab 等のキーはしまわない。 */
    public static final String[] CLICKS = {"left", "hold", "right"};

    /** クリックのボタンが全部隠れているか。 */
    public boolean clicksHidden() {
        for (String id : CLICKS) if (items.get(id).shown) return false;
        return true;
    }

    /**
     * しまう: 3つを隠し、ほかのボタンを上へ詰める。空いた分は、パネル（と帯）を上へ広げる（縦の最初の並び）か、
     * パネルが広がれない時はボタンの段を高くして使う（横の最初の並び＝パネルは縦いっぱい）。決まり（重なり・下限・⚙・丸）を破るなら隠すだけ。
     */
    public void hideClicks(float wPx, float hPx, float dens) {
        for (String id : CLICKS) items.get(id).shown = false;
        Layout t = copy();
        t.compactUp();
        for (String id : new String[]{"pad", "strip"}) {   // パネルと帯を上へ広げる
            Item i = t.items.get(id);
            if (!i.shown) continue;
            while (i.y > 0) {
                i.y--;
                i.h++;
                if (!t.fits(i, wPx, hPx, dens)) {
                    i.y++;
                    i.h--;
                    break;
                }
            }
        }
        t.stretchRows(wPx, hPx, dens);
        if (t.check(wPx, hPx, dens) == null) {
            items.clear();
            items.putAll(t.items);
        }
    }

    /** パネルと帯でない物を、上から順に入る所まで上へ詰める。 */
    private void compactUp() {
        List<Item> l = new ArrayList<>();
        for (Item i : items.values()) if (i.shown && !isPadSide(i.id)) l.add(i);
        java.util.Collections.sort(l, new java.util.Comparator<Item>() {
            public int compare(Item a, Item b) {
                return Integer.compare(a.y, b.y);
            }
        });
        for (Item i : l) {
            while (i.y > 0) {
                i.y--;
                if (hitsAny(i)) {
                    i.y++;
                    break;
                }
            }
        }
    }

    /** ボタンの下に余った段を、ボタンの段（一番上の段＝丸・⚙ は除く）に等しく分ける。 */
    private void stretchRows(float wPx, float hPx, float dens) {
        List<Item> l = new ArrayList<>();
        int bottom = 0, top = rows;
        for (Item i : items.values()) {
            if (!i.shown || isPadSide(i.id)) continue;
            l.add(i);
            bottom = Math.max(bottom, i.y + i.h);
            top = Math.min(top, i.y);
        }
        // 下に空きがあるか（パネル・帯がその x の下に無い所だけ）
        int gap = rows - bottom;
        if (gap <= 0 || l.isEmpty()) return;
        for (Item i : items.values()) {
            if (!i.shown || !isPadSide(i.id)) continue;
            for (Item b : l) if (i.x < b.x + b.w && b.x < i.x + i.w && i.y >= bottom) return;   // 下にパネルがある＝広げない
        }
        java.util.TreeSet<Integer> ys = new java.util.TreeSet<>();
        for (Item i : l) if (i.y != top) ys.add(i.y);
        if (ys.isEmpty()) return;
        int e = gap / ys.size();
        if (e <= 0) return;
        List<Integer> order = new ArrayList<>(ys);
        Layout t = copy();
        for (Item i : t.items.values()) {
            if (!i.shown || isPadSide(i.id) || i.y == top) continue;
            int k = order.indexOf(i.y);
            i.y += k * e;
            i.h += e;
        }
        if (t.check(wPx, hPx, dens) == null) {
            items.clear();
            items.putAll(t.items);
        }
    }

    private static boolean isPadSide(String id) {
        return id.equals("pad") || id.equals("strip");
    }

    private boolean hitsAny(Item c) {
        if (c.y < 0) return true;
        for (Item o : items.values()) if (o.shown && o != c && !o.id.equals(c.id) && c.hits(o)) return true;
        return false;
    }

    private int lastWay = -1;

    /** 最後の place がどの道で置いたか（0＝塊ごと・1＝1つずつ・-1＝置けなかった）。試験用。 */
    public int lastPlaceWay() {
        return lastWay;
    }

    /** 塊を (wx, wy) に一番近い同じずらしで動かす（全部が入る所）。無ければ何も変えず false。 */
    private boolean shiftGroup(List<Item> g, int wx, int wy, float wPx, float hPx, float dens) {
        int[] ox = new int[g.size()], oy = new int[g.size()];
        for (int k = 0; k < g.size(); k++) {
            ox[k] = g.get(k).x;
            oy[k] = g.get(k).y;
            g.get(k).shown = false;
        }
        int bx = 0, by = 0;
        long best = Long.MAX_VALUE;
        for (int dy = -rows; dy <= rows; dy++) {
            for (int dx = -cols; dx <= cols; dx++) {
                long ex = dx - wx, ey = dy - wy, dd = ex * ex + ey * ey;
                if (dd >= best) continue;
                boolean ok = true;
                for (int k = 0; k < g.size() && ok; k++) {
                    Item o = g.get(k);
                    o.x = ox[k] + dx;
                    o.y = oy[k] + dy;
                    ok = fits(o, wPx, hPx, dens);   // 塊の中どうしは同じずらしなので重ならない（隠してあるので見ない）
                }
                if (ok) {
                    best = dd;
                    bx = dx;
                    by = dy;
                }
            }
        }
        for (int k = 0; k < g.size(); k++) {
            Item o = g.get(k);
            o.shown = true;
            o.x = best == Long.MAX_VALUE ? ox[k] : ox[k] + bx;
            o.y = best == Long.MAX_VALUE ? oy[k] : oy[k] + by;
        }
        return best != Long.MAX_VALUE;
    }

    /** o を (px, py) に一番近い入る所へ（大きさは変えない）。無ければ false。 */
    private boolean nearest(Item o, int px, int py, float wPx, float hPx, float dens) {
        int bx = -1, by = -1;
        long best = Long.MAX_VALUE;
        for (int y = 0; y + o.h <= rows; y++) {
            for (int x = 0; x + o.w <= cols; x++) {
                long dx = x - px, dy = y - py, dd = dx * dx + dy * dy;
                if (dd >= best) continue;
                o.x = x;
                o.y = y;
                if (fits(o, wPx, hPx, dens)) {
                    best = dd;
                    bx = x;
                    by = y;
                }
            }
        }
        if (bx < 0) return false;
        o.x = bx;
        o.y = by;
        return true;
    }

    /**
     * 左右を入れ替える（1.5・＝鏡写しはやめた）。
     * 1.8（「2回押しても元に戻らない」）: パネル・スクロールの帯・ボタン（その他全部）を**3つの塊**にし、x の順に並んだ塊の順番を逆にする。
     * 各塊の中の並びと形、塊の間の隙間は保つ＝2回で必ず元に戻る。横の最初の並び（ボタン・帯・パネル）からの1回目は「パネル・帯・ボタン」。
     * 塊が左右に並んでいない（x の範囲が重なる＝縦の最初の並び等）・入れ替えると重なる／はみ出す時は何も変えず、訳を返す。null＝入れ替えた。
     * 隠した物は動かさない（出す時に空きを探す）。
     */
    public String swapSides(float wPx, float hPx, float dens) {
        Layout t = copy();
        String why = t.reverseBlocks(wPx, hPx, dens);
        if (why != null) return why;
        items.clear();
        items.putAll(t.items);
        return null;
    }

    private String reverseBlocks(float wPx, float hPx, float dens) {
        List<List<Item>> blocks = new ArrayList<>();
        List<Item> pad = new ArrayList<>(), strip = new ArrayList<>(), rest = new ArrayList<>();
        for (Item i : items.values()) {
            if (!i.shown) continue;
            (i.id.equals("pad") ? pad : i.id.equals("strip") ? strip : rest).add(i);
        }
        for (List<Item> b : java.util.Arrays.asList(pad, strip, rest)) if (!b.isEmpty()) blocks.add(b);
        if (blocks.size() < 2) return Msg.t("lay.swap_none");
        final int[][] span = new int[blocks.size()][];
        for (int k = 0; k < blocks.size(); k++) {
            int x0 = cols, x1 = 0;
            for (Item i : blocks.get(k)) {
                x0 = Math.min(x0, i.x);
                x1 = Math.max(x1, i.x + i.w);
            }
            span[k] = new int[]{x0, x1, k};
        }
        java.util.Arrays.sort(span, new java.util.Comparator<int[]>() {
            public int compare(int[] a, int[] b) {
                return Integer.compare(a[0], b[0]);
            }
        });
        // x の範囲が重なる塊は1つにまとめる（帯をパネルの上・下に置いた並び等）。まとめた後で2つ以上なら逆の順にする。
        List<int[]> groups = new ArrayList<>();        // {x0, x1}
        List<List<Item>> members = new ArrayList<>();
        for (int[] s : span) {
            int g = groups.size() - 1;
            if (g >= 0 && s[0] < groups.get(g)[1]) {
                groups.get(g)[1] = Math.max(groups.get(g)[1], s[1]);
                members.get(g).addAll(blocks.get(s[2]));
            } else {
                groups.add(new int[]{s[0], s[1]});
                members.add(new ArrayList<>(blocks.get(s[2])));
            }
        }
        if (groups.size() < 2) return Msg.t("lay.swap_notsplit");
        // 逆の順に左から詰める（左端は同じ・隙間は逆の順に）
        int x = groups.get(0)[0];
        for (int k = groups.size() - 1; k >= 0; k--) {
            int dx = x - groups.get(k)[0];
            for (Item i : members.get(k)) i.x += dx;
            x += groups.get(k)[1] - groups.get(k)[0];
            if (k > 0) x += groups.get(k)[0] - groups.get(k - 1)[1];   // この塊と左隣の間の隙間
        }
        return check(wPx, hPx, dens) == null ? null : Msg.t("lay.swap_overlap");
    }

    /** 部品の場所（px・使える範囲の左上から）: {左, 上, 右, 下}。 */
    public int[] px(String id, float wPx, float hPx) {
        Item i = items.get(id);
        float cw = wPx / cols, ch = hPx / rows;
        return new int[]{Math.round(i.x * cw), Math.round(i.y * ch), Math.round((i.x + i.w) * cw), Math.round((i.y + i.h) * ch)};
    }

    // ---- 文字の欄の右の端の中の「/」・📎 を縦に重ねて 1 列に（横に 2 つ並べると打てる幅が 3 割減った）。

    /**
     * 欄の右の余白（px）。ボタンが 1 つも出ていない時は元の余白（base）だけ＝打てる幅を取らない。
     * 出ている時は 端の空き（edge）・列の幅（col）・字との間（edge）。
     */
    public static int toolPad(int shown, int base, int edge, int col) {
        return shown <= 0 ? base : Math.max(base, edge + col + edge);
    }

    /**
     * 欄の右の端の中の列にボタンを上から並べる（欄の中の座標・px）。on[i] が偽のボタンは null。
     * 右の空きは side・上の空きは vTop・下の空きは vBottom（2 段の帯＝真下が ⏎・Ctrl⏎ の時は広く取る）。
     * 出ているボタンが 2 つなら縦に半分ずつ（間 gap）・1 つなら 1 つ。高さは maxH まで・minH より小さくしない（低い欄では列が上下の空きへはみ出す）。
     * 列は空きを除いた所の縦の真ん中。返す物はボタンごとの {左, 上, 幅, 高さ}。
     */
    public static int[][] toolCol(int fw, int fh, boolean[] on, int col, int side, int vTop, int vBottom, int gap, int maxH, int minH) {
        int[][] r = new int[on.length][];
        int n = 0;
        for (boolean b : on) if (b) n++;
        if (n == 0) return r;
        int inner = fh - vTop - vBottom;
        int bh = Math.max(Math.max(1, minH), Math.min(maxH, (inner - (n - 1) * gap) / n));
        int total = n * bh + (n - 1) * gap;
        int x = fw - side - col, y = vTop + (inner - total) / 2;
        for (int i = 0; i < on.length; i++) {
            if (!on[i]) continue;
            r[i] = new int[]{x, y, col, bh};
            y += bh + gap;
        }
        return r;
    }
}
