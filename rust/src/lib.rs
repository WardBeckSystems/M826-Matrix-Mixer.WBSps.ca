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
//! Files: matrix.rs (the mix), returns.rs (what a mix-minus return hears), worker.rs (the audio thread), clerk.rs
//! (what the opener thread does for it), store.rs (matrix.json), plugin.rs (the host: route, signal path, parameters).
//!
//! Mix-minus returns (XTM (Ward-Beck XTM console) issue WardBeckSystems/XTM.WBSps.ca#297): an output paired with a
//! listener's input hears every input except those that carry the listener's own audio (looked for on the whole signal
//! path, read again after each change and once a second), those of the own input's group and those left out by hand. The
//! level and delay of each crosspoint are the user's; a return never writes them. The IS-07 tally
//! `matrix/return/<n>/missing` is true while the own input has no flow that can be read. COMS, IFB (interruptible
//! foldback), Codec Link, WebRTC and telephone take the return's flow as their source.
//!
//! API (Application Programming Interface), the keys as on the wire (`xp` a crosspoint, `db` its level in decibels,
//! `ms` its delay in milliseconds):
//! - GET  /api/matrix: {inputs: [{n, flow, label, channels, dbfs}] ×16, outputs: [{n, flow, name, channels, dbfs}] ×16,
//!   "xp": [[{on, "db", "ms"}] ×16 outputs] ×16 inputs, error, groups: [0…8] ×16, owns: [0…16] ×16,
//!   excluded: ["3,5"] ×16, returns: [{out, own, missing, hears: [{n, label, "db"}], leaves_out: [{n, why}]}]}
//! - POST /api/matrix: {in: 1…16, flow: "<flow id>"|""} · {out: 1…16, name?, channels?: 1…16} ·
//!   {"xp": [in, out], on?, "db"?, "ms"?} · {preset: "mixminus" | "diagonal" | "clear"} ·
//!   {return: 1…16, own: 1…16|0} · {return: 1…16, excluded: "3,5"} · {group: [in, 0…8]}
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

mod clerk;
mod matrix;
mod plugin;
mod returns;
mod store;
mod worker;
pub use matrix::{Crosspoint, Matrix, INPUTS, LONGEST_DELAY_MILLISECONDS, OFF_DECIBELS, OUTPUTS, RAMP, RATE, TOP_DECIBELS};
pub use plugin::plug;
pub use returns::{hears, left_out, LeftOut, Pairing, Source, GROUPS};

use serde_json::{json, Map, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use wbs_mxl::MxlFlow;
use wbs_rackio::{lock, MAXIMUM_CHANNELS};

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
    /// The outputs paired as returns.
    pub pairings: [Option<Pairing>; OUTPUTS],
    /// The group of each input (0: none).
    pub groups: [u8; INPUTS],
    /// The signal path of each input's flow. None: not read since the input changed.
    pub paths: [Option<Vec<String>>; INPUTS],
    /// Whether the worker has each input's flow open.
    pub opened: [bool; INPUTS],
}

impl Rack {
    /// Nothing routed, outputs stereo and named MATRIX OUT n. Why: the rack's start before matrix.json.
    fn new() -> Rack {
        // The meters have their room from the start: the audio thread holds the peaks and allocates nothing.
        Rack {
            inputs: (0..INPUTS).map(|_| Input { peak: Vec::with_capacity(MAXIMUM_CHANNELS), ..Input::default() }).collect(),
            outputs: (0..OUTPUTS).map(|output| Output { name: format!("MTX {}", output + 1), channels: 2, peak: Vec::with_capacity(MOST_OUTPUT_CHANNELS), flow: None }).collect(),
            matrix: Matrix::new(),
            error: String::new(),
            pairings: [None; OUTPUTS],
            groups: [0; INPUTS],
            paths: Default::default(),
            opened: [false; INPUTS],
        }
    }

