// LTRACKER.XAP in the RP2350 ARM instruction model (RP2350JS), with SDK
// peers written here after games/border-guard/model.cjs and apps/xap/model.cjs.
//
//   M6_RP2350_MODEL=<rp2350js dist/cjs> node littletracker/xap/model.cjs LTRACKER.XAP FACE.LDF SONGS_DIR [OUT_DIR]
//
// Executes the packed, relocated module: INIT, STEPs, key events, file
// list, two-pass load, edit, save (TMP + SYNC + RENAME on a modelled
// writable /data), playback with a draining 16 kHz audio queue, quit,
// STOP/DEINIT. Reports instruction counts and the lowest stack pointer.
//
// NOT modelled: Core timing, bus and flash wait states, the LCD, DMA, the
// real VFS/LittleFS, the keyboard controller. Instruction counts are not
// cycles or time; this is not a hardware result (see QUALIFICATION.md).
const assert = require('node:assert/strict');
const { readFileSync, writeFileSync, readdirSync, mkdirSync } = require('node:fs');
const zlib = require('node:zlib');
const path = require('node:path');
const { RP2350 } = require(path.resolve(__dirname, '../../scripts/m6-model-sram.cjs'));

const [modulePath, facePath, songsDir, outDir] = process.argv.slice(2);
if (!songsDir) throw Error('usage: node model.cjs LTRACKER.XAP FACE.LDF SONGS_DIR [OUT_DIR]');
if (outDir) mkdirSync(outDir, { recursive: true });
const capsule = readFileSync(modulePath);
assert.equal(capsule.toString('ascii', 0, 4), 'LDM1');
assert.equal(capsule.readUInt32LE(12), 1, 'relocatable');
const header = o => capsule.readUInt32LE(o);
const chip = new RP2350({ coreArch: 'arm' });
const cpu = chip.core0;
const r = cpu.regs.r;
const ram = 0x20000000;
const base = 0x20030000;
const api = ram + 0x100, callback = ram + 0x200, returned = ram + 0x300;
const top = base + header(44);
const bottom = top - header(40);
const entry = base + header(20);
const table = header(48) || capsule.length;
assert.ok(top <= ram + chip.sram.length, `module RAM ${top - base} B does not fit the model SRAM`);
const flash = 0x10000000;
const face = readFileSync(facePath);
const faceAddress = 0x10240000;
chip.flash.set(face, faceAddress - flash);

const read = (a, n) => Buffer.from(chip.sram.subarray(a - ram, a - ram + n));
const write = (a, bytes) => { assert.ok(a >= ram && a + bytes.length <= ram + chip.sram.length); chip.sram.set(bytes, a - ram); };
const words = (...v) => { const b = Buffer.alloc(v.length * 4); v.forEach((x, i) => b.writeUInt32LE(x >>> 0, i * 4)); return b; };

// ------------------------------------------------------------------ VFS
const files = new Map([['/sd', null], ['/sd/ltracker', null], ['/data', null], ['/assets', null]]);
// 8.3 names, as on a FAT card (the device resolves short names only).
const shortName = n => n.split(/[-.]/)[0].toUpperCase().slice(0, 8) + '.LTR';
for (const n of readdirSync(songsDir).filter(n => n.endsWith('.ltrk'))) files.set('/sd/ltracker/' + shortName(n), readFileSync(path.join(songsDir, n)));
const children = dir => [...files.keys()].filter(p => p !== dir && path.posix.dirname(p) === dir).map(p => path.posix.basename(p));
const writable = p => p === '/data' || p.startsWith('/data/');
let handles, nextHandle, completions, nextTicket, mapped;
// Fault injection: { op, at } fails the at-th call (1-based) of `op`;
// WRITE fails in its completion (POLL < 0), RENAME at the call itself.
let fault = null, opCount = {};

