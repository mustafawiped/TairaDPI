// Records docs/media/demo.webp (and demo.mp4): the built interface, driven by a simulated service.
// No driver, service or network is involved. Usage: npm run build && node scripts/record-demo.mjs
import { spawn } from 'node:child_process';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const dist = join(root, 'dist');
const out = join(root, 'docs', 'media');
const EDGE =
  process.env.DEMO_BROWSER ?? 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
const APP = { width: 360, height: 600 };
const PAGE = { width: 840, height: 600 };
const SCALE = 1.5;
const FPS = 12;
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Runs in the page before the interface: the application's commands, answered from memory. */
function simulate() {
  const manual = {
    splitAt: 'record2',
    order: 'normal',
    fakeMode: 'off',
    fakeTtl: 3,
    tcpReassembly: false,
  };
  const state = {
    settings: { autoConnect: false, method: 'auto', manual, dns: 'cloudflare' },
    started: 0,
    tuned: false,
    packets: 0,
  };
  const STEP = 1050;
  const snapshot = () => {
    const age = state.started ? performance.now() - state.started : 0;
    const step = Math.min(3, Math.floor(age / STEP));
    if (state.started && age >= STEP * 4.2) state.tuned = true;
    if (state.tuned && state.started) state.packets += 3;
    const running = state.started > 0;
    return {
      phase: running ? 'running' : 'stopped',
      uptimeSeconds: Math.floor(age / 1000),
      captured: state.packets,
      split: state.packets,
      firstSegment: Math.floor(state.packets / 3),
      reassembled: 0,
      fakeSent: 0,
      errors: 0,
      pendingFlows: 0,
      bufferedBytes: 0,
      settings: state.settings,
      profile: state.tuned ? { ...manual, order: 'reverse' } : manual,
      dns: { state: running ? 'protected' : 'off', answered: 0, fallback: 0, passed: 0 },
      tuning: {
        state: state.tuned ? 'ready' : running ? 'running' : 'needed',
        step: running && !state.tuned ? step : 0,
        steps: 7,
        result: state.tuned ? 'selected' : null,
      },
      driverReady: true,
      message: null,
    };
  };
  const commands = {
    get_language: () => 'en',
    set_language: () => null,
    get_launch_at_login: () => true,
    get_snapshot: snapshot,
    start_engine: () => {
      state.started = performance.now();
      return snapshot();
    },
  };
  globalThis.isTauri = true;
  globalThis.__TAURI_INTERNALS__ = {
    invoke: async (command) => {
      if (!commands[command]) throw `No simulated ${command}.`;
      return commands[command]();
    },
  };
  addEventListener('DOMContentLoaded', () => {
    const pointer = document.createElement('div');
    pointer.id = 'demo-pointer';
    pointer.innerHTML =
      '<svg width="20" height="26" viewBox="0 0 20 26"><path d="M2 2v18l4.6-4.2 3 7 3.3-1.4-3-6.9H16z" fill="#fff" stroke="#000" stroke-width="1.4"/></svg>';
    Object.assign(pointer.style, {
      position: 'fixed',
      zIndex: 99999,
      left: '300px',
      top: '520px',
      pointerEvents: 'none',
      transition: 'left .7s cubic-bezier(.4,0,.2,1), top .7s cubic-bezier(.4,0,.2,1)',
    });
    document.body.append(pointer);
  });
}

