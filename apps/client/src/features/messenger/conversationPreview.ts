import type { ConversationPreview } from '@mlearn/contracts';

// A reply that did not complete names what happened in plain words, never the stored status.
const unfinished: Record<Exclude<ConversationPreview['status'], 'complete'>, string> = {
  pending: 'Replying…',
  partial: 'Partial reply',
  failed: 'Reply didn’t finish',
  cancelled: 'Reply stopped',
  interrupted: 'Reply interrupted',
  invalidated: 'Reply out of date',
  deleted: 'Message deleted',
};

export function conversationPreviewText(preview: ConversationPreview): string {
  if (preview.status === 'complete') return preview.text;
  return `${unfinished[preview.status]}${preview.text ? ` \u00b7 ${preview.text}` : ''}`;
}
