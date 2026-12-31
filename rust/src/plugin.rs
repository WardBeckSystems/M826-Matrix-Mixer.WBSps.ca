// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The plugin of the M826: the /api/matrix route, the devices, the signal path of each output and the parameters.
//!
//! Why a separate file: the host sees the matrix only through it (as the A566's plugin.rs).

use wbs_plugin::reply::loads_object;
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
        (path == "/api/matrix").then(|| loads_object(body).and_then(|body| crate::post(&body)).map(|reply| json_reply(&reply)))
    }
}

/// The application, as it declares itself (wbs_plugin::shape): its name, model, domain and the MXL (Media eXchange
/// Layer) flows it makes.
///
/// Why: the SDP (Session Description Protocol) and the NMOS (Networked Media Open Specifications) senders tag each
/// flow with its app, its domain and the domain's shape.
pub static APP: wbs_plugin::shape::App = wbs_plugin::shape::App { name: "MATRIX", model: "M826", domain: wbs_plugin::shape::Domain::Mixers, flows: &["wbs-matrix-out"] };

/// Registers the plugin, its signal path and its parameters, and starts the matrix 3 seconds later (the MXL engine up).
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
    let output = (0..crate::OUTPUTS).find(|&output| crate::output_flow(output) == flow)?;
    hop_in(&crate::status(), output)
}

/// Gives the hop of output `output` (0 …) from the state `status` (the GET /api/matrix answer). Why: `hop` reads the
/// live rack, the tests a rack of their own.
fn hop_in(status: &serde_json::Value, output: usize) -> Option<wbs_plugin::path::Hop> {
    use wbs_plugin::path::Hop;
    let mut hop = Hop::new();
    let mut parts = Vec::new();
    for (input, state) in status["inputs"].as_array()?.iter().enumerate() {
        let flow = state["flow"].as_str().unwrap_or("");
        let crosspoint = &status["xp"][input][output];
        // a return takes what it hears, not what the ON keys say
        let on = match status["returns"].as_array().and_then(|returns| returns.iter().find(|one| one["out"] == output + 1)) {
            Some(paired) => paired["hears"].as_array().is_some_and(|heard| heard.iter().any(|one| one["n"] == input + 1)),
            None => crosspoint["on"].as_bool().unwrap_or(false),
        };
        if flow.is_empty() || !on {
            continue;
        }
        hop = hop.flow(flow.to_string());
        let decibels = crosspoint["db"].as_f64().unwrap_or(0.0);
        let milliseconds = crosspoint["ms"].as_f64().unwrap_or(0.0);
        parts.push(format!(
            "IN {}: {}{}",
            input + 1,
            if decibels <= crate::OFF_DECIBELS { "OFF".into() } else { format!("{decibels:+.1} dB") },
            if milliseconds > 0.0 { format!(", {milliseconds:.1} ms") } else { String::new() }
        ));
    }
    let name = status["outputs"][output]["name"].as_str().unwrap_or("").to_string();
    if parts.is_empty() {
        return Some(hop.step(format!("M826 {name}: no input")).idle());
    }
    Some(hop.step(parts.join("; ")).step(format!("M826 matrix onto {name}")))
}

