// An inline HTML button is the web text-rendering boundary: it preserves
// phrasing layout while providing browser keyboard activation and real focus.
import { useLayoutEffect, useRef, useState, type CSSProperties } from 'react';
import type { InlineWordContentProps, InlineWordProps } from './InlineWord.types';
import { LevelStars } from './LevelStars.web';
import { documentSurface } from './primitives/DocumentSurface';
import { useInteractionState } from './primitives/InteractionState';

/** The word's material for its state (`wordSurface`); a document renderer without a theme registry draws no hover or mark. */
type WordSurface = (state: { readonly hovered: boolean; readonly pressed: boolean; readonly focused: boolean; readonly inspected: boolean }) => CSSProperties;

/** Static ruby is the same inline source boundary without button semantics. */
export function DocumentWordContent(props: InlineWordContentProps) {
    let sourceOffset = props.sourceStart;
    const source = (segment: InlineWordContentProps['segments'][number]) => {
        if (sourceOffset === undefined) return segment.content ?? segment.text;
        const start = sourceOffset;
        sourceOffset += new TextEncoder().encode(segment.text).length;
        return <span data-source-start={start} data-source-end={sourceOffset}
            style={{ background: props.highlighted ? props.documentFlow?.selectionColor : undefined }}>{segment.content ?? segment.text}</span>;
    };
    return <span style={{ font: 'inherit', color: props.hiddenText ? 'transparent' : 'inherit', whiteSpace: 'pre-wrap' }}>
        {props.segments.map((segment, index) => segment.reading
            ? <ruby key={index} style={{ rubyPosition: 'over', rubyAlign: 'center' }}>
                {source(segment)}<rp>(</rp><rt
                    style={{ fontSize: '0.45em', lineHeight: 1, letterSpacing: '0.05em', fontWeight: 400 }}>
                    {segment.reading.text}
                </rt><rp>)</rp>
              </ruby>
            : <span key={index}>{source(segment)}</span>)}
    </span>;
}

export function InlineWordElement({ text, children, accessibilityLabel, status, onActivate, inspectionMode = 'click',
    documentFlow, color, knownColor, level, starCollapse, layout = 'inline', surface }: InlineWordProps & { readonly color: string; readonly knownColor: string; readonly surface?: WordSurface }) {
    const ref = useRef<HTMLButtonElement>(null);
    const interaction = useInteractionState();
    // An open Inspector holds the word's layout subscription for as long as it shows this word.
    const [inspections, setInspections] = useState(0);
    const entered = useRef(false);
    const activatedOnHover = useRef(false);
    const hoverTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
    const activation = useRef(onActivate);
    useLayoutEffect(() => { activation.current = onActivate; }, [onActivate]);
    function cancelHoverTimer() {
        if (hoverTimer.current !== null) {
            clearTimeout(hoverTimer.current);
            hoverTimer.current = null;
        }
    }
    useLayoutEffect(() => () => {
        cancelHoverTimer();
        entered.current = false;
        activatedOnHover.current = false;
    }, [inspectionMode, text]);
    function activate() {
        const node = ref.current;
        if (node) {
            const r = node.getBoundingClientRect();
            activation.current({
                x: r.x, y: r.y, width: r.width, height: r.height,
                measure: publish => {
                    const current = ref.current;
                    if (current) {
                        const bounds = current.getBoundingClientRect();
                        publish({ x: bounds.x, y: bounds.y, width: bounds.width, height: bounds.height });
                    }
                },
                subscribe: onLayout => {
                    const observer = new ResizeObserver(onLayout);
                    // Caption viewport changes can move a word without resizing
                    // it. This subscription exists only while its panel is open.
                    for (let element: Element | null = node; element; element = element.parentElement)
                        observer.observe(element);
                    const onScroll = (event: Event) => {
                        if (event.target instanceof Node && event.target.contains(node)) onLayout();
                    };
                    node.ownerDocument.addEventListener('scroll', onScroll, true);
                    setInspections(count => count + 1);
                    return () => {
                        observer.disconnect();
                        node.ownerDocument.removeEventListener('scroll', onScroll, true);
                        setInspections(count => count - 1);
                    };
                },
                restoreFocus: () => ref.current?.focus()
            });
        }
    }
    function activateHover() {
        activatedOnHover.current = true;
        activate();
    }
    return <button
      ref={ref}
      type="button"
      aria-label={accessibilityLabel ?? `${text}: ${status.replaceAll('_', ' ')}`}
      onPointerEnter={event => {
            if (event.pointerType !== 'mouse' || entered.current)
                return;
            entered.current = true;
            interaction.handlers.onHoverIn();
            switch (inspectionMode) {
                case 'click': break;
                case 'immediate': activateHover(); break;
                case 'delayed':
                    hoverTimer.current = setTimeout(() => {
                        hoverTimer.current = null;
                        if (entered.current) activateHover();
                    }, 300);
                    break;
                // Shift is sampled at entry; no per-word global key listener.
                case 'modifier': if (event.shiftKey) activateHover(); break;
            }
        }}
      onPointerLeave={event => {
            interaction.handlers.onPressOut();
            if (event.pointerType !== 'mouse')
                return;
            cancelHoverTimer();
            entered.current = false;
            activatedOnHover.current = false;
            interaction.handlers.onHoverOut();
        }}
      onFocus={event => interaction.handlers.onFocus(event)}
      onBlur={interaction.handlers.onBlur}
      onPointerUp={interaction.handlers.onPressOut}
      onPointerCancel={interaction.handlers.onPressOut}
      onPointerDown={event => {
            interaction.handlers.onPressIn();
            if (event.pointerType !== 'mouse') {
                cancelHoverTimer();
                activatedOnHover.current = false;
            }
        }}
      onClick={event => {
            cancelHoverTimer();
            // Keyboard/assistive clicks have detail 0; touch/pen presses clear
            // the mouse-hover latch above, so neither loses explicit activation.
            if (event.detail > 0 && activatedOnHover.current)
                return;
            activate();
        }}
      style={{
        display: layout === 'tile' ? 'flex' : level ? 'inline-block' : 'inline', position: level && layout === 'inline' ? 'relative' : undefined,
        ...(layout === 'tile' ? { width: '100%', minHeight: 72, justifyContent: 'center', alignItems: 'center', padding: 8, boxSizing: 'border-box' } : { padding: documentFlow ? 0 : '0 1px', minHeight: documentFlow ? undefined : 44 }),
        ...(surface ? surface({ ...interaction.state, inspected: inspections > 0 }) : documentSurface('bare')), maxWidth: '100%', margin: 0, font: 'inherit', lineHeight: 'inherit', cursor: 'pointer', color: status === 'claimed_known' || status === 'assessed_known' ? knownColor : color, textDecorationLine: status === 'claimed_unknown' || status === 'assessed_unknown' || status === 'mixed' ? 'underline' : 'none', textDecorationStyle: status === 'mixed' ? 'dotted' : 'solid'
    }}>{layout === 'tile' ? <span style={{ display: 'inline-block', position: 'relative', maxWidth: '100%', overflowWrap: 'anywhere' }}>
        {children ?? text}{level ? <LevelStars rank={level.rank} collapse={starCollapse} label={level.label} /> : null}
    </span> : <>{children ?? text}{level ? <LevelStars rank={level.rank} collapse={starCollapse} label={level.label} /> : null}</>}</button>;
}
