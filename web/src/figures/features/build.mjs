// Feature figures for the Forge landing: one anatomy object per feature.
// Run: node build.mjs  -> writes public/figures/<name>.svg, audits each.
// A figure with audit failures is reported and the process exits nonzero.
import { writeFileSync, mkdirSync } from 'node:fs';
import { buildFigure } from '../kit-figure.mjs';

const out = new URL('../../../public/figures/', import.meta.url);
mkdirSync(out, { recursive: true });

const figures = {};

// ---- skills: a card-catalog cabinet; one drawer open, its card pulled lit

figures.skills = () => buildFigure(
  'A card-catalog cabinet for Forge skills: rows of labeled drawers grouped by department, one drawer pulled open with its skill card standing lit, method and exit criteria on the card.',
  ({ slab, cyl, line, dots, K, P }) => {
    const cab = { x: -86, y: -46, w: 150, d: 52, r: 4 };
    slab('cabinet.body', cab, 28, 110, 'mid', 1);
    slab('cabinet.top', { x: -90, y: -50, w: 158, d: 60, r: 4 }, 138, 7, 'hi', 0.8);
    slab('cabinet.plinth', { x: -90, y: -50, w: 158, d: 60, r: 4 }, 20, 8, 'lo', 0.6);
    // drawer fronts: 4 cols x 4 rows on the front face (y = 6)
    for (let r = 0; r < 4; r++) for (let c = 0; c < 4; c++) {
      if (r === 1 && c === 2) continue; // the open one
      const x = -80 + c * 37, z = 34 + r * 26;
      slab('drawer.front', { x, y: 6, w: 32, d: 4, r: 2 }, z, 21, r % 2 ? 'hi' : 'mid', 0.4);
      slab('drawer.label', { x: x + 8, y: 10, w: 16, d: 2, r: 1 }, z + 12, 6, 'lo', 0.3);
      cyl('drawer.pull', x + 16, 13, 3, z + 4, 4, 'hi', 14);
    }
    // open drawer: tray sliding out toward viewer, card standing in it
    const dx = -80 + 2 * 37, dz = 34 + 26;
    slab('drawer.tray-floor', { x: dx, y: 6, w: 32, d: 46, r: 2 }, dz, 4, 'lo', 0.4);
    slab('drawer.tray-left', { x: dx, y: 6, w: 3, d: 42, r: 1 }, dz + 4, 12, 'mid', 0.3);
    slab('drawer.tray-right', { x: dx + 29, y: 6, w: 3, d: 42, r: 1 }, dz + 4, 12, 'mid', 0.3);
    slab('drawer.tray-front', { x: dx, y: 48, w: 32, d: 4, r: 2 }, dz, 21, 'hi', 0.4);
    cyl('drawer.pull-open', dx + 16, 55, 3, dz + 4, 4, 'hi', 14);
    for (let i = 0; i < 4; i++)
      slab('drawer.card', { x: dx + 5, y: 14 + i * 7, w: 22, d: 2, r: 1 }, dz + 4, 26 - i * 3, i === 3 ? 'lit' : 'hi', 0.3);
    line(K.lineOnTop([dx + 8, 38.5], [dx + 24, 38.5], dz + 24, P), 'hi', { free: 'end' });
    // on top: a stack of bound methods + reading lamp
    slab('book.1', { x: 74, y: -40, w: 34, d: 44, r: 3 }, 20, 9, 'mid', 0.6);
    slab('book.2', { x: 77, y: -37, w: 30, d: 40, r: 3 }, 29, 8, 'hi', 0.6);
    slab('book.3', { x: 80, y: -34, w: 26, d: 36, r: 3 }, 37, 8, 'mid', 0.6);
    line(K.sideSeam({ x: 80, y: -34, w: 26, d: 36, r: 3 }, 41, P, 4), 'faint');
    cyl('lamp.base', 90, 34, 12, 20, 6, 'lo', 24);
    cyl('lamp.stem', 90, 34, 3.5, 26, 52, 'mid', 16);
    cyl('lamp.shade', 90, 34, 16, 78, 14, 'hi', 32);
    dots(K.pointsAt([[90, 34, 92.4]], P), 2.2, 'hi');
  });

// ---- agents: three role desks, each with its three files and a lamp

figures.agents = () => buildFigure(
  'Three agent workstations for Forge agents: each desk carries a screen, a lamp, and the agent three files stacked beside it, soul, memory, and readme, with a routing post where the operator goal enters.',
  ({ slab, cyl, line, dots, K, P }) => {
    const desks = [-78, -8, 62];
    desks.forEach((x, i) => {
      slab('desk.top', { x: x - 30, y: -18, w: 60, d: 44, r: 4 }, 62, 6, 'hi', 0.7);
      for (const [lx, ly] of [[-26, -14], [22, -14], [-26, 18], [22, 18]])
        slab('desk.leg', { x: x + lx, y: ly, w: 5, d: 5, r: 1 }, 20, 42, 'lo', 0.3);
      // screen on a stand at the back of the desk
      cyl('screen.stand', x, -8, 4, 68, 16, 'lo', 16);
      slab('screen.body', { x: x - 24, y: -14, w: 48, d: 5, r: 3 }, 84, 36, i === 1 ? 'lit' : 'mid', 0.6);
      for (let r = 0; r < 4; r++)
        line(K.segment([x - 18, -8.6, 112 - r * 7], [x - 18 + 30 - r * 5, -8.6, 112 - r * 7], P), i === 1 ? 'hi' : 'hi', { free: 'end' });
      // keyboard + mug
      slab('desk.keyboard', { x: x - 18, y: 10, w: 36, d: 14, r: 2 }, 68, 3, 'mid', 0.4);
      dots(K.dotGrid(x - 11, 13, 8, 2, 4.4, 71.3, P), 1.1, 'lo');
      cyl('desk.mug', x + 25, 14, 5, 68, 9, 'hi', 20);
      // the three files stacked at the left of the desk
      slab('file.soul', { x: x - 29, y: -16, w: 20, d: 26, r: 2 }, 68, 4, 'hi', 0.4);
      slab('file.memory', { x: x - 28, y: -15, w: 19, d: 25, r: 2 }, 72, 4, 'mid', 0.4);
      slab('file.readme', { x: x - 27, y: -14, w: 18, d: 24, r: 2 }, 76, 4, 'lo', 0.4);
      // chair
      slab('chair.seat', { x: x - 14, y: 34, w: 28, d: 24, r: 4 }, 44, 5, 'mid', 0.6);
      slab('chair.back', { x: x - 14, y: 54, w: 28, d: 5, r: 3 }, 49, 34, 'mid', 0.6);
      cyl('chair.post', x, 46, 4, 26, 18, 'lo', 16);
      cyl('chair.base', x, 46, 15, 20, 6, 'lo', 28);
    });
    // routing post behind: the goal enters here and is dispatched
    cyl('router.post', -8, -52, 6, 28, 110, 'mid', 22);
    cyl('router.foot', -8, -52, 14, 20, 8, 'lo', 28);
    slab('router.head', { x: -30, y: -60, w: 44, d: 16, r: 4 }, 138, 18, 'hi', 0.8);
    dots(K.pointsAt([[-22, -43.6, 147], [-8, -43.6, 147], [6, -43.6, 147]], P), 2.4, 'hi');
  }, { baseW: 252, baseD: 160 });

// ---- commands: a dispatch console, one lever pulled

figures.commands = () => buildFigure(
  'A dispatch console for Forge commands: a row of labeled levers and buttons on a sloped panel, one lever pulled lit, cables running from the console to the agents it starts.',
  ({ slab, cyl, ball, line, dots, wire, draw, K, P }) => {
    slab('console.body', { x: -92, y: -34, w: 184, d: 74, r: 6 }, 20, 44, 'mid', 1);
    const panel = slab('console.panel', { x: -88, y: -30, w: 176, d: 66, r: 5 }, 64, 8, 'hi', 0.8);
    slab('console.rail', { x: -92, y: 40, w: 184, d: 8, r: 3 }, 20, 16, 'lo', 0.5);
    // five levers in slots; the middle one is pulled toward the operator
    const leverX = [-68, -34, 0, 34, 68];
    leverX.forEach((x, i) => {
      slab('lever.slot', { x: x - 6, y: -22, w: 12, d: 34, r: 3 }, 72, 3, 'lo', 0.4);
      const pulled = i === 2;
      const topY = pulled ? 2 : -16, topZ = pulled ? 108 : 116;
      cyl('lever.pivot', x, -6, 6, 75, 7, 'mid', 20);
      wire(panel, [x, -6, 80], [x, topY, topZ], pulled ? 'lit' : 'hi');
      ball('lever.knob', [x, topY, topZ + 7], 8, pulled ? 'lit' : 'hi');
      slab('lever.label', { x: x - 11, y: 16, w: 22, d: 10, r: 2 }, 72, 3, 'lo', 0.3);
      line(K.lineOnTop([x - 7, 21], [x + 7 - (i % 3) * 3, 21], 75.3, P), 'hi', { free: 'end' });
    });
    // button row + indicator lamps along the back
    for (let i = 0; i < 8; i++) {
      cyl('button', -77 + i * 22, 30, 6, 72, 6, i === 3 ? 'hi' : 'mid', 22);
    }
    slab('lamp.strip', { x: -84, y: -32, w: 168, d: 6, r: 2 }, 72, 10, 'lo', 0.4);
    dots(K.pointsAt(leverX.map((x) => [x, -28.6, 77]), P), 2.2, 'hi');
    // cables out the back to three junction boxes
    for (const x of [-60, 0, 60]) {
      slab('junction', { x: x - 14, y: -66, w: 28, d: 18, r: 3 }, 20, 22, 'mid', 0.6);
      cyl('junction.port', x, -56, 5, 42, 7, 'hi', 18);
      wire(panel, [x, -34, 52], [x, -56, 49], 'mid');
    }
  });

// ---- scaffold: a building frame on a fresh plot

