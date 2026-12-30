package io.github.kobaaiapps.waai.core;

/**
 * どの道で送るかを決める（Android に頼らない・以前の8）。
 * - 自動: USB → Wi-Fi → Bluetooth の順。⚙ で1つに固定もできる。
 * - **切り替えは何も押していない時・最後に触って QUIET_MS 後だけ**（押したままを持ち越さない）。
 * - 今の道が FAIL_MS つながらなければ次の道へ。上の道が届く（試しにつないで届いた）なら上へ戻る。
 * - Wi-Fi と Bluetooth の行き来は、前の行き来から CROSS_MS は戻さない（行ったり来たりしない）。
 */
public final class Router {
    public enum Mode { AUTO, USB, WIFI, BT }

    public static final long QUIET_MS = 2000;
    public static final long FAIL_MS = 5000;
    /** Wi-Fi は早めに見切る（USB を抜くとスマホの Wi-Fi が戻る＝PC の Wi-Fi の口が閉じていると届かない）。 */
    public static final long WIFI_FAIL_MS = 6000;   // つなぎ 2 秒＋TLS 3 秒より長く（つながりかけを見切らない）
    /** Wi-Fi で一度もつながらずに降りたら、網が変わるまでこの間は Wi-Fi へ行かない（行ったり来たりで止まらない）。 */
    public static final long WIFI_BAD_MS = 10 * 60 * 1000;
    public static final long CROSS_MS = 10000;
    static final Out.Route[] ORDER = {Out.Route.USB, Out.Route.WIFI, Out.Route.BT};

    /** その時の様子（呼ぶ側が集める）。 */
    public static final class Status {
        public boolean up;            // 今の道で送れる
        public boolean held;          // 押したまま中
        public long lastTouch;        // 最後に触った時刻
        public boolean wifiOk;        // Wi-Fi の網があり PC の住所を知っている
        public boolean btOk;          // Bluetooth が使える（入・登録済み・相手が決まっている）
        public boolean usbProbe;      // 試しに USB の口へつないで届いた（今の道より上の時だけ見る）
        public boolean wifiProbe;
        public int wifiGen;           // Wi-Fi の網が替わると増える（替われば「Wi-Fi は届かない」を忘れる）
        public int netCount = 1;      // 網の道の候補の数（候補ごとに1回つなぎに行く＝見切りはその分待つ）
        /** 今の相手が PC（main）でない＝USB（adb reverse）と Bluetooth は PC へ届く道＝使わない（固定でも網の道）。 */
        public boolean otherPc;
        /** USB の先の PC が今の相手でない（null＝otherPc と同じ＝古い版: USB はいつも1台目）。 */
        public Boolean usbOther;
        /** Bluetooth の相手がこの PC に決まっていない（null＝otherPc と同じ）。相手は PC ごと。 */
        public Boolean btOther;
        /** 網の道が UP にならずに終えたつなぎの数（Link.misses・増えた数だけ見る）。候補を一巡しただけ増えたら見切る。 */
        public int netMisses;
    }

    // ---- 上の道の試しの間（RemoteService から移した＝時刻の表で試験できる）
    public static final long PROBE_MS = 15000, PROBE_MAX_MS = 300000;
    /** 上へ移って BOUNCE_MS の内に下へ戻った＝試しの間を倍に。上の道で STEADY_MS 続いたら戻す。 */
    public static final long BOUNCE_MS = 20000, STEADY_MS = 60000;
    /** USB から（戻りでなく）下りて USB_FAST_FOR_MS の間は、USB だけを USB_FAST_MS ごとに試す（挿し直したらすぐ USB へ戻る）。 */
    public static final long USB_FAST_MS = 3000, USB_FAST_FOR_MS = 60000;
    private long probeEvery = PROBE_MS;
    private long upgradedAt = Long.MIN_VALUE / 2, lastProbe = Long.MIN_VALUE / 2, lastUsbProbe = Long.MIN_VALUE / 2, usbLostAt = Long.MIN_VALUE / 2;
    // 網の道の見切り＝since を決めた時の Link.misses（missAt は数えた時の since）
    private long missAt = Long.MIN_VALUE;
    private int missBase, seenMisses;

    private Out.Route active;
    private long since;               // 今の道にしたか、今の道が切れた時刻
    private boolean wasUp;
    private boolean everUp;           // 今の道で一度でもつながった
    private long lastCross = Long.MIN_VALUE / 2;
    private long wifiBadUntil = Long.MIN_VALUE / 2;
    private int wifiBadGen;
    private String why = "";

    public Out.Route active() {
        return active;
    }

    /** 最後に道を替えた訳（logcat と丸の詳しくに出す）。 */
    public String why() {
        return why;
    }

    /** Wi-Fi を「届かない」として飛ばしている間か。 */
    public boolean wifiBad(long now, Status s) {
        return s.wifiGen == wifiBadGen && now < wifiBadUntil;
    }