/** Runs in the second page: draws one composed frame and returns it as WebP. */
async function studio(page, app, scale) {
  const font = new FontFace('Demo', 'url(/fonts/InterVariable.woff2)', { weight: '100 900' });
  document.fonts.add(await font.load());
  const canvas = Object.assign(document.createElement('canvas'), {
    width: page.width * scale,
    height: page.height * scale,
  });
  const context = canvas.getContext('2d');
  const left = page.width - app.width;
  const load = async (data) =>
    createImageBitmap(await (await fetch(`data:image/jpeg;base64,${data}`)).blob());
  const paint = (image, caption) => {
    context.setTransform(scale, 0, 0, scale, 0, 0);
    context.fillStyle = '#000';
    context.fillRect(0, 0, page.width, page.height);
    context.fillStyle = '#17181b';
    context.fillRect(left - 1, 0, 1, page.height);
    context.drawImage(image, left, 0, app.width, app.height);
    context.fillStyle = '#f4f5f7';
    context.font = '600 34px Demo';
    context.letterSpacing = '-0.6px';
    caption.title.forEach((line, index) => context.fillText(line, 48, 278 + index * 42));
    context.fillStyle = '#9a9ea8';
    context.font = '400 17px Demo';
    context.letterSpacing = '0px';
    const below = 278 + caption.title.length * 42 + 2;
    caption.text.forEach((line, index) => context.fillText(line, 48, below + index * 26));
  };
  const encode = async (x, width) => {
    const part = new OffscreenCanvas(width, canvas.height);
    part.getContext('2d').drawImage(canvas, -x, 0);
    const bytes = new Uint8Array(
      await (await part.convertToBlob({ type: 'image/webp', quality: 0.7 })).arrayBuffer(),
    );
    let text = '';
    for (let at = 0; at < bytes.length; at += 32768)
      text += String.fromCharCode(...bytes.subarray(at, at + 32768));
    return btoa(text);
  };
  globalThis.studio = {
    async frame(data, caption, whole) {
      paint(await load(data), caption);
      const x = whole ? 0 : left * scale;
      return { x, width: canvas.width - x, data: await encode(x, canvas.width - x) };
    },
    async video(frames, captions) {
      const type = 'video/mp4;codecs=avc1.640028';
      if (!MediaRecorder.isTypeSupported(type)) return null;
      const images = await Promise.all(frames.map((frame) => load(frame.data)));
      paint(images[0], captions[frames[0].caption]);
      const recorder = new MediaRecorder(canvas.captureStream(30), {
        mimeType: type,
        videoBitsPerSecond: 5_000_000,
      });
      const parts = [];
      recorder.ondataavailable = (event) => parts.push(event.data);
      const stopped = new Promise((resolve) => (recorder.onstop = resolve));
      recorder.start();
      const start = performance.now();
      for (let index = 0; index < frames.length; index++) {
        paint(images[index], captions[frames[index].caption]);
        const until = start + frames[index].at + frames[index].duration;
        await new Promise((resolve) => setTimeout(resolve, Math.max(0, until - performance.now())));
      }
      recorder.stop();
      await stopped;
      const reader = new FileReader();
      const read = new Promise((resolve) => (reader.onload = resolve));
      reader.readAsDataURL(new Blob(parts));
      await read;
      return reader.result.split(',')[1];
    },
  };
}

function chunk(name, body) {
  const head = Buffer.alloc(8);
  head.write(name, 0, 'latin1');
  head.writeUInt32LE(body.length, 4);
  return Buffer.concat([head, body, Buffer.alloc(body.length & 1)]);
}
const u24 = (value) => Buffer.from([value & 255, (value >> 8) & 255, (value >> 16) & 255]);

/** Joins still WebP pictures into one animation (RIFF: VP8X, ANIM, one ANMF for each). */
function animate(frames, width, height) {
  const parts = [
    chunk('VP8X', Buffer.concat([Buffer.from([2, 0, 0, 0]), u24(width - 1), u24(height - 1)])),
    // Black, repeating forever.
    chunk('ANIM', Buffer.from([0, 0, 0, 255, 0, 0])),
  ];
  for (const frame of frames) {
    const still = Buffer.from(frame.data, 'base64');
    // Without transparency a still is one VP8 chunk, sometimes behind a VP8X header.
    let at = 12;
    while (still.toString('latin1', at, at + 4) !== 'VP8 ')
      at += 8 + still.readUInt32LE(at + 4) + (still.readUInt32LE(at + 4) & 1);
    const picture = still.subarray(at, at + 8 + still.readUInt32LE(at + 4));
    parts.push(
      chunk(
        'ANMF',
        Buffer.concat([
          u24(frame.x / 2),
          u24(0),
          u24(frame.width - 1),
          u24(height - 1),
          u24(frame.duration),
          Buffer.from([2]), // Replace what is below, keep the picture afterwards.
          picture,
          Buffer.alloc(picture.length & 1),
        ]),
      ),
    );
  }
  const body = Buffer.concat([Buffer.from('WEBP', 'latin1'), ...parts]);
  return chunk('RIFF', body);
}

