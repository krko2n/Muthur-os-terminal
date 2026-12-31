//! The earth as lines on a sphere: the desktop edition's globe, drawn by the
//! processor. The coastlines are the same file the desktop edition draws
//! from, and the view is the same: seen from slightly above, the far side
//! faded away so that the globe reads as solid without a sphere being drawn.

use crate::canvas::Canvas;
use crate::raster::Rgb;
use muthur_tui::graphics::Globe;
use std::sync::OnceLock;

/// Coastlines and borders at 1:110 million (Natural Earth, through the
/// world-atlas project), as the desktop edition bundles them.
const WORLD: &str = include_str!("../../../public/data/countries-110m.json");

/// The globe's radius and the camera of the desktop edition's scene.
const RADIUS: f32 = 2.0;
const CAMERA: [f32; 3] = [0.0, 0.9, 5.3];
/// A field of view of 45 degrees: one over the tangent of half of it.
const FOCAL: f32 = 2.414_213_5;

type Point = [f32; 3];

/// Every line of the map, as latitude and longitude in degrees.
pub fn outlines() -> &'static [Vec<(f32, f32)>] {
    static OUTLINES: OnceLock<Vec<Vec<(f32, f32)>>> = OnceLock::new();
    OUTLINES.get_or_init(|| read_outlines(WORLD).unwrap_or_default())
}

/// Reads the lines of a TopoJSON map: each is a list of steps from the point
/// before, in whole numbers that the map's scale turns into degrees.
pub fn read_outlines(map: &str) -> Option<Vec<Vec<(f32, f32)>>> {
    let map: serde_json::Value = serde_json::from_str(map).ok()?;
    let number = |value: &serde_json::Value, at: usize| value.get(at)?.as_f64();
    let scale = &map["transform"]["scale"];
    let translate = &map["transform"]["translate"];
    let (scale_x, scale_y) = (number(scale, 0)?, number(scale, 1)?);
    let (start_x, start_y) = (number(translate, 0)?, number(translate, 1)?);
    let lines = map["arcs"].as_array()?.iter().filter_map(|line| {
        let (mut x, mut y) = (0.0, 0.0);
        let points: Vec<(f32, f32)> = line
            .as_array()?
            .iter()
            .filter_map(|step| {
                x += number(step, 0)?;
                y += number(step, 1)?;
                let longitude = x * scale_x + start_x;
                let latitude = y * scale_y + start_y;
                Some((latitude as f32, longitude as f32))
            })
            .collect();
        (points.len() > 1).then_some(points)
    });
    Some(lines.collect())
}

/// A point on a sphere around the middle; matches the orientation of the map.
pub fn on_sphere(latitude: f32, longitude: f32, radius: f32) -> Point {
    let phi = (90.0 - latitude).to_radians();
    let theta = (longitude + 180.0).to_radians();
    [
        -radius * phi.sin() * theta.cos(),
        radius * phi.cos(),
        radius * phi.sin() * theta.sin(),
    ]
}

pub use muthur_tui::graphics::facing_turn;

fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normal(a: Point) -> Point {
    let length = dot(a, a).sqrt().max(f32::MIN_POSITIVE);
    a.map(|part| part / length)
}

/// Where the globe's points land in a picture, and how far they face the
/// viewer.
pub struct View {
    turn: (f32, f32),
    /// Unit vectors of the camera: right, up and towards the globe.
    right: Point,
    up: Point,
    forward: Point,
    centre: (f32, f32),
    /// Pixels for one unit at the distance of the picture plane.
    scale: f32,
}

impl View {
    /// A view of the globe turned by `turn` that fills a picture of `width`
    /// by `height` pixels with its top left corner at (`left`, `top`).
    pub fn new(turn: f32, left: f32, top: f32, width: f32, height: f32) -> View {
        let forward = normal(CAMERA.map(|part| -part));
        // The camera stands upright: right is level, up is square to both.
        let right = normal([forward[2], 0.0, -forward[0]].map(|part| -part));
        let up = [
            right[1] * forward[2] - right[2] * forward[1],
            right[2] * forward[0] - right[0] * forward[2],
            right[0] * forward[1] - right[1] * forward[0],
        ];
        // The height of the picture is what the camera sees; a picture that
        // is narrower than high shows a smaller globe instead of a cut one.
        let scale = height.min(width) / 2.0;
        View {
            turn: turn.sin_cos(),
            right,
            up,
            forward,
            centre: (left + width / 2.0, top + height / 2.0),
            scale,
        }
    }