    /** 今の道を忘れる（Bluetooth を切った時など＝次はまた USB から）。 */
    public void forget() {
        active = null;
    }

    /** 相手の PC を替えた＝前の PC で覚えた事（今の道・Wi-Fi の締め出し・行き来の時刻）を全部忘れる。 */
    public void reset() {
        active = null;
        since = 0;
        wasUp = everUp = false;
        lastCross = Long.MIN_VALUE / 2;
        wifiBadUntil = Long.MIN_VALUE / 2;
        probeEvery = PROBE_MS;   // 試しの間も前の PC の物を持ち越さない（前は RemoteService.switchPc が戻していた）
        upgradedAt = lastProbe = lastUsbProbe = usbLostAt = Long.MIN_VALUE / 2;
        missAt = Long.MIN_VALUE;
        why = Msg.t("rt.pc_changed");
    }

    /**
     * 道を替えた時に呼ぶ（was → want・RemoteService の道の切り替えから）。上へ移ってすぐ（BOUNCE_MS の内に）
     * 下へ戻った（届いたが鍵・証明書で断られる等）＝試しの間を倍に（最大 PROBE_MAX_MS・行ったり来たりしない）。
     * USB から戻りでなく下りた（抜いた）＝USB_FAST_FOR_MS の間は USB を速く試す。
     */
    public void moved(long now, Out.Route was, Out.Route want) {
        if (was == null || want == null || was == want) return;
        if (want.ordinal() < was.ordinal()) {
            upgradedAt = now;
            return;
        }
        boolean bounced = now - upgradedAt < BOUNCE_MS;
        if (bounced) probeEvery = Math.min(probeEvery * 2, PROBE_MAX_MS);
        if (was == Out.Route.USB) usbLostAt = bounced ? Long.MIN_VALUE / 2 : now;
    }

    /** 道が替わらなかった時に呼ぶ: 上へ移った道で STEADY_MS つながり続けた＝試しの間を戻す。 */
    public void steady(long now, boolean up) {
        if (up && upgradedAt != Long.MIN_VALUE / 2 && now - upgradedAt > STEADY_MS) {
            probeEvery = PROBE_MS;
            upgradedAt = Long.MIN_VALUE / 2;
        }
    }

    /** 普段の試し（USB と網の道）をする時か。 */
    public boolean probeDue(long now) {
        return now - lastProbe > probeEvery;
    }

    /** USB だけの速い試しをする時か（USB を抜いて USB_FAST_FOR_MS の間・USB_FAST_MS ごと）。 */
    public boolean usbFastDue(long now) {
        return now - usbLostAt < USB_FAST_FOR_MS && now - lastUsbProbe > USB_FAST_MS;
    }

    /** 試した（full＝普段の試し・false＝USB だけの速い試し＝普段の試しの時刻は動かさない）。 */
    public void probed(long now, boolean full) {
        lastUsbProbe = now;
        if (full) lastProbe = now;
    }

    /** 今の試しの間（ms・倍々の結果）。 */
    public long probeEvery() {
        return probeEvery;
    }

    boolean possible(Out.Route r, Status s) {
        return possible(r, s, Long.MIN_VALUE / 2);
    }

    /** USB の先が今の相手でないか。 */
    static boolean usbOther(Status s) {
        return s.usbOther != null ? s.usbOther : s.otherPc;
    }

    /** Bluetooth が今の相手へ届かないか。 */
    static boolean btOther(Status s) {
        return s.btOther != null ? s.btOther : s.otherPc;
    }

    /** その道は今の相手へ届かない（USB は USB の先の PC・Bluetooth は相手を決めた PC）。 */
    static boolean foreign(Out.Route r, Status s) {
        return r == Out.Route.USB ? usbOther(s) : r == Out.Route.BT && btOther(s);
    }

    boolean possible(Out.Route r, Status s, long now) {
        switch (r) {
            case USB: return !usbOther(s);
            case WIFI: return s.wifiOk && !wifiBad(now, s);
            default: return s.btOk && !btOther(s);
        }
    }

    static boolean isCross(Out.Route a, Out.Route b) {
        return a != null && b != null && a != Out.Route.USB && b != Out.Route.USB && a != b;
    }

