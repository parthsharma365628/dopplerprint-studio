//! Offline end-to-end `app::locate` against the shared fixture (tests/common/locate_fixture.rs).

#[path = "common/locate_fixture.rs"]
mod locate_fixture;

use dp_core::adsb::manifest::civil_date;
use dp_core::app::engine::Engine;
use dp_core::app::{self, LocateRequest, QuietUi, Status};
use dp_core::eval::distance_m;
use locate_fixture::{Fixture, Setup, local_edt};

/// Keeps what is said, with the place of a first match.
#[derive(Default)]
struct Said(std::cell::RefCell<Vec<Line>>);

/// What was said, and the place it came with.
type Line = (String, Option<(f64, f64)>);

impl app::Ui for Said {
    fn info(&self, msg: &str) {
        self.0.borrow_mut().push((msg.into(), None));
    }
    fn first_match(&self, lat: f64, lon: f64, msg: &str) {
        self.0.borrow_mut().push((msg.into(), Some((lat, lon))));
    }
    fn confirm(&self, _: &str) -> bool {
        false
    }
    fn progress(&self, _: &str, _: u64, _: u64) {}
}

#[test]
fn without_ground_heights_nothing_is_searched_unless_asked_to() {
    // BUG-20261227-11: a missing tile, also a neighbouring one, used to put the whole area at sea level without a word.
    let fx = Fixture::build();
    std::fs::remove_dir_all(fx.cache.join("dem")).unwrap();
    let mut req = LocateRequest {
        audio: fx.audio.clone(),
        start: Some(local_edt(fx.start + 20.0)),
        near: Some(fx.near()),
        cache: Some(fx.cache.clone()),
        config: Some(fx.config.clone()),
        out: Some(fx.tmp.path().join("out")),
        offline: true,
        ..LocateRequest::default()
    };
    let rep = app::locate(&req, &QuietUi).unwrap();
    assert_eq!((rep.status, rep.location.is_none()), (Status::NeedsInput, true));
    let said = rep.message.unwrap();
    assert!(said.contains("ground heights") && said.contains("--flat-ground"), "{said}");
    // BUG-20261228-10: nor may a file of one's own that covers only a part of the area.
    let small = fx.tmp.path().join("small.u16");
    let mid = dp_core::geo::albers::forward(40.45, -83.2);
    let header = format!(
        r#"{{"format": "dp-dem-u16-v1", "crs": "EPSG:5070", "x0": {}, "y0": {}, "step_m": 1000.0, "ncols": 5, "nrows": 5, "scale_m": 0.1, "offset_m": -100.0, "nodata": 0, "sources": []}}"#,
        mid.x - 2_000.0,
        mid.y + 2_000.0
    );
    std::fs::write(small.with_extension("json"), header).unwrap();
    std::fs::write(&small, 1000u16.to_le_bytes().repeat(25)).unwrap();
    req.dem = Some(small);
    let rep = app::locate(&req, &QuietUi).unwrap();
    assert_eq!((rep.status, rep.location.is_none()), (Status::NeedsInput, true));
    assert!(rep.message.unwrap().contains("doesn't reach over the whole search area"));
    req.dem = None;
    req.flat_ground = true;
    let rep = app::locate(&req, &QuietUi).unwrap();
    assert_eq!(rep.status, Status::Found, "{:?}", rep.message);
    assert!(rep.terrain.contains("flat ground") && rep.terrain.contains("as asked for"), "{}", rep.terrain);
}

