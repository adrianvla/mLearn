import type { ExchangeFormat, ExchangeGroup, ExchangeIssue, ExchangeTally, PluginSummary } from '@mlearn/contracts';
import { RuntimeError } from '@mlearn/runtime-client';
import { failure, type Failure } from '../failure';

export const formatLabel: Record<ExchangeFormat, string> = {
  mlearn_v2: 'mLearn 2 profile',
  mlearn_archive: 'mLearn archive',
  anki: 'Anki',
};

const codeMessage: Record<string, string> = {
  exchange_rejected: 'This file can’t be imported. It isn’t a supported export, or it is damaged or too large.',
  exchange_newer_anki: 'This package uses a newer Anki format. In Anki, export it again with “Support older Anki versions” selected.',
  exchange_package: 'Install this language before importing into it.',
  exchange_stale: 'The file changed since it was checked. Choose it again.',
  anki_unconfigured: 'Choose a deck and note type first.',
};

export const peerMessage: Record<string, string> = {
  not_configured: 'Enter the address AnkiConnect listens on.',
  not_running: 'Anki isn’t reachable. Open Anki with AnkiConnect, then check again.',
  unavailable_here: 'This address points at this device. Enter the address of the computer running Anki.',
  rejected: 'Anki refused the request. Check that AnkiConnect is up to date, then try again.',
};

const folderRejected = 'This folder can’t be imported. It isn’t an mLearn 2 profile, or it was moved or can’t be opened.';

/** A refused profile folder names the folder, not a file; the runtime's reason stays under Details. */
export function exchangeFailure(cause: unknown, fallback: string, source: 'file' | 'folder' = 'file'): Failure {
  if (cause instanceof RuntimeError) {
    if (cause.code === 'anki_unavailable') return failure(cause, peerMessage[cause.message] ?? fallback);
    if (cause.code === 'exchange_rejected' && source === 'folder') return failure(cause, folderRejected);
    const known = codeMessage[cause.code];
    if (known) return failure(cause, known);
  }
  return failure(cause, fallback);
}

function reasonLabel(reason: ExchangeIssue['reason']): string {
  switch (reason) {
    case 'unmapped': return 'Kept, not used';
    case 'missing_media': return 'Missing files';
    case 'invalid': return 'Couldn’t be read';
    case 'conflict': return 'Changed in both places, yours kept';
    case 'rejected': return 'Refused';
    case 'missing_field': return 'No phrase field';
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

export function tallyText(tally: ExchangeTally): string {
  const parts = [`${tally.created} added`, `${tally.reused} already here`];
  if (tally.updated) parts.push(`${tally.updated} updated`);
  if (tally.reviews) parts.push(`${tally.reviews} past reviews kept`);
  if (tally.knowledgeAdded) parts.push(`${words(tally.knowledgeAdded)} recorded`);
  if (tally.knowledgePresent) parts.push(`${words(tally.knowledgePresent)} already recorded`);
  return parts.join(' · ');
}

function languageName(code: string): string | null {
  try { return new Intl.DisplayNames(undefined, { type: 'language' }).of(code) ?? null; }
  catch { return null; }
}

export type PackageOption = { readonly value: string; readonly label: string };

export function packageOptions(plugins: readonly PluginSummary[]): PackageOption[] {
  return plugins.filter(plugin => plugin.capabilities.includes('text.analyze.v1'))
    .map(plugin => ({ value: plugin.id, label: plugin.displayName ?? 'Language package' }));
}

export function groupLabel(group: ExchangeGroup, packages: readonly PackageOption[]): string {
  if (group.packageId) return packages.find(option => option.value === group.packageId)?.label ?? 'A language that isn’t installed';
  if (group.language) return languageName(group.language) ?? 'Another language';
  return 'Items';
}

/**
 * The package a group imports into by default: the one the source named, or one whose name matches
 * the source's language. A group in another language never defaults to an unrelated package.
 */
export function defaultPackage(group: ExchangeGroup, packages: readonly PackageOption[]): string {
  if (group.packageId) return packages.some(option => option.value === group.packageId) ? group.packageId : '';
  if (group.language) return packages.find(option => option.label === languageName(group.language!))?.value ?? '';
  return packages.length === 1 ? packages[0]!.value : '';
}

export const items = (count: number) => `${count} ${count === 1 ? 'item' : 'items'}`;
export const words = (count: number) => `${count} ${count === 1 ? 'word' : 'words'}`;
