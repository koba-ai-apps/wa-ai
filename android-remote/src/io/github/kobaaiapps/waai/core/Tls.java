package io.github.kobaaiapps.waai.core;

import java.io.IOException;
import java.net.Socket;
import java.security.GeneralSecurityException;
import java.security.MessageDigest;
import java.security.cert.CertificateException;
import java.security.cert.X509Certificate;

import javax.net.ssl.SSLContext;
import javax.net.ssl.SSLSocket;
import javax.net.ssl.TrustManager;
import javax.net.ssl.X509TrustManager;

/**
 * PC のサーバーとの TLS 1.3（以前の1: 自作の暗号はしない＝Android 標準の SSLSocket）。
 * 相手の証明書は鎖・名前を見ず、**pair で受け取った値（DER の SHA-256）と同じ時だけ**話す＝拠点の Wi-Fi に入れる人にも読めない・成りすませない。
 * USB（127.0.0.1）も同じ道を通す（1本にする）。
 */
public final class Tls {
    private Tls() {}

    /** 証明書の値が違う（PC の証明書を作り直した・偽のサーバー）。 */
    public static final class PinMismatch extends CertificateException {
        PinMismatch() {
            super("pin");
        }
    }

    /** 証明書の値（DER の SHA-256 の16進）＝pc_remote.cert_pin と同じ。 */
    public static String pin(byte[] der) {
        try {
            return Proto.hex(MessageDigest.getInstance("SHA-256").digest(der));
        } catch (GeneralSecurityException e) {
            throw new IllegalStateException(e);
        }
    }

    static X509TrustManager pinned(final String want) {
        return new X509TrustManager() {
            public void checkClientTrusted(X509Certificate[] chain, String auth) throws CertificateException {
                throw new CertificateException("client");
            }

            public void checkServerTrusted(X509Certificate[] chain, String auth) throws CertificateException {
                if (chain == null || chain.length == 0 || want == null) throw new PinMismatch();
                byte[] a = pin(chain[0].getEncoded()).getBytes(java.nio.charset.StandardCharsets.US_ASCII);
                byte[] b = want.getBytes(java.nio.charset.StandardCharsets.US_ASCII);
                if (!MessageDigest.isEqual(a, b)) throw new PinMismatch();
            }

            public X509Certificate[] getAcceptedIssuers() {
                return new X509Certificate[0];
            }
        };
    }

    /** つないだ素の socket の上で TLS 1.3 の握手をする（timeoutMs で切る）。値が違えば PinMismatch を原因に持つ IOException。 */
    public static SSLSocket wrap(Socket raw, String host, int port, String pinHex, int timeoutMs) throws IOException {
        SSLContext ctx;
        try {
            ctx = SSLContext.getInstance("TLSv1.3");
            ctx.init(null, new TrustManager[]{pinned(pinHex)}, null);
        } catch (GeneralSecurityException e) {
            throw new IOException(e);
        }
        SSLSocket s = (SSLSocket) ctx.getSocketFactory().createSocket(raw, host, port, true);
        s.setEnabledProtocols(new String[]{"TLSv1.3"});
        s.setSoTimeout(timeoutMs);
        s.startHandshake();
        return s;
    }

    /** 例外の原因をたどって、証明書の値が違ったせいか。 */
    public static boolean isPinMismatch(Throwable t) {
        for (int i = 0; t != null && i < 10; i++, t = t.getCause()) {
            if (t instanceof PinMismatch) return true;
            if (t.getMessage() != null && t.getMessage().contains("PinMismatch")) return true;
        }
        return false;
    }
}
