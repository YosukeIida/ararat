import argparse
import html
import json
import re
from pathlib import Path

HREF = re.compile(r'href="#([^"]*)"')
ID = re.compile(r"[A-Za-z0-9][A-Za-z0-9-]*\Z")
PAGES = [("flows", "Flows"), ("components", "Components"), ("tokens", "Tokens")]
TOKEN_KEYS = {"intro", "color", "type", "spacing", "radius"}
MONO = "ui-monospace, 'SF Mono', Menlo, monospace"

INDEX_CSS = """body{margin:0;background:var(--canvas);color:var(--fg)}
.sf-bar{position:sticky;top:0;z-index:10;display:flex;flex-wrap:wrap;gap:0 32px;align-items:center;padding:0 48px;background:var(--canvas);border-bottom:1px solid var(--border)}
.sf-bar h1{margin:0;padding:14px 0;font-size:17px}
.sf-bar nav{display:flex;flex-wrap:wrap;gap:0 24px;font-size:14px}
.sf-bar nav a{padding:15px 0 13px;color:var(--muted);text-decoration:none;border-bottom:2px solid transparent}
.sf-bar nav a:hover{color:var(--fg)}
.sf-bar nav a[aria-current]{color:var(--fg);border-bottom-color:var(--accent)}
.sf-page{padding:0 0 48px}
.sf-tools{display:flex;flex-wrap:wrap;gap:10px 22px;align-items:center;padding:20px 48px 0;font-size:13.5px;color:var(--muted)}
.sf-finder{position:relative;width:min(270px,100%);z-index:8;color:var(--fg)}
.sf-finder input{box-sizing:border-box;width:100%;padding:6px 10px;border-radius:6px;border:1px solid var(--muted);background:var(--canvas);color:inherit;font:inherit}
.sf-finder input::placeholder{color:var(--muted);opacity:1}
.sf-popup{position:absolute;top:calc(100% + 4px);left:0;width:min(380px,100vw - 96px);max-height:42vh;overflow:auto;overscroll-behavior:contain;background:var(--canvas);border:1px solid var(--border);border-radius:8px;box-shadow:0 6px 22px #0003;overflow-wrap:anywhere}
.sf-popup a:not([hidden]),.sf-popup [role=status]:not([hidden]){display:block;padding:9px 12px;color:inherit;text-decoration:none;line-height:1.4}
.sf-popup small{display:block;font-size:12px;color:var(--muted)}
.sf-popup a:hover,.sf-popup [aria-selected=true]{background:color-mix(in srgb,var(--accent) 14%,var(--canvas))}
.sf-popup [aria-selected=true]{box-shadow:inset 3px 0 var(--accent)}
.sf-frame.sf-found{outline:5px solid var(--accent);outline-offset:7px}
.sf-tools label{display:flex;gap:6px;align-items:center;color:var(--fg)}
.sf-steps .sf-summary{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.sf-steps [role=status]{white-space:nowrap}
.sf-steps:not([hidden]){display:flex;flex:1 1 440px;min-width:0;align-items:center;gap:6px;color:var(--fg);font-variant-numeric:tabular-nums}
.sf-zoombar{display:flex;gap:4px}
.sf-steps button,.sf-zoombar button{font:inherit;color:var(--fg);background:none;border:1px solid var(--border);border-radius:6px;padding:3px 10px;min-width:34px;cursor:pointer}
#sf-z100{min-width:62px;font-variant-numeric:tabular-nums}
.sf-key{display:flex;gap:6px;align-items:center}
.sf-key svg{margin-left:10px}
.sf-hint{flex-basis:100%}
.sf-mapwrap{position:relative;overflow:hidden;height:calc(100vh - 170px);min-height:420px;margin:14px 48px 0;border:1px solid var(--border);border-radius:8px;cursor:grab;touch-action:none;user-select:none;-webkit-user-select:none}
.sf-mapwrap:focus-visible{outline:2px solid var(--accent)}
.sf-mapwrap.sf-dragging{cursor:grabbing}
.sf-map{position:absolute;left:0;top:0;width:max-content;transform-origin:0 0}
.sf-wires{position:absolute;left:0;top:0;z-index:5;pointer-events:none;overflow:visible}
.sf-line{display:flex;gap:160px;align-items:flex-start}
.sf-line+.sf-line{margin-top:160px}
.sf-row{flex:none;width:max-content;padding:36px 44px 48px;border:1px solid var(--border);border-radius:16px;background:color-mix(in srgb,var(--fg) 3%,transparent)}
.sf-labels{position:absolute;inset:0;overflow:hidden;pointer-events:none}
.sf-labels h2{position:absolute;left:0;top:0;margin:0;font-size:15px;font-weight:600;white-space:nowrap}
.sf-flowname{all:unset;display:block;max-width:100%;overflow:hidden;text-overflow:ellipsis;pointer-events:auto;cursor:pointer;color:var(--fg);padding:2px 0 8px}
.sf-flowname:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
body:has(.sf-frame:target) .sf-labels{display:none}
.sf-grid{display:grid;column-gap:150px;row-gap:56px;align-items:start}
.sf-frame{margin:0;flex:none}
.sf-frame figcaption{display:flex;gap:14px;align-items:baseline;margin-bottom:10px;font-size:14px;color:var(--muted)}
.sf-pin{all:unset;cursor:pointer;color:var(--fg);font-weight:600}
.sf-pin:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
.sf-frame.sf-pinned .sf-pin{color:var(--accent)}
.sf-frame:not(:target) .sf-screen{cursor:pointer}
.sf-screen{position:relative;isolation:isolate;width:var(--w);height:var(--h);overflow:hidden;box-shadow:0 0 0 1px var(--border)}
.sf-frame.sf-on .sf-screen{box-shadow:0 0 0 2px var(--accent)}
.sf-frame.sf-on a.hot{outline:2px solid var(--accent);outline-offset:1px}
.sf-w{fill:none;stroke:var(--accent);stroke-width:2;opacity:.4}
.sf-k-back{stroke:var(--muted);stroke-dasharray:7 6}
.sf-k-auto{stroke-dasharray:1 6;stroke-linecap:round;stroke-width:2.5}
.sf-dot{fill:var(--accent);opacity:.6}
.sf-dot.sf-k-back{fill:var(--muted)}
.sf-lab{display:none}
.sf-lab rect{fill:var(--canvas);stroke:var(--accent)}
.sf-lab text{fill:var(--fg);font-size:13px}
.sf-focusing .sf-w,.sf-focusing .sf-dot{opacity:.06}
.sf-focusing .sf-out{opacity:1;stroke-width:3}
.sf-focusing .sf-dot.sf-out{opacity:1}
.sf-focusing .sf-in{opacity:.8}
.sf-focusing .sf-lab.sf-out{display:inline}
.sf-dup{display:none}
.sf-focusing .sf-dup.sf-out{display:inline}
.sf-map.no-back .sf-k-back,.sf-map.no-wires .sf-wires{display:none}
.sf-close{display:none}
.sf-frame:target{position:fixed;inset:0;z-index:100;display:flex;flex-direction:column;align-items:center;justify-content:safe center;overflow:auto;padding:24px;box-sizing:border-box;background:rgba(0,0,0,0.78)}
.sf-frame:target .sf-play{display:none}
.sf-frame:target figcaption,.sf-frame:target figcaption :is(button,a){color:#fff}
.sf-frame:target .sf-close{display:inline}
body:has(.sf-frame:target){overflow:hidden}
body:has(.sf-frame:target) .sf-map{transform:none!important}
body:has(.sf-frame:target) .sf-mapwrap{touch-action:auto}
body:has(.sf-frame:target) .sf-wires{display:none}
.sf-sheets{display:flex;flex-direction:column;gap:48px;padding:48px 48px 0;overflow-x:auto}
.sf-sheets>div{position:relative;isolation:isolate;flex:none;scroll-margin-top:64px}
.sf-sheets>div>:first-child{width:auto!important;height:auto!important}
.sf-dev{display:grid;grid-template-columns:240px minmax(0,1fr) 300px;grid-template-areas:"layers canvas inspect";align-items:start}
.sf-layers{grid-area:layers;border-right:1px solid var(--border)}
.sf-parts{grid-area:canvas;min-width:0}
.sf-inspect{grid-area:inspect;border-left:1px solid var(--border)}
.sf-layers,.sf-inspect{position:sticky;top:var(--sf-top,51px);height:calc(100vh - var(--sf-top,51px));overflow:auto;box-sizing:border-box;padding:16px 0;font-size:13px;background:var(--canvas)}
.sf-dev h2{margin:0 16px 10px;font-size:13px;font-weight:600}
.sf-tip{margin:14px 16px 0;color:var(--muted);line-height:1.45}
.sf-node{all:unset;display:flex;gap:8px;align-items:center;width:100%;box-sizing:border-box;min-height:26px;padding:3px 12px;white-space:nowrap;color:var(--fg)}
.sf-node:hover{background:color-mix(in srgb,var(--fg) 7%,transparent)}
.sf-node[aria-current]{background:color-mix(in srgb,var(--accent) 24%,transparent)}
.sf-node:focus-visible{outline:2px solid var(--accent);outline-offset:-2px}
.sf-glyph{flex:none;width:14px;text-align:center;font-size:11px;color:var(--muted)}
.sf-head{padding:0 16px 12px}
.sf-head b{display:block;font-size:15px;overflow-wrap:anywhere}
.sf-head span{color:var(--muted)}
.sf-props section{padding:12px 16px;border-top:1px solid var(--border)}
.sf-props h3{margin:0 0 8px;font-size:12px;font-weight:600;color:var(--muted)}
.sf-props dl{display:grid;grid-template-columns:84px minmax(0,1fr);gap:6px 10px;margin:0}
.sf-props dt{color:var(--muted)}
.sf-props dd{margin:0;overflow-wrap:anywhere;font-variant-numeric:tabular-nums}
.sf-props pre{margin:0;white-space:pre-wrap;overflow-wrap:anywhere;font:12px/1.5 ui-monospace,Menlo,monospace;color:var(--muted)}
.sf-sw{display:inline-block;width:12px;height:12px;margin-right:6px;border-radius:3px;box-shadow:inset 0 0 0 1px var(--border);vertical-align:-2px}
.sf-ov{position:absolute;inset:0;z-index:50;pointer-events:none}
.sf-ov>div{position:absolute;box-sizing:border-box}
.sf-ov-pad{background:rgba(255,95,162,.28)}
.sf-ov-gap{background:repeating-linear-gradient(45deg,rgba(255,95,162,.5) 0 2px,rgba(255,95,162,.14) 2px 6px)}
.sf-ov-kid{outline:1px dashed rgba(13,153,255,.75)}
.sf-ov-sel{box-shadow:0 0 0 1.5px #0d99ff}
.sf-ov-hover{box-shadow:0 0 0 1px #0d99ff}
.sf-ov b{position:absolute;left:50%;top:50%;transform:translate(-50%,-50%);padding:0 4px;border-radius:3px;background:#ff5fa2;color:#fff;font:600 10px/14px ui-monospace,Menlo,monospace;white-space:nowrap}
.sf-ov-size b{top:0;transform:translate(-50%,0);background:#0d99ff}
.sf-ov-hover b{left:0;top:-16px;transform:none;background:#0d99ff}
@media (max-width:1099px){.sf-dev{grid-template-columns:minmax(0,1fr);grid-template-areas:"canvas" "inspect" "layers"}
.sf-layers,.sf-inspect{position:static;height:auto;border:0;border-top:1px solid var(--border)}
.sf-inspect{position:sticky;bottom:0;top:auto;max-height:45vh;box-shadow:0 -8px 24px rgba(0,0,0,.25)}}
.sf-review{display:flex;flex-direction:column;height:calc(100dvh - var(--sf-top))}
.sf-review .sf-mapwrap{flex:1;min-height:140px}
@media (max-width:1024px),(max-height:600px){.sf-review .sf-hint{display:none}}
@media (max-width:600px){
.sf-finder{width:100%}
.sf-popup{width:100%;box-sizing:border-box}
.sf-bar,.sf-tools{padding-left:16px;padding-right:16px}.sf-mapwrap{margin:12px 16px 0}.sf-sheets{padding:24px 16px 0}}"""