/// Gives the parameters: each crosspoint's ON, LEVEL and DELAY, each input's flow, each output's name and width, and
/// PRESET. Why: IS-12, IS-07, RPC (Remote Procedure Call), the Stream Deck and LOGIC reach every control.
pub fn params() -> Vec<wbs_plugin::params::Parameter> {
    use wbs_plugin::params::Parameter;
    const MODULE: &str = "matrix";
    const ROUTE: &str = "/api/matrix";
    let mut parameters = vec![Parameter::options(MODULE, "matrix/preset", "M826 · PRESET", &["mixminus", "diagonal", "clear"]).write(ROUTE, r#"{"preset": $v}"#).on_air()];
    for input in 1..=crate::INPUTS {
        parameters.push(Parameter::text(MODULE, format!("matrix/in/{input}"), format!("M826 IN {input} · INPUT")).read(ROUTE, format!("/inputs/{}/flow", input - 1)).write(ROUTE, format!(r#"{{"in": {input}, "flow": $v}}"#)).on_air());
    }
    for output in 1..=crate::OUTPUTS {
        parameters.push(Parameter::text(MODULE, format!("matrix/out/{output}/name"), format!("M826 OUT {output} · NAME")).read(ROUTE, format!("/outputs/{}/name", output - 1)).write(ROUTE, format!(r#"{{"out": {output}, "name": $v}}"#)));
        parameters.push(
            Parameter::number(MODULE, format!("matrix/out/{output}/channels"), format!("M826 OUT {output} · CHANNELS"), 1.0, crate::MOST_OUTPUT_CHANNELS as f64, "", 1.0)
                .read(ROUTE, format!("/outputs/{}/channels", output - 1))
                .write(ROUTE, format!(r#"{{"out": {output}, "channels": $v}}"#)),
        );
    }
    for output in 1..=crate::OUTPUTS {
        parameters.push(Parameter::number(MODULE, format!("matrix/out/{output}/own"), format!("M826 OUT {output} · RETURN OF INPUT"), 0.0, crate::INPUTS as f64, "", 1.0).read(ROUTE, format!("/owns/{}", output - 1)).write(ROUTE, format!(r#"{{"return": {output}, "own": $v}}"#)).on_air());
        parameters.push(Parameter::text(MODULE, format!("matrix/out/{output}/excluded"), format!("M826 OUT {output} · LEFT OUT")).read(ROUTE, format!("/excluded/{}", output - 1)).write(ROUTE, format!(r#"{{"return": {output}, "excluded": $v}}"#)).on_air());
    }
    for input in 1..=crate::INPUTS {
        parameters.push(Parameter::number(MODULE, format!("matrix/in/{input}/group"), format!("M826 IN {input} · GROUP"), 0.0, f64::from(crate::GROUPS), "", 1.0).read(ROUTE, format!("/groups/{}", input - 1)).write(ROUTE, format!(r#"{{"group": [{input}, $v]}}"#)).on_air());
    }
    for input in 1..=crate::INPUTS {
        for output in 1..=crate::OUTPUTS {
            let (path, label, pointer) = (format!("matrix/{input}/{output}"), format!("M826 {input}→{output}"), format!("/xp/{}/{}", input - 1, output - 1));
            let body = |key: &str| format!(r#"{{"xp": [{input}, {output}], "{key}": $v}}"#);
            parameters.push(Parameter::boolean(MODULE, format!("{path}/on"), format!("{label} · ON")).read(ROUTE, format!("{pointer}/on")).write(ROUTE, body("on")).on_air());
            parameters.push(Parameter::number(MODULE, format!("{path}/level"), format!("{label} · LEVEL"), crate::OFF_DECIBELS, crate::TOP_DECIBELS, "dB", 0.1).read(ROUTE, format!("{pointer}/db")).write(ROUTE, body("db")).on_air());
            parameters.push(Parameter::number(MODULE, format!("{path}/delay"), format!("{label} · DELAY"), 0.0, crate::LONGEST_DELAY_MILLISECONDS, "ms", 0.1).read(ROUTE, format!("{pointer}/ms")).write(ROUTE, body("ms")).on_air());
        }
    }
    parameters
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_parameter_reads_a_value_and_its_body_parses() {
        let status = crate::status();
        for parameter in super::params() {
            if let Some((_, pointer)) = parameter.get.as_ref() {
                assert!(status.pointer(pointer).is_some(), "{} reads nothing at {pointer}", parameter.path);
            }
            let probe = match &parameter.kind {
                wbs_plugin::params::Kind::Enum(options) => serde_json::json!(options[0]),
                wbs_plugin::params::Kind::Text => serde_json::json!(""),
                _ => serde_json::json!(0),
            };
            parameter.body(&probe).unwrap_or_else(|body_error| panic!("{body_error}"));
        }
    }

    /// The path of an output follows the inputs put on it and taken off (the SDP contract, host/tests/sdp_paths.rs:
    /// a=x-wbs-path must change with the matrix).
    #[test]
    fn the_path_follows_what_is_added_and_taken() {
        use wbs_plugin::path::Input;
        let mut rack = crate::Rack::new();
        let set = |rack: &mut crate::Rack, body: serde_json::Value| crate::apply(rack, body.as_object().unwrap()).unwrap();
        let on = |rack: &crate::Rack, output: usize, source: &str| {
            let hop = super::hop_in(&crate::status_of(rack), output).unwrap();
            (hop.inputs.contains(&Input::Flow(source.into())), format!("{hop:?}"))
        };
        set(&mut rack, serde_json::json!({"preset": "clear"}));
        set(&mut rack, serde_json::json!({"in": 3, "flow": "in-3"}));
        let (has, written) = on(&rack, 4, "in-3");
        assert!(!has && written.contains("no input"), "IN 3 on no output yet: {written}");
        // added to OUT 5
        set(&mut rack, serde_json::json!({"xp": [3, 5], "on": true, "db": -6.0}));
        let (has, written) = on(&rack, 4, "in-3");
        assert!(has && written.contains("IN 3: -6.0 dB"), "added to OUT 5: {written}");
        assert!(!on(&rack, 3, "in-3").0, "only OUT 5");
        // its level is on the path too
        set(&mut rack, serde_json::json!({"xp": [3, 5], "db": 0.0, "ms": 10.0}));
        let (_, rewritten) = on(&rack, 4, "in-3");
        assert!(rewritten != written && rewritten.contains("+0.0 dB, 10.0 ms"), "the level and delay show: {rewritten}");
        // taken from OUT 5
        set(&mut rack, serde_json::json!({"xp": [3, 5], "on": false}));
        let (has, written) = on(&rack, 4, "in-3");
        assert!(!has && written.contains("no input"), "taken from OUT 5: {written}");
    }

    #[test]
    fn declares_itself() {
        wbs_plugin::shape::declare(&super::APP);
        let app = wbs_plugin::shape::app_of("wbs-matrix-out16").expect("wbs-matrix-out16 has its app");
        assert_eq!((app.name, app.domain), ("MATRIX", wbs_plugin::shape::Domain::Mixers));
    }
}
