// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The mixing of the M826: 16 inputs × 16 outputs, a crosspoint at each with ON, LEVEL and DELAY.
//!
//! Why a separate file: the mix is pure math on blocks, with no MXL (Media eXchange Layer) and no thread, so the tests
//! run it alone. Used by: lib.rs (the presets), worker.rs (each block).
//!
//! - Each input keeps a ring per channel of RING samples (1.36 seconds at 48 kilohertz): every crosspoint from it reads
//!   the ring at its own DELAY (0 … 1000 milliseconds, to the sample: round(milliseconds · 48), as the M423K).
//! - LEVEL −80 (OFF) … +10 decibels. ON and LEVEL make one gain; a change of it is a straight line over RAMP
//!   (10 milliseconds, the M457 PreMix's ramp); a change of DELAY cross-fades the old read into the new over RAMP. So a
//!   route change never clicks.
//! - Channels: an input of `input_channels` channels into an output of `output_channels`: with more input channels,
//!   input channel k goes to output channel k modulo `output_channels` (a wider input folds down, summed); with fewer,
//!   output channel c takes input channel c modulo `input_channels` (a mono input feeds every channel).
//! - Presets (user's audit, 2026-12-13: "mix-minus feeds for remotes, press feeds"): MIX-MINUS (output n = every input
//!   but input n, at 0 decibels), 1:1 (output n = input n), CLEAR (every crosspoint off). Delays are kept.

/// The number of inputs. Why: the audit's "16 × 16 flows".
pub const INPUTS: usize = 16;
/// The number of outputs.
pub const OUTPUTS: usize = 16;
/// The rate of the matrix, hertz. Why: the outputs are 48 kilohertz flows (as the A566's).
pub const RATE: u32 = 48_000;
/// The longest crosspoint DELAY, milliseconds. Why: the audit's "delay 0 … 1000 ms" (the M423K's range).
pub const LONGEST_DELAY_MILLISECONDS: f64 = 1000.0;
/// The bottom of LEVEL, decibels: OFF. Why: a fader's range, as the A566's OUTPUT.
pub const OFF_DECIBELS: f64 = -80.0;
/// The top of LEVEL, decibels.
pub const TOP_DECIBELS: f64 = 10.0;
/// The length of every gain ramp and delay cross-fade, samples (10 milliseconds). Why: no click on a change.
pub const RAMP: usize = 480;
/// The ring of each input channel, samples (a power of two over 1 second + a block). Why: the longest DELAY reads it.
/// Kept as f32 (the flows' own sample type): 256 kibibytes a channel, 8 mebibytes for sixteen stereo inputs.
const RING: usize = 1 << 16;
/// Keeps a position in the ring.
const MASK: usize = RING - 1;

/// The rings of one input, one for each channel.
pub(crate) type Rings = Vec<Vec<f32>>;

/// Makes silent rings for an input of `width` channels.
pub(crate) fn new_rings(width: usize) -> Rings {
    vec![vec![0.0; RING]; width]
}

/// One crosspoint as set: ON, LEVEL (decibels), DELAY (milliseconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crosspoint {
    /// ON: the input is in the output.
    pub on: bool,
    /// LEVEL, decibels (`OFF_DECIBELS` and below: silent).
    pub decibels: f64,
    /// DELAY, milliseconds.
    pub milliseconds: f64,
}

impl Crosspoint {
    /// Off, 0 decibels, no delay. Why: a new matrix routes nothing.
    pub const OFF: Crosspoint = Crosspoint { on: false, decibels: 0.0, milliseconds: 0.0 };
    /// Gives the gain the crosspoint goes to. Why: ON and LEVEL make one gain that ramps.
    pub fn gain(&self) -> f64 {
        if !self.on || self.decibels <= OFF_DECIBELS { 0.0 } else { 10f64.powf(self.decibels / 20.0) }
    }
    /// Gives the DELAY in samples. Why: the delay is read to the sample.
    pub fn samples(&self) -> usize {
        (self.milliseconds.clamp(0.0, LONGEST_DELAY_MILLISECONDS) * RATE as f64 / 1000.0).round() as usize
    }
}