// ------------------------------------------------------------------ display / audio / input
const panel = new Uint16Array(320 * 320);
function png(file) {
  const raw = Buffer.alloc(320 * (1 + 960));
  for (let y = 0; y < 320; y++) { raw[y * 961] = 0; for (let x = 0; x < 320; x++) { const v = panel[y * 320 + x], o = y * 961 + 1 + 3 * x; raw[o] = (v >> 11) * 255 / 31; raw[o + 1] = ((v >> 5) & 63) * 255 / 63; raw[o + 2] = (v & 31) * 255 / 31; } }
  const crcT = [...Array(256)].map((_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
  const crc = b => { let c = ~0; for (const x of b) c = crcT[(c ^ x) & 255] ^ (c >>> 8); return ~c >>> 0; };
  const chunk = (t, d) => { const l = Buffer.alloc(4); l.writeUInt32BE(d.length); const td = Buffer.concat([Buffer.from(t), d]); const c = Buffer.alloc(4); c.writeUInt32BE(crc(td)); return Buffer.concat([l, td, c]); };
  const ih = Buffer.alloc(13); ih.writeUInt32BE(320, 0); ih.writeUInt32BE(320, 4); ih[8] = 8; ih[9] = 2;
  writeFileSync(file, Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ih), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]));
}

const RATE = 16000, RING = 4096;
let now, low, printed, events, focus, display, audio, pending, frames, rows, presented;
let queued, lastDrain, underruns, audioFrames, audible, started;
let instructions, stepMax, statusAt, blockInstr, stepOps, heavy, scene, perScene;
function reload() {
  chip.sram.fill(0, base - ram, top - ram);
  write(base, capsule.subarray(64, table));
  for (let offset = table; offset < capsule.length; offset += 4) {
    const target = base + header(offset);
    chip.writeUint32(target, chip.readUint32(target) - header(16) + base);
  }
  write(api, words(0x00010008, callback | 1));
  low = top; now = 1000; printed = ''; events = [];
  focus = display = audio = false; pending = 0; frames = rows = presented = 0;
  queued = 0; lastDrain = now; underruns = 0; audioFrames = 0; audible = 0; started = false;
  instructions = 0; stepMax = 0; statusAt = -1; blockInstr = []; stepOps = {}; heavy = []; scene = 'start'; perScene = {};
  handles = new Map(); nextHandle = 1; completions = new Map(); nextTicket = 1; mapped = 0;
}

function drain() {
  if (!started) { lastDrain = now; return; }
  const played = Math.floor((now - lastDrain) * RATE / 1e6);
  if (played <= 0) return;
  lastDrain += played * 1e6 / RATE;
  if (played > queued) underruns++;
  queued = Math.max(0, queued - played);
}

function vfsStart(result, reply) {
  // Every 1.1 operation completes through POLL on the next call.
  const ticket = nextTicket++;
  completions.set(ticket, result);
  reply(words(ticket, 0));
  return 0x100;
}

