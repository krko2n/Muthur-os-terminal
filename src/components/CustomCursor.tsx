import { useEffect, useRef, useState } from 'react';
import { CURSOR_HOTSPOT, type CursorShape } from '../core/cursors';

const TRAIL_LENGTH = 8;

function shapeFor(target: Element | null): CursorShape {
  if (target?.closest('a, button, select, [role="button"], .edex-key')) return 'pointer';
  if (target?.closest('input:not([type="range"]):not([type="color"]), textarea, .xterm-screen')) return 'text';
  return 'normal';
}

/** The themed cursor with its trail. Draws only while something moves. */
export default function CustomCursor() {
  const cursorRef = useRef<HTMLDivElement>(null);
  const trailRefs = useRef<Array<HTMLDivElement | null>>([]);
  const [shape, setShape] = useState<CursorShape>('normal');
  const shapeRef = useRef(shape);
  shapeRef.current = shape;
  const redraw = useRef(() => {});

  useEffect(() => {
    let frame = 0;
    let scale = 1;
    let seen = false;
    let x = 0;
    let y = 0;
    const trail = Array.from({ length: TRAIL_LENGTH }, () => ({ x: 0, y: 0 }));

    const draw = () => {
      frame = 0;
      const [hotX, hotY] = CURSOR_HOTSPOT[shapeRef.current];
      const cursor = cursorRef.current;
      if (cursor) {
        cursor.style.transformOrigin = `${hotX}px ${hotY}px`;
        cursor.style.transform = `translate3d(${x - hotX}px, ${y - hotY}px, 0) scale(${scale})`;
        cursor.style.visibility = 'visible';
      }
      let moving = false;
      for (let i = TRAIL_LENGTH - 1; i >= 0; i--) {
        const goal = i === 0 ? { x, y } : trail[i - 1];
        moving ||= trail[i].x !== goal.x || trail[i].y !== goal.y;
        trail[i] = { ...goal };
        const dot = trailRefs.current[i];
        if (!dot) continue;
        dot.style.transform = `translate3d(${goal.x - 1.5}px, ${goal.y - 1.5}px, 0) scale(${1 - i / TRAIL_LENGTH / 2})`;
        dot.style.opacity = moving ? String((1 - i / TRAIL_LENGTH) * 0.4) : '0';
      }
      if (moving) frame = requestAnimationFrame(draw);
    };
    const schedule = () => {
      frame ||= requestAnimationFrame(draw);
    };
    redraw.current = () => {
      if (seen) schedule();
    };

    const onMove = (event: MouseEvent) => {
      ({ clientX: x, clientY: y } = event);
      if (!seen) {
        seen = true;
        trail.fill({ x, y });
      }
      setShape(shapeFor(event.target as Element | null));
      schedule();
    };
    const press = (value: number) => () => {
      scale = value;
      schedule();
    };
    const onDown = press(0.8);
    const onUp = press(1);

    window.addEventListener('mousemove', onMove, { passive: true });
    window.addEventListener('mousedown', onDown);
    window.addEventListener('mouseup', onUp);
    return () => {
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('mouseup', onUp);
      cancelAnimationFrame(frame);
    };
  }, []);

  // The hotspot depends on the shape.
  useEffect(() => {
    redraw.current();
  }, [shape]);

  return (
    <>
      {Array.from({ length: TRAIL_LENGTH }, (_, i) => (
        <div key={i} ref={(element) => { trailRefs.current[i] = element; }} className="cursor-trail" />
      ))}
      <div ref={cursorRef} className="custom-cursor" style={{ backgroundImage: `var(--cursor-art-${shape})` }} />
    </>
  );
}
