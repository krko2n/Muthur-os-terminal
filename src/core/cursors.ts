// Cursor artwork in the theme's accent colour, used both by the animated
// cursor and as native CSS cursors where animation is off.

export type CursorShape = 'normal' | 'pointer' | 'text';

/** The pixel of the 32x32 picture that points, i.e. where a click lands. */
export const CURSOR_HOTSPOT: Record<CursorShape, readonly [number, number]> = {
  normal: [6, 2],
  pointer: [6, 2],
  text: [16, 16],
};

const ART: Record<CursorShape, string> = {
  normal:
    "<path d='M6 2 L6 22 L11 17 L15 25 L18 23.5 L14 16 L20 16 Z'/><circle cx='10' cy='10' r='1.5' fill='COLOR' stroke='none'/>",
  pointer:
    "<path d='M6 2 L6 20 L10 16 L13 22 L16 20.5 L13 15 L18 15 Z'/><circle cx='22' cy='22' r='5'/><circle cx='22' cy='22' r='1.5' fill='COLOR' stroke='none'/>",
  text: "<path d='M12 4 L20 4 M12 28 L20 28 M16 4 L16 28'/>",
};

/** CSS url() with the cursor picture. */
export function cursorImage(shape: CursorShape, color: string): string {
  const svg = `<svg xmlns='http://www.w3.org/2000/svg' width='32' height='32'><g fill='rgba(0,0,0,0.45)' stroke='COLOR' stroke-width='1.6'>${ART[shape]}</g></svg>`;
  return `url("data:image/svg+xml,${encodeURIComponent(svg.split('COLOR').join(color))}")`;
}

/** Complete value for the CSS cursor property. */
export function nativeCursor(shape: CursorShape, color: string): string {
  const [x, y] = CURSOR_HOTSPOT[shape];
  return `${cursorImage(shape, color)} ${x} ${y}, ${shape === 'normal' ? 'default' : shape}`;
}
