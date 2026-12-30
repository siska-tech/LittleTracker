//! UI strings in English, Japanese and Vietnamese. Hex values, note names
//! and effect letters stay ASCII in every language (tracker convention).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Ja,
    Vi,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::En, Lang::Ja, Lang::Vi];
    pub fn next(self) -> Self {
        match self {
            Lang::En => Lang::Ja,
            Lang::Ja => Lang::Vi,
            Lang::Vi => Lang::En,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Ja => "日本語",
            Lang::Vi => "Tiếng Việt",
        }
    }
}

macro_rules! strings {
    ($($id:ident => ($en:expr, $ja:expr, $vi:expr),)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum S { $($id,)* }
        impl S {
            pub const ALL: &'static [S] = &[$(S::$id,)*];
            pub fn get(self, l: Lang) -> &'static str {
                match (self, l) {
                    $((S::$id, Lang::En) => $en, (S::$id, Lang::Ja) => $ja, (S::$id, Lang::Vi) => $vi,)*
                }
            }
        }
    };
}

strings! {
    // Screens
    ScrPattern => ("Pattern", "パターン", "Mẫu nhạc"),
    ScrSong => ("Song", "ソング", "Bài hát"),
    ScrInstrument => ("Instruments", "音色", "Nhạc cụ"),
    ScrWave => ("Waves & Samples", "波形とサンプル", "Sóng và mẫu âm"),
    ScrMixer => ("Mixer", "ミキサー", "Bộ trộn"),
    ScrFile => ("Files", "ファイル", "Tệp"),
    ScrSettings => ("Settings", "設定", "Cài đặt"),
    ScrHelp => ("Keys", "キー操作", "Phím tắt"),
    // Status
    Playing => ("PLAY", "再生", "PHÁT"),
    Stopped => ("STOP", "停止", "DỪNG"),
    EditMode => ("EDIT", "編集", "SỬA"),
    Octave => ("Oct", "Oct", "Qđ"),
    Step => ("Step", "Step", "Bước"),
    Unsaved => ("modified", "未保存", "chưa lưu"),
    // Song screen
    Title => ("Title", "タイトル", "Tên bài"),
    Author => ("Author", "作者", "Tác giả"),
    Channels => ("Channels", "チャンネル数", "Số kênh"),
    Rows => ("Rows", "行数", "Số dòng"),
    Speed => ("Speed", "スピード", "Tốc độ tick"),
    Tempo => ("Tempo", "テンポ", "Nhịp độ"),
    LoopTo => ("Loop to", "ループ先", "Lặp về"),
    NoLoop => ("none", "なし", "không"),
    Volume => ("Volume", "音量", "Âm lượng"),
    Orders => ("Order list", "オーダー", "Thứ tự"),
    PoolUse => ("Pattern pool", "パターン領域", "Bộ nhớ mẫu"),
    BankUse => ("Sample bank", "サンプル領域", "Bộ nhớ âm mẫu"),
    Length => ("Length", "長さ", "Độ dài"),
    // Instrument screen
    Name => ("Name", "名前", "Tên"),
    Kind => ("Type", "方式", "Loại"),
    Wave => ("Wave", "波形", "Sóng"),
    Duty => ("Duty", "デューティ", "Độ rộng xung"),
    Pan => ("Pan", "パン", "Cân bằng"),
    Attack => ("Attack", "アタック", "Tấn công"),
    Decay => ("Decay", "ディケイ", "Suy giảm"),
    Sustain => ("Sustain", "サステイン", "Duy trì"),
    Release => ("Release", "リリース", "Nhả"),
    FmCarrier => ("Carrier x", "キャリア倍率", "Hệ số sóng mang"),
    FmModulator => ("Modulator x", "変調器倍率", "Hệ số điều chế"),
    FmLevel => ("FM depth", "FM深さ", "Độ sâu FM"),
    FmFeedback => ("Feedback", "フィードバック", "Phản hồi"),
    ModEnv => ("Mod env", "変調EG", "Bao điều chế"),
    Sample => ("Sample", "サンプル", "Âm mẫu"),
    Transpose => ("Transpose", "移調", "Dịch giọng"),
    Finetune => ("Finetune", "微調整", "Tinh chỉnh"),
    Vibrato => ("Vibrato", "ビブラート", "Rung"),
    Tremolo => ("Tremolo", "トレモロ", "Rung âm lượng"),
    Interp => ("Interpolate", "補間", "Nội suy"),
    Macro => ("Macro", "マクロ", "Macro"),
    MacroVolume => ("Volume", "音量", "Âm lượng"),
    MacroArp => ("Arpeggio", "アルペジオ", "Hợp âm rải"),
    MacroPitch => ("Pitch", "ピッチ", "Cao độ"),
    MacroDuty => ("Duty", "デューティ", "Độ rộng"),
    MacroWave => ("Wave", "波形", "Sóng"),
    Off => ("off", "オフ", "tắt"),
    On => ("on", "オン", "bật"),
    Presets => ("Load preset", "プリセット読込", "Nạp mẫu có sẵn"),
    KindPsg => ("PSG", "PSG", "PSG"),
    KindWave => ("Wavetable", "波形メモリ", "Bảng sóng"),
    KindFm => ("FM 2-op", "FM 2オペ", "FM 2 toán tử"),
    KindSample => ("Sample", "サンプル", "Âm mẫu"),
    WfPulse => ("Pulse", "矩形", "Xung"),
    WfTriangle => ("Triangle", "三角", "Tam giác"),
    WfSaw => ("Saw", "ノコギリ", "Răng cưa"),
    WfSine => ("Sine", "サイン", "Hình sin"),
    WfNoise => ("Noise", "ノイズ", "Nhiễu"),
    WfNoiseShort => ("Metal noise", "金属ノイズ", "Nhiễu kim loại"),
    // Wave screen
    Waves => ("Wavetables", "波形メモリ", "Bảng sóng"),
    Samples => ("Samples", "サンプル", "Âm mẫu"),
    Frames => ("Frames", "フレーム", "Khung"),
    Rate => ("Rate", "レート", "Tần số"),
    Root => ("Root", "基準音", "Nốt gốc"),
    LoopMode => ("Loop", "ループ", "Lặp"),
    Empty => ("(empty)", "（空）", "(trống)"),
    WaveHint => ("L/R move  Up/Dn draw  1-6 shape  Tab", "←→移動 ↑↓描画 1-6形状 Tabサンプル", "←→ chọn  ↑↓ vẽ  1-6 hình  Tab"),
    // Mixer
    Master => ("Master", "マスター", "Tổng"),
    Mute => ("Mute", "ミュート", "Tắt tiếng"),
    Solo => ("Solo", "ソロ", "Độc tấu"),
    Limiter => ("Limiter", "リミッター", "Giới hạn"),
    Voices => ("Voices", "発音数", "Số giọng"),
    Scope => ("Oscilloscope", "オシロスコープ", "Dao động ký"),
    Spectrum => ("Spectrum", "スペクトラム", "Phổ tần"),
    Roll => ("Piano roll", "ピアノロール", "Cuộn piano"),
    // Files
    NewSong => ("New song", "新規ソング", "Bài mới"),
    Open => ("Open", "開く", "Mở"),
    Save => ("Save", "保存", "Lưu"),
    SaveAs => ("Save as", "名前を付けて保存", "Lưu thành"),
    ExportLtm1 => ("Export LTM1 (game)", "LTM1書出し（ゲーム用）", "Xuất LTM1 (trò chơi)"),
    ExportWav => ("Export WAV (30 s)", "WAV書出し（30秒）", "Xuất WAV (30 giây)"),
    ImportMod => ("Import MOD", "MOD読込", "Nhập MOD"),
    DemoSongs => ("Demo songs", "デモ曲", "Bài mẫu"),
    Internal => ("Internal storage", "内蔵ストレージ", "Bộ nhớ trong"),
    SdCard => ("SD card (read only)", "SDカード（読取専用）", "Thẻ SD (chỉ đọc)"),
    NoFiles => ("No files", "ファイルなし", "Không có tệp"),
    Working => ("Working...", "処理中…", "Đang xử lý..."),
    Saved => ("Saved", "保存しました", "Đã lưu"),
    Loaded => ("Loaded", "読み込みました", "Đã mở"),
    Exported => ("Exported", "書き出しました", "Đã xuất"),
    Failed => ("Failed", "失敗しました", "Thất bại"),
    BadFile => ("Not a valid file", "不正なファイルです", "Tệp không hợp lệ"),
    TooLarge => ("Does not fit in memory", "メモリに入りません", "Không đủ bộ nhớ"),
    ReadOnly => ("Storage is read only", "保存先が読取専用です", "Bộ nhớ chỉ đọc"),
    EnterName => ("File name (A-Z 0-9), Enter to save", "ファイル名（英数字）Enterで保存", "Tên tệp (A-Z 0-9), Enter để lưu"),
    KeepSong => ("Unsaved changes. Press again to discard", "未保存です。もう一度押すと破棄します", "Chưa lưu. Nhấn lần nữa để bỏ"),
    // Settings
    Language => ("Language", "言語", "Ngôn ngữ"),
    Theme => ("Theme", "テーマ", "Giao diện"),
    Dark => ("Dark", "ダーク", "Tối"),
    Light => ("Light", "ライト", "Sáng"),
    Quality => ("Synthesis quality", "合成品質", "Chất lượng tổng hợp"),
    High => ("High (anti-alias)", "高（エイリアス抑制）", "Cao (chống răng cưa)"),
    Low => ("Low (faster)", "低（軽量）", "Thấp (nhanh hơn)"),
    Follow => ("Follow playback", "再生位置に追従", "Theo vị trí phát"),
    View => ("Pattern view", "パターン表示", "Kiểu hiển thị"),
    View4 => ("4 channels", "4チャンネル", "4 kênh"),
    View8 => ("8 channels (compact)", "8チャンネル（簡易）", "8 kênh (gọn)"),
    View2 => ("2 channels (all fields)", "2チャンネル（全項目）", "2 kênh (đầy đủ)"),
    Visual => ("Visualizer", "可視化", "Hiển thị âm"),
    About => ("LittleTracker for LittleDOrS. Original engine, UI and songs.", "LittleTracker for LittleDOrS。エンジン・UI・曲はすべて独自", "LittleTracker cho LittleDOrS. Bộ máy, giao diện, bài hát gốc."),
    // Messages
    Copied => ("Copied", "コピーしました", "Đã sao chép"),
    ClipCut => ("Copied (cut to 512 cells)", "コピー（512セルまで）", "Đã chép (tối đa 512 ô)"),
    Pasted => ("Pasted", "貼り付けました", "Đã dán"),
    CutDone => ("Cut", "切り取りました", "Đã cắt"),
    Undone => ("Undo", "元に戻しました", "Đã hoàn tác"),
    Redone => ("Redo", "やり直しました", "Đã làm lại"),
    NothingUndo => ("Nothing to undo", "戻す操作がありません", "Không có gì để hoàn tác"),
    PoolFull => ("Pattern pool is full", "パターン領域が一杯です", "Bộ nhớ mẫu đã đầy"),
    BankFull => ("Sample bank is full", "サンプル領域が一杯です", "Bộ nhớ âm mẫu đã đầy"),
    NewPattern => ("New pattern", "新しいパターン", "Mẫu mới"),
    Cloned => ("Pattern cloned", "パターンを複製しました", "Đã nhân bản mẫu"),
    QuitAgain => ("Press Esc again to quit", "もう一度Escで終了", "Nhấn Esc lần nữa để thoát"),
    PresetLoaded => ("Preset loaded", "プリセットを読み込みました", "Đã nạp nhạc cụ mẫu"),
    Transposed => ("Transposed", "移調しました", "Đã dịch giọng"),
    // Bottom-bar hints per screen
    HintPattern => ("Space edit  Enter play  Tab ch  F8 help", "Space編集 Enter再生 Tab切替 F8ヘルプ", "Space sửa Enter phát Tab kênh F8 phím"),
    HintSong => ("0-F pattern  +/-  Ctrl+I/D order  Tab", "0-F番号 +/-増減 Ctrl+I/D挿入削除", "0-F số mẫu  +/- đổi  Ctrl+I/D chèn/xoá"),
    HintInst => ("Up/Dn field  L/R value  Tab instrument", "↑↓項目 ←→値 Tab音色 鍵盤で試聴", "↑↓ mục  ←→ giá trị  Tab nhạc cụ"),
    HintMixer => ("L/R ch  M mute  S solo  U clear  V view", "←→選択 Mミュート Sソロ U解除 V表示", "←→ kênh  M tắt  S độc tấu  V hiển thị"),
    HintFile => ("Ent open  S save  G LTM1  W WAV  N new", "Enter開く S保存 G LTM1 W WAV N新規", "Enter mở  S lưu  G LTM1  W WAV  N mới"),
    HintSettings => ("Up/Down select  Left/Right change", "↑↓選択 ←→変更", "↑↓ chọn  ←→ đổi"),
    HintHelp => ("Up/Down scroll  Esc back", "↑↓スクロール Esc戻る", "↑↓ cuộn  Esc quay lại"),
}

