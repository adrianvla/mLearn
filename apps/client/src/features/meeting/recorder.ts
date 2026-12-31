import type { Act, AnalyzedToken, Meeting, MetThing, Source, Tap } from '@mlearn/contracts';

/** A word in view, with the help that is drawn around it. */
export interface SceneWord {
    readonly token: AnalyzedToken;
    readonly soundShown: boolean;
    readonly meaningShown: boolean;
}
/** A text in view: a subtitle, a passage of a page or a message. */
export interface Scene {
    readonly packageId: string;
    readonly at: 'watch' | 'reader' | 'messenger' | 'knowledge';
    readonly source: Source;
    /** The writing it is drawn in, if this device has the letter shapes for it. A page image names none. */
    readonly writing?: string;
    /** How its letters are drawn. Another value: the same text was drawn again, in other letters. */
    readonly look?: string | null;
    /** The stretch of the film it belongs to, in milliseconds. */
    readonly played: [number, number] | null;
    readonly words: readonly SceneWord[];
}
/** A word that was opened, in its text. */
export type LookUp = Omit<Scene, 'words'> & { readonly word: SceneWord };
/** Where a word was opened, and the help that has stood around it there until now. */
export type OpenedAt = Pick<Tap, 'at' | 'thing'>;
export type PreparedMeeting = Omit<Meeting, 'commandId' | 'minutesEast'>;

interface Open {
    scene: Scene;
    readonly began: number;
    readonly words: Map<number, SceneWord>;
    readonly opened: { ms: number; start: number }[];
    readonly replays: Act[];
    /** The names its parts were sent under. */
    readonly commands: (string | undefined)[];
    /** It stood there in more than one look, so nothing is said about its letter shapes. */
    redrawn: boolean;
    changed: boolean;
}

/** A text that only flew past was not met. */
const GLANCE_MS = 500;
const STEP_MS = 1000;
/** As many words as one meeting takes. */
const WORDS = 1024;

const keyOf = ({ packageId, source }: Pick<Scene, 'packageId' | 'source'>) => JSON.stringify([packageId, source.id, source.revision]);

const begin = (scene: Scene, began: number, words: Open['words'] = new Map(), opened: Open['opened'] = []): Open =>
    ({ scene, began, words, opened, replays: [], commands: [], redrawn: false, changed: true });

const thingOf = ({ token, soundShown, meaningShown }: SceneWord): MetThing =>
    ({ place: [token.start, token.end], candidates: token.candidates, soundShown, meaningShown });

/** What helped once has helped. */
const helped = (word: SceneWord, before: SceneWord | undefined): SceneWord => ({ token: word.token,
    soundShown: word.soundShown || !!before?.soundShown, meaningShown: word.meaningShown || !!before?.meaningShown });

export const openedAt = ({ at, word }: LookUp): OpenedAt => ({ at, thing: thingOf(word) });

/** Takes a meeting, under the command of what was sent of it before, and returns its command. */
type Send = (meeting: PreparedMeeting, command: string | undefined, over: boolean) => string | undefined;

/**
 * Turns what is in view into meetings: one for each text, over when it leaves the view. It is also sent
 * while it goes on, because nothing can be sent any more once the app is ended.
 */
export class MeetingRecorder {
    private readonly open = new Map<string, Open>();
    private last: readonly Scene[] = [];
    private paused = false;
    private owedReplay: [number, number] | null = null;
    private waits = false;

    constructor(private readonly send: Send, private readonly now: () => number,
        private readonly later: (run: () => void, ms: number) => void) {}

