// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The plugin of the M826: the /api/matrix route, the devices, the signal path of each output and the parameters.
//!
//! Why a separate file: the host sees the matrix only through it (as the A566's plugin.rs).

use wbs_plugin::reply::loads_obj;
use wbs_plugin::{json_reply, Plugin, RouteResult};

/// The plugin. Why: wbs_plugin::register takes a static.
struct MatrixPlugin;

impl Plugin for MatrixPlugin {
    wbs_plugin::endpoints!();
    fn name(&self) -> &'static str {
        "matrix"
    }
    fn devices(&self) -> Vec<wbs_plugin::Device> {
        crate::devices()
    }
    fn get(&self, path: &str, _query: &str) -> Option<RouteResult> {
        (path == "/api/matrix").then(|| Ok(json_reply(&crate::status())))
    }
    fn post(&self, path: &str, body: &str) -> Option<RouteResult> {
        (path == "/api/matrix").then(|| loads_obj(body).and_then(|d| crate::post(&d)).map(|v| json_reply(&v)))
    }
}

/// The application, as it declares itself (wbs_plugin::shape): its name, model, domain and the MXL flows it makes.
///
/// Why: the SDP and the NMOS senders tag each flow with its app, its domain and the domain's shape.
pub static APP: wbs_plugin::shape::App = wbs_plugin::shape::App { name: "MATRIX", model: "M826", domain: wbs_plugin::shape::Domain::Mixers, flows: &["wbs-matrix-out"] };

/// Registers the plugin, its signal path and its parameters, and starts the matrix 3 s later (the MXL engine up).
///
/// Why: the Tap host calls it at its start.
pub fn plug() {
    wbs_plugin::shape::declare(&APP);
    wbs_plugin::register(&MatrixPlugin);
    wbs_plugin::path::provide(hop);
    wbs_plugin::params::declare(params());
    wbs_plugin::spawn_named("matrix-start", || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        crate::start();
    });
}

/// Gives the hop of output flow `flow`: the inputs on it, each with its level and delay. Why: the signal map traces it.
fn hop(flow: &str) -> Option<wbs_plugin::path::Hop> {
    let o = (0..crate::OUTS).find(|&o| crate::out_flow(o) == flow)?;
    hop_in(&crate::status(), o)
}

/// Gives the hop of output `o` (0 …) from the state `st` (the GET /api/matrix answer). Why: `hop` reads the live
/// rack, the tests a rack of their own.
fn hop_in(st: &serde_json::Value, o: usize) -> Option<wbs_plugin::path::Hop> {
    use wbs_plugin::path::Hop;
    let mut h = Hop::new();
    let mut parts = Vec::new();
    for (i, inp) in st["inputs"].as_array()?.iter().enumerate() {
        let f = inp["flow"].as_str().unwrap_or("");
        let x = &st["xp"][i][o];
        if f.is_empty() || !x["on"].as_bool().unwrap_or(false) {
            continue;
        }
        h = h.flow(f.to_string());
        let db = x["db"].as_f64().unwrap_or(0.0);
        let ms = x["ms"].as_f64().unwrap_or(0.0);
        parts.push(format!("IN {}: {}{}", i + 1, if db <= crate::OFF_DB { "OFF".into() } else { format!("{db:+.1} dB") }, if ms > 0.0 { format!(", {ms:.1} ms") } else { String::new() }));
    }
    let name = st["outputs"][o]["name"].as_str().unwrap_or("").to_string();
    if parts.is_empty() {
        return Some(h.step(format!("M826 {name}: no input")).idle());
    }
    Some(h.step(parts.join("; ")).step(format!("M826 matrix onto {name}")))
}

