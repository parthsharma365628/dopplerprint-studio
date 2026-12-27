//! The short human-readable report printed by `dopplerprint locate`.

use std::fmt::Write;

use super::claim::Fit;
use super::engine::Engine;
use super::posterior::Posterior;
use super::report::{Alternative, Code, Matched, Report, Status};
use super::when::fmt_duration;

/// What a search would take.
pub fn estimate(e: &super::Estimate) -> String {
    let hours = |s: f64| if s < 5400.0 { format!("{:.0} min", (s / 60.0).ceil()) } else { format!("{:.1} h", s / 3600.0) };
    let checks = if e.checkable {
        format!("{} with the chance check", hours(e.search_s.1))
    } else {
        "no other times are left for the chance check, so it can only list possible matches".into()
    };
    format!(
        "Searches:    {} over {} day{}{}\nDownload:    about {:.1} GB, up to {:.1} GB of disk space ({:.1} GB in use, limit {:.0} GB)\nTime:        very roughly {} on this processor; {checks}\nRuns on:     {}",
        e.windows,
        e.days,
        plural(e.days, "s"),
        e.future_from_utc.as_ref().map_or_else(String::new, |t| format!("; from {t} on nothing has happened yet")),
        e.download_gb,
        e.disk_gb,
        e.used_gb,
        e.limit_gb,
        hours(e.search_s.0),
        e.device
    )
}