figures.scaffold = () => buildFigure(
  'A building frame on a fresh plot for the Forge scaffold: foundation, columns and beams for two floors, department bays marked on the slab, a blueprint roll, structure ready before any work starts.',
  ({ slab, cyl, line, dots, wire, K, P }) => {
    const plot = slab('plot.slab', { x: -96, y: -58, w: 192, d: 116, r: 5 }, 20, 7, 'lo', 0.6);
    // department bay lines on the foundation
    for (let i = 1; i < 4; i++)
      line(K.lineOnTop([-96 + i * 48, -52], [-96 + i * 48, 52], 27.3, P), 'mid', { free: 'end' });
    line(K.lineOnTop([-90, 0], [90, 0], 27.3, P), 'mid', { free: 'end' });
    // columns: 4 x 3 grid, two floors
    const colsX = [-84, -28, 28, 84], colsY = [-44, 0, 44];
    for (const x of colsX) for (const y of colsY) {
      slab('column.foot', { x: x - 7, y: y - 7, w: 14, d: 14, r: 2 }, 27, 6, 'mid', 0.4);
      slab('column', { x: x - 4, y: y - 4, w: 8, d: 8, r: 1 }, 33, 96, 'hi', 0.3);
    }
    // floor beams + slab edges at two levels
    for (const z of [78, 129]) {
      for (const y of colsY) for (let i = 0; i < 3; i++)
        slab('beam.x', { x: colsX[i] + 4, y: y - 4, w: colsX[i + 1] - colsX[i] - 8, d: 8, r: 1 }, z, 7, 'mid', 0.3);
      for (const x of colsX) for (let i = 0; i < 2; i++)
        slab('beam.y', { x: x - 4, y: colsY[i] + 4, w: 8, d: colsY[i + 1] - colsY[i] - 8, r: 1 }, z, 7, 'mid', 0.3);
    }
    slab('floor.plate', { x: -80, y: -40, w: 48, d: 36, r: 3 }, 85, 5, 'hi', 0.5);
    // one bay already walled: the .agents layout
    slab('bay.wall-back', { x: -80, y: -48, w: 48, d: 4, r: 1 }, 90, 39, 'mid', 0.3);
    slab('bay.wall-side', { x: -86, y: -40, w: 4, d: 36, r: 1 }, 90, 39, 'mid', 0.3);
    for (let i = 0; i < 3; i++)
      slab('bay.shelf', { x: -78, y: -42, w: 40, d: 10, r: 2 }, 98 + i * 11, 3, 'lo', 0.3);
    // blueprint roll + level tool on the slab front
    cyl('blueprint.roll', 52, 52, 7, 27, 34, 'hi', 24);
    cyl('blueprint.core', 52, 52, 3, 61, 4, 'lo', 16);
    slab('level.tool', { x: -20, y: 50, w: 52, d: 9, r: 2 }, 27, 6, 'lit', 0.4);
    dots(K.pointsAt([[6, 54.5, 33.4]], P), 2, 'hi');
    // corner stakes with string
    for (const [x, y] of [[-104, -66], [104, -66], [-104, 66], [104, 66]])
      cyl('stake', x, y, 3, 20, 26, 'mid', 14);
    wire(plot, [-104, -66, 44], [104, -66, 44], 'faint', { free: 'end' });
    wire(plot, [-104, 66, 44], [104, 66, 44], 'faint', { free: 'end' });
  }, { baseW: 252, baseD: 168, top: 150 });

// ---- cli: a workbench machine with subcommand drawers and a crank

figures.cli = () => buildFigure(
  'A bench machine for the forge-anything CLI: subcommand drawers down the front, a terminal screen on top showing the prompt, a crank and a gauge, one binary that scaffolds, serves, checks, and upgrades itself.',
  ({ slab, cyl, ball, line, dots, draw, K, P }) => {
    slab('machine.body', { x: -78, y: -40, w: 140, d: 72, r: 6 }, 20, 72, 'mid', 1);
    slab('machine.top', { x: -82, y: -44, w: 148, d: 80, r: 6 }, 92, 7, 'hi', 0.8);
    // subcommand drawers, two columns
    const subs = 6;
    for (let i = 0; i < subs; i++) {
      const c = i % 2, r = Math.floor(i / 2);
      const x = -70 + c * 66, z = 30 + r * 20;
      const front = slab('drawer.front', { x, y: 32, w: 58, d: 4, r: 2 }, z, 16, i === 0 ? 'lit' : 'hi', 0.4);
      slab('drawer.handle', { x: x + 20, y: 36, w: 18, d: 3, r: 1 }, z + 6, 4, 'lo', 0.3);
      draw(front, K.segment([x + 7, 36.4, z + 11], [x + 7 + 22 - (i % 3) * 5, 36.4, z + 11], P), 'mid', { free: 'end' });
    }
    // terminal screen on top
    cyl('screen.stand', -30, -18, 5, 99, 14, 'lo', 18);
    slab('screen.body', { x: -72, y: -26, w: 84, d: 6, r: 4 }, 113, 52, 'mid', 0.7);
    slab('screen.face', { x: -66, y: -20, w: 72, d: 2, r: 2 }, 119, 40, 'lo', 0.3);
    for (let r = 0; r < 5; r++)
      line(K.segment([-60, -17.6, 150 - r * 8], [-60 + 44 - (r % 3) * 11, -17.6, 150 - r * 8], P), r === 0 ? 'hi' : 'hi', { free: 'end' });
    dots(K.pointsAt([[-60, -17.6, 118]], P), 1.8, 'hi');
    // crank on the right side + flywheel
    cyl('flywheel', 88, -14, 20, 44, 8, 'hi', 40);
    line(K.ring(88, -14, 13, 52.3, P, 32), 'mid');
    dots(K.pointsAt([[88, -14, 52.4]], P), 3, 'hi');
    cyl('crank.post', 100, 22, 4, 20, 34, 'mid', 16);
    ball('crank.knob', [100, 22, 62], 8, 'hi');
    // gauge + oil can + spare binary crate
    cyl('gauge.stand', 44, 24, 4, 99, 20, 'lo', 16);
    cyl('gauge.case', 44, 24, 17, 119, 7, 'hi', 36);
    line(K.radialTicks(44, 24, 12, 9, 4, 126.3, [3, 5], P, Math.PI * 0.75, Math.PI * 1.5), 'mid');
    dots(K.pointsAt([[44, 24, 126.4]], P), 2.4, 'hi');
    slab('crate', { x: 66, y: 34, w: 40, d: 30, r: 3 }, 20, 26, 'mid', 0.6);
    slab('crate.lid', { x: 64, y: 32, w: 44, d: 34, r: 3 }, 46, 5, 'hi', 0.5);
    line(K.sideSeam({ x: 66, y: 34, w: 40, d: 30, r: 3 }, 33, P, 4), 'faint');
  }, { top: 176 });

// ---- mcp: a manifold hub, pipes to every harness port

figures.mcp = () => buildFigure(
  'A manifold hub for the Forge MCP server: one central chamber with pipes running out to port sockets on every side, valves and a pressure gauge, the same tools reaching any harness or chatbot that connects.',
  ({ slab, cyl, ball, line, dots, wire, draw, plate, K, P }) => {
    cyl('hub.base', 0, 0, 34, 20, 10, 'lo', 40);
    const hub = cyl('hub.body', 0, 0, 27, 30, 32, 'mid', 40);
    cyl('hub.collar', 0, 0, 31, 62, 9, 'hi', 40);
    cyl('hub.upper', 0, 0, 27, 71, 21, 'mid', 40);
    cyl('hub.cap', 0, 0, 20, 92, 12, 'hi', 36);
    ball('hub.dome', [0, 0, 116], 12, 'lit');
    draw(hub, K.ring(0, 0, 27, 46, P, 40), 'faint');
    hub.svg += K.dotsSvg(K.pointsAt([[0, 27.4, 76]], P), { size: 2.6, tone: 'hi' });
    // six ports around the hub, each a socket block with a pipe home
    const ports = [[-88, -44], [-92, 18], [-52, 56], [52, 56], [84, 18], [80, -44]];
    ports.forEach(([x, y], i) => {
      slab('port.block', { x: x - 17, y: y - 14, w: 34, d: 28, r: 4 }, 20, 30, i === 2 ? 'hi' : 'mid', 0.7);
      cyl('port.socket', x, y, 10, 50, 9, 'hi', 28);
      cyl('port.hole', x, y, 5.5, 59, 3, 'lo', 20);
      dots(K.pointsAt([[x, y, 62.4]], P), 1.8, 'hi');
      // pipe: from hub wall to the socket, two segments with an elbow post
      const mx = x * 0.55, my = y * 0.55;
      cyl('pipe.post', mx, my, 4, 20, 44, 'lo', 16);
      wire(plate, [x * 0.3, y * 0.3, 72], [mx, my, 64], 'mid');
      wire(plate, [mx, my, 64], [x, y, 59], i === 2 ? 'hi' : 'mid');
      // valve wheel beside each port
      cyl('valve.stem', x + 27, y + 12, 3, 20, 22, 'lo', 14);
      cyl('valve.wheel', x + 27, y + 12, 9, 42, 4, 'hi', 26);
      line(K.ring(x + 27, y + 12, 5.5, 46.3, P, 22), 'mid');
    });
    // pressure gauge on a stalk, front
    cyl('gauge.stalk', 0, 58, 4, 20, 40, 'lo', 16);
    cyl('gauge.case', 0, 58, 18, 60, 8, 'hi', 38);
    line(K.radialTicks(0, 58, 13, 11, 5, 68.3, [3.5, 6], P, Math.PI * 0.75, Math.PI * 1.5), 'mid');
    dots(K.pointsAt([[0, 58, 68.4]], P), 2.6, 'hi');
  }, { baseW: 264, baseD: 176, top: 140 });

// ---- chatbot: a plain chat bubble that gains tool arms through one socket

