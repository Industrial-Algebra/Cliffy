// Reviewer's near.mjs (round 5), with absolute roots: 10,000 points exactly on the
// circle of radius 1e-10 in the (scalar, e12) plane — forbidden grades for a pure
// vector — against the default tolerance. Counts distances that differ and verdicts
// that flip between the two builds.
import {readFileSync} from 'node:fs';
const [oldRoot, headRoot] = process.argv.slice(2);
const mods = [];
for (const root of [oldRoot, headRoot]) {
  const path = root + '/cliffy-wasm/pkg/cliffy_wasm';
  const {initSync, Manifold} = await import(path + '.js');
  initSync({module: readFileSync(path + '_bg.wasm')});
  mods.push(new Manifold('v').withPureVector());
}
const [a, b] = mods;
let n = 0, k = 0, oldPass = 0, newPass = 0, toPass = 0, toFail = 0;
for (let j = 1; j < 10001; j++) {
  const x = j / 10001 * 1e-10;
  const y = Math.sqrt(1e-20 - x * x);
  const p = Float64Array.of(x, 0, 0, y, 0, 0, 0, 0);
  const d = a.distance(p), e = b.distance(p);
  if (d !== e) n++;
  oldPass += a.contains(p) ? 1 : 0; newPass += b.contains(p) ? 1 : 0;
  if (a.contains(p) !== b.contains(p)) { if (b.contains(p)) toPass++; else toFail++; if (k++ < 5) console.log(x, y, d, e, a.verify(p).isPass(), b.verify(p).isPass()); }
}
console.log(JSON.stringify({distances_differ: n, verdicts_flip: k, fail_to_pass: toPass, pass_to_fail: toFail, old_pass: oldPass, new_pass: newPass}));
