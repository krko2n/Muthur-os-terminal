//! What the interface has on a screen of pixels with a mouse, beyond what a
//! terminal shows: the desktop edition's division of the screen, the globe
//! with its live data, and the list of what a click hits.

use crate::graphics::{facing_turn, Globe, Kind, Mark, Picture};
use crate::layout::PaneId;
use crate::panels::fit;
use crate::settings::Shares;
use crate::text::wrap;
use crate::theme::{Glyphs, Palette, Rgb, Role};
use crate::ui::{self, Regions};
use muthur_core::globe::{describe_quake, describe_station, Quake, Station};
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use std::time::{Duration, Instant};
use unicode_width::UnicodeWidthStr;

/// The smallest screen, in cells, that is divided as on the desktop. A
/// smaller one gets the division of the text interface.
pub const DESKTOP_FROM: (u16, u16) = (120, 34);

/// The earthquakes are asked for this often, the station's position this
/// often while it is followed: as in the desktop edition.
const QUAKES_EVERY: Duration = Duration::from_secs(600);
const STATION_EVERY: Duration = Duration::from_secs(10);
/// A feed that failed is asked again after this long.
const RETRY_AFTER: Duration = Duration::from_secs(60);
/// The globe turns this many radians a second.
const TURN_SPEED: f32 = 0.06;
/// The coastlines are drawn in over this long.
const DRAWN_IN: Duration = Duration::from_millis(1500);
/// The headline moves to the next earthquake after this long.
const HEADLINE_FOR: Duration = Duration::from_secs(6);
const HEADLINES: usize = 8;
/// Positions of the station that are kept for its trail.
const TRAIL: usize = 90;
/// Time between two pictures of the turning globe.
pub const GLOBE_FRAME: Duration = Duration::from_millis(80);

const QUAKE_COLOR: Rgb = Rgb(0xff, 0x4b, 0x3b);
const STATION_COLOR: Rgb = Rgb(0x48, 0xdd, 0xff);

/// What is under the mouse pointer.
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Tab(usize),
    NewTab,
    /// A shell: its pane, and where its text starts.
    Pane(PaneId, Rect),
    /// A web page.
    Page,
    /// The assistant.
    Ask,
    /// The file manager, where no entry is.
    Files,
    /// An entry of the file manager, by its number.
    File(usize),
    FilesHidden,
    FilesView,
    /// A key of the keyboard on the screen: its row and its place there.
    Key(usize, usize),
    KeyboardLayout,
    KeyboardPreset,
    KeyboardPrivacy,
    Globe(GlobeMode),
    GlobeRefresh,
    /// A border between two parts of the screen, to drag.
    Border(Border),
    /// A line of the settings.
    Setting(usize),
    /// A line of the command palette.
    Command(usize),
    /// The hint at the left end of the bottom line: opens the commands.
    Commands,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Border {
    Left,
    Right,
    Bottom,
    /// Between the file manager and the keyboard.
    Files,
}

/// The first hit that contains the cell, looking at what was drawn last
/// first: that lies on top.
pub fn hit_at(hits: &[(Rect, Hit)], column: u16, row: u16) -> Option<&(Rect, Hit)> {
    hits.iter()
        .rev()
        .find(|(area, _)| area.contains((column, row).into()))
}

/// The share of `part` in `whole`, in percent.
fn percent_of(whole: u16, percent: u16) -> u16 {
    (u32::from(whole) * u32::from(percent) / 100) as u16
}