const types = {
  '.html': 'text/html',
  '.js': 'text/javascript',
  '.css': 'text/css',
  '.svg': 'image/svg+xml',
  '.woff2': 'font/woff2',
};
const server = createServer(async (request, response) => {
  const path = normalize(new URL(request.url, 'http://x').pathname).replace(/^[\\/]+/, '');
  if (path === 'studio')
    return response.setHeader('Content-Type', 'text/html').end('<!doctype html>');
  try {
    const file = join(dist, path || 'index.html');
    if (!file.startsWith(dist)) throw new Error('outside');
    const body = await readFile(file);
    response
      .setHeader('Content-Type', types[extname(file)] ?? 'application/octet-stream')
      .end(body);
  } catch {
    response.writeHead(404).end();
  }
});
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
const origin = `http://127.0.0.1:${server.address().port}`;

const profile = await mkdtemp(join(tmpdir(), 'tairadpi-demo-'));
const browser = spawn(
  EDGE,
  [
    '--headless=new',
    '--remote-debugging-port=0',
    `--user-data-dir=${profile}`,
    '--no-first-run',
    '--hide-scrollbars',
    'about:blank',
  ],
  { stdio: 'ignore' },
);
const exited = new Promise((resolve) => browser.once('exit', resolve));

let socket;
let serial = 0;
const waiting = new Map();
const send = (method, params = {}, sessionId) =>
  new Promise((resolve, reject) => {
    const id = ++serial;
    waiting.set(id, { resolve, reject });
    socket.send(JSON.stringify({ id, method, params, sessionId }));
  });

