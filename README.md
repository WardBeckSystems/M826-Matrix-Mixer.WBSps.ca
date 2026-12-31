# M826 Matrix Mixer

<!-- made:blocks -->
## Block diagrams

Solid lines: audio or data. Dotted lines: side chain or control. What each block does: [BLOCKS.md](BLOCKS.md).

### M826 Matrix Mixer (with its input and output panels)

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

<!-- /made:blocks -->

<!-- made:top -->
| Module | What it does | Live module | Archive document | Core code |
|---|---|---|---|---|
| **M826 Matrix Mixer** | 16 FLOWS IN, 16 OUT, LEVEL AND DELAY | [#matrix](https://xtm.wbsps.ca/#matrix) | new module | [wbs-m826](https://github.com/WardBeckSystems/M826-Matrix-Mixer.WBSps.ca/tree/main/rust/src) |
| **M826 Matrix Mixer Inputs** | PICKS THE 16 FLOWS IN | [#matrix](https://xtm.wbsps.ca/#matrix) | new module | [wbs-m826](https://github.com/WardBeckSystems/M826-Matrix-Mixer.WBSps.ca/tree/main/rust/src) |
| **M826 Matrix Mixer Outputs** | NAMES AND METERS THE 16 FLOWS OUT | [#matrix](https://xtm.wbsps.ca/#matrix) | new module | [wbs-m826](https://github.com/WardBeckSystems/M826-Matrix-Mixer.WBSps.ca/tree/main/rust/src) |
<!-- /made:top -->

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
- **Mix-minus returns:** an output paired with a listener's input hears everything except the listener's own audio, followed along the signal path as inputs and routes change (read once a second); input groups and single inputs can be left out; the face lists what each return hears, and an IS-07 tally lights when the listener's input is missing. Your levels and delays are kept.
- **Presets:** MIX-MINUS (output n becomes the return of input n), 1:1, and CLEAR. Presets keep the delays.

## Manual

<!-- made:manual -->
The same manual is in the console: put the pointer on the module and press **?**.

- M826 Matrix Mixer
- M826 Matrix Mixer Inputs
- M826 Matrix Mixer Outputs

### M826 Matrix Mixer

#### What it is for

The centre of the M826 decides which inputs go to which outputs, how loud and how late. Use it for monitor feeds, for clean returns and for each mix that needs its own balance.

#### How it works

The grid has 16 inputs at the left and 16 outputs at the top. Each crosspoint has its own switch, level and delay, and an output is the sum of its lit crosspoints. The Audio Tap makes the sum at 48 kHz. Each change takes 10 ms, so you hear no click. A mono input feeds each channel of the output, and a wider input is folded down.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **Grid** | Turns a crosspoint on or off, and selects it for the controls at the right. A lit key is on. |
| 2 | **CROSSPOINT** | Shows the selected crosspoint: the input, then the output. |
| 3 | **ON** | Turns the selected crosspoint on or off. |
| 4 | **LEVEL** | Sets the level of the crosspoint from OFF to +10 dB, in steps of 0.5 dB. It starts at 0 dB. Click the screen to type a value; double-click the knob for 0 dB. |
| 5 | **DELAY** | Sets the delay of the crosspoint from 0 to 1000 ms, in steps of 0.5 ms. Click the screen to type a value. |
| 6 | **MIX-MINUS** | Makes each output the return of the input with the same number: all inputs but that one. The levels stay. |
| 7 | **1:1** | Sends input 1 to output 1, input 2 to output 2, and so on, at 0 dB. |
| 8 | **CLEAR** | Turns all crosspoints off and ends the returns. The delays stay. |
| 9 | **OUT OWN** | On the MIX-MINUS module that the bucket shows with a running Audio Tap. Selects whose return the output is, or NOT A RETURN. The output then leaves out that input. |
| 10 | **HEARS** | On the MIX-MINUS module that the bucket shows with a running Audio Tap. Lists what the return carries, and why an input is left out. |
| 11 | **GROUP** | On the MIX-MINUS module that the bucket shows with a running Audio Tap. Puts an input in group 1 to 8, or in none. A return leaves out all inputs of the listener's group. |

#### How to mix three sources to one output

1. Pick the three flows at IN 1, IN 2 and IN 3.
2. Push the three grid keys in the column of output 1.
3. Turn LEVEL after each push to set that source.
4. Pick the flow of output 1 in the receiver.

**Result:** The receiver hears the three sources, each at its own level.

#### How to delay a loudspeaker feed

1. Push the grid key of the source and the output two times, so that it stays on.
2. Make sure that CROSSPOINT shows the correct pair.
3. Click the DELAY screen and type the time.

**Result:** Only this output is late. The same source on other outputs does not change.

#### How to make clean returns for callers

1. Pick caller 1 at IN 1, caller 2 at IN 2, and so on.
2. Push MIX-MINUS.
3. Send output 1 to caller 1, output 2 to caller 2, and so on.

**Result:** Each caller hears all others, but not the own voice.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| You selected a crosspoint to set it, and it went off. | A push selects the crosspoint and also toggles it. | Push the key again, or push ON. |
| A crosspoint of a return does not come on. | The input is the listener's own sound, and a return never carries it. | Set the output to NOT A RETURN when you want a normal mix. |
| The output is silent, but the key is lit. | LEVEL is at OFF, or the input has no flow. | Double-click LEVEL, and look at the screen of the input. |

### M826 Matrix Mixer Inputs

#### What it is for

This part of the M826 selects the 16 flows that go into the matrix. Look here first when an output is silent.

#### How it works

Each input takes one flow of 48 kHz from the Audio Tap. The list leaves out the outputs of the matrix itself. A green screen has a flow, and a red one has none. The bar shows the level before the crosspoints. One module has IN 1 to IN 8, and the other has IN 9 to IN 16.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **IN screens** | Select the flow of the input. The name is green while the flow is there. |
| 2 | **Level bars** | Show the level of the input from −60 to 0 dBFS. |

#### How to bring a source into the matrix

1. Click the screen of a free input.
2. Pick the flow in the list.
3. Wait until the screen is green.
4. Look at the bar for level.

**Result:** The input is ready, and its row in the grid can feed an output.

#### How to replace a source without a new mix

1. Click the screen of the input that you want to replace.
2. Pick the new flow.

**Result:** All crosspoints of the input stay, and the outputs carry the new source.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| Your flow is not in the list. | It does not run at 48 kHz, or it is an output of the matrix. | Set the sender to 48 kHz. |
| The screen is green, but the bar stays empty. | The flow is there, but it carries silence. | Look for a mute at the sender. |

### M826 Matrix Mixer Outputs

#### What it is for

This part of the M826 names the 16 outputs and sets their width. Use it to give each mix a name that the users of the flow know.

#### How it works

Each output is a flow of the Audio Tap, wbs-matrix-out1 to wbs-matrix-out16. It carries the sum of the crosspoints in its column. The name on the yellow screen is the name in the source lists. An output starts with the name MTX and its number, and with two channels. Four modules have four outputs each.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **Name screens** | Hold the name of the output, 8 characters at most. Click to write. |
| 2 | **CH** | Selects the number of channels: 1, 2, 4, 6, 8, 12 or 16. It is green when an input with a flow is in the mix. |
| 3 | **Level bars** | Show the level of the output from −60 to 0 dBFS. |

#### How to give a mix to another room

1. Click the yellow screen and write the name of the room.
2. Click CH and pick 2.
3. Look at the bar: it must move.
4. Open the source list of the receiver and pick the name.

**Result:** The room hears the mix with the level that the bar shows.

#### How to make a mono feed

1. Click CH of the output.
2. Pick 1.

**Result:** The flow has one channel, with all inputs folded down to it.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| CH is red. | No input with a flow is on in this column. | Turn on a crosspoint of the output. |
| The bar is at the top. | Too many sources add up on the output. | Lower LEVEL of the crosspoints in this column. |
<!-- /made:manual -->

## Front

<!-- made:front -->
<img src="docs/front.png" alt="The front of the M826 Matrix Mixer" height="420">
<img src="docs/front-m826-in.png" alt="The front of the M826 Matrix Mixer Inputs" height="420">
<img src="docs/front-m826-out.png" alt="The front of the M826 Matrix Mixer Outputs" height="420">
<!-- /made:front -->

## In its bucket

<!-- made:bucket -->
<img src="docs/bucket.png" alt="The whole bucket: MATRIX in the XTM" width="100%">
<!-- /made:bucket -->

## Its board

<!-- made:board -->
Hold the model number M826 for 0.6 s: the board opens.

<img src="docs/pcb.png" alt="The board: IN, GUIDE, CIRCUIT, SETTINGS, OUT" width="100%">
<!-- /made:board -->

## How to use

<!-- made:use -->
Open the XTM at [#matrix](https://xtm.wbsps.ca/#matrix). The [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap) must run on the same computer.

**M826 Matrix Mixer**

1. PICK the sources on the input modules.
2. PUSH MIX-MINUS, 1:1 or CLEAR to start.
3. PUSH a dark key: input left, output top.
4. TURN LEVEL to set that CROSSPOINT.
5. TURN DELAY to make it later.
6. WATCH the bar of the output move.

**M826 Matrix Mixer Inputs**

1. PUSH a screen at INPUTS.
2. PICK a flow from the list.
3. WATCH the bar move with the sound.

**M826 Matrix Mixer Outputs**

1. PUSH the yellow screen of an OUT.
2. TYPE a name, 8 characters at most.
3. PUSH the CH screen below the name.
4. PICK the number of channels.
5. WATCH the bar move with the sound.
<!-- /made:use -->

## Controls

<!-- made:controls -->
**M826 Matrix Mixer**

| Control | Kind |
|---|---|
| IN 1 › OUT 1: off, 0.0 DB | key |
| IN 1 › OUT 2: off, 0.0 DB | key |
| IN 1 › OUT 3: off, 0.0 DB | key |
| IN 1 › OUT 4: off, 0.0 DB | key |
| IN 1 › OUT 5: off, 0.0 DB | key |
| IN 1 › OUT 6: off, 0.0 DB | key |
| IN 1 › OUT 7: off, 0.0 DB | key |
| IN 1 › OUT 8: off, 0.0 DB | key |
| IN 1 › OUT 9: off, 0.0 DB | key |
| IN 1 › OUT 10: off, 0.0 DB | key |
| IN 1 › OUT 11: off, 0.0 DB | key |
| IN 1 › OUT 12: off, 0.0 DB | key |
| IN 1 › OUT 13: off, 0.0 DB | key |
| IN 1 › OUT 14: off, 0.0 DB | key |
| IN 1 › OUT 15: off, 0.0 DB | key |
| IN 1 › OUT 16: off, 0.0 DB | key |
| IN 2 › OUT 1: off, 0.0 DB | key |
| IN 2 › OUT 2: off, 0.0 DB | key |
| IN 2 › OUT 3: off, 0.0 DB | key |
| IN 2 › OUT 4: off, 0.0 DB | key |
| IN 2 › OUT 5: off, 0.0 DB | key |
| IN 2 › OUT 6: off, 0.0 DB | key |
| IN 2 › OUT 7: off, 0.0 DB | key |
| IN 2 › OUT 8: off, 0.0 DB | key |
| IN 2 › OUT 9: off, 0.0 DB | key |
| IN 2 › OUT 10: off, 0.0 DB | key |
| IN 2 › OUT 11: off, 0.0 DB | key |
| IN 2 › OUT 12: off, 0.0 DB | key |
| IN 2 › OUT 13: off, 0.0 DB | key |
| IN 2 › OUT 14: off, 0.0 DB | key |
| IN 2 › OUT 15: off, 0.0 DB | key |
| IN 2 › OUT 16: off, 0.0 DB | key |
| IN 3 › OUT 1: off, 0.0 DB | key |
| IN 3 › OUT 2: off, 0.0 DB | key |
| IN 3 › OUT 3: off, 0.0 DB | key |
| IN 3 › OUT 4: off, 0.0 DB | key |
| IN 3 › OUT 5: off, 0.0 DB | key |
| IN 3 › OUT 6: off, 0.0 DB | key |
| IN 3 › OUT 7: off, 0.0 DB | key |
| IN 3 › OUT 8: off, 0.0 DB | key |
| IN 3 › OUT 9: off, 0.0 DB | key |
| IN 3 › OUT 10: off, 0.0 DB | key |
| IN 3 › OUT 11: off, 0.0 DB | key |
| IN 3 › OUT 12: off, 0.0 DB | key |
| IN 3 › OUT 13: off, 0.0 DB | key |
| IN 3 › OUT 14: off, 0.0 DB | key |
| IN 3 › OUT 15: off, 0.0 DB | key |
| IN 3 › OUT 16: off, 0.0 DB | key |
| IN 4 › OUT 1: off, 0.0 DB | key |
| IN 4 › OUT 2: off, 0.0 DB | key |
| IN 4 › OUT 3: off, 0.0 DB | key |
| IN 4 › OUT 4: off, 0.0 DB | key |
| IN 4 › OUT 5: off, 0.0 DB | key |
| IN 4 › OUT 6: off, 0.0 DB | key |
| IN 4 › OUT 7: off, 0.0 DB | key |
| IN 4 › OUT 8: off, 0.0 DB | key |
| IN 4 › OUT 9: off, 0.0 DB | key |
| IN 4 › OUT 10: off, 0.0 DB | key |
| IN 4 › OUT 11: off, 0.0 DB | key |
| IN 4 › OUT 12: off, 0.0 DB | key |
| IN 4 › OUT 13: off, 0.0 DB | key |
| IN 4 › OUT 14: off, 0.0 DB | key |
| IN 4 › OUT 15: off, 0.0 DB | key |
| IN 4 › OUT 16: off, 0.0 DB | key |
| IN 5 › OUT 1: off, 0.0 DB | key |
| IN 5 › OUT 2: off, 0.0 DB | key |
| IN 5 › OUT 3: off, 0.0 DB | key |
| IN 5 › OUT 4: off, 0.0 DB | key |
| IN 5 › OUT 5: off, 0.0 DB | key |
| IN 5 › OUT 6: off, 0.0 DB | key |
| IN 5 › OUT 7: off, 0.0 DB | key |
| IN 5 › OUT 8: off, 0.0 DB | key |
| IN 5 › OUT 9: off, 0.0 DB | key |
| IN 5 › OUT 10: off, 0.0 DB | key |
| IN 5 › OUT 11: off, 0.0 DB | key |
| IN 5 › OUT 12: off, 0.0 DB | key |
| IN 5 › OUT 13: off, 0.0 DB | key |
| IN 5 › OUT 14: off, 0.0 DB | key |
| IN 5 › OUT 15: off, 0.0 DB | key |
| IN 5 › OUT 16: off, 0.0 DB | key |
| IN 6 › OUT 1: off, 0.0 DB | key |
| IN 6 › OUT 2: off, 0.0 DB | key |
| IN 6 › OUT 3: off, 0.0 DB | key |
| IN 6 › OUT 4: off, 0.0 DB | key |
| IN 6 › OUT 5: off, 0.0 DB | key |
| IN 6 › OUT 6: off, 0.0 DB | key |
| IN 6 › OUT 7: off, 0.0 DB | key |
| IN 6 › OUT 8: off, 0.0 DB | key |
| IN 6 › OUT 9: off, 0.0 DB | key |
| IN 6 › OUT 10: off, 0.0 DB | key |
| IN 6 › OUT 11: off, 0.0 DB | key |
| IN 6 › OUT 12: off, 0.0 DB | key |
| IN 6 › OUT 13: off, 0.0 DB | key |
| IN 6 › OUT 14: off, 0.0 DB | key |
| IN 6 › OUT 15: off, 0.0 DB | key |
| IN 6 › OUT 16: off, 0.0 DB | key |
| IN 7 › OUT 1: off, 0.0 DB | key |
| IN 7 › OUT 2: off, 0.0 DB | key |
| IN 7 › OUT 3: off, 0.0 DB | key |
| IN 7 › OUT 4: off, 0.0 DB | key |
| IN 7 › OUT 5: off, 0.0 DB | key |
| IN 7 › OUT 6: off, 0.0 DB | key |
| IN 7 › OUT 7: off, 0.0 DB | key |
| IN 7 › OUT 8: off, 0.0 DB | key |
| IN 7 › OUT 9: off, 0.0 DB | key |
| IN 7 › OUT 10: off, 0.0 DB | key |
| IN 7 › OUT 11: off, 0.0 DB | key |
| IN 7 › OUT 12: off, 0.0 DB | key |
| IN 7 › OUT 13: off, 0.0 DB | key |
| IN 7 › OUT 14: off, 0.0 DB | key |
| IN 7 › OUT 15: off, 0.0 DB | key |
| IN 7 › OUT 16: off, 0.0 DB | key |
| IN 8 › OUT 1: off, 0.0 DB | key |
| IN 8 › OUT 2: off, 0.0 DB | key |
| IN 8 › OUT 3: off, 0.0 DB | key |
| IN 8 › OUT 4: off, 0.0 DB | key |
| IN 8 › OUT 5: off, 0.0 DB | key |
| IN 8 › OUT 6: off, 0.0 DB | key |
| IN 8 › OUT 7: off, 0.0 DB | key |
| IN 8 › OUT 8: off, 0.0 DB | key |
| IN 8 › OUT 9: off, 0.0 DB | key |
| IN 8 › OUT 10: off, 0.0 DB | key |
| IN 8 › OUT 11: off, 0.0 DB | key |
| IN 8 › OUT 12: off, 0.0 DB | key |
| IN 8 › OUT 13: off, 0.0 DB | key |
| IN 8 › OUT 14: off, 0.0 DB | key |
| IN 8 › OUT 15: off, 0.0 DB | key |
| IN 8 › OUT 16: off, 0.0 DB | key |
| IN 9 › OUT 1: off, 0.0 DB | key |
| IN 9 › OUT 2: off, 0.0 DB | key |
| IN 9 › OUT 3: off, 0.0 DB | key |
| IN 9 › OUT 4: off, 0.0 DB | key |
| IN 9 › OUT 5: off, 0.0 DB | key |
| IN 9 › OUT 6: off, 0.0 DB | key |
| IN 9 › OUT 7: off, 0.0 DB | key |
| IN 9 › OUT 8: off, 0.0 DB | key |
| IN 9 › OUT 9: off, 0.0 DB | key |
| IN 9 › OUT 10: off, 0.0 DB | key |
| IN 9 › OUT 11: off, 0.0 DB | key |
| IN 9 › OUT 12: off, 0.0 DB | key |
| IN 9 › OUT 13: off, 0.0 DB | key |
| IN 9 › OUT 14: off, 0.0 DB | key |
| IN 9 › OUT 15: off, 0.0 DB | key |
| IN 9 › OUT 16: off, 0.0 DB | key |
| IN 10 › OUT 1: off, 0.0 DB | key |
| IN 10 › OUT 2: off, 0.0 DB | key |
| IN 10 › OUT 3: off, 0.0 DB | key |
| IN 10 › OUT 4: off, 0.0 DB | key |
| IN 10 › OUT 5: off, 0.0 DB | key |
| IN 10 › OUT 6: off, 0.0 DB | key |
| IN 10 › OUT 7: off, 0.0 DB | key |
| IN 10 › OUT 8: off, 0.0 DB | key |
| IN 10 › OUT 9: off, 0.0 DB | key |
| IN 10 › OUT 10: off, 0.0 DB | key |
| IN 10 › OUT 11: off, 0.0 DB | key |
| IN 10 › OUT 12: off, 0.0 DB | key |
| IN 10 › OUT 13: off, 0.0 DB | key |
| IN 10 › OUT 14: off, 0.0 DB | key |
| IN 10 › OUT 15: off, 0.0 DB | key |
| IN 10 › OUT 16: off, 0.0 DB | key |
| IN 11 › OUT 1: off, 0.0 DB | key |
| IN 11 › OUT 2: off, 0.0 DB | key |
| IN 11 › OUT 3: off, 0.0 DB | key |
| IN 11 › OUT 4: off, 0.0 DB | key |
| IN 11 › OUT 5: off, 0.0 DB | key |
| IN 11 › OUT 6: off, 0.0 DB | key |
| IN 11 › OUT 7: off, 0.0 DB | key |
| IN 11 › OUT 8: off, 0.0 DB | key |
| IN 11 › OUT 9: off, 0.0 DB | key |
| IN 11 › OUT 10: off, 0.0 DB | key |
| IN 11 › OUT 11: off, 0.0 DB | key |
| IN 11 › OUT 12: off, 0.0 DB | key |
| IN 11 › OUT 13: off, 0.0 DB | key |
| IN 11 › OUT 14: off, 0.0 DB | key |
| IN 11 › OUT 15: off, 0.0 DB | key |
| IN 11 › OUT 16: off, 0.0 DB | key |
| IN 12 › OUT 1: off, 0.0 DB | key |
| IN 12 › OUT 2: off, 0.0 DB | key |
| IN 12 › OUT 3: off, 0.0 DB | key |
| IN 12 › OUT 4: off, 0.0 DB | key |
| IN 12 › OUT 5: off, 0.0 DB | key |
| IN 12 › OUT 6: off, 0.0 DB | key |
| IN 12 › OUT 7: off, 0.0 DB | key |
| IN 12 › OUT 8: off, 0.0 DB | key |
| IN 12 › OUT 9: off, 0.0 DB | key |
| IN 12 › OUT 10: off, 0.0 DB | key |
| IN 12 › OUT 11: off, 0.0 DB | key |
| IN 12 › OUT 12: off, 0.0 DB | key |
| IN 12 › OUT 13: off, 0.0 DB | key |
| IN 12 › OUT 14: off, 0.0 DB | key |
| IN 12 › OUT 15: off, 0.0 DB | key |
| IN 12 › OUT 16: off, 0.0 DB | key |
| IN 13 › OUT 1: off, 0.0 DB | key |
| IN 13 › OUT 2: off, 0.0 DB | key |
| IN 13 › OUT 3: off, 0.0 DB | key |
| IN 13 › OUT 4: off, 0.0 DB | key |
| IN 13 › OUT 5: off, 0.0 DB | key |
| IN 13 › OUT 6: off, 0.0 DB | key |
| IN 13 › OUT 7: off, 0.0 DB | key |
| IN 13 › OUT 8: off, 0.0 DB | key |
| IN 13 › OUT 9: off, 0.0 DB | key |
| IN 13 › OUT 10: off, 0.0 DB | key |
| IN 13 › OUT 11: off, 0.0 DB | key |
| IN 13 › OUT 12: off, 0.0 DB | key |
| IN 13 › OUT 13: off, 0.0 DB | key |
| IN 13 › OUT 14: off, 0.0 DB | key |
| IN 13 › OUT 15: off, 0.0 DB | key |
| IN 13 › OUT 16: off, 0.0 DB | key |
| IN 14 › OUT 1: off, 0.0 DB | key |
| IN 14 › OUT 2: off, 0.0 DB | key |
| IN 14 › OUT 3: off, 0.0 DB | key |
| IN 14 › OUT 4: off, 0.0 DB | key |
| IN 14 › OUT 5: off, 0.0 DB | key |
| IN 14 › OUT 6: off, 0.0 DB | key |
| IN 14 › OUT 7: off, 0.0 DB | key |
| IN 14 › OUT 8: off, 0.0 DB | key |
| IN 14 › OUT 9: off, 0.0 DB | key |
| IN 14 › OUT 10: off, 0.0 DB | key |
| IN 14 › OUT 11: off, 0.0 DB | key |
| IN 14 › OUT 12: off, 0.0 DB | key |
| IN 14 › OUT 13: off, 0.0 DB | key |
| IN 14 › OUT 14: off, 0.0 DB | key |
| IN 14 › OUT 15: off, 0.0 DB | key |
| IN 14 › OUT 16: off, 0.0 DB | key |
| IN 15 › OUT 1: off, 0.0 DB | key |
| IN 15 › OUT 2: off, 0.0 DB | key |
| IN 15 › OUT 3: off, 0.0 DB | key |
| IN 15 › OUT 4: off, 0.0 DB | key |
| IN 15 › OUT 5: off, 0.0 DB | key |
| IN 15 › OUT 6: off, 0.0 DB | key |
| IN 15 › OUT 7: off, 0.0 DB | key |
| IN 15 › OUT 8: off, 0.0 DB | key |
| IN 15 › OUT 9: off, 0.0 DB | key |
| IN 15 › OUT 10: off, 0.0 DB | key |
| IN 15 › OUT 11: off, 0.0 DB | key |
| IN 15 › OUT 12: off, 0.0 DB | key |
| IN 15 › OUT 13: off, 0.0 DB | key |
| IN 15 › OUT 14: off, 0.0 DB | key |
| IN 15 › OUT 15: off, 0.0 DB | key |
| IN 15 › OUT 16: off, 0.0 DB | key |
| IN 16 › OUT 1: off, 0.0 DB | key |
| IN 16 › OUT 2: off, 0.0 DB | key |
| IN 16 › OUT 3: off, 0.0 DB | key |
| IN 16 › OUT 4: off, 0.0 DB | key |
| IN 16 › OUT 5: off, 0.0 DB | key |
| IN 16 › OUT 6: off, 0.0 DB | key |
| IN 16 › OUT 7: off, 0.0 DB | key |
| IN 16 › OUT 8: off, 0.0 DB | key |
| IN 16 › OUT 9: off, 0.0 DB | key |
| IN 16 › OUT 10: off, 0.0 DB | key |
| IN 16 › OUT 11: off, 0.0 DB | key |
| IN 16 › OUT 12: off, 0.0 DB | key |
| IN 16 › OUT 13: off, 0.0 DB | key |
| IN 16 › OUT 14: off, 0.0 DB | key |
| IN 16 › OUT 15: off, 0.0 DB | key |
| IN 16 › OUT 16: off, 0.0 DB | key |
| ON: the input in the output | key |
| click to type the level, dB | key |
| LEVEL | knob |
| click to type the delay, ms | key |
| DELAY | knob |
| MIX-MINUS: output n is the return of input n; it follows the routes and keeps your levels | key |
| 1:1: each output gets its own input | key |
| CLEAR: every crosspoint off | key |

**M826 Matrix Mixer Inputs**

| Control | Kind |
|---|---|
| IN 1: click to pick a flow, NO TAP: get the Ward-Beck Audio Tap for Linux | key |
| IN 2: click to pick a flow, NO TAP: get the Ward-Beck Audio Tap for Linux | key |
| IN 3: click to pick a flow, NO TAP: get the Ward-Beck Audio Tap for Linux | key |
| IN 4: click to pick a flow, NO TAP: get the Ward-Beck Audio Tap for Linux | key |
| IN 5: click to pick a flow, NO TAP: get the Ward-Beck Audio Tap for Linux | key |
| IN 6: click to pick a flow, NO TAP: get the Ward-Beck Audio Tap for Linux | key |
| IN 7: click to pick a flow, NO TAP: get the Ward-Beck Audio Tap for Linux | key |
| IN 8: click to pick a flow, NO TAP: get the Ward-Beck Audio Tap for Linux | key |

**M826 Matrix Mixer Outputs**

| Control | Kind |
|---|---|
| MTX 1: the flow wbs-matrix-out1; click to type a name | key |
| 2 channels: click to pick | key |
| MTX 2: the flow wbs-matrix-out2; click to type a name | key |
| MTX 3: the flow wbs-matrix-out3; click to type a name | key |
| MTX 4: the flow wbs-matrix-out4; click to type a name | key |
<!-- /made:controls -->

## Ins and outs

<!-- made:io -->
| Module |  | Flow | Channels | Rate |
|---|---|---|---|---|
| M826 | in | the MXL flow that you pick | 2 | – |
| M826 | out | `wbs-matrix-out1`, `wbs-matrix-out2`, `wbs-matrix-out3`, `wbs-matrix-out4`, `wbs-matrix-out5`, `wbs-matrix-out6`, `wbs-matrix-out7`, `wbs-matrix-out8`, … 8 more | 2 | – |
| M826 | in | the MXL flow that you pick | – | – |

Control by a protocol: each line of [Parameters](#parameters) has the same path in NMOS IS-12, NMOS IS-07 (a tally), Ember+ and SMPTE ST 2138. By RPC, `matrix/out/1/channels` is `GetMatrixOut1Channels` and `SetMatrixOut1Channels`; by OSC, the address `/matrix/out/1/channels`.
<!-- /made:io -->

## API

<!-- made:api -->
The Tap answers on `http://localhost:8467`. The answers below are from a Tap with no settings, cut where "…" stands. Send a body with `curl -s localhost:8467/<route> -d '<body>'`.

**`GET /api/matrix`**

```json
{
  "inputs": [{ "n": 1, "flow": "", "label": "", "channels": 0, "dbfs": -120 }, "… 15 more"],
  "outputs": [{ "n": 1, "flow": "wbs-matrix-out1", "name": "MTX 1", "channels": 2, "dbfs": -120 }, "… 15 more"],
  "xp": [[{ "…": "3 keys" }, "… 15 more"], "… 15 more"],
  "error": ""
}
```

**`POST /api/matrix`**. The answer is the new state, as `GET` gives it.

```jsonc
{"in":1,"flow":"wbs-flow-ref-tone"}
{"out":1,"name":"MTX 1"}
```
<!-- /made:api -->

## Parameters

<!-- made:params -->
| Path | Label | Kind | Range | Unit | Step |  |
|---|---|---|---|---|---|---|
| `matrix/preset` | M826 · PRESET | enum | mixminus, diagonal, clear | – | – | set |
| `matrix/in/<n>`, n = 1 … 16 | M826 IN 1 · INPUT | text | – | – | – | get, set |
| `matrix/out/<n>/name`, n = 1 … 16 | M826 OUT 1 · NAME | text | – | – | – | get, set |
| `matrix/out/<n>/channels`, n = 1 … 16 | M826 OUT 1 · CHANNELS | number | 1 … 16 | – | 1 | get, set |
| `matrix/<n>/<m>/on`, n = 1 … 16; m = 1 … 16 | M826 1→1 · ON | bool | true, false | – | – | get, set |
| `matrix/<n>/<m>/level`, n = 1 … 16; m = 1 … 16 | M826 1→1 · LEVEL | number | −80 … 10 | dB | 0.1 | get, set |
| `matrix/<n>/<m>/delay`, n = 1 … 16; m = 1 … 16 | M826 1→1 · DELAY | number | 0 … 1000 | ms | 0.1 | get, set |

All of them, with their values now: `GET /api/params`.
<!-- /made:params -->

## Hooks and handles

<!-- made:hooks -->
### DSP and engine

Crate [`wbs-m826`](https://github.com/WardBeckSystems/M826-Matrix-Mixer.WBSps.ca/tree/main/rust/src)

| Public item | What it does |
|---|---|
| `const INPUTS: usize = 16` | The number of inputs. |
| `const OUTPUTS: usize = 16` | The number of outputs. |
| `const RATE: u32 = 48_000` | The rate of the matrix, hertz. |
| `const LONGEST_DELAY_MILLISECONDS: f64 = 1000.0` | The longest crosspoint DELAY, milliseconds. |
| `const OFF_DECIBELS: f64 = -80.0` | The bottom of LEVEL, decibels: OFF. |
| `const TOP_DECIBELS: f64 = 10.0` | The top of LEVEL, decibels. |
| `const RAMP: usize = 480` | The length of every gain ramp and delay cross-fade, samples (10 milliseconds). |
| `struct Crosspoint` | One crosspoint as set: ON, LEVEL (decibels), DELAY (milliseconds). |
| `const OFF: Crosspoint = Crosspoint` (`Crosspoint`) | Off, 0 decibels, no delay. |
| `fn gain(&self) -> f64` (`Crosspoint`) | Gives the gain the crosspoint goes to. |
| `fn samples(&self) -> usize` (`Crosspoint`) | Gives the DELAY in samples. |
| `struct Matrix` | The matrix: the crosspoints, their ramps and each input's rings. |
| `fn new() -> Matrix` (`Matrix`) | Every crosspoint off. |
| `fn preset(&mut self, name: &str) -> Result<(), String>` (`Matrix`) | Sets a preset: "mixminus", "diagonal" (1:1) or "clear". |
| `fn process(&mut self, inputs: &[Vec<Vec<f64>>], output_widths: &[usize], frame_count: usize) -> Vec<Vec<Vec<f64>>>` (`Matrix`) | Mixes one block of `frame_count` frames: `inputs[input]` the channels of that input (empty: no input), `output_widths[output]` the number of channels of that output. |
| `fn plug()` | Registers the plugin, its signal path and its parameters, and starts the matrix 3 seconds later (the MXL engine up). |
| `const MOST_OUTPUT_CHANNELS: usize = 16` | The most channels of an output. |
| `fn output_flow(output: usize) -> String` | Gives the MXL flow identifier of output `output` (0 … 15): "wbs-matrix-out&lt;output+1>". |
| `struct Input` | One input: its flow, the label it had, its width and peak. |
| `struct Output` | One output: its name (the flow's label), width, peak, and its flow once made. |
| `fn status() -> Value` | Gives GET /api/matrix. |
| `fn devices() -> Vec<wbs_plugin::Device>` | Gives the devices of the matrix: each input and each output. |
| `fn post(body: &Map<String, Value>) -> Result<Value, String>` | POST /api/matrix: applies the change, saves and gives the status. |
| `fn start()` | Starts the bucket once: restores matrix.json, starts the worker. |

### Face

| Export | File | What it is |
|---|---|---|
| `class MatrixView` | [web/index.ts](web/index.ts) | The MATRIX bucket view. |
| `const INPUTS` | [web/matrix.ts](web/matrix.ts) | The size of the matrix. |
| `const OFF_DECIBELS` | [web/matrix.ts](web/matrix.ts) | LEVEL, decibels (OFF at the bottom), and DELAY, milliseconds. |
| `const fresh` | [web/matrix.ts](web/matrix.ts) | Gives the bucket before the first reply: nothing routed, outputs stereo. |
| `const matrix` | [web/matrix.ts](web/matrix.ts) | The one client of the MATRIX bucket. |

`data-*` handles (the code looks for them): `data-mtx-bar`, `data-mtx-in`, `data-mtx-knob`, `data-mtx-name`, `data-mtx-on`, `data-mtx-preset`, `data-mtx-type`, `data-mtx-width`, `data-mtx-xp`.

`data-*` marks (the face writes them; the XTM's shell or CSS reads them): `data-rack-units`, `data-title`.
<!-- /made:hooks -->

## Build with it

<!-- made:build -->
The crate `wbs-m826` is a member of the workspace of the [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap), where this repo is `modules/Matrix-Mixer.WBSps.ca`. It builds there, not alone. Another crate of the workspace uses it with:

```toml
[dependencies]
wbs-m826 = { path = "../../Matrix-Mixer.WBSps.ca/rust" }
```

The example [rust/src/lib.rs](rust/src/lib.rs):

```rust
use wbs_m826::{Matrix, INPUTS, OUTPUTS};

let mut matrix = Matrix::new();
matrix.preset("mixminus").unwrap(); // each output: all inputs but its own
let mut inputs: [_; INPUTS] = Default::default(); // an empty input has no audio
inputs[0] = [[0.5; 480].into()].into(); // input 1: one channel, 480 samples
inputs[1] = [[0.25; 480].into()].into(); // input 2
let mixed = matrix.process(&inputs, &[1; OUTPUTS], 480); // 16 outputs, one channel each
assert_eq!(mixed[0][0][479], 0.25); // output 1 has input 2, not its own
assert_eq!(mixed[1][0][479], 0.5); // output 2 has input 1
assert_eq!(mixed[2][0][479], 0.75); // output 3 has both
```

Build and test:

```sh
git clone --recurse-submodules https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap && cd Ward-Beck-Audio-Tap
cargo test -p wbs-m826

# the face, in the XTM
git clone --recurse-submodules https://github.com/WardBeckSystems/XTM.WBSps.ca && cd XTM.WBSps.ca
npm install && npx vite
```
<!-- /made:build -->

## Reuse it

<!-- made:reuse -->
- **As a Tap plugin**: `wbs-m826` plugs into the Audio Tap. Put it in the dependencies of `host/`; the host finds its `plug()`. Leave it out, and the Tap runs without it.
- **As a face**: the XTM mounts this repo as `Matrix-Mixer.WBSps.ca/`. The face imports the parts that it shares (the module shell, the dot screens) from the `src/` of the XTM, so it runs inside the XTM or a page with that folder. The XTM uses it so (`src/app.ts`):

  ```ts
  mountLazy(document.getElementById('matrixStage'), () => import('../Matrix-Mixer.WBSps.ca/web'), (loaded, element) => new loaded.MatrixView(element).build());
  ```
- **Licence**: Apache 2.0 ([LICENSE](LICENSE), [NOTICE](NOTICE)). Keep the notices. Ward-Beck Systems is a trademark; the licence does not cover the name.
<!-- /made:reuse -->

- **In another program:** use the crate `wbs-m826`. `Matrix` is the mixer alone, with no flows, files or threads. The top
  of [rust/src/lib.rs](rust/src/lib.rs) has an example that runs as a test. The crate builds in the workspace of the
  [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap).
- **From a control system:** use the API above, or the same settings as parameters.
- **On the next bucket:** pick `wbs-matrix-out1 … 16`, under the names that you gave them, on any input selector.

## Test

<!-- made:test -->
The tests and the procedure by hand: [TEST.md](TEST.md). From the XTM's folder:

```sh
node tools/module-test.mjs Matrix-Mixer.WBSps.ca
```
<!-- /made:test -->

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
M423K.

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

- The answer to `POST` is the new state, as `GET` gives it.
- Send one action in each body. The order of priority is `preset`, `in`, `out`, `xp`.
- `name` is 1 to 64 bytes. `db` is −80 to 10. `ms` is 0 to 1000.

The Tap checks the whole body first, so a bad field changes nothing. An output of the matrix cannot be one of its own
inputs, because that would make a loop.

Every control is a registry parameter: `matrix/<in>/<out>/on|level|delay`, `matrix/in/<n>`, `matrix/out/<n>/name|channels`
and `matrix/preset`. That makes each one reachable through IS-12, IS-07, RPC, the STREAM DECK and LOGIC.

The tests are described in [TEST.md](TEST.md).

## Install and deploy

The matrix engine is part of the Ward-Beck Audio Tap. You do not install it separately.

1. Install the Audio Tap. Do the steps in the [Quick Start of the Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap#readme).
2. Open the XTM at [#matrix](https://xtm.wbsps.ca/#matrix).

To deploy a change (maintainer):

1. Commit the change in its repository. Then move the submodule pointer in the XTM and in the Tap.
2. Engine: in the Tap, run `cargo build --release`. Then run `bash linux/install.sh`.
3. Face: in the XTM, run `python3 deploy.py --dry-run --no-bump`. This builds and tests, but does not upload.
4. Run `python3 deploy.py` to upload the XTM.

## MIDI 2.0

MIDI (Musical Instrument Digital Interface) 2.0 profile: [midi/README.md](midi/README.md) and
[midi/profile.json](midi/profile.json). A tool writes these files. Do not edit them.

- The profile is a draft. It uses the development manufacturer identifier 7D.
- The profile is not registered with the MIDI Association.
- Bucket MIXERS (7), profile `7D 00 00 07 01`.
- The [MIDI module](https://github.com/WardBeckSystems/MIDI.WBSps.ca) of the Tap serves the MIDI devices.

## Test this repository alone

A clone of this repository is enough: the shared crates come from git. On Linux, first install `libasound2-dev libudev-dev pkg-config`.

```sh
cargo test --locked --manifest-path rust/Cargo.toml
```

## Licence

Apache License 2.0, © 2016 Tony Kuzub (see LICENSE and NOTICE).