/// Divides the screen as the desktop edition does, by the shares of the
/// layout settings. A screen that is too small for that, and one whose
/// panels are switched off, is divided as the text interface divides it.
pub fn regions(area: Rect, shares: Shares, panels: Option<bool>) -> Option<Regions> {
    let plain = ui::regions(area, panels)?;
    if area.width < DESKTOP_FROM.0 || area.height < DESKTOP_FROM.1 || panels == Some(false) {
        return Some(plain);
    }
    let body = Rect::new(area.x, area.y + 1, area.width, area.height - 2);
    let bottom = percent_of(body.height, shares.bottom).clamp(10, body.height - 14);
    let left = percent_of(body.width, shares.left).clamp(26, 64);
    let right = percent_of(body.width, shares.right).clamp(30, 64);
    let upper = Rect::new(body.x, body.y, body.width, body.height - bottom);
    let deck = Rect::new(body.x, upper.bottom(), body.width, bottom);
    let files = percent_of(deck.width, shares.files).clamp(30, deck.width - 50);
    let centre = Rect::new(
        upper.x + left + 1,
        upper.y,
        upper.width - left - right - 2,
        upper.height,
    );
    Some(Regions {
        sidebar: Some(Rect::new(upper.x, upper.y, left, upper.height)),
        sidebar_edge: Some(Rect::new(upper.x + left, upper.y, 1, upper.height)),
        right_edge: Some(Rect::new(centre.right(), upper.y, 1, upper.height)),
        right: Some(Rect::new(centre.right() + 1, upper.y, right, upper.height)),
        deck: Some(Rect::new(deck.x, deck.y, files, deck.height)),
        keyboard: Some(Rect::new(
            deck.x + files + 1,
            deck.y,
            deck.width - files - 1,
            deck.height,
        )),
        tabs: Rect::new(centre.x, centre.y, centre.width, 1),
        panes: Rect::new(centre.x, centre.y + 1, centre.width, centre.height - 1),
        ..plain
    })
}

/// The shares after the border `border` was dragged to the cell at
/// (`column`, `row`), within the limits of the desktop edition's sliders.
pub fn dragged(area: Rect, shares: Shares, border: Border, column: u16, row: u16) -> Shares {
    let body = Rect::new(
        area.x,
        area.y + 1,
        area.width,
        area.height.saturating_sub(2),
    );
    if body.is_empty() {
        return shares;
    }
    let share = |part: u16, whole: u16| (u32::from(part) * 100 / u32::from(whole.max(1))) as u16;
    let mut shares = shares;
    match border {
        Border::Left => shares.left = share(column.saturating_sub(body.x), body.width),
        Border::Right => shares.right = share(body.right().saturating_sub(column), body.width),
        Border::Bottom => shares.bottom = share(body.bottom().saturating_sub(row), body.height),
        Border::Files => shares.files = share(column.saturating_sub(body.x), body.width),
    }
    shares.clamped()
}

/// A button: its label in brackets. Returns the column after it.
#[allow(clippy::too_many_arguments)]
pub fn button(
    buffer: &mut Buffer,
    x: u16,
    y: u16,
    right: u16,
    label: &str,
    on: bool,
    palette: &Palette,
    hits: &mut Vec<(Rect, Hit)>,
    hit: Hit,
) -> u16 {
    let text = format!(" {label} ");
    let width = text.width() as u16;
    if x + width > right {
        return x;
    }
    let role = if on { Role::Selected } else { Role::Label };
    buffer.set_string(x, y, &text, palette.style(role));
    hits.push((Rect::new(x, y, width, 1), hit));
    x + width + 1
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlobeMode {
    /// The earthquakes of the last day.
    #[default]
    Quakes,
    /// The space station, followed.
    Station,
}

/// Which feed to ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feed {
    Quakes,
    Station,
}

/// The globe: what it shows, how far it has turned and what the feeds said.
#[derive(Debug, Default)]
pub struct GlobeState {
    pub mode: GlobeMode,
    quakes: Vec<Quake>,
    station: Option<Station>,
    trail: Vec<(f32, f32)>,
    /// Why there is no live data, when there is none.
    problem: Option<String>,
    turn: f32,
    turned_at: Option<Instant>,
    appeared: Option<Instant>,
    asked: [Option<Instant>; 2],
    /// A feed answered at least once.
    answered: [bool; 2],
}

impl GlobeState {
    pub fn set_mode(&mut self, mode: GlobeMode) {
        if self.mode != mode {
            self.mode = mode;
            self.problem = None;
        }
    }

