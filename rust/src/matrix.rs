// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The mixing of the M826: 16 inputs × 16 outputs, a crosspoint at each with ON, LEVEL and DELAY.
//!
//! Why a separate file: the mix is pure math on blocks, with no MXL and no thread, so the tests run it alone. Used by:
//! lib.rs (the presets), worker.rs (each block).
//!
//! - Each input keeps a ring per channel of RING samples (1.36 s at 48 kHz): every crosspoint from it reads the ring at
//!   its own DELAY (0 … 1000 ms, to the sample: round(ms · 48), as the DLY-1K).
//! - LEVEL −80 (OFF) … +10 dB. ON and LEVEL make one gain; a change of it is a straight line over RAMP (10 ms, the M457
//!   PreMix's ramp); a change of DELAY cross-fades the old read into the new over RAMP. So a route change never clicks.
//! - Channels: an input of `ci` channels into an output of `co`: with ci ≥ co, input channel k goes to output channel
//!   k mod co (a wider input folds down, summed); with ci < co, output channel c takes input channel c mod ci (a mono
//!   input feeds every channel).
//! - Presets (user's audit, 2026-12-13: "mix-minus feeds for remotes, press feeds"): MIX-MINUS (output n = every input
//!   but input n, at 0 dB), 1:1 (output n = input n), CLEAR (every crosspoint off). Delays are kept.

/// The number of inputs. Why: the audit's "16 × 16 flows".
pub const INS: usize = 16;
/// The number of outputs.
pub const OUTS: usize = 16;
/// The rate of the matrix, Hz. Why: the outputs are 48 kHz flows (as the A566's).
pub const RATE: u32 = 48_000;
/// The longest crosspoint DELAY, ms. Why: the audit's "delay 0 … 1000 ms" (the DLY-1K's range).
pub const MAX_MS: f64 = 1000.0;
/// The bottom of LEVEL, dB: OFF. Why: a fader's range, as the A566's OUTPUT.
pub const OFF_DB: f64 = -80.0;
/// The top of LEVEL, dB.
pub const MAX_DB: f64 = 10.0;
/// The length of every gain ramp and delay cross-fade, samples (10 ms). Why: no click on a change.
pub const RAMP: usize = 480;
/// The ring of each input channel, samples (a power of two over 1 s + a block). Why: the longest DELAY reads it.
/// Kept as f32 (the flows' own sample type): 256 kB a channel, 8 MB for sixteen stereo inputs.
const RING: usize = 1 << 16;

/// One crosspoint as set: ON, LEVEL (dB), DELAY (ms).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Xp {
    /// ON: the input is in the output.
    pub on: bool,
    /// LEVEL, dB (`OFF_DB` and below: silent).
    pub db: f64,
    /// DELAY, ms.
    pub ms: f64,
}

impl Xp {
    /// Off, 0 dB, no delay. Why: a new matrix routes nothing.
    pub const OFF: Xp = Xp { on: false, db: 0.0, ms: 0.0 };
    /// Gives the gain the crosspoint goes to. Why: ON and LEVEL make one gain that ramps.
    pub fn gain(&self) -> f64 {
        if !self.on || self.db <= OFF_DB { 0.0 } else { 10f64.powf(self.db / 20.0) }
    }
    /// Gives the DELAY in samples. Why: the delay is read to the sample.
    pub fn samples(&self) -> usize {
        (self.ms.clamp(0.0, MAX_MS) * RATE as f64 / 1000.0).round() as usize
    }
}

/// A crosspoint on its way: the gain now and its ramp, the delay now and the one it fades from.
#[derive(Clone, Copy, Debug, Default)]
struct Live {
    g: f64,
    to: f64,
    inc: f64,
    left: usize,
    d: usize,
    d_old: usize,
    x_left: usize,
    /// Set once: a crosspoint starts at its settings (no ramp from nothing).
    started: bool,
}

/// The matrix: the crosspoints, their ramps and each input's rings.
pub struct Matrix {
    /// The crosspoints, `xp[input][output]` from 0. Set one at any time: the next block goes to it with no click.
    pub xp: [[Xp; OUTS]; INS],
    live: Vec<Live>,
    rings: Vec<Vec<Vec<f32>>>,
    w: usize,
}

impl Default for Matrix {
    fn default() -> Self {
        Matrix::new()
    }
}

impl Matrix {
    /// Every crosspoint off. Why: lib.rs makes the one matrix of the rack with it.
    pub fn new() -> Matrix {
        Matrix { xp: [[Xp::OFF; OUTS]; INS], live: vec![Live::default(); INS * OUTS], rings: vec![Vec::new(); INS], w: 0 }
    }

    /// Sets a preset: "mixminus", "diagonal" (1:1) or "clear". Why: the PRESET keys; the delays stay.
    pub fn preset(&mut self, name: &str) -> Result<(), String> {
        for i in 0..INS {
            for o in 0..OUTS {
                let x = &mut self.xp[i][o];
                match name {
                    "mixminus" => { x.on = i != o; x.db = 0.0; }
                    "diagonal" => { x.on = i == o; x.db = 0.0; }
                    "clear" => x.on = false,
                    _ => return Err("preset must be mixminus, diagonal or clear".into()),
                }
            }
        }
        Ok(())
    }

