# LittleTracker ゲームオーディオ SDK

ゲームに BGM と効果音を組み込むための、`littletracker-engine` の `game` モジュールの説明。
エンジンは `no_std`、依存なし、`unsafe` なし、ヒープなし。状態はすべて固定サイズの値。
動く最小例: [`engine/examples/game_audio.rs`](../engine/examples/game_audio.rs)。

```
cargo run --release -p littletracker-engine --example game_audio -- out.wav
```

## 1. 流れ

1. トラッカーで曲と効果音を作る（効果音は 1 チャンネルの Pattern。`lttool convert out.ltm1 song.ltrk --sfx src.ltrk:<Pattern 16 進>:<優先度>`）。
2. `lttool convert` で 1 つの LTM1 バンクにまとめる（音色・波形・サンプルは共有、重複は 1 回）。
3. ゲームは LTM1 のバイト列を **借用したまま** 再生する（コピーも展開もしない）。

```rust
use littletracker_engine::format::ltm1::{Bank, Ltm1};
use littletracker_engine::game::GameAudio;

static BANK: &[u8] = include_bytes!("music.ltm1");

let file = Ltm1::open(BANK)?;              // 1 回だけ全体を検証（CRC・オフセット・値）
let bank = Bank::<64>::new(file)?;          // N = 音色数の上限
let mut audio = GameAudio::<12>::new(16_000, 8); // 12 ボイス: 音楽 8、効果音 4

audio.play_music(&bank, 0, 500);            // 曲 0 を 0.5 s でフェードイン
audio.play_sfx(&bank, 3, 100);              // 効果音 3、鳴っている間 BGM を 69 % に（深さ 100）
audio.render(&bank, &bank, &mut pcm);       // ステレオ i16 を必要な分だけ
```

## 2. API

| 関数 | 動作 |
|---|---|
| `GameAudio::<V>::new(rate, music_voices)` | `V` ボイス。先頭 `music_voices` を音楽、残り（最大 8）を効果音のスロットに |
| `play_music(&bank, song, fade_ms)` | 曲を開始（鳴っている曲は止める）。曲のチャンネル数が `music_voices` を超えると `false` |
| `stop_music(ms)` | フェードアウトして停止 |
| `fade_music_to(level, ms)` | 音楽の音量を 0〜255 へ徐々に |
| `crossfade(&bank, song, ms)` | 2 曲を重ねて切替える。両方のチャンネルが `music_voices` に収まらないときは、フェードアウト → フェードインに切替えて `false` |
| `set_loop(bool)` | 曲の終わりでループするか |
| `music_playing()` / `music_position()` / `seconds()` | 状態 |
| `play_sfx(&bank, id, duck) -> Option<SfxHandle>` | 効果音を鳴らす。`duck` 0〜255 はダッキングの深さ（0 = 下げない、100 = 69 %、255 = 22 %） |
| `stop_sfx(h)` / `sfx_playing(h)` / `active_sfx()` | ハンドルは世代付き。スロットが再利用された後の古いハンドルは何もしない |
| `render(&music_bank, &sfx_bank, &mut [i16])` | 呼ばれた分だけ合成（インターリーブのステレオ）。曲と効果音は別のバンクでもよい |
| `music_volume` / `sfx_volume` / `paused` | 公開フィールド |

### 効果音の優先度とボイススチール

空いたスロットがあればそこを使う。全部使用中なら、**優先度が自分以下** のスロットのうち、優先度が最も低く、その中で最も古いものを奪う。
すべてのスロットが自分より高い優先度なら鳴らさない（`None`）。奪われた音は短いランプで消える（クリックしない）。

### ダッキング

鳴っている効果音の `duck` のうち **最も深いもの** で BGM を下げる（ゲイン = 1 − duck × 200 / 65536）。下げは 30 ms、戻りは 300 ms で滑らかに変化する。

## 3. タイミング

テンポは **出力したサンプル数** だけで決まる。`render` を細かく呼んでも、まとめて呼んでも同じ音になる（決定論）。
ゲームループは「このフレームで必要なサンプル数」を求めて呼ぶ。累積で計算すると端数がずれない:

```rust
let due = ((tick + 1) * RATE / FPS) - (tick * RATE / FPS);
```

LittleDOʳS の XAP では、Audio 1.0 の `STATUS` でキュー長を見て、目標（例: 1,536 フレーム ≒ 96 ms）に足りない分を
128 フレームずつ `WRITE` する。LittleTracker の `xap/main.rs` の `pump()` が実例。

## 4. 資源（ホスト x86_64 での `size_of`。`tools/src/tests.rs` の `print_state_sizes` で計測）

| 型 | 内容 | RAM |
|---|---|---:|
| `Engine<4>` | 4 ボイスのエンジンだけ（Micro Player の核） | 1,440 B |
| `GameAudio<12>` | 12 ボイス、音楽 2 スロット、効果音 8 スロットのシーケンサー | 10,568 B |
| `Bank<'_, 64>` | 音色 64 個の展開済みコピーと、波形・サンプルへの参照 | 16,368 B |
| LTM1 本体 | フラッシュ / SD から読んだバイト列を借用（コピーしない） | 例: デモ 5 曲 + 効果音 9 個で 22,110 B |

`Bank<N>` の大半は音色（1 個 約 230 B）。曲が使う音色数に `N` を合わせると小さくなる（デモバンクは 42 個）。
thumbv6m では参照が 4 B になるので、これより少し小さい。

CPU: ARM 命令モデルで 8 ボイスの 128 フレームのブロックあたり中央値 約 11.4 万命令（PERFORMANCE-REPORT.md）。
実機の時間は未測定。

## 5. 機能を絞る

Cargo feature: `wavetable`、`fm`、`pcm`（既定で有効）、`editor`（編集用 `Song`、ゲームでは不要）、`mod-import`、`voice-scope`（ボイス別オシロ）。
ゲームでは `default-features = false, features = ["wavetable", "fm"]` のように使う。

## 6. Core への要求事項（未実装・ABI 変更なし）

- Audio 1.0 に割込み駆動の補充（コールバック）はない。前景の STEP が長く止まるとキューが尽きる。ゲームは STEP ごとに `pump` を呼ぶこと。
- 複数のアプリが同時に Audio を持つ仕組みはない（`ACQUIRE` は排他）。
