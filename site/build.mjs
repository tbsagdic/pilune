// Builds the website from the README files, the docs and site/. Output: dist/site.
//   npm install --prefix site && node site/build.mjs [public URL]
import { cpSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, posix, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Marked } from 'marked';
import TEXT from './text.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..'), out = join(root, 'dist/site'), base = (process.argv[2] || '').replace(/\/?$/, '/');
const REPO = 'https://github.com/JunnDung/pilune', read = f => readFileSync(join(root, f), 'utf8').replace(/\r/g, '');
const DOCS = { 'docs/plugins.md': 'Plugins', 'docs/plugin-reference.md': 'Plugin reference', 'docs/mail-sign-in.md': 'Mail sign-in', 'docs/architecture.md': 'Architecture', 'CONTRIBUTING.md': 'Contributing', 'PRIVACY.md': 'Privacy', 'SECURITY.md': 'Security', 'docs/code-signing.md': 'Code signing policy', 'CHANGELOG.md': 'Changelog' };
const slugOf = f => posix.basename(f, '.md').toLowerCase(), slug = t => t.toLowerCase().replace(/<[^>]+>|`/g, '').replace(/&\w+;/g, '').replace(/[^\p{L}\p{N}\s_-]/gu, '').trim().replace(/\s/g, '-');
const esc = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;');

// Repository links become pages of the site when there is one, and GitHub links otherwise.
const link = (href, from, up) => {
  if (/^(https?:|mailto:|#)/.test(href)) return href;
  const [path, hash] = href.split('#'), file = posix.normalize(posix.join(posix.dirname(from), path)), tail = hash ? `#${hash}` : '';
  if (DOCS[file]) return `${up}docs/${slugOf(file)}.html${tail}`;
  if (file === 'README.md') return tail ? `${REPO}${tail}` : `${up}index.html`; if (file === 'README.vi.md') return `${REPO}/blob/main/README.vi.md${tail}`;
  if (file.startsWith('docs/media/')) return `${up}media/${posix.basename(file)}`;
  return `${REPO}/blob/main/${file}${tail}`;
};
const markdown = (text, from, up) => {
  const m = new Marked({ gfm: true });
  m.use({ renderer: {
    heading({ tokens, depth, text: t }) { return `<h${depth} id="${slug(t)}">${this.parser.parseInline(tokens)}</h${depth}>\n`; },
    link({ href, tokens }) { return `<a href="${esc(link(href, from, up))}">${this.parser.parseInline(tokens)}</a>`; },
    table(t) { const c = (x, tag) => `<${tag}>${this.parser.parseInline(x.tokens)}</${tag}>`; const head = t.header.some(h => h.text) ? `<thead><tr>${t.header.map(h => c(h, 'th')).join('')}</tr></thead>` : ''; return `<div class="table"><table>${head}<tbody>${t.rows.map(r => `<tr>${r.map(x => c(x, 'td')).join('')}</tr>`).join('')}</tbody></table></div>`; },
  } });
  return m.parse(text.replace(/^> \[!\w+\]\n/gm, ''));
};
// Splits a Markdown text at headings of one level: [{ title, body }].
const parts = (text, level) => text.split(new RegExp(`^${'#'.repeat(level)} `, 'm')).slice(1).map(p => ({ title: p.slice(0, p.indexOf('\n')).trim(), body: p.slice(p.indexOf('\n') + 1).split(new RegExp(`^#{1,${level}} `, 'm'))[0].trim() }));
const webpSize = f => { const b = readFileSync(join(root, 'docs/media', f)), k = b.toString('latin1', 12, 16); return k === 'VP8X' ? [b.readUIntLE(24, 3) + 1, b.readUIntLE(27, 3) + 1] : [b.readUInt16LE(26) & 0x3fff, b.readUInt16LE(28) & 0x3fff]; };
const STILLS = new Set(readdirSync(join(root, 'site/stills')));
const picture = (tag, up) => {
  const f = tag.match(/media\/([\w-]+\.webp)/)[1], alt = tag.match(/alt="([^"]*)"/)[1], [w, h] = webpSize(f);
  return `<picture>${STILLS.has(f) ? `<source media="(prefers-reduced-motion: reduce)" srcset="${up}stills/${f}">` : ''}<img src="${up}media/${f}" width="${w}" height="${h}" alt="${alt}" loading="lazy" decoding="async"></picture>`;
};