/// A crosspoint on its way: the gain now and its ramp, the delay now and the one it fades from.
#[derive(Clone, Copy, Debug, Default)]
struct Live {
    gain: f64,
    target: f64,
    step: f64,
    ramp_left: usize,
    delay: usize,
    old_delay: usize,
    fade_left: usize,
    /// Set once: a crosspoint starts at its settings (no ramp from nothing).
    started: bool,
}

impl Live {
    /// Goes to what is set: a new gain starts a ramp, a new delay a cross-fade.
    fn follow(&mut self, set: &Crosspoint) {
        let (target, delay) = (set.gain(), set.samples());
        if !self.started {
            *self = Live { gain: target, target, delay, old_delay: delay, started: true, ..Live::default() };
        }
        if target != self.target {
            self.target = target;
            self.ramp_left = RAMP;
            self.step = (target - self.gain) / RAMP as f64;
        }
        if delay != self.delay {
            self.old_delay = self.delay;
            self.delay = delay;
            self.fade_left = RAMP;
        }
    }

    /// Runs the ramp and the cross-fade over `frame_count` frames with no audio.
    fn pass_by(&mut self, frame_count: usize) {
        let ramped = frame_count.min(self.ramp_left);
        self.ramp_left -= ramped;
        self.gain = if self.ramp_left == 0 { self.target } else { self.gain + self.step * ramped as f64 };
        self.fade_left -= frame_count.min(self.fade_left);
    }

    /// Adds `frame_count` frames of the input in `rings`, from `write_position`, onto the output `destination`.
    fn add(&mut self, rings: &[Vec<f32>], write_position: usize, destination: &mut [Vec<f64>], frame_count: usize) {
        let (input_channels, output_channels) = (rings.len(), destination.len());
        for frame in 0..frame_count {
            if self.ramp_left > 0 {
                self.ramp_left -= 1;
                self.gain = if self.ramp_left == 0 { self.target } else { self.gain + self.step };
            }
            let old_share = self.fade_left as f64 / RAMP as f64;
            self.fade_left = self.fade_left.saturating_sub(1);
            let position = write_position + frame + RING;
            let read = |channel: &[f32]| {
                let new = f64::from(channel[(position - self.delay) & MASK]);
                if old_share > 0.0 { old_share * f64::from(channel[(position - self.old_delay) & MASK]) + (1.0 - old_share) * new } else { new }
            };
            if input_channels >= output_channels {
                for (input_channel, channel) in rings.iter().enumerate() {
                    destination[input_channel % output_channels][frame] += self.gain * read(channel);
                }
            } else {
                for (output_channel, samples) in destination.iter_mut().enumerate() {
                    samples[frame] += self.gain * read(&rings[output_channel % input_channels]);
                }
            }
        }
    }
}

/// The matrix: the crosspoints, their ramps and each input's rings.
pub struct Matrix {
    /// The crosspoints, `crosspoints[input][output]` from 0. Set one at any time: the next block goes to it with no click.
    pub crosspoints: [[Crosspoint; OUTPUTS]; INPUTS],
    /// The mix-minus returns, `returns[output]`: the inputs that the output hears. A return takes the level and the delay
    /// of each crosspoint and never changes them; its ON keys do not count. None: an output as the ON keys say.
    pub returns: [Option<[bool; INPUTS]>; OUTPUTS],
    live: Vec<Live>,
    rings: Vec<Rings>,
    /// The rings that the opener thread made for a flow of another width.
    ready: [Option<Rings>; INPUTS],
    /// The rings that such a flow replaced, for the opener thread to free.
    used: [Option<Rings>; INPUTS],
    write_position: usize,
}

impl Default for Matrix {
    fn default() -> Self {
        Matrix::new()
    }
}

