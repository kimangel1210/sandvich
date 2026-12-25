// ui/logo.svg에서 앱 아이콘을 만든다. 사용: node scripts/make-icon.js
const fs = require("fs"), path = require("path"), { chromium } = require("playwright");
(async () => {
  const root = path.join(__dirname, ".."), svg = fs.readFileSync(path.join(root, "ui/logo.svg"), "utf8");
  const b = await chromium.launch(), p = await b.newPage(), shots = [];
  for (const n of [16, 32, 48, 256]) {
    await p.setViewportSize({ width: n, height: n });
    await p.setContent(`<style>*{margin:0}svg{display:block;width:${n}px;height:${n}px}</style>${svg}`);
    shots.push([n, await p.screenshot({ omitBackground: true })]);
  }
  await b.close();
  const head = Buffer.alloc(6 + 16 * shots.length);
  head.writeUInt16LE(1, 2); head.writeUInt16LE(shots.length, 4);
  let at = head.length;
  shots.forEach(([n, png], i) => {
    const o = 6 + 16 * i;
    head[o] = head[o + 1] = n % 256;
    head.writeUInt16LE(1, o + 4); head.writeUInt16LE(32, o + 6);
    head.writeUInt32LE(png.length, o + 8); head.writeUInt32LE(at, o + 12);
    at += png.length;
  });
  fs.writeFileSync(path.join(root, "app/icons/icon.ico"), Buffer.concat([head, ...shots.map((s) => s[1])]));
  fs.writeFileSync(path.join(root, "app/icons/icon.png"), shots.at(-1)[1]);
})();
