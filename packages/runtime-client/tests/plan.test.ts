/// <reference types="node" />
import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { ScopeCoverage } from '@mlearn/contracts';
import { isScopeCoverage } from '../src/planProtocol';
import { isAssessmentDraws } from '../src/reviewProtocol';

function coverage(): ScopeCoverage {
  return {
    packageId: 'package', packageRevision: 'revision', outcomeId: 'package:list',
    groups: [
      { group: 'package:a', label: 'A', availability: { state: 'available' }, targets: 12, shared: 4 },
      { group: 'package:b', label: 'B', availability: { state: 'unavailable', reason: { kind: 'unsupplied', reason: 'No items' } }, targets: 0, shared: 0 },
    ],
    distinctTargets: 12, overlappingTargets: 4,
    requirements: [{ requirement: 'package:r', label: 'R', capability: 'package:meaning', unavailableGroups: ['package:b'],
      counts: { known: 1, inferredKnown: 1, inferredUnknown: 1, unknown: 0, untracked: 9 } }],
    assessments: [{ assessment: 'package:check', label: 'Check', timeLimitSeconds: 300, grading: 'self_graded', checkedOptions: 4, items: 10, unavailable: null }],
    limits: [{ kind: 'not_official', provenance: 'community_list' }, { kind: 'unavailable_group', group: 'package:b', label: 'B' }],
  };
}

test('coverage rejects an unavailable group that claims members and more overlap than targets', () => {
  assert.equal(isScopeCoverage(coverage()), true);
  const broadened = coverage();
  broadened.groups[1]!.targets = 3;
  assert.equal(isScopeCoverage(broadened), false);
  const overlap = coverage();
  overlap.overlappingTargets = 13;
  assert.equal(isScopeCoverage(overlap), false);
  const official = coverage();
  official.limits.push({ kind: 'sample', drawn: 11, pool: 10, section: 'S' });
  assert.equal(isScopeCoverage(official), false);
});

test('an assessment draw stays in one package revision without repeating an item', () => {
  const item = (targetId: string, packageRevision = 'revision') =>
    ({ packageId: 'package', packageRevision, targetId, capabilities: ['package:meaning'], source: null });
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
