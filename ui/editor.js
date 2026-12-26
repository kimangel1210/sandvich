"use strict";
/* 배치 편집. 좌표는 게임과 같이 화면 높이를 480으로 본다.
   크기와 위치 계산은 core/src/edit.rs의 plan()과 같아야 한다. */
const NAMES = { health: "체력", ammo: "탄약", uber: "우버 게이지", damage: "피해량", killfeed: "킬 로그" };
const STATES = { normal: "평소", bonus: "오버힐", low: "위험" };
const W0 = 480 * 16 / 9;
const hex = (c) => "#" + c.slice(0, 3).map((v) => v.toString(16).padStart(2, "0")).join("");
const unhex = (h, a = 255) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)).concat(a);
const css = (c) => `rgba(${c[0]},${c[1]},${c[2]},${c[3] / 255})`;
const seg = (id, get, set) => {
  const box = $(id);
  const draw = () => { for (const b of box.children) b.setAttribute("aria-pressed", b.dataset.v === String(get())); };
  box.onclick = (e) => { const v = e.target.dataset?.v; if (v) { set(v); draw(); } };
  draw();
  return draw;
};

const Editor = {
  scene: null, tweaks: {}, saved: "{}", undo: [], sel: null, mode: "layout", cls: "soldier", state: "normal", system: null, faces: new Set(),
  ratio: [1.7778, 1.6, 1.3333].reduce((a, b) => (Math.abs(b - screen.width / screen.height) < Math.abs(a - screen.width / screen.height) ? b : a)),

  async open() {
    if (this.mode === "cross") return void Crosshairs.open();
    if (!S.settings.tf2_path) return this.message("설정에서 Team Fortress 2 폴더를 먼저 정해주세요.");
    if (!this.scene) this.message("허드를 읽는 중…");
    let scene;
    try { scene = await invoke("edit_scene"); } catch (e) {
      this.scene = null;
      if (e.code !== "no_hud") return this.message(e.message);
      return this.message("지금은 TF2 기본 허드를 쓰고 있습니다. 기본 허드를 바탕으로 고치거나, 허드 탭에서 다른 허드를 적용하세요.",
        el("button", { className: "primary wide", textContent: "기본 허드 편집하기", onclick: () => this.startDefault() }));
    }
    // 저장하지 않은 수정은 같은 허드일 때만 이어 간다.
    if (this.scene?.key !== scene.key || !this.dirty()) {
      this.tweaks = scene.tweaks; this.saved = JSON.stringify(scene.tweaks); this.undo = []; this.sel = null;
    }
    this.scene = scene;
    await this.loadFonts();
    await Crosshairs.load();
    this.render();
    this.system ??= invoke("system_fonts").then((f) => { this.system = f; this.renderProps(); }).catch(() => []);
  },
  async startDefault() {
    if (S.busy || (!S.settings.folder_permission && !(await askPermission()))) return;
    await run(() => invoke("edit_default"));
    await loadItems(); render();
    this.open();
  },
  message(text, button) {
    $("#stage").removeAttribute("style");
    $("#stage").replaceChildren();
    $("#props").replaceChildren(...[el("p", { className: "empty", textContent: text }), button].filter(Boolean));
    $("#undo").disabled = $("#edit-save").disabled = true;
  },
  async loadFonts() {
    const ids = [...Object.values(this.scene.fonts), ...this.scene.choices].map((f) => f.file).filter((f) => f && !this.faces.has(this.scene.key + f));
    await Promise.all([...new Set(ids)].map(async (id) => {
      try {
        const bytes = Uint8Array.from(atob(this.scene.files[id].split(",")[1]), (c) => c.charCodeAt(0));
        document.fonts.add(await new FontFace(this.face(id), bytes).load());
        this.faces.add(this.scene.key + id);
      } catch { /* 못 읽는 글꼴은 기본 글꼴로 보인다 */ }
    }));
  },
  face(id) { return "hud-" + [...(this.scene.key + id)].map((c) => c.codePointAt(0).toString(36)).join(""); },
  dirty() { return JSON.stringify(this.clean()) !== this.saved; },
  clean() {
    const out = {};
    for (const [k, t] of Object.entries(this.tweaks))
      if (t.dx || t.dy || (t.scale && t.scale !== 1) || t.hidden || t.font || Object.keys(t.colors ?? {}).length)
        out[k] = { dx: t.dx ?? 0, dy: t.dy ?? 0, scale: t.scale && t.scale !== 1 ? t.scale : null, hidden: !!t.hidden, font: t.font ?? null, colors: t.colors ?? {} };
    return out;
  },
  t(id) { return (this.tweaks[id] ??= { dx: 0, dy: 0, scale: null, hidden: false, font: null, colors: {} }); },
  /** 바꾸기 직전 상태를 남긴다. */
  mark() {
    const now = JSON.stringify(this.tweaks);
    if (this.undo.at(-1) !== now) this.undo.push(now);
    if (this.undo.length > 100) this.undo.shift();
  },
  back() {
    const now = JSON.stringify(this.tweaks);
    let prev;
    do prev = this.undo.pop(); while (prev === now);
    if (prev) { this.tweaks = JSON.parse(prev); this.render(); }
  },
  /** 메딕은 메디 건을 든 상태로 본다. 그때는 탄약 대신 우버가 보인다. */
  shown(e) { return !e.locked && e.id !== (this.cls === "medic" ? "ammo" : "uber"); },

  value(token) {
    if (/^#tf_ubercharge(?!minhud)/i.test(token)) return "우버차지: 75%";
    const medic = this.cls === "medic", low = this.state === "low";
    const v = { "%health%": medic ? [150, 225, 30] : [200, 300, 45], "%ammo%": medic ? [40, 40, 3] : [4, 4, 1], "%ammoinreserve%": medic ? [150, 150, 6] : [20, 20, 2],
      "%charge%": ["75%", "75%", "75%"], "#tf_uberchargeminhud": ["75%", "75%", "75%"], "%metal%": ["-90", "-90", "-90"] }[token.toLowerCase()];
    return v ? String(v[low ? 2 : this.state === "bonus" ? 1 : 0]) : token;
  },
  color(e, p, t) {
    if (!p.main) return p.color;
    const st = this.state !== "normal" && (t.colors?.[this.state] ?? e.colors[this.state]);
    return st || t.colors?.normal || p.color;
  },
  place(e, p, t, W) {
    const s = p.fixed ? 1 : t.scale || 1, k = t.scale || 1, [cx, cy] = e.pivot;
    const at0 = p.x[0] * W0 + p.x[1];
    const x0 = p.fixed ? at0 + (t.dx || 0) : cx + s * (at0 - cx) + (t.dx || 0);
    return { x: x0 + p.x[0] * (W - W0), y: cy + k * (p.y - cy) + (t.dy || 0), w: (p.w[0] * W + p.w[1]) * s, h: p.h * k, k };
  },

  render() {
    if (!this.scene) return;
    this.renderStage(); this.renderProps();
    $("#undo").disabled = !this.undo.length;
    $("#edit-save").disabled = S.busy || !this.dirty();
    $("#edit-save").textContent = this.dirty() ? "저장" : "저장됨";
  },
  renderStage() {
    const stage = $("#stage"), wrap = $("#stage-wrap");
    const H = Math.min(wrap.clientHeight - 28, (wrap.clientWidth - 28) / this.ratio), u = H / 480, W = 480 * this.ratio;
    this.u = u; this.W = W;
    stage.style.width = `${H * this.ratio}px`; stage.style.height = `${H}px`;
    stage.replaceChildren();
    this.boxes = {};
    for (const e of this.scene.elements) {
      if (!this.shown(e)) continue;
      const t = this.tweaks[e.id] ?? {}, hits = [];
      for (const p of e.parts) {
        const r = this.place(e, p, t, W), d = el("div", { className: `part ${t.hidden ? "off" : ""}` });
        Object.assign(d.style, { left: `${r.x * u}px`, top: `${r.y * u}px`, width: `${r.w * u}px`, height: `${r.h * u}px` });
        const c = css(this.color(e, p, t));
        if (p.kind === "text" || p.kind === "kill") {
          const f = this.scene.fonts[p.font], pick = t.font && this.choice(t.font);
          const em = pick?.em ?? f?.em ?? 0.85, tall = (f?.tall ?? 12) * r.k;
          const file = pick ? pick.file : f?.file;
          d.style.fontFamily = `${file ? `"${this.face(file)}",` : ""}"${pick?.family ?? f?.family ?? "Arial"}",Archivo,sans-serif`;
          d.style.fontSize = `${tall * em * u}px`; d.style.lineHeight = `${tall * u}px`; d.style.fontWeight = file ? 400 : f?.weight ?? 400;
          d.style.justifyContent = p.align.includes("east") ? "flex-end" : p.align.includes("west") ? "flex-start" : "center";
          d.style.alignItems = p.align.startsWith("north") ? "flex-start" : p.align.startsWith("south") ? "flex-end" : "center";
          if (p.kind === "kill") {
            const row = el("div", { className: "part kill" }, ...[["나", "#9fcdf0"], ["▸", "#fff"], ["상대", "#f0605a"]].map(([x, col]) => { const s = el("span", { textContent: x }); s.style.color = col; return s; }));
            Object.assign(row.style, { position: "static", background: c, height: "100%", alignItems: "center" });
            d.append(row); hits.push(row);
          } else {
            const span = el("span", { textContent: this.value(p.text) });
            d.style.color = c; d.append(span);
            if (p.main) hits.push(span);
          }
        } else if (p.kind === "image") d.append(el("img", { src: this.scene.files[p.image], alt: "", draggable: false }));
        else if (p.kind === "cross") { d.style.background = this.state === "low" ? "#f04b4b" : "#e6e1d6"; d.style.clipPath = "polygon(33% 0,67% 0,67% 33%,100% 33%,100% 67%,67% 67%,67% 100%,33% 100%,33% 67%,0 67%,0 33%,33% 33%)"; }
        else { d.style.background = c; if (/meter|bar/i.test(p.name)) d.style.width = `${r.w * u * 0.75}px`; }
        stage.append(d);
      }
      const o = stage.getBoundingClientRect(), rs = hits.map((h) => h.getBoundingClientRect());
      if (!rs.length) continue;
      const b = { l: Math.min(...rs.map((r) => r.left)) - o.left, t: Math.min(...rs.map((r) => r.top)) - o.top, r: Math.max(...rs.map((r) => r.right)) - o.left, b: Math.max(...rs.map((r) => r.bottom)) - o.top };
      this.boxes[e.id] = b;
    }
    const x = Crosshairs.current();
    if (x) {
      const n = x.side / Math.max(600, Math.min(screen.width, screen.height) * devicePixelRatio) * 480 * u, img = el("img", { src: x.url, alt: "", className: "part" });
      Object.assign(img.style, { width: `${n}px`, height: `${n}px`, left: `calc(50% - ${n / 2}px)`, top: `calc(50% - ${n / 2}px)` });
      stage.append(img);
    }
    for (const [id, b] of Object.entries(this.boxes)) {
      const h = el("div", { className: `hit ${this.sel === id ? "sel" : ""}` }, el("span", { className: "name", textContent: NAMES[id] }), ...["nw", "ne", "sw", "se"].map((g) => { const x = el("i", { className: `grip ${g}` }); x.dataset.grip = g; return x; }));
      h.dataset.id = id;
      Object.assign(h.style, { left: `${b.l - 3}px`, top: `${b.t - 1}px`, width: `${b.r - b.l + 6}px`, height: `${b.b - b.t + 2}px` });
      stage.append(h);
    }
  },
  choice(ref) { return this.choices().find((c) => c.family === ref.family && c.source === ref.source) ?? { family: ref.family, em: 0.85 }; },
  choices() { return [...this.scene.choices, ...(Array.isArray(this.system) ? this.system.map(([family, em]) => ({ family, em, source: "system", file: null })) : [])]; },

  renderProps() {
    if (!this.scene || this.mode !== "layout") return;
    const box = $("#props"), id = this.sel, e = this.scene.elements.find((e) => e.id === id);
    if (!e) {
      return box.replaceChildren(el("h2", { textContent: this.scene.hud }), el("p", { className: "dim small", textContent: "화면에서 고칠 것을 누르고 끌어서 옮기세요. 모서리를 당기면 크기가 바뀝니다." }),
        ...this.scene.elements.map((e) => el("button", { className: "pick", disabled: !!e.locked, title: e.locked ?? "", onclick: () => this.select(e.id) },
          NAMES[e.id], el("small", { textContent: e.locked ? "🔒 잠김" : this.clean()[e.id]?.hidden ? "숨김" : this.clean()[e.id] ? "수정함" : "" }))),
        el("button", { className: "pick", onclick: () => this.setMode("cross") }, "크로스헤어", el("small", { textContent: "만들기" })),
        el("button", { className: "quiet wide", disabled: !Object.keys(this.clean()).length, textContent: "전부 처음으로 되돌리기", onclick: () => { this.mark(); this.tweaks = {}; this.render(); } }));
    }
    const t = this.tweaks[id] ?? {}, live = (f) => { this.t(id); f(this.tweaks[id]); this.renderStage(); $("#edit-save").disabled = !this.dirty(); $("#edit-save").textContent = this.dirty() ? "저장" : "저장됨"; $("#undo").disabled = !this.undo.length; };
    const pct = Math.round((t.scale || 1) * 100), out = el("output", { textContent: `${pct}%` });
    const range = el("input", { type: "range", min: 30, max: 300, value: pct, onpointerdown: () => this.mark(), onkeydown: () => this.mark(), oninput: (ev) => { out.textContent = `${ev.target.value}%`; live((t) => { t.scale = ev.target.value / 100; }); } });
    range.setAttribute("aria-label", "크기");
    const num = (k, label) => { const i = el("input", { type: "number", value: Math.round(t[k] || 0), onfocus: () => this.mark(), oninput: (ev) => live((t) => { t[k] = Math.max(-2000, Math.min(2000, Number(ev.target.value) || 0)); }) }); i.setAttribute("aria-label", label); return i; };
    const hide = el("button", { className: "switch", onclick: () => { this.mark(); this.t(id).hidden = !t.hidden; this.render(); } });
    hide.setAttribute("role", "switch"); hide.setAttribute("aria-checked", !!t.hidden); hide.setAttribute("aria-label", "숨기기");
    const states = Object.keys(STATES).filter((s) => e.colors[s]);
    const groups = { hud: "이 허드의 글꼴", game: "TF2 글꼴", bundled: "무료 글꼴", system: "내 PC 글꼴" };
    const sel = el("select", { onchange: (ev) => { this.mark(); const [source, family] = ev.target.value.split("|"); this.t(id).font = family ? { source, family } : null; this.render(); } },
      el("option", { value: "", textContent: "원래 글꼴" }),
      ...Object.entries(groups).map(([g, label]) => { const o = el("optgroup", { label }); o.append(...this.choices().filter((c) => c.source === g).map((c) => el("option", { value: `${g}|${c.family}`, textContent: c.family }))); return o; }).filter((o) => o.children.length));
    sel.setAttribute("aria-label", "글꼴");
    sel.value = t.font ? `${t.font.source}|${t.font.family}` : "";
    box.replaceChildren(...[
      el("button", { className: "quiet", textContent: "← 전체 목록", onclick: () => this.select(null) }),
      el("h2", { textContent: NAMES[id], style: "margin-top:14px" }),
      el("div", { className: "field" }, el("label", {}, "크기", out), range),
      el("div", { className: "field" }, el("span", { textContent: "옮긴 거리 (가로, 세로)" }), el("div", { className: "nums" }, num("dx", "가로"), num("dy", "세로"))),
      states.length ? el("div", { className: "field" }, el("span", { textContent: "색" }), el("div", { className: "colors" }, ...states.map((s) => el("label", {},
        el("input", { type: "color", value: hex(t.colors?.[s] ?? e.colors[s]), onclick: () => { this.mark(); this.state = s === "normal" ? "normal" : s; this.drawState(); this.renderStage(); }, oninput: (ev) => live((t) => { (t.colors ??= {})[s] = unhex(ev.target.value, e.colors[s][3]); }) }),
        id === "ammo" && s === "low" ? "부족" : STATES[s])))) : null,
      el("div", { className: "field" }, el("span", { textContent: "글꼴" }), sel),
      el("div", { className: "line" }, el("b", { textContent: "숨기기" }), hide),
      el("button", { className: "quiet wide", disabled: !this.clean()[id], textContent: "이 요소만 처음으로", onclick: () => { this.mark(); delete this.tweaks[id]; this.render(); } }),
    ].filter(Boolean));
  },
  select(id) {
    this.sel = id;
    if (id === "uber" || id === "ammo") { this.cls = id === "uber" ? "medic" : "soldier"; this.drawClass(); }
    this.render();
  },
  setMode(m) {
    this.mode = m;
    $("#layout-view").hidden = m !== "layout"; $("#cross-view").hidden = m !== "cross";
    for (const x of document.querySelectorAll(".layout-only")) x.hidden = m !== "layout";
    this.drawMode?.();
    this.open();
  },

  drag(ev) {
    const stage = $("#stage"), hit = ev.target.closest?.(".hit");
    if (ev.button || !this.scene) return;
    if (!hit) return void this.select(null);
    const id = hit.dataset.id, grip = ev.target.dataset.grip;
    if (this.sel !== id) this.select(id);
    ev.preventDefault();
    stage.focus();
    const t = this.t(id), from = { x: ev.clientX, y: ev.clientY, dx: t.dx || 0, dy: t.dy || 0, s: t.scale || 1 }, b0 = { ...this.boxes[id] }, u = this.u;
    const o = stage.getBoundingClientRect(), e = this.scene.elements.find((e) => e.id === id);
    let moved = false;
    const move = (ev) => {
      const mx = ev.clientX - from.x, my = ev.clientY - from.y;
      if (!moved && Math.hypot(mx, my) < 3) return;
      if (!moved) { this.mark(); moved = true; }
      let guides = [];
      if (grip) {
        const a = e.parts[0].x[0], px = (e.pivot[0] + from.dx + a * (this.W - W0)) * u + o.left, py = (e.pivot[1] + from.dy) * u + o.top;
        const k = Math.hypot(ev.clientX - px, ev.clientY - py) / Math.max(8, Math.hypot(from.x - px, from.y - py));
        t.scale = Math.round(Math.max(0.3, Math.min(3, from.s * k)) * 100) / 100;
      } else {
        const snap = (lo, hi, d, lines) => {
          let best = [7, d, null];
          for (const l of lines) for (const p of [lo, (lo + hi) / 2, hi]) { const g = l - (p + d); if (Math.abs(g) < Math.abs(best[0])) best = [g, d + g, l]; }
          return best;
        };
        const others = Object.entries(this.boxes).filter(([k]) => k !== id).map(([, b]) => b);
        const sx = snap(b0.l, b0.r, mx, [o.width / 2, ...others.flatMap((b) => [b.l, (b.l + b.r) / 2, b.r])]);
        const sy = snap(b0.t, b0.b, my, [o.height / 2, ...others.flatMap((b) => [b.t, (b.t + b.b) / 2, b.b])]);
        t.dx = Math.round(from.dx + sx[1] / u); t.dy = Math.round(from.dy + sy[1] / u);
        guides = [sx[2] != null && { left: `${sx[2]}px`, top: 0, width: "1px", height: "100%" }, sy[2] != null && { top: `${sy[2]}px`, left: 0, height: "1px", width: "100%" }].filter(Boolean);
      }
      this.renderStage();
      for (const g of guides) { const d = el("div", { className: "guide" }); Object.assign(d.style, g); stage.append(d); }
    };
    const up = () => { removeEventListener("pointermove", move); removeEventListener("pointerup", up); this.render(); };
    addEventListener("pointermove", move); addEventListener("pointerup", up);
  },
  keys(e) {
    if ($("#edit").hidden || this.mode !== "layout" || !this.scene || $("#dialog").open || /INPUT|SELECT/.test(e.target.tagName)) return;
    if ((e.ctrlKey || e.metaKey) && e.code === "KeyZ") { e.preventDefault(); return void this.back(); }
    if (e.key === "Escape") return void this.select(null);
    const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (!d || !this.sel) return;
    e.preventDefault();
    if (!e.repeat) this.mark();
    const t = this.t(this.sel), n = e.shiftKey ? 10 : 1;
    t.dx = (t.dx || 0) + d[0] * n; t.dy = (t.dy || 0) + d[1] * n;
    this.render();
  },
  async save() {
    if (S.busy || (!S.settings.folder_permission && !(await askPermission()))) return;
    const tweaks = this.clean();
    S.busy = true; this.render();
    const r = await run(() => invoke("edit_save", { key: this.scene.key, tweaks }));
    S.busy = false;
    if (r) { this.saved = JSON.stringify(tweaks); await savedNotice(r); }
    this.render();
  },
};

async function savedNotice(r, live) {
  S.flash = live ? live : r.applied ? "저장하고 적용했습니다" : "저장했습니다. 다음 플레이 때 적용됩니다";
  renderFooter();
  if (r.warnings.length) await ask({ title: "저장은 했지만 확인이 필요합니다", text: r.warnings.join("\n"), ok: "확인", cancel: null });
}

Editor.drawMode = seg("#edit-mode", () => Editor.mode, (v) => Editor.setMode(v));
Editor.drawClass = seg("#edit-class", () => Editor.cls, (v) => { Editor.cls = v; if (Editor.sel === (v === "medic" ? "ammo" : "uber")) Editor.sel = null; Editor.render(); });
Editor.drawState = seg("#edit-state", () => Editor.state, (v) => { Editor.state = v; Editor.render(); });
seg("#edit-ratio", () => Editor.ratio, (v) => { Editor.ratio = Number(v); Editor.render(); });
$("#stage").tabIndex = -1;
$("#stage").addEventListener("pointerdown", (e) => Editor.drag(e));
$("#undo").onclick = () => (Editor.mode === "layout" ? Editor.back() : Crosshairs.back());
$("#edit-save").onclick = () => (Editor.mode === "layout" ? Editor.save() : Crosshairs.save());
document.addEventListener("keydown", (e) => Editor.keys(e));
new ResizeObserver(() => { if (Editor.mode === "layout") Editor.render(); }).observe($("#stage-wrap"));
