package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.content.Context;
import android.text.Editable;
import android.text.InputType;
import android.view.KeyEvent;
import android.view.View;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;

import io.github.kobaaiapps.waai.core.Term;

/**
 * ターミナルの直接入力の受け手（見えない小さな部品・フォーカスとキーボードのつなぎだけを持つ）。
 * キーボード（IME）の確定した字・キーを core/Term の VT の字にして Sink へ渡す（PC へ 1 つずつ送る＝PSReadLine の ↑ の履歴・Ctrl+R の逆検索・Tab の補完が効く）。
 * <ul>
 * <li>英数（既定）: 入力の種類は「見えるパスワード」＋候補なし＝打った字がその場で確定して来る（Termux と同じ・キーボードに命令を覚えさせない）。</li>
 * <li>日本語（追加キーの「日本語」）: 普通の字の入力＝変換中の字は送らず（Sink.composing で画面に出す）、確定した字（commitText・finishComposingText）だけ送る。</li>
 * <li>Backspace は DEL（0x7f）・Enter は CR・外付けのキーボードの矢印・Ctrl＋字・Alt も VT の印に。Ctrl・Alt の固定（追加キー）は Sink.mods。</li>
 * <li>改行を含む確定の字（キーボードのクリップボードからの貼り付け）は Sink.paste（相手が頼めば ESC[200~ で囲む）。</li>
 * </ul>
 * 自動入力の担当には覚えさせない（以前の守りのまま・画面の写しを止める FLAG_SECURE は RemoteActivity が開いている間付ける）。
 */
final class TermInputView extends View {
    interface Sink {
        /** 打った字・キー（VT の印にした字）を送る。 */
        void keys(String vt);

        /** 貼り付け（改行を含む確定の字）。 */
        void paste(String text);

        /** 変換中の字（空＝変換していない）。 */
        void composing(String text);

        /** Ctrl・Alt の固定（追加キー）。 */
        Term.Mods mods();

        /** 相手がカーソルキーの型を頼んでいるか。 */
        boolean appCursor();
    }

    private final Sink sink;
    private boolean japanese;

    TermInputView(Context c, Sink sink) {
        super(c);
        this.sink = sink;
        setFocusable(true);
        setFocusableInTouchMode(true);
        setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
        setContentDescription(Msg.t("term.input_desc"));
    }

    boolean japanese() {
        return japanese;
    }

    /** 日本語入力（確定で送る）と英数（1 字ずつ）を切り替える（キーボードを繋ぎ直す）。 */
    void setJapanese(boolean on) {
        if (japanese == on) return;
        japanese = on;
        InputMethodManager im = (InputMethodManager) getContext().getSystemService(Context.INPUT_METHOD_SERVICE);
        if (im != null) im.restartInput(this);
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return true;
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo o) {
        // 日本語は変換の候補が要る（候補なしの印を付けない）。学習はどちらもさせない（IME_FLAG_NO_PERSONALIZED_LEARNING）
        o.inputType = japanese ? InputType.TYPE_CLASS_TEXT
                : InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
        o.imeOptions = EditorInfo.IME_ACTION_NONE | EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_FLAG_NO_FULLSCREEN
                | EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING;
        o.initialSelStart = 0;
        o.initialSelEnd = 0;
        return new Conn();
    }

    /** キーボードとのつなぎ（字は手元の Editable にためて、確定したら送って空にする＝Termux と同じ）。 */
    private final class Conn extends BaseInputConnection {
        Conn() {
            super(TermInputView.this, true);
        }

        @Override
        public boolean commitText(CharSequence text, int newCursorPosition) {
            super.commitText(text, newCursorPosition);
            flush();
            return true;
        }

        @Override
        public boolean setComposingText(CharSequence text, int newCursorPosition) {
            super.setComposingText(text, newCursorPosition);
            sink.composing(getEditable().toString());
            return true;
        }

        @Override
        public boolean finishComposingText() {
            super.finishComposingText();
            flush();
            return true;
        }

        @Override
        public boolean deleteSurroundingText(int before, int after) {
            Editable e = getEditable();
            if (e != null && e.length() > 0) return super.deleteSurroundingText(before, after);   // まだ送っていない字の中
            for (int i = 0; i < before; i++) send(Term.keySeq(Term.Key.BACKSPACE, false, false, false, false));
            for (int i = 0; i < after; i++) send(Term.keySeq(Term.Key.DELETE, false, false, false, false));
            return true;
        }

