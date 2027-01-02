//! プレビューの外側のページ（幅の切り替え・最初から動かす・外の部品を許す・claude.ai で開く・閉じる）と、守りの頭の字。
//! ページの script と style は自分の物だけ（CSP の nonce）。束の中の HTML は `<iframe sandbox="allow-scripts allow-forms">` で出す。

use super::Meta;
use pc_core::i18n::{Lang, lang, t as tr, tf};

/// 中の文書に使わせないブラウザの機能。
pub const PERMISSIONS_POLICY: &str = "accelerometer=(), autoplay=(), camera=(), clipboard-read=(), clipboard-write=(), display-capture=(), fullscreen=(), geolocation=(), gyroscope=(), hid=(), magnetometer=(), microphone=(), midi=(), payment=(), publickey-credentials-get=(), screen-wake-lock=(), serial=(), usb=()";

/// 束の中のファイルに付ける CSP。`base` はその束だけの住所（`/` で終わる）。`external` は「外の部品を許す」を押した方。
/// `connect-src` はどちらでも束の中だけ。
pub fn inner_csp(base: &str, external: bool) -> String {
    let x = if external { " https:" } else { "" };
    format!(
        "sandbox allow-scripts allow-forms; default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval' {base} blob:{x}; style-src 'unsafe-inline' {base}{x}; \
img-src data: blob: {base}{x}; font-src data: {base}{x}; media-src data: blob: {base}{x}; connect-src data: blob: {base}; worker-src blob:; \
frame-src {base}; form-action 'none'; base-uri 'none'; object-src 'none'"
    )
}

/// 外側のページの CSP。`frames` は中の枠が行ってよい住所（中の script が自分で別の所へ移ろうとしても、ここで止まる）。
pub fn outer_csp(nonce: &str, frames: &str) -> String {
    format!("default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; frame-src {frames}; base-uri 'none'; form-action 'none'; object-src 'none'; frame-ancestors 'none'")
}

/// 外側のページの字（開いた時の言葉で固める）。
pub struct Words {
    pub html_lang: &'static str,
    artifact: &'static str,
    width: &'static str,
    phone: &'static str,
    tablet: &'static str,
    desktop: &'static str,
    fit: &'static str,
    restart: &'static str,
    blocked: String,
    allow: &'static str,
    allowed: &'static str,
    claude: &'static str,
    close: &'static str,
    close_hint: &'static str,
    moved: &'static str,
}

impl Words {
    pub fn now(ext: u64) -> Words {
        Words {
            html_lang: if lang() == Lang::En { "en" } else { "ja" },
            artifact: tr("preview.artifact"),
            width: tr("preview.width"),
            phone: tr("preview.phone"),
            tablet: tr("preview.tablet"),
            desktop: tr("preview.desktop"),
            fit: tr("preview.fit"),
            restart: tr("preview.restart"),
            blocked: tf("preview.ext_blocked", &[("n", &ext.to_string())]),
            allow: tr("preview.ext_allow"),
            allowed: tr("preview.ext_allowed"),
            claude: tr("preview.claude"),
            close: tr("preview.close"),
            close_hint: tr("preview.close_hint"),
            moved: tr("preview.moved"),
        }
    }
}

/// HTML の字と属性に入れる時の置き換え。
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

const STYLE: &str = ":root{color-scheme:light dark}\
*{box-sizing:border-box}\
html,body{height:100%;margin:0}\
body{display:flex;flex-direction:column;font-family:system-ui,sans-serif;font-size:14px;background:Canvas;color:CanvasText}\
header{display:flex;flex-wrap:wrap;align-items:center;gap:8px;padding:8px;border-bottom:1px solid #8886}\
h1{font-size:15px;margin:0;max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}\
.tag,.note{font-size:12px;opacity:.75}\
.group{display:flex;flex-wrap:wrap;gap:4px}\
button,a.button{font:inherit;padding:5px 10px;border:1px solid #8888;border-radius:6px;background:ButtonFace;color:ButtonText;text-decoration:none;cursor:pointer}\
button[aria-pressed=true]{background:Highlight;color:HighlightText;border-color:Highlight}\
p{margin:0;padding:8px;border-bottom:1px solid #8886}\
main{flex:1;min-height:0;overflow:auto}\
iframe{display:block;width:100%;height:100%;margin:0 auto;border:0;background:#fff}\
[hidden]{display:none}";