impl Matrix {
    /// Every crosspoint off. Why: lib.rs makes the one matrix of the rack with it.
    pub fn new() -> Matrix {
        Matrix { crosspoints: [[Crosspoint::OFF; OUTPUTS]; INPUTS], returns: [None; OUTPUTS], live: vec![Live::default(); INPUTS * OUTPUTS], rings: vec![Vec::new(); INPUTS], ready: Default::default(), used: Default::default(), write_position: 0 }
    }

    /// Gives a matrix with the same crosspoints and returns, and no ramps and no rings: to look at, not to mix with.
    pub(crate) fn without_sound(&self) -> Matrix {
        Matrix { crosspoints: self.crosspoints, returns: self.returns, live: Vec::new(), rings: Vec::new(), ready: Default::default(), used: Default::default(), write_position: 0 }
    }

    /// Sets a preset: "mixminus", "diagonal" (1:1) or "clear". Why: the PRESET keys; the delays stay.
    ///
    /// MIX-MINUS makes output n the return of input n and keeps the user's levels; 1:1 and CLEAR end every return.
    pub fn preset(&mut self, name: &str) -> Result<(), String> {
        match name {
            "mixminus" => self.returns = std::array::from_fn(|output| Some(std::array::from_fn(|input| input != output))),
            "diagonal" | "clear" => {
                self.returns = [None; OUTPUTS];
                for input in 0..INPUTS {
                    for output in 0..OUTPUTS {
                        let crosspoint = &mut self.crosspoints[input][output];
                        if name == "diagonal" { crosspoint.on = input == output; crosspoint.decibels = 0.0; } else { crosspoint.on = false; }
                    }
                }
            }
            _ => return Err("preset must be mixminus, diagonal or clear".into()),
        }
        Ok(())
    }

    /// Gives the crosspoint as it is mixed: a return says ON, the user says level and delay.
    pub fn effective(&self, input: usize, output: usize) -> Crosspoint {
        let set = self.crosspoints[input][output];
        match &self.returns[output] {
            Some(hears) => Crosspoint { on: hears[input], ..set },
            None => set,
        }
    }

    /// Mixes one block of `frame_count` frames: `inputs[input]` the channels of that input (empty: no input),
    /// `output_widths[output]` the number of channels of that output. Gives each output's channels.
    ///
    /// Why: the tests and the users of the crate call it with made-up blocks. The worker calls `process_into`.
    pub fn process(&mut self, inputs: &[Vec<Vec<f64>>], output_widths: &[usize], frame_count: usize) -> Vec<Vec<Vec<f64>>> {
        let mut mixed: Vec<Vec<Vec<f64>>> = output_widths.iter().map(|&width| vec![vec![0.0; frame_count]; width.max(1)]).collect();
        let arrived: [Option<&[Vec<f64>]>; INPUTS] = std::array::from_fn(|input| inputs.get(input).filter(|channels| !channels.is_empty()).map(Vec::as_slice));
        let mut outputs: Vec<&mut [Vec<f64>]> = mixed.iter_mut().map(Vec::as_mut_slice).collect();
        self.process_into(&arrived, &mut outputs, frame_count);
        mixed
    }

