//! Live data for the globe: earthquakes of the last day (USGS) and where the
//! space station is. This file only reads what the feeds answer; fetching is
//! `fetch::fetch_json`, drawing is the interface's.

use serde_json::Value;

pub const QUAKES_URL: &str =
    "https://earthquake.usgs.gov/earthquakes/feed/v1.0/summary/4.5_day.geojson";
pub const STATION_URL: &str = "https://api.wheretheiss.at/v1/satellites/25544";

#[derive(Clone, Debug, PartialEq)]
pub struct Quake {
    pub latitude: f64,
    pub longitude: f64,
    pub magnitude: f64,
    pub place: String,
    /// Milliseconds since 1970.
    pub time: i64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    pub latitude: f64,
    pub longitude: f64,
    pub altitude_km: i64,
    pub speed_kmh: i64,
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|number| number.is_finite())
}

/// The earthquakes of the feed, strongest first. Entries without a position
/// or a magnitude are left out.
pub fn parse_quakes(raw: &str) -> Result<Vec<Quake>, String> {
    let feed: Value = serde_json::from_str(raw).map_err(|error| error.to_string())?;
    let features = feed["features"].as_array().cloned().unwrap_or_default();
    let mut quakes: Vec<Quake> = features
        .iter()
        .filter_map(|feature| {
            let place = &feature["properties"]["place"];
            Some(Quake {
                longitude: number(&feature["geometry"]["coordinates"][0])?,
                latitude: number(&feature["geometry"]["coordinates"][1])?,
                magnitude: number(&feature["properties"]["mag"])?,
                place: place.as_str().unwrap_or("Unknown location").to_string(),
                time: feature["properties"]["time"].as_i64().unwrap_or(0),
            })
        })
        .collect();
    quakes.sort_by(|a, b| b.magnitude.total_cmp(&a.magnitude));
    Ok(quakes)
}

pub fn parse_station(raw: &str) -> Result<Station, String> {
    let data: Value = serde_json::from_str(raw).map_err(|error| error.to_string())?;
    let position = number(&data["latitude"]).zip(number(&data["longitude"]));
    let (latitude, longitude) = position.ok_or("No station position")?;
    let rounded = |value: &Value| number(value).unwrap_or(0.0).round() as i64;
    Ok(Station {
        latitude,
        longitude,
        altitude_km: rounded(&data["altitude"]),
        speed_kmh: rounded(&data["velocity"]),
    })
}

/// "just now", "25 min ago", "3 h ago". Both times in milliseconds.
pub fn time_ago(time: i64, now: i64) -> String {
    let minutes = (now - time).max(0) / 60_000;
    match minutes {
        0 => "just now".to_string(),
        1..60 => format!("{minutes} min ago"),
        _ => format!("{} h ago", minutes / 60),
    }
}

pub fn describe_quake(quake: &Quake, now: i64) -> String {
    format!(
        "M{:.1} {}, {}",
        quake.magnitude,
        quake.place,
        time_ago(quake.time, now)
    )
}

/// A whole number with a comma between the thousands.
fn grouped(number: i64) -> String {
    let digits = number.abs().to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    if number < 0 {
        text.insert(0, '-');
    }
    text
}

pub fn describe_station(station: &Station) -> String {
    let side = |value: f64, positive: char, negative: char| {
        let letter = if value >= 0.0 { positive } else { negative };
        format!("{:.1}{letter}", value.abs())
    };
    format!(
        "ISS {} {}, {} km up, {} km/h",
        side(station.latitude, 'N', 'S'),
        side(station.longitude, 'E', 'W'),
        station.altitude_km,
        grouped(station.speed_kmh)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"{"features":[
        {"properties":{"mag":4.6,"place":"10 km N of Somewhere","time":1000000},
         "geometry":{"coordinates":[12.5,-45.25,10]}},
        {"properties":{"mag":6.1,"place":"Offshore","time":4000000},
         "geometry":{"coordinates":[-170.0,51.5,33]}},
        {"properties":{"mag":null,"place":"No magnitude","time":1},
         "geometry":{"coordinates":[1,2,3]}},
        {"properties":{"mag":5.0,"time":1},"geometry":null},
        {"properties":{"mag":5.2,"time":5},"geometry":{"coordinates":[3,4,5]}}
    ]}"#;

    #[test]
    fn quakes_are_read_strongest_first_and_broken_ones_left_out() {
        let quakes = parse_quakes(FEED).expect("a feed");
        let magnitudes: Vec<f64> = quakes.iter().map(|quake| quake.magnitude).collect();
        assert_eq!(magnitudes, [6.1, 5.2, 4.6]);
        assert_eq!((quakes[0].latitude, quakes[0].longitude), (51.5, -170.0));
        assert_eq!(quakes[1].place, "Unknown location");
        assert_eq!(parse_quakes("{}").expect("no features"), []);
        assert!(parse_quakes("<html>").is_err());
    }

    #[test]
    fn the_station_needs_a_position() {
        let raw = r#"{"latitude":-12.34,"longitude":101.26,"altitude":418.6,"velocity":27580.4}"#;
        let station = parse_station(raw).expect("a position");
        assert_eq!((station.altitude_km, station.speed_kmh), (419, 27580));
        assert_eq!(
            describe_station(&station),
            "ISS 12.3S 101.3E, 419 km up, 27,580 km/h"
        );
        assert!(parse_station(r#"{"latitude":1}"#).is_err());
        assert!(parse_station("nothing").is_err());
    }

    #[test]
    fn a_quake_is_described_with_how_long_ago_it_was() {
        let quakes = parse_quakes(FEED).expect("a feed");
        let now = 4_000_000 + 25 * 60_000;
        assert_eq!(describe_quake(&quakes[0], now), "M6.1 Offshore, 25 min ago");
        assert_eq!(time_ago(1000, 2000), "just now");
        assert_eq!(time_ago(0, 3 * 3_600_000 + 5), "3 h ago");
        assert_eq!(time_ago(5000, 0), "just now", "a clock that is behind");
        assert_eq!(grouped(1234567), "1,234,567");
        assert_eq!(grouped(999), "999");
    }
}