figures.chatbot = () => buildFigure(
  'A plain chatbot that becomes agentic: a rounded chat bubble on a stand, one MCP socket plugged into its side, and tool arms reaching out to a file, a shell terminal, and a browser window.',
  ({ slab, cyl, ball, line, dots, wire, plate, K, P }) => {
    // the bubble: rounded body + tail
    const bubble = slab('bubble.body', { x: -58, y: -30, w: 96, d: 26, r: 14 }, 66, 74, 'hi', 1.2);
    slab('bubble.tail', { x: -44, y: -16, w: 22, d: 14, r: 5 }, 48, 18, 'hi', 0.8);
    cyl('bubble.stand', -10, -17, 6, 27, 21, 'lo', 20);
    cyl('bubble.foot', -10, -17, 18, 20, 7, 'lo', 32);
    // chat lines inside the bubble
    for (let r = 0; r < 4; r++) {
      const w = [58, 44, 64, 34][r];
      slab('chat.line', { x: -46, y: -3, w, d: 3, r: 2 }, 122 - r * 15, 7, r === 3 ? 'lit' : 'mid', 0.4);
    }
    dots(K.pointsAt([[-40, 0.4, 74], [-28, 0.4, 74], [-16, 0.4, 74]], P), 2.2, 'mid');
    // the socket on its right side, cable down to the MCP plug box
    cyl('socket.ring', 50, -17, 11, 92, 10, 'mid', 28);
    cyl('socket.core', 50, -17, 6, 102, 5, 'hi', 20);
    const plug = slab('plug.box', { x: 62, y: -34, w: 44, d: 36, r: 5 }, 20, 30, 'mid', 0.7);
    line(K.sideSeam({ x: 62, y: -34, w: 44, d: 36, r: 5 }, 35, P, 4), 'faint');
    dots(K.pointsAt([[72, 2.4, 42], [84, 2.4, 42], [96, 2.4, 42]], P), 2, 'hi');
    cyl('plug.post', 84, -16, 6, 50, 26, 'hi', 20);
    wire(plate, [50, -17, 107], [84, -16, 76], 'hi');
    // tool arms from the plug box: file, terminal, browser
    slab('tool.file', { x: 58, y: 30, w: 34, d: 6, r: 2 }, 20, 46, 'hi', 0.5);
    for (let r = 0; r < 4; r++)
      line(K.segment([64, 36.4, 58 - r * 9], [64 + 20 - (r % 2) * 6, 36.4, 58 - r * 9], P), 'mid', { free: 'end' });
    const terminal = slab('tool.terminal', { x: -104, y: 26, w: 52, d: 34, r: 4 }, 20, 30, 'mid', 0.7);
    slab('tool.terminal-face', { x: -98, y: 56, w: 40, d: 3, r: 2 }, 28, 18, 'lo', 0.3);
    line(K.segment([-92, 59.4, 40], [-70, 59.4, 40], P), 'hi', { free: 'end' });
    line(K.segment([-92, 59.4, 33], [-80, 59.4, 33], P), 'hi', { free: 'end' });
    wire(plate, [-52, 43, 50], [-30, 10, 84], 'mid');
    const toolBrowser = slab('tool.browser', { x: 8, y: 34, w: 46, d: 6, r: 3 }, 20, 40, 'mid', 0.6);
    slab('tool.browser-bar', { x: 12, y: 40, w: 38, d: 3, r: 2 }, 50, 7, 'hi', 0.3);
    dots(K.pointsAt([[17, 43.4, 53.5], [24, 43.4, 53.5], [31, 43.4, 53.5]], P), 1.7, 'hi');
    wire(plate, [31, 37, 60], [40, 4, 88], 'mid');
  }, { baseW: 252, baseD: 160, top: 152 });

// ---- computer-use: the real desktop, cursor arm, narration speaker

figures.desktop = () => buildFigure(
  'A desktop workstation for Forge computer use: a monitor showing the real screen, a cursor arm reaching to a button, keyboard and mouse on the desk, and a narration speaker that says each step out loud.',
  ({ slab, cyl, ball, line, dots, K, P }) => {
    slab('desk.top', { x: -96, y: -30, w: 192, d: 84, r: 6 }, 56, 7, 'hi', 0.8);
    for (const [lx, ly] of [[-88, -22], [80, -22], [-88, 40], [80, 40]])
      slab('desk.leg', { x: lx, y: ly, w: 7, d: 7, r: 2 }, 20, 36, 'lo', 0.4);
    // monitor with window chrome + a button the cursor is on
    cyl('monitor.stand', -18, -12, 6, 68, 13, 'lo', 20);
    slab('monitor.foot', { x: -44, y: -24, w: 52, d: 26, r: 4 }, 63, 5, 'lo', 0.5);
    slab('monitor.body', { x: -78, y: -20, w: 120, d: 7, r: 5 }, 81, 76, 'mid', 0.8);
    slab('monitor.face', { x: -70, y: -13, w: 104, d: 3, r: 3 }, 89, 60, 'lo', 0.3);
    slab('window.bar', { x: -70, y: -10, w: 104, d: 2, r: 2 }, 139, 10, 'hi', 0.3);
    dots(K.pointsAt([[-62, -7.6, 144], [-52, -7.6, 144], [-42, -7.6, 144]], P), 2, 'mid');
    for (let r = 0; r < 3; r++)
      line(K.segment([-60, -9.6, 128 - r * 11], [-60 + 52 - r * 12, -9.6, 128 - r * 11], P), 'hi', { free: 'end' });
    slab('window.button', { x: -6, y: -10, w: 34, d: 3, r: 3 }, 96, 15, 'lit', 0.5);
    // cursor arrow resting on the button
    slab('cursor.shaft', { x: 8, y: -6, w: 5, d: 4, r: 1 }, 104, 22, 'hi', 0.3);
    ball('cursor.tip', [10.5, -4, 128], 5, 'hi');
    // keyboard + mouse
    slab('keyboard', { x: -66, y: 16, w: 96, d: 34, r: 4 }, 63, 6, 'mid', 0.6);
    dots(K.dotGrid(-56, 22, 11, 3, 8, 69.3, P), 1.5, 'lo');
    slab('mouse', { x: 46, y: 20, w: 24, d: 36, r: 10 }, 63, 10, 'hi', 0.8);
    line(K.lineOnTop([58, 24], [58, 40], 73.3, P), 'mid', { free: 'end' });
    // narration speaker on the right, sound arcs
    const speaker = slab('speaker.body', { x: 66, y: -28, w: 34, d: 30, r: 5 }, 63, 52, 'mid', 0.8);
    cyl('speaker.cone', 83, -13, 11, 92, 5, 'lo', 30);
    cyl('speaker.dome', 83, -13, 5, 97, 4, 'hi', 20);
    cyl('speaker.tweeter', 83, -13, 4, 108, 4, 'hi', 18);
    speaker.svg += K.dotsSvg(K.dotGrid(74, 2.4, 4, 2, 6, 70, P), { size: 1.2, tone: 'lo' });
    // phone showing /desktop, front left
    slab('phone', { x: -98, y: 22, w: 26, d: 6, r: 4 }, 63, 48, 'hi', 0.6);
    slab('phone.face', { x: -94, y: 28, w: 18, d: 2, r: 2 }, 70, 36, 'lo', 0.3);
    line(K.segment([-90, 30.4, 98], [-80, 30.4, 98], P), 'hi', { free: 'end' });
    dots(K.pointsAt([[-85, 30.4, 66]], P), 1.6, 'mid');
  }, { baseW: 252, baseD: 160, top: 168 });

// ---- browser: a visible browser window, persistent profile vault

figures.browser = () => buildFigure(
  'A browser window machine for Forge browser tools: tabs and an address bar on a standing window, a profile vault cylinder beside it so a login done once survives, and a screenshot frame leaning at its foot.',
  ({ slab, cyl, line, dots, wire, draw, K, P }) => {
    const win = slab('window.body', { x: -92, y: -34, w: 140, d: 8, r: 6 }, 44, 104, 'mid', 0.9);
    const face = slab('window.face', { x: -84, y: -26, w: 124, d: 3, r: 4 }, 54, 84, 'lo', 0.3);
    // tab strip + tabs
    slab('window.tabs', { x: -84, y: -23, w: 124, d: 3, r: 2 }, 128, 10, 'hi', 0.3);
    for (let i = 0; i < 3; i++)
      slab('tab', { x: -78 + i * 38, y: -20, w: 32, d: 3, r: 3 }, 130, 12, i === 0 ? 'lit' : 'mid', 0.4);
    // address bar with lock
    const addr = slab('address.bar', { x: -78, y: -20, w: 112, d: 3, r: 4 }, 112, 11, 'hi', 0.4);
    draw(addr, K.segment([-58, -16.6, 117.5], [18, -16.6, 117.5], P), 'mid', { free: 'end' });
    cyl('address.lock', -68, -12, 4, 115, 6, 'hi', 18);
    // page content blocks
    slab('page.hero', { x: -78, y: -20, w: 70, d: 3, r: 3 }, 84, 22, 'mid', 0.4);
    for (let r = 0; r < 3; r++)
      draw(face, K.segment([-72, -16.6, 76 - r * 8], [-72 + 88 - r * 18, -16.6, 76 - r * 8], P), 'hi', { free: 'end' });
    slab('page.cta', { x: -78, y: -20, w: 34, d: 3, r: 4 }, 56, 11, 'hi', 0.4);
    // window feet
    for (const x of [-70, 20]) slab('window.foot', { x: x - 8, y: -44, w: 16, d: 30, r: 3 }, 20, 24, 'lo', 0.5);
    // profile vault: cylinder with combination dial + key
    const vault = cyl('vault.body', 78, -18, 30, 20, 78, 'mid', 40);
    cyl('vault.rim', 78, -18, 33, 98, 8, 'hi', 40);
    cyl('vault.lid', 78, -18, 26, 106, 8, 'hi', 36);
    slab('vault.dial', { x: 64, y: 12, w: 28, d: 5, r: 4 }, 52, 28, 'hi', 0.6);
    draw(vault, K.segment([70, 17.4, 66], [86, 17.4, 66], P), 'mid', { free: 'end' });
    vault.svg += K.dotsSvg(K.pointsAt([[78, 17.4, 66]], P), { size: 2.4, tone: 'hi' });
    draw(vault, K.ring(78, -18, 30, 52, P, 40), 'faint');
    wire(win, [48, -30, 96], [58, -26, 92], 'mid');
    // screenshot frame leaning at the foot
    slab('shot.frame', { x: -30, y: 34, w: 62, d: 5, r: 3 }, 20, 44, 'hi', 0.5);
    slab('shot.face', { x: -24, y: 39, w: 50, d: 2, r: 2 }, 26, 32, 'lo', 0.3);
    line(K.segment([-18, 41.4, 50], [14, 41.4, 50], P), 'hi', { free: 'end' });
    line(K.segment([-18, 41.4, 40], [4, 41.4, 40], P), 'hi', { free: 'end' });
    cyl('shot.pin', 1, 30, 4, 64, 8, 'mid', 16);
  }, { baseW: 252, baseD: 160, top: 160 });

