// Forge flow as a bench forge line, built with the Forge `anatomy` skill kit.
// intention > goal > shipped > earned > hopeback
// A raw billet (intention) rides a rail carriage: a press shapes it to the
// die (goal), a gate crates it (shipped), a balance weighs what it earned
// (earned), and a return carrier sends part of that back to the hopper as
// feedstock for the next intention (hopeback). Every readout number comes
// from the same model (below) that moves the parts.
//
// Run:  node build.mjs           -> forge-flow.html + forge-flow.svg (+ light)
//       node build.mjs --audit   -> also runs the kit audit on recorded shapes
import { writeFileSync } from 'node:fs';
import * as K from '../../../../.agents/skills/anatomy/kit/iso-kit.mjs';
import * as G from '../../../../.agents/skills/anatomy/kit/lathe.mjs';
import * as A from '../../../../.agents/skills/anatomy/kit/audit.mjs';
import { kitScript } from '../../../../.agents/skills/anatomy/scripts/inline-kit.mjs';

// ---- model (truth first) -------------------------------------------------
// One cycle: the workpiece earns EARN units at the scale; HOPE of them ride
// the return carrier back to the hopper. Stations sit at these x positions.
const STATIONS = [
  { key: 'intention', x: -132 },
  { key: 'goal', x: -66 },
  { key: 'shipped', x: 0 },
  { key: 'earned', x: 66 },
  { key: 'hopeback', x: 132 },
];
const EARN = 10, HOPE = 3; // units per cycle; hopeback share = HOPE/EARN
const smooth = (a, b, t) => { const u = Math.min(1, Math.max(0, (t - a) / (b - a))); return u * u * (3 - 2 * u); };
// carriage x over the cycle: dwell at each station, glide between, return empty
function carriageX(t) {
  const legs = [
    [0.10, 0.20, -132, -66], [0.32, 0.42, -66, 0], [0.54, 0.64, 0, 66],
    [0.76, 0.84, 66, 132], [0.92, 1.00, 132, -132],
  ];
  let x = -132;
  for (const [a, b, from, to] of legs) x = from + (to - from) * smooth(a, b, t) === from && t < a ? x : from + (to - from) * smooth(a, b, t);
  return x;
}
const model = (t) => ({
  carriage: carriageX(t),
  press: smooth(0.22, 0.27, t) * (1 - smooth(0.29, 0.34, t)), // ram down at goal
  lid: smooth(0.44, 0.52, t),                                  // crate closes at shipped
  scale: smooth(0.66, 0.74, t),                                // beam settles at earned
  carrier: 132 - 264 * smooth(0.84, 0.98, t),                  // hopeback rides home
  carrierOn: t < 0.98 ? 1 : 0, // parked at hopeback from the start; only the reset hides it
  billetOn: t < 0.92 ? 1 : 0,
  earned: EARN * smooth(0.66, 0.76, t),
  hope: HOPE * smooth(0.84, 0.98, t),
  stage: t < 0.10 ? 'intention' : t < 0.20 ? 'to goal' : t < 0.34 ? 'goal'
    : t < 0.44 ? 'to shipped' : t < 0.56 ? 'shipped' : t < 0.66 ? 'to earned'
    : t < 0.78 ? 'earned' : t < 0.86 ? 'to hopeback' : t < 0.92 ? 'hopeback' : 'returning',
});
const T0 = 0.05; // static pose: intention dwell, carriage full in view, press raised

// ---- world ----------------------------------------------------------------
const W = 760, H = 520;
const base = { x: -182, y: -92, w: 364, d: 184, r: 12 };
const P = K.fitProjection(
  [...K.boxCorners(base, 0, 20), [-132, -58, 150], [132, 60, 150], [0, 18, 168]],
  W, H, { pad: 34, azimuth: 38, elevation: 30 },
);
const R = A.recorder(P);
let partCount = 0;
let put = (name, at, svg, shapes = [], bias = 0) => {
  partCount++;
  R.put({ name, at, svg, shapes, bias });
};
const slab = (name, plan, z, h, tone = 'mid', bevel = 0.8, steps = 4) =>
  put(name, [plan.x + plan.w / 2, plan.y + plan.d / 2, z + h / 2],
    K.solidSvg(K.slabOf(plan, z, h, P, steps, bevel), { tone }),
    [A.slab(plan, z, h, { name })]);
