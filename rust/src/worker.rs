// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The thread of the M826: it reads the sixteen inputs, mixes them through the matrix and writes the sixteen outputs.
//!
//! Why a separate file: lib.rs holds the state and the API (Application Programming Interface); this file is the loop
//! (the A566's worker, every channel of each input instead of the first, and outputs of the user's width and name). The
//! opener thread (wbs_rackio opener.rs, clerk.rs) opens and closes the inputs and makes the outputs, and each buffer stays
//! from pass to pass, so that a pass opens no file and allocates nothing
//! (WardBeckSystems/WBSps.ca-Site-building-tools#64; allocation_tests.rs is the proof).

use crate::clerk::{make_outputs, MatrixClerk};
use crate::{rack, INPUTS, MOST_OUTPUT_CHANNELS, OUTPUTS, RATE, REVISION};
use std::time::{Duration, Instant};
use wbs_rackio::block_loop::{self, BlockWorker, Seen};
use wbs_rackio::lead::Lead;
use wbs_rackio::opener::Opener;
use wbs_rackio::pace::{loud, loud64, Pace, MIXER_REST};
use wbs_rackio::{hold_peak, lock, real_time, Buffers, HeldReader, MAXIMUM_BLOCK};

/// One input of the worker. The opener has the name of its flow.
#[derive(Default)]
struct In {
    reader: Option<HeldReader>,
    /// The opener thread opens the flow now.
    is_waiting: bool,
}

impl In {
    /// Gives the frames ready (at most MAXIMUM_BLOCK: a late reader skips ahead), or None when no flow is open. A flow that
    /// opens now counts as an open one with no frames, so that it stays the clock. Why: `frames` takes the clock from these.
    fn available(&mut self) -> Option<usize> {
        match &mut self.reader {
            Some(reader) => Some(reader.available().unwrap_or(0)),
            None => self.is_waiting.then_some(0),
        }
    }
    /// Takes `frame_count` frames of every channel (padded with silence when the input has fewer): None with no flow, no
    /// channels while the flow opens. Why: one block for the mix. A read of a flow that its writer made again would make
    /// its old files again, so the check comes immediately before the read.
    fn take(&mut self, frame_count: usize) -> Option<&[Vec<f32>]> {
        match &mut self.reader {
            Some(reader) if !reader.is_let_go() => {
                let ready = reader.available().unwrap_or(0).min(frame_count);
                Some(reader.read(ready, frame_count))
            }
            Some(_) => None,
            None => self.is_waiting.then_some(&[]),
        }
    }
}

/// Gives the frames to mix now (0: wait): an input that gives frames in real time is the clock, else the wall clock
/// (wbs_rackio lead.rs).
///
/// Why: the first open input was the clock. When it was fed by the matrix's own output, the mixer waited for itself for good
/// (Ward-Beck-Audio-Tap#52).
fn frames(inputs: &mut [In], lead: &mut Lead, now: Instant) -> usize {
    let ready: [Option<usize>; INPUTS] = std::array::from_fn(|number| inputs.get_mut(number).and_then(In::available));
    let was = lead.at();
    let frame_count = lead.frames(&ready, MAXIMUM_BLOCK, now);
    if let Some(leader) = lead.at().filter(|_| lead.at() != was) {
        // What waited in the input while it was not the clock is old audio.
        if let Some(reader) = &mut inputs[leader].reader {
            reader.keep(frame_count);
        }
    }
    frame_count
}

/// What the worker thread keeps from one pass to the next.
///
/// Why: `pass` (wbs_rackio `BlockWorker`) does one block and comes back, so a test can drive the mix one pass at a time.
struct Worker {
    /// The time now. A test gives its own.
    now: fn() -> Instant,
    seen_revision: Seen,
    inputs: Vec<In>,
    /// The thread that opens and closes the inputs, one place for each, and makes the outputs.
    opener: Opener,
    /// Which inputs are open, as the rack was told (None: not told since a change of the settings).
    told: Option<[bool; INPUTS]>,
    lead: Lead,
    /// The pace: 2 milliseconds (5 milliseconds on the wall clock) while sound comes in or goes out, 20 milliseconds once
    /// all was silent for 4 seconds (Ward-Beck-Audio-Tap#38). Why: with nothing routed the matrix mixed silence 200 times
    /// a second.
    pace: Pace,
    /// The block of each output.
    mixed: [Buffers<f64>; OUTPUTS],
}