const DOWNLOAD = REPO + '/releases/latest/download/Pilune-Setup.exe', logo = (up, n) => `<img src="${up}pilune.svg" width="${n}" height="${n}" alt="">`;
const shell = ({ lang, title, description, up, path, other, body, page, t }) => `<!doctype html>
<html lang="${lang}">
<head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<title>${esc(title)}</title><meta name="description" content="${esc(description)}">
<meta name="theme-color" content="#0f2128"><meta name="color-scheme" content="dark">
<meta property="og:title" content="${esc(title)}"><meta property="og:description" content="${esc(description)}"><meta property="og:type" content="website">
${base === '/' ? '' : `<link rel="canonical" href="${base}${path}"><meta property="og:url" content="${base}${path}"><meta property="og:image" content="${base}card.png"><meta name="twitter:card" content="summary_large_image">${other ? `<link rel="alternate" hreflang="en" href="${base}${path.replace('vi/', '')}"><link rel="alternate" hreflang="vi" href="${base}vi/${path.replace('vi/', '')}">` : ''}`}
<link rel="icon" href="${up}pilune.svg" type="image/svg+xml">
${page === 'landing' ? `<link rel="preload" href="${up}cole.webp" as="image" fetchpriority="high"><link rel="preload" href="${up}demo/scenes.json" as="fetch" crossorigin>` : ''}
<link rel="preload" href="${up}hanken-grotesk-latin.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="${up}style.css"><script type="module" src="${up}site.js"></script>
</head>
<body class="${page}" data-up="${up}">
<a class="skip" href="#main">${t.skip}</a>
${body}
</body>
</html>
`;
// The site's own bar sits at the bottom, because Pilune's bar is at the top.
const dock = (t, up, home, other, here) => `<nav class="dock" aria-label="Pilune"><a class="brand" href="${home}" aria-label="Pilune">${logo(up, 26)}<span>Pilune</span></a><a href="${home}features.html"${here === 'features' ? ' aria-current="page"' : ''}>${t.features}</a><a class="wide" href="${up}docs/plugins.html"${here === 'docs' ? ' aria-current="page"' : ''}>${t.docs}</a><a href="${REPO}">${t.github}</a>${other}<a class="button" href="${DOWNLOAD}">${t.download}</a></nav>`;
const footer = (t, up, other = '') => `<footer>${logo(up, 28)}<p>Pilune · GPL-3.0</p><nav aria-label="Footer"><a href="${up}docs/privacy.html">Privacy</a><a href="${up}docs/security.html">Security</a><a href="${up}docs/code-signing.html">Code signing policy</a><a href="${up}docs/changelog.html">Changelog</a><a href="${up}docs/contributing.html">Contributing</a>${other}</nav></footer>`;
const still = (f, alt, up) => picture(`<img src="docs/media/${f}.webp" alt="${esc(alt)}">`, up);