/// Keyboard reference shown on the help screen: (keys, action).
pub fn help(l: Lang) -> &'static [(&'static str, &'static str)] {
    match l {
        Lang::En => HELP_EN,
        Lang::Ja => HELP_JA,
        Lang::Vi => HELP_VI,
    }
}

const HELP_EN: &[(&str, &str)] = &[
    ("F1..F8 / Ctrl+1..8", "Go to screen 1-8"),
    ("Enter / F9", "Play song / stop"),
    ("Shift+Enter", "Play from cursor row"),
    ("Ctrl+L", "Loop current pattern"),
    ("Space", "Edit mode on/off"),
    ("Z S X D C ... Q 2 W", "Piano (two octaves)"),
    ("1  /  K", "Note off  /  note cut"),
    ("[  ]", "Octave down / up"),
    ("<  >", "Prev / next instrument"),
    ("{  }", "Edit step - / +"),
    ("Tab / Shift+Tab", "Next / previous channel"),
    ("Shift+Arrows", "Select block"),
    ("Ctrl+B / X / V", "Copy / cut / paste"),
    ("Ctrl+A", "Select channel pattern"),
    ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
    ("Ctrl+Up / Down", "Transpose +1 / -1"),
    ("Ctrl+I / Ctrl+D", "Insert / delete row"),
    ("Ctrl+Left / Right", "Previous / next order"),
    ("Ctrl+N / Ctrl+P", "New / clone pattern"),
    ("Backspace / Del", "Clear field / cell"),
    ("Ctrl+S", "Save"),
    ("Esc", "Back / quit (twice)"),
];

