import { FRAGMENT, VERTEX } from './shader';

export type SceneState = {
  mark: 'off' | 'busy' | 'on' | 'problem';
  /** The method being measured, 1 to 7; 0 for none. */
  step: number;
  /** How busy the connection is, 0 to 1: it sets the packets' speed. */
  flow: number;
};

export type Scene = {
  show(state: SceneState): void;
  /** Where the prism stands, in CSS pixels of the canvas, and whether that is a header. */
  place(x: number, y: number, side: number, docked: boolean): void;
  point(x: number, y: number): void;
  hover(on: boolean): void;
  press(on: boolean): void;
  dispose(): void;
};

const UNIFORMS = [
  'uCenter',
  'uSide',
  'uTime',
  'uPhase',
  'uPower',
  'uBusy',
  'uWarn',
  'uStep',
  'uWave',
  'uTurn',
  'uHover',
  'uView',
  'uRatio',
  'uDock',
] as const;
type Uniform = (typeof UNIFORMS)[number];

/** Sharp enough for thin beams; more pixels cost more than they show. */
const MAX_PIXEL_RATIO = 2;
/** How long the scene goes on after a change while the window is not in use. */
const SETTLE_MS = 2600;
/** Faster screens get about 60 frames a second too; the rest would only make heat. */
const FRAME_MS = 1000 / 72;

/** A value that moves to its target like a damped spring. */
class Spring {
  value: number;
  velocity = 0;
  constructor(
    public target: number,
    private readonly stiffness: number,
    private readonly damping: number,
  ) {
    this.value = target;
  }
  advance(dt: number) {
    this.velocity +=
      ((this.target - this.value) * this.stiffness - this.velocity * this.damping) * dt;
    this.value += this.velocity * dt;
  }
  settle() {
    this.value = this.target;
    this.velocity = 0;
  }
}

