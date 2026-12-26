// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The thread of the M826: it reads the sixteen inputs, mixes them through the matrix and writes the sixteen outputs.
//!
//! Why a separate file: lib.rs holds the state and the API (Application Programming Interface); this file is the loop
//! (the A566's worker, every channel of each input instead of the first, and outputs of the user's width and name).

use crate::{output_flow, rack, INPUTS, OUTPUTS, RATE, REVISION};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use wbs_mxl::{engine, MxlFlow};
use wbs_rackio::lead::Lead;
use wbs_rackio::pace::{loud64, Pace, MIXER_REST};
use wbs_rackio::{lock, peaks, Reader, MAX_BLOCK, MAX_CHANNELS, RING_S};

/// One input: its source identifier, the reader once open, and where it reads. Why: the A566's reader, all channels.
struct In {
    source: String,
    reader: Option<Reader>,
    cursor: usize,
}

impl In {
    /// An input on `source`, not open yet. Why: the worker opens it at the next try.
    fn new(source: &str) -> In {
        In { source: source.to_string(), reader: None, cursor: 0 }
    }
    /// True when the flow was made again under the same identifier. Why: the old reader then reads a dead ring.
    fn replaced(&self) -> bool {
        match &self.reader {
            Some(Reader::Own(flow)) => engine().flow(&self.source).is_none_or(|current| !Arc::ptr_eq(&current, flow)),
            _ => false,
        }
    }
    /// Gives the frames ready (at most MAX_BLOCK: a late reader skips ahead). Why: `frames` takes the clock from these.
    fn available(&mut self) -> usize {
        let Some(reader) = &self.reader else { return 0 };
        let Some(head) = reader.head() else {
            self.reader = None;
            return 0;
        };
        let ring_length = reader.len().max(1);
        let mut ready = (head + ring_length - self.cursor) % ring_length;
        if ready > MAX_BLOCK {
            self.cursor = (head + ring_length - MAX_BLOCK) % ring_length;
            ready = MAX_BLOCK;
        }
        ready
    }
    /// Lets all but the newest `frame_count` frames go. Why: what waited in an input while it was not the clock is old
    /// audio.
    fn keep(&mut self, frame_count: usize) {
        if let Some((head, ring_length)) = self.reader.as_ref().and_then(|reader| reader.head().map(|head| (head, reader.len().max(1)))) {
            self.cursor = (head + ring_length - frame_count.min(ring_length)) % ring_length;
        }
    }
    /// Takes `frame_count` frames of every channel (padded with silence when the input has fewer). Why: one block for
    /// the mix.
    fn take(&mut self, frame_count: usize) -> Vec<Vec<f64>> {
        if self.replaced() {
            self.reader = None;
            return Vec::new();
        }
        let ready = self.available().min(frame_count);
        let Some(reader) = &self.reader else { return Vec::new() };
        let ring_length = reader.len().max(1);
        let channels = reader.read(self.cursor, ready);
        self.cursor = (self.cursor + ready) % ring_length;
        channels
            .into_iter()
            .map(|channel| {
                let mut samples: Vec<f64> = channel.into_iter().map(f64::from).collect();
                samples.resize(frame_count, 0.0);
                samples
            })
            .collect()
    }
}

/// Makes (again) every output whose width or name changed, as a 48 kilohertz MXL (Media eXchange Layer) flow. Gives
/// the flows.
///
/// Why: the user names an output (PRESS FEED, REMOTE 1 MIX-MINUS) and picks its width; the flow's label is the name.
fn ensure_outputs() -> Vec<Arc<MxlFlow>> {
    let mut rack = lock(rack());
    let mxl_engine = engine();
    for (output, state) in rack.outputs.iter_mut().enumerate() {
        if state.flow.as_ref().is_some_and(|flow| flow.channel_count == state.channels && flow.label == state.name) {
            continue;
        }
        if let Some(flow) = state.flow.take() {
            wbs_mxl::unregister_flow(&flow.flow_id);
            flow.close();
        }
        let identifier = output_flow(output);
        let flow = Arc::new(MxlFlow::new(&mxl_engine.shm_base_dir(), &mxl_engine.domain_id(), &identifier, &state.name, RATE, state.channels, RATE as usize * RING_S, 256, "rack"));
        wbs_mxl::register_flow(flow.clone());
        wbs_log::info("matrix", &format!("writing {identifier} ({}, {} ch)", state.name, state.channels));
        state.flow = Some(flow);
    }
    rack.outputs.iter().filter_map(|state| state.flow.clone()).collect()
}