    /// Mixes one block of `frame_count` frames like `process`, and adds it onto the silent channels of `outputs`. An input
    /// is None when it has no flow, and has no channels while its flow is opened again: it is silent then, and its delays
    /// play on. It allocates only the ring of an input whose width changed with no ring made ready (`make_ready`).
    ///
    /// Why: the audio thread keeps its buffers (WardBeckSystems/WBSps.ca-Site-building-tools#64).
    pub(crate) fn process_into<Sample: Copy + Into<f64>>(&mut self, inputs: &[Option<&[Vec<Sample>]>; INPUTS], outputs: &mut [&mut [Vec<f64>]], frame_count: usize) {
        for (input, channels) in inputs.iter().enumerate() {
            if let Some(channels) = channels {
                self.store(input, channels, frame_count);
            }
        }
        for (input, channels) in inputs.iter().enumerate() {
            let has_audio = channels.is_some() && !self.rings[input].is_empty();
            for (output, destination) in outputs.iter_mut().enumerate().take(OUTPUTS) {
                let set = self.effective(input, output);
                let live = &mut self.live[input * OUTPUTS + output];
                live.follow(&set);
                if !has_audio {
                    // No input: the ramps still run (so a source coming back starts where it should).
                    live.pass_by(frame_count);
                } else if live.gain == 0.0 && live.target == 0.0 {
                    live.fade_left -= frame_count.min(live.fade_left);
                } else {
                    live.add(&self.rings[input], self.write_position, destination, frame_count);
                }
            }
        }
        self.write_position = (self.write_position + frame_count) & MASK;
    }

    /// Puts a block of input `input` into its rings, one for each channel, with silence where the block has none.
    fn store<Sample: Copy + Into<f64>>(&mut self, input: usize, channels: &[Vec<Sample>], frame_count: usize) {
        if !channels.is_empty() {
            self.take_ready(input, channels.len());
        }
        for (channel_number, ring) in self.rings[input].iter_mut().enumerate() {
            let channel = channels.get(channel_number);
            for frame in 0..frame_count {
                ring[(self.write_position + frame) & MASK] = channel.and_then(|samples| samples.get(frame)).map_or(0.0, |sample| (*sample).into() as f32);
            }
        }
    }

    /// Gives the rings of input `input` the width `width`: those that were made ready, else new ones. A ring of that width
    /// stays, with its audio.
    fn take_ready(&mut self, input: usize, width: usize) {
        if self.rings[input].len() == width {
            return;
        }
        let ready = self.ready[input].take().filter(|rings| rings.len() == width).unwrap_or_else(|| new_rings(width));
        self.used[input] = Some(std::mem::replace(&mut self.rings[input], ready));
    }

    /// Tells if input `input` needs rings made ready before a flow of `width` channels plays.
    pub(crate) fn needs_rings(&self, input: usize, width: usize) -> bool {
        self.rings[input].len() != width && self.ready[input].as_ref().is_none_or(|rings| rings.len() != width)
    }

    /// Makes `rings` (`new_rings`) ready for input `input`, and gives the ones that they replace.
    ///
    /// Why: the opener thread makes and frees the rings, 256 kibibytes a channel, so that the audio thread does not.
    pub(crate) fn make_ready(&mut self, input: usize, rings: Rings) -> Option<Rings> {
        self.ready[input].replace(rings)
    }

    /// Tells if rings wait for the opener thread to free them.
    pub(crate) fn has_used_rings(&self) -> bool {
        self.used.iter().any(Option::is_some)
    }