const HELP_JA: &[(&str, &str)] = &[
    ("F1..F8 / Ctrl+1..8", "各画面へ移動"),
    ("Enter / F9", "曲を再生／停止"),
    ("Shift+Enter", "カーソル行から再生"),
    ("Ctrl+L", "パターンをループ"),
    ("Space", "編集モード切替"),
    ("Z S X D C ... Q 2 W", "鍵盤（2オクターブ）"),
    ("1  /  K", "ノートオフ／カット"),
    ("[  ]", "オクターブ下げ／上げ"),
    ("<  >", "前／次の音色"),
    ("{  }", "編集ステップ -／+"),
    ("Tab / Shift+Tab", "次／前のチャンネル"),
    ("Shift+矢印", "範囲選択"),
    ("Ctrl+B / X / V", "コピー／切取り／貼付け"),
    ("Ctrl+A", "チャンネル全体を選択"),
    ("Ctrl+Z / Ctrl+Y", "元に戻す／やり直し"),
    ("Ctrl+↑ / ↓", "移調 +1／-1"),
    ("Ctrl+I / Ctrl+D", "行の挿入／削除"),
    ("Ctrl+← / →", "前／次のオーダー"),
    ("Ctrl+N / Ctrl+P", "新規／複製パターン"),
    ("Backspace / Del", "項目／セルを消去"),
    ("Ctrl+S", "保存"),
    ("Esc", "戻る／終了（2回）"),
];

