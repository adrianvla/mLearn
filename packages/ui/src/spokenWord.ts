import { quote, text, type Phrase } from '@mlearn/texts';

/** Where a state comes from is said as the screen shows it, with the "?" of a guess. */
const states: Readonly<Record<string, Phrase | undefined>> = { known: text('word.state.known'), inferred_known: text('word.state.knownGuess'),
  unknown: text('word.state.unknown'), inferred_unknown: text('word.state.unknownGuess'), untracked: text('word.state.untracked'),
  mixed: text('word.state.mixed'), unresolved: text('word.state.unresolved'), pending: text('word.state.pending'), unavailable: text('word.state.unavailable') };
export const spokenState = (state: string): Phrase => states[state] ?? text('word.state.unavailable');
/** A word as a screen reader says it: with its state, if the place shows one, and with how it is read where that is known. */
export const spokenWord = (word: string, state?: string, readings?: string): Phrase => !state
  ? readings ? text('word.withReading', { word: quote(word, null), reading: quote(readings, null) }) : text('word.alone', { word: quote(word, null) })
  : readings
  ? text('word.namedWithReadings', { word: quote(word, null), state: spokenState(state), readings: quote(readings, null) })
  : text('word.named', { word: quote(word, null), state: spokenState(state) });
