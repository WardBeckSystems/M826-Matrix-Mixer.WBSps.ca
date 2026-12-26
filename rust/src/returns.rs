// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The mix-minus returns: what an output that is paired with a listener's input hears (XTM (Ward-Beck XTM console)
//! issue WardBeckSystems/XTM.WBSps.ca#297).
//!
//! Why: a mix-minus must stay right by itself. A return carries everything except the listener's own audio, also after
//! an input or a route changes: the listener's audio is looked for on the whole signal path of each input, not only in
//! the input of that listener.
//!
//! Why a separate file: the rule is pure (no lock, no thread, no TAP (Audio Tap)), so a property test can try it over
//! many routes.

use crate::INPUTS;

/// The most input groups. Why: one group for the ports of each remote or bridge.
pub const GROUPS: u8 = 8;

/// An output paired as a return.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pairing {
    /// The input that carries the listener's own audio (0 …).
    pub own: usize,
    /// The inputs left out by hand.
    pub excluded: [bool; INPUTS],
}

impl Pairing {
    /// A return of the listener on input `own`, nothing left out by hand.
    pub fn new(own: usize) -> Pairing {
        Pairing { own, excluded: [false; INPUTS] }
    }
}

/// One input as the rule sees it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Source {
    /// Its flow (empty: none).
    pub flow: String,
    /// Its flow and every flow on the way into it. None: the path is not read yet since the input changed.
    pub path: Option<Vec<String>>,
    /// Its group (0: none).
    pub group: u8,
}

/// Why a return leaves an input out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeftOut {
    /// It is the listener's own input.
    Own,
    /// The listener's own audio is on its path: the same flow, a processed copy, or a mix that holds it.
    CarriesOwn,
    /// It is in the group of the listener's own input.
    Group,
    /// Left out by hand.
    ByHand,
    /// The path is not read yet (for a moment after a change).
    NotTraced,
}

impl LeftOut {
    /// The words of the reason, as the API (Application Programming Interface) and the face say it.
    pub fn words(self) -> &'static str {
        match self {
            LeftOut::Own => "OWN INPUT",
            LeftOut::CarriesOwn => "CARRIES OWN AUDIO",
            LeftOut::Group => "OWN GROUP",
            LeftOut::ByHand => "LEFT OUT",
            LeftOut::NotTraced => "READING ITS PATH",
        }
    }
}

/// Gives why the return `pairing` leaves input `input` out, or None when it hears it.
///
/// Fails closed: an input whose path is not read, and every input while the own input's path is not read, is left out,
/// so a change never lets the listener's own audio through for a moment.
pub fn left_out(pairing: &Pairing, input: usize, sources: &[Source]) -> Option<LeftOut> {
    let (own, source) = (&sources[pairing.own], &sources[input]);
    if input == pairing.own {
        return Some(LeftOut::Own);
    }
    if pairing.excluded[input] {
        return Some(LeftOut::ByHand);
    }
    if own.group != 0 && own.group == source.group {
        return Some(LeftOut::Group);
    }
    if source.flow.is_empty() || own.flow.is_empty() {
        return None;
    }
    let (Some(own_path), Some(path)) = (&own.path, &source.path) else { return Some(LeftOut::NotTraced) };
    path.iter().any(|flow| *flow == own.flow || own_path.contains(flow)).then_some(LeftOut::CarriesOwn)
}

/// Gives which inputs the return hears: every input with a flow that the rule does not leave out.
pub fn hears(pairing: &Pairing, sources: &[Source]) -> [bool; INPUTS] {
    std::array::from_fn(|input| !sources[input].flow.is_empty() && left_out(pairing, input, sources).is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(flow: &str, path: &[&str]) -> Source {
        Source { flow: flow.into(), path: Some(path.iter().map(|flow| flow.to_string()).collect()), group: 0 }
    }

    #[test]
    fn each_way_of_carrying_the_own_audio_is_left_out() {
        let mut sources = vec![Source::default(); INPUTS];
        sources[0] = source("microphone", &["microphone"]);
        sources[1] = source("microphone", &["microphone"]); // the same flow on a second input
        sources[2] = source("processed", &["processed", "microphone"]);
        sources[3] = source("master", &["master", "other", "processed", "microphone"]);
        sources[4] = source("other", &["other"]);
        sources[5] = source("bridge-two", &["bridge-two"]);
        sources[0].group = 1;
        sources[5].group = 1;
        let pairing = Pairing::new(0);
        let why: Vec<Option<LeftOut>> = (0..6).map(|input| left_out(&pairing, input, &sources)).collect();
        assert_eq!(why, [Some(LeftOut::Own), Some(LeftOut::CarriesOwn), Some(LeftOut::CarriesOwn), Some(LeftOut::CarriesOwn), None, Some(LeftOut::Group)]);
        assert_eq!(hears(&pairing, &sources).iter().filter(|heard| **heard).count(), 1);
        // the own input is itself a processed flow: the raw flow it is made from is the listener too
        sources[6] = source("microphone-raw", &["microphone-raw"]);
        sources[0] = source("microphone", &["microphone", "microphone-raw"]);
        assert_eq!(left_out(&pairing, 6, &sources), Some(LeftOut::CarriesOwn));
    }

    #[test]
    fn a_path_not_yet_read_is_left_out() {
        let mut sources = vec![Source::default(); INPUTS];
        sources[0] = source("microphone", &["microphone"]);
        sources[1] = Source { flow: "new".into(), path: None, group: 0 };
        assert_eq!(left_out(&Pairing::new(0), 1, &sources), Some(LeftOut::NotTraced));
        sources[0].path = None;
        sources[1].path = Some(vec!["new".into()]);
        assert_eq!(left_out(&Pairing::new(0), 1, &sources), Some(LeftOut::NotTraced));
    }

    /// A property over many random routes: the flows are made from each other at random (a later flow from earlier
    /// ones), put on the inputs at random; whatever the routes, no heard input has the own flow on its way.
    #[test]
    fn the_own_audio_is_never_heard_whatever_the_routes() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut random = move |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % below as u64) as usize
        };
        for _round in 0..5000 {
            let made_from: Vec<Vec<usize>> = (0..24).map(|flow| if flow < 4 { Vec::new() } else { (0..random(3)).map(|_| random(flow)).collect() }).collect();
            let lookup = |flow: &str| {
                let number: usize = flow.parse().ok()?;
                Some(made_from[number].iter().fold(wbs_plugin::path::Hop::new(), |hop, input| hop.flow(input.to_string())))
            };
            let sources: Vec<Source> = (0..INPUTS).map(|_| {
                if random(5) == 0 { return Source::default(); }
                let flow = random(24).to_string();
                Source { path: Some(wbs_plugin::path::upstream_with(&flow, &lookup)), flow, group: random(4) as u8 }
            }).collect();
            let mut pairing = Pairing::new(random(INPUTS));
            pairing.excluded[random(INPUTS)] = true;
            let own = &sources[pairing.own];
            for (input, heard) in hears(&pairing, &sources).iter().enumerate() {
                if !heard { continue; }
                assert_ne!(input, pairing.own);
                assert!(!pairing.excluded[input]);
                assert!(own.group == 0 || own.group != sources[input].group);
                assert!(own.flow.is_empty() || !sources[input].path.as_ref().unwrap().contains(&own.flow), "input {input} carries the own flow {}", own.flow);
            }
        }
    }
}