function dispatch() {
  assert.equal(r[0], 12);
  const op = r[1];
  const request = r[3] ? read(r[2], r[3]) : Buffer.alloc(0);
  const opName = (op === 0x120000 ? 'display' + request[2] : op === 0x140000 ? 'audio' + request[2] : '0x' + op.toString(16));
  stepOps[opName] = (stepOps[opName] || 0) + 1;
  const output = chip.readUint32(r[13]);
  const capacity = chip.readUint32(r[13] + 4);
  function reply(bytes, status = 0) {
    assert.ok(bytes.length <= capacity, `reply ${bytes.length} > ${capacity} for 0x${op.toString(16)}`);
    if (bytes.length) { assert.ok(output >= base && output + bytes.length <= top); write(output, bytes); }
    return status;
  }
  if (op === 1) { printed += request.toString(); return 0; }
  if (op === 0x0a001a) return reply(words(now, 0));
  // VFS 1.0
  if (op === 0x070001) { // OPEN (read)
    const p = request.toString();
    const data = files.get(p);
    if (!(data instanceof Buffer)) return -7;
    const h = nextHandle++; handles.set(h, { path: p, pos: 0, data, write: false });
    return reply(words(h, 0), 8);
  }
  if (op === 0x070002) { const h = request.readUInt32LE(0); assert.ok(handles.delete(h), 'close of unknown handle'); return 0; }
  if (op === 0x070003) {
    const f = handles.get(request.readUInt32LE(0)); assert.ok(f && !f.write);
    const bytes = f.data.subarray(f.pos, f.pos + capacity); f.pos += bytes.length;
    return reply(bytes, bytes.length);
  }
  if (op === 0x070005) { // STAT
    const p = request.toString(); if (!files.has(p)) return -7;
    const d = files.get(p); const m = Buffer.alloc(6); m[0] = d ? 1 : 2; m[1] = writable(p) ? 0 : 1; m.writeUInt32LE(d ? d.length : 0, 2);
    return reply(m, 6);
  }
  if (op === 0x070006) { // READDIR
    const index = request.readUInt32LE(0); const dir = request.subarray(4).toString();
    if (!files.has(dir) || files.get(dir) !== null) return -7;
    const list = children(dir).sort(); if (index >= list.length) return 0;
    const name = list[index]; const d = files.get(dir + '/' + name);
    const m = Buffer.alloc(6); m[0] = d ? 1 : 2; m.writeUInt32LE(d ? d.length : 0, 2);
    const out = Buffer.concat([m, Buffer.from(name)]); return reply(out, out.length);
  }
  // VFS 1.1: writable only under /data; max IO 512.
  if (op === 0x070009) return reply(Buffer.from([1, 1, 3, 0, 0, 0, 0, 2, 255, 0, 0, 2]), 12);
  if (op === 0x07000a) { // OPEN_EX
    const p = request.subarray(4).toString();
    if (!writable(p) || !files.has(path.posix.dirname(p))) return -12;
    const h = nextHandle++; handles.set(h, { path: p, pos: 0, data: Buffer.alloc(0), write: true });
    return vfsStart({ count: 8, out: words(h, 0) }, reply);
  }
  opCount[op] = (opCount[op] || 0) + 1;
  const faulted = fault && fault.op === op && opCount[op] === fault.at;
  if (op === 0x07000b) { // WRITE
    const f = handles.get(request.readUInt32LE(0)); assert.ok(f && f.write);
    if (faulted) return vfsStart({ count: -5 }, reply);
    const data = request.subarray(8); assert.ok(data.length <= 512);
    f.data = Buffer.concat([f.data, data]);
    return vfsStart({ count: data.length }, reply);
  }
  if (op === 0x07000d) { // SYNC
    const f = handles.get(request.readUInt32LE(0)); assert.ok(f && f.write);
    files.set(f.path, f.data);
    return vfsStart({ count: 0 }, reply);
  }
  if (op === 0x07000e) { // MKDIR
    const p = request.toString(); if (!writable(p)) return -12;
    if (files.has(p)) return -8; files.set(p, null); return vfsStart({ count: 0 }, reply);
  }
  if (op === 0x070010) { // RENAME
    if (faulted) return -5;
    const n = request.readUInt16LE(0); const a = request.subarray(2, 2 + n).toString(), b = request.subarray(2 + n).toString();
    assert.ok(files.get(a) instanceof Buffer && writable(b), `rename ${a} -> ${b}`);
    assert.ok(![...handles.values()].some(h => h.path === a), 'rename of an open file');
    files.set(b, files.get(a)); files.delete(a); return vfsStart({ count: 0 }, reply);
  }
  if (op === 0x070011) { // POLL
    const t = request.readUInt32LE(0); const c = completions.get(t); assert.ok(c, 'poll of unknown ticket');
    completions.delete(t); if (c.out) reply(c.out); return c.count;
  }
  // Immutable map.
  if (op === 0x070012) return reply(Buffer.from([1, 0, 1, 0]), 4);
  if (op === 0x070013) {
    assert.equal(request.toString(), '/assets/face.ldf'); mapped++;
    return reply(words(0x00010001, faceAddress, 0, face.length, 8, 1, 1, 7), 32);
  }
  if (op === 0x070014) { mapped--; return 0; }
  // Input
  if (op === 0x130002) { focus = true; return reply(words(1), 4); }
  if (op === 0x130003) {
    assert.ok(focus); if (!events.length) return 0;
    const [code, down, mods] = events.shift();
    return reply(words(0x02030001, 1, 1, code | (mods << 16) | ((down ? 9 : 8) << 24)), 16);
  }
  if (op === 0x130004) { focus = false; return 0; }
  // Display
  if (op === 0x120000) {
    const res = Buffer.alloc(20); request.copy(res, 0, 0, 3);
    switch (request[2]) {
    case 0: res[3] = 5; res.writeUInt16LE(320, 8); res.writeUInt16LE(320, 10); res.writeUInt16LE(640, 16); res[18] = 1; break;
    case 1: assert.ok(!display); display = true; res.writeUInt32LE(3, 8); break;
    case 2: {
      assert.ok(display); assert.equal(pending, 0, 'transfer before the previous one completed');
      assert.equal(request.length, 24 + 640);
      const y = request.readUInt16LE(14); assert.ok(y < 320);
      for (let x = 0; x < 320; x++) panel[y * 320 + x] = request.readUInt16LE(24 + 2 * x);
      rows++; res.writeUInt32LE(pending = nextTicket++, 4); break;
    }
    case 3: presented++; res.writeUInt32LE(pending = nextTicket++, 4); break;
    case 4: assert.equal(request.readUInt32LE(8), pending); pending = 0; res[3] = 1; if (request[3] === 2) frames++; break;
    case 6: assert.ok(display); display = false; pending = 0; break;
    default: throw Error('unexpected display operation ' + request[2]);
    }
    return reply(res);
  }
  // Audio: QUERY / ACQUIRE / WRITE / STATUS / START / RELEASE.
  if (op === 0x140000) {
    const res = Buffer.alloc(32); request.copy(res, 0, 0, 3);
    drain();
    switch (request[2]) {
    case 0: res[3] = 2; res.writeUInt32LE(RATE, 4); res.writeUInt32LE(RING / 2, 8); res[12] = 2; res[14] = 8; res[15] = 13;
      res.writeUInt32LE(RATE, 16); res.writeUInt32LE(256, 20); res.writeUInt16LE(512, 24); break;
    case 1: audio = true; res.writeUInt32LE(1, 4); break;
    case 2: {
      assert.ok(audio && request.length > 16 && request.length <= 528);
      const payload = request.subarray(16);
      const n = Math.min(payload.length / 4, RING - queued);
      if (statusAt >= 0 && payload.length === 512) blockInstr.push(instructions - statusAt);
      statusAt = -1;
      queued += n; audioFrames += n; audible += payload.some(v => v !== 0) ? 1 : 0;
      res.writeUInt32LE(n, 4); break;
    }
    case 3: res[3] = started ? 2 : 1; res.writeUInt32LE(queued, 8); res.writeUInt32LE(RING - queued, 12); res.writeUInt32LE(underruns, 20);
      statusAt = instructions; break;
    case 4: assert.ok(audio); started = true; lastDrain = now; break;
    case 7: assert.ok(audio); audio = false; break;
    default: throw Error('unexpected audio operation ' + request[2]);
    }
    return reply(res);
  }
  throw Error('unexpected SDK operation 0x' + op.toString(16));
}

