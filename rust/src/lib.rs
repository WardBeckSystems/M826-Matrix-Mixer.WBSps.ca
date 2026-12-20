// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The M826 Matrix Mixer (MIXERS → MATRIX; DSP (Digital Signal Processing) audit 2026-12-13, issue XTM.WBSps.ca#131;
//! was MTX-1): mix-minus feeds for remotes, press feeds, many outputs from many inputs.
//!
//! Sixteen inputs, any MXL (Media eXchange Layer) flow (1 … 64 channels each); sixteen outputs, MXL flows
//! `wbs-matrix-out1` … `16` (1 … 16 channels each, 2 to start, named by the user: "MTX n" to start); a crosspoint at
//! each with ON, LEVEL (−80 = OFF … +10 decibels) and DELAY (0 … 1000 milliseconds), every change click-free
//! (matrix.rs). Built from the A566's engine (inputs read by wbs-rackio, outputs written as MXL flows, the settings in a
//! JSON (JavaScript Object Notation) file beside the log), the COMS matrix's gains and the M423K's delay.
//!
//! Files: matrix.rs (the mix), worker.rs (the thread), store.rs (matrix.json), plugin.rs (the host: route, signal
//! path, parameters).
//!
//! API (Application Programming Interface), the keys as on the wire (`xp` a crosspoint, `db` its level in decibels,
//! `ms` its delay in milliseconds):
//! - GET  /api/matrix: {inputs: [{n, flow, label, channels, dbfs}] ×16, outputs: [{n, flow, name, channels, dbfs}] ×16,
//!   "xp": [[{on, "db", "ms"}] ×16 outputs] ×16 inputs, error}
//! - POST /api/matrix: {in: 1…16, flow: "<flow id>"|""} · {out: 1…16, name?, channels?: 1…16} ·
//!   {"xp": [in, out], on?, "db"?, "ms"?} · {preset: "mixminus" | "diagonal" | "clear"}
//!
//! # Build with it
//!
//! The matrix runs alone, with no Tap: set the crosspoints, then give it one block of each input.
//!
//! ```
//! use wbs_m826::{Matrix, INPUTS, OUTPUTS};
//!
//! let mut matrix = Matrix::new();
//! matrix.preset("mixminus").unwrap(); // each output: all inputs but its own
//! let mut inputs: [_; INPUTS] = Default::default(); // an empty input has no audio
//! inputs[0] = [[0.5; 480].into()].into(); // input 1: one channel, 480 samples
//! inputs[1] = [[0.25; 480].into()].into(); // input 2
//! let mixed = matrix.process(&inputs, &[1; OUTPUTS], 480); // 16 outputs, one channel each
//! assert_eq!(mixed[0][0][479], 0.25); // output 1 has input 2, not its own
//! assert_eq!(mixed[1][0][479], 0.5); // output 2 has input 1
//! assert_eq!(mixed[2][0][479], 0.75); // output 3 has both
//! ```

mod matrix;
mod plugin;
mod store;
mod worker;
pub use matrix::{Crosspoint, Matrix, INPUTS, LONGEST_DELAY_MILLISECONDS, OFF_DECIBELS, OUTPUTS, RAMP, RATE, TOP_DECIBELS};
pub use plugin::plug;

use serde_json::{json, Map, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use wbs_mxl::MxlFlow;
use wbs_rackio::lock;

/// The most channels of an output. Why: a 16-channel feed (a 7.1.4 + spares) is the widest a press feed needs.
pub const MOST_OUTPUT_CHANNELS: usize = 16;

/// Gives the MXL flow identifier of output `output` (0 … 15): "wbs-matrix-out<output+1>". Why: the worker writes it;
/// the router, the signal path and the devices find an output by it.
pub fn output_flow(output: usize) -> String {
    format!("wbs-matrix-out{}", output + 1)
}

/// One input: its flow, the label it had, its width and peak. Why: the API shows them, the worker opens the flow.
#[derive(Clone, Default)]
pub struct Input {
    /// The identifier of its MXL flow (empty: none).
    pub flow: String,
    /// The last known name of the flow.
    pub label: String,
    /// The number of channels of the flow.
    pub channels: usize,
    peak: Vec<f32>,
}

/// One output: its name (the flow's label), width, peak, and its flow once made.
#[derive(Clone)]
pub struct Output {
    /// The name that the user gave it, the label of its flow.
    pub name: String,
    /// Its number of channels, 1 … `MOST_OUTPUT_CHANNELS`.
    pub channels: usize,
    peak: Vec<f32>,
    flow: Option<Arc<MxlFlow>>,
}

/// The rack: the inputs, outputs, the matrix and the last error.
pub(crate) struct Rack {
    pub inputs: Vec<Input>,
    pub outputs: Vec<Output>,
    pub matrix: Matrix,
    pub error: String,
}

impl Rack {
    /// Nothing routed, outputs stereo and named MATRIX OUT n. Why: the rack's start before matrix.json.
    fn new() -> Rack {
        Rack {
            inputs: vec![Input::default(); INPUTS],
            outputs: (0..OUTPUTS).map(|output| Output { name: format!("MTX {}", output + 1), channels: 2, peak: Vec::new(), flow: None }).collect(),
            matrix: Matrix::new(),
            error: String::new(),
        }
    }
}

/// Gives the one rack. Why: the API, the worker and the store share it.
pub(crate) fn rack() -> &'static Mutex<Rack> {
    static SHARED: OnceLock<Mutex<Rack>> = OnceLock::new();
    SHARED.get_or_init(|| Mutex::new(Rack::new()))
}

