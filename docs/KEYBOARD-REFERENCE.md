# LittleTracker キーボードリファレンス

対象: PicoCalc 内蔵キーボード（LittleDOʳS ネイティブコード）と USB キーボード（HID Usage）。
キーの変換は `xap/keys.rs`、動作は `studio/src/app.rs` と `studio/src/screens/*.rs` が持つ。
本書の表はそのコードから起こしたもの。アプリ内の F8（ヘルプ画面）にも同じ内容を EN/JA/VI で表示する。

## 0. PicoCalc での前提

| 事項 | 扱い |
|---|---|
| F6〜F10 | PicoCalc では Shift+F1〜F5。すべての F キー操作に Ctrl+数字/文字の代替がある |
| キーリピート | 内蔵キーボードは送らないので XAP が生成（矢印・PgUp/PgDn・Backspace・Delete。400 ms 後 60 ms 間隔）。文字キーはリピートしない（音が鳴るため） |
| Ctrl+C | OS の取消に予約。LittleTracker はコピーに **Ctrl+B** を使う |
| Ctrl+Space | IME に予約。使わない |
| 矢印以外の特殊キーのネイティブコード | Home 0xD2・Delete 0xD4・End 0xD5・PgUp 0xD6・PgDn 0xD7・F10 0x90 は既存ファームウェアの規約に従う。**実機未確認（HW-PENDING）** |
| 文字の大小 | Shift+文字は小文字 + Shift として届く。曲名・作者名・音色名の入力では Shift で大文字になる。ファイル名は常に大文字 |

## 1. 全画面共通

| キー | 動作 |
|---|---|
| F1〜F8 / Ctrl+1〜8 | Pattern・Song・Instruments・Waves & Samples・Mixer・Files・Settings・Keys（ヘルプ）へ移動 |
| F9 / Ctrl+R | 再生／停止（現在の Order の先頭から） |
| Shift+F9 | カーソル行から再生 |
| F10 / Ctrl+L | パターンループの切替（上部バーに `L`） |
| Ctrl+Z / Ctrl+Y | 元に戻す／やり直し（Undo 512 件 × 2 リング、音色 6・波形 3 のスナップショット） |
| Ctrl+S | 現在の名前で保存（内蔵ストレージ `/data/ltracker/NAME.LTR`） |
| [ / ] | オクターブ −／＋（0〜8） |
| { / } | 編集ステップ −／＋（0〜16） |
| < / > | 現在の音色 前／次 |
| Esc | Pattern 以外 → Pattern へ戻る。Pattern では 選択解除 → 停止 → 3 秒以内に 2 回で終了（未保存なら警告を出してから） |

## 2. Pattern（F1）

| キー | 動作 |
|---|---|
| ↑ ↓ | 行移動（端で折返し） |
| ← → | 項目移動（Note・Inst 2 桁・Vol 2 桁・Fx1 3 桁・Fx2 3 桁。表示している項目だけ） |
| PgUp / PgDn | 16 行移動 |
| Home / End | 先頭行／最終行 |
| Tab / Shift+Tab | 次／前のチャンネル（選択は解除） |
| Shift+矢印 | 範囲選択（チャンネル × 行） |
| Ctrl+← / → | 前／次の Order |
| Space | 編集モード切替（上部バーの下に編集色の線） |
| Enter / Shift+Enter | 再生／停止、カーソル行から再生 |
| 鍵盤キー | 試聴（押下で発音・離鍵で消音、最大 4 音）。編集モードなら Note を書き、現在の音色を入れ、ステップ分進む |
| 1 | ノートオフ（`===`）を書く |
| K または \\ | ノートカット（`^^^`）を書く |
| 0〜9 A〜F | Inst・Vol・Fx 引数の 16 進入力（上位桁 → 下位桁 → 次の行） |
| 英数字（Fx コマンド桁） | エフェクトコマンド（EFFECT-REFERENCE.md） |
| Backspace | カーソル項目を消す（Note 桁なら Note・Inst・Vol） |
| Delete | セル全体（選択中は範囲）を消す |
| Ctrl+↑ / ↓ | 移調 +1／−1（Shift 併用で ±12）。選択範囲またはカーソルセル |
| Ctrl+A | チャンネル全行を選択 → もう一度で全チャンネル |
| Ctrl+B / Ctrl+X / Ctrl+V | コピー／切取り／貼付け（クリップボード 512 セル: 8 ch × 64 行、4 ch × 128 行など。超えると行を切って警告） |
| Ctrl+I / Ctrl+D | 行の挿入／削除（後ろをずらす） |
| Ctrl+N | このチャンネルの Order 位置に新しい空 Pattern を割り当て |
| Ctrl+P | 現在の Pattern を複製して割り当て |

鍵盤の配置（2 オクターブ。下段 = 現在のオクターブ、上段 = +1）:

```
 上段:  2 3   5 6 7   9 0         (黒鍵)
       Q W E R T Y U I O P       C D E F G A B C D E
 下段:  S D   G H J   L ;         (黒鍵)
       Z X C V B N M , . /       C D E F G A B C D E
```

