package io.github.kobaaiapps.waai;

import android.app.Activity;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;

import java.nio.charset.StandardCharsets;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.PcStore;
import io.github.kobaaiapps.waai.core.Proto;

/**
 * 2台目からの PC の鍵を受け取る（スマホを USB に挿した PC の pc_remote.py pair-import が adb shell -T の標準入力で送る）。
 * 動作の名前を今の pair（io.github.kobaaiapps.waai.PAIR）と分けた＝古いスマホはこの名前を受けない（結果 0＝失敗で止まる）＝
 * 1台目の PC の鍵（"pair" の設定）を上書きしない。DUMP の許しを持つ送り手（adb の shell）からだけ届く（manifest）。
 * 受け取る物: host（PC の id・[a-z0-9-]・main は不可）・label（短い名前・base64url）・dev（このスマホの名前）・key・port・pin・
 * pc（PC の網の住所・無くてよい）・ts（PC の Tailscale の住所・無くてよい）。形が違えば何も書かずに断る（結果 0）。
 */
public final class PairPcReceiver extends BroadcastReceiver {
    static final String PREFS = "pcs";
    static final String KEY_LIST = "list";

    @Override
    public void onReceive(Context c, Intent i) {
        String host = i.getStringExtra("host");
        String label = null;
        try {
            String b = i.getStringExtra("label");
            label = b == null ? null : new String(Base64.getUrlDecoder().decode(b), StandardCharsets.UTF_8);
        } catch (IllegalArgumentException e) {
            label = null;
        }
        String pc = i.getStringExtra("pc"), ts = i.getStringExtra("ts");
        PcStore.Pc p = new PcStore.Pc(host, label, i.getStringExtra("dev"), i.getStringExtra("key"), i.getIntExtra("port", 0),
                i.getStringExtra("pin"), pc, ts, null);
        if (!PcStore.valid(p) || (pc != null && !Proto.validIp(pc)) || (ts != null && !Proto.validIp(ts))) {
            setResultCode(0);
            setResultData("bad");
            return;
        }
        SharedPreferences sp = c.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
        SharedPreferences main = c.getSharedPreferences(PairReceiver.PREFS, Context.MODE_PRIVATE);
        // usb＝サーバーが USB の先から自動で登録した（UsbHelloReceiver が「none」と答えた後）。カードを書いた後に USB の先の印も書く
        boolean usb = i.getBooleanExtra("usb", false);
        String usbId;
        boolean fresh;
        synchronized (PcStore.LOCK) {   // 住所を覚える・⚙ で消すと重なっても片方を失わない
            List<PcStore.Pc> now = PcStore.load(sp.getString(KEY_LIST, null));
            PcStore.Pc old = PcStore.find(now, host);
            if (old != null && old.addrs != null) p = p.withAddrs(old.addrs);   // 知らせてもらった住所は残す（鍵を替えても PC は同じ）
            // 1台目と同じ PC（id か証明書の値が同じ）なら1台目を直す（その PC の pair-commit で1台目の鍵は替わる・USB の道を残す）
            PcStore.Main m = PairReceiver.load(main);
            PcStore.Swap s = PcStore.importPc(m, now, p);
            if (s == null) {
                setResultCode(0);
                setResultData("full");
                return;
            }
            if (s.main != m) {
                String keptOld = main.getString(PairReceiver.KEY_OLD, null), keptDev = main.getString(PairReceiver.DEV_OLD, null);
                SharedPreferences.Editor e = main.edit();
                PairReceiver.put(e, s.main);
                // スマホの側の: その PC が pair-commit するまでは前の鍵が効く＝前の鍵と端末の名前も残す（接続ごとに交互に試す）。
                // -d: まだ新しい鍵で通っていない前の鍵がある（commit 前にもう一度 import した）なら、それを残す（PC が持つのはそちら）
                if (keptOld != null) {
                    e.putString(PairReceiver.KEY_OLD, keptOld);
                    if (keptDev != null) e.putString(PairReceiver.DEV_OLD, keptDev);
                    e.putLong(PairReceiver.KEY_OLD_AT, System.currentTimeMillis());   // 重-新: 新しい保留（10 分）はここから
                } else if (m.key != null && !m.key.equals(s.main.key)) {
                    e.putString(PairReceiver.KEY_OLD, m.key);
                    if (m.dev != null) e.putString(PairReceiver.DEV_OLD, m.dev);
                    e.putLong(PairReceiver.KEY_OLD_AT, System.currentTimeMillis());
                }
                if (!e.commit()) {
                    setResultCode(0);
                    setResultData("save");
                    return;
                }
            }
            if (!sp.edit().putString(KEY_LIST, PcStore.save(s.list)).commit()) {
                setResultCode(0);
                setResultData("save");
                return;
            }
            usbId = s.main != m ? PcStore.MAIN : host;   // 1台目と同じ PC なら 1台目を直した
            fresh = old == null && s.main == m;          // 並びに無かった PC を足した（A4 の知らせ）
        }
        if (usb) {
            UsbHelloReceiver.mark(c, usbId);
            if (fresh) Notes.added(c, label);
        }
        setResultCode(Activity.RESULT_OK);
        setResultData("ok");
    }