const HELP_VI: &[(&str, &str)] = &[
    ("F1..F8 / Ctrl+1..8", "Chuyển màn hình"),
    ("Enter / F9", "Phát / dừng bài"),
    ("Shift+Enter", "Phát từ dòng con trỏ"),
    ("Ctrl+L", "Lặp mẫu hiện tại"),
    ("Space", "Bật/tắt chế độ sửa"),
    ("Z S X D C ... Q 2 W", "Phím đàn (2 quãng tám)"),
    ("1  /  K", "Tắt nốt / cắt nốt"),
    ("[  ]", "Giảm / tăng quãng tám"),
    ("<  >", "Nhạc cụ trước / sau"),
    ("{  }", "Bước sửa - / +"),
    ("Tab / Shift+Tab", "Kênh sau / trước"),
    ("Shift+mũi tên", "Chọn vùng"),
    ("Ctrl+B / X / V", "Sao chép / cắt / dán"),
    ("Ctrl+A", "Chọn cả kênh"),
    ("Ctrl+Z / Ctrl+Y", "Hoàn tác / làm lại"),
    ("Ctrl+↑ / ↓", "Dịch giọng +1 / -1"),
    ("Ctrl+I / Ctrl+D", "Chèn / xoá dòng"),
    ("Ctrl+← / →", "Thứ tự trước / sau"),
    ("Ctrl+N / Ctrl+P", "Mẫu mới / nhân bản"),
    ("Backspace / Del", "Xoá ô / dòng"),
    ("Ctrl+S", "Lưu"),
    ("Esc", "Quay lại / thoát (x2)"),
];
