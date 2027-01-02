import { languageOption, type LanguageOption } from '../linguistic';
import type { Character, Conversation, ConversationContentStatus, ConversationPreview, PackageSummary } from '@mlearn/contracts';
import { text, type Phrase, type Said } from '@mlearn/texts';

// A reply that did not complete names what happened in plain words, never the stored status.
const unfinished: Record<Exclude<ConversationContentStatus, 'complete'>, Phrase> = {
  pending: text('conversation.replying'),
  partial: text('conversation.replying'),
  failed: text('conversation.notFinished'),
  cancelled: text('conversation.replyStopped'),
  interrupted: text('conversation.replyInterrupted'),
  invalidated: text('conversation.replyOutdated'),
  deleted: text('conversation.deleted'),
};

export function messageStatusLabel(status: ConversationContentStatus): Phrase | null {
  return status === 'complete' ? null : unfinished[status];
}

export function conversationPreviewText({ status, text: reply }: ConversationPreview): Said {
  if (status === 'complete') return reply;
  return reply ? text('conversation.unfinished', { state: unfinished[status], reply }) : unfinished[status];
}

/** Only the Assistant, who explains texts, can be without a name: nobody has given it one yet. */
export const characterName = ({ name }: Pick<Character, 'name'>): Said => name || text('conversation.assistant');
export const characterDescription = ({ name, description }: Pick<Character, 'name' | 'description'>): Said => name ? description : text('conversation.assistantHelp');

/** The name of someone in a conversation, never their id. A direct conversation carries the name of its one person. */
export function personName(id: string, known: readonly Pick<Character, 'id' | 'name'>[], chat?: Pick<Conversation, 'kind' | 'title'>): Said {
  const person = known.find(person => person.id === id);
  return person ? characterName(person) : (chat?.kind === 'direct' ? chat.title : text('contact.one'));
}

/** The languages to choose from by name; a conversation keeps its place when its own language is gone. */
export function languageOptions(languages: readonly PackageSummary[], kept?: string): LanguageOption<Said>[] {
  return [...languages.map(language => languageOption(language, text('language.unnamed'))),
    ...(kept && !languages.some(language => language.id === kept) ? [{ value: kept, label: text('language.notInstalled'), quotes: null }] : [])];
}
