// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The settings of the M826 in matrix.json beside the log. Why: a restart of the Tap keeps the routes.

use crate::{rack, Xp, INS, MAX_DB, MAX_MS, MAX_OUT_CH, OFF_DB, OUTS};
use serde_json::{json, Value};
use std::path::PathBuf;
use wbs_rackio::lock;

/// Gives the path of matrix.json. Why: beside the log, as a566.json.
fn file() -> PathBuf {
    wbs_log::log_path().with_file_name("matrix.json")
}

/// Writes the inputs, outputs and crosspoints. Why: post() calls it after each change.
pub(crate) fn save() {
    let v = {
        let r = lock(rack());
        json!({
            "inputs": r.inputs.iter().map(|s| s.flow.clone()).collect::<Vec<_>>(),
            "outputs": r.outputs.iter().map(|s| json!({"name": s.name, "channels": s.channels})).collect::<Vec<_>>(),
            "xp": r.mx.xp.iter().map(|row| row.iter().map(|x| json!([x.on, x.db, x.ms])).collect::<Vec<_>>()).collect::<Vec<_>>(),
        })
    };
    let f = file();
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Err(e) = std::fs::write(&f, serde_json::to_string(&v).unwrap_or_default()) {
        wbs_log::warn("matrix", &format!("could not save {}: {e}", f.display()));
    }
}

/// Reads matrix.json back, every value clamped to its range. Why: start() calls it once.
pub(crate) fn restore() {
    let Ok(text) = std::fs::read_to_string(file()) else { return };
    let Ok(v) = serde_json::from_str::<Value>(&text) else { return };
    let mut r = lock(rack());
    if let Some(a) = v["inputs"].as_array() {
        for (i, x) in a.iter().take(INS).enumerate() {
            r.inputs[i].flow = x.as_str().unwrap_or_default().to_string();
        }
    }
    if let Some(a) = v["outputs"].as_array() {
        for (o, x) in a.iter().take(OUTS).enumerate() {
            if let Some(n) = x["name"].as_str().filter(|s| !s.is_empty()) {
                r.outputs[o].name = n.to_string();
            }
            r.outputs[o].channels = x["channels"].as_u64().unwrap_or(2).clamp(1, MAX_OUT_CH as u64) as usize;
        }
    }
    if let Some(a) = v["xp"].as_array() {
        for (i, row) in a.iter().take(INS).enumerate() {
            for (o, x) in row.as_array().into_iter().flatten().take(OUTS).enumerate() {
                r.mx.xp[i][o] = Xp { on: x[0].as_bool().unwrap_or(false), db: x[1].as_f64().unwrap_or(0.0).clamp(OFF_DB, MAX_DB), ms: x[2].as_f64().unwrap_or(0.0).clamp(0.0, MAX_MS) };
            }
        }
    }
}
