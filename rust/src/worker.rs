// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The thread of the M826: it reads the sixteen inputs, mixes them through the matrix and writes the sixteen outputs.
//!
//! Why a separate file: lib.rs holds the state and the API (Application Programming Interface); this file is the loop
//! (the A566's worker, every channel of each input instead of the first, and outputs of the user's width and name).

use crate::{output_flow, rack, INPUTS, OUTPUTS, RATE, REVISION};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wbs_mxl::{engine, MxlFlow};
use wbs_rackio::block_loop::{self, BlockWorker, Every, Seen};
use wbs_rackio::lead::Lead;
use wbs_rackio::pace::{loud64, Pace, MIXER_REST};
use wbs_rackio::{lock, peaks, Reader, MAXIMUM_BLOCK, MAXIMUM_CHANNELS, RING_SECONDS};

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
    /// Gives the frames ready (at most MAXIMUM_BLOCK: a late reader skips ahead). Why: `frames` takes the clock from these.
    fn available(&mut self) -> usize {
        let Some(reader) = &self.reader else { return 0 };
        let Some(head) = reader.head() else {
            self.reader = None;
            return 0;
        };
        let ring_length = reader.ring_length().max(1);
        let mut ready = (head + ring_length - self.cursor) % ring_length;
        if ready > MAXIMUM_BLOCK {
            self.cursor = (head + ring_length - MAXIMUM_BLOCK) % ring_length;
            ready = MAXIMUM_BLOCK;
        }
        ready
    }
    /// Lets all but the newest `frame_count` frames go. Why: what waited in an input while it was not the clock is old
    /// audio.
    fn keep(&mut self, frame_count: usize) {
        if let Some((head, ring_length)) = self.reader.as_ref().and_then(|reader| reader.head().map(|head| (head, reader.ring_length().max(1)))) {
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
        let ring_length = reader.ring_length().max(1);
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
        let flow = Arc::new(MxlFlow::new(&mxl_engine.shared_memory_base_folder(), &mxl_engine.domain_id(), &identifier, &state.name, RATE, state.channels, RATE as usize * RING_SECONDS, 256, "rack"));
        wbs_mxl::register_flow(flow.clone());
        wbs_log::information("matrix", &format!("writing {identifier} ({}, {} ch)", state.name, state.channels));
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
    let frame_count = lead.frames(&ready, MAXIMUM_BLOCK, now);
    if let Some(leader) = lead.at().filter(|_| lead.at() != was) {
        inputs[leader].keep(frame_count);
    }
    frame_count
}

/// A block of audio: for each input or output, its channels.
type Blocks = Vec<Vec<Vec<f64>>>;

/// What the worker thread keeps from one pass to the next.
///
/// Why: `pass` (wbs_rackio `BlockWorker`) does one block and comes back, so a test can drive the mix one pass at a time.
struct Worker {
    seen_revision: Seen,
    inputs: Vec<In>,
    /// Opens the inputs that are not open, at most once a second.
    tries: Every,
    lead: Lead,
    /// The pace: 2 milliseconds (5 milliseconds on the wall clock) while sound comes in or goes out, 20 milliseconds once
    /// all was silent for 4 seconds (Ward-Beck-Audio-Tap#38). Why: with nothing routed the matrix mixed silence 200 times
    /// a second.
    pace: Pace,
    output_flows: Vec<Arc<MxlFlow>>,
}

impl Worker {
    /// Makes the worker with no input open and no output made yet.
    fn new() -> Worker {
        Worker {
            seen_revision: Seen::new(),
            inputs: (0..INPUTS).map(|_| In::new("")).collect(),
            tries: Every::new(Duration::from_secs(1)),
            lead: Lead::new(RATE, Instant::now()),
            pace: Pace::new(Instant::now(), Duration::from_millis(2), MIXER_REST),
            output_flows: Vec::new(),
        }
    }

    /// After a change by the user (a new revision): takes the flows that the inputs have now, and makes the outputs
    /// again.
    fn follow_settings(&mut self) {
        if !self.seen_revision.changed(&REVISION) {
            return;
        }
        self.pace.wake(Instant::now()); // a change by the user runs at the short pace at once
        let wanted: Vec<String> = lock(rack()).inputs.iter().map(|state| state.flow.clone()).collect();
        for (input, want) in self.inputs.iter_mut().zip(&wanted) {
            if input.source != *want {
                *input = In::new(want);
            }
        }
        self.output_flows = ensure_outputs();
        self.tries.now();
    }

    /// Lets the readers of the flows that were made again go.
    fn release_replaced(&mut self) {
        for (number, input) in self.inputs.iter_mut().enumerate() {
            if input.replaced() {
                lock(rack()).opened[number] = false;
                *input = In::new(&input.source.clone());
                self.tries.now();
            }
        }
    }

    /// Opens the inputs that are not open, at most once a second. With none missing, clears an error that is not about
    /// a rate.
    fn open_missing(&mut self) {
        if !self.inputs.iter().any(|input| !input.source.is_empty() && input.reader.is_none()) {
            let mut rack = lock(rack());
            if !rack.error.is_empty() && !rack.error.contains("Hz") {
                rack.error.clear();
            }
            return;
        }
        if !self.tries.due(Instant::now()) {
            return;
        }
        let mut problems: Vec<String> = Vec::new();
        for (number, input) in self.inputs.iter_mut().enumerate() {
            if input.source.is_empty() || input.reader.is_some() {
                continue;
            }
            open_input(number, input, &mut problems);
        }
        lock(rack()).error = problems.join("; ");
    }

    /// Says which inputs have no reader. Why: a reader whose writer went away is closed by the take, and its return
    /// lights again.
    fn mark_closed(&self) {
        let mut rack = lock(rack());
        for (number, input) in self.inputs.iter().enumerate() {
            if input.reader.is_none() {
                rack.opened[number] = false;
            }
        }
    }
}

impl BlockWorker for Worker {
    /// Follows the settings, lets the flows that were made again go, and opens what is missing.
    fn rewire(&mut self) {
        self.follow_settings();
        self.release_replaced();
        self.open_missing();
        self.mark_closed();
    }

    /// Mixes the block that is due through the matrix and writes the outputs. Gives the time to wait before the next
    /// pass.
    fn mix_block(&mut self) -> Duration {
        let frame_count = frames(&mut self.inputs, &mut self.lead, Instant::now());
        if frame_count == 0 {
            return block_loop::wait_without_a_block(&self.pace);
        }
        let blocks: Blocks = self.inputs.iter_mut().map(|input| if input.reader.is_some() { input.take(frame_count) } else { Vec::new() }).collect();
        let mixed = mix(&blocks, frame_count);
        for (flow, block) in self.output_flows.iter().zip(&mixed).take(OUTPUTS) {
            if flow.channel_count == block.len() {
                wbs_mxl::write_planar(flow, block);
            }
        }
        // On the wall clock (no input runs) a pass each 5 milliseconds is enough.
        // Sound in or out keeps the short pace; at rest one pass each 20 milliseconds.
        let wait = self.pace.after(blocks.iter().any(|block| loud64(block)) || mixed.iter().any(|block| loud64(block)), Instant::now());
        if wait == MIXER_REST || self.lead.at().is_some() { wait } else { Duration::from_millis(5) }
    }
}

/// Opens input `number` at its head and takes its label and width, or says in `problems` why not. A rate that is not
/// the matrix's is a problem, but the input is read all the same.
fn open_input(number: usize, input: &mut In, problems: &mut Vec<String>) {
    match Reader::open(&input.source) {
        Some(reader) if (1..=MAXIMUM_CHANNELS).contains(&reader.channels()) => {
            if reader.rate() != RATE {
                problems.push(format!("IN {}: {} Hz (the matrix runs at 48 kHz)", number + 1, reader.rate()));
            }
            input.cursor = reader.head().unwrap_or(0);
            let mut rack = lock(rack());
            rack.inputs[number].label = reader.label();
            rack.inputs[number].channels = reader.channels();
            rack.opened[number] = true;
            input.reader = Some(reader);
        }
        Some(reader) => problems.push(format!("IN {}: {} channels (1 … {MAXIMUM_CHANNELS})", number + 1, reader.channels())),
        None => problems.push(format!("IN {}: {} not found", number + 1, input.source)),
    }
}

/// Gives a block as 32-bit samples. Why: the peak meters read 32-bit samples.
fn single_precision(block: &[Vec<f64>]) -> Vec<Vec<f32>> {
    block.iter().map(|channel| channel.iter().map(|&sample| sample as f32).collect()).collect()
}

/// Puts the blocks of the inputs through the matrix and sets the meters, all under one lock. Gives the blocks of the
/// outputs.
fn mix(blocks: &[Vec<Vec<f64>>], frame_count: usize) -> Blocks {
    let mut rack = lock(rack());
    for (state, block) in rack.inputs.iter_mut().zip(blocks) {
        if block.is_empty() {
            state.peak.clear();
        } else {
            peaks(&single_precision(block), &mut state.peak);
        }
    }
    let widths: Vec<usize> = rack.outputs.iter().map(|state| state.channels).collect();
    let mixed = rack.matrix.process(blocks, &widths, frame_count);
    for (state, block) in rack.outputs.iter_mut().zip(&mixed) {
        peaks(&single_precision(block), &mut state.peak);
    }
    mixed
}

/// Runs the matrix on this thread for ever: each pass opens the inputs, takes a block at the pace of an input that
/// runs in real time (or of the wall clock, `frames`), mixes it and writes every output.
///
/// Why: plugin.rs starts it once the MXL engine is up. The two steps are those of wbs_rackio `BlockWorker`; the loop is
/// not `block_loop::run`, which would give this thread real-time priority, and the matrix runs at ordinary priority.
pub(crate) fn worker() {
    let mut worker = Worker::new();
    loop {
        let wait = worker.pass();
        std::thread::sleep(wait);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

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

    /// One pass writes the sum of two inputs, sample by sample, onto the output that has both at 0 decibels.
    #[test]
    fn a_pass_writes_every_sample_of_the_crosspoints() {
        const FRAMES: usize = 480;
        let source = |id: &str| {
            // The rings of a test are in a folder of its own (wbs_log::test_folder), not in one that two programs share.
            std::env::remove_var("WBS_SHM_BASE");
            let media = engine();
            let flow = Arc::new(MxlFlow::new(&media.shared_memory_base_folder(), &media.domain_id(), id, id, RATE, 1, 480_000, 256, "rack"));
            flow.birth();
            flow.set_clock_locked(false);
            wbs_mxl::register_flow(flow.clone());
            flow
        };
        let (first, second) = (source("wbs-matrix-test-first"), source("wbs-matrix-test-second"));
        {
            let mut rack = lock(rack());
            rack.inputs[0].flow = first.flow_id.clone();
            rack.inputs[1].flow = second.flow_id.clone();
            for input in 0..2 {
                rack.matrix.crosspoints[input][0] = crate::Crosspoint { on: true, decibels: 0.0, milliseconds: 0.0 };
            }
        }
        REVISION.fetch_add(1, Ordering::AcqRel);
        let mut worker = Worker::new();
        // A clock from the future gives no frames: the first pass only opens the inputs and makes the outputs.
        worker.lead = Lead::new(RATE, Instant::now() + Duration::from_secs(60));
        worker.pass();
        for flow in &worker.output_flows {
            flow.birth();
            flow.set_clock_locked(false);
        }
        let samples = |scale: f64| -> Vec<f64> { (0..FRAMES).map(|frame| scale * (frame + 1) as f64 / FRAMES as f64).collect() };
        let (first_block, second_block) = (samples(0.5), samples(-0.25));
        first.write_planar(std::slice::from_ref(&first_block));
        second.write_planar(std::slice::from_ref(&second_block));
        worker.lead = Lead::new(RATE, Instant::now() - Duration::from_millis(200));

        worker.pass();

        let output = &worker.output_flows[0];
        let written = output.read_planar((output.write_head() + output.buffer_length - FRAMES) % output.buffer_length, FRAMES);
        for frame in 0..FRAMES {
            // The samples go through the source rings as 32 bits.
            let expected = f64::from(first_block[frame] as f32) + f64::from(second_block[frame] as f32);
            assert_eq!(written[0][frame], expected as f32, "output 1, frame {frame}");
            assert_eq!(written[1][frame], expected as f32, "output 1, second channel, frame {frame}");
        }
        let mut rack = lock(rack());
        for input in 0..2 {
            rack.inputs[input].flow.clear();
            rack.matrix.crosspoints[input][0] = crate::Crosspoint::OFF;
        }
    }
}