// ---- memory: an archive cabinet, snapshot camera, search lens

figures.memory = () => buildFigure(
  'An archive cabinet for Forge memory: curated drawers, a snapshot camera that freezes state, a search lens over the record of every tool call, so what one session learned the next session can find.',
  ({ slab, cyl, ball, line, dots, wire, K, P }) => {
    const cabinet = slab('cabinet.body', { x: -88, y: -44, w: 104, d: 56, r: 5 }, 20, 128, 'mid', 1);
    slab('cabinet.top', { x: -92, y: -48, w: 112, d: 64, r: 5 }, 148, 7, 'hi', 0.8);
    for (let r = 0; r < 5; r++) {
      const z = 30 + r * 24;
      slab('drawer.front', { x: -80, y: 12, w: 88, d: 4, r: 2 }, z, 19, r === 2 ? 'lit' : 'hi', 0.4);
      slab('drawer.handle', { x: -48, y: 16, w: 24, d: 3, r: 1 }, z + 7, 4, 'lo', 0.3);
      slab('drawer.label', { x: -74, y: 16, w: 18, d: 2, r: 1 }, z + 11, 6, 'lo', 0.3);
    }
    // snapshot camera on a tripod, aimed at the cabinet
    const cam = slab('camera.body', { x: 44, y: 18, w: 52, d: 30, r: 5 }, 92, 34, 'mid', 0.8);
    cyl('camera.lens', 70, 12, 13, 100, 10, 'hi', 32);
    cyl('camera.glass', 70, 12, 8, 110, 4, 'hi', 26);
    cyl('camera.dial', 56, 33, 6, 126, 6, 'hi', 22);
    cam.svg += K.dotsSvg(K.pointsAt([[88, 48.4, 118]], P), { size: 2.2, tone: 'hi' });
    for (const [lx, ly] of [[52, 26], [88, 26], [70, 52]])
      wire(cabinet, [70, 33, 92], [lx, ly, 22], 'mid');
    cyl('tripod.head', 70, 33, 7, 84, 9, 'lo', 22);
    // search lens leaning on the cabinet front + index cards spilling
    cyl('lens.ring', 34, 44, 20, 20, 6, 'hi', 38);
    cyl('lens.glass', 34, 44, 15, 26, 3, 'lo', 32);
    slab('lens.handle', { x: 48, y: 52, w: 30, d: 9, r: 4 }, 20, 7, 'mid', 0.5);
    for (let i = 0; i < 3; i++)
      slab('index.card', { x: -70 + i * 26, y: 44 - i * 4, w: 40, d: 26, r: 2 }, 20 + i * 3, 3, i === 1 ? 'hi' : 'hi', 0.4);
    // bound session log on top of the cabinet
    slab('log.book', { x: -72, y: -36, w: 56, d: 40, r: 3 }, 155, 10, 'hi', 0.6);
    line(K.sideSeam({ x: -72, y: -36, w: 56, d: 40, r: 3 }, 160, P, 4), 'faint');
    ball('log.marker', [-30, -16, 170], 5, 'hi');
  }, { top: 182 });

// ---- security: approval gate, stamp press, key, undo lever

figures.security = () => buildFigure(
  'An approval gate for Forge security: a turnstile that only opens on the operator stamp, a policy plate, a key in its lock, and an undo lever that reverses an action byte for byte.',
  ({ slab, cyl, ball, line, dots, wire, plate, K, P }) => {
    // gate frame: two posts + lintel + lamp
    for (const x of [-64, 64]) {
      const post = slab('gate.post', { x: x - 9, y: -20, w: 18, d: 18, r: 4 }, 29, 103, 'mid', 0.8);
      slab('gate.foot', { x: x - 15, y: -26, w: 30, d: 30, r: 4 }, 20, 9, 'lo', 0.5);
      post.svg += K.dotsSvg(K.pointsAt([[x, -1, 118]], P), { size: 2.4, tone: 'hi' });
    }
    const lintel = slab('gate.lintel', { x: -82, y: -24, w: 164, d: 26, r: 5 }, 132, 16, 'hi', 0.9);
    cyl('gate.lamp-stem', 0, -11, 3.5, 118, 14, 'lo', 16);
    ball('gate.lamp', [0, -11, 110], 9, 'hi');
    // turnstile: hub + three arms, one arm lit at the operator side
    cyl('turnstile.hub', 0, -11, 10, 20, 62, 'mid', 28);
    cyl('turnstile.cap', 0, -11, 13, 82, 7, 'hi', 30);
    for (const [dx, dy] of [[46, 0], [-23, 40], [-23, -40]]) {
      wire(plate, [0, -11, 74], [dx, -11 + dy, 74], dy > 0 ? 'hi' : 'hi');
      ball('turnstile.knob', [dx, -11 + dy, 74], 6, dy > 0 ? 'hi' : 'hi');
    }
    // stamp press on the right: approval is a physical act
    slab('press.base', { x: 78, y: 22, w: 44, d: 40, r: 4 }, 20, 10, 'lo', 0.6);
    slab('press.doc', { x: 84, y: 28, w: 32, d: 28, r: 2 }, 30, 3, 'hi', 0.3);
    cyl('press.post', 110, 28, 5, 33, 49, 'mid', 20);
    slab('press.arm', { x: 84, y: 24, w: 36, d: 12, r: 3 }, 82, 9, 'mid', 0.6);
    cyl('press.stamp', 92, 42, 11, 56, 14, 'lit', 30);
    cyl('press.handle', 92, 42, 5, 70, 12, 'hi', 20);
    ball('press.knob', [92, 42, 88], 7, 'hi');
    // policy plate + key on the left
    slab('policy.plate', { x: -112, y: 18, w: 46, d: 6, r: 3 }, 44, 58, 'hi', 0.6);
    for (let r = 0; r < 5; r++)
      line(K.segment([-104, 24.4, 92 - r * 10], [-104 + 30 - (r % 3) * 7, 24.4, 92 - r * 10], P), 'mid', { free: 'end' });
    slab('policy.stand', { x: -104, y: 8, w: 30, d: 26, r: 3 }, 20, 24, 'lo', 0.5);
    cyl('key.ring', -89, 44, 10, 20, 5, 'hi', 30);
    slab('key.shaft', { x: -79, y: 40, w: 34, d: 7, r: 3 }, 20, 5, 'hi', 0.4);
    slab('key.tooth', { x: -52, y: 47, w: 7, d: 10, r: 2 }, 20, 5, 'hi', 0.3);
    // undo lever, front center
    const undo = slab('undo.base', { x: -26, y: 48, w: 52, d: 22, r: 4 }, 20, 12, 'mid', 0.6);
    cyl('undo.pivot', 0, 59, 7, 32, 9, 'hi', 24);
    wire(plate, [0, 59, 40], [-20, 59, 78], 'hi');
    ball('undo.knob', [-22, 59, 84], 8, 'hi');
    undo.svg += K.dotsSvg(K.pointsAt([[16, 70.4, 27]], P), { size: 2.2, tone: 'hi' });
  }, { baseW: 264, baseD: 168, top: 160 });

// ---- departments: a tower of seventeen floors

figures.departments = () => buildFigure(
  'A tower of seventeen floors for the Forge departments: executive at the top, engineering one floor among many, every floor with its lead and its audit template, the whole company and life under one roof.',
  ({ slab, cyl, ball, line, dots, K, P }) => {
    slab('tower.plinth', { x: -72, y: -52, w: 144, d: 104, r: 6 }, 20, 9, 'lo', 0.7);
    // 6 visible slabs standing for the 17 floors, window grids on the front
    const floors = 6;
    for (let f = 0; f < floors; f++) {
      const z = 29 + f * 24, inset = f * 3;
      slab('floor.body', { x: -62 + inset, y: -44 + inset * 0.6, w: 124 - inset * 2, d: 88 - inset * 1.2, r: 4 }, z, 20, f === 2 ? 'lit' : 'mid', 0.7);
      slab('floor.band', { x: -65 + inset, y: -47 + inset * 0.6, w: 130 - inset * 2, d: 94 - inset * 1.2, r: 4 }, z + 20, 4, 'hi', 0.5);
      const frontY = 44 - inset * 0.6;
      for (let wI = 0; wI < 6; wI++)
        slab('floor.window', { x: -52 + inset + wI * 19, y: frontY, w: 12, d: 3, r: 2 }, z + 6, 10, (f + wI) % 4 === 0 ? 'hi' : 'lo', 0.3);
    }
    // roof: executive floor sign plate + antenna + water tank
    slab('roof.plate', { x: -40, y: -30, w: 80, d: 8, r: 3 }, 176, 16, 'hi', 0.6);
    line(K.segment([-30, -21.6, 184], [22, -21.6, 184], P), 'hi', { free: 'end' });
    cyl('roof.antenna', 44, -30, 3, 173, 44, 'mid', 14);
    ball('roof.beacon', [44, -30, 222], 5, 'hi');
    cyl('roof.tank', -48, 24, 14, 173, 22, 'mid', 30);
    cyl('roof.tank-lid', -48, 24, 15, 195, 5, 'hi', 30);
    // entrance + audit template crates at the foot
    slab('entrance', { x: -18, y: 44, w: 36, d: 5, r: 3 }, 29, 18, 'lo', 0.4);
    slab('entrance.canopy', { x: -24, y: 44, w: 48, d: 18, r: 3 }, 43, 4, 'hi', 0.5);
    for (let i = 0; i < 3; i++)
      slab('template.crate', { x: 78, y: 18 + i * 2, w: 36, d: 28, r: 3 }, 20 + i * 17, 15, i === 2 ? 'hi' : 'mid', 0.6);
    line(K.sideSeam({ x: 78, y: 22, w: 36, d: 28, r: 3 }, 62, P, 4), 'faint');
    // small trees: life department is in the building too
    for (const [x, y] of [[-96, 44], [96, -44]]) {
      cyl('tree.trunk', x, y, 4, 20, 25, 'lo', 16);
      ball('tree.crown', [x, y, 62], 17, 'mid');
      ball('tree.crown-top', [x, y, 90], 11, 'hi');
    }
  }, { baseW: 264, baseD: 176, top: 232 });

