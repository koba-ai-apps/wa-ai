package io.github.kobaaiapps.waai.core;

import java.util.HashMap;
import java.util.Iterator;
import java.util.List;
import java.util.Map;

/**
 * 会話の一覧（sessions）とは別の行で来る、会話ごとの付け足し（Android に依らない・試験は OfflineTest）。
 * サーバーは接続ごとに、スマホが言った語（presence 1・keepalive 1・alias 1）へ、つないだ時は全部・以後は変わった分だけを送る。
 * 一覧は来るたびに作り直される＝ここが覚えて、一覧が来るたび・行が来るたびに会話のカードへ写す（{@link #apply}）。
 * <ul>
 * <li>{@code pres <lid> <on|off> <起こし直し> <rc>}（{@link Presence#pres}）→ {@link Conv.Item#presence}・{@code wake}・{@code noWake}・{@code rc}。</li>
 * <li>{@code ka <lid> <1|0|->}（{@link KeepAlive#ka}）→ {@link Conv.Item#keepalive}。</li>
 * <li>{@code al <lid> <b64url|->}（{@link Alias#al}）→ {@link Conv.Item#alias}。</li>
 * </ul>
 * 新しい接続・PC を替えた時は {@link #clear}（サーバーが送り直す）・一覧から消えた会話は {@link #retain} で捨てる。
 */
public final class ConvExt {
    private final Map<String, Presence.Line> pres = new HashMap<>();
    private final Map<String, Integer> ka = new HashMap<>();
    private final Map<String, String> alias = new HashMap<>();

    public synchronized void clear() {
        pres.clear();
        ka.clear();
        alias.clear();
    }

    public synchronized boolean put(Presence.Line l) {
        Presence.Line old = pres.put(l.lid, l);
        return old == null || old.on != l.on || old.rc != l.rc || !eq(old.why, l.why);
    }

    public synchronized boolean put(String lid, int state) {
        Integer old = ka.put(lid, state);
        return old == null || old != state;
    }

    /** alias が null＝呼び名が消えた。 */
    public synchronized boolean putAlias(String lid, String v) {
        String old = v == null ? alias.remove(lid) : alias.put(lid, v);
        return !eq(old, v);
    }

    private static boolean eq(String a, String b) {
        return a == null ? b == null : a.equals(b);
    }

    /** 一覧から消えた会話の分を捨てる。 */
    public synchronized void retain(List<Conv.Item> items) {
        java.util.Set<String> in = new java.util.HashSet<>();
        for (Conv.Item it : items) in.add(it.lid);
        for (Iterator<String> i = pres.keySet().iterator(); i.hasNext(); ) if (!in.contains(i.next())) i.remove();
        for (Iterator<String> i = ka.keySet().iterator(); i.hasNext(); ) if (!in.contains(i.next())) i.remove();
        for (Iterator<String> i = alias.keySet().iterator(); i.hasNext(); ) if (!in.contains(i.next())) i.remove();
    }

    /** 覚えている物を会話のカードへ写す（行が来ていない会話は印のまま・出さない・呼び名なし）。 */
    public synchronized void apply(List<Conv.Item> items) {
        if (items == null) return;
        for (Conv.Item it : items) {
            Presence.Line p = pres.get(it.lid);
            if (p != null) {
                it.presence = p.on ? Presence.ONLINE : Presence.OFFLINE;
                it.wake = !p.on && "wake".equals(p.why);
                it.noWake = !p.on && p.why != null && !"wake".equals(p.why) ? p.why : null;
                it.rc = p.rc;
            }
            Integer k = ka.get(it.lid);
            it.keepalive = k == null ? KeepAlive.NONE : k;
            it.alias = alias.get(it.lid);
        }
    }
}
