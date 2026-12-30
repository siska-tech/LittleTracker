# Third-party notices

LittleTracker is licensed under the Apache License 2.0 (`LICENSE`). It contains
the following works of others. Include this file and the listed licence texts
with every copy of the product.

| Work | Where in the product | Licence | Text |
| --- | --- | --- | --- |
| k6x8 (2023-10-19), Num Kadoma | compact 6x8 ASCII tracker font (`studio/src/font6x8.bin`) | free use, copy and distribution, no warranty | `licenses/K6X8.txt` |
| M+ BITMAP FONTS, COZ (origin of k6x8's design) | the same | free use, copy and distribution, no warranty | `licenses/MPLUS-BITMAP.txt` |
| LittleDO Text, a modified subset of GNU Unifont-JP 17.0.01 | host tools/tests only (`assets/mixed.ldf`; not bundled in `LTRACKER.XAP`) | OFL-1.1 | `licenses/LITTLEDO-TEXT-NOTICE.md`, `licenses/OFL-1.1.txt` |

`studio/src/font6x8.bin` is the ASCII subset of `k6x8.bin` (96 glyphs, 768 B)
with row bit order reversed and shifted by one bit, and glyph `0x7F` blanked —
identical to the terminal font used in LittleDOʳS.

At runtime on LittleDOʳS, LittleTracker maps the system font `/assets/face.ldf`
(LittleDO Text, derived from GNU Unifont-JP 17.0.01, SIL OFL-1.1) read-only from
the operating environment; it is not bundled inside `LTRACKER.XAP`.

All demo songs, sound effects, instrument presets, wavetables, UI graphics,
icons and translations in this repository are original works by Siska Tech Lab.
See [docs/ASSET-LICENSES.md](docs/ASSET-LICENSES.md) for details.