const cyl = (name, cx, cy, r, z, h, tone = 'mid', steps = 28, bevel = 0) =>
  put(name, [cx, cy, z + h / 2],
    K.solidSvg(K.cylinder(cx, cy, r, z, h, P, steps, bevel), { tone }),
    [A.cylinder(cx, cy, r, z, h, { name })]);
let lastItem = null;
const _put = put;
put = (name, at, svg, shapes = [], bias = 0) => { _put(name, at, svg, shapes, bias); lastItem = R.items[R.items.length - 1]; };
// texture lines belong to the part they sit on: append to its item
const line = (name, d, tone = 'lo', opts = {}) => { partCount++; lastItem.svg += K.lineSvg(d, { tone, ...opts }); };
const dots = (name, pts, size = 1.5, tone = 'mid') => { partCount++; lastItem.svg += K.dotsSvg(pts, { size, tone }); };

// base: feet, plate, groove, corner screws, ruler strip, label plate
for (const [x, y] of K.corners(base, 16)) cyl('foot', x, y, 10, 0, 8, 'lo', 20);
put('base.plate', [0, 0, 14], K.solidSvg(K.slabOf(base, 8, 12, P, 8, 1), { tone: 'lo', halo: true }),
  [A.slab(base, 8, 12, { name: 'base.plate', ground: true })]);
line('base.groove', K.planOutline(K.insetPlan(base, 9), 20.2, P, 8), 'faint');
dots('base.screws', K.pointsAt(K.corners(base, 15).map(([x, y]) => [x, y, 20.4]), P), 1.6);
line('base.ruler', K.topTicks([-160, 85], [160, 85], 10, 5, 7, 20.2, [5, 9], P, 'x'), 'mid');
slab('base.label', { x: -176, y: 44, w: 44, d: 26, r: 3 }, 20, 2.5, 'mid', 0.4);
for (let i = 0; i < 3; i++)
  line('base.label-rule', K.lineOnTop([-170, 51 + i * 6], [-170 + 30 - i * 7, 51 + i * 6], 22.7, P), 'lo', { free: 'end' });

// rails + sleepers + end stops (carriage track, y = 18)
for (const y of [4, 32]) slab('rail', { x: -158, y: y - 3, w: 316, d: 6, r: 2 }, 26, 5, 'hi', 0.4);
for (let x = -150; x <= 150; x += 25) slab('sleeper', { x: x - 7, y: -2, w: 14, d: 40, r: 2 }, 20, 6, 'lo', 0.4);
for (const x of [-162, 162]) {
  slab('endstop', { x: x - 5, y: 2, w: 10, d: 32, r: 3 }, 20, 26, 'mid');
  cyl('endstop.bumper', x + (x < 0 ? 11 : -11), 18, 6, 27, 7, 'hi', 20); // frame-height buffer, clears the parked deck
}

// station marker discs on the base front edge + tick posts
for (const s of STATIONS) {
  if (s.key === 'shipped') continue; // its disc would sit under the crate rollers
  cyl('station.disc', s.x, 73, 8, 20, 3, 'mid', 28, 0.5);
  line('station.disc-ring', K.ring(s.x, 73, 5, 23.2, P, 28), 'hi');
  dots('station.disc-dot', K.pointsAt([[s.x, 73, 23.4]], P), 1.8, 'hi');
}

// 1 intention: hopper bin behind the rail, raw chunks, feed chute
const hop = { x: -162, y: -78, w: 60, d: 44, r: 5 };
slab('hopper.floor', hop, 20, 5, 'lo');
slab('hopper.back', { x: hop.x, y: hop.y, w: 60, d: 5, r: 2 }, 25, 34, 'mid');
slab('hopper.left', { x: hop.x, y: hop.y + 5, w: 5, d: 34, r: 2 }, 25, 34, 'mid');
slab('hopper.right', { x: hop.x + 55, y: hop.y + 5, w: 5, d: 34, r: 2 }, 25, 34, 'mid');
slab('hopper.front', { x: hop.x, y: hop.y + 39, w: 60, d: 5, r: 2 }, 25, 9, 'hi'); // low front wall: the raw chunks read over it
for (const [x, y, r, z] of [[-147, -63, 10, 25], [-128, -58, 8, 25], [-138, -47, 7, 25], [-114, -66, 7, 25]])
  put('hopper.chunk', [x, y, z + r], K.solidSvg(G.sphereOf([x, y, z + r], r, P), { tone: 'hi' }),
    [A.ball([x, y, z + r], r, { name: 'hopper.chunk' })]);
