// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The blocks of the worker in a run that is the same each time, with noise in the inputs: each sample, its place and the
//! meters, compared with `tests/golden/recorded-blocks.json` (WardBeckSystems/WBSps.ca-Site-building-tools#64).
//!
//! The test gives the clock (wbs-pass-proof `TestClock`). The changes come while the clock stands still.
//!
//! A meant change of the sound: `WBS_GOLDEN_BLESS=1 cargo test -p wbs-m826 recorded`, then commit the file. The whole
//! recording: `WBS_RECORD_FILE=<file>`.

use super::tests::rack_in_use;
use super::{MatrixClerk, Worker};
use crate::{rack, Rack, INPUTS, REVISION};
use serde_json::{json, Map, Value};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use wbs_pass_proof::{Noise, Recording, TestClock};
use wbs_rackio::block_loop::BlockWorker;
use wbs_rackio::lock;
use wbs_rackio::opener::Opener;

/// The time between two passes, and its frames at 48 kHz.
const STEP: Duration = Duration::from_millis(2);
const STEP_FRAMES: usize = 96;

/// The width of each source of the test, by its number.
const WIDTHS: [usize; 6] = [1, 2, 1, 6, 8, 1];

/// Gives the name of source `source_index`.
fn source_name(source_index: usize) -> String {
    format!("test-matrix-source-{}", source_index + 1)
}

/// Sends one POST /api/matrix body to the rack.
pub(super) fn post(body: Value) {
    let Value::Object(map): Value = body else { panic!("a body is an object") };
    crate::post(&map).expect("the rack takes the body");
}

/// The matrix with its sources, driven by the test.
pub(super) struct Studio {
    pub(super) worker: Worker,
    sources: Vec<Noise>,
    recording: Recording,
    pass: usize,
    /// The time that the passes took.
    times: Vec<Duration>,
}

impl Studio {
    /// Makes the matrix as new, with sources of several widths.
    pub(super) fn new() -> Studio {
        *lock(rack()) = Rack::new();
        REVISION.fetch_add(1, Ordering::AcqRel);
        TestClock::start_again();
        let mut sources: Vec<Noise> = WIDTHS.iter().enumerate().map(|(source_index, width)| Noise::new(&source_name(source_index), *width, 0.05 * (source_index + 1) as f64)).collect();
        sources.iter_mut().for_each(|source| source.write(STEP_FRAMES)); // their places are the clock's
        let worker = Worker::new(TestClock::now, Opener::new(INPUTS));
        Studio { worker, sources, recording: Recording::new("wbs-matrix-out"), pass: 0, times: Vec::new() }
    }

    /// Lets the worker take a change of the flows while the clock stands still.
    pub(super) fn settle(&mut self) {
        for _look in 0..2 {
            self.worker.pass();
            self.look();
        }
        self.worker.pass();
        self.recording.take();
    }

    /// Does one look of the opener thread. Why: the test has no thread, so that each run is the same.
    pub(super) fn look(&self) {
        self.worker.opener.desk().look(TestClock::now(), &mut MatrixClerk);
    }

    /// Moves the clock one step on, and writes each source that `runs`.
    pub(super) fn feed(&mut self, runs: impl Fn(usize) -> bool) {
        TestClock::advance(STEP);
        self.pass += 1;
        for (source_index, source) in self.sources.iter_mut().enumerate() {
            // Each source rests one pass in seven, another one each time, and gives its frames on the next.
            let place = (self.pass + source_index) % 7;
            if runs(source_index) && place != 0 {
                source.write(if place == 1 { 2 * STEP_FRAMES } else { STEP_FRAMES });
            }
        }
    }

    /// Does `passes` recorded passes.
    pub(super) fn run(&mut self, passes: usize, runs: impl Fn(usize) -> bool) {
        for _pass in 0..passes {
            self.feed(&runs);
            let started = Instant::now();
            self.worker.pass();
            self.times.push(started.elapsed());
            self.look();
            self.recording.take();
        }
    }

    /// Patches six inputs onto outputs of each width: levels, delays, a mix-minus return and an input on two places.
    pub(super) fn patch(&self) {
        for number in 1..=WIDTHS.len() {
            post(json!({"in": number, "flow": source_name(number - 1)}));
        }
        post(json!({"in": 16, "flow": source_name(1)}));
        for (number, channels) in [(1, 1), (3, 6), (4, 16)] {
            post(json!({"out": number, "name": format!("FEED {number}"), "channels": channels}));
        }
        for (input, output, level, delay) in [(1, 1, 0.0, 0.0), (2, 1, -6.0, 10.0), (4, 1, -3.0, 0.0), (2, 2, 0.0, 250.0), (3, 2, 3.0, 0.0), (4, 3, 0.0, 1.5), (1, 3, -12.0, 0.0), (5, 4, -1.0, 40.0), (16, 16, 0.0, 1000.0)] {
            post(json!({"xp": [input, output], "on": true, "db": level, "ms": delay}));
        }
        post(json!({"return": 5, "own": 1}));
        post(json!({"return": 5, "excluded": "3"}));
    }

