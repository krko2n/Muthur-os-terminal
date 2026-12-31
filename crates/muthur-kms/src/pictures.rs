//! Draws the pictures the interface describes: charts, the field of dots,
//! icons, frames, large letters and the globe. Each gets the rectangle of
//! pixels its cells cover and keeps to it.

use crate::canvas::Canvas;
use crate::fonts::Fonts;
use crate::globe;
use crate::raster::Rgb;
use muthur_tui::graphics::{Icon, Kind};

/// The rectangle of a picture in pixels: left, top, width, height.
pub type Place = (f32, f32, f32, f32);

fn rgb(color: muthur_tui::theme::Rgb) -> Rgb {
    [color.0, color.1, color.2]
}

/// Draws `kind` into `place`. `cell` is the size of one cell in pixels.
pub fn draw(canvas: &mut Canvas, fonts: &mut Fonts, kind: &Kind, place: Place, cell: (f32, f32)) {
    let (left, top, width, height) = place;
    let stroke = (cell.1 / 16.0).max(1.0);
    match kind {
        Kind::Chart { values, color } => {
            let color = rgb(*color);
            for line in 1..4 {
                let y = (top + height * line as f32 / 4.0).round() + 0.5;
                canvas.line((left, y), (left + width, y), 1.0, color, 0.15);
            }
            let points = series(values, place, |value| top + height - value * height);
            canvas.fill_under(&points, top + height, color, 0.07);
            canvas.path(&points, stroke * 1.5, color, 1.0);
        }
        Kind::Mirror {
            above,
            below,
            color,
        } => {
            let color = rgb(*color);
            let middle = (top + height / 2.0).round() + 0.5;
            canvas.line((left, middle), (left + width, middle), 1.0, color, 0.15);
            let reach = height / 2.0 * 0.9;
            let up = series(above, place, |value| middle - value * reach);
            let down = series(below, place, |value| middle + value * reach);
            canvas.path(&up, stroke, color, 1.0);
            canvas.path(&down, stroke, color, 0.55);
        }
        Kind::Dots {
            columns,
            rows,
            lit,
            color,
            unlit,
        } => {
            let (columns, rows) = (usize::from(*columns).max(1), usize::from(*rows).max(1));
            let (step_x, step_y) = (width / columns as f32, height / rows as f32);
            // Square dots with a gap of a quarter of their step, as the
            // desktop edition's memory field.
            let side = (step_x.min(step_y) * 0.62).max(1.0).round();
            for at in 0..columns * rows {
                let x = (left + (at % columns) as f32 * step_x + (step_x - side) / 2.0).round();
                let y = (top + (at / columns) as f32 * step_y + (step_y - side) / 2.0).round();
                let (color, amount) = if at < *lit {
                    (rgb(*color), 1.0)
                } else {
                    (rgb(*unlit), 0.55)
                };
                let was_lit = std::mem::replace(&mut canvas.lit, at < *lit);
                canvas.fill(x, y, x + side, y + side, color, amount);
                canvas.lit = was_lit;
            }
        }
        Kind::Globe(scene) => globe::draw(canvas, scene, place, cell.1),
        Kind::Icon { icon, color } => draw_icon(canvas, fonts, *icon, rgb(*color), place, stroke),
        Kind::Frame { color, fill } => {
            let color = rgb(*color);
            let corner = (cell.1 / 5.0).round();
            let (right, bottom) = (left + width - 1.0, top + height - 1.0);
            if *fill > 0.0 {
                canvas.fill(left + 1.0, top + 1.0, right, bottom, color, *fill);
            }
            canvas.frame(
                left + 1.0,
                top + 1.0,
                right,
                bottom,
                corner,
                stroke,
                color,
                0.7,
            );
        }
        Kind::Label { text, color } => {
            let color = rgb(*color);
            let (middle_x, middle_y) = (left + width / 2.0, top + height / 2.0);
            // An arrow is drawn, since not every typeface has one: a shaft
            // of half a row and a head at its end.
            let arrow = |towards: (f32, f32)| {
                let reach = cell.1 * 0.28;
                let tip = (middle_x + towards.0 * reach, middle_y + towards.1 * reach);
                let end = (middle_x - towards.0 * reach, middle_y - towards.1 * reach);
                let across = (-towards.1 * reach * 0.6, towards.0 * reach * 0.6);
                let back = (
                    middle_x + towards.0 * reach * 0.2,
                    middle_y + towards.1 * reach * 0.2,
                );
                vec![
                    vec![end, tip],
                    vec![
                        (back.0 + across.0, back.1 + across.1),
                        tip,
                        (back.0 - across.0, back.1 - across.1),
                    ],
                ]
            };
            let strokes = match text.as_str() {
                "\u{2191}" => arrow((0.0, -1.0)),
                "\u{2193}" => arrow((0.0, 1.0)),
                "\u{2190}" => arrow((-1.0, 0.0)),
                "\u{2192}" => arrow((1.0, 0.0)),
                _ => Vec::new(),
            };
            if strokes.is_empty() {
                // Half a cell stays free at each side, so that the words
                // of two keys never run into each other.
                let inside = (left + cell.0 / 2.0, top, width - cell.0, height);
                words(canvas, fonts, text, color, inside, fonts.letter());
            }
            for stroke_points in strokes {
                canvas.path(&stroke_points, stroke, color, 1.0);
            }
        }
        Kind::Words { text, color } => {
            let size = (height * 0.8).round().max(4.0) as u32;
            words(canvas, fonts, text, rgb(*color), place, size);
        }
        Kind::Bar {
            share,
            color,
            track,
        } => {
            let thick = (cell.1 / 4.0).round().max(2.0);
            let y = (top + (height - thick) / 2.0).round();
            let share = if share.is_finite() {
                share.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let was_lit = std::mem::replace(&mut canvas.lit, false);
            canvas.fill(left, y, left + width, y + thick, rgb(*track), 0.5);
            canvas.lit = was_lit;
            canvas.fill(
                left,
                y,
                left + (width * share).round(),
                y + thick,
                rgb(*color),
                1.0,
            );
        }
        Kind::Image {
            width: wide,
            pixels,
        } => {
            let tall = pixels.len().checked_div(*wide).unwrap_or(0);
            if *wide == 0 || tall == 0 {
                return;
            }
            // A picture does not shine: it would wash out.
            let was_lit = std::mem::replace(&mut canvas.lit, false);
            for y in 0..height as usize {
                let row = (y * tall / (height as usize).max(1)).min(tall - 1);
                for x in 0..width as usize {
                    let column = (x * wide / (width as usize).max(1)).min(wide - 1);
                    let color = rgb(pixels[row * wide + column]);
                    canvas.blend(left as i32 + x as i32, top as i32 + y as i32, color, 1.0);
                }
            }
            canvas.lit = was_lit;
        }
    }
}

/// The points of a line through `values`, oldest first, ending at the right
/// edge of the place. Fewer values than fit start further right.
fn series(values: &[f32], place: Place, height_of: impl Fn(f32) -> f32) -> Vec<(f32, f32)> {
    let (left, _, width, _) = place;
    if values.len() < 2 {
        return Vec::new();
    }
    let step = width / (values.len() - 1) as f32;
    values
        .iter()
        .enumerate()
        .map(|(at, value)| {
            let value = if value.is_finite() {
                value.clamp(0.0, 1.0)
            } else {
                0.0
            };
            (left + at as f32 * step, height_of(value))
        })
        .collect()
}

/// Large letters, centred in the place.
fn words(canvas: &mut Canvas, fonts: &mut Fonts, text: &str, color: Rgb, place: Place, size: u32) {
    let (left, top, width, height) = place;
    let length = |fonts: &mut Fonts, size: u32| -> f32 {
        text.chars()
            .filter_map(|letter| fonts.large(letter, size).map(|(_, advance)| *advance))
            .sum()
    };
    // A wide typeface gets smaller letters, so that all of them fit.
    let mut size = size;
    let mut long = length(fonts, size);
    if long > width && long > 0.0 {
        size = ((size as f32 * width / long).floor() as u32).max(4);
        long = length(fonts, size);
    }
    let mut x = left + (width - long) / 2.0;
    let line_top = (top + (height - size as f32) / 2.0).round() as i32;
    for letter in text.chars() {
        if let Some((glyph, advance)) = fonts.large(letter, size) {
            let at = x.round() as i32 + glyph.left;
            canvas.ink(
                at,
                line_top + glyph.top,
                glyph.width,
                &glyph.coverage,
                color,
            );
            x += advance;
        }
    }
}

/// The strokes of an icon in a square of 24 units, as the desktop edition
/// draws its file icons.
fn strokes(icon: Icon) -> Vec<Vec<(f32, f32)>> {
    let sheet = || {
        vec![
            (5.0, 3.0),
            (19.0, 3.0),
            (21.0, 5.0),
            (21.0, 19.0),
            (19.0, 21.0),
            (5.0, 21.0),
            (3.0, 19.0),
            (3.0, 5.0),
            (5.0, 3.0),
        ]
    };
    let line = |from: (f32, f32), to: (f32, f32)| vec![from, to];
    match icon {
        Icon::Folder => vec![vec![
            (3.0, 7.0),
            (3.0, 17.0),
            (5.0, 19.0),
            (19.0, 19.0),
            (21.0, 17.0),
            (21.0, 9.0),
            (19.0, 7.0),
            (13.0, 7.0),
            (11.0, 5.0),
            (5.0, 5.0),
            (3.0, 7.0),
        ]],
        Icon::Up => vec![
            line((12.0, 19.0), (12.0, 6.0)),
            vec![(6.0, 12.0), (12.0, 6.0), (18.0, 12.0)],
        ],
        Icon::File => vec![
            vec![
                (14.0, 2.0),
                (6.0, 2.0),
                (4.0, 4.0),
                (4.0, 20.0),
                (6.0, 22.0),
                (18.0, 22.0),
                (20.0, 20.0),
                (20.0, 8.0),
                (14.0, 2.0),
            ],
            vec![(14.0, 2.0), (14.0, 8.0), (20.0, 8.0)],
        ],
        Icon::Tagged(_) => vec![sheet()],
        Icon::Lines => vec![
            sheet(),
            line((7.0, 8.0), (17.0, 8.0)),
            line((7.0, 12.0), (14.0, 12.0)),
            line((7.0, 16.0), (11.0, 16.0)),
        ],
        Icon::Script => vec![
            sheet(),
            vec![(7.0, 8.0), (10.0, 12.0), (7.0, 16.0)],
            line((12.0, 16.0), (17.0, 16.0)),
        ],
        Icon::Markup => vec![
            vec![(7.0, 7.0), (3.0, 12.0), (7.0, 17.0)],
            vec![(17.0, 7.0), (21.0, 12.0), (17.0, 17.0)],
            line((14.0, 4.0), (10.0, 20.0)),
        ],
        Icon::Image => vec![sheet(), vec![(21.0, 15.0), (16.0, 10.0), (5.0, 21.0)]],
        Icon::Lock => {
            let mut shackle = vec![(7.0, 11.0), (7.0, 7.0)];
            shackle.extend((1..8).map(|step| {
                let angle = std::f32::consts::PI * (1.0 + step as f32 / 8.0);
                (12.0 + 5.0 * angle.cos(), 7.0 + 5.0 * angle.sin())
            }));
            shackle.extend([(17.0, 7.0), (17.0, 11.0)]);
            vec![
                vec![
                    (5.0, 11.0),
                    (19.0, 11.0),
                    (21.0, 13.0),
                    (21.0, 20.0),
                    (19.0, 22.0),
                    (5.0, 22.0),
                    (3.0, 20.0),
                    (3.0, 13.0),
                    (5.0, 11.0),
                ],
                shackle,
            ]
        }
        Icon::Signal => vec![
            line((12.0, 3.0), (12.0, 7.0)),
            line((12.0, 17.0), (12.0, 21.0)),
            line((3.0, 12.0), (7.0, 12.0)),
            line((17.0, 12.0), (21.0, 12.0)),
        ],
        Icon::Tactics => vec![
            sheet(),
            line((3.0, 9.0), (21.0, 9.0)),
            line((3.0, 15.0), (21.0, 15.0)),
            line((9.0, 3.0), (9.0, 21.0)),
            line((15.0, 3.0), (15.0, 21.0)),
        ],
        Icon::Cards => {
            let card = |x: f32, y: f32| {
                vec![
                    (x + 2.0, y),
                    (x + 10.0, y),
                    (x + 12.0, y + 2.0),
                    (x + 12.0, y + 14.0),
                    (x + 10.0, y + 16.0),
                    (x + 2.0, y + 16.0),
                    (x, y + 14.0),
                    (x, y + 2.0),
                    (x + 2.0, y),
                ]
            };
            vec![card(4.0, 2.0), card(8.0, 6.0)]
        }
    }
}

/// Circles of an icon: centre and radius in the same 24 units.
fn circles(icon: Icon) -> &'static [(f32, f32, f32)] {
    match icon {
        Icon::Image => &[(8.0, 8.0, 2.0)],
        Icon::Signal => &[(12.0, 12.0, 9.0), (12.0, 12.0, 3.0)],
        _ => &[],
    }
}