#[test]
fn locates_synthetic_flyover_offline() {
    let fx = Fixture::build();
    let out = fx.tmp.path().join("out");
    let req = LocateRequest {
        audio: fx.audio.clone(),
        start: Some(local_edt(fx.start + 20.0)),
        near: Some(fx.near()),
        cache: Some(fx.cache.clone()),
        config: Some(fx.config.clone()),
        out: Some(out.clone()),
        offline: true,
        ..LocateRequest::default()
    };
    let ui = Said::default();
    let rep = app::locate(&req, &ui).unwrap();
    // The best match is told before the chance check, once, and as unconfirmed.
    let said = ui.0.into_inner();
    let first: Vec<usize> = (0..said.len()).filter(|&i| said[i].1.is_some()).collect();
    let check = said.iter().position(|s| s.0.starts_with("Checking the match beats chance")).unwrap();
    assert_eq!(first, [check - 1]);
    let (msg, Some(at)) = &said[first[0]] else { unreachable!() };
    assert!(msg.starts_with("First match, still checking") && msg.contains("N1134F") && msg.contains("may still turn out to be chance"), "{msg}");
    assert!(distance_m(at.0, at.1, fx.obs.0, fx.obs.1) < 400.0);
    eprintln!("{}locate took {:.1} s", app::text::render(&rep), rep.runtime_s);
    assert_eq!(rep.status, Status::Found, "{:?}", rep.message);
    let loc = rep.location.as_ref().unwrap();
    let err = distance_m(loc.lat, loc.lon, fx.obs.0, fx.obs.1);
    assert!(err < 400.0, "error {err:.0} m");
    let clock = rep.clock.as_ref().unwrap();
    assert!((clock.start_unix - fx.start).abs() < 3.0 && (clock.offset_from_given_s + 20.0).abs() < 3.0, "{clock:?}");
    let ac = &rep.aircraft[0];
    assert_eq!((ac.icao24.as_str(), ac.registration.as_deref(), ac.type_code.as_deref()), ("a03a42", Some("N1134F"), Some("C172")));
    assert_eq!(rep.terrain, "ground heights from level.u16");
    assert!(rep.air.starts_with("still air, c 343.0 m/s (offline"), "{}", rep.air);
    for f in &rep.files {
        assert!(std::fs::metadata(f).is_ok_and(|m| m.len() > 0), "{f}");
    }
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(out.join("result.json")).unwrap()).unwrap();
    assert_eq!(json["status"], "found");
    let why = notes(&out);
    assert_eq!((&why["report"]["status"], &why["places"][0]["what"]), (&"found".into(), &"best spot".into()));
    let plane = &why["places"][0]["curves"][0]["planes"][0];
    assert_eq!((&plane["registration"], &plane["ruled_out_by"]), (&"N1134F".into(), &serde_json::json!([])), "{plane}");
    assert!(plane["curve_misfit_percent"].as_f64().unwrap() < 0.5 && plane["scored_here"]["score"].is_number(), "{plane}");

    // Cached archive weather (the Livermore fixture moved to this hour) is used offline and reported.
    let near: Vec<f64> = fx.near().split(',').map(|s| s.parse().unwrap()).collect();
    let mid = fx.start + 0.5 * rep.duration_s;
    let h0 = (mid / 3600.0).floor() * 3600.0 - 3600.0;
    let mut wx: serde_json::Value = serde_json::from_str(include_str!("../src/weather/fixture_livermore.json")).unwrap();
    wx["hourly"]["time"] = serde_json::json!([h0, h0 + 3600.0, h0 + 7200.0]);
    let file = dp_core::weather::openmeteo::cache_file(&fx.cache.join("weather"), near[0], near[1], &civil_date(mid));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, wx.to_string()).unwrap();
    let rep = app::locate(&req, &QuietUi).unwrap();
    assert!(rep.air.contains("averaged 0–") && rep.air.contains("Open-Meteo"), "{}", rep.air);
    let loc = rep.location.as_ref().unwrap();
    assert!(distance_m(loc.lat, loc.lon, fx.obs.0, fx.obs.1) < 400.0);
}

fn notes(out: &std::path::Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(out.join(app::why::FILE)).unwrap()).unwrap()
}

/// A search without an answer says which plane was turned down at the claimed place, and over what.
#[test]
fn a_failed_search_leaves_notes_on_why() {
    let fx = Fixture::build();
    let out = fx.tmp.path().join("out");
    let req = LocateRequest {
        audio: fx.audio.clone(),
        start: Some(local_edt(fx.start + 300.0)),
        start_tolerance: Some("5s".into()),
        near: Some(fx.near()),
        claim: Some(format!("{},{}", fx.obs.0, fx.obs.1)),
        cache: Some(fx.cache.clone()),
        config: Some(fx.config.clone()),
        out: Some(out.clone()),
        offline: true,
        ..LocateRequest::default()
    };
    let rep = app::locate(&req, &QuietUi).unwrap();
    assert_ne!(rep.status, Status::Found);
    let why = notes(&out);
    assert!(!why["heard"]["passes"].as_array().unwrap().is_empty() && why["report"]["message"].is_string());
    let place = why["places"].as_array().unwrap().iter().find(|p| p["what"] == "claimed place").unwrap();
    for plane in place["curves"][0]["planes"].as_array().unwrap() {
        assert!(!plane["ruled_out_by"].as_array().unwrap().is_empty(), "{plane}");
    }
}