impl Worker {
    /// Makes the worker with no input open yet, and the sixteen outputs.
    fn new(now: fn() -> Instant, opener: Opener) -> Worker {
        make_outputs();
        Worker {
            now,
            seen_revision: Seen::new(),
            inputs: (0..INPUTS).map(|_| In::default()).collect(),
            opener,
            told: None,
            lead: Lead::new(RATE, now()),
            pace: Pace::new(now(), Duration::from_millis(2), MIXER_REST),
            mixed: std::array::from_fn(|_| Buffers::new(MOST_OUTPUT_CHANNELS)),
        }
    }

    /// After a change by the user (a new revision): asks for the flows that the inputs have now, and for the outputs of
    /// another name or width.
    fn follow_settings(&mut self) {
        if !self.seen_revision.changed(&REVISION) {
            return;
        }
        let now = (self.now)();
        self.pace.wake(now); // a change by the user runs at the short pace at once
        self.told = None;
        for (number, (input, setting)) in self.inputs.iter_mut().zip(&lock(rack()).inputs).enumerate() {
            if self.opener.source(number) != setting.flow {
                if let Some(reader) = input.reader.take() {
                    self.opener.give_back(reader);
                }
                self.opener.want(number, &setting.flow, now);
            }
        }
        self.opener.ask(); // the outputs and the error text follow the settings
    }

    /// Gives the readers of the flows that were made again back, and asks for the new ones.
    fn release_replaced(&mut self) {
        let now = (self.now)();
        for (number, input) in self.inputs.iter_mut().enumerate() {
            if let Some(reader) = input.reader.take_if(|reader| reader.is_let_go()) {
                self.opener.again(number, reader, now);
            }
        }
    }

    /// Takes the inputs that were opened since the last pass, each from its head.
    fn take_opened(&mut self) {
        let Worker { opener, inputs, now, .. } = self;
        opener.meet(|number, reader| inputs[number].reader.replace(reader));
        let now = now();
        for (number, input) in inputs.iter_mut().enumerate() {
            input.is_waiting = input.reader.is_none() && opener.is_waiting(number, now);
        }
    }

    /// Says which inputs have a reader, when that changed. Why: the return of an own input that is missing lights its tally.
    fn tell_opened(&mut self) {
        let opened = std::array::from_fn(|number| self.inputs[number].reader.is_some());
        if self.told != Some(opened) {
            lock(rack()).opened = opened;
            self.told = Some(opened);
        }
    }

    /// Reads one block of each input, puts them through the matrix, sets the meters and writes the outputs, all under one
    /// lock. Gives true when an input or an output carries sound.
    ///
    /// Why the outputs too: the opener thread takes a flow out under the lock before it closes the flow (clerk.rs).
    fn mix(&mut self, frame_count: usize) -> bool {
        let Worker { inputs, mixed, opener, .. } = self;
        let mut inputs = inputs.iter_mut();
        let blocks: [Option<&[Vec<f32>]>; INPUTS] = std::array::from_fn(|_| inputs.next().and_then(|input| input.take(frame_count)));
        let mut rack = lock(rack());
        for (state, block) in rack.inputs.iter_mut().zip(blocks) {
            meter_input(&mut state.peak, block, frame_count);
        }
        // Until the opener thread has made an output again at its new width, it goes on at the old one.
        let widths: [usize; OUTPUTS] = std::array::from_fn(|output| rack.outputs[output].flow.as_ref().map_or(rack.outputs[output].channels, |flow| flow.channel_count));
        let mut buffers = mixed.iter_mut().zip(widths);
        let mut outputs: [&mut [Vec<f64>]; OUTPUTS] = std::array::from_fn(|_| buffers.next().map_or(&mut [][..], |(buffer, width)| buffer.silent(width, frame_count)));
        rack.matrix.process_into(&blocks, &mut outputs, frame_count);
        if rack.matrix.has_used_rings() {
            opener.ask();
        }
        for (state, block) in rack.outputs.iter_mut().zip(&outputs) {
            state.peak.resize(block.len(), 0.0);
            for (held_peak, channel) in state.peak.iter_mut().zip(block.iter()) {
                hold_peak(held_peak, channel.iter().map(|sample| *sample as f32), frame_count, RATE);
            }
            if let Some(flow) = &state.flow {
                wbs_mxl::write_planar(flow, block);
            }
        }
        blocks.iter().flatten().any(|block| loud(block)) || outputs.iter().any(|block| loud64(block))
    }
}

