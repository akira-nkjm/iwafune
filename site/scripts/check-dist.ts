/**
 * ビルドしたサイト（dist/）の検査。`pnpm build` のあとに `pnpm check:dist` で動かす。
 * - 内部のリンク・画像・スクリプト・CSS の参照が、`/iwafune/` の下で実在するファイル（と、ページ内の見出し）を指す。
 * - 外部への参照がない: HTML の src・stylesheet・preload・srcset と CSS の url()・@import は、サイトの中だけ。
 *   本文の `<a href>` の外部リンク（文献など）は取得されないので許す。
 * - 検索の索引（pagefind）がある。
 * 問題があれば一覧して終了コード 1 で終わる。
 */
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { BASE, SITE_ORIGIN } from "../src/lib/site.ts";

/** 参照 1 つ。 */
export interface Ref {
  /** 参照の種類（`a` はリンク、`meta` は canonical・alternate の自分のサイトの URL、`resource` は取得される資源）。 */
  kind: "a" | "meta" | "resource";
  url: string;
}

/** HTML からインラインのスクリプトの中身を除き、src だけ集める。正規表現で消すと終了タグの書き方（`</script >` など）で取りこぼすので、位置で切り出す。 */
function splitScripts(html: string): { body: string; srcs: string[] } {
  const srcs: string[] = [];
  let body = "";
  let at = 0;
  const lower = html.toLowerCase();
  while (at < html.length) {
    const open = lower.indexOf("<script", at);
    if (open < 0) {
      body += html.slice(at);
      break;
    }
    body += html.slice(at, open);
    const openEnd = html.indexOf(">", open);
    if (openEnd < 0) break;
    const src = /\bsrc=(["'])(.*?)\1/i.exec(html.slice(open, openEnd + 1))?.[2];
    if (src) srcs.push(src);
    const close = lower.indexOf("</script", openEnd);
    if (close < 0) break;
    const closeEnd = html.indexOf(">", close);
    if (closeEnd < 0) break;
    at = closeEnd + 1;
  }
  return { body, srcs };
}

/** 開始タグ（引用符の中の `>` では終わらない）。 */
const TAG = /<([a-z][a-z0-9-]*)\b((?:"[^"]*"|'[^']*'|[^>"'])*)>/gi;

/** 開始タグの属性（名前は小文字）。値は引用符の中なら改行も含む。同じ名前が複数あれば先のもの。 */
function attributesOf(attrs: string): Map<string, string> {
  const out = new Map<string, string>();
  for (const m of attrs.matchAll(
    /([^\s"'<>/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g,
  )) {
    const name = (m[1] ?? "").toLowerCase();
    if (!out.has(name)) out.set(name, m[2] ?? m[3] ?? m[4] ?? "");
  }
  return out;
}

/** HTML から参照を集める。 */
export function extractRefs(html: string): Ref[] {
  const { body, srcs } = splitScripts(html);
  const refs: Ref[] = srcs.map((url) => ({ kind: "resource", url }));
  for (const m of body.matchAll(TAG)) {
    const tag = (m[1] ?? "").toLowerCase();
    const attrs = attributesOf(m[2] ?? "");
    const get = (name: string) => attrs.get(name);
    const href = get("href");
    const src = get("src");
    const srcset = get("srcset");
    if (tag === "a" && href !== undefined) refs.push({ kind: "a", url: href });
    else if (tag === "link" && href !== undefined) {
      const rel = (get("rel") ?? "").toLowerCase();
      // canonical と alternate は、取得されない自分のサイトの URL。
      if (rel === "canonical" || rel === "alternate") refs.push({ kind: "meta", url: href });
      else refs.push({ kind: "resource", url: href });
    } else if (href !== undefined && tag !== "base") refs.push({ kind: "resource", url: href });
    if (src !== undefined && tag !== "script") refs.push({ kind: "resource", url: src });
    if (srcset !== undefined) {
      for (const part of srcset.split(",")) {
        const u = part.trim().split(/\s+/)[0];
        if (u) refs.push({ kind: "resource", url: u });
      }
    }
  }
  return refs;
}

/** HTML の `<style>` 要素の中身と `style` 属性の値（CSS として読めるもの）。 */
export function extractInlineCss(html: string): string[] {
  const { body } = splitScripts(html);
  const decode = (v: string) =>
    v
      .replace(/&quot;/g, '"')
      .replace(/&#0*39;|&apos;/g, "'")
      .replace(/&amp;/g, "&");
  const out = [...body.matchAll(/<style\b[^>]*>([\s\S]*?)<\/style\s*>/gi)].map((m) => m[1] ?? "");
  for (const m of body.matchAll(TAG)) {
    const style = attributesOf(m[2] ?? "").get("style");
    if (style !== undefined) out.push(decode(style));
  }
  return out;
}

/** CSS の url()・@import の参照を集める（data: は除く）。 */
export function extractCssRefs(css: string): string[] {
  const out: string[] = [];
  for (const m of css.matchAll(/url\(\s*(["']?)(.*?)\1\s*\)/g)) out.push(m[2] ?? "");
  for (const m of css.matchAll(/@import\s+(["'])(.*?)\1/g)) out.push(m[2] ?? "");
  return out.filter((u) => u !== "" && !u.startsWith("data:"));
}

function walk(dir: string): string[] {
  return fs
    .readdirSync(dir, { withFileTypes: true })
    .flatMap((e) => (e.isDirectory() ? walk(path.join(dir, e.name)) : [path.join(dir, e.name)]));
}

/** dist の中でその URL のパスが指すファイル（無ければ null）。`exactFile` なら、ページ用の読み替え（`.html`・`index.html`）をしない。 */
function resolveInDist(dist: string, pathname: string, exactFile = false): string | null {
  let rel: string;
  try {
    rel = decodeURIComponent(pathname.slice(BASE.length));
  } catch {
    return null; // 復号できないパスは、実在しないものとして扱う。
  }
  // ページへのリンクは `dir/` と `name` を `index.html` と `name.html` に読み替える。取得される資源（CSS の参照）は、そのファイル自体だけ。
  const candidates = exactFile ? [rel] : [rel, path.join(rel, "index.html"), `${rel}.html`];
  for (const c of candidates) {
    const full = path.join(dist, c);
    if (full.startsWith(dist + path.sep) && fs.existsSync(full) && fs.statSync(full).isFile())
      return full;
  }
  return null;
}

/** dist の中のファイルの、公開される URL（`index.html` はそのディレクトリ）。 */
function siteUrlOf(dist: string, file: string): string {
  const rel = path.relative(dist, file).split(path.sep).join("/");
  return `${SITE_ORIGIN}${BASE}/${rel.replace(/(^|\/)index\.html$/, "$1")}`;
}

const idCache = new Map<string, Set<string>>();
function idsOf(file: string): Set<string> {
  let ids = idCache.get(file);
  if (!ids) {
    ids = new Set(
      [...fs.readFileSync(file, "utf-8").matchAll(/\sid=(["'])(.*?)\1/g)].map((m) => m[2] ?? ""),
    );
    idCache.set(file, ids);
  }
  return ids;
}

/** dist を検査して、問題の一覧を返す。 */
/** HTML の中の、描けなかった数式の数（KaTeX が誤りのときに出す `katex-error` の要素）。 */
export function failedFormulas(html: string): number {
  return html.split('class="katex-error"').length - 1;
}

export function checkDist(dist: string): { problems: string[]; pages: number; links: number } {
  const problems: string[] = [];
  const files = walk(dist);
  const pages = files.filter((f) => f.endsWith(".html"));
  let links = 0;

  // 数式が描けなかったページ（KaTeX は誤りを `katex-error` の要素にして、元の式を赤い文字で出す）。
  for (const page of pages) {
    const failed = failedFormulas(fs.readFileSync(page, "utf-8"));
    if (failed > 0) {
      problems.push(`formula not rendered (${failed}) — ${path.relative(dist, page)}`);
    }
  }

  const check = (from: string, ref: Ref) => {
    const label = `${path.relative(dist, from)}: ${ref.url}`;
    if (ref.url === "" || /^(mailto:|tel:|data:|javascript:)/i.test(ref.url)) return;
    let url: URL;
    try {
      url = new URL(ref.url, siteUrlOf(dist, from));
    } catch {
      problems.push(`unparsable URL — ${label}`);
      return;
    }
    const external = url.origin !== SITE_ORIGIN;
    if (external) {
      if (ref.kind === "resource") problems.push(`external resource — ${label}`);
      return;
    }
    if (ref.kind === "meta") return;
    links += 1;
    if (!url.pathname.startsWith(`${BASE}/`) && url.pathname !== BASE) {
      problems.push(`outside the base path ${BASE} — ${label}`);
      return;
    }
    const target = resolveInDist(dist, url.pathname === BASE ? `${BASE}/` : url.pathname);
    if (!target) {
      problems.push(`missing target — ${label}`);
      return;
    }
    if (url.hash && target.endsWith(".html") && ref.kind === "a") {
      const id = decodeURIComponent(url.hash.slice(1));
      if (id !== "" && id !== "top" && !idsOf(target).has(id))
        problems.push(`missing anchor — ${label}`);
    }
  };

  // CSS（ファイルと、HTML の中のもの）の url()・@import。取得される資源なので、サイトの中の `BASE` の下の実在するファイルだけ許す。
  const checkCssRef = (from: string, where: string, url: string) => {
    let target: URL;
    try {
      target = new URL(url, siteUrlOf(dist, from));
    } catch {
      problems.push(`unparsable URL in CSS — ${where}: ${url}`);
      return;
    }
    if (target.origin !== SITE_ORIGIN) {
      problems.push(`external resource in CSS — ${where}: ${url}`);
    } else if (!target.pathname.startsWith(`${BASE}/`)) {
      problems.push(`outside the base path ${BASE} in CSS — ${where}: ${url}`);
    } else if (!resolveInDist(dist, target.pathname, true)) {
      problems.push(`missing file in CSS — ${where}: ${url}`);
    }
  };

  for (const page of pages) {
    const html = fs.readFileSync(page, "utf-8");
    for (const ref of extractRefs(html)) check(page, ref);
    for (const css of extractInlineCss(html)) {
      for (const url of extractCssRefs(css)) checkCssRef(page, path.relative(dist, page), url);
    }
  }
  for (const css of files.filter((f) => f.endsWith(".css"))) {
    const where = path.relative(dist, css);
    for (const url of extractCssRefs(fs.readFileSync(css, "utf-8"))) checkCssRef(css, where, url);
  }
  if (!fs.existsSync(path.join(dist, "pagefind", "pagefind-entry.json"))) {
    problems.push("search index missing — pagefind/pagefind-entry.json");
  }
  return { problems, pages: pages.length, links };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const dist = path.resolve(process.argv[2] ?? "dist");
  const { problems, pages, links } = checkDist(dist);
  console.log(`checked ${pages} pages, ${links} internal references`);
  if (problems.length > 0) {
    for (const p of problems) console.error(`  ${p}`);
    console.error(`${problems.length} problem(s)`);
    process.exit(1);
  }
  console.log("ok");
}