/// A log of the user's own stands in for a flight the public data doesn't have.
#[test]
fn searches_the_users_own_flight_log() {
    let fx = Fixture::build();
    let q = dp_core::adsb::TrackQuery { t_start: fx.start - 600.0, t_end: fx.start + 900.0, bbox: None, max_alt_m: None, exclude_engines: vec![] };
    let store = fx.cache.join("adsb/store");
    let flown = dp_core::adsb::load_tracks(&store, &q).unwrap().into_iter().filter(|t| t.icao24 == 0xa03a42);
    let mut csv = "time,latitude,longitude,altitude_m,registration\n".to_string();
    for p in flown.flat_map(|t| t.points) {
        let g = dp_core::geo::ecef_to_geodetic(p.pos);
        csv += &format!("{:.3},{:.7},{:.7},{:.2},MINE\n", p.t, g.lat_deg, g.lon_deg, g.h_ell_m - dp_core::dem::geoid_undulation(g.lat_deg, g.lon_deg));
    }
    let log = fx.tmp.path().join("mine.csv");
    std::fs::write(&log, csv).unwrap();
    let req = LocateRequest {
        audio: fx.audio.clone(),
        start: Some(local_edt(fx.start + 20.0)),
        near: Some(fx.near()),
        flight_logs: vec![log.clone()],
        engine: Engine::Geodoppler,
        cache: Some(fx.cache.clone()),
        config: Some(fx.config.clone()),
        out: Some(fx.tmp.path().join("log")),
        offline: true,
        ..LocateRequest::default()
    };
    let rep = app::locate(&req, &QuietUi).unwrap();
    assert_eq!((rep.status, rep.flight_logs.as_slice()), (Status::Found, &["MINE".to_string()][..]), "{:?}", rep.message);
    assert_eq!(rep.aircraft[0].registration.as_deref(), Some("MINE"), "the log replaces the public copy");
    let loc = rep.location.as_ref().unwrap();
    assert!(distance_m(loc.lat, loc.lon, fx.obs.0, fx.obs.1) < 400.0);
    std::fs::write(&log, "a,b\n1,2\n").unwrap();
    let rep = app::locate(&req, &QuietUi).unwrap();
    assert!(rep.status == Status::NeedsInput && rep.message.unwrap().contains("must name the columns"));
}

/// The second engine finds the same spot, and withholds an answer when it is told the wrong time.
#[test]
fn locates_with_the_geodoppler_engine() {
    let fx = Fixture::build();
    let run = |start: f64, near: Option<String>| {
        let req = LocateRequest {
            audio: fx.audio.clone(),
            start: Some(local_edt(start)),
            near,
            engine: Engine::Geodoppler,
            cache: Some(fx.cache.clone()),
            config: Some(fx.config.clone()),
            out: Some(fx.tmp.path().join("geo")),
            offline: true,
            ..LocateRequest::default()
        };
        app::locate(&req, &QuietUi).unwrap()
    };
    let rep = run(fx.start + 20.0, Some(fx.near()));
    eprintln!("{}", app::text::render(&rep));
    assert_eq!((rep.status, rep.engine), (Status::Found, Engine::Geodoppler), "{:?}", rep.message);
    let loc = rep.location.as_ref().unwrap();
    let err = distance_m(loc.lat, loc.lon, fx.obs.0, fx.obs.1);
    assert!(err < 400.0, "error {err:.0} m");
    assert!(rep.posterior.is_none(), "the 90% area is calibrated for the standard engine only");
    assert_eq!(rep.aircraft[0].icao24, "a03a42");
    assert_ne!(run(fx.start + 900.0, Some(fx.near())).status, Status::Found);
    assert_eq!(run(fx.start, None).status, Status::NeedsInput);
}

/// A pass that no flight made stays unexplained, and the start time found is one that was allowed.
#[test]
fn geodoppler_explains_only_what_fits() {
    use dp_core::events::{DiscoverConfig, discover_refined};
    use dp_core::search::{geodoppler, hypothesis::UNEXPLAINED_ID, pipeline::{Region, SearchParams}};
    let fx = Fixture::build();
    let cfg = DiscoverConfig::default();
    let (audio, _) = dp_core::audio::decode_band(&fx.audio, cfg.front.f_max).unwrap();
    let mut events = discover_refined(&audio, &cfg.front.spectrogram(&audio), &cfg);
    events.truncate(1);
    // The same pass "heard" again a little later: the flight went by only once.
    let mut again = events[0].clone();
    again.fit.best.t_cpa_arrive += 3.0;
    events.push(again);
    let q = dp_core::adsb::TrackQuery { t_start: fx.start - 300.0, t_end: fx.start + 420.0, bbox: None, max_alt_m: None, exclude_engines: vec![] };
    let tracks = dp_core::adsb::load_tracks(&fx.cache.join("adsb/store"), &q).unwrap();
    let region = Region { lat_deg: fx.obs.0, lon_deg: fx.obs.1, radius_m: 800.0 };
    for prior in [(fx.start - 10.0, fx.start + 10.0), (fx.start + 1.0, fx.start + 3.0), (fx.start - 0.1, fx.start + 0.1)] {
        let mut p = SearchParams::default();
        p.assoc.t_start_prior = prior;
        let r = geodoppler::locate(&audio, &events, tracks.clone(), region, None, &p, &mut |_, _| true).unwrap();
        let best = &r.ranked[0];
        assert_eq!(best.track_ids.iter().filter(|id| *id != UNEXPLAINED_ID).count(), 1, "{:?}", best.track_ids);
        assert!(r.ranked.iter().all(|c| (prior.0 - 1e-6..=prior.1 + 1e-6).contains(&c.clock)), "{prior:?} {}", best.clock);
    }
}