    /** 道を決める（変わる時は呼ぶ側が前の道で全部離してから切り替える）。 */
    public Out.Route decide(long now, Mode mode, Status s) {
        seenMisses = s.netMisses;   // 道を替えた時（go）にその時の数を控える
        if (mode != Mode.AUTO) {
            Out.Route want = mode == Mode.USB ? Out.Route.USB : mode == Mode.WIFI ? Out.Route.WIFI : Out.Route.BT;
            // PC でない PC の時は、USB・Bluetooth の固定でも網の道（PC へ打たない）
            boolean away = foreign(want, s);   // USB は USB の先の PC の時は使える
            if (away) want = Out.Route.WIFI;
            if (want != active && (active == null || quiet(now, s) || !s.up)) go(want, now, away ? Msg.t("rt.fixed_away") : Msg.t("rt.fixed"));
            return active;
        }
        if (active == null) {
            for (Out.Route r : ORDER) {
                if (possible(r, s, now)) {
                    go(r, now, Msg.t("rt.start"));
                    break;
                }
            }
            if (active == null) go(usbOther(s) ? Out.Route.WIFI : Out.Route.USB, now, Msg.t("rt.start_noother"));
            return active;
        }
        if (foreign(active, s)) {   // 別の PC へ届く道のまま残らない（押していても替える）・USB は USB の先の PC なら残る
            go(Out.Route.WIFI, now, active == Out.Route.USB ? Msg.t("rt.usb_other") : Msg.t("rt.net_only"));
            return active;
        }
        if (s.up != wasUp) {
            wasUp = s.up;
            if (!s.up) since = now;   // 切れた時刻から数える
            else everUp = true;
        }
        if (s.wifiProbe && wifiBad(now, s)) wifiBadUntil = Long.MIN_VALUE / 2;   // 締め出し中でも試しで届いた＝PC の口が開いた
        if (!s.up && active == Out.Route.USB && s.wifiProbe && possible(Out.Route.WIFI, s, now)) return tryGo(Out.Route.WIFI, now, s, Msg.t("rt.wifi_reached"));
        if (s.up) {
            if (!quiet(now, s)) return active;
            // 上の道が届くなら上へ（USB が一番上）
            if (active != Out.Route.USB && s.usbProbe && possible(Out.Route.USB, s, now)) return tryGo(Out.Route.USB, now, s, Msg.t("rt.usb_reached"));
            if (active == Out.Route.BT && s.wifiOk && s.wifiProbe && !wifiBad(now, s)) return tryGo(Out.Route.WIFI, now, s, Msg.t("rt.wifi_reached"));
            return active;
        }
        // 今の道が切れている＝押したままは PC が離している＝触っていても次の道へ（前は触り続けると降りなかった）
        // 網の道は候補を一巡するまで見切らない（拠点の住所 → pair の住所 → Tailscale の順に1回ずつ）
        if (missAt != since) {   // 切れた時（since を決めた時）の網の道のつなぎ損ねの数を控える
            missAt = since;
            missBase = s.netMisses;
        }
        if (active == Out.Route.WIFI) {
            // 候補の数だけつなぎ損ねた（一巡した）なら WIFI_FAIL_MS で見切る（前は候補×6 秒を必ず待った＝
            // 速く断られる候補でも 18 秒）。一巡していなければ今まで通り WIFI_FAIL_MS×候補の数（最大 4）まで待つ
            int n = Math.max(1, Math.min(4, s.netCount));
            boolean round = s.netMisses - missBase >= n;
            if (now - since < WIFI_FAIL_MS || (!round && now - since < WIFI_FAIL_MS * n)) return active;
        } else if (now - since < FAIL_MS) {
            return active;
        }
        int i = indexOf(active);
        for (int k = 1; k < ORDER.length; k++) {
            Out.Route r = ORDER[(i + k) % ORDER.length];
            if (possible(r, s, now)) return tryGo(r, now, s, Msg.t("rt.down_s", "r", routeName(active), "s", String.valueOf((now - since) / 1000)));
        }
        since = now;   // ほかに道が無い＝今の道で待ち、しばらくしてまた見る
        return active;
    }

    static String routeName(Out.Route r) {
        return r == null ? Msg.t("terms.effort.none") : r == Out.Route.USB ? "USB" : r == Out.Route.WIFI ? "Wi-Fi" : "Bluetooth";
    }

    private Out.Route tryGo(Out.Route r, long now, Status s, String reason) {
        if (isCross(active, r) && now - lastCross < CROSS_MS) return active;
        // Wi-Fi で一度もつながらずに Bluetooth へ降りる＝網が替わるまでしばらく Wi-Fi へ行かない。
        // Bluetooth が無い（USB へ戻るしかない）時は締め出さない＝どこにもつながらない 10 分にしない
        if (active == Out.Route.WIFI && !everUp && r == Out.Route.BT) {
            wifiBadUntil = now + WIFI_BAD_MS;
            wifiBadGen = s.wifiGen;
            reason += Msg.t("rt.skip_wifi", "m", String.valueOf(WIFI_BAD_MS / 60000));
        }
        go(r, now, reason);
        return active;
    }

    private void go(Out.Route r, long now, String reason) {
        if (isCross(active, r)) lastCross = now;
        why = routeName(active) + " → " + routeName(r) + Msg.t("ra.in_paren", "s", reason);
        active = r;
        since = now;
        missAt = now;   // 新しい道のつなぎ損ねはここから数える
        missBase = seenMisses;
        wasUp = false;
        everUp = false;
    }

    private static boolean quiet(long now, Status s) {
        return !s.held && now - s.lastTouch >= QUIET_MS;
    }

    private static int indexOf(Out.Route r) {
        for (int i = 0; i < ORDER.length; i++) if (ORDER[i] == r) return i;
        return 0;
    }
}