const SCRIPT: &str = "(()=>{\
let view=document.getElementById('view');\
let src=view.getAttribute('src');\
let width='';\
const moved=document.getElementById('moved');\
document.addEventListener('securitypolicyviolation',e=>{if(e.effectiveDirective==='frame-src')moved.hidden=false});\
const size=()=>{view.style.width=width?width+'px':''};\
const load=()=>{const next=view.cloneNode(false);next.setAttribute('src',src);view.replaceWith(next);view=next;size();moved.hidden=true};\
for(const b of document.querySelectorAll('[data-width]'))b.addEventListener('click',()=>{\
width=b.dataset.width;\
for(const o of document.querySelectorAll('[data-width]'))o.setAttribute('aria-pressed',String(o===b));\
size()});\
document.getElementById('restart').addEventListener('click',load);\
const allow=document.getElementById('allow');\
if(allow)allow.addEventListener('click',()=>{\
src=allow.dataset.src;load();\
document.getElementById('note').textContent=allow.dataset.done;\
allow.hidden=true});\
document.getElementById('close').addEventListener('click',()=>{\
window.close();\
setTimeout(()=>{view.remove();document.getElementById('closed').hidden=false},100)});\
})();";

/// 外側のページ。`blocked`・`external` は始めの HTML の住所（`external` は外の部品がある時だけ）。
pub fn outer_html(nonce: &str, meta: &Meta, w: &Words, blocked: &str, external: Option<&str>) -> String {
    let title = escape(&meta.title);
    let tag = if meta.artifact { format!("<span class=\"tag\">{}</span>", escape(w.artifact)) } else { String::new() };
    let widths: String = [("390", w.phone), ("820", w.tablet), ("1280", w.desktop), ("", w.fit)]
        .iter()
        .map(|(px, label)| format!("<button type=\"button\" data-width=\"{px}\" aria-pressed=\"{}\">{}</button>", px.is_empty(), escape(label)))
        .collect();
    let allow = external.map_or_else(String::new, |x| {
        format!(
            "<span class=\"note\" id=\"note\">{}</span><button type=\"button\" id=\"allow\" data-src=\"{}\" data-done=\"{}\">{}</button>",
            escape(&w.blocked),
            escape(x),
            escape(w.allowed),
            escape(w.allow)
        )
    });
    let claude = if meta.url.is_empty() {
        String::new()
    } else {
        format!("<a class=\"button\" href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a>", escape(&meta.url), escape(w.claude))
    };
    format!(
        "<!doctype html>\n<html lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<title>{title}</title>\n<style nonce=\"{nonce}\">{STYLE}</style>\n</head>\n<body>\n\
<header><h1>{title}</h1>{tag}<div class=\"group\" role=\"group\" aria-label=\"{width}\">{widths}</div>\
<button type=\"button\" id=\"restart\">{restart}</button>{allow}{claude}<button type=\"button\" id=\"close\">{close}</button></header>\n\
<p id=\"closed\" hidden>{hint}</p>\n<p id=\"moved\" role=\"alert\" hidden>{moved}</p>\n\
<main><iframe id=\"view\" sandbox=\"allow-scripts allow-forms\" referrerpolicy=\"no-referrer\" title=\"{title}\" src=\"{src}\"></iframe></main>\n\
<script nonce=\"{nonce}\">{SCRIPT}</script>\n</body>\n</html>\n",
        lang = w.html_lang,
        width = escape(w.width),
        restart = escape(w.restart),
        close = escape(w.close),
        hint = escape(w.close_hint),
        moved = escape(w.moved),
        src = escape(blocked),
    )
}