// ---- plugins: a plug board, one socket per harness

figures.plugins = () => buildFigure(
  'A plug board for the Forge harness plugins: eight sockets in a panel, plugs seated with cables running down to the machine each harness already runs, everything installs via plugin with no manual setup.',
  ({ slab, cyl, line, dots, wire, plate, K, P }) => {
    const board = slab('board.body', { x: -104, y: -30, w: 208, d: 14, r: 6 }, 52, 96, 'mid', 0.9);
    for (const x of [-84, 84]) slab('board.leg', { x: x - 8, y: -40, w: 16, d: 34, r: 3 }, 20, 32, 'lo', 0.5);
    // 8 sockets, 4 x 2; plugs seated in six, two waiting
    let idx = 0;
    for (let r = 0; r < 2; r++) for (let c = 0; c < 4; c++, idx++) {
      const x = -72 + c * 48, z = 108 - r * 38;
      cyl('socket.ring', x, -2, 13, z, 8, 'hi', 30);
      cyl('socket.hole', x, -2, 7, z + 8, 3, 'lo', 22);
      dots(K.pointsAt([[x, -2, z + 11.4]], P), 1.8, idx === 0 ? 'lit' : 'mid');
      slab('socket.label', { x: x - 14, y: -13, w: 28, d: 3, r: 2 }, z - 14, 7, 'hi', 0.3);
      if (idx < 6) {
        cyl('plug.body', x, 20, 9, z + 1, 12, idx === 0 ? 'lit' : 'mid', 26);
        wire(plate, [x, 28, z + 6], [x - 10 + (idx % 3) * 10, 44, 34], idx === 0 ? 'hi' : 'mid');
      }
    }
    // the machines below that the cables feed
    for (let i = 0; i < 3; i++) {
      const x = -72 + i * 72;
      slab('machine', { x: x - 26, y: 36, w: 52, d: 36, r: 5 }, 20, 26, i === 0 ? 'hi' : 'mid', 0.7);
      line(K.sideSeam({ x: x - 26, y: 36, w: 52, d: 36, r: 5 }, 33, P, 4), 'faint');
      slab('machine.face', { x: x - 18, y: 68, w: 36, d: 3, r: 2 }, 27, 13, 'lo', 0.3);
      dots(K.pointsAt([[x - 10, 71.4, 33.5], [x, 71.4, 33.5], [x + 10, 71.4, 33.5]], P), 1.8, i === 0 ? 'hi' : 'hi');
    }
    // spare plugs in a tray
    slab('tray', { x: 62, y: -72, w: 48, d: 30, r: 4 }, 20, 8, 'lo', 0.5);
    cyl('spare.plug', 78, -57, 8, 28, 12, 'hi', 24);
    cyl('spare.plug', 96, -57, 8, 28, 12, 'mid', 24);
  }, { baseW: 264, baseD: 176, top: 160 });

// ---- deploy: server + tunnel pipe to a cloud, watchdog lamp

figures.deploy = () => buildFigure(
  'A server and tunnel for Forge deploy: the MCP server box on the operator machine, a tunnel pipe rising to a cloud, a watchdog lamp that restarts only the tunnel, the public address answering over HTTPS.',
  ({ slab, cyl, ball, line, dots, wire, plate, K, P }) => {
    // server rack
    const rack = slab('rack.body', { x: -96, y: -40, w: 76, d: 56, r: 5 }, 20, 104, 'mid', 0.9);
    for (let i = 0; i < 4; i++) {
      const z = 32 + i * 24;
      slab('rack.unit', { x: -88, y: 16, w: 60, d: 4, r: 2 }, z, 17, i === 1 ? 'hi' : 'hi', 0.4);
      dots(K.pointsAt([[-78, 20.4, z + 8.5], [-68, 20.4, z + 8.5]], P), 1.9, i === 1 ? 'hi' : 'hi');
      line(K.segment([-54, 20.4, z + 8.5], [-34, 20.4, z + 8.5], P), 'mid', { free: 'end' });
    }
    slab('rack.top', { x: -100, y: -44, w: 84, d: 64, r: 5 }, 124, 7, 'hi', 0.7);
    // tunnel pipe: rises from the rack, bends to the cloud
    cyl('pipe.collar', -58, -52, 12, 131, 8, 'mid', 28);
    cyl('pipe.riser', -58, -52, 9, 139, 26, 'hi', 26);
    wire(rack, [-58, -52, 165], [18, -52, 176], 'hi');
    // cloud: clustered spheres on a flat base
    const cloud = slab('cloud.base', { x: 24, y: -62, w: 116, d: 56, r: 16 }, 138, 10, 'hi', 1);
    ball('cloud.puff', [44, -38, 166], 18, 'hi');
    ball('cloud.puff', [86, -40, 172], 24, 'hi');
    ball('cloud.puff', [126, -36, 164], 16, 'hi');
    ball('cloud.puff', [86, -4, 160], 12, 'mid');
    wire(cloud, [18, -52, 176], [64, -40, 158], 'hi');
    // watchdog post with lamp, front right
    cyl('watchdog.post', 84, 40, 5, 28, 54, 'mid', 20);
    cyl('watchdog.foot', 84, 40, 14, 20, 8, 'lo', 28);
    slab('watchdog.head', { x: 66, y: 28, w: 36, d: 24, r: 5 }, 82, 26, 'hi', 0.7);
    dots(K.pointsAt([[74, 52.4, 90], [94, 52.4, 90]], P), 2, 'mid');
    ball('watchdog.lamp', [84, 61, 95], 9, 'lit');
    // client laptop front left, connected over the public address
    slab('laptop.base', { x: -44, y: 34, w: 58, d: 40, r: 4 }, 20, 6, 'mid', 0.5);
    slab('laptop.screen', { x: -44, y: 34, w: 58, d: 5, r: 4 }, 26, 42, 'hi', 0.6);
    slab('laptop.face', { x: -38, y: 39, w: 46, d: 2, r: 2 }, 32, 30, 'lo', 0.3);
    line(K.segment([-32, 41.4, 54], [0, 41.4, 54], P), 'hi', { free: 'end' });
    line(K.segment([-32, 41.4, 44], [-8, 41.4, 44], P), 'hi', { free: 'end' });
    dots(K.dotGrid(-36, 46, 6, 2, 8, 26.3, P), 1.3, 'lo');
    wire(plate, [-15, 40, 68], [60, -20, 150], 'mid', { dotted: true });
  }, { baseW: 264, baseD: 176, top: 204 });

// ---- company: a company package crate unpacking into a project plot

figures.company = () => buildFigure(
  'A company package crate for Forge company import: the crate open with department folders and agent cards inside, an arrow of rollers carrying it onto a fresh project plot where it lands as company structure.',
  ({ slab, cyl, line, dots, draw, K, P }) => {
    // roller conveyor from crate to plot
    for (let i = 0; i < 6; i++)
      cyl('roller', -72 + i * 24, 6, 7, 34, 6, 'lo', 22);
    slab('conveyor.rail-front', { x: -88, y: 20, w: 124, d: 6, r: 2 }, 26, 14, 'mid', 0.5);
    slab('conveyor.rail-back', { x: -88, y: -14, w: 124, d: 6, r: 2 }, 26, 14, 'mid', 0.5);
    for (const x of [-80, 0, 80]) slab('conveyor.leg', { x: x - 5, y: -6, w: 10, d: 24, r: 2 }, 20, 8, 'lo', 0.4);
    // the open crate on the rollers, left
    const crate = { x: -104, y: -16, w: 58, d: 48, r: 4 };
    slab('crate.floor', crate, 40, 6, 'lo', 0.5);
    slab('crate.back', { x: -104, y: -16, w: 58, d: 5, r: 2 }, 46, 40, 'mid', 0.5);
    slab('crate.left', { x: -104, y: -11, w: 5, d: 38, r: 2 }, 46, 40, 'mid', 0.5);
    slab('crate.right', { x: -51, y: -11, w: 5, d: 38, r: 2 }, 46, 40, 'mid', 0.5);
    slab('crate.front', { x: -104, y: 27, w: 58, d: 5, r: 2 }, 46, 18, 'hi', 0.5);
    // lid leaning open behind
    slab('crate.lid', { x: -104, y: -30, w: 58, d: 5, r: 2 }, 46, 44, 'hi', 0.5);
    for (const dx of [-92, -62]) slab('crate.strap', { x: dx, y: 32, w: 7, d: 3, r: 1 }, 46, 18, 'lo', 0.3);
    // department folders + agent cards standing in the crate
    for (let i = 0; i < 4; i++)
      slab('folder', { x: -96 + i * 12, y: -6, w: 9, d: 30, r: 2 }, 46, 44 - (i % 2) * 7, i === 1 ? 'hi' : 'hi', 0.4);
    for (let i = 0; i < 3; i++)
      slab('agent.card', { x: -94 + i * 15, y: 24, w: 12, d: 3, r: 2 }, 46, 30 - i * 4, 'mid', 0.3);
    // a folder mid-journey on the rollers
    const traveling = slab('folder.traveling', { x: -8, y: -6, w: 10, d: 30, r: 2 }, 40, 42, 'lit', 0.4);
    draw(traveling, K.segment([-3, 24.4, 74], [-3, 24.4, 52], P), 'hi', { free: 'end' });
    // the project plot it lands on, right: foundation + department bays
    slab('plot.slab', { x: 44, y: -44, w: 76, d: 88, r: 5 }, 20, 8, 'lo', 0.6);
    for (let i = 1; i < 3; i++)
      line(K.lineOnTop([44 + i * 25, -38], [44 + i * 25, 38], 28.3, P), 'mid', { free: 'end' });
    line(K.lineOnTop([50, 0], [114, 0], 28.3, P), 'mid', { free: 'end' });
    slab('plot.block', { x: 52, y: -36, w: 28, d: 30, r: 3 }, 28, 26, 'hi', 0.6);
    slab('plot.block', { x: 86, y: -36, w: 28, d: 30, r: 3 }, 28, 18, 'mid', 0.6);
    slab('plot.block', { x: 52, y: 6, w: 28, d: 30, r: 3 }, 28, 14, 'mid', 0.6);
    dots(K.pointsAt([[66, -5, 54.4]], P), 2.2, 'hi');
    // validation stamp post beside the plot
    cyl('stamp.post', 104, 52, 4, 20, 40, 'lo', 16);
    cyl('stamp.head', 104, 52, 12, 60, 7, 'hi', 28);
    dots(K.pointsAt([[104, 52, 67.4]], P), 2.4, 'hi');
  }, { baseW: 264, baseD: 168, top: 120 });


