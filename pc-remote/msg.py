"""サーバーが人に見せる字の置き場（キー → 日本語）。英語は今は作らない＝後で EN の表を足して t() で切り替える。
決まり: 1 文＝1 キー・値は名前つき（{model}）・連結で文を作らない。新しく書く字からここへ（前からある字は今は移さない）。
公開のビルドの画面の字は L(日本語, 英語)＝Windows の表示言語が日本語でなければ英語（自分用のビルドは日本語のまま）。"""
import sys


def ui_japanese():
    """画面の字を日本語にするか。"""
    import pcr_defaults
    if pcr_defaults.FLAVOR != "public" or sys.platform != "win32":
        return True
    try:
        import ctypes
        return (ctypes.windll.kernel32.GetUserDefaultUILanguage() & 0x3FF) == 0x11   # LANG_JAPANESE
    except (AttributeError, OSError, ImportError):
        return True


def L(ja, en):
    return ja if ui_japanese() else en


JA = {
    "usb.ask.title": "Wa-Ai: 電話の登録",
    "usb.ask.body": ("新しい電話「{model}」（通し番号の末尾 {tail}）を、この PC の Wa-Ai に登録しますか？\n\n"
                     "登録すると、その電話から LAN・Tailscale でもこの PC を操作できます。\n"
                     "覚えのない電話なら「いいえ」を押してください（{sec} 秒で閉じます）。"),
    "usb.log.hello": "USB の電話 {name}（{model}）へ「USB の先はこの PC」と知らせた（電話の答え {said}）",
    "usb.log.added": "USB の電話 {model} を自動で登録した（名前 {name}・{how}{old}）",
    "usb.log.nousb": "USB の電話 {model}: 電話が「USB から電気をもらっていない」と答えた（無線の adb？）＝USB の先にしない",
    "usb.log.gone": "USB の電話 {model}: 「はい」の後に抜かれた＝登録しない（挿し直すとまた聞く）",
    "usb.log.skip": "USB の電話 {model}: 少し前に断った電話＝今は聞かない（10 分あけてから挿し直す）",
    "usb.log.oldname": "同じ通し番号の前の名前 {names} が残っています（使わなければ revoke）",
    "usb.log.no": "USB の電話 {model} の登録を断った（{why}）＝{min} 分は聞かない",
    "usb.log.full": "USB の電話 {model}: 電話の PC の並びが一杯（8 台）＝登録しない（電話の ⚙ で要らない PC を消す）",
    "usb.log.old": "USB の電話 {model}: Wa-Ai の版が古い（{ver}）＝自動の登録・送り直しはしない（今まで通り 1台目だけ USB）",
    "usb.log.noapp": "USB の電話 {model}: Wa-Ai が入っていない＝何もしない",
    "usb.log.fail": "USB の電話 {model}: 送れなかった（{why}）＝{sec} 秒あけてやり直す",
    "usb.log.noident": "USB の自動登録: この PC の名前が id の形に合わない＝しない（config の label と PC の名前を確かめる）",
    "usb.log.unauth": "USB の電話 {serial4}: USB デバッグがまだ許されていない（電話の画面で「許可」）",
    "usb.how.on": "確認なし・許す通し番号",
    "usb.how.ask": "PC の画面で「はい」",
    "usb.why.no": "PC の画面で「いいえ」か時間切れ",
    "usb.why.gone": "確かめの間に抜かれた",
    "usb.why.list": "確認なしの PC で、許す通し番号（usb_autopair_serials）に無い",
    "list.noserial": "通し番号なし（USB の自動の印なし・使わなければ revoke）",
    "list.auto": "自動で登録 {at}",
    "cli.lost.sent": "送ったメッセージ（{n} 件）は届いていない可能性があります",
    "cli.lost.body": "送信できなかったメッセージ:\n{text}",
}

EN = {
    "usb.ask.title": "Wa-Ai: link this phone",
    "usb.ask.body": ("Link the new phone \"{model}\" (serial ending {tail}) to Wa-Ai on this PC?\n\n"
                     "Once linked, that phone can control this PC, also over your network or Tailscale.\n"
                     "If you don't know this phone, choose \"No\" (closes in {sec} seconds)."),
    "cli.lost.sent": "Your messages ({n}) may not have been delivered",
    "cli.lost.body": "Messages that weren't sent:\n{text}",
}

TABLES = {"ja": JA, "en": EN}
LANG = "ja"


def t(key, **kw):
    """キーの字に名前つきの値を入れる。無いキーはキーのまま（落とさない）。"""
    s = TABLES.get(LANG, JA).get(key) or JA.get(key) or key
    try:
        return s.format(**kw)
    except (KeyError, IndexError, ValueError):
        return s
