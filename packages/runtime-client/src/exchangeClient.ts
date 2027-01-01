import type {
  ColumnPart, ColumnFinding, ImportedSet, ImportedSets, AnkiPeer, ColumnReason, AnkiSettings, ImportSetup, ExchangeCommand, ExchangeExportFormat, ExchangeIssue, ExchangeProgress, ExchangeResult,
  ExchangeTally, ImportedReview, ImportQuestion, Reach, MaterialId, MaterialOrigin, Request, Response,
} from '@mlearn/contracts';
import { RuntimeError } from './errors';

const encoder = new TextEncoder();
const object = (v: unknown): v is Record<string, unknown> => v !== null && typeof v === 'object' && !Array.isArray(v);
const text = (v: unknown, max: number): v is string => typeof v === 'string' && encoder.encode(v).length <= max;
const uint = (v: unknown): v is number => typeof v === 'number' && Number.isInteger(v) && v >= 0 && v <= 4294967295;
const int = (v: unknown): v is number => typeof v === 'number' && Number.isSafeInteger(v);
function list<T>(v: unknown, max: number, item: (value: unknown) => boolean): v is T[] {
  return Array.isArray(v) && v.length <= max && v.every(item);
}
const optional = (v: unknown, check: (value: unknown) => boolean) => v === null || check(v);
const formats = ['mlearn_archive', 'anki'];
const reasons = ['unmapped', 'missing_media', 'invalid', 'conflict', 'rejected', 'missing_field'];

const isIssue = (v: unknown): v is ExchangeIssue =>
  object(v) && reasons.includes(v.reason as string) && text(v.subject, 512) && uint(v.count);
const isTally = (v: unknown): v is ExchangeTally =>
  object(v) && uint(v.created) && uint(v.reused) && uint(v.updated) && uint(v.reviews) && list(v.issues, 200, isIssue);
const isProgress = (v: unknown): v is ExchangeProgress =>
  object(v) && uint(v.processed) && uint(v.total) && v.processed <= v.total
  && optional(v.next, n => uint(n) && n === v.processed) && optional(v.source, s => text(s, 64)) && isTally(v.tally);
const isReview = (v: unknown): v is ImportedReview =>
  object(v) && int(v.answeredAtMs) && uint(v.rating) && v.rating >= 1 && v.rating <= 4 && int(v.intervalDays) && uint(v.durationMs);
const isOrigin = (v: unknown): v is MaterialOrigin =>
  object(v) && formats.includes(v.format as string) && text(v.originId, 1024) && int(v.importedAtMs)
  && list(v.reviews, 500, isReview) && list(v.unmapped, 32, u => text(u, 512));
const isSettings = (v: unknown): v is AnkiSettings =>
  object(v) && uint(v.revision) && text(v.endpoint, 2048) && text(v.deck, 2048) && text(v.noteType, 2048);
const parts = Object.keys({
  language: true, word: true, reading: true, meaning: true, sound: true, sentence: true, picture: true,
} satisfies Record<ColumnPart, true>);
// A reason that is missing here is a type error, because every reply that names it would be refused.
const partReasons = Object.keys({
  chosen: true, own: true, read: true, agrees: true, holds_word: true, recordings: true, pictures: true, holds_more: true, nothing_left: true, only_one_left: true,
  close: true, partly: true, unread: true, unexplained: true, few: true,
} satisfies Record<ColumnReason, true>);
const states = ['unsure', 'ready', 'waiting', 'left_out'];
const name = (v: unknown) => text(v, 2048);
const isSetup = (v: unknown): v is ImportSetup =>
  object(v) && typeof v.leftOut === 'boolean' && optional(v.language, l => object(l) && optional(l.packageId, name) && name(l.name))
  && object(v.columns) && parts.slice(1).every(part => optional((v.columns as Record<string, unknown>)[part], name));
const isFinding = (v: unknown): v is ColumnFinding =>
  object(v) && parts.includes(v.part as string) && typeof v.sure === 'boolean' && partReasons.includes(v.reason as string);
const isSet = (v: unknown): v is ImportedSet =>
  object(v) && v.from === 'anki' && text(v.kind, 32) && name(v.name) && list(v.groups, 1000, g => object(g) && text(g.id, 32) && name(g.name)) && v.groups.length > 0
  && list(v.columnNames, 256, name) && uint(v.rows) && isSetup(v.setup) && list(v.findings, parts.length, isFinding) && v.findings.length === parts.length
  && states.includes(v.state as string) && typeof v.importable === 'boolean'
  && list(v.examples, 3, row => list(row, 256, value => text(value, 256)));
const isQuestion = (v: unknown): v is ImportQuestion =>
  object(v) && text(v.kind, 32) && list(v.groups, 1000, g => text(g, 32)) && v.groups.length > 0 && uint(v.rows)
  && parts.includes(v.part as string) && partReasons.includes(v.reason as string)
  && optional(v.language, l => object(l) && optional(l.packageId, name) && name(l.name))
  && text(v.value, 256) && optional(v.word, w => text(w, 256)) && list(v.card, 256, value => text(value, 256));
const isSets = (v: unknown): v is ImportedSets =>
  object(v) && optional(v.question, isQuestion) && uint(v.questions) && optional(v.source, s => text(s, 64)) && list(v.sets, 1000, isSet) && uint(v.left)
  && uint(v.read) && uint(v.total) && v.read <= v.total;
