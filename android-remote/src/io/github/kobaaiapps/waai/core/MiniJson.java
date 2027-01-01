package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * ごく小さい JSON の読み手（Android に頼らない＝org.json を使わない・試験が JVM だけで回る）。
 * サーバーの表（cli opts）を読むためだけ。object→Map（入れた順）・array→List・string→String・数→Double・true／false→Boolean・null→NULL。
 * 形が違う・深すぎる（DEPTH を越える）・後ろに余りがある時は IllegalArgumentException（呼ぶ側が捕まえて「読めない」にする）。
 */
final class MiniJson {
    /** JSON の null（Map・List に null を入れず、欄が「ある」ことは見分けられるように）。 */
    static final Object NULL = new Object();
    private static final int DEPTH = 8;

    private final String s;
    private int i;

    private MiniJson(String s) {
        this.s = s;
    }

    static Object parse(String text) {
        if (text == null) throw new IllegalArgumentException("null");
        MiniJson p = new MiniJson(text);
        Object v = p.value(0);
        p.ws();
        if (p.i != p.s.length()) throw new IllegalArgumentException("trailing");
        return v;
    }

    private void ws() {
        while (i < s.length()) {
            char c = s.charAt(i);
            if (c == ' ' || c == '\t' || c == '\n' || c == '\r') i++;
            else break;
        }
    }

    private Object value(int depth) {
        if (depth > DEPTH) throw new IllegalArgumentException("deep");
        ws();
        if (i >= s.length()) throw new IllegalArgumentException("eof");
        char c = s.charAt(i);
        if (c == '{') return object(depth);
        if (c == '[') return array(depth);
        if (c == '"') return string();
        if (s.startsWith("true", i)) {
            i += 4;
            return Boolean.TRUE;
        }
        if (s.startsWith("false", i)) {
            i += 5;
            return Boolean.FALSE;
        }
        if (s.startsWith("null", i)) {
            i += 4;
            return NULL;
        }
        return number();
    }

    private Map<String, Object> object(int depth) {
        Map<String, Object> m = new LinkedHashMap<>();
        i++;   // {
        ws();
        if (i < s.length() && s.charAt(i) == '}') {
            i++;
            return m;
        }
        while (true) {
            ws();
            if (i >= s.length() || s.charAt(i) != '"') throw new IllegalArgumentException("key");
            String k = string();
            ws();
            if (i >= s.length() || s.charAt(i) != ':') throw new IllegalArgumentException("colon");
            i++;
            m.put(k, value(depth + 1));
            ws();
            if (i >= s.length()) throw new IllegalArgumentException("eof");
            char c = s.charAt(i++);
            if (c == '}') return m;
            if (c != ',') throw new IllegalArgumentException("comma");
        }
    }

    private List<Object> array(int depth) {
        List<Object> l = new ArrayList<>();
        i++;   // [
        ws();
        if (i < s.length() && s.charAt(i) == ']') {
            i++;
            return l;
        }
        while (true) {
            l.add(value(depth + 1));
            ws();
            if (i >= s.length()) throw new IllegalArgumentException("eof");
            char c = s.charAt(i++);
            if (c == ']') return l;
            if (c != ',') throw new IllegalArgumentException("comma");
        }
    }

    private String string() {
        StringBuilder b = new StringBuilder();
        i++;   // "
        while (true) {
            if (i >= s.length()) throw new IllegalArgumentException("eof");
            char c = s.charAt(i++);
            if (c == '"') return b.toString();
            if (c < 0x20) throw new IllegalArgumentException("control");
            if (c != '\\') {
                b.append(c);
                continue;
            }
            if (i >= s.length()) throw new IllegalArgumentException("eof");
            char e = s.charAt(i++);
            switch (e) {
                case '"': b.append('"'); break;
                case '\\': b.append('\\'); break;
                case '/': b.append('/'); break;
                case 'b': b.append('\b'); break;
                case 'f': b.append('\f'); break;
                case 'n': b.append('\n'); break;
                case 'r': b.append('\r'); break;
                case 't': b.append('\t'); break;
                case 'u':
                    if (i + 4 > s.length()) throw new IllegalArgumentException("eof");
                    int v = 0;
                    for (int k = 0; k < 4; k++) {
                        int d = Character.digit(s.charAt(i + k), 16);
                        if (d < 0) throw new IllegalArgumentException("hex");
                        v = v * 16 + d;
                    }
                    i += 4;
                    b.append((char) v);
                    break;
                default: throw new IllegalArgumentException("escape");
            }
        }
    }

    private Double number() {
        int st = i;
        while (i < s.length() && "+-0123456789.eE".indexOf(s.charAt(i)) >= 0) i++;
        if (i == st) throw new IllegalArgumentException("value");
        try {
            return Double.valueOf(s.substring(st, i));
        } catch (NumberFormatException e) {
            throw new IllegalArgumentException("number");
        }
    }
}
