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
 * PC から鍵を受け取る（pc_remote.py pair が adb shell の標準入力で送る）。manifest で android.permission.DUMP を持つ送り手だけに絞ってある
 * ＝adb の shell からだけ届く。形が違えば何も書かずに断る（結果の番号 0）。
 * 受け取る物: dev（端末の名前）・key（鍵）・port・pin（PC の証明書の値＝TLS の固定）・pc（PC の拠点の住所・無ければ前のまま）・
 * bt（PC の Bluetooth の住所・無ければ前のまま）。
 * host（PC の id）・label（短い名前・base64url）も（以前のサーバーから・無ければ名前不明）。入れるのは「1台目」＝USB でも使う PC。
 * 新しい1台目と同じ PC の 2台目のカードは消す（その PC の鍵は替わった）・前の1台目が名前の分かる別の PC なら 2台目へ移す（PcStore.afterPair）。
 */
public final class PairReceiver extends BroadcastReceiver {
    static final String PREFS = "pair";

    @Override
    public void onReceive(Context c, Intent i) {
        String dev = i.getStringExtra("dev");
        String key = i.getStringExtra("key");
        String pin = i.getStringExtra("pin");
        String pc = i.getStringExtra("pc");
        String bt = i.getStringExtra("bt");
        String host = i.getStringExtra("host");
        String lb = i.getStringExtra("label");
        String label = null;
        if (lb != null) {
            try {
                label = new String(Base64.getUrlDecoder().decode(lb), StandardCharsets.UTF_8);
            } catch (IllegalArgumentException e) {
                label = "";   // 下で断る
            }
        }
        int port = i.getIntExtra("port", 0);
        if (!Proto.validName(dev) || Proto.unhex(key) == null || Proto.unhex(pin) == null || !Proto.validPort(port)
                || (pc != null && !Proto.validIp(pc)) || (bt != null && !Proto.validBt(bt))
                || (host != null && (!PcStore.HOST.matcher(host).matches() || PcStore.MAIN.equals(host)))
                || (label != null && !PcStore.validLabel(label))) {
            setResultCode(0);
            setResultData("bad");
            return;
        }
        SharedPreferences sp = c.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
        SharedPreferences pcs = c.getSharedPreferences(PairPcReceiver.PREFS, Context.MODE_PRIVATE);
        String said;   // 前の1台目がどうなったかを PC へ返す（ok moved <id>・ok dropped・ok same・ok）
        synchronized (PcStore.LOCK) {
            PcStore.Main old = load(sp);
            // 別の PC の pair が住所を言わなかった時は、前の PC の住所を残さない（PcStore.pairAddr）
            String addr = PcStore.pairAddr(old, new PcStore.Main(host, label, dev, key, port, pin, pc, null, null), pc);
            PcStore.Main neu = new PcStore.Main(host, label, dev, key, port, pin, addr, null, null);
            List<PcStore.Pc> list = PcStore.load(pcs.getString(PairPcReceiver.KEY_LIST, null));
            List<PcStore.Pc> next = PcStore.afterPair(old, neu, list, seen(c, list));
            SharedPreferences.Editor e = sp.edit();
            e.putString("dev", dev).putString("key", key).putInt("port", port).putString("pin", pin);
            e.remove("addrs");   // 前の PC が知らせた住所は捨てる（新しい PC がつながった時に知らせ直す）
            e.remove("ts");      // 2台目から1台目にした時の Tailscale の住所も
            dropOld(e);   // pair は1台目の鍵を入れ直す＝前の鍵は要らない
            if (pc != null) e.putString("pc", pc);
            else if (addr == null) e.remove("pc");
            // Bluetooth の相手は PC ごと（スマホの側の致1: 別の PC の相手は残さない・前の1台目の相手は afterPair でカードへ移る）
            String peer = PcStore.pairBt(old, neu, list, bt);
            if (peer != null) e.putString("bt", peer);
            else e.remove("bt");
            if (host != null) e.putString("host", host);
            else e.remove("host");
            if (label != null) e.putString("label", label);
            else e.remove("label");
            if (!e.commit()) {
                setResultCode(0);
                setResultData("save");
                return;
            }
            // 新規: 1台目はもう書いた＝ここで失敗を返すと PC が鍵を書かずに止まり、スマホと PC の鍵がずれる。並びを書けなくても ok（記録だけ）
            if (!PcStore.save(next).equals(PcStore.save(list)) && !pcs.edit().putString(PairPcReceiver.KEY_LIST, PcStore.save(next)).commit()) {
                android.util.Log.w("remote", "pair: 2台目の並びを書けなかった（1台目は入った）");
                next = list;
            }
            said = PcStore.pairSaid(old, neu, next);
        }
        setResultCode(Activity.RESULT_OK);
        setResultData(said);
    }

