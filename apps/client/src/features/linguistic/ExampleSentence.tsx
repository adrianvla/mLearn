import type { Example } from '@mlearn/contracts';
import { text } from '@mlearn/texts';
import { Text } from '@mlearn/ui/text';
import { writtenParts } from '@mlearn/ui/writing-parts';

/** A sentence in the language that is learned. The word it is an example of stands out in it. */
export function ExampleSentence({ example }: { readonly example: Example }) {
    const parts = writtenParts(example.text, example.word.map(([from, to]) => ({ from, to, writing: 'word' })));
    return <>
        <Text testID="example-sentence" muted variant="caption" selectable writing>{parts.map((part, at) => part.writing
            ? <Text key={at} variant="caption">{part.text}</Text> : part.text)}</Text>
        {example.means ? <Text muted variant="caption" selectable>{example.means}</Text> : null}
        {example.by ? <Text muted variant="caption" selectable>{text('example.by', { name: example.by })}</Text> : null}
    </>;
}
