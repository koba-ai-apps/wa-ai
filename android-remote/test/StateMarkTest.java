import java.io.File;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.Base64;
import java.util.Collections;
import java.util.List;
import java.util.regex.Pattern;

import io.github.kobaaiapps.waai.core.Can;
import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.ConvSections;
import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.Presence;
import io.github.kobaaiapps.waai.core.SkinTable;
import io.github.kobaaiapps.waai.core.SrvQ;
import io.github.kobaaiapps.waai.core.StateMark;
import io.github.kobaaiapps.style.Tokens;

/**
 * 会話の状態の印（core/StateMark）の試験（javac と java だけ）。
 * 5 つ全部・先に当たる順（返事待ち → 失敗 → 作業中 → 止まっている → 待機中）・全部の種類の AI で同じ・
 * 和紙の判定（明るい和紙も暗い和紙も真）・画像の PNG の実物・説明文（日本語と英語・行の説明に「動いています」を入れない）。
 */
public class StateMarkTest {
    static int n;
    static final Pattern JA = Pattern.compile("[\\u3040-\\u30ff\\u4e00-\\u9fff\\uff00-\\uffef\\u3000-\\u303f]");

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static String b64(String s) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    static String lid(int i) {
        return String.format("local_%08x-0000-4000-8000-%012x", i, i);
    }

    static Conv.Item item(int i, String flags, String rid, String src) {
        String row = lid(i) + "," + b64("会話" + i) + ",1700000000000," + (flags.isEmpty() ? "-" : flags) + "," + rid + "," + src;
        List<Conv.Item> l = Conv.sessions("sessions " + row);
        ok(l != null && l.size() == 1, "sessions の 1 行が読める");
        return l.get(0);
    }

    public static void main(String[] args) {
        Msg.force(false);
        priorityAndAllFive();
        allAgents();
        assetsAndColors(args.length > 0 ? args[0] : null);
        washiCheck();
        failedHelper();
        pcNameFlag();
        texts();
        readySendability();
        howtoTexts();
        Msg.force(false);
        System.out.println("StateMarkTest ok（" + n + "）");
    }

    static void priorityAndAllFive() {
        Conv.Item online = item(1, "al", "-", "claude");
        Conv.Item offline = item(2, "", "-", "claude");
        eq(Presence.ONLINE, Presence.of(online), "前提: オンライン");
        eq(Presence.OFFLINE, Presence.of(offline), "前提: オフライン");

        // 5 つ全部
        eq(StateMark.WAITING, StateMark.of(online, ConvSections.ASK, false), "1. 返事待ち");
        eq(StateMark.FAILED, StateMark.of(online, ConvSections.DONE, true), "2. 失敗");
        eq(StateMark.WORKING, StateMark.of(online, ConvSections.WORK, false), "3. 作業中");
        eq(StateMark.ASLEEP, StateMark.of(offline, ConvSections.DONE, false), "4. 止まっている（オフライン）");
        eq(StateMark.READY, StateMark.of(online, ConvSections.DONE, false), "5. 待機中（オンライン）");

        // 先に当たる順: 返事待ち > 失敗 > 作業中 > 止まっている／待機中
        eq(StateMark.WAITING, StateMark.of(online, ConvSections.ASK, true), "返事待ちは失敗より先");
        eq(StateMark.WAITING, StateMark.of(offline, ConvSections.ASK, true), "返事待ちは失敗・オフラインより先");
        eq(StateMark.FAILED, StateMark.of(online, ConvSections.WORK, true), "失敗は作業中より先");
        eq(StateMark.FAILED, StateMark.of(offline, ConvSections.WORK, true), "失敗は作業中・オフラインより先");
        eq(StateMark.WORKING, StateMark.of(offline, ConvSections.WORK, false), "作業中はオフラインより先");

        // pres の上書きでも同じ決め
        Conv.Item presOn = item(3, "", "-", "codex");
        presOn.presence = Presence.ONLINE;
        eq(StateMark.READY, StateMark.of(presOn, ConvSections.DONE, false), "pres on → 待機中");
        Conv.Item presOff = item(4, "al", "-", "codex");
        presOff.presence = Presence.OFFLINE;
        eq(StateMark.ASLEEP, StateMark.of(presOff, ConvSections.DONE, false), "pres off → 止まっている");

        // null でも落ちない
        eq(StateMark.WAITING, StateMark.of(null, ConvSections.ASK, false), "null + ASK");
        eq(StateMark.FAILED, StateMark.of(null, ConvSections.DONE, true), "null + failed");
        eq(StateMark.WORKING, StateMark.of(null, ConvSections.WORK, false), "null + WORK");
        eq(StateMark.ASLEEP, StateMark.of(null, ConvSections.DONE, false), "null + DONE → オフライン扱い");
    }

