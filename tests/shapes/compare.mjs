// Says from the pixels alone in whose letter shapes a character was drawn. It compares each character with the same one
// in known fonts of every language, after bringing both to one box, so that size, place and weight say nothing.
//   node tests/shapes/compare.mjs <screenshot.png> <apple|ios|windows|noto> [references.png]
// The references stand in the screenshot, or in a picture of their own where an app cannot name the fonts.
import { readFile } from 'node:fs/promises';
import { inflateSync } from 'node:zlib';
import { fileURLToPath } from 'node:url';

const { characters, tags, fonts } = JSON.parse(await readFile(new URL('shapes.json', import.meta.url), 'utf8'));
export const letters = [...characters];
const box = 40;
/** So much worse than the best may be chance: two fonts of one design that draw a character alike. */
const same = 0.02;
/** One font in another weight and size is up to 0.043 away from itself. Fonts of two languages that are no further apart
 * draw a character alike, such as 門, and then it cannot say which of the two it is. */
const alike = 0.045;

export function decode(png) {
  let at = 8, width = 0, height = 0, channels = 0;
  const data = [];
  while (at < png.length) {
    const length = png.readUInt32BE(at), type = png.toString('latin1', at + 4, at + 8), body = png.subarray(at + 8, at + 8 + length);
    if (type === 'IHDR') {
      width = body.readUInt32BE(0); height = body.readUInt32BE(4);
      channels = { 2: 3, 6: 4 }[body[9]];
      if (!channels || body[12] || ![8, 16].includes(body[8])) throw new Error('Expected a plain colour screenshot');
      data.depth = body[8] / 8;
    } else if (type === 'IDAT') data.push(body);
    at += length + 12;
  }
  const raw = inflateSync(Buffer.concat(data)), pixel = channels * data.depth, stride = width * pixel;
  const out = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)];
    for (let x = 0; x < stride; x++) {
      const left = x >= pixel ? out[y * stride + x - pixel] : 0, up = y ? out[(y - 1) * stride + x] : 0;
      const corner = x >= pixel && y ? out[(y - 1) * stride + x - pixel] : 0;
      let add = 0;
      if (filter === 1) add = left;
      else if (filter === 2) add = up;
      else if (filter === 3) add = (left + up) >> 1;
      else if (filter === 4) {
        const p = left + up - corner, a = Math.abs(p - left), b = Math.abs(p - up), c = Math.abs(p - corner);
        add = a <= b && a <= c ? left : b <= c ? up : corner;
      }
      out[y * stride + x] = raw[y * (stride + 1) + 1 + x] + add;
    }
  }
  return { width, height, rgb: (x, y) => [0, 1, 2].map(i => out[y * stride + x * pixel + i * data.depth]) };
}

/** Each group of rows stands in a frame of its own colour. */
const frames = {
  text: ([r, g, b]) => r > 170 && g < 120 && b > 170,
  document: ([r, g, b]) => g > 150 && r < 140 && b < 140,
  references: ([r, g, b]) => b > 170 && r < 120 && g < 120,
  heavy: ([r, g, b]) => r > 200 && g > 90 && g < 190 && b < 90,
  check: ([r, g, b]) => r < 120 && g > 150 && b > 170,
};
function inside(image, name) {
  const is = (x, y) => frames[name](image.rgb(x, y));
  const least = Math.min(200, image.width / 4);
  let left = Infinity, right = 0, top = Infinity, bottom = 0;
  for (let y = 0; y < image.height; y++) for (let x = 0, run = 0; x <= image.width; x++) {
    if (x < image.width && is(x, y)) { run++; continue; }
    if (run >= least) { left = Math.min(left, x - run); right = Math.max(right, x); top = Math.min(top, y); bottom = Math.max(bottom, y + 1); }
    run = 0;
  }
  if (!right) return null;
  const middle = Math.floor((top + bottom) / 2);
  let edge = 0;
  while (is(left + edge, middle)) edge++;
  // The colour can blend into the next pixel.
  return { left: left + edge, right: right - edge, top: top + edge, bottom: bottom - edge };
}

