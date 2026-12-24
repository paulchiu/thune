/**
 * Writes the golden fixtures from the prototype synth, which is not part of this repo:
 *   node crates/thune-synth/tools/golden.js <path to synth-core.js>
 */
const fs = require('fs'), path = require('path');
const Synth = require(path.resolve(process.argv[2]));
const OUT = path.join(__dirname, '../tests/golden');
/** Odd, so neighbouring frames get checked across the fixtures and nothing hides on a multiple of two. */
const STRIDE = 15;

const cases = Object.keys(Synth.PROFILES).flatMap((profile) => {
  const both = (o) => [false, true].map((up) => ({ profile, up, seed: 1, force: 0.6, variation: 1, sr: 48000, ...o }));
  return [...both({ id: 'f' }), ...both({ id: 'space' }), ...both({ id: 'q', seed: 2026, force: 0.85, variation: 0.5, sr: 44100 }),
    ...both({ id: 'enter', seed: 4000000000, force: 0, variation: 0, sr: 22050 }), ...both({ id: '/', seed: 9, force: 1.4, variation: 2 })];
});

let offset = 0;
const chunks = [];
const lines = cases.map(({ profile, ...o }) => {
  const [l, r] = Synth.render(profile, o);
  const picked = Float32Array.from({ length: 2 * Math.ceil(l.length / STRIDE) }, (_, i) => (i % 2 ? r : l)[(i >> 1) * STRIDE]);
  chunks.push(Buffer.from(picked.buffer));
  const line = [profile, o.id, o.up ? 'up' : 'down', o.seed, o.force, o.variation, o.sr, l.length, STRIDE, offset].join('\t');
  offset += picked.length;
  return line;
});
fs.mkdirSync(OUT, { recursive: true });
fs.writeFileSync(path.join(OUT, 'samples.f32'), Buffer.concat(chunks));
fs.writeFileSync(path.join(OUT, 'samples.tsv'), ['profile\tkey\tphase\tseed\tforce\tvariation\trate\tframes\tstride\toffset', ...lines].join('\n') + '\n');

const energy = (s) => s.reduce((sum, x) => sum + x * x, 0).toPrecision(10);
const energies = Object.keys(Synth.PROFILES).flatMap((profile) =>
  Object.keys(Synth.KEYS).flatMap((id) =>
    [false, true].map((up) => [profile, id, up ? 'up' : 'down', ...Synth.render(profile, { id, up }).map(energy)].join('\t'))));
fs.writeFileSync(path.join(OUT, 'energy.tsv'), ['profile\tkey\tphase\tleft\tright', ...energies].join('\n') + '\n');
