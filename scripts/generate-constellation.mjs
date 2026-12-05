// Build-time artwork only. No canvas, random generation or frame loop at runtime.
import { mkdirSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
const output = fileURLToPath(new URL('../public/constellation/', import.meta.url));
mkdirSync(output, { recursive: true });
let seed = 170926;
function random() {
  seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
  return seed / 4294967296;
}
const layers = [[], [], []];
const colors = ['#8052ff', '#a789ff', '#ffb829', '#42b09b', '#d07ded', '#768bff'];
for (let i = 0; i < 1680; i++) {
  const a = random() * Math.PI * 2;
  const b = Math.acos(2 * random() - 1);
  const shell = 0.76 + random() * 0.24;
  const ripple = 1 + 0.085 * Math.sin(5 * a + 4 * b) + 0.055 * Math.cos(8 * b);
  let x = Math.sin(b) * Math.cos(a) * shell * ripple;
  let y = Math.cos(b) * shell * ripple;
  const z = Math.sin(b) * Math.sin(a) * shell;
  // Two slightly asymmetric lobes with a narrow central valley.
  y *= 0.88 + 0.18 * Math.abs(x);
  y += 0.085 * Math.sin(x * 5) - 0.11 * z;
  const px = 300 + (x * 0.95 + z * 0.31) * 223;
  const py = 263 + (y * 0.96 - z * 0.25) * 183 + x * 24;
  const layer = z < -0.3 ? 0 : z > 0.35 ? 2 : 1;
  const size = 1.0 + random() * 2.1 + (z + 1) * 0.45;
  triangle(layer, px, py, size, 0.4 + (z + 1) * 0.26);
}
for (let i = 0; i < 80; i++) {
  triangle(i % 3, 25 + random() * 550, 20 + random() * 500, 0.8 + random() * 1.9, 0.2 + random() * 0.35);
}
function triangle(layer, x, y, size, opacity) {
  const angle = random() * Math.PI * 2;
  const points = [0, 1, 2].map(i => {
    const t = angle + i * Math.PI * 2 / 3;
    return `${(x + Math.cos(t) * size).toFixed(1)},${(y + Math.sin(t) * size).toFixed(1)}`;
  }).join(' ');
  layers[layer].push(`<polygon points="${points}" stroke="${colors[Math.floor(random() * colors.length)]}" opacity="${Math.min(1, opacity).toFixed(2)}"/>`);
}
for (let i = 0; i < layers.length; i++) {
  writeFileSync(`${output}layer-${i}.svg`, `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 540" fill="none" stroke-width="0.85">${layers[i].join('')}</svg>`);
}