    // ---- QR で連携した PC のカード（RemoteActivity の「QR で連携」から・PcStore.LOCK の中で）

    static PcStore.Pc qrPc(io.github.kobaaiapps.waai.core.QrPair.Offer o, String name, String key) {
        return new PcStore.Pc(o.host, o.label, name, key, o.port, o.pin, o.pc, o.ts, null);
    }

    /** カードを書けそうか（並びの空き）。null＝書ける・"full"。 */
    static String qrCanSave(Context c, io.github.kobaaiapps.waai.core.QrPair.Offer o) {
        synchronized (PcStore.LOCK) {
            PcStore.Main m = PairReceiver.load(c.getSharedPreferences(PairReceiver.PREFS, Context.MODE_PRIVATE));
            List<PcStore.Pc> now = PcStore.load(c.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY_LIST, null));
            return PcStore.qrPut(m, now, qrPc(o, "probe", io.github.kobaaiapps.waai.core.QrPair.newKey(new java.security.SecureRandom()))) == null
                    ? "full" : null;
        }
    }

    /** カードを書く。→ "main"（1台目にした・1台目を直した）・"main-btlost"（同じ・決めていた Bluetooth の相手は無くなった）・"pc"（2台目へ）・null（書けなかった）。 */
    static String qrSave(Context c, io.github.kobaaiapps.waai.core.QrPair.Offer o, String name, String key) {
        SharedPreferences sp = c.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
        SharedPreferences main = c.getSharedPreferences(PairReceiver.PREFS, Context.MODE_PRIVATE);
        synchronized (PcStore.LOCK) {
            List<PcStore.Pc> now = PcStore.load(sp.getString(KEY_LIST, null));
            PcStore.Pc p = qrPc(o, name, key);
            PcStore.Pc old = PcStore.find(now, o.host);
            if (old != null && old.addrs != null && old.pin.equals(o.pin)) p = p.withAddrs(old.addrs);   // 知らせてもらった住所は残す（同じ証明書の時だけ）
            PcStore.Main m = PairReceiver.load(main);
            PcStore.Swap s = PcStore.qrPut(m, now, p);
            if (s == null) return null;
            if (s.main != m) {
                SharedPreferences.Editor e = main.edit();
                PairReceiver.put(e, s.main);   // 前の鍵の控え（KEY_OLD）は置かない＝PC はもう本採用（pair-import と違う）
                if (!e.commit()) return null;
            }
            if (!PcStore.save(s.list).equals(PcStore.save(now)) && !sp.edit().putString(KEY_LIST, PcStore.save(s.list)).commit()) return null;
            return s.main == m ? "pc" : PcStore.btDropped(m, s.main) ? "main-btlost" : "main";
        }
    }
}
