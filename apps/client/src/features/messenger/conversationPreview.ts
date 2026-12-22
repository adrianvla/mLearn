import type { ConversationContentStatus, ConversationPreview } from '@mlearn/contracts';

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