    /// Copies what the API tells of the rack: all but the sound in the matrix.
    ///
    /// Why: the audio thread waits for the lock of the rack, so `status` holds it for this copy only.
    fn copy_to_tell(&self) -> Rack {
        Rack {
            inputs: self.inputs.clone(),
            outputs: self.outputs.clone(),
            matrix: self.matrix.without_sound(),
            error: self.error.clone(),
            pairings: self.pairings,
            groups: self.groups,
            paths: self.paths.clone(),
            opened: self.opened,
        }
    }

    /// Gives the inputs as the rule of the returns sees them.
    pub(crate) fn sources(&self) -> Vec<Source> {
        (0..INPUTS).map(|input| Source { flow: self.inputs[input].flow.clone(), path: self.paths[input].clone(), group: self.groups[input] }).collect()
    }

    /// Sets what each return hears, from the pairings, the groups and the paths. Why: after each change of one of them.
    pub(crate) fn mask_returns(&mut self) {
        let sources = self.sources();
        self.matrix.returns = std::array::from_fn(|output| self.pairings[output].map(|pairing| hears(&pairing, &sources)));
    }

    /// Tells if a return's own input has no flow that can be read.
    pub(crate) fn missing(&self, pairing: &Pairing) -> bool {
        self.inputs[pairing.own].flow.is_empty() || !self.opened[pairing.own]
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
    // The audio thread waits for this lock: it is held for a copy only, and the text is built after that.
    let rack = lock(rack()).copy_to_tell();
    status_of(&rack)
}

/// Gives the GET /api/matrix answer of rack `rack`. Why: `status` gives the live rack's, the tests a rack of their own.
pub(crate) fn status_of(rack: &Rack) -> Value {
    let loudest = |peaks: &[f32]| peak_decibels(peaks.iter().copied().fold(0.0, f32::max));
    json!({
        "inputs": rack.inputs.iter().enumerate().map(|(input, state)| json!({"n": input + 1, "flow": state.flow, "label": state.label, "channels": state.channels, "dbfs": loudest(&state.peak)})).collect::<Vec<_>>(),
        "outputs": rack.outputs.iter().enumerate().map(|(output, state)| json!({"n": output + 1, "flow": output_flow(output), "name": state.name, "channels": state.channels, "dbfs": loudest(&state.peak)})).collect::<Vec<_>>(),
        "xp": rack.matrix.crosspoints.iter().map(|row| row.iter().map(|crosspoint| json!({"on": crosspoint.on, "db": crosspoint.decibels, "ms": crosspoint.milliseconds})).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "error": rack.error,
        "groups": rack.groups,
        "owns": rack.pairings.iter().map(|pairing| pairing.map_or(0, |pairing| pairing.own + 1)).collect::<Vec<_>>(),
        "excluded": rack.pairings.iter().map(|pairing| pairing.map_or_else(String::new, |pairing| numbers(&pairing.excluded))).collect::<Vec<_>>(),
        "returns": returns_of(rack),
    })
}

/// Gives the set inputs as their numbers from 1, "3,5".
fn numbers(set: &[bool; INPUTS]) -> String {
    set.iter().enumerate().filter(|(_, is_set)| **is_set).map(|(input, _)| (input + 1).to_string()).collect::<Vec<_>>().join(",")
}

/// Reads "3,5" as the set of inputs. Why: the excluded inputs travel as text (an IS-12 parameter can hold it).
fn input_set(text: &str) -> Result<[bool; INPUTS], String> {
    let mut set = [false; INPUTS];
    for part in text.split(',').map(str::trim).filter(|part| !part.is_empty()) {
        let number: usize = part.parse().ok().filter(|number| (1..=INPUTS).contains(number)).ok_or_else(|| format!("excluded takes inputs 1 … {INPUTS}, as \"3,5\""))?;
        set[number - 1] = true;
    }
    Ok(set)
}

/// Gives what each return hears, at what level, and why it leaves the others out.
fn returns_of(rack: &Rack) -> Vec<Value> {
    let sources = rack.sources();
    rack.pairings.iter().enumerate().filter_map(|(output, pairing)| pairing.map(|pairing| {
        let heard = hears(&pairing, &sources);
        let label = |input: usize| if rack.inputs[input].label.is_empty() { &rack.inputs[input].flow } else { &rack.inputs[input].label };
        json!({
            "out": output + 1, "own": pairing.own + 1, "missing": rack.missing(&pairing),
            "hears": (0..INPUTS).filter(|&input| heard[input]).map(|input| json!({"n": input + 1, "label": label(input), "db": rack.matrix.crosspoints[input][output].decibels})).collect::<Vec<_>>(),
            "leaves_out": (0..INPUTS).filter(|&input| !sources[input].flow.is_empty() || pairing.excluded[input]).filter_map(|input| left_out(&pairing, input, &sources).map(|why| json!({"n": input + 1, "why": why.words()}))).collect::<Vec<_>>(),
        })
    })).collect()
}

/// Gives the devices of the matrix: each input and each output. Why: the DISCOVERY tab and the signal map list them.
pub fn devices() -> Vec<wbs_plugin::Device> {
    let rack = lock(rack());
    let mut devices: Vec<wbs_plugin::Device> = rack.inputs.iter().enumerate().map(|(input, state)| wbs_plugin::Device {
        id: format!("in{}", input + 1), label: format!("MATRIX IN {}", input + 1), kind: "matrix-input".into(), on: !state.flow.is_empty(),
        reads: (!state.flow.is_empty()).then(|| state.flow.clone()).into_iter().collect(), endpoints: vec![format!("/api/matrix#in{}", input + 1)],
        // one input place, listed also while nothing is connected (XTM (Ward-Beck XTM console) issue 260)
        extra: json!({"input_places": 1}), ..Default::default()
    }).collect();
    devices.extend(rack.outputs.iter().enumerate().map(|(output, state)| wbs_plugin::Device {
        id: format!("out{}", output + 1), label: state.name.clone(), kind: "matrix-output".into(), on: (0..INPUTS).any(|input| rack.matrix.effective(input, output).on),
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
        let preset = preset.as_str().unwrap_or("");
        rack.matrix.preset(preset)?;
        rack.pairings = std::array::from_fn(|output| (preset == "mixminus").then(|| Pairing::new(output)));
        rack.mask_returns();
        return Ok(());
    }
    if let Some(value) = body.get("return") {
        let output = index(value, OUTPUTS, "return")?;
        if let Some(own) = body.get("own") {
            let own = own.as_u64().filter(|own| *own <= INPUTS as u64).ok_or_else(|| format!("own must be 0 … {INPUTS}"))? as usize;
            let excluded = rack.pairings[output].map_or([false; INPUTS], |pairing| pairing.excluded);
            rack.pairings[output] = (own > 0).then(|| Pairing { own: own - 1, excluded });
        } else {
            let excluded = input_set(body.get("excluded").and_then(Value::as_str).ok_or("give own or excluded")?)?;
            rack.pairings[output].as_mut().ok_or("the output is not a return: give own first")?.excluded = excluded;
        }
        rack.mask_returns();
        return Ok(());
    }
    if let Some(value) = body.get("group") {
        let pair = value.as_array().filter(|pair| pair.len() == 2).ok_or("group must be [in, group]")?;
        let input = index(&pair[0], INPUTS, "group in")?;
        let group = pair[1].as_u64().filter(|group| *group <= u64::from(GROUPS)).ok_or_else(|| format!("group must be 0 … {GROUPS}"))?;
        rack.groups[input] = group as u8;
        rack.mask_returns();
        return Ok(());
    }
    if let Some(value) = body.get("in") {
        let input = index(value, INPUTS, "in")?;
        let flow = body.get("flow").and_then(Value::as_str).ok_or("flow must be a flow id or \"\"")?;
        if flow.starts_with("wbs-matrix-out") {
            return Err("an output of the matrix cannot be its input (a loop)".into());
        }
        if rack.inputs[input].flow != flow {
            let mut peak = std::mem::take(&mut rack.inputs[input].peak);
            peak.clear(); // it keeps its room
            rack.inputs[input] = Input { flow: flow.to_string(), peak, ..Input::default() };
            // out of every return until its path is read: the new flow may carry a listener's own audio
            rack.paths[input] = None;
            rack.opened[input] = false;
            rack.mask_returns();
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
    Err("give in, out, xp, return, group or preset".into())
}

/// POST /api/matrix: applies the change, saves and gives the status. Why: the face and the parameters set the rack.
pub fn post(body: &Map<String, Value>) -> Result<Value, String> {
    apply(&mut lock(rack()), body)?;
    store::save();
    follow(rack(), &wbs_plugin::path::upstream);
    Ok(status())
}

/// Reads the signal path of each input again and sets what each return hears. `upstream` gives every flow on the way
/// into a flow. The lock is not held while it asks: a path goes through the matrix's own lookup, and through other
/// processes.
pub(crate) fn follow(shared: &Mutex<Rack>, upstream: &dyn Fn(&str) -> Vec<String>) {
    let flows: Vec<String> = {
        let rack = lock(shared);
        if rack.pairings.iter().all(Option::is_none) {
            return;
        }
        rack.inputs.iter().map(|input| input.flow.clone()).collect()
    };
    let paths: Vec<Vec<String>> = flows.iter().map(|flow| if flow.is_empty() { Vec::new() } else { upstream(flow) }).collect();
    let mut rack = lock(shared);
    for (input, (flow, path)) in flows.iter().zip(paths).enumerate() {
        // an input changed while its path was read keeps no path: the next round reads the new one
        if rack.inputs[input].flow == *flow {
            rack.paths[input] = Some(path);
        }
    }
    rack.mask_returns();
}

/// Writes the IS-07 tally of each return whose own input is missing (and puts the tally of an ended return out).
fn tally_returns(written: &mut [bool; OUTPUTS]) {
    let states: Vec<(Option<bool>, String)> = {
        let rack = lock(rack());
        rack.pairings.iter().zip(&rack.outputs).map(|(pairing, output)| (pairing.map(|pairing| rack.missing(&pairing)), output.name.clone())).collect()
    };
    for (output, (missing, name)) in states.into_iter().enumerate() {
        if missing.is_some() || written[output] {
            wbs_tally::set(&format!("matrix/return/{}/missing", output + 1), &format!("M826 · {name} · OWN INPUT MISSING"), "MATRIX", json!(missing == Some(true)), "tap");
        }
        written[output] = missing.is_some();
    }
}

/// How often the paths are read again. Why: a route can change in another module, which does not tell the matrix.
const FOLLOW_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// Starts the rack once: restores matrix.json, starts the worker. Why: plugin.rs calls it when the MXL engine is up.
pub fn start() {
    static STARTED: OnceLock<()> = OnceLock::new();
    if STARTED.set(()).is_err() {
        return;
    }
    store::restore();
    REVISION.fetch_add(1, Ordering::AcqRel);
    std::thread::Builder::new().name("matrix".into()).spawn(worker::worker).ok();
    std::thread::Builder::new().name("matrix-returns".into()).spawn(|| {
        let mut written = [false; OUTPUTS];
        loop {
            follow(rack(), &wbs_plugin::path::upstream);
            tally_returns(&mut written);
            std::thread::sleep(FOLLOW_EVERY);
        }
    }).ok();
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
        assert!((0..OUTPUTS).all(|output| rack.pairings[output] == Some(Pairing::new(output))), "output n is the return of input n");
        assert_eq!(rack.matrix.crosspoints[2][4], Crosspoint { on: true, decibels: -6.0, milliseconds: 10.0 }, "MIX-MINUS keeps the levels and the delays");
        post_to(&mut rack, json!({"preset": "clear"})).unwrap();
        assert_eq!(rack.pairings, [None; OUTPUTS]);
    }

    /// Changing an input or a route never puts a listener's own audio in their return; the levels stay.
    #[test]
    fn a_change_of_input_or_route_never_brings_the_own_audio_back() {
        let shared = Mutex::new(Rack::new());
        let set = |body: Value| post_to(&mut lock(&shared), body).unwrap();
        // the signal paths: a map that the test changes, as a router would
        let routes = Mutex::new(std::collections::HashMap::<String, String>::new());
        let upstream = |flow: &str| {
            let mut path = vec![flow.to_string()];
            while let Some(source) = lock(&routes).get(path.last().unwrap()) {
                path.push(source.clone());
            }
            path
        };
        let heard = |input: usize| lock(&shared).matrix.effective(input, 0).on;
        set(json!({"in": 1, "flow": "microphone"}));
        set(json!({"in": 2, "flow": "router-out"}));
        set(json!({"xp": [2, 1], "db": -12.0}));
        set(json!({"return": 1, "own": 1}));
        assert!(!heard(1), "not heard before its path is read");
        follow(&shared, &upstream);
        assert!(heard(1) && !heard(0));
        // the router now sends the listener's own microphone
        lock(&routes).insert("router-out".into(), "microphone".into());
        follow(&shared, &upstream);
        assert!(!heard(1));
        lock(&routes).insert("router-out".into(), "guest".into());
        follow(&shared, &upstream);
        assert!(heard(1));
        // the own flow put on a second input
        set(json!({"in": 2, "flow": "microphone"}));
        assert!(!heard(1), "out at once, before its path is read");
        follow(&shared, &upstream);
        assert!(!heard(1));
        assert_eq!(lock(&shared).matrix.crosspoints[1][0].decibels, -12.0, "the user's level is kept");
    }

    #[test]
    fn an_excluded_group_is_silent_in_that_return() {
        let shared = Mutex::new(Rack::new());
        let set = |body: Value| post_to(&mut lock(&shared), body).unwrap();
        for (input, flow) in [(1, "talent"), (2, "bridge-a"), (3, "bridge-b"), (4, "studio")] {
            set(json!({"in": input, "flow": flow}));
        }
        set(json!({"group": [1, 2]}));
        set(json!({"group": [2, 2]}));
        set(json!({"return": 5, "own": 1}));
        set(json!({"return": 5, "excluded": "3"}));
        follow(&shared, &|flow| vec![flow.to_string()]);
        // audio: each input a different constant level, so the sum tells which are in
        let blocks: Vec<Vec<Vec<f64>>> = (0..INPUTS).map(|input| if input < 4 { vec![vec![f64::from(1u32 << input); 960]] } else { Vec::new() }).collect();
        let mixed = lock(&shared).matrix.process(&blocks, &[1; OUTPUTS], 960);
        assert_eq!(mixed[4][0][959], 8.0, "only the studio: not the own input, not its group, not the one left out");
        let status = status_of(&lock(&shared));
        assert_eq!(status["returns"][0]["hears"], json!([{"n": 4, "label": "studio", "db": 0.0}]));
        assert_eq!(status["returns"][0]["leaves_out"], json!([{"n": 1, "why": "OWN INPUT"}, {"n": 2, "why": "OWN GROUP"}, {"n": 3, "why": "LEFT OUT"}]));
        assert_eq!(status["returns"][0]["missing"], true, "no worker has opened the own input");
        lock(&shared).opened[0] = true;
        assert_eq!(status_of(&lock(&shared))["returns"][0]["missing"], false);
        assert!(post_to(&mut lock(&shared), json!({"return": 6, "excluded": "1"})).is_err(), "not a return");
        assert!(post_to(&mut lock(&shared), json!({"return": 5, "excluded": "17"})).is_err());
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