    static void allAgents() {
        for (String src : new String[]{"claude", "codex", "gemini", "curcli", "qwencli", "local"}) {
            Conv.Item on = item(10, "al", "-", src);
            Conv.Item off = item(11, "", "-", src);
            eq(StateMark.WAITING, StateMark.of(off, ConvSections.ASK, false), src + ": 返事待ち");
            eq(StateMark.FAILED, StateMark.of(on, ConvSections.DONE, true), src + ": 失敗");
            eq(StateMark.WORKING, StateMark.of(on, ConvSections.WORK, false), src + ": 作業中");
            eq(StateMark.ASLEEP, StateMark.of(off, ConvSections.DONE, false), src + ": 止まっている");
            eq(StateMark.READY, StateMark.of(on, ConvSections.DONE, false), src + ": 待機中");
        }
    }

    static void assetsAndColors(String root) {
        eq(5, StateMark.values().length, "状態は 5 つ");
        eq("✋", StateMark.WAITING.emoji, "waiting 絵文字");
        eq("waiting", StateMark.WAITING.asset, "waiting 絵の名前");
        eq(0xFFDB4932, StateMark.WAITING.washiColor, "waiting 和紙の色");
        eq("⚠️", StateMark.FAILED.emoji, "failed 絵文字");
        eq("failed", StateMark.FAILED.asset, "failed 絵の名前");
        eq(0xFFC47C18, StateMark.FAILED.washiColor, "failed 和紙の色");
        eq("⏳", StateMark.WORKING.emoji, "working 絵文字");
        eq("working", StateMark.WORKING.asset, "working 絵の名前");
        eq(0xFF3379AB, StateMark.WORKING.washiColor, "working 和紙の色");
        eq("💤", StateMark.ASLEEP.emoji, "asleep 絵文字");
        eq("asleep", StateMark.ASLEEP.asset, "asleep 絵の名前");
        eq(0xFF857E74, StateMark.ASLEEP.washiColor, "asleep 和紙の色");
        eq("🟢", StateMark.READY.emoji, "ready 絵文字");
        eq("ready", StateMark.READY.asset, "ready 絵の名前");
        eq(0xFF5D8B65, StateMark.READY.washiColor, "ready 和紙の色");
        if (root != null) {
            File dir = new File(root, "tact-icon/marks");
            if (dir.isDirectory()) {
                for (StateMark m : StateMark.values()) {
                    ok(new File(dir, m.asset + ".png").isFile(), "PNG がある: " + m.asset + ".png");
                }
            }
        }
    }

    static void washiCheck() {
        ok(StateMark.isWashi(SkinTable.NOW), "和紙 ID は真");
        ok(StateMark.isWashi(SkinTable.RETIRED_CLASSIC_WARM), "旧 1（和紙へ読み替え）は真");
        ok(!StateMark.isWashi(SkinTable.FLAT_WARM), "フラット暖色は偽");
        ok(!StateMark.isWashi(SkinTable.CLASSIC_RETRO), "レトロは偽");
        // Roles.washi は明るい画面だけ真だが、StateMark.isWashi は暗い和紙も真
        SkinTable.Roles wl = SkinTable.roles(SkinTable.NOW, false, Tokens.UD);
        SkinTable.Roles wd = SkinTable.roles(SkinTable.NOW, true, Tokens.UD);
        ok(wl.washi && !wd.washi, "前提: Roles.washi は明るい和紙だけ真");
        ok(StateMark.isWashi(wl) && StateMark.isWashi(wd), "明暗とも和紙として扱う");
        for (int s : SkinTable.ORDER) {
            for (boolean dk : new boolean[]{false, true}) {
                eq(StateMark.isWashi(s), StateMark.isWashi(SkinTable.roles(s, dk, Tokens.UD)), "ID と Roles の和紙判定が一致: " + s + "/" + dk);
            }
        }
        ok(!StateMark.isWashi((SkinTable.Roles) null), "null は偽");
    }