/** The ink of one character, stretched to one box and softened. */
function glyph(image, area) {
  const x0 = Math.ceil(area.left) + 1, x1 = Math.floor(area.right) - 1, y0 = Math.ceil(area.top) + 1, y1 = Math.floor(area.bottom) - 1;
  const light = (x, y) => { const [r, g, b] = image.rgb(x, y); return 0.299 * r + 0.587 * g + 0.114 * b; };
  const ground = light(x0, y0);
  const w = x1 - x0, ink = new Float64Array(w * (y1 - y0));
  let most = 0;
  for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) most = Math.max(most, ink[(y - y0) * w + x - x0] = Math.abs(light(x, y) - ground));
  if (most < 60) return null;
  let left = w, right = 0, top = y1 - y0, bottom = 0, amount = 0;
  ink.forEach((value, i) => {
    amount += value / most;
    if (value < most * 0.35) return;
    const x = i % w, y = Math.floor(i / w);
    left = Math.min(left, x); right = Math.max(right, x + 1); top = Math.min(top, y); bottom = Math.max(bottom, y + 1);
  });
  let out = new Float64Array(box * box);
  const steps = 4;
  for (let i = 0; i < out.length; i++) for (let s = 0; s < steps * steps; s++) {
    const x = left + (i % box + (s % steps + 0.5) / steps) / box * (right - left) - 0.5;
    const y = top + (Math.floor(i / box) + (Math.floor(s / steps) + 0.5) / steps) / box * (bottom - top) - 0.5;
    const fx = Math.floor(x), fy = Math.floor(y);
    for (const [dx, dy] of [[0, 0], [1, 0], [0, 1], [1, 1]]) {
      const px = fx + dx, py = fy + dy;
      if (px >= 0 && px < w && py >= 0 && py < y1 - y0)
        out[i] += ink[py * w + px] / most * (dx ? x - fx : 1 - x + fx) * (dy ? y - fy : 1 - y + fy) / steps / steps;
    }
  }
  for (let pass = 0; pass < 2; pass++) out = out.map((_, i) => {
    let sum = 0;
    for (let dy = -1; dy <= 1; dy++) for (let dx = -1; dx <= 1; dx++) {
      const x = i % box + dx, y = Math.floor(i / box) + dy;
      if (x >= 0 && x < box && y >= 0 && y < box) sum += out[y * box + x];
    }
    return sum / 9;
  });
  return { ink: out, amount: amount / ((right - left) * (bottom - top)) };
}
/** 0: the same shape. It is one minus the correlation, at the best of nine places. */
function distance(a, b) {
  let best = 1;
  for (let sy = -1; sy <= 1; sy++) for (let sx = -1; sx <= 1; sx++) {
    let n = 0, sa = 0, sb = 0, aa = 0, bb = 0, ab = 0;
    for (let y = 1; y < box - 1; y++) for (let x = 1; x < box - 1; x++) {
      const p = a.ink[y * box + x], q = b.ink[(y + sy) * box + x + sx];
      n++; sa += p; sb += q; aa += p * p; bb += q * q; ab += p * q;
    }
    best = Math.min(best, 1 - (ab - sa * sb / n) / Math.sqrt((aa - sa * sa / n) * (bb - sb * sb / n)));
  }
  return best;
}

export function rowsOf(image, name, count) {
  const area = inside(image, name);
  if (!area) return null;
  const w = (area.right - area.left) / letters.length, h = (area.bottom - area.top) / count;
  return Array.from({ length: count }, (_, row) => letters.map((_letter, column) => glyph(image, {
    left: area.left + column * w, right: area.left + (column + 1) * w, top: area.top + row * h, bottom: area.top + (row + 1) * h })));
}
/** The language whose fonts draw a character most like this, and how far away that and the expected one are. */
function named(drawn, column, wanted, references, families, undecided) {
  if (!drawn) return { language: 'nothing drawn', best: 1, own: 1 };
  const known = references.flatMap((row, at) => row[column] ? [{ language: families[at][0], font: families[at][1], glyph: row[column], away: distance(drawn, row[column]) }] : []);
  const nearest = known.reduce((a, b) => b.away < a.away ? b : a);
  const wantedOnes = known.filter(({ language }) => language === wanted);
  const own = Math.min(1, ...wantedOnes.map(({ away }) => away));
  const isWanted = own - nearest.away < same || wantedOnes.some(({ glyph }) => distance(nearest.glyph, glyph) < alike)
    || wantedOnes.some(({ font }) => undecided.some(pair => pair.fonts.includes(font) && pair.fonts.includes(nearest.font) && pair.columns.includes(column)));
  return { language: isWanted ? wanted : nearest.language, best: nearest.away, own };
}

/** On which characters two known fonts of different languages decide nothing: there they are closer to each other than one
 * of them is to itself in another size and weight. Only the known fonts say so, before any row of the app is judged. */
