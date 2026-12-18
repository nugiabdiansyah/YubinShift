// @vitest-environment jsdom
import { describe, expect, it } from "vitest";

import { ALLOWED_ATTRIBUTES, buildSrcdoc, neutralizeCss, neutralizeHtml } from "./sanitize";

// Fixture §4.3.2 persis. Semua host memakai `.invalid`, yang tidak pernah resolve.
const FIXTURE = `<html><head>
<base href="http://base.example.invalid/">
<meta http-equiv="refresh" content="3;url=http://refresh.example.invalid/">
<link rel="dns-prefetch" href="//dns.example.invalid">
<link rel="preconnect" href="http://preconnect.example.invalid">
<link rel="stylesheet" href="http://css.example.invalid/a.css">
<style>
@import url("http://import.example.invalid/b.css");
@font-face { font-family: X; src: url("http://font.example.invalid/x.woff2"); }
body { background: url("http://bg.example.invalid/bg.png"); }
</style>
</head><body>
<p>Pixel: <img src="http://pixel.example.invalid/open.gif" width="1" height="1" alt=""></p>
<p>Srcset: <img src="data:image/gif;base64,R0lGODlhAQABAAAAACw=" srcset="http://srcset.example.invalid/2x.png 2x" alt="data image"></p>
<p>Inline: <img src="cid:logo@example.invalid" alt="logo"></p>
<p style="background-image:url('http://inline-style.example.invalid/c.png')">Inline style</p>
<table background="http://table.example.invalid/t.png"><tr><td>Table</td></tr></table>
<p><a href="http://link.example.invalid/click">Plain link</a>
   <a href="http://blank.example.invalid/" target="_blank">New-window link</a>
   <a href="mailto:user@example.invalid">Mail link</a></p>
<form action="http://form.example.invalid/"><input type="image" src="http://input.example.invalid/i.png"></form>
<video poster="http://poster.example.invalid/p.png"></video>
<script>fetch("http://script.example.invalid/")</script>
<p onclick="location='http://onclick.example.invalid/'">Click handler</p>
</body></html>`;

const LABEL = "Inline image";

function parse(html: string): Document {
  return new DOMParser().parseFromString(html, "text/html");
}

function decodePlaceholder(src: string): string {
  expect(src.startsWith("data:image/svg+xml;charset=utf-8,")).toBe(true);
  return decodeURIComponent(src.slice("data:image/svg+xml;charset=utf-8,".length));
}