fn draw_icon(
    canvas: &mut Canvas,
    fonts: &mut Fonts,
    icon: Icon,
    color: Rgb,
    (left, top, width, height): Place,
    stroke: f32,
) {
    // A square in the middle of the place.
    let side = width.min(height);
    let unit = side / 24.0;
    let (x, y) = (left + (width - side) / 2.0, top + (height - side) / 2.0);
    let at = |(px, py): (f32, f32)| (x + px * unit, y + py * unit);
    let thick = (stroke * 1.2).max(1.2);
    for path in strokes(icon) {
        let points: Vec<(f32, f32)> = path.into_iter().map(at).collect();
        canvas.path(&points, thick, color, 1.0);
    }
    for (cx, cy, radius) in circles(icon) {
        canvas.ring(at((*cx, *cy)), radius * unit, thick, color, 1.0);
    }
    if let Icon::Tagged(tag) = icon {
        let size = (side * 0.3).round().max(5.0) as u32;
        let place = (x + 3.0 * unit, y + 3.0 * unit, 18.0 * unit, 18.0 * unit);
        words(canvas, fonts, tag, color, place, size);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::Area;
    use muthur_tui::graphics::{Globe, Typeface};
    use muthur_tui::theme::Rgb as Color;

    const GREEN: Color = Color(0, 255, 0);
    const RED: Color = Color(255, 0, 0);
    const CELL: (f32, f32) = (8.0, 18.0);
    /// Where the pictures of these tests are drawn: away from every edge of
    /// the sheet, so that what leaves its place shows.
    const PLACE: Place = (40.0, 36.0, 160.0, 72.0);

    /// A sheet of 280 by 160 pixels with `kind` drawn into `place`.
    struct Sheet {
        picture: Vec<u32>,
        light: Vec<Rgb>,
    }

    const WIDTH: usize = 280;
    const HEIGHT: usize = 160;

    impl Sheet {
        fn with(kind: &Kind, place: Place) -> Sheet {
            Sheet::in_typeface(kind, place, Typeface::default())
        }

        fn in_typeface(kind: &Kind, place: Place, typeface: Typeface) -> Sheet {
            let mut sheet = Sheet {
                picture: vec![0; WIDTH * HEIGHT],
                light: vec![[0; 3]; (WIDTH / 2) * (HEIGHT / 2)],
            };
            let mut fonts = Fonts::new(16.0, typeface, &[]).expect("built in");
            let mut canvas = Canvas {
                picture: &mut sheet.picture,
                light: &mut sheet.light,
                width: WIDTH,
                clip: Area {
                    x: 0,
                    y: 0,
                    width: WIDTH,
                    height: HEIGHT,
                },
                lit: true,
            };
            draw(&mut canvas, &mut fonts, kind, place, CELL);
            sheet
        }

        fn at(&self, x: usize, y: usize) -> Rgb {
            let pixel = self.picture[y * WIDTH + x];
            [(pixel >> 16) as u8, (pixel >> 8) as u8, pixel as u8]
        }

        /// The pixels that are brighter than `least` in any colour.
        fn drawn(&self, least: u8) -> Vec<(usize, usize)> {
            (0..HEIGHT)
                .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
                .filter(|(x, y)| self.at(*x, *y).iter().any(|part| *part > least))
                .collect()
        }

        /// The rectangle around everything brighter than `least`: left, top,
        /// right, bottom, the last two just outside.
        fn bounds(&self, least: u8) -> Option<(usize, usize, usize, usize)> {
            let drawn = self.drawn(least);
            let xs = drawn.iter().map(|(x, _)| *x);
            let ys = drawn.iter().map(|(_, y)| *y);
            Some((
                xs.clone().min()?,
                ys.clone().min()?,
                xs.max()? + 1,
                ys.max()? + 1,
            ))
        }

        /// How many pixels are exactly `color`.
        fn count(&self, color: Rgb) -> usize {
            (0..HEIGHT)
                .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
                .filter(|(x, y)| self.at(*x, *y) == color)
                .count()
        }
    }

    fn every_kind() -> Vec<(&'static str, Kind)> {
        let mut kinds = vec![
            (
                "chart",
                Kind::Chart {
                    values: vec![0.0, 1.0, 0.2, 1.0, 0.0, 1.0],
                    color: GREEN,
                },
            ),
            (
                "mirror",
                Kind::Mirror {
                    above: vec![1.0, 0.0, 1.0],
                    below: vec![0.0, 1.0, 1.0],
                    color: GREEN,
                },
            ),
            (
                "dots",
                Kind::Dots {
                    columns: 20,
                    rows: 4,
                    lit: 33,
                    color: GREEN,
                    unlit: RED,
                },
            ),
            (
                "globe",
                Kind::Globe(Globe {
                    turn: 0.4,
                    drawn: 1.0,
                    color: GREEN,
                    marks: Vec::new(),
                    trail: vec![(10.0, 10.0), (12.0, 14.0), (14.0, 18.0)],
                    pulse: 1.0,
                }),
            ),
            (
                "frame",
                Kind::Frame {
                    color: GREEN,
                    fill: 0.5,
                },
            ),
            (
                "label",
                Kind::Label {
                    text: "ESC".into(),
                    color: GREEN,
                },
            ),
            (
                "words",
                Kind::Words {
                    text: "12:34:56".into(),
                    color: GREEN,
                },
            ),
            (
                "bar",
                Kind::Bar {
                    share: 1.0,
                    color: GREEN,
                    track: RED,
                },
            ),
            (
                "image",
                Kind::Image {
                    width: 2,
                    pixels: vec![RED, GREEN, GREEN, RED],
                },
            ),
        ];
        for icon in ICONS {
            kinds.push(("icon", Kind::Icon { icon, color: GREEN }));
        }
        kinds
    }

    const ICONS: [Icon; 12] = [
        Icon::Folder,
        Icon::Up,
        Icon::File,
        Icon::Tagged("TS"),
        Icon::Lines,
        Icon::Script,
        Icon::Markup,
        Icon::Image,
        Icon::Lock,
        Icon::Signal,
        Icon::Tactics,
        Icon::Cards,
    ];

    #[test]
    fn every_picture_shows_something_and_keeps_to_its_place() {
        let (left, top, width, height) = PLACE;
        for (name, kind) in every_kind() {
            let sheet = Sheet::with(&kind, PLACE);
            let (x, y, right, bottom) = sheet
                .bounds(0)
                .unwrap_or_else(|| panic!("{name} {kind:?} draws nothing"));
            // The soft edge of a stroke may reach a pixel over the edge.
            assert!(
                x + 1 >= left as usize
                    && y + 1 >= top as usize
                    && right <= (left + width) as usize + 1
                    && bottom <= (top + height) as usize + 1,
                "{name} {kind:?} covers {x},{y} to {right},{bottom}"
            );
        }
    }

    #[test]
    fn a_chart_rises_and_falls_with_its_values_and_ends_at_the_right_edge() {
        let (left, top, width, height) = (40usize, 36usize, 160usize, 72usize);
        let chart = |values: Vec<f32>| {
            Sheet::with(
                &Kind::Chart {
                    values,
                    color: GREEN,
                },
                PLACE,
            )
        };
        // The height of the line in a column: the first pixel of full ink.
        let line = |sheet: &Sheet, x: usize| {
            (top..top + height)
                .find(|y| sheet.at(x, *y)[1] > 200)
                .map(|y| y - top)
        };
        let rising = chart(vec![0.0, 1.0]);
        let (start, middle, end) = (
            line(&rising, left + 2).expect("a line"),
            line(&rising, left + width / 2).expect("a line"),
            line(&rising, left + width - 2).expect("a line"),
        );
        assert!(start > height - 6, "it starts at the floor: {start}");
        assert!(middle.abs_diff(height / 2) < 4, "{middle}");
        assert!(end < 5, "it ends at the top, at the right edge: {end}");
        // Under the line there is a faint fill, over it there is none.
        let under = rising.at(left + width - 20, top + height - 10);
        let over = rising.at(left + 20, top + 10);
        assert!(under[1] > 0 && under[1] < 60, "{under:?}");
        assert_eq!(over, [0; 3]);

        let falling = chart(vec![1.0, 0.0]);
        assert!(line(&falling, left + 2).expect("a line") < 5);
        assert!(line(&falling, left + width - 2).expect("a line") > height - 6);

        // Values out of range stay inside, and what is no number is 0.
        let wild = chart(vec![9.0, f32::NAN, -4.0, f32::INFINITY]);
        let (_, y, _, bottom) = wild.bounds(0).expect("drawn");
        assert!(y + 1 >= top && bottom <= top + height + 1, "{y} {bottom}");
        assert!(
            line(&wild, left + 2).expect("a line") < 5,
            "9 is as high as 1"
        );
        // One value is no line: only the grid is there.
        let single = chart(vec![0.5]);
        assert!(single.bounds(100).is_none());
        assert!(single.bounds(0).is_some(), "the grid");
    }

    #[test]
    fn the_two_lines_of_a_mirror_leave_the_middle_in_opposite_directions() {
        let sheet = Sheet::with(
            &Kind::Mirror {
                above: vec![1.0, 1.0],
                below: vec![0.5, 0.5],
                color: GREEN,
            },
            PLACE,
        );
        let (top, height) = (36usize, 72usize);
        let rows: Vec<usize> = (top..top + height)
            .filter(|y| sheet.at(100, *y)[1] > 100)
            .collect();
        let (first, last) = (rows[0] - top, rows[rows.len() - 1] - top);
        // Up by nine tenths of half the height, down by half of that.
        assert!(first.abs_diff(4) <= 2, "{rows:?}");
        assert!(last.abs_diff(36 + 16) <= 2, "{rows:?}");
        // The lower line is fainter: about half the ink of the upper one.
        let ink = |from: usize, to: usize| -> u32 {
            (from..to).map(|y| u32::from(sheet.at(100, y)[1])).sum()
        };
        let (upper, lower) = (ink(top, top + 20), ink(top + 45, top + height));
        assert!(
            upper * 10 > lower * 15 && lower * 10 > upper * 4,
            "{upper} {lower}"
        );
    }

    #[test]
    fn the_field_of_dots_lights_as_many_as_asked() {
        let dots = |lit| {
            Sheet::with(
                &Kind::Dots {
                    columns: 20,
                    rows: 4,
                    lit,
                    color: GREEN,
                    unlit: RED,
                },
                PLACE,
            )
        };
        // Each dot is a square: 62 in 100 of a step of 8 pixels, rounded.
        let side = 5;
        for lit in [0, 1, 33, 80] {
            let sheet = dots(lit);
            assert_eq!(sheet.count([0, 255, 0]), lit * side * side, "{lit} lit");
            let unlit = sheet.drawn(0).len() - lit * side * side;
            assert_eq!(unlit, (80 - lit) * side * side, "{lit} lit");
        }
        // More than there are: all of them, and nothing breaks.
        assert_eq!(dots(500).count([0, 255, 0]), 80 * side * side);
        // They are lit row by row from the top left.
        let sheet = dots(21);
        assert_eq!(sheet.at(40 + 3, 36 + 9), [0, 255, 0], "first of row one");
        assert_eq!(
            sheet.at(40 + 3, 36 + 18 + 9),
            [0, 255, 0],
            "first of row two"
        );
        assert_ne!(sheet.at(40 + 8 + 3, 36 + 18 + 9), [0, 255, 0], "the next");
        // Only what is lit shines.
        let light = |sheet: &Sheet| sheet.light.iter().filter(|light| **light != [0; 3]).count();
        assert_eq!(light(&dots(0)), 0);
        assert!(light(&dots(21)) > 0);
    }

    #[test]
    fn a_bar_is_filled_to_its_share() {
        let bar = |share| {
            Sheet::with(
                &Kind::Bar {
                    share,
                    color: GREEN,
                    track: RED,
                },
                PLACE,
            )
        };
        // A quarter of a row thick: 5 pixels at this size (4.5 rounds up).
        let thick = 5;
        for (share, filled) in [
            (0.0, 0),
            (0.25, 40),
            (0.5, 80),
            (1.0, 160),
            (7.0, 160),
            (-1.0, 0),
            (f32::NAN, 0),
        ] {
            let sheet = bar(share);
            assert_eq!(sheet.count([0, 255, 0]), filled * thick, "{share}");
            // The rest of the width is the track.
            assert_eq!(
                sheet.drawn(0).len(),
                160 * thick,
                "{share}: the track is all of the width"
            );
        }
        // In the middle of the height.
        let (_, y, _, bottom) = bar(0.5).bounds(0).expect("drawn");
        assert_eq!((y + bottom) / 2, 36 + 36);
    }

    #[test]
    fn a_frame_is_an_outline_that_can_be_filled() {
        let frame = |fill| Sheet::with(&Kind::Frame { color: GREEN, fill }, PLACE);
        let hollow = frame(0.0);
        assert_eq!(hollow.bounds(60), Some((41, 37, 199, 107)));
        assert_eq!(hollow.at(120, 72), [0; 3], "nothing in the middle");
        assert!(hollow.at(120, 37)[1] > 100 && hollow.at(41, 72)[1] > 100);
        assert_eq!(hollow.at(41, 37), [0; 3], "the corners are round");
        let half = frame(0.5);
        assert!((120..=135).contains(&half.at(120, 72)[1]));
        assert_eq!(frame(1.0).at(120, 72), [0, 255, 0]);
    }

    /// The middle of what is drawn, twice over to stay in whole numbers.
    fn middle(sheet: &Sheet) -> (usize, usize) {
        let (x, y, right, bottom) = sheet.bounds(60).expect("something is drawn");
        (x + right, y + bottom)
    }

    #[test]
    fn a_label_stands_in_the_middle_of_its_place() {
        let label = |text: &str, place| {
            Sheet::with(
                &Kind::Label {
                    text: text.into(),
                    color: GREEN,
                },
                place,
            )
        };
        // Two rows high: the middle is between the rows.
        for place in [PLACE, (40.0, 36.0, 48.0, 36.0), (41.0, 54.0, 80.0, 36.0)] {
            let (left, top, width, height) = place;
            let wanted = ((left * 2.0 + width) as usize, (top * 2.0 + height) as usize);
            for text in ["H", "ESC", "ENTER"] {
                let (x, y) = middle(&label(text, place));
                assert!(x.abs_diff(wanted.0) <= 4, "{text} in {place:?}: {x}");
                assert!(y.abs_diff(wanted.1) <= 5, "{text} in {place:?}: {y}");
            }
            for arrow in ["\u{2190}", "\u{2191}", "\u{2192}", "\u{2193}"] {
                let (x, y) = middle(&label(arrow, place));
                assert!(x.abs_diff(wanted.0) <= 3, "{arrow} in {place:?}: {x}");
                assert!(y.abs_diff(wanted.1) <= 3, "{arrow} in {place:?}: {y}");
            }
        }
        // Letters of the ordinary size, however large the place.
        let (_, y, _, bottom) = label("H", PLACE).bounds(60).expect("drawn");
        assert!((8..=16).contains(&(bottom - y)), "{}", bottom - y);
        // A long word on a narrow key gets smaller letters and keeps clear
        // of the edges, in the widest typeface too.
        let key: Place = (80.0, 36.0, 40.0, 36.0);
        for typeface in Typeface::ALL {
            let sheet = Sheet::in_typeface(
                &Kind::Label {
                    text: "CTRL".into(),
                    color: GREEN,
                },
                key,
                typeface,
            );
            let (x, _, right, _) = sheet.bounds(60).expect("drawn");
            assert!(x >= 83 && right <= 117, "{typeface:?}: {x} to {right}");
            assert!(right - x >= 16, "{typeface:?}: still readable");
        }
    }

    #[test]
    fn the_four_arrows_point_four_ways() {
        let arrow = |text: &str| {
            Sheet::with(
                &Kind::Label {
                    text: text.into(),
                    color: GREEN,
                },
                PLACE,
            )
        };
        // The head is the widest part: more ink on the side it points to.
        let ink = |sheet: &Sheet, part: fn(usize, usize) -> bool| {
            sheet.drawn(60).iter().filter(|(x, y)| part(*x, *y)).count()
        };
        let (cx, cy) = (120, 72);
        assert!(cx == 120 && cy == 72);
        let left = arrow("\u{2190}");
        assert!(ink(&left, |x, _| x < 120) > ink(&left, |x, _| x >= 120) + 3);
        let right = arrow("\u{2192}");
        assert!(ink(&right, |x, _| x >= 120) > ink(&right, |x, _| x < 120) + 3);
        let up = arrow("\u{2191}");
        assert!(ink(&up, |_, y| y < 72) > ink(&up, |_, y| y >= 72) + 3);
        let down = arrow("\u{2193}");
        assert!(ink(&down, |_, y| y >= 72) > ink(&down, |_, y| y < 72) + 3);
        // Flat arrows are wider than high, the others higher than wide.
        let shape = |sheet: &Sheet| {
            let (x, y, right, bottom) = sheet.bounds(60).expect("drawn");
            (right - x, bottom - y)
        };
        assert!(shape(&left).0 > shape(&left).1 && shape(&up).1 > shape(&up).0);
    }

    #[test]
    fn large_words_fill_the_height_and_shrink_to_fit_the_width() {
        let words = |text: &str, place, typeface| {
            Sheet::in_typeface(
                &Kind::Words {
                    text: text.into(),
                    color: GREEN,
                },
                place,
                typeface,
            )
        };
        // Room enough: capitals and digits are about half the height.
        let roomy = words("12:34", PLACE, Typeface::default());
        let (x, y, right, bottom) = roomy.bounds(60).expect("drawn");
        assert!((30..=45).contains(&(bottom - y)), "{}", bottom - y);
        assert!((x + right).abs_diff(240) <= 6, "centred: {x} to {right}");
        assert!((y + bottom).abs_diff(144) <= 8, "centred: {y} to {bottom}");

        // A narrow place, in every typeface: all of the text, inside.
        let narrow: Place = (40.0, 36.0, 120.0, 72.0);
        for typeface in Typeface::ALL {
            let sheet = words("12:34:56", narrow, typeface);
            let (x, y, right, bottom) = sheet.bounds(60).expect("drawn");
            assert!(x >= 40 && right <= 160, "{typeface:?}: {x} to {right}");
            assert!(right - x > 90, "{typeface:?}: it uses the width");
            assert!(bottom - y < 40, "{typeface:?}: smaller letters");
            // The last digit is there: ink in the last eighth of the text.
            let last = sheet
                .drawn(60)
                .iter()
                .filter(|(px, _)| *px > right - (right - x) / 8)
                .count();
            assert!(last > 5, "{typeface:?}");
        }
        // No text: nothing, and nothing breaks.
        assert!(words("", PLACE, Typeface::default()).bounds(0).is_none());
    }

    #[test]
    fn an_image_is_stretched_over_its_place_and_does_not_shine() {
        let blue = Color(0, 0, 255);
        let image = |width, pixels| Sheet::with(&Kind::Image { width, pixels }, PLACE);
        let sheet = image(2, vec![RED, GREEN, blue, RED]);
        assert_eq!(sheet.at(41, 37), [255, 0, 0]);
        assert_eq!(sheet.at(198, 37), [0, 255, 0]);
        assert_eq!(sheet.at(41, 106), [0, 0, 255]);
        assert_eq!(sheet.at(198, 106), [255, 0, 0]);
        assert_eq!(sheet.at(119, 71), [255, 0, 0], "the first quarter");
        assert_eq!(sheet.at(120, 72), [255, 0, 0], "the last quarter");
        assert_eq!(sheet.bounds(0), Some((40, 36, 200, 108)));
        assert!(sheet.light.iter().all(|light| *light == [0; 3]));
        // A picture without rows, or with rows of no width: nothing.
        assert!(image(0, vec![RED]).bounds(0).is_none());
        assert!(image(3, vec![RED, GREEN]).bounds(0).is_none());
        assert!(image(2, Vec::new()).bounds(0).is_none());
    }

    #[test]
    fn each_icon_is_its_own_drawing_in_a_square_in_the_middle() {
        let wide: Place = (40.0, 36.0, 160.0, 72.0);
        let mut drawings = Vec::new();
        for icon in ICONS {
            let sheet = Sheet::with(&Kind::Icon { icon, color: GREEN }, wide);
            let (x, y, right, bottom) = sheet
                .bounds(60)
                .unwrap_or_else(|| panic!("{icon:?} draws nothing"));
            // A square of 72 pixels in the middle of the 160.
            assert!(x >= 84 - 1 && right <= 156 + 1, "{icon:?}: {x} to {right}");
            assert!(
                y >= 36 - 1 && bottom <= 108 + 1,
                "{icon:?}: {y} to {bottom}"
            );
            assert!(right - x > 30 && bottom - y > 30, "{icon:?} is tiny");
            drawings.push((icon, sheet.picture));
        }
        for (at, (icon, drawing)) in drawings.iter().enumerate() {
            for (other, other_drawing) in &drawings[at + 1..] {
                assert!(drawing != other_drawing, "{icon:?} looks like {other:?}");
            }
        }
        // The letters on a tagged sheet are part of it.
        let tag = |tag| {
            Sheet::with(
                &Kind::Icon {
                    icon: Icon::Tagged(tag),
                    color: GREEN,
                },
                wide,
            )
            .picture
        };
        assert!(tag("TS") != tag("MD"));
    }
}