/// Holds the peaks of an input: none with no flow, a silent block while the flow opens.
fn meter_input(peaks: &mut Vec<f32>, block: Option<&[Vec<f32>]>, frame_count: usize) {
    match block {
        None => peaks.clear(),
        Some([]) => peaks.iter_mut().for_each(|held_peak| hold_peak(held_peak, std::iter::empty(), frame_count, RATE)),
        Some(channels) => wbs_rackio::peaks(channels, peaks),
    }
}

impl BlockWorker for Worker {
    /// Follows the settings, gives the flows that were made again back, and takes what was opened.
    fn rewire(&mut self) {
        self.follow_settings();
        self.release_replaced();
        self.take_opened();
        self.tell_opened();
    }

    /// Mixes the block that is due through the matrix and writes the outputs. Gives the time to wait before the next
    /// pass.
    fn mix_block(&mut self) -> Duration {
        let frame_count = frames(&mut self.inputs, &mut self.lead, (self.now)());
        if frame_count == 0 {
            return block_loop::wait_without_a_block(&self.pace);
        }
        let heard = self.mix(frame_count);
        // On the wall clock (no input runs) a pass each 5 milliseconds is enough.
        // Sound in or out keeps the short pace; at rest one pass each 20 milliseconds.
        let wait = self.pace.after(heard, (self.now)());
        if wait == MIXER_REST || self.lead.at().is_some() { wait } else { Duration::from_millis(5) }
    }
}

/// Runs the matrix on this thread for ever: each pass takes a block at the pace of an input that runs in real time (or of
/// the wall clock, `frames`), mixes it and writes every output.
///
/// Why: plugin.rs starts it once the MXL (Media eXchange Layer) engine is up. The two steps are those of wbs_rackio
/// `BlockWorker`; the loop is not `block_loop::run`, which would give this thread real-time priority, and the matrix runs
/// at ordinary priority. It is an audio thread all the same: wbs_mxl leaves its file work to another thread.
pub(crate) fn worker() {
    let mut worker = Worker::new(Instant::now, Opener::start("matrix-open", INPUTS, MatrixClerk));
    real_time::declare_audio_thread();
    loop {
        let wait = worker.pass();
        std::thread::sleep(wait);
    }
}

/// The recorded blocks of a run.
#[cfg(test)]
#[path = "recording_tests.rs"]
mod recording_tests;

/// The proof that a warm pass allocates nothing and opens no file.
#[cfg(test)]
#[path = "allocation_tests.rs"]
mod allocation_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex, MutexGuard};
    use wbs_mxl::{engine, MxlFlow};
    use wbs_rackio::Reader;

    /// Keeps the one rack and its output flows for one test at a time.
    pub(super) fn rack_in_use() -> MutexGuard<'static, ()> {
        static IN_USE: Mutex<()> = Mutex::new(());
        lock(&IN_USE)
    }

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
        let mut inputs: Vec<In> = [&output, &source].iter().map(|flow| In { reader: HeldReader::new(Reader::Own((*flow).clone())), is_waiting: false }).collect();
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
                input.take(frame_count);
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
        let _alone = rack_in_use();
        *lock(rack()) = crate::Rack::new();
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
        let mut worker = Worker::new(Instant::now, Opener::new(INPUTS));
        let output = lock(rack()).outputs[0].flow.clone().expect("the worker makes the outputs");
        output.birth();
        output.set_clock_locked(false);
        // A clock from the future gives no frames: the first passes only ask for the inputs and take them.
        worker.lead = Lead::new(RATE, Instant::now() + Duration::from_secs(60));
        worker.pass();
        worker.opener.desk().look(Instant::now(), &mut MatrixClerk);
        worker.pass();
        let samples = |scale: f64| -> Vec<f64> { (0..FRAMES).map(|frame| scale * (frame + 1) as f64 / FRAMES as f64).collect() };
        let (first_block, second_block) = (samples(0.5), samples(-0.25));
        first.write_planar(std::slice::from_ref(&first_block));
        second.write_planar(std::slice::from_ref(&second_block));
        worker.lead = Lead::new(RATE, Instant::now() - Duration::from_millis(200));

        worker.pass();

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