function invoke(operation) {
  cpu.PC = entry; cpu.regs.msp = top; r[13] = top; r[14] = returned | 1;
  r[0] = api; r[1] = 12; r[2] = operation; r[3] = 0;
  for (let n = 0; n < 40_000_000; n++) {
    const pc = cpu.PC;
    low = Math.min(low, r[13]);
    assert.ok(r[13] >= bottom && r[13] <= top, 'XAP stack escaped reservation');
    if (pc === returned) {
      stepMax = Math.max(stepMax, n);
      const sc = perScene[scene] || (perScene[scene] = { instructions: 0, modelMs: 0, steps: 0 });
      sc.instructions += n; sc.modelMs += STEP_US / 1000; sc.steps++;
      heavy.push({ instructions: n, scene, ops: stepOps }); heavy.sort((a, b) => b.instructions - a.instructions); heavy.length = Math.min(heavy.length, 6);
      stepOps = {};
      return r[0] | 0;
    }
    if (pc === callback) { r[0] = dispatch(); cpu.PC = r[14] & ~1; continue; }
    assert.ok(pc >= base && pc < base + header(24), 'XAP left code at ' + pc.toString(16));
    const opcode = chip.readUint16(pc);
    const dest = ((opcode & 0x80) >> 4) | (opcode & 7);
    cpu.executeInstruction();
    instructions++;
    // Existing Phase 9 RP2350JS correction for Thumb high-register ADD.
    if ((opcode & 0xff78) === 0x4478 && dest < 13 && cpu.PC === pc + 2) r[dest] = (r[dest] + 2) >>> 0;
  }
  throw Error('entry did not return');
}

