// Writes fixtures/noise.json from Map & Territory's own noise: its TypeScript
// (1D, 2D, 3D) and, for 2D, its Rust as well, which must agree to the bit.
// Run: just noise-fixtures [map-and-territory checkout]  (only reads it; needs node 24 and rustc)
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import { registerHooks, stripTypeScriptTypes } from "node:module";
import { pathToFileURL } from "node:url";

const app = process.argv[2].replace(/^~/, process.env.HOME);
const crate = new URL("..", import.meta.url).pathname;

// The app's sources import without extensions and one dependency ships TypeScript
// under node_modules, so strip the types here rather than let node refuse.
registerHooks({
  resolve(spec, context, next) {
    if (spec === "@preset.nz/math") return { url: pathToFileURL(app + "/node_modules/@preset.nz/math/src-ts/index.ts").href, shortCircuit: true };
    if (spec.startsWith(".") && context.parentURL?.endsWith(".ts") && !spec.endsWith(".ts")) spec += ".ts";
    return next(spec, context);
  },
  load(url, context, next) {
    if (!url.endsWith(".ts")) return next(url, context);
    return { format: "module", source: stripTypeScriptTypes(fs.readFileSync(new URL(url), "utf8")), shortCircuit: true };
  },
});
const { createPerlinNoise } = await import(pathToFileURL(app + "/src/lib/noise.ts").href);

const hex = (n) => { const b = Buffer.alloc(8); b.writeDoubleBE(n); return b.toString("hex"); };

// Number seeds reach the TypeScript as numbers; the crate takes their decimal text.
const seeds = ["seed", "forest:breaks", "ümlaut 🎲", "", "3.14", "-7.5", 0, 42, 4294967295];
const big = 2 ** 31;
const coords = [
  0, 1, -1, 255, 256, -256, -257, 0.5, -0.5, 0.3713, -57.1, 1.9137, -140.2, 12.75,
  1e-12, -1e-12, 1e6 + 0.5, big + 0.25, -big - 0.75, 2 ** 32 + 0.5, 1e12 + 0.125, -1e15 - 0.375, 2 ** 53, -(2 ** 60),
];
// Four lattice points, then eight that walk the list: each seed starts further on,
// and each axis steps at its own stride.
const points = (dim, s) => [
  ...[[0, 0, 0], [1, 1, 1], [-1, -1, -1], [255, 256, -257]].map((p) => p.slice(0, dim)),
  ...Array.from({ length: 8 }, (_, i) => s * 8 + i).map((i) =>
    Array.from({ length: dim }, (_, axis) => coords[(i * (2 * axis + 1) + 9 * axis) % coords.length])),
];

const cases = [];
for (const [s, seed] of seeds.entries()) {
  const ts = createPerlinNoise(seed);
  for (const dim of [1, 2, 3]) {
    const pts = points(dim, s);
    cases.push({
      seed: String(seed),
      number: typeof seed === "number",
      dim,
      points: pts.map((p) => p.map(hex)),
      raw: pts.map((p) => hex(ts[`noise${dim}D`](...p))),
      normalized: pts.map((p) => hex(ts[`normalized${dim}D`](...p))),
    });
  }
}

// The app's Rust Perlin, cut out of its module and built on its own.
const rs = fs.readFileSync(app + "/crates/map-and-territory-model/src/noise.rs", "utf8");
const source = rs.slice(rs.indexOf("/// Seeded 2D Perlin noise;"));
const main = `
fn main() {
    for line in std::io::stdin().lines() {
        let line = line.unwrap();
        let f: Vec<&str> = line.split('\\t').collect();
        let n = |s: &str| f64::from_bits(u64::from_str_radix(s, 16).unwrap());
        let (p, x, y) = (Perlin::new(f[0]), n(f[1]), n(f[2]));
        println!("{:016x} {:016x}", p.noise_2d(x, y).to_bits(), p.normalized_2d(x, y).to_bits());
    }
}
`;
const work = crate + "../target/noise-gen/";
fs.mkdirSync(work, { recursive: true });
fs.writeFileSync(work + "main.rs", source + main);
execFileSync("rustc", ["--edition", "2021", "-O", "-A", "dead_code", "-o", work + "rs2d", work + "main.rs"], { stdio: "inherit" });
const flat = cases.filter((c) => c.dim === 2);
const input = flat.flatMap((c) => c.points.map((p) => [c.seed, ...p].join("\t"))).join("\n");
const rust = execFileSync(work + "rs2d", { input }).toString().trim().split("\n");
const want = flat.flatMap((c) => c.raw.map((r, i) => r + " " + c.normalized[i]));
const differ = want.filter((w, i) => w !== rust[i]).length;
if (rust.length !== want.length || differ) throw new Error(`2D: Rust and TypeScript differ at ${differ} of ${want.length}`);

const from = execFileSync("git", ["-C", app, "rev-parse", "--short", "HEAD"]).toString().trim();
const total = cases.reduce((n, c) => n + c.points.length, 0);
const body = cases.map((c) => "    " + JSON.stringify(c)).join(",\n");
fs.writeFileSync(crate + "fixtures/noise.json", `{\n  "from": "map-and-territory ${from}",\n  "cases": [\n${body}\n  ]\n}\n`);
console.log(`${total} points; 2D: Rust = TypeScript at all ${want.length}`);
