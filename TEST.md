# Test: M826 Matrix Mixer

## Automated

From a clone of this repository alone: `node test/run.mjs` (it fetches the shell that
[module-interface.json](module-interface.json) names and writes `test/results/`; the guide is "Test a module" in the XTM's
[docs/SDK.md](https://github.com/WardBeckSystems/XTM.WBSps.ca/blob/main/docs/SDK.md#test-a-module)).

DSP and API, in the Audio Tap's workspace (where this repo is `modules/Matrix-Mixer.WBSps.ca`): `cargo test -p wbs-m826`.
Known answers (48 kHz):

- **a_crosspoint_at_minus_6_decibels_and_10_milliseconds_puts_the_impulse_on_its_sample**: input 3 → output 5 ON at −6 dB, 10 ms;
  an impulse comes out on sample 480 at exactly 10^(−6/20) = 0.501187, with nothing on any other sample or output
  (blocks of 100, so the impulse crosses a block edge).
- **route_changes_are_click_free**: DC 1 through a crosspoint switched OFF falls on a straight line, no step bigger
  than 1/480, and is 0 at sample 480. A DELAY change on a 100 Hz sine cross-fades (no step beyond the sine's own plus
  2/480) and then reads exactly 350 samples (7.3 ms) late.
- **mix_minus_gives_each_output_all_but_its_own_input**: inputs 1 to 4 at DC 1, 2, 4 and 8 under MIX-MINUS give outputs
  1 to 5 of 14, 13, 11, 7 and 15.
- **channels_fold_and_spread**: a stereo input into a mono output sums L + R, and a mono input feeds both sides of a stereo output.
- **the_api_sets_crosspoints_inputs_outputs_and_presets**, **bad_posts_change_nothing** (a loop is refused),
  **devices_sixteen_in_sixteen_out**, **every_parameter_reads_a_value_and_its_body_parses**.
- **the_path_follows_what_is_added_and_taken**: the signal path of an output follows its crosspoints.
- **the_own_audio_is_never_heard_whatever_the_routes** (returns.rs): a property test over 5000 random routes; no heard
  input has the listener's own flow on its way, no left out or own-group input is heard.
- **a_change_of_input_or_route_never_brings_the_own_audio_back**: the own microphone sent through a route or put on a
  second input is left out, and the user's level stays.
- **an_excluded_group_is_silent_in_that_return**: with a different level on each input, the return holds only the one
  input that is neither own, in the own group, nor left out.
- **declares_itself**: the flows carry the name and the domain of the application.
- **an_input_fed_by_its_own_output_does_not_stop_the_mixer**.

Face and API, from the XTM ([XTM.WBSps.ca](https://github.com/WardBeckSystems/XTM.WBSps.ca), where this repo is a
submodule):

```sh
node tools/module-test.mjs Matrix-Mixer.WBSps.ca
```

## By hand

Start the Audio Tap (`http://localhost:8467`) and open the XTM, MIXERS → MATRIX.

1. Pick a tone on IN 1 and a voice on IN 2. Light 1›1 and 2›1. In the router, OUT 1 (MTX 1) has both. The bars move.
2. Select 2›1 and set LEVEL to −6 and DELAY to 250 ms. The voice is quieter and late. The knobs do not click.
3. Press MIX-MINUS. MTX 1 carries IN 2 but not IN 1, and MTX 2 carries IN 1 but not IN 2.
4. Set a crosspoint level, press MIX-MINUS again: the level stays. Route IN 2 from IN 1's flow: it leaves MTX 1.
5. Name OUT 3 PRESS and set it to 6 CH. The router shows the flow PRESS, 6 channels.
6. Restart the Tap. Everything comes back (matrix.json).

## Test this repository alone

A clone of this repository is enough: the shared crates come from git. On Linux, first install `libasound2-dev libudev-dev pkg-config`.

```sh
cargo test --locked --manifest-path rust/Cargo.toml
```