/// Whether a cell of the 90% region covers `(lat, lon)`.
fn in_region(geojson: &std::path::Path, (lat, lon): (f64, f64)) -> bool {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(geojson).unwrap()).unwrap();
    v["features"].as_array().unwrap().iter().filter(|f| f["properties"]["in_cr90"] == true).any(|f| {
        let ring = f["geometry"]["coordinates"][0].as_array().unwrap();
        let at = |i: usize| (ring[i][0].as_f64().unwrap() - lon, ring[i][1].as_f64().unwrap() - lat);
        // Inside a convex ring every edge passes on the same side.
        let turns: Vec<f64> = (1..ring.len()).map(|i| at(i - 1).0 * at(i).1 - at(i - 1).1 * at(i).0).collect();
        turns.iter().all(|t| *t >= 0.0) || turns.iter().all(|t| *t <= 0.0)
    })
}

/// The C172 turns twice within earshot, so its tone falls, rises and falls again: no straight pass fits it.
#[test]
fn locates_a_turning_flight() {
    let fx = Fixture::with(&Setup { t_start: 1_788_873_325.0, duration_s: 270.0, mic: Some((40.5030, -83.2010)) });
    let req = LocateRequest {
        audio: fx.audio.clone(),
        start: Some(local_edt(fx.start + 25.0)),
        start_tolerance: Some("60s".into()),
        near: Some(fx.near()),
        claim: Some(format!("{:.5},{:.5}", fx.obs.0, fx.obs.1)),
        cache: Some(fx.cache.clone()),
        config: Some(fx.config.clone()),
        out: Some(fx.tmp.path().join("out")),
        offline: true,
        ..LocateRequest::default()
    };
    let rep = app::locate(&req, &QuietUi).unwrap();
    eprintln!("{}locate took {:.1} s", app::text::render(&rep), rep.runtime_s);
    assert_eq!(rep.status, Status::Found, "{:?}", rep.message);
    let loc = rep.location.as_ref().unwrap();
    let err = distance_m(loc.lat, loc.lon, fx.obs.0, fx.obs.1);
    assert!(err < 40.0, "error {err:.0} m");
    assert_eq!(rep.claim.as_ref().unwrap().fit, app::claim::Fit::Consistent);
    let post = rep.posterior.as_ref().unwrap();
    assert!(post.side_resolved && post.area_km2 < 0.5, "{post:?}");
    assert!(in_region(&fx.tmp.path().join("out/result.geojson"), (fx.obs.0, fx.obs.1)), "the true spot is outside the 90% region");
    let start = rep.clock.as_ref().unwrap().start_unix;
    assert!((start - fx.start).abs() < 2.0);
    // In a turn the distance hardly changes near the closest point, so a spot 25 m off moves its time by a second.
    let said = rep.aircraft[0].t_audio_s + start - fx.start;
    assert!(fx.closest_s.iter().any(|t| (t - said).abs() < 2.0), "closest at {said:.2} s, truly at one of {:.2?} s", fx.closest_s);
}

/// The turns fix the start time, so a clock 75 s out is noticed although only 10 s are allowed for.
#[test]
fn a_wrong_clock_is_found_from_a_turning_flight() {
    let fx = Fixture::with(&Setup { t_start: 1_788_873_325.0, duration_s: 270.0, mic: Some((40.5030, -83.2010)) });
    let req = LocateRequest {
        audio: fx.audio.clone(),
        start: Some(local_edt(fx.start + 75.0)),
        start_tolerance: Some("10s".into()),
        near: Some(fx.near()),
        cache: Some(fx.cache.clone()),
        config: Some(fx.config.clone()),
        out: Some(fx.tmp.path().join("out")),
        offline: true,
        ..LocateRequest::default()
    };
    let rep = app::locate(&req, &QuietUi).unwrap();
    eprintln!("{}locate took {:.1} s", app::text::render(&rep), rep.runtime_s);
    let check = rep.clock_check.as_ref().unwrap();
    assert!(check.corrected && check.pinned && check.given_tolerance_s == 10.0, "{check:?}");
    assert!((rep.clock.as_ref().unwrap().offset_from_given_s + 75.0).abs() < 2.0);
    assert_eq!(rep.status, Status::Found, "{:?}", rep.message);
    // The chance check is as wide as the search it checks.
    assert!(rep.decoy.as_ref().unwrap().shifts_s.iter().all(|s| s.abs() >= 2.0 * app::clock::REACH_S + rep.duration_s));
    let loc = rep.location.as_ref().unwrap();
    let err = distance_m(loc.lat, loc.lon, fx.obs.0, fx.obs.1);
    assert!(err < 40.0, "error {err:.0} m");
}

#[test]
fn nationwide_single_pass_asks_for_near_with_candidates() {
    let fx = Fixture::build();
    let req = LocateRequest {
        audio: fx.audio.clone(),
        start: Some(local_edt(fx.start + 20.0)),
        cache: Some(fx.cache.clone()),
        config: Some(fx.config.clone()),
        out: Some(fx.tmp.path().join("out")),
        offline: true,
        ..LocateRequest::default()
    };
    let rep = app::locate(&req, &QuietUi).unwrap();
    assert_eq!(rep.status, Status::NeedsInput, "{:?}", rep.message);
    let msg = rep.message.as_deref().unwrap();
    assert!(msg.starts_with("Searched the whole country:") && msg.contains("a03a42"), "{msg}");
    assert_eq!(app::missing_fields(&req, &rep), ["near"]);
}