    /// Mixes one block of `n` frames: `ins[i]` the channels of input i (empty: no input), `out_ch[o]` the channels of
    /// output o. Gives each output's channels.
    ///
    /// Why: the worker calls it for each block; the tests call it with made-up blocks.
    pub fn process(&mut self, ins: &[Vec<Vec<f64>>], out_ch: &[usize], n: usize) -> Vec<Vec<Vec<f64>>> {
        let mut out: Vec<Vec<Vec<f64>>> = out_ch.iter().map(|&c| vec![vec![0.0; n]; c.max(1)]).collect();
        let mask = RING - 1;
        // Each input into its rings (a ring per channel, made when the width changes).
        for (i, x) in ins.iter().enumerate().take(INS) {
            if x.is_empty() {
                continue;
            }
            if self.rings[i].len() != x.len() {
                self.rings[i] = vec![vec![0.0; RING]; x.len()];
            }
            for (ring, ch) in self.rings[i].iter_mut().zip(x) {
                for t in 0..n {
                    ring[(self.w + t) & mask] = ch.get(t).copied().unwrap_or(0.0) as f32;
                }
            }
        }
        for i in 0..INS {
            let ci = if ins.get(i).is_some_and(|x| !x.is_empty()) { self.rings[i].len() } else { 0 };
            for (o, dst) in out.iter_mut().enumerate().take(OUTS) {
                let set = self.xp[i][o];
                let lv = &mut self.live[i * OUTS + o];
                let (to, d) = (set.gain(), set.samples());
                if !lv.started {
                    *lv = Live { g: to, to, d, d_old: d, started: true, ..Live::default() };
                }
                if to != lv.to {
                    lv.to = to;
                    lv.left = RAMP;
                    lv.inc = (to - lv.g) / RAMP as f64;
                }
                if d != lv.d {
                    lv.d_old = lv.d;
                    lv.d = d;
                    lv.x_left = RAMP;
                }
                if ci == 0 {
                    // No input: the ramps still run (so a source coming back starts where it should).
                    let k = n.min(lv.left);
                    lv.left -= k;
                    lv.g = if lv.left == 0 { lv.to } else { lv.g + lv.inc * k as f64 };
                    lv.x_left -= n.min(lv.x_left);
                    continue;
                }
                if lv.g == 0.0 && lv.to == 0.0 {
                    lv.x_left -= n.min(lv.x_left);
                    continue;
                }
                let co = dst.len();
                let ring = &self.rings[i];
                for t in 0..n {
                    if lv.left > 0 {
                        lv.left -= 1;
                        lv.g = if lv.left == 0 { lv.to } else { lv.g + lv.inc };
                    }
                    let a = lv.x_left as f64 / RAMP as f64;
                    if lv.x_left > 0 {
                        lv.x_left -= 1;
                    }
                    let at = self.w + t + RING;
                    let read = |ch: &Vec<f32>| {
                        let new = f64::from(ch[(at - lv.d) & mask]);
                        if a > 0.0 { a * f64::from(ch[(at - lv.d_old) & mask]) + (1.0 - a) * new } else { new }
                    };
                    if ci >= co {
                        for (k, ch) in ring.iter().enumerate() {
                            dst[k % co][t] += lv.g * read(ch);
                        }
                    } else {
                        for (c, d) in dst.iter_mut().enumerate() {
                            d[t] += lv.g * read(&ring[c % ci]);
                        }
                    }
                }
            }
        }
        self.w = (self.w + n) & mask;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `secs` of the inputs (made by `src(i, t)`, `chans[i]` channels; 0 = no input) through in blocks.
    fn run(m: &mut Matrix, chans: &[usize; INS], out_ch: &[usize; OUTS], n: usize, block: usize, src: impl Fn(usize, usize) -> f64, from: usize) -> Vec<Vec<Vec<f64>>> {
        let mut all: Vec<Vec<Vec<f64>>> = out_ch.iter().map(|&c| vec![Vec::new(); c]).collect();
        let mut t0 = 0;
        while t0 < n {
            let b = block.min(n - t0);
            let ins: Vec<Vec<Vec<f64>>> = (0..INS).map(|i| (0..chans[i]).map(|_| (0..b).map(|t| src(i, from + t0 + t)).collect()).collect()).collect();
            let o = m.process(&ins, out_ch, b);
            for (a, x) in all.iter_mut().zip(o) {
                for (ac, xc) in a.iter_mut().zip(x) {
                    ac.extend(xc);
                }
            }
            t0 += b;
        }
        all
    }
    fn mono(i: usize) -> [usize; INS] {
        let mut c = [0; INS];
        c[i] = 1;
        c
    }

    #[test]
    fn a_crosspoint_at_minus_6_db_and_10_ms_puts_the_impulse_on_its_sample() {
        // Golden: input 3 → output 5 ON at −6 dB, 10 ms: the impulse comes out on sample 480 at 0.501187 (10^(−6/20)),
        // nothing anywhere else on any output; blocks of 100 (the impulse crosses a block edge).
        let mut m = Matrix::new();
        m.xp[2][4] = Xp { on: true, db: -6.0, ms: 10.0 };
        let o = run(&mut m, &mono(2), &[1; OUTS], 1000, 100, |_, t| if t == 0 { 1.0 } else { 0.0 }, 0);
        assert!((o[4][0][480] - 10f64.powf(-6.0 / 20.0)).abs() < 1e-12);
        assert_eq!(o[4][0][480], 10f64.powf(-0.3));
        for (k, out) in o.iter().enumerate() {
            for (t, &v) in out[0].iter().enumerate() {
                if (k, t) != (4, 480) {
                    assert_eq!(v, 0.0, "output {} sample {t}", k + 1);
                }
            }
        }
    }

    #[test]
    fn route_changes_are_click_free() {
        // DC 1.0 on input 1, ON to output 1 at 0 dB; OFF: a straight line to 0 over 480 samples, no step bigger.
        let mut m = Matrix::new();
        m.xp[0][0] = Xp { on: true, db: 0.0, ms: 0.0 };
        run(&mut m, &mono(0), &[1; OUTS], 960, 256, |_, _| 1.0, 0);
        m.xp[0][0].on = false;
        let o = run(&mut m, &mono(0), &[1; OUTS], 960, 256, |_, _| 1.0, 0);
        let y = &o[0][0];
        let worst = y.windows(2).map(|w| (w[0] - w[1]).abs()).fold(0.0, f64::max);
        assert!(worst <= 1.0 / 480.0 + 1e-12, "worst step {worst}");
        assert_eq!(y[479], 0.0);
        // A DELAY change on a 100 Hz sine: cross-faded, no sample-to-sample jump beyond the sine's own plus the fade's.
        let mut m = Matrix::new();
        m.xp[0][0] = Xp { on: true, db: 0.0, ms: 0.0 };
        let sine = |_: usize, t: usize| (2.0 * std::f64::consts::PI * 100.0 * t as f64 / RATE as f64).sin();
        run(&mut m, &mono(0), &[1; OUTS], 4800, 256, sine, 0);
        m.xp[0][0].ms = 7.3;
        let o = run(&mut m, &mono(0), &[1; OUTS], 4800, 256, sine, 4800);
        let natural = 2.0 * std::f64::consts::PI * 100.0 / RATE as f64;
        let worst = o[0][0].windows(2).map(|w| (w[0] - w[1]).abs()).fold(0.0, f64::max);
        assert!(worst <= natural + 2.0 / RAMP as f64, "worst step {worst}");
        // after the fade: exactly the input 7.3 ms (350 samples) late
        let late = |t: usize| sine(0, 4800 + t - 350);
        assert!((o[0][0][1000] - late(1000)).abs() < 1e-6, "the f32 ring: to its precision");
    }

    #[test]
    fn mix_minus_gives_each_output_all_but_its_own_input() {
        // Golden: inputs 1 … 4 at DC 1, 2, 4, 8 (the rest none); MIX-MINUS: output 1 = 2 + 4 + 8 = 14, output 2 = 13,
        // output 3 = 11, output 4 = 7, output 5 = 15 (all four).
        let mut m = Matrix::new();
        m.preset("mixminus").unwrap();
        let mut ch = [0; INS];
        ch[..4].fill(1);
        let o = run(&mut m, &ch, &[1; OUTS], 256, 256, |i, _| (1u32 << i) as f64, 0);
        let got: Vec<f64> = (0..5).map(|k| o[k][0][100]).collect();
        assert_eq!(got, [14.0, 13.0, 11.0, 7.0, 15.0]);
        m.preset("diagonal").unwrap();
        assert!(m.xp[3][3].on && !m.xp[3][4].on);
        assert!(m.preset("other").is_err());
    }

    #[test]
    fn channels_fold_and_spread() {
        // A stereo input into a mono output sums L + R; a mono input into a stereo output feeds both.
        let mut m = Matrix::new();
        m.xp[0][0] = Xp { on: true, db: 0.0, ms: 0.0 };
        m.xp[1][1] = Xp { on: true, db: 0.0, ms: 0.0 };
        let mut oc = [1; OUTS];
        oc[1] = 2;
        let mut ins: Vec<Vec<Vec<f64>>> = vec![Vec::new(); INS];
        ins[0] = vec![vec![0.25; 8], vec![0.5; 8]];
        ins[1] = vec![vec![0.3; 8]];
        let o = m.process(&ins, &oc, 8);
        assert_eq!(o[0][0][3], 0.75);
        assert!((o[1][0][3] - 0.3).abs() < 1e-7 && (o[1][1][3] - 0.3).abs() < 1e-7, "a mono input feeds both sides");
    }
}
