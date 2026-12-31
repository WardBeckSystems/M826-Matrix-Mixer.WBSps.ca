// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The work around the inputs and the outputs of the matrix that is not for the audio thread: the names and the widths of
//! the sources, the error text, the rings of the delays, and the output flows that are made again. It runs on the opener
//! thread (wbs_rackio opener.rs).
//!
//! Why a separate file: worker.rs is the audio loop, which opens no file and allocates nothing
//! (WardBeckSystems/WBSps.ca-Site-building-tools#64).

use crate::matrix::new_rings;
use crate::{output_flow, rack, OUTPUTS, RATE};
use std::sync::Arc;
use wbs_mxl::{engine, MxlFlow};
use wbs_rackio::opener::{Clerk, Tried};
use wbs_rackio::{lock, MAXIMUM_CHANNELS, RING_SECONDS};

/// The clerk of the matrix.
pub(crate) struct MatrixClerk;

impl Clerk for MatrixClerk {
    /// Notes the names of the inputs and what is wrong with those that were not open, and makes the outputs that are due.
    fn settle(&mut self, tried: &mut [Tried]) {
        // A flow that was not looked for now keeps what was wrong with it.
        for entry in tried.iter_mut().filter(|entry| entry.is_new) {
            entry.problem = settle_input(entry).unwrap_or_default();
        }
        let problems: Vec<&str> = tried.iter().map(|entry| entry.problem.as_str()).filter(|problem| !problem.is_empty()).collect();
        let used_rings = {
            let mut rack = lock(rack());
            if !tried.is_empty() {
                rack.error = problems.join("; ");
            } else if !rack.error.contains("Hz") || rack.inputs.iter().all(|input| input.flow.is_empty()) {
                rack.error.clear();
            }
            rack.matrix.used_rings()
        };
        drop(used_rings);
        make_outputs();
    }
}

/// Notes the name and the width of an input that was opened, makes its rings ready, and refuses one that is too wide.
/// Gives what is wrong with it. A rate that is not the matrix's is a problem, but the input is read all the same.
fn settle_input(entry: &mut Tried) -> Option<String> {
    let number = entry.place + 1;
    let Some(opened) = &entry.reader else { return Some(format!("IN {number}: {} not found", entry.source)) };
    let (channels, rate, label) = (opened.channels(), opened.rate(), opened.label());
    if !(1..=MAXIMUM_CHANNELS).contains(&channels) {
        entry.reader = None;
        return Some(format!("IN {number}: {channels} channels (1 … {MAXIMUM_CHANNELS})"));
    }
    if lock(rack()).matrix.needs_rings(entry.place, channels) {
        // Made and freed outside the lock: the audio thread takes it too.
        let rings = new_rings(channels);
        let before = lock(rack()).matrix.make_ready(entry.place, rings);
        drop(before);
    }
    let input = &mut lock(rack()).inputs[entry.place];
    if input.flow == entry.source {
        (input.label, input.channels) = (label, channels);
    }
    (rate != RATE).then(|| format!("IN {number}: {rate} Hz (the matrix runs at 48 kHz)"))
}

/// Makes (again) every output whose width or name changed, as a 48 kilohertz MXL (Media eXchange Layer) flow.
///
/// Why: the user names an output (PRESS FEED, REMOTE 1 MIX-MINUS) and picks its width; the flow's label is the name. No
/// flow is made or closed under the lock of the rack. The audio thread writes the outputs under that lock, so it never
/// writes one that was taken out here.
pub(crate) fn make_outputs() {
    for output in 0..OUTPUTS {
        let (name, channels, before) = {
            let state = &mut lock(rack()).outputs[output];
            if state.flow.as_ref().is_some_and(|flow| flow.channel_count == state.channels && flow.label == state.name) {
                continue;
            }
            (state.name.clone(), state.channels, state.flow.take())
        };
        if let Some(flow) = before {
            wbs_mxl::unregister_flow(&flow.flow_id);
            flow.close();
        }
        let (mxl_engine, identifier) = (engine(), output_flow(output));
        let flow = Arc::new(MxlFlow::new(&mxl_engine.shared_memory_base_folder(), &mxl_engine.domain_id(), &identifier, &name, RATE, channels, RATE as usize * RING_SECONDS, 256, "rack"));
        wbs_mxl::register_flow(flow.clone());
        wbs_log::information("matrix", &format!("writing {identifier} ({name}, {channels} ch)"));
        lock(rack()).outputs[output].flow = Some(flow);
    }
}
