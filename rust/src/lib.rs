// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The M826 Matrix Mixer (MIXERS → MATRIX; DSP audit 2026-12-13, issue XTM.WBSps.ca#131; was MTX-1): mix-minus feeds
//! for remotes, press feeds, many outputs from many inputs.
//!
//! Sixteen inputs, any MXL flow (1 … 64 channels each); sixteen outputs, MXL flows `wbs-matrix-out1` … `16` (1 … 16
//! channels each, 2 to start, named by the user: "MTX n" to start); a crosspoint at each with ON, LEVEL (−80 =
//! OFF … +10 dB) and DELAY (0 … 1000 ms), every change click-free (matrix.rs). Built from the A566's engine (inputs read
//! by wbs-rackio, outputs written as MXL flows, the settings in a JSON beside the log), the COMS matrix's gains and the
//! M423K's delay.
//!
//! Files: matrix.rs (the mix), worker.rs (the thread), store.rs (matrix.json), plugin.rs (the host: route, signal
//! path, parameters).
//!
//! API:
//! - GET  /api/matrix: {inputs: [{n, flow, label, channels, dbfs}] ×16, outputs: [{n, flow, name, channels, dbfs}] ×16,
//!   xp: [[{on, db, ms}] ×16 outputs] ×16 inputs, error}
//! - POST /api/matrix: {in: 1…16, flow: "<flow id>"|""} · {out: 1…16, name?, channels?: 1…16} ·
//!   {xp: [in, out], on?, db?, ms?} · {preset: "mixminus" | "diagonal" | "clear"}
//!
//! # Build with it
//!
//! The matrix runs alone, with no Tap: set the crosspoints, then give it one block of each input.
//!
//! ```
//! use wbs_m826::{Matrix, INS, OUTS};
//!
//! let mut matrix = Matrix::new();
//! matrix.preset("mixminus").unwrap(); // each output: all inputs but its own
//! let mut inputs = vec![Vec::new(); INS]; // an empty input has no audio
//! inputs[0] = vec![vec![0.5; 480]]; // input 1: one channel, 480 samples
//! inputs[1] = vec![vec![0.25; 480]]; // input 2
//! let out = matrix.process(&inputs, &[1; OUTS], 480); // 16 outputs, one channel each
//! assert_eq!(out[0][0][479], 0.25); // output 1 has input 2, not its own
//! assert_eq!(out[1][0][479], 0.5); // output 2 has input 1
//! assert_eq!(out[2][0][479], 0.75); // output 3 has both
//! ```

mod matrix;
mod plugin;
mod store;
mod worker;
pub use matrix::{Matrix, Xp, INS, MAX_DB, MAX_MS, OFF_DB, OUTS, RAMP, RATE};
pub use plugin::plug;

use serde_json::{json, Map, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use wbs_mxl::MxlFlow;
use wbs_rackio::lock;

/// The most channels of an output. Why: a 16-channel feed (a 7.1.4 + spares) is the widest a press feed needs.
pub const MAX_OUT_CH: usize = 16;

/// Gives the MXL flow id of output `o` (0 … 15): "wbs-matrix-out<o+1>". Why: the worker writes it; the router, the
/// signal path and the devices find an output by it.
pub fn out_flow(o: usize) -> String {
    format!("wbs-matrix-out{}", o + 1)
}

/// One input: its flow, the label it had, its width and peak. Why: the API shows them, the worker opens the flow.
#[derive(Clone, Default)]
pub struct Input {
    /// The id of its MXL flow (empty: none).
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
    /// Its number of channels, 1 … `MAX_OUT_CH`.
    pub channels: usize,
    peak: Vec<f32>,
    flow: Option<Arc<MxlFlow>>,
}

/// The rack: the inputs, outputs, the matrix and the last error.
pub(crate) struct Rack {
    pub inputs: Vec<Input>,
    pub outputs: Vec<Output>,
    pub mx: Matrix,
    pub error: String,
}

impl Rack {
    /// Nothing routed, outputs stereo and named MATRIX OUT n. Why: the rack's start before matrix.json.
    fn new() -> Rack {
        Rack {
            inputs: vec![Input::default(); INS],
            outputs: (0..OUTS).map(|o| Output { name: format!("MTX {}", o + 1), channels: 2, peak: Vec::new(), flow: None }).collect(),
            mx: Matrix::new(),
            error: String::new(),
        }
    }
}

/// Gives the one rack. Why: the API, the worker and the store share it.
pub(crate) fn rack() -> &'static Mutex<Rack> {
    static S: OnceLock<Mutex<Rack>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(Rack::new()))
}