function compile(gl: WebGL2RenderingContext): WebGLProgram | null {
  const program = gl.createProgram();
  for (const [type, source] of [
    [gl.VERTEX_SHADER, VERTEX],
    [gl.FRAGMENT_SHADER, FRAGMENT],
  ] as const) {
    const shader = gl.createShader(type);
    if (!shader) return null;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (gl.getProgramParameter(program, gl.LINK_STATUS)) return program;
  console.warn('Light scene:', gl.getProgramInfoLog(program));
  return null;
}

/**
 * Starts the scene, or returns `null` where WebGL 2 is missing. It draws only while someone can
 * see it change: it stops while the page is hidden and, soon after the last change, while
 * another window is in use, so a game next to it keeps the graphics card to itself.
 */
export function createScene(canvas: HTMLCanvasElement, onLost: () => void): Scene | null {
  const gl = canvas.getContext('webgl2', {
    alpha: false,
    antialias: false,
    depth: false,
    powerPreference: 'low-power',
    // Without a graphics card the drawn logo is better than a busy processor.
    failIfMajorPerformanceCaveat: true,
  });
  const program = gl && compile(gl);
  if (!gl || !program) return null;
  gl.useProgram(program);
  const at = Object.fromEntries(
    UNIFORMS.map((name) => [name, gl.getUniformLocation(program, name)]),
  ) as Record<Uniform, WebGLUniformLocation | null>;

  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)');
  const power = new Spring(0, 60, 14);
  const busy = new Spring(0, 90, 18);
  const warn = new Spring(0, 60, 15);
  const step = new Spring(0, 160, 22);
  const flow = new Spring(0.2, 6, 5);
  const yaw = new Spring(0, 26, 7.5);
  const lookX = new Spring(0, 50, 11);
  const lookY = new Spring(0, 50, 11);
  const scale = new Spring(1, 320, 20);
  const near = new Spring(0, 80, 16);
  const centerX = new Spring(0, 90, 17);
  const centerY = new Spring(0, 90, 17);
  const side = new Spring(1, 90, 17);
  const dock = new Spring(0, 90, 17);
  const place = [centerX, centerY, side, dock];
  const springs = [power, busy, warn, step, flow, yaw, lookX, lookY, scale, near, ...place];

  let mark: SceneState['mark'] | null = null;
  let placed = false;
  let time = 0;
  let phase = 0;
  let wave = 10;
  let hovered = false;
  let pressed = false;
  let frame = 0;
  let last = 0;
  let awakeUntil = 0;

  const draw = () => {
    const ratio = Math.min(window.devicePixelRatio || 1, MAX_PIXEL_RATIO);
    const width = Math.round(canvas.clientWidth * ratio);
    const height = Math.round(canvas.clientHeight * ratio);
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }
    gl.viewport(0, 0, width, height);
    gl.uniform2f(at.uView, width, height);
    gl.uniform1f(at.uRatio, ratio);
    gl.uniform2f(at.uCenter, centerX.value * ratio, height - centerY.value * ratio);
    gl.uniform1f(at.uSide, Math.max(8, side.value * scale.value) * ratio);
    gl.uniform1f(at.uTime, time);
    gl.uniform1f(at.uPhase, phase);
    gl.uniform1f(at.uPower, Math.max(0, power.value));
    gl.uniform1f(at.uBusy, Math.max(0, busy.value));
    gl.uniform1f(at.uWarn, Math.max(0, warn.value));
    gl.uniform1f(at.uStep, step.value);
    gl.uniform1f(at.uWave, wave);
    const sway = Math.sin(time * 0.55) * 0.16 + Math.sin(time * 2.1) * 0.22 * busy.value;
    gl.uniform2f(
      at.uTurn,
      yaw.value + lookX.value + (reduced.matches ? 0.34 : sway),
      lookY.value + (reduced.matches ? 0.16 : Math.cos(time * 0.43) * 0.07),
    );
    gl.uniform1f(at.uDock, Math.min(1, Math.max(0, dock.value)));
    gl.uniform1f(at.uHover, near.value);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };

  const tick = (now: number) => {
    frame = 0;
    if (now - last < FRAME_MS) return run();
    const dt = Math.min((now - last) / 1000, 0.05);
    last = now;
    time += dt;
    wave += dt;
    phase = (phase + dt * (0.35 + flow.value * 2.4)) % 1000;
    // Small fixed steps keep the springs stable at any frame rate.
    for (let left = dt; left > 0; left -= 0.008)
      for (const spring of springs) spring.advance(Math.min(left, 0.008));
    draw();
    run();
  };
  const run = () => {
    if (frame || document.hidden || reduced.matches) return;
    if (!document.hasFocus() && performance.now() > awakeUntil) return;
    frame = requestAnimationFrame(tick);
  };
  const wake = () => {
    awakeUntil = performance.now() + SETTLE_MS;
    if (reduced.matches) {
      for (const spring of springs) spring.settle();
      wave = 10;
      draw();
      return;
    }
    if (!frame) last = performance.now();
    run();
  };
  const resize = () => {
    scale.target = pressed ? 0.93 : hovered ? 1.035 : 1;
    wake();
  };
  const lost = (event: Event) => {
    event.preventDefault();
    onLost();
  };

  window.addEventListener('focus', wake);
  document.addEventListener('visibilitychange', wake);
  reduced.addEventListener('change', wake);
  canvas.addEventListener('webglcontextlost', lost);

  return {
    show(state) {
      const first = mark === null;
      const changed = mark !== state.mark;
      const moved = changed || step.target !== state.step;
      if (changed && !first) {
        // The logo reads the same from the back, so half a turn is a whole one to the eye.
        if (state.mark === 'on') yaw.target += Math.PI * 2;
        else if (mark === 'on') yaw.target -= Math.PI;
        if (state.mark !== 'busy') wave = 0;
      }
      mark = state.mark;
      power.target = mark === 'on' ? 1 : 0;
      busy.target = mark === 'busy' ? 1 : 0;
      warn.target = mark === 'problem' ? 1 : 0;
      step.target = state.step;
      flow.target = state.flow;
      if (first) for (const spring of springs) spring.settle();
      // New counters alone do not wake a scene that rests behind another window.
      if (moved) wake();
    },
    place(x, y, length, docked) {
      centerX.target = x;
      centerY.target = y;
      side.target = length;
      dock.target = docked ? 1 : 0;
      if (!placed) for (const spring of place) spring.settle();
      placed = true;
      wake();
    },
    point(x, y) {
      lookX.target = x * 0.42;
      lookY.target = y * 0.26;
      wake();
    },
    hover(on) {
      hovered = on;
      near.target = on ? 1 : 0;
      resize();
    },
    press(on) {
      pressed = on;
      resize();
    },
    dispose() {
      cancelAnimationFrame(frame);
      frame = -1;
      window.removeEventListener('focus', wake);
      document.removeEventListener('visibilitychange', wake);
      reduced.removeEventListener('change', wake);
      canvas.removeEventListener('webglcontextlost', lost);
      gl.deleteProgram(program);
    },
  };
}
