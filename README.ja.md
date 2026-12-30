# LittleTracker

**ClockworkPi PicoCalc（Raspberry Pi Pico 2 / RP2350）上の [LittleDOʳS](https://github.com/siska-tech/LittleDOrS) で動く、作曲トラッカーと再利用可能な `no_std` 組込み音源エンジン。**

[![SISKA TECH, Independent Computing Lab](docs/images/siska-tech.svg)](https://siska-tech.github.io/)

[English](README.md) · [YouTube 紹介動画](https://youtu.be/kQ59XP9ejIQ)

SD カードにファイルをコピーするだけで、Flash を書き換えずに LittleDOʳS のホーム画面から起動できます。

![Pattern 画面](docs/images/pattern.png) ![Mixer 画面](docs/images/mixer.png) ![Instrument 画面](docs/images/instrument.png) ![Wave 画面](docs/images/wave.png) ![Song 画面](docs/images/song.png)

## 構成

- **エンジン**（`engine/`）: `no_std`・依存なし・`unsafe` なし・浮動小数点なし。PSG・Wavetable・FM 2-op・PCM、8 + 4 ボイス、PolyBLEP、ソフトリミッター、ずれないテンポ。ゲーム用の BGM/効果音 API つき。
- **スタジオ**（`studio/`）: Pattern・Song・Instruments・Waves & Samples・Mixer・Files・Settings・Keys の 8 画面。EN/JA/VI、Dark/Light、QWERTY 鍵盤入力、Undo、スペクトラム・VU・オシロ・ピアノロール。
- **XAP**（`xap/`）: `LTRACKER.XAP`。SD から RAM カプセルとして起動。Core・Flash 配置・ABI は変更しない。
- **ホスト CLI**（`tools/`、`lttool`）: 検証・情報・変換・WAV 書出し・MOD 取込み・デモ曲・Fuzz・ベンチ・画面と動画の生成。
- **デモ曲 5 曲**（オリジナル）: Silicon Dawn・Crystal Cavern・Iron Colossus・Midnight Terminal・Beyond the Horizon（`assets/songs/`）。

## 状態

**LittleDOʳS 0.1.0**（PicoCalc + Raspberry Pi Pico 2 / RP2350）向け **0.1.0** です。初代 Pico（RP2040）では動作しません。

- ホストテスト 51 件 PASS、ARM 命令モデル（RP2350JS）での XAP 検証 PASS。
- **実機での体系的な資格試験は未完了（HW-PENDING）**です（PicoCalc RP2350 での起動と Mixer 再生の初期確認はあり、そこで見つかったオシロ幅の修正を反映済み。詳細は [docs/QUALIFICATION.md](docs/QUALIFICATION.md)）。
- 趣味のプロジェクトであり無保証です。保存中に電源を切ったり SD カードを抜いたりしないでください。

## 入れ方（SD カード）

1. PicoCalc（Pico 2）に [LittleDOʳS 0.1.0](https://github.com/siska-tech/LittleDOrS/releases/tag/v0.1.0) を導入します。
2. [Releases](https://github.com/siska-tech/LittleTracker/releases) から `littletracker-0.1.0-sdkit.zip` をダウンロードします。
3. 中の `sd/` フォルダの中身（`bin/` と `ltracker/`）を SD カードのルートへコピーします。
4. ランチャーの「メディア」カテゴリから **LittleTracker** を起動します。保存した曲は内蔵 `/data/ltracker` に入ります（SD のデモ曲は読取専用です）。

## ビルド

### ホストツールとテスト（外部依存なし）

```sh
cargo test --release
cargo build --release -p littletracker-tools
```

### `LTRACKER.XAP` と SD キット

`thumbv6m-none-eabi` ターゲット、Node.js、および [LittleDOʳS v0.1.0](https://github.com/siska-tech/LittleDOrS) のソース（`module-stdapps.x`・`stack-bound.cjs`・`littledors-pack`）が必要です。

```sh
rustup target add thumbv6m-none-eabi
LITTLEDORS_DIR=/path/to/LittleDOrS ./xap/build.sh
./sdkit/build.sh
```

## lttool

```sh
lttool render song.ltrk out.wav [--rate 16000]   # WAV 書出し
lttool info / validate <file>                    # 中身の表示・検証
lttool convert out.ltm1 a.ltrk b.ltrk            # ゲーム用バンク
lttool import-mod in.mod out.ltrk                # MOD 取込み
lttool demo <dir>                                # デモ 5 曲（LTRK・LTM1・WAV・レポート）
lttool fuzz --cases 50000                        # 形式 Fuzz
lttool bench                                     # ホストの速度
```

## 文書（`docs/`）

| 文書 | 内容 |
| --- | --- |
| [USER-GUIDE](docs/USER-GUIDE.md) | 使い方 |
| [KEYBOARD-REFERENCE](docs/KEYBOARD-REFERENCE.md) | 全キー |
| [TRACKER-SPEC](docs/TRACKER-SPEC.md) | データモデル・編集・画面 |
| [EFFECT-REFERENCE](docs/EFFECT-REFERENCE.md) | エフェクト（FT2 との違い） |
| [INSTRUMENT-REFERENCE](docs/INSTRUMENT-REFERENCE.md) | 音色・プリセット 20 個 |
| [AUDIO-ENGINE](docs/AUDIO-ENGINE.md) | エンジンの設計 |
| [FILE-FORMAT](docs/FILE-FORMAT.md) | LTRK・LTM1・WAV・MOD |
| [GAME-AUDIO-SDK](docs/GAME-AUDIO-SDK.md) | ゲームへの組込み |
| [ARCHITECTURE](docs/ARCHITECTURE.md)・[RESOURCE-BUDGET](docs/RESOURCE-BUDGET.md) | 設計・資源予算 |
| [PERFORMANCE-REPORT](docs/PERFORMANCE-REPORT.md)・[AUDIO-QUALITY-REPORT](docs/AUDIO-QUALITY-REPORT.md)・[QUALIFICATION](docs/QUALIFICATION.md) | 測定と検証 |
| [ASSET-LICENSES](docs/ASSET-LICENSES.md)・[KNOWN-LIMITATIONS](docs/KNOWN-LIMITATIONS.md) | ライセンス・制限 |

## ライセンス

Copyright 2026 Siska Tech Lab. Apache License 2.0（[LICENSE](LICENSE)）。第三者アセット（`k6x8` ビットマップフォントなど）は [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) に記載しています。
