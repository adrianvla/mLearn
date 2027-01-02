import type { AnalyzedToken, ConversationMessage, Cue, DocumentRecord, Candidate, Environment, Source, SourceAnchor, SourceRecord } from '@mlearn/contracts';
import type { DrawnWriting } from '@mlearn/ui/writing';
import type { LookUp, MetText, MetWord } from './recorder';
import { candidatesOf } from '@mlearn/runtime-client';

const drawnIn = ({ look, writing }: DrawnWriting) => ({ look, ...(writing ? { writing } : {}) });

/** A text has one name, whether it is in view or a word in it is looked up from somewhere else. */
const text = {
    cue: (sourceId: string, revision: string | null, index: number | null): Source =>
        ({ id: `${sourceId}/${index ?? ''}`, revision: revision ?? '' }),
    block: (sourceId: string, content: string, parser: string, resource: string, block: string): Source =>
        ({ id: `${sourceId}/${resource}/${block}`, revision: `${content}/${parser}` }),
    region: (sourceId: string, content: string, recognition: number, resource: string, region: string): Source =>
        ({ id: `${sourceId}/${resource}/${region}`, revision: `${content}/${recognition}` }),
    message: (conversation: string, message: string, revision: number): Source =>
        ({ id: `${conversation}/${message}`, revision: String(revision) }),
};

function sourceOf({ sourceId, contentRevision, locator }: SourceAnchor): Source {
    switch (locator.kind) {
        case 'video': return text.cue(sourceId, locator.subtitleRevision, locator.cueIndex);
        case 'document': return text.block(sourceId, contentRevision, locator.parserRevision, locator.resource, locator.blockId);
        case 'image': return text.region(sourceId, contentRevision, locator.ocrRevision, locator.resourceId, locator.regionId);
        case 'message': return text.message(locator.conversationId, locator.messageId, locator.messageRevision);
    }
}

export type Help = Pick<MetWord, 'scaffolds'>;
/** What stands around a word: how it sounds, what it means, and whether its film spoke it. */
export const around = ({ sound = false, meaning = false, heard = false }: { readonly sound?: boolean; readonly meaning?: boolean; readonly heard?: boolean }): Help =>
    ({ scaffolds: [...sound ? ['sound_above' as const] : [], ...meaning ? ['meaning_beside' as const] : [], ...heard ? ['source_sound' as const] : []] });
/** What a film gives away of its lines now. What it gave earlier while a line stood there stays with it. */
export interface FilmHelp {
    /** The items whose meaning is shown beside the film. */
    readonly meanings: ReadonlySet<string>;
    readonly readings: boolean;
    /** It plays and can be heard, in the language of its subtitles. */
    readonly heard: boolean;
}
/** Whether a word is drawn with its reading, wherever readings are drawn at all. */
export const reads = ({ presentation }: { readonly presentation?: AnalyzedToken['presentation'] | null }) => !!presentation?.readings.length;
const plain = (tokens: readonly AnalyzedToken[], readings: boolean): MetWord[] =>
    tokens.map(token => ({ token, ...around({ sound: readings && reads(token) }) }));
/** A word of a subtitle. */
export const cueHelp = (token: AnalyzedToken, { meanings, readings, heard }: FilmHelp): Help =>
    around({ sound: readings && reads(token), meaning: candidatesOf(token).some(found => meanings.has(found.item)), heard });
/** A word of a page, where the author can have written the reading. */
export const passageHelp = (token: AnalyzedToken, authored: readonly { readonly start: number; readonly end: number }[], readings: boolean): Help =>
    around({ sound: readings && (reads(token) || authored.some(reading => reading.start < token.end && reading.end > token.start)) });

export function cueMetText(source: SourceRecord, packageId: string, writing: DrawnWriting, cue: Cue, tokens: readonly AnalyzedToken[], help: FilmHelp): MetText {
    const film = (ms: number) => Math.max(0, Math.round(ms - source.subtitleOffsetMs));
    return { packageId, environment: 'watch', ...drawnIn(writing), source: text.cue(source.id, source.subtitleRevision, cue.index),
        played: [film(cue.startMs), film(cue.endMs)],
        words: tokens.map(token => ({ token, ...cueHelp(token, help) })) };
}

/** The words of a passage between two places. */
export function passageMetText(source: DocumentRecord, packageId: string, writing: DrawnWriting, passage: { readonly resource: string; readonly blockId: string; readonly offset: number; readonly end: number },
    tokens: readonly AnalyzedToken[], authored: readonly { readonly start: number; readonly end: number }[], readings: boolean): MetText {
    const inView = tokens.filter(token => token.end > passage.offset && token.start < passage.end);
    return { packageId, environment: 'reader', ...drawnIn(writing), played: null,
        source: text.block(source.id, source.contentRevision, source.parserRevision, passage.resource, passage.blockId),
        words: inView.map(token => ({ token, ...passageHelp(token, authored, readings) })) };
}

/** An area of text on a page image. It is seen in its own print, so nothing is said about its letter shapes. */
export function regionMetText(source: DocumentRecord, packageId: string, resourceId: string, recognition: number, regionId: string,
    tokens: readonly AnalyzedToken[], readings: boolean): MetText {
    return { packageId, environment: 'reader', played: null, words: plain(tokens, readings),
        source: text.region(source.id, source.contentRevision, recognition, resourceId, regionId) };
}

export function messageMetText(message: ConversationMessage, conversationId: string, packageId: string, writing: DrawnWriting, tokens: readonly AnalyzedToken[], readings: boolean): MetText {
    return { packageId, environment: 'messenger', ...drawnIn(writing), played: null, source: text.message(conversationId, message.id, message.revision),
        words: plain(tokens, readings) };
}

/** The text a word was looked up in, and the help it was drawn with where it was opened. A word from a list has no text. */
export function lookUpMetText(environment: Environment, packageId: string, writing: DrawnWriting,
    { sourceForm, words, sourceAnchor, scaffolds }: Help & { readonly sourceForm: string; readonly words: readonly Candidate[]; readonly sourceAnchor: SourceAnchor | null }): LookUp {
    const locator = sourceAnchor?.locator;
    const before = locator && locator.kind !== 'video' ? locator.contextStart : 0;
    const start = locator ? before + locator.selectionStart : 0;
    const token = { start, end: locator ? before + locator.selectionEnd : 0, text: sourceForm,
        content: words.length ? { kind: 'word' as const, candidates: [...words] } : { kind: 'text' as const } };
    return { packageId, environment, ...(locator?.kind === 'image' ? {} : drawnIn(writing)), played: null, source: sourceAnchor ? sourceOf(sourceAnchor) : { id: environment, revision: '' },
        word: { token, scaffolds } };
}