/// Gives the frames to mix now (0: wait): an input that gives frames in real time is the clock, else the wall clock
/// (wbs_rackio lead.rs).
///
/// Why: the first open input was the clock. When it was fed by the matrix's own output, the mixer waited for itself for good
/// (Ward-Beck-Audio-Tap#52).
fn frames(inputs: &mut [In], lead: &mut Lead, now: Instant) -> usize {
    let ready: Vec<Option<usize>> = inputs.iter_mut().map(|input| if input.reader.is_some() { Some(input.available()) } else { None }).collect();
    let was = lead.at();
    let frame_count = lead.frames(&ready, MAX_BLOCK, now);
    if let Some(leader) = lead.at().filter(|_| lead.at() != was) {
        inputs[leader].keep(frame_count);
    }
    frame_count
}

/// Runs the matrix for ever: opens the inputs, takes a block at the pace of an input that runs in real time (or of
/// the wall clock, `frames`), mixes it and writes every output.
///
/// Why: plugin.rs starts it once the MXL engine is up.
pub(crate) fn worker() {
    let mut revision = u64::MAX;
    let mut inputs: Vec<In> = (0..INPUTS).map(|_| In::new("")).collect();
    let mut tries = Instant::now() - Duration::from_secs(10);
    let mut lead = Lead::new(RATE, Instant::now());
    // The pace: 2 milliseconds (5 milliseconds on the wall clock) while sound comes in or goes out, 20 milliseconds once
    // all was silent for 4 seconds (Ward-Beck-Audio-Tap#38). Why: with nothing routed the matrix mixed silence 200 times
    // a second.
    let mut pace = Pace::new(Instant::now(), Duration::from_millis(2), MIXER_REST);
    let mut output_flows = Vec::new();
    loop {
        let now_revision = REVISION.load(Ordering::Acquire);
        if now_revision != revision {
            revision = now_revision;
            pace.wake(Instant::now()); // a change by the user runs at the short pace at once
            let wanted: Vec<String> = lock(rack()).inputs.iter().map(|state| state.flow.clone()).collect();
            for (input, want) in inputs.iter_mut().zip(&wanted) {
                if input.source != *want {
                    *input = In::new(want);
                }
            }
            output_flows = ensure_outputs();
            tries = Instant::now() - Duration::from_secs(10);
        }
        for (number, input) in inputs.iter_mut().enumerate() {
            if input.replaced() {
                lock(rack()).opened[number] = false;
                *input = In::new(&input.source.clone());
                tries = Instant::now() - Duration::from_secs(10);
            }
        }
        if inputs.iter().any(|input| !input.source.is_empty() && input.reader.is_none()) && tries.elapsed() >= Duration::from_secs(1) {
            tries = Instant::now();
            let mut why: Vec<String> = Vec::new();
            for (number, input) in inputs.iter_mut().enumerate() {
                if input.source.is_empty() || input.reader.is_some() {
                    continue;
                }
                match Reader::open(&input.source) {
                    Some(reader) if (1..=MAX_CHANNELS).contains(&reader.channels()) => {
                        if reader.rate() != RATE {
                            why.push(format!("IN {}: {} Hz (the matrix runs at 48 kHz)", number + 1, reader.rate()));
                        }
                        input.cursor = reader.head().unwrap_or(0);
                        let mut rack = lock(rack());
                        rack.inputs[number].label = reader.label();
                        rack.inputs[number].channels = reader.channels();
                        rack.opened[number] = true;
                        input.reader = Some(reader);
                    }
                    Some(reader) => why.push(format!("IN {}: {} channels (1 … {MAX_CHANNELS})", number + 1, reader.channels())),
                    None => why.push(format!("IN {}: {} not found", number + 1, input.source)),
                }
            }
            lock(rack()).error = why.join("; ");
        } else if inputs.iter().all(|input| input.source.is_empty() || input.reader.is_some()) {
            let mut rack = lock(rack());
            if !rack.error.is_empty() && !rack.error.contains("Hz") {
                rack.error.clear();
            }
        }
        {
            // a reader whose writer went away is closed by the take: its return lights again
            let mut rack = lock(rack());
            for (number, input) in inputs.iter().enumerate() {
                if input.reader.is_none() {
                    rack.opened[number] = false;
                }
            }
        }
        let frame_count = frames(&mut inputs, &mut lead, Instant::now());
        if frame_count == 0 {
            std::thread::sleep(if pace.resting(Instant::now()) { MIXER_REST } else { Duration::from_millis(5) });
            continue;
        }
        let blocks: Vec<Vec<Vec<f64>>> = inputs.iter_mut().map(|input| if input.reader.is_some() { input.take(frame_count) } else { Vec::new() }).collect();
        let single_precision = |block: &Vec<Vec<f64>>| -> Vec<Vec<f32>> { block.iter().map(|channel| channel.iter().map(|&sample| sample as f32).collect()).collect() };
        let mixed = {
            let mut rack = lock(rack());
            for (state, block) in rack.inputs.iter_mut().zip(&blocks) {
                if block.is_empty() {
                    state.peak.clear();
                } else {
                    peaks(&single_precision(block), &mut state.peak);
                }
            }
            let widths: Vec<usize> = rack.outputs.iter().map(|state| state.channels).collect();
            let mixed = rack.matrix.process(&blocks, &widths, frame_count);
            for (state, block) in rack.outputs.iter_mut().zip(&mixed) {
                peaks(&single_precision(block), &mut state.peak);
            }
            mixed
        };
        for (flow, block) in output_flows.iter().zip(&mixed).take(OUTPUTS) {
            if flow.channel_count == block.len() {
                wbs_mxl::write_planar(flow, block);
            }
        }
        // On the wall clock (no input runs) a pass each 5 milliseconds is enough.
        // Sound in or out keeps the short pace; at rest one pass each 20 milliseconds.
        let wait = pace.after(blocks.iter().any(|block| loud64(block)) || mixed.iter().any(|block| loud64(block)), Instant::now());
        std::thread::sleep(if wait == MIXER_REST || lead.at().is_some() { wait } else { Duration::from_millis(5) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first input is fed by the output of the mixer itself: the output runs on, in real time, with and
    /// without another input (Ward-Beck-Audio-Tap#52).
    #[test]
    fn an_input_fed_by_its_own_output_does_not_stop_the_mixer() {
        let folder = std::env::temp_dir().join(format!("wbs-matrix-loop-{}", std::process::id()));
        let flow = |identifier: &str| {
            let flow = Arc::new(MxlFlow::new(&folder.to_string_lossy(), "dom", identifier, identifier, 48000, 1, 480_000, 256, "rack"));
            flow.set_clock_locked(false);
            flow.birth();
            flow
        };
        let (output, source) = (flow("out"), flow("src"));
        let mut inputs: Vec<In> = [&output, &source].iter().map(|flow| In { source: flow.flow_id.clone(), reader: Some(Reader::Own((*flow).clone())), cursor: 0 }).collect();
        let started = Instant::now();
        let mut lead = Lead::new(48000, started);
        let mut all = 0;
        // 5 seconds in steps of 5 milliseconds; the other input comes after the first second.
        for step in 1..=1000u64 {
            if step > 200 {
                wbs_mxl::write_planar(&source, &[vec![0.5; 240]]);
            }
            let frame_count = frames(&mut inputs, &mut lead, started + Duration::from_millis(5 * step));
            for input in inputs.iter_mut() {
                let ready = input.available().min(frame_count);
                input.cursor = (input.cursor + ready) % 480_000;
            }
            if frame_count > 0 {
                wbs_mxl::write_planar(&output, &[vec![0.0; frame_count]]);
            }
            all += frame_count;
        }
        let _ = std::fs::remove_dir_all(&folder);
        assert!(all.abs_diff(5 * 48000) < 12_000, "{all} frames in 5 s");
    }
}
