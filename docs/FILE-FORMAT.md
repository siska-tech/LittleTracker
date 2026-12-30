# LittleTracker ファイル形式

実装: `engine/src/format/`。整数はすべてリトルエンディアン。CRC は CRC-32（IEEE、多項式 0xEDB88320）。
どのデコーダーも入力を信用せず、範囲外の値は `FormatError` で拒否する（Fuzz: FUZZ 30,000 件でパニック 0）。

## 0. ファイル名

| 種類 | 実機（XAP） | ホスト（lttool） |
|---|---|---|
| ソング（LTRK 形式） | `NAME.LTR` | `name.ltrk` |
| ゲーム用バンク（LTM1 形式） | `NAME.LTM` | `name.ltm1` |
| WAV | `NAME.WAV` | `name.wav` |

SD カードは FAT の **8.3 短縮名だけ** で解決される（docs/PHASE4-STORAGE.md）ので、実機では 3 文字の拡張子を使う。
XAP の一覧は `.LTR` と `.LTRK` の両方を表示する（内蔵の LittleFS では長い名前も使える）。
PC で長い名前のファイルを SD に置くと、短縮名（例 `SILICO~1.LTR`）で見える。中身はどちらも同じ LTRK 形式（先頭 4 バイトで判定）。

## 1. LTRK — 編集用ソング（実機 `.LTR`、ホスト `.ltrk`）

```
"LTRK" u16 version=1 u16 flags=0
chunk*: id[4] u32 length payload
```

| チャンク | 必須 | 内容 |
|---|---|---|
| `INFO` | 先頭・1 回 | channels(1〜8) rows(16/32/64/128) speed(1〜31) bpm(32〜255) order_len(1〜128) loop_order(0xFF = ループなし) volume(0〜64) reserved |
| `META` | 任意 | u8 n + 曲名（UTF-8、最大 32 B）、u8 n + 作者名 |
| `ORDR` | 1 回 | order_len × channels の Pattern 番号（0xFF = 空） |
| `PATT` | 0 回以上 | u8 Pattern 番号 + 圧縮行（§4） |
| `INST` | 0 回以上 | u8 番号（0〜63）+ 音色（§5） |
| `WAVE` | 0 回以上 | u8 番号（0〜15）+ u16 長さ（32/64/128/256）+ i8 × 長さ |
| `SMPL` | 0 回以上 | u8 番号（0〜31）+ サンプルヘッダー（37 B、§6）+ フレームデータ |
| `END ` | 末尾・1 回 | u32 このチャンクより前の全バイトの CRC-32 |

- ID の先頭が **小文字** のチャンクは任意で、知らなければ読み飛ばす（将来の拡張用）。知らない大文字のチャンクはエラー。
- 読込みは 2 段階: `Decoder(None)` で全体を検証（CRC と全値）→ 成功したときだけ Song へ展開する。XAP では 2 KiB ずつ STEP をまたいで処理する。
- 書込みは `ltrk::measure` で全長を出し、`write_window(offset, buf)` で 512 B 窓ずつ生成する（全体のバッファを持たない）。
- XAP の保存は `NAME.TMP` へ書く → `SYNC` → `NAME.LTR` へ `RENAME`。途中で失敗しても元のファイルは残る。

## 2. LTM1 — ゲーム用バンク（`.LTM1`）

配布用。編集メタデータを持たず、**バイト列を展開せずにそのまま再生** する（`Ltm1View`）。

```
0   "LTM1" u16 version=1 u16 flags=0
8   u32 全長, u32 bytes 16..全長 の CRC-32
16  u8 songs, sfx, instruments, waves, samples, reserved×3
24  u32 × 5: 音色・波形・サンプル・ソング・効果音 各表のオフセット
44  表: 件数 × u32 絶対オフセット（この順）
    音色      §5 と同じ
    波形      u16 長さ, i8 データ
    サンプル  ヘッダー 37 B, 偶数境界への詰め 1 B, フレーム
    ソング    channels rows speed bpm order_len loop_order volume patterns,
              u8 n + 曲名, order（order_len × channels、密な Pattern 番号 or 0xFF）,
              patterns × u32 オフセット, 圧縮 Pattern
    効果音    rows speed bpm priority volume reserved×3, 圧縮 Pattern（1 チャンネル）
```

