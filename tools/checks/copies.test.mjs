import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { copies, grown, reasons } from './copies.mjs';

const original = `pub fn settle(birds: &[Bird], ceiling: u32, today: i64) -> Result<Vec<Bird>, Refusal> {
    let mut nest = Vec::with_capacity(birds.len());
    let mut grams = 0;
    for bird in birds {
        if bird.leaves < today || bird.heft == 0 {
            continue;
        }
        if grams + bird.heft > ceiling {
            return Err(Refusal::Heavy { grams, ceiling });
        }
        grams += bird.heft;
        nest.push(bird.clone());
    }
    nest.sort_by_key(|bird| (bird.leaves, bird.heft));
    let newest = nest.last().map_or(today, |bird| bird.leaves);
    for bird in &mut nest {
        bird.leaves = newest.max(bird.leaves + i64::from(bird.heft));
    }
    Ok(nest)
}
`;
const names = {
  settle: 'moor', birds: 'boats', bird: 'boat', Bird: 'Boat', ceiling: 'berths', today: 'tide', nest: 'harbour', grams: 'tons',
  leaves: 'sails', heft: 'bulk', Refusal: 'Warning', Heavy: 'Crowded', newest: 'farthest',
};
const renamed = Object.entries(names).reduce((source, [from, to]) => source.replaceAll(new RegExp(`\\b${from}\\b`, 'g'), to), original);

async function found(files, name) {
  const root = await mkdtemp(path.join(tmpdir(), 'copied-'));
  try {
    for (const [file, source] of Object.entries(files)) {
      await mkdir(path.dirname(path.join(root, file)), { recursive: true });
      await writeFile(path.join(root, file), source);
    }
    return (await copies(root, name)).map(copy => copy.places.map(place => place.file).sort());
  } finally {
    await rm(root, { recursive: true });
  }
}

test('a copy is seen once, also under other names', async () => {
  const [same, other] = [{ 'a.rs': original, 'b.rs': original }, { 'a.rs': original, 'b.rs': renamed }];
  const both = [['a.rs', 'b.rs']];
  assert.deepEqual([await found(same, 'code'), await found(same, 'renamed')], [both, []]);
  assert.deepEqual([await found(other, 'code'), await found(other, 'renamed')], [[], both]);
});
test('what nobody writes by hand is no copy', async () => {
  const files = ['vendor/b.rs', 'fixtures/b.rs', 'generated/b.rs', 'tests/b.rs'];
  assert.deepEqual(await found({ 'a.rs': original, ...Object.fromEntries(files.map(file => [file, original])) }, 'code'), []);
});

const copy = (one, other) => ({ places: [{ file: one }, { file: other }] });
const why = reasons('| `b.rs` | `a.rs` | 1 | Two formats that only look alike. |\n| `c.rs` | `d.rs` | 1 | |\n');
test('only more copies without a reason fail', () => {
  const more = (found, before) => grown(found, before, why).more;
  assert.equal(more([copy('a.rs', 'b.rs')], {}), 0, 'explained, whichever file comes first');
  assert.equal(more([copy('a.rs', 'b.rs'), copy('a.rs', 'b.rs')], {}), 1, 'a reason counts for its blocks only');
  assert.equal(more([copy('c.rs', 'd.rs')], {}), 1, 'an empty reason is none');
  assert.equal(more([copy('c.rs', 'd.rs')], { 'c.rs = d.rs': 1 }), 0, 'it was there before');
  assert.equal(more([copy('c.rs', 'new.rs')], { 'c.rs = d.rs': 1 }), 0, 'a file with another name is not one more');
});