slab('hopper.chute', { x: -140, y: -34, w: 16, d: 32, r: 3 }, 30, 4, 'mid', 0.4);
for (const x of [-140, -124]) cyl('hopper.chute-leg', x, -6, 3.5, 20, 10, 'lo', 16);

// 2 goal: press gantry over the rail, screw + knurled knob, die block
for (const y of [-16, 50]) {
  cyl('press.post', -66, y, 7, 27, 97, 'mid', 24);
  cyl('press.post-foot', -66, y, 12, 20, 7, 'lo', 24);
}
slab('press.crossbar', { x: -78, y: -24, w: 24, d: 92, r: 5 }, 124, 14, 'mid', 1);
cyl('press.screw', -66, 18, 6, 138, 20, 'hi', 20);
cyl('press.knob', -66, 18, 16, 158, 11, 'hi', 36, 0.8);
line('press.knob-knurl', K.knurl(-66, 18, 16, 158, 169, 22, P), 'lo');
// ram (moving group, built raised; model lowers it)
const ramParts = [
  K.solidSvg(K.cylinder(-66, 18, 9, 96, 28, P, 24), { tone: 'hi' }),
  K.solidSvg(K.slabOf({ x: -82, y: 4, w: 32, d: 28, r: 3 }, 84, 12, P, 4, 0.8), { tone: 'hi' }),
  K.lineSvg(K.sideSeam({ x: -82, y: 4, w: 32, d: 28, r: 3 }, 90, P, 4), { tone: 'faint' }),
];
put('press.ram', [-66, 18, 105],
  `<g id="ram" transform="${K.translateAlong(P, [0, 0, -17 * model(T0).press])}">${ramParts.join('')}</g>`,
  [A.cylinder(-66, 18, 9, 96, 28, { name: 'press.ram-rod' }),
   A.slab({ x: -82, y: 4, w: 32, d: 28, r: 3 }, 84, 12, { name: 'press.ram-head' })]);

// 3 shipped: gate arch + lamp, crate with lid on rollers in front
for (const y of [-16, 50]) {
  cyl('gate.post', 0, y, 6, 27, 85, 'mid', 24);
  cyl('gate.post-foot', 0, y, 11, 20, 7, 'lo', 24);
}
slab('gate.lintel', { x: -10, y: -24, w: 20, d: 92, r: 5 }, 112, 12, 'mid', 1);
cyl('gate.lamp-stem', 0, 18, 3, 102, 10, 'lo', 14);
put('gate.lamp', [0, 18, 94], K.solidSvg(G.sphereOf([0, 18, 94], 8, P), { tone: 'hi' }),
  [A.ball([0, 18, 94], 8, { name: 'gate.lamp' })]);
const crate = { x: -24, y: 57, w: 48, d: 31, r: 3 };
for (let i = 0; i < 4; i++) cyl('crate.roller', -16 + i * 11, 72, 4.5, 20, 6, 'lo', 18);
slab('crate.body', crate, 26, 30, 'mid', 0.6);
line('crate.seam', K.sideSeam(crate, 41, P, 4), 'faint');
for (const dx of [-14, 14]) slab('crate.strap', { x: dx - 3, y: 88, w: 6, d: 3, r: 1 }, 26, 30, 'lo', 0.3);
const lidParts = [
  K.solidSvg(K.slabOf({ x: -26, y: 55, w: 52, d: 35, r: 3 }, 56, 6, P, 4, 0.8), { tone: 'hi' }),
  K.solidSvg(K.cylinder(0, 72, 5, 62, 6, P, 20), { tone: 'mid' }),
  // hinge barrels on the rear edge (y=55) + the pin through them; they ride with the lid
  ...[[-25, 7], [-10, 20], [18, 7]].map(([x, w]) =>
    K.solidSvg(K.slabOf({ x, y: 51, w, d: 6, r: 2 }, 57, 5, P, 4, 0.6), { tone: 'mid' })),
  K.solidSvg(K.slabOf({ x: -25, y: 53, w: 50, d: 2.5, r: 1 }, 58.5, 2.5, P, 4, 0.4), { tone: 'lo' }),
];
put('crate.lid', [0, 78, 69], `<g id="lid" transform="${K.translateAlong(P, [0, 6, 10])}">${lidParts.join('')}</g>`,
  [A.slab({ x: -26, y: 61, w: 52, d: 35, r: 3 }, 66, 6, { name: 'crate.lid' }),
   ...[[-25, 7], [-10, 20], [18, 7]].map(([x, w]) => A.slab({ x, y: 57, w, d: 6, r: 2 }, 67, 5, { name: 'crate.lid-hinge' })),
   A.slab({ x: -25, y: 59, w: 50, d: 2.5, r: 1 }, 68.5, 2.5, { name: 'crate.lid-pin' })]);
