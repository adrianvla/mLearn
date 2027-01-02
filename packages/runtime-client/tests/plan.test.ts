/// <reference types="node" />
import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { ScopeCoverage } from '@mlearn/contracts';
import { isLearningDecision, isScopeCoverage } from '../src/planProtocol';
import { createLearnerClient } from '../src/learnerClient';
import { isAssessmentDraws } from '../src/reviewProtocol';

function coverage(): ScopeCoverage {
  return {
    packageId: 'package', packageRevision: 'revision', outcomeId: 'package:list',
    groups: [
      { group: 'package:a', label: 'A', availability: { state: 'available' }, items: 12, shared: 4 },
      { group: 'package:b', label: 'B', availability: { state: 'unavailable', reason: { kind: 'unsupplied' } }, items: 0, shared: 0 },
    ],
    distinctItems: 12, overlappingItems: 4,
    requirements: [{ requirement: 'package:r', label: 'R', ability: 'package:meaning', unavailableGroups: ['package:b'],
      counts: { known: 1, inferredKnown: 1, inferredUnknown: 1, unknown: 0, untracked: 9 } }],
    assessments: [{ assessment: 'package:check', label: 'Check', timeLimitSeconds: 300, grading: 'self_graded', checkedOptions: 4, items: 10, unavailable: null }],
    limits: [{ kind: 'not_official', provenance: 'community_list' }, { kind: 'unavailable_group', group: 'package:b', label: 'B' }],
  };
}

test('coverage tells why an assessment is unavailable as a kind, never as a sentence', () => {
  const of = (unavailable: unknown) => { const value = coverage(); return isScopeCoverage({ ...value, assessments: value.assessments.map(row => ({ ...row, unavailable })) }); };
  assert.deepEqual([{ kind: 'outside_goal' }, { kind: 'no_group' }, { kind: 'too_few', section: 'Words' }].map(of), [true, true, true]);
  assert.deepEqual([{ kind: 'too_few' }, { kind: 'another' }, 'Covers groups outside this scope'].map(of), [false, false, false]);
});

test('coverage rejects an unavailable group that claims members and more overlap than targets', () => {
  assert.equal(isScopeCoverage(coverage()), true);
  const broadened = coverage();
  broadened.groups[1]!.items = 3;
  assert.equal(isScopeCoverage(broadened), false);
  const overlap = coverage();
  overlap.overlappingItems = 13;
  assert.equal(isScopeCoverage(overlap), false);
  const official = coverage();
  official.limits.push({ kind: 'sample', drawn: 11, pool: 10, section: 'S' });
  assert.equal(isScopeCoverage(official), false);
});

test('an assessment draw stays in one package revision without repeating an item', () => {
  const item = (itemId: string, packageRevision = 'revision') =>
    ({ packageId: 'package', packageRevision, itemId, abilities: ['package:meaning'], source: null });
  assert.equal(isAssessmentDraws([{ section: 's', items: [item('a'), item('b')], choices: [] }], 'package'), true);
  assert.equal(isAssessmentDraws([{ section: 's', items: [item('a')], choices: [] }, { section: 't', items: [item('a')], choices: [] }], 'package'), false);
  assert.equal(isAssessmentDraws([{ section: 's', items: [item('a'), item('b', 'other')], choices: [] }], 'package'), false);
  assert.equal(isAssessmentDraws([{ section: 's', items: [item('a')], choices: [] }], 'another'), false);
  // A checked draw fixes distinct alternatives for every item.
  const choice = (...distractors: string[]) => ({ seed: 1, distractors });
  assert.equal(isAssessmentDraws([{ section: 's', items: [item('a'), item('b')], choices: [choice('c'), choice('d')] }], 'package'), true);
  assert.equal(isAssessmentDraws([{ section: 's', items: [item('a'), item('b')], choices: [choice('c')] }], 'package'), false);
  assert.equal(isAssessmentDraws([{ section: 's', items: [item('a')], choices: [choice('c', 'c')] }], 'package'), false);
});

test('a next step names one action, and an unknown or repeated one is refused', () => {
  const decision = { action: { kind: 'review' }, others: [{ kind: 'read', sourceId: 'book', title: 'Book' }], gettingReady: false,
    dailyMinutes: null, deadline: null, goalLabel: null, learningAvailable: true };
  assert.equal(isLearningDecision(decision), true);
  assert.equal(isLearningDecision({ ...decision, others: [{ kind: 'review' }] }), false);
  assert.equal(isLearningDecision({ ...decision, action: { kind: 'teach' } }), false);
});

test('chances come back for exactly the links that were asked', async () => {
  const chance = { link: 'x:a>end', manages: 0.7, between: [0.5, 0.8], basis: 'answers', answers: 3, misses: 1, through: [] };
  const query = { packageId: 'x', links: [{ link: 'x:a>end', kind: 'means' }] };
  const reply = (chances: unknown) => createLearnerClient(async () => ({ type: 'link_chances', chances })).linkChances(query);
  assert.deepEqual(await reply([chance]), [chance]);
  const workedOut = { ...chance, basis: 'worked_out', answers: 0, misses: 0 };
  assert.deepEqual(await reply([workedOut]), [workedOut]);
  await assert.rejects(reply([{ ...chance, basis: 'guessed' }]), { failure: { kind: 'bug', number: null } });
  assert.equal(await reply(null), null);
  await assert.rejects(reply([{ ...chance, link: 'x:b>end' }]), { failure: { kind: 'bug', number: null } });
  await assert.rejects(reply([{ ...chance, manages: 1.2 }]), { failure: { kind: 'bug', number: null } });
  await assert.rejects(reply([]), { failure: { kind: 'bug', number: null } });
});