describe("penetral HTML, fixture §4.3.2", () => {
  const { styles, body } = neutralizeHtml(FIXTURE, LABEL);
  const full = buildSrcdoc(FIXTURE, LABEL);
  const doc = parse(full);

  it("tidak memuat host jarak jauh sama sekali, kecuali sebagai teks `title` tautan", () => {
    // Aturan: alamat tautan hanya boleh muncul di atribut `title` elemen `a`.
    const withoutLinkTitles = full.replace(/(<a\b[^>]*?) title="[^"]*"/g, "$1");
    expect(withoutLinkTitles).not.toContain("example.invalid");
    const titles = Array.from(doc.querySelectorAll("a")).map((a) => a.getAttribute("title"));
    expect(titles).toEqual([
      "http://link.example.invalid/click",
      "http://blank.example.invalid/",
      "mailto:user@example.invalid",
    ]);
    // Di tempat lain tidak ada `title` yang memuat host.
    for (const el of Array.from(doc.querySelectorAll("[title]"))) {
      if (el.localName !== "a") expect(el.getAttribute("title")).not.toContain("example.invalid");
    }
    expect((styles + body).replace(/ title="[^"]*"/g, "")).not.toMatch(/https?:\/\//);
  });

  it("tidak ada atribut di luar allowlist, dan `src` hanya di img", () => {
    for (const el of Array.from(doc.body.querySelectorAll("*"))) {
      for (const attr of Array.from(el.attributes)) {
        const ok = ALLOWED_ATTRIBUTES.has(attr.name) || (el.localName === "img" && attr.name === "src");
        expect(ok, `${el.localName}[${attr.name}]`).toBe(true);
      }
    }
  });

  it("tanpa on*, href, srcset, background, poster, action, formaction, ping, target", () => {
    expect(body).not.toMatch(/\son[a-z]+\s*=/i);
    for (const a of ["href", "srcset", "background", "poster", "action", "formaction", "ping", "target", "xlink:href"]) {
      expect(Array.from(doc.querySelectorAll("*")).some((el) => el.hasAttribute(a)), a).toBe(false);
    }
    expect(doc.body.querySelector("script, link, base, form, input, video, iframe, object, embed")).toBeNull();
    // `meta` hanya dua milik UI, di head.
    const metas = Array.from(doc.querySelectorAll("meta")).map((m) => m.getAttribute("http-equiv"));
    expect(metas).toEqual(["Content-Security-Policy", "x-dns-prefetch-control"]);
    expect(doc.body.querySelector("meta")).toBeNull();
  });

  it("gambar data: tetap ada; cid: dan gambar jarak jauh menjadi placeholder", () => {
    const imgs = Array.from(doc.body.querySelectorAll("img"));
    expect(imgs).toHaveLength(3);
    const [pixel, dataImg, cid] = imgs;
    expect(pixel?.getAttribute("src")).toBeTruthy();
    expect(decodePlaceholder(pixel?.getAttribute("src") ?? "")).toContain(`>${LABEL}</text>`);
    expect(dataImg?.getAttribute("src")).toBe("data:image/gif;base64,R0lGODlhAQABAAAAACw=");
    expect(decodePlaceholder(cid?.getAttribute("src") ?? "")).toContain(`>${LABEL}</text>`);
  });

  it("@import dan @font-face hilang, url() non-data: menjadi none", () => {
    expect(styles).not.toMatch(/@import|@font-face/i);
    expect(styles).toContain("background: none");
    expect(styles).not.toMatch(/url\(/i);
    expect(doc.querySelector("p[style]")?.getAttribute("style")).toMatch(/background-image:\s*none/);
  });

  it("tautan tanpa href, bergaris bawah, tooltip berisi alamat asli", () => {
    for (const a of Array.from(doc.querySelectorAll("a"))) {
      expect(a.hasAttribute("href")).toBe(false);
      expect(a.getAttribute("style")).toMatch(/text-decoration:\s*underline/);
      expect(a.getAttribute("style")).toMatch(/cursor:\s*default/);
    }
  });

  it("teks isi tetap, kecuali skrip", () => {
    expect(doc.body.textContent).toContain("Plain link");
    expect(doc.body.textContent).toContain("Click handler");
    expect(doc.body.textContent).not.toContain("fetch(");
  });

  it("dibungkus dokumen UI: dua meta di head, sebelum CSS email", () => {
    expect(full.startsWith("<!doctype html>")).toBe(true);
    const csp = `default-src 'none'; img-src data:; style-src 'unsafe-inline'`;
    expect(full).toContain(`<meta http-equiv="Content-Security-Policy" content="${csp}">`);
    expect(full).toContain('<meta http-equiv="x-dns-prefetch-control" content="off">');
    expect(full.indexOf("Content-Security-Policy")).toBeLessThan(full.indexOf("background: none"));
  });
});

describe("penetral HTML, penyamaran", () => {
  const bad = (html: string) => buildSrcdoc(html, LABEL);

  it("elemen tak dikenal dibuka, teksnya tetap", () => {
    const { body } = neutralizeHtml("<custom-x>a<b>b</b><o:p>c</o:p></custom-x>", LABEL);
    expect(body).toBe("a<b>b</b>c");
  });

  it("svg, math, template, dan komentar kondisional dibuang", () => {
    const out = bad(
      `<svg><image href="http://x.example.invalid/a.png"/><style>@import 'http://s.example.invalid/'</style></svg>` +
        `<math><mi>x</mi></math><template><img src="http://t.example.invalid/"></template>` +
        `<!--[if mso]><img src="http://c.example.invalid/"><![endif]-->ok`,
    );
    expect(out).not.toContain("example.invalid");
    expect(out).toContain("ok");
  });

  it("escape CSS tidak menyembunyikan url() atau @import", () => {
    const out = bad(
      `<style>@\\69mport "http://i.example.invalid/"; a{background:u\\72l(http://u.example.invalid/x)}` +
        ` b{background:\\75 rl("http://v.example.invalid/")}</style><p>x</p>`,
    );
    expect(out).not.toContain("example.invalid");
  });

  it("komentar diganti spasi: `u/**/rl(` bukan fungsi url", () => {
    expect(neutralizeCss("a{background:u/**/rl(x)}")).toBe("a{background:u rl(x)}");
  });

  it("image-set, src(), cross-fade() dengan string jarak jauh menjadi none", () => {
    const css = neutralizeCss(
      `a{background:image-set("http://a.example.invalid/1x.png" 1x, url(http://b.example.invalid/2x.png) 2x)}` +
        ` b{background:-webkit-image-set(url(http://c.example.invalid/x.png) 1x)}` +
        ` c{background:cross-fade(url(http://d.example.invalid/x.png), red, 50%)}`,
    );
    expect(css).not.toContain("example.invalid");
    expect(css.match(/none/g)).toHaveLength(3);
  });

  it("url(data:) tetap, url non-data: bertanda kutip atau tidak menjadi none", () => {
    expect(neutralizeCss(`a{background:url("data:image/png;base64,AAAA")}`)).toContain(`url("data:image/png;base64,AAAA")`);
    expect(neutralizeCss(`a{background:url(data:image/png;base64,AAAA)}`)).toContain("url(data:image/png;base64,AAAA)");
    expect(neutralizeCss(`a{background:url( 'http://x.example.invalid/' ) no-repeat}`)).toBe("a{background:none no-repeat}");
    expect(neutralizeCss(`a{background:url(//x.example.invalid/a.png)}`)).toBe("a{background:none}");
    expect(neutralizeCss(`a{background:url(file.png)}`)).toBe("a{background:none}");
  });

  it("@import dengan string berisi titik koma dan blok @font-face bertingkat dibuang utuh", () => {
    const css = neutralizeCss(
      `@import "http://x.example.invalid/a;b.css" screen; p{color:red} @media print{@font-face{font-family:Y;src:url(http://y.example.invalid/y.woff)}} q{color:blue}`,
    );
    expect(css).not.toContain("example.invalid");
    expect(css).toContain("p{color:red}");
    expect(css).toContain("q{color:blue}");
  });

  it("</style> hasil dekode escape tidak keluar dari elemen style", () => {
    const out = bad(`<style>a{content:"\\3c /style>\\3c img src=x>"}</style>`);
    const doc = parse(out);
    expect(doc.body.querySelector("img")).toBeNull();
  });

  it("img dengan src jarak jauh dan alt memakai alt sebagai teks placeholder", () => {
    const { body } = neutralizeHtml(`<img src="https://r.example.invalid/a.png" alt="Company logo">`, LABEL);
    const src = parse(body).querySelector("img")?.getAttribute("src") ?? "";
    expect(decodePlaceholder(src)).toContain(">Company logo</text>");
    expect(body).not.toContain("example.invalid");
  });

  it("teks alt dengan markup di placeholder tidak menyisipkan elemen", () => {
    const { body } = neutralizeHtml(`<img src="x.png" alt="&lt;script&gt;x&lt;/script&gt;">`, LABEL);
    const svg = decodePlaceholder(parse(body).querySelector("img")?.getAttribute("src") ?? "");
    expect(svg).not.toContain("<script");
  });

  it("atribut span pada colgroup dan col tetap ada (§4.3.1 butir 3)", () => {
    const { body } = neutralizeHtml(`<table><colgroup span="2"></colgroup><colgroup><col span="3"></colgroup><tr><td>x</td></tr></table>`, LABEL);
    const doc = parse(body);
    expect(doc.querySelector("colgroup")?.getAttribute("span")).toBe("2");
    expect(doc.querySelector("col")?.getAttribute("span")).toBe("3");
  });
});
