// Made from catalogue/en.json by `npm run texts`.
import type { Values } from './texts';

export interface Texts {
  readonly 'control.busy': { readonly action: Values['text'] };
  readonly 'control.choose': Record<never, never>;
  readonly 'control.valued': { readonly name: Values['text']; readonly value: Values['text'] };
  readonly 'dialog.close': Record<never, never>;
  readonly 'explanation.name': Record<never, never>;
  readonly 'failure.details': Record<never, never>;
  readonly 'image.loading': Record<never, never>;
  readonly 'image.magnifier': Record<never, never>;
  readonly 'inspector.name': Record<never, never>;
  readonly 'inspector.open': Record<never, never>;
  readonly 'keyboard.done': Record<never, never>;
  readonly 'menu.current': { readonly action: Values['text'] };
  readonly 'panel.close': { readonly panel: Values['text'] };
  readonly 'pdf.originalPage': { readonly page: Values['numeral'] };
  readonly 'progress.part': { readonly name: Values['text']; readonly count: Values['number'] };
  readonly 'progress.share': { readonly share: Values['percent'] };
  readonly 'reading.hide': { readonly reading: Values['quote'] };
  readonly 'reading.reveal': Record<never, never>;
  readonly 'review.grade.easy': Record<never, never>;
  readonly 'review.grade.fluent': Record<never, never>;
  readonly 'review.grade.missed': Record<never, never>;
  readonly 'review.grade.struggled': Record<never, never>;
  readonly 'sheet.collapse': { readonly panel: Values['text'] };
  readonly 'sheet.expand': { readonly panel: Values['text'] };
  readonly 'source.continue': { readonly title: Values['text'] };
  readonly 'source.facts': { readonly detail: Values['text']; readonly more: Values['text'] };
  readonly 'source.page': { readonly page: Values['numeral'] };
  readonly 'source.pageRecognized': { readonly page: Values['numeral'] };
  readonly 'source.progress': { readonly title: Values['text'] };
  readonly 'source.read': { readonly excerpt: Values['text'] };
  readonly 'word.named': { readonly word: Values['quote']; readonly state: Values['text'] };
  readonly 'word.namedWithReadings': { readonly word: Values['quote']; readonly state: Values['text']; readonly readings: Values['quote'] };
  readonly 'word.state.known': Record<never, never>;
  readonly 'word.state.knownGuess': Record<never, never>;
  readonly 'word.state.mixed': Record<never, never>;
  readonly 'word.state.pending': Record<never, never>;
  readonly 'word.state.unavailable': Record<never, never>;
  readonly 'word.state.unknown': Record<never, never>;
  readonly 'word.state.unknownGuess': Record<never, never>;
  readonly 'word.state.unresolved': Record<never, never>;
  readonly 'word.state.untracked': Record<never, never>;
  readonly 'word.withReading': { readonly word: Values['quote']; readonly reading: Values['quote'] };
}
