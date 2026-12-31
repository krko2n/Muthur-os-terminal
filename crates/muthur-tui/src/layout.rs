//! How the shells of one tab share its space: a tree of splits whose leaves
//! are panes, laid out in whole character cells. The same model as
//! src/core/panes.ts in the desktop edition.

use ratatui_core::layout::Rect;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PaneId(pub u32);

/// `Row` puts the two halves side by side, `Column` one above the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Row,
    Column,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Up,
    Down,
}

impl Side {
    fn direction(self) -> Direction {
        match self {
            Side::Left | Side::Right => Direction::Row,
            Side::Up | Side::Down => Direction::Column,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Layout {
    Pane(PaneId),
    Split {
        direction: Direction,
        /// Share of the first half.
        ratio: f32,
        first: Box<Layout>,
        second: Box<Layout>,
    },
}

/// Where one pane is on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub id: PaneId,
    /// The line that names the pane. Only tabs with several panes have one;
    /// it also separates a pane from the one above it.
    pub title: Option<Rect>,
    /// Where the shell is drawn. Empty when the screen is too small.
    pub body: Rect,
}

impl Placed {
    /// Title and body together.
    pub fn outline(&self) -> Rect {
        match self.title {
            Some(title) => Rect::new(title.x, title.y, title.width, self.body.height + 1),
            None => self.body,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arrangement {
    pub panes: Vec<Placed>,
    /// The lines between panes that stand side by side, one column wide.
    pub dividers: Vec<Rect>,
}

impl Arrangement {
    pub fn pane(&self, id: PaneId) -> Option<&Placed> {
        self.panes.iter().find(|placed| placed.id == id)
    }
}

pub const MAX_PANES: usize = 8;
/// The smallest shell a split may create.
pub const MIN_COLUMNS: u16 = 10;
pub const MIN_ROWS: u16 = 3;
/// Share of the space a divider can be dragged to.
const MIN_RATIO: f32 = 0.1;

/// Lengths of the two halves of `length` cells. Halves side by side lose one
/// cell to the line between them.
fn halves(length: u16, ratio: f32, direction: Direction) -> (u16, u16) {
    let (gap, smallest) = match direction {
        Direction::Row => (1, 1),
        // A title and one line of shell.
        Direction::Column => (0, 2),
    };
    let usable = length.saturating_sub(gap);
    if usable < smallest * 2 {
        // No room for two: the first one gets what there is.
        return (usable, 0);
    }
    let first = (f32::from(usable) * ratio).round() as u16;
    let first = first.clamp(smallest, usable - smallest);
    (first, usable - first)
}

fn split_area(area: Rect, ratio: f32, direction: Direction) -> (Rect, Rect) {
    match direction {
        Direction::Row => {
            let (first, second) = halves(area.width, ratio, direction);
            (
                Rect::new(area.x, area.y, first, area.height),
                // An empty second half stays inside the area.
                Rect::new(
                    area.x + (first + 1).min(area.width),
                    area.y,
                    second,
                    area.height,
                ),
            )
        }
        Direction::Column => {
            let (first, second) = halves(area.height, ratio, direction);
            (
                Rect::new(area.x, area.y, area.width, first),
                Rect::new(area.x, area.y + first, area.width, second),
            )
        }
    }
}

impl Layout {
    pub fn panes(&self) -> Vec<PaneId> {
        match self {
            Layout::Pane(id) => vec![*id],
            Layout::Split { first, second, .. } => {
                let mut panes = first.panes();
                panes.extend(second.panes());
                panes
            }
        }
    }

    pub fn contains(&self, pane: PaneId) -> bool {
        self.panes().contains(&pane)
    }

    /// Gives `target` a neighbour: `added` takes its right or lower half.
    pub fn split(&mut self, target: PaneId, added: PaneId, direction: Direction) {
        match self {
            Layout::Pane(id) if *id == target => {
                *self = Layout::Split {
                    direction,
                    ratio: 0.5,
                    first: Box::new(Layout::Pane(target)),
                    second: Box::new(Layout::Pane(added)),
                };
            }
            Layout::Pane(_) => {}
            Layout::Split { first, second, .. } => {
                first.split(target, added, direction);
                second.split(target, added, direction);
            }
        }
    }

    /// The tree without that pane; its neighbour gets the space. `None` when
    /// it was the last one.
    pub fn without(self, target: PaneId) -> Option<Layout> {
        match self {
            Layout::Pane(id) if id == target => None,
            Layout::Pane(_) => Some(self),
            Layout::Split {
                direction,
                ratio,
                first,
                second,
            } => match (first.without(target), second.without(target)) {
                (Some(first), Some(second)) => Some(Layout::Split {
                    direction,
                    ratio,
                    first: Box::new(first),
                    second: Box::new(second),
                }),
                (first, second) => first.or(second),
            },
        }
    }

    /// The pane next to `target` in the tree, which gets its space, and the
    /// focus, when it closes.
    pub fn takes_over(&self, target: PaneId) -> Option<PaneId> {
        let Layout::Split { first, second, .. } = self else {
            return None;
        };
        if **first == Layout::Pane(target) {
            return second.panes().first().copied();
        }
        if **second == Layout::Pane(target) {
            return first.panes().last().copied();
        }
        first
            .takes_over(target)
            .or_else(|| second.takes_over(target))
    }

    /// Places every pane in `area`.
    pub fn arrange(&self, area: Rect) -> Arrangement {
        let mut arrangement = Arrangement::default();
        let titled = matches!(self, Layout::Split { .. });
        self.place(area, titled, &mut arrangement);
        arrangement
    }

    fn place(&self, area: Rect, titled: bool, arrangement: &mut Arrangement) {
        match self {
            Layout::Pane(id) => {
                let (title, body) = if titled && area.height > 0 {
                    (
                        Some(Rect::new(area.x, area.y, area.width, 1)),
                        Rect::new(area.x, area.y + 1, area.width, area.height - 1),
                    )
                } else {
                    (None, area)
                };
                arrangement.panes.push(Placed {
                    id: *id,
                    title,
                    body,
                });
            }
            Layout::Split {
                direction,
                ratio,
                first,
                second,
            } => {
                let (first_area, second_area) = split_area(area, *ratio, *direction);
                if *direction == Direction::Row && second_area.width > 0 {
                    arrangement.dividers.push(Rect::new(
                        first_area.right(),
                        area.y,
                        1,
                        area.height,
                    ));
                }
                first.place(first_area, titled, arrangement);
                second.place(second_area, titled, arrangement);
            }
        }
    }

    /// Whether `target` is large enough in `area` to be split that way.
    pub fn can_split(&self, target: PaneId, direction: Direction, area: Rect) -> bool {
        if self.panes().len() >= MAX_PANES {
            return false;
        }
        let mut after = self.clone();
        // A number no pane has.
        let added = PaneId(u32::MAX);
        after.split(target, added, direction);
        let arrangement = after.arrange(area);
        [target, added].iter().all(|id| {
            arrangement.pane(*id).is_some_and(|placed| {
                placed.body.width >= MIN_COLUMNS && placed.body.height >= MIN_ROWS
            })
        })
    }

    /// The pane on that side of `from`: the one sharing the longest edge.
    pub fn neighbour(&self, from: PaneId, side: Side, area: Rect) -> Option<PaneId> {
        let arrangement = self.arrange(area);
        let here = arrangement.pane(from)?.outline();
        let overlap = |a_start: u16, a_end: u16, b_start: u16, b_end: u16| {
            a_end.min(b_end).saturating_sub(a_start.max(b_start))
        };
        let mut best = None;
        let mut longest = 0;
        for placed in &arrangement.panes {
            let there = placed.outline();
            if placed.id == from || there.is_empty() {
                continue;
            }
            // Side by side there is a line in between, above each other not.
            let touches = match side {
                Side::Left => there.right() + 1 == here.left(),
                Side::Right => here.right() + 1 == there.left(),
                Side::Up => there.bottom() == here.top(),
                Side::Down => here.bottom() == there.top(),
            };
            let shared = match side.direction() {
                Direction::Row => overlap(here.top(), here.bottom(), there.top(), there.bottom()),
                Direction::Column => {
                    overlap(here.left(), here.right(), there.left(), there.right())
                }
            };
            if touches && shared > longest {
                best = Some(placed.id);
                longest = shared;
            }
        }
        best
    }

    /// Moves the nearest border of `pane` that can move that way by one cell.
    /// Returns whether anything moved.
    pub fn resize(&mut self, pane: PaneId, side: Side, area: Rect) -> bool {
        self.resize_in(pane, side, area) == Some(true)
    }

    /// `None`: the pane is not in this part. `Some(false)`: it is, and no
    /// border in this part could move.
    fn resize_in(&mut self, pane: PaneId, side: Side, area: Rect) -> Option<bool> {
        let Layout::Split {
            direction,
            ratio,
            first,
            second,
        } = self
        else {
            return (*self == Layout::Pane(pane)).then_some(false);
        };
        let (first_area, second_area) = split_area(area, *ratio, *direction);
        let moved = first
            .resize_in(pane, side, first_area)
            .or_else(|| second.resize_in(pane, side, second_area))?;
        if moved || *direction != side.direction() {
            return Some(moved);
        }

        let (length, current) = match direction {
            Direction::Row => (area.width.saturating_sub(1), first_area.width),
            Direction::Column => (area.height, first_area.height),
        };
        let wanted = match side {
            Side::Left | Side::Up => current.saturating_sub(1),
            Side::Right | Side::Down => current + 1,
        };
        let new_ratio =
            (f32::from(wanted) / f32::from(length.max(1))).clamp(MIN_RATIO, 1.0 - MIN_RATIO);
        let (before, _) = halves(
            match direction {
                Direction::Row => area.width,
                Direction::Column => area.height,
            },
            new_ratio,
            *direction,
        );
        if before == current {
            return Some(false);
        }
        *ratio = new_ratio;
        Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: PaneId = PaneId(1);
    const B: PaneId = PaneId(2);
    const C: PaneId = PaneId(3);
    const D: PaneId = PaneId(4);
    const SCREEN: Rect = Rect::new(10, 2, 81, 30);

    fn split(mut layout: Layout, target: PaneId, added: PaneId, direction: Direction) -> Layout {
        layout.split(target, added, direction);
        layout
    }

    /// A on the left, B above C on the right.
    fn three() -> Layout {
        let layout = split(Layout::Pane(A), A, B, Direction::Row);
        split(layout, B, C, Direction::Column)
    }

    fn body(layout: &Layout, id: PaneId) -> Rect {
        layout.arrange(SCREEN).pane(id).unwrap().body
    }

    #[test]
    fn one_pane_has_the_whole_tab_and_no_title() {
        let arrangement = Layout::Pane(A).arrange(SCREEN);
        assert_eq!(
            arrangement.panes,
            [Placed {
                id: A,
                title: None,
                body: SCREEN
            }]
        );
        assert!(arrangement.dividers.is_empty());
    }

    #[test]
    fn panes_fill_the_tab_without_gaps_or_overlap() {
        let layout = split(three(), A, D, Direction::Column);
        let arrangement = layout.arrange(SCREEN);
        let mut covered = vec![0u8; usize::from(SCREEN.width) * usize::from(SCREEN.height)];
        let mut cover = |rect: Rect| {
            for y in rect.top()..rect.bottom() {
                for x in rect.left()..rect.right() {
                    let index = usize::from(y - SCREEN.y) * usize::from(SCREEN.width)
                        + usize::from(x - SCREEN.x);
                    covered[index] += 1;
                }
            }
        };
        for placed in &arrangement.panes {
            cover(placed.title.expect("several panes have titles"));
            cover(placed.body);
        }
        for divider in &arrangement.dividers {
            cover(*divider);
        }
        assert!(covered.iter().all(|times| *times == 1));
        assert_eq!(layout.panes(), [A, D, B, C]);
    }

    #[test]
    fn a_split_shares_the_space_evenly() {
        let layout = split(Layout::Pane(A), A, B, Direction::Row);
        // 81 columns: 40, the line, 40. One row each for the titles.
        assert_eq!(body(&layout, A), Rect::new(10, 3, 40, 29));
        assert_eq!(body(&layout, B), Rect::new(51, 3, 40, 29));
        assert_eq!(layout.arrange(SCREEN).dividers, [Rect::new(50, 2, 1, 30)]);

        let layout = split(Layout::Pane(A), A, B, Direction::Column);
        assert_eq!(body(&layout, A), Rect::new(10, 3, 81, 14));
        assert_eq!(body(&layout, B), Rect::new(10, 18, 81, 14));
        assert!(layout.arrange(SCREEN).dividers.is_empty());
    }

    #[test]
    fn closing_a_pane_gives_its_space_to_the_neighbour() {
        let layout = three();
        assert_eq!(layout.takes_over(B), Some(C));
        assert_eq!(layout.takes_over(C), Some(B));
        assert_eq!(layout.takes_over(A), Some(B));

        let left = layout.clone().without(B).unwrap();
        assert_eq!(left, split(Layout::Pane(A), A, C, Direction::Row));
        assert_eq!(left.without(A), Some(Layout::Pane(C)));
        assert_eq!(Layout::Pane(A).without(A), None);
        assert_eq!(Layout::Pane(A).takes_over(A), None);
    }

    #[test]
    fn focus_moves_to_the_pane_on_that_side() {
        let layout = three();
        let go = |from, side| layout.neighbour(from, side, SCREEN);
        assert_eq!(go(A, Side::Right), Some(B), "the upper one comes first");
        assert_eq!(go(B, Side::Left), Some(A));
        assert_eq!(go(C, Side::Left), Some(A));
        assert_eq!(go(B, Side::Down), Some(C));
        assert_eq!(go(C, Side::Up), Some(B));
        assert_eq!(go(A, Side::Left), None);
        assert_eq!(go(A, Side::Down), None);
        assert_eq!(go(C, Side::Right), None);
    }

    #[test]
    fn a_border_moves_one_cell_at_a_time_and_stops_at_the_edge() {
        let mut layout = three();
        assert!(layout.resize(A, Side::Right, SCREEN));
        assert_eq!(body(&layout, A).width, 41);
        assert_eq!(body(&layout, B).width, 39);
        // From the other side it is the same border.
        assert!(layout.resize(C, Side::Left, SCREEN));
        assert!(layout.resize(C, Side::Left, SCREEN));
        assert_eq!(body(&layout, A).width, 39);

        // C has a border above it, A has none.
        assert!(layout.resize(C, Side::Up, SCREEN));
        assert_eq!(body(&layout, B).height, 13);
        assert_eq!(body(&layout, C).height, 15);
        assert!(!layout.resize(A, Side::Up, SCREEN));

        let mut moves = 0;
        while layout.resize(A, Side::Left, SCREEN) {
            moves += 1;
            assert!(moves < 100, "the border never stopped");
        }
        assert_eq!(body(&layout, A).width, 8, "a tenth of the tab is kept");
    }

    #[test]
    fn a_pane_is_only_split_when_both_halves_are_usable() {
        let layout = Layout::Pane(A);
        let fits = |width, height, direction| {
            layout.can_split(A, direction, Rect::new(0, 0, width, height))
        };
        assert!(fits(21, 4, Direction::Row));
        assert!(!fits(20, 4, Direction::Row), "two halves of 10 and a line");
        assert!(!fits(21, 3, Direction::Row), "the titles take a row");
        assert!(fits(10, 8, Direction::Column));
        assert!(!fits(10, 7, Direction::Column));

        let mut full = Layout::Pane(PaneId(0));
        for id in 1..MAX_PANES as u32 {
            full.split(PaneId(id - 1), PaneId(id), Direction::Row);
        }
        let huge = Rect::new(0, 0, 1000, 100);
        assert!(!full.can_split(PaneId(0), Direction::Column, huge));
    }

    #[test]
    fn a_screen_that_is_too_small_hides_panes_instead_of_breaking() {
        let layout = split(three(), A, D, Direction::Column);
        for (width, height) in [(0, 0), (1, 1), (2, 3), (5, 2), (3, 40)] {
            let area = Rect::new(0, 0, width, height);
            let arrangement = layout.arrange(area);
            assert_eq!(arrangement.panes.len(), 4);
            for placed in &arrangement.panes {
                let outline = placed.outline();
                assert!(
                    outline.right() <= area.right() && outline.bottom() <= area.bottom(),
                    "{placed:?} leaves {area:?}"
                );
            }
        }
    }
}
