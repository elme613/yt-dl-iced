#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod downloader;
mod theme;
mod tools;
mod updater;

use downloader::{DownloadRequest, OutputFormat, ProgressEvent, VideoQuality};
use iced::futures::SinkExt;
use iced::widget::{
    button, checkbox, column, container, pick_list, progress_bar, row, scrollable, text,
    text_input, Space,
};
use iced::{Alignment, Element, Font, Length, Size, Task};
use std::path::PathBuf;
use theme::{Appearance, Win11Palette};
use tools::{ResolvedTools, SetupEvent};
use updater::{UpdateEvent, UpdateInfo};

const MAX_LOG_LINES: usize = 200;

pub fn main() -> iced::Result {
    let mut app = iced::application(App::new, App::update, App::view)
        .title("yt-dl-iced")
        .window(iced::window::Settings {
            size: Size::new(780.0, 620.0),
            min_size: Some(Size::new(780.0, 620.0)),
            ..Default::default()
        })
        .centered()
        .theme(|state: &App| state.palette().iced_theme(state.appearance));

    if let Some((font_bytes, font_name)) = load_japanese_font() {
        app = app
            .font(font_bytes)
            .default_font(Font::with_name(font_name));
    }

    app.run()
}

fn load_japanese_font() -> Option<(Vec<u8>, &'static str)> {
    let candidates = [
        ("C:\\Windows\\Fonts\\YuGothR.ttc", "Yu Gothic UI"),
        ("C:\\Windows\\Fonts\\YuGothM.ttc", "Yu Gothic UI"),
        ("C:\\Windows\\Fonts\\meiryo.ttc", "Meiryo UI"),
        ("C:\\Windows\\Fonts\\BIZ-UDGothicR.ttc", "BIZ UDGothic"),
    ];

    for (path, name) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            return Some((bytes, name));
        }
    }
    None
}

struct App {
    appearance: Appearance,
    url: String,
    output_dir: PathBuf,
    format: OutputFormat,
    quality: VideoQuality,
    allow_playlist: bool,
    is_setting_up: bool,
    is_updating: bool,
    is_downloading: bool,
    available_update: Option<UpdateInfo>,
    tools: ResolvedTools,
    progress: f32,
    speed: String,
    eta: String,
    status: String,
    last_file: String,
    logs: Vec<String>,
    show_logs: bool,
    active_task: Option<iced::task::Handle>,
}

#[derive(Debug, Clone)]
enum Message {
    ToggleLogs,
    UrlChanged(String),
    FormatSelected(OutputFormat),
    QualitySelected(VideoQuality),
    PlaylistToggled(bool),
    PickFolder,
    FolderPicked(Option<PathBuf>),
    OpenFolder,
    StartDownload,
    CancelDownload,
    SetupEvent(SetupEvent),
    UpdateAvailable(Option<UpdateInfo>),
    StartUpdate,
    DismissUpdate,
    UpdateEvent(UpdateEvent),
    DownloadEvent(ProgressEvent),
    ClearLogs,
}

impl App {
    fn palette(&self) -> Win11Palette {
        Win11Palette::for_appearance(self.appearance)
    }