    /// The point after the globe's turn about its axis.
    fn turned(&self, [x, y, z]: Point) -> Point {
        let (sin, cos) = self.turn;
        [x * cos + z * sin, y, -x * sin + z * cos]
    }

    /// Where a point of the globe is in the picture, and how much it faces
    /// the viewer: below 0 it is on the far side.
    pub fn place(&self, point: Point) -> ((f32, f32), f32) {
        let world = self.turned(point);
        let from_camera = [
            world[0] - CAMERA[0],
            world[1] - CAMERA[1],
            world[2] - CAMERA[2],
        ];
        let depth = dot(from_camera, self.forward).max(0.01);
        let x = dot(from_camera, self.right) / depth * FOCAL;
        let y = dot(from_camera, self.up) / depth * FOCAL;
        let facing = dot(normal(world), normal(from_camera.map(|part| -part)));
        (
            (
                self.centre.0 + x * self.scale,
                self.centre.1 - y * self.scale,
            ),
            facing,
        )
    }
}

/// How visible something is that faces the viewer by `facing`: nothing on the
/// far side, fading in over the edge.
fn visible(facing: f32) -> f32 {
    let step = (facing / 0.15).clamp(0.0, 1.0);
    step * step * (3.0 - 2.0 * step)
}

/// Draws lines over the globe. `points` are on the sphere; each piece is as
/// visible as its two ends face the viewer.
fn lines(canvas: &mut Canvas, view: &View, points: &[Point], thick: f32, color: Rgb, amount: f32) {
    let mut before: Option<((f32, f32), f32)> = None;
    for point in points {
        let here = view.place(*point);
        if let Some(before) = before {
            let seen = visible((before.1 + here.1) / 2.0);
            if seen > 0.0 && (before.1 > 0.0 || here.1 > 0.0) {
                canvas.line(before.0, here.0, thick, color, seen * amount);
            }
        }
        before = Some(here);
    }
}

/// The lines of latitude and longitude, every 15 degrees.
fn grid() -> &'static [Vec<Point>] {
    static GRID: OnceLock<Vec<Vec<Point>>> = OnceLock::new();
    GRID.get_or_init(|| {
        let parallels = (-75..=75).step_by(15).map(|latitude| {
            (0..=72)
                .map(|step| on_sphere(latitude as f32, step as f32 * 5.0 - 180.0, RADIUS))
                .collect()
        });
        let meridians = (0..24).map(|step| {
            (0..=36)
                .map(|at| on_sphere(at as f32 * 5.0 - 90.0, step as f32 * 15.0 - 180.0, RADIUS))
                .collect()
        });
        parallels.chain(meridians).collect()
    })
}

fn land() -> &'static [Vec<Point>] {
    static LAND: OnceLock<Vec<Vec<Point>>> = OnceLock::new();
    LAND.get_or_init(|| {
        outlines()
            .iter()
            .map(|line| {
                line.iter()
                    .map(|(latitude, longitude)| on_sphere(*latitude, *longitude, RADIUS))
                    .collect()
            })
            .collect()
    })
}

