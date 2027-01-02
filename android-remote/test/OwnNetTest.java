import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;

import io.github.kobaaiapps.waai.core.Addrs;
import io.github.kobaaiapps.waai.core.Defaults;
import io.github.kobaaiapps.waai.core.Find;
import io.github.kobaaiapps.waai.core.Msg;

/**
 * 探す網（Find.own・plan・remembered）の試験。公開のビルド＝今の相手の PC の /24 だけ（連携前・よその網は探さない・鍵が通った網は覚える）・
 * 自分用のビルド＝組む時の既定の網のまま（PC の住所で変わらない）。test.sh が両方の組み方の Defaults で回す。住所は偽の物だけ。
 */
public class OwnNetTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static final List<Addrs.Cand> NO_CANDS = Collections.emptyList();

    static String list(String[] a) {
        return Arrays.asList(a).toString();
    }

    static List<String> none() {
        return new ArrayList<>();
    }

    static List<String> sorted(List<String> l) {
        List<String> out = new ArrayList<>(l);
        Collections.sort(out);
        return out;
    }

    static void publicBuild() {
        // 連携前: 叩く網が無い＝探さない（前の網の印が残っていても）
        String[] no = Find.own(null, NO_CANDS);
        eq("[]", list(no), "連携前は叩く網が無い");
        String home = Find.anyMark("192.168.1.52", Arrays.asList("192.168.1.1"));
        eq("192.168.1.,192.168.1.1", home, "印は頭と DNS");
        eq("[]", Find.plan(home, none(), NO_CANDS, "192.168.1.52", no).toString(), "連携前は探さない");
        eq("[]", Find.plan(home, Arrays.asList(home), NO_CANDS, "192.168.1.52", no).toString(), "PC を外した後も探さない");

        // 今の相手の PC の pair の住所と知らせてきた Wi-Fi の住所の /24 だけ
        List<Addrs.Cand> known = Addrs.load("wifi=192.168.1.10;wifi=192.168.2.10;ts=100.64.0.14");
        String[] own = Find.own("192.168.1.10", known);
        eq("[192.168.1., 192.168.2.]", list(own), "Tailscale は網に入れない・同じ /24 は 1 つ");
        eq("[192.168.1., 192.168.2.]", Find.plan(home, none(), known, "192.168.1.52", own).toString(), "電話の今の網を先に");
        eq("[192.168.2., 192.168.1.]", Find.plan(Find.anyMark("192.168.2.52", null), none(), known, "192.168.2.52", own).toString(),
                "もう一方にいればそちらを先に");
        eq("[]", Find.plan(Find.anyMark("192.168.5.52", null), none(), known, "192.168.5.52", own).toString(), "よその網にいる時は探さない");
        eq("[]", Find.plan(null, none(), known, "8.8.8.8", own).toString(), "外の住所の時は探さない");
        eq("[]", Find.plan(home, none(), known, null, own).toString(), "Wi-Fi が無ければ探さない");
        for (String ip : Find.hosts(Find.plan(home, none(), known, "192.168.1.52", own), "192.168.1.52", null)) {
            eq(true, ip.startsWith("192.168.1.") || ip.startsWith("192.168.2."), "叩くのは今の相手の PC の網だけ " + ip);
        }

        // 同じ番号のよその網: 印を覚えた後は DNS の違う網を叩かない
        String other = Find.anyMark("192.168.1.40", Arrays.asList("192.168.1.200"));
        eq("[]", Find.plan(other, Arrays.asList(home), known, "192.168.1.40", own).toString(), "同じ番号のよその網（DNS が違う）は探さない");

        // 拠点の間の VPN 越し: スマホ 192.168.1.x・PC は 192.168.2.x だけ。鍵が通る前は探さない・通った後は PC の網だけ叩く
        List<Addrs.Cand> far = Addrs.load("wifi=192.168.2.10");
        String[] farOwn = Find.own("192.168.2.10", far);
        eq("[]", Find.plan(home, none(), far, "192.168.1.52", farOwn).toString(), "鍵が通る前は探さない");
        eq(home, Find.remembered(home, farOwn, "192.168.1.52", "192.168.1.52"), "Wi-Fi から出て鍵が通った網は覚える");
        eq("[192.168.1., 192.168.2.]", Find.plan(home, Arrays.asList(home), far, "192.168.1.52", farOwn).toString(),
                "覚えた網にいれば今の網（PC を持って来た）を先に・PC の網も");
        eq("[]", Find.plan(other, Arrays.asList(home), far, "192.168.1.40", farOwn).toString(), "印の違う網は探さない");
        // よその網では覚えない: スマホの VPN・分からない住所から出た接続
        eq(null, Find.remembered(home, farOwn, "100.64.0.9", "192.168.1.52"), "スマホの VPN から出た接続は覚えない");
        eq(null, Find.remembered(home, farOwn, null, "192.168.1.52"), "出口が分からなければ覚えない");
        eq(null, Find.remembered(home, farOwn, "0.0.0.0", "192.168.1.52"), "出口が分からなければ覚えない（0.0.0.0）");
        eq(home, Find.remembered(home, farOwn, "::ffff:192.168.1.52", "192.168.1.52"), "IPv6 の形の住所");
        eq(null, Find.remembered(null, farOwn, "192.168.1.52", "192.168.1.52"), "私用でない網は印が無い");

        // ほかの PC の網は叩かない: 今の相手（10.0.1.x）だけ
        String[] cur = Find.own("10.0.1.5", NO_CANDS);
        eq("[10.0.1.]", list(cur), "今の相手の PC の網だけ");
        String atOther = Find.anyMark("10.0.2.9", null);
        eq("[]", Find.plan(atOther, none(), NO_CANDS, "10.0.2.9", cur).toString(), "覚えていない別の PC の網では探さない");
        eq("[10.0.2., 10.0.1.]", Find.plan(atOther, Arrays.asList(atOther), NO_CANDS, "10.0.2.9", cur).toString(),
                "覚えた網にいれば今の網と今の相手の /24（ほかの PC の網は叩かない）");

        // 私用でない住所は数えない・数の上限
        eq("[]", list(Find.own("8.8.8.8", Addrs.load("ts=100.64.0.14"))), "外と Tailscale の住所は数えない");
        List<Addrs.Cand> five = Addrs.load("wifi=10.0.1.5;wifi=10.0.2.5;wifi=10.0.3.5;wifi=10.0.4.5");
        List<String> nets = Find.plan(Find.anyMark("10.0.3.9", null), none(), five, "10.0.3.9", Find.own("10.0.0.5", five));
        eq(Find.MAX_NETS, nets.size(), "1 回に叩く網の数の上限");
        eq("10.0.3.", nets.get(0), "電話の今の網が先");

        // 覚えた網の今の /24 を足しても数の上限は越えない
        String at = Find.anyMark("10.0.9.9", null);
        List<String> full = Find.plan(at, Arrays.asList(at), five, "10.0.9.9", Find.own("10.0.0.5", five));
        eq(Find.MAX_NETS, full.size(), "今の網を足しても上限まで");
        eq("10.0.9.", full.get(0), "今の網が先");

        // 覚えた印は PC ごと＝連携を外した PC の分だけ消える
        String a = Find.owner("aaaaaaaaaaaaaaaa1111"), b = Find.owner("bbbbbbbbbbbbbbbb2222");
        String saved = Find.remember(Find.remember(Find.remember(null, home, a, 32), atOther, a, 32), home, b, 32);
        eq(sorted(Arrays.asList(home, atOther)), sorted(Find.marks(saved)), "印は札を外して重ねずに読む");
        String left = Find.forget(saved, a);
        eq(Arrays.asList(home).toString(), Find.marks(left).toString(), "外した PC の分だけ消える（ほかの PC の同じ網は残る）");
        eq("", Find.forget(left, b), "全部外せば空");
        eq("[]", Find.plan(atOther, Find.marks(left), NO_CANDS, "10.0.2.9", cur).toString(), "消えた印の網では探さない");

        // 置き場の名前は一般の言葉
        eq("LAN", Addrs.place(new Addrs.Cand(Addrs.LAN, "192.168.1.5")), "置き場の名前");
    }

    static void ownBuild() {
        String ours = list(Find.OURS);
        eq(ours, list(Find.own(null, NO_CANDS)), "自分用の組み: 連携前も組む時の網");
        eq(ours, list(Find.own("192.168.1.10", Addrs.load("wifi=192.168.2.10"))), "自分用の組み: PC の住所で網は増えない");
        eq(null, Find.mark("192.168.1.52", null), "自分用の組み: 自分の網でなければ印なし");
        String any = Find.anyMark("192.168.1.52", null);
        eq(null, Find.remembered(any, Find.OURS, "192.168.1.52", "192.168.1.52"), "自分用の組み: 組む時の網でなければ覚えない");
        eq(null, Find.trustMark(any, Arrays.asList(any), Find.OURS), "自分用の組み: 覚えがあっても自分の網でなければ使わない");
        eq("[]", Find.plan(any, Arrays.asList(any), NO_CANDS, "192.168.1.52", Find.OURS).toString(), "自分用の組み: よその網は探さない");
        eq("m1", Find.remember(null, "m1", (String) null, 8), "自分用の組み: 覚える形は今のまま");
        eq("m1", Find.forget("m1", Find.owner("aaaaaaaaaaaaaaaa1111")), "自分用の組み: 連携を外しても印は今のまま");
    }

    public static void main(String[] args) {
        Msg.force(false);
        if (Defaults.PUBLIC) publicBuild();
        else ownBuild();
        System.out.println("OwnNetTest（" + (Defaults.PUBLIC ? "公開" : "自分用") + "の組み方）: " + n + " 件 ok");
    }
}
