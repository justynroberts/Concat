// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Justyn Roberts
//
// node fork/video/record_web_take.mjs <url> <take-folder>   (needs: npm i playwright; npx playwright install chromium)
//
// Clicks through a web app in a headless browser and writes a FinCut take
// (screen.mp4 with no pointer, events.jsonl, meta.json) for take_import.py.
// The session below is the one in the demo video: The Grid.
// Records a web app as a FinCut take: screen.mp4 (no pointer), events.jsonl, meta.json.
import { chromium } from 'playwright';
import fs from 'node:fs'; import path from 'node:path'; import { execFileSync } from 'node:child_process';
const [url, dir] = process.argv.slice(2);
fs.mkdirSync(dir, { recursive: true });
const raw = path.join(dir, 'raw'); fs.mkdirSync(raw, { recursive: true });
const b = await chromium.launch();
const ctx = await b.newContext({ viewport: { width: 1920, height: 1080 }, recordVideo: { dir: raw, size: { width: 1920, height: 1080 } } });
const t0 = Date.now() / 1000;
const p = await ctx.newPage();
await p.goto(url, { waitUntil: 'networkidle' }); await p.waitForTimeout(800);
const start = Date.now() / 1000;
const ev = []; const now = () => Date.now() / 1000;
let cx = 960, cy = 620;
ev.push({ k: 'm', x: cx, y: cy, h: now() });
const wait = ms => p.waitForTimeout(ms);
async function glide(x, y, ms = 700) {
  const n = Math.max(8, Math.round(ms / 16)), x0 = cx, y0 = cy;
  for (let i = 1; i <= n; i++) {
    const s = i / n, e = s < 0.5 ? 2 * s * s : 1 - Math.pow(-2 * s + 2, 2) / 2;
    cx = x0 + (x - x0) * e; cy = y0 + (y - y0) * e;
    await p.mouse.move(cx, cy); ev.push({ k: 'm', x: cx, y: cy, h: now() });
    await wait(ms / n);
  }
}
async function click(x, y, ms) {
  await glide(x, y, ms); await wait(120);
  ev.push({ k: 'down', b: 0, x: cx, y: cy, h: now() }); await p.mouse.down(); await wait(90);
  await p.mouse.up(); ev.push({ k: 'up', b: 0, x: cx, y: cy, h: now() }); ev.push({ k: 'click', b: 0, x: cx, y: cy, h: now() });
  await wait(250);
}
const pad = (row, step) => [357 + (step - 1) * 81.1, 317 + row * 62];  // row 0 = CYMBAL … 7 = KICK
await wait(1000);
// lay a clap on 2 and 4, then a run of toms
for (const s of [5, 13]) await click(...pad(3, s), 650);
await wait(500);
for (const s of [11, 12, 15, 16]) await click(...pad(6, s), 380);
await wait(700);
// play it
await click(147, 17, 1100);
await wait(2200);
// randomise the track while it plays
await click(1518, 49, 1000);
await wait(1600);
// pattern B, then back to A
await click(462, 17, 1000); await wait(900);
await click(438, 17, 500); await wait(1400);
// stop
await click(147, 17, 900); await wait(900);
const end = now();
await p.close(); await ctx.close(); await b.close();
const webm = fs.readdirSync(raw).find(f => f.endsWith('.webm'));
const skip = (start - t0).toFixed(3), dur = (end - start);
execFileSync('ffmpeg', ['-v', 'error', '-y', '-ss', skip, '-i', path.join(raw, webm), '-t', dur.toFixed(3), '-r', '30', '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-crf', '16', path.join(dir, 'screen.mp4')]);
fs.rmSync(raw, { recursive: true });
fs.writeFileSync(path.join(dir, 'events.jsonl'), ev.map(e => JSON.stringify(e)).join('\n') + '\n');
fs.writeFileSync(path.join(dir, 'meta.json'), JSON.stringify({ version: 1, mode: 'display', firstFrameHost: start, startHost: start, endHost: end, duration: dur,
  capture: { width: 1920, height: 1080, fps: 30, cursorBurnedIn: false }, display: { width: 1920, height: 1080, scale: 1, originX: 0, originY: 0, id: 1 }, audio: { system: false } }, null, 2));
console.log('take', dir, dur.toFixed(1) + 's', ev.filter(e => e.k === 'click').length, 'clicks');
