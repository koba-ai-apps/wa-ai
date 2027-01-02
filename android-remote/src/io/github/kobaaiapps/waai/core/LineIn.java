package io.github.kobaaiapps.waai.core;

import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;

/**
 * サーバーからの流れを読む（行と、行の後の二進）。BufferedReader は字に直してしまい二進を読めない＝自前で。
 * 行は改行まで（末尾の \r は捨てる・UTF-8）。長すぎる行（MAX）は壊れた流れとして IOException。
 */
public final class LineIn {
    /** 1 行の上限（最高の段の JPEG の base64 が 2MB 前後＝余裕を持たせる）。 */
    public static final int MAX = 16 * 1024 * 1024;
    private final InputStream in;
    private final byte[] buf = new byte[64 * 1024];
    private int pos, end;

    public LineIn(InputStream in) {
        this.in = in;
    }

    /**
     * （実機: 生の音は 1KB の行が毎秒 100 本＝64KB を頼む読みで、読むスレッドがスマホで 1 コアの 28%・X7 で 13%・GC も
     * ＝TLS の読み口が頼んだ大きさの分だけ写す・確保すると見た）: 1 回に頼むのは TLS の 1 塊の上限（16KB）まで。
     */
    static final int READ_MAX = 16 * 1024;

    private boolean fill() throws IOException {
        if (pos < end) return true;
        int n = in.read(buf, 0, Math.min(buf.length, READ_MAX));
        if (n <= 0) return false;
        pos = 0;
        end = n;
        return true;
    }

    /** 1 行（切れたら null）。 */
    public String readLine() throws IOException {
        java.io.ByteArrayOutputStream line = null;
        while (true) {
            // 改行の前に流れが終わった＝切れた。溜めた切れ端を行として返さない
            //（返すと印が合わず「鍵が違う」扱い＝3 秒待ちと「1台目を消すか…」のカードになっていた）
            if (!fill()) return null;
            int i = pos;
            while (i < end && buf[i] != '\n') i++;
            if (i < end) {   // 改行を見つけた
                String s;
                if (line == null) {
                    s = text(java.util.Arrays.copyOfRange(buf, pos, i), i - pos);
                } else {
                    line.write(buf, pos, i - pos);
                    s = text(line.toByteArray(), line.size());
                }
                pos = i + 1;
                return s;
            }
            if (line == null) line = new java.io.ByteArrayOutputStream(Math.max(256, (end - pos) * 2));
            line.write(buf, pos, end - pos);
            pos = end;
            if (line.size() > MAX) throw new IOException("line too long");
        }
    }

    private static String text(byte[] b, int n) {
        if (n > 0 && b[n - 1] == '\r') n--;
        return new String(b, 0, n, StandardCharsets.UTF_8);
    }

    /** ちょうど n バイト（途中で切れたら IOException）。 */
    public byte[] readBytes(int n) throws IOException {
        if (n < 0 || n > MAX) throw new IOException("bad length");
        byte[] out = new byte[n];
        int got = 0;
        while (got < n) {
            if (!fill()) throw new IOException("cut");
            int k = Math.min(n - got, end - pos);
            System.arraycopy(buf, pos, out, got, k);
            pos += k;
            got += k;
        }
        return out;
    }
}
