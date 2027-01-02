package io.github.kobaaiapps.waai.core;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.Socket;
import java.net.SocketAddress;
import java.net.SocketTimeoutException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayDeque;

/**
 * BLE の自前の通り道を Link から socket に見せる（Android に頼らない）。
 * - 書いたバイト（スマホ→PC の行）は Sink へ（BtHid が通知に分けて送る）。
 * - PC から書かれたバイト（RX への書き込み）は feed で入れ、読む側（Link）は soTimeout まで待つ。
 * - つなぐ（connect）と最初に「hello」の1行を送る＝サーバーは新しい会話（新しい合言葉）を始める。
 * - 閉じたら読む側は -1（Link はつなぎ直す）。中の上限（MAX_IN）を超えて溜まったら閉じる（PC が読まれない物を送り続けても溢れない）。
 */
public final class Pipe extends Socket {
    public interface Sink {
        /** 送る（列に積むだけ）。積めない（切れた・溢れた）時は false＝閉じる。 */
        boolean send(byte[] b);
    }

    public static final byte[] HELLO = "hello\n".getBytes(StandardCharsets.US_ASCII);
    public static final int MAX_IN = 64 * 1024;

    private final Sink sink;
    private final ArrayDeque<byte[]> in = new ArrayDeque<>();
    private int inBytes;
    private byte[] cur;
    private int curPos;
    private boolean closed;
    private int timeout;

    public Pipe(Sink sink) {
        this.sink = sink;
    }

    /** PC から書かれた分を入れる。 */
    public synchronized void feed(byte[] b) {
        if (closed || b == null || b.length == 0) return;
        if (inBytes + b.length > MAX_IN) {
            close0();
            return;
        }
        in.add(b.clone());
        inBytes += b.length;
        notifyAll();
    }

    @Override
    public void connect(SocketAddress to, int ms) throws IOException {
        if (isClosed() || !sink.send(HELLO.clone())) throw new IOException("ble side closed");
    }

    @Override
    public void connect(SocketAddress to) throws IOException {
        connect(to, 0);
    }

    @Override
    public void setTcpNoDelay(boolean on) {
    }

    @Override
    public synchronized void setSoTimeout(int ms) {
        timeout = ms;
    }

    @Override
    public synchronized int getSoTimeout() {
        return timeout;
    }

    @Override
    public synchronized boolean isClosed() {
        return closed;
    }

    @Override
    public boolean isConnected() {
        return !isClosed();
    }

    @Override
    public synchronized void close() {
        close0();
    }

    private void close0() {
        closed = true;
        in.clear();
        inBytes = 0;
        cur = null;
        notifyAll();
    }

    private synchronized int read1(byte[] b, int off, int len) throws IOException {
        long end = timeout > 0 ? System.nanoTime() + timeout * 1000000L : 0;
        while (!closed && (cur == null || curPos >= cur.length)) {
            byte[] next = in.poll();
            if (next != null) {
                inBytes -= next.length;
                cur = next;
                curPos = 0;
                continue;
            }
            long left = end == 0 ? 0 : (end - System.nanoTime()) / 1000000L;
            if (end != 0 && left <= 0) throw new SocketTimeoutException("ble side read");
            try {
                wait(end == 0 ? 0 : Math.max(1, left));
            } catch (InterruptedException e) {
                throw new java.io.InterruptedIOException();
            }
        }
        if (closed) return -1;
        int n = Math.min(len, cur.length - curPos);
        System.arraycopy(cur, curPos, b, off, n);
        curPos += n;
        return n;
    }

    private final InputStream input = new InputStream() {
        @Override
        public int read() throws IOException {
            byte[] one = new byte[1];
            int n = read1(one, 0, 1);
            return n < 0 ? -1 : one[0] & 0xff;
        }

        @Override
        public int read(byte[] b, int off, int len) throws IOException {
            if (len == 0) return 0;
            return read1(b, off, len);
        }
    };

    private final OutputStream output = new OutputStream() {
        @Override
        public void write(int b) throws IOException {
            write(new byte[]{(byte) b}, 0, 1);
        }

        @Override
        public void write(byte[] b, int off, int len) throws IOException {
            if (isClosed()) throw new IOException("ble side closed");
            byte[] c = new byte[len];
            System.arraycopy(b, off, c, 0, len);
            if (!sink.send(c)) {
                close();
                throw new IOException("ble side full");
            }
        }
    };

    @Override
    public InputStream getInputStream() {
        return input;
    }

    @Override
    public OutputStream getOutputStream() {
        return output;
    }
}
