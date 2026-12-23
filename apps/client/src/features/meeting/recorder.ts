import type { Act, AnalyzedToken, Meeting, Source } from '@mlearn/contracts';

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
    /** The stretch of the film it belongs to, in milliseconds. */
    readonly played: [number, number] | null;
    readonly words: readonly SceneWord[];
}
export type PreparedMeeting = Omit<Meeting, 'commandId' | 'minutesEast'>;

interface Open {
    readonly scene: Scene;
    readonly began: number;
    readonly words: Map<number, SceneWord>;
    readonly opened: { ms: number; start: number }[];
    readonly replays: Act[];
}

/** A text that only flew past was not met. */
const GLANCE_MS = 500;
const STEP_MS = 1000;
/** As many words as one meeting takes. */
const WORDS = 1024;

const keyOf = ({ packageId, source }: Scene) => JSON.stringify([packageId, source.id, source.revision]);

/** Turns what is in view into meetings: one for each text, sent when it leaves the view. */
export class MeetingRecorder {
    private readonly open = new Map<string, Open>();
    private last: readonly Scene[] = [];
    private paused = false;
    private owedReplay: [number, number] | null = null;

    constructor(private readonly send: (meeting: PreparedMeeting) => void, private readonly now: () => number) {}

    /** Everything that is in view now. What is missing has left. */
    show(scenes: readonly Scene[]) {
        this.last = scenes;
        if (this.paused) return;
        const present = new Map(scenes.map(scene => [keyOf(scene), scene]));
        for (const [key, open] of this.open) {
            if (present.has(key)) continue;
            this.open.delete(key);
            this.finish(open);
        }
        for (const [key, scene] of present) {
            let open = this.open.get(key);
            if (!open) {
                open = { scene, began: this.now(), words: new Map(), opened: [], replays: [] };
                this.open.set(key, open);
            }
            for (const word of scene.words) {
                const before = open.words.get(word.token.start);
                open.words.set(word.token.start, before ? { token: word.token,
                    soundShown: before.soundShown || word.soundShown,
                    meaningShown: before.meaningShown || word.meaningShown } : word);
            }
        }
        if (this.owedReplay && this.open.size) {
            const source = this.owedReplay;
            this.owedReplay = null;
            this.replayed(source);
        }
    }

    /** A word was looked up, in a text that is in view or somewhere else. */
    opened({ start, ...scene }: Scene & { readonly start: number }) {
        const open = this.open.get(keyOf(scene));
        const word = scene.words.find(({ token }) => token.start === start);
        if (open) {
            if (word && !open.words.has(start)) open.words.set(start, word);
            open.opened.push({ ms: this.now() - open.began, start });
        } else if (word) {
            this.finish({ scene, began: this.now(), words: new Map([[start, word]]), opened: [{ ms: 0, start }], replays: [] });
        }
    }

    /** A stretch of the film was played again. */
    replayed(source: [number, number]) {
        if (!this.open.size) { this.owedReplay = source; return; }
        for (const { began, replays } of this.open.values()) {
            const ms = this.now() - began;
            const last = replays.at(-1);
            // Dragging the bar back is one replay, not one for each step.
            if (last && 'replay' in last && ms - last.replay.ms < STEP_MS && Math.abs(last.replay.source[0] - source[1]) < STEP_MS)
                replays[replays.length - 1] = { replay: { ms, source: [source[0], last.replay.source[1]] } };
            else replays.push({ replay: { ms, source } });
        }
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

    private finish({ scene, began, words, opened, replays }: Open) {
        const shownMs = this.now() - began;
        if (shownMs < GLANCE_MS && !opened.length && !replays.length) return;
        const met = [...words.values()].filter(({ token }) => token.candidates.length).sort((a, b) => a.token.start - b.token.start);
        for (let from = 0; from < met.length; from += WORDS) {
            const part = met.slice(from, from + WORDS);
            const looked = opened.flatMap(({ ms, start }): Act[] => {
                const entry = part.findIndex(({ token }) => token.start === start);
                return entry < 0 ? [] : [{ open: { ms, entry } }];
            });
            this.send({ packageId: scene.packageId, at: scene.at, source: scene.source, began, shownMs, played: scene.played,
                things: part.map(({ token, soundShown, meaningShown }) => ({
                    place: [token.start, token.end], candidates: token.candidates, soundShown, meaningShown,
                })),
                acts: [...looked, ...replays].slice(0, WORDS) });
        }
    }
}
