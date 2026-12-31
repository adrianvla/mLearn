// An inline HTML button is the web text-rendering boundary: it preserves
// phrasing layout while providing browser keyboard activation and real focus.
import { useLayoutEffect, useRef, useState, type PropsWithChildren } from 'react';
import { useTexts } from '@mlearn/texts/react';
import type { InlineWordContentProps, InlineWordProps, TextBounds } from './InlineWord.types';
import { spokenWord } from './spokenWord';
import { isKnown, isUnknown } from './wordColor';
import { LevelStars } from './LevelStars.web';
import { wordSurface, type WordLook } from './primitives/DocumentSurface';
import { useInteractionState } from './primitives/InteractionState';

/** The word, and the line or column of the text block it stands in. */
function boundsOf(node: Element): TextBounds {
    const { x, y, width, height } = node.getBoundingClientRect();
    let block = node.parentElement;
    while (block && /^(inline|ruby|contents)/.test(getComputedStyle(block).display)) block = block.parentElement;
    if (!block) return { x, y, width, height };
    const text = block.getBoundingClientRect();
    return { x, y, width, height, line: getComputedStyle(node).writingMode.startsWith('vertical')
        ? { x, width, y: text.y, height: text.height } : { x: text.x, width: text.width, y, height } };
}

/** Holds a word that is a box of its own in running text. A browser breaks the line after any such box, so the 、 or 。
 * behind it could begin the next line. Where the text around the box does not wrap, the letters that meet decide
 * instead: a closing mark stays with its word, and another word may still start a line. */
export const WordInLine = ({ children }: PropsWithChildren) => <span style={{ whiteSpace: 'nowrap' }}>{children}</span>;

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
    documentFlow, color, knownColor, level, starCollapse, layout = 'inline', running = false, look, page, lang }: InlineWordProps & {
        /** Its writing, where the text around it does not say so already. */
        readonly lang?: string; readonly color: string; readonly knownColor: string; readonly look: WordLook;
        /** The colour behind the word, which its level ink reads against. */
        readonly page: string }) {
  const read = useTexts();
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
            activation.current({
                ...boundsOf(node),
                measure: publish => {
                    const current = ref.current;
                    if (current) publish(boundsOf(current));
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
    const word = <button
      ref={ref}
      lang={lang}
      type="button"
      aria-label={read(accessibilityLabel ?? spokenWord(text, status))}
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
        whiteSpace: running ? 'pre-wrap' : undefined, ...wordSurface(look, { ...interaction.state, inspected: inspections > 0 }), maxWidth: '100%', margin: 0, font: 'inherit', lineHeight: documentFlow ? 'var(--mlearn-word-line, inherit)' : 'inherit', cursor: 'pointer', color: isKnown(status) ? knownColor : color, textDecorationLine: isUnknown(status) || status === 'mixed' ? 'underline' : 'none', textDecorationStyle: status === 'mixed' ? 'dotted' : 'solid'
    }}>{layout === 'tile' ? <span style={{ display: 'inline-block', position: 'relative', maxWidth: '100%', overflowWrap: 'anywhere' }}>
        {children ?? text}{level ? <LevelStars rank={level.rank} page={page} collapse={starCollapse} label={level.label} /> : null}
    </span> : <>{children ?? text}{level ? <LevelStars rank={level.rank} page={page} collapse={starCollapse} label={level.label} /> : null}</>}</button>;
    return running && layout === 'inline' ? <WordInLine>{word}</WordInLine> : word;
}