function undecidedPairs(regular, check, families) {
  return families.flatMap((one, a) => families.slice(0, a).flatMap((other, b) => one[0] === other[0] ? [] : [{ fonts: [one[1], other[1]],
    columns: letters.flatMap((_, column) => {
      const [oneHere, oneThere, otherHere, otherThere] = [regular[a], check[a], regular[b], check[b]].map(row => row[column]);
      const between = Math.min(...[oneHere, oneThere].flatMap(x => [otherHere, otherThere].map(y => distance(x, y))));
      return between < Math.max(distance(oneHere, oneThere), distance(otherHere, otherThere)) ? [column] : [];
    }) }]));
}
/** So many characters have to tell any two known fonts apart. Which ones differs: Noto draws 直骨角令 alike for ja and ko. */
const decisive = 4;

export function judge(rows, labels, references, families, undecided) {
  return rows.map((row, at) => {
    const results = row.map((drawn, column) => named(drawn, column, labels[at][0], references, families, undecided));
    return { label: labels[at], wrong: results.flatMap((result, column) => result.language === labels[at][0] ? []
      : [`${letters[column]} looks like ${result.language} (${result.best.toFixed(3)}, its own ${result.own.toFixed(3)})`]),
    worst: Math.max(...results.map(result => result.own)), ink: row.reduce((sum, drawn) => sum + (drawn?.amount ?? 0), 0) / row.length };
  });
}
const report = (title, results) => {
  console.log(title);
  for (const { label, wrong, worst, ink } of results)
    console.log(`  ${wrong.length ? 'WRONG' : 'right'}  ${label.join(' · ')}  (${letters.length - wrong.length}/${letters.length}, farthest ${worst.toFixed(3)}, ink ${ink.toFixed(3)})${wrong.map(text => `\n         ${text}`).join('')}`);
  return results.every(({ wrong }) => !wrong.length);
};

export async function compare(file, system, referenceFile = file) {
  const { plain, serif } = fonts[system];
  const families = [...plain, ...serif];
  const image = decode(await readFile(file));
  const known = referenceFile === file ? image : decode(await readFile(referenceFile));
  const regular = rowsOf(known, 'references', families.length);
  if (!regular) throw new Error('The reference fonts are not in the picture');
  // Heavy text is compared with heavy fonts as well. A phone has no room for more than the plain ones.
  const heavy = rowsOf(known, 'heavy', plain.length) ?? [];
  const references = [...regular, ...heavy], languages = [...families, ...heavy.length ? plain : []];
  // A font that is missing is drawn as another one, and would name the wrong language.
  families.forEach(([language, family], at) => {
    if (regular[at].some(drawn => !drawn)) throw new Error(`${family} does not have every character`);
    families.slice(0, at).forEach(([other, twin], before) => {
      const apart = letters.map((_, column) => distance(regular[at][column], regular[before][column]));
      if (Math.max(...apart) < same) throw new Error(`${family} (${language}) and ${twin} (${other}) are drawn alike: one of them is not installed`);
    });
  });
  let passes = true;
  // In a size and a weight that no reference has.
  const check = rowsOf(known, 'check', families.length);
  const undecided = check ? undecidedPairs(regular, check, families) : [];
  for (const { fonts: pair, columns } of undecided) {
    if (columns.length) console.log(`${pair.join(' and ')} decide nothing on ${columns.map(column => letters[column]).join('')}`);
    if (letters.length - columns.length < decisive) throw new Error(`${pair.join(' and ')} cannot be told apart`);
  }
  if (check) passes = report('The reference fonts themselves', judge(check, families, references, languages, undecided)) && passes;
  const text = rowsOf(image, 'text', tags.length * 2);
  const page = rowsOf(image, 'document', tags.length * 3);
  if (!text || !page) throw new Error('The drawn text is not in the picture');
  const results = judge(text, ['body', 'heading'].flatMap(role => tags.map(tag => [tag, role])), references, languages, undecided);
  passes = report('Interface text', results) && passes;
  // The language must not take the weight of a text role away.
  tags.forEach((tag, at) => {
    if (results[at + tags.length].ink < results[at].ink * 1.05) { passes = false; console.log(`  WRONG  ${tag}: a heading is not heavier than the body`); }
  });
  return report('Document and canvas', judge(page, ['serif', 'sans', 'canvas'].flatMap(font => tags.map(tag => [tag, font])), references, languages, undecided)) && passes;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [file, system, references] = process.argv.slice(2);
  if (!await compare(file, system, references)) { console.log('Some characters are drawn in the shapes of another language.'); process.exit(1); }
  console.log('Every character is drawn in the shapes of its own language.');
}