- 音色・波形・サンプルはバンク内の全曲・全効果音で共有し、同一のものは 1 回だけ格納する。
- Pattern は曲ごとに格納し、同一のものは統合、参照されないものは捨てる。
- `Ltm1::open(&bytes)` が全体（CRC、オフセット、全値）を検証する。その後の再生はチェックなし。
- 生成: `lttool convert a.ltrk b.ltrk --sfx sfx.ltrk out.ltm1`、スタジオの Files 画面 `G`。

## 3. WAV

RIFF / `fmt ` PCM 16 bit ステレオ / `data`。レートはホスト 44,100 Hz（既定、`--rate` で変更）、XAP はデバイスのレート（PicoCalc 16,000 Hz）。
XAP は常に 30 秒（曲がループすればそのまま続く）を `/data/ltracker/NAME.WAV` に書く。

## 4. 圧縮行（Pattern）

```
[skip, flags, fields...]* 0xFF
```

- `skip`: 前に書いた行の次から、この行までの空行の数。
- `flags`: bit0 Note, bit1 Inst, bit2 Vol, bit3 Fx1, bit4 Fx2。その順に Note(u8) Inst(u8) Vol(u8) Fx1(cmd, param) Fx2(cmd, param)。
- Note: 1〜108、254 = オフ、255 = カット。Inst: 1〜64（0 = なし）。Vol: 1〜65（値 − 1 が音量、0 = なし）。
- 行数を超える行、未定義の flags ビットはエラー。

## 5. 音色（可変長、最小 52 B）

| バイト | 内容 |
|---|---|
| 16 | 名前（ASCII、0 埋め。印字できない文字は `?` に置換） |
| 5 | kind（0 PSG / 1 Wavetable / 2 FM / 3 Sample）, wave, duty, volume(0〜64), pan |
| 4 | ADSR（各 0〜127。時間は `ENV_MS` 表の番号、sustain は線形 0〜127） |
| 4 | FM: キャリア倍率(0〜15), モジュレーター倍率(0〜15), 変調量(0〜127), フィードバック(0〜7) |
| 4 | FM モジュレーターの ADSR |
| 4 | FM デチューン(i8), サンプル番号, トランスポーズ(i8, ±96), ファインチューン(i8, 1/64 半音) |
| 3 + 3 | ビブラート LFO, トレモロ LFO（speed, depth, delay） |
| 1 | flags（bit0 線形補間） |
| 1 | マクロ数（5） |
| 可変 | マクロ × 5: len(0〜32), loop_start, release（0xFF = なし）, values × len |

マクロの順: 音量・アルペジオ・ピッチ・デューティ・波形。

## 6. サンプルヘッダー（37 B）

名前 16 B, frames u32, loop_start u32, loop_end u32, loop_mode u8（0 なし / 1 順方向 / 2 往復）, 16bit u8（0/1）,
rate u32（基準のサンプルレート）, root u8（基準音）, finetune i8, volume u8。
データは 8 bit（i8）または 16 bit（i16 LE）モノラル。スタジオのサンプルバンクは合計 49,152 B。

## 7. MOD 取込み（`lttool import-mod`、エンジンの `modfile`）

4 チャンネルの `M.K.` / `M!K!` / `4CHN` / `FLT4`。31 サンプル、周期 → 線形ピッチ（最も近い半音）、
エフェクトは EFFECT-REFERENCE.md §5 の通りに変換。サンプルは 8 bit のまま 48 KiB まで（超えた分は切って報告）。
Amiga の周期の範囲外の音、近似したエフェクト、捨てたエフェクトを件数で報告する。

## 8. 設定（XAP: `/data/ltracker/SETTINGS.BIN`、12 B）

`"LTS1"`, lang, dark, high_quality, follow, view, octave, step, reserved。範囲外の値は既定値に戻す。
