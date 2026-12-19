// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The thread of the M826: it reads the sixteen inputs, mixes them through the matrix and writes the sixteen outputs.
//!
//! Why a separate file: lib.rs holds the state and the API; this file is the loop (the A566's worker, every channel
//! of each input instead of the first, and outputs of the user's width and name).

use crate::{out_flow, rack, INS, OUTS, RATE, REV};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use wbs_mxl::{engine, MxlFlow};
use wbs_rackio::lead::Lead;
use wbs_rackio::pace::{loud64, Pace, MIXER_REST};
use wbs_rackio::{lock, peaks, Reader, MAX_BLOCK, MAX_CHANNELS, RING_S};

/// One input: its source id, the reader once open, and where it reads. Why: the A566's reader, all channels.
struct In {
    src: String,
    r: Option<Reader>,
    cursor: usize,
}

impl In {
    /// An input on `src`, not open yet. Why: the worker opens it at the next try.
    fn new(src: &str) -> In {
        In { src: src.to_string(), r: None, cursor: 0 }
    }
    /// True when the flow was made again under the same id. Why: the old reader then reads a dead ring.
    fn replaced(&self) -> bool {
        match &self.r {
            Some(Reader::Own(f)) => engine().flow(&self.src).is_none_or(|g| !Arc::ptr_eq(&g, f)),
            _ => false,
        }
    }
    /// Gives the frames ready (at most MAX_BLOCK: a late reader skips ahead). Why: `frames` takes the clock from these.
    fn avail(&mut self) -> usize {
        let Some(r) = &self.r else { return 0 };
        let Some(head) = r.head() else {
            self.r = None;
            return 0;
        };
        let len = r.len().max(1);
        let mut a = (head + len - self.cursor) % len;
        if a > MAX_BLOCK {
            self.cursor = (head + len - MAX_BLOCK) % len;
            a = MAX_BLOCK;
        }
        a
    }
    /// Lets all but the newest `n` frames go. Why: what waited in an input while it was not the clock is old audio.
    fn keep(&mut self, n: usize) {
        if let Some((h, len)) = self.r.as_ref().and_then(|r| r.head().map(|h| (h, r.len().max(1)))) {
            self.cursor = (h + len - n.min(len)) % len;
        }
    }
    /// Takes `n` frames of every channel (padded with silence when the input has fewer). Why: one block for the mix.
    fn take(&mut self, n: usize) -> Vec<Vec<f64>> {
        if self.replaced() {
            self.r = None;
            return Vec::new();
        }
        let a = self.avail().min(n);
        let Some(r) = &self.r else { return Vec::new() };
        let len = r.len().max(1);
        let c = r.read(self.cursor, a);
        self.cursor = (self.cursor + a) % len;
        c.into_iter()
            .map(|ch| {
                let mut v: Vec<f64> = ch.into_iter().map(f64::from).collect();
                v.resize(n, 0.0);
                v
            })
            .collect()
    }
}

/// Makes (again) every output whose width or name changed, as a 48 kHz MXL flow. Gives the flows.
///
/// Why: the user names an output (PRESS FEED, REMOTE 1 MIX-MINUS) and picks its width; the flow's label is the name.
fn ensure_outs() -> Vec<Arc<MxlFlow>> {
    let mut r = lock(rack());
    let e = engine();
    for (o, s) in r.outputs.iter_mut().enumerate() {
        if s.flow.as_ref().is_some_and(|f| f.channel_count == s.channels && f.label == s.name) {
            continue;
        }
        if let Some(f) = s.flow.take() {
            wbs_mxl::unregister_flow(&f.flow_id);
            f.close();
        }
        let id = out_flow(o);
        let f = Arc::new(MxlFlow::new(&e.shm_base_dir(), &e.domain_id(), &id, &s.name, RATE, s.channels, RATE as usize * RING_S, 256, "rack"));
        wbs_mxl::register_flow(f.clone());
        wbs_log::info("matrix", &format!("writing {id} ({}, {} ch)", s.name, s.channels));
        s.flow = Some(f);
    }
    r.outputs.iter().filter_map(|s| s.flow.clone()).collect()
}

/// Gives the frames to mix now (0: wait): an input that gives frames in real time is the clock, else the wall clock
/// (wbs_rackio lead.rs).
///
/// Why: the first open input was the clock. When it was fed by the matrix's own output, the mixer waited for itself for good
/// (Ward-Beck-Audio-Tap#52).
fn frames(ins: &mut [In], lead: &mut Lead, now: Instant) -> usize {
    let avail: Vec<Option<usize>> = ins.iter_mut().map(|i| if i.r.is_some() { Some(i.avail()) } else { None }).collect();
    let was = lead.at();
    let n = lead.frames(&avail, MAX_BLOCK, now);
    if let Some(i) = lead.at().filter(|_| lead.at() != was) {
        ins[i].keep(n);
    }
    n
}