// ---- hooks: a turnstile that hands out the bootstrap map once per session

figures.hooks = () => buildFigure(
  'A session turnstile for Forge hooks: the agent passes the gate once and the dispenser beside it hands out one lit bootstrap map, the route through skills, agents, and commands printed on it.',
  ({ slab, cyl, ball, line, dots, wire, K, P }) => {
    for (const x of [-58, 58]) {
      cyl('gate.foot', x, -28, 14, 20, 7, 'lo', 24);
      slab('gate.post', { x: x - 6, y: -34, w: 12, d: 12, r: 3 }, 27, 91, 'mid', 0.6);
      cyl('gate.cap-stem', x, -28, 3, 128, 5, 'mid', 12);
      ball('gate.cap', [x, -28, 140], 8, 'hi');
    }
    slab('gate.beam', { x: -64, y: -34, w: 128, d: 12, r: 3 }, 118, 10, 'hi', 0.7);
    cyl('turnstile.hub', 0, -28, 9, 24, 58, 'mid', 22);
    slab('turnstile.arm-l', { x: -46, y: -31, w: 36, d: 6, r: 3 }, 74, 6, 'hi', 0.4);
    slab('turnstile.arm-r', { x: 10, y: -31, w: 36, d: 6, r: 3 }, 74, 6, 'hi', 0.4);
    slab('turnstile.arm-low-l', { x: -46, y: -31, w: 36, d: 6, r: 3 }, 46, 6, 'mid', 0.4);
    slab('turnstile.arm-low-r', { x: 10, y: -31, w: 36, d: 6, r: 3 }, 46, 6, 'mid', 0.4);
    // map dispenser right of the gate, one map sheet out and lit
    slab('dispenser.body', { x: 72, y: -6, w: 40, d: 34, r: 4 }, 20, 74, 'mid', 0.7);
    slab('dispenser.slot', { x: 76, y: 28, w: 32, d: 3, r: 1 }, 78, 6, 'lo', 0.3);
    const map = slab('dispenser.map', { x: 78, y: 30, w: 28, d: 2, r: 1 }, 52, 34, 'lit', 0.3);
    line(K.segment([83, 32.4, 78], [92, 32.4, 68], P), 'lo', { free: 'end' });
    line(K.segment([92, 32.4, 68], [101, 32.4, 74], P), 'lo', { free: 'end' });
    dots(K.pointsAt([[83, 32.4, 78], [92, 32.4, 68], [101, 32.4, 74]], P), 2, 'lo');
    cyl('dispenser.knob', 92, 11, 6, 94, 8, 'hi', 20);
    // entry mat with footprints side, exit arrow plate
    slab('gate.mat', { x: -46, y: 6, w: 92, d: 44, r: 4 }, 20, 4, 'lo', 0.4);
    line(K.lineOnTop([-30, 28], [30, 28], 24.3, P), 'hi', { free: 'end' });
    dots(K.pointsAt([[30, 28, 24.4]], P), 2.6, 'hi');
  });

// ---- verify: a test rig with a dial gauge and a pass lamp

figures.verify = () => buildFigure(
  'A verification test rig for Forge: the build sits clamped under a dial gauge, the needle reads against its scale, a checklist clipboard hangs beside it, and the pass lamp lights only when the checks hold.',
  ({ slab, cyl, ball, line, dots, wire, K, P }) => {
    slab('rig.bed', { x: -88, y: -30, w: 176, d: 66, r: 5 }, 20, 14, 'mid', 0.8);
    slab('rig.workpiece', { x: -30, y: -14, w: 60, d: 34, r: 3 }, 34, 22, 'hi', 0.6);
    line(K.sideSeam({ x: -30, y: -14, w: 60, d: 34, r: 3 }, 48, P, 4), 'faint');
    for (const x of [-52, 44]) {
      slab('rig.clamp-post', { x: x, y: -18, w: 10, d: 42, r: 3 }, 34, 30, 'lo', 0.5);
      cyl('rig.clamp-screw', x + 5, 3, 6, 64, 10, 'hi', 18);
    }
    slab('rig.column', { x: -78, y: -42, w: 16, d: 16, r: 3 }, 34, 90, 'mid', 0.6);
    slab('rig.arm', { x: -62, y: -42, w: 68, d: 14, r: 3 }, 124, 12, 'hi', 0.7);
    cyl('gauge.stem', -2, -35, 4, 96, 28, 'mid', 16);
    const gauge = cyl('gauge.body', -2, -30, 26, 62, 14, 'hi', 36);
    cyl('gauge.face', -2, -30, 21, 76, 3, 'hi', 36);
    line(K.segment([-2, -30, 79.4], [10, -38, 79.4], P), 'lo', { free: 'end' });
    dots(K.pointsAt([[-2, -30, 79.5]], P), 2.4, 'lo');
    for (let i = 0; i < 7; i++) {
      const a = (-120 + i * 40) * Math.PI / 180;
      dots(K.pointsAt([[-2 + Math.cos(a) * 17, -30 + Math.sin(a) * 17, 79.4]], P), 1.3, 'lo');
    }
    cyl('gauge.probe', -2, 2, 3, 56, 20, 'mid', 14);
    // checklist clipboard + pass lamp on a post
    slab('clip.board', { x: 58, y: 6, w: 44, d: 4, r: 2 }, 34, 62, 'mid', 0.5);
    slab('clip.paper', { x: 62, y: 10, w: 36, d: 2, r: 1 }, 42, 48, 'hi', 0.3);
    for (let r = 0; r < 4; r++)
      line(K.segment([66, 12.4, 82 - r * 10], [82 - r * 3, 12.4, 82 - r * 10], P), r < 3 ? 'lo' : 'faint', { free: 'end' });
    cyl('lamp.base', 84, -20, 13, 34, 7, 'lo', 24);
    cyl('lamp.post', 84, -20, 5, 41, 61, 'mid', 18);
    ball('lamp.pass', [84, -20, 114], 12, 'lit');
  });

// ---- schedule: a clock machine with a calendar drum

figures.schedule = () => buildFigure(
  'A clock machine for Forge schedules: a large clock face drives a calendar drum of day cards, and the bell on top rings when a scheduled job comes due.',
  ({ slab, cyl, ball, line, dots, K, P }) => {
    slab('clock.case', { x: -56, y: -40, w: 112, d: 26, r: 6 }, 20, 118, 'mid', 0.9);
    slab('clock.rim', { x: -42, y: -18, w: 84, d: 4, r: 6 }, 40, 84, 'lo', 0.6);
    slab('clock.face', { x: -38, y: -14, w: 76, d: 4, r: 6 }, 44, 76, 'hi', 0.5);
    for (let i = 0; i < 12; i++) {
      const a = (i * 30) * Math.PI / 180;
      dots(K.pointsAt([[Math.cos(a) * 32, -9.6, 82 + Math.sin(a) * 32]], P), i % 3 === 0 ? 2.2 : 1.3, 'lo');
    }
    line(K.segment([0, -9.6, 82], [20, -9.6, 96], P), 'lo', { free: 'end' });
    line(K.segment([0, -9.6, 82], [-14, -9.6, 66], P), 'lo', { free: 'end' });
    dots(K.pointsAt([[0, -9.6, 82]], P), 2.8, 'hi');
    // calendar drum below the face: day cards on a roller
    for (let i = 0; i < 5; i++)
      slab('drum.card', { x: -44 + i * 19, y: 14, w: 16, d: 3, r: 1 }, 30, 26, i === 2 ? 'hi' : 'hi', 0.3);
    slab('drum.rail', { x: -52, y: 18, w: 104, d: 5, r: 2 }, 24, 6, 'lo', 0.4);
    // bell on top + winding key
    cyl('bell.stem', 0, -28, 4, 138, 12, 'mid', 14);
    ball('bell.dome', [0, -28, 158], 15, 'lit');
    cyl('key.shaft', 66, -28, 4, 74, 14, 'mid', 14);
    slab('key.wing', { x: 58, y: -32, w: 16, d: 8, r: 3 }, 88, 6, 'hi', 0.4);
    slab('clock.foot-l', { x: -52, y: -36, w: 18, d: 18, r: 3 }, 20, 8, 'lo', 0.4);
    slab('clock.foot-r', { x: 34, y: -36, w: 18, d: 18, r: 3 }, 20, 8, 'lo', 0.4);
  }, { top: 190 });

// ---- media: a camera and print tray for generated images and video