// fixed half of the hinge: leaves on the crate rear face, knuckles interleaved with the lid's
for (const dx of [-16, 12]) {
  slab('crate.hinge-leaf', { x: dx, y: 54, w: 4, d: 3, r: 1 }, 42, 14, 'lo', 0.3);
  slab('crate.hinge-knuckle', { x: dx - 1, y: 50, w: 6, d: 5, r: 2 }, 56, 5, 'mid', 0.5);
}

// 4 earned: balance scale behind the rail, pans, coin stack, weights
cyl('scale.post', 66, -34, 6, 28, 88, 'mid', 24);
cyl('scale.post-foot', 66, -34, 13, 20, 8, 'lo', 24);
cyl('scale.pivot', 66, -34, 9, 116, 10, 'hi', 24);
slab('scale.beam', { x: 24, y: -38, w: 84, d: 8, r: 3 }, 126, 6, 'hi', 0.5);
const pan = (id, cx, load) => {
  const parts = [
    K.lineSvg(K.segment([cx, -34, 124], [cx - 13, -34, 96], P), { tone: 'mid' }),
    K.lineSvg(K.segment([cx, -34, 124], [cx + 13, -34, 96], P), { tone: 'mid' }),
    K.lineSvg(K.segment([cx, -34, 124], [cx, -47, 96], P), { tone: 'mid' }),
    K.solidSvg(K.cylinder(cx, -34, 17, 90, 6, P, 36, 0.6), { tone: 'hi' }),
    ...load,
  ];
  put(`scale.${id}`, [cx, -34, 100], `<g id="${id}">${parts.join('')}</g>`,
    [A.cylinder(cx, -34, 17, 90, 6, { name: `scale.${id}-pan` }),
    A.cylinder(cx, -34, 11, 96, 24, { name: `scale.${id}-load` })]);
};
const coins = [];
for (let i = 0; i < 5; i++)
  coins.push(K.solidSvg(K.cylinder(102 + (i % 2) * 3 - 1, -34, 10, 96 + i * 4, 4, P, 28), { tone: i === 4 ? 'hi' : 'mid' }));
pan('panR', 102, coins);
pan('panL', 30, [
  K.solidSvg(K.cylinder(30, -34, 9, 96, 12, P, 24), { tone: 'lo' }),
  K.solidSvg(K.cylinder(30, -34, 5, 108, 7, P, 20), { tone: 'mid' }),
]);

// 5 hopeback: return rail along the back + carrier + receiving bin at hopper
for (const y of [-64, -52]) slab('return.rail', { x: -150, y: y - 2.5, w: 300, d: 5, r: 2 }, 62, 4, 'hi', 0.4);
for (const x of [-96, -48, 0, 48, 96]) {
  cyl('return.post', x, -58, 4.5, 20, 38, 'lo', 18);
  slab('return.post-cap', { x: x - 7, y: -68, w: 14, d: 20, r: 2 }, 58, 4, 'mid', 0.4);
}
slab('hopeback.bin', { x: 112, y: -90, w: 44, d: 22, r: 4 }, 20, 26, 'mid');
line('hopeback.bin-seam', K.sideSeam({ x: 112, y: -90, w: 44, d: 22, r: 4 }, 33, P, 4), 'faint');
slab('hopeback.chute', { x: 126, y: -52, w: 14, d: 34, r: 3 }, 40, 4, 'mid', 0.4);
const carrierParts = [
  K.solidSvg(K.slabOf({ x: 118, y: -70, w: 28, d: 24, r: 3 }, 71, 5, P, 4, 0.6), { tone: 'mid' }),
  K.solidSvg(K.cylinder(124, -58, 5, 66, 5, P, 18), { tone: 'lo' }),
  K.solidSvg(K.cylinder(140, -58, 5, 66, 5, P, 18), { tone: 'lo' }),
  K.solidSvg(K.slabOf({ x: 122, y: -65, w: 20, d: 14, r: 2 }, 76, 9, P, 4, 0.8), { tone: 'hi' }), // the returned ingot
];
put('hopeback.carrier', [132, -58, 70], `<g id="carrier" opacity="1">${carrierParts.join('')}</g>`,
  [A.slab({ x: 118, y: -70, w: 28, d: 24, r: 3 }, 71, 5, { name: 'hopeback.carrier-deck' }),
   A.slab({ x: 122, y: -65, w: 20, d: 14, r: 2 }, 76, 9, { name: 'hopeback.ingot' })]);