INDEX_JS = r"""(() => {
  const map = document.querySelector(".sf-map"), svg = map.querySelector(".sf-wires"), NS = "http://www.w3.org/2000/svg";
  const data = JSON.parse(document.getElementById("sf-data").textContent);
  const frames = {};
  map.querySelectorAll(".sf-frame").forEach(f => { frames[f.id] = f; });
  const wrap = map.parentElement, pct = document.getElementById("sf-z100");
  const playing = () => !!document.querySelector(".sf-frame:target");
  const flowsPage = document.getElementById("sf-flows"), bar = document.querySelector(".sf-bar");
  let pinned = null;
  const add = (name, attrs, parent) => {
    const e = document.createElementNS(NS, name);
    for (const k in attrs) e.setAttribute(k, attrs[k]);
    (parent || svg).appendChild(e);
    return e;
  };
  let s = 1, tx = 0, ty = 0, fitted = true;
  const MIN = 0.05, MAX = 4;
  const flows = [...map.querySelectorAll(".sf-row")], names = [...wrap.querySelectorAll(".sf-labels h2")];
  function apply() {
    map.style.transform = `translate(${tx}px,${ty}px) scale(${s})`;
    names.forEach((n, i) => { n.style.transform = `translate(${tx + flows[i].offsetLeft * s}px,${ty + flows[i].offsetTop * s}px) translateY(-100%)`; n.style.maxWidth = flows[i].offsetWidth * s + "px"; });
    pct.textContent = Math.round(s * 100) + "%";
  }
  function zoomAt(ns, cx, cy) {
    ns = Math.min(MAX, Math.max(MIN, ns));
    tx = cx - (cx - tx) * ns / s; ty = cy - (cy - ty) * ns / s; s = ns; fitted = false; apply();
  }
  const zoomCenter = ns => zoomAt(ns, wrap.clientWidth / 2, wrap.clientHeight / 2);
  function fitTo(x, y, w, h) {
    const pad = 40, W = wrap.clientWidth, H = wrap.clientHeight;
    s = Math.min(MAX, Math.max(MIN, Math.min((W - 2 * pad) / w, (H - 2 * pad) / h)));
    tx = (W - w * s) / 2 - x * s; ty = (H - h * s) / 2 - y * s; apply();
  }
  function fitAll() { fitTo(0, 0, map.offsetWidth, map.offsetHeight); fitted = true; }
  const fitBox = e => { fitTo(e.offsetLeft, e.offsetTop, e.offsetWidth, e.offsetHeight); fitted = false; };
  function fitScreen(id) {
    const f = frames[id];
    if (!f) return fitAll();
    fitTo(f.offsetLeft, f.offsetTop, f.offsetWidth, f.offsetHeight); fitted = false;
  }
  let stale = false;
  function draw() {
    if (playing() || flowsPage.hidden) { stale = true; return; }
    stale = false;
    const o = map.getBoundingClientRect();
    const box = e => { const r = e.getBoundingClientRect(); return { x: (r.left - o.left) / s, y: (r.top - o.top) / s, w: r.width / s, h: r.height / s }; };
    svg.replaceChildren();
    svg.setAttribute("width", map.offsetWidth);
    svg.setAttribute("height", map.offsetHeight);
    const defs = add("defs", {});
    for (const [kind, color] of [["tap", "var(--accent)"], ["auto", "var(--accent)"], ["back", "var(--muted)"]]) {
      const m = add("marker", { id: "sf-ah-" + kind, viewBox: "0 0 10 10", refX: 8, refY: 5, markerWidth: 7, markerHeight: 7, orient: "auto" }, defs);
      add("path", { d: "M0,0 L10,5 L0,10 z", style: "fill:" + color }, m);
    }
    const wires = [], rank = { tap: 0, auto: 1, back: 2 }, seen = new Set();
    const path = (e, root) => { const p = []; for (; e !== root; e = e.parentElement) p.push([...e.parentElement.children].indexOf(e)); return p.join("."); };
    for (const f of map.querySelectorAll(".sf-frame")) {
      const id = f.id, scr = f.querySelector(".sf-screen"), sb = box(scr), byTarget = {}, flow = flows.indexOf(f.closest(".sf-row"));
      for (const w of data[id] || []) {
        const i = (byTarget[w.to] ||= { kind: w.kind, labels: [] });
        i.labels.push(w.label);
        if (rank[w.kind] < rank[i.kind]) i.kind = w.kind;
      }
      for (const a of scr.querySelectorAll("a.hot")) {
        const t = a.getAttribute("href").slice(1), info = byTarget[t];
        if (!info || t === id || !frames[t]) continue;
        const key = [flow, t, info.labels.join(" / "), path(a, scr)].join("|"), dup = info.kind === "tap" && seen.has(key);
        seen.add(key);
        const tb = box(frames[t].querySelector(".sf-screen"));
        let hs = box(a);
        if (hs.w * hs.h > 0.8 * sb.w * sb.h) hs = { x: sb.x, y: sb.y + sb.h / 2, w: sb.w, h: 0 };
        const sameCol = Math.abs(tb.x - sb.x) < 1, right = sameCol || tb.x + tb.w / 2 > hs.x + hs.w / 2;
        const sx = right ? hs.x + hs.w : hs.x, sy = hs.y + hs.h / 2;
        const side = !sameCol && tb.x > sb.x ? "L" : "R";
        wires.push({ s: id, t, info, sx, sy, right, tb, side, dup });
      }
    }
    const groups = {};
    wires.forEach((w, i) => (groups[w.dup ? i : w.t + w.side] ||= []).push(w));
    for (const g of Object.values(groups)) {
      const tb = g[0].tb;
      g.sort((a, b) => a.sy - b.sy);
      g.forEach((w, i) => {
        w.tx = w.side === "L" ? tb.x : tb.x + tb.w;
        w.ty = g.length === 1 ? Math.min(Math.max(w.sy, tb.y + 40), tb.y + tb.h - 40) : tb.y + 60 + (i + 0.5) * (tb.h - 120) / g.length;
      });
    }
    for (const w of wires) {
      const { s, t, info, sx, sy, tx, ty, side } = w;
      const c = Math.max(60, Math.abs(tx - sx) / 2), cx = side === "L" ? tx - c : tx + c;
      const d = `M${sx},${sy} C${sx + (w.right ? c : -c)},${sy} ${cx},${ty} ${tx},${ty}`;
      const ids = { "data-from": s, "data-to": t }, k = `sf-k-${info.kind}${w.dup ? " sf-dup" : ""}`;
      const p = add("path", { d, class: `sf-w ${k}`, "marker-end": `url(#sf-ah-${info.kind})`, ...ids });
      add("circle", { cx: sx, cy: sy, r: 4.5, class: `sf-dot ${k}`, ...ids });
      const mid = p.getPointAtLength(p.getTotalLength() / 2), text = info.labels.join(" / ");
      const g = add("g", { class: `sf-lab ${k}`, ...ids }), wdt = text.length * 7 + 18;
      add("rect", { x: mid.x - wdt / 2, y: mid.y - 13, width: wdt, height: 26, rx: 13 }, g);
      add("text", { x: mid.x, y: mid.y + 4.5, "text-anchor": "middle" }, g).textContent = text;
    }
    if (fitted) fitAll(); else apply();
  }
  function focus(id) {
    map.classList.toggle("sf-focusing", !!id);
    svg.querySelectorAll("[data-from]").forEach(n => {
      n.classList.toggle("sf-out", n.dataset.from === id);
      n.classList.toggle("sf-in", n.dataset.to === id && n.dataset.from !== id);
    });
    for (const k in frames) frames[k].classList.toggle("sf-on", k === id);
  }
  map.addEventListener("mouseover", e => { if (!pinned) { const f = e.target.closest(".sf-frame"); focus(f && f.id); } });
  map.addEventListener("mouseleave", () => { if (!pinned) focus(null); });
  function pin(id) {
    pinned = id;
    for (const k in frames) frames[k].classList.toggle("sf-pinned", k === id);
    focus(id);
  }
  let drag = null, moved = false, over = false;
  wrap.addEventListener("pointerenter", () => { over = true; });
  wrap.addEventListener("pointerleave", () => { over = false; });
  wrap.addEventListener("dragstart", e => e.preventDefault());
  wrap.addEventListener("pointerdown", e => {
    if (playing() || e.button === 2) return;
    if (e.button === 1) e.preventDefault();
    drag = { id: e.pointerId, x: e.clientX, y: e.clientY, tx, ty }; moved = false;
  });
  wrap.addEventListener("pointermove", e => {
    if (!drag || e.pointerId !== drag.id) return;
    const dx = e.clientX - drag.x, dy = e.clientY - drag.y;
    if (!moved && Math.hypot(dx, dy) < 4) return;
    if (!moved) { moved = true; wrap.setPointerCapture(e.pointerId); wrap.classList.add("sf-dragging"); }
    tx = drag.tx + dx; ty = drag.ty + dy; fitted = false; apply();
  });
  const endDrag = () => { drag = null; wrap.classList.remove("sf-dragging"); };
  wrap.addEventListener("pointerup", endDrag);
  wrap.addEventListener("pointercancel", endDrag);
  wrap.addEventListener("wheel", e => {
    if (playing()) return;
    e.preventDefault();
    const k = e.deltaMode === 1 ? 16 : 1, r = wrap.getBoundingClientRect();
    let dx = e.deltaX * k, dy = e.deltaY * k;
    if (e.ctrlKey || e.metaKey) return zoomAt(s * Math.exp(-Math.max(-50, Math.min(50, dy)) * 0.006), e.clientX - r.left, e.clientY - r.top);
    if (e.shiftKey && !dx) [dx, dy] = [dy, 0];
    tx -= dx; ty -= dy; fitted = false; apply();
  }, { passive: false });
  let g0 = 1;
  wrap.addEventListener("gesturestart", e => { if (!playing()) { e.preventDefault(); g0 = s; } });
  wrap.addEventListener("gesturechange", e => {
    if (playing()) return;
    e.preventDefault();
    const r = wrap.getBoundingClientRect();
    zoomAt(g0 * e.scale, e.clientX - r.left, e.clientY - r.top);
  });
  wrap.addEventListener("scroll", () => {
    if (!playing()) { tx -= wrap.scrollLeft; ty -= wrap.scrollTop; fitted = false; apply(); }
    wrap.scrollLeft = 0; wrap.scrollTop = 0;
  });
  wrap.addEventListener("click", e => {
    if (playing() || e.target.closest(".sf-play")) return;
    const name = e.target.closest(".sf-flowname");
    if (name) { if (!moved) fitBox(flows[name.dataset.flow]); moved = false; return; }
    const f = e.target.closest(".sf-frame");
    if (f) e.preventDefault();
    if (moved) { moved = false; return; }
    pin(f && f.id);
  });
  document.getElementById("sf-zout").addEventListener("click", () => zoomCenter(s / 1.5));
  document.getElementById("sf-zin").addEventListener("click", () => zoomCenter(s * 1.5));
  pct.addEventListener("click", () => zoomCenter(1));
  document.getElementById("sf-zfit").addEventListener("click", fitAll);
  document.addEventListener("keydown", e => {
    if (playing() || e.target === search) return;
    if (e.key === "Escape" && pinned) return pin(null);
    if (!over && !wrap.contains(document.activeElement)) return;
    const ui = e.target.closest && e.target.closest("button, a, input, select, textarea");
    if (ui && (e.code === "Space" || e.key.startsWith("Arrow"))) return;
    const mod = e.metaKey || e.ctrlKey, step = e.shiftKey ? 240 : 60;
    const act = e.shiftKey && !mod && e.code === "Digit1" ? fitAll
      : e.shiftKey && !mod && e.code === "Digit2" ? () => fitScreen(pinned)
      : e.shiftKey && !mod && e.code === "Digit0" ? () => zoomCenter(1)
      : (e.shiftKey || mod) && (e.code === "Equal" || e.code === "NumpadAdd") ? () => zoomCenter(s * 1.5)
      : (e.shiftKey || mod) && (e.code === "Minus" || e.code === "NumpadSubtract") ? () => zoomCenter(s / 1.5)
      : mod ? null
      : e.key === "ArrowLeft" ? () => { tx += step; fitted = false; apply(); }
      : e.key === "ArrowRight" ? () => { tx -= step; fitted = false; apply(); }
      : e.key === "ArrowUp" ? () => { ty += step; fitted = false; apply(); }
      : e.key === "ArrowDown" ? () => { ty -= step; fitted = false; apply(); }
      : e.code === "Space" ? () => {}
      : null;
    if (act) { e.preventDefault(); act(); }
  });
  document.getElementById("sf-show").addEventListener("change", e => map.classList.toggle("no-wires", !e.target.checked));
  document.getElementById("sf-back").addEventListener("change", e => map.classList.toggle("no-back", !e.target.checked));
  const pages = [...document.querySelectorAll(".sf-page")], tabs = [...document.querySelectorAll(".sf-bar nav a")];
  const dev = document.getElementById("sf-components");
  let showParts = () => {};
  const search = document.querySelector(".sf-finder input"), popup = search.nextElementSibling;
  const options = [...popup.querySelectorAll("[role=option]")];
  let matches = [], active, highlighted, timer;
  function choose(item) {
    if (active) active.setAttribute("aria-selected", "false");
    active = item;
    if (item) {
      item.setAttribute("aria-selected", "true");
      search.setAttribute("aria-activedescendant", item.id);
      if (item.offsetTop < popup.scrollTop) popup.scrollTop = item.offsetTop;
      if (item.offsetTop + item.offsetHeight > popup.scrollTop + popup.clientHeight)
        popup.scrollTop = item.offsetTop + item.offsetHeight - popup.clientHeight;
    } else search.removeAttribute("aria-activedescendant");
  }
  function filter() {
    const q = search.value.trim().toLowerCase();
    const number = /^(?:sq-)?([0-9]+)$/.exec(q);
    matches = options.filter(a => {
      const id = a.querySelector("strong");
      const match = id ? id.textContent.toLowerCase().startsWith(number ? "sq-" + number[1] : q)
        : frames[a.dataset.screens].querySelector(".sf-pin").textContent.toLowerCase().includes(q);
      a.hidden = !match;
      return match;
    });
    popup.hidden = false;
    popup.lastElementChild.hidden = !!matches.length;
    search.setAttribute("aria-expanded", "true");
    choose((number && matches.find(a => a.hash === "#sq-" + number[1])) || matches[0]);
  }
  function closeSearch() {
    popup.hidden = true;
    search.setAttribute("aria-expanded", "false");
    choose(null);
  }
  search.addEventListener("focus", filter);
  search.addEventListener("click", filter);
  search.addEventListener("input", filter);
  search.addEventListener("blur", closeSearch);
  popup.addEventListener("mousedown", e => e.preventDefault());
  popup.addEventListener("click", e => {
    const a = e.target.closest("a");
    if (!a) return;
    e.preventDefault();
    search.value = "";
    search.blur();
    if (location.hash === a.hash) route();
    else location.hash = a.hash;
  });
  search.addEventListener("keydown", e => {
    if (e.isComposing) return;
    if (e.key === "Escape") {
      e.preventDefault();
      search.value = "";
      closeSearch();
    } else if (e.key === "Enter" && active) {
      e.preventDefault();
      active.click();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (popup.hidden) return filter();
      const i = matches.indexOf(active) + (e.key === "ArrowDown" ? 1 : -1);
      if (matches.length) choose(matches[(i + matches.length) % matches.length]);
    }
  });
  const steps = document.querySelector(".sf-steps");
  const [position, summary, previous, next] = steps.children;
  function fadeHighlight() {
    clearTimeout(timer);
    if (highlighted) timer = setTimeout(() => highlighted.classList.remove("sf-found"), 1600);
  }
  function route() {
    const h = location.hash.slice(1), t = h && document.getElementById(h), page = (t && t.closest(".sf-page")) || pages[0], was = page.hidden;
    pages.forEach(p => { p.hidden = p !== page; });
    tabs.forEach(a => a.getAttribute("href") === "#" + page.id ? a.setAttribute("aria-current", "page") : a.removeAttribute("aria-current"));
    document.documentElement.style.setProperty("--sf-top", bar.offsetHeight + "px");
    if (page === flowsPage && (stale || was)) draw();
    if (page === dev) showParts();
    const [, anchor, index] = /^(#sq-[0-9]+)(?:\/([1-9][0-9]*))?$/.exec(location.hash) || [];
    const result = options.find(a => a.hash === (anchor || location.hash));
    const targets = result ? result.dataset.screens.split(" ") : [];
    const i = Number(index || 1) - 1;
    wrap.parentElement.classList.toggle("sf-review", !!targets[i]);
    steps.hidden = !anchor || !targets[i];
    previous.hidden = next.hidden = targets.length < 2;
    if (!steps.hidden) {
      position.textContent = result.querySelector("strong").textContent + (next.hidden ? "" : " " + (i + 1) + "/" + targets.length);
      summary.textContent = summary.title = (result.querySelector(".sf-decision") || result.querySelector(".sf-question")).textContent;
      const jump = n => { location.hash = anchor + (n ? "/" + (n + 1) : ""); };
      previous.onclick = () => jump((i + targets.length - 1) % targets.length);
      next.onclick = () => jump((i + 1) % targets.length);
    }
    clearTimeout(timer);
    if (highlighted) highlighted.classList.remove("sf-found");
    if (targets[i]) {
      pin(null);
      highlighted = frames[targets[i]];
      fitScreen(highlighted.id);
      highlighted.classList.add("sf-found");
      if (document.readyState === "complete") fadeHighlight();
      if (!steps.hidden && !next.hidden && document.activeElement !== search && !steps.contains(document.activeElement))
        next.focus({preventScroll:true});
      window.scrollTo(0, 0);
    } else if (page === flowsPage && !playing() && highlighted) {
      highlighted = null;
      fitAll();
    }
    if (t && !t.classList.contains("sf-frame")) { if (t === page) window.scrollTo(0, 0); else t.scrollIntoView(); }
  }
  if (dev) {
    const parts = dev.querySelector(".sf-parts"), tree = dev.querySelector(".sf-tree"), props = dev.querySelector(".sf-props");
    const probe = document.createElement("i"), named = {};
    probe.hidden = true;
    document.body.append(probe);
    for (const [n, v] of Object.entries(JSON.parse(document.getElementById("sf-colors").textContent))) {
      probe.style.color = "";
      probe.style.color = v;
      named[getComputedStyle(probe).color] ||= n;
    }
    probe.remove();
    const num = v => { if (typeof v === "string" && /%$/.test(v)) return v; const n = parseFloat(v); return Number.isFinite(n) ? String(Math.round(n * 10) / 10) : String(v); };
    const four = a => { const [t, r, b, l] = a.map(num); return t === r && r === b && b === l ? t : t === b && r === l ? `${t} ${r}` : r === l ? `${t} ${r} ${b}` : `${t} ${r} ${b} ${l}`; };
    const hex = c => {
      const m = /rgba?\(([^)]+)\)/.exec(c);
      if (!m) return c;
      const [r, g, b, a = 1] = m[1].split(/[\s,/]+/).filter(Boolean).map(Number);
      const h = "#" + [r, g, b].map(x => Math.round(x).toString(16).padStart(2, "0")).join("");
      return a < 1 ? `${h} ${Math.round(a * 100)}%` : h;
    };
    const color = c => (named[c] ? named[c] + " · " : "") + hex(c);
    const colors = s => s.replace(/rgba?\([^)]+\)/g, c => named[c] || hex(c));
    const visible = c => !/rgba\([^)]*,\s*0\)$/.test(c) && c !== "transparent";
    const SIDES = ["Top", "Right", "Bottom", "Left"];
    const MAIN = { normal: "Start", "flex-start": "Start", start: "Start", left: "Start", center: "Center", "flex-end": "End", end: "End", right: "End", "space-between": "Space between", "space-around": "Space around", "space-evenly": "Space evenly" };
    const CROSS = { normal: "Stretch", stretch: "Stretch", "flex-start": "Start", start: "Start", center: "Center", "flex-end": "End", end: "End", baseline: "Baseline" };
    const WEIGHT = { 100: "Thin", 200: "Extra light", 300: "Light", 400: "Regular", 500: "Medium", 600: "Semibold", 700: "Bold", 800: "Extra bold", 900: "Black" };
    const isText = e => !(e instanceof SVGElement) && [...e.childNodes].some(n => n.nodeType === 3 && n.textContent.trim());
    const leaf = e => e instanceof SVGElement || isText(e);
    const kids = e => leaf(e) ? [] : [...e.children].filter(k => getComputedStyle(k).display !== "none");
    const compOf = e => { let c = null; for (; e && e !== parts; e = e.parentElement) if (e.dataset && e.dataset.name) c = e; return c; };
    const layerOf = t => { const c = compOf(t); if (!c) return null; let p = t; for (let e = t; e !== c.parentElement; e = e.parentElement) if (leaf(e)) p = e; return p; };
    const kind = e => {
      if (e instanceof SVGElement) return ["Icon", "◇"];
      if (isText(e)) return ["Text", "T"];
      const s = getComputedStyle(e);
      if (/flex/.test(s.display)) return ["Frame with auto layout", s.flexDirection.startsWith("row") ? "⇄" : "⇅"];
      if (/grid/.test(s.display)) return ["Frame with grid", "▦"];
      return e.children.length ? ["Frame", "#"] : ["Rectangle", "▭"];
    };
    const clip = s => s.length > 28 ? s.slice(0, 27) + "…" : s;
    const label = e => e.dataset.name || e.getAttribute("aria-label") || (isText(e) ? clip(e.textContent.trim().replace(/\s+/g, " ")) : kind(e)[0].split(" with")[0]);
    function sizing(e, w) {
      const s = getComputedStyle(e), p = getComputedStyle(e.parentElement), st = e.style;
      const set = (w ? st.width || e.getAttribute("width") : st.height || e.getAttribute("height")) || "";
      const on = k => st[k] && st[k] !== "auto";
      if (/^[\d.]+(px)?$/.test(set)) return "Fixed";
      if (/%$/.test(set)) return "Fill";
      if (s.position === "absolute") return (w ? on("left") && on("right") : on("top") && on("bottom")) ? "Fill" : "Hug";
      if (/flex/.test(p.display)) {
        if (w === p.flexDirection.startsWith("row")) return parseFloat(s.flexGrow) > 0 ? "Fill" : "Hug";
        return /stretch|normal/.test(/auto|normal/.test(s.alignSelf) ? p.alignItems : s.alignSelf) ? "Fill" : "Hug";
      }
      if (/grid/.test(p.display)) return /stretch|normal|legacy/.test(w ? (/auto|normal/.test(s.justifySelf) ? p.justifyItems : s.justifySelf) : (/auto|normal/.test(s.alignSelf) ? p.alignItems : s.alignSelf)) ? "Fill" : "Hug";
      return w && !/inline/.test(s.display) && !(e instanceof SVGElement) ? "Fill" : "Hug";
    }
    function inspect(e, c) {
      const s = getComputedStyle(e), r = e.getBoundingClientRect(), st = e.style, out = [];
      const sec = (title, rows) => { rows = rows.filter(Boolean); if (rows.length) out.push([title, rows]); };
      const pad = SIDES.map(k => s["padding" + k]), lay = /flex|grid/.test(s.display);
      const margin = SIDES.map(k => st["margin" + k] || "0");
      const g = v => v === "normal" ? "0" : num(v);
      sec("Layout", [
        ["Width", `${num(r.width)} · ${sizing(e, true)}`],
        ["Height", `${num(r.height)} · ${sizing(e, false)}`],
        ...[["minWidth", "Min width"], ["maxWidth", "Max width"], ["minHeight", "Min height"], ["maxHeight", "Max height"]]
          .filter(([k]) => st[k] && !/^(0px|none)$/.test(st[k])).map(([k, l]) => [l, num(st[k])]),
        s.position === "absolute" && ["Position", "Absolute: " + ["top", "right", "bottom", "left"].filter(k => st[k] && st[k] !== "auto").map(k => `${k} ${num(st[k])}`).join(", ")],
        !lay && pad.some(v => parseFloat(v)) && ["Padding", four(pad)],
        margin.some(v => parseFloat(v) || v === "auto") && ["Margin", four(margin)],
      ]);
      if (/flex/.test(s.display)) {
        const row = s.flexDirection.startsWith("row"), wrap = s.flexWrap === "wrap";
        sec("Auto layout", [
          ["Direction", (row ? "Horizontal" : "Vertical") + (wrap ? ", wraps" : "")],
          ["Gap", wrap ? `${g(s.columnGap)}, rows ${g(s.rowGap)}` : g(row ? s.columnGap : s.rowGap)],
          ["Padding", four(pad)],
          ["Main axis", MAIN[s.justifyContent] || s.justifyContent],
          ["Cross axis", CROSS[s.alignItems] || s.alignItems],
        ]);
      } else if (/grid/.test(s.display)) {
        sec("Grid", [["Columns", String(s.gridTemplateColumns.split(" ").length)], ["Gap", `${g(s.columnGap)}, rows ${g(s.rowGap)}`], ["Padding", four(pad)]]);
      }
      const bw = SIDES.map(k => parseFloat(s[`border${k}Width`]) || 0), bc = SIDES.map(k => s[`border${k}Color`]);
      const same = bw.every(v => v === bw[0]) && bc.every(v => v === bc[0]);
      const radius = ["TopLeft", "TopRight", "BottomRight", "BottomLeft"].map(k => s[`border${k}Radius`]);
      sec("Style", [
        visible(s.backgroundColor) && ["Fill", color(s.backgroundColor), s.backgroundColor],
        s.backgroundImage !== "none" && ["Fill", colors(s.backgroundImage)],
        bw.some(Boolean) && ["Stroke", same ? `${num(bw[0])} · ${color(bc[0])}` : SIDES.map((k, i) => bw[i] ? `${k.toLowerCase()} ${num(bw[i])} ${color(bc[i])}` : "").filter(Boolean).join(", "), same && bc[0]],
        radius.some(v => parseFloat(v)) && ["Radius", four(radius)],
        s.boxShadow !== "none" && ["Shadow", colors(s.boxShadow)],
        s.outlineStyle !== "none" && parseFloat(s.outlineWidth) && ["Outline", `${num(s.outlineWidth)}, offset ${num(s.outlineOffset)} · ${color(s.outlineColor)}`, s.outlineColor],
        +s.opacity < 1 && ["Opacity", Math.round(s.opacity * 100) + "%"],
        s.overflowX !== "visible" && ["Clip content", "Yes"],
      ]);
      if (isText(e)) {
        const fs = parseFloat(s.fontSize), lh = s.lineHeight === "normal" ? "Auto" : `${num(s.lineHeight)} (${+(parseFloat(s.lineHeight) / fs).toFixed(2)})`;
        sec("Text", [
          ["Font", s.fontFamily.split(",")[0].replace(/["']/g, "").trim()],
          ["Size", `${num(fs)} · ${WEIGHT[s.fontWeight] || s.fontWeight}`],
          ["Line height", lh],
          s.letterSpacing !== "normal" && ["Letter spacing", num(s.letterSpacing)],
          ["Colour", color(s.color), s.color],
          !/^(start|left)$/.test(s.textAlign) && ["Align", s.textAlign],
          s.whiteSpace === "nowrap" && ["Lines", s.textOverflow === "ellipsis" ? "One, with an ellipsis" : "One"],
          /tabular/.test(s.fontVariantNumeric) && ["Digits", "Tabular"],
        ]);
      }
      if (e instanceof SVGElement) {
        sec("Icon", [s.stroke !== "none" && ["Stroke", color(s.stroke), s.stroke], e.getAttribute("stroke-width") && ["Stroke width", e.getAttribute("stroke-width")],
                     visible(s.fill) && s.fill !== "none" && ["Fill", color(s.fill), s.fill]]);
      }
      const css = (e.getAttribute("style") || "").split(";").map(x => x.trim()).filter(Boolean).join(";\n");
      if (css) out.push(["CSS", css]);
      const head = document.createElement("div"), b = document.createElement("b"), sub = document.createElement("span");
      head.className = "sf-head";
      b.textContent = label(e);
      sub.textContent = kind(e)[0] + (e !== c ? ` in ${label(c)}` : "");
      head.append(b, sub);
      props.replaceChildren(head);
      for (const [title, rows] of out) {
        const sc = document.createElement("section"), h = document.createElement("h3");
        h.textContent = title;
        sc.append(h);
        if (typeof rows === "string") {
          const pre = document.createElement("pre");
          pre.textContent = rows;
          sc.append(pre);
        } else {
          const dl = document.createElement("dl");
          for (const [k, v, sw] of rows) {
            const dt = document.createElement("dt"), dd = document.createElement("dd");
            dt.textContent = k;
            if (sw) { const i = document.createElement("i"); i.className = "sf-sw"; i.style.background = sw; dd.append(i); }
            dd.append(v);
            dl.append(dt, dd);
          }
          sc.append(dl);
        }
        props.append(sc);
      }
    }
    const put = (host, cls, x, y, w, h, text) => {
      const d = document.createElement("div");
      d.className = cls;
      Object.assign(d.style, { left: x + "px", top: y + "px", width: Math.max(0, w) + "px", height: Math.max(0, h) + "px" });
      if (text != null) { const t = document.createElement("b"); t.textContent = text; d.append(t); }
      host.append(d);
    };
    const layer = (e, cls) => {
      const host = e.closest(".sf-parts > div"), o = host.getBoundingClientRect(), ov = document.createElement("div");
      ov.className = "sf-ov " + cls;
      host.append(ov);
      return [ov, o];
    };
    let sel = null, comp = null, hov = null, hovEl = null, ov = null;
    function outline(e) {
      if (ov) ov.remove();
      ov = null;
      if (!e) return;
      const [o, h] = layer(e, ""), r = e.getBoundingClientRect(), s = getComputedStyle(e);
      ov = o;
      const x = r.left - h.left, y = r.top - h.top;
      const [bt, br, bb, bl] = SIDES.map(k => parseFloat(s[`border${k}Width`]) || 0), [pt, pr, pb, pl] = SIDES.map(k => parseFloat(s["padding" + k]) || 0);
      const ix = x + bl, iy = y + bt, iw = r.width - bl - br, ih = r.height - bt - bb;
      if (pt) put(o, "sf-ov-pad", ix, iy, iw, pt, num(pt));
      if (pb) put(o, "sf-ov-pad", ix, iy + ih - pb, iw, pb, num(pb));
      if (pl) put(o, "sf-ov-pad", ix, iy + pt, pl, ih - pt - pb, num(pl));
      if (pr) put(o, "sf-ov-pad", ix + iw - pr, iy + pt, pr, ih - pt - pb, num(pr));
      const ks = kids(e).filter(k => !/absolute|fixed/.test(getComputedStyle(k).position)), rs = ks.map(k => k.getBoundingClientRect());
      rs.forEach(k => put(o, "sf-ov-kid", k.left - h.left, k.top - h.top, k.width, k.height));
      if (/flex/.test(s.display)) {
        const row = s.flexDirection.startsWith("row"), gap = parseFloat(row ? s.columnGap : s.rowGap) || 0;
        for (let i = 1; i < rs.length; i++) {
          const a = rs[i - 1], b = rs[i], d = row ? b.left - a.right : b.top - a.bottom;
          if (d < 0.5) continue;
          const auto = /space/.test(s.justifyContent) || ks[i - 1].style[row ? "marginRight" : "marginBottom"] === "auto" || ks[i].style[row ? "marginLeft" : "marginTop"] === "auto";
          const text = auto ? "auto" : num(Math.abs(d - gap) < 0.5 ? gap : d);
          if (row) put(o, "sf-ov-gap", a.right - h.left, iy + pt, d, ih - pt - pb, text);
          else put(o, "sf-ov-gap", ix + pl, a.bottom - h.top, iw - pl - pr, d, text);
        }
      }
      put(o, "sf-ov-sel", x, y, r.width, r.height);
      put(o, "sf-ov-size", x, y + r.height + 4, r.width, 0, `${num(r.width)} × ${num(r.height)}`);
    }
    function hover(e) {
      if (e === hovEl) return;
      hovEl = e;
      if (hov) hov.remove();
      hov = null;
      if (!e || e === sel) return;
      const [o, h] = layer(e, ""), r = e.getBoundingClientRect();
      hov = o;
      put(o, "sf-ov-hover", r.left - h.left, r.top - h.top, r.width, r.height, label(e));
    }
    const nodes = new Map(), hint = document.createElement("p");
    hint.className = "sf-tip";
    hint.textContent = "Click a part to see its layers and their settings.";
    function select(e) {
      sel = e;
      const c = e && compOf(e);
      if (e && c !== comp) {
        comp = c;
        nodes.clear();
        tree.replaceChildren();
        const walk = (n, d) => {
          const b = document.createElement("button"), gl = document.createElement("span");
          b.type = "button";
          b.className = "sf-node";
          b.style.paddingLeft = 12 + d * 14 + "px";
          gl.className = "sf-glyph";
          gl.textContent = kind(n)[1];
          b.append(gl, label(n));
          b.addEventListener("click", () => select(n));
          b.addEventListener("mouseenter", () => hover(n));
          b.addEventListener("mouseleave", () => hover(null));
          nodes.set(n, b);
          tree.append(b);
          kids(n).forEach(k => walk(k, d + 1));
        };
        walk(c, 0);
      }
      nodes.forEach((b, n) => n === e ? b.setAttribute("aria-current", "true") : b.removeAttribute("aria-current"));
      if (e) {
        const L = tree.parentElement, y = nodes.get(e).getBoundingClientRect().top - L.getBoundingClientRect().top;
        if (L.scrollHeight > L.clientHeight && (y < 0 || y > L.clientHeight - 30)) L.scrollTop += y - L.clientHeight / 2;
        inspect(e, c);
      } else props.replaceChildren(hint);
      hovEl = undefined;
      hover(null);
      outline(e);
    }
    props.replaceChildren(hint);
    parts.addEventListener("click", ev => select(layerOf(ev.target)));
    parts.addEventListener("mousemove", ev => hover(layerOf(ev.target)));
    parts.addEventListener("mouseleave", () => hover(null));
    document.addEventListener("keydown", ev => {
      if (dev.hidden || !sel || ev.target.closest("input, textarea, select")) return;
      if (ev.key === "Escape") return select(null);
      if (ev.key !== "Enter" || ev.target.closest("button, a")) return;
      let n = ev.shiftKey ? sel.parentElement : kids(sel)[0];
      while (ev.shiftKey && n && !nodes.has(n)) n = n.parentElement;
      if (n && nodes.has(n)) { ev.preventDefault(); select(n); }
    });
    window.addEventListener("resize", () => { if (!dev.hidden) outline(sel); });
    showParts = () => {
      if (comp) return outline(sel);
      const first = parts.querySelector("[data-name]");
      if (first) select(compOf(first));
    };
  }
  window.addEventListener("resize", () => {
    document.documentElement.style.setProperty("--sf-top", bar.offsetHeight + "px");
    if (flowsPage.hidden || playing()) return;
    if (fitted) fitAll();
    else if (highlighted) fitScreen(highlighted.id);
  });
  window.addEventListener("load", () => { draw(); fadeHighlight(); if (dev && !dev.hidden) showParts(); });
  window.addEventListener("hashchange", route);
  route();
  draw();
})();
"""