    /// Forgets when the feeds were asked, so that they are asked again now.
    pub fn refresh(&mut self) {
        self.asked = [None; 2];
        self.problem = None;
    }

    /// The feeds that are to be asked at `now`. They count as asked then.
    pub fn due(&mut self, now: Instant) -> Vec<Feed> {
        let mut due = Vec::new();
        let mut ask = |feed: Feed, every: Duration, asked: &mut Option<Instant>, failed: bool| {
            let every = if failed {
                RETRY_AFTER.min(every)
            } else {
                every
            };
            if asked.is_none_or(|at| now.duration_since(at) >= every) {
                *asked = Some(now);
                due.push(feed);
            }
        };
        let failed = self.problem.is_some();
        match self.mode {
            GlobeMode::Quakes => ask(Feed::Quakes, QUAKES_EVERY, &mut self.asked[0], failed),
            GlobeMode::Station => ask(Feed::Station, STATION_EVERY, &mut self.asked[1], failed),
        }
        due
    }

    pub fn set_quakes(&mut self, result: Result<Vec<Quake>, String>) {
        match result {
            Ok(quakes) => {
                self.quakes = quakes;
                self.answered[0] = true;
                if self.mode == GlobeMode::Quakes {
                    self.problem = None;
                }
            }
            Err(problem) if self.mode == GlobeMode::Quakes => self.problem = Some(problem),
            Err(_) => {}
        }
    }

    pub fn set_station(&mut self, result: Result<Station, String>) {
        match result {
            Ok(station) => {
                self.trail
                    .push((station.latitude as f32, station.longitude as f32));
                if self.trail.len() > TRAIL {
                    self.trail.remove(0);
                }
                self.station = Some(station);
                self.answered[1] = true;
                if self.mode == GlobeMode::Station {
                    self.problem = None;
                }
            }
            Err(problem) if self.mode == GlobeMode::Station => self.problem = Some(problem),
            Err(_) => {}
        }
    }

    /// Turns the globe to where it is at `now`: steadily, or towards the
    /// station while that is followed.
    pub fn advance(&mut self, now: Instant) {
        self.appeared.get_or_insert(now);
        let passed = self
            .turned_at
            .replace(now)
            .map_or(0.0, |at| now.duration_since(at).as_secs_f32())
            .min(1.0);
        let full = std::f32::consts::TAU;
        match (self.mode, &self.station) {
            (GlobeMode::Station, Some(station)) => {
                let target = facing_turn(station.longitude as f32);
                // The short way round.
                let away = (target - self.turn + full / 2.0).rem_euclid(full) - full / 2.0;
                self.turn += away * (passed * 2.0).min(1.0);
            }
            _ => self.turn += TURN_SPEED * passed,
        }
        self.turn = self.turn.rem_euclid(full);
    }

    /// The earthquake the headline is about at `now`.
    fn headline(&self, now: Instant) -> Option<&Quake> {
        let shown = self.quakes.len().min(HEADLINES);
        let since = self
            .appeared
            .map_or(Duration::ZERO, |at| now.duration_since(at));
        let number = (since.as_secs() / HEADLINE_FOR.as_secs()) as usize;
        self.quakes.get(number.checked_rem(shown)?)
    }

    /// The globe as it is drawn at `now`. `still` leaves out what moves.
    pub fn scene(&self, now: Instant, color: Rgb, still: bool) -> Globe {
        let since = self
            .appeared
            .map_or(Duration::ZERO, |at| now.duration_since(at));
        let drawn = if still {
            1.0
        } else {
            (since.as_secs_f32() / DRAWN_IN.as_secs_f32()).min(1.0)
        };
        let pulse = if still {
            1.0
        } else {
            1.0 + 0.18 * (since.as_secs_f32() * 3.0).sin()
        };
        let (mut marks, mut trail) = (Vec::new(), Vec::new());
        match self.mode {
            GlobeMode::Quakes => {
                marks.extend(self.quakes.iter().take(60).map(|quake| Mark {
                    latitude: quake.latitude as f32,
                    longitude: quake.longitude as f32,
                    size: 7.0 + (quake.magnitude as f32 - 4.5).max(0.0) * 7.0,
                    height: 0.0,
                    color: QUAKE_COLOR,
                }));
            }
            GlobeMode::Station => {
                if let Some(station) = &self.station {
                    trail.clone_from(&self.trail);
                    marks.push(Mark {
                        latitude: station.latitude as f32,
                        longitude: station.longitude as f32,
                        size: 16.0,
                        height: 0.08,
                        color: STATION_COLOR,
                    });
                }
            }
        }
        Globe {
            turn: self.turn,
            drawn,
            color,
            marks,
            trail,
            pulse,
        }
    }

