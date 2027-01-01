import java.io.File;
import java.io.FileInputStream;
import java.io.InputStreamReader;
import java.io.Reader;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Properties;

import io.github.kobaaiapps.waai.core.Addrs;
import io.github.kobaaiapps.waai.core.Defaults;
import io.github.kobaaiapps.waai.core.Find;
import io.github.kobaaiapps.waai.core.Model;
import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.Proto;
import io.github.kobaaiapps.waai.core.QrPair;
import io.github.kobaaiapps.update.Update;

/**
 * 段1a 試験: 組む時の既定（core/Defaults・defaults.sh が書く）を読む所が、
 * 私たちの組み方では段1a の前の決め打ち（Addrs.place・QrPair の網・Find.OURS・Update.HOSTS・アプリ ID）と同じ答えを返すか、
 * 公開の組み方では空の既定で壊れず（私用の網へ広がる・探さない・読む先なし）別のアプリ ID になるか。
 * test.sh が、私たちの組み方の Defaults と公開の組み方の Defaults の両方でこの試験を回す（Defaults.PUBLIC で期待を替える）。javac と java だけ。
 * 本物の住所・名前の期待（golden）は tact-private/golden.properties から読む（第1引数＝リポジトリの根）。無ければ（公開の写し）golden の確かめだけ飛ばす（飛ばした事を表示）。
 */
