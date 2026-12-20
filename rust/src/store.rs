// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The settings of the M826 in matrix.json beside the log. Why: a restart of the Tap keeps the routes.

use crate::{rack, Crosspoint, INPUTS, LONGEST_DELAY_MILLISECONDS, MOST_OUTPUT_CHANNELS, OFF_DECIBELS, OUTPUTS, TOP_DECIBELS};
use serde_json::{json, Value};
use std::path::PathBuf;
use wbs_rackio::lock;

/// Gives the path of matrix.json. Why: beside the log, as a566.json.
fn file() -> PathBuf {
    wbs_log::log_path().with_file_name("matrix.json")
}

/// Writes the inputs, outputs and crosspoints (under the key "xp", as on the wire). Why: post() calls it after each
/// change.
pub(crate) fn save() {
    let settings = {
        let rack = lock(rack());
        json!({
            "inputs": rack.inputs.iter().map(|input| input.flow.clone()).collect::<Vec<_>>(),
            "outputs": rack.outputs.iter().map(|output| json!({"name": output.name, "channels": output.channels})).collect::<Vec<_>>(),
            "xp": rack.matrix.crosspoints.iter().map(|row| row.iter().map(|crosspoint| json!([crosspoint.on, crosspoint.decibels, crosspoint.milliseconds])).collect::<Vec<_>>()).collect::<Vec<_>>(),
        })
    };
    let path = file();
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    if let Err(write_error) = std::fs::write(&path, serde_json::to_string(&settings).unwrap_or_default()) {
        wbs_log::warn("matrix", &format!("could not save {}: {write_error}", path.display()));
    }
}

/// Reads matrix.json back, every value clamped to its range. Why: start() calls it once.
pub(crate) fn restore() {
    let Ok(text) = std::fs::read_to_string(file()) else { return };
    let Ok(settings) = serde_json::from_str::<Value>(&text) else { return };
    let mut rack = lock(rack());
    if let Some(inputs) = settings["inputs"].as_array() {
        for (input, flow) in inputs.iter().take(INPUTS).enumerate() {
            rack.inputs[input].flow = flow.as_str().unwrap_or_default().to_string();
        }
    }
    if let Some(outputs) = settings["outputs"].as_array() {
        for (output, saved) in outputs.iter().take(OUTPUTS).enumerate() {
            if let Some(name) = saved["name"].as_str().filter(|name| !name.is_empty()) {
                rack.outputs[output].name = name.to_string();
            }
            rack.outputs[output].channels = saved["channels"].as_u64().unwrap_or(2).clamp(1, MOST_OUTPUT_CHANNELS as u64) as usize;
        }
    }
    if let Some(rows) = settings["xp"].as_array() {
        for (input, row) in rows.iter().take(INPUTS).enumerate() {
            for (output, saved) in row.as_array().into_iter().flatten().take(OUTPUTS).enumerate() {
                rack.matrix.crosspoints[input][output] = Crosspoint {
                    on: saved[0].as_bool().unwrap_or(false),
                    decibels: saved[1].as_f64().unwrap_or(0.0).clamp(OFF_DECIBELS, TOP_DECIBELS),
                    milliseconds: saved[2].as_f64().unwrap_or(0.0).clamp(0.0, LONGEST_DELAY_MILLISECONDS),
                };
            }
        }
    }
}
