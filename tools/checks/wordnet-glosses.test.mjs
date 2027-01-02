import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const tools = fileURLToPath(new URL('..', import.meta.url));
/** One call of a function in wordnet_glosses.py. */
const call = (name, ...values) => JSON.parse(execFileSync('python3', ['-B', '-c', `
import json, sys
sys.path.insert(0, sys.argv[1])
import wordnet_glosses
print(json.dumps(getattr(wordnet_glosses, sys.argv[2])(*json.loads(sys.argv[3]))))
`, tools, name, JSON.stringify(values)], { encoding: 'utf8', timeout: 10_000 }));
const split = line => call('split', line);

test('a meaning, its example and a remark are three things', () => {
  assert.deepEqual(split("at or in or to any place; \"you can find this food anywhere\"; (`anyplace' is used informally for `anywhere')"),
    ['at or in or to any place', [['you can find this food anywhere', null, null]], ['‘anyplace’ is used informally for ‘anywhere’']]);
});

test('a semicolon in a meaning stays', () => {
  assert.deepEqual(split('estimated by comparison; not absolute or complete; "a relative stranger"'),
    ['estimated by comparison; not absolute or complete', [['a relative stranger', null, null]], []]);
});

test('who said it and what it means are no part of an example', () => {
  assert.deepEqual(split('in accord; "an agreeable person is a person who agrees with me"- Disraeli')[1],
    [['an agreeable person is a person who agrees with me', null, 'Disraeli']]);
  assert.deepEqual(split('on the side; "on her beam-ends" means heeled over on the side')[1],
    [['on her beam-ends', 'heeled over on the side', null]]);
});

for (const [line, means, examples] of [
  ['having a toe of a specified kind; "long-toed; "five-toed"', 'having a toe of a specified kind', ['long-toed', 'five-toed']],
  ['close in; darkness enclosed him"', 'close in', ['darkness enclosed him']],
  ['a local branch where postal services are available"', 'a local branch where postal services are available', []],
  ['like a boor, "he behaved boorishly at the party"', 'like a boor', ['he behaved boorishly at the party']],
  ['impossible to avoid or evade:"inescapable conclusion"', 'impossible to avoid or evade', ['inescapable conclusion']],
  ['a workplace; as in the expression "on the job"', 'a workplace; as in the expression "on the job"', []],
  ['promise of reward as in "carrot and stick"', 'promise of reward as in "carrot and stick"', []],
]) test(`only what is an example is taken out of: ${line}`, () => {
  const [told, shown, remarks] = split(line);
  assert.deepEqual([told, shown.map(([text]) => text), remarks], [means, examples, []]);
});

for (const [word, example, found] of [
  ['anywhere', 'you can find this food anywhere', ['anywhere']], ['go', 'She went home; he goes too', ['went', 'goes']],
  ['look_up', 'he looked up the word', ['looked up']], ['stop', 'the bus is stopping', ['stopping']],
  ['essential', 'substantive law', []], ['art', 'a part of it', []], ['café', 'Ärger im Café', ['Café']],
]) test(`"${word}" is marked where it stands in "${example}", in bytes`, () => {
  const bytes = Buffer.from(example);
  assert.deepEqual(call('places', word, example, { go: ['went', 'gone'] }).map(([from, to]) => bytes.subarray(from, to).toString()), found);
});