/// Draws the globe into the rectangle of pixels given. `letter` is the
/// height of a letter in pixels: lines and marks are sized by it.
pub fn draw(
    canvas: &mut Canvas,
    globe: &Globe,
    (left, top, width, height): (f32, f32, f32, f32),
    letter: f32,
) {
    let view = View::new(globe.turn, left, top, width, height);
    let color = [globe.color.0, globe.color.1, globe.color.2];
    let thick = (letter / 16.0).max(1.0);
    for line in grid() {
        lines(canvas, &view, line, thick, color, 0.1);
    }
    // The coastlines are drawn in, line by line, when the globe appears.
    let land = land();
    let shown = (land.len() as f32 * globe.drawn.clamp(0.0, 1.0)).ceil() as usize;
    for line in land.iter().take(shown) {
        lines(canvas, &view, line, thick, color, 0.75);
    }
    let trail: Vec<Point> = globe
        .trail
        .iter()
        .map(|(latitude, longitude)| on_sphere(*latitude, *longitude, RADIUS * 1.08))
        .collect();
    if let Some(last) = globe.marks.last().filter(|_| !trail.is_empty()) {
        let color = [last.color.0, last.color.1, last.color.2];
        lines(canvas, &view, &trail, thick * 1.5, color, 0.9);
    }
    for mark in &globe.marks {
        let point = on_sphere(mark.latitude, mark.longitude, RADIUS * (1.0 + mark.height));
        let (at, facing) = view.place(point);
        if facing < 0.02 {
            continue;
        }
        let color = [mark.color.0, mark.color.1, mark.color.2];
        // A dot with a ring around it, as large as the mark says.
        let radius = mark.size * globe.pulse * letter / 32.0;
        canvas.ring(at, radius * 0.33, radius, color, 1.0);
        canvas.ring(at, radius * 0.92, (radius * 0.18).max(1.0), color, 0.8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_is_read_into_lines_of_real_places() {
        let lines = outlines();
        assert_eq!(lines.len(), 595, "every line of the bundled map");
        let points: usize = lines.iter().map(Vec::len).sum();
        assert_eq!(points, 8246);
        for (latitude, longitude) in lines.iter().flatten() {
            assert!((-90.0..=90.0).contains(latitude), "{latitude}");
            assert!((-180.0..=180.0).contains(longitude), "{longitude}");
        }
        // The map reaches from Antarctica to the north of Greenland.
        let north = lines
            .iter()
            .flatten()
            .map(|point| point.0)
            .fold(-90.0, f32::max);
        let south = lines
            .iter()
            .flatten()
            .map(|point| point.0)
            .fold(90.0, f32::min);
        assert!((83.0..84.0).contains(&north) && (-86.0..-85.0).contains(&south));

        // Steps add up, and the scale turns them into degrees.
        let small = r#"{"transform":{"scale":[0.5,0.25],"translate":[-10,20]},
            "arcs":[[[0,0],[4,8],[-2,-4]],[[1,1]]]}"#;
        assert_eq!(
            read_outlines(small),
            Some(vec![vec![(20.0, -10.0), (22.0, -8.0), (21.0, -9.0)]]),
            "a single point is no line"
        );
        assert_eq!(read_outlines("{}"), None);
        assert_eq!(read_outlines("no map"), None);
    }

    #[test]
    fn places_are_where_the_desktop_edition_puts_them() {
        let near = |a: Point, b: Point| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
        assert!(near(on_sphere(90.0, 0.0, 2.0), [0.0, 2.0, 0.0]), "the pole");
        assert!(near(on_sphere(0.0, 0.0, 1.0), [1.0, 0.0, 0.0]));
        assert!(near(on_sphere(0.0, 90.0, 1.0), [0.0, 0.0, -1.0]));
        assert!(near(on_sphere(0.0, -90.0, 1.0), [0.0, 0.0, 1.0]));
        // Turned to face a longitude, that longitude is in front.
        for longitude in [-120.0, 0.0, 10.0, 77.0, 180.0] {
            let view = View::new(facing_turn(longitude), 0.0, 0.0, 200.0, 200.0);
            let front = view.turned(on_sphere(0.0, longitude, 1.0));
            assert!(near(front, [0.0, 0.0, 1.0]), "{longitude}: {front:?}");
        }
    }

    #[test]
    fn the_view_is_from_slightly_above_and_fills_the_picture() {
        let view = View::new(facing_turn(0.0), 100.0, 50.0, 300.0, 200.0);
        // The middle of the globe is the middle of the picture.
        let (middle, _) = view.place([0.0, 0.0, 0.0]);
        assert!((middle.0 - 250.0).abs() < 0.01 && (middle.1 - 150.0).abs() < 0.01);
        // The front of the equator is below the middle: the camera looks
        // down on it. The far north is in view, the far south is not.
        let ((x, y), facing) = view.place(on_sphere(0.0, 0.0, RADIUS));
        assert!((x - 250.0).abs() < 0.01 && y > 150.0 && facing > 0.9, "{y}");
        assert!(view.place(on_sphere(70.0, 0.0, RADIUS)).1 > 0.0);
        assert!(view.place(on_sphere(-70.0, 0.0, RADIUS)).1 < 0.0);
        // East is to the right.
        assert!(view.place(on_sphere(0.0, 40.0, RADIUS)).0 .0 > 250.0);
        // The edge of the globe is close to the edge of the picture.
        let highest = (0..=180)
            .map(|step| view.place(on_sphere(step as f32, 0.0, RADIUS)).0 .1)
            .fold(f32::MAX, f32::min);
        assert!((50.0..60.0).contains(&highest), "{highest}");
        // The far side is hidden, the edge fades.
        assert_eq!(visible(-0.2), 0.0);
        assert_eq!(visible(0.3), 1.0);
        assert!((0.4..0.6).contains(&visible(0.075)));
    }
}
