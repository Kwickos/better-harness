// What Claude does in a page of the built-in browser. Called with the tool's arguments; gives back
// { text } or { error }. Elements keep their number from the last read, in window.__bh.
(async (a) => {
  const shown = (e) => {
    if (e.checkVisibility && !e.checkVisibility({ opacityProperty: true, visibilityProperty: true })) return false;
    const r = e.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  };
  const name = (e) => (e.getAttribute("aria-label") || e.innerText || e.placeholder || e.title || e.alt || e.name || "").replace(/\s+/g, " ").trim().slice(0, 120);
  const what = (e) => {
    const tag = e.tagName.toLowerCase();
    const type = e.type || "";
    if (tag === "a") return "link";
    if (tag === "select") return `list = ${e.selectedOptions?.[0]?.text ?? ""}`;
    if (type === "checkbox" || type === "radio") return `${type} ${e.checked ? "on" : "off"}`;
    // A password never leaves the page.
    if (type === "password") return "password field";
    if (tag === "input" && !["button", "submit", "reset"].includes(type)) return `field = "${String(e.value).slice(0, 80)}"`;
    if (tag === "textarea") return `field = "${String(e.value).slice(0, 80)}"`;
    if (e.isContentEditable) return "editable";
    return e.getAttribute("role") || "button";
  };
  const ACTS = "a[href],button,input:not([type=hidden]),textarea,select,summary,[role=button],[role=link],[role=tab],[role=menuitem],[role=checkbox],[role=switch],[role=option],[contenteditable=''],[contenteditable=true],[onclick]";
  const BLOCK = /^(block|flex|grid|list-item|table|table-row|flow-root)$/;
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));

  const read = () => {
    const refs = (window.__bh = []);
    const out = [];
    let line = "";
    const end = () => {
      const t = line.replace(/\s+/g, " ").trim();
      if (t) out.push(t);
      line = "";
    };
    const walk = (node) => {
      if (node.nodeType === 3) {
        line += node.data;
        return;
      }
      if (node.nodeType !== 1 || /^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE|SVG|svg)$/.test(node.tagName) || !(shown(node) || getComputedStyle(node).display === "contents" || node.children.length)) return;
      const block = BLOCK.test(getComputedStyle(node).display) || node.tagName === "BR";
      if (block) end();
      if (node.matches(ACTS) && shown(node)) {
        refs.push(node);
        line += ` [${refs.length}] ${what(node)} "${name(node)}" `;
      } else {
        const h = /^H([1-6])$/.exec(node.tagName);
        if (h) line += "#".repeat(+h[1]) + " ";
        if (node.tagName === "IMG" && node.alt) line += ` (image: ${node.alt}) `;
        for (const c of node.shadowRoot ? node.shadowRoot.childNodes : node.childNodes) walk(c);
      }
      if (block) end();
    };
    if (document.body) walk(document.body);
    end();
    const wanted = (a.text || "").toLowerCase();
    let text = (wanted ? out.filter((l) => l.toLowerCase().includes(wanted)) : out).join("\n");
    if (text.length > 14000) text = text.slice(0, 14000) + "\n… cut: use text to filter, or scroll and take a screenshot.";
    return `${document.title}\n${location.href}\n\n${text || "(nothing to read)"}`;
  };

  const find = () => {
    if (a.ref != null) {
      const e = (window.__bh || [])[a.ref - 1];
      if (!e || !e.isConnected) throw new Error(`No element [${a.ref}] any more: read the page again.`);
      e.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
      return e;
    }
    if (a.x != null && a.y != null) {
      const e = document.elementFromPoint(a.x, a.y);
      if (!e) throw new Error("Nothing at this point.");
      return e;
    }
    return null;
  };
  const mouse = (e, type, x, y) => e.dispatchEvent(new (type.startsWith("pointer") ? PointerEvent : MouseEvent)(type, { bubbles: true, cancelable: true, composed: true, view: window, clientX: x, clientY: y, button: 0, buttons: /down/.test(type) ? 1 : 0, detail: 1, pointerId: 1, isPrimary: true }));
  const press = (e, key) => {
    const code = { " ": "Space" }[key] || (key.length === 1 ? "Key" + key.toUpperCase() : key);
    const keyCode = { Enter: 13, Escape: 27, Tab: 9, Backspace: 8, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, " ": 32 }[key] || key.toUpperCase().charCodeAt(0);
    const init = { key, code, keyCode, which: keyCode, bubbles: true, cancelable: true, composed: true };
    const go = e.dispatchEvent(new KeyboardEvent("keydown", init));
    // A made-up key does nothing by itself: a form is sent by hand.
    if (go && key === "Enter" && e.form && e.tagName === "INPUT") e.form.requestSubmit();
    e.dispatchEvent(new KeyboardEvent("keyup", init));
  };

  try {
    switch (a.action) {
      case "read":
        return { text: read() };
      case "click": {
        const e = find();
        if (!e) throw new Error("ref, or x and y, are required.");
        const r = e.getBoundingClientRect();
        const [x, y] = a.ref != null ? [r.left + r.width / 2, r.top + r.height / 2] : [a.x, a.y];
        window.__bhShow?.(x, y);
        await wait(140);
        for (const t of ["pointerover", "pointerdown", "mousedown"]) mouse(e, t, x, y);
        e.focus?.({ preventScroll: true });
        for (const t of ["pointerup", "mouseup"]) mouse(e, t, x, y);
        e.click();
        return { text: `Clicked ${what(e)} "${name(e)}".` };
      }
      case "type": {
        const e = find() || document.activeElement;
        if (!e || e === document.body) throw new Error("No field: pass its ref.");
        const text = a.text ?? "";
        e.focus();
        if (e.isContentEditable) {
          document.execCommand("selectAll");
          document.execCommand("insertText", false, text);
        } else if (e.tagName === "SELECT") {
          const o = [...e.options].find((o) => o.text.trim() === text || o.value === text);
          if (!o) throw new Error(`No choice "${text}". There is: ${[...e.options].map((o) => o.text.trim()).join(", ")}`);
          e.value = o.value;
        } else {
          // Through the prototype: React watches the element's own setter.
          const proto = e.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
          Object.getOwnPropertyDescriptor(proto, "value").set.call(e, text);
        }
        e.dispatchEvent(new InputEvent("input", { bubbles: true, data: text, inputType: "insertText" }));
        e.dispatchEvent(new Event("change", { bubbles: true }));
        if (a.submit) press(e, "Enter");
        return { text: `Typed in "${name(e)}".` };
      }
      case "key":
        if (!a.text) throw new Error("text is required: the key.");
        press(document.activeElement || document.body, a.text);
        return { text: `Pressed ${a.text}.` };
      case "scroll": {
        const e = find();
        const dy = a.dy ?? innerHeight * 0.85;
        if (!e || a.ref == null) {
          let box = e;
          while (box && !(box.scrollHeight > box.clientHeight + 4 && /auto|scroll/.test(getComputedStyle(box).overflowY))) box = box.parentElement;
          (box || window).scrollBy({ top: dy, behavior: "instant" });
        }
        return { text: `At ${Math.round(scrollY)} of ${Math.max(0, document.documentElement.scrollHeight - innerHeight)} px.` };
      }
      case "console":
        return { text: (window.__bhLog || []).join("\n") || "(nothing in the console)" };
      case "eval": {
        const v = await (0, eval)(a.text || "");
        return { text: String(typeof v === "string" ? v : JSON.stringify(v, null, 1) ?? v).slice(0, 14000) };
      }
      case "size":
        return { text: `${innerWidth}` };
    }
    throw new Error(`Unknown action ${a.action}.`);
  } catch (e) {
    return { error: String(e?.message || e) };
  }
})
