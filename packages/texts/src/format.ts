import type { Language } from './languages';

/** The only place that asks the system how a language writes a number, a date or a list. */
const kept = new Map<string, unknown>();
function keep<T>(language: Language, name: string, make: (tag: string) => T): T {
  const id = `${language} ${name}`;
  if (!kept.has(id)) kept.set(id, make(language === 'xx-long' ? 'en' : language));
  return kept.get(id) as T;
}
const numbers = (language: Language, name: string, options: Intl.NumberFormatOptions) =>
  keep(language, name, tag => new Intl.NumberFormat(tag, options));
const dates = (language: Language, name: string, options: Intl.DateTimeFormatOptions) =>
  keep(language, name, tag => new Intl.DateTimeFormat(tag, options));

export const plural = (language: Language, count: number) => keep(language, 'plural', tag => new Intl.PluralRules(tag)).select(count);
export const number = (language: Language, value: number) => numbers(language, 'number', {}).format(value);
/** A number as it is, such as that of a page: 1234 and never 1,234, and every digit after the point. */
export const numeral = (language: Language, value: number) => numbers(language, 'numeral', { useGrouping: false, maximumFractionDigits: 20 }).format(value);
const measured = (name: string, digits: number) => (language: Language, value: number) =>
  numbers(language, name, { useGrouping: false, minimumFractionDigits: digits, maximumFractionDigits: digits }).format(value);
/** A measured number with one digit after the point, 2.0, or with two, 2.00. */
export const tenths = measured('tenths', 1), hundredths = measured('hundredths', 2);
/** `value` is a share: 0.5 is 50 %. */
export const percent = (language: Language, value: number) => numbers(language, 'percent', { style: 'percent', maximumFractionDigits: 0 }).format(value);
const units = ['kilobyte', 'megabyte', 'gigabyte'] as const;
/** So many bytes in the largest unit they fill, as this language writes it: 2.5 MB, 2,5 Mo. */
const sized = (name: string, digits: (value: number) => Intl.NumberFormatOptions) => (language: Language, bytes: number): string => {
  const step = bytes < 1024 ** 2 ? 0 : bytes < 1024 ** 3 ? 1 : 2;
  const value = bytes / 1024 ** (step + 1), shown = digits(value);
  return numbers(language, `${name} ${step} ${shown.maximumFractionDigits}`, { style: 'unit', unit: units[step], ...shown }).format(value);
};
/** With one digit after the point where there is only one before it. */
export const size = sized('size', value => ({ maximumFractionDigits: value < 10 ? 1 : 0 }));
/** The size of one file, always with one digit after the point. */
export const filesize = sized('filesize', () => ({ minimumFractionDigits: 1, maximumFractionDigits: 1 }));
/** A length of time in ms, as a player shows it: 1:05 or 1:02:05. */
export function duration(language: Language, value: number): string {
  const whole = Math.max(0, Math.floor(value / 1000));
  const two = (part: number) => numbers(language, 'two digits', { minimumIntegerDigits: 2, useGrouping: false }).format(part);
  const [hours, minutes, seconds] = [Math.floor(whole / 3600), Math.floor(whole / 60) % 60, whole % 60];
  return hours ? `${number(language, hours)}:${two(minutes)}:${two(seconds)}` : `${number(language, minutes)}:${two(seconds)}`;
}
const full = { year: 'numeric', month: 'short', day: 'numeric' } as const, minutes = { hour: '2-digit', minute: '2-digit' } as const;
export const date = (language: Language, at: number) => dates(language, 'date', full).format(at);
export const datetime = (language: Language, at: number) => dates(language, 'datetime', { dateStyle: 'medium', timeStyle: 'short' }).format(at);
export const time = (language: Language, at: number) => dates(language, 'time', minutes).format(at);
/** A time of day to the second, for a record of what happened when. */
export const clock = (language: Language, at: number) => dates(language, 'clock', { ...minutes, second: '2-digit' }).format(at);
/** A day of this year, where there is little room. */
export const day = (language: Language, at: number) => dates(language, 'day', { month: 'short', day: 'numeric' }).format(at);
export const month = (language: Language, at: number) => dates(language, 'month', { year: 'numeric', month: 'long' }).format(at);
const spans = [['year', 365], ['month', 30], ['week', 7], ['day', 1]] as const;
/** The day of the calendar a moment falls on, as a number that rises by one each day, also where a day has 23 or 25 hours. */
function dayOf(at: number, zone?: string): number {
  const parts = dates('en', `day ${zone ?? ''}`, { year: 'numeric', month: 'numeric', day: 'numeric', ...(zone ? { timeZone: zone } : {}) }).formatToParts(at);
  const [year, month, day] = (['year', 'month', 'day'] as const).map(name => Number(parts.find(part => part.type === name)?.value));
  return Date.UTC(year!, month! - 1, day) / 86_400_000;
}
/** How long ago a moment was, in days of the learner's calendar: today, yesterday, 3 days ago. */
export function ago(language: Language, at: number, now: number, zone?: string): string {
  const days = Math.max(0, dayOf(now, zone) - dayOf(at, zone));
  const [unit, length] = spans.find(([, least]) => days >= least * (least === 1 ? 1 : 2)) ?? spans[3];
  return keep(language, 'ago', tag => new Intl.RelativeTimeFormat(tag, { numeric: 'auto' })).format(-Math.floor(days / length), unit);
}
/** Where the items of a list stand, and what stands between them. Our English is British: no comma before the "and". */
export const list = (language: Language, items: readonly string[]) =>
  keep(language, 'list', tag => new Intl.ListFormat(tag === 'en' ? 'en-GB' : tag, { style: 'long', type: 'conjunction' })).formatToParts(items);
/** The same without an "and", where the items only stand beside each other. */
export const series = (language: Language, items: readonly string[]) =>
  keep(language, 'series', tag => new Intl.ListFormat(tag, { style: 'short', type: 'unit' })).formatToParts(items);
/** The languages the learner prefers, as this system says. A phone names one. */
export const systemLanguages = (): readonly string[] => typeof navigator !== 'undefined' && navigator.languages?.length
  ? navigator.languages : [new Intl.DateTimeFormat().resolvedOptions().locale];
/** The name of a language in the language of the interface, from its code, such as that of a track in a video. */
export function language(shown: Language, code: string): string {
  try { return keep(shown, 'language', tag => new Intl.DisplayNames([tag], { type: 'language' })).of(code) ?? code; } catch { return code; }
}
/** Whether two codes name different languages. The system knows which ones mean the same, such as `ger` and `de`; what it
 * does not know is no other language. */
export function isOtherLanguage(one: string | null, other: string | null): boolean {
  const [first, second] = [one, other].map(code => {
    const base = code?.split('-')[0] ?? 'und', name = language('en', base);
    return base === 'und' || name === base ? null : name;
  });
  return !!first && !!second && first !== second;
}
/** The name of a language in that language. */
export const endonym = (tag: string): string => new Intl.DisplayNames([tag], { type: 'language' }).of(tag) ?? tag;
