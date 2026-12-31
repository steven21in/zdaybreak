// Shows the page's article alone (WAY 1 on light paper, 2 on dark) or the page again (0).
// Returns what shows now: 0 the page, 1 the article, -1 there is none to show.
// Runs in the page after Readability.js (reader.c). Pages may forbid style elements and
// setting HTML, so the look is a constructed sheet and the article is moved over as nodes.
const doc = document, root = doc.documentElement, mark = "__daybreakReading";
if (doc[mark]) doc[mark]();
if (!WAY || !doc.body) return 0;
let a = null;
try {
    a = new Readability(doc.cloneNode(true), { charThreshold: 300, serializer: (e) => e }).parse();
} catch (e) {}
if (!a || !a.content || a.textContent.trim().length < 300) return -1;

const make = (tag, text, name) => {
    const e = doc.createElement(tag);
    if (text) e.textContent = text;
    if (name) e.className = name;
    return e;
};
const host = make("div"), inside = host.attachShadow({ mode: "closed" }), look = new CSSStyleSheet();
look.replaceSync(`
:host { all: initial; display: block; min-height: 100vh; background: var(--paper); color: var(--ink);
    font: 19px/1.65 "Inter", "Segoe UI", system-ui, sans-serif; overflow-wrap: anywhere; }
main { max-width: 700px; margin: 0 auto; padding: 40px 28px 96px; }
header { border-bottom: 1px solid var(--line); margin-bottom: 28px; padding-bottom: 20px; }
h1 { font-size: 34px; line-height: 1.22; margin: 6px 0 12px; }
h2, h3, h4 { line-height: 1.3; margin: 1.6em 0 .5em; }
.site, .about, figcaption, small { color: var(--dim); font-size: 15px; line-height: 1.5; }
p { margin: 0 0 1.1em; }
a { color: var(--link); }
img, video, svg, iframe { max-width: 100%; height: auto; border-radius: 8px; }
iframe { width: 100%; aspect-ratio: 16 / 9; border: 0; }
figure { margin: 1.5em 0; }
blockquote { margin: 1.4em 0; padding-left: 18px; border-left: 3px solid var(--line); color: var(--dim); }
pre, code { font-family: monospace; font-size: 16px; background: var(--box); border-radius: 6px; }
code { padding: 1px 5px; } pre { padding: 14px 16px; overflow-x: auto; overflow-wrap: normal; } pre code { padding: 0; }
table { display: block; overflow-x: auto; border-collapse: collapse; }
td, th { border: 1px solid var(--line); padding: 6px 10px; text-align: left; }
hr { border: 0; border-top: 1px solid var(--line); margin: 2em 0; }`);
inside.adoptedStyleSheets = [look];
const colors = WAY === 2
    ? { paper: "#16181d", ink: "#dfe2e8", dim: "#9aa1ad", link: "#8ab4ff", line: "#343943", box: "#22262e" }
    : { paper: "#fbfaf7", ink: "#23262b", dim: "#686e79", link: "#1f5fd0", line: "#dedbd3", box: "#f0eee8" };
for (const c in colors) host.style.setProperty("--" + c, colors[c]);
host.style.setProperty("color-scheme", WAY === 2 ? "dark" : "light");
if (a.lang || root.lang) host.lang = a.lang || root.lang;
if (a.dir) host.dir = a.dir;

const main = make("main"), head = make("header");
const minutes = Math.max(1, Math.round(a.textContent.trim().length / 1100));
head.append(make("div", a.siteName || location.hostname.replace(/^www\./, ""), "site"), make("h1", a.title || doc.title));
const by = (a.byline || "").trim().replace(/\s+/g, " ").slice(0, 120);
head.append(make("div", (by ? by + " · " : "") + minutes + (minutes === 1 ? " minute" : " minutes") + " to read", "about"));
// (Its classes and styles are the page's; its handlers have no business here.)
for (const e of [a.content, ...a.content.querySelectorAll("*")])
    for (const n of e.getAttributeNames()) if (/^on|^style$|^class$/i.test(n)) e.removeAttribute(n);
main.append(head, doc.adoptNode(a.content));
inside.append(main);
// (A note's number leads to its place in the article: the page's own way there is hidden.)
inside.addEventListener("click", (e) => {
    const l = e.target.closest && e.target.closest("a[href]"), h = l && l.hash;
    if (!h || l.href.split("#")[0] !== location.href.split("#")[0]) return;
    e.preventDefault();
    const to = inside.getElementById(decodeURIComponent(h.slice(1)));
    if (to) to.scrollIntoView({ block: "center" });
});

// The page is only hidden, so it comes back as it was.
const at = scrollY, body = doc.body, kept = [];
const put = (e, name, value) => {
    kept.push([e, name, e.style.getPropertyValue(name), e.style.getPropertyPriority(name)]);
    e.style.setProperty(name, value, "important");
};
put(body, "display", "none");
for (const [n, v] of [["overflow", "visible"], ["height", "auto"], ["margin", "0"], ["padding", "0"], ["background", colors.paper]]) put(root, n, v);
root.append(host);
scrollTo(0, 0);
Object.defineProperty(doc, mark, { configurable: true, value: () => {
    delete doc[mark];
    host.remove();
    for (const [e, name, v, p] of kept.reverse()) v ? e.style.setProperty(name, v, p) : e.style.removeProperty(name);
    scrollTo(0, at);
} });
return 1;
