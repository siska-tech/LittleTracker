# LittleTracker 音色リファレンス

実装: `engine/src/instrument.rs`（定義）、`engine/src/presets.rs`（プリセット）、`studio/src/screens/instrument.rs`（編集画面 F3）。
プリセット 20 個と波形 6 個は、すべてこのプロジェクトのために作ったもの（既存製品の音色データ・サンプルは使っていない）。

## 1. パラメーター

### 共通

| 項目 | 範囲 | 意味 |
|---|---|---|
| Name | ASCII 16 文字 | |
| Type | PSG / Wavetable / FM / Sample | 音源方式。方式によって以下の項目が変わる |
| Volume | 0〜64 | 音色の音量（ノートの音量・チャンネル音量と掛け合わせる） |
| Pan | −128〜+127（表示） | 音色のパン。チャンネルの `8xx` と足し合わせる |
| Attack / Decay / Sustain / Release | 0〜127 | 時間は表の番号（0 = 即時、1 = 1 ms、30 = 10 ms、50 = 47 ms、70 = 226 ms、90 = 1.1 s、110 = 5.2 s、127 = 20 s）。Sustain は 0〜127 の線形レベル |
| Transpose | ±96 半音 | 全ノートに加算 |
| Finetune | ±127（1/64 半音） | |
| Vibrato / Tremolo | speed, depth, delay（各 0〜255） | LFO。delay は tick 数 |
| Interpolate | on/off | Wavetable と Sample の線形補間（品質 High のときだけ効く） |

### PSG

| 項目 | 範囲 |
|---|---|
| Wave | Pulse・Triangle・Saw・Sine・Noise（15 bit LFSR）・Short noise（7 bit LFSR） |
| Duty | 0〜255（128 = 50 %、表示は %）。Pulse のみ |

### Wavetable

| 項目 | 範囲 |
|---|---|
| Wave | 波形番号 0〜15（F4 で編集。32/64/128/256 サンプル） |

### FM 2-op（モジュレーター → キャリア）

| 項目 | 範囲 | 意味 |
|---|---|---|
| Carrier × / Modulator × | 0〜15 | 周波数倍率（0 は ×0.5） |
| Mod level | 0〜127 | 変調の深さ（音色の明るさ） |
| Feedback | 0〜7 | モジュレーターの自己帰還（ノイズっぽさ・ノコギリ寄り） |
| Detune | ±127 | モジュレーターのピッチずれ（1/64 半音） |
| Mod envelope | ADSR | モジュレーター専用。打撃音の「アタックだけ明るい」を作る |

### Sample

| 項目 | 範囲 |
|---|---|
| Sample | サンプル番号 0〜31（F4 のサンプル側） |
| 基準音・ループ・音量 | サンプルのヘッダー（FILE-FORMAT.md §6） |

## 2. マクロ（tick ごとのステップ列）

5 本。各 32 ステップ。ループ開始位置（`L`）とリリース位置（`R`）を持てる。
最後のステップの後はループ位置へ戻る（なければ最後の値を保つ）。リリース位置ではノートオフまで止まる。

| マクロ | 値 | 効果 |
|---|---|---|
| Volume | 0〜64 | 音量に掛ける |
| Arpeggio | ±24 半音 | ノートからのずれ（積算しない）。ドラムのピッチ降下にも使う |
| Pitch | ±64（1/16 半音） | 細かなピッチ（積算しない） |
| Duty | 0〜255 | PSG のデューティ、FM では変調量 |
| Wave | 0〜15 | Wavetable の波形番号、PSG では波形の種類 |

## 3. プリセット（20 個）

F3 の「Load preset」で読込む。新規ソングには音色 01〜05 として 16・2・8・9・10 番（Chip Lead・Bass・Kick・Snare・Hi-hat）が入る。
音量は 16 kHz で単音（C-4、1 秒）を鳴らした値（`lttool presets`、`assets/presets/presets.md`）。

| # | 名前 | 方式 | 作り | Peak dBFS | RMS dBFS |
|---|---|---|---|---:|---:|
| 01 | Lead | PSG Saw | 遅れて入るビブラート | −12.6 | −20.7 |
| 02 | Bass | PSG Pulse | デューティが 16 % → 31 % へ開く | −5.5 | −17.6 |
| 03 | Pad | Wavetable（Soft） | 長いアタック、ビブラート + トレモロ | −13.3 | −24.0 |
| 04 | Bell | FM 2:7 | 非整数比の金属的な倍音、長い減衰 | −11.9 | −21.1 |
| 05 | Organ | Wavetable（Organ） | 持続、速いビブラート | −13.0 | −19.8 |
| 06 | Pluck | Wavetable（Bright → Soft） | 波形マクロで明るさが落ちる | −10.8 | −32.0 |
| 07 | Brass | PSG Saw | ピッチマクロでしゃくり上げ | −12.6 | −21.5 |
| 08 | Kick | PSG Sine | アルペジオマクロで +24 → 0 半音の降下 | −9.3 | −29.5 |
| 09 | Snare | PSG Triangle → Noise | 1 tick 目だけ三角波の胴鳴り | −10.4 | −32.5 |
| 10 | Hi-hat | PSG Noise | +36 半音、短い減衰 | −16.6 | −34.3 |
| 11 | Noise | PSG Noise | 持続するノイズ（効果音・風） | −13.4 | −19.7 |
| 12 | Laser | PSG Pulse | +36 半音から降下、デューティが回る | −8.8 | −36.3 |
| 13 | Explosion | PSG Noise | +12 → −24 半音へ下がるノイズ | −11.0 | −25.7 |
| 14 | Retro Piano | PSG Pulse | デューティが 50 % → 25 % へ閉じる | −11.0 | −23.0 |
| 15 | FM E.Piano | FM 1:14 | アタックだけ明るいモジュレーター | −11.1 | −22.5 |
| 16 | Chip Lead | PSG Pulse 12.5 % ↔ 25 % | デューティを 2 tick ごとに切替え | −7.9 | −16.9 |
| 17 | FM Bass | FM 1:1、フィードバック 5 | 太いベース | −9.0 | −20.2 |
| 18 | Strings | Wavetable（Bright） | 長いアタック、ゆっくりのビブラート | −14.4 | −24.2 |
| 19 | Tom | PSG Triangle | +7 → 0 半音の降下 | −10.0 | −29.9 |
| 20 | Coin | PSG Pulse | 3 tick 後に +5 半音へ跳ぶ | −8.8 | −34.5 |

## 4. 波形メモリ（新規ソングに入る 6 個、64 サンプル）

加算合成で作り、ピークを 127 に正規化している（`waves_are_normalized`）。

| # | 名前 | 倍音 |
|---|---|---|
| 0 | Soft | 1・2・3 次（柔らかい） |
| 1 | Organ | 1・2・3・4・6・8 次（ドローバー風） |
| 2 | Bright | 1〜7・9 次（ノコギリ寄り） |
| 3 | Hollow | 奇数次中心（矩形寄り） |
| 4 | Vocal | 3・4 次が強い（母音風） |
| 5 | Step | 16 段の階段状の三角波（チップ風） |

F4 の数字キー 1〜6 で、現在の波形にこれらを読込める。
