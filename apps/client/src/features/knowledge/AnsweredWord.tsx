import type { AnsweredWord as Answered } from '@mlearn/contracts';
import { Text } from '@mlearn/ui/text';
import { useDrawnWriting } from '@mlearn/ui/writing';
import { LanguageScope, LinguisticWord, useLanguageLook } from '../linguistic';
import { lookUpMetText, around, type useMeetings } from '../meeting';
import type { Inspection } from '../inspector';

export interface OpenedWord { readonly packageId: string; readonly inspection: Inspection }

/** The word of an answer in its own writing. What its language lists opens like any other word. */
export function AnsweredWord({ word, meetings, onOpen }: {
  readonly word: Answered; readonly meetings: ReturnType<typeof useMeetings>; readonly onOpen: (word: OpenedWord) => void;
}) {
  const { packageId } = word;
  const writing = useDrawnWriting(useLanguageLook(packageId).writing);
  if (word.kind === 'saved') return <LanguageScope packageId={packageId}><Text variant="listTitle" writing>{word.phrase}</Text></LanguageScope>;
  const { itemId, title, presentation } = word.summary;
  return <LanguageScope packageId={packageId}><LinguisticWord text={title} presentation={presentation} variant="listTitle"
    activation={{ layout: 'inline', inspectionMode: 'click', onActivate: anchor => {
      const met = { sourceForm: title, words: [{ item: itemId, seen: [], link: null }], sourceAnchor: null,
        ...around({ sound: !!presentation?.readings.length }) };
      onOpen({ packageId, inspection: { ...met, context: '', anchor, openedAt: meetings.opened(lookUpMetText('knowledge', packageId, writing, met)) } });
    } }} /></LanguageScope>;
}
