# yt-dl-iced

Rust + `iced 0.14` で作成した、Windows 11 Fluent Design 風の動画・音声ダウンローダーです。  
内部で `yt-dlp` と `FFmpeg` を呼び出します。

## 主な機能

- 動画（MP4）・音声（MP3 / M4A）の保存
- 画質選択（最高画質 / 1080p / 720p / 480p）
- プレイリスト対応（ON / OFF 切替）
- 保存先フォルダの選択・エクスプローラー表示
- 進捗バー、ダウンロード速度、残り時間、実行ログのリアルタイム表示
- Windows のライト／ダークテーマ自動追従
- アプリ本体の更新確認・ワンクリック自動更新（GitHub Releases）

## 動作要件・自動セットアップ

`yt-dlp` と `FFmpeg` は起動時に以下の順で自動検出されます。

1. `yt-dl-iced.exe` と同じフォルダ
2. `%LOCALAPPDATA%\yt-dl-iced\bin\`
3. システムの `PATH`

見つからない場合は、**初回起動時に自動で公式配布元から `%LOCALAPPDATA%\yt-dl-iced\bin\` へダウンロード・展開**します（事前の手動インストールや `PATH` 設定は不要です）。

- [yt-dlp](https://github.com/yt-dlp/yt-dlp)
- [FFmpeg](https://github.com/BtbN/FFmpeg-Builds)（動画＋音声の結合、MP3/M4A 変換に使用）

## ビルド方法

```powershell
cargo build --release
```

生成される実行ファイル: `target\release\yt-dl-iced.exe`

## 注意事項

著作権・各サイトの利用規約を遵守し、ご自身が権限を持つ動画やダウンロードが許可されているコンテンツのみを対象としてご利用ください。