    /// Gives the rings that are no longer used, for the opener thread to free.
    pub(crate) fn used_rings(&mut self) -> [Option<Rings>; INPUTS] {
        std::mem::take(&mut self.used)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `frame_count` frames of the inputs (made by `source(input, frame)`, `input_widths[input]` channels; 0 = no
    /// input) through in blocks, the frames counted from `from`.
    fn run(matrix: &mut Matrix, input_widths: &[usize; INPUTS], output_widths: &[usize; OUTPUTS], frame_count: usize, block: usize, source: impl Fn(usize, usize) -> f64, from: usize) -> Vec<Vec<Vec<f64>>> {
        let mut all: Vec<Vec<Vec<f64>>> = output_widths.iter().map(|&width| vec![Vec::new(); width]).collect();
        let mut done = 0;
        while done < frame_count {
            let block_length = block.min(frame_count - done);
            let inputs: Vec<Vec<Vec<f64>>> = (0..INPUTS).map(|input| (0..input_widths[input]).map(|_| (0..block_length).map(|frame| source(input, from + done + frame)).collect()).collect()).collect();
            let mixed = matrix.process(&inputs, output_widths, block_length);
            for (all_output, output) in all.iter_mut().zip(mixed) {
                for (all_channel, channel) in all_output.iter_mut().zip(output) {
                    all_channel.extend(channel);
                }
            }
            done += block_length;
        }
        all
    }
    fn mono(input: usize) -> [usize; INPUTS] {
        let mut widths = [0; INPUTS];
        widths[input] = 1;
        widths
    }

    #[test]
    fn a_crosspoint_at_minus_6_decibels_and_10_milliseconds_puts_the_impulse_on_its_sample() {
        // Golden: input 3 → output 5 ON at −6 decibels, 10 milliseconds: the impulse comes out on sample 480 at 0.501187
        // (10^(−6/20)), nothing anywhere else on any output; blocks of 100 (the impulse crosses a block edge).
        let mut matrix = Matrix::new();
        matrix.crosspoints[2][4] = Crosspoint { on: true, decibels: -6.0, milliseconds: 10.0 };
        let mixed = run(&mut matrix, &mono(2), &[1; OUTPUTS], 1000, 100, |_, frame| if frame == 0 { 1.0 } else { 0.0 }, 0);
        assert!((mixed[4][0][480] - 10f64.powf(-6.0 / 20.0)).abs() < 1e-12);
        assert_eq!(mixed[4][0][480], 10f64.powf(-0.3));
        for (output, channels) in mixed.iter().enumerate() {
            for (frame, &sample) in channels[0].iter().enumerate() {
                if (output, frame) != (4, 480) {
                    assert_eq!(sample, 0.0, "output {} sample {frame}", output + 1);
                }
            }
        }
    }

    #[test]
    fn route_changes_are_click_free() {
        // DC (direct current) 1.0 on input 1, ON to output 1 at 0 decibels; OFF: a straight line to 0 over 480 samples,
        // no step bigger.
        let mut matrix = Matrix::new();
        matrix.crosspoints[0][0] = Crosspoint { on: true, decibels: 0.0, milliseconds: 0.0 };
        run(&mut matrix, &mono(0), &[1; OUTPUTS], 960, 256, |_, _| 1.0, 0);
        matrix.crosspoints[0][0].on = false;
        let mixed = run(&mut matrix, &mono(0), &[1; OUTPUTS], 960, 256, |_, _| 1.0, 0);
        let faded = &mixed[0][0];
        let worst = faded.windows(2).map(|pair| (pair[0] - pair[1]).abs()).fold(0.0, f64::max);
        assert!(worst <= 1.0 / 480.0 + 1e-12, "worst step {worst}");
        assert_eq!(faded[479], 0.0);
        // A DELAY change on a 100 hertz sine: cross-faded, no sample-to-sample jump beyond the sine's own plus the fade's.
        let mut matrix = Matrix::new();
        matrix.crosspoints[0][0] = Crosspoint { on: true, decibels: 0.0, milliseconds: 0.0 };
        let sine = |_: usize, frame: usize| (2.0 * std::f64::consts::PI * 100.0 * frame as f64 / RATE as f64).sin();
        run(&mut matrix, &mono(0), &[1; OUTPUTS], 4800, 256, sine, 0);
        matrix.crosspoints[0][0].milliseconds = 7.3;
        let mixed = run(&mut matrix, &mono(0), &[1; OUTPUTS], 4800, 256, sine, 4800);
        let natural = 2.0 * std::f64::consts::PI * 100.0 / RATE as f64;
        let worst = mixed[0][0].windows(2).map(|pair| (pair[0] - pair[1]).abs()).fold(0.0, f64::max);
        assert!(worst <= natural + 2.0 / RAMP as f64, "worst step {worst}");
        // after the fade: exactly the input 7.3 milliseconds (350 samples) late
        let late = |frame: usize| sine(0, 4800 + frame - 350);
        assert!((mixed[0][0][1000] - late(1000)).abs() < 1e-6, "the f32 ring: to its precision");
    }

    #[test]
    fn mix_minus_gives_each_output_all_but_its_own_input() {
        // Golden: inputs 1 … 4 at DC (direct current) 1, 2, 4, 8 (the rest none); MIX-MINUS: output 1 = 2 + 4 + 8 = 14,
        // output 2 = 13, output 3 = 11, output 4 = 7, output 5 = 15 (all four).
        let mut matrix = Matrix::new();
        matrix.preset("mixminus").unwrap();
        let mut widths = [0; INPUTS];
        widths[..4].fill(1);
        let mixed = run(&mut matrix, &widths, &[1; OUTPUTS], 256, 256, |input, _| (1u32 << input) as f64, 0);
        let got: Vec<f64> = (0..5).map(|output| mixed[output][0][100]).collect();
        assert_eq!(got, [14.0, 13.0, 11.0, 7.0, 15.0]);
        matrix.preset("diagonal").unwrap();
        assert!(matrix.crosspoints[3][3].on && !matrix.crosspoints[3][4].on);
        assert!(matrix.preset("other").is_err());
    }

    #[test]
    fn channels_fold_and_spread() {
        // A stereo input into a mono output sums left + right; a mono input into a stereo output feeds both.
        let mut matrix = Matrix::new();
        matrix.crosspoints[0][0] = Crosspoint { on: true, decibels: 0.0, milliseconds: 0.0 };
        matrix.crosspoints[1][1] = Crosspoint { on: true, decibels: 0.0, milliseconds: 0.0 };
        let mut output_widths = [1; OUTPUTS];
        output_widths[1] = 2;
        let mut inputs: Vec<Vec<Vec<f64>>> = vec![Vec::new(); INPUTS];
        inputs[0] = vec![vec![0.25; 8], vec![0.5; 8]];
        inputs[1] = vec![vec![0.3; 8]];
        let mixed = matrix.process(&inputs, &output_widths, 8);
        assert_eq!(mixed[0][0][3], 0.75);
        assert!((mixed[1][0][3] - 0.3).abs() < 1e-7 && (mixed[1][1][3] - 0.3).abs() < 1e-7, "a mono input feeds both sides");
    }
    #[test]
    fn the_delays_play_on_while_a_flow_opens_again() {
        let mut matrix = Matrix::new();
        matrix.crosspoints[0][0] = Crosspoint { on: true, decibels: 0.0, milliseconds: 10.0 };
        let mut pass = |block: Option<&[Vec<f32>]>| {
            let (mut inputs, mut output) = ([None; INPUTS], vec![vec![0.0; 480]]);
            inputs[0] = block;
            matrix.process_into(&inputs, &mut [&mut output], 480);
            (output[0][0], output[0][479])
        };
        assert_eq!(pass(Some(&[vec![0.5; 480]])), (0.0, 0.0));
        assert_eq!(pass(Some(&[])), (0.5, 0.5), "the block of 10 milliseconds ago, while the flow opens");
        assert_eq!(pass(Some(&[])), (0.0, 0.0), "then silence");
        pass(Some(&[vec![0.5; 480]]));
        assert_eq!(pass(None), (0.0, 0.0), "an input with no flow has no delays");
    }

    #[test]
    fn the_rings_that_were_made_ready_are_taken_and_the_old_ones_are_given_back() {
        let mut matrix = Matrix::new();
        assert!(matrix.needs_rings(0, 2));
        assert!(matrix.make_ready(0, new_rings(2)).is_none());
        assert!(!matrix.needs_rings(0, 2) && matrix.needs_rings(0, 3));
        let (mut inputs, block) = ([None; INPUTS], vec![vec![0.5f32; 480]; 2]);
        inputs[0] = Some(&block[..]);
        matrix.process_into(&inputs, &mut [], 480);
        assert_eq!(matrix.rings[0].len(), 2);
        assert!(matrix.has_used_rings() && matrix.ready[0].is_none());
        assert!(matrix.used_rings()[0].is_some() && !matrix.has_used_rings());
    }
}
