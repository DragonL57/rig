// Puts the rendered page into dist/index.html, so the text is in the HTML before any script runs
// (for crawlers, link previews and visitors without JavaScript); the client then hydrates it.
// Then writes each docs page as a whole HTML file (/docs/ci is dist/docs/ci.html, which
// Cloudflare Pages serves at that URL with no redirect), and the files that list them.
// Runs after `vite build` and `vite build --ssr`, then removes the server bundle.
import { existsSync } from 'node:fs';
import { cp, mkdir, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const dist = fileURLToPath(new URL('./dist/', import.meta.url));
const server = fileURLToPath(new URL('./dist-ssr/', import.meta.url));
const repo = fileURLToPath(new URL('../', import.meta.url));

// Importing the bundle reads the docs' markdown, and fails on a link to a page or a heading that
// does not exist.
const ssr = await import(new URL('entry-server.js', `file://${server}`).href);
const page = `${dist}index.html`;
const html = await readFile(page, 'utf8');
const mount = '<div id="root"></div>';
if (!html.includes(mount)) throw new Error(`${mount} is missing from dist/index.html`);
// The link card is one picture, so the landing and the docs describe it in the same words.
for (const name of ['property="og:image:alt"', 'name="twitter:image:alt"']) {
  const tag = `<meta ${name} content="${ssr.IMAGE_ALT}">`;
  if (!html.includes(tag)) throw new Error(`index.html describes og.png in other words than src/docs/head.ts: no ${tag}`);
}
// The landing's few kilobytes of style go into the page itself: one round trip less before its
// first paint. The docs keep their stylesheets as files, cached from one page to the next.
const sheet = /<link rel="stylesheet" crossorigin href="(\/assets\/[^"]+\.css)">/g;
const styles = new Map();
for (const [, href] of html.matchAll(sheet)) {
  const rel = href.slice(1);
  styles.set(href, await readFile(`${dist}${rel}`, 'utf8'));
}
if (styles.size === 0) throw new Error('dist/index.html links no stylesheet to inline');
// The version the structured data names is the workspace's, so it never goes stale.
const cargo = await readFile(`${repo}Cargo.toml`, 'utf8');
const version = cargo.match(/^\[workspace\.package\][^[]*?^version = "([^"]+)"/ms)?.[1];
if (!version) throw new Error('no [workspace.package] version in Cargo.toml');
const named = /"softwareVersion": "[^"]*"/;
if (!named.test(html)) throw new Error('index.html has no softwareVersion to set');
const versioned = html.replace(named, `"softwareVersion": "${version}"`);
await writeFile(
  page,
  versioned
    .replace(sheet, (_, href) => `<style>${styles.get(href).trim()}</style>`)
    .replace(mount, () => `<div id="root">${ssr.render()}</div>`),
);

const missing = [...ssr.REPO_FILES].filter((path) => !existsSync(repo + path));
if (missing.length > 0) {
  throw new Error(`The docs link to files the repository does not have:\n  ${missing.join('\n  ')}`);
}
const template = await readFile(`${dist}docs.html`, 'utf8');
for (const route of ssr.DOCS_ROUTES) {
  const file = `${dist}${route.slice(1)}.html`;
  await mkdir(dirname(file), { recursive: true });
  await writeFile(file, ssr.renderDocsPage(route, template));
}
for (const image of ssr.IMAGES) {
  await mkdir(dirname(dist + image), { recursive: true });
  await cp(repo + image, dist + image);
}
await writeFile(`${dist}sitemap.xml`, ssr.sitemap());
// Any URL the site does not have: Pages serves 404.html with a 404 status, where it would
// otherwise answer every unknown path with the landing and a 200.
await writeFile(`${dist}404.html`, ssr.renderNotFound(template));
// The installers, as main has them:
// `curl -fsSL https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.sh | sh` and
// `irm https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.ps1 | iex`. Their
// type is text, so a browser shows the script instead of downloading it (Cloudflare's _headers).
await cp(`${repo}scripts/install.sh`, `${dist}install`);
await cp(`${repo}scripts/install.ps1`, `${dist}install.ps1`);
// The film's recording is text too: Pages compresses that type (923 KB to about 37), and sends one
// it does not know as it is.
// The build's assets are named by their content's hash, so a browser keeps them for good; the
// fonts keep their names, so they are kept a week. Everything else Pages
// revalidates on each visit, its default.
const headers = [
  '/install',
  '  Content-Type: text/plain; charset=utf-8',
  '/install.ps1',
  '  Content-Type: text/plain; charset=utf-8',
  '/demo-rig.cast',
  '  Content-Type: text/plain; charset=utf-8',
  '/assets/*',
  '  Cache-Control: public, max-age=31536000, immutable',
  '/fonts/*',
  '  Cache-Control: public, max-age=604800',
];
await writeFile(`${dist}_headers`, `${headers.join('\n')}\n`);
await writeFile(`${dist}llms-full.txt`, ssr.llmsFull());
const llms = await readFile(`${dist}llms.txt`, 'utf8');
await writeFile(`${dist}llms.txt`, `${llms.trimEnd()}\n\n${ssr.llmsDocs().trimEnd()}\n`);

// Nothing of Google's may reach a page before a visitor's yes: its tag, its queue and its host are
// named only in src/analytics/google-tag.ts, which adds them after one, and in no page's HTML.
const TAG = /googletagmanager|google-analytics\.com|\bgtag\b|\bdataLayer\b/;
const site = fileURLToPath(new URL('./', import.meta.url));
const own = `${site}src/analytics/google-tag.ts`;
const sources = (await readdir(`${site}src`, { recursive: true })).map((path) => `${site}src/${path}`);
const built = (await readdir(dist, { recursive: true })).filter((path) => path.endsWith('.html')).map((path) => dist + path);
const naming = [];
for (const path of [...sources.filter((path) => /\.(tsx?|css)$/.test(path) && path !== own), `${site}index.html`, `${site}docs.html`, ...built]) {
  const at = (await readFile(path, 'utf8')).split('\n').findIndex((line) => TAG.test(line));
  if (at >= 0) naming.push(`${path.slice(site.length)}:${at + 1}`);
}
if (naming.length > 0) {
  throw new Error(`Google's tag is named outside src/analytics/google-tag.ts:\n  ${naming.join('\n  ')}`);
}

await rm(server, { recursive: true, force: true });
console.log(`prerendered dist/index.html and ${ssr.DOCS_ROUTES.length} docs pages`);