figures.media = () => buildFigure(
  'A camera and print tray for Forge media tools: the camera on its tripod frames the shot, and the finished image slides out of the printer tray lit, ready to ship.',
  ({ slab, cyl, ball, line, dots, wire, K, P }) => {
    const body = slab('camera.body', { x: -72, y: -26, w: 76, d: 40, r: 6 }, 84, 48, 'mid', 0.9);
    slab('camera.top', { x: -58, y: -20, w: 34, d: 28, r: 4 }, 132, 14, 'hi', 0.6);
    cyl('camera.dial', -64, -6, 8, 132, 8, 'hi', 20);
    slab('lens.barrel', { x: -54, y: 14, w: 40, d: 14, r: 5 }, 96, 32, 'lo', 0.6);
    slab('lens.glass', { x: -48, y: 28, w: 28, d: 4, r: 4 }, 102, 20, 'hi', 0.4);
    dots(K.pointsAt([[-40, 32.4, 116]], P), 2.4, 'hi');
    cyl('camera.shutter', -14, -6, 5, 132, 7, 'hi', 16);
    for (const [lx, ly] of [[-62, -14], [-6, -14], [-34, 30]]) {
      wire(body, [-34, -6, 84], [lx, ly, 22], 'mid');
      cyl('tripod.foot', lx, ly, 7, 20, 5, 'lo', 16);
    }
    cyl('tripod.head', -34, -6, 10, 72, 12, 'hi', 20);
    // printer with the finished print coming out
    slab('printer.body', { x: 34, y: -24, w: 72, d: 52, r: 5 }, 20, 34, 'mid', 0.8);
    slab('printer.slot', { x: 40, y: 28, w: 60, d: 4, r: 2 }, 46, 6, 'lo', 0.3);
    const print = slab('printer.print', { x: 44, y: 30, w: 52, d: 34, r: 2 }, 38, 4, 'lit', 0.3);
    line(K.lineOnTop([50, 38], [90, 38], 42.3, P), 'lo', { free: 'end' });
    line(K.lineOnTop([50, 48], [78, 48], 42.3, P), 'lo', { free: 'end' });
    dots(K.pointsAt([[86, 56, 42.4]], P), 3, 'lo');
    dots(K.pointsAt([[44, 30, 54.4]], P), 2.2, 'hi');
    cyl('printer.knob', 96, -14, 6, 54, 8, 'hi', 18);
  });

// ---- files: a bench where a patch piece fits the document exactly

figures.files = () => buildFigure(
  'A patch bench for Forge file tools: the document lies clamped on the bench and the replacement piece, cut to the exact shape of the gap, lowers into it with nothing else touched.',
  ({ slab, cyl, line, dots, wire, K, P }) => {
    slab('bench.top', { x: -92, y: -44, w: 184, d: 92, r: 5 }, 20, 12, 'mid', 0.8);
    for (const [lx, ly] of [[-82, -34], [70, -34], [-82, 34], [70, 34]])
      slab('bench.leg', { x: lx, y: ly, w: 10, d: 10, r: 2 }, 20, 4, 'lo', 0.3);
    const doc = slab('doc.sheet', { x: -70, y: -30, w: 104, d: 72, r: 3 }, 32, 5, 'hi', 0.4);
    for (let r = 0; r < 6; r++)
      line(K.lineOnTop([-60, -18 + r * 10], [r === 3 ? -16 : 22 - (r % 3) * 8, -18 + r * 10], 37.3, P), 'lo', { free: 'end' });
    // the gap and the patch piece above it, lit, on guide rods
    slab('doc.gap', { x: -12, y: 2, w: 40, d: 22, r: 2 }, 37, 2, 'lo', 0.3);
    for (const gx of [-17, 33]) cyl('patch.rod', gx, 13, 2.5, 39, 44, 'mid', 12);
    slab('patch.piece', { x: -12, y: 2, w: 40, d: 22, r: 2 }, 72, 5, 'lit', 0.4);
    line(K.lineOnTop([-6, 13], [22, 13], 77.3, P), 'lo', { free: 'end' });
    // clamp, ruler, pencil
    slab('clamp.body', { x: -92, y: 30, w: 20, d: 14, r: 3 }, 32, 18, 'lo', 0.5);
    cyl('clamp.screw', -82, 37, 5, 50, 10, 'hi', 16);
    slab('bench.ruler', { x: 48, y: 34, w: 52, d: 10, r: 2 }, 32, 3, 'hi', 0.3);
    line(K.topTicks([52, 39], [96, 39], 8, 4, 6, 35.3, [4, 7], P, 'x'), 'lo');
    const pencil = slab('bench.pencil', { x: 52, y: -36, w: 44, d: 6, r: 3 }, 32, 6, 'mid', 0.3);
    dots(K.pointsAt([[98, -33, 35.4]], P), 2.4, 'hi');
  });

// ---- planning: a drafting table, plan sheet, task cards fanned out

figures.planning = () => buildFigure(
  'A drafting table for Forge planning: the goal is drawn as a plan sheet under the lamp, and the work breaks into task cards fanned across the table, each card one checkable piece.',
  ({ slab, cyl, ball, line, dots, wire, K, P }) => {
    slab('table.top', { x: -92, y: -46, w: 184, d: 96, r: 5 }, 56, 8, 'mid', 0.8);
    for (const [lx, ly] of [[-82, -36], [72, -36], [-82, 36], [72, 36]])
      slab('table.leg', { x: lx, y: ly, w: 10, d: 10, r: 2 }, 20, 36, 'lo', 0.4);
    const sheet = slab('plan.sheet', { x: -78, y: -38, w: 96, d: 72, r: 3 }, 64, 4, 'hi', 0.4);
    line(K.lineOnTop([-66, -26], [-30, -26], 68.3, P), 'lo', { free: 'end' });
    line(K.lineOnTop([-66, -12], [-44, -12], 68.3, P), 'lo', { free: 'end' });
    line(K.lineOnTop([-66, 2], [-20, 2], 68.3, P), 'hi', { free: 'end' });
    line(K.lineOnTop([-66, 16], [-52, 16], 68.3, P), 'lo', { free: 'end' });
    dots(K.pointsAt([[-20, 2, 68.4]], P), 2.6, 'hi');
    // compass resting on the sheet
    cyl('compass.hinge', -34, 24, 5, 68, 8, 'hi', 16);
    wire(sheet, [-34, 24, 74], [-52, 34, 68], 'mid');
    wire(sheet, [-34, 24, 74], [-16, 34, 68], 'mid');
    // task cards fanned right, one lit
    for (let i = 0; i < 4; i++) {
      slab('task.card', { x: 30 + i * 13, y: -30 + i * 9, w: 34, d: 48, r: 3 }, 64 + i * 3, 4, i === 2 ? 'lit' : 'hi', 0.3);
    }
    line(K.lineOnTop([62, -2], [84, -2], 79.3, P), 'lo', { free: 'end' });
    // lamp over the sheet
    cyl('lamp.base', -84, 44, 10, 64, 6, 'lo', 22);
    wire(sheet, [-84, 44, 70], [-58, 18, 118], 'mid');
    cyl('lamp.shade', -54, 14, 15, 112, 13, 'hi', 28);
    dots(K.pointsAt([[-54, 14, 111]], P), 3, 'hi');
  });

// ---- voice: a speaker horn announcing each computer-use step

figures.voice = () => buildFigure(
  'A speaker horn for Forge voice narration: the horn on its stand speaks each computer-use step as it happens, sound bars rising from the mouth so the operator hears the work.',
  ({ slab, cyl, ball, line, dots, wire, K, P }) => {
    cyl('stand.base', -30, 0, 26, 20, 8, 'lo', 30);
    cyl('stand.post', -30, 0, 5, 28, 62, 'mid', 16);
    cyl('horn.throat', -30, 0, 10, 90, 16, 'mid', 22);
    cyl('horn.bell-1', -30, 0, 20, 106, 14, 'hi', 30);
    cyl('horn.bell-2', -30, 0, 32, 120, 14, 'hi', 36);
    cyl('horn.mouth', -30, 0, 40, 134, 8, 'lit', 40);
    cyl('horn.inner', -30, 0, 30, 142, 3, 'lo', 36);
    dots(K.pointsAt([[-30, 0, 145.4]], P), 3, 'hi');
    // sound bars rising right of the horn, tallest lit
    const bars = [26, 44, 64, 48, 32];
    bars.forEach((h, i) => {
      slab('sound.bar', { x: 34 + i * 15, y: -6, w: 9, d: 12, r: 3 }, 26, h, i === 2 ? 'hi' : 'mid', 0.4);
    });
    slab('sound.rail', { x: 28, y: -10, w: 84, d: 20, r: 3 }, 20, 6, 'lo', 0.4);
    // microphone on a small stand, left
    cyl('mic.base', -84, 34, 13, 20, 6, 'lo', 22);
    cyl('mic.post', -84, 34, 3.5, 26, 52, 'mid', 14);
    ball('mic.head', [-84, 34, 88], 11, 'hi');
    dots(K.pointsAt([[-84, 34, 99.4]], P), 2, 'lo');
  }, { top: 176 });

// ---- upgrade: a jack lifting the old binary, new crate beside it

figures.upgrade = () => buildFigure(
  'A lifting jack for Forge upgrades: the jack raises the running binary block while the new release crate waits beside it, checksum seal stamped on the lid before anything swaps.',
  ({ slab, cyl, ball, line, dots, wire, draw, K, P }) => {
    slab('jack.base', { x: -70, y: -22, w: 84, d: 52, r: 5 }, 20, 12, 'lo', 0.7);
    for (const x of [-56, -2]) {
      const arm = slab('jack.arm', { x: x, y: -12, w: 10, d: 30, r: 3 }, 32, 52, 'mid', 0.5);
      cyl('jack.pin', x + 5, 3, 6, 84, 8, 'hi', 16);
    }
    slab('jack.saddle', { x: -64, y: -18, w: 72, d: 40, r: 4 }, 92, 8, 'hi', 0.6);
    const bin = slab('binary.block', { x: -56, y: -12, w: 56, d: 30, r: 4 }, 100, 34, 'lit', 0.7);
    line(K.sideSeam({ x: -56, y: -12, w: 56, d: 30, r: 4 }, 118, P, 4), 'lo');
    dots(K.pointsAt([[-28, 18.4, 126]], P), 2.6, 'lo');
    cyl('jack.handle', 26, 30, 4, 34, 44, 'mid', 14);
    ball('jack.grip', [26, 30, 84], 7, 'hi');
    // new release crate right, seal on the lid
    const crate = slab('crate.body', { x: 44, y: -30, w: 62, d: 54, r: 4 }, 20, 52, 'mid', 0.8);
    slab('crate.lid', { x: 40, y: -34, w: 70, d: 62, r: 4 }, 72, 10, 'hi', 0.7);
    slab('crate.strap', { x: 70, y: -34, w: 10, d: 62, r: 2 }, 82, 4, 'lo', 0.4);
    draw(crate, K.segment([44, 24.4, 58], [106, 24.4, 58], P), 'faint', { free: 'end' });
    cyl('crate.seal', 54, -3, 13, 82, 5, 'hi', 28);
    dots(K.pointsAt([[54, -3, 87.4]], P), 2.6, 'lo');
  });


