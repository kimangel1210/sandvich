// 편집 탭 확인. 사용: node ui-test/editor.js [스크린샷 폴더] [장면.json]
const path = require("path"), fs = require("fs"), assert = require("assert"), { chromium } = require("playwright");
const root = path.join(__dirname, ".."), out = process.argv[2];
const scene = JSON.parse(fs.readFileSync(process.argv[3] ?? path.join(__dirname, "scene.json")));
function fake(scene) {
  const px = btoa(String.fromCharCode(...Array.from({ length: 64 * 64 * 4 }, (_, i) => ((i >> 2) % 64 > 28 && (i >> 2) % 64 < 35 ? 255 : 0)))), st = (window.fake = { calls: [], store: { list: [], enabled: false, default: null, weapons: {} }, applied: true });
  const cmd = {
    get_state: () => ({ version: "1.0.0", tf2_path: "C:\\TF2", folder_permission: true }), catalog: () => ({ huds: [], stale: false }), custom_list: () => [],
    edit_scene: () => structuredClone(scene), system_fonts: () => [["Arial", 0.87], ["Impact", 0.82]], crosshairs: () => structuredClone(st.store),
    edit_save: ({ tweaks }) => { scene.tweaks = tweaks; return { applied: st.applied, warnings: [] }; },
    crosshairs_save: ({ store }) => { st.store = store; return { applied: st.applied, live: !!st.live, warnings: [] }; }, keys_taken: () => ({ F9: "say hi" }), changelog: () => [],
    crosshairs_find: () => { const c = document.createElement("canvas"); c.width = c.height = 64; c.getContext("2d").putImageData(new ImageData(Uint8ClampedArray.from(atob(px), (x) => x.charCodeAt(0)), 64, 64), 0, 0); return [{ name: "crosshair5", source: "cfg/scout.cfg", image: c.toDataURL() }]; },
  };
  window.__TAURI__ = { core: { invoke: async (c, a) => { st.calls.push([c, a]); return cmd[c]?.(structuredClone(a ?? {})); } }, event: { listen: async () => {} }, window: { getCurrentWindow: () => ({ isMaximized: async () => false }) } };
}
(async () => {
  const b = await chromium.launch(), p = await b.newPage({ viewport: { width: 1240, height: 800 }, deviceScaleFactor: out ? 2 : 1 });
  const errors = []; p.on("pageerror", (e) => errors.push(e.message));
  await p.addInitScript(fake, scene);
  await p.goto("file://" + path.join(root, "ui/index.html"));
  const snap = async (n) => { if (out) { await p.waitForTimeout(250); await p.screenshot({ path: path.join(out, n + ".png") }); } };
  const last = (c) => p.evaluate((c) => fake.calls.filter((x) => x[0] === c).at(-1)?.[1], c);
  await p.getByRole("tab", { name: "편집" }).click();
  const hit = (id) => p.locator(`.hit[data-id=${id}]`);
  await hit("health").waitFor();
  await p.locator("#edit-ratio button", { hasText: "16:9" }).click();
  await snap("edit-list");
  assert.equal(await hit("uber").count(), 0);

  // 끌기: 화면에서 움직인 만큼 480 단위로 저장된다
  const drag = async (loc, dx, dy) => { const r = await loc.boundingBox(); await p.mouse.move(r.x + r.width / 2, r.y + r.height / 2); await p.mouse.down(); await p.mouse.move(r.x + r.width / 2 + dx / 2, r.y + r.height / 2 + dy / 2); await p.mouse.move(r.x + r.width / 2 + dx, r.y + r.height / 2 + dy); await p.mouse.up(); };
  const u = (await p.locator("#stage").boundingBox()).height / 480;
  const r0 = await hit("health").boundingBox();
  await drag(hit("health"), -120, -90);
  const r1 = await hit("health").boundingBox();
  const t1 = await p.evaluate(() => Editor.tweaks.health);
  assert(Math.abs(t1.dx * u - (r1.x - r0.x)) < 2 && Math.abs(t1.dx * u + 120) < 9, JSON.stringify(t1));
  // 모서리: 중심은 그대로, 크기만 바뀐다
  await drag(hit("health").locator(".se"), 40, 25);
  const r2 = await hit("health").boundingBox();
  assert(r2.width > r1.width * 1.2 && Math.abs(r2.x + r2.width / 2 - r1.x - r1.width / 2) < 3);
  // 방향키, 실행 취소
  await p.keyboard.press("ArrowRight"); await p.keyboard.press("Shift+ArrowDown");
  assert.deepEqual(await p.evaluate(() => [Editor.tweaks.health.dx, Editor.tweaks.health.dy]), [t1.dx + 1, t1.dy + 10]);
  await p.keyboard.press("Control+z"); await p.keyboard.press("Control+z");
  assert.deepEqual(await p.evaluate(() => [Editor.tweaks.health.dx, Editor.tweaks.health.dy]), [t1.dx, t1.dy]);
  // 색, 글꼴, 숨기기
  await p.locator(".colors input").first().evaluate((e) => { e.value = "#4dff88"; e.dispatchEvent(new Event("input")); });
  await p.getByLabel("글꼴", { exact: true }).selectOption("bundled|Black Ops One");
  await snap("edit-health");
  await p.getByRole("button", { name: "← 전체 목록" }).click();
  await p.getByRole("button", { name: /^피해량/ }).click();
  await p.getByRole("switch", { name: "숨기기" }).click();
  await p.locator("#edit-save").click();
  await p.waitForFunction(() => document.querySelector("#edit-save").textContent === "저장됨");
  const sent = (await last("edit_save")).tweaks;
  assert.deepEqual(Object.keys(sent).sort(), ["damage", "health"]);
  assert.deepEqual([sent.health.colors.normal, sent.health.font, sent.damage.hidden], [[77, 255, 136, scene.elements[0].colors.normal[3]], { source: "bundled", family: "Black Ops One" }, true]);
  await p.locator("#edit-class button", { hasText: "메딕" }).click();
  await p.locator("#edit-state button", { hasText: "위험" }).click();
  if (!scene.elements.find((e) => e.id === "uber").locked) await hit("uber").waitFor();
  await snap("edit-medic");

  // 크로스헤어: 슬라이더 → 그리기 → 불러오기 → 무기별 → 저장
  await p.locator("#edit-mode button", { hasText: "크로스헤어" }).click();
  await p.locator("#xcanvas").waitFor();
  await p.getByRole("button", { name: "십자", exact: true }).click();
  await p.getByRole("slider", { name: "길이" }).fill("14");
  await snap("cross-shape");
  await p.getByRole("button", { name: "직접 그리기" }).click();
  const alpha = () => p.evaluate(() => { const d = Crosshairs.px.getContext("2d").getImageData(0, 0, 64, 64).data; let n = 0; for (let i = 3; i < d.length; i += 4) n += d[i] > 0; return n; });
  const n0 = await alpha(), box = await p.locator("#xcanvas").boundingBox();
  await p.mouse.click(box.x + box.width * 0.2, box.y + box.height * 0.2);
  assert.equal(await alpha(), n0 + 4); // 상하좌우 대칭으로 네 점
  await p.keyboard.press("Control+z"); assert.equal(await alpha(), n0);
  // 확대해도 누른 칸에 찍힌다. 확대는 보기만 바꾼다.
  await p.getByRole("button", { name: "좌우 대칭" }).click(); await p.getByRole("button", { name: "상하 대칭" }).click();
  await p.mouse.move(box.x + box.width * 0.25, box.y + box.height * 0.25);
  for (let i = 0; i < 6; i++) await p.mouse.wheel(0, -100);
  await p.waitForFunction(() => Crosshairs.zoom > 3.5);
  const cell = await p.evaluate(() => [Math.floor(Crosshairs.vx + (0.5 * 64) / Crosshairs.zoom), Math.floor(Crosshairs.vy + (0.5 * 64) / Crosshairs.zoom)]);
  const b2 = await p.locator("#xcanvas").boundingBox();
  await p.mouse.click(b2.x + b2.width / 2 + 1, b2.y + b2.height / 2 + 1);
  assert.equal(await alpha(), n0 + 1);
  assert.equal(await p.evaluate(([x, y]) => Crosshairs.px.getContext("2d").getImageData(x, y, 1, 1).data[3], cell), 255);
  await snap("cross-zoom");
  await p.mouse.move(b2.x + 50, b2.y + 50); await p.mouse.down({ button: "right" }); await p.mouse.move(b2.x + 90, b2.y + 80); await p.mouse.up({ button: "right" });
  assert.equal(await alpha(), n0 + 1); // 오른쪽 버튼은 그리지 않고 옮긴다
  // 캔버스를 키워도 그림은 그대로 남고, 되돌릴 수 있다
  const count = () => p.evaluate(() => { const n = Crosshairs.n, d = Crosshairs.px.getContext("2d").getImageData(0, 0, n, n).data; let c = 0; for (let i = 3; i < d.length; i += 4) c += d[i] > 0; return [n, c]; });
  await p.getByRole("button", { name: "128", exact: true }).click(); assert.deepEqual(await count(), [128, n0 + 1]);
  await p.keyboard.press("Control+z"); assert.deepEqual(await count(), [64, n0 + 1]);
  // 프리셋: 가운데에 놓이고, 물들여도 외곽선은 남는다
  await p.getByRole("button", { name: "프리셋" }).click(); await snap("cross-presets");
  await p.getByRole("button", { name: "하트", exact: true }).click();
  const heartId = await p.evaluate(() => Crosshairs.cur.id);
  await p.getByRole("button", { name: "프리셋" }).click(); await p.getByRole("button", { name: "무지 큰 고양이" }).click();
  await p.waitForFunction(() => Crosshairs.cur.name === "무지 큰 고양이" && Crosshairs.n === 256);
  // 조준할 입 구멍은 뚫려 있고, 가운데 점만 보인다
  const px = (x, y) => p.evaluate(([x, y]) => Crosshairs.px.getContext("2d").getImageData(x, y, 1, 1).data[3], [x, y]);
  assert.deepEqual([await px(128, 128) > 200, await px(128, 116), await px(112, 128), await px(60, 200) > 200], [true, 0, 0, true]);
  await snap("cross-cat");
  await p.getByRole("button", { name: "삭제", exact: true }).click(); await p.locator("dialog").getByRole("button", { name: "삭제" }).click();
  await p.waitForFunction(() => !Crosshairs.store.list.some((c) => c.name === "무지 큰 고양이") && Crosshairs.cur);
  await p.evaluate((id) => { Crosshairs.pick(Crosshairs.store.list.find((c) => c.id === id)); Crosshairs.render(); }, heartId);
  const heart = await p.evaluate(() => { const d = Crosshairs.px.getContext("2d").getImageData(0, 0, 64, 64).data; let l = 64, r = 0, t = 64, b = 0; for (let y = 0; y < 64; y++) for (let x = 0; x < 64; x++) if (d[(y * 64 + x) * 4 + 3]) { l = Math.min(l, x); r = Math.max(r, x); t = Math.min(t, y); b = Math.max(b, y); } return [l + r, t + b]; });
  assert.deepEqual(heart, [63, 63]);
  await p.getByRole("button", { name: "펜 색으로 물들이기" }).click();
  assert(await p.evaluate(() => { const d = Crosshairs.px.getContext("2d").getImageData(0, 0, 64, 64).data; let black = 0; for (let i = 0; i < d.length; i += 4) black += d[i + 3] && !d[i] && !d[i + 1] && !d[i + 2]; return black > 20; }));
  await snap("cross-heart");
  // 작게·크게를 반복해도 흐려지지 않고, 제자리로 오면 처음과 똑같다
  const art = () => p.evaluate(() => Crosshairs.cur.rgba), first = await art();
  const press = async (n, k) => { for (let i = 0; i < k; i++) await p.getByRole("button", { name: n, exact: true }).click(); };
  await press("작게", 6); await press("크게", 14); await press("작게", 3);
  assert.notEqual(await art(), first);
  assert(await p.evaluate(() => { const d = Crosshairs.px.getContext("2d").getImageData(0, 0, 64, 64).data; for (let i = 3; i < d.length; i += 4) if (d[i] && d[i] < 255) return false; return true; }));
  await press("작게", 5); assert.equal(await art(), first);
  await p.getByRole("button", { name: "삭제", exact: true }).click(); await p.locator("dialog").getByRole("button", { name: "삭제" }).click();
  await p.locator(".xh").first().click();
  await p.getByRole("button", { name: "불러오기", exact: true }).click();
  await p.locator("dialog .xh").click();
  await p.waitForFunction(() => Crosshairs.store.list.length === 2);
  await p.locator(".xh").nth(1).waitFor();
  // 버튼 하나로 정하고 저장까지 된다
  await p.locator(".xh").first().click(); await snap("cross-simple");
  await p.getByRole("button", { name: "이 크로스헤어 쓰기" }).click();
  await p.getByText("✓ 게임에서 쓰는 중").waitFor();
  assert.deepEqual(await p.evaluate(() => [fake.store.enabled, fake.store.default === fake.store.list[0].id]), [true, true]);
  await p.locator(".xh").nth(1).click();
  assert.equal(await p.getByRole("button", { name: "이 크로스헤어 쓰기" }).count(), 1);
  await p.locator("#per-weapon summary").click();
  await p.getByLabel("스파이 칼").selectOption({ index: 2 });
  await snap("cross-pixels");
  await p.evaluate(() => { fake.applied = false; });
  await p.locator("#edit-save").click();
  await p.waitForFunction(() => document.querySelector("#status").textContent.includes("다음 플레이 때"));
  const store = (await last("crosshairs_save")).store;
  assert.deepEqual([store.enabled, store.default, Object.keys(store.weapons)], [true, store.list[0].id, ["tf_weapon_knife"]]);
  assert(store.list.every((c) => atob(c.rgba).length === 16384));
  // 게임 중: 저장하면 누를 키를 알려주고, 이미 쓰는 키는 경고한다
  await p.locator("#live-keys summary").click();
  await p.getByText('"say hi"').waitFor();
  await p.getByLabel("다음 것으로 넘기는 키").selectOption("F11");
  assert.equal(await p.getByText('"say hi"').count(), 0);
  await p.evaluate(() => { fake.live = true; });
  await p.locator("#edit-save").click();
  await p.waitForFunction(() => document.querySelector("#status").textContent.includes("F8 키를 누르면"));
  const sent2 = await last("crosshairs_save");
  assert.deepEqual([sent2.store.keys, sent2.focus === sent2.store.list[1].id], [{ apply: "F8", next: "F11" }, true]);
  await p.locator(".side").evaluate((e) => { document.querySelector("#per-weapon").open = false; e.scrollTop = 9999; }); await snap("cross-keys");
  await p.locator("#edit-mode button", { hasText: "배치" }).click();
  assert.equal(await p.locator("#stage > img").count(), 1); // 배치 화면 가운데에 크로스헤어가 보인다
  await p.setViewportSize({ width: 940, height: 600 }); await snap("edit-small");
  assert.deepEqual(errors, []);
  await b.close(); console.log("편집 화면 테스트 통과");
})().catch((e) => { console.error(e); process.exit(1); });
