import { text, type Phrase, type Said } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import { useEffect, useState, type RefObject } from 'react';
import { ScrollView, View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { DocumentAppearance, DocumentPosition, DocumentRecord, DocumentSearchHit, DocumentWritingMode, PlaceName } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { CapsuleDivider, CapsuleLabel, ControlCapsule } from '@mlearn/ui/control-capsule';
import { Menu } from '@mlearn/ui/menu';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import type { InspectionMode } from '@mlearn/ui/inline-word';
import { Row, SettingRow } from '@mlearn/ui/layout';
import { Select } from '@mlearn/ui/select';
import { Text } from '@mlearn/ui/text';
import { languageOption } from '../linguistic';
import { ImageLayoutControls, imageLayoutActions } from './ImageReaderControls';
import { ReaderSearch } from './ReaderSearch';
import { noticeActionLabel, notices, type ReaderNotice } from './readerNotice';
import type { PageLayout } from './usePageLayout';
import type { useReader } from './useReader';
import { divider } from '@mlearn/ui/surface';

export type ReaderPanel = 'vocabulary' | 'appearance' | 'options';
type Strip = { readonly message: Said; readonly detail?: Said | null; readonly action: ReaderNotice['action'];
    readonly onAction: () => void; readonly onRetry?: () => void };

const triggers: readonly { value: InspectionMode; label: Phrase }[] = [
    { value: 'click', label: text('reader.onClick') }, { value: 'immediate', label: text('reader.onHover') },
    { value: 'delayed', label: text('reader.onDelayedHover') }, { value: 'modifier', label: text('reader.onShiftHover') },
];
const appearanceLabel = text('reader.appearance'), optionsLabel = text('reader.options');
const turns = {
    page: { both: text('reader.turnPages'), previous: text('reader.previousPage'), next: text('reader.nextPage'), first: text('reader.firstPage'), last: text('reader.lastPage') },
    passage: { both: text('reader.turnPassages'), previous: text('reader.previousPassage'), next: text('reader.nextPassage'), first: text('reader.firstPassage'), last: text('reader.lastPassage') },
};
const writingDirections: readonly { value: DocumentWritingMode; label: Phrase }[] = [
    { value: 'auto', label: text('reader.automaticDirection') }, { value: 'horizontal', label: text('reader.horizontalText') }, { value: 'vertical', label: text('reader.verticalText') }];

export function ReaderToolbar({ title, position, imageMode, wide, roomy, optionsRef, leadingInset, railOpen, panelOpen, appearanceOpen, optionsOpen,
    disabled, homeDisabled, writingMode, pageLayout, previousDisabled, nextDisabled, onRail, onHome, onWritingMode,
    onAppearance, onOptions, onPanel, onBeforeLayout, onPrevious, onNext, annotations, crop }: {
    readonly title: Said;
    readonly position: string | null;
    readonly imageMode: boolean;
    readonly wide: boolean;
    /** Wide enough for labelled Home beside the full image page-layout controls. */
    readonly roomy: boolean;
    readonly optionsRef: RefObject<View | null>;
    readonly leadingInset: number;
    readonly railOpen: boolean;
    readonly panelOpen: boolean;
    readonly appearanceOpen: boolean;
    readonly optionsOpen: boolean;
    readonly disabled: boolean;
    readonly homeDisabled: boolean;
    readonly writingMode: DocumentWritingMode;
    /** Present while the book is shown in pages, of pictures or of text. */
    readonly pageLayout: PageLayout | null;
    readonly previousDisabled: boolean;
    readonly nextDisabled: boolean;
    readonly onRail: () => void;
    readonly onHome: () => void;
    readonly onWritingMode: (value: DocumentWritingMode) => void;
    readonly onAppearance: () => void;
    readonly onOptions: () => void;
    readonly onPanel: () => void;
    readonly onBeforeLayout: () => void;
    readonly onPrevious: () => void;
    readonly onNext: () => void;
    /** Reading annotations; narrow windows toggle them from More, as touch layouts do. */
    readonly annotations: { readonly on: boolean; readonly disabled: boolean; readonly onToggle: () => void };
    readonly crop: CropControl | null;
}) {
    const vocabulary = <Button label={panelOpen ? text('reader.hideVocabulary') : text('reader.showVocabulary')} icon="sidebarRight" iconOnly size="compact"
        variant="secondary" accessibilityState={{ expanded: panelOpen }} onPress={onPanel} />;
    const writing = !imageMode ? <Select label={text('reader.writingDirection')} size="compact" value={writingMode} disabled={disabled}
        options={[{ value: 'auto', label: text('reader.automatic') }, { value: 'horizontal', label: text('reader.horizontal') }, { value: 'vertical', label: text('reader.vertical') }]}
        onValueChange={value => {
            if (value === 'auto' || value === 'horizontal' || value === 'vertical') onWritingMode(value);
        }} /> : null;
    const appearance = !imageMode ? <Button label={appearanceLabel} variant="secondary" size="compact" disabled={disabled}
        accessibilityState={{ expanded: appearanceOpen }} onPress={onAppearance} /> : null;
    // Page images keep their view options in the status strip, beside the other choices about the page.
    const options = !imageMode ? <Button ref={optionsRef} label={optionsLabel}
        variant="secondary" size="compact" disabled={disabled} accessibilityState={{ expanded: optionsOpen }} onPress={onOptions} /> : null;
    const layout = pageLayout ? <ImageLayoutControls reader={pageLayout} onBeforeAction={onBeforeLayout} /> : null;
    const actions = <>{writing}{appearance}{layout}{options}</>;
    // Narrow windows keep one row: Home, the title and Vocabulary stay visible; the page rail, layout
    // and settings move into one More menu, and page turns sit beside the position in the status strip,
    // so the title keeps the row's free width even beside the window controls.
    const more = !wide ? <Menu ref={optionsRef} label={text('reader.moreControls')} icon="more" variant="quiet" actions={[
        { id: 'rail', label: text('reader.rail'), current: railOpen, onPress: onRail },
        ...(pageLayout ? imageLayoutActions({ reader: pageLayout, onBeforeAction: onBeforeLayout }) : []),
        ...(imageMode ? [] : writingDirections.map(direction => ({ id: `writing-${direction.value}`, label: direction.label,
                current: writingMode === direction.value, disabled, onPress: () => onWritingMode(direction.value) }))),
        ...(imageMode ? [] : [{ id: 'appearance', label: appearanceLabel, current: appearanceOpen, disabled, onPress: onAppearance }]),
        ...cropAction(crop),
        { id: 'annotations', label: text('reader.annotations'), current: annotations.on, disabled: annotations.disabled, onPress: annotations.onToggle },
        { id: 'options', label: optionsLabel, current: optionsOpen, disabled, onPress: onOptions },
    ]} /> : null;
    return <View testID="reader-toolbar" style={[styles.toolbar, !wide && styles.narrowToolbar, { paddingLeft: leadingInset }]}>
        <View style={[styles.leading, !wide && styles.narrowLeading]}>
            {wide ? <Button label={railOpen ? text('reader.hideRail') : text('reader.showRail')} icon="sidebarLeft" iconOnly size="compact"
                variant="secondary" accessibilityState={{ expanded: railOpen }} onPress={onRail} /> : null}
            <Button label={text('place.home')} icon="arrowLeft" iconOnly={!roomy} size="compact" variant="secondary" disabled={homeDisabled} onPress={onHome} />
            {/* The position is repeated beside the title so it is in reach at the top and bottom. */}
            <View style={[styles.title, !wide && styles.narrowTitle]}>
                <View style={styles.titleText}><Text variant="navigation" muted numberOfLines={1} accessibilityRole="header"
                    testID="reader-title">{title}</Text></View>
                {position && wide ? <View style={styles.toolbarPosition}><Text variant="caption" muted numberOfLines={1}
                    testID="reader-toolbar-position">{position}</Text></View> : null}
            </View>
            {!wide ? <View style={styles.trailing}>{vocabulary}{more}</View> : null}
        </View>
        {wide ? <>{actions}<View style={styles.trailing}>
            <PageTurns unit={pageLayout ? 'page' : 'passage'} opening={disabled} previousDisabled={previousDisabled}
                nextDisabled={nextDisabled} onPrevious={onPrevious} onNext={onNext} />
            {vocabulary}
        </View></> : null}
    </View>;
}

/** Area recognition on page images, toggled where its effect is seen; `reason` says why it can't be used. */
type CropControl = { readonly active: boolean; readonly disabled: boolean; readonly reason: Said | null; readonly onToggle: () => void };
const cropAction = (crop: CropControl | null) => crop
    ? [{ id: 'crop', label: text('reader.crop'), current: crop.active, disabled: crop.disabled, onPress: crop.onToggle }] : [];

type PageTurnsProps = {
    readonly unit: 'page' | 'passage';
    /** The source is opening, so neither turn is possible yet. */
    readonly opening: boolean;
    readonly previousDisabled: boolean;
    readonly nextDisabled: boolean;
    readonly onPrevious: () => void;
    readonly onNext: () => void;
};
/** Previous and next, joined; a disabled turn says why. */
export function PageTurns({ unit, opening, previousDisabled, nextDisabled, onPrevious, onNext }: PageTurnsProps) {
    const read = useTexts(), said = turns[unit];
    return <View style={styles.segmented} accessibilityRole="toolbar" accessibilityLabel={read(said.both)}>
        <Button label={said.previous} icon="chevronLeft" iconOnly variant="secondary" size="compact" joined="start"
            disabled={previousDisabled} accessibilityHint={!previousDisabled ? undefined : opening ? text('state.opening') : said.first} onPress={onPrevious} />
        <Button label={said.next} icon="chevronRight" iconOnly variant="secondary" size="compact" joined="end"
            disabled={nextDisabled} accessibilityHint={!nextDisabled ? undefined : opening ? text('state.opening') : said.last} onPress={onNext} />
    </View>;
}

/** Bottom strip: position, inspection trigger, area recognition, annotations and
 * the magnifier key for page images, and the real reading state. The magnifier
 * toggle and reading covers live in View options beside the recognized text.
 */
export function ReaderStatusStrip({ position, status, inspectionMode, onInspectionMode, annotations, onAnnotations,
    crop, options, engine, controlsDisabled, notice, pageTurns = null, compact = false }: {
    readonly position: string | null;
    /** Narrow windows turn pages here, beside the position, instead of in the toolbar. */
    readonly pageTurns?: PageTurnsProps | null;
    /** Narrow windows keep only the controls and the state; captions and key hints go to tooltips. */
    readonly compact?: boolean;
    /** What it is busy with; nothing: it is ready. */
    readonly status: Phrase | null;
    readonly inspectionMode: InspectionMode;
    readonly onInspectionMode: (value: InspectionMode) => void;
    readonly annotations: boolean;
    readonly onAnnotations: () => void;
    /** Page images only; a narrow strip shows it while it is on and otherwise leaves it to More. */
    readonly crop: CropControl | null;
    /** Page images only: opens View options, which the toolbar holds for text. */
    readonly options: { readonly ref: RefObject<View | null>; readonly open: boolean; readonly disabled: boolean; readonly onToggle: () => void } | null;
    /** Developer mode: what recognized the page. */
    readonly engine: string | null;
    readonly controlsDisabled: boolean;
    readonly notice: Strip | null;
}) {
    const where = <>
        {position ? <View style={styles.position}><Text variant="detail" muted numberOfLines={1} testID="reader-position">{position}</Text></View> : null}
        {pageTurns ? <PageTurns {...pageTurns} /> : null}
    </>;
    // A narrow strip gives a failure the line beside the position until it is resolved.
    return <View testID="reader-status" style={styles.status}>
        {compact && notice ? <View style={styles.located}>{where}</View> : <ScrollView horizontal style={styles.statusViewport} contentContainerStyle={styles.statusItems}
            keyboardShouldPersistTaps="handled" showsHorizontalScrollIndicator={false}>
            {where}
            <View style={styles.trigger}>
                {compact ? null : <Text variant="detail" muted>{text('reader.showOn')}</Text>}
                <Select label={text('reader.showOnLabel')} variant="status" value={inspectionMode} options={triggers}
                    onValueChange={value => {
                        const selected = triggers.find(item => item.value === value);
                        if (selected) onInspectionMode(selected.value);
                    }} />
            </View>
            {crop && (!compact || crop.active) ? <Button label={text(crop.active ? 'reader.cropOn' : 'reader.cropOff')} variant="status" disabled={crop.disabled}
                accessibilityHint={crop.reason ?? text('reader.cropHelp')} accessibilityState={{ selected: crop.active }}
                onPress={crop.onToggle} /> : null}
            {compact ? null : <Button label={text(annotations ? 'reader.annotationsOn' : 'reader.annotationsOff')} variant="status" disabled={controlsDisabled}
                accessibilityState={{ selected: annotations }} onPress={onAnnotations} />}
            {options && !compact ? <Button ref={options.ref} label={optionsLabel} variant="status" disabled={options.disabled}
                accessibilityState={{ expanded: options.open }} onPress={options.onToggle} /> : null}
            {crop && !compact ? <Text variant="detail" muted>{text('reader.magnifierKey')}</Text> : null}
        </ScrollView>}
        {/* A failure is one line of the strip: it never grows the strip over the page. Its full
            explanation (and any raw detail) is beside its consequence, in the Vocabulary panel. */}
        {notice ? <View style={styles.notice} testID="reader-status-notice">
            <View style={styles.noticeText}><Text variant="detail" numberOfLines={compact ? 2 : 1} accessibilityRole="alert">{notice.message}</Text></View>
            {notice.action ? <Button label={noticeActionLabel(notice.action)} variant="status" onPress={notice.onAction} /> : null}
            {notice.onRetry ? <Button label={text('action.retry')} variant="status" onPress={notice.onRetry} /> : null}
        </View> : compact && !status ? null : <View style={styles.state}><Text variant="detail" muted numberOfLines={1}
            accessibilityLiveRegion="polite" testID="reader-status-text">{status ?? text('state.ready')}</Text></View>}
        {engine && !compact ? <Text variant="detail" muted numberOfLines={1} testID="reader-engine">{engine}</Text> : null}
    </View>;
}

/** Touch layouts: the toolbar and the status strip as one capsule at the thumb. Page turns and
 * Vocabulary stay one tap away; the rarer choices are in More, and a state or failure of the page
 * shows directly above the capsule.
 */
export function ReaderCapsule({ toolbar, strip, onNoticeHeight }: {
    readonly toolbar: Parameters<typeof ReaderToolbar>[0];
    readonly strip: Parameters<typeof ReaderStatusStrip>[0];
    readonly onNoticeHeight: (height: number) => void;
}) {
    const said = turns[toolbar.pageLayout ? 'page' : 'passage'];
    const { notice, crop } = strip;
    return <ControlCapsule label={text('reader.controls')} testID="reader-toolbar" onNoticeHeight={onNoticeHeight} notice={notice
        ? <FailureNotice message={notice.message} detail={notice.detail} testID="reader-status-notice">
            {notice.action ? <Button label={noticeActionLabel(notice.action)}
                variant="secondary" size="compact" onPress={notice.onAction} /> : null}
            {notice.onRetry ? <Button label={text('action.retry')} variant="secondary" size="compact" onPress={notice.onRetry} /> : null}
        </FailureNotice>
        : strip.status ? <Text variant="detail" numberOfLines={1} accessibilityLiveRegion="polite"
            testID="reader-status-text">{strip.status}</Text> : undefined}>
        <Button label={text('place.home')} icon="home" iconOnly variant="capsule" size="compact" disabled={toolbar.homeDisabled} onPress={toolbar.onHome} />
        <CapsuleDivider />
        <Button label={said.previous} icon="chevronLeft" iconOnly variant="capsule" size="compact"
            disabled={toolbar.previousDisabled} onPress={toolbar.onPrevious} />
        {toolbar.position ? <CapsuleLabel testID="reader-toolbar-position">{toolbar.position}</CapsuleLabel> : null}
        <Button label={said.next} icon="chevronRight" iconOnly variant="capsule" size="compact"
            disabled={toolbar.nextDisabled} onPress={toolbar.onNext} />
        <CapsuleDivider />
        <Button label={toolbar.panelOpen ? text('reader.hideVocabulary') : text('reader.showVocabulary')} icon="sidebarRight" iconOnly variant="capsule" size="compact"
            accessibilityState={{ expanded: toolbar.panelOpen }} onPress={toolbar.onPanel} />
        <Menu label={text('reader.moreControls')} icon="more" variant="capsule" actions={[
            { id: 'rail', label: text('reader.rail'), current: toolbar.railOpen, onPress: toolbar.onRail },
            ...(toolbar.imageMode ? [] : [{ id: 'appearance', label: appearanceLabel, current: toolbar.appearanceOpen,
                disabled: toolbar.disabled, onPress: toolbar.onAppearance }]),
            { id: 'options', label: optionsLabel, current: toolbar.optionsOpen, disabled: toolbar.disabled, onPress: toolbar.onOptions },
            { id: 'annotations', label: text('reader.annotations'), current: strip.annotations, disabled: strip.controlsDisabled,
                onPress: strip.onAnnotations },
            ...cropAction(crop),
            ...(toolbar.imageMode ? [] : writingDirections.map(direction => ({ id: `writing-${direction.value}`, label: direction.label,
                current: toolbar.writingMode === direction.value, disabled: toolbar.disabled,
                onPress: () => toolbar.onWritingMode(direction.value) }))),
        ]} />
    </ControlCapsule>;
}

/** Image page tools. Each is a toggle whose on state is visibly selected;
 * a disabled tool says why beside it.
 */
export function ImagePageTools({ magnifier, onMagnifier, covers, onCovers, annotations, disabled }: {
    readonly magnifier: boolean;
    readonly onMagnifier: () => void;
    readonly covers: boolean;
    readonly onCovers: () => void;
    readonly annotations: boolean;
    readonly disabled: boolean;
}) {
    return <View style={styles.group} testID="reader-page-tools">
        <Text variant="groupTitle">{text('reader.pageTools')}</Text>
        <Row>
            <Button label={text('reader.magnifier')} variant={magnifier ? 'primary' : 'secondary'} size="compact" disabled={disabled}
                accessibilityHint={text('reader.magnifierHelp')} accessibilityState={{ selected: magnifier }} onPress={onMagnifier} />
            <Button label={text('reader.coverReadings')} variant={covers && annotations ? 'primary' : 'secondary'} size="compact"
                disabled={disabled || !annotations} accessibilityState={{ selected: covers && annotations }} onPress={onCovers} />
        </Row>
        {!annotations ? <Text variant="detail" muted>{text('reader.coverNeedsAnnotations')}</Text> : null}
    </View>;
}

function PanelHeading({ title, onClose }: { readonly title: Said; readonly onClose: () => void }) {
    return <View style={styles.heading}>
        <View style={styles.headingTitle}><Text variant="groupTitle" accessibilityRole="header">{title}</Text></View>
        <Button label={text('panel.close', { panel: title })} icon="close" iconOnly variant="quiet" size="compact" onPress={onClose} />
    </View>;
}

function Stepper({ label, value, display, disabled, decrease, increase, onChange }: {
    readonly label: Phrase;
    readonly value: number;
    readonly display: string;
    readonly disabled: boolean;
    readonly decrease: { readonly label: Phrase; readonly next: number; readonly allowed: boolean };
    readonly increase: { readonly label: Phrase; readonly next: number; readonly allowed: boolean };
    readonly onChange: (value: number) => void;
}) {
    return <SettingRow size="compact" label={label}><Row wrap={false}>
        <Button label={decrease.label} icon="minus" iconOnly variant="secondary" size="compact"
            disabled={disabled || !decrease.allowed} onPress={() => onChange(decrease.next)} />
        <Text variant="caption" accessibilityLabel={text('control.labelled', { label, value: String(value) })}>{display}</Text>
        <Button label={increase.label} icon="plus" iconOnly variant="secondary" size="compact"
            disabled={disabled || !increase.allowed} onPress={() => onChange(increase.next)} />
    </Row></SettingRow>;
}

export function ReaderAppearancePanel({ appearance, pages, layoutControls, disabled, onChange, onClose, onAppAppearance }: {
    /** Whether the text has pages; absent until that is known. */
    readonly pages: { readonly on: boolean; readonly disabled: boolean; readonly onChange: (on: boolean) => void } | null;
    /** Touch layouts have no toolbar for them. */
    readonly layoutControls: PageLayout | null;
    readonly appearance: DocumentAppearance;
    readonly disabled: boolean;
    readonly onChange: (change: Partial<DocumentAppearance>) => void;
    readonly onClose: () => void;
    readonly onAppAppearance: () => void;
}) {
    const tenth = (value: number) => Math.round(value * 10) / 10;
    return <View style={styles.panel} testID="reader-appearance-panel">
        <PanelHeading title={appearanceLabel} onClose={onClose} />
        {pages ? <SettingRow size="compact" label={text('reader.layout')}><Select label={text('reader.textLayout')} size="compact" value={pages.on ? 'pages' : 'scroll'} disabled={disabled || pages.disabled}
            options={[{ value: 'scroll', label: text('reader.scroll') }, { value: 'pages', label: text('reader.pages') }]}
            onValueChange={value => { if ((value === 'pages') !== pages.on) pages.onChange(value === 'pages'); }} /></SettingRow> : null}
        {layoutControls ? <Row><ImageLayoutControls reader={layoutControls} onBeforeAction={() => undefined} /></Row> : null}
        <SettingRow size="compact" label={text('reader.font')}><Select label={text('reader.fontLabel')} size="compact" value={appearance.font} disabled={disabled}
            options={[{ value: 'source', label: text('reader.fontOfSource') }, { value: 'serif', label: text('reader.serif') }, { value: 'sans', label: text('reader.sansSerif') }]}
            onValueChange={font => { if (font === 'source' || font === 'serif' || font === 'sans') onChange({ font }); }} /></SettingRow>
        <Stepper label={text('reader.textSize')} value={appearance.fontSize} display={String(appearance.fontSize)} disabled={disabled}
            decrease={{ label: text('reader.smallerText'), next: Math.max(12, appearance.fontSize - 2), allowed: appearance.fontSize > 12 }}
            increase={{ label: text('reader.largerText'), next: Math.min(48, appearance.fontSize + 2), allowed: appearance.fontSize < 48 }}
            onChange={value => onChange({ fontSize: value })} />
        <Stepper label={text('reader.lineHeight')} value={appearance.lineHeight} display={appearance.lineHeight.toFixed(1)} disabled={disabled}
            decrease={{ label: text('reader.tighterLines'), next: Math.max(1, tenth(appearance.lineHeight - 0.1)), allowed: appearance.lineHeight > 1 }}
            increase={{ label: text('reader.looserLines'), next: Math.min(2.5, tenth(appearance.lineHeight + 0.1)), allowed: appearance.lineHeight < 2.5 }}
            onChange={value => onChange({ lineHeight: value })} />
        <Stepper label={text('reader.letterSpacing')} value={appearance.letterSpacing} display={appearance.letterSpacing.toFixed(1)} disabled={disabled}
            decrease={{ label: text('reader.tighterLetters'), next: Math.max(-1, appearance.letterSpacing - 0.5), allowed: appearance.letterSpacing > -1 }}
            increase={{ label: text('reader.looserLetters'), next: Math.min(4, appearance.letterSpacing + 0.5), allowed: appearance.letterSpacing < 4 }}
            onChange={value => onChange({ letterSpacing: value })} />
        <Button label={text('reader.appThemes')} variant="quiet" size="compact" onPress={onAppAppearance} />
    </View>;
}

/** The words are the document's own; a page and an empty passage have none. */
function placeName(name: PlaceName): Said {
    switch (name.kind) {
        case 'text': return name.text;
        case 'page': return text('source.page', { page: name.number });
        case 'empty': return text('reader.emptyPassage');
    }
}

/** Less frequent source actions: search, contents, source language and the
 * PDF text/page view. Image sources show it above their recognized text.
 */
export function ReaderSourceLanguage({ source, reader }: {
    readonly source: DocumentRecord;
    readonly reader: ReturnType<typeof useReader>;
}) {
    return <SettingRow size="compact" label={text('language.ofSource')}><Select testID="reader-language-select" label={text('language.ofSource')} size="compact"
        value={source.packageId} disabled={reader.pending}
        options={reader.languages.map(item => ({ ...languageOption(item, text('language.unnamed')),
            testID: `reader-language-${item.id}` }))}
        onValueChange={packageId => { if (packageId !== source.packageId) void reader.setLanguage(packageId); }} /></SettingRow>;
}

export function ReaderOptionsPanel({ client, source, reader, imageMode, focused, onClose, onInspect, onTogglePdf, onLocate, onReturn, onOpenDocument }: {
    readonly client: RuntimeClient;
    readonly source: DocumentRecord;
    readonly reader: ReturnType<typeof useReader>;
    readonly imageMode: boolean;
    readonly focused: boolean;
    readonly onClose: (() => void) | null;
    readonly onInspect: () => void;
    readonly onTogglePdf: () => void;
    readonly onLocate: (hit: DocumentSearchHit) => Promise<boolean>;
    readonly onReturn: (position: DocumentPosition) => Promise<boolean>;
    readonly onOpenDocument: () => void;
}) {
    const [after, setAfter] = useState<number | null>(null);
    const [notesOpen, setNotesOpen] = useState(false);
    useEffect(() => { if (!imageMode) void reader.loadContents(null); }, [imageMode, source.id, source.parserRevision]);
    const outdated = reader.languages.some(item => item.id === source.packageId && item.version !== source.packageVersion);
    return <View style={styles.panel} testID="reader-options-panel">
        {onClose ? <PanelHeading title={optionsLabel} onClose={onClose} /> : null}
        <Row>
            {focused ? <ReaderSearch key={JSON.stringify([source.id, source.contentRevision, source.parserRevision,
                source.packageId, source.packageVersion, imageMode])} client={client} source={source}
                scope={imageMode ? 'recognized_pages' : 'text'} position={reader.position} disabled={reader.pending}
                onOpen={onInspect} onLocate={onLocate} onReturn={onReturn} /> : null}
            {source.format === 'pdf' ? <Button label={imageMode ? text('reader.pdfText') : text('reader.pdfPages')} variant="secondary" size="compact"
                disabled={reader.pending} onPress={onTogglePdf} /> : null}
            <Button label={text('reader.savePosition')} variant="secondary" size="compact" disabled={reader.pending}
                onPress={() => void reader.persist().catch(() => undefined)} />
            {<Button label={text('reader.openAnother')} variant="secondary" size="compact" disabled={reader.pending}
                onPress={onOpenDocument} />}
        </Row>
        <ReaderSourceLanguage source={source} reader={reader} />
        {outdated ? <Button label={text('reader.useInstalledLanguage')} variant="secondary" size="compact" disabled={reader.pending}
            onPress={() => void reader.setLanguage(source.packageId)} /> : null}
        {!imageMode ? <View style={styles.group}>
            <Text variant="groupTitle">{text('reader.contents')}</Text>
            {reader.contentsPending ? <Text variant="caption" accessibilityLiveRegion="polite">{text('reader.loadingContents')}</Text> : null}
            {reader.contentsError ? <Row><Text variant="caption" accessibilityRole="alert">{notices.contentsFailed.message}</Text>
                <Button label={text('action.retry')} accessibilityLabel={text('reader.retryContents')} variant="secondary" size="compact" disabled={reader.contentsPending}
                    onPress={() => void reader.loadContents(after)} /></Row> : null}
            {reader.contents?.items.map(item => <Button key={JSON.stringify(item.position)} label={placeName(item.name)} variant="quiet" size="compact"
                disabled={reader.pending} accessibilityState={{ selected: reader.position?.resource === item.position.resource
                    && reader.position.blockId === item.position.blockId }}
                onPress={() => void reader.navigate(item.position)} />)}
            {reader.contents && !reader.contents.items.length ? <Text variant="caption" muted>{text('reader.noContents')}</Text> : null}
            {after !== null || reader.contents?.nextOffset != null ? <Row>
                <Button label={text('reader.firstContents')} variant="quiet" size="compact" disabled={reader.contentsPending || after === null}
                    onPress={() => { setAfter(null); void reader.loadContents(); }} />
                <Button label={text('reader.moreContents')} variant="quiet" size="compact" disabled={reader.contentsPending || reader.contents?.nextOffset == null}
                    onPress={() => {
                        const next = reader.contents?.nextOffset;
                        if (next != null) { setAfter(next); void reader.loadContents(next); }
                    }} />
            </Row> : null}
        </View> : null}
        {source.fidelity.length ? <View style={styles.group}>
            <Button label={text('reader.formatDetails')} variant="disclosure" size="compact" accessibilityState={{ expanded: notesOpen }}
                onPress={() => setNotesOpen(open => !open)} />
            {notesOpen ? <Text variant="detail" muted selectable testID="reader-fidelity">{source.fidelity.join('\n\n')}</Text> : null}
        </View> : null}
    </View>;
}

const styles = StyleSheet.create(theme => ({
    toolbar: { flexShrink: 0, flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: theme.spacing.small,
        paddingRight: theme.spacing.small, paddingVertical: theme.spacing.small,
        ...divider(theme, 'bottom'), _web: { userSelect: 'none' } },
    leading: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.small, flexShrink: 1, flexGrow: 1, flexBasis: 136, minWidth: 0 },
    narrowToolbar: { rowGap: theme.spacing.small / 2, paddingVertical: theme.spacing.small / 2 },
    narrowLeading: { flexBasis: '100%' },
    title: { flexShrink: 1, flexGrow: 1, minWidth: 0, flexDirection: 'row', alignItems: 'baseline', gap: theme.spacing.small },
    titleText: { flexGrow: 1, flexShrink: 1, minWidth: 0 },
    toolbarPosition: { flexShrink: 0 },
    narrowTitle: { minWidth: 48 },
    trailing: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.small, flexShrink: 0 },
    segmented: { flexDirection: 'row' },
    // A flush status bar: plain items and dropdowns, no raised controls.
    status: { flexShrink: 0, flexDirection: 'row', alignItems: 'center', gap: theme.spacing.compact,
        paddingHorizontal: theme.spacing.small, minHeight: 28,
        ...divider(theme, 'top'), _web: { userSelect: 'none' } },
    statusViewport: { flexGrow: 1, flexShrink: 1 },
    statusItems: { alignItems: 'center', gap: theme.spacing.small },
    trigger: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.tiny / 2 },
    state: { flexShrink: 0 },
    position: { maxWidth: 320 },
    located: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.small, flexShrink: 0 },
    notice: { flexDirection: 'row', alignItems: 'center', justifyContent: 'flex-end', gap: theme.spacing.small,
        flexGrow: 1, flexShrink: 1, minWidth: 0 },
    noticeText: { flexShrink: 1, minWidth: 0 },
    panel: { gap: theme.spacing.compact },
    heading: { flexDirection: 'row', alignItems: 'flex-start', gap: theme.spacing.small },
    headingTitle: { flex: 1, minWidth: 0 },
    group: { gap: theme.spacing.small },
}));