// ---- autoplay mechanism animation (operator, 24 Dec 2026, twice:
// figures must move on their own, and the movement must be the
// mechanism itself, like the big flow figure, not a dash crawling
// along the black lines). Every part is tagged p-<name> by
// kit-figure; each figure lists its moving mechanism parts with
// travel big enough to read at card size (14-24 units of a ~500
// viewBox). Pure CSS inside the SVG, transform/opacity only,
// reduced-motion stills it. No line-dash flow: that was the only
// motion anyone could see, so it is gone.
// Move = [classes, transform, origin?, delay?]
const MOTION = {
  skills: [
    ['p-drawer-tray-floor p-drawer-tray-left p-drawer-tray-right p-drawer-tray-front p-drawer-pull-open p-drawer-card', 'translate(-15px,9px)'],
    ['p-lamp-shade', 'translateY(-5px)', '50% 100%', '0.7s'],
  ],
  agents: [
    ['p-screen-body', 'translateY(-9px)'],
    ['p-router-head', 'translateY(-7px)', '50% 100%', '0.6s'],
    ['p-file-readme', 'translateY(-6px)', '50% 100%', '1.1s'],
  ],
  commands: [
    ['p-lever-knob', 'translate(-11px,7px) rotate(-7deg)', '50% 90%'],
    ['p-button', 'translateY(4px)', '50% 100%', '0.9s'],
  ],
  hooks: [
    ['p-dispenser-map', 'translate(-8px,16px)'],
    ['p-turnstile-arm-l p-turnstile-arm-r', 'translateX(9px)', '50% 50%', '0.5s'],
    ['p-turnstile-arm-low-l p-turnstile-arm-low-r', 'translateX(-9px)', '50% 50%', '0.5s'],
  ],
  planning: [
    ['p-task-card', 'translateY(-15px)'],
    ['p-lamp-shade', 'translateY(-6px)', '50% 100%', '0.8s'],
    ['p-compass-hinge', 'rotate(9deg)', '50% 50%', '0.4s'],
  ],
  scaffold: [
    ['p-floor-plate p-bay-wall-back p-bay-wall-side p-bay-shelf', 'translateY(-13px)'],
    ['p-level-tool', 'translateX(14px)', '50% 100%', '0.7s'],
  ],
  cli: [
    ['p-drawer-front p-drawer-handle', 'translate(-13px,8px)'],
    ['p-flywheel', 'rotate(38deg)', '50% 50%', '0s'],
    ['p-crank-knob', 'translate(7px,-11px)', '50% 50%', '0.5s'],
  ],
  mcp: [
    ['p-hub-dome p-hub-cap', 'translateY(-11px)'],
    ['p-valve-wheel', 'rotate(42deg)', '50% 50%', '0.3s'],
    ['p-port-socket p-port-hole', 'translateY(-7px)', '50% 100%', '0.9s'],
  ],
  plugins: [
    ['p-plug-body', 'translateY(11px)'],
    ['p-spare-plug', 'translateY(-8px)', '50% 100%', '0.8s'],
  ],
  chatbot: [
    ['p-bubble-body p-bubble-tail p-chat-line', 'translateY(-14px)'],
    ['p-socket-ring p-socket-core', 'scale(1.14)', '50% 50%', '0.6s'],
    ['p-plug-post', 'translateY(-8px)', '50% 100%', '1s'],
  ],
  deploy: [
    ['p-cloud-puff', 'translateX(13px)'],
    ['p-watchdog-lamp', 'scale(1.28)', '50% 50%', '0.4s'],
    ['p-pipe-riser', 'translateY(-8px)', '50% 100%', '0.9s'],
  ],
  upgrade: [
    ['p-binary-block p-jack-saddle', 'translateY(-18px)'],
    ['p-jack-grip', 'translateY(11px)', '50% 50%', '0.5s'],
    ['p-crate-seal', 'rotate(36deg)', '50% 50%', '1s'],
  ],
  desktop: [
    ['p-cursor-shaft p-cursor-tip', 'translate(15px,-10px)'],
    ['p-window-button', 'scale(1.13)', '50% 50%', '0.55s'],
    ['p-mouse', 'translateX(11px)', '50% 100%', '1s'],
  ],
  browser: [
    ['p-tab', 'translateY(-9px)'],
    ['p-page-cta', 'scale(1.12)', '50% 50%', '0.6s'],
    ['p-vault-dial', 'rotate(-8deg)', '50% 50%', '0.3s'],
    ['p-shot-frame p-shot-face', 'translateY(-8px)', '50% 100%', '1.1s'],
  ],
  files: [
    ['p-patch-piece', 'translateY(19px)'],
    ['p-clamp-screw', 'rotate(40deg)', '50% 50%', '0.4s'],
    ['p-bench-pencil', 'translateX(10px)', '50% 100%', '1s'],
  ],
  media: [
    ['p-printer-print', 'translate(17px,10px)'],
    ['p-camera-dial p-camera-shutter', 'rotate(30deg)', '50% 50%', '0.5s'],
    ['p-lens-glass', 'scale(1.1)', '50% 50%', '0.9s'],
  ],
  voice: [
    ['p-sound-bar', 'scaleY(1.45)', '50% 100%'],
    ['p-horn-mouth p-horn-inner', 'scale(1.09)', '50% 60%', '0.45s'],
    ['p-mic-head', 'translateY(-8px)', '50% 100%', '1s'],
  ],
  memory: [
    ['p-drawer-front p-drawer-handle p-drawer-label', 'translate(-13px,8px)'],
    ['p-camera-lens p-camera-glass', 'translate(-9px,5px)', '50% 50%', '0.7s'],
    ['p-lens-ring p-lens-glass', 'translateX(9px)', '50% 100%', '1.1s'],
  ],
  schedule: [
    ['p-drum-card', 'translateX(-17px)'],
    ['p-bell-dome', 'rotate(10deg)', '50% 0%', '0.4s'],
    ['p-key-wing', 'rotate(42deg)', '50% 50%', '0.8s'],
  ],
  departments: [
    ['p-roof-plate', 'translateY(-11px)'],
    ['p-roof-beacon', 'scale(1.35)', '50% 50%', '0.4s'],
    ['p-template-crate', 'translateY(-8px)', '50% 100%', '0.9s'],
    ['p-tree-crown p-tree-crown-top', 'rotate(4deg)', '50% 100%', '0.6s'],
  ],
  company: [
    ['p-folder-traveling', 'translate(24px,13px)'],
    ['p-stamp-head', 'translateY(13px)', '50% 100%', '0.8s'],
    ['p-folder', 'translateY(-7px)', '50% 100%', '1.2s'],
  ],
  security: [
    ['p-press-stamp p-press-handle p-press-knob', 'translateY(15px)'],
    ['p-turnstile-knob', 'translate(10px,6px)', '50% 50%', '0.6s'],
    ['p-gate-lamp', 'scale(1.3)', '50% 50%', '0.3s'],
    ['p-undo-knob', 'translate(12px,-8px)', '50% 50%', '1.1s'],
  ],
  verify: [
    ['p-gauge-face', 'rotate(-11deg)', '50% 50%'],
    ['p-lamp-pass', 'scale(1.26)', '50% 50%', '0.5s'],
    ['p-rig-workpiece', 'translateX(10px)', '50% 100%', '1s'],
  ],
};
function animate(name, svg) {
  const moves = MOTION[name] || [['iso-solid', 'translateY(-10px)']];
  const rules = moves.map(([classes, move, origin = '50% 85%', delay = '0s'], i) => {
    const sel = classes.split(' ').map((c) => `.${c}`).join(',');
    return `${sel}{transform-box:fill-box;transform-origin:${origin};animation:mech${i} 3.4s cubic-bezier(.32,.72,0,1) ${delay} infinite alternate}` +
      `@keyframes mech${i}{0%,14%{transform:none}52%,84%{transform:${move}}100%{transform:none}}`;
  }).join('\n');
  const css = `<style>
@media (prefers-reduced-motion: no-preference){
${rules}
.iso-dots{animation:lamp 2.4s ease-in-out infinite alternate}
@keyframes lamp{from{opacity:.45}to{opacity:1}}
}
</style>`;
  return svg.replace('</svg>', css + '</svg>');
}

// ---- crop to content: the kit viewBox is 760x520 but the machine
// occupies the middle, so uncropped figures float small in white.
// Crop per figure to its drawn bounds, expanded to a fixed 6:5, the aspect the machines actually draw at so
// every plate on the page shares one aspect and the object fills it.
function cropToContent(svg) {
  const pts = [];
  for (const d of svg.matchAll(/\bd="([^"]+)"/g)) {
    const nums = [...d[1].matchAll(/-?\d+\.?\d*/g)].map((m) => Number(m[0]));
    for (let i = 0; i + 1 < nums.length; i += 2) pts.push([nums[i], nums[i + 1]]);
  }
  if (!pts.length) return svg;
  const pad = 6;
  let minX = Math.min(...pts.map((p) => p[0])) - pad;
  let maxX = Math.max(...pts.map((p) => p[0])) + pad;
  let minY = Math.min(...pts.map((p) => p[1])) - pad;
  let maxY = Math.max(...pts.map((p) => p[1])) + pad;
  const aspect = 6 / 5;
  let w = maxX - minX, h = maxY - minY;
  if (w / h < aspect) { const nw = h * aspect; minX -= (nw - w) / 2; w = nw; }
  else { const nh = w / aspect; minY -= (nh - h) / 2; h = nh; }
  const vb = [minX, minY, w, h].map((n) => n.toFixed(1)).join(' ');
  return svg.replace(/viewBox="[^"]+"/, `viewBox="${vb}"`);
}

// ---- write + audit every figure
let failed = 0;
const only = process.env.FIG;
for (const [name, make] of Object.entries(figures)) {
  if (only && name !== only) continue;
  const made = make();
  const { parts, failures, report } = made;
  const svg = cropToContent(animate(name, made.svg));
  writeFileSync(new URL(`${name}.svg`, out), svg);
  console.log(`${name}: parts ${parts}, bytes ${svg.length}, audit failures ${failures}`);
  if (failures) { failed++; console.log(report); }
}
if (failed) { console.error(`${failed} figure(s) failed the anatomy audit`); process.exit(1); }
console.log('all figures passed the anatomy audit');