try {
  let port;
  for (let tries = 0; !port && tries < 100; tries++) {
    await sleep(100);
    port = await readFile(join(profile, 'DevToolsActivePort'), 'utf8').catch(() => null);
  }
  const [number, path] = port.trim().split(/\s+/);
  socket = new WebSocket(`ws://127.0.0.1:${number}${path}`);
  await new Promise((resolve, reject) => {
    socket.onopen = resolve;
    socket.onerror = reject;
  });
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    if (message.id) {
      const { resolve, reject } = waiting.get(message.id);
      waiting.delete(message.id);
      if (message.error) reject(new Error(message.error.message));
      else resolve(message.result);
    }
  };

  const open = async () => {
    const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
    const tab = {
      send: (method, params) => send(method, params, sessionId),
      async run(expression) {
        const { result, exceptionDetails } = await tab.send('Runtime.evaluate', {
          expression,
          awaitPromise: true,
          returnByValue: true,
        });
        if (exceptionDetails) throw new Error(exceptionDetails.exception?.description);
        return result.value;
      },
    };
    await tab.send('Page.enable');
    return tab;
  };

  const app = await open();
  await app.send('Emulation.setDeviceMetricsOverride', {
    ...APP,
    deviceScaleFactor: SCALE,
    mobile: false,
  });
  await app.send('Emulation.setFocusEmulationEnabled', { enabled: true });
  await app.send('Page.addScriptToEvaluateOnNewDocument', { source: `(${simulate})()` });
  await app.send('Page.navigate', { url: `${origin}/` });
  await sleep(2500);

  const captions = [
    { title: ['One click.'], text: ['Nothing to look up,', 'nothing to configure.'] },
    {
      title: ['It measures', 'your network'],
      text: ['and tries up to seven methods,', 'from the lightest to the heaviest.'],
    },
    { title: ['The first one', 'that works stays.'], text: ['Next time it starts right away.'] },
    {
      title: ['On.'],
      text: [
        'TLS handshakes are split,',
        'DNS goes out encrypted.',
        'No account, no telemetry, no ads.',
      ],
    },
    { title: ['English', 'and Türkçe.'], text: ['Switch at any time in Settings.'] },
  ];
  let caption = 0;
  const frames = [];
  // One picture after another. A screencast would show the window, which cannot be this narrow.
  let recording = true;
  // While it takes a picture the browser scales the pointer's coordinates, so a click waits for it.
  let turn = Promise.resolve();
  const alone = (work) => {
    const done = turn.then(work);
    turn = done.catch(() => {});
    return done;
  };
  const record = async () => {
    while (recording) {
      const at = performance.now();
      const now = caption;
      const { data } = await alone(() =>
        app.send('Page.captureScreenshot', {
          format: 'jpeg',
          quality: 95,
          optimizeForSpeed: true,
        }),
      );
      const last = frames.at(-1);
      if (last?.data !== data || last.caption !== now) frames.push({ at, data, caption: now });
      await sleep(Math.max(0, at + 1000 / FPS - performance.now()));
    }
  };

  const click = async (name, pause = 850) => {
    // The middle of the control with this accessible name, once it has stopped moving.
    const point = await app.run(`(async () => {
      const name = ${JSON.stringify(name)};
      const named = (e) => (e.getAttribute('aria-label') ?? e.textContent).trim() === name;
      const all = [...document.querySelectorAll('button, [role=radio], label')].filter(named);
      const target = all.find((e) => !e.closest('[inert]'));
      if (!target) throw new Error('No control: ' + name);
      target.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
      let box;
      for (let still = 0, tries = 0; still < 4 && tries < 40; tries++) {
        await new Promise((resolve) => setTimeout(resolve, 60));
        const next = target.getBoundingClientRect();
        still = box && Math.abs(next.x - box.x) + Math.abs(next.y - box.y) < 0.5 ? still + 1 : 0;
        box = next;
      }
      const x = box.x + box.width / 2, y = box.y + box.height / 2;
      Object.assign(document.getElementById('demo-pointer').style, { left: x + 'px', top: y + 'px' });
      return { x, y };
    })()`);
    await sleep(pause);
    await alone(async () => {
      for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased'])
        await app.send('Input.dispatchMouseEvent', {
          type,
          ...point,
          button: type === 'mouseMoved' ? 'none' : 'left',
          clickCount: type === 'mouseMoved' ? 0 : 1,
        });
    });
  };
  const seen = async (text) => {
    for (let tries = 0; tries < 80; tries++) {
      if (await app.run(`document.body.innerText.includes(${JSON.stringify(text)})`)) return;
      await sleep(100);
    }
    throw new Error(`Never shown: ${text}`);
  };

  const recorded = record();
  // When a step fails, its error is the one to show, not the browser closing under this.
  recorded.catch(() => {});
  await sleep(900);
  await click('DPI bypass');
  await sleep(500);
  caption = 1;
  await seen('Tuning complete');
  caption = 2;
  await sleep(2600);
  await click('OK');
  caption = 3;
  await sleep(3600);
  await click('Settings');
  await sleep(700);
  caption = 4;
  await click('Türkçe');
  await seen('Ayarlar');
  await sleep(1700);
  await click('English', 700);
  await seen('Language');
  await sleep(700);
  await click('Back', 700);
  caption = 3;
  await sleep(2200);
  recording = false;
  await recorded;

  const end = frames.at(-1).at + 700;
  const zero = frames[0].at;
  frames.forEach((frame, index) => {
    frame.duration = Math.max(1, Math.round((frames[index + 1]?.at ?? end) - frame.at));
  });
  frames.forEach((frame) => (frame.at -= zero));

  const desk = await open();
  await desk.send('Page.navigate', { url: `${origin}/studio` });
  await sleep(300);
  await desk.run(`(${studio})(${JSON.stringify(PAGE)}, ${JSON.stringify(APP)}, ${SCALE})`);
  const pictures = [];
  for (const [index, frame] of frames.entries()) {
    const whole = index === 0 || frames[index - 1].caption !== frame.caption;
    const words = JSON.stringify(captions[frame.caption]);
    const picture = await desk.run(
      `studio.frame(${JSON.stringify(frame.data)}, ${words}, ${whole})`,
    );
    pictures.push({ ...picture, duration: frame.duration });
  }
  await mkdir(out, { recursive: true });
  const animation = animate(pictures, PAGE.width * SCALE, PAGE.height * SCALE);
  await writeFile(join(out, 'demo.webp'), animation);
  const video = await desk.run(
    `studio.video(${JSON.stringify(frames)}, ${JSON.stringify(captions)})`,
  );
  if (video) await writeFile(join(out, 'demo.mp4'), Buffer.from(video, 'base64'));
  const seconds = ((end - zero) / 1000).toFixed(1);
  console.log(
    `${frames.length} frames, ${seconds} s, webp ${(animation.length / 1e6).toFixed(1)} MB, mp4 ${
      video ? `${((video.length * 0.75) / 1e6).toFixed(1)} MB` : 'not supported by this browser'
    }`,
  );
} finally {
  if (socket?.readyState === WebSocket.OPEN) void send('Browser.close').catch(() => {});
  else browser.kill();
  await Promise.race([exited, sleep(5000)]);
  server.close();
  socket?.close();
  await rm(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
}