def pack(sizes, gap, aspect=1.75):
    best = None
    for limit in sorted({sum(w for w, _ in sizes[i:j]) + gap * (j - i - 1) for i in range(len(sizes)) for j in range(i + 1, len(sizes) + 1)}):
        lines, width = [[]], 0
        for k, (w, _) in enumerate(sizes):
            if lines[-1] and width + gap + w > limit:
                lines.append([])
            width = w if not lines[-1] else width + gap + w
            lines[-1].append(k)
        W = max(sum(sizes[k][0] for k in l) + gap * (len(l) - 1) for l in lines)
        H = sum(max(sizes[k][1] for k in l) for l in lines) + gap * (len(lines) - 1)
        score = abs((W / H) / aspect - 1) if W > H * aspect else abs(aspect / (W / H) - 1)
        if best is None or score < best[0]:
            best = (score, lines)
    return best[1]


class Mock:
    def __init__(self, name, title, colors, font, css, created, size=(390, 844), sheet_width=1200):
        assert "sf-" not in css, "css styles the screens and sheets; the flow map's sf- classes belong to the page"
        self.tokens = {}
        self.name, self.title, self.c, self.font, self.css, self.created = name, title, colors, font, css, created
        self.w, self.h = size
        self.pw = sheet_width
        self.questions = {}
        self.screens = {}
        self.sheets = []
        self.ids = {"Main", "Tokens"}

    def _new_id(self, id):
        assert ID.match(id) and not id.startswith("sf-"), f"bad id {id!r}: letters, digits and '-', not starting with sf-"
        assert id not in self.ids, f"id {id!r} used twice (Main and Tokens name the tap table and the tokens)"
        self.ids.add(id)

    def screen(self, id, title, root, links):
        self._new_id(id)
        for l in links:
            drawn = isinstance(l[1], str) and l[1].startswith("#")
            assert (drawn and (len(l) == 2 or (len(l) == 3 and l[2] == "back"))) or (l[1] is None and len(l) == 3), (id, l)
        self.screens[id] = (title, root, links)

    def question(self, id, text, *, screens, decision=None):
        assert re.fullmatch(r"SQ-[0-9]+", id) and id not in self.questions, f"invalid or duplicate question {id!r}"
        assert isinstance(text, str) and text.strip(), f"{id}: missing question"
        assert decision is None or isinstance(decision, str) and decision.strip(), f"{id}: missing decision"
        assert isinstance(screens, list) and screens and all(isinstance(s, str) for s in screens), f"{id}: list screen ids"
        assert len(set(screens)) == len(screens), f"{id}: repeated screen"
        self.questions[id] = (text, screens.copy(), decision)

    def set_tokens(self, **tokens):
        assert tokens and set(tokens) <= TOKEN_KEYS, f"set_tokens takes {sorted(TOKEN_KEYS)}, not {sorted(set(tokens) - TOKEN_KEYS) or 'nothing'}"
        self.tokens = tokens

    def sheet(self, id, title, root, height):
        self._new_id(id)
        self.sheets.append((id, title, root, height))

    def build(self, flows, gen_file):
        ap = argparse.ArgumentParser(description="Write index.html beside gen.py; optionally the files of a Design artifact.")
        ap.add_argument("--canvas", type=Path, metavar="DIR", help="also write a Design artifact's files: DIR/project/*.dc.html and canvas.json")
        args = ap.parse_args()
        self._check(flows)
        out = Path(gen_file).resolve().parent
        flow = self._flow()
        (out / "index.html").write_text(self._index(flows, flow[0]), encoding="utf-8")
        unlinked = self._check_spec(out.parent / "spec.md")
        if args.canvas:
            self._canvas(flows, flow, args.canvas / "project")
        linked = sum(1 for _, _, ls in self.screens.values() for l in ls if l[1])
        print(f"{len(self.screens)} screens, {len(self.sheets)} part sheets, {'a' if self.tokens else 'no'} tokens page, "
              f"{linked} linked transitions, {self._not_drawn()} not drawn")
        print(f"wrote {out / 'index.html'}" + (f" and {args.canvas / 'project'}" if args.canvas else ""))
        if unlinked is None:
            print("no spec.md next to mock/: Mock links not checked")
        elif unlinked:
            print("spec.md Screens rows without a mock link (fine for system UI):", "; ".join(unlinked))

    def _not_drawn(self):
        return sum(1 for _, _, ls in self.screens.values() for l in ls if not l[1])

    def _check(self, flows):
        for id, (_, screens, _) in self.questions.items():
            missing = set(screens) - self.screens.keys()
            assert not missing, f"{id}: unknown screens {sorted(missing)}"
            assert id.lower() not in self.ids, f"{id}: anchor already in use"
        drawn = {(s, t) for s, (_, root, _) in self.screens.items() for t in HREF.findall(root)}
        listed = {(s, l[1][1:]) for s, (_, _, ls) in self.screens.items() for l in ls if l[1]}
        assert drawn == listed, {"drawn, not in the table": sorted(drawn - listed), "in the table, not drawn": sorted(listed - drawn)}
        missing = sorted({t for _, t in drawn} - set(self.screens))
        assert not missing, f"links to screens that do not exist: {missing}"
        for id, _, root, _ in self.sheets:
            assert 'class="hot"' not in root and not HREF.search(root), f"part sheet {id} has a link; sheets stay inert"
        for title, grid in flows:
            assert isinstance(grid, list) and grid and all(isinstance(r, list) and any(r) for r in grid) and all(
                n is None or isinstance(n, str) for r in grid for n in r), (
                f"flow {title!r}: a grid is a list of rows, each a list of screen ids or None, with a screen in every row")
        placed = [n for _, grid in flows for r in grid for n in r if n]
        twice = sorted({n for n in placed if placed.count(n) > 1})
        assert not twice and set(placed) == set(self.screens), {
            "in two cells": twice, "in no flow": sorted(set(self.screens) - set(placed)), "not a screen": sorted(set(placed) - set(self.screens))}

    def _flow(self):
        c, rows = self.c, []
        for src, (stitle, _, links) in self.screens.items():
            for k, l in enumerate(links):
                tap, dst = l[0], l[1]
                s = f'<a href="#{src}" style="color:{c["fg"]};font-weight:600;text-decoration:none">{stitle}</a>' if k == 0 else ""
                d = (f'<a href="{dst}" style="color:{c["accent"]}">{self.screens[dst[1:]][0]}</a>' if dst
                     else f'<span style="color:{c["muted"]}">{l[2]} (not drawn)</span>')
                rows.append(f'<tr style="border-top:1px solid {c["border"] if k == 0 else "transparent"}"><td style="padding:9px 16px 9px 0;vertical-align:top;white-space:nowrap">{s}</td>'
                            f'<td style="padding:9px 16px 9px 0;color:{c["muted"]}">{tap}</td><td style="padding:9px 0">{d}</td></tr>')
        fh = 300 + 40 * len(rows)
        root = (f'<div style="width:{self.pw}px;height:{fh}px;box-sizing:border-box;background:{c["canvas"]};color:{c["fg"]};font-family:{self.font};padding:48px">'
                f'<h1 style="margin:0;font-size:32px;letter-spacing:-0.02em">Where each tap goes</h1>'
                f'<p style="margin:8px 0 24px;color:{c["muted"]};font-size:15px;max-width:72ch">Every control on every screen, and the screen it opens. '
                f'Names link to the screens; Play on a screen taps through the same paths. Rows marked “by itself” are what the app does without a tap; '
                f'in Play, tapping anywhere on those screens moves on.</p>'
                f'<table style="border-collapse:collapse;font-size:15px;width:100%"><thead><tr style="text-align:left;color:{c["muted"]};font-size:13px">'
                f'<th style="padding:0 16px 8px 0;font-weight:500">Screen</th><th style="padding:0 16px 8px 0;font-weight:500">Tap</th><th style="padding:0 0 8px;font-weight:500">Opens</th></tr></thead>'
                f'<tbody>{"".join(rows)}</tbody></table></div>')
        return root, fh

    def _wires(self):
        out = {}
        for s, (_, _, links) in self.screens.items():
            for l in links:
                if l[1]:
                    kind = "back" if len(l) == 3 else "auto" if "by itself" in l[0] else "tap"
                    out.setdefault(s, []).append({"to": l[1][1:], "label": l[0], "kind": kind})
        return json.dumps(out, ensure_ascii=False).replace("</", "<\\/")

    def _finder(self, flows):
        places = {n: f"{html.escape(title)} › {html.escape(self.screens[n][0])}"
                  for title, grid in flows for row in grid for n in row if n}
        options = []

        def option(anchor, screens, label):
            options.append(f'<a role="option" id="sf-option-{len(options)}" tabindex="-1" href="#{anchor}" data-screens="{" ".join(screens)}">{label}</a>')

        for id, (text, screens, decision) in self.questions.items():
            label = f'<strong>{id}</strong> <span class="sf-question">{html.escape(text)}</span>'
            if decision:
                label += f'<small class="sf-decision">Decided · {html.escape(decision)}</small>'
            more = f" (+{len(screens) - 1})" if len(screens) > 1 else ""
            option(id.lower(), screens, f'{label}<small>{places[screens[0]]}{more}</small>')
        for screen, place in places.items():
            option(f"sf-find/{screen}", [screen], place)
        prompt = "Find a screen"
        count = len(self.questions)
        if count:
            prompt = f"Screen or {next(iter(self.questions))} · {count} {'question' if count == 1 else 'questions'}"
        return (f'<div class="sf-finder"><input type="search" role="combobox" aria-label="{prompt}" placeholder="{prompt}" '
                'aria-controls="sf-results" aria-expanded="false" aria-autocomplete="list" autocomplete="off">'
                '<div class="sf-popup" hidden><div role="listbox" id="sf-results" aria-label="Matches">'
                + "".join(options) + '</div><div role="status" hidden>No matches</div></div></div>'
                '<span class="sf-steps" hidden><span role="status"></span><span class="sf-summary"></span>'
                '<button type="button" aria-label="Previous screen">←</button>'
                '<button type="button" aria-label="Next screen">→</button></span>')

    def _index(self, flows, flow_root):
        c = self.c
        hexc = c["canvas"].lstrip("#")
        dark = len(hexc) == 6 and sum(int(hexc[i:i + 2], 16) for i in (0, 2, 4)) < 3 * 128
        css = (f':root{{color-scheme:{"dark" if dark else "light"};--canvas:{c["canvas"]};--fg:{c["fg"]};--muted:{c["muted"]};--accent:{c["accent"]};--border:{c["border"]};'
               f'--w:{self.w}px;--h:{self.h}px;--pw:{self.pw}px}}\nhtml{{font-family:{self.font}}}\n{self.css}\n{INDEX_CSS}')
        def cell(n):
            if n is None:
                return "<div></div>"
            return (f'<figure class="sf-frame" id="{n}"><figcaption><button class="sf-pin" type="button" data-id="{n}">{self.screens[n][0]}</button>'
                    f'<a class="sf-play" href="#{n}">Play</a><a class="sf-close" href="#sf-flows">Close</a></figcaption>'
                    f'<div class="sf-screen">{self.screens[n][1]}</div></figure>')
        def section(i):
            title, grid = flows[i]
            cols = max(len(r) for r in grid)
            return (f'<div class="sf-row" aria-label="{title}"><div class="sf-grid" style="grid-template-columns:repeat({cols},var(--w))">'
                    + "".join(cell(n) for r in grid for n in r + [None] * (cols - len(r))) + "</div></div>")
        sizes = [(len(max(g, key=len)) * (self.w + 150) - 150 + 90, len(g) * (self.h + 88) - 56 + 86) for _, g in flows]
        strips = "".join('<div class="sf-line">' + "".join(section(i) for i in line) + "</div>" for line in pack(sizes, 160))
        labels = "".join(f'<h2><button class="sf-flowname" type="button" data-flow="{i}" title="{html.escape(t)}">{t}</button></h2>' for i, (t, _) in enumerate(flows))
        nav = [("sf-flows", "Flows")] + [("sf-components", "Components")] * bool(self.sheets) + [("sf-tokens", "Tokens")] * bool(self.tokens)
        tools = (f'<div class="sf-tools">{self._finder(flows)}<label><input type="checkbox" id="sf-show" checked> Arrows</label>'
                 '<label><input type="checkbox" id="sf-back"> Back and close</label>'
                 '<span class="sf-zoombar"><button type="button" id="sf-zout" aria-label="Zoom out" title="Zoom out (Shift+-)">−</button>'
                 '<button type="button" id="sf-z100" title="Zoom to 100% (Shift+0)">100%</button>'
                 '<button type="button" id="sf-zin" aria-label="Zoom in" title="Zoom in (Shift+=)">+</button>'
                 '<button type="button" id="sf-zfit" title="Zoom to fit (Shift+1)">Fit</button></span>'
                 '<span class="sf-key"><svg width="34" height="8" aria-hidden="true"><line x1="0" y1="4" x2="34" y2="4" class="sf-w sf-k-tap"></line></svg>tap'
                 '<svg width="34" height="8" aria-hidden="true"><line x1="0" y1="4" x2="34" y2="4" class="sf-w sf-k-back"></line></svg>back or close'
                 '<svg width="34" height="8" aria-hidden="true"><line x1="0" y1="4" x2="34" y2="4" class="sf-w sf-k-auto"></line></svg>by itself</span>'
                 '<span class="sf-hint">Drag or scroll to move; pinch or ⌘/Ctrl + scroll to zoom. Shift+1 fits everything, Shift+2 the selected screen, Shift+0 is 100%. '
                 'Click a flow\'s name to zoom to it. Each arrow starts at the control you tap; a control that repeats on the screens of a flow shows its arrow on the first of them. Point at a screen to follow its arrows; click it to keep them, and click empty space or press Esc to let go. '
                 'Play opens a screen alone to tap through.</span></div>')
        body = (f'<section class="sf-page" id="sf-flows"><div>{tools}<div class="sf-mapwrap" tabindex="0" aria-label="Flow map"><div class="sf-map no-back">'
                f'<svg class="sf-wires" aria-hidden="true"></svg>{strips}</div><div class="sf-labels">{labels}</div></div></div>'
                f'<div class="sf-sheets"><div id="sf-taps">{flow_root}</div></div></section>')
        if self.sheets:
            body += ('<section class="sf-page" id="sf-components" hidden><div class="sf-dev">'
                     '<aside class="sf-layers" aria-label="Layers"><h2>Layers</h2><div class="sf-tree"></div>'
                     '<p class="sf-tip">Click a layer on a part or in this list. Shift+Enter selects its parent, Enter its first child, Esc clears.</p></aside>'
                     '<div class="sf-sheets sf-parts">' + "".join(f'<div id="{id}">{root}</div>' for id, _, root, _ in self.sheets) + '</div>'
                     '<aside class="sf-inspect" aria-label="Inspect"><h2>Inspect</h2><div class="sf-props"></div></aside></div></section>')
        if self.tokens:
            body += f'<section class="sf-page" id="sf-tokens" hidden><div class="sf-sheets"><div>{self._tokens()[0]}</div></div></section>'
        named = json.dumps({n: v for n, v, _ in self.tokens.get("color", [])}, ensure_ascii=False).replace("</", "<\\/")
        return (f'<!doctype html>\n<html lang="en">\n<head>\n<meta charset="utf-8">\n'
                f'<meta name="viewport" content="width=device-width, initial-scale=1">\n<title>{self.title}</title>\n'
                f'<style>\n{css}\n</style>\n</head>\n<body>\n'
                f'<header class="sf-bar"><h1>{self.title}</h1><nav>'
                + "".join(f'<a href="#{i}">{t}</a>' for i, t in nav if len(nav) > 1)
                + f'</nav></header>\n<main>{body}</main>\n'
                f'<script type="application/json" id="sf-data">{self._wires()}</script>\n'
                f'<script type="application/json" id="sf-colors">{named}</script>\n'
                f'<script>\n{INDEX_JS}</script>\n</body>\n</html>\n')

    def _tokens(self):
        c, t = self.c, self.tokens
        head = lambda s: f'<h2 style="margin:0 0 10px;font-size:17px;font-weight:600">{s}</h2>'
        row = "display:flex;flex-wrap:wrap;gap:4px 12px;align-items:center;font-size:14px"
        blocks = []
        if t.get("color"):
            blocks.append(head("Colour") + "".join(
                f'<div style="{row};min-height:40px"><span style="width:32px;height:32px;border-radius:8px;background:{v};box-shadow:inset 0 0 0 1px {c["border"]};flex:none"></span>'
                f'<span style="width:120px;font-weight:600">{n}</span><span style="width:200px;font-family:{MONO};font-size:13px;color:{c["muted"]}">{v}</span>'
                f'<span style="color:{c["muted"]}">{u}</span></div>' for n, v, u in t["color"]))
        for key, title, w in (("type", "Type", 200), ("spacing", "Spacing", 64), ("radius", "Radius", 64)):
            if t.get(key):
                blocks.append(head(title) + "".join(
                    f'<div style="{row};min-height:28px"><span style="width:{w}px;font-family:{MONO};color:{c["fg"]}">{a}</span>'
                    f'<span style="color:{c["muted"]}">{b}</span></div>' for a, b in t[key]))
        h = 220 + 60 * len(blocks) + 40 * len(t.get("color", [])) + 28 * sum(len(t.get(k, [])) for k in ("type", "spacing", "radius"))
        intro = f'<p style="margin:8px 0 0;color:{c["muted"]};font-size:15px;max-width:72ch">{t["intro"]}</p>' if t.get("intro") else ""
        root = (f'<div style="width:{self.pw}px;height:{h}px;box-sizing:border-box;background:{c["canvas"]};color:{c["fg"]};font-family:{self.font};padding:48px;'
                f'display:flex;flex-direction:column;gap:32px"><div><h1 style="margin:0;font-size:32px;letter-spacing:-0.02em">Tokens</h1>{intro}</div>'
                + "".join(f"<div>{b}</div>" for b in blocks) + "</div>")
        return root, h

    def _check_spec(self, spec):
        if not spec.exists():
            return None
        m = re.search(r"^## Screens[^\n]*\n(.*?)(?=^## |\Z)", spec.read_text(encoding="utf-8"), re.M | re.S)
        assert m, f"{spec}: no '## Screens' section; add one whose Mock column links mock/index.html#<screen id>"
        bad = sorted(set(re.findall(r"index\.html#([A-Za-z0-9-]+)", m[1])) - set(self.screens))
        assert not bad, f"{spec}: the Mock column links screens that do not exist: {bad}"
        rows = [r for r in m[1].splitlines() if r.startswith("|") and not set(r) <= set("|-: ")][1:]
        return [r.split("|")[1].strip() for r in rows if "index.html#" not in r]

    def _page(self, title, root, w, h):
        return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>{title}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