## 3. Song（F2）

| キー | 動作 |
|---|---|
| 矢印・PgUp/PgDn | Order 表の移動（行 = Order 位置、列 = チャンネル） |
| 0〜9 A〜F | Pattern 番号を 16 進で入力（2 桁を左へ送り込む） |
| + / − | Pattern 番号 +1／−1（0 未満で空 `--`） |
| . / Backspace / Delete | 空（そのチャンネルは休み）にする |
| Ctrl+I / Ctrl+D | Order 行の挿入／削除 |
| Enter | その Order から再生／停止 |
| Tab | 右の設定パネルへ切替 |
| （設定パネル）↑ ↓ | 項目: 曲名・作者・チャンネル数・行数・Speed・Tempo・ループ先・音量 |
| （設定パネル）← → | 値の変更（Shift で ×10）。行数の変更は Pattern プールを並べ直すので Undo 履歴を消す |
| （設定パネル）Enter | 曲名・作者の文字入力（ASCII。Enter/Esc で確定） |

## 4. Instruments（F3）

| キー | 動作 |
|---|---|
| ↑ ↓ | 項目（音源方式ごとに並びが変わる） |
| ← → | 値の変更（Shift で ×10） |
| Tab / PgDn、Shift+Tab / PgUp | 次／前の音色（64 個） |
| Enter（Load preset） | 選んだプリセットで音色を置き換え（Undo 可） |
| Enter（Name） | 音色名の入力 |
| Enter（Macro） | マクロ編集に入る |
| Delete（Macro） | そのマクロを消す |
| 鍵盤キー | 試聴 |
| マクロ編集 ← → | ステップ移動 |
| マクロ編集 ↑ ↓ | 値（Shift で ±8）。範囲: 音量 0〜64、アルペジオ ±24 半音、ピッチ ±64（1/16 半音）、デューティ 0〜255、波形 0〜15 |
| マクロ編集 + / − | 長さ +1／−1（最大 32） |
| マクロ編集 L / R | ループ開始／リリース位置をカーソル位置に設定・解除 |
| マクロ編集 Esc / Enter | マクロ編集を抜ける |

## 5. Waves & Samples（F4）

| キー | 動作 |
|---|---|
| Tab | 波形メモリ側／サンプル側の切替 |
| PgUp / PgDn | 波形番号（16 個） |
| ← → | 描画カーソル（Shift で 8 ずつ） |
| ↑ ↓ | カーソル位置の値 ±4（Shift で ±16） |
| 1〜6 | 形状の読込み（プリセット波形 1〜6 を現在の長さで） |
| + / − | 解像度 ×2／÷2（32〜256） |
| Ctrl+N | 正規化（最大振幅を 127 に） |
| Delete | 波形を空にする |
| 鍵盤キー | 現在の音色で試聴 |
| （サンプル側）↑ ↓ | サンプル選択 |
| （サンプル側）← → | 基準音の変更 |
| （サンプル側）Shift+← → | ループ方式（なし・順方向・往復） |
| （サンプル側）Delete | サンプルを削除（Bank を詰めるので Undo 履歴を消す） |

## 6. Mixer（F5）

| キー | 動作 |
|---|---|
| ← → | チャンネル選択 |
| M / Space | ミュート切替 |
| S | ソロ切替 |
| U | ミュート・ソロをすべて解除 |
| V / Tab | 可視化の切替: オシロスコープ → スペクトラム 8 帯 → 16 帯 → 32 帯 → ピアノロール |
| ↑ ↓ | 曲の音量 ±2（0〜64） |
| Enter | 再生／停止 |

## 7. Files（F6）

| キー | 動作 |
|---|---|
| ↑ ↓ | ファイル選択（`IN` = 内蔵 `/data/ltracker`、`SD` = `/sd/ltracker` 読取専用） |
| Enter | 開く（2 段階: 全体を検証してから読込む。未保存なら 1 回目は警告） |
| S | 名前を付けて保存（A〜Z 0〜9 _ - 最大 8 文字、`.LTR`） |
| G | LTM1（ゲーム用）書出し（`NAME.LTM`） |
| W | WAV 書出し（30 秒、デバイスのレート、ステレオ 16 bit） |
| N | 新規ソング（未保存なら 1 回目は警告） |
| R | 一覧の再読込 |
| （名前入力）Enter / Esc / Backspace | 確定／取消／1 文字消す |

## 8. Settings（F7）・Keys（F8）

| キー | 動作 |
|---|---|
| ↑ ↓ | 項目: 言語（English・日本語・Tiếng Việt）、テーマ（Dark/Light）、合成品質（High = PolyBLEP 有効 / Low）、再生追従、Pattern 表示（4 ch・8 ch 簡易・2 ch 全項目）、オクターブ |
| ← → / Enter | 値の変更。変更した設定は終了時に `/data/ltracker/SETTINGS.BIN` へ保存 |
| （Keys）↑ ↓ PgUp PgDn | スクロール |
