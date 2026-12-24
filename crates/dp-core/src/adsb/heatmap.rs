//! readsb replay snapshots (`heatmap/NN.bin.ttf`): every aircraft's position each few seconds for one half hour of
//! the UTC day, gzipped 16-byte little-endian records. Used only to find out which aircraft were near a place.
//!
//! A slice starts with a record whose first word is `MARK`; its next two words hold the UNIX time in ms and the
//! last the slice length. Position records are hex id (bit 24 set for non-ICAO), lat and lon in 1e-6 degrees, then
//! barometric altitude in 25 ft steps and ground speed as two i16. Latitudes of 2^30 and up mark call sign records.

use std::collections::HashSet;
use std::io::Read;

use anyhow::{Result, ensure};

const MARK: u32 = 0x0e7f_7c9d;
const ID_MASK: u32 = 0x01ff_ffff;
const INFO: i32 = 1 << 30;
const GROUND: i16 = -123;
const UNKNOWN_ALT: i16 = -124;
/// A half hour unpacks to about 40 MB; anything past this is not a replay file.
const MAX_UNPACKED: u64 = 400_000_000;
const ALT_STEP_M: f64 = 25.0 * 0.3048;
pub const SPAN_S: f64 = 1800.0;
pub const PER_DAY: u32 = 48;

/// A lat/lon box: south, west, north, east.
pub type Bbox = (f64, f64, f64, f64);

/// Add every airborne aircraft inside `bbox` and below `max_alt_m` during any of `spans` (UNIX s) to `out`.
pub fn aircraft_in(gz: &[u8], bbox: Bbox, spans: &[(f64, f64)], max_alt_m: f64, out: &mut HashSet<u32>) -> Result<()> {
    let mut buf = Vec::new();
    if gz.starts_with(&[0x1f, 0x8b]) {
        unpack(gz, MAX_UNPACKED, &mut buf)?;
    } else {
        buf.extend_from_slice(gz);
    }
    ensure!(buf.len().is_multiple_of(16), "a replay file ends in the middle of a position");
    let e6 = |v: f64| (v * 1e6) as i32;
    let (s, w, n, e) = (e6(bbox.0), e6(bbox.1), e6(bbox.2), e6(bbox.3));
    let mut wanted = false;
    let mut slices = 0;
    for r in buf.as_chunks::<16>().0 {
        let word = |i: usize| u32::from_le_bytes([r[i], r[i + 1], r[i + 2], r[i + 3]]);
        let (id, lat, lon) = (word(0), word(4) as i32, word(8) as i32);
        if id == MARK {
            let t = (f64::from(word(4)) * 4_294_967_296.0 + f64::from(word(8))) / 1000.0;
            wanted = spans.iter().any(|&(a, b)| t >= a && t <= b);
            slices += 1;
            continue;
        }
        if !wanted || lat >= INFO || lat < s || lat > n || lon < w || lon > e {
            continue;
        }
        let alt = i16::from_le_bytes([r[12], r[13]]);
        if alt != GROUND && (alt == UNKNOWN_ALT || f64::from(alt) * ALT_STEP_M <= max_alt_m) {
            out.insert(id & ID_MASK);
        }
    }
    ensure!(slices > 0, "not a readsb replay file");
    Ok(())
}

fn unpack(gz: &[u8], most: u64, out: &mut Vec<u8>) -> Result<()> {
    let n = flate2::read::MultiGzDecoder::new(gz).take(most + 1).read_to_end(out)?;
    ensure!(n as u64 <= most, "a replay file unpacks to more than {} MB", most / 1_000_000);
    Ok(())
}

/// Half hours (0..48) of the day starting at `day0` that `spans` touch.
pub fn half_hours(day0: f64, spans: &[(f64, f64)]) -> Vec<u32> {
    (0..PER_DAY)
        .filter(|&i| {
            let a = day0 + f64::from(i) * SPAN_S;
            spans.iter().any(|s| s.0 < a + SPAN_S && s.1 >= a)
        })
        .collect()
}

#[cfg(test)]
pub mod testing {
    use super::*;

    /// Id, lat, lon and altitude in feet, `None` on the ground.
    pub type Plane = (u32, f64, f64, Option<f64>);

    /// One replay file from slices of (UNIX s, aircraft).
    pub fn encode(slices: &[(f64, Vec<Plane>)]) -> Vec<u8> {
        let mut b = Vec::new();
        let mut rec = |w: [i32; 3], alt: i16| {
            w.iter().for_each(|x| b.extend_from_slice(&x.to_le_bytes()));
            b.extend_from_slice(&alt.to_le_bytes());
            b.extend_from_slice(&0i16.to_le_bytes());
        };
        for (t, planes) in slices {
            let ms = (t * 1000.0) as u64;
            rec([MARK as i32, (ms >> 32) as i32, ms as u32 as i32], 10_000);
            for &(id, lat, lon, alt) in planes {
                rec([id as i32, (lat * 1e6) as i32, (lon * 1e6) as i32], alt.map_or(GROUND, |a| (a / 25.0) as i16));
                rec([id as i32, INFO + 1200, 0], 0);
            }
        }
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_low_airborne_aircraft_in_the_box_and_span() {
        let t = 1_797_789_600.0;
        let inside = |id| (id, 40.5, -83.2, Some(2000.0));
        let raw = testing::encode(&[
            (t, vec![inside(1), (2, 40.5, -83.2, None), (3, 40.5, -83.2, Some(35_000.0)), (4, 41.5, -83.2, Some(2000.0))]),
            (t + 10.0, vec![inside(0x5 | 1 << 24)]),
            (t + 600.0, vec![inside(6)]),
        ]);
        let mut got = HashSet::new();
        aircraft_in(&raw, (40.0, -84.0, 41.0, -83.0), &[(t - 5.0, t + 20.0)], 9000.0, &mut got).unwrap();
        assert_eq!(got, HashSet::from([1, 0x5 | 1 << 24]));
        assert!(aircraft_in(&raw[..raw.len() - 5], (40.0, -84.0, 41.0, -83.0), &[], 9000.0, &mut got).is_err(), "cut short");
        assert!(aircraft_in(b"nonsense", (0.0, 0.0, 1.0, 1.0), &[], 1.0, &mut got).is_err());
    }

    #[test]
    fn a_file_that_unpacks_too_far_is_refused() {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gz, &[0; 5000]).unwrap();
        let gz = gz.finish().unwrap();
        assert!(unpack(&gz, 4999, &mut Vec::new()).is_err());
        assert!(unpack(&gz, 5000, &mut Vec::new()).is_ok());
    }

    #[test]
    fn half_hours_of_a_day() {
        assert_eq!(half_hours(0.0, &[(1700.0, 3700.0), (86_000.0, 90_000.0)]), [0, 1, 2, 47]);
        assert!(half_hours(86_400.0, &[(0.0, 10.0)]).is_empty());
    }
}