    /// Makes the source `source_index` again, with `channels` channels, as its writer does.
    pub(super) fn make_again(&mut self, source_index: usize, channels: usize) {
        let before = std::mem::replace(&mut self.sources[source_index], Noise::new(&source_name(source_index), channels, 0.2));
        before.flow.close();
        self.sources[source_index].write(STEP_FRAMES); // its place is the clock's before the worker opens it
    }

    /// Changes the inputs and the outputs: another flow, one that is not there, one taken away, a wider output and a
    /// new name.
    pub(super) fn change(&self) {
        post(json!({"in": 1, "flow": source_name(5)}));
        post(json!({"in": 3, "flow": "test-missing"}));
        post(json!({"in": 4, "flow": ""}));
        post(json!({"out": 2, "channels": 4}));
        post(json!({"out": 3, "name": "NEW NAME"}));
    }

    /// Gives the digest of each output flow until now, and the meters, labels and error of GET /api/matrix.
    fn result(&self) -> Value {
        let status = crate::status();
        // As text: no reading of numbers can change it.
        let short = |list: &Value, name: &str| -> Vec<String> { list.as_array().expect("a list").iter().map(|entry| format!("{} {} {} {}", entry["n"], entry[name], entry["channels"], entry["dbfs"])).collect() };
        json!({"flows": self.recording.digests(), "inputs": short(&status["inputs"], "label"), "outputs": short(&status["outputs"], "name"), "returns": status["returns"].to_string(), "error": status["error"]})
    }
}

#[test]
fn the_recorded_blocks_are_the_same() {
    let _alone = rack_in_use();
    let mut results = Map::new();
    let mut studio = Studio::new();
    studio.settle();
    studio.run(30, |_| true); // no input: the wall clock
    studio.patch();
    studio.settle();
    studio.run(700, |_| true); // longer than the longest delay
    results.insert("patched".into(), studio.result());

    // Moves of the controls, then two sources stop: the first is the clock.
    post(json!({"xp": [1, 1], "db": -10.0}));
    post(json!({"xp": [2, 2], "ms": 30.0}));
    post(json!({"xp": [4, 1], "on": false}));
    post(json!({"xp": [3, 4], "on": true}));
    post(json!({"group": [2, 1]}));
    studio.run(200, |_| true);
    studio.run(200, |source_index| source_index != 0 && source_index != 3);
    studio.run(100, |_| true);
    results.insert("moved".into(), studio.result());

    // A flow that its writer makes again, narrower: its delays start again.
    studio.make_again(1, 1);
    studio.settle();
    // No frames are due while the worker looks for the flows: until it knows that a flow is not there, it may take it as
    // silent.
    studio.change();
    studio.settle();
    studio.run(300, |_| true);
    results.insert("rewired".into(), studio.result());

    studio.recording.write_file();
    *lock(rack()) = Rack::new();
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/recorded-blocks.json");
    Recording::check(&golden, &Value::Object(results));
}

/// A flow that its writer makes again comes back after the next look of the opener thread. Until then it is silent and stays
/// the clock, and an output keeps its width until it is made again.
#[test]
fn an_input_and_an_output_that_come_later_leave_no_gap_in_the_others() {
    let _alone = rack_in_use();
    let mut studio = Studio::new();
    studio.patch();
    studio.settle();
    studio.run(100, |_| true);
    assert_eq!(studio.worker.lead.at(), Some(0));
    let written = |output: usize| lock(rack()).outputs[output].flow.as_ref().map(|flow| (flow.channel_count, flow.write_sequence()));
    let before = written(1).expect("output 2 is there");
    studio.make_again(0, 1);
    post(json!({"out": 2, "channels": 4}));
    studio.feed(|_| true);
    studio.worker.pass();
    assert!(studio.worker.inputs[0].reader.is_none() && studio.worker.inputs[0].is_waiting && studio.worker.lead.at() == Some(0), "the flow opens now, and is still the clock");
    assert!(!lock(rack()).opened[0], "the rack knows that it is not open");
    assert_eq!(written(1).map(|(channels, _)| channels), Some(before.0), "the old output is there until the opener thread looks");
    studio.look();
    studio.run(2, |_| true);
    assert!(studio.worker.inputs[0].reader.is_some() && lock(rack()).opened[0] && studio.worker.lead.at() == Some(0));
    assert_eq!(written(1).map(|(channels, _)| channels), Some(4));
    *lock(rack()) = Rack::new();
}

/// The time of one pass with seven inputs. It proves nothing: it prints.
/// `cargo test --release -p wbs-m826 pass_time -- --ignored --nocapture`
#[test]
#[ignore = "a measurement, not a check"]
fn pass_time() {
    let _alone = rack_in_use();
    let mut studio = Studio::new();
    studio.patch();
    studio.settle();
    studio.run(500, |_| true);
    for round in 1..=3 {
        studio.times.clear();
        studio.run(5000, |_| true);
        studio.times.sort();
        let at = |part: f64| studio.times[((studio.times.len() - 1) as f64 * part) as usize];
        println!("round {round}: 5000 passes of 2 milliseconds: mean {:?}, middle {:?}, 99 % {:?}, longest {:?}", studio.times.iter().sum::<Duration>() / 5000, at(0.5), at(0.99), at(1.0));
    }
    *lock(rack()) = Rack::new();
}