// gauge (front right): dial face up, needle reads cycle progress
cyl('gauge.stand', 128, 58, 5, 20, 28, 'mid', 18);
cyl('gauge.case', 128, 58, 24, 48, 9, 'hi', 44, 0.8);
line('gauge.ticks', K.radialTicks(128, 58, 18, 11, 5, 57.3, [4, 7], P, Math.PI * 0.75, Math.PI * 1.5), 'mid');
const needleC = K.iso([128, 58, 57.6], P);
partCount++;
lastItem.svg += `<g id="needle" transform="rotate(${-135 + 270 * T0} ${needleC[0]} ${needleC[1]})"><path class="iso-line" data-tone="lit" data-free="end" d="M${needleC[0]} ${needleC[1]} L${needleC[0] - 19} ${needleC[1] + 10}"/></g>` +
  K.dotsSvg([needleC], { size: 3.2, tone: 'hi' });
// control knob (front left)
cyl('control.stem', -108, 62, 5, 20, 14, 'lo', 16);
cyl('control.knob', -108, 62, 14, 34, 10, 'hi', 32, 0.8);
line('control.knob-knurl', K.knurl(-108, 62, 14, 34, 44, 20, P), 'lo');
dots('control.knob-dot', K.pointsAt([[-108, 51, 44.4]], P), 2, 'hi');

// tool tray (front right): finished ingots waiting, oil can for the press
slab('tray.floor', { x: 78, y: 52, w: 34, d: 32, r: 3 }, 20, 4, 'lo', 0.5);
slab('tray.rim-front', { x: 78, y: 81, w: 34, d: 3, r: 1 }, 24, 5, 'mid', 0.3);
slab('tray.rim-back', { x: 78, y: 52, w: 34, d: 3, r: 1 }, 24, 5, 'mid', 0.3);
slab('tray.rim-left', { x: 78, y: 55, w: 3, d: 26, r: 1 }, 24, 5, 'mid', 0.3);
slab('tray.rim-right', { x: 109, y: 55, w: 3, d: 26, r: 1 }, 24, 5, 'mid', 0.3);
slab('tray.ingot', { x: 84, y: 58, w: 15, d: 9, r: 2 }, 24, 5, 'hi', 0.6);
slab('tray.ingot', { x: 84, y: 69, w: 15, d: 9, r: 2 }, 24, 5, 'hi', 0.6);
slab('tray.ingot', { x: 84, y: 63.5, w: 15, d: 9, r: 2 }, 29, 5, 'hi', 0.6); // bridging the pair below
cyl('oilcan.body', 104, 63, 5, 24, 10, 'mid', 24, 0.5);
cyl('oilcan.neck', 104, 63, 2, 34, 5, 'hi', 16);
put('oilcan.knob', [104, 63, 42], K.solidSvg(G.sphereOf([104, 63, 42], 2.8, P), { tone: 'hi' }),
  [A.ball([104, 63, 42], 2.8, { name: 'oilcan.knob' })]);

