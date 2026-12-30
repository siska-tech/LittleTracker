# LittleTracker アセットとライセンス

## 1. このプロジェクトで作ったもの

| アセット | 場所 | 由来 |
|---|---|---|
| ソースコード（engine・studio・xap・tools） | `littletracker/` | 新規実装。既存トラッカー製品のコード・画面素材は使っていない |
| デモ曲 5 曲（Silicon Dawn・Crystal Cavern・Iron Colossus・Midnight Terminal・Beyond the Horizon） | `tools/src/demos/*.rs`（曲データの生成コード）、`assets/songs/` | 新規作曲。既存曲の旋律・和声進行の引用・模倣はしていない。曲は Rust の DSL で書かれ、ビルドごとに同じバイト列を生成する |
| 効果音 9 種（Jump・Coin・Laser・Explosion・Hit・Power-up・Menu move・Menu select・Alarm） | `tools/src/game_demo.rs` | 新規 |
| 音色プリセット 20 個、波形 6 個 | `engine/src/presets.rs` | 新規（パラメーターと加算合成の倍音比）。サンプル音源は含まない |
| UI デザイン・配色・アイコン | `studio/src/theme.rs`・`studio/src/screens/`・SD キットの `.xai` | 新規 |
| 翻訳（EN/JA/VI） | `studio/src/i18n.rs` | 新規 |

ライセンス: 本リポジトリのソースコード・デモ曲・効果音・プリセット・UI は Apache License 2.0（`LICENSE`）で公開する。

## 2. 既存の LittleDOʳS 資産の再利用（同梱しない・参照するもの）

| アセット | 使い方 | ライセンス |
|---|---|---|
| `/assets/face.ldf`（LittleDO Text、LDF1 8×16） | 実行時に VFS immutable MAP で読取専用に参照。XAP には含めない | SIL Open Font License 1.1（`sdk/template/assets/phase9/NOTICE.md`、GNU Unifont-JP 17.0.01 由来） |
| `littledors-sdk`（ABI ラッパー） | ビルド時の依存 | リポジトリのライセンスに従う |
| RP2350JS 命令モデル（`scripts/m6-model-sram.cjs`） | 検証時だけ | 同上 |

ホストのスクリーンショットと動画は、`sdk/template/assets/phase9/mixed.ldf`（上と同じ OFL のフォント）で描画している。
動画と画像は `dist/` に生成され、リポジトリには入れない。

## 3. 同梱する第三者アセット

| アセット | 場所 | 状態 |
|---|---|---|
| k6x8（ASCII 96 字、6×8） | `studio/src/font6x8.bin`（XAP に `include_bytes!`） | LittleDOʳS 端末フォントと同じバイナリ（SHA-256 `a22a478a…6834c56`）。Copyright (C) 2000-2023 Num Kadoma（由来: M+ BITMAP FONTS, COZ）。自由利用・複製・再配布可・無保証。ライセンス全文は `licenses/K6X8.txt`・`licenses/MPLUS-BITMAP.txt` および `THIRD-PARTY-NOTICES.md` に収録 |

## 4. 使っていないもの

- 既存トラッカー（FastTracker II、ProTracker、LSDJ、Furnace、DefleMask など）のコード、画面、フォント、サンプル、デモ曲。
  エフェクト記法は FT2 の慣例に合わせたが、実装は独自（EFFECT-REFERENCE.md）。「互換」は主張しない。
- MOD 取込みのテストは、テストコード内で生成した合成 MOD だけを使う（第三者の MOD ファイルは含まない）。