public class DefaultsTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    // ---- 本物の期待（tact-private/golden.properties・第1引数の根の下）。無ければ null
    static Properties golden(String[] args) throws Exception {
        if (args.length < 1) return null;
        File f = new File(new File(args[0], "tact-private"), "golden.properties");
        if (!f.isFile()) return null;
        Properties pr = new Properties();
        try (Reader r = new InputStreamReader(new FileInputStream(f), "UTF-8")) {
            pr.load(r);
        }
        return pr;
    }

    static String[] csv(Properties g, String key) {
        String v = g.getProperty(key);
        if (v == null || v.trim().isEmpty()) throw new AssertionError("golden.properties に " + key + " が無い");
        String[] a = v.split(",");
        for (int i = 0; i < a.length; i++) a[i] = a[i].trim();
        return a;
    }

    static String list(String[] a) {
        return Arrays.asList(a).toString();
    }

    // ---- 段1a の前の決め打ちの写し（網の頭と名前は golden から・PREFIXES[i] の名前が NAMES[i]）
    static String[] PREFIXES = {}, NAMES = {};

    static String oldPlace(Addrs.Cand c) {
        if (c == null) return "";
        if (c.ts()) return "Tailscale";
        for (int i = 0; i < PREFIXES.length; i++) {
            if (c.ip.startsWith(PREFIXES[i])) return NAMES[i];
        }
        return "網";
    }

    static boolean oldQrHost(String pc) {
        if (!Proto.validIp(pc)) return false;
        for (String p : PREFIXES) {
            if (pc.startsWith(p)) return true;
        }
        return false;
    }

    static String oldOurs(String ip) {
        if (ip == null || !Proto.validIp(ip)) return null;
        for (String p : PREFIXES) {
            if (ip.startsWith(p)) return p;
        }
        return null;
    }

    // 網の頭 p（例 "10.0.0."）の周りの崩れた形（ドット無し・3つ目の頭が 0 埋め・256・後ろに空白・頭だけ）
    static void edges(List<String> out, String p) {
        String[] o = p.split("\\.");
        String head = p.substring(0, p.length() - 1);
        if (o.length >= 3) out.add(o[0] + "." + o[1] + ".0" + o[2] + ".5");
        out.addAll(Arrays.asList(head, p + "256", p + "5 ", p));
    }

    static List<String> addrs(String[] golden) {
        List<String> out = new ArrayList<>();
        int[] a = {0, 10, 100, 127, 172, 192, 255}, b = {0, 16, 31, 64, 86, 100, 127, 128, 167, 168, 169}, c = {0, 1, 9, 10, 11, 99, 100, 101, 255}, d = {0, 1, 5, 254, 255};
        for (int w : a) for (int x : b) for (int y : c) for (int z : d) out.add(w + "." + x + "." + y + "." + z);
        out.addAll(Arrays.asList("", "x", "::1", null));
        edges(out, "192.168.1.");
        edges(out, "10.0.0.");
        for (String p : golden) edges(out, p);   // 私たちの組み方の網の頭（golden から）の周りも
        return out;
    }

    public static void main(String[] args) throws Exception {
        Properties g = golden(args);
        String[] gPrefixes = g == null ? new String[0] : csv(g, "android_lan_prefixes");
        List<String> all = addrs(gPrefixes);
        if (!Defaults.PUBLIC) {
            // 自分用のビルドでは本物の期待（golden）が要る＝無ければ落とす（飛ばすのは公開のビルドだけ）
            if (g == null) throw new AssertionError("自分用の組みなのに tact-private/golden.properties が無い（第1引数＝リポジトリの根）＝本物の住所の確かめができない");
            eq("io.github.kobaaiapps.waai", Defaults.APP_ID, "私たちの組み方のアプリ ID は前と同じ");
            eq("io.github.kobaaiapps.waai.objs", Defaults.APP_ID + ".objs", "ObjProvider の authority は前と同じ");
            eq(Arrays.asList(Update.HOSTS).toString(), Arrays.asList(Defaults.UPDATE_HOSTS).toString(), "配り口は android-common の Update.HOSTS と同じ");
            eq(list(csv(g, "android_update_hosts")), Arrays.asList(Defaults.UPDATE_HOSTS).toString(), "配り口は前の Update.HOSTS と同じ並び");
            eq(list(gPrefixes), Arrays.asList(Find.OURS).toString(), "探してよい網は前と同じ");
            eq(g.getProperty("android_lan_nets"), Defaults.LAN_NETS, "網の写し");
            // 段1b-2: 画面の文は前の字のまま（RemoteActivity の更新の案内・Model.ageWord の使用量の元）
            eq("工場か家の Wi-Fi", Defaults.WIFI_WHERE, "更新の案内の網の言い方は前と同じ");
            // 組み上がった文そのもの（連結で空白・字が変わっていない）: RemoteActivity の更新の案内の2つ（前の直書きと同じ字）
            eq("工場か家の Wi-Fi につないでから押してください", Defaults.WIFI_WHERE + " につないでから押してください", "更新の案内（押した時）");
            eq("工場か家の Wi-Fi の時、開くと新しいバージョンを確かめます。入れる時に Play プロテクトの警告が出たら「詳細」→「インストール」", Defaults.WIFI_WHERE + " の時、開くと新しいバージョンを確かめます。入れる時に Play プロテクトの警告が出たら「詳細」→「インストール」", "更新の案内（注）");
            // 記録の文（網の道）の言い方（名前は Defaults の網の名前から・順は拠点・家）
            eq("工場・家", Addrs.places("・"), "網の名前をつなぐ");
            eq("網の道: この Wi-Fi（x）は鍵の通った工場・家の網の印と違う＝探さない", "網の道: この Wi-Fi（x）は鍵の通った" + Addrs.placesNet("・") + "の印と違う＝探さない", "記録の文（探さない）");
            eq("網の道: 知っている住所に届かない＝工場と家の網で PC を探す", "網の道: 知っている住所に届かない＝" + Addrs.placesNet("と") + "で PC を探す", "記録の文（探す）");
            eq("Pi5（工場サーバーが 1 時間ごとに読む）", Defaults.USAGE_SRC_P, "使用量の元（p）は前と同じ");
            eq("工場サーバー", Defaults.USAGE_SRC_T, "使用量の元（t）は前と同じ");
            eq("5 分前に読んだ・Pi5（工場サーバーが 1 時間ごとに読む）", Model.ageWord(new Model.Usage(1000L, 'p', new ArrayList<Model.Win>()), 1000L + 5 * 60000L), "使用量の読んだ時の文（p）は前と同じ");
            eq("5 分前に読んだ・工場サーバー", Model.ageWord(new Model.Usage(1000L, 't', new ArrayList<Model.Win>()), 1000L + 5 * 60000L), "使用量の読んだ時の文（t）は前と同じ");
            eq(false, Addrs.ourLan(null), "null は網の外");
            eq("", Addrs.place(null), "null の置き場は空");
            String p = "KR1 pc2 5Yqg5bel qa1b2c3 AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8 18777 q6urq6urq6urq6urq6urq6urq6urq6urq6urq6urq6s %s 100.64.0.108";
            {
                // 全部の住所で前の決め打ちと同じ答え（網の頭と名前は golden から）
                PREFIXES = gPrefixes;
                NAMES = csv(g, "site_nets");
                List<String> diff = new ArrayList<>();
                for (String ip : all) {
                    if (ip == null) continue;
                    for (String k : new String[]{Addrs.LAN, Addrs.TS}) {
                        Addrs.Cand cand = new Addrs.Cand(k, ip);
                        if (!oldPlace(cand).equals(Addrs.place(cand))) diff.add("place " + k + " " + ip);
                    }
                    if (oldQrHost(ip) != Addrs.ourLan(ip)) diff.add("qr " + ip);
                    String o = oldOurs(ip), now = Find.ours(ip);
                    if (o == null ? now != null : !o.equals(now)) diff.add("ours " + ip);
                }
                eq("[]", diff.toString(), "前の決め打ちと違う答え");
                // QR の連携: 拠点・家の住所は受ける
                for (String pre : gPrefixes) eq(true, QrPair.parse(String.format(p, pre + "6")) != null, "QR: 私たちの網の住所は受ける " + pre);
            }
            // QR の連携: 私たちの網でない住所（喫茶店など）・外の住所は断る（前と同じ。偽の網 192.168.1. は私たちの網でない）
            eq(true, QrPair.parse(String.format(p, "192.168.1.6")) == null, "QR: ほかの網の住所は断る");
            eq(true, QrPair.parse(String.format(p, "8.8.8.8")) == null, "QR: 外の住所は断る");
        } else {
            eq("io.github.kobaaiapps.waai", Defaults.APP_ID, "公開の組み方のアプリ ID は自分用と別");
            eq(true, !Defaults.APP_ID.startsWith("jp.own"), "公開の組み方のアプリ ID に自分用の頭が残らない");
            eq(0, Defaults.UPDATE_HOSTS.length, "公開の組み方は配り口なし");
            eq(0, Defaults.LAN_PREFIXES.length, "公開の組み方は網の頭なし");
            eq(0, Find.OURS.length, "公開の組み方は PC の住所を探さない（段1b で自動検出）");
            // 偽の網と（golden があれば）本物の網の頭の両方で、探す網は空・置き場の名前は「網」
            List<String> pres = new ArrayList<>();
            pres.add("192.168.1.");
            pres.addAll(Arrays.asList(gPrefixes));
            for (String pre : pres) {
                eq("[]", Find.nets(new ArrayList<Addrs.Cand>(), pre + "52").toString(), "探す網は空 " + pre);
                eq("LAN", Addrs.place(new Addrs.Cand(Addrs.LAN, pre + "5")), "置き場の名前は「LAN」（工場の名前が出ない） " + pre);
            }
            eq("", Addrs.places("・"), "網の決めが無ければ空");
            eq("網", Addrs.placesNet("・"), "網の決めが無ければ「網」だけ");
            eq("PC と同じ Wi-Fi につないでから押してください", Defaults.WIFI_WHERE + " につないでから押してください", "公開の更新の案内");
            // 段1b-2: 画面の文に自分用の言葉（拠点・家・配布サーバー）が出ない
            eq("5 分前に読んだ・使用量サーバー", Model.ageWord(new Model.Usage(1000L, 'p', new ArrayList<Model.Win>()), 1000L + 5 * 60000L), "公開の使用量の元（p）は字の表");
            eq("5 分前に読んだ・サーバー", Model.ageWord(new Model.Usage(1000L, 't', new ArrayList<Model.Win>()), 1000L + 5 * 60000L), "公開の使用量の元（t）は字の表");
            for (String s : new String[]{Defaults.WIFI_WHERE, Msg.t("usage.src_p"), Msg.t("usage.src_t")}) {
                eq(true, !s.isEmpty() && !s.contains("工場") && !s.contains("家") && !s.contains("Pi5"), "公開の組み方の画面の文に自分用の言葉が出ない: " + s);
            }
            eq("Tailscale", Addrs.place(new Addrs.Cand(Addrs.TS, "100.64.0.14")), "Tailscale の名前はそのまま");
            // 網の決めが無い時は、QR で受ける PC の住所は私用の網（lan）なら全部・外・Tailscale・形の違う物は断る
            for (String ip : all) {
                if (ip == null) continue;
                eq(Proto.validIp(ip) && Addrs.lan(ip), Addrs.ourLan(ip), "公開の組み方の QR の網は私用の網 " + ip);
            }
            eq(true, Addrs.ourLan("192.168.1.20") && Addrs.ourLan("10.0.0.5") && Addrs.ourLan("172.16.0.9"), "私用の網は受ける");
            eq(false, Addrs.ourLan("8.8.8.8") || Addrs.ourLan("100.64.0.14") || Addrs.ourLan(null) || Addrs.ourLan("192.168.1"), "外・Tailscale・null・形の違う物は断る");
            String p = "KR1 pc2 5Yqg5bel qa1b2c3 AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8 18777 q6urq6urq6urq6urq6urq6urq6urq6urq6urq6urq6s %s 100.64.0.108";
            eq(true, QrPair.parse(String.format(p, "192.168.1.6")) != null, "QR: 私用の網の住所は受ける");
            for (String pre : gPrefixes) eq(true, QrPair.parse(String.format(p, pre + "6")) != null, "QR: 私用の網の住所は受ける（本物の網の頭） " + pre);
            eq(true, QrPair.parse(String.format(p, "8.8.8.8")) == null, "QR: 外の住所は断る");
        }
        // 読む先: 空なら読む先なし・Defaults を入れれば Defaults（RemoteActivity の最初の1行と同じ）
        Update.useHosts(Defaults.UPDATE_HOSTS);
        eq(Arrays.asList(Defaults.UPDATE_HOSTS).toString(), Arrays.asList(Update.hosts()).toString(), "読む先は組む時の既定");
        Update.useHosts(Update.HOSTS);
        System.out.println("DefaultsTest（" + (Defaults.PUBLIC ? "公開" : "私たち") + "の組み方）: " + n + " 件 ok");
    }
}
