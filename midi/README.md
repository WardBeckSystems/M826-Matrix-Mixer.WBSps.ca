# MIDI 2.0 profile: Matrix-Mixer.WBSps.ca

Draft, under the development manufacturer identifier 7D. Written by `tools/midi2_profiles.py`; do not edit by hand.

## Profile messages (universal System Exclusive sub-ID 2)

| Sub-ID | Message |
|---|---|
| `20` | Profile Inquiry |
| `21` | Reply to Profile Inquiry |
| `22` | Set Profile On |
| `23` | Set Profile Off |
| `24` | Profile Enabled Report |
| `25` | Profile Disabled Report |

## matrix (bucket MIXERS, 7)

Profile `7D 00 00 07 01`. Resources: ResourceList, DeviceInfo, State, X-Blocks.

Blocks and connections: [BLOCKS.md](../BLOCKS.md).

| Parameter | Kind |
|---|---|
| `matrix/N/N/delay` | number |
| `matrix/N/N/level` | number |
| `matrix/N/N/on` | bool |
| `matrix/in/N` | text |
| `matrix/in/N/group` | number |
| `matrix/out/N/channels` | number |
| `matrix/out/N/excluded` | text |
| `matrix/out/N/name` | text |
| `matrix/out/N/own` | number |
| `matrix/preset` | enum |
