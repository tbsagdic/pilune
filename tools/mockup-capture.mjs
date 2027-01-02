// Chụp mockup làm ảnh mẫu và xuất icon cho bộ vẽ. Cần Node 22 trở lên và Chrome hoặc Edge.
//   node tools/mockup-capture.mjs            chụp mọi trạng thái vào docs/mockup/reference/
//   node tools/mockup-capture.mjs viec bao   chỉ chụp các trạng thái này
//   node tools/mockup-capture.mjs --logo     xuất crates/app/pilune.res và crates/clean/pilune-clean.res: icon và tên của file chạy
//   node tools/mockup-capture.mjs --icon     xuất crates/ui/src/icons.rs và crates/ui/assets/icon-color.bin
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve, dirname } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { inflateSync } from 'node:zlib';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const page = pathToFileURL(join(root, 'docs/mockup/index.html')).href;
const args = process.argv.slice(2), isIcon = args.includes('--icon'), isLogo = args.includes('--logo'), picked = args.filter(a => !a.startsWith('--'));
const browser = [process.env.ProgramFiles, process.env['ProgramFiles(x86)'], process.env.LOCALAPPDATA].filter(Boolean)
  .flatMap(d => [join(d, 'Google/Chrome/Application/chrome.exe'), join(d, 'Microsoft/Edge/Application/msedge.exe')]).find(existsSync);
if (!browser) throw new Error('Không thấy Chrome hoặc Edge');

