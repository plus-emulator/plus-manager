import { useEffect, useRef, type PointerEvent as ReactPointerEvent } from 'react';

function point(grid: HTMLDivElement, pointer: PointerEvent) {
    const rect = grid.getBoundingClientRect();
    const x = pointer.clientX - rect.left - grid.clientLeft;
    const y = pointer.clientY - rect.top - grid.clientTop;
    return {
        x: grid.scrollLeft + Math.max(0, Math.min(grid.clientWidth, x)),
        y: grid.scrollTop + Math.max(0, Math.min(grid.clientHeight, y)),
    };
}

export function useOfferMarquee(selected: number[], onSelect: (ids: number[]) => void) {
    const overlay = useRef<HTMLDivElement>(null);
    const shiftPointer = useRef(false);
    const active = useRef<AbortController | null>(null);
    useEffect(() => () => active.current?.abort(), []);

    function start(
        event: ReactPointerEvent<HTMLDivElement>,
        onClick: (id: number, original: number[]) => void,
        onDrag: (id: number | null) => void,
    ) {
        const box = overlay.current;
        if (!box || active.current || !event.isPrimary || event.button !== 0) return;
        shiftPointer.current = event.shiftKey;
        if (!event.shiftKey) return;
        event.preventDefault();
        const grid: HTMLDivElement = event.currentTarget;
        const button = (event.target as Element).closest<HTMLButtonElement>('[data-offer-id]');
        (button ?? grid).focus({ preventScroll: true });
        const { pointerId } = event;
        grid.setPointerCapture(pointerId);
        active.current = new AbortController();
        const { signal } = active.current;
        const tiles = Array.from(grid.querySelectorAll<HTMLButtonElement>('[data-offer-id]'));
        const original = event.ctrlKey || event.metaKey ? selected : [];
        const origin = point(grid, event.nativeEvent);
        let last = selected;
        let pointer = event.nativeEvent;
        let frame = 0;
        let time = 0;

        function draw() {
            if (!box || box.hidden) return;
            const end = point(grid, pointer);
            const left = Math.min(origin.x, end.x);
            const top = Math.min(origin.y, end.y);
            const right = Math.max(origin.x, end.x);
            const bottom = Math.max(origin.y, end.y);
            const next = new Set(original);
            for (const tile of tiles) {
                if (
                    tile.offsetLeft <= right &&
                    tile.offsetLeft + tile.offsetWidth >= left &&
                    tile.offsetTop <= bottom &&
                    tile.offsetTop + tile.offsetHeight >= top
                ) {
                    next.add(Number(tile.dataset.offerId));
                }
            }
            box.style.transform = 'translate(' + left + 'px,' + top + 'px)';
            box.style.width = right - left + 'px';
            box.style.height = bottom - top + 'px';
            if (next.size !== last.length || last.some((id) => !next.has(id))) {
                last = [...next];
                onSelect(last);
            }
        }

        function autoScroll(now: number) {
            const rect = grid.getBoundingClientRect();
            const top = Math.max(0, rect.top) + 32;
            const bottom = Math.min(window.innerHeight, rect.bottom) - 32;
            const distance = pointer.clientY - Math.max(top, Math.min(pointer.clientY, bottom));
            const speed = Math.max(-1, Math.min(1, distance / 32));
            const previous = grid.scrollTop;
            if (!speed) {
                frame = 0;
                return;
            }
            const elapsed = time ? Math.min(now - time, 32) : 16;
            grid.scrollTop += Math.sign(speed) * Math.max(1, Math.abs(speed) * elapsed * 0.6);
            time = now;
            frame = grid.scrollTop !== previous ? requestAnimationFrame(autoScroll) : 0;
        }

        function cancel() {
            active.current?.abort();
            if (last !== selected) onSelect(selected);
        }

        signal.addEventListener('abort', () => {
            active.current = null;
            cancelAnimationFrame(frame);
            box.hidden = true;
            if (grid.hasPointerCapture(pointerId)) grid.releasePointerCapture(pointerId);
        });
        grid.addEventListener(
            'pointermove',
            (move) => {
                if (move.pointerId !== pointerId) return;
                pointer = move;
                if (box.hidden && Math.hypot(move.clientX - event.clientX, move.clientY - event.clientY) < 4) return;
                box.hidden = false;
                draw();
                if (!frame) {
                    time = 0;
                    frame = requestAnimationFrame(autoScroll);
                }
            },
            { signal },
        );
        grid.addEventListener(
            'pointerup',
            (up) => {
                if (up.pointerId !== pointerId) return;
                pointer = up;
                if (box.hidden) {
                    if (button) onClick(Number(button.dataset.offerId), original);
                } else {
                    draw();
                    onDrag(button ? Number(button.dataset.offerId) : null);
                }
                active.current?.abort();
            },
            { signal },
        );
        function interrupted(lost: PointerEvent) {
            if (lost.pointerId === pointerId) cancel();
        }
        grid.addEventListener('pointercancel', interrupted, { signal });
        grid.addEventListener('lostpointercapture', interrupted, { signal });
        window.addEventListener('scroll', draw, { signal, capture: true });
        window.addEventListener('blur', cancel, { signal });
        window.addEventListener(
            'keydown',
            (key) => {
                if (key.key === 'Escape') cancel();
            },
            { signal },
        );
    }

    return { overlay, active, shiftPointer, start };
}