// carriage + billet (moving group, built at intention x=-132)
const carriageParts = [
  K.solidSvg(K.slabOf({ x: -156, y: 0, w: 48, d: 36, r: 4 }, 38, 7, P, 4, 0.8), { tone: 'mid' }),
  ...[[-148, 4], [-116, 4], [-148, 32], [-116, 32]].map(([x, y]) =>
    K.solidSvg(K.cylinder(x, y, 7, 31, 7, P, 22), { tone: 'lo' })),
  K.solidSvg(K.slabOf({ x: -152, y: 8, w: 40, d: 20, r: 3 }, 45, 5, P, 4, 0.5), { tone: 'lo' }), // die bed
  `<g id="billet">` +
    K.solidSvg(K.slabOf({ x: -146, y: 10, w: 28, d: 16, r: 3 }, 50, 15, P, 4, 1.2), { tone: 'hi', lit: true }) +
    K.lineSvg(K.planOutline({ x: -143, y: 13, w: 22, d: 10, r: 2 }, 65.3, P, 4), { tone: 'lit' }) +
  `</g>`,
  K.solidSvg(K.cylinder(-112, 18, 6, 38, 16, P, 20), { tone: 'hi' }), // tow post
];
put('carriage', [-132, 18, 48], `<g id="carriage" transform="${K.translateAlong(P, [0, 0, 0])}">${carriageParts.join('')}</g>`,
  [A.slab({ x: -156, y: 0, w: 48, d: 36, r: 4 }, 38, 7, { name: 'carriage.deck' }),
   A.slab({ x: -152, y: 8, w: 40, d: 20, r: 3 }, 45, 5, { name: 'carriage.bed' }),
   A.slab({ x: -146, y: 10, w: 28, d: 16, r: 3 }, 50, 15, { name: 'carriage.billet' }),
   A.cylinder(-112, 18, 6, 38, 16, { name: 'carriage.tow' }),
   ...[[-148, 4], [-116, 4], [-148, 32], [-116, 32]].map(([x, y]) => A.cylinder(x, y, 7, 31, 7, { name: 'carriage.wheel' }))]);

// ---- settle painter order + audit -----------------------------------------
A.settle(R, P);
R.items.sort((a, b) => a.key - b.key);
const body = R.items.map((i) => i.svg).join('\n');
const label = 'A bench forge line explaining the Forge flow: a raw billet of intention rides a rail carriage through a press that shapes it to the goal, a gate that crates it shipped, a balance that weighs what it earned, and a return carrier that sends part of the earnings back to the hopper as hopeback feedstock for the next intention.';
const svgDark = K.figureSvg({ width: W, height: H, label, body, standalone: 'light' })
  .replace('</svg>', `<style>.iso[data-theme="light"]{--anatomy-hi:#101116;--anatomy-mid:#22232a;--anatomy-lo:#3a3b44;--anatomy-faint:#6f6f66;--anatomy-shade-0:#4c4c45;--anatomy-shade-1:#6b6b62;--anatomy-shade-2:#8d8d82;--anatomy-shade-3:#aeaea2;--anatomy-face:#bcbcb0;--anatomy-top:#cbcabd;--anatomy-lit:#0b5a54;--anatomy-lit-top:#14b8a6;--anatomy-lit-shade:#0f766e;--anatomy-weight:1.7px}</style></svg>`);
const svgLight = K.figureSvg({ width: W, height: H, label, body, standalone: 'light' });
const svgLone = K.figureSvg({ width: W, height: H, label, body, standalone: 'light' })
  .replace('</svg>', `<style>.iso[data-theme="light"]{--anatomy-hi:#101116;--anatomy-mid:#22232a;--anatomy-lo:#3a3b44;--anatomy-faint:#6f6f66;--anatomy-shade-0:#4c4c45;--anatomy-shade-1:#6b6b62;--anatomy-shade-2:#8d8d82;--anatomy-shade-3:#aeaea2;--anatomy-face:#bcbcb0;--anatomy-top:#cbcabd;--anatomy-lit:#0b5a54;--anatomy-lit-top:#14b8a6;--anatomy-lit-shade:#0f766e;--anatomy-weight:1.7px}</style></svg>`);

