"use strict";
/* 크로스헤어 만들기. 결과는 늘 64×64 그림이고, 게임에는 그 그림이 들어간다. */
const N = 64;
const SHAPE = { dot: true, cross: true, circle: false, length: 8, gap: 4, thickness: 2, radius: 12, dotSize: 2, outline: 1, rotate: 0, color: "#4dff88", outlineColor: "#000000" };
const PRESETS = { "점": { cross: false, circle: false, dot: true, dotSize: 4 }, "십자": { cross: true, circle: false, dot: false }, "원": { cross: false, circle: true, dot: false }, "십자+점": { cross: true, circle: false, dot: true } };
const WEAPONS = {
  "스카웃": { scattergun: "스캐터건", handgun_scout_primary: "숏스탑", soda_popper: "탄산 음료건", pep_brawler_blaster: "베이비 페이스", pistol_scout: "권총", handgun_scout_secondary: "윙어·예쁜 권총", cleaver: "날아다니는 단두대", bat: "방망이" },
  "솔저": { rocketlauncher: "로켓 발사기", rocketlauncher_directhit: "직격포", rocketlauncher_airstrike: "공중 폭격", particle_cannon: "소 도축기 5000", shotgun_soldier: "산탄총", raygun: "정의의 들소", shovel: "야전삽" },
  "파이로": { flamethrower: "화염방사기", rocketlauncher_fireball: "용의 격노", shotgun_pyro: "산탄총", flaregun: "조명탄 발사기", flaregun_revenge: "인간융해기", fireaxe: "소방 도끼" },
  "데모맨": { grenadelauncher: "유탄 발사기", cannon: "통제 불능 대포", pipebomblauncher: "점착 폭탄", bottle: "병", sword: "아이랜더" },
  "헤비": { minigun: "미니건", shotgun_hwg: "산탄총", fists: "주먹" },
  "엔지니어": { shotgun_primary: "산탄총", sentry_revenge: "개척자의 정의", shotgun_building_rescue: "구조대원", drg_pomson: "폼슨 6000", pistol: "권총", wrench: "렌치" },
  "메딕": { syringegun_medic: "주사기 총", crossbow: "십자군의 쇠뇌", medigun: "메디 건", bonesaw: "뼈톱" },
  "스나이퍼": { sniperrifle: "저격소총", sniperrifle_decap: "저격소총 (바자)", sniperrifle_classic: "클래식", compound_bow: "헌츠맨", smg: "기관단총", charged_smg: "청소부의 카빈", club: "쿠크리" },
  "스파이": { revolver: "리볼버", knife: "칼" },
};

