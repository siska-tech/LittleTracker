# LittleTracker 検証記録

検証は 3 段階に分ける。**ホスト**（開発 PC）、**ARM モデル**（RP2350JS 命令モデルで実物の XAP を実行）、**実機**（PicoCalc）。
実機の項目はすべて **未実施（HW-PENDING）** で、PASS としない。

## 1. 実行方法

```
cd littletracker
cargo test --release -p littletracker-tools          # 21 件（統合・音質・決定論・UI・長時間）
cargo test -p littletracker-engine                   # 21 件
cargo test -p littletracker-studio                   # 6 件
(cd xap && cargo test)                               # 3 件（キー変換）
./target/release/lttool fuzz --cases 50000           # 形式 Fuzz
./target/release/lttool demo dist/demo               # デモ 5 曲の生成と判定
LITTLEDORS_PACK=…/littledors-pack.exe ./xap/build.sh # XAP（RAM・スタック上限の検査つき）
M6_RP2350_MODEL=…/phase5-rp2350js/dist/cjs node xap/model.cjs target/xap/LTRACKER.XAP ../sdk/template/assets/phase9/mixed.ldf assets/songs dist/model
./sdkit/build.sh                                     # SD キット
```

## 2. ホスト（2026-12-25、すべて PASS）

| 分類 | 内容 | 結果 |
|---|---|---|
| 単体 | エンジン 21 件（音程 0.1 セント以内、A4 = 440 Hz、テンポのずれ 0、DC の丸め偏り、パン等パワー、エンベロープ時間、PolyBLEP の連続性、マクロ、Pattern プール、サンプル、CRC、MOD 取込み、ゴミ入力の拒否） | 21/21 |
| 単体 | studio 6 件（Undo/Redo、音色スナップショット、スペクトラムの 32 bit 演算の厳密性、帯への周波数の対応、ログ表示） | 6/6 |
| 単体 | XAP 3 件（ネイティブ/HID キー変換、キーリピート） | 3/3 |
| 統合 | デモ 5 曲: ビルドの再現性、LTRK の往復、LTM1 と LTRK の出力一致、全曲と効果音のバンク | PASS |
| 音質 | クリップ 0・DC・無音・ループ継ぎ目（AUDIO-QUALITY-REPORT.md）、PolyBLEP の折返し低減 15〜29 dB | PASS |
| 決定論 | 実行ごとに同一、レートによらず同じ長さ、呼出し単位（1〜4,096 フレーム）によらず同一（Player・GameAudio） | PASS |
| 長時間 | 1 時間の連続再生: ループ継続、フレーム時計の誤差 < 32、クリップ 0、DC < 8 LSB | PASS |
| UI | 全画面の描画とキー処理、全 UI 文字のグリフ、下部バー・列への収まり（3 言語）、ノート入力・コピー・移調・保存と再読込 | PASS |
| UI Fuzz | ランダムなキー 60,000 回（全画面、ASCII・特殊キー・F1〜F10・修飾キー）、2,000 回ごとに Song の符号化と往復 | パニック 0、往復一致 |
| 形式 Fuzz | 50,000 件（LTRK 16,667・LTM1 16,667・MOD 16,666 の変異入力） | パニック 0 |
| ゲーム音声 | 7 場面（BGM・効果音・両方・切替え・フェード・ボス戦・1 回再生） | クリップ 0 |

Clippy は書き方の指摘（演算子の優先順位の括弧など）のみで、正しさに関わる指摘はない。

## 3. ARM モデル（RP2350JS、`xap/model.cjs`、PASS）

実物の `LTRACKER.XAP`（168,312 B）を基底 0x20030000 に再配置し、Thumb 命令を 1 つずつ実行。SDK の相手側をモデルが持つ:
Display 1.0（QUERY・ACQUIRE・TRANSFER・POLL・PRESENT・STOP）、Audio 1.0（16 kHz で消費されるキュー）、Input、VFS 1.0/1.1（読取専用の `/sd`、書込み可能な `/data`）、immutable MAP（face.ldf）。

| 項目 | 結果 |
|---|---|
| 起動・ファイル一覧・2 段階読込み・再生・Mixer・編集・保存（TMP → SYNC → RENAME）・設定・静止・終了 | PASS |
| スタック | 使用の最大 4,392 B / 予約 10,752 B（静的上限 7,660 B）。予約の外に出ない |
| 音 | 246,144 フレームを書込み、モデル上のアンダーラン 0 |
| 描画 | 89 フレーム、送信 10,335 行、行ハッシュで省略 34,528 行 |
| 資源の解放 | 終了後、表示・音声・入力・ファイル・MAP がすべて解放されている |
| 障害注入: CRC の壊れたファイル | 読込みを拒否、曲は変わらない（保存結果がバイト単位で一致） |
| 障害注入: 途中で切れたファイル | 同上 |
| 障害注入: WRITE の完了が失敗 | 保存済みのファイルが残る |
| 障害注入: RENAME が失敗 | 保存済みのファイルが残る |
| 障害の後 | 正常に保存でき、通常どおり終了・解放 |
| 画面 | `dist/model/model-0*.png` に実際の XAP の画面（モデル上）を保存 |

モデルが扱わないもの: 実時間、サイクル、バスとメモリの待ち、DMA、割込み、LCD・PWM・キーボードの実デバイス、LittleFS と FAT の実装。

## 4. 実機（PicoCalc RP2350 GENERAL）— 未実施

| # | 項目 | 合格条件 | 状態 |
|---|---|---|---|
| H1 | SD キットを入れ、ランチャーに LittleTracker（アイコン、EN/JA/VI 名）が出る | 表示される | ユーザー報告で起動を確認（2026-12-26）。ランチャー表示の詳細は未記録 |
| H2 | 起動して Pattern 画面が出る（face.ldf の MAP、表示の取得） | 正しく描画 | ユーザーの写真で確認（2026-12-26、日本語 UI の Mixer 画面、再生中）。オシロが右端まで描かれない不具合を発見し修正（再確認は未） |
| H3 | 全キー（F1〜F10/Shift、Ctrl、矢印、Home/End/PgUp/PgDn/Delete）が KEYBOARD-REFERENCE.md どおり | 全て動く | HW-PENDING |
| H4 | Silicon Dawn を SD から読込み、60 秒再生（Mixer） | 途切れなし、`LTRACK … underruns=0` | 一部: 写真で 165 BPM の曲（Iron Colossus）の Mixer 再生を確認。ログ未取得のため PASS としない |
| H5 | 終了時ログの `block_us p95/p99/max` | max < 8,000 µs（1 ブロック周期）、p99 は記録 | HW-PENDING |
| H6 | 保存 → 電源を入れ直して読込み | 同じ曲が戻る | HW-PENDING |
| H7 | 保存中に電源断（TMP → RENAME の安全性） | 前のファイルが残る | HW-PENDING |
| H8 | 30 分の連続再生 | 途切れ・暴走なし | HW-PENDING |
| H9 | スピーカー・ヘッドホンでの聴感（ノイズ、音量、クリック） | 記録 | HW-PENDING |
| H10 | 書込み不可の環境での保存 | メッセージが出て落ちない | HW-PENDING |
