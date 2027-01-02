import { failedAs, failureOf, type Why } from '@mlearn/runtime-client';
import type { FileProblem, Reach, Setup } from '@mlearn/contracts';
import { text, type Phrase, type Said } from '@mlearn/texts';

export interface Failure {
  readonly message: Said;
  readonly detail: Said | null;
  /** What the runtime said about it, for a screen that offers a way out. */
  readonly why?: Why | null;
}

/** What is said about a service that cannot be reached, or nothing where the screen knows better. */
export function unreachable({ service, why }: Pick<Why & { kind: 'unreachable' }, 'service' | 'why'>): Phrase | null {
  switch (service) {
    case 'anki': return ankiUnreachable(why);
    case 'provider': case 'watch_together': case 'voice': return null;
  }
}
function ankiUnreachable(why: Reach): Phrase {
  switch (why) {
    case 'no_address': return text('anki.needsAddress');
    case 'this_device': return text('anki.ownAddress');
    case 'refuses': return text('anki.refused');
    case 'silent': case 'not_here': case 'too_fast': return text('anki.notRunning');
  }
}
function needed(what: Setup): Phrase | null {
  switch (what) {
    case 'anki_target': return text('anki.unconfigured');
    case 'anki_notes': return text('anki.typeUnknown');
    case 'language': return text('failure.noLanguage');
    case 'clips': return text('failure.noClips');
    case 'words': return text('failure.noWords');
    case 'voice': return null;
  }
}
function refusedFile(why: FileProblem): Phrase | null {
  switch (why) {
    case 'unknown_kind': return text('source.unknownFile');
    case 'unreadable': return text('file.unreadable');
    case 'not_text': return text('file.notText');
    case 'locked': return text('file.locked');
    case 'too_long': return text('file.tooLong');
    case 'no_lines': return text('file.noLines');
    case 'empty': return text('file.empty');
    case 'not_importable': return text('exchange.rejected');
    case 'newer_anki': return text('exchange.newerAnki');
    case 'damaged': return text('backup.damaged');
    case 'older': return text('backup.older');
    case 'newer': return text('backup.newer');
    case 'no_backup': return text('backup.notABackup');
    case 'no_place': return text('file.noPlace');
    case 'unheard': return text('file.unheard');
  }
}

/**
 * What a kind of failure says by itself: what happened and what to do. Nothing where only the screen knows what was
 * tried; then its own sentence stands. A new kind has to answer here.
 */
function describe(why: Why): Phrase | null {
  switch (why.kind) {
    case 'busy': return text('failure.busy');
    case 'changed': return why.what === 'file' ? text('exchange.fileChanged') : null;
    case 'needs_setup': return needed(why.what);
    case 'unreachable': return unreachable(why);
    case 'refused': return refusedFile(why.why);
    case 'too_large': return text('file.tooLarge', { bytes: why.megabytes * 1024 ** 2 });
    case 'too_many': return text('file.tooMany', { most: why.most });
    case 'other_language': return text('failure.otherLanguage', { language: why.language });
    case 'no_space': return text('failure.noSpace');
    case 'no_permission': return text('failure.noPermission');
    case 'missing': return why.what === 'word' ? text('failure.noEntry') : null;
    case 'cancelled': case 'source_missing': case 'not_ready': case 'too_much': case 'declined': case 'bug': return null;
  }
}

/** What to do about it, where only the screen can say what happened. It stands after the sentence of the screen. */
function advice(why: Why): Phrase | null {
  switch (why.kind) {
    case 'source_missing': return why.part === 'original' ? text('failure.openFileAgain') : null;
    case 'not_ready': return text('failure.stillPreparing');
    case 'too_much': return why.what === 'message' ? text('failure.chooseLess') : null;
    // The screens that look for a line, a package or others to watch with say themselves what to do.
    case 'missing': case 'changed': case 'busy': case 'cancelled': case 'needs_setup': case 'unreachable': case 'too_large': case 'too_many': case 'other_language': case 'no_space':
    case 'no_permission': case 'refused': case 'declined': case 'bug': return null;
  }
}
const sentence = (why: Why, tried: Said): Said => {
  const next = advice(why);
  return describe(why) ?? (next ? text('failure.withAdvice', { tried, next }) : tried);
};

let keep: (sentence: string) => void = () => {};
/** Where the sentences of libraries go. Set once, when there is a runtime that has a log. */
export const keepFailuresIn = (log: (sentence: string) => void): void => { keep = log; };

/**
 * What a screen says about a call that did not work. The runtime tells a kind and never a sentence; where the kind says
 * nothing by itself, `message` does. Of our own mistakes only the number is shown, under which the log has the rest.
 * What a library or a browser says goes into the log as well and is never shown.
 */
export function failure(error: unknown, message: Said): Failure {
  const why = failureOf(error);
  if (why) return explained(why, message);
  const sentence = error instanceof Error ? error.message : typeof error === 'string' ? error : '';
  if (sentence) keep(sentence);
  return { message, detail: null };
}

/** The same for what the runtime tells beside an answer, such as the end of an installation. */
export const explained = (why: Why, message: Said): Failure => ({ message: sentence(why, message), why,
  detail: (why.kind === 'bug' || why.kind === 'declined') && why.number !== null ? text('failure.number', { number: why.number }) : null });

/** Whether the same request would fail the same way for ever, so that a screen offers no second try. */
export const isFinal = (failed: Failure | null): boolean =>
  failed?.why?.kind === 'other_language' || failed?.why?.kind === 'missing' && failed.why.what === 'word';

export const cancelled = (error: unknown): boolean => failedAs(error, 'cancelled')
  || typeof error === 'object' && error !== null && 'code' in error && error.code === 'cancelled';
