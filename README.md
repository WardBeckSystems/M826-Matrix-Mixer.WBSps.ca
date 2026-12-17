# M826 Matrix Mixer

Ward-Beck Systems module **M826**: a matrix mixer of 16 MXL flows in and 16 out, in the XTM under MIXERS → MATRIX.
Built for mix-minus feeds to remotes, press feeds, and many outputs from many inputs (DSP audit of 2026|59,
[XTM.WBSps.ca#131](https://github.com/WardBeckSystems/XTM.WBSps.ca/issues/131), the old MTX-1 line).

- **Inputs:** 16. Each is any MXL flow of 1 to 64 channels at 48 kHz.
- **Outputs:** 16. Each is the flow `wbs-matrix-out<n>`, 1 to 16 channels wide (2 by default). Its label is the
  output's name, which the user sets (8 characters on the yellow screen, "MTX n" by default).
- **Crosspoints:** one for each input and output pair, each with:
  - **ON**
  - **LEVEL**, from −80 dB (OFF) to +10 dB
  - **DELAY**, from 0 to 1000 ms, to the sample (round(ms × 48))
- **Click-free changes:** a change of gain is a straight 10 ms line. A change of delay cross-fades the old read into
  the new one over 10 ms.
- **Channels:** a wider input folds down into a narrower output (input channel k goes to output channel k mod width,
  summed). A narrower input feeds every output channel (output channel c takes input channel c mod width).
- **Presets:** MIX-MINUS (every output gets all inputs but its own, at 0 dB), 1:1, and CLEAR. Presets keep the delays.

## The face (web/)

The face is a bucket of ten units:

| Modules | Units | What it holds |
|---|---|---|
| INPUTS 1-8, INPUTS 9-16 | 1 each | Each input's flow (click for the list) and its level bar. |
| MATRIX MIXER | 4 | The 16 × 16 crosspoint keys, inputs down and outputs across (lit means ON, a click turns one on or off and selects it), then the selected crosspoint's ON key, LEVEL and DELAY (Elma knobs, or click a screen to type a value), and the PRESET keys. |
| OUTPUTS 1-4 … 13-16 | 1 each | Each output's name on yellow, its width, and its level bar. |

## The engine (rust/)

The engine is the crate `wbs-m826`, a Tap plugin. It runs in its own process (`matrix` in the Tap's racks.toml). It is
built from the A566's engine: inputs are read through wbs-rackio, outputs are written as MXL flows, and the settings
are saved in `matrix.json` beside the log. The crosspoint gains follow the INTERCOM matrix, and the delay follows the
DLY-1K.

### API

`GET /api/matrix` returns:

```text
{inputs: [{n, flow, label, channels, dbfs}], outputs: [{n, flow, name, channels, dbfs}], xp: [[{on, db, ms}]], error}
```

`POST /api/matrix` takes one of these bodies:

- `{in, flow}`
- `{out, name?, channels?}`
- `{xp: [in, out], on?, db?, ms?}`
- `{preset: "mixminus" | "diagonal" | "clear"}`

The Tap checks the whole body first, so a bad field changes nothing. An output of the matrix cannot be one of its own
inputs, because that would make a loop.

Every control is a registry parameter: `matrix/<in>/<out>/on|level|delay`, `matrix/in/<n>`, `matrix/out/<n>/name|channels`
and `matrix/preset`. That makes each one reachable through IS-12, IS-07, RPC, the STREAM DECK and LOGIC.

The tests are described in [TEST.md](TEST.md).

## Reuse it

- **In another program:** use the crate `wbs-m826`. `Matrix` is the mixer alone, with no flows, files or threads. The top
  of [rust/src/lib.rs](rust/src/lib.rs) has an example that runs as a test. The crate builds in the workspace of the
  [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap).
- **From a control system:** use the API above, or the same settings as parameters.
- **On the next bucket:** pick `wbs-matrix-out1 … 16`, under the names that you gave them, on any input selector.

## Licence

Apache License 2.0, © 2016 Tony Kuzub (see LICENSE and NOTICE).
