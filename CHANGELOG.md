# Changelog

## 0.1.0 — 2026-12-31

First public standalone release of LittleTracker for LittleDOʳS (PicoCalc +
Raspberry Pi Pico 2 / RP2350).

- `no_std`, allocation-free, fixed-point synthesis engine (`littletracker-engine`):
  PSG (pulse with duty, triangle, saw, LFSR noise), Wavetable, 2-op FM, and PCM,
  with 8 tracker voices + 4 game SFX voices, PolyBLEP anti-aliasing, soft limiter,
  and reusable `GameAudio` API.
- 8-screen Tracker Studio (`littletracker-studio`) for 320x320 keyboard handhelds:
  Pattern, Song, Instruments (20 presets + tick macros), Waves & Samples, Mixer
  (oscilloscope, 8/16/32-band spectrum, piano roll, mute/solo), Files, Settings,
  and Keys help, with EN/JA/VI UI, Dark/Light themes, QWERTY piano entry, and Undo.
- Relocatable LittleDOʳS SD capsule (`LTRACKER.XAP`) and launcher sidecar
  (`ltracker.xai`) for zero-reflash installation on the microSD card.
- Host CLI (`lttool`) for WAV rendering, validation, LTM1 game bank packing,
  4-channel ProTracker MOD import, fuzzing, benchmarking, and host preview rendering.
- Five original demo songs (`Silicon Dawn`, `Crystal Cavern`, `Iron Colossus`,
  `Midnight Terminal`, `Beyond the Horizon`) and a demo game audio bank (`DEMO.LTM`).