#[test]
fn missing_inputs_and_offline_data_need_input() {
    let tmp = tempfile::tempdir().unwrap();
    let write = |name: &str, secs: usize, gain: i16| {
        let wav = tmp.path().join(name);
        let spec = hound::WavSpec { channels: 1, sample_rate: 8000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&wav, spec).unwrap();
        (0..8000 * secs).for_each(|i| w.write_sample(((i % 50) as i16 - 25) * gain).unwrap());
        w.finalize().unwrap();
        wav
    };
    let wav = write("quiet.wav", 20, 10);
    let base = LocateRequest { audio: wav, cache: Some(tmp.path().join("cache")), offline: true, out: Some(tmp.path().join("out")), ..LocateRequest::default() };
    let run = |r: &LocateRequest| app::locate(r, &QuietUi).unwrap();

    let no_start_req = LocateRequest { near: Some("40.41,-83.2".into()), ..base.clone() };
    let no_start = run(&no_start_req);
    assert_eq!(no_start.status, Status::NeedsInput);
    assert!(no_start.message.as_deref().unwrap().contains("--start"));
    assert_eq!(app::missing_fields(&no_start_req, &no_start), ["start"]);
    assert_eq!(app::missing_fields(&base, &run(&base)), ["start", "near"]);

    // Without --near the whole country is searched; quiet audio stops before that at "no aircraft pass".
    let no_near_req = LocateRequest { start: Some("2026-09-08T17:00Z".into()), ..base.clone() };
    let no_near = run(&no_near_req);
    assert_eq!(no_near.status, Status::Inconclusive, "{:?}", no_near.message);
    assert!(no_near.message.as_deref().unwrap().contains("no aircraft pass"));
    assert!(app::missing_fields(&no_near_req, &no_near).is_empty());

    // A claim stands in for --near; one that can't be read is asked for by its own name, whatever --near is.
    let claim_req = |near: Option<&str>, claim: &str| LocateRequest { near: near.map(Into::into), claim: Some(claim.into()), ..no_near_req.clone() };
    for near in [None, Some("40.41,-83.2")] {
        let bad_req = claim_req(near, "140,-83.2");
        let bad = run(&bad_req);
        assert_eq!((bad.status, app::missing_fields(&bad_req, &bad)), (Status::NeedsInput, vec!["claim"]), "{:?}", bad.message);
        assert!(!bad.message.unwrap().contains("--near"));
        let quiet = run(&claim_req(near, "40.42,-83.2"));
        assert_eq!((quiet.status, quiet.claim.unwrap().fit), (Status::Inconclusive, app::claim::Fit::CantTell));
    }
    // A claim isn't searched itself, so it can be anywhere and wider than a search; without --near its surroundings have to be searchable.
    for far in ["48.85,2.35", "40.42,-83.2,60"] {
        let rep = run(&claim_req(Some("40.41,-83.2"), far));
        assert_eq!((rep.status, rep.claim.unwrap().fit), (Status::Inconclusive, app::claim::Fit::CantTell), "{far}");
    }
    for wide in ["40.42,-83.2,inf", "40.42,-83.2,1e9", "-179,-80,179,80"] {
        let wide_req = claim_req(Some("40.41,-83.2"), wide);
        let rep = run(&wide_req);
        assert_eq!((rep.status, app::missing_fields(&wide_req, &rep)), (Status::NeedsInput, vec!["claim"]), "{wide}: {:?}", rep.message);
    }
    let paris_req = claim_req(None, "48.85,2.35");
    let paris = run(&paris_req);
    assert_eq!((paris.status, app::missing_fields(&paris_req, &paris)), (Status::NeedsInput, vec!["near"]), "{:?}", paris.message);
    let bad_near = claim_req(Some("140,-83.2"), "40.42,-83.2");
    assert_eq!(app::missing_fields(&bad_near, &run(&bad_near)), ["near"]);

    let no_zone = run(&LocateRequest { start: Some("2026-09-08 13:00".into()), near: Some("40.41,-83.2".into()), ..base.clone() });
    assert!(no_zone.message.as_deref().unwrap().contains("UTC offset"));

    let future_req = LocateRequest { start: Some("2095-09-08 13:00Z".into()), near: Some("40.41,-83.2".into()), ..base.clone() };
    let future = run(&future_req);
    assert!(future.message.as_deref().unwrap().contains("in the future"), "{:?}", future.message);
    assert_eq!(app::missing_fields(&future_req, &future), ["start"]);

    for (audio, why) in [(write("short.wav", 1, 10), "only 1 s long"), (write("silent.wav", 20, 0), "is silent;"),
        (write("both.wav", 1, 0), "is silent and only 1 s long")] {
        let rep = run(&LocateRequest { audio, start: Some("2026-09-08T17:00Z".into()), near: Some("40.41,-83.2".into()), ..base.clone() });
        assert_eq!(rep.status, Status::Inconclusive);
        assert!(rep.message.as_deref().unwrap().contains(why), "{:?}", rep.message);
    }

    let quiet = run(&LocateRequest { start: Some("2026-09-08T17:00Z".into()), near: Some("40.41,-83.2".into()), ..base });
    assert_eq!(quiet.status, Status::Inconclusive, "{:?}", quiet.message);
    assert!(quiet.message.as_deref().unwrap().contains("no aircraft pass"));
    assert!(app::missing_fields(&no_start_req, &quiet).is_empty());
    assert_eq!(quiet.status.exit_code(), 3);
}

