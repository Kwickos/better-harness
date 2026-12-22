// Runs before each page: keeps what it writes to the console, and shows where Claude clicks.
(() => {
  const log = (window.__bhLog = []);
  const put = (level, args) => {
    const say = (v) => {
      if (typeof v === "string") return v;
      if (v instanceof Error) return v.stack || String(v);
      try {
        return JSON.stringify(v) ?? String(v);
      } catch {
        return String(v);
      }
    };
    log.push(`${level}: ${args.map(say).join(" ")}`.slice(0, 1000));
    if (log.length > 150) log.shift();
  };
  for (const level of ["log", "info", "warn", "error"]) {
    const real = console[level];
    console[level] = (...args) => {
      put(level, args);
      real.apply(console, args);
    };
  }
  addEventListener("error", (e) => put("error", [e.message ? `${e.message} (${e.filename}:${e.lineno})` : `not loaded: ${e.target?.src || e.target?.href}`]), true);
  addEventListener("unhandledrejection", (e) => put("error", ["unhandled rejection:", e.reason]));
  window.__bhShow = (x, y) => {
    const dot = document.createElement("div");
    dot.style.cssText = `all:initial;position:fixed;left:${x - 14}px;top:${y - 14}px;width:28px;height:28px;border-radius:50%;background:rgba(127,127,127,.35);box-shadow:0 0 0 1.5px #fff,0 0 0 3px rgba(0,0,0,.45);pointer-events:none;z-index:2147483647`;
    document.documentElement.append(dot);
    dot.animate([{ transform: "scale(1.7)", opacity: 0 }, { transform: "scale(1)", opacity: 1, offset: 0.35 }, { transform: "scale(.6)", opacity: 0 }], { duration: 520, easing: "ease-out" }).onfinish = () => dot.remove();
  };
})();