<style>
{self.css}
</style>
</helmet>
{root}
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{{"$preview":{{"width":{w},"height":{h}}}}}'>
class Component extends DCLogic {{
  renderVals() {{
    return {{}};
  }}
}}
</script>
</body>
</html>
"""

    def _canvas(self, flows, flow, out):
        out.mkdir(parents=True, exist_ok=True)
        fl_root, fh = flow
        files = {"Main": (f"{self.name}: where each tap goes", fl_root, self.pw, fh)}
        files.update({i: (f"{self.name}: {t}", r, self.w, self.h) for i, (t, r, _) in self.screens.items()})
        files.update({i: (f"{self.name}: {t}", r, self.pw, h) for i, t, r, h in self.sheets})
        if self.tokens:
            root, h = self._tokens()
            files["Tokens"] = (f"{self.name}: tokens", root, self.pw, h)
        for i, (title, root, w, h) in files.items():
            root = HREF.sub(lambda m: f'href="{m[1]}.dc.html"', root)
            (out / f"{i}.dc.html").write_text(self._page(title, root, w, h), encoding="utf-8")

        boards, order, notes = {}, ["Main.dc.html"], {}
        sizes = [(len(max(g, key=len)) * (self.w + 80) - 80, len(g) * (self.h + 160) - 160) for _, g in flows]
        y = 0
        for line in pack(sizes, 400):
            x = 0
            for i in line:
                title, grid = flows[i]
                notes[f"row{i}"] = {"x": x, "y": y - 260, "text": title, "kind": "title1", "maxW": sizes[i][0], "page": "flows"}
                for k, r in enumerate(grid):
                    for j, n in enumerate(r):
                        if n:
                            boards[f"{n}.dc.html"] = {"x": x + j * (self.w + 80), "y": y + k * (self.h + 160), "w": self.w, "h": self.h,
                                                      "page": "flows", "title": self.screens[n][0], "is_interactive": True}
                            order.append(f"{n}.dc.html")
                x += sizes[i][0] + 400
            y += max(sizes[i][1] for i in line) + 400
        boards["Main.dc.html"] = {"x": 0, "y": y, "w": self.pw, "h": fh, "page": "flows", "title": "Where each tap goes", "is_interactive": True}
        y = 0
        for i in range(0, len(self.sheets), 2):
            pair = self.sheets[i:i + 2]
            for j, (n, t, _, h) in enumerate(pair):
                boards[f"{n}.dc.html"] = {"x": j * (self.pw + 80), "y": y, "w": self.pw, "h": h, "page": "components", "title": t}
                order.append(f"{n}.dc.html")
            y += max(h for _, _, _, h in pair) + 120
        if self.tokens:
            boards["Tokens.dc.html"] = {"x": 0, "y": 0, "w": self.pw, "h": files["Tokens"][3], "page": "tokens", "title": "Tokens"}
            order.append("Tokens.dc.html")
        present = {"flows": True, "components": bool(self.sheets), "tokens": bool(self.tokens)}
        pages = [{"id": p, "name": n} for p, n in PAGES if present[p]]
        idx = {"v": 3, "createdOnFiles": {"v": 1, "at": self.created}, "title": self.title, "launch": {"view": "canvas", "page": "flows"},
               "pages": pages, "boards": boards, "order": order, "notes": notes, "designSystems": []}
        (out / "canvas.json").write_text(json.dumps(idx, ensure_ascii=False), encoding="utf-8")