    /** Everything that is in view now. What is missing has left. */
    show(scenes: readonly Scene[]) {
        this.last = scenes;
        if (this.paused) return;
        const present = new Map(scenes.map(scene => [keyOf(scene), scene]));
        for (const [key, open] of this.open) {
            if (present.has(key)) continue;
            this.open.delete(key);
            this.tell(open, true);
        }
        for (const [key, scene] of present) {
            let open = this.open.get(key);
            const redrawn = !!open && open.scene.look !== scene.look;
            // What was drawn again before it could be met is met from now on.
            if (!open || redrawn && !this.isMet(open)) this.open.set(key, open = begin(scene, this.now()));
            else if (redrawn) open.redrawn = true;
            // The system can say a moment after the text is there that it has the letter shapes for it.
            if (redrawn || scene.writing !== open.scene.writing) { open.scene = scene; open.changed = true; }
            for (const word of scene.words) {
                const before = open.words.get(word.token.start);
                const now = helped(word, before);
                open.changed ||= now.soundShown !== before?.soundShown || now.meaningShown !== before.meaningShown
                    || word.token.candidates.length !== before.token.candidates.length;
                open.words.set(word.token.start, now);
            }
        }
        this.keepSoon();
        if (this.owedReplay && this.open.size) {
            const source = this.owedReplay;
            this.owedReplay = null;
            this.replayed(source);
        }
    }

    /** A word was looked up, in a text that is in view or somewhere else. */
    opened(look: LookUp): () => OpenedAt {
        const { word, ...scene } = look;
        const start = word.token.start;
        const open = this.open.get(keyOf(scene));
        if (open) {
            const before = open.words.get(start);
            open.words.set(start, helped(before ? { ...word, token: before.token } : word, before));
            open.opened.push({ ms: this.now() - open.began, start });
            open.changed = true;
            this.keep();
        } else {
            this.tell(begin({ ...scene, words: [word] }, this.now(), new Map([[start, word]]), [{ ms: 0, start }]), true);
        }
        return this.openedAt(look);
    }

    /** The same without a look-up, for a panel that comes back with its text. */
    openedAt(look: LookUp): () => OpenedAt {
        const open = this.open.get(keyOf(look));
        return () => openedAt({ ...look, word: helped(look.word, open?.words.get(look.word.token.start)) });
    }

    /** A stretch of the film was played again. */
    replayed(source: [number, number]) {
        if (!this.open.size) { this.owedReplay = source; return; }
        for (const open of this.open.values()) {
            const { began, replays } = open;
            const ms = this.now() - began;
            open.changed = true;
            const last = replays.at(-1);
            // Dragging the bar back is one replay, not one for each step.
            if (last && 'replay' in last && ms - last.replay.ms < STEP_MS && Math.abs(last.replay.source[0] - source[1]) < STEP_MS)
                replays[replays.length - 1] = { replay: { ms, source: [source[0], last.replay.source[1]] } };
            else replays.push({ replay: { ms, source } });
        }
        this.keepSoon();
    }

    pause() {
        const scenes = this.last;
        this.show([]);
        this.last = scenes;
        this.paused = true;
    }

    resume() {
        this.paused = false;
        this.show(this.last);
    }

    private keepSoon() {
        if (this.waits || ![...this.open.values()].some(open => open.changed)) return;
        this.waits = true;
        this.later(() => { this.waits = false; this.keep(); this.keepSoon(); }, GLANCE_MS);
    }

    private keep() {
        for (const open of this.open.values()) if (open.changed) open.changed = !this.tell(open, false);
    }

    private isMet({ began, opened, replays }: Open) {
        return this.now() - began >= GLANCE_MS || opened.length > 0 || replays.length > 0;
    }

    /** `false`: it is not in view long enough yet to be met. */
    private tell(open: Open, over: boolean): boolean {
        if (!this.isMet(open)) return false;
        const { scene, began, words, opened, replays, commands, redrawn } = open;
        const shownMs = this.now() - began;
        const met = [...words.values()].filter(({ token }) => token.candidates.length).sort((a, b) => a.token.start - b.token.start);
        for (let from = 0; from < met.length; from += WORDS) {
            const part = met.slice(from, from + WORDS);
            const looked = opened.flatMap(({ ms, start }): Act[] => {
                const entry = part.findIndex(({ token }) => token.start === start);
                return entry < 0 ? [] : [{ open: { ms, entry } }];
            });
            const at = from / WORDS;
            commands[at] = this.send({ packageId: scene.packageId, at: scene.at, source: scene.source,
                ...(scene.writing && !redrawn ? { writing: scene.writing } : {}), began, shownMs, played: scene.played,
                things: part.map(thingOf),
                acts: [...looked, ...replays].slice(0, WORDS) }, commands[at], over);
        }
        return true;
    }
}
