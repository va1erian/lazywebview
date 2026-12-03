// Injected by tools/lw.py into the page the reference browser loads. It dumps
// the three oracles a lazywebview dump is compared with (docs/DUMP.md):
// the parsed DOM, each element's computed style subset and border box, and
// each text node's line boxes. Everything the harness injects carries a
// `data-lw` attribute and is left out.
(() => {
  const round = (n) => Math.round(n * 100) / 100;
  const px = (v) => (v.endsWith("px") ? round(parseFloat(v)) : v);
  const color = (v) => {
    const m = /^rgba?\(([^)]+)\)$/.exec(v);
    if (!m) return v;
    const p = m[1].split(/[,\/\s]+/).filter(Boolean).map(Number);
    const hex = (n) => Math.round(n).toString(16).padStart(2, "0");
    return "#" + hex(p[0]) + hex(p[1]) + hex(p[2]) + hex((p[3] ?? 1) * 255);
  };
  const LENGTHS = [
    "font-size", "line-height", "vertical-align",
    "margin-top", "margin-right", "margin-bottom", "margin-left",
    "padding-top", "padding-right", "padding-bottom", "padding-left",
    "border-top-width", "border-right-width", "border-bottom-width", "border-left-width",
  ];
  const KEYWORDS = ["display", "font-weight", "font-style", "text-align", "white-space", "float", "position"];
  const COLORS = ["color", "background-color"];

  const rect = (r) => [round(r.x + scrollX), round(r.y + scrollY), round(r.width), round(r.height)];

  function element(el) {
    const out = { tag: el.localName };
    if (el.id) out.id = el.id;
    const cls = el.getAttribute("class");
    if (cls) out.class = cls;
    const cs = getComputedStyle(el);
    const style = {};
    for (const k of KEYWORDS) style[k] = cs.getPropertyValue(k);
    for (const k of COLORS) style[k] = color(cs.getPropertyValue(k));
    for (const k of LENGTHS) style[k] = px(cs.getPropertyValue(k));
    out.style = style;
    // No client rects: the element generates no box (display: none, <head>).
    out.box = el.getClientRects().length ? rect(el.getBoundingClientRect()) : null;
    const kids = [];
    for (const child of el.childNodes) {
      if (child.nodeType === Node.ELEMENT_NODE) {
        if (!child.hasAttribute("data-lw")) kids.push(element(child));
      } else if (child.nodeType === Node.TEXT_NODE) {
        const range = document.createRange();
        range.selectNodeContents(child);
        kids.push({ text: child.data, lines: Array.from(range.getClientRects(), rect) });
      }
    }
    if (kids.length) out.kids = kids;
    return out;
  }

  async function run() {
    await document.fonts.ready;
    const root = document.documentElement;
    const dump = {
      version: 1,
      viewport: [innerWidth, innerHeight],
      size: [Math.max(root.scrollWidth, innerWidth), root.scrollHeight],
      quirks: document.compatMode === "BackCompat",
      // Limited-quirks mode reads as standards in compatMode; the doctype
      // tells the three modes apart.
      doctype: document.doctype
        ? [document.doctype.name, document.doctype.publicId, document.doctype.systemId]
        : null,
      root: element(root),
    };
    // The harness shows the page in an iframe and collects the dump there.
    parent.postMessage(JSON.stringify(dump).replace(/</g, "\u003c"), "*");
  }

  if (document.readyState === "complete") run();
  else addEventListener("load", run);
})();
