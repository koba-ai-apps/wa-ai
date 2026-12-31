// make-icons.mjs - Wa-Ai（公開版 Wa-Ai も自分用も同じ）のアイコンを、決まった画像 tact-icon/waai-icon-6B.svg から作り直す。
//   node tact-icon/make-icons.mjs [見え方の確かめ画像の道（png）]
// Playwright の Chromium で SVG を描いて PNG にし、ICO は PNG をそのまま束ねて書く（追加の部品なし）。playwright の場所は PLAYWRIGHT_DIR でも指せる。
// 作る物（どれも追跡する＝組み立てで毎回は作らない）:
//   pc-remote/installer/pc-remote.ico ........ サーバーの exe・インストーラー・QR のウィンドウ（16・24・32・48・64・128・256px）
//   pc-remote/installer/pc-remote-icon.png ... 同じ画像の 512px（元画像の控え）
//   pc-client/app/assets/tact.ico ............ PC 版の exe に埋める（build.rs が .res にして link に渡す）
//   pc-client/app/assets/tact-256.png ........ PC 版のウィンドウ・タスクバー（起動時に eframe の with_icon へ）
// スマホ（android-remote/res）は SVG の数字をそのまま vector drawable に写した手書き（ic_launcher_fg・_bg・_mono・ic_notify・ic_launcher）。ここでは作らない。
// ICO の 16・24px の層だけ waai-icon-6B-small.svg（W の線と丸を太くした版）から作る。
// 地は角丸の四角（角の外は透明）。SVG の viewBox は 0 0 108 108（Android のアダプティブアイコンと同じ）。
import { createRequire } from 'node:module';
import { readFileSync, writeFileSync, mkdirSync, readdirSync, existsSync } from 'node:fs';
import { homedir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = join(HERE, '..');
const SRC = join(HERE, 'waai-icon-6B.svg');
const SRC_SMALL = join(HERE, 'waai-icon-6B-small.svg');   // 16・24px の層だけ線を太くした版（ICO の小さい層だけ。32px 以上・PNG は元画像）
const SMALL_MAX = 24;
const CORNER = 0.2;                       // 角の丸み（一辺に対する半径の割合）
const ICO_SIZES = [16, 24, 32, 48, 64, 128, 256];
const OUT_ICO = [join(ROOT, 'pc-remote', 'installer', 'pc-remote.ico'), join(ROOT, 'pc-client', 'app', 'assets', 'tact.ico')];
const OUT_PNG = [[join(ROOT, 'pc-remote', 'installer', 'pc-remote-icon.png'), 512], [join(ROOT, 'pc-client', 'app', 'assets', 'tact-256.png'), 256]];

function loadPlaywright() {
  const req = createRequire(import.meta.url);
  const tries = [() => req('playwright')];
  if (process.env.PLAYWRIGHT_DIR) tries.push(() => req(process.env.PLAYWRIGHT_DIR));
  for (const c of [join(homedir(), 'AppData', 'Local', 'npm-cache', '_npx'), join(homedir(), '.npm', '_npx')]) {
    if (!existsSync(c)) continue;
    for (const d of readdirSync(c)) tries.push(() => req(join(c, d, 'node_modules', 'playwright')));
  }
  for (const f of tries) { try { return f(); } catch (_) { /* 次へ */ } }
  throw new Error('playwright が見つかりません（PLAYWRIGHT_DIR に playwright のフォルダを指定できます）');
}

async function launch(chromium) {
  try { return await chromium.launch(); } catch (e) {
    for (const b of [join(homedir(), 'AppData', 'Local', 'ms-playwright'), join(homedir(), '.cache', 'ms-playwright')]) {
      if (!existsSync(b)) continue;
      for (const d of readdirSync(b).sort().reverse()) {
        for (const rel of ['chrome-headless-shell-win64/chrome-headless-shell.exe', 'chrome-win64/chrome.exe', 'chrome-linux/chrome', 'chrome-linux/headless_shell']) {
          const p = join(b, d, ...rel.split('/'));
          if (d.startsWith('chromium') && existsSync(p)) {
            try { return await chromium.launch({ executablePath: p }); } catch (_) { /* 次の候補 */ }
          }
        }
      }
    }
    throw e;
  }
}

const innerOf = (f) => readFileSync(f, 'utf8').replace(/<svg[^>]*>/, '').replace('</svg>', '');
const INNER = innerOf(SRC), INNER_SMALL = innerOf(SRC_SMALL);
function html(size, inner = INNER) {
  return `<!doctype html><html><head><style>html,body{margin:0;padding:0;background:transparent}</style></head><body>`
    + `<div style="width:${size}px;height:${size}px;border-radius:${size * CORNER}px;overflow:hidden">`
    + `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 108 108" width="${size}" height="${size}" style="display:block">${inner}</svg></div></body></html>`;
}

/** PNG（バイト列）を束ねた ICO（Vista 以降の PNG 入り）。 */
function ico(pngs) {
  const head = Buffer.alloc(6); head.writeUInt16LE(1, 2); head.writeUInt16LE(pngs.length, 4);
  let off = 6 + 16 * pngs.length;
  const ents = pngs.map(([size, buf]) => {
    const e = Buffer.alloc(16);
    e[0] = size >= 256 ? 0 : size; e[1] = size >= 256 ? 0 : size; e.writeUInt16LE(1, 4); e.writeUInt16LE(32, 6);
    e.writeUInt32LE(buf.length, 8); e.writeUInt32LE(off, 12); off += buf.length;
    return e;
  });
  return Buffer.concat([head, ...ents, ...pngs.map(([, b]) => b)]);
}

const { chromium } = loadPlaywright();
const browser = await launch(chromium);
try {
  const shoot = async (size, inner = INNER) => {
    const page = await browser.newPage({ viewport: { width: size, height: size }, deviceScaleFactor: 1 });
    await page.setContent(html(size, inner));
    const buf = await page.screenshot({ omitBackground: true, clip: { x: 0, y: 0, width: size, height: size } });
    await page.close();
    return buf;
  };
  const pngs = [];
  for (const s of ICO_SIZES) pngs.push([s, await shoot(s, s <= SMALL_MAX ? INNER_SMALL : INNER)]);
  for (const p of OUT_ICO) { mkdirSync(dirname(p), { recursive: true }); writeFileSync(p, ico(pngs)); console.log('作りました:', p); }
  for (const [p, s] of OUT_PNG) { mkdirSync(dirname(p), { recursive: true }); writeFileSync(p, await shoot(s)); console.log('作りました:', p); }
  // 見え方の確かめ（任意）: 16・24・32 px の「元画像のまま（前）」と「ICO の層（後）」を、実寸（白地・黒地）と 4 倍の拡大で1枚に並べる（追跡しない）
  if (process.argv[2]) {
    const SIZES = [16, 24, 32];
    const before = {};
    for (const s of SIZES) before[s] = await shoot(s);
    const img = (buf, s, z) => `<img src="data:image/png;base64,${buf.toString('base64')}" width="${s * z}" height="${s * z}" style="image-rendering:${z > 1 ? 'pixelated' : 'auto'}">`;
    const cells = (bufs, z) => SIZES.map((s) => `<div style="margin:6px;text-align:center;font:11px sans-serif">${img(bufs(s), s, z)}<br>${s}px${z > 1 ? ' x' + z : ''}</div>`).join('');
    const after = (s) => pngs.find(([k]) => k === s)[1];
    const block = (title, bufs) => `<div style="margin-bottom:10px"><div style="font:bold 12px sans-serif;margin:4px">${title}</div>`
      + `<div style="display:flex;align-items:end">${cells(bufs, 1)}<div style="background:#222;display:flex;align-items:end;margin-left:10px">${cells(bufs, 1)}</div></div>`
      + `<div style="display:flex;align-items:end">${cells(bufs, 4)}</div></div>`;
    const sheet = `<body style="margin:0;background:#fff;padding:10px;display:flex;gap:30px">${block('前（元絵のまま）', (s) => before[s])}${block('後（16・24px は太い版）', after)}</body>`;
    const page = await browser.newPage({ viewport: { width: 1000, height: 400 } });
    await page.setContent(sheet);
    await page.screenshot({ path: process.argv[2], fullPage: true });
    console.log('見え方:', process.argv[2]);
  }
} finally {
  await browser.close();
}
