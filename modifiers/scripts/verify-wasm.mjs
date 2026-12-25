// Loads the wasm32 build of preset-modifiers (wasm-check/) and holds it to the
// native results: Oblique's kernel bytes for every fixture config, the resolved
// specs (cos/sin, cross geometry, offsets) bit for bit, the mark-id checksums,
// a crop equal to the full render, and the noise fixtures. Run by `just check-wasm`.
import fs from "node:fs";

const here = new URL("..", import.meta.url).pathname;
const wasmPath = new URL("../../target/wasm32-unknown-unknown/release/preset_modifiers_wasm_check.wasm", import.meta.url).pathname;
const { instance } = await WebAssembly.instantiate(fs.readFileSync(wasmPath), {});
const ex = instance.exports;
const read = (name) => fs.readFileSync(here + "fixtures/" + name);
const PATTERN = { lines: 0, dashes: 1, crosses: 2, stipple: 3 };
const PARAMS = 13;

const bad = [];
const check = (ok, what) => { if (!ok) { bad.push(what); console.log("FAIL", what); } };

const paramsArray = (p, frame = { origin: [0, 0], scale: 1 }) => new Float64Array([
  PATTERN[p.pattern], p.layers, p.spacing, p.angle, p.weight, p.pen, p.cross_size, p.cross_aspect, p.jitter, p.seed,
  frame.origin[0], frame.origin[1], frame.scale,
]);

// Copies into wasm memory and returns the pointer. memory.buffer is re-read each
// time: a call can grow it.
function put(bytes) {
  const ptr = ex.alloc(bytes.byteLength);
  new Uint8Array(ex.memory.buffer, ptr, bytes.byteLength).set(new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength));
  return ptr;
}

function hatch(tone, w, h, p, frame, wantMarks) {
  const tp = put(tone), pp = put(paramsArray(p, frame));
  const op = ex.alloc(w * h * 8);
  const mp = wantMarks ? ex.alloc(w * h * 4) : 0;
  const f64 = ex.hatch(tp, w, h, pp, op, mp) === 1;
  const cov = Buffer.from(new Uint8Array(ex.memory.buffer, op, w * h * (f64 ? 8 : 4)));
  const marks = wantMarks ? new Uint32Array(ex.memory.buffer.slice(mp, mp + w * h * 4)) : null;
  return { cov, marks, f64 };
}

function fnv(marks) {
  let h = 0xcbf29ce484222325n;
  for (const b of new Uint8Array(marks.buffer, marks.byteOffset, marks.byteLength)) {
    h ^= BigInt(b);
    h = (h * 0x100000001b3n) & 0xffffffffffffffffn;
  }
  return h.toString(16).padStart(16, "0");
}

// 1. Oblique's bytes, and the mark-id checksums.
const fixtures = JSON.parse(read("fixtures.json"));
const outputs = read("outputs.bin");
const marksGolden = JSON.parse(read("marks.json"));
const tones = {};
let identical = 0;
for (const c of fixtures) {
  tones[c.tone] ??= read("tones/" + c.tone + ".bin");
  const tone = new Float32Array(tones[c.tone].buffer.slice(tones[c.tone].byteOffset, tones[c.tone].byteOffset + tones[c.tone].length));
  const r = hatch(tone, c.w, c.h, c.params, undefined, true);
  const want = outputs.subarray(c.offset, c.offset + c.length);
  check((r.f64 ? "float64" : "float32") === c.dtype, c.name + ": precision");
  const same = r.cov.equals(want);
  check(same, c.name + ": coverage differs from Oblique's kernel");
  check(fnv(r.marks) === marksGolden[c.name], c.name + ": mark ids differ from native");
  identical += same;
}
console.log("coverage identical to Oblique:", identical, "of", fixtures.length);

// 2. The resolved specs: cos, sin and powf-free maths, bit for bit.
const specs = JSON.parse(read("specs.json"));
const bits = read("specs.bin");
const all = new BigUint64Array(bits.buffer.slice(bits.byteOffset, bits.byteOffset + bits.length));
const cap = 1 << 16;
const dp = ex.alloc(cap * 8);
let specBad = 0;
for (const s of specs) {
  const pp = put(paramsArray(s.params));
  const n = ex.spec_dump(pp, dp, cap);
  const got = new BigUint64Array(ex.memory.buffer.slice(dp, dp + n * 8));
  const want = all.subarray(s.offset, s.offset + s.count);
  if (n !== s.count || got.some((v, i) => v !== want[i])) { specBad++; check(false, "spec " + JSON.stringify(s.params)); }
}
console.log("specs identical:", specs.length - specBad, "of", specs.length);

// 3. A crop with its own frame equals the full render (here, in wasm).
{
  const [w, h] = [200, 150];
  const tone = new Float32Array(w * h).map((_, i) => 0.5 + 0.4 * Math.sin((i % w) * 0.13) * Math.cos(Math.floor(i / w) * 0.11));
  const [cx, cy, cw, ch] = [61, 47, 70, 52];
  const crop = new Float32Array(cw * ch);
  for (let y = 0; y < ch; y++) crop.set(tone.subarray((cy + y) * w + cx, (cy + y) * w + cx + cw), y * cw);
  for (const scale of [1, 1.7, 2]) {
    for (const p of fixtures.filter((f) => ["lines-l2", "dashes-jitter", "crosses-l2", "crosses-jitter-l2"].includes(f.name)).map((f) => f.params)) {
      const full = hatch(tone, w, h, p, { origin: [0, 0], scale }, true);
      const part = hatch(crop, cw, ch, p, { origin: [cx / scale, cy / scale], scale }, true);
      const size = full.f64 ? 8 : 4;
      // Margin: the cell-based patterns read tone around the pixel, so leave out a border of two cells.
      const m = p.pattern === "lines" || p.pattern === "dashes" ? 0 : Math.ceil(p.spacing * scale * 6);
      let diff = 0;
      for (let y = m; y < ch - m; y++) for (let x = m; x < cw - m; x++) {
        const a = full.cov.subarray(((cy + y) * w + cx + x) * size, ((cy + y) * w + cx + x + 1) * size);
        const b = part.cov.subarray((y * cw + x) * size, (y * cw + x + 1) * size);
        if (!a.equals(b) || full.marks[(cy + y) * w + cx + x] !== part.marks[y * cw + x]) diff++;
      }
      check(diff === 0, "crop != full for " + p.pattern + " scale " + scale + " (" + diff + " px)");
    }
  }
}

// 4. Noise: every fixture point, bit for bit.
{
  let total = 0, same = 0;
  for (const c of JSON.parse(read("noise.json")).cases) {
    const n = c.points.length;
    const seed = new TextEncoder().encode(c.seed);
    const le = Buffer.from(c.points.flat().join(""), "hex").swap64();
    const points = new Float64Array(le.buffer.slice(le.byteOffset, le.byteOffset + le.length));
    const sp = put(seed), pp = put(points), op = ex.alloc(n * 16);
    ex.noise(sp, seed.length, c.dim, pp, n, op);
    const got = Buffer.from(new Uint8Array(ex.memory.buffer.slice(op, op + n * 16))).swap64().toString("hex");
    const want = [...c.raw, ...c.normalized];
    want.forEach((w, i) => { total++; same += got.slice(i * 16, i * 16 + 16) === w; });
  }
  check(same === total, "noise differs from native");
  console.log("noise values identical:", same, "of", total);
}

if (bad.length) { console.log(bad.length, "FAILED"); process.exit(1); }
console.log("wasm32 matches native");