/// Goes up at each change of an input's flow or an output's name or width. Why: the worker opens and makes flows again.
pub(crate) static REVISION: AtomicU64 = AtomicU64::new(0);

/// Gives a peak in decibels full scale, one decimal (−120 for silence). Why: the meters.
fn peak_decibels(peak: f32) -> f64 {
    if peak > 1e-6 { (20.0 * peak.log10() as f64 * 10.0).round() / 10.0 } else { -120.0 }
}

/// Gives GET /api/matrix. Why: the face, the parameters and the signal path read it.
pub fn status() -> Value {
    status_of(&lock(rack()))
}

/// Gives the GET /api/matrix answer of rack `rack`. Why: `status` gives the live rack's, the tests a rack of their own.
pub(crate) fn status_of(rack: &Rack) -> Value {
    let loudest = |peaks: &[f32]| peak_decibels(peaks.iter().copied().fold(0.0, f32::max));
    json!({
        "inputs": rack.inputs.iter().enumerate().map(|(input, state)| json!({"n": input + 1, "flow": state.flow, "label": state.label, "channels": state.channels, "dbfs": loudest(&state.peak)})).collect::<Vec<_>>(),
        "outputs": rack.outputs.iter().enumerate().map(|(output, state)| json!({"n": output + 1, "flow": output_flow(output), "name": state.name, "channels": state.channels, "dbfs": loudest(&state.peak)})).collect::<Vec<_>>(),
        "xp": rack.matrix.crosspoints.iter().map(|row| row.iter().map(|crosspoint| json!({"on": crosspoint.on, "db": crosspoint.decibels, "ms": crosspoint.milliseconds})).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "error": rack.error,
    })
}

/// Gives the devices of the matrix: each input and each output. Why: the DISCOVERY tab and the signal map list them.
pub fn devices() -> Vec<wbs_plugin::Device> {
    let rack = lock(rack());
    let mut devices: Vec<wbs_plugin::Device> = rack.inputs.iter().enumerate().map(|(input, state)| wbs_plugin::Device {
        id: format!("in{}", input + 1), label: format!("MATRIX IN {}", input + 1), kind: "matrix-input".into(), on: !state.flow.is_empty(),
        reads: (!state.flow.is_empty()).then(|| state.flow.clone()).into_iter().collect(), endpoints: vec![format!("/api/matrix#in{}", input + 1)], ..Default::default()
    }).collect();
    devices.extend(rack.outputs.iter().enumerate().map(|(output, state)| wbs_plugin::Device {
        id: format!("out{}", output + 1), label: state.name.clone(), kind: "matrix-output".into(), on: (0..INPUTS).any(|input| rack.matrix.crosspoints[input][output].on),
        writes: vec![output_flow(output)], endpoints: vec![format!("/api/matrix#out{}", output + 1)], extra: json!({"channels": state.channels}), ..Default::default()
    }));
    devices
}

/// Reads a number field `key` of `body` in `lowest … highest` (None when absent). Why: every POST field is checked
/// before anything changes.
fn number_field(body: &Map<String, Value>, key: &str, lowest: f64, highest: f64) -> Result<Option<f64>, String> {
    match body.get(key) {
        None => Ok(None),
        Some(value) => {
            let number = value.as_f64().ok_or_else(|| format!("{key} must be a number"))?;
            if !(lowest..=highest).contains(&number) { return Err(format!("{key} {number} is outside {lowest} … {highest}")); }
            Ok(Some(number))
        }
    }
}
/// Reads an index field (1 … `count`) as 0 … `count`−1. Why: the API counts from 1, as the face.
fn index(value: &Value, count: usize, what: &str) -> Result<usize, String> {
    let number = value.as_u64().ok_or_else(|| format!("{what} must be 1 … {count}"))? as usize;
    if !(1..=count).contains(&number) { return Err(format!("{what} must be 1 … {count}")); }
    Ok(number - 1)
}

/// Applies a POST /api/matrix body to `rack` (checked whole first: a bad field changes nothing).
///
/// Why: post() and the tests share it.
pub(crate) fn apply(rack: &mut Rack, body: &Map<String, Value>) -> Result<(), String> {
    if let Some(preset) = body.get("preset") {
        return rack.matrix.preset(preset.as_str().unwrap_or(""));
    }
    if let Some(value) = body.get("in") {
        let input = index(value, INPUTS, "in")?;
        let flow = body.get("flow").and_then(Value::as_str).ok_or("flow must be a flow id or \"\"")?;
        if flow.starts_with("wbs-matrix-out") {
            return Err("an output of the matrix cannot be its input (a loop)".into());
        }
        if rack.inputs[input].flow != flow {
            rack.inputs[input] = Input { flow: flow.to_string(), ..Input::default() };
            REVISION.fetch_add(1, Ordering::AcqRel);
        }
        return Ok(());
    }
    if let Some(value) = body.get("out") {
        let output = index(value, OUTPUTS, "out")?;
        let channels = number_field(body, "channels", 1.0, MOST_OUTPUT_CHANNELS as f64)?;
        let name = match body.get("name") {
            None => None,
            Some(name) => Some(name.as_str().filter(|text| !text.trim().is_empty() && text.len() <= 64).ok_or("name must be 1 … 64 letters")?.trim().to_string()),
        };
        let state = &mut rack.outputs[output];
        if let Some(channels) = channels { state.channels = channels as usize; }
        if let Some(name) = name { state.name = name; }
        REVISION.fetch_add(1, Ordering::AcqRel);
        return Ok(());
    }
    if let Some(value) = body.get("xp") {
        let pair = value.as_array().filter(|pair| pair.len() == 2).ok_or("xp must be [in, out]")?;
        let (input, output) = (index(&pair[0], INPUTS, "xp in")?, index(&pair[1], OUTPUTS, "xp out")?);
        let on = match body.get("on") { None => None, Some(on) => Some(on.as_bool().ok_or("on must be true or false")?) };
        let level = number_field(body, "db", OFF_DECIBELS, TOP_DECIBELS)?;
        let delay = number_field(body, "ms", 0.0, LONGEST_DELAY_MILLISECONDS)?;
        let crosspoint = &mut rack.matrix.crosspoints[input][output];
        if let Some(on) = on { crosspoint.on = on; }
        if let Some(level) = level { crosspoint.decibels = level; }
        if let Some(delay) = delay { crosspoint.milliseconds = delay; }
        return Ok(());
    }
    Err("give in, out, xp or preset".into())
}

/// POST /api/matrix: applies the change, saves and gives the status. Why: the face and the parameters set the rack.
pub fn post(body: &Map<String, Value>) -> Result<Value, String> {
    apply(&mut lock(rack()), body)?;
    store::save();
    Ok(status())
}

/// Starts the rack once: restores matrix.json, starts the worker. Why: plugin.rs calls it when the MXL engine is up.
pub fn start() {
    static STARTED: OnceLock<()> = OnceLock::new();
    if STARTED.set(()).is_err() {
        return;
    }
    store::restore();
    REVISION.fetch_add(1, Ordering::AcqRel);
    std::thread::Builder::new().name("matrix".into()).spawn(worker::worker).ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post_to(rack: &mut Rack, body: Value) -> Result<(), String> {
        apply(rack, body.as_object().unwrap())
    }

    #[test]
    fn the_api_sets_crosspoints_inputs_outputs_and_presets() {
        let mut rack = Rack::new();
        post_to(&mut rack, json!({"xp": [3, 5], "on": true, "db": -6.0, "ms": 10.0})).unwrap();
        assert_eq!(rack.matrix.crosspoints[2][4], Crosspoint { on: true, decibels: -6.0, milliseconds: 10.0 });
        post_to(&mut rack, json!({"in": 1, "flow": "wbs-router-out1"})).unwrap();
        assert_eq!(rack.inputs[0].flow, "wbs-router-out1");
        post_to(&mut rack, json!({"out": 2, "name": "PRESS FEED", "channels": 6})).unwrap();
        assert_eq!((rack.outputs[1].name.as_str(), rack.outputs[1].channels), ("PRESS FEED", 6));
        post_to(&mut rack, json!({"preset": "mixminus"})).unwrap();
        assert!(!rack.matrix.crosspoints[4][4].on && rack.matrix.crosspoints[4][5].on);
        assert_eq!(rack.matrix.crosspoints[2][4].milliseconds, 10.0, "a preset keeps the delays");
    }

    #[test]
    fn bad_posts_change_nothing() {
        let mut rack = Rack::new();
        assert!(post_to(&mut rack, json!({"xp": [17, 1], "on": true})).is_err());
        assert!(post_to(&mut rack, json!({"xp": [1, 1], "on": true, "ms": 1001.0})).is_err());
        assert!(!rack.matrix.crosspoints[0][0].on, "the whole body is checked first");
        assert!(post_to(&mut rack, json!({"in": 1, "flow": "wbs-matrix-out3"})).is_err(), "no loop");
        assert!(post_to(&mut rack, json!({"out": 1, "channels": 17})).is_err());
        assert!(post_to(&mut rack, json!({"what": 1})).is_err());
    }

    #[test]
    fn devices_sixteen_in_sixteen_out() {
        let devices = devices();
        assert_eq!(devices.len(), INPUTS + OUTPUTS);
        assert_eq!(devices[INPUTS].writes, [output_flow(0)]);
        assert_eq!(output_flow(15), "wbs-matrix-out16");
    }
}