/// Runs the matrix for ever: opens the inputs, takes a block at the pace of an input that runs in real time (or of
/// the wall clock, `frames`), mixes it and writes every output.
///
/// Why: plugin.rs starts it once the MXL engine is up.
pub(crate) fn worker() {
    let mut rev = u64::MAX;
    let mut ins: Vec<In> = (0..INS).map(|_| In::new("")).collect();
    let mut tries = Instant::now() - Duration::from_secs(10);
    let mut lead = Lead::new(RATE, Instant::now());
    // The pace: 2 ms (5 ms on the wall clock) while sound comes in or goes out, 20 ms once all was silent for 4 s
    // (Ward-Beck-Audio-Tap#38). Why: with nothing routed the matrix mixed silence 200 times a second.
    let mut pace = Pace::new(Instant::now(), Duration::from_millis(2), MIXER_REST);
    let mut outs = Vec::new();
    loop {
        let now_rev = REV.load(Ordering::Acquire);
        if now_rev != rev {
            rev = now_rev;
            pace.wake(Instant::now()); // a change by the user runs at the short pace at once
            let want: Vec<String> = lock(rack()).inputs.iter().map(|s| s.flow.clone()).collect();
            for (i, w) in ins.iter_mut().zip(&want) {
                if i.src != *w {
                    *i = In::new(w);
                }
            }
            outs = ensure_outs();
            tries = Instant::now() - Duration::from_secs(10);
        }
        for i in ins.iter_mut() {
            if i.replaced() {
                *i = In::new(&i.src.clone());
                tries = Instant::now() - Duration::from_secs(10);
            }
        }
        if ins.iter().any(|i| !i.src.is_empty() && i.r.is_none()) && tries.elapsed() >= Duration::from_secs(1) {
            tries = Instant::now();
            let mut why: Vec<String> = Vec::new();
            for (k, i) in ins.iter_mut().enumerate() {
                if i.src.is_empty() || i.r.is_some() {
                    continue;
                }
                match Reader::open(&i.src) {
                    Some(rd) if (1..=MAX_CHANNELS).contains(&rd.channels()) => {
                        if rd.rate() != RATE {
                            why.push(format!("IN {}: {} Hz (the matrix runs at 48 kHz)", k + 1, rd.rate()));
                        }
                        i.cursor = rd.head().unwrap_or(0);
                        let mut r = lock(rack());
                        r.inputs[k].label = rd.label();
                        r.inputs[k].channels = rd.channels();
                        i.r = Some(rd);
                    }
                    Some(rd) => why.push(format!("IN {}: {} channels (1 … {MAX_CHANNELS})", k + 1, rd.channels())),
                    None => why.push(format!("IN {}: {} not found", k + 1, i.src)),
                }
            }
            lock(rack()).error = why.join("; ");
        } else if ins.iter().all(|i| i.src.is_empty() || i.r.is_some()) {
            let mut r = lock(rack());
            if !r.error.is_empty() && !r.error.contains("Hz") {
                r.error.clear();
            }
        }
        let n = frames(&mut ins, &mut lead, Instant::now());
        if n == 0 {
            std::thread::sleep(if pace.resting(Instant::now()) { MIXER_REST } else { Duration::from_millis(5) });
            continue;
        }
        let blocks: Vec<Vec<Vec<f64>>> = ins.iter_mut().map(|i| if i.r.is_some() { i.take(n) } else { Vec::new() }).collect();
        let mixed = {
            let mut r = lock(rack());
            for (s, b) in r.inputs.iter_mut().zip(&blocks) {
                if b.is_empty() {
                    s.peak.clear();
                } else {
                    let f: Vec<Vec<f32>> = b.iter().map(|c| c.iter().map(|y| *y as f32).collect()).collect();
                    peaks(&f, &mut s.peak);
                }
            }
            let widths: Vec<usize> = r.outputs.iter().map(|s| s.channels).collect();
            let mixed = r.mx.process(&blocks, &widths, n);
            for (s, b) in r.outputs.iter_mut().zip(&mixed) {
                let f: Vec<Vec<f32>> = b.iter().map(|c| c.iter().map(|y| *y as f32).collect()).collect();
                peaks(&f, &mut s.peak);
            }
            mixed
        };
        for (f, b) in outs.iter().zip(&mixed).take(OUTS) {
            if f.channel_count == b.len() {
                wbs_mxl::write_planar(f, b);
            }
        }
        // On the wall clock (no input runs) a pass each 5 ms is enough.
        // Sound in or out keeps the short pace; at rest one pass each 20 ms.
        let wait = pace.after(blocks.iter().any(|b| loud64(b)) || mixed.iter().any(|b| loud64(b)), Instant::now());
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
        let dir = std::env::temp_dir().join(format!("wbs-matrix-loop-{}", std::process::id()));
        let flow = |id: &str| {
            let f = Arc::new(MxlFlow::new(&dir.to_string_lossy(), "dom", id, id, 48000, 1, 480_000, 256, "rack"));
            f.set_clock_locked(false);
            f.birth();
            f
        };
        let (out, src) = (flow("out"), flow("src"));
        let mut ins: Vec<In> = [&out, &src].iter().map(|f| In { src: f.flow_id.clone(), r: Some(Reader::Own((*f).clone())), cursor: 0 }).collect();
        let t0 = Instant::now();
        let mut lead = Lead::new(48000, t0);
        let mut all = 0;
        // 5 s in steps of 5 ms; the other input comes after the first second.
        for k in 1..=1000u64 {
            if k > 200 {
                wbs_mxl::write_planar(&src, &[vec![0.5; 240]]);
            }
            let n = frames(&mut ins, &mut lead, t0 + Duration::from_millis(5 * k));
            for i in ins.iter_mut() {
                let a = i.avail().min(n);
                i.cursor = (i.cursor + a) % 480_000;
            }
            if n > 0 {
                wbs_mxl::write_planar(&out, &[vec![0.0; n]]);
            }
            all += n;
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(all.abs_diff(5 * 48000) < 12_000, "{all} frames in 5 s");
    }
}