/// Flights fetched for one area answer a search inside it with nothing else in the cache, and not one outside.
#[test]
fn searches_flights_fetched_for_one_area() {
    let fx = Fixture::build();
    let (day, area) = (civil_date(fx.start), fx.cache.join("adsb/area"));
    let raw = area.join("raw").join(&day);
    std::fs::create_dir_all(&raw).unwrap();
    std::fs::rename(fx.cache.join("adsb/store"), area.join("store")).unwrap();
    let span = |half: f64| {
        let bbox = [fx.obs.0 - half, fx.obs.1 - half, fx.obs.0 + half, fx.obs.1 + half];
        serde_json::json!([{ "bbox": bbox, "t0": fx.start - 4000.0, "t1": fx.start + 4000.0 }]).to_string()
    };
    let req = LocateRequest {
        audio: fx.audio.clone(),
        start: Some(local_edt(fx.start + 20.0)),
        near: Some(fx.near()),
        cache: Some(fx.cache.clone()),
        config: Some(fx.config.clone()),
        out: Some(fx.tmp.path().join("out")),
        offline: true,
        ..LocateRequest::default()
    };
    std::fs::write(raw.join("spans.json"), span(0.1)).unwrap();
    let rep = app::locate(&req, &QuietUi).unwrap();
    assert_eq!(rep.status, Status::NeedsInput, "{:?}", rep.message);
    assert!(rep.message.as_deref().unwrap().contains("this area"));

    std::fs::write(raw.join("spans.json"), span(0.5)).unwrap();
    let rep = app::locate(&req, &QuietUi).unwrap();
    assert_eq!(rep.status, Status::Found, "{:?}", rep.message);
    let loc = rep.location.as_ref().unwrap();
    assert!(distance_m(loc.lat, loc.lon, fx.obs.0, fx.obs.1) < 400.0);
    let flights = rep.flights.as_ref().unwrap();
    assert_eq!((flights.source, flights.downloaded), (app::flights::Source::Area, 0));
}

/// The date is off by days: the search tries each one, leaves out those without flights, and finds the right one.
#[test]
fn finds_the_day_when_only_the_time_of_day_is_known() {
    let fx = Fixture::build();
    let out = fx.tmp.path().join("days");
    let run = |days: u32, tolerance: &str| {
        let req = LocateRequest {
            audio: fx.audio.clone(),
            // Two days early.
            start: Some(local_edt(fx.start + 20.0 - 2.0 * 86_400.0)),
            start_tolerance: Some(tolerance.into()),
            days,
            near: Some(fx.near()),
            cache: Some(fx.cache.clone()),
            config: Some(fx.config.clone()),
            out: Some(out.clone()),
            offline: true,
            ..LocateRequest::default()
        };
        app::locate(&req, &QuietUi).unwrap()
    };
    assert_eq!(run(1, "60s").status, Status::NeedsInput, "no flights for the wrong day");
    let rep = run(4, "60s");
    eprintln!("{}", app::text::render(&rep));
    let days = rep.days.as_ref().unwrap();
    assert_eq!((days.windows, days.skipped.len()), (1, 3));
    let clock = rep.clock.as_ref().unwrap();
    assert!((clock.start_unix - fx.start).abs() < 3.0 && (clock.offset_from_given_s - 2.0 * 86_400.0 + 20.0).abs() < 3.0, "from the start given: {clock:?}");
    let at = rep.location.as_ref().map(|l| (l.lat, l.lon)).or(rep.rejected.map(|l| (l.lat, l.lon))).unwrap();
    assert!(distance_m(at.0, at.1, fx.obs.0, fx.obs.1) < 400.0);
    assert_eq!(rep.aircraft[0].icao24, "a03a42");
}

