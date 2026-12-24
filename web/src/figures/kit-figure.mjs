// Shared anatomy-figure builder for the Forge feature figures.
// Every figure is a physical object on a bench plate, built with the
// Forge `anatomy` skill kit (iso-kit + lathe + audit). The audit runs
// on every figure; a figure that fails the audit does not ship.
import * as K from '../../../.agents/skills/anatomy/kit/iso-kit.mjs';
import * as G from '../../../.agents/skills/anatomy/kit/lathe.mjs';
import * as A from '../../../.agents/skills/anatomy/kit/audit.mjs';

export const W = 760, H = 520;

// buildFigure(label, fn, opts) -> { svg, parts, failures, report }
// fn receives the part helpers; every helper records audit shapes.
export function buildFigure(label, fn, { baseW = 228, baseD = 148, top = 168 } = {}) {
  const base = { x: -baseW / 2, y: -baseD / 2, w: baseW, d: baseD, r: 12 };
  const P = K.fitProjection(
    [...K.boxCorners(base, 0, 20), [-baseW / 2 + 18, -baseD / 2 + 14, top], [baseW / 2 - 18, baseD / 2 - 14, top], [0, 0, top + 14]],
    W, H, { pad: 30, azimuth: 38, elevation: 30 },
  );
  const R = A.recorder(P);
  let parts = 0, last = null;
  const put = (name, at, svg, shapes = [], bias = 0) => {
    parts++;
    R.put({ name, at, svg, shapes, bias });
    last = R.items[R.items.length - 1];
    return last;
  };
  // Every part carries its name as a class (p-drawer-tray-front) so
  // the landing can animate the mechanism parts, not just the lit one.
  const partClass = (name) => 'p-' + name.replace(/[^a-z0-9]+/gi, '-');
  const slab = (name, plan, z, h, tone = 'mid', bevel = 0.7, bias = 0) =>
    put(name, [plan.x + plan.w / 2, plan.y + plan.d / 2, z + h / 2],
      K.solidSvg(K.slabOf(plan, z, h, P, 4, bevel), { tone, lit: tone === 'lit', className: partClass(name) }),
      [A.slab(plan, z, h, { name })], bias);
  const cyl = (name, cx, cy, r, z, h, tone = 'mid', steps = 26, bias = 0) =>
    put(name, [cx, cy, z + h / 2],
      K.solidSvg(K.cylinder(cx, cy, r, z, h, P, steps, 0.5), { tone, lit: tone === 'lit', className: partClass(name) }),
      [A.cylinder(cx, cy, r, z, h, { name })], bias);
  const ball = (name, c, r, tone = 'hi', bias = 0) =>
    put(name, c, K.solidSvg(G.sphereOf(c, r, P), { tone, lit: tone === 'lit', className: partClass(name) }),
      [A.ball(c, r, { name })], bias);
  // cables/arms: lines drawn on a large anchor part (the flow figure's
  // chain pattern), so depth and coverage follow the anchor
  const draw = (item, d, tone = 'mid', opts = {}) => { parts++; item.svg += K.lineSvg(d, { tone, ...opts }); };
  const wire = (item, from, to, tone = 'mid', opts = {}) => draw(item, K.segment(from, to, P), tone, opts);
  // texture/detail lines ride on the previous part
  const line = (d, tone = 'lo', opts = {}) => { parts++; last.svg += K.lineSvg(d, { tone, ...opts }); };
  const dots = (pts, size = 1.6, tone = 'mid') => { parts++; last.svg += K.dotsSvg(pts, { size, tone }); };

  // bench plate: feet, plate, groove, screws, ruler
  for (const [x, y] of K.corners(base, 16)) cyl('foot', x, y, 10, 0, 8, 'lo', 20);
  const plate = put('base.plate', [0, 0, 14],
    K.solidSvg(K.slabOf(base, 8, 12, P, 8, 1), { tone: 'lo', halo: true }),
    [A.slab(base, 8, 12, { name: 'base.plate', ground: true })]);
  line(K.planOutline(K.insetPlan(base, 9), 20.2, P, 8), 'faint');
  dots(K.pointsAt(K.corners(base, 15).map(([x, y]) => [x, y, 20.4]), P), 1.6);
  line(K.topTicks([-baseW / 2 + 16, baseD / 2 - 9], [baseW / 2 - 16, baseD / 2 - 9], 10, 5, 7, 20.2, [5, 9], P, 'x'), 'mid');

  fn({ slab, cyl, ball, line, dots, wire, draw, K, P, base, plate });

  A.settle(R, P);
  R.items.sort((a, b) => a.key - b.key);
  const body = R.items.map((i) => i.svg).join('\n');
  // Light ships (anatomy craft section 7): the page is light, so the
  // plate is light. Kit light tones are tuned for a large card; at
  // 390px the mid/lo lines sink, so deepen them and thicken strokes.
  const svg = K.figureSvg({ width: W, height: H, label, body, standalone: 'light' })
    .replace('</svg>', `<style>.iso[data-theme="light"]{--anatomy-hi:#101116;--anatomy-mid:#22232a;--anatomy-lo:#3a3b44;--anatomy-faint:#6f6f66;--anatomy-shade-0:#4c4c45;--anatomy-shade-1:#6b6b62;--anatomy-shade-2:#8d8d82;--anatomy-shade-3:#aeaea2;--anatomy-face:#bcbcb0;--anatomy-top:#cbcabd;--anatomy-lit:#0b5a54;--anatomy-lit-top:#14b8a6;--anatomy-lit-shade:#0f766e;--anatomy-weight:1.7px}</style></svg>`);
  const result = A.audit(R, P);
  return { svg, parts, failures: A.failures(result), report: A.report(result) };
}
