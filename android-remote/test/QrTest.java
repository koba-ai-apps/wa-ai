import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStreamWriter;
import java.io.Writer;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Deque;
import java.util.List;

import io.github.kobaaiapps.waai.core.PcStore;
import io.github.kobaaiapps.waai.core.Proto;
import io.github.kobaaiapps.waai.core.QrBulk;
import io.github.kobaaiapps.waai.core.QrPair;

/**
 * QR の連携（core/QrPair・PcStore.qrPut・pinClash）。引数に pc-remote のフォルダと python があれば、本物のサーバー（test/qr_peer.py）とも話す。
 *   java QrTest [<pc-remote> <python> <置き場>]
 */
public class QrTest {
    static int n;
    // 試験は組む時の既定（Defaults＝自分用の網）に頼らない＝探してよい網の頭を私用の網の偽の頭（10.0.x）へ差し替える（私たちの組み方の 2 つの網の時だけ・名前の順はそのまま）
    static {
        if (io.github.kobaaiapps.waai.core.Defaults.LAN_PREFIXES.length == 2) {
            io.github.kobaaiapps.waai.core.Defaults.LAN_PREFIXES[0] = "10.0.41.";
            io.github.kobaaiapps.waai.core.Defaults.LAN_PREFIXES[1] = "10.0.132.";
        }
    }
    static final String KEY0 = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
    // pc_remote.qr_payload の出力（形がサーバーとそろっているか）
    static final String P1 = "KR1 pc-bravo 5Yqg5bel qa1b2c3 AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8 18777 "
            + "q6urq6urq6urq6urq6urq6urq6urq6urq6urq6urq6s 10.0.41.6 100.127.255.108";
    static final String P2 = "KR1 pc-charlie 6Ieq5a6F q000001 AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8 18777 "
            + "zc3Nzc3Nzc3Nzc3Nzc3Nzc3Nzc3Nzc3Nzc3Nzc3Nzc0 - 100.127.255.21";

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static String rep(String c, int k) {
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < k; i++) b.append(c);
        return b.toString();
    }

    public static void main(String[] a) throws Exception {
        parse();
        store();
        session();
        bulk();
        previewTransform();
        if (a.length >= 3) real(a[0], a[1], a[2]);
        System.out.println("QrTest: " + n + " ok");
    }

    static void parse() {
        QrPair.Offer o = QrPair.parse(P1);
        ok(o != null, "受け口の形を読む");
        eq("pc-bravo", o.host, "id");
        eq("加工", o.label, "名前");
        eq("qa1b2c3", o.dev, "仮の名");
        eq(KEY0, o.keyHex, "仮の鍵");
        eq(18777, o.port, "番号");
        eq(rep("ab", 32), o.pin, "証明書の値");
        eq("10.0.41.6", o.pc, "LAN");
        eq("100.127.255.108", o.ts, "Tailscale");
        QrPair.Offer o2 = QrPair.parse(P2);
        eq(null, o2.pc, "- は無し");
        eq("自宅", o2.label, "名前 2");
        String[] bad = {
                null, "", P1.replace("KR1", "KR2"), P1 + " x", P1.replace(" 18777 ", " 80 "),
                P1.replace("10.0.41.6", "8.8.8.8"),            // 外の住所
                P1.replace("100.127.255.108", "10.0.0.1"),          // Tailscale でない
                P1.replace("pc-bravo", "main"), P1.replace("pc-bravo", "Bravo"),
                P1.replace("5Yqg5bel", "5Yqg5bel5Yqg5bel5Yqg"),  // 5 字の名前（加工加工加）
                P1.replace("qa1b2c3", "-bad"), P1.replace("AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8", "AAEC"),
                P2.replace("100.127.255.21", "-"),                  // つなぐ先が無い
        };
        for (String b : bad) eq(null, QrPair.parse(b), "断る: " + b);
        eq("WmVuRm9uZSA1", QrPair.model("ZenFone 5"), "機種名");
        eq(QrPair.model("Android"), QrPair.model("日本語"), "英数の無い機種名は Android");
    }

    static void previewTransform() {
        int[][] bufs = {{1280, 720}, {1280, 960}};
        int[][] views = {{780, 780}, {600, 400}, {400, 600}};
        int[] degs = {0, 90, 180, 270};
        for (int[] buf : bufs) {
            for (int[] vw : views) {
                for (int sDeg : degs) {
                    for (int dDeg : degs) {
                        float[] t = QrPair.previewTransform(vw[0], vw[1], buf[0], buf[1], sDeg, dDeg);
                        eq(4, t.length, "4成分");
                        eq((float) (-dDeg), t[2], "回転角は -dispDeg のみ");
                        int natW = (sDeg % 180 != 0) ? buf[1] : buf[0];
                        int natH = (sDeg % 180 != 0) ? buf[0] : buf[1];
                        int dispW = (dDeg % 180 != 0) ? natH : natW;
                        int dispH = (dDeg % 180 != 0) ? natW : natH;
                        // 映像上の等尺正方形ベクトル (vw/natW, 0), (0, vh/natH) に行列 S(crop)*R(rot)*S(pre) を適用し歪みゼロを検証
                        double rad = Math.toRadians(t[2]);
                        double cos = Math.cos(rad), sin = Math.sin(rad);
                        double vxX = (vw[0] / (double) natW) * t[0];
                        double vyY = (vw[1] / (double) natH) * t[1];
                        double wx1 = t[3] * (cos * vxX), wy1 = t[3] * (sin * vxX);
                        double wx2 = t[3] * (-sin * vyY), wy2 = t[3] * (cos * vyY);
                        double len1 = Math.hypot(wx1, wy1), len2 = Math.hypot(wx2, wy2);
                        double dot = wx1 * wx2 + wy1 * wy2;
                        ok(Math.abs(len1 - len2) < 1e-4, "歪みゼロ（縦横倍率一致） " + buf[0] + "x" + buf[1] + " v=" + vw[0] + "x" + vw[1] + " s=" + sDeg + " d=" + dDeg);
                        ok(Math.abs(dot) < 1e-4, "直交維持 " + sDeg + "/" + dDeg);
                        // center-crop（枠全体を隙間なく覆い、少なくとも一方が一致）
                        double outW = dispW * t[3], outH = dispH * t[3];
                        ok(outW >= vw[0] - 1e-2 && outH >= vw[1] - 1e-2, "枠を覆う");
                        ok(Math.abs(outW - vw[0]) < 1e-2 || Math.abs(outH - vw[1]) < 1e-2, "過不足ない center-crop");
                    }
                }
            }
        }
        float[] bad = QrPair.previewTransform(0, 100, 1280, 720, 90, 0);
        ok(bad[0] == 1f && bad[1] == 1f && bad[2] == 0f && bad[3] == 1f, "幅0のガード");
    }

    static PcStore.Pc pc(String id, String pin) {
        return new PcStore.Pc(id, id.substring(3, 5), "zen", rep("11", 32), 18777, pin, "10.0.41.6", null, null);
    }

    static void store() {
        String pa = rep("aa", 32), pb = rep("bb", 32);
        List<PcStore.Pc> none = new ArrayList<>();
        // 1台目が無い＝1台目に（並びの同じ PC のカードは外す）
        List<PcStore.Pc> l = PcStore.upsert(none, pc("pc-bravo", pa));
        PcStore.Swap s = PcStore.qrPut(PcStore.EMPTY, l, pc("pc-bravo", pa));
        eq("pc-bravo", s.main.host, "1台目に");
        eq(0, s.list.size(), "同じ PC の 2台目は外す");
        // 1台目がある・別の PC＝2台目へ
        PcStore.Main m = PcStore.Main.of(pc("pc-alpha", pb));
        s = PcStore.qrPut(m, none, pc("pc-bravo", pa));
        ok(s.main == m, "1台目はそのまま");
        eq("pc-bravo", s.list.get(0).id, "2台目へ");
        // 1台目と同じ PC＝1台目を直す
        PcStore.Pc again = new PcStore.Pc("pc-alpha", "開発", "zen2", rep("22", 32), 18777, pb, null, null, null);
        s = PcStore.qrPut(m, none, again);
        eq(rep("22", 32), s.main.key, "1台目の鍵を直す");
        eq("10.0.41.6", s.main.pc, "住所は前のまま");
        // 一杯
        List<PcStore.Pc> full = new ArrayList<>();
        for (int i = 0; i < PcStore.MAX_PCS; i++) full = PcStore.upsert(full, pc("pc" + i + "xx", rep(String.format("%02x", i), 32)));
        eq(null, PcStore.qrPut(m, full, pc("pc-bravo", pa)), "一杯");
        // 同じ id・違う証明書の値
        eq("al", PcStore.pinClash(m, none, "pc-alpha", pa), "1台目と同じ id・違う値");
        eq(null, PcStore.pinClash(m, none, "pc-alpha", pb), "同じ値");
        eq("br", PcStore.pinClash(PcStore.EMPTY, PcStore.upsert(none, pc("pc-bravo", pa)), "pc-bravo", pb), "2台目と同じ id・違う値");
        eq(null, PcStore.pinClash(m, none, "pc-charlie", pa), "知らない PC");
    }

    /** 偽のサーバー（行の決まりは pc_remote._qr_pair と同じ）。 */
    static final class Fake implements QrPair.Io {
        final Deque<String> in = new ArrayDeque<>();
        final List<String> out = new ArrayList<>();
        String nonce = "0123456789abcdef0123456789abcdef", k;
        final String mode;

        Fake(String mode) {
            this.mode = mode;
            in.add("nonce " + nonce);
        }

        String signed(String body) {
            return body + " " + Proto.sign(Proto.unhex(k), "S\n" + nonce, body);
        }

        public String readLine() {
            return in.poll();
        }

        public void writeLine(String s) {
            out.add(s);
            String[] p = s.split(" ");
            if (p[3].equals("qrpair")) {
                String body = s.substring(0, s.lastIndexOf(' '));
                ok(Proto.sign(Proto.unhex(KEY0), nonce, body).equals(p[p.length - 1]), "仮の鍵で署名");
                k = p[4];
                ok(!k.equals(KEY0) && k.matches("[0-9a-f]{64}"), "本当の鍵は新しい");
                if (mode.equals("used")) {
                    in.add("ng used");
                    return;
                }
                if (mode.equals("old")) {
                    in.add("ng form");
                    return;
                }
                if (mode.equals("time")) {
                    in.add("ng time");
                    return;
                }
                in.add("caps x y");   // 知らない行は読み飛ばす
                in.add("qrwait " + rep("0", 64));   // 印の違う行も読み飛ばす
                in.add(signed("qrwait"));
                in.add(signed("qrwait"));
                in.add(mode.equals("no") ? signed("qrno") : signed("qrok zenfone-5"));
            } else if (p[3].equals("qrsaved")) {
                ok(p[0].equals("zenfone-5") && Proto.sign(Proto.unhex(k), nonce, s.substring(0, s.lastIndexOf(' '))).equals(p[4]),
                        "qrsaved は本当の名前と鍵で");
                if (!mode.equals("noack")) in.add(signed("qrdone"));
            }
        }
    }

    static final class Rec implements QrPair.Ui {
        final List<String> ev = new ArrayList<>();
        String can, saveWhy;

        public void showCode(String code) {
            ok(code.matches("[0-9]{4}"), "4 桁");
            ev.add("code");
        }

        public String canSave() {
            ev.add("can");
            return can;
        }

        public String save(String name, String key) {
            ok(key.matches("[0-9a-f]{64}") && !key.equals(KEY0), "書くのは本当の鍵");
            ev.add("save " + name);
            return saveWhy;
        }
    }

    static void session() throws IOException {
        QrPair.Offer o = QrPair.parse(P1);
        SecureRandom r = new SecureRandom();
        Fake f = new Fake("ok");
        Rec u = new Rec();
        eq(QrPair.DONE, QrPair.run(o, f, u, r, System::currentTimeMillis), "ふつう");
        eq(Arrays.asList("code", "can", "save zenfone-5"), u.ev, "番号は qrwait の後に1回・書くのは qrdone の後");
        eq(2, f.out.size(), "qrpair と qrsaved");

        u = new Rec();
        eq(QrPair.NO, QrPair.run(o, new Fake("no"), u, r, System::currentTimeMillis), "PC でやめた");
        eq(Arrays.asList("code"), u.ev, "書かない");

        u = new Rec();
        eq(QrPair.GONE, QrPair.run(o, new Fake("noack"), u, r, System::currentTimeMillis), "qrdone が来ない");
        eq(Arrays.asList("code", "can"), u.ev, "PC が書いた知らせが無ければ電話も書かない");

        u = new Rec();
        u.can = "full";
        f = new Fake("ok");
        eq(QrPair.FULL, QrPair.run(o, f, u, r, System::currentTimeMillis), "一杯");
        ok(f.out.get(1).contains(" qrnot full "), "qrnot full を送る");

        u = new Rec();
        u.saveWhy = "save";
        eq(QrPair.NOT_SAVED, QrPair.run(o, new Fake("ok"), u, r, System::currentTimeMillis), "書けなかった");
        eq(QrPair.USED, QrPair.run(o, new Fake("used"), new Rec(), r, System::currentTimeMillis), "使われた");
        eq(QrPair.REFUSED, QrPair.run(o, new Fake("old"), new Rec(), r, System::currentTimeMillis), "古い受け口");
        eq(QrPair.TIME, QrPair.run(o, new Fake("time"), new Rec(), r, System::currentTimeMillis), "時計のずれ（監査 軽微9）");

        // 6引数版（固定 4 桁照らし番号）
        Fake fFix = new Fake("ok");
        final String[] gotCode = {null};
        QrPair.Ui uFix = new QrPair.Ui() {
            public void showCode(String code) { gotCode[0] = code; }
            public String canSave() { return null; }
            public String save(String name, String key) { return null; }
        };
        eq(QrPair.DONE, QrPair.run(o, fFix, uFix, r, System::currentTimeMillis, "4242"), "固定コード成功");
        eq("4242", gotCode[0], "指定の 4 桁を表示");
        ok(fFix.out.get(0).contains(" qrpair ") && fFix.out.get(0).contains(" 4242 "), "qrpair 行に固定 4 桁を含む");
        boolean badFixed = false;
        try {
            QrPair.run(o, new Fake("ok"), uFix, r, System::currentTimeMillis, "12a4");
        } catch (IllegalArgumentException e) {
            badFixed = true;
        }
        ok(badFixed, "不正な固定コードは拒否");
    }

    static void bulk() {
        SecureRandom r = new SecureRandom();
        String d0 = QrBulk.newDev(r);
        ok(d0.matches("q[0-9a-f]{8}"), "newDev 形式: " + d0);
        String b0 = QrBulk.batchId(r);
        ok(b0.matches("[0-9a-f]{6}"), "batchId 形式: " + b0);

        // safeHost
        eq("pc-bravo", QrBulk.safeHost("pc-bravo"), "有効 host はそのまま");
        eq("pc1", QrBulk.safeHost("main"), "main は pc1 へ");
        eq("pc1", QrBulk.safeHost("Main"), "大文字 Main も pc1 へ");
        eq("pc1", QrBulk.safeHost(null), "null は pc1 へ");
        eq("pc1", QrBulk.safeHost(""), "空は pc1 へ");
        eq("pc-alpha", QrBulk.safeHost("PC-ALPHA"), "大文字正規化");
        eq("my-pc", QrBulk.safeHost("My_PC!"), "記号正規化");
        eq(16, QrBulk.safeHost(rep("a", 20)).length(), "16 字上限");

        // encode / parse（0, 1, 3, 5, 8 件）
        eq(0, QrBulk.encode(new ArrayList<QrBulk.Entry>(), r).size(), "空リストは空");
        eq(0, QrBulk.encode(null, r).size(), "null は空");

        List<QrBulk.Entry> list = new ArrayList<>();
        for (int i = 0; i < 8; i++) {
            String keyHex = QrPair.newKey(r);
            String pinHex = rep(String.format(java.util.Locale.ROOT, "%02x", i + 1), 32);
            list.add(new QrBulk.Entry("pc" + i, "端末" + i, QrBulk.newDev(r), keyHex, 18777 + i, pinHex,
                    i % 2 == 0 ? "10.0.41." + (10 + i) : null, "100.127.255." + (10 + i)));
        }
        List<String> one = QrBulk.encode(list.subList(0, 1), r);
        eq(1, one.size(), "1 件は 1 QR");
        QrBulk.Chunk c1 = QrBulk.parse(one.get(0));
        ok(c1 != null && c1.part == 1 && c1.total == 1 && c1.entries.size() == 1, "1 件復元");
        QrPair.Offer of0 = c1.entries.get(0).toOffer();
        eq(list.get(0).host, of0.host, "Offer host");
        eq(list.get(0).label, of0.label, "Offer label");
        eq(list.get(0).dev, of0.dev, "Offer dev");
        eq(list.get(0).keyHex, of0.keyHex, "Offer keyHex");
        eq(list.get(0).port, of0.port, "Offer port");
        eq(list.get(0).pin, of0.pin, "Offer pin");
        eq(list.get(0).pc, of0.pc, "Offer pc");
        eq(list.get(0).ts, of0.ts, "Offer ts");

        List<String> three = QrBulk.encode(list.subList(0, 3), r);
        eq(1, three.size(), "3 件は 1 QR");
        eq(3, QrBulk.parse(three.get(0)).entries.size(), "3 件復元");

        List<String> five = QrBulk.encode(list.subList(0, 5), r);
        eq(2, five.size(), "5 件は 2 QR (3+2)");
        QrBulk.Chunk c5a = QrBulk.parse(five.get(0)), c5b = QrBulk.parse(five.get(1));
        eq(1, c5a.part, "part 1/2");
        eq(2, c5a.total, "total 2");
        eq(3, c5a.entries.size(), "1枚目 3件");
        eq(2, c5b.part, "part 2/2");
        eq(c5a.batchId, c5b.batchId, "同じ batchId");
        eq(2, c5b.entries.size(), "2枚目 2件");

        List<String> eight = QrBulk.encode(list, r);
        eq(3, eight.size(), "8 件は 3 QR (3+3+2)");
        for (int i = 0; i < eight.size(); i++) {
            String rawQr = eight.get(i);
            QrBulk.Chunk ck = QrBulk.parse(rawQr);
            ok(ck != null && ck.part == i + 1 && ck.total == 3, "8件分割 chunk " + (i + 1));
            // m9: KRB1 は厳密に 4 トークン・各 entry は 8 項目（仮名 q...＋仮鍵のみ、本鍵や 4 桁番号の欄を持たない）
            String[] top = rawQr.split(" ", -1);
            eq(4, top.length, "KRB1 ヘッダ＋本体は 4 トークン");
            for (String entStr : top[3].split(";", -1)) {
                String[] f = entStr.split(",", -1);
                eq(8, f.length, "1 entry は厳密に 8 項目（4 桁番号欄なし）");
                ok(f[2].matches("q[0-9a-f]{6,12}"), "端末名は仮名 q... のみ");
            }
        }

        // parse 異常系
        String valid = one.get(0);
        String entryStr = valid.substring(valid.lastIndexOf(' ') + 1);
        String keyB64 = QrPair.hexToB64(list.get(0).keyHex);
        String pinB64 = QrPair.hexToB64(list.get(0).pin);
        String[] badChunks = {
                null, "",
                valid.replace("KRB1", "KR1"),
                valid.replace("1/1", "0/1"),
                valid.replace("1/1", "2/1"),
                valid.replace("1/1", "1/5"),
                "KRB1 1/1 12345 " + entryStr,
                "KRB1 1/1 zzzzzz " + entryStr,
                "KRB1 1/1 012345 " + entryStr + ";" + entryStr + ";" + entryStr + ";" + entryStr,
                "KRB1 1/1 012345 " + entryStr.replace(",18777,", ",80,"),
                "KRB1 1/1 012345 " + entryStr.replace("pc0,", "main,"),
                "KRB1 1/1 012345 " + entryStr.replace(list.get(0).dev, "x7pro"),
                "KRB1 1/1 012345 " + entryStr.replace(keyB64, "AAEC"),
                "KRB1 1/1 012345 " + entryStr.replace(pinB64, "AAEC"),
                "KRB1 1/1 012345 " + entryStr.replace("10.0.41.10", "8.8.8.8"),
                "KRB1 1/1 012345 " + entryStr.replace("100.127.255.10", "10.0.0.1"),
                "KRB1 1/1 012345 " + entryStr.replace("10.0.41.10,100.127.255.10", "-,-"),
                "KRB1 1/1 012345 pc0,5Yqg5bel," + list.get(0).dev + "," + keyB64 + ",18777," + pinB64 + ",-",
                "KRB1 1/1 012345 " + entryStr + ",1234"
        };
        for (String bad : badChunks) {
            eq(null, QrBulk.parse(bad), "不正 KRB1 は null: " + bad);
        }

        // vouchLine / vouchOkLine
        eq("vouch " + d0 + " " + keyB64 + " 120", QrBulk.vouchLine(d0, keyB64, 120), "vouchLine");
        eq("vouchok " + d0 + " 0421", QrBulk.vouchOkLine(d0, "0421"), "vouchOkLine");
        for (int badTtl : new int[]{0, -1, 121}) {
            boolean threw = false;
            try { QrBulk.vouchLine(d0, keyB64, badTtl); } catch (IllegalArgumentException e) { threw = true; }
            ok(threw, "ttl 範囲外は例外: " + badTtl);
        }
        boolean threwKey = false;
        try { QrBulk.vouchLine(d0, "AAEC", 60); } catch (IllegalArgumentException e) { threwKey = true; }
        ok(threwKey, "43 字以外の仮鍵は例外");
        for (String badCode : new String[]{null, "123", "12345", "abcd"}) {
            boolean threw = false;
            try { QrBulk.vouchOkLine(d0, badCode); } catch (IllegalArgumentException e) { threw = true; }
            ok(threw, "4 桁以外は例外: " + badCode);
        }

        // parseVouched / parseVouchOked
        QrBulk.VouchReply vr = QrBulk.parseVouched("vouched " + d0 + " ok");
        ok(vr != null && d0.equals(vr.dev) && "ok".equals(vr.word), "parseVouched ok");
        eq(null, QrBulk.parseVouched("vouched baddev ok"), "parseVouched 不正 dev");
        eq(null, QrBulk.parseVouched("vouched " + d0), "parseVouched 欠損");

        QrBulk.VouchOkReply vo1 = QrBulk.parseVouchOked("vouchoked " + d0 + " ok");
        ok(vo1 != null && d0.equals(vo1.dev) && "ok".equals(vo1.word) && vo1.left == -1, "parseVouchOked ok");
        QrBulk.VouchOkReply vo2 = QrBulk.parseVouchOked("vouchoked " + d0 + " wrong 2");
        ok(vo2 != null && d0.equals(vo2.dev) && "wrong".equals(vo2.word) && vo2.left == 2, "parseVouchOked wrong 2");
        QrBulk.VouchOkReply vo3 = QrBulk.parseVouchOked("vouchoked " + d0 + " wrong 0");
        ok(vo3 != null && vo3.left == 0, "parseVouchOked wrong 0");
        eq(null, QrBulk.parseVouchOked("vouchoked " + d0 + " wrong -1"), "負の残り回数");
        eq(null, QrBulk.parseVouchOked("vouchoked " + d0 + " wrong x"), "非数値の残り回数");
    }

    /** 本物のサーバー（test/qr_peer.py）と。 */
    static void real(String pcr, String py, String dir) throws Exception {
        for (String how : new String[]{"right", "wrong", "cancel"}) {
            String kp = dir + "/qr-keys-" + how + ".json";
            Process p = new ProcessBuilder(py, new java.io.File(pcr).getParentFile() + "/android-remote/test/qr_peer.py", pcr, kp)
                    .redirectErrorStream(true).start();
            BufferedReader pin = new BufferedReader(new InputStreamReader(p.getInputStream(), StandardCharsets.UTF_8));
            final Writer pout = new OutputStreamWriter(p.getOutputStream(), StandardCharsets.UTF_8);
            String head = pin.readLine();
            int sp = head.indexOf(' ');
            int port = Integer.parseInt(head.substring(0, sp));
            QrPair.Offer o = QrPair.parse(head.substring(sp + 1));
            ok(o != null, "本物の QR の字を読む");
            final String mode = how;
            final String[] shown = new String[1];
            final List<String> ev = new ArrayList<>();
            try (Socket s = new Socket("127.0.0.1", port)) {
                s.setSoTimeout(15000);
                final BufferedReader in = new BufferedReader(new InputStreamReader(s.getInputStream(), StandardCharsets.UTF_8));
                final Writer w = new OutputStreamWriter(s.getOutputStream(), StandardCharsets.UTF_8);
                QrPair.Io io = new QrPair.Io() {
                    public String readLine() throws IOException { return in.readLine(); }
                    public void writeLine(String l) throws IOException { w.write(l + "\n"); w.flush(); }
                };
                QrPair.Ui ui = new QrPair.Ui() {
                    public void showCode(String code) {
                        shown[0] = code;
                        try {
                            // PC のウィンドウに打つ番号（right＝スマホの番号・wrong＝違う番号を 3 回・cancel＝やめる）
                            String bad = code.equals("0000") ? "1111" : "0000";
                            pout.write((mode.equals("right") ? code : mode.equals("cancel") ? "cancel" : bad + " " + bad + " " + bad) + "\n");
                            pout.flush();
                        } catch (IOException e) {
                            throw new RuntimeException(e);
                        }
                    }
                    public String canSave() { ev.add("can"); return null; }
                    public String save(String name, String key) { ev.add("save " + name); return null; }
                };
                String res = QrPair.run(o, io, ui, new SecureRandom(), System::currentTimeMillis);
                if (how.equals("right")) {
                    eq(QrPair.DONE, res, "本物と: 番号が合う");
                    eq(Arrays.asList("can", "save android"), ev, "本物と: 書く（JVM は機種名が無い＝Android）");
                } else {
                    eq(QrPair.NO, res, "本物と（" + how + "）: 終わる");
                    eq(new ArrayList<String>(), ev, "本物と（" + how + "）: 書かない");
                }
            }
            String end = null;
            for (String l; (l = pin.readLine()) != null; ) if (l.startsWith("end ")) end = l;
            p.waitFor();
            if (how.equals("right")) eq("end done android", end, "本物と: keys.json に入った");
            else eq(true, end != null && !end.contains("android"), "本物と（" + how + "）: keys.json に入らない: " + end);
        }
    }
}
