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
                words(canvas, fonts, text, color, place, fonts.letter());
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
    let long: f32 = text
        .chars()
        .filter_map(|letter| fonts.large(letter, size).map(|(_, advance)| *advance))
        .sum();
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