    /// What the line under the globe says, and how.
    pub fn caption(&self, now: Instant, now_ms: i64) -> (String, Role) {
        if let Some(problem) = &self.problem {
            return (format!("NO LIVE DATA: {problem}"), Role::Warn);
        }
        match self.mode {
            GlobeMode::Quakes if !self.answered[0] => ("ASKING USGS".into(), Role::Label),
            GlobeMode::Quakes => match self.headline(now) {
                Some(quake) => (describe_quake(quake, now_ms), Role::Text),
                None => (
                    "No earthquake above 4.5 in the last day".into(),
                    Role::Label,
                ),
            },
            GlobeMode::Station => match &self.station {
                Some(station) => (describe_station(station), Role::Text),
                None => ("ASKING FOR THE STATION".into(), Role::Label),
            },
        }
    }

    /// Draws the heading, the globe, its caption and its buttons into the
    /// top of `area`. Returns the row below them.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        buffer: &mut Buffer,
        area: Rect,
        still: bool,
        palette: &Palette,
        glyphs: &Glyphs,
        pictures: &mut Vec<Picture>,
        hits: &mut Vec<(Rect, Hit)>,
    ) -> u16 {
        if area.width < 20 || area.height < 12 {
            return area.y;
        }
        let now = Instant::now();
        let (left, width) = (area.x + 1, area.width - 2);
        let dim = palette.style(Role::AccentDim);
        buffer.set_string(
            left,
            area.y,
            glyphs.horizontal.repeat(usize::from(width)),
            dim,
        );
        buffer.set_string(left + 1, area.y, " ORBITAL DISPLAY ", dim);
        let count = match self.mode {
            GlobeMode::Quakes if self.answered[0] => format!(" {} QUAKES 24H", self.quakes.len()),
            GlobeMode::Station if self.station.is_some() => " ISS LIVE".to_string(),
            _ => String::new(),
        };
        let x = left + width.saturating_sub(count.width() as u16);
        buffer.set_string(x, area.y, &count, palette.style(Role::Label));

        // Nearly half the panel, and never wider than it is high in pixels:
        // a cell is about twice as high as wide.
        let rows = (area.height * 2 / 5).clamp(8, (width / 2).max(8));
        let place = Rect::new(left, area.y + 1, width, rows);
        pictures.push(Picture {
            area: place,
            kind: Kind::Globe(self.scene(now, palette.color(Role::Accent), still)),
        });
        let mut row = place.bottom();
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as i64);
        let (caption, role) = self.caption(now, now_ms);
        for line in wrap(&caption, usize::from(width)).iter().take(2) {
            let line = fit(line, usize::from(width), glyphs.more);
            buffer.set_string(left, row, &line, palette.style(role));
            row += 1;
        }
        let quakes = self.mode == GlobeMode::Quakes;
        let mut x = left;
        let end = left + width;
        for (label, on, hit) in [
            ("QUAKES", quakes, Hit::Globe(GlobeMode::Quakes)),
            ("STATION", !quakes, Hit::Globe(GlobeMode::Station)),
            ("REFRESH", false, Hit::GlobeRefresh),
        ] {
            x = button(buffer, x, row, end, label, on, palette, hits, hit);
        }
        row + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::LAYOUTS;

    fn quake(magnitude: f64, place: &str) -> Quake {
        Quake {
            latitude: 10.0,
            longitude: 20.0,
            magnitude,
            place: place.to_string(),
            time: 0,
        }
    }

    #[test]
    fn a_large_screen_is_divided_by_the_shares_of_the_layout() {
        let area = Rect::new(0, 0, 200, 50);
        let regions = regions(area, LAYOUTS[0].shares, None).expect("room enough");
        // 22 in 100 at each side, 35 in 100 at the bottom, of the 48 rows
        // between the top line and the bottom line.
        assert_eq!(regions.sidebar, Some(Rect::new(0, 1, 44, 32)));
        assert_eq!(regions.right, Some(Rect::new(156, 1, 44, 32)));
        assert_eq!(regions.tabs, Rect::new(45, 1, 110, 1));
        assert_eq!(regions.panes, Rect::new(45, 2, 110, 31));
        assert_eq!(regions.deck, Some(Rect::new(0, 33, 86, 16)));
        assert_eq!(regions.keyboard, Some(Rect::new(87, 33, 113, 16)));
        assert_eq!(regions.footer, Rect::new(0, 49, 200, 1));
        // Another layout moves the borders.
        let cinema = super::regions(area, LAYOUTS[4].shares, None).expect("room enough");
        assert_eq!(cinema.sidebar.map(|sidebar| sidebar.width), Some(28));
        assert!(cinema.panes.width > regions.panes.width);
        assert!(cinema.panes.height > regions.panes.height);
    }

    #[test]
    fn a_small_screen_and_one_without_panels_keep_the_text_division() {
        let shares = LAYOUTS[0].shares;
        for (area, panels) in [
            (Rect::new(0, 0, 100, 30), None),
            (Rect::new(0, 0, 200, 30), None),
            (Rect::new(0, 0, 200, 50), Some(false)),
        ] {
            let regions = regions(area, shares, panels);
            assert_eq!(regions, ui::regions(area, panels));
            assert_eq!(regions.and_then(|regions| regions.keyboard), None);
        }
        assert_eq!(regions(Rect::new(0, 0, 10, 3), shares, None), None);
    }

    #[test]
    fn a_dragged_border_changes_its_share_within_the_limits() {
        let area = Rect::new(0, 0, 200, 50);
        let shares = LAYOUTS[0].shares;
        let moved = dragged(area, shares, Border::Left, 50, 10);
        assert_eq!(moved.left, 25);
        assert_eq!((moved.right, moved.bottom), (shares.right, shares.bottom));
        assert_eq!(dragged(area, shares, Border::Left, 199, 10).left, 32);
        assert_eq!(dragged(area, shares, Border::Right, 170, 10).right, 15);
        assert_eq!(dragged(area, shares, Border::Bottom, 5, 25).bottom, 50);
        assert_eq!(dragged(area, shares, Border::Files, 100, 40).files, 50);
        // The border ends up under the pointer.
        let regions = regions(area, moved, None).expect("room enough");
        assert_eq!(regions.sidebar_edge.map(|edge| edge.x), Some(50));
    }

    #[test]
    fn the_topmost_hit_wins() {
        let hits = vec![
            (Rect::new(0, 0, 10, 10), Hit::Files),
            (Rect::new(2, 2, 3, 1), Hit::File(4)),
        ];
        assert_eq!(hit_at(&hits, 3, 2).map(|hit| &hit.1), Some(&Hit::File(4)));
        assert_eq!(hit_at(&hits, 8, 2).map(|hit| &hit.1), Some(&Hit::Files));
        assert_eq!(hit_at(&hits, 20, 2), None);
    }

    #[test]
    fn feeds_are_asked_when_due_and_again_sooner_after_a_failure() {
        let start = Instant::now();
        let mut globe = GlobeState::default();
        assert_eq!(globe.due(start), [Feed::Quakes]);
        assert_eq!(globe.due(start + Duration::from_secs(30)), []);
        globe.set_quakes(Err("no network".into()));
        assert_eq!(globe.due(start + Duration::from_secs(61)), [Feed::Quakes]);
        globe.set_quakes(Ok(vec![quake(5.0, "Somewhere")]));
        assert_eq!(globe.due(start + Duration::from_secs(300)), []);
        assert_eq!(globe.due(start + Duration::from_secs(700)), [Feed::Quakes]);
        // The station is only asked for while it is followed.
        globe.set_mode(GlobeMode::Station);
        assert_eq!(globe.due(start + Duration::from_secs(701)), [Feed::Station]);
        assert_eq!(globe.due(start + Duration::from_secs(705)), []);
        assert_eq!(globe.due(start + Duration::from_secs(712)), [Feed::Station]);
        globe.refresh();
        assert_eq!(globe.due(start + Duration::from_secs(713)), [Feed::Station]);
    }

    #[test]
    fn the_caption_says_what_the_feeds_said_and_nothing_made_up() {
        let now = Instant::now();
        let mut globe = GlobeState::default();
        globe.advance(now);
        assert_eq!(globe.caption(now, 0), ("ASKING USGS".into(), Role::Label));
        assert!(globe.scene(now, Rgb(1, 2, 3), true).marks.is_empty());
        globe.set_quakes(Err("offline".into()));
        assert_eq!(
            globe.caption(now, 0),
            ("NO LIVE DATA: offline".into(), Role::Warn)
        );
        globe.set_quakes(Ok(vec![quake(6.5, "Off the coast"), quake(4.5, "Inland")]));
        assert_eq!(
            globe.caption(now, 120_000).0,
            "M6.5 Off the coast, 2 min ago"
        );
        // The headline moves on, and comes back round.
        let later = now + HEADLINE_FOR;
        assert!(globe.caption(later, 0).0.starts_with("M4.5 Inland"));
        assert!(globe.caption(later + HEADLINE_FOR, 0).0.starts_with("M6.5"));
        let scene = globe.scene(now, Rgb(1, 2, 3), true);
        assert_eq!(scene.marks.len(), 2);
        assert_eq!((scene.marks[0].size, scene.marks[1].size), (21.0, 7.0));
        assert_eq!(scene.marks[0].color, QUAKE_COLOR);

        globe.set_mode(GlobeMode::Station);
        assert_eq!(globe.caption(now, 0).0, "ASKING FOR THE STATION");
        globe.set_station(Ok(Station {
            latitude: 51.0,
            longitude: -30.0,
            altitude_km: 420,
            speed_kmh: 27600,
        }));
        assert!(globe.caption(now, 0).0.starts_with("ISS 51.0N 30.0W"));
        let scene = globe.scene(now, Rgb(1, 2, 3), true);
        assert_eq!((scene.marks.len(), scene.trail.len()), (1, 1));
        assert_eq!(scene.marks[0].color, STATION_COLOR);
    }

    #[test]
    fn the_globe_turns_steadily_and_towards_the_station() {
        let start = Instant::now();
        let mut globe = GlobeState::default();
        globe.advance(start);
        globe.advance(start + Duration::from_millis(500));
        assert!((globe.turn - 0.03).abs() < 1e-4, "{}", globe.turn);
        // The coastlines are drawn in over the first moments.
        let color = Rgb(0, 255, 65);
        let early = globe.scene(start + Duration::from_millis(750), color, false);
        assert!((early.drawn - 0.5).abs() < 0.01);
        assert_eq!(globe.scene(start + DRAWN_IN, color, false).drawn, 1.0);
        assert_eq!(early.color, color);
        assert_eq!(
            globe.scene(start, color, true).drawn,
            1.0,
            "still: all at once"
        );

        globe.set_mode(GlobeMode::Station);
        globe.set_station(Ok(Station {
            latitude: 0.0,
            longitude: 100.0,
            altitude_km: 420,
            speed_kmh: 27600,
        }));
        let mut now = start + Duration::from_millis(500);
        for _ in 0..40 {
            now += Duration::from_millis(100);
            globe.advance(now);
        }
        let target = facing_turn(100.0).rem_euclid(std::f32::consts::TAU);
        assert!(
            (globe.turn - target).abs() < 0.01,
            "{} {target}",
            globe.turn
        );
    }
}
