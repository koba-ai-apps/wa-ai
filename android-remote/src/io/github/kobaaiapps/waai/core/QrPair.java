package io.github.kobaaiapps.waai.core;

import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;
import java.util.Base64;

/**
 * PC の画面の QR で連携する（Android に頼らない部分＝試験できる）。
 * QR の中身（pc_remote.qr_payload と同じ）: {@code KR1 <host> <label b64url> <dev> <仮の鍵 b64url> <port> <pin b64url> <pc|-> <ts|->}
 * 仮の鍵は「申し出の1回」にしか効かない（PC の keys.json に入らない）。本当の鍵はスマホがここで作り、TLS の中だけで渡す。
 */
public final class QrPair {
    private QrPair() {}

    public static final String MAGIC = "KR1";

    /** QR から読んだ申し出。 */
    public static final class Offer {
        public final String host, label, dev, keyHex, pin, pc, ts;
        public final int port;

        Offer(String host, String label, String dev, String keyHex, int port, String pin, String pc, String ts) {
            this.host = host;
            this.label = label;
            this.dev = dev;
            this.keyHex = keyHex;
            this.port = port;
            this.pin = pin;
            this.pc = pc;
            this.ts = ts;
        }
    }

    static String b64ToHex32(String s) {
        if (s == null || s.length() != 43) return null;
        try {
            byte[] b = Base64.getUrlDecoder().decode(s);
            return b.length == 32 ? Proto.hex(b) : null;
        } catch (IllegalArgumentException e) {
            return null;
        }
    }