    static void failedHelper() {
        SrvQ.Item failQ = SrvQ.q("q " + lid(1) + " 0123456789ab fail 1700000000000 gone 0 " + b64("x"));
        SrvQ.Item waitQ = SrvQ.q("q " + lid(1) + " 0123456789ac wait 1700000000000 - 0 " + b64("y"));
        ok(failQ != null && waitQ != null, "SrvQ の行");
        ok(StateMark.isFailed(Arrays.asList(waitQ, failQ), null), "預かりに失敗があれば真");
        ok(!StateMark.isFailed(Arrays.asList(waitQ), null), "待ちだけなら偽");
        ok(StateMark.isFailed(Collections.<SrvQ.Item>emptyList(), "⚠ 止まりました"), "CLI 書きかけが ⚠ 始まりなら真");
        ok(!StateMark.isFailed(null, "ふつうの文"), "ふつうの文は偽");
        ok(!StateMark.isFailed(null, null), "どちらも無しは偽");
    }

    static void pcNameFlag() {
        ok(!StateMark.showPcName(0), "0 台は出さない");
        ok(!StateMark.showPcName(1), "1 台だけなら出さない");
        ok(StateMark.showPcName(2), "2 台以上混ざる時だけ出す");
    }

    static void texts() {
        Conv.Item on = item(20, "al", "-", "claude");
        Conv.Item onRc = item(21, "al", "-", "claude");
        onRc.rc = Presence.RC_ON;
        Conv.Item onNoRc = item(22, "al", "-", "claude");
        onNoRc.rc = Presence.RC_OFF;
        Conv.Item offWake = item(23, "", "-", "codex");
        offWake.presence = Presence.OFFLINE;
        offWake.wake = true;
        Conv.Item offNoWake = item(24, "o", "9", "codex");
        offNoWake.presence = Presence.OFFLINE;
        offNoWake.noWake = "nodir";

        Msg.force(false);
        eq("返事待ち", StateMark.explain(StateMark.WAITING, on), "ja 返事待ち");
        eq("失敗", StateMark.explain(StateMark.FAILED, on), "ja 失敗");
        eq("作業中", StateMark.explain(StateMark.WORKING, on), "ja 作業中");
        eq("待機中（すぐ送れます）", StateMark.explain(StateMark.READY, on), "ja 待機中");
        eq("待機中（すぐ送れます）・Remote Control がつながっています", StateMark.explain(StateMark.READY, onRc), "ja 待機中 RC あり");
        eq("待機中（すぐ送れます）・Remote Control はつながっていません", StateMark.explain(StateMark.READY, onNoRc), "ja 待機中 RC なし");
        eq(Presence.explain(offWake), StateMark.explain(StateMark.ASLEEP, offWake), "ja 止まっている（起こし直す）");
        eq(Presence.explain(offNoWake), StateMark.explain(StateMark.ASLEEP, offNoWake), "ja 止まっている（起こし直せない訳）");

        String det = StateMark.rowDetail(StateMark.WAITING, offNoWake, "加工", "どちらにしますか？\n続き");
        ok(det.contains("返事待ち"), "行の説明に状態");
        ok(det.contains("どちらにしますか？ 続き"), "行の説明に問いの頭（1 行に整える）");
        ok(det.contains("返事あり"), "行の説明に返事あり");
        ok(det.contains("閲覧のみ"), "行の説明に閲覧のみ");
        ok(det.contains("加工"), "行の説明に PC の名前");
        ok(det.contains("Codex"), "行の説明に AI の名前");
        ok(!det.contains("動いています"), "「動いています」は入れない");

        StringBuilder longQ = new StringBuilder();
        for (int i = 0; i < 80; i++) longQ.append('あ');
        String clipped = StateMark.clipHead(longQ.toString());
        ok(clipped != null && clipped.endsWith("…") && clipped.codePointCount(0, clipped.length()) == 61, "長い問いの頭は 60 字＋…");
        eq(null, StateMark.clipHead("  \n\t  "), "空白だけは null");

        // English に日本語の字が混ざらない
        Msg.force(true);
        for (StateMark m : StateMark.values()) {
            ok(!JA.matcher(StateMark.label(m)).find(), "en label: " + m);
            ok(!JA.matcher(StateMark.explain(m, on)).find(), "en explain on: " + m);
            ok(!JA.matcher(StateMark.explain(m, onRc)).find(), "en explain rc: " + m);
            ok(!JA.matcher(StateMark.explain(m, onNoRc)).find(), "en explain norc: " + m);
            ok(!JA.matcher(StateMark.explain(m, offWake)).find(), "en explain wake: " + m);
            ok(!JA.matcher(StateMark.explain(m, offNoWake)).find(), "en explain nowake: " + m);
        }
        String detEn = StateMark.rowDetail(StateMark.READY, onRc, "PC1", "Choose option");
        ok(!JA.matcher(detEn).find(), "en rowDetail に日本語が無い: " + detEn);
    }