const reaches = Object.keys({
  no_address: true, this_device: true, silent: true, refuses: true, too_fast: true, not_here: true,
} satisfies Record<Reach, true>);
const isPeer = (v: unknown): v is AnkiPeer => {
  if (!object(v)) return false;
  switch (v.state) {
    case 'not_configured': return true;
    case 'unavailable': return reaches.includes(v.why as string);
    case 'connected': return list(v.decks, 1000, d => text(d, 512)) && list(v.noteTypes, 1000, d => text(d, 512));
    default: return false;
  }
};

function isResult(v: unknown): v is ExchangeResult {
  if (!object(v)) return false;
  switch (v.kind) {
    case 'preview': {
      const p = v.preview;
      return object(p) && text(p.source, 64) && formats.includes(p.format as string) && text(p.title, 512)
        && list(p.groups, 256, g => object(g)
          && optional(g.packageId, l => text(l, 128)) && uint(g.items) && uint(g.imported) && g.imported <= g.items)
        && uint(p.media) && uint(p.reviews) && list(p.issues, 200, isIssue);
    }
    case 'progress': return isProgress(v.progress);
    case 'released': return true;
    case 'exported': return object(v.exported) && uint(v.exported.items) && uint(v.exported.media) && uint(v.exported.reviews);
    case 'origins': return list(v.origins, 16, isOrigin);
    case 'anki_settings': return isSettings(v.settings);
    case 'imported_sets': return isSets(v.sets);
    case 'anki_status': return object(v.status) && isPeer(v.status.peer) && uint(v.status.linked);
    case 'anki_sent': return object(v.sent) && uint(v.sent.sent) && list(v.sent.issues, 200, isIssue)
      && optional(v.next, n => text(n, 512));
    default: return false;
  }
}

type Kind = ExchangeResult['kind'];

export function createExchangeClient(request: (request: Request, signal?: AbortSignal) => Promise<unknown>, identity: () => string) {
  async function read<K extends Kind>(command: ExchangeCommand, kind: K, signal?: AbortSignal): Promise<Extract<ExchangeResult, { kind: K }>> {
    const response = await request({ type: 'exchange', command }, signal);
    if (!object(response) || response.type !== 'exchange') throw new RuntimeError('protocol', 'Malformed exchange response.');
    const result = (response as Extract<Response, { type: 'exchange' }>).result;
    if (!isResult(result) || result.kind !== kind) throw new RuntimeError('protocol', 'Malformed exchange response.');
    return result as Extract<ExchangeResult, { kind: K }>;
  }
  return {
    inspectExchange: async (path: string) => (await read({ action: 'inspect', path }, 'preview')).preview,
    /** What was said about a file when it was staged. */
    stagedExchange: async (source: string, signal?: AbortSignal) => (await read({ action: 'staged', source }, 'preview', signal)).preview,
    importExchange: async (source: string, packageId: string, offset: number) =>
      (await read({ action: 'import', source, packageId, offset }, 'progress')).progress,
    releaseExchange: async (source: string) => { await read({ action: 'release', source }, 'released'); },
    exportExchange: async (path: string, format: ExchangeExportFormat) =>
      (await read({ action: 'export', path, format }, 'exported')).exported,
    materialOrigins: async (materialId: MaterialId) => (await read({ action: 'origins', materialId }, 'origins')).origins,
    ankiSettings: async (signal?: AbortSignal) => (await read({ action: 'read_anki' }, 'anki_settings', signal)).settings,
    async saveAnkiSettings(previous: AnkiSettings, value: Omit<AnkiSettings, 'revision'>) {
      const saved = (await read({ action: 'save_anki', commandId: identity(), expectedRevision: previous.revision, ...value }, 'anki_settings')).settings;
      if (saved.revision !== previous.revision + 1 || saved.endpoint !== value.endpoint) throw new RuntimeError('protocol', 'Malformed exchange response.');
      return saved;
    },
    checkAnki: async (signal?: AbortSignal) => (await read({ action: 'check_anki' }, 'anki_status', signal)).status,
    pullAnki: async (offset: number) => (await read({ action: 'pull_anki', offset }, 'progress')).progress,
    /** How the notes of a staged source are read, or those that are already here. A long list is read in several goes. */
    async importedSets(source: string | null, signal?: AbortSignal, onRead?: (read: number, total: number) => void) {
      for (;;) {
        const { sets } = await read({ action: 'imported_sets', source }, 'imported_sets', signal);
        if (sets.read === sets.total) return sets;
        signal?.throwIfAborted();
        onRead?.(sets.read, sets.total);
      }
    },
    setUpImported: async (source: string | null, set: ImportedSet, setup: ImportSetup) =>
      (await read({ action: 'set_up_imported', source, kind: set.kind, groups: set.groups.map(group => group.id), setup }, 'imported_sets')).sets,
    answerImported: async (source: string, { kind, groups, part }: ImportQuestion, right: boolean) =>
      (await read({ action: 'answer_imported', source, kind, groups, part, right }, 'imported_sets')).sets,
    /** From now on each group of this set is one by itself. */
    splitImported: async (source: string | null, set: ImportedSet) =>
      (await read({ action: 'split_imported', source, kind: set.kind, groups: set.groups.map(group => group.id) }, 'imported_sets')).sets,
    importRows: async (source: string, offset: number) => (await read({ action: 'import_rows', source, offset }, 'progress')).progress,
    sendToAnki: async (after: MaterialId | null) => {
      const result = await read({ action: 'send_to_anki', after }, 'anki_sent');
      return { sent: result.sent, next: result.next };
    },
  };
}