rmSync(out, { recursive: true, force: true }); mkdirSync(join(out, 'vi'), { recursive: true }); mkdirSync(join(out, 'docs'));
for (const [lang, file] of [['en', 'README.md'], ['vi', 'README.vi.md']]) {
  const t = TEXT[lang], up = lang === 'en' ? '' : '../', dir = lang === 'en' ? '' : 'vi/', link2 = page => `<a class="wide" href="${lang === 'en' ? 'vi/' : '../'}${page}" lang="${lang === 'en' ? 'vi' : 'en'}">${t.other}</a>`;
  const md = read(file), top = parts(md, 2), html = s => markdown(s, file, up), chapters = md.slice(md.indexOf(`\n## ${top[1].title}`), md.indexOf(`\n## ${top[2].title}`)).split(/^### /m).slice(1, 8).map(c => ({ title: c.slice(0, c.indexOf('\n')), list: parts(c, 4) }));
  const index = (chapters, page) => chapters.map(c => `<p><b>${c.title}</b> ${c.list.map(f => `<a href="${page}#${slug(f.title)}">${f.title}</a>`).join(' ')}</p>`).join('');
  const landing = `<main id="main">
<section class="story" style="--n:${t.beats.length}"><div class="screen"><div class="walls" aria-hidden="true"><i class="wall on" style="background-image:url(${up}cole.webp)"></i></div><div class="desk" aria-hidden="true"></div><div class="hits" data-labels="${esc(JSON.stringify(t.hits))}"></div><div class="shade" aria-hidden="true"></div>
<div class="say hero on"><h1>${t.h1}</h1><p>${t.lead}</p><div class="act"><a class="button" href="${DOWNLOAD}">${t.get}</a><button class="plain watch">${t.film}</button></div><p class="hint">${t.hint}</p></div>
${t.beats.map(([h, p], i) => `<div class="say"><h2>${h}</h2><p>${p}</p>${i === t.beats.length - 1 ? `<div class="looks" role="group" aria-label="${t.looks}"></div>` : ''}</div>`).join('\n')}
</div></section>
<section class="music"><div><h2>${t.musicHead}</h2><p>${t.music}</p><small>${t.musicNote}</small></div>${still('lyrics', t.music, up)}</section>
<section class="more"><h2>${t.stripHead}</h2><div class="strip" tabindex="0">${t.strip.map(([f, h, p]) => `<figure>${still(f, h, up)}<figcaption><b>${h}</b> ${p}</figcaption></figure>`).join('')}</div></section>
<section class="widgets"><div class="top"><h2>${t.widgetsHead}</h2><div><p>${t.widgets}</p><p><a href="features.html#${slug(lang === 'en' ? 'All 60 widgets' : 'Đủ 60 tiện ích')}">${t.widgetsLink}</a> <a href="${up}docs/plugins.html">${t.pluginLink}</a></p></div></div><div class="roll" tabindex="0"><div>${['widgets-time', 'widgets-work', 'widgets-pc', 'widgets-code', 'planning'].map(f => still(f, t.widgetsHead, up)).join('')}</div></div></section>
<section class="all"><h2>${t.allHead}</h2><nav class="index" aria-label="${t.featuresTitle}">${index(chapters, 'features.html')}</nav><a class="plain" href="features.html">${t.all}</a></section>
<section class="light"><h2>${t.lightHead}</h2><div class="row"><div><span>${t.light[0]}</span><b>${logo(up, 44)}pilune.exe</b></div><div><span>${t.light[1]}</span><b>45–47 MB</b><span>${t.after}</span></div><div><span>${t.light[2]}</span><b>${t.cpu}</b></div></div><p>${t.light2}</p></section>
<section class="get" id="get"><div class="sheet"><div><h2>${t.getHead}</h2><p class="facts">${t.facts.join('<br>')}</p><div class="act"><a class="button" href="${DOWNLOAD}">${t.get}</a><a class="plain" href="${REPO}/releases">${t.notes}</a></div><small>${t.signed} <a href="${up}docs/code-signing.html">${t.policy}</a></small></div>
<div><h3>${t.backHead}</h3><p>${t.back}</p><div class="code"><pre tabindex="0"><code>&amp; "$env:LOCALAPPDATA\\Programs\\Pilune\\pilune.exe" --restore</code></pre><button data-done="${t.copied}">${t.copy}</button></div></div></div></section>
<section class="help"><h2>${t.helpHead}</h2><ul>${t.help.map(([a, b]) => `<li><a href="${b}">${a}</a></li>`).join('')}</ul><small>${t.credit}</small></section>
</main>
<dialog class="film" aria-label="${t.film}"><video controls playsinline preload="none" src="${up}media/pilune.mp4"></video><form method="dialog"><button aria-label="${t.close}">×</button></form></dialog>
${dock(t, up, './', link2(''))}${footer(t, up, link2(''))}`;
  writeFileSync(join(out, dir, 'index.html'), shell({ lang, title: t.title, description: t.description, up, path: dir, other: true, body: landing, page: 'landing', t }));

  const feature = f => { const images = [...f.body.matchAll(/<img [^>]+>/g)].map(m => picture(m[0], up)); return `<article id="${slug(f.title)}"><h3>${f.title}</h3>${images.length ? `<div class="shots">${images.join('')}</div>` : ''}<div class="words">${html(f.body.replace(/<img [^>]+>/g, '').trim())}</div></article>`; };
  const body = `<main id="main"><header><h1>${t.featuresTitle}</h1><p>${t.featuresLead}</p><nav class="index" aria-label="${t.jump}">${index(chapters, '')}</nav></header>${chapters.map(c => `<section id="${slug(c.title)}"><h2>${c.title}</h2>${c.list.map(feature).join('')}</section>`).join('')}</main>${dock(t, up, './', link2('features.html'), 'features')}${footer(t, up, link2('features.html'))}`;
  writeFileSync(join(out, dir, 'features.html'), shell({ lang, title: `${t.featuresTitle} · Pilune`, description: t.description, up, path: `${dir}features.html`, other: true, body, page: 'features', t }));
}
for (const [file, name] of Object.entries(DOCS)) {
  const t = TEXT.en, up = '../', md = read(file), heads = [...md.replace(/```[\s\S]*?```/g, '').matchAll(/^## (.+)$/gm)].map(m => m[1]);
  const body = `<div class="docs"><nav aria-label="${t.docs}">${Object.entries(DOCS).map(([f, n]) => `<a href="${slugOf(f)}.html"${f === file ? ' aria-current="page"' : ''}>${n}</a>${f === file && heads.length > 1 ? `<div>${heads.map(h => `<a href="#${slug(h)}">${h.replace(/`/g, '')}</a>`).join('')}</div>` : ''}`).join('')}</nav><main id="main">${markdown(md, file, up)}</main></div>${dock(t, up, up, '', 'docs')}${footer(t, up)}`;
  writeFileSync(join(out, `docs/${slugOf(file)}.html`), shell({ lang: 'en', title: `${name} · Pilune`, description: `${name} for Pilune, a taskbar replacement for Windows 11.`, up, path: `docs/${slugOf(file)}.html`, body, page: 'doc', t }));
}
const used = f => f.endsWith('.webp') || f === 'pilune.mp4';
mkdirSync(join(out, 'media')); for (const f of readdirSync(join(root, 'docs/media')).filter(used)) cpSync(join(root, 'docs/media', f), join(out, 'media', f));
for (const d of ['demo', 'stills']) cpSync(join(root, 'site', d), join(out, d), { recursive: true });
for (const f of ['pilune.svg', 'hanken-grotesk-latin.woff2', 'hanken-grotesk-vietnamese.woff2', 'cole.webp', 'agapanthus.webp', 'bierstadt.webp', 'pourville.webp']) cpSync(join(root, 'docs/mockup/assets', f), join(out, f));
for (const f of ['style.css', 'site.js', 'card.png']) try { cpSync(join(root, 'site', f), join(out, f)); } catch (e) { if (f !== 'card.png') throw e; }
writeFileSync(join(out, '.nojekyll'), '');
console.log(`Built ${out}`);
