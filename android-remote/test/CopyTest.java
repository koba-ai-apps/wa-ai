import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.CopyText;

/**
 * 会話の流れでコピーする字（core/CopyText）の試験（javac と java だけ）。
 * PC 版の pc-client/core/src/copy.rs の試験と同じ字をそろえる。
 */
public class CopyTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want [" + want + "] got [" + got + "]");
    }

    static Conv.Block blk(long seq, char k, String t) {
        return Conv.block("cb 1 " + seq + " " + k + " 1 " + Base64.getUrlEncoder().withoutPadding().encodeToString(t.getBytes(StandardCharsets.UTF_8)));
    }

    public static void main(String[] a) {
        message();
        codes();
        tools();
        System.out.println("CopyTest ok（" + n + "）");
    }

    static void message() {
        String md = "﻿## 見出し\r\n\r\n- **太字**の点​\n\n| 🟩 **済み** 🟩 |\n|:---:|\n\n`x`‮\n\n";
        eq("## 見出し\n\n- **太字**の点\n\n| 🟩 **済み** 🟩 |\n|:---:|\n\n`x`", CopyText.message(md), "元の Markdown のまま・見えない字を外す");
        eq("👨‍👩‍👧\n\tインデント", CopyText.message("👨‍👩‍👧\n\tインデント"), "絵文字の ZWJ とタブは残す");
        eq("    let x = 1;", CopyText.message("\n\n    let x = 1;\n"), "頭の空の行は落とし、1 行目の字下げは残す");
        eq("a[31mb", CopyText.message("a\u001B[31mb\u0007"), "制御の字は外す");
        eq("", CopyText.message(""), "空");
        eq("", CopyText.message(null), "null");
    }

    static void codes() {
        String md = "前置き\n```rust\nfn main() {\n    println!(\"x\");\n}\n```\n間\n```sh\nls -la\n";
        eq(Arrays.asList("fn main() {\n    println!(\"x\");\n}", "ls -la"), CopyText.codes(md), "コードの枠は中身だけ（閉じが無ければ終わりまで）");
        eq(0, CopyText.codes("コードの無い文").size(), "無い");
        eq(Arrays.asList("  a"), CopyText.codes("```\n​  a\n\n```"), "枠の中の見えない字も外す・字下げは残す");
        eq("x\ny", CopyText.code("x\r\ny\n\n"), "終わりの改行を落とす");
    }

    static void tools() {
        eq("npm test", CopyText.tool("Bash", "npm test", null), "差分の無い道具は対象だけ");
        eq("src/a.rs\n c\n-古い\n+新しい", CopyText.tool("Edit", "src/a.rs", Arrays.asList(" c", "-古い", "+新しい")), "対象の 1 行と差分");
        eq("TodoWrite", CopyText.tool("TodoWrite", "  ", new ArrayList<String>()), "対象が空なら名前");
        List<Conv.Block> b = new ArrayList<>();
        b.add(blk(1, 't', "Read\ta.csv"));
        b.add(blk(2, 't', "Edit\ta.csv\n-1\n+2"));
        eq("a.csv\na.csv\n-1\n+2", CopyText.tools(b), "束は 1 つずつを改行でつなぐ");
        eq("", CopyText.tools(null), "null");
    }
}