const Crosshairs = {
  store: null, saved: "", cur: null, undo: [], tool: "pen", ink: "#4dff88", brush: 1, mx: true, my: true, light: false, found: null,
  px: document.createElement("canvas"),

  async load() {
    if (this.store || !S.settings.tf2_path) return;
    try { this.store = await invoke("crosshairs"); } catch { this.store = { list: [], enabled: false, default: null, weapons: {} }; }
    this.saved = JSON.stringify(this.store);
  },
  url(c) {
    const k = document.createElement("canvas"); k.width = k.height = N;
    k.getContext("2d").putImageData(new ImageData(Uint8ClampedArray.from(atob(c.rgba), (x) => x.charCodeAt(0)), N, N), 0, 0);
    return k.toDataURL();
  },
  current() { const c = this.store?.enabled && this.store.list.find((c) => c.id === this.store.default); return c ? this.url(c) : null; },
  async open() {
    if (!S.settings.tf2_path) return void $("#cross-view").replaceChildren(el("p", { className: "empty", textContent: "설정에서 Team Fortress 2 폴더를 먼저 정해주세요." }));
    await this.load();
    if (!this.cur) this.store.list[0] ? this.pick(this.store.list[0]) : this.create();
    this.render();
  },
  spec() { return JSON.parse(this.cur.spec); },
  pick(c) { this.cur = c; this.undo = []; this.paintFrom(c.rgba); },
  paintFrom(b64) { this.px.width = this.px.height = N; this.px.getContext("2d").putImageData(new ImageData(Uint8ClampedArray.from(atob(b64), (x) => x.charCodeAt(0)), N, N), 0, 0); },
  create(name = "새 크로스헤어") {
    const c = { id: Date.now().toString(36) + Math.random().toString(36).slice(2, 6), name, spec: JSON.stringify({ mode: "shape", ...SHAPE }), rgba: "" };
    this.store.list.push(c); this.cur = c; this.undo = [];
    this.drawShape();
    this.store.default ??= c.id;
  },
  commit() {
    const d = this.px.getContext("2d").getImageData(0, 0, N, N).data;
    let s = ""; for (const v of d) s += String.fromCharCode(v);
    this.cur.rgba = btoa(s);
  },
  mark() { this.undo.push(JSON.stringify([this.cur.spec, this.cur.rgba])); if (this.undo.length > 60) this.undo.shift(); },
  back() { const u = this.undo.pop(); if (u) { [this.cur.spec, this.cur.rgba] = JSON.parse(u); this.paintFrom(this.cur.rgba); this.render(); } },

  drawShape() {
    const s = this.spec(), c = this.px; c.width = c.height = N;
    const g = c.getContext("2d");
    g.translate(N / 2, N / 2); g.rotate((s.rotate * Math.PI) / 180);
    const layer = (color, o) => {
      g.fillStyle = g.strokeStyle = color;
      if (s.circle) { g.lineWidth = s.thickness + o * 2; g.beginPath(); g.arc(0, 0, s.radius, 0, 7); g.stroke(); }
      const t = s.thickness, lo = Math.floor(t / 2);
      if (s.cross) for (let i = 0; i < 4; i++) {
        // 두께가 홀수여도 네 팔이 어긋나지 않게 방향마다 직접 그린다
        const a = s.gap, L = s.length;
        const r = [[a, -lo, L, t], [-a - L, -lo, L, t], [-lo, a, t, L], [-lo, -a - L, t, L]][i];
        g.fillRect(r[0] - o, r[1] - o, r[2] + o * 2, r[3] + o * 2);
      }
      if (s.dot) { const d = s.dotSize, h = Math.floor(d / 2); if (d > 4) { g.beginPath(); g.arc(0, 0, d / 2 + o, 0, 7); g.fill(); } else g.fillRect(-h - o, -h - o, d + o * 2, d + o * 2); }
    };
    if (s.outline) layer(s.outlineColor, s.outline);
    layer(s.color, 0);
    g.setTransform(1, 0, 0, 1, 0, 0);
    this.commit();
  },
  setMode(mode) { this.mark(); this.cur.spec = JSON.stringify({ ...SHAPE, ...this.spec(), mode }); if (mode === "shape") this.drawShape(); this.render(); },

  board() {
    const c = $("#xcanvas"); if (!c) return;
    const k = 8; c.width = c.height = N * k;
    const g = c.getContext("2d"); g.imageSmoothingEnabled = false;
    g.fillStyle = this.light ? "#a9b4bd" : "#23282f"; g.fillRect(0, 0, c.width, c.height);
    g.drawImage(this.px, 0, 0, c.width, c.height);
    if (this.spec().mode === "pixels") {
      g.fillStyle = this.light ? "#0000001c" : "#ffffff12";
      for (let i = 1; i < N; i++) { g.fillRect(i * k, 0, 1, N * k); g.fillRect(0, i * k, N * k, 1); }
      g.fillStyle = "#ff5f8f88"; g.fillRect(N * k / 2, 0, 1, N * k); g.fillRect(0, N * k / 2, N * k, 1);
    }
  },
  stroke(ev) {
    if (this.spec().mode !== "pixels" || ev.button) return;
    ev.preventDefault(); this.mark();
    const c = $("#xcanvas"), g = this.px.getContext("2d");
    const dab = (ev) => {
      const r = c.getBoundingClientRect(), o = Math.floor((this.brush - 1) / 2);
      const x = Math.floor(((ev.clientX - r.left) / r.width) * N) - o, y = Math.floor(((ev.clientY - r.top) / r.height) * N) - o, b = this.brush;
      const xs = this.mx ? [x, N - x - b] : [x], ys = this.my ? [y, N - y - b] : [y];
      g.fillStyle = this.ink;
      for (const X of xs) for (const Y of ys) this.tool === "pen" ? g.fillRect(X, Y, b, b) : g.clearRect(X, Y, b, b);
    };
    let last = ev;
    const move = (ev) => {
      const n = Math.max(1, Math.ceil(Math.hypot(ev.clientX - last.clientX, ev.clientY - last.clientY) / 4));
      for (let i = 1; i <= n; i++) dab({ clientX: last.clientX + ((ev.clientX - last.clientX) * i) / n, clientY: last.clientY + ((ev.clientY - last.clientY) * i) / n });
      last = ev; this.board();
    };
    const up = () => { removeEventListener("pointermove", move); removeEventListener("pointerup", up); this.commit(); this.render(); };
    dab(ev); this.board();
    addEventListener("pointermove", move); addEventListener("pointerup", up);
  },
  /** 그림을 64×64에 맞춰 넣고 그리기로 바꾼다. */
  async bring(url, name) {
    const img = new Image();
    try { img.src = url; await img.decode(); } catch { return void ask({ title: "이미지를 읽지 못했습니다", text: "PNG 파일인지 확인해 주세요.", ok: "확인", cancel: null }); }
    this.create(name);
    const g = this.px.getContext("2d"), k = Math.min(1, N / Math.max(img.width, img.height));
    g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, N, N);
    g.drawImage(img, (N - img.width * k) / 2, (N - img.height * k) / 2, img.width * k, img.height * k);
    this.cur.spec = JSON.stringify({ ...SHAPE, mode: "pixels" });
    this.commit(); this.render();
  },
  redraw(f) {
    this.mark();
    const old = document.createElement("canvas"); old.width = old.height = N; old.getContext("2d").drawImage(this.px, 0, 0);
    const g = this.px.getContext("2d"); g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, N, N);
    f(g, old); g.globalCompositeOperation = "source-over";
    this.commit(); this.render();
  },
  resize(k) { this.redraw((g, old) => g.drawImage(old, (N - N * k) / 2, (N - N * k) / 2, N * k, N * k)); },
  tint() { this.redraw((g, old) => { g.drawImage(old, 0, 0); g.globalCompositeOperation = "source-in"; g.fillStyle = this.ink; g.fillRect(0, 0, N, N); }); },

  render() {
    if (Editor.mode !== "cross" || !this.cur) return;
    const st = this.store, s = this.spec(), dirty = JSON.stringify(st) !== this.saved;
    $("#undo").disabled = !this.undo.length; $("#edit-save").disabled = S.busy || !dirty; $("#edit-save").textContent = dirty ? "저장" : "저장됨";
    const btn = (textContent, onclick, on) => { const b = el("button", { className: "quiet", textContent, onclick }); if (on != null) b.setAttribute("aria-pressed", !!on); return b; };
    const scroll = document.querySelector(".side")?.scrollTop ?? 0, open = document.querySelector("#per-weapon")?.open;

    const mine = el("div", { className: "mine" }, el("b", { textContent: "내 크로스헤어" }),
      ...st.list.map((c) => { const b = el("button", { className: "xh", onclick: () => { this.pick(c); this.render(); } }, el("img", { src: this.url(c), alt: "" }), el("span", {}, c.name, c.id === st.default ? el("small", { textContent: "기본" }) : null)); b.setAttribute("aria-pressed", c === this.cur); return b; }),
      el("button", { className: "quiet wide", textContent: "+ 새로 만들기", onclick: () => { this.create(); this.render(); } }));

    const canvas = el("canvas", { id: "xcanvas", onpointerdown: (e) => this.stroke(e) });
    const board = el("div", { className: "board" },
      el("div", { className: "tools2" }, btn("슬라이더", () => this.setMode("shape"), s.mode === "shape"), btn("직접 그리기", () => this.setMode("pixels"), s.mode === "pixels"), btn("불러오기", () => this.finder()), btn("배경 바꾸기", () => { this.light = !this.light; this.board(); })),
      canvas,
      s.mode === "pixels" ? el("div", { className: "tools2" }, btn("펜", () => { this.tool = "pen"; this.render(); }, this.tool === "pen"), btn("지우개", () => { this.tool = "eraser"; this.render(); }, this.tool === "eraser"),
        btn("좌우 대칭", () => { this.mx = !this.mx; this.render(); }, this.mx), btn("상하 대칭", () => { this.my = !this.my; this.render(); }, this.my)) : null);

    const slider = (label, k, min, max) => { const o = el("output", { textContent: s[k] }), i = el("input", { type: "range", min, max, value: s[k], onpointerdown: () => this.mark(), oninput: (e) => { o.textContent = e.target.value; this.cur.spec = JSON.stringify({ ...this.spec(), [k]: Number(e.target.value) }); this.drawShape(); this.board(); this.touch(); } }); i.setAttribute("aria-label", label); return el("div", { className: "field" }, el("label", {}, label, o), i); };
    const col = (label, value, set) => el("label", {}, el("input", { type: "color", value, onclick: () => this.mark(), oninput: (e) => set(e.target.value) }), label);
    const setS = (k) => (v) => { this.cur.spec = JSON.stringify({ ...this.spec(), [k]: v }); this.drawShape(); this.board(); this.touch(); };
    const form = s.mode === "shape" ? [
      el("div", { className: "tools2", style: "justify-content:flex-start;margin-top:14px" }, ...Object.entries(PRESETS).map(([n, p]) => btn(n, () => { this.mark(); this.cur.spec = JSON.stringify({ ...this.spec(), ...p }); this.drawShape(); this.render(); }, s.cross === p.cross && s.circle === p.circle && s.dot === p.dot))),
      ...(s.cross ? [slider("길이", "length", 1, 28), slider("가운데 간격", "gap", 0, 20)] : []),
      ...(s.circle ? [slider("원 크기", "radius", 2, 28)] : []),
      ...(s.cross || s.circle ? [slider("두께", "thickness", 1, 10)] : []),
      ...(s.dot ? [slider("점 크기", "dotSize", 1, 20)] : []),
      slider("외곽선", "outline", 0, 4), ...(s.cross ? [slider("회전", "rotate", 0, 90)] : []),
      el("div", { className: "field colors" }, col("색", s.color, setS("color")), col("외곽선 색", s.outlineColor, setS("outlineColor"))),
    ] : [
      el("div", { className: "field colors" }, col("펜 색", this.ink, (v) => { this.ink = v; })),
      (() => { const o = el("output", { textContent: this.brush }); return el("div", { className: "field" }, el("label", {}, "펜 굵기", o), el("input", { type: "range", min: 1, max: 8, value: this.brush, oninput: (e) => { this.brush = Number(e.target.value); o.textContent = this.brush; } })); })(),
      el("div", { className: "tools2", style: "justify-content:flex-start;margin-top:14px" }, btn("작게", () => this.resize(0.9)), btn("크게", () => this.resize(1.1)), btn("펜 색으로 물들이기", () => this.tint())),
    ];
    const name = el("input", { type: "text", value: this.cur.name, maxLength: 40, oninput: (e) => { this.cur.name = e.target.value || "이름 없음"; this.touch(); } });
    name.setAttribute("aria-label", "이름");
    const on = el("button", { className: "switch", onclick: () => { st.enabled = !st.enabled; this.render(); } });
    on.setAttribute("role", "switch"); on.setAttribute("aria-checked", st.enabled); on.setAttribute("aria-label", "게임에 적용");
    const options = (value, empty, set) => { const x = el("select", { onchange: (e) => { set(e.target.value || null); this.render(); } }, el("option", { value: "", textContent: empty }), ...st.list.map((c) => el("option", { value: c.id, textContent: c.name }))); x.value = value ?? ""; return x; };
    const main = options(st.default, "바꾸지 않음", (v) => { st.default = v; });
    main.setAttribute("aria-label", "모든 무기 크로스헤어");
    const per = el("details", { id: "per-weapon", open: !!open, className: "field" }, el("summary", { textContent: `무기별로 다르게 (${Object.keys(st.weapons).length})` }),
      ...Object.entries(WEAPONS).flatMap(([cls, ws]) => [el("h3", { textContent: cls }), ...Object.entries(ws).map(([w, label]) => {
        const id = `tf_weapon_${w}`, x = options(st.weapons[id], "모든 무기와 같게", (v) => { if (v) st.weapons[id] = v; else delete st.weapons[id]; });
        x.setAttribute("aria-label", `${cls} ${label}`);
        return el("div", { className: "field", style: "margin-top:8px" }, el("span", { textContent: label }), x);
      })]));
    const side = el("div", { className: "side" }, name, ...form,
      el("button", { className: "quiet wide", textContent: "이 크로스헤어 삭제", onclick: async () => {
        if (!(await ask({ title: `${this.cur.name}을(를) 삭제할까요?`, text: "저장을 누르면 완전히 지워집니다.", ok: "삭제" }))) return;
        const id = this.cur.id; st.list = st.list.filter((c) => c.id !== id);
        for (const k of Object.keys(st.weapons)) if (st.weapons[k] === id) delete st.weapons[k];
        if (st.default === id) st.default = st.list[0]?.id ?? null;
        this.cur = null; this.open();
      } }),
      el("h2", { textContent: "게임에 적용", style: "margin-top:26px" }),
      el("div", { className: "line", style: "margin-top:8px" }, el("b", { textContent: "내 크로스헤어 쓰기" }), on),
      el("div", { className: "field" }, el("span", { textContent: "모든 무기" }), main), per,
      el("p", { className: "dim small", style: "margin-top:14px", textContent: "SANDVICH의 플레이 버튼으로 켜야 색과 크기가 맞습니다. 허드에 들어 있던 크로스헤어는 겹치지 않게 끕니다." }));
    $("#cross-view").replaceChildren(mine, board, side);
    side.scrollTop = scroll;
    this.board();
  },
  /** 슬라이더를 끄는 동안 다시 그리면 손에서 놓치므로 버튼만 갱신한다. */
  touch() { $("#edit-save").disabled = S.busy || JSON.stringify(this.store) === this.saved; $("#edit-save").textContent = "저장"; $("#undo").disabled = !this.undo.length; const i = document.querySelector('.xh[aria-pressed="true"] img'); if (i) i.src = this.url(this.cur); },

  async finder() {
    const d = $("#dialog"), list = d.querySelector(".choices");
    const done = ask({ title: "크로스헤어 불러오기", text: "TF2 폴더에서 찾는 중…", cancel: "닫기" });
    const file = el("input", { type: "file", accept: "image/png", hidden: true, onchange: () => { const f = file.files[0]; if (!f) return; const r = new FileReader(); r.onload = () => { d.close(); this.bring(r.result, f.name.replace(/\.png$/i, "")); }; r.readAsDataURL(f); } });
    list.append(el("button", { textContent: "PNG 파일 선택…", onclick: () => file.click() }), file);
    const found = (await run(() => invoke("crosshairs_find"))) ?? [];
    if (!d.open) return done;
    d.querySelector("p").textContent = found.length ? "tf/cfg 설정과 tf/custom에서 찾은 크로스헤어입니다. 고르면 바로 고칠 수 있습니다." : "tf/cfg와 tf/custom에서 찾은 크로스헤어가 없습니다. PNG 파일은 불러올 수 있습니다.";
    list.append(...found.map((f) => el("button", { className: "xh", onclick: () => { d.close(); this.bring(f.image, f.name); } }, el("img", { src: f.image, alt: "" }), el("span", {}, f.name, el("small", { textContent: f.source })))));
    return done;
  },
  async save() {
    if (S.busy || (!S.settings.folder_permission && !(await askPermission()))) return;
    S.busy = true; this.render();
    const r = await run(() => invoke("crosshairs_save", { store: this.store }));
    S.busy = false;
    if (r) { this.saved = JSON.stringify(this.store); await savedNotice(r); }
    this.render();
  },
};
document.addEventListener("keydown", (e) => {
  if ($("#edit").hidden || Editor.mode !== "cross" || !(e.ctrlKey || e.metaKey) || e.code !== "KeyZ" || e.target.type === "text") return;
  e.preventDefault(); Crosshairs.back();
});