        @Override
        public boolean performEditorAction(int action) {
            send("\r");
            return true;
        }

        /** 確定した字を送って空にする。 */
        private void flush() {
            Editable e = getEditable();
            if (e == null) return;
            String s = e.toString();
            e.clear();
            sink.composing("");
            if (s.isEmpty()) return;
            if (s.length() > 1 && s.indexOf('\n') >= 0) {
                sink.paste(s);
                return;
            }
            Term.Mods m = sink.mods();
            send(Term.typed(s, m.ctrl(), m.alt()));
        }
    }

    private void send(String vt) {
        if (vt == null || vt.isEmpty()) return;
        sink.keys(vt);
    }

    @Override
    public boolean onKeyDown(int code, KeyEvent e) {
        String vt = keyVt(code, e);
        if (vt == null) return super.onKeyDown(code, e);
        send(vt);
        return true;
    }

    /** キーボードのキー（外付け・キーボードが送るキー）→ 送る字。当てはまらない（戻る・音量等）は null。 */
    private String keyVt(int code, KeyEvent e) {
        Term.Mods m = sink.mods();
        boolean ctrl = e.isCtrlPressed() || m.ctrl(), alt = e.isAltPressed() || m.alt(), shift = e.isShiftPressed();
        Term.Key k = special(code);
        if (k != null) return Term.keySeq(k, ctrl, alt, shift, sink.appCursor());
        int uc = e.getUnicodeChar(e.getMetaState() & ~(KeyEvent.META_CTRL_MASK | KeyEvent.META_ALT_MASK));
        if (uc <= 0) return null;   // 字の無いキー・合成の印（KeyCharacterMap.COMBINING_ACCENT は負の数）
        return Term.typed(new String(Character.toChars(uc)), ctrl, alt);
    }

    private static Term.Key special(int code) {
        switch (code) {
            case KeyEvent.KEYCODE_DEL: return Term.Key.BACKSPACE;
            case KeyEvent.KEYCODE_FORWARD_DEL: return Term.Key.DELETE;
            case KeyEvent.KEYCODE_ENTER:
            case KeyEvent.KEYCODE_NUMPAD_ENTER: return Term.Key.ENTER;
            case KeyEvent.KEYCODE_TAB: return Term.Key.TAB;
            case KeyEvent.KEYCODE_ESCAPE: return Term.Key.ESC;
            case KeyEvent.KEYCODE_DPAD_UP: return Term.Key.UP;
            case KeyEvent.KEYCODE_DPAD_DOWN: return Term.Key.DOWN;
            case KeyEvent.KEYCODE_DPAD_LEFT: return Term.Key.LEFT;
            case KeyEvent.KEYCODE_DPAD_RIGHT: return Term.Key.RIGHT;
            case KeyEvent.KEYCODE_MOVE_HOME: return Term.Key.HOME;
            case KeyEvent.KEYCODE_MOVE_END: return Term.Key.END;
            case KeyEvent.KEYCODE_PAGE_UP: return Term.Key.PGUP;
            case KeyEvent.KEYCODE_PAGE_DOWN: return Term.Key.PGDN;
            case KeyEvent.KEYCODE_INSERT: return Term.Key.INSERT;
            case KeyEvent.KEYCODE_F1: return Term.Key.F1;
            case KeyEvent.KEYCODE_F2: return Term.Key.F2;
            case KeyEvent.KEYCODE_F3: return Term.Key.F3;
            case KeyEvent.KEYCODE_F4: return Term.Key.F4;
            case KeyEvent.KEYCODE_F5: return Term.Key.F5;
            case KeyEvent.KEYCODE_F6: return Term.Key.F6;
            case KeyEvent.KEYCODE_F7: return Term.Key.F7;
            case KeyEvent.KEYCODE_F8: return Term.Key.F8;
            case KeyEvent.KEYCODE_F9: return Term.Key.F9;
            case KeyEvent.KEYCODE_F10: return Term.Key.F10;
            case KeyEvent.KEYCODE_F11: return Term.Key.F11;
            case KeyEvent.KEYCODE_F12: return Term.Key.F12;
            default: return null;
        }
    }
}
