// Made from catalogue/en.json by `npm run texts`.
import type { Values } from './texts';

export interface Texts {
  readonly 'control.choose': Record<never, never>;
  readonly 'dialog.close': Record<never, never>;
  readonly 'failure.details': Record<never, never>;
  readonly 'image.loading': Record<never, never>;
  readonly 'image.magnifier': Record<never, never>;
  readonly 'inspector.close': { readonly panel: Values['text'] };
  readonly 'inspector.name': Record<never, never>;
  readonly 'inspector.open': Record<never, never>;
  readonly 'keyboard.done': Record<never, never>;
  readonly 'pdf.originalPage': { readonly page: Values['number'] };
  readonly 'reading.hide': { readonly reading: Values['quote'] };
  readonly 'reading.reveal': Record<never, never>;
  readonly 'review.grade.easy': Record<never, never>;
  readonly 'review.grade.fluent': Record<never, never>;
  readonly 'review.grade.missed': Record<never, never>;
  readonly 'review.grade.struggled': Record<never, never>;
  readonly 'sheet.collapse': { readonly panel: Values['text'] };
  readonly 'sheet.expand': { readonly panel: Values['text'] };
  readonly 'source.continue': { readonly title: Values['text'] };
  readonly 'source.page': { readonly page: Values['number'] };
  readonly 'source.pageRecognized': { readonly page: Values['number'] };
  readonly 'source.read': { readonly excerpt: Values['text'] };
}
