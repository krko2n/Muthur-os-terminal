// How the shells of one tab share its space: a tree of splits whose leaves are
// names (shell ids on screen, folders in the saved tabs).
// No React, no DOM: covered by unit tests.

/** 'row' puts the two halves side by side, 'column' one above the other. */
export type Direction = 'row' | 'column';
export type Side = 'left' | 'right' | 'up' | 'down';

export interface Split {
  direction: Direction;
  /** Share of the first half. */
  ratio: number;
  first: Pane;
  second: Pane;
}

export type Pane = string | Split;

/** Position within the tab, as fractions of its size. */
export interface Rect {
  left: number;
  top: number;
  width: number;
  height: number;
}

export interface Divider {
  /** The way to its split from the top of the tree. */
  path: Array<'first' | 'second'>;
  direction: Direction;
  ratio: number;
  /** The space its split divides. */
  area: Rect;
}

export const WHOLE_TAB: Rect = { left: 0, top: 0, width: 1, height: 1 };
export const MAX_PANES = 8;
const MIN_RATIO = 0.1;

export function clampRatio(ratio: number): number {
  return Number.isFinite(ratio) ? Math.min(1 - MIN_RATIO, Math.max(MIN_RATIO, ratio)) : 0.5;
}

export function leaves(pane: Pane): string[] {
  return typeof pane === 'string' ? [pane] : [...leaves(pane.first), ...leaves(pane.second)];
}

/** The same layout with other names. `rename` gets the leaves in order. */
export function mapLeaves(pane: Pane, rename: (leaf: string, index: number) => string): Pane {
  let index = 0;
  const visit = (node: Pane): Pane =>
    typeof node === 'string'
      ? rename(node, index++)
      : { ...node, first: visit(node.first), second: visit(node.second) };
  return visit(pane);
}

export function splitPane(root: Pane, target: string, added: string, direction: Direction): Pane {
  if (typeof root === 'string') return root === target ? { direction, ratio: 0.5, first: root, second: added } : root;
  return {
    ...root,
    first: splitPane(root.first, target, added, direction),
    second: splitPane(root.second, target, added, direction),
  };
}

/** The tree without that leaf; its neighbour gets the space. Null when empty. */
export function removePane(root: Pane, target: string): Pane | null {
  if (typeof root === 'string') return root === target ? null : root;
  const first = removePane(root.first, target);
  const second = removePane(root.second, target);
  if (first === null) return second;
  if (second === null) return first;
  return { ...root, first, second };
}

/** The pane next to `target` in the tree, which gets its space on close. */
export function takesOver(root: Pane, target: string): string | null {
  if (typeof root === 'string') return null;
  if (root.first === target) return leaves(root.second)[0];
  if (root.second === target) return leaves(root.first).at(-1) ?? null;
  return takesOver(root.first, target) ?? takesOver(root.second, target);
}

export function resizeSplit(root: Pane, path: Divider['path'], ratio: number): Pane {
  if (typeof root === 'string') return root;
  const [half, ...rest] = path;
  if (!half) return { ...root, ratio: clampRatio(ratio) };
  return { ...root, [half]: resizeSplit(root[half], rest, ratio) };
}

export function arrange(root: Pane): { rects: Map<string, Rect>; dividers: Divider[] } {
  const rects = new Map<string, Rect>();
  const dividers: Divider[] = [];
  const visit = (node: Pane, area: Rect, path: Divider['path']) => {
    if (typeof node === 'string') {
      rects.set(node, area);
      return;
    }
    const { direction, ratio } = node;
    dividers.push({ path, direction, ratio, area });
    const { left, top, width, height } = area;
    const [first, second]: [Rect, Rect] = direction === 'row'
      ? [{ left, top, height, width: width * ratio }, { top, height, left: left + width * ratio, width: width * (1 - ratio) }]
      : [{ left, top, width, height: height * ratio }, { left, width, top: top + height * ratio, height: height * (1 - ratio) }];
    visit(node.first, first, [...path, 'first']);
    visit(node.second, second, [...path, 'second']);
  };
  visit(root, WHOLE_TAB, []);
  return { rects, dividers };
}

/** The pane on that side of `from`: the one sharing the longest edge. */
export function neighbour(root: Pane, from: string, side: Side): string | null {
  const { rects } = arrange(root);
  const here = rects.get(from);
  if (!here) return null;
  const horizontal = side === 'left' || side === 'right';
  const touches = (there: Rect) => {
    const gap = {
      left: there.left + there.width - here.left,
      right: here.left + here.width - there.left,
      up: there.top + there.height - here.top,
      down: here.top + here.height - there.top,
    }[side];
    return Math.abs(gap) < 1e-6;
  };
  const sharedEdge = (there: Rect) =>
    horizontal
      ? Math.min(here.top + here.height, there.top + there.height) - Math.max(here.top, there.top)
      : Math.min(here.left + here.width, there.left + there.width) - Math.max(here.left, there.left);

  let best: string | null = null;
  let longest = 1e-6;
  for (const [id, rect] of rects) {
    if (id === from || !touches(rect) || sharedEdge(rect) <= longest) continue;
    best = id;
    longest = sharedEdge(rect);
  }
  return best;
}