const profile = mkdtempSync(join(tmpdir(), 'pilune-mockup-'));
const p = spawn(browser, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--hide-scrollbars', '--force-prefers-reduced-motion',
  '--force-color-profile=srgb', '--allow-file-access-from-files', '--no-first-run', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
const wsUrl = await new Promise((ok, fail) => { let s = ''; p.stderr.on('data', d => { s += d; const m = s.match(/ws:\/\/\S+/); if (m) ok(m[0]); }); p.on('exit', () => fail(new Error(s))); });
const ws = new WebSocket(wsUrl); await new Promise(ok => ws.onopen = ok);
let count = 0; const pending = new Map();
ws.onmessage = e => { const m = JSON.parse(e.data); if (m.id) { const c = pending.get(m.id); pending.delete(m.id); m.error ? c[1](new Error(m.error.message)) : c[0](m.result); } };
const call = (method, params = {}, sessionId) => new Promise((ok, fail) => { pending.set(++count, [ok, fail]); ws.send(JSON.stringify({ id: count, method, params, sessionId })); });
const openPage = async (wide, tall, ratio = 1) => {
  const { targetId } = await call('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await call('Target.attachToTarget', { targetId, flatten: true });
  const g = (m, q) => call(m, q, sessionId);
  await g('Emulation.setDeviceMetricsOverride', { width: wide, height: tall, deviceScaleFactor: ratio, mobile: false });
  await g('Page.enable');
  const js = async expr => { const r = await g('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text); return r.result.value; };
  await g('Page.navigate', { url: page });
  await js(`new Promise(ok=>{const t=()=>document.readyState=='complete'&&window.D1?document.fonts.ready.then(ok):setTimeout(t,30);t()})`).catch(async () => { await new Promise(r => setTimeout(r, 400)); await js('document.fonts.ready.then(()=>1)'); });
  return { g, js };
};

// Mô tả từng phần tử đang thấy: vị trí tính từ góc trái trên của khung chụp.
const MEASURE = `(picked)=>{const root=document.querySelector(picked),z=root.getBoundingClientRect(),out=[];
const walk=e=>{const c=getComputedStyle(e),r=e.getBoundingClientRect();if(c.display=='none'||c.visibility=='hidden'||+c.opacity==0||(!r.width&&!r.height))return;
const text=[...e.childNodes].filter(n=>n.nodeType==3&&n.data.trim()).map(n=>n.data.trim()).join(' '),o={class:e.getAttribute('class')||e.tagName.toLowerCase(),x:+(r.x-z.x).toFixed(2),y:+(r.y-z.y).toFixed(2),w:+r.width.toFixed(2),h:+r.height.toFixed(2)};
if(text)Object.assign(o,{text,size:parseFloat(c.fontSize),weight:+c.fontWeight,color:c.color},c.letterSpacing!='normal'?{letter_spacing:parseFloat(c.letterSpacing)}:{});
if(c.backgroundColor!='rgba(0, 0, 0, 0)')o.background=c.backgroundColor;if(c.backgroundImage.startsWith('linear'))o.gradient=c.backgroundImage;if(parseFloat(c.borderRadius))o.radius=c.borderRadius;if(e.matches('i.m')){o.color=c.backgroundColor;delete o.background}
out.push(o);if(e.tagName!='svg')for(const x of e.children)walk(x)};walk(root);return{width:+z.width.toFixed(2),height:+z.height.toFixed(2),parts:out}}`;

// File names of the reference images, by group and state in the prototype.
const NAMES = {"bang-agent":"panel-agent","bang-bao":"panel-notices","bang-dat":"panel-timer-set","bang-dem":"panel-timer-running","bang-nha":"panel-home","bang-nhagio":"panel-home-timer","bang-nhaimlang":"panel-home-muted","bang-tap":"panel-focus","bang-tap-focus":"panel-focus-running","bang-viec":"panel-todos","bang-viec-focus":"panel-todos-typing","bang3-code":"panel3-code","bang3-cong":"panel3-ports","bang3-gan":"panel3-hooks","bang3-may":"panel3-sites","bang3-nha":"panel3-home","cc-am":"cc-sound","cc-chinh":"cc-main","cc-man":"cc-display","pill-cauhinh":"pill-config","pill-hetgio":"pill-times-up","pill-hoi":"pill-question","pill-loi":"pill-error","pill-xong":"pill-finished","start-duan":"start-project","start-gio":"start-timer","start-khong":"start-empty","start-nha":"start-home","start-tatca":"start-all","start-tinh":"start-math","thanh-clock":"bar-clock","thanh-clock-notch":"bar-clock-notch","thanh-music":"bar-music","thanh-music-notch":"bar-music-notch","thanh3-music":"bar3-music","the-ai":"card-ai","the-cuaso":"card-windows","the-menuapp":"menu-app","the-menupill":"menu-pill","the-pc-clean":"card-pc-clean","the-pc-cpu":"card-pc-cpu","the-pc-gpu":"card-pc-gpu","the-pc-ram":"card-pc-ram","the-tray":"card-tray","the3-ai-token":"card3-ai-tokens","the3-github":"card3-github","the3-repo":"card3-repo","the3-walls":"card3-walls"};
const shoot = async () => {
  const out = join(root, 'docs/mockup/reference'); mkdirSync(out, { recursive: true });
  const { g, js } = await openPage(1920 + 48, 1300);
  await js(`document.querySelector('.page').style.maxWidth='none';document.querySelector('#stage').style.width='1920px';fit()`);
  const name = await js('({...D1.ten,...D2.ten,...D3.ten})'), jobs = [];
  for (const [group, states] of Object.entries(name)) for (const t of states) { jobs.push([group, t, 'float']); if (group == 'thanh') jobs.push([group, t, 'notch']); }
  let n = 0;
  for (const [group, t, shape] of jobs) {
    const raw = `${group}-${t.replace('/', '-')}${shape == 'notch' ? '-notch' : ''}`, file = NAMES[raw] ?? raw;
    if (picked.length && !picked.includes(t) && !picked.includes(file)) continue;
    const sel = await js(`[D1,D2,D3].find(d=>d.ten[${JSON.stringify(group)}]).mo(${JSON.stringify(group)},${JSON.stringify(t)},${JSON.stringify(shape)})`);
    await js('new Promise(r=>setTimeout(r,260))');
    // Ẩn hình nền để ảnh mẫu chỉ còn phần Pilune vẽ, trên nền xám đều.
    await js(`document.querySelectorAll('#desk .bg').forEach(e=>e.style.visibility='hidden');document.querySelector('#desk').style.background='#808080'`);
    const o = await js(`(${MEASURE})(${JSON.stringify(sel)})`);
    const r = await js(`(()=>{const r=document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect(),d=document.querySelector('#desk').getBoundingClientRect();return ${group.startsWith('thanh')}?{x:d.x,y:d.y,width:1920,height:60}:{x:Math.floor(r.x)-24,y:Math.floor(r.y)-10,width:Math.ceil(r.width)+48,height:Math.ceil(r.height)+40}})()`);
    const { data } = await g('Page.captureScreenshot', { clip: { ...r, scale: 1 }, captureBeyondViewport: true });
    writeFileSync(join(out, file + '.png'), Buffer.from(data, 'base64'));
    writeFileSync(join(out, file + '.json'), '{"width":' + o.width + ',"height":' + o.height + ',"parts":[\n' + o.parts.map(x => JSON.stringify(x)).join(',\n') + '\n]}\n'); n++;
  }
  console.log(`Đã chụp ${n} trạng thái vào ${out}`);
};

const SIZES = [16, 17, 19, 20, 22, 25, 28, 32, 40, 48, 64, 96];
const decodePng = b => { // chỉ cần RGBA 8 bit không đan xen, đúng loại Chrome xuất ra
  let i = 8, w, h, type; const chunks = [];
  while (i < b.length) { const n = b.readUInt32BE(i), t = b.toString('latin1', i + 4, i + 8), d = b.subarray(i + 8, i + 8 + n); if (t == 'IHDR') { w = d.readUInt32BE(0); h = d.readUInt32BE(4); type = d[9]; } if (t == 'IDAT') chunks.push(d); i += 12 + n; }
  if (type != 6) throw new Error('PNG không phải RGBA'); const s = inflateSync(Buffer.concat(chunks)), k = w * 4, o = Buffer.alloc(k * h);
  for (let y = 0; y < h; y++) { const f = s[y * (k + 1)]; for (let x = 0; x < k; x++) { const v = s[y * (k + 1) + 1 + x], a = x > 3 ? o[y * k + x - 4] : 0, u = y ? o[(y - 1) * k + x] : 0, c = x > 3 && y ? o[(y - 1) * k + x - 4] : 0;
    const q = a + u - c, pa = Math.abs(q - a), pb = Math.abs(q - u), pc = Math.abs(q - c); o[y * k + x] = v + [0, a, u, (a + u) >> 1, pa <= pb && pa <= pc ? a : pb <= pc ? u : c][f]; } }
  return { w, h, o };
};
const icon = async () => {
  const css = readFileSync(join(root, 'docs/mockup/assets/icons.css'), 'utf8'), svg = {};
  for (const m of css.matchAll(/\.([fkmti]-[a-z0-9-]+)\{--i:url\("data:image\/svg\+xml,(.*?)"\)/g)) svg[m[1]] ??= decodeURIComponent(m[2]);
  const app = [...new Set([...css.matchAll(/\.((?:i-app|t)-[a-z0-9-]+)\{/g)].map(m => m[1]))].sort(), colored = [...Object.keys(svg).filter(n => !'fm'.includes(n[0]) && !app.includes(n)).sort(), ...app], solid = [], rejected = [];
  for (const n of Object.keys(svg).sort()) {
    const s = svg[n], net = /^i-(claude|github|openai|copilot|cursor|opencode|grok|ollama|rust)$/.test(n); if (!'fm'.includes(n[0]) && !net) continue;
    if (/<(circle|rect|g[^>]*transform|ellipse|line|poly)/.test(s) || /<path[^>]*transform/.test(s)) { rejected.push(n); continue; }
    const vb = +s.match(/viewBox=['"][\d.-]+ [\d.-]+ ([\d.]+)/)[1], net1 = [...s.matchAll(/ d=['"]([^'"]+)['"]/g)].map(x => x[1]), d = net1.join(' ');
    if (net1.slice(1).some(x => x[0] == 'm')) { rejected.push(n); continue; }
    solid.push(['fm'.includes(n[0]) ? n : 'm' + n.slice(1), vb, d, /fill-rule=['"]evenodd/.test(s)]);
  }
  // npm install --no-save simple-icons@15.0.0
  for (const slug of ['homeassistant', 'codeforces', 'bluesky', 'lastdotfm', 'ycombinator', 'todoist', 'lichess', 'anilist', 'f1', 'epicgames']) {
    const svg = readFileSync(join(root, 'node_modules/simple-icons/icons', slug + '.svg'), 'utf8');
    solid.push(['m-plugin-' + slug, 24, svg.match(/<path d="([^"]+)"/)[1], false]);
  }
  const services = readFileSync(join(root, 'crates/core/src/widget/services.rs'), 'utf8');
  for (const [, key, slug] of services.matchAll(/"(m-sub-([a-z0-9]+))"/g)) {
    const src = `simple-icons/icons/${slug}.svg`;
    const raw = readFileSync(join(root, 'node_modules', src), 'utf8');
    solid.push([key, 24, raw.match(/<path d="([^"]+)"/)[1], raw.includes('fill-rule="evenodd"')]);
  }
  const { g, js } = await openPage(1300, 900);
  await g('Emulation.setDefaultBackgroundColorOverride', { color: { r: 0, g: 0, b: 0, a: 0 } });
  // Icon của app khác chỉ dùng cho ảnh so sánh, nên nằm trong gói riêng, không vào file chạy.
  const packs = [[], []], offsets = [], sizes = [0, 0], isApp = n => +app.includes(n);
  await js(`document.head.insertAdjacentHTML('beforeend','<style>html,body{background:none!important;padding:0!important;margin:0!important}main{display:none}#packs{position:absolute;left:0;top:0;width:1200px}#packs i{position:absolute;display:block;margin:0}</style>');document.body.insertAdjacentHTML('beforeend','<div id="packs" class="pl"></div>')`);
  for (const c of SIZES) {
    const columns = Math.floor(1200 / c); await js(`document.querySelector('#packs').innerHTML=${JSON.stringify(colored)}.map((n,i)=>'<i class="c '+n+'" style="font-size:${c}px;left:'+(i%${columns})*${c}+'px;top:'+Math.floor(i/${columns})*${c}+'px"></i>').join('')`);
    await js('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))');
    const { data } = await g('Page.captureScreenshot', { clip: { x: 0, y: 0, width: columns * c, height: Math.ceil(colored.length / columns) * c, scale: 1 }, captureBeyondViewport: true });
    const a = decodePng(Buffer.from(data, 'base64'));
    colored.forEach((n, i) => { const x0 = (i % columns) * c, y0 = Math.floor(i / columns) * c, b = Buffer.alloc(c * c * 4);
      for (let y = 0; y < c; y++) for (let x = 0; x < c; x++) { const s = ((y0 + y) * a.w + x0 + x) * 4, t = (y * c + x) * 4, al = a.o[s + 3]; for (let k = 0; k < 3; k++) b[t + k] = Math.round(a.o[s + 2 - k] * al / 255); b[t + 3] = al; }
      packs[isApp(n)].push(b); (offsets[i] ??= []).push(sizes[isApp(n)]); sizes[isApp(n)] += b.length; });
  }
  const table = k => colored.map((n, i) => [n, i]).filter(([n]) => isApp(n) == k).map(([n, i]) => `    ("${n}", [${offsets[i].join(', ')}]),`).join('\n');
  mkdirSync(join(root, 'crates/ui/assets'), { recursive: true });
  ['icon-color.bin', 'icon-app.bin'].forEach((t, k) => writeFileSync(join(root, 'crates/ui/assets', t), Buffer.concat(packs[k])));
  writeFileSync(join(root, 'crates/ui/src/icons.rs'), `//! Tạo bằng \`node tools/mockup-capture.mjs --icon\`. Đừng sửa tay.

pub type Sheet = &'static [(&'static str, [u32; ${SIZES.length}])];

/// Icon một màu: tên, cạnh khung vẽ, đường nét SVG, có dùng quy tắc chẵn lẻ không. Xếp theo tên.
#[rustfmt::skip]
pub static MONO: &[(&str, f32, &str, bool)] = &[
${solid.sort((a, b) => a[0] < b[0] ? -1 : 1).map(d => `    ("${d[0]}", ${d[1].toFixed(1)}, "${d[2].replace(/\s+/g, ' ')}", ${d[3]}),`).join('\n')}
];

/// Các cỡ đã vẽ sẵn, pixel.
pub const SIZES: [u32; ${SIZES.length}] = [${SIZES.join(', ')}];

/// Icon màu và logo: tên, rồi vị trí trong [\`PIXELS\`] theo từng cỡ của [\`SIZES\`]. Xếp theo tên.
#[rustfmt::skip]
pub static COLOR: Sheet = &[
${table(0)}
];

/// BGRA nhân sẵn alpha.
pub static PIXELS: &[u8] = include_bytes!("../assets/icon-color.bin");

/// Icon của app khác, chỉ để dựng ảnh so với mockup. Khi chạy thật thì lấy icon từ chính app.
#[cfg(any(test, feature = "sample"))]
pub mod sample {
    use super::Sheet;
    #[rustfmt::skip]
    pub static COLOR: Sheet = &[
${table(1)}
    ];
    pub static PIXELS: &[u8] = include_bytes!("../assets/icon-app.bin");
}
`);
  console.log(`${solid.length} icon một màu, ${colored.length - app.length} icon màu và ${app.length} icon app × ${SIZES.length} cỡ, ${(sizes[0] / 1e6).toFixed(1)} MB${rejected.length ? '. Không xuất được đường nét: ' + rejected.join(' ') : ''}`);
};

// File .res của Windows: từng mục có đầu mục 32 byte, dài chẵn 4 byte. Trình liên kết của MSVC nhận thẳng.
const logo = async () => {
  const svg = readFileSync(join(root, 'docs/mockup/assets/pilune.svg'), 'utf8'), { js } = await openPage(300, 300);
  // Cỡ nhỏ thì phóng hình lên một chút cho rõ, vẫn giữ nền bo góc.
  const images = await js(`(async()=>{const out=[];for(const c of [16,20,24,32,40,48,64,128,256]){const i=new Image();i.src='data:image/svg+xml,'+encodeURIComponent(${JSON.stringify(svg)}.replace('d="M0 0h256v256H0z"/></svg>',c<40?'d="M0 0h256v256H0z" transform="translate(-15 -15) scale(1.12)"/></svg>':'d="M0 0h256v256H0z"/></svg>'));await i.decode();const k=document.createElement('canvas');k.width=k.height=c;k.getContext('2d').drawImage(i,0,0,c,c);out.push([c,k.toDataURL('image/png').split(',')[1]])}return out})()`);
  const pad = b => Buffer.concat([b, Buffer.alloc(-b.length & 3)]), so16 = (...a) => { const b = Buffer.alloc(a.length * 2); a.forEach((v, i) => b.writeUInt16LE(v, i * 2)); return b; }, so32 = (...a) => { const b = Buffer.alloc(a.length * 4); a.forEach((v, i) => b.writeUInt32LE(v >>> 0, i * 4)); return b; };
  const resource = (type, name, d) => Buffer.concat([so32(d.length, 32), so16(0xffff, type, 0xffff, name), so32(0), so16(0x1010, type == 16 ? 0x42a : 0), so32(0, 0), pad(d)]);
  const payload = images.map(([, b]) => Buffer.from(b, 'base64')), group = Buffer.concat([so16(0, 1, images.length), ...images.map(([c], i) => Buffer.concat([Buffer.from([c & 255, c & 255, 0, 0]), so16(1, 32), so32(payload[i].length), so16(i + 1)]))]);
  // Khối thông tin phiên bản: độ dài, độ dài giá trị, kiểu, tên UTF-16, rồi giá trị và các khối con.
  const utf16 = s => Buffer.from(s + '\0', 'utf16le'), chunk = (name, isText, value, children = []) => { const head = pad(Buffer.concat([Buffer.alloc(6), utf16(name)])); let b = children.reduce((a, x) => Buffer.concat([pad(a), x]), Buffer.concat([head, value])); b = Buffer.from(b); b.writeUInt16LE(b.length, 0); b.writeUInt16LE(isText ? value.length / 2 : value.length, 2); b.writeUInt16LE(isText, 4); return b; };
  // `pad` tính theo đầu khối nên phần đầu 6 byte cũng nằm trong phép chẵn 4.
  const v = readFileSync(join(root, 'Cargo.toml'), 'utf8').match(/version = "(\d+)\.(\d+)\.(\d+)"/).slice(1).map(Number), version = v.join('.');
  for (const [file, name, description] of [['crates/app/pilune.res', 'pilune.exe', 'Pilune'], ['crates/clean/pilune-clean.res', 'pilune-clean.exe', 'Pilune dọn RAM']]) {
    const fixed = so32(0xfeef04bd, 0x10000, v[0] << 16 | v[1], v[2] << 16, v[0] << 16 | v[1], v[2] << 16, 0x3f, 0, 0x40004, 1, 0, 0, 0);
    const strings = Object.entries({ FileDescription: description, FileVersion: version, InternalName: name, OriginalFilename: name, ProductName: 'Pilune', ProductVersion: version }).map(([a, b]) => chunk(a, 1, utf16(b)));
    const info = chunk('VS_VERSION_INFO', 0, fixed, [chunk('StringFileInfo', 1, Buffer.alloc(0), [chunk('042a04b0', 1, Buffer.alloc(0), strings)]), chunk('VarFileInfo', 1, Buffer.alloc(0), [chunk('Translation', 0, so16(0x42a, 0x4b0))])]);
    writeFileSync(join(root, file), Buffer.concat([so32(0, 32), so16(0xffff, 0, 0xffff, 0), so32(0, 0, 0, 0), ...payload.map((d, i) => resource(3, i + 1, d)), resource(14, 1, group), resource(16, 1, info)]));
  }
  console.log(`Icon ${images.map(a => a[0]).join(', ')} px, bản ${version}`);
};

try { await (isIcon ? icon() : isLogo ? logo() : shoot()); } finally { ws.close(); p.kill(); await new Promise(r => setTimeout(r, 300)); try { rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }); } catch {} }