    static void readySendability() {
        Can.forget();
        try {
            Conv.Item ro = item(30, "ro", "-", "codex");
            Conv.Item roRc = item(31, "ro", "-", "claude");
            roRc.rc = Presence.RC_ON;
            Conv.Item cliBg = item(32, "rob", "-", "claude");
            Conv.markCliSay(Collections.singletonList(cliBg));
            Conv.Item cliWait = item(33, "rob", "-", "claude");
            Conv.markCliSay(Collections.singletonList(cliWait));
            cliWait.waiting = true;
            Conv.Item canNo = item(34, "al", "-", "claude");
            ok(Can.learnLine("can " + canNo.lid + " slash"), "can で send を外す");
            Conv.Item canYes = item(35, "al", "-", "claude");
            ok(Can.learnLine("can " + canYes.lid + " send"), "can で send を許す");

            Msg.force(false);
            eq("待機中", StateMark.explain(StateMark.READY, ro), "ja 閲覧専用はすぐ送れますを付けない");
            eq("待機中・Remote Control がつながっています", StateMark.explain(StateMark.READY, roRc), "ja 閲覧専用でも RC は併記");
            eq("待機中（すぐ送れます）", StateMark.explain(StateMark.READY, cliBg), "ja cliSay で送れる時はすぐ送れます");
            eq("待機中", StateMark.explain(StateMark.READY, cliWait), "ja 預かり待ち（waiting）はすぐ送れますを付けない");
            eq("待機中", StateMark.explain(StateMark.READY, canNo), "ja Can に send が無い時は待機中だけ");
            eq("待機中（すぐ送れます）", StateMark.explain(StateMark.READY, canYes), "ja Can に send があればすぐ送れます");
            eq("待機中", StateMark.explain(StateMark.READY, null), "ja null は待機中だけ");

            Msg.force(true);
            eq("Ready", StateMark.explain(StateMark.READY, ro), "en 閲覧専用は Ready だけ");
            eq("Ready (you can send right away)", StateMark.explain(StateMark.READY, cliBg), "en cliSay で送れる時");
            eq("Ready", StateMark.explain(StateMark.READY, canNo), "en Can に send が無い時");
            eq("Ready (you can send right away)", StateMark.explain(StateMark.READY, canYes), "en Can に send がある時");
            eq("Ready", StateMark.explain(StateMark.READY, null), "en null は Ready だけ");
        } finally {
            Can.forget();
        }
    }

    static void howtoTexts() {
        String[] common = {"set.sum_howto", "set.ht_state_t"};
        for (String k : common) {
            ok(Msg.keys().contains(k), "使い方のキーがある: " + k);
            ok(Msg.ja(k) != null && !Msg.ja(k).isEmpty(), "ja がある: " + k);
            ok(Msg.en(k) != null && !Msg.en(k).isEmpty(), "en がある: " + k);
            ok(!JA.matcher(Msg.en(k)).find(), "en に日本語が無い: " + k);
        }
        for (StateMark m : StateMark.values()) {
            String k = "set.ht_st_" + m.asset;
            ok(Msg.keys().contains(k), "使い方の状態説明キーがある: " + k);
            ok(Msg.ja(k) != null && !Msg.ja(k).isEmpty(), "ja 説明がある: " + k);
            ok(Msg.en(k) != null && !Msg.en(k).isEmpty(), "en 説明がある: " + k);
            ok(!JA.matcher(Msg.en(k)).find(), "en 説明に日本語が無い: " + k);
        }
    }
}