/// Every hour of a day: the right flight comes first, but nothing is left to compare with, so it stays a possible match.
#[test]
fn a_whole_day_gives_possible_matches_and_no_answer() {
    let fx = Fixture::build();
    let out = fx.tmp.path().join("day");
    let req = LocateRequest {
        audio: fx.audio.clone(),
        start: Some("2026-09-08T12:00Z".into()),
        start_tolerance: Some("12h".into()),
        near: Some(fx.near()),
        cache: Some(fx.cache.clone()),
        config: Some(fx.config.clone()),
        out: Some(out.clone()),
        offline: true,
        ..LocateRequest::default()
    };
    let rep = app::locate(&req, &QuietUi).unwrap();
    eprintln!("{}locate took {:.1} s", app::text::render(&rep), rep.runtime_s);
    assert_eq!((rep.status, rep.reasons[0].code), (Status::Inconclusive, app::report::Code::Unchecked), "{:?}", rep.message);
    assert!(rep.location.is_none() && !rep.days.as_ref().unwrap().checkable);
    assert_eq!(rep.days.as_ref().unwrap().windows, 22, "the first and last hour need the dates around it");
    let p = &rep.possible[0];
    assert!((p.clock.start_unix - fx.start).abs() < 3.0 && p.aircraft[0].icao24 == "a03a42", "{p:?}");
    assert!(distance_m(p.lat, p.lon, fx.obs.0, fx.obs.1) < 400.0);
    for p in &rep.possible {
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(out.join(format!("possible-{}/result.json", p.rank))).unwrap()).unwrap();
        assert_eq!((json["status"].as_str(), json["location"].is_null()), (Some("inconclusive"), true), "a possible match is never an answer");
        assert!(out.join(format!("possible-{}/result.geojson", p.rank)).is_file());
    }
    // What an earlier search left is gone once there is nothing like it.
    let again = LocateRequest { start: Some(local_edt(fx.start + 20.0)), start_tolerance: None, ..req };
    let rep = app::locate(&again, &QuietUi).unwrap();
    assert!(rep.possible.is_empty() && rep.days.is_none() && !out.join("possible-1").exists());
}

/// Fills the store with the fixture's flight flown at other times, `later_s` on, and by other aircraft.
fn fly_again(fx: &Fixture, flights: &[(f64, &str)]) {
    let from = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/adsb/traces/42/trace_full_a03a42.json");
    let trace: serde_json::Value = serde_json::from_reader(flate2::read::GzDecoder::new(std::fs::File::open(from).unwrap())).unwrap();
    let mut days = std::collections::BTreeSet::new();
    for (later_s, icao) in flights {
        let mut t = trace.clone();
        t["timestamp"] = serde_json::json!(trace["timestamp"].as_f64().unwrap() + later_s);
        t["icao"] = (*icao).into();
        let day = fx.tmp.path().join("again").join(civil_date(fx.start + later_s));
        std::fs::create_dir_all(day.join("42")).unwrap();
        std::fs::write(day.join(format!("42/trace_full_{icao}.json")), t.to_string()).unwrap();
        days.insert(day);
    }
    let opts = dp_core::adsb::IngestOptions { typedb_dir: Some(fx.cache.join("typedb")), ..Default::default() };
    for day in days {
        dp_core::adsb::ingest_day(&day, &fx.cache.join("adsb/store"), &opts).unwrap();
    }
}

fn assert_both_days(rep: &app::Report, out: &std::path::Path, fx: &Fixture) {
    assert_eq!((rep.status, rep.reasons[0].code), (Status::Inconclusive, app::report::Code::OtherTime), "{:?}", rep.message);
    assert!(rep.location.is_none());
    let mut days: Vec<f64> = rep.possible.iter().map(|p| ((p.clock.start_unix - fx.start) / 86_400.0).round()).collect();
    days.sort_by(f64::total_cmp);
    assert_eq!(days, [0.0, 1.0], "both are shown: {:?}", rep.possible);
    for p in &rep.possible {
        assert_eq!(p.aircraft[0].icao24, "a03a42");
        assert!((p.clock.offset_from_given_s - (p.clock.start_unix - fx.start)).abs() < 1.5);
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(out.join(format!("possible-{}/result.json", p.rank))).unwrap()).unwrap();
        assert_eq!((json["status"].as_str(), json["location"].is_null()), (Some("inconclusive"), true));
        assert!(out.join(format!("possible-{}/result.geojson", p.rank)).is_file());
    }
}

/// The flight that puts the best one in doubt is always shown beside it, with either engine.
#[test]
fn the_same_flight_on_two_days_is_shown_twice() {
    let fx = Fixture::build();
    fly_again(&fx, &[(86_400.0, "a03a42")]);
    let out = fx.tmp.path().join("two");
    for engine in [Engine::Standard, Engine::Geodoppler] {
        let req = LocateRequest {
            audio: fx.audio.clone(),
            start: Some(local_edt(fx.start)),
            days: 2,
            near: Some(fx.near()),
            engine,
            cache: Some(fx.cache.clone()),
            config: Some(fx.config.clone()),
            out: Some(out.clone()),
            offline: true,
            ..LocateRequest::default()
        };
        assert_both_days(&app::locate(&req, &QuietUi).unwrap(), &out, &fx);
    }
}