pub fn render(r: &Report) -> String {
    let mut s = String::new();
    let name = std::path::Path::new(&r.audio).file_name().map_or(r.audio.clone(), |n| n.to_string_lossy().into_owned());
    let _ = write!(s, "dopplerprint · {name}");
    if r.duration_s > 0.0 {
        let _ = write!(s, " ({}, {} aircraft pass{})", fmt_duration(r.duration_s), r.events_found, plural(r.events_found, "es"));
    }
    s.push('\n');
    match (r.status, &r.location) {
        (Status::Found, Some(l)) => match &r.posterior {
            Some(p) => {
                let a = &p.answer;
                let _ = writeln!(s, "\nFound:       {:.5}, {:.5} (centre of the best solution)\n             {}", a.lat, a.lon, a.osm_url);
                let _ = writeln!(s, "             best-scoring cell {:.5}, {:.5} is {:.0} m away", l.lat, l.lon, a.from_peak_m);
            }
            None => {
                let _ = writeln!(s, "\nFound:       {:.5}, {:.5}\n             {}", l.lat, l.lon, l.osm_url);
            }
        },
        (Status::Inconclusive, _) => {
            let _ = writeln!(s, "\nInconclusive: {}", r.message.as_deref().unwrap_or("no location stands out"));
            if let Some(p) = r.narrowed() {
                let _ = writeln!(s, "Best guess:  {:.5}, {:.5}, not confirmed", p.answer.lat, p.answer.lon);
                posterior_lines(&mut s, p);
                let _ = writeln!(s, "Try:         {}", r.narrower().join(", or "));
            } else if let Some(x) = &r.rejected {
                let _ = writeln!(s, "Not trusted: {:.5}, {:.5} scored best but failed the check above", x.lat, x.lon);
            }
            if r.reasons.iter().any(|x| matches!(x.code, Code::ChanceMatch | Code::Unchecked)) {
                let _ = writeln!(s, "Try:         a narrower --start or --near, if you know them better");
            }
        }
        _ => {
            let _ = writeln!(s, "\n{}", r.message.as_deref().unwrap_or("Need more input."));
            return s;
        }
    }
    if r.noisy {
        s.push_str("Noise:       the plane is hard to make out here; wind, traffic, voices and other noise can change the answer\n");
    }
    if let Some(c) = &r.claim {
        let word = match c.fit {
            Fit::Consistent => "consistent",
            Fit::DoesNotFit => "doesn't fit",
            Fit::CantTell => "can't tell",
        };
        let _ = writeln!(s, "Claim:       {word} with {}. {}", c.claimed.place.label, c.message);
    }
    if r.location.as_ref().is_some_and(|l| l.hypothesis_cap_hit) {
        s.push_str("Warning:     so many flights fit here that only the most likely pairings were scored; the true\n             pairing may have been skipped.\n");
    }
    if let (Some(p), Status::Found) = (&r.posterior, r.status) {
        posterior_lines(&mut s, p);
    } else if let (Some(c), Some(l)) = (&r.confidence, &r.location) {
        let why = match (c.margin, r.alternatives.first()) {
            (Some(m), Some(a)) => format!("the next spot ({}) scores {m:.1} lower", describe(a)),
            _ => "no other spot comes close".into(),
        };
        let shown = if r.status == Status::Found { "Confidence:" } else { "Best guess: " };
        let _ = writeln!(s, "{shown}  {}, {why} (score {:.1})", c.level, l.score);
        for a in r.alternatives.iter().skip(1) {
            let _ = writeln!(s, "             also {}, {:.1} lower", describe(a), a.score_gap);
        }
    }
    if !r.possible.is_empty() {
        s.push_str(if r.status == Status::Found { "Also close (possible, not confirmed):\n" } else { "Possible matches (none confirmed):\n" });
        for p in r.possible.iter().skip(usize::from(r.status == Status::Found)) {
            let who: Vec<String> = p.aircraft.iter().map(|a| a.registration.clone().unwrap_or_else(|| a.icao24.clone())).collect();
            let _ = writeln!(s, "  {}. {:.5}, {:.5}  {}  recording started {}  score {:.1}", p.rank, p.lat, p.lon, who.join(" + "), p.clock.start_utc, p.score);
        }
    }
    if !r.aircraft.is_empty() {
        s.push_str("Aircraft:\n");
        for m in &r.aircraft {
            let _ = writeln!(s, "  {}", aircraft_line(m, r.engine));
        }
    }
    if let Some(c) = &r.clock {
        let rel = match c.offset_from_given_s {
            o if o.abs() < 0.5 => "matches the time you gave".to_string(),
            o => format!("{} {} the time you gave", fmt_duration(o), if o > 0.0 { "after" } else { "before" }),
        };
        let _ = writeln!(s, "Clock:       recording started {} ({rel})", c.start_utc);
        // Of a match that isn't trusted the start isn't either.
        if let Some(k) = r.clock_check.as_ref().filter(|_| r.status == Status::Found) {
            // With a better start outside what was given, the answer's own start is no estimate of the clock error.
            if k.better_s.is_none() {
                let _ = writeln!(s, "             {}", k.estimate());
            }
            let _ = writeln!(s, "             {}", k.sentence());
        }
    }
    if let Some(a) = &r.area {
        let _ = writeln!(s, "Searched:    {} km around {}", (a.radius_km * 10.0).round() / 10.0, a.label);
    }
    if let Some(d) = &r.days {
        let _ = writeln!(s, "Days:        {} searches from {} to {}, {} of them without a flight nearby", d.windows, d.from_utc, d.to_utc, d.empty);
        if !d.skipped.is_empty() {
            let _ = writeln!(s, "             no flight data for {}, so the recording may be from then", d.skipped.join(", "));
        }
    }
    if let Some(t) = r.days.as_ref().and_then(|d| d.future_from_utc.as_ref()) {
        let _ = writeln!(s, "             not searched from {t} on, which is still to come");
    }
    if r.engine == Engine::Geodoppler {
        s.push_str("Engine:      geodoppler method\n");
    }
    if !r.flight_logs.is_empty() {
        let _ = writeln!(s, "Your logs:   {}", r.flight_logs.join(", "));
    }
    if let Some(f) = &r.flights {
        let what = match f.source {
            _ if f.mixed => "whole days, and only the flights nearby on others",
            super::flights::Source::Area => "only the flights nearby",
            _ => "whole day",
        };
        let got = if f.downloaded > 0 { format!(", {:.2} GB downloaded", super::cache::gb(f.downloaded)) } else { String::new() };
        let _ = writeln!(s, "Flight data: {}, {what}{got}", f.provider);
        if f.no_track > 0 {
            let _ = writeln!(s, "             {} aircraft that may have been near have no track in it, so they can't be found", f.no_track);
        }
    }
    if !r.terrain.is_empty() {
        let _ = writeln!(s, "Terrain:     {}", r.terrain);
    }
    if !r.air.is_empty() {
        let _ = writeln!(s, "Air:         {}", r.air);
    }
    if !r.files.is_empty() {
        let dir = std::path::Path::new(&r.files[0]).parent().map(|p| p.display().to_string()).unwrap_or_default();
        let names: Vec<String> = r.files.iter().filter_map(|f| std::path::Path::new(f).file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
        let _ = writeln!(s, "Wrote:       {dir}/  {}", names.join("  "));
    }
    s
}

fn posterior_lines(s: &mut String, p: &Posterior) {
    let how = match (p.calibrated, p.source.as_str()) {
        (false, _) => "uncalibrated for this many passes".to_string(),
        (true, "real") => format!("calibrated on {} real recordings", p.cases),
        (true, "sim") => format!("calibrated on {} simulated recordings, no real ones", p.cases),
        (true, _) => format!("calibrated on {} real and simulated recordings", p.cases),
    };
    let islands = p.modes.iter().filter(|m| m.region_km2 > 0.0).count();
    let _ = writeln!(
        s,
        "90% region:  {:.2} km² ({how}){}; best spot's solution holds {:.0}%",
        p.area_km2,
        if islands > 1 { format!(" in {islands} islands") } else { String::new() },
        100.0 * p.modes[0].probability
    );
    for m in p.modes.iter().skip(1) {
        let what = if m.mirror { "mirror solution" } else if m.same_aircraft { "same aircraft" } else { "other aircraft" };
        let _ = writeln!(s, "             {what} {:.1} km {} holds {:.0}%", m.distance_km, m.direction, 100.0 * m.probability);
    }
    if !p.side_resolved && p.modes.iter().any(|m| m.mirror) {
        s.push_str("             one aircraft heard: a straight pass cannot tell the two sides of its track apart, and only a turn\n");
        s.push_str("             (which a ~2% sound-speed error can fake) breaks the tie; do not rule out the mirror\n");
    }
}

fn describe(a: &Alternative) -> String {
    let what = if a.same_aircraft { "mirror solution" } else { "other aircraft" };
    format!("{what} {:.1} km {}", a.distance_km, a.direction)
}

fn aircraft_line(m: &Matched, engine: Engine) -> String {
    let t = m.t_audio_s.max(0.0) as i64;
    if m.icao24.is_empty() {
        return format!("pass {} at {}:{:02} in the audio   no flight searched fits it", m.event, t / 60, t % 60);
    }
    let mut who = vec![m.registration.clone().unwrap_or_else(|| m.icao24.clone())];
    who.extend(m.type_code.clone());
    who.push(if m.jet { "jet (flagged)".into() } else { m.engine.clone() });
    format!(
        "pass {} at {}:{:02} in the audio   {}   closest {}   tone {:.0} Hz   match {}",
        m.event,
        t / 60,
        t % 60,
        who.join(" "),
        m.cpa_utc,
        m.f0_hz,
        match engine {
            Engine::Standard => format!("z {:.1}", m.z),
            Engine::Geodoppler => format!("{:.2}", m.z),
        }
    )
}

fn plural(n: usize, suffix: &str) -> &str {
    if n == 1 { "" } else { suffix }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::posterior::ModeReport;

    fn mode(probability: f64, mirror: bool) -> ModeReport {
        let direction = "NE".into();
        ModeReport { lat: 0.0, lon: 0.0, centroid_lat: 0.0, centroid_lon: 0.0, probability, region_km2: 0.2, distance_km: 1.2, direction, same_aircraft: true, mirror }
    }

    #[test]
    fn a_pass_without_a_flight_claims_none() {
        let mut m = Matched {
            event: 2,
            t_audio_s: 63.4,
            icao24: String::new(),
            registration: None,
            type_code: None,
            engine: "unknown".into(),
            jet: false,
            cpa_utc: "2026-09-08 13:24:22 UTC".into(),
            f0_hz: 0.0,
            z: 0.0,
        };
        assert_eq!(aircraft_line(&m, Engine::Standard), "pass 2 at 1:03 in the audio   no flight searched fits it");
        m.icao24 = "a1b650".into();
        assert!(aircraft_line(&m, Engine::Standard).contains("a1b650"));
    }

    #[test]
    fn a_match_without_one_spot_gives_its_area_and_a_guess() {
        let mut r = Report::new("a.wav");
        r.posterior = Some(two_sides());
        r.doubt(Code::FarSpots, "an area");
        let said = render(&r);
        assert!(r.narrowed().is_some() && said.contains("Best guess:  0.00000, 0.00000, not confirmed") && said.contains("90% region:  0.40 km²"), "{said}");
        assert!(!said.contains("Found:") && r.location.is_none(), "{said}");
        // What was already given isn't asked for again (BUG-20261227-18).
        assert!(said.contains("Try:         a start time known to within 10 seconds"), "{said}");
        r.start = Some(crate::app::when::StartPrior { lo: -10.0, hi: 10.0, nominal: 0.0, source: String::new() });
        assert!(render(&r).contains("Try:         a recording with a second plane in it, or another recording"), "{}", render(&r));
        // BUG-20261228-49: nor what a search of several together already did.
        let (audio, start) = ("b.wav".into(), r.start.clone().unwrap());
        r.recordings = vec![crate::app::together::Part { audio, role: crate::app::together::Role::Backs, why: None, noisy: false, duration_s: 1.0, passes: 1, start, gain: 0.0, decoy: None, aircraft: Vec::new(), clock: None }];
        assert!(render(&r).contains("a further recording from the same spot, with other planes") && !render(&r).contains("searched together with this one"), "{}", render(&r));
        r.recordings.clear();
        // With another doubt as well there is no area to trust either.
        r.doubt(Code::ChanceMatch, "chance");
        assert!(r.narrowed().is_none() && !render(&r).contains("Best guess"));
    }

    fn two_sides() -> Posterior {
        Posterior {
            nominal: 0.9,
            hpd_mass: 0.988,
            calibrated: true,
            cases: 26,
            source: "real".into(),
            area_km2: 0.4,
            answer: crate::app::posterior::Answer { lat: 0.0, lon: 0.0, osm_url: String::new(), from_peak_m: 0.0 },
            within_1km: 0.9,
            modes: vec![mode(0.77, false), mode(0.23, true)],
            side_resolved: false,
        }
    }

    #[test]
    fn single_aircraft_mirror_is_listed_with_caveat() {
        let mut s = String::new();
        posterior_lines(&mut s, &two_sides());
        assert!(s.contains("0.40 km² (calibrated on 26 real recordings) in 2 islands; best spot's solution holds 77%"));
        assert!(s.contains("mirror solution 1.2 km NE holds 23%"));
        assert!(s.contains("do not rule out the mirror"));
    }
}
