import type { ImageReaderSettings } from '@mlearn/contracts';
import { text } from '@mlearn/texts';
import { Button } from '@mlearn/ui/button';
import { Select } from '@mlearn/ui/select';
import type { PageLayout } from './usePageLayout';

// Whole pages are what `contain` and `height` both show; the learner chooses between those and the full width.
const fits = [{ value: 'height', label: text('reader.fitHeight') }, { value: 'width', label: text('reader.fitWidth') }];
const spreads = [{ value: 'single', label: text('reader.singlePage') }, { value: 'paired', label: text('reader.doublePage') }];
const directions = [{ value: 'rtl', label: text('reader.rightToLeft') }, { value: 'ltr', label: text('reader.leftToRight') }];

/** The same layout choices as menu actions, for windows too narrow for the selects. */
export function imageLayoutActions({ reader, onBeforeAction }: Parameters<typeof ImageLayoutControls>[0]) {
    const settings = reader.settings;
    const disabled = !settings || reader.saving;
    const change = (value: Partial<ImageReaderSettings>) => { onBeforeAction(); void reader.changeSettings(value); };
    const fit = settings?.fit === 'width' ? 'width' : 'height';
    const paired = !!settings?.paired;
    const direction = settings?.direction ?? 'rtl';
    return [
        ...fits.map(item => ({ id: `fit-${item.value}`, label: item.label, current: fit === item.value, disabled,
            onPress: () => { if (item.value === 'height' || item.value === 'width') change({ fit: item.value }); } })),
        ...spreads.map(item => ({ id: `spread-${item.value}`, label: item.label, current: (item.value === 'paired') === paired, disabled,
            onPress: () => change({ paired: item.value === 'paired' }) })),
        ...directions.map(item => ({ id: `order-${item.value}`, label: item.label, current: direction === item.value, disabled,
            onPress: () => change({ direction: item.value === 'rtl' ? 'rtl' : 'ltr' }) })),
        ...(paired ? [{ id: 'first-solo', label: text('reader.firstPageAlone'), current: !!settings?.firstPageSingle, disabled,
            onPress: () => { if (settings) change({ firstPageSingle: !settings.firstPageSingle }); } }] : []),
    ];
}

/** How the pages of a book are laid out, each choice as a labelled field. */
export function ImageLayoutControls({ reader, onBeforeAction }: {
    readonly reader: PageLayout;
    readonly onBeforeAction: () => void;
}) {
    const settings = reader.settings;
    const disabled = !settings || reader.saving;
    // On reads as selected (accent), never as the dimmed disabled state; without
    // Double Page the toggle is off and its tooltip says why.
    const paired = !!settings?.paired;
    const solo = paired && !!settings?.firstPageSingle;
    function change(value: Partial<ImageReaderSettings>) {
        onBeforeAction(); void reader.changeSettings(value);
    }
    return <>
        <Select label={text('reader.imageFit')} size="compact" value={settings?.fit === 'width' ? 'width' : 'height'} disabled={disabled}
            options={fits}
            onValueChange={value => { if (value === 'height' || value === 'width') change({ fit: value }); }} />
        <Select label={text('reader.pageLayout')} size="compact" value={!settings || settings.paired ? 'paired' : 'single'} disabled={disabled}
            options={spreads}
            onValueChange={value => change({ paired: value === 'paired' })} />
        <Select label={text('reader.pageOrder')} size="compact" value={settings?.direction ?? 'rtl'} disabled={disabled}
            options={directions}
            onValueChange={value => change({ direction: value === 'rtl' ? 'rtl' : 'ltr' })} />
        <Button label={text('reader.firstSolo')} accessibilityLabel={text('reader.firstPageAlone')} variant={solo ? 'primary' : 'secondary'} size="compact"
            disabled={disabled || !paired} accessibilityHint={paired ? undefined : text('reader.needsDoublePage')}
            accessibilityState={{ selected: solo }}
            onPress={() => { if (settings) change({ firstPageSingle: !settings.firstPageSingle }); }} />
    </>;
}
