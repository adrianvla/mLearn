import { languageOption, type LanguageOption } from '../linguistic';
import type { Contact, Conversation, ConversationContentStatus, ConversationPreview, PluginSummary } from '@mlearn/contracts';

// A reply that did not complete names what happened in plain words, never the stored status.
const unfinished: Record<Exclude<ConversationContentStatus, 'complete'>, string> = {
  pending: 'Replying…',
  partial: 'Replying…',
  failed: 'Reply didn’t finish',
  cancelled: 'Reply stopped',
  interrupted: 'Reply interrupted',
  invalidated: 'Reply out of date',
  deleted: 'Message deleted',
};

export function messageStatusLabel(status: ConversationContentStatus): string | null {
  return status === 'complete' ? null : unfinished[status];
}

export function conversationPreviewText(preview: ConversationPreview): string {
  if (preview.status === 'complete') return preview.text;
  return `${unfinished[preview.status]}${preview.text ? ` \u00b7 ${preview.text}` : ''}`;
}

/** The name of someone in a conversation, never their id. A direct conversation carries the name of its one person. */
export function personName(id: string, known: readonly Pick<Contact, 'id' | 'name'>[], chat?: Pick<Conversation, 'kind' | 'title'>): string {
  return known.find(person => person.id === id)?.name ?? (chat?.kind === 'direct' ? chat.title : 'Contact');
}

/** The languages to choose from by name; a conversation keeps its place when its own language is gone. */
export function languageOptions(languages: readonly PluginSummary[], kept?: string): LanguageOption[] {
  return [...languages.map(language => languageOption(language, 'Unnamed language')),
    ...(kept && !languages.some(language => language.id === kept) ? [{ value: kept, label: 'Language not installed', quotes: null }] : [])];
}