// ---- live page -------------------------------------------------------------
const live = `
const P = ${JSON.stringify(P)};
const STAGE_X = ${JSON.stringify(STATIONS.map((s) => s.x))};
const EARN = ${EARN}, HOPE = ${HOPE};
const smooth = (a, b, t) => { const u = Math.min(1, Math.max(0, (t - a) / (b - a))); return u * u * (3 - 2 * u); };
function carriageX(t) {
  const legs = [[0.10,0.20,-132,-66],[0.32,0.42,-66,0],[0.54,0.64,0,66],[0.76,0.84,66,132],[0.92,1.00,132,-132]];
  let x = -132;
  for (const [a,b,from,to] of legs) { if (t >= a) x = from + (to - from) * smooth(a, b, t); }
  return x;
}
const stageOf = (t) => t < 0.10 ? 'intention' : t < 0.20 ? 'to goal' : t < 0.34 ? 'goal'
  : t < 0.44 ? 'to shipped' : t < 0.56 ? 'shipped' : t < 0.66 ? 'to earned'
  : t < 0.78 ? 'earned' : t < 0.86 ? 'to hopeback' : t < 0.92 ? 'hopeback' : 'returning';
const root = document.querySelector('.iso-plate');
const stage = root.querySelector('svg');
const readout = root.querySelector('[data-readout]');
const el = (id) => document.getElementById(id);
const needleC = ${JSON.stringify(needleC)};
const still = matchMedia('(prefers-reduced-motion: reduce)');
let t = ${T0}, target = ${T0}, cycle = 1, touring = !still.matches, lastTouch = -10, clock = 0;
let frame = 0, last = 0, visible = false;
function draw() {
  const cx = carriageX(t);
  el('carriage').setAttribute('transform', translateAlong(P, [cx + 132, 0, 0]));
  el('billet').style.opacity = t < 0.92 ? 1 : 0;
  const press = smooth(0.22, 0.27, t) * (1 - smooth(0.29, 0.34, t));
  el('ram').setAttribute('transform', translateAlong(P, [0, 0, -17 * press]));
  const lid = smooth(0.44, 0.52, t);
  el('lid').setAttribute('transform', translateAlong(P, [0, 6 * (1 - lid), 10 * (1 - lid)]));
  const sc = smooth(0.66, 0.74, t);
  el('panR').setAttribute('transform', translateAlong(P, [0, 0, -7 * sc]));
  el('panL').setAttribute('transform', translateAlong(P, [0, 0, 7 * sc]));
  const carrierX = 132 - 264 * smooth(0.84, 0.98, t);
  el('carrier').setAttribute('transform', translateAlong(P, [carrierX - 132, 0, 0]));
  el('carrier').style.opacity = 1 - smooth(0.98, 0.995, t); // parked in view; fades only for the cycle reset
  const ang = -135 + 270 * t;
  el('needle').setAttribute('transform', 'rotate(' + ang + ' ' + needleC[0] + ' ' + needleC[1] + ')');
  const earned = (cycle - 1) * EARN + EARN * smooth(0.66, 0.76, t);
  const hope = (cycle - 1) * HOPE + HOPE * smooth(0.84, 0.98, t);
  if (readout) readout.textContent = '';
  // Tell the parent page which station the billet is at, so its stage
  // chips light in sync with the machine instead of on their own timer.
  const idx = t < 0.15 ? 0 : t < 0.38 ? 1 : t < 0.60 ? 2 : t < 0.82 ? 3 : 4;
  if (idx !== draw.lastStage) {
    draw.lastStage = idx;
    if (window.parent !== window) window.parent.postMessage({ forgeStage: idx }, '*');
  }
}
function tick(now) {
  const dt = last ? Math.min((now - last) / 1000, 1 / 30) : 1 / 60;
  last = now; clock += dt;
  if (touring && clock - lastTouch > 1.4) {
    t += dt / 9; // one full cycle in 9 s: movement reads at a glance
    if (t >= 1) { t -= 1; cycle++; }
    target = t;
  } else if (still.matches) { t = target; }
  else {
    let d = target - t;
    t += d * (1 - Math.exp(-dt / 0.28));
    if (Math.abs(target - t) < 0.0005) t = target;
  }
  draw();
  const settled = !touring && t === target;
  frame = visible && !settled ? requestAnimationFrame(tick) : 0;
}
const run = () => { if (!frame && visible) { last = 0; frame = requestAnimationFrame(tick); } };
new IntersectionObserver((es) => { visible = es[es.length - 1].isIntersecting; if (visible) run(); }, { rootMargin: '120px 0px' }).observe(root);
const takeOver = () => { touring = false; lastTouch = clock; setTimeout(() => { if (!still.matches) { touring = true; run(); } }, 3600); };
root.tabIndex = 0;
root.setAttribute('role', 'slider');
root.setAttribute('aria-label', 'Forge flow machine. Arrow keys step through intention, goal, shipped, earned, hopeback. Space pauses or resumes the cycle.');
root.style.touchAction = 'pan-y';
let dragging = false;
const scrub = (e) => {
  const r = stage.getBoundingClientRect();
  target = Math.min(0.999, Math.max(0, (e.clientX - r.left) / r.width));
};
root.addEventListener('pointerdown', (e) => { dragging = true; root.setPointerCapture(e.pointerId); takeOver(); scrub(e); run(); });
root.addEventListener('pointermove', (e) => { if (dragging) { scrub(e); run(); } });
root.addEventListener('pointerup', () => { dragging = false; });
root.addEventListener('pointercancel', () => { dragging = false; });
const STOPS = [0.05, 0.26, 0.49, 0.71, 0.88];
root.addEventListener('keydown', (e) => {
  if (e.key === ' ') { e.preventDefault(); touring = !touring; lastTouch = clock; run(); return; }
  if (e.key === 'Home') { takeOver(); target = STOPS[0]; run(); return; }
  if (e.key === 'End') { takeOver(); target = STOPS[4]; run(); return; }
  if (e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') return;
  e.preventDefault(); takeOver();
  const dir = e.key === 'ArrowRight' ? 1 : -1;
  const cur = STOPS.reduce((best, s, i) => Math.abs(s - t) < Math.abs(STOPS[best] - t) ? i : best, 0);
  target = STOPS[Math.min(4, Math.max(0, cur + dir))];
  root.setAttribute('aria-valuetext', stageOf(target));
  run();
});
draw();
`;
// No plate chrome (operator, 24 Dec 2026): no Fig label, no title, no
// drag hint, no readout. The machine runs on its own and speaks alone.
const plate = (bodySvg) => K.plateHtml({
  fig: '', title: '', hint: '', readout: '', keys: [], body: bodySvg,
});
const MOBILE_CSS = `<style>
:root{color-scheme:light}
/* Transparent page: the hero card's tint shows through the isometric
   top corners instead of a white void. The svg fills the 3:2 frame
   height (meet), so the machine is never clipped. */
html,body{margin:0!important;height:100%!important;background:transparent!important;overflow:hidden!important}
.iso-plate-corners,.iso-legend{display:none}
.iso-page{width:100%!important;height:100%!important;margin:0!important}
.iso-figure{margin:0!important;height:100%!important}
.iso-plate{padding:0!important;height:100%!important;box-shadow:none!important;overflow:hidden!important;background:transparent!important}
.iso-plate .iso-svg{width:100%!important;height:100%!important;max-width:none!important;margin:0!important;display:block!important}
</style>`;
// Crop the plate svg to the machine's drawn bounds, expanded to 4:3 to
// match the hero frame aspect. Moving parts stay inside the base plate,
// which the static bounds already cover; pad keeps strokes off the edge.
const cropViewBox = (html) => {
  const pts = [];
  const svgOnly = html.slice(0, html.indexOf('</svg>'));
  for (const d of svgOnly.matchAll(/\bd="([^"]+)"/g)) {
    const nums = [...d[1].matchAll(/-?\d+\.?\d*/g)].map((m) => Number(m[0]));
    for (let i = 0; i + 1 < nums.length; i += 2) pts.push([nums[i], nums[i + 1]]);
  }
  const pad = 6, aspect = 4 / 3;
  let minX = Math.min(...pts.map((p) => p[0])) - pad;
  let maxX = Math.max(...pts.map((p) => p[0])) + pad;
  let minY = Math.min(...pts.map((p) => p[1])) - pad;
  let maxY = Math.max(...pts.map((p) => p[1])) + pad;
  let w = maxX - minX, h = maxY - minY;
  if (w / h < aspect) { const nw = h * aspect; minX -= (nw - w) / 2; w = nw; }
  else { const nh = w / aspect; minY -= (nh - h) / 2; h = nh; }
  const vb = [minX, minY, w, h].map((n) => n.toFixed(1)).join(' ');
  return html.replace(/viewBox="[^"]+"/, `viewBox="${vb}"`);
};
writeFileSync(new URL('../../../public/figures/forge-flow.html', import.meta.url),
  cropViewBox(K.pageHtml({ title: 'The Forge flow', theme: 'light', body: plate(svgDark), script: kitScript() + live, width: 820 })
    .replace('</head>', MOBILE_CSS + '</head>')));
writeFileSync(new URL('./forge-flow-dark.html', import.meta.url),
  K.pageHtml({ title: 'The Forge flow', body: plate(svgDark), script: kitScript() + live, width: 820 }));
writeFileSync(new URL('./forge-flow.svg', import.meta.url), svgLone);
console.log('parts', partCount, 'items', R.items.length);
A.auditOrExit(R, P);