    public static String hexToB64(String hex) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(Proto.unhex(hex));
    }

    /** QR の字 → 申し出（形が違えば null＝この手元の QR でない・壊れた）。 */
    public static Offer parse(String s) {
        if (s == null || s.length() > 400) return null;
        String[] p = s.split(" ", -1);
        if (p.length != 9 || !MAGIC.equals(p[0])) return null;
        String host = p[1];
        if (!PcStore.HOST.matcher(host).matches() || PcStore.MAIN.equals(host)) return null;
        String label;
        try {
            label = new String(Base64.getUrlDecoder().decode(p[2]), StandardCharsets.UTF_8);
        } catch (IllegalArgumentException e) {
            return null;
        }
        if (!PcStore.validLabel(label)) return null;
        String dev = p[3];
        if (!Proto.validName(dev)) return null;
        String key = b64ToHex32(p[4]);
        String pin = b64ToHex32(p[6]);
        if (key == null || pin == null) return null;
        int port;
        if (!p[5].matches("[0-9]{4,5}")) return null;
        port = Integer.parseInt(p[5]);
        if (!Proto.validPort(port)) return null;
        String pc = "-".equals(p[7]) ? null : p[7];
        String ts = "-".equals(p[8]) ? null : p[8];
        // つなぐ先は家・拠点の LAN と Tailscale の住所だけ（カメラに映った物は何でも入口になる＝外の住所へつながせない）
        if ((pc != null && !(Proto.validIp(pc) && Addrs.ourLan(pc)))   // 私たちの網は組む時の既定（Defaults）から
                || (ts != null && !(Proto.validIp(ts) && Addrs.tailnet(ts)))) return null;
        if (pc == null && ts == null) return null;   // つなぐ先が無い
        return new Offer(host, label, dev, key, port, pin, pc, ts);
    }

    /** 照らし番号（4 桁・0000〜9999）。 */
    public static String code(SecureRandom r) {
        return String.format(java.util.Locale.ROOT, "%04d", r.nextInt(10000));
    }

    /** 本当の鍵（32 バイトの 16 進）。 */
    public static String newKey(SecureRandom r) {
        byte[] b = new byte[32];
        r.nextBytes(b);
        return Proto.hex(b);
    }

    /** 機種名をサーバーへ（英数と少しの記号・24 字まで＝サーバーの clean_model と同じ決まり・base64url）。 */
    public static String model(String m) {
        String c = (m == null ? "" : m).replaceAll("[^A-Za-z0-9 ._+-]", "").trim();
        if (c.length() > 24) c = c.substring(0, 24).trim();
        if (c.isEmpty()) c = "Android";
        return Base64.getUrlEncoder().withoutPadding().encodeToString(c.getBytes(StandardCharsets.US_ASCII));
    }

    /** 申し出の1行（仮の鍵で署名）: dev seq t qrpair <本当の鍵> <番号> <機種名 b64>。 */
    public static String line(Offer o, String nonce, long seq, long t, String newKey, String code, String modelB64) {
        return Proto.line(Proto.unhex(o.keyHex), nonce, o.dev, seq, t, "qrpair " + newKey + " " + code + " " + modelB64);
    }

    /** サーバーの答え（本当の鍵で sign_reply）。"wait"・"ok <名前>"・"no"・null（署名が違う・読めない）。 */
    public static String reply(String newKey, String nonce, String line) {
        if (line == null) return null;
        int sp = line.lastIndexOf(' ');
        if (sp <= 0) return null;
        String body = line.substring(0, sp), mac = line.substring(sp + 1);
        String want = Proto.sign(Proto.unhex(newKey), "S\n" + nonce, body);
        if (!java.security.MessageDigest.isEqual(want.getBytes(StandardCharsets.US_ASCII), mac.getBytes(StandardCharsets.US_ASCII))) return null;
        if (body.equals("qrwait")) return "wait";
        if (body.equals("qrno")) return "no";
        if (body.equals("qrdone")) return "done";
        if (body.startsWith("qrok ") && Proto.validName(body.substring(5))) return "ok " + body.substring(5);
        return null;
    }

    /** サーバーとの1行ずつのやり取り（試験は偽の物）。readLine は待ちの時間を過ぎたら IOException・切れたら null。 */
    public interface Io {
        String readLine() throws java.io.IOException;

        void writeLine(String s) throws java.io.IOException;
    }

    /** 進み具合を画面へ（どれも呼ぶ側のスレッドで＝Android は主のスレッドへ回す）。 */
    public interface Ui {
        /** サーバーが名乗りを受けた＝ここで初めて番号を出す（(b)）。 */
        void showCode(String code);

        /** 名前が決まった＝カードを書けそうか（並びの空き）。null＝書ける・"full"。 */
        String canSave();

        /** PC が鍵を書いた（qrdone）＝カードを書く。null＝書けた・"save"＝書けなかった（PC には使われない鍵が残るだけ）。 */
        String save(String name, String keyHex);
    }

    /** 終わり方。 */
    public static final String DONE = "done", NO = "no", USED = "used", REFUSED = "refused", GONE = "gone", FULL = "full",
            NOT_SAVED = "notsaved", TIME = "time";

    /**
     * 申し出から終わりまで（つないで TLS の握手が済んだ後）。この中で失敗しても掛け直さない（同じ QR の2回目は申し出を潰す）。
     * 書く順: サーバーの qrok → スマホは空きを確かめて qrsaved → サーバーが keys.json に書いて qrdone → スマホがカードを書く
     * （スマホにだけカードが残る＝つながらないカード、を作らない。PC にだけ残る鍵は使われないだけ）。
     * → DONE・NOT_SAVED（PC は書いたがスマホが書けなかった）・FULL（並びが一杯）・NO（PC でやめた・番号違い・時間切れ）・
     * USED（別のスマホが先に使った）・REFUSED（サーバーが古い・QR が古い・形を断った）・GONE（切れた・答えが来ない）。
     */
    public static String run(Offer o, Io io, Ui ui, SecureRandom r, java.util.function.LongSupplier clock) throws java.io.IOException {
        return run(o, io, ui, r, clock, null);
    }

    /**
     * fixedCode が 4 桁数字ならその照らし番号を使う（一括連携で親端末と同じ番号を送る）。null / 空なら従来どおり乱数生成。
     */
    public static String run(Offer o, Io io, Ui ui, SecureRandom r, java.util.function.LongSupplier clock, String fixedCode) throws java.io.IOException {
        final String code;
        if (fixedCode == null || fixedCode.isEmpty()) {
            code = code(r);
        } else if (fixedCode.matches("[0-9]{4}")) {
            code = fixedCode;
        } else {
            throw new IllegalArgumentException("bad code");
        }
        String first = io.readLine();
        if (first == null || !first.startsWith("nonce ")) return GONE;
        String nonce = first.substring(6).trim();
        if (!nonce.matches("[0-9a-f]{8,64}")) return GONE;
        String k = newKey(r);
        io.writeLine(line(o, nonce, 1, clock.getAsLong(), k, code, model(android())));
        boolean shown = false;
        String name = null;
        while (true) {
            String l = io.readLine();
            if (l == null) return GONE;
            if (l.equals("ng used")) return USED;
            if (l.equals("ng time") && name == null) return TIME;   // スマホと PC の時計が 30 秒以上ずれている
            if (l.startsWith("ng")) return name != null ? GONE : REFUSED;
            String v = reply(k, nonce, l);
            if (v == null) continue;   // 知らない行は読み飛ばす
            if (v.equals("wait")) {
                if (!shown && name == null) {
                    shown = true;
                    ui.showCode(code);
                }
            } else if (v.equals("no")) {
                return NO;
            } else if (v.startsWith("ok ") && name == null && shown) {
                name = v.substring(3);
                String why = ui.canSave();
                long t = clock.getAsLong();   // 番号を打つ間に何十秒もたつ＝その時の時刻（サーバーの時刻のずれの許しは 30 秒）
                if (why != null) {
                    io.writeLine(Proto.line(Proto.unhex(k), nonce, name, 2, t, "qrnot full"));
                    return FULL;
                }
                io.writeLine(Proto.line(Proto.unhex(k), nonce, name, 2, t, "qrsaved"));
            } else if (v.equals("done") && name != null) {
                return ui.save(name, k) == null ? DONE : NOT_SAVED;
            }
        }
    }

    /** 機種名（Android の Build.MODEL・試験の時は空）。 */
    static String android() {
        try {
            return (String) Class.forName("android.os.Build").getField("MODEL").get(null);
        } catch (ReflectiveOperationException | RuntimeException e) {
            return "";
        }
    }

    /**
     * Camera2 の TextureView に映すプレビューを歪みなく center-crop する行列の成分 { preScaleX, preScaleY, rotateDeg, cropScale }。
     * Camera2 は TextureView へ自然向き（sensorDeg で回転済み）へ戻した画像を渡すため、回転角は -dispDeg のみを使う。
     */
    public static float[] previewTransform(int viewW, int viewH, int bufW, int bufH, int sensorDeg, int dispDeg) {
        if (viewW <= 0 || viewH <= 0 || bufW <= 0 || bufH <= 0) return new float[]{1f, 1f, 0f, 1f};
        int natW = (sensorDeg % 180 != 0) ? bufH : bufW;
        int natH = (sensorDeg % 180 != 0) ? bufW : bufH;
        float preScaleX = natW / (float) viewW;
        float preScaleY = natH / (float) viewH;
        float rotateDeg = -dispDeg;
        int dispW = (dispDeg % 180 != 0) ? natH : natW;
        int dispH = (dispDeg % 180 != 0) ? natW : natH;
        float cropScale = Math.max(viewW / (float) dispW, viewH / (float) dispH);
        return new float[]{preScaleX, preScaleY, rotateDeg, cropScale};
    }
}