const STEP_US = 4000;
function step(n = 1) { for (let i = 0; i < n; i++) { now += STEP_US; const s = invoke(2); assert.equal(s, 0x100, 'STEP returned ' + s + ' ' + printed); } }
function steps(ms) { step(Math.ceil(ms * 1000 / STEP_US)); }
const K = { up: 0xb5, down: 0xb6, left: 0xb4, right: 0xb7, enter: 13, esc: 27, tab: 9, f: n => 0x80 + n };
function key(code, mods = 0) { events.push([code, true, mods], [code, false, mods]); step(2); }
function ch(c, mods = 0) { key(c.charCodeAt(0), mods); }
function shot(name) { if (outDir) png(path.join(outDir, name + '.png')); }
// Let the 5 fps idle redraw (or 30 fps while playing) catch up. Frames
// only count presents: an unchanged screen sends nothing.
function untilFrame() { steps(260); }

reload();
assert.equal(invoke(0), 0);
steps(300);
assert.ok(frames >= 1 && rows >= 320, 'first frame sends every row');
shot('model-01-start');
// File screen: the SD songs are listed.
scene = 'file-list'; key(K.f(6));
steps(400);
untilFrame();
shot('model-02-files');
// Open Silicon Dawn (two-pass load).
const list = children('/sd/ltracker').sort();
const target = list.indexOf('SILICON.LTR');
assert.ok(target >= 0);
for (let i = 0; i < target; i++) key(K.down);
scene = 'load'; key(K.enter);
steps(1500);
assert.ok(!/failed/i.test(printed), printed);
// Play for 6 model seconds on the pattern screen, then the mixer.
const blocksBefore = blockInstr.length;
scene = 'play-pattern'; key(K.enter);
steps(4000);
untilFrame();
shot('model-03-pattern-playing');
scene = 'play-mixer'; key(K.f(5));
steps(2000);
untilFrame();
shot('model-04-mixer');
scene = 'edit-idle'; key(K.enter); // stop
steps(300);
// Edit a new song: File screen, N (new song; the loaded song is unmodified).
key(K.f(6)); steps(300);
ch('n'); steps(200);
key(K.f(1)); steps(100);
ch(' ');
for (const c of 'qwer') ch(c);
ch(' ');
untilFrame();
shot('model-05-edited');
// Ctrl+S saves /data/ltracker/SONG.LTR through TMP + SYNC + RENAME.
scene = 'save'; ch('s', 0x01);
steps(1500);
const saved = files.get('/data/ltracker/SONG.LTR');
assert.ok(saved instanceof Buffer && saved.subarray(0, 4).toString() === 'LTRK', 'song saved');
assert.ok(!files.has('/data/ltracker/SONG.TMP'), 'temporary renamed away');
writeFileSync(path.join(outDir || '.', 'model-saved-SONG.LTRK'), saved);
// Change a setting (theme) so quitting writes SETTINGS.BIN.
scene = 'settings'; key(K.f(7)); key(K.down); key(K.right); steps(200);
untilFrame();
shot('model-06-settings-light');
// Still screen, no input: the idle redraw rate decides the cost.
scene = 'idle'; steps(3000);
// Quit: Esc to the pattern screen, then Esc twice.
scene = 'quit'; key(K.esc); key(K.esc); key(K.esc);
let status = 0x100;
for (let i = 0; i < 400 && status === 0x100; i++) { now += STEP_US; status = invoke(2); }
assert.equal(status, 0, 'quit returns 0: ' + printed);
assert.ok(files.get('/data/ltracker/SETTINGS.BIN') instanceof Buffer, 'settings saved on exit');
assert.equal(invoke(4), 0);
assert.equal(invoke(5), 0);
assert.ok(!focus && !display && !audio && mapped === 0 && handles.size === 0, 'every device and lease released');

