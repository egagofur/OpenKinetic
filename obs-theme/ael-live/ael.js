// Draws one AEL Live layer from the geometry in layouts.js (written by scripts/obs_ael_live.py, the same numbers
// the OBS scene items use) and the stream details in config.js. A page says what it is with
// <body data-layout="pip" data-layer="under|over">.
(function () {
  const C = window.AEL_CONFIG || {};
  const L = (window.AEL_LAYOUTS || {})[document.body.dataset.layout];
  const layer = document.body.dataset.layer;
  if (!L) return;

  const el = (tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };
  const place = (e, r) => {
    Object.assign(e.style, { left: r.x + "px", top: r.y + "px", width: r.w + "px", height: r.h + "px" });
    return e;
  };
  const two = (n) => String(n).padStart(2, "0");

  const stage = el("div", "stage");
  Object.assign(stage.style, { width: L.width + "px", height: L.height + "px" });
  document.body.appendChild(stage);

  if (layer === "under") {
    stage.appendChild(el("div", "ground"));
    for (const s of L.slots) {
      // A 4 px ink frame and the orange block, both behind the source.
      stage.appendChild(place(el("div", "slot-block"), s));
      stage.appendChild(place(el("div", "slot-frame"), { x: s.x - 4, y: s.y - 4, w: s.w + 8, h: s.h + 8 }));
    }
    return;
  }

  // Over layer: top bar.
  const bar = el("div", "topbar");
  if (L.vertical) Object.assign(bar.style, { left: "48px", right: "48px", top: "64px" });
  const left = el("div", "left");
  const live = el("span", "chip");
  live.append(el("span", "dot"), el("span", "", "Live"));
  const where = el("span", "chip");
  where.append(el("span", "dim", L.number + " /"), el("span", "", L.title));
  left.append(live, where);
  const right = el("div", "right");
  const clock = el("span", "chip");
  const tick = () => {
    const d = new Date();
    clock.textContent = two(d.getHours()) + ":" + two(d.getMinutes());
  };
  tick();
  setInterval(tick, 5000);
  const handle = el("span", "chip paper", C.handle || "");
  if (L.vertical) right.append(clock);
  else right.append(handle, clock);
  bar.append(left);
  if (!L.vertical) {
    const topic = el("span", "chip paper topic", C.topic || "");
    topic.style.flex = "0 1 auto";
    bar.append(topic);
  }
  bar.append(right);
  stage.appendChild(bar);

  // Labels on framed sources.
  for (const s of L.slots) {
    if (!s.label) continue;
    const tag = el("span", "chip slot-label");
    tag.append(el("span", "dim", s.label[0] + " /"), el("span", "", s.label[1]));
    tag.style.left = s.x - 4 + "px";
    tag.style.top = s.y - 4 + "px";
    stage.appendChild(tag);
  }

  // Orange corner ticks on a full-frame camera.
  if (L.corners) {
    const inset = L.vertical ? 40 : 32;
    const top = L.vertical ? 180 : 116;
    for (const [cls, pos] of [
      ["tl", { left: inset, top }],
      ["tr", { right: inset, top }],
      ["bl", { left: inset, bottom: inset }],
      ["br", { right: inset, bottom: inset }],
    ]) {
      const c = el("div", "corner " + cls);
      for (const k in pos) c.style[k] = pos[k] + "px";
      stage.appendChild(c);
    }
  }

  // The run panel: topic and gates as a receipt.
  if (L.panel) {
    const p = place(el("div", "run"), L.panel);
    const head = el("div", "run-head");
    head.append(el("span", "", "RUN · LIVE"), el("span", "", C.site || ""));
    p.append(head, el("div", "run-topic", C.topic || ""));
    const list = el("ul", "gates");
    (C.gates || []).forEach((g, i) => {
      const now = typeof C.now === "number" ? C.now : -1;
      const li = el("li", i < now ? "done" : i === now ? "now" : "");
      li.append(el("span", "n", two(i + 1)), el("span", "", g), el("span", "mark", i < now ? "✓ PASS" : i === now ? "● NOW" : "PENDING"));
      list.appendChild(li);
    });
    p.appendChild(list);
    stage.appendChild(p);
  }
})();
