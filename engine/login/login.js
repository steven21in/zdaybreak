/* Fields for names and passwords, in the page's own process (login.c). A function: with `say`
 * it watches this page, without it returns what fills them in. What it uses is taken before
 * any script of the page runs. */
(function (say) {
  "use strict";
  const all = Function.prototype.call.bind(Element.prototype.querySelectorAll);
  const allIn = (s, q) => [...(s instanceof Element ? all(s, q) : s.querySelectorAll(q))];
  const box = Function.prototype.call.bind(Element.prototype.getBoundingClientRect);
  const style = window.getComputedStyle.bind(window);
  const value = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
  const get = e => value.get.call(e);

  const seen = e => {
    if (!e.isConnected)
      return false;
    const r = box(e);
    return r.width > 4 && r.height > 4 && style(e).visibility !== "hidden";
  };
  const auto = e => (e.getAttribute("autocomplete") || "").toLowerCase();
  const input = e => e instanceof HTMLInputElement;
  /* The form, or without one the page (or the piece of it that is shut off). */
  const scope = e => e.form || (e.getRootNode ? e.getRootNode() : document);
  const secrets = s => allIn(s, "input[type=password]").filter(e => !/one-time-code|cc-/.test(auto(e)) && seen(e));
  const NAMES = "input:not([type]),input[type=text],input[type=email],input[type=tel]";
  const nameIn = (s, secret) => {
    const n = allIn(s, NAMES), said = n.filter(e => /username/.test(auto(e)));
    /* (Also one that is hidden: the page asked for the name before.) */
    if (said.length)
      return said.find(seen) || said[0];
    const before = n.filter(e => seen(e) && (!secret || e.compareDocumentPosition(secret) & 4));
    return before.find(e => e.type === "email") || before[before.length - 1] || null;
  };
  /* 1 a name, 2 a password, 3 a new password, 0 something else. */
  const kind = e => {
    if (!input(e) || e.readOnly || e.disabled)
      return 0;
    const s = scope(e), p = secrets(s);
    if (e.type === "password") {
      const i = p.indexOf(e), a = auto(e);
      return i < 0 ? 0 : /current/.test(a) ? 2 : /new-/.test(a) || p.length === 2 || i > 0 ? 3 : 2;
    }
    if (!e.matches(NAMES))
      return 0;
    return /username/.test(auto(e)) || p.length === 1 && nameIn(s, p[0]) === e ? 1 : 0;
  };

  if (!say)
    return function (site, name, secret) {
      if (location.origin !== site)
        return 0;
      let at = document.activeElement;
      while (at && at.shadowRoot && at.shadowRoot.activeElement)
        at = at.shadowRoot.activeElement;
      if (!at || !kind(at))
        at = secrets(document)[0];
      if (!at)
        return 0;
      const s = scope(at), p = at.type === "password" ? at : secrets(s)[0], n = nameIn(s, p);
      const put = (e, t) => {
        if (!e || !t || e.readOnly || get(e) === t)
          return;
        value.set.call(e, t);
        e.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true, inputType: "insertText" }));
        e.dispatchEvent(new Event("change", { bubbles: true }));
      };
      if (n && seen(n))
        put(n, name);
      put(p, secret);
      return 1;
    };

  const add = Function.prototype.call.bind(EventTarget.prototype.addEventListener);
  const on = (t, what, f) => add(t, what, e => { try { f(e); } catch (_) {} }, { capture: true, passive: true });
  const later = window.setTimeout.bind(window), frame = window.requestAnimationFrame.bind(window);
  const target = e => e.composedPath()[0] || e.target;

  /* Where the field with the caret is, for the list under it. */
  let at = null, soon = false;
  const tell = () => {
    const k = at && seen(at) ? kind(at) : 0, r = at ? box(at) : { x: 0, y: 0, width: 0, height: 0 };
    const v = window.visualViewport, z = v.scale * window.devicePixelRatio;
    say("field", k, Math.round((r.x - v.offsetLeft) * z), Math.round((r.y - v.offsetTop) * z), Math.round(r.width * z), Math.round(r.height * z));
  };
  const again = () => {
    if (at && !soon) {
      soon = true;
      frame(() => { soon = false; try { tell(); } catch (_) {} });
    }
  };
  on(window, "focusin", e => {
    const t = target(e), was = at;
    at = kind(t) ? t : null;
    if (at || was)
      tell();
    if (at)
      later(again, 400);
  });
  on(window, "focusout", () => { if (at) { at = null; tell(); } });
  on(window, "scroll", again);
  on(window, "resize", again);
  on(window.visualViewport, "resize", again);
  on(window.visualViewport, "scroll", again);

  /* Someone signs in: the browser hears with what, then if it worked (`gone`: the field went
   * away; or the next page has none). */
  let tried = 0;
  const attempt = e => {
    const s = scope(e), p = secrets(s).filter(get);
    if (!p.length) {
      const n = nameIn(s, null);
      if (n && kind(n) === 1 && get(n))
        say("name", location.origin, get(n));
      return;
    }
    const n = nameIn(s, p[0]), v = p.map(get);
    /* Old and new, or old, new and new again. */
    const k = p.findIndex(e => /new-/.test(auto(e)));
    say("tried", location.origin, n ? get(n) : "", v[k >= 0 ? k : p.length > 1 ? 1 : 0]);
    const mine = ++tried;
    let left = 20;
    const look = () => {
      if (at && !seen(at)) {
        at = null;
        tell();
      }
      if (mine !== tried)
        return;
      if (!seen(p[0]))
        say("gone");
      else if (--left)
        later(look, 500);
    };
    later(look, 500);
  };
  on(window, "submit", e => attempt(allIn(e.target, "input")[0] || e.target));
  on(window, "keydown", e => { if (e.isTrusted && e.key === "Enter" && input(target(e))) attempt(target(e)); });
  on(window, "click", e => {
    const b = e.isTrusted && target(e).closest && target(e).closest("button,input[type=submit],input[type=image],[role=button],a");
    if (b)
      attempt(b);
  });
  on(window, "load", () => later(() => { if (!tried) say("here", secrets(document).length); }, 600));
})
