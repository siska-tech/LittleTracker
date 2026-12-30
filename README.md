# LittleTracker

**A chiptune music tracker and reusable `no_std` synthesis engine for [LittleDOʳS](https://github.com/siska-tech/LittleDOrS) on the ClockworkPi PicoCalc (Raspberry Pi Pico 2 / RP2350).**

[![SISKA TECH, Independent Computing Lab](docs/images/siska-tech.svg)](https://siska-tech.github.io/)

[日本語](README.ja.md) · [YouTube Demo Video](https://youtu.be/kQ59XP9ejIQ)

LittleTracker turns a PicoCalc running LittleDOʳS into a pocket 8-channel music
tracker and chip synthesizer. Copy the SD kit onto your SD card and launch
it from the LittleDOʳS home screen — no reflashing required.

It is a hobby project, built in pure Rust (`no_std`, zero `unsafe`, zero
floating-point in the audio path). Its engine crate (`littletracker-engine`) can
also be embedded directly into LittleDOʳS games for BGM and sound effects.

![Pattern Editor](docs/images/pattern.png) ![Mixer and Spectrum](docs/images/mixer.png) ![Instrument Editor](docs/images/instrument.png) ![Wave Editor](docs/images/wave.png) ![Song Order](docs/images/song.png)

## Features

- **Pure-Rust fixed-point synth engine (`engine/`)**: `no_std`, zero external
  dependencies, zero `unsafe`, zero floating-point.
  - **Synthesis**: PSG (pulse with duty, triangle, saw, LFSR noise), editable
    Wavetable, 2-op FM, and 8-bit PCM samples.
  - **Voices**: 8 tracker channels + 4 dedicated SFX voices (`GameAudio` API),
    PolyBLEP anti-aliasing, soft limiter, drift-free tempo clock.
- **8-screen Tracker Studio (`studio/`)** built for 320x320 keyboard handhelds:
  - Pattern editor (2 / 4 / 8 channel views, QWERTY piano keyboard entry, block
    select/copy/transpose, Undo/Redo)
  - Song order & metadata, Instrument editor (20 presets + per-tick macros),
    Wavetable & sample editor
  - Mixer with mute/solo, VU meters, full-width oscilloscope, 8/16/32-band
    spectrum analyzer, and piano roll
  - File manager (internal `/data/ltracker` save + read-only `/sd/ltracker` demo
    songs + `.LTM` game bank & 30 s `.WAV` export)
  - Settings & Key reference — **English, Japanese, and Vietnamese** UI, Dark
    and Light themes
- **Native SD card app (`xap/`)**: relocatable Thumb capsule `LTRACKER.XAP`
  (168 KiB) launched directly from the SD card on LittleDOʳS 0.1.0.
- **Host CLI (`tools/`, `lttool`)**: offline WAV rendering, song validation,
  `.LTM1` game bank conversion, 4-channel ProTracker `.MOD` import, fuzzing,
  and host simulation.
- **5 original demo songs (`assets/songs/`)**: *Silicon Dawn*, *Crystal Cavern*,
  *Iron Colossus*, *Midnight Terminal*, and *Beyond the Horizon*, plus a demo
  game audio bank (`DEMO.LTM`).

## Status

Version **0.1.0** for **ClockworkPi PicoCalc + Raspberry Pi Pico 2 (RP2350)**
running **[LittleDOʳS 0.1.0](https://github.com/siska-tech/LittleDOrS/releases/tag/v0.1.0)**.
The original Raspberry Pi Pico (RP2040) is not supported.

- **Host tests**: 51 tests PASS (engine, studio, XAP key mapping, 50,000 format
  fuzz cases, 60,000 UI fuzz steps, 1-hour continuous playback, audio quality).
- **ARM instruction model (RP2350JS)**: PASS (relocated `LTRACKER.XAP` boot,
  audio queue, VFS save/load, fault injection, resource release).
- **Real PicoCalc hardware**: **full qualification is pending (`HW-PENDING`)**.
  Initial boot and Mixer playback were observed on a PicoCalc RP2350, and an
  oscilloscope width bug spotted there was fixed; formal hardware checks H1–H10
  in [docs/QUALIFICATION.md](docs/QUALIFICATION.md) have not yet been completed.

This is a hobby project provided without warranty. Do not switch off the device
or remove the SD card while saving. See
[docs/KNOWN-LIMITATIONS.md](docs/KNOWN-LIMITATIONS.md).

## Install on PicoCalc (SD card)

1. Install [LittleDOʳS 0.1.0](https://github.com/siska-tech/LittleDOrS/releases/tag/v0.1.0)
   on your PicoCalc (Raspberry Pi Pico 2).
2. Download `littletracker-0.1.0-sdkit.zip` from
   [Releases](https://github.com/siska-tech/LittleTracker/releases).
3. Copy the contents of the `sd/` folder to the root of your SD card:
   ```text
   /bin/ltracker.xap       LittleTracker executable capsule
   /bin/ltracker.xai       Launcher entry (EN/JA/VI names and icon)
   /ltracker/SILICON.LTR   Demo song: Silicon Dawn
   /ltracker/CRYSTAL.LTR   Demo song: Crystal Cavern
   /ltracker/IRON.LTR      Demo song: Iron Colossus
   /ltracker/MIDNIGHT.LTR  Demo song: Midnight Terminal
   /ltracker/BEYOND.LTR    Demo song: Beyond the Horizon
   /ltracker/DEMO.LTM      Demo game audio bank (5 songs + 9 SFX)
   ```
4. Insert the SD card, power on, and launch **LittleTracker** from the **Media**
   category on the LittleDOʳS home screen.
   Songs you create are saved to internal storage (`/data/ltracker`); demo files
   on the SD card are read-only.

## Build from source

### Host tools and tests (no external dependencies)

```sh
cargo test --release
cargo build --release -p littletracker-tools
```

Use `lttool` on your PC to render songs, import 4-channel `.MOD` files, or pack
`.LTM1` game audio banks:

```sh
lttool render assets/songs/silicon-dawn.ltrk out.wav
lttool render assets/songs/silicon-dawn.ltrk out-16k.wav --rate 16000
lttool info assets/songs/silicon-dawn.ltrk
lttool import-mod input.mod output.ltrk
lttool convert bank.ltm1 song1.ltrk song2.ltrk
lttool demo dist/demo
```

### Build `LTRACKER.XAP` and the SD kit

Building the ARM Thumb XAP capsule requires the `thumbv6m-none-eabi` Rust target,
Node.js, and a checkout of [LittleDOʳS v0.1.0](https://github.com/siska-tech/LittleDOrS)
(for `module-stdapps.x`, `stack-bound.cjs`, and `littledors-pack`):

```sh
rustup target add thumbv6m-none-eabi
LITTLEDORS_DIR=/path/to/LittleDOrS ./xap/build.sh
./sdkit/build.sh
```

## Documentation (`docs/`)

Most detailed reference documents are currently written in Japanese:

| Document | Topic |
| --- | --- |
| [USER-GUIDE.md](docs/USER-GUIDE.md) | Getting started & workflow |
| [KEYBOARD-REFERENCE.md](docs/KEYBOARD-REFERENCE.md) | Full keymap (PicoCalc & host) |
| [TRACKER-SPEC.md](docs/TRACKER-SPEC.md) | Data model, editing, screens |
| [EFFECT-REFERENCE.md](docs/EFFECT-REFERENCE.md) | Effect commands & differences from FT2 |
| [INSTRUMENT-REFERENCE.md](docs/INSTRUMENT-REFERENCE.md) | Synth parameters & 20 built-in presets |
| [AUDIO-ENGINE.md](docs/AUDIO-ENGINE.md) | Fixed-point audio engine architecture |
| [FILE-FORMAT.md](docs/FILE-FORMAT.md) | LTRK, LTM1, WAV, MOD formats |
| [GAME-AUDIO-SDK.md](docs/GAME-AUDIO-SDK.md) | Embedding `littletracker-engine` in games |
| [ARCHITECTURE.md](docs/ARCHITECTURE.md) / [RESOURCE-BUDGET.md](docs/RESOURCE-BUDGET.md) | Architecture & memory budget |
| [PERFORMANCE-REPORT.md](docs/PERFORMANCE-REPORT.md) / [AUDIO-QUALITY-REPORT.md](docs/AUDIO-QUALITY-REPORT.md) / [QUALIFICATION.md](docs/QUALIFICATION.md) | Measurements & qualification |
| [ASSET-LICENSES.md](docs/ASSET-LICENSES.md) / [KNOWN-LIMITATIONS.md](docs/KNOWN-LIMITATIONS.md) | Assets & known limitations |

## License

Copyright 2026 Siska Tech Lab.

Licensed under the [Apache License 2.0](LICENSE). Third-party components
(including the `k6x8` 6x8 bitmap font) are listed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