/// Goes up at each change of an input's flow or an output's name or width. Why: the worker opens and makes flows again.
pub(crate) static REV: AtomicU64 = AtomicU64::new(0);

/// Gives a peak in dBFS, one decimal (−120 for silence). Why: the meters.
fn db(v: f32) -> f64 {
    if v > 1e-6 { (20.0 * v.log10() as f64 * 10.0).round() / 10.0 } else { -120.0 }
}

/// Gives GET /api/matrix. Why: the face, the parameters and the signal path read it.
pub fn status() -> Value {
    status_of(&lock(rack()))
}

/// Gives the GET /api/matrix answer of rack `r`. Why: `status` gives the live rack's, the tests a rack of their own.
pub(crate) fn status_of(r: &Rack) -> Value {
    let pk = |p: &[f32]| db(p.iter().copied().fold(0.0, f32::max));
    json!({
        "inputs": r.inputs.iter().enumerate().map(|(i, s)| json!({"n": i + 1, "flow": s.flow, "label": s.label, "channels": s.channels, "dbfs": pk(&s.peak)})).collect::<Vec<_>>(),
        "outputs": r.outputs.iter().enumerate().map(|(o, s)| json!({"n": o + 1, "flow": out_flow(o), "name": s.name, "channels": s.channels, "dbfs": pk(&s.peak)})).collect::<Vec<_>>(),
        "xp": r.mx.xp.iter().map(|row| row.iter().map(|x| json!({"on": x.on, "db": x.db, "ms": x.ms})).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "error": r.error,
    })
}

/// Gives the devices of the matrix: each input and each output. Why: the DISCOVERY tab and the signal map list them.
pub fn devices() -> Vec<wbs_plugin::Device> {
    let r = lock(rack());
    let mut v: Vec<wbs_plugin::Device> = r.inputs.iter().enumerate().map(|(i, s)| wbs_plugin::Device {
        id: format!("in{}", i + 1), label: format!("MATRIX IN {}", i + 1), kind: "matrix-input".into(), on: !s.flow.is_empty(),
        reads: (!s.flow.is_empty()).then(|| s.flow.clone()).into_iter().collect(), endpoints: vec![format!("/api/matrix#in{}", i + 1)], ..Default::default()
    }).collect();
    v.extend(r.outputs.iter().enumerate().map(|(o, s)| wbs_plugin::Device {
        id: format!("out{}", o + 1), label: s.name.clone(), kind: "matrix-output".into(), on: (0..INS).any(|i| r.mx.xp[i][o].on),
        writes: vec![out_flow(o)], endpoints: vec![format!("/api/matrix#out{}", o + 1)], extra: json!({"channels": s.channels}), ..Default::default()
    }));
    v
}

/// Reads a number field `k` of `d` in `lo … hi` (None when absent). Why: every POST field is checked before anything changes.
fn num(d: &Map<String, Value>, k: &str, lo: f64, hi: f64) -> Result<Option<f64>, String> {
    match d.get(k) {
        None => Ok(None),
        Some(v) => {
            let x = v.as_f64().ok_or_else(|| format!("{k} must be a number"))?;
            if !(lo..=hi).contains(&x) { return Err(format!("{k} {x} is outside {lo} … {hi}")); }
            Ok(Some(x))
        }
    }
}
/// Reads an index field (1 … n) as 0 … n−1. Why: the API counts from 1, as the face.
fn index(v: &Value, n: usize, what: &str) -> Result<usize, String> {
    let k = v.as_u64().ok_or_else(|| format!("{what} must be 1 … {n}"))? as usize;
    if !(1..=n).contains(&k) { return Err(format!("{what} must be 1 … {n}")); }
    Ok(k - 1)
}

/// Applies a POST /api/matrix body to `r` (checked whole first: a bad field changes nothing).
///
/// Why: post() and the tests share it.
pub(crate) fn apply(r: &mut Rack, d: &Map<String, Value>) -> Result<(), String> {
    if let Some(p) = d.get("preset") {
        return r.mx.preset(p.as_str().unwrap_or(""));
    }
    if let Some(v) = d.get("in") {
        let i = index(v, INS, "in")?;
        let f = d.get("flow").and_then(Value::as_str).ok_or("flow must be a flow id or \"\"")?;
        if f.starts_with("wbs-matrix-out") {
            return Err("an output of the matrix cannot be its input (a loop)".into());
        }
        if r.inputs[i].flow != f {
            r.inputs[i] = Input { flow: f.to_string(), ..Input::default() };
            REV.fetch_add(1, Ordering::AcqRel);
        }
        return Ok(());
    }
    if let Some(v) = d.get("out") {
        let o = index(v, OUTS, "out")?;
        let ch = num(d, "channels", 1.0, MAX_OUT_CH as f64)?;
        let name = match d.get("name") {
            None => None,
            Some(n) => Some(n.as_str().filter(|s| !s.trim().is_empty() && s.len() <= 64).ok_or("name must be 1 … 64 letters")?.trim().to_string()),
        };
        let s = &mut r.outputs[o];
        if let Some(c) = ch { s.channels = c as usize; }
        if let Some(n) = name { s.name = n; }
        REV.fetch_add(1, Ordering::AcqRel);
        return Ok(());
    }
    if let Some(v) = d.get("xp") {
        let a = v.as_array().filter(|a| a.len() == 2).ok_or("xp must be [in, out]")?;
        let (i, o) = (index(&a[0], INS, "xp in")?, index(&a[1], OUTS, "xp out")?);
        let on = match d.get("on") { None => None, Some(b) => Some(b.as_bool().ok_or("on must be true or false")?) };
        let lvl = num(d, "db", OFF_DB, MAX_DB)?;
        let ms = num(d, "ms", 0.0, MAX_MS)?;
        let x = &mut r.mx.xp[i][o];
        if let Some(b) = on { x.on = b; }
        if let Some(l) = lvl { x.db = l; }
        if let Some(m) = ms { x.ms = m; }
        return Ok(());
    }
    Err("give in, out, xp or preset".into())
}

/// POST /api/matrix: applies the change, saves and gives the status. Why: the face and the parameters set the rack.
pub fn post(d: &Map<String, Value>) -> Result<Value, String> {
    apply(&mut lock(rack()), d)?;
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
    REV.fetch_add(1, Ordering::AcqRel);
    std::thread::Builder::new().name("matrix".into()).spawn(worker::worker).ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post_to(r: &mut Rack, v: Value) -> Result<(), String> {
        apply(r, v.as_object().unwrap())
    }

    #[test]
    fn the_api_sets_crosspoints_inputs_outputs_and_presets() {
        let mut r = Rack::new();
        post_to(&mut r, json!({"xp": [3, 5], "on": true, "db": -6.0, "ms": 10.0})).unwrap();
        assert_eq!(r.mx.xp[2][4], Xp { on: true, db: -6.0, ms: 10.0 });
        post_to(&mut r, json!({"in": 1, "flow": "wbs-router-out1"})).unwrap();
        assert_eq!(r.inputs[0].flow, "wbs-router-out1");
        post_to(&mut r, json!({"out": 2, "name": "PRESS FEED", "channels": 6})).unwrap();
        assert_eq!((r.outputs[1].name.as_str(), r.outputs[1].channels), ("PRESS FEED", 6));
        post_to(&mut r, json!({"preset": "mixminus"})).unwrap();
        assert!(!r.mx.xp[4][4].on && r.mx.xp[4][5].on);
        assert_eq!(r.mx.xp[2][4].ms, 10.0, "a preset keeps the delays");
    }

    #[test]
    fn bad_posts_change_nothing() {
        let mut r = Rack::new();
        assert!(post_to(&mut r, json!({"xp": [17, 1], "on": true})).is_err());
        assert!(post_to(&mut r, json!({"xp": [1, 1], "on": true, "ms": 1001.0})).is_err());
        assert!(!r.mx.xp[0][0].on, "the whole body is checked first");
        assert!(post_to(&mut r, json!({"in": 1, "flow": "wbs-matrix-out3"})).is_err(), "no loop");
        assert!(post_to(&mut r, json!({"out": 1, "channels": 17})).is_err());
        assert!(post_to(&mut r, json!({"what": 1})).is_err());
    }

    #[test]
    fn devices_sixteen_in_sixteen_out() {
        let d = devices();
        assert_eq!(d.len(), INS + OUTS);
        assert_eq!(d[INS].writes, [out_flow(0)]);
        assert_eq!(out_flow(15), "wbs-matrix-out16");
    }
}
