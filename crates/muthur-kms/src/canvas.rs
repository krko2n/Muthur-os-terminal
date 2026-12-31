//! Lines, circles and fills with soft edges, for the pictures the cells
//! cannot show. A canvas draws into the sharp picture and into the half-size
//! layer of light that the glow is made from, and never outside its clip.

use crate::raster::{Area, Rgb};

/// A drawing surface over the two layers of a [`Raster`](crate::raster::Raster).
pub struct Canvas<'a> {
    /// One `0x00RRGGBB` per pixel, `width` to a row.
    pub(crate) picture: &'a mut [u32],
    /// What is lit, at half the size.
    pub(crate) light: &'a mut [Rgb],
    pub(crate) width: usize,
    pub(crate) clip: Area,
    /// Whether what is drawn shines.
    pub(crate) lit: bool,
}

fn unpack(pixel: u32) -> Rgb {
    [(pixel >> 16) as u8, (pixel >> 8) as u8, pixel as u8]
}

fn pack([red, green, blue]: Rgb) -> u32 {
    u32::from(red) << 16 | u32::from(green) << 8 | u32::from(blue)
}

impl Canvas<'_> {
    pub fn clip(&self) -> Area {
        self.clip
    }

    /// Lays `color` over one pixel, as opaque as `amount` (0 to 1) says.
    pub fn blend(&mut self, x: i32, y: i32, color: Rgb, amount: f32) {
        if x < 0 || y < 0 || amount <= 0.0 {
            return;
        }
        let (x, y) = (x as usize, y as usize);
        if !self.clip.contains(x, y) {
            return;
        }
        let amount = (amount.min(1.0) * 256.0) as u32;
        let pixel = &mut self.picture[y * self.width + x];
        let under = unpack(*pixel);
        let mixed = [0, 1, 2].map(|part| {
            ((u32::from(under[part]) * (256 - amount) + u32::from(color[part]) * amount) >> 8) as u8
        });
        *pixel = pack(mixed);
        if self.lit {
            // A quarter of the light of one of the layer's pixels.
            let half_width = self.width.div_ceil(2);
            let light = &mut self.light[(y / 2) * half_width + x / 2];
            for (part, color) in light.iter_mut().zip(color) {
                let more = (u32::from(color) * amount) >> 10;
                *part = (u32::from(*part) + more).min(255) as u8;
            }
        }
    }

    /// A line from one point to the other, `thick` pixels wide, with round
    /// ends and soft edges.
    pub fn line(&mut self, from: (f32, f32), to: (f32, f32), thick: f32, color: Rgb, amount: f32) {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let length_squared = dx * dx + dy * dy;
        let half = thick / 2.0;
        // How much of the pixel around (x, y) the line covers: all of it
        // within the line, less over the last pixel towards its edge.
        let covered = |x: f32, y: f32| {
            let along = if length_squared > 0.0 {
                (((x - from.0) * dx + (y - from.1) * dy) / length_squared).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (near_x, near_y) = (from.0 + dx * along, from.1 + dy * along);
            let distance = ((x - near_x).powi(2) + (y - near_y).powi(2)).sqrt();
            (half + 0.5 - distance).clamp(0.0, 1.0)
        };
        let reach = half + 1.0;
        let clip = self.clip;
        let within = |low: f32, high: f32, start: usize, end: usize| {
            let low = (low.floor() as i64).max(start as i64);
            let high = (high.ceil() as i64).min(end as i64 - 1);
            low..=high
        };
        // Along the longer side, so that each step crosses few pixels.
        if dx.abs() >= dy.abs() {
            let (left, right) = (from.0.min(to.0) - reach, from.0.max(to.0) + reach);
            for x in within(left, right, clip.x, clip.right()) {
                let along = if dx == 0.0 {
                    0.0
                } else {
                    ((x as f32 - from.0) / dx).clamp(0.0, 1.0)
                };
                let middle = from.1 + dy * along;
                let slant = 1.0 + (dy / dx.abs().max(1e-6)).abs();
                let span = reach * slant;
                for y in within(middle - span, middle + span, clip.y, clip.bottom()) {
                    let share = covered(x as f32 + 0.5, y as f32 + 0.5);
                    self.blend(x as i32, y as i32, color, share * amount);
                }
            }
        } else {
            let (top, bottom) = (from.1.min(to.1) - reach, from.1.max(to.1) + reach);
            for y in within(top, bottom, clip.y, clip.bottom()) {
                let along = ((y as f32 - from.1) / dy).clamp(0.0, 1.0);
                let middle = from.0 + dx * along;
                let slant = 1.0 + (dx / dy.abs().max(1e-6)).abs();
                let span = reach * slant;
                for x in within(middle - span, middle + span, clip.x, clip.right()) {
                    let share = covered(x as f32 + 0.5, y as f32 + 0.5);
                    self.blend(x as i32, y as i32, color, share * amount);
                }
            }
        }
    }

    /// Lines from each point to the next.
    pub fn path(&mut self, points: &[(f32, f32)], thick: f32, color: Rgb, amount: f32) {
        for pair in points.windows(2) {
            self.line(pair[0], pair[1], thick, color, amount);
        }
    }

    /// A ring around `centre`, `thick` pixels wide; with `thick` as large as
    /// the radius it is a filled circle.
    pub fn ring(&mut self, centre: (f32, f32), radius: f32, thick: f32, color: Rgb, amount: f32) {
        let reach = radius + 1.0;
        let inner = radius - thick;
        for y in (centre.1 - reach).floor() as i32..=(centre.1 + reach).ceil() as i32 {
            for x in (centre.0 - reach).floor() as i32..=(centre.0 + reach).ceil() as i32 {
                let distance = ((x as f32 + 0.5 - centre.0).powi(2)
                    + (y as f32 + 0.5 - centre.1).powi(2))
                .sqrt();
                let outside = (radius + 0.5 - distance).clamp(0.0, 1.0);
                let inside = if inner <= 0.0 {
                    1.0
                } else {
                    (distance - inner + 0.5).clamp(0.0, 1.0)
                };
                self.blend(x, y, color, outside * inside * amount);
            }
        }
    }

    /// The rectangle from (`left`, `top`) up to, not including, (`right`,
    /// `bottom`), filled.
    pub fn fill(&mut self, left: f32, top: f32, right: f32, bottom: f32, color: Rgb, amount: f32) {
        let clip = self.clip;
        let first = |edge: f32, start: usize| (edge.floor() as i64).max(start as i64);
        let last = |edge: f32, end: usize| (edge.ceil() as i64).min(end as i64);
        for y in first(top, clip.y)..last(bottom, clip.bottom()) {
            // Edges between pixels cover part of them.
            let tall = ((y + 1) as f32).min(bottom) - (y as f32).max(top);
            for x in first(left, clip.x)..last(right, clip.right()) {
                let wide = ((x + 1) as f32).min(right) - (x as f32).max(left);
                self.blend(
                    x as i32,
                    y as i32,
                    color,
                    wide.max(0.0) * tall.max(0.0) * amount,
                );
            }
        }
    }

    /// The outline of a rectangle with rounded corners, `thick` pixels wide,
    /// drawn inside its edges.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        left: f32,
        top: f32,
        right: f32,
        bottom: f32,
        corner: f32,
        thick: f32,
        color: Rgb,
        amount: f32,
    ) {
        let corner = corner.min((right - left) / 2.0).min((bottom - top) / 2.0);
        let half = thick / 2.0;
        let (left, top, right, bottom) = (left + half, top + half, right - half, bottom - half);
        // Straight sides, then a quarter circle in each corner.
        let sides = [
            ((left + corner, top), (right - corner, top)),
            ((left + corner, bottom), (right - corner, bottom)),
            ((left, top + corner), (left, bottom - corner)),
            ((right, top + corner), (right, bottom - corner)),
        ];
        for (from, to) in sides {
            self.line(from, to, thick, color, amount);
        }
        if corner < 0.5 {
            return;
        }
        let centres = [
            (left + corner, top + corner, 2),
            (right - corner, top + corner, 3),
            (right - corner, bottom - corner, 0),
            (left + corner, bottom - corner, 1),
        ];
        let steps = (corner.ceil() as usize).max(3);
        for (x, y, quarter) in centres {
            let points: Vec<(f32, f32)> = (0..=steps)
                .map(|step| {
                    let angle =
                        (quarter as f32 + step as f32 / steps as f32) * std::f32::consts::FRAC_PI_2;
                    (x + corner * angle.cos(), y + corner * angle.sin())
                })
                .collect();
            self.path(&points, thick, color, amount);
        }
    }

    /// Fills from the line through `points`, which run from left to right,
    /// down to `floor`.
    pub fn fill_under(&mut self, points: &[(f32, f32)], floor: f32, color: Rgb, amount: f32) {
        for pair in points.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            if to.0 <= from.0 {
                continue;
            }
            for x in from.0.floor() as i32..to.0.ceil() as i32 {
                let at = ((x as f32 + 0.5 - from.0) / (to.0 - from.0)).clamp(0.0, 1.0);
                let top = from.1 + (to.1 - from.1) * at;
                let (low, high) = (top.min(floor), top.max(floor));
                self.fill(x as f32, low, x as f32 + 1.0, high, color, amount);
            }
        }
    }

    /// Lays ink over the canvas: `coverage` is `wide` to a row, with its top
    /// left corner at (`left`, `top`).
    pub fn ink(&mut self, left: i32, top: i32, wide: usize, coverage: &[u8], color: Rgb) {
        if wide == 0 {
            return;
        }
        for (at, amount) in coverage.iter().enumerate() {
            if *amount > 0 {
                let (x, y) = (left + (at % wide) as i32, top + (at / wide) as i32);
                self.blend(x, y, color, f32::from(*amount) / 255.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Rgb = [255, 255, 255];

    struct Sheet {
        picture: Vec<u32>,
        light: Vec<Rgb>,
        width: usize,
        height: usize,
    }

    impl Sheet {
        fn new(width: usize, height: usize) -> Sheet {
            Sheet {
                picture: vec![0; width * height],
                light: vec![[0; 3]; width.div_ceil(2) * height.div_ceil(2)],
                width,
                height,
            }
        }

        fn canvas(&mut self, clip: Area) -> Canvas<'_> {
            Canvas {
                picture: &mut self.picture,
                light: &mut self.light,
                width: self.width,
                clip,
                lit: true,
            }
        }

        fn whole(&mut self) -> Canvas<'_> {
            let clip = Area {
                x: 0,
                y: 0,
                width: self.width,
                height: self.height,
            };
            self.canvas(clip)
        }

        fn at(&self, x: usize, y: usize) -> u8 {
            self.picture[y * self.width + x] as u8
        }

        /// The sum of everything that was drawn, in whole pixels.
        fn ink(&self) -> f32 {
            self.picture
                .iter()
                .map(|pixel| f32::from(*pixel as u8) / 255.0)
                .sum()
        }
    }

    #[test]
    fn a_line_is_as_wide_as_asked_and_soft_at_the_edges() {
        let mut sheet = Sheet::new(40, 20);
        sheet
            .whole()
            .line((5.0, 10.0), (35.0, 10.0), 2.0, WHITE, 1.0);
        // Two full rows around y = 10, nothing two rows away.
        assert_eq!((sheet.at(20, 9), sheet.at(20, 10)), (255, 255));
        assert_eq!((sheet.at(20, 7), sheet.at(20, 12)), (0, 0));
        // 30 long and 2 wide, with a round end at each side.
        let ink = sheet.ink();
        assert!((60.0..68.0).contains(&ink), "{ink}");

        // A line between two rows of pixels is shared by both.
        let mut sheet = Sheet::new(40, 20);
        sheet
            .whole()
            .line((5.0, 10.5), (35.0, 10.5), 1.0, WHITE, 1.0);
        assert_eq!(sheet.at(20, 10), 255);
        let mut sheet = Sheet::new(40, 20);
        sheet
            .whole()
            .line((5.0, 10.0), (35.0, 10.0), 1.0, WHITE, 1.0);
        assert!(
            (120..=135).contains(&sheet.at(20, 9)),
            "{}",
            sheet.at(20, 9)
        );
        assert_eq!(sheet.at(20, 9), sheet.at(20, 10));
    }

    #[test]
    fn steep_and_flat_lines_carry_the_same_ink() {
        let ink = |to: (f32, f32)| {
            let mut sheet = Sheet::new(60, 60);
            sheet.whole().line((10.0, 10.0), to, 1.5, WHITE, 1.0);
            sheet.ink()
        };
        let (flat, steep, slanted) = (ink((50.0, 10.0)), ink((10.0, 50.0)), ink((50.0, 50.0)));
        assert!((flat - steep).abs() < 0.5, "{flat} {steep}");
        // The diagonal is longer by the root of two.
        let expected = flat * std::f32::consts::SQRT_2;
        assert!((slanted - expected).abs() < expected * 0.06, "{slanted}");
    }

    #[test]
    fn nothing_is_drawn_outside_the_clip() {
        let mut sheet = Sheet::new(40, 40);
        let clip = Area {
            x: 10,
            y: 10,
            width: 10,
            height: 10,
        };
        let mut canvas = sheet.canvas(clip);
        canvas.line((0.0, 0.0), (40.0, 40.0), 3.0, WHITE, 1.0);
        canvas.fill(-5.0, 12.0, 60.0, 14.0, WHITE, 1.0);
        canvas.ring((15.0, 15.0), 12.0, 2.0, WHITE, 1.0);
        for y in 0..40 {
            for x in 0..40 {
                if !clip.contains(x, y) {
                    assert_eq!(sheet.at(x, y), 0, "{x},{y}");
                }
            }
        }
        assert_eq!(sheet.at(15, 13), 255, "inside it is drawn");
    }

    #[test]
    fn a_fill_covers_part_of_the_pixels_at_its_edges() {
        let mut sheet = Sheet::new(10, 10);
        sheet.whole().fill(2.5, 2.0, 6.0, 4.5, WHITE, 1.0);
        assert_eq!(sheet.at(3, 2), 255);
        assert!((125..=130).contains(&sheet.at(2, 2)), "half a pixel wide");
        assert!((125..=130).contains(&sheet.at(4, 4)), "half a pixel high");
        assert_eq!((sheet.at(6, 2), sheet.at(3, 5)), (0, 0));
    }

    #[test]
    fn a_circle_is_round_and_a_ring_is_hollow() {
        let mut sheet = Sheet::new(40, 40);
        sheet.whole().ring((20.0, 20.0), 8.0, 8.0, WHITE, 1.0);
        let area = sheet.ink();
        let expected = std::f32::consts::PI * 64.0;
        assert!((area - expected).abs() < expected * 0.03, "{area}");

        let mut sheet = Sheet::new(40, 40);
        sheet.whole().ring((20.0, 20.0), 8.0, 2.0, WHITE, 1.0);
        assert_eq!(sheet.at(20, 20), 0, "the middle stays empty");
        assert!(sheet.at(27, 20) > 240, "the ring is there");
        assert_eq!(sheet.at(30, 20), 0);
    }

    #[test]
    fn a_frame_keeps_inside_its_edges_and_rounds_its_corners() {
        let mut sheet = Sheet::new(40, 30);
        sheet
            .whole()
            .frame(4.0, 4.0, 36.0, 26.0, 4.0, 1.0, WHITE, 1.0);
        assert_eq!(sheet.at(20, 4), 255, "the top side");
        assert_eq!(sheet.at(20, 3), 0, "nothing above it");
        assert_eq!(sheet.at(4, 15), 255, "the left side");
        assert_eq!(sheet.at(35, 15), 255, "the right side, inside the edge");
        assert_eq!(sheet.at(36, 15), 0);
        assert_eq!(sheet.at(4, 4), 0, "the corner is cut round");
        assert_eq!(sheet.at(20, 15), 0, "and it is hollow");
    }

    #[test]
    fn the_fill_under_a_line_reaches_from_the_line_to_the_floor() {
        let mut sheet = Sheet::new(20, 20);
        sheet
            .whole()
            .fill_under(&[(0.0, 10.0), (10.0, 10.0), (20.0, 0.0)], 20.0, WHITE, 1.0);
        assert_eq!(
            (sheet.at(5, 9), sheet.at(5, 10), sheet.at(5, 19)),
            (0, 255, 255)
        );
        // Further right the line is higher: it crosses this column at 1.5.
        assert_eq!(sheet.at(18, 4), 255);
        assert!((120..=135).contains(&sheet.at(18, 1)), "half a pixel");
        assert_eq!(sheet.at(18, 0), 0);
    }

    #[test]
    fn what_is_drawn_shines_unless_the_canvas_is_dark() {
        let mut sheet = Sheet::new(20, 20);
        sheet.whole().fill(4.0, 4.0, 8.0, 8.0, [200, 100, 0], 1.0);
        // Four pixels of the picture are one of the layer of light.
        assert_eq!(sheet.light[2 * 10 + 2], [200, 100, 0]);
        assert_eq!(sheet.light[5 * 10 + 5], [0, 0, 0]);

        let mut sheet = Sheet::new(20, 20);
        let mut canvas = sheet.whole();
        canvas.lit = false;
        canvas.fill(4.0, 4.0, 8.0, 8.0, [200, 100, 0], 1.0);
        assert_eq!(sheet.at(5, 5), 0, "blue is 0");
        assert_eq!(sheet.picture[5 * 20 + 5], 0x00c8_6400);
        assert!(sheet.light.iter().all(|light| *light == [0; 3]));
    }
}