/// Gives the parameters: each crosspoint's ON, LEVEL and DELAY, each input's flow, each output's name and width, and
/// PRESET. Why: IS-12, IS-07, RPC, the Stream Deck and LOGIC reach every control.
pub fn params() -> Vec<wbs_plugin::params::Param> {
    use wbs_plugin::params::Param;
    const M: &str = "matrix";
    const A: &str = "/api/matrix";
    let mut v = vec![Param::options(M, "matrix/preset", "M826 · PRESET", &["mixminus", "diagonal", "clear"]).write(A, r#"{"preset": $v}"#).on_air()];
    for i in 1..=crate::INS {
        v.push(Param::text(M, format!("matrix/in/{i}"), format!("M826 IN {i} · INPUT")).read(A, format!("/inputs/{}/flow", i - 1)).write(A, format!(r#"{{"in": {i}, "flow": $v}}"#)).on_air());
    }
    for o in 1..=crate::OUTS {
        v.push(Param::text(M, format!("matrix/out/{o}/name"), format!("M826 OUT {o} · NAME")).read(A, format!("/outputs/{}/name", o - 1)).write(A, format!(r#"{{"out": {o}, "name": $v}}"#)));
        v.push(Param::number(M, format!("matrix/out/{o}/channels"), format!("M826 OUT {o} · CHANNELS"), 1.0, crate::MAX_OUT_CH as f64, "", 1.0).read(A, format!("/outputs/{}/channels", o - 1)).write(A, format!(r#"{{"out": {o}, "channels": $v}}"#)));
    }
    for i in 1..=crate::INS {
        for o in 1..=crate::OUTS {
            let (p, l, r) = (format!("matrix/{i}/{o}"), format!("M826 {i}→{o}"), format!("/xp/{}/{}", i - 1, o - 1));
            let w = |k: &str| format!(r#"{{"xp": [{i}, {o}], "{k}": $v}}"#);
            v.push(Param::boolean(M, format!("{p}/on"), format!("{l} · ON")).read(A, format!("{r}/on")).write(A, w("on")).on_air());
            v.push(Param::number(M, format!("{p}/level"), format!("{l} · LEVEL"), crate::OFF_DB, crate::MAX_DB, "dB", 0.1).read(A, format!("{r}/db")).write(A, w("db")).on_air());
            v.push(Param::number(M, format!("{p}/delay"), format!("{l} · DELAY"), 0.0, crate::MAX_MS, "ms", 0.1).read(A, format!("{r}/ms")).write(A, w("ms")).on_air());
        }
    }
    v
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_parameter_reads_a_value_and_its_body_parses() {
        let st = crate::status();
        for p in super::params() {
            if let Some((_, ptr)) = p.get.as_ref() {
                assert!(st.pointer(ptr).is_some(), "{} reads nothing at {ptr}", p.path);
            }
            let probe = match &p.kind {
                wbs_plugin::params::Kind::Enum(o) => serde_json::json!(o[0]),
                wbs_plugin::params::Kind::Text => serde_json::json!(""),
                _ => serde_json::json!(0),
            };
            p.body(&probe).unwrap_or_else(|e| panic!("{e}"));
        }
    }

    /// The path of an output follows the inputs put on it and taken off (the SDP contract, host/tests/sdp_paths.rs:
    /// a=x-wbs-path must change with the matrix).
    #[test]
    fn the_path_follows_what_is_added_and_taken() {
        use wbs_plugin::path::Input;
        let mut r = crate::Rack::new();
        let set = |r: &mut crate::Rack, v: serde_json::Value| crate::apply(r, v.as_object().unwrap()).unwrap();
        let on = |r: &crate::Rack, o: usize, src: &str| {
            let h = super::hop_in(&crate::status_of(r), o).unwrap();
            (h.inputs.contains(&Input::Flow(src.into())), format!("{h:?}"))
        };
        set(&mut r, serde_json::json!({"preset": "clear"}));
        set(&mut r, serde_json::json!({"in": 3, "flow": "in-3"}));
        let (has, w) = on(&r, 4, "in-3");
        assert!(!has && w.contains("no input"), "IN 3 on no output yet: {w}");
        // added to OUT 5
        set(&mut r, serde_json::json!({"xp": [3, 5], "on": true, "db": -6.0}));
        let (has, w) = on(&r, 4, "in-3");
        assert!(has && w.contains("IN 3: -6.0 dB"), "added to OUT 5: {w}");
        assert!(!on(&r, 3, "in-3").0, "only OUT 5");
        // its level is on the path too
        set(&mut r, serde_json::json!({"xp": [3, 5], "db": 0.0, "ms": 10.0}));
        let (_, w2) = on(&r, 4, "in-3");
        assert!(w2 != w && w2.contains("+0.0 dB, 10.0 ms"), "the level and delay show: {w2}");
        // taken from OUT 5
        set(&mut r, serde_json::json!({"xp": [3, 5], "on": false}));
        let (has, w) = on(&r, 4, "in-3");
        assert!(!has && w.contains("no input"), "taken from OUT 5: {w}");
    }

    #[test]
    fn declares_itself() {
        wbs_plugin::shape::declare(&super::APP);
        let a = wbs_plugin::shape::app_of("wbs-matrix-out16").expect("wbs-matrix-out16 has its app");
        assert_eq!((a.name, a.domain), ("MATRIX", wbs_plugin::shape::Domain::Mixers));
    }
}
