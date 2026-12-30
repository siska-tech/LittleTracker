# LittleTracker 資源予算

LT-0 の設計監査から決めた予算。実測値は PERFORMANCE-REPORT.md に記録し、ここでは予算と実測の対比だけを持つ。

## 1. 前提

| 項目 | 値 | 出典 |
|---|---|---|
| 対象 | PicoCalc RP2350 GENERAL | 製品構成 |
| CPU | Cortex-M33 150 MHz。XAP は thumbv6m 命令 | Border Guard 実機記録 |
| アプリの連続 RAM | 335,872 B（IME 常駐時 319,488 B） | PRODUCT-RESOURCE-BUDGET.md §4 |
| 音声出力 | 16 kHz ステレオ、PWM 8 bit、リング 4,096 フレーム | `audio_abi.rs` |
| 描画 | 320×320 RGB565、640 B/TRANSFER | Display 1.0 |
| Flash | XAP は SD から RAM カプセルとして実行。内蔵 Flash の配置を要求しない | APP-15 |

## 2. RAM 予算（XAP の像 + bss + PSP）

| 領域 | 予算 | 内容 |
|---|---:|---|
| コード + rodata | 128 KiB | エンジン、studio、littledors-gui、k6x8 |
| Song（編集用） | 124 KiB | Pattern プール 8,192 セル × 7 B = 57,344 B、Sample Bank 49,152 B、Instrument 64、Wave 16 × 256 B、Order 128 × 8 |
| エンジン状態 | 4 KiB | 8 + 4 ボイス、ミキサー、メーター |
| Undo 履歴 | 8 KiB | セル単位の差分 1,024 件（Song の複製はしない） |
| クリップボード | 4 KiB | 最大 8 ch × 64 行 |
| 可視化 | 2 KiB | オシロ 256 点 × (Master + 8 ch)、16 帯スペクトラム |
| ファイル I/O | 2 KiB | 512 B 窓 × 2、エンコーダーの作業域 |
| 描画 | 2 KiB | 1 行帯（640 B + ヘッダ）、行ハッシュ 320 × 8 B |
| PSP | 12 KiB | 静的上限 × 1.25 以下 |
| **合計** | **≤ 300 KiB** | 4E 実機の空き 323,584 B に対し 23 KiB 以上の余裕 |

## 3. Song の容量（初版で確定）

| 項目 | 上限 | 根拠 |
|---|---:|---|
| チャンネル | 8（エンジンは 16 ボイスまで） | 320 px で 4 ch × 2 ページ。16 ch は性能評価後 |
| 行/Pattern | 16・32・64・128 | ソング共通 |
| Pattern | 255 番号、プール 8,192 セル（64 行なら 128 個、32 行なら 255 個） | 書かれた Pattern だけが容量を使う |
| Order | 128 | |
| Instrument | 64 | |
| Wave | 16 × 最大 256 サンプル | |
| Sample | 32、合計 48 KiB | 16 kHz で約 3 秒（8 bit） |

## 4. 音声の CPU 予算

16 kHz × 8 ボイス。1 STEP での合成は最大 16 × 128 フレーム。CPU 使用率 25% 以下（150 MHz で 37.5 M 命令/s、16 kHz で 2,343 命令/サンプル）を Standard の上限とする。実測は PERFORMANCE-REPORT.md。

## 5. 実測との対比（XAP ビルド 2026-12-25、`target/xap/xap-budget.txt`）

| 領域 | 予算 | 実測 | 差の理由 |
|---|---:|---:|---|
| コード + rodata | 128 KiB（131,072 B） | 129,480 B（code 111,912 + rodata 17,568） | 予算内。描画は littledors-gui ではなく自前の `studio/src/gfx.rs`（帯描画）にした |
| data | — | 38,000 B | 予算表になかった項目。Studio（23,424 B）と XAP の App 状態の初期値 |
| Song（bss） | 124 KiB（126,976 B） | 127,916 B | Order・Instrument の付帯情報の分だけ超過（全 0 で有効な Song を `.bss` に置く） |
| Undo 履歴 | 8 KiB | 14,408 B | セル 512 件 + 音色スナップショット 6 件 + 波形 3 件（音色の Undo を加えたため増加） |
| クリップボード | 4 KiB | 3,586 B | 512 セル（8 ch × 64 行） |
| 可視化 | 2 KiB | 748 B | ボイス別オシロを `voice-scope` feature に分け、XAP では無効 |
| エンジン状態 | 4 KiB | 3,760 B（Player<12>） | |
| 描画 | 2 KiB | 約 8.3 KiB | 8 行の帯（5,120 B）+ 1 行パケット（664 B）+ 行ハッシュ 320 × 8 B（2,560 B） |
| PSP | 12 KiB | 10,752 B（静的上限 7,660 B、使用の最大 4,392 B） | 上限 × 1.25 = 9,575 B 以上 |
| **合計** | **≤ 300 KiB（307,200 B）** | **306,152 B** | 予算内（余り 1,048 B）。4E 実機の空き 323,584 B に対し 17,432 B の余裕 |

余りが小さいので、機能を足すときは先に削る場所を決める（候補: 帯を 4 行に → 2,560 B、行ハッシュを u32 に → 1,280 B、Undo を 384 件に → 約 1.8 KiB）。
CPU の実測（ARM モデル）は PERFORMANCE-REPORT.md。
