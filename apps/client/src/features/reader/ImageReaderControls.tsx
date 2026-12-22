import type { ImageReaderSettings } from '@mlearn/contracts';
import { Button } from '@mlearn/ui/button';
import { Select } from '@mlearn/ui/select';
import type { useImageReader } from './useImageReader';

const fits = [{ value: 'contain', label: 'Fit Page' }, { value: 'height', label: 'Fit Height' }, { value: 'width', label: 'Fit Width' }];
const spreads = [{ value: 'single', label: 'Single Page' }, { value: 'paired', label: 'Double Page' }];
const directions = [{ value: 'ltr', label: 'Left to right' }, { value: 'rtl', label: 'Right to left' }];

/** The same layout choices as menu actions, for windows too narrow for the selects. */
export function imageLayoutActions({ reader, onBeforeAction }: Parameters<typeof ImageLayoutControls>[0]) {
    const settings = reader.settings;
    const disabled = !settings || reader.saving;
    const change = (value: Partial<ImageReaderSettings>) => { onBeforeAction(); void reader.changeSettings(value); };
    const fit = settings?.fit ?? 'height';
    const paired = !!settings?.paired;
    const direction = settings?.direction ?? 'rtl';
    return [
        ...fits.map(item => ({ id: `fit-${item.value}`, label: item.label, current: fit === item.value, disabled,
            onPress: () => { if (item.value === 'contain' || item.value === 'height' || item.value === 'width') change({ fit: item.value }); } })),
        ...spreads.map(item => ({ id: `spread-${item.value}`, label: item.label, current: (item.value === 'paired') === paired, disabled,
            onPress: () => change(item.value === 'paired' ? { paired: true, collate: true } : { paired: false }) })),
        ...directions.map(item => ({ id: `order-${item.value}`, label: item.label, current: direction === item.value, disabled,
            onPress: () => change({ direction: item.value === 'rtl' ? 'rtl' : 'ltr' }) })),
        ...(paired ? [{ id: 'first-solo', label: 'First page alone', current: !!settings?.firstPageSingle, disabled,
            onPress: () => { if (settings) change({ firstPageSingle: !settings.firstPageSingle }); } }] : []),
    ];
}

/** Double Page joins the spread into one image (paired + collate). */
export function ImageLayoutControls({ reader, onBeforeAction }: {
    readonly reader: ReturnType<typeof useImageReader>;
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
        <Select label="Image fit" size="compact" value={settings?.fit ?? 'height'} disabled={disabled}
            options={fits}
            onValueChange={value => { if (value === 'contain' || value === 'height' || value === 'width') change({ fit: value }); }} />
        <Select label="Page layout" size="compact" value={!settings || settings.paired ? 'paired' : 'single'} disabled={disabled}
            options={spreads}
            onValueChange={value => change(value === 'paired' ? { paired: true, collate: true } : { paired: false })} />
        <Select label="Page order" size="compact" value={settings?.direction ?? 'rtl'} disabled={disabled}
            options={directions}
            onValueChange={value => change({ direction: value === 'rtl' ? 'rtl' : 'ltr' })} />
        <Button label="First solo" accessibilityLabel="First page alone" variant={solo ? 'primary' : 'secondary'} size="compact"
            disabled={disabled || !paired} accessibilityHint={paired ? undefined : 'Available with Double Page.'}
            accessibilityState={{ selected: solo }}
            onPress={() => { if (settings) change({ firstPageSingle: !settings.firstPageSingle }); }} />
    </>;
}
