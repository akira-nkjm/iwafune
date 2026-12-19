/**
 * docs の画面写真の目印（`<!-- screenshot: <route> — <description> -->`、状態を指定するなら
 * `<!-- screenshot: <route> as <name> — <description> -->`）の読み取りと、ファイル名の決め方。
 * ビルド用の remark プラグインと scripts/capture-shots.ts が同じ規則を使う（正本はここだけ）。
 */

/** 目印 1 つ。 */
export interface ShotMarker {
  /** GUI のルート（例 `/design/components`）。 */
  route: string;
  /** 名前（`as <name>`）。同じルートの特定の状態を撮る写真に付ける。無ければ、そのルートをそのまま開いた写真。 */
  name?: string;
  /** 写真の説明（写真がまだないときに枠に表示する）。 */
  description: string;
}

const MARKER =
  /^\s*screenshot:\s*(\/\S*)(?:\s+as\s+([a-z0-9]+(?:-[a-z0-9]+)*))?\s+(?:—|–|--|-)\s+([\s\S]+?)\s*$/;

/** GUI の origin の中のルートか（`//host/…` や `/\host/…` は別の origin になり、撮影用のトークンが外へ出る）。 */
function isSameOriginRoute(route: string): boolean {
  // `//gui.invalid/` のようなホスト付きは、仮のホストと同じ名前でも実際の GUI の origin とは別なので、先に除く。
  if (!/^\/(?![/\\])/.test(route)) return false;
  const origin = "http://gui.invalid";
  try {
    return new URL(route, origin).origin === origin;
  } catch {
    return false;
  }
}

/** HTML コメントの中身（`<!--` と `-->` の間）から目印を読む。目印でなければ null。 */
export function parseMarker(comment: string): ShotMarker | null {
  const m = MARKER.exec(comment);
  if (!m?.[1] || !m[3] || !isSameOriginRoute(m[1])) return null;
  const description = m[3].replace(/\s+/g, " ");
  return m[2] ? { route: m[1], name: m[2], description } : { route: m[1], description };
}

/** 行内のコード（バッククォートで囲んだ部分）と、バックスラッシュでエスケープした `<` を除く。 */
function withoutInlineCode(line: string): string {
  // `<` の直前のバックスラッシュが奇数個のときだけエスケープ（偶数個なら互いをエスケープするので `<` は生きている）。
  return line
    .replace(/`[^`\n]*`/g, "")
    .replace(/(\\+)</g, (all, slashes: string) => (slashes.length % 2 === 1 ? slashes : all));
}

/** 行頭の字下げの桁数（タブは CommonMark と同じく 4 桁のタブ位置まで進める）。 */
function indentOf(line: string): number {
  let column = 0;
  for (const ch of line) {
    if (ch === " ") column += 1;
    else if (ch === "\t") column += 4 - (column % 4);
    else break;
  }
  return column;
}

/** リスト項目の開始行なら、その項目の内容が始まる桁（継続行に要るインデント）。そうでなければ null。 */
function listContentOffset(line: string): number | null {
  // 水平線（`- - -`、`***` など）はリスト項目ではない
  if (/^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/.test(line)) return null;
  const m = /^( {0,3})([-*+]|\d{1,9}[.)])( +)\S/.exec(line);
  if (!m) return null;
  return (m[1]?.length ?? 0) + (m[2]?.length ?? 0) + Math.min(m[3]?.length ?? 1, 4);
}

/**
 * フェンス付きコードブロックの中の行を除く。閉じるフェンスは、開始と同じ文字で、開始以上の長さ
 * （4 つで開けたら 3 つの行では閉じない。CommonMark の規則）。リスト項目の中で開けたフェンスは、
 * 閉じなくてもその項目の終わり（項目の内容より浅いインデントの空でない行）で閉じる。
 */
function stripCodeFences(markdown: string): string {
  const kept: string[] = [];
  let open: { char: string; length: number; container: number | null } | null = null;
  // 直近のリスト項目の内容の桁（項目の外に出たら null）。
  let listOffset: number | null = null;
  // HTML コメントの中（コードブロックの外で `<!--` を開いて、まだ `-->` で閉じていない間）の行は、フェンスとして読まない。
  let inComment = false;
  for (const line of markdown.split(/\r?\n/)) {
    const blank = line.trim() === "";
    if (open?.container != null && !blank && indentOf(line) < open.container) open = null;
    if (!open && inComment) {
      kept.push(line);
      inComment = !line.includes("-->") || line.lastIndexOf("<!--") > line.lastIndexOf("-->");
      continue;
    }
    const fence = /^ {0,3}(`{3,}|~{3,})(.*)$/.exec(line);
    const run = fence?.[1] ?? "";
    const char = run.charAt(0);
    if (open) {
      if (fence && char === open.char && run.length >= open.length && fence[2]?.trim() === "")
        open = null;
      continue;
    }
    if (!blank) {
      const starts = listContentOffset(line);
      if (starts !== null) listOffset = starts;
      else if (listOffset !== null && indentOf(line) < listOffset) listOffset = null;
    }
    if (fence && !(char === "`" && fence[2]?.includes("`"))) {
      const container = listOffset !== null && indentOf(line) >= listOffset ? listOffset : null;
      open = { char, length: run.length, container };
    } else {
      kept.push(line);
      const bare = withoutInlineCode(line);
      inComment = bare.lastIndexOf("<!--") > bare.lastIndexOf("-->");
    }
  }
  return kept.join("\n");
}

/** Markdown の本文にある目印を全部読む（コードブロックと、行内のコード（バッククォート）の中は読まない）。 */
export function findMarkers(markdown: string): ShotMarker[] {
  const withoutFences = withoutInlineCode(stripCodeFences(markdown));
  const out: ShotMarker[] = [];
  for (const m of withoutFences.matchAll(/<!--([\s\S]*?)-->/g)) {
    const marker = parseMarker(m[1] ?? "");
    if (marker) out.push(marker);
  }
  return out;
}

/**
 * ルートからファイル名の元（slug）を作る。小文字にし、英数字以外の連続を `-` にし、前後の `-` を除く。
 * `/` は `home`。`/design/power/budget` は `design-power-budget`。
 */
export function shotSlug(route: string): string {
  const clean = route.split(/[?#]/)[0] ?? "";
  const slug = clean
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return slug === "" ? "home" : slug;
}

/** 写真の識別子。名前が無ければ slug のまま、あれば `<slug>--<name>`（名前の無い写真と取り違えない）。 */
export function shotId(route: string, name?: string): string {
  return name ? `${shotSlug(route)}--${name}` : shotSlug(route);
}

/** 画面写真のファイル名。日本語の画面は `<id>.ja.png`、それ以外は `<id>.png`。 */
export function shotFileName(route: string, lang: "en" | "ja", name?: string): string {
  return `${shotId(route, name)}${lang === "ja" ? ".ja" : ""}.png`;
}
