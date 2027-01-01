/** Words for a model and never for a person: they stand in English whatever language the interface speaks, and in no catalogue.
 * An object, so that no component can draw it. What goes to a model takes them out with `toModel`. */
export interface Prompt { readonly toModel: string }
export const prompt = (...lines: readonly string[]): Prompt => ({ toModel: lines.join('\n') });