    /** 最後につながった時刻（ui の seen.main と seen.<id>）。 */
    static java.util.Map<String, Long> seen(Context c, List<PcStore.Pc> list) {
        SharedPreferences ui = c.getSharedPreferences("ui", Context.MODE_PRIVATE);
        java.util.Map<String, Long> m = new java.util.HashMap<>();
        m.put(PcStore.MAIN, ui.getLong("seen." + PcStore.MAIN, 0));
        for (PcStore.Pc p : list) m.put(p.id, ui.getLong("seen." + p.id, 0));
        return m;
    }

    /**
     * "pair" の設定から1台目の写し。重-新: 前の鍵があり、前の鍵で通った（新しい鍵ではまだ通っていない）間は、
     * 鍵と端末の名前は前の物（入れ替え・別の PC の pair で前の1台目をカードにする時に、生きている方を残す）。
     */
    static PcStore.Main load(SharedPreferences sp) {
        String key = sp.getString("key", null), dev = sp.getString("dev", null), old = sp.getString(KEY_OLD, null);
        if (old != null && "old".equals(sp.getString(KEY_OK, null))) {
            key = old;
            dev = sp.getString(DEV_OLD, dev);
        }
        return new PcStore.Main(sp.getString("host", null), sp.getString("label", null), dev, key,
                sp.getInt("port", 18777), sp.getString("pin", null), sp.getString("pc", null), sp.getString("ts", null), sp.getString("addrs", null),
                sp.getString("bt", null));
    }

    /** 1台目を書く（無い値は消す・Bluetooth の相手 bt も m の物に）。 */
    static void put(SharedPreferences.Editor e, PcStore.Main m) {
        String[][] kv = {{"host", m.host}, {"label", m.label}, {"dev", m.dev}, {"key", m.key}, {"pin", m.pin}, {"pc", m.pc}, {"ts", m.ts},
                {"addrs", m.addrs}, {"bt", m.bt}};
        for (String[] p : kv) {
            if (p[1] != null) e.putString(p[0], p[1]);
            else e.remove(p[0]);
        }
        if (m.has() && Proto.validPort(m.port)) e.putInt("port", m.port);
        else e.remove("port");
        dropOld(e);   // 前の鍵は pair-import（同じ PC）の時だけ PairPcReceiver が置き直す
    }

    /**
     * 1台目と同じ PC を pair-import した時の前の鍵と端末の名前（その PC が pair-commit するまでは前の鍵が効く）。
     * 接続ごとに新しい鍵と交互に試し（core/KeyTurn）、新しい鍵が通ったら消す（RemoteService.mainUp）。
     * KEY_OK＝"old"（前の鍵で通った）・KEY_OLD_AT＝import の時刻（重-新: commit が無いまま保留が捨てられたら前の鍵へ戻す）。
     */
    static final String KEY_OLD = "keyOld", DEV_OLD = "devOld", KEY_OK = "keyOk", KEY_OLD_AT = "keyOldAt";
    /** サーバーの保留（PENDING_S＝10 分）＋余り。これを過ぎて前の鍵で通ったら、新しい鍵はもう通らない。 */
    static final long KEY_OLD_GIVEUP_MS = 11 * 60 * 1000L;

    static SharedPreferences.Editor dropOld(SharedPreferences.Editor e) {
        return e.remove(KEY_OLD).remove(DEV_OLD).remove(KEY_OK).remove(KEY_OLD_AT);
    }
}
