# Block diagrams: Matrix-Mixer.WBSps.ca

Written from `blocks.json` by `tools/block_diagrams.py`; do not edit by hand. Solid lines: audio or data. Dotted lines: side chain or control.

## M826 Matrix Mixer (with its input and output panels)

Read from: [rust/src/matrix.rs](rust/src/matrix.rs), [rust/src/worker.rs](rust/src/worker.rs)

```mermaid
flowchart LR
    M826__input(["16 INPUTS"])
    M826__input_meter>"INPUT METERS"]
    M826__ring[("DELAY RINGS")]
    M826__delay["DELAY"]
    M826__level[/"ON / LEVEL"\]
    M826__preset[["PRESETS"]]
    M826__sum(("OUTPUT SUM"))
    M826__output_meter>"OUTPUT METERS"]
    M826__output(["16 OUTPUTS"])
    M826__input --> M826__ring
    M826__ring --> M826__delay
    M826__delay --> M826__level
    M826__level --> M826__sum
    M826__sum --> M826__output
    M826__input --> M826__input_meter
    M826__sum --> M826__output_meter
    M826__preset -.-> M826__level
```

| Block | Role | What it does | Parameters |
|---|---|---|---|
| 16 INPUTS | input | Sixteen flows, each at its own width | `matrix/in/N` |
| INPUT METERS | meter | Peak of each input | – |
| DELAY RINGS | store | 65536 samples (1.36 s at 48 kHz) per input channel | – |
| DELAY | delay | Per crosspoint 0 to 1000 ms, to the sample; a change cross-fades over 10 ms | `matrix/N/N/delay` |
| ON / LEVEL | gain | Per crosspoint -80 (off) to +10 dB; a change is a straight 10 ms ramp | `matrix/N/N/on` `matrix/N/N/level` |
| PRESETS | control | Mix-minus, 1 to 1 or clear: set ON and 0 dB; delays stay | `matrix/preset` |
| OUTPUT SUM | mixer | Wider input folds down by channel number modulo the width; narrower input repeats | `matrix/out/N/channels` |
| OUTPUT METERS | meter | Peak of each output | – |
| 16 OUTPUTS | output | Sixteen flows with their own names | `matrix/out/N/name` |