/// Without a place there is nowhere to look closer, so the matches of the nationwide search itself are shown.
#[test]
fn nationwide_matches_on_two_days_are_shown() {
    let fx = Fixture::build();
    // A nationwide search needs two aircraft: the clip twice over is a second one two minutes behind the first.
    let mut wav = hound::WavReader::open(&fx.audio).unwrap();
    let once: Vec<i16> = wav.samples::<i16>().map(Result::unwrap).collect();
    let mut twice = hound::WavWriter::create(fx.tmp.path().join("twice.wav"), wav.spec()).unwrap();
    once.iter().chain(&once).for_each(|x| twice.write_sample(*x).unwrap());
    twice.finalize().unwrap();
    fly_again(&fx, &[(0.0, "a03a42"), (120.0, "a03a43"), (86_400.0, "a03a42"), (86_520.0, "a03a43")]);
    let out = fx.tmp.path().join("two");
    let req = LocateRequest {
        audio: fx.tmp.path().join("twice.wav"),
        start: Some(local_edt(fx.start)),
        days: 2,
        cache: Some(fx.cache.clone()),
        config: Some(fx.config.clone()),
        out: Some(out.clone()),
        offline: true,
        ..LocateRequest::default()
    };
    let rep = app::locate(&req, &QuietUi).unwrap();
    eprintln!("{}locate took {:.1} s", app::text::render(&rep), rep.runtime_s);
    assert_both_days(&rep, &out, &fx);
    let first: serde_json::Value = serde_json::from_slice(&std::fs::read(out.join("possible-1/result.json")).unwrap()).unwrap();
    let (one, all) = (first["tracks_considered"].as_u64().unwrap(), rep.tracks_considered as u64);
    assert!(one >= 2 && all > one, "every flight compared counts, not only those that match: {one} of {all}");
}

/// Two recordings of one spot, eight minutes apart, and what happens when one of them claims a wrong time.
#[test]
fn recordings_of_one_spot_are_searched_as_one() {
    use dp_core::app::together::{Also, Role};
    let fx = Fixture::build();
    let other = Fixture::with(&Setup { t_start: 1_788_873_325.0, duration_s: 270.0, mic: Some((fx.obs.0, fx.obs.1)) });
    let run = |also_start: f64, near: Option<String>| {
        let req = LocateRequest {
            audio: fx.audio.clone(),
            start: Some(local_edt(fx.start + 20.0)),
            near,
            also: vec![Also { audio: other.audio.clone(), start: Some(local_edt(also_start)), start_tolerance: Some("30s".into()), ..Also::default() }],
            cache: Some(fx.cache.clone()),
            config: Some(fx.config.clone()),
            out: Some(fx.tmp.path().join("both")),
            offline: true,
            ..LocateRequest::default()
        };
        app::locate(&req, &QuietUi).unwrap()
    };
    let rep = run(other.start - 10.0, Some(fx.near()));
    eprintln!("{}locate took {:.1} s", app::text::render(&rep), rep.runtime_s);
    assert_eq!(rep.status, Status::Found, "{:?}", rep.message);
    let loc = rep.location.as_ref().unwrap();
    let err = distance_m(loc.lat, loc.lon, fx.obs.0, fx.obs.1);
    assert!(err < 100.0, "error {err:.0} m");
    let [a, b] = rep.recordings.as_slice() else { panic!("{:?}", rep.recordings) };
    assert!(a.role == Role::Backs && b.role == Role::Backs && a.gain > 5.0 && b.gain > 5.0, "{a:?} {b:?}");
    assert!(a.why.is_none() && b.why.is_none() && !a.audio.contains(std::path::MAIN_SEPARATOR), "a name without its folders: {a:?}");
    assert!((b.clock.as_ref().unwrap().start_unix - other.start).abs() < 3.0, "each keeps a clock of its own: {:?}", b.clock);

    // A quarter of an hour off, nothing near flew like that: it is left out and the first one stands alone.
    let rep = run(other.start + 900.0, Some(fx.near()));
    assert_ne!(rep.recordings[1].role, Role::Backs, "{:?}", rep.recordings[1]);
    assert!(rep.recordings[1].aircraft.is_empty());
    if let Some(l) = &rep.location {
        assert!(distance_m(l.lat, l.lon, fx.obs.0, fx.obs.1) < 400.0);
    }
    assert!(run(other.start, None).message.unwrap().contains("add --near"));

    // BUG-20261226-15: a copy under another name would count the same evidence twice.
    let copy = fx.tmp.path().join("copy.wav");
    std::fs::copy(&fx.audio, &copy).unwrap();
    let req = LocateRequest {
        audio: fx.audio.clone(),
        start: Some(local_edt(fx.start)),
        near: Some(fx.near()),
        also: vec![Also { audio: copy, start: Some(local_edt(fx.start)), ..Also::default() }],
        cache: Some(fx.cache.clone()),
        config: Some(fx.config.clone()),
        out: Some(fx.tmp.path().join("twice")),
        offline: true,
        ..LocateRequest::default()
    };
    let rep = app::locate(&req, &QuietUi).unwrap();
    assert_eq!(rep.status, Status::NeedsInput);
    assert!(rep.message.unwrap().contains("the same sound"));
}