    fn new() -> (Self, Task<Message>) {
        updater::cleanup_old_binary();
        let appearance = Appearance::detect_windows();
        let output_dir = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));

        let detected = tools::detect_tools();
        let is_setting_up = !detected.is_complete();
        let status = if is_setting_up {
            "必要なツールを自動セットアップ中...".to_string()
        } else {
            "準備完了".to_string()
        };

        let setup_task = if is_setting_up {
            let current = detected.clone();
            let stream = iced::stream::channel(
                128,
                move |mut sender: iced::futures::channel::mpsc::Sender<Message>| async move {
                    tools::ensure_tools(current, |event| {
                        let _ = sender.try_send(Message::SetupEvent(event));
                    })
                    .await;
                    let _ = sender.flush().await;
                },
            );
            Task::run(stream, |msg| msg)
        } else {
            Task::none()
        };

        let update_check_task =
            Task::perform(updater::check_for_update(), Message::UpdateAvailable);

        (
            Self {
                appearance,
                url: String::new(),
                output_dir,
                format: OutputFormat::Mp4,
                quality: VideoQuality::Best,
                allow_playlist: false,
                is_setting_up,
                is_updating: false,
                is_downloading: false,
                available_update: None,
                tools: detected,
                progress: 0.0,
                speed: String::new(),
                eta: String::new(),
                status,
                last_file: String::new(),
                logs: Vec::new(),
                show_logs: true,
                active_task: None,
            },
            Task::batch([setup_task, update_check_task]),
        )
    }

    fn push_log(&mut self, line: String) {
        if self.logs.len() >= MAX_LOG_LINES {
            self.logs.remove(0);
        }
        self.logs.push(line);
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::ToggleLogs => {
                self.show_logs = !self.show_logs;
                Task::none()
            }
            Message::UrlChanged(url) => {
                self.url = url;
                Task::none()
            }
            Message::FormatSelected(format) => {
                self.format = format;
                Task::none()
            }
            Message::QualitySelected(quality) => {
                self.quality = quality;
                Task::none()
            }
            Message::PlaylistToggled(allow) => {
                self.allow_playlist = allow;
                Task::none()
            }
            Message::PickFolder => {
                let current = self.output_dir.clone();
                Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_directory(current)
                            .set_title("保存先フォルダを選択")
                            .pick_folder()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    Message::FolderPicked,
                )
            }
            Message::FolderPicked(Some(path)) => {
                self.output_dir = path;
                Task::none()
            }
            Message::FolderPicked(None) => Task::none(),
            Message::OpenFolder => {
                let dir = self.output_dir.clone();
                #[cfg(windows)]
                {
                    let _ = std::process::Command::new("explorer").arg(dir).spawn();
                }
                Task::none()
            }
            Message::StartDownload => {
                if self.is_downloading || self.is_setting_up || self.is_updating {
                    return Task::none();
                }
                let Some(ytdlp_path) = self.tools.ytdlp.clone() else {
                    self.status = "yt-dlp が利用できません".to_string();
                    return Task::none();
                };
                let trimmed = self.url.trim().to_string();
                if trimmed.is_empty() {
                    self.status = "URL を入力してください".to_string();
                    return Task::none();
                }
                if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
                    self.status =
                        "http:// または https:// で始まるURLを入力してください".to_string();
                    return Task::none();
                }

                self.is_downloading = true;
                self.progress = 0.0;
                self.speed.clear();
                self.eta.clear();
                self.last_file.clear();
                self.status = "ダウンロード開始...".to_string();
                self.push_log(format!("開始: {trimmed}"));

                let req = DownloadRequest {
                    url: trimmed,
                    output_dir: self.output_dir.clone(),
                    format: self.format,
                    quality: self.quality,
                    allow_playlist: self.allow_playlist,
                    ytdlp_path,
                    ffmpeg_dir: self.tools.ffmpeg_dir(),
                };

                let stream = iced::stream::channel(
                    128,
                    move |mut sender: iced::futures::channel::mpsc::Sender<Message>| async move {
                        downloader::run_download(req, |event| {
                            let _ = sender.try_send(Message::DownloadEvent(event));
                        })
                        .await;
                        let _ = sender.flush().await;
                    },
                );

                let (task, handle) = Task::run(stream, |msg| msg).abortable();
                self.active_task = Some(handle);
                task
            }
            Message::CancelDownload => {
                if let Some(handle) = self.active_task.take() {
                    handle.abort();
                }
                self.is_downloading = false;
                self.speed.clear();
                self.eta.clear();
                self.status = "キャンセルしました".to_string();
                self.push_log("ユーザーによりキャンセルされました".to_string());
                Task::none()
            }
            Message::SetupEvent(event) => {
                match event {
                    SetupEvent::Progress {
                        tool,
                        percent,
                        detail,
                    } => {
                        self.progress = percent;
                        self.speed = detail;
                        self.eta.clear();
                        self.status = format!("{tool} を自動導入中... {percent:.1}%");
                    }
                    SetupEvent::Log(line) => {
                        self.push_log(line);
                    }
                    SetupEvent::Finished(Ok(resolved)) => {
                        self.is_setting_up = false;
                        self.tools = resolved;
                        self.progress = 0.0;
                        self.speed.clear();
                        self.eta.clear();
                        self.status = "準備完了".to_string();
                        self.push_log("ツールの自動セットアップが完了しました".to_string());
                    }
                    SetupEvent::Finished(Err(err)) => {
                        self.is_setting_up = false;
                        self.progress = 0.0;
                        self.speed.clear();
                        self.eta.clear();
                        self.status = format!("セットアップエラー: {err}");
                        self.push_log(format!("セットアップエラー: {err}"));
                    }
                }
                Task::none()
            }
            Message::UpdateAvailable(info) => {
                if let Some(ref update) = info {
                    self.push_log(format!(
                        "新しいバージョン {} が利用可能です（現在 v{}）",
                        update.version,
                        updater::CURRENT_VERSION
                    ));
                }
                self.available_update = info;
                Task::none()
            }
            Message::StartUpdate => {
                if self.is_updating || self.is_downloading {
                    return Task::none();
                }
                let Some(info) = self.available_update.clone() else {
                    return Task::none();
                };
                self.is_updating = true;
                self.progress = 0.0;
                self.speed.clear();
                self.eta.clear();
                self.status = format!("{} へ更新中...", info.version);
                self.push_log(format!("アプリの更新を開始: {}", info.version));

                let stream = iced::stream::channel(
                    64,
                    move |mut sender: iced::futures::channel::mpsc::Sender<Message>| async move {
                        updater::download_and_apply_update(info, |event| {
                            let _ = sender.try_send(Message::UpdateEvent(event));
                        })
                        .await;
                        let _ = sender.flush().await;
                    },
                );
                Task::run(stream, |msg| msg)
            }
            Message::DismissUpdate => {
                self.available_update = None;
                Task::none()
            }
            Message::UpdateEvent(event) => {
                match event {
                    UpdateEvent::Progress { percent, detail } => {
                        self.progress = percent;
                        self.speed = detail;
                        self.status = format!("アプリを更新中... {percent:.1}%");
                    }
                    UpdateEvent::Finished(Ok(())) => {
                        self.is_updating = false;
                        self.status = "再起動しています...".to_string();
                    }
                    UpdateEvent::Finished(Err(err)) => {
                        self.is_updating = false;
                        self.progress = 0.0;
                        self.speed.clear();
                        self.status = format!("更新エラー: {err}");
                        self.push_log(format!("更新エラー: {err}"));
                    }
                }
                Task::none()
            }
            Message::DownloadEvent(event) => {
                match event {
                    ProgressEvent::Progress {
                        percent,
                        speed,
                        eta,
                    } => {
                        self.progress = percent;
                        self.speed = speed;
                        self.eta = eta;
                        self.status = format!("ダウンロード中... {percent:.1}%");
                    }
                    ProgressEvent::Destination(path) => {
                        self.last_file = path.clone();
                        self.push_log(format!("保存先: {path}"));
                    }
                    ProgressEvent::Log(line) => {
                        self.push_log(line);
                    }
                    ProgressEvent::Finished(Ok(())) => {
                        self.is_downloading = false;
                        self.active_task = None;
                        self.progress = 100.0;
                        self.speed.clear();
                        self.eta.clear();
                        self.status = "完了しました".to_string();
                        self.push_log("ダウンロードが完了しました".to_string());
                    }
                    ProgressEvent::Finished(Err(err)) => {
                        self.is_downloading = false;
                        self.active_task = None;
                        self.speed.clear();
                        self.eta.clear();
                        self.status = format!("エラー: {err}");
                        self.push_log(format!("エラー: {err}"));
                    }
                }
                Task::none()
            }
            Message::ClearLogs => {
                self.logs.clear();
                Task::none()
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let p = self.palette();

        // URL card (primary action bar)
        let url_input = text_input("動画またはプレイリストの URL を貼り付け...", &self.url)
            .on_input(Message::UrlChanged)
            .on_submit(Message::StartDownload)
            .padding([9, 12])
            .size(13)
            .style(theme::input_style(p));

        let action_btn = if self.is_downloading {
            button(text("キャンセル").size(13).align_x(Alignment::Center))
                .on_press(Message::CancelDownload)
                .style(theme::danger_button(p))
                .padding([9, 20])
                .width(Length::Fixed(126.0))
        } else if self.is_setting_up || self.is_updating {
            button(text(if self.is_updating { "更新中..." } else { "準備中..." }).size(13).align_x(Alignment::Center))
                .style(theme::standard_button(p))
                .padding([9, 20])
                .width(Length::Fixed(126.0))
        } else {
            button(text("ダウンロード").size(13).align_x(Alignment::Center))
                .on_press(Message::StartDownload)
                .style(theme::primary_button(p))
                .padding([9, 20])
                .width(Length::Fixed(126.0))
        };

        let url_card = container(
            row![url_input, action_btn]
                .spacing(10)
                .align_y(Alignment::Center),
        )
        .padding([14, 16])
        .width(Length::Fill)
        .style(theme::card_style(p));

        // Settings card (Windows 11 Settings-style rows)
        let format_picker = pick_list(
            OutputFormat::ALL.as_slice(),
            Some(self.format),
            Message::FormatSelected,
        )
        .width(Length::Fixed(160.0))
        .padding([6, 10])
        .style(theme::select_style(p));

        let quality_control: Element<'_, Message> = if self.format.is_audio_only() {
            text("最高音質（自動）")
                .size(13)
                .color(p.text_secondary)
                .into()
        } else {
            pick_list(
                VideoQuality::ALL.as_slice(),
                Some(self.quality),
                Message::QualitySelected,
            )
            .width(Length::Fixed(160.0))
            .padding([6, 10])
            .style(theme::select_style(p))
            .into()
        };

        let folder_control = row![
            text_input("", &self.output_dir.to_string_lossy())
                .padding([6, 10])
                .size(12)
                .width(Length::Fixed(280.0))
                .style(theme::input_style(p)),
            button(text("参照...").size(12))
                .on_press(Message::PickFolder)
                .padding([6, 12])
                .style(theme::standard_button(p)),
            button(text("開く").size(12))
                .on_press(Message::OpenFolder)
                .padding([6, 12])
                .style(theme::standard_button(p)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let settings_card = container(
            column![
                setting_row(p, "出力形式", "動画（MP4）または音声（MP3 / M4A）", format_picker),
                divider(p),
                setting_row(p, "画質 / 音質", "MP4選択時の最大解像度を指定します", quality_control),
                divider(p),
                setting_row(
                    p,
                    "プレイリスト",
                    "URLにリストが含まれる場合、全件を保存します",
                    checkbox(self.allow_playlist)
                        .label("含める")
                        .on_toggle(Message::PlaylistToggled)
                        .size(16)
                        .style(theme::checkbox_style(p)),
                ),
                divider(p),
                setting_row(p, "保存先フォルダ", "ダウンロードしたファイルの保存先", folder_control),
            ]
            .spacing(10),
        )
        .padding([14, 16])
        .width(Length::Fill)
        .style(theme::card_style(p));

        // Progress card
        let mut meta_parts = vec![format!("{:.1}%", self.progress)];
        if !self.speed.is_empty() {
            meta_parts.push(self.speed.clone());
        }
        if !self.eta.is_empty() {
            meta_parts.push(format!("残り {}", self.eta));
        }

        let mut progress_col = column![
            row![
                text(&self.status).size(13).color(p.text),
                Space::new().width(Length::Fill),
                text(meta_parts.join("  •  "))
                    .size(12)
                    .color(p.text_secondary),
            ]
            .align_y(Alignment::Center),
            progress_bar(0.0..=100.0, self.progress)
                .girth(4.0)
                .style(theme::progress_style(p)),
        ]
        .spacing(8);

        if !self.last_file.is_empty() {
            progress_col = progress_col.push(
                text(format!("保存先: {}", self.last_file))
                    .size(11)
                    .color(p.text_tertiary),
            );
        }

        let progress_card = container(progress_col)
            .padding([12, 16])
            .width(Length::Fill)
            .style(theme::card_style(p));

        // Log section
        let log_header = row![
            text("実行ログ").size(13).color(p.text),
            Space::new().width(Length::Fill),
            if self.show_logs {
                button(text("クリア").size(11))
                    .on_press(Message::ClearLogs)
                    .padding([4, 10])
                    .style(theme::standard_button(p))
            } else {
                button(text("クリア").size(11))
                    .padding([4, 10])
                    .style(theme::standard_button(p))
            },
            button(text(if self.show_logs { "隠す" } else { "表示" }).size(11))
                .on_press(Message::ToggleLogs)
                .padding([4, 10])
                .style(theme::standard_button(p)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let log_area: Element<'_, Message> = if self.show_logs {
            let log_content = if self.logs.is_empty() {
                column![text("ログはここに表示されます。")
                    .size(12)
                    .color(p.text_tertiary)]
            } else {
                self.logs.iter().fold(column![].spacing(2), |col, line| {
                    col.push(text(line).size(11).color(p.text_secondary))
                })
            };

            container(
                scrollable(log_content.width(Length::Fill)).height(Length::Fill),
            )
            .padding([8, 10])
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::log_box_style(p))
            .into()
        } else {
            Space::new().height(Length::Shrink).into()
        };

        let log_section = column![log_header, log_area]
            .spacing(8)
            .height(if self.show_logs {
                Length::Fill
            } else {
                Length::Shrink
            });

        let footer = text(
            "著作権・利用規約を遵守し、ご自身が権限を持つ動画や許可されたコンテンツのみ保存してください。",
        )
        .size(11)
        .color(p.text_tertiary);

        let mut root = column![].spacing(12);

        if let Some(ref update) = self.available_update {
            let banner_btn = if self.is_updating {
                button(text("更新中...").size(12))
                    .padding([5, 12])
                    .style(theme::standard_button(p))
            } else {
                button(text("今すぐ更新").size(12))
                    .on_press(Message::StartUpdate)
                    .padding([5, 12])
                    .style(theme::primary_button(p))
            };

            let mut banner_row = row![
                text(format!(
                    "新しいバージョン {} が利用可能です（現在 v{}）",
                    update.version,
                    updater::CURRENT_VERSION
                ))
                .size(12)
                .color(p.text),
                Space::new().width(Length::Fill),
                banner_btn,
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if !self.is_updating {
                banner_row = banner_row.push(
                    button(text("あとで").size(12))
                        .on_press(Message::DismissUpdate)
                        .padding([5, 10])
                        .style(theme::standard_button(p)),
                );
            }

            let banner = container(banner_row)
                .padding([10, 14])
                .width(Length::Fill)
                .style(theme::card_style(p));
            root = root.push(banner);
        }

        root.push(url_card)
            .push(settings_card)
            .push(progress_card)
            .push(log_section)
            .push(footer)
            .padding(20)
            .height(Length::Fill)
            .into()
    }
}

fn setting_row<'a>(
    p: Win11Palette,
    title: &'a str,
    subtitle: &'a str,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    row![
        column![
            text(title).size(13).color(p.text),
            text(subtitle).size(11).color(p.text_tertiary),
        ]
        .spacing(2),
        Space::new().width(Length::Fill),
        control.into(),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

fn divider<'a>(p: Win11Palette) -> Element<'a, Message> {
    container(Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(1.0))
        .style(theme::divider_style(p))
        .into()
}