const played = blockInstr.slice(blocksBefore).filter(n => n > 0).sort((a, b) => a - b);
const pct = p => played[Math.min(played.length - 1, Math.ceil(played.length * p / 100) - 1)];
const result = {
  module: path.basename(modulePath), ramBytes: top - base, stackBytes: top - low, stackReserve: top - bottom,
  frames, rowsSent: rows, presents: presented, audioFrames, audibleWrites: audible, underrunsModelled: underruns,
  maxInstructionsPerStep: stepMax,
  heaviestSteps: heavy.map(h => ({ instructions: h.instructions, scene: h.scene })),
  // Instructions per model second while each scene ran (model time is
  // STEP_US per STEP; it is not CPU time).
  instructionsPerSecond: Object.fromEntries(Object.entries(perScene).map(([k, v]) => [k, Math.round(v.instructions * 1000 / v.modelMs)])),
  audioBlockInstructions: { count: played.length, max: played[played.length - 1], p95: pct(95), p99: pct(99), median: pct(50) },
  log: printed.trim(),
};
console.log(JSON.stringify(result, null, 1));
if (outDir) writeFileSync(path.join(outDir, 'model-result.json'), JSON.stringify(result, null, 1));

// ------------------------------------------------------------ faults
// A second session on the same /data: corrupt and truncated songs on the
// card, a WRITE that fails, a RENAME that fails. The song in memory and the
// file already saved must survive each fault, and the app must keep running.
reload();
const song = files.get('/sd/ltracker/CRYSTAL.LTR');
const bad = Buffer.from(song); bad[bad.length >> 1] ^= 0x5a;
files.set('/sd/ltracker/CRYSTAL.LTR', bad);
files.set('/sd/ltracker/TRUNC.LTR', song.subarray(0, song.length - 40));
const SAVED = '/data/ltracker/SONG.LTR';
const save = () => { ch('s', 0x01); steps(1500); };
const openEntry = name => {
  key(K.f(6)); steps(600);
  const list = [...children('/data/ltracker').filter(n => /\.LTRK?$/.test(n)).sort(), ...children('/sd/ltracker').filter(n => /\.LTRK?$/.test(n)).sort()];
  const at = list.indexOf(name); assert.ok(at >= 0, name);
  for (let i = 0; i < 30; i++) key(K.up);
  for (let i = 0; i < at; i++) key(K.down);
  key(K.enter); steps(1500);
};
assert.equal(invoke(0), 0);
steps(300);
save();
const before = Buffer.from(files.get(SAVED));
openEntry('CRYSTAL.LTR');            // CRC mismatch: rejected in the validate pass
save();
assert.ok(files.get(SAVED).equals(before), 'corrupt file left the song unchanged');
openEntry('TRUNC.LTR');              // truncated: rejected
save();
assert.ok(files.get(SAVED).equals(before), 'truncated file left the song unchanged');
shot('model-07-fault-bad-file');
// Edit, then a save whose 2nd WRITE fails: the old file stays.
key(K.f(1)); ch(' '); ch('q'); ch('w'); ch(' ');
opCount = {}; fault = { op: 0x07000b, at: 2 };
save();
assert.ok(files.get(SAVED).equals(before), 'failed WRITE kept the previous file');
// RENAME fails: the old file stays.
opCount = {}; fault = { op: 0x070010, at: 1 };
save();
assert.ok(files.get(SAVED).equals(before), 'failed RENAME kept the previous file');
// Faults cleared: the edit is saved.
fault = null;
save();
const after = files.get(SAVED);
assert.ok(!after.equals(before) && after.subarray(0, 4).toString() === 'LTRK', 'save works after the faults');
shot('model-08-fault-recovered');
// Esc until the app exits (how many depends on the screen state).
let st = 0x100;
for (let k = 0; k < 6 && st === 0x100; k++) {
  events.push([K.esc, true, 0], [K.esc, false, 0]);
  for (let i = 0; i < 100 && st === 0x100; i++) { now += STEP_US; st = invoke(2); }
}
assert.equal(st, 0, 'quit after faults');
assert.equal(invoke(4), 0);
assert.equal(invoke(5), 0);
assert.ok(!focus && !display && !audio && mapped === 0 && handles.size === 0, 'released after faults');
console.log('faults: corrupt CRC, truncated file, WRITE completion error, RENAME error: song and saved file preserved, app kept running');
console.log('PASS: LTRACKER.XAP ARM-model qualification (instruction model, not hardware)');
