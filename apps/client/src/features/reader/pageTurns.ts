import { useEffect, useRef, type RefObject } from 'react';

const pause = 150, push = 40, swipe = 48;

/** Turns pages of text by key, wheel, swipe and a click beside the text. `rtl`: the next page lies on the left. */
export function usePageTurns(root: RefObject<HTMLElement | null>, rtl: boolean, onTurn: (direction: 'previous' | 'next') => void) {
    const turn = useRef(onTurn); turn.current = onTurn;
    useEffect(() => {
        const node = root.current;
        if (!node) return;
        const towards = (right: boolean) => turn.current(right === rtl ? 'previous' : 'next');
        const key = (event: KeyboardEvent) => {
            if (event.altKey || event.ctrlKey || event.metaKey) return;
            const word = event.target instanceof Element && event.target.closest('button') !== null;
            if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') towards(event.key === 'ArrowRight');
            else if (event.key === 'PageDown' || event.key === 'PageUp') turn.current(event.key === 'PageDown' ? 'next' : 'previous');
            else if (event.key === ' ' && !word) turn.current(event.shiftKey ? 'previous' : 'next');
            else return;
            event.preventDefault();
        };
        // One push of a wheel or a touchpad turns one page, however long it runs on; only a stronger one is a new push.
        let travelled = 0, last = 0, strength = 0, spent = false;
        const wheel = (event: WheelEvent) => {
            if (event.ctrlKey) return;
            event.preventDefault();
            const unit = event.deltaMode === 1 ? 24 : event.deltaMode === 2 ? node.clientHeight : 1;
            const delta = unit * (Math.abs(event.deltaX) > Math.abs(event.deltaY) ? rtl ? -event.deltaX : event.deltaX : event.deltaY);
            const size = Math.abs(delta);
            if (event.timeStamp - last > pause || spent && size > strength * 1.5 + 10) { travelled = 0; spent = false; }
            last = event.timeStamp; strength = size;
            if (spent) return;
            travelled += delta;
            if (Math.abs(travelled) < push) return;
            spent = true;
            turn.current(travelled > 0 ? 'next' : 'previous');
        };
        let from: { readonly id: number; readonly x: number; readonly y: number } | null = null, swiped = false;
        const down = (event: PointerEvent) => {
            swiped = false;
            from = event.pointerType !== 'mouse' && event.isPrimary ? { id: event.pointerId, x: event.clientX, y: event.clientY } : null;
        };
        const up = (event: PointerEvent) => {
            if (from?.id !== event.pointerId) return;
            const across = event.clientX - from.x, along = event.clientY - from.y;
            from = null;
            if (Math.abs(across) < swipe || Math.abs(across) < 1.5 * Math.abs(along)) return;
            swiped = true;
            towards(across < 0);
        };
        const cancel = () => { from = null; };
        const click = (event: MouseEvent) => {
            if (swiped) { swiped = false; event.preventDefault(); event.stopPropagation(); return; }
            if (event.button !== 0 || event.target instanceof Element && event.target.closest('button')) return;
            if (!(node.ownerDocument.getSelection()?.isCollapsed ?? true)) return;
            const box = node.getBoundingClientRect(), edge = Math.max(44, box.width * 0.12), x = event.clientX - box.left;
            if (x < edge) towards(false); else if (x > box.width - edge) towards(true);
        };
        node.addEventListener('keydown', key);
        node.addEventListener('wheel', wheel, { passive: false });
        node.addEventListener('pointerdown', down);
        node.addEventListener('pointerup', up);
        node.addEventListener('pointercancel', cancel);
        node.addEventListener('click', click, true);
        return () => {
            node.removeEventListener('keydown', key);
            node.removeEventListener('wheel', wheel);
            node.removeEventListener('pointerdown', down);
            node.removeEventListener('pointerup', up);
            node.removeEventListener('pointercancel', cancel);
            node.removeEventListener('click', click, true);
        };
    }, [root, rtl]);
}
