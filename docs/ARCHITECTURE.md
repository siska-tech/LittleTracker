# LittleTracker アーキテクチャ

## 1. 構成

```
littletracker/                 独立した Cargo workspace（Core・apps の workspace に触れない）
├── engine/   littletracker-engine   no_std, 依存なし, unsafe 禁止
│   ├── synth/    PSG・Wavetable・FM(2op)・PCM、エンベロープ、LFO
│   ├── voice     固定容量ボイス、ランプ、ボイススチール
│   ├── mixer     飽和加算、パン、マスター、DC 除去、クリップ計数、メーター
│   ├── song      編集用の Song（固定容量プール）と SongView トレイト
│   ├── seq       トラッカーのシーケンサー（tick・row・order・エフェクト）
│   ├── game      ゲーム用 API（BGM/SFX、優先度、ダッキング、フェード）
│   └── format    LTRK（編集用）・LTM1（配布用）・MOD 取込み・CRC-32
├── studio/   littletracker-studio   no_std。画面・編集操作・描画（littledors-gui の PixelBuffer）
├── xap/      ltracker.xap           SDK への接続（Audio/Display/Input/VFS）。thumbv6m
├── tools/    lttool                 ホスト CLI（検証・変換・WAV・MOD・デモ曲・Fuzz・画面生成）
├── examples/ game-audio-*           ゲーム組込みの独立サンプル
└── docs/
```

依存の向き: `engine` ← `studio` ← `xap`、`engine` ← `tools`、`studio` ← `tools`（画面生成）。`engine` は LittleDOʳS に依存しない。Audio SDK への接続は `xap/src/audio.rs` のアダプタだけが持つ。

## 2. 実行モデル（XAP）

LittleDOʳS の前景 XAP は協調実行で、OS が `STEP` を繰り返し呼ぶ。割込みから呼ばれる Audio Callback は存在しない。1 STEP の処理順を固定する。

1. **音声ポンプ**: `STATUS` → 目標キュー長に足りない分を 128 フレーム単位で合成し `WRITE`（上限 16 回/STEP）。
2. 入力: 生のキーエッジ → 音階入力（押下で Note On、離鍵で Note Off）/ `Keymap` → 編集コマンド。
3. UI 状態の更新（編集操作、ファイル処理の 1 ステップ）。
4. 描画: `BandPresenter` を時間予算（既定 6 ms、再生中は 4 ms）まで繰り返す。各回のあと音声キューを確認し、不足なら描画を打ち切る。

エンジンは `render(&mut [i16])` を呼ばれた分だけ決定論的に進む。テンポは **出力したサンプル数** だけで決まり、UI の描画速度・VFS の遅延・STEP 間隔に影響されない。

## 3. 音声エンジン

- 内部表現: ボイス出力は Q15（i16 範囲）を i32 で累積。ゲインは Q16（0..=65536）。位相は u32 の位相アキュムレータ（2^32 = 1 周期）。
- 制御レート: 32 サンプルの制御ブロックごとにエンベロープ・LFO・ピッチを更新し、ブロック内はゲインを線形ランプ（クリック抑制）。tick 境界ではブロックを分割するので、tick はサンプル単位で正確。
- ピッチ: 線形ピッチ（1 半音 = 64 単位、1 オクターブ = 768 単位）。周波数への変換は 768 項の 2^(k/768) 表（build.rs で生成）とシフト。
- 音源: PSG（パルス・三角・ノコギリ・サイン・LFSR ノイズ）、Wavetable（32/64/128/256 サンプル、補間なし/線形）、FM 2-op（比率、変調指数、フィードバック、オペレーターごとの ADSR）、PCM（8/16 bit、ループ、ワンショット、ピッチ、線形補間）。
- 折返し対策: パルスとノコギリは PolyBLEP（品質設定で切替）。
- ミキサー: i32 で累積 → マスター（Q16）→ DC 除去（1 次 HPF、約 10 Hz）→ i16 へ飽和。飽和したサンプル数を計数（Clipping Indicator）。
- ボイス: `Engine<const VOICES>`。BGM チャンネル用と SFX 用に予約を分ける。SFX の優先度とスチールは `game` モジュール。

## 4. データモデル

用語は DefleMask/Furnace 系の「チャンネルごとのパターン」に揃える。

| 用語 | 意味 |
|---|---|
| Song | 1 曲。チャンネル数、行数/パターン、Speed、BPM、Order、Pattern プール、Instrument、Wave、Sample |
| Order | 曲の進行表。1 行 = 各チャンネルが再生する Pattern 番号の組 |
| Pattern | **1 チャンネル分** の行の列（LSDJ の Phrase に相当）。同じ Pattern を複数の Order 行・複数のチャンネルから参照できる |
| Row / Cell | Note・Instrument・Volume・Effect×2 |
| Instrument | 音源方式、ADSR、マクロ（音量・アルペジオ・ピッチ・デューティ・波形）、LFO、FM、Sample 参照 |

編集用 `Song` は固定容量。Pattern は **初めて書いたときにプールから確保** し（空の Pattern はメモリを使わない）、行数はソングで共通。再生は `SongView` トレイト越しに行うので、編集用 `Song` と、配布形式 LTM1 を **バイト列のまま** 読むビュー（展開しない）が同じシーケンサーで鳴る。

## 5. ファイル形式

- LTRK: 編集用。チャンク形式（PNG 方式：ID の先頭が小文字のチャンクは任意で、知らなければ読み飛ばす）。全体 CRC-32。
- LTM1: 配布用。編集メタデータなし、Pattern は行単位の圧縮、Instrument は複数曲で共有、効果音バンク付き。バイト列を借用して再生。
- WAV: ホストと XAP（内蔵ストレージ）への書出し。
- MOD: 4 チャンネル M.K./4CHN の基本取込み（ホスト CLI とエンジン）。

詳細は FILE-FORMAT.md。

## 6. UI

`studio` は `App` 状態と `paint(pb, band)` を持つ。描画は 1 行帯ずつ `littledors-gui` の `PixelBuffer` に行い、`BandPresenter` が Display 1.0 で送る。行ハッシュが同じ帯は送らない。高密度の表（Pattern・Order・Mixer）は k6x8 フォントの専用描画、文章（メニュー・ヘルプ・エラー）は LDF1 の face.ldf。色は 4 階調への落とし込みを考えた役割色（背景・前景・弱・強調・再生位置・警告）で、テーマは Dark/Light。

## 7. プロファイル

| プロファイル | 構成 | 内容 |
|---|---|---|
| Micro Player | `Engine<4>` + `Ltm1View` + `MusicPlayer` | BGM のみ、PSG 中心。GUI なし |
| Standard Player | `Engine<8>` + `GameAudio` | BGM + SFX、全音源 |
| Tracker Studio | `studio` + `xap` | 編集・可視化・ファイル |

同じエンジンを Cargo feature（`fm`、`pcm`、`wavetable`、`polyblep`、`editor`）で切り詰める。音声処理の重複実装はしない。
