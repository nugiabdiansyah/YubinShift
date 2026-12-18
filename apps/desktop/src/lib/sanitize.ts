// Penetral HTML email (docs/ui/desktop-v1.md §4.3.1, lapisan 1 dan 2). Allowlist sendiri di atas
// `DOMParser`; tanpa library sanitasi. Hasilnya tidak memuat sumber daya jarak jauh, tautan tanpa
// `href`, dan dibungkus dokumen buatan UI yang membawa CSP dan `x-dns-prefetch-control: off`.
// Lapisan 0 (CSP aplikasi) ada di `tauri.conf.json` dan tidak dibahas di sini.

const XHTML = "http://www.w3.org/1999/xhtml";

/** Elemen yang dibuang beserta isinya. */
const DROP = new Set(
  (
    "script noscript template link meta base title iframe frame frameset object embed applet form input " +
    "button select textarea audio video source track picture svg math canvas portal head"
  ).split(" "),
);

const KEEP = new Set(
  (
    "a abbr address b bdi bdo big blockquote br caption center cite code col colgroup dd del dfn div dl dt em " +
    "font h1 h2 h3 h4 h5 h6 hr i img ins kbd li mark ol p pre q s samp small span strike strong style sub sup " +
    "table tbody td tfoot th thead tr tt u ul var wbr"
  ).split(" "),
);

export const ALLOWED_ATTRIBUTES: ReadonlySet<string> = new Set(
  (
    "align alt bgcolor border cellpadding cellspacing class color colspan dir face height lang rowspan size " +
    "span style title valign width"
  ).split(" "),
);

