import type { ExchangeFormat, ExchangeGroup, ExchangeIssue, ExchangeTally } from '@mlearn/contracts';
import { RuntimeError } from '@mlearn/runtime-client';
import { text, type Phrase, type Said } from '@mlearn/texts';
import { failure, type Failure } from '../failure';
import type { LanguageOption } from '../linguistic';

export const formatLabel: Record<ExchangeFormat, Phrase> = {
  mlearn_archive: text('exchange.archive'),
  anki: text('exchange.anki'),
};

const codeMessage: Record<string, Phrase> = {
  exchange_rejected: text('exchange.rejected'),
  exchange_newer_anki: text('exchange.newerAnki'),
  exchange_package: text('exchange.languageMissing'),
  exchange_stale: text('exchange.fileChanged'),
  anki_unconfigured: text('anki.unconfigured'),
  anki_no_setup: text('anki.typeUnknown'),
};

export const peerMessage: Record<string, Phrase> = {
  not_configured: text('anki.needsAddress'),
  not_running: text('anki.notRunning'),
  unavailable_here: text('anki.ownAddress'),
  rejected: text('anki.refused'),
};

export function exchangeFailure(cause: unknown, fallback: Phrase): Failure {
  if (cause instanceof RuntimeError) {
    if (cause.code === 'anki_unavailable') return failure(cause, peerMessage[cause.message] ?? fallback);
    const known = codeMessage[cause.code];
    if (known) return failure(cause, known);
  }
  return failure(cause, fallback);
}

/** Whether the same request can end better another time. It never does once the file has to be chosen again or is refused as it is. */
export const canRetry = (cause: unknown) =>
  !(cause instanceof RuntimeError && ['exchange_stale', 'invalid_exchange'].includes(cause.code));

function reasonLabel(reason: ExchangeIssue['reason']): Phrase {
  switch (reason) {
    case 'unmapped': return text('issue.unmapped');
    case 'missing_media': return text('issue.missingMedia');
    case 'invalid': return text('issue.invalid');
    case 'conflict': return text('issue.conflict');
    case 'rejected': return text('issue.rejected');
    case 'missing_field': return text('issue.missingField');
  }
}

/** Issues as one line per reason, naming each subject once in the order reported. */
export function issueGroups(issues: readonly ExchangeIssue[]) {
  const groups = new Map<ExchangeIssue['reason'], string[]>();
  for (const issue of issues) {
    const subjects = groups.get(issue.reason) ?? [];
    if (!subjects.includes(issue.subject)) subjects.push(issue.subject);
    groups.set(issue.reason, subjects);
  }
  return [...groups].map(([reason, subjects]) => ({ reason, label: reasonLabel(reason), subjects }));
}

export const tallyText = ({ created, reused, updated, reviews }: ExchangeTally): Phrase => text('facts.line', { facts: [
  text('exchange.added', { count: created }), text('exchange.alreadyHere', { count: reused }),
  ...updated ? [text('exchange.updated', { count: updated })] : [], ...reviews ? [text('exchange.reviewsKept', { count: reviews })] : [],
] });

export function groupLabel(group: ExchangeGroup, packages: readonly LanguageOption<Said>[]): Said {
  if (group.packageId) return packages.find(option => option.value === group.packageId)?.label ?? text('exchange.unknownLanguage');
  return text('exchange.itemsTitle');
}

/** The package a group imports into by default: the one the source named, or the only one there is. */
export function defaultPackage(group: ExchangeGroup, packages: readonly LanguageOption<Said>[]): string {
  if (group.packageId) return packages.some(option => option.value === group.packageId) ? group.packageId : '';
  return packages.length === 1 ? packages[0]!.value : '';
}