/** Fungsi CSS yang bisa memuat sumber daya dari string atau URL; diganti `none`. */
const RESOURCE_FUNCTIONS = /(?:-webkit-)?(?:image-set|cross-fade|image|src|element|paint)\(/i;

function svgPlaceholder(label: string): string {
  const text = label.replace(/\s+/g, " ").trim().slice(0, 48);
  const esc = text.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="160" height="40" viewBox="0 0 160 40">` +
    `<rect width="160" height="40" fill="#f2f2f2" stroke="#999" stroke-dasharray="4 3"/>` +
    `<text x="80" y="25" font-family="sans-serif" font-size="12" fill="#555" text-anchor="middle">${esc}</text></svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

/** Dekode escape CSS (`\75 rl(` menjadi `url(`) supaya penyamaran tidak lolos dari pemeriksaan. */
function decodeCssEscapes(css: string): string {
  return css
    .replace(/\\([0-9a-fA-F]{1,6})[ \t\n\r\f]?/g, (_m, hex: string) => {
      const cp = Number.parseInt(hex, 16);
      if (cp === 0 || cp > 0x10ffff || (cp >= 0xd800 && cp <= 0xdfff)) return "\uFFFD";
      return String.fromCodePoint(cp);
    })
    .replace(/\\([\s\S])/g, "$1");
}

/** Indeks tepat setelah string yang dibuka di `i` (karakter kutip), atau akhir teks. */
function skipString(css: string, i: number): number {
  const q = css[i];
  let j = i + 1;
  while (j < css.length && css[j] !== q) j += 1;
  return Math.min(j + 1, css.length);
}

/** Indeks tepat setelah kurung penutup yang cocok dengan kurung buka di `i`. */
function skipParens(css: string, i: number): number {
  let depth = 0;
  let j = i;
  while (j < css.length) {
    const c = css[j];
    if (c === '"' || c === "'") {
      j = skipString(css, j);
      continue;
    }
    if (c === "(") depth += 1;
    if (c === ")") {
      depth -= 1;
      if (depth === 0) return j + 1;
    }
    j += 1;
  }
  return css.length;
}

/** Hapus `@import …;` dan `@font-face { … }`. */
function stripAtRules(css: string): string {
  let out = "";
  let i = 0;
  while (i < css.length) {
    const c = css[i] ?? "";
    if (c === '"' || c === "'") {
      const end = skipString(css, i);
      out += css.slice(i, end);
      i = end;
      continue;
    }
    if (c === "@") {
      const name = /^@([a-zA-Z-]+)/.exec(css.slice(i, i + 24))?.[1]?.toLowerCase();
      if (name === "import") {
        let j = i;
        while (j < css.length && css[j] !== ";" && css[j] !== "{") {
          j = css[j] === '"' || css[j] === "'" ? skipString(css, j) : j + 1;
        }
        i = css[j] === ";" ? j + 1 : j;
        continue;
      }
      if (name === "font-face") {
        let j = i;
        while (j < css.length && css[j] !== "{") j += 1;
        let depth = 0;
        while (j < css.length) {
          const d = css[j];
          if (d === '"' || d === "'") {
            j = skipString(css, j);
            continue;
          }
          if (d === "{") depth += 1;
          if (d === "}") {
            depth -= 1;
            if (depth === 0) {
              j += 1;
              break;
            }
          }
          j += 1;
        }
        i = j;
        continue;
      }
    }
    out += c;
    i += 1;
  }
  return out;
}

/** `url(...)` yang bukan `data:` dan fungsi gambar lain menjadi `none`. */
function replaceResources(css: string): string {
  let out = "";
  let i = 0;
  while (i < css.length) {
    const rest = css.slice(i, i + 20);
    const url = /^url\(/i.exec(rest);
    const fn = url ? null : RESOURCE_FUNCTIONS.exec(rest);
    if (url || (fn && fn.index === 0)) {
      const open = i + (url ? 3 : (fn?.[0].length ?? 1) - 1);
      const end = skipParens(css, open);
      const inner = css
        .slice(open + 1, end - 1)
        .trim()
        .replace(/^["']|["']$/g, "")
        .trim();
      if (url && /^data:/i.test(inner)) out += css.slice(i, end);
      else out += "none";
      i = end;
      continue;
    }
    out += css[i];
    i += 1;
  }
  return out;
}

/** Bersihkan teks CSS (isi `<style>` atau nilai atribut `style`). */
export function neutralizeCss(css: string): string {
  const decoded = css.includes("\\") ? decodeCssEscapes(css) : css;
  const noComments = decoded.replace(/\/\*[\s\S]*?(?:\*\/|$)/g, " ");
  const cleaned = replaceResources(stripAtRules(noComments));
  // `<` tidak boleh mengakhiri elemen `<style>` saat diserialisasi.
  return cleaned.replaceAll("<", "\\3c ");
}

function cleanAttributes(el: Element, label: string): void {
  const tag = el.localName;
  const href = tag === "a" ? el.getAttribute("href") : null;
  for (const attr of Array.from(el.attributes)) {
    const name = attr.name.toLowerCase();
    const allowed = ALLOWED_ATTRIBUTES.has(name) || (tag === "img" && name === "src");
    if (!allowed) el.removeAttribute(attr.name);
  }
  if (el.hasAttribute("style")) el.setAttribute("style", neutralizeCss(el.getAttribute("style") ?? ""));
  if (tag === "a") {
    // Alamat tautan hanya menjadi teks tooltip; tidak pernah atribut yang bisa dinavigasi.
    if (href) el.setAttribute("title", href);
    const base = el.getAttribute("style")?.replace(/;\s*$/, "");
    el.setAttribute(
      "style",
      `${base ? `${base};` : ""}text-decoration:underline !important;cursor:default !important`,
    );
  }
  if (tag === "img") {
    const src = el.getAttribute("src")?.trim() ?? "";
    const alt = el.getAttribute("alt")?.trim() ?? "";
    if (/^data:image\//i.test(src)) return;
    el.setAttribute("src", svgPlaceholder(/^cid:/i.test(src) ? label : alt || label));
  }
}

function cleanChildren(parent: Node, label: string): void {
  let node: ChildNode | null = parent.firstChild;
  while (node) {
    let next: ChildNode | null = node.nextSibling;
    if (node.nodeType === 1) {
      const el = node as Element;
      const tag = el.localName.toLowerCase();
      if (el.namespaceURI !== XHTML || DROP.has(tag)) {
        parent.removeChild(el);
      } else if (KEEP.has(tag)) {
        cleanAttributes(el, label);
        if (tag === "style") el.textContent = neutralizeCss(el.textContent ?? "");
        else cleanChildren(el, label);
      } else {
        // Elemen tak dikenal dibuka: teks dan anaknya tetap, lalu ikut diperiksa.
        next = el.firstChild ?? next;
        while (el.firstChild) parent.insertBefore(el.firstChild, el);
        parent.removeChild(el);
      }
    } else if (node.nodeType !== 3) {
      parent.removeChild(node); // komentar, instruksi pemrosesan
    }
    node = next;
  }
}

export interface Neutralized {
  /** Elemen `<style>` yang sudah dibersihkan (dari `head` dan `body`), siap ditaruh di `head`. */
  styles: string;
  /** Isi `body` yang sudah dinetralkan. */
  body: string;
}

/**
 * @param label teks placeholder untuk gambar `cid:` dan gambar jarak jauh tanpa `alt` (`preview.message.inlineImage`).
 */
export function neutralizeHtml(rawHtml: string, label: string): Neutralized {
  const doc = new DOMParser().parseFromString(rawHtml, "text/html");
  const styles: string[] = [];
  for (const s of Array.from(doc.head.querySelectorAll("style"))) {
    if (s.namespaceURI === XHTML) styles.push(`<style>${neutralizeCss(s.textContent ?? "")}</style>`);
  }
  cleanChildren(doc.body, label);
  return { styles: styles.join("\n"), body: doc.body.innerHTML };
}

const WRAPPER_STYLE =
  "html{background:#fff;color:#000} body{font:14px/1.5 Arial,Helvetica,sans-serif} a{text-decoration:underline;cursor:default}";

/** Dokumen untuk `srcdoc`: dua `meta` disisipkan setelah netralisasi, jadi email tidak bisa mendahuluinya. */
export function buildSrcdoc(rawHtml: string, label: string): string {
  const { styles, body } = neutralizeHtml(rawHtml, label);
  return (
    `<!doctype html><html><head>\n` +
    `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'">\n` +
    `<meta http-equiv="x-dns-prefetch-control" content="off">\n` +
    `<style>${WRAPPER_STYLE}</style>\n` +
    `${styles}\n` +
    `</head><body>${body}</body></html>`
  );
}
