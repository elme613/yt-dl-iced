use iced::widget::{button, checkbox, container, pick_list, progress_bar, text_input};
use iced::{Background, Border, Color, Theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appearance {
    Light,
    Dark,
}

impl Appearance {
    pub fn detect_windows() -> Self {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let output = std::process::Command::new("reg")
                .args([
                    "query",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                    "/v",
                    "AppsUseLightTheme",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .output();

            if let Ok(out) = output {
                let text = String::from_utf8_lossy(&out.stdout);
                if text.contains("0x1") {
                    return Appearance::Light;
                }
            }
        }
        Appearance::Dark
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Win11Palette {
    pub bg: Color,
    pub card: Color,
    pub card_border: Color,
    pub divider: Color,
    pub control: Color,
    pub control_hover: Color,
    pub control_pressed: Color,
    pub control_border: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub text_tertiary: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_pressed: Color,
    pub accent_text: Color,
    pub danger: Color,
    pub danger_hover: Color,
    pub success: Color,
    pub log_bg: Color,
    pub track: Color,
}

impl Win11Palette {
    pub fn for_appearance(appearance: Appearance) -> Self {
        match appearance {
            Appearance::Dark => Self {
                bg: Color::from_rgb8(0x20, 0x20, 0x20),
                card: Color::from_rgb8(0x2B, 0x2B, 0x2B),
                card_border: Color::from_rgb8(0x38, 0x38, 0x38),
                divider: Color::from_rgb8(0x36, 0x36, 0x36),
                control: Color::from_rgb8(0x36, 0x36, 0x36),
                control_hover: Color::from_rgb8(0x3E, 0x3E, 0x3E),
                control_pressed: Color::from_rgb8(0x2F, 0x2F, 0x2F),
                control_border: Color::from_rgb8(0x47, 0x47, 0x47),
                text: Color::from_rgb8(0xFF, 0xFF, 0xFF),
                text_secondary: Color::from_rgb8(0xC5, 0xC5, 0xC5),
                text_tertiary: Color::from_rgb8(0x8D, 0x8D, 0x8D),
                accent: Color::from_rgb8(0x60, 0xCD, 0xFF),
                accent_hover: Color::from_rgb8(0x55, 0xC2, 0xF2),
                accent_pressed: Color::from_rgb8(0x49, 0xB4, 0xE3),
                accent_text: Color::from_rgb8(0x00, 0x00, 0x00),
                danger: Color::from_rgb8(0xFF, 0x99, 0xA4),
                danger_hover: Color::from_rgb8(0xF0, 0x80, 0x8C),
                success: Color::from_rgb8(0x6C, 0xCB, 0x5F),
                log_bg: Color::from_rgb8(0x1C, 0x1C, 0x1C),
                track: Color::from_rgb8(0x42, 0x42, 0x42),
            },
            Appearance::Light => Self {
                bg: Color::from_rgb8(0xF3, 0xF3, 0xF3),
                card: Color::from_rgb8(0xFF, 0xFF, 0xFF),
                card_border: Color::from_rgb8(0xE5, 0xE5, 0xE5),
                divider: Color::from_rgb8(0xEC, 0xEC, 0xEC),
                control: Color::from_rgb8(0xFB, 0xFB, 0xFB),
                control_hover: Color::from_rgb8(0xF6, 0xF6, 0xF6),
                control_pressed: Color::from_rgb8(0xF0, 0xF0, 0xF0),
                control_border: Color::from_rgb8(0xD9, 0xD9, 0xD9),
                text: Color::from_rgb8(0x1A, 0x1A, 0x1A),
                text_secondary: Color::from_rgb8(0x5C, 0x5C, 0x5C),
                text_tertiary: Color::from_rgb8(0x88, 0x88, 0x88),
                accent: Color::from_rgb8(0x00, 0x5F, 0xB8),
                accent_hover: Color::from_rgb8(0x19, 0x6F, 0xBF),
                accent_pressed: Color::from_rgb8(0x31, 0x7E, 0xC6),
                accent_text: Color::from_rgb8(0xFF, 0xFF, 0xFF),
                danger: Color::from_rgb8(0xC4, 0x2B, 0x1C),
                danger_hover: Color::from_rgb8(0xB0, 0x25, 0x18),
                success: Color::from_rgb8(0x0F, 0x7B, 0x0F),
                log_bg: Color::from_rgb8(0xFA, 0xFA, 0xFA),
                track: Color::from_rgb8(0xD6, 0xD6, 0xD6),
            },
        }
    }

    pub fn iced_theme(self, appearance: Appearance) -> Theme {
        let name = match appearance {
            Appearance::Dark => "Win11 Dark",
            Appearance::Light => "Win11 Light",
        };
        Theme::custom(
            name.to_string(),
            iced::theme::Palette {
                background: self.bg,
                text: self.text,
                primary: self.accent,
                success: self.success,
                warning: Color::from_rgb8(0xFC, 0xE1, 0x00),
                danger: self.danger,
            },
        )
    }
}

pub fn card_style(p: Win11Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.card)),
        border: Border {
            color: p.card_border,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn divider_style(p: Win11Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.divider)),
        ..Default::default()
    }
}

pub fn log_box_style(p: Win11Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.log_bg)),
        border: Border {
            color: p.card_border,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

pub fn primary_button(p: Win11Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => p.accent_hover,
            button::Status::Pressed => p.accent_pressed,
            _ => p.accent,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: p.accent_text,
            border: Border {
                radius: 4.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn danger_button(p: Win11Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => p.danger_hover,
            _ => p.danger,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: p.accent_text,
            border: Border {
                radius: 4.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn standard_button(p: Win11Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => p.control_hover,
            button::Status::Pressed => p.control_pressed,
            _ => p.control,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: p.text,
            border: Border {
                color: p.control_border,
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn input_style(p: Win11Palette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let border_color = match status {
            text_input::Status::Focused { .. } => p.accent,
            _ => p.control_border,
        };
        let border_width = match status {
            text_input::Status::Focused { .. } => 1.5,
            _ => 1.0,
        };
        text_input::Style {
            background: Background::Color(p.control),
            border: Border {
                color: border_color,
                width: border_width,
                radius: 4.0.into(),
            },
            icon: p.text_secondary,
            placeholder: p.text_tertiary,
            value: p.text,
            selection: Color { a: 0.35, ..p.accent },
        }
    }
}

pub fn select_style(p: Win11Palette) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style {
    move |_, status| {
        let bg = match status {
            pick_list::Status::Hovered => p.control_hover,
            _ => p.control,
        };
        let border_color = match status {
            pick_list::Status::Opened { .. } => p.accent,
            _ => p.control_border,
        };
        pick_list::Style {
            text_color: p.text,
            placeholder_color: p.text_tertiary,
            handle_color: p.text_secondary,
            background: Background::Color(bg),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 4.0.into(),
            },
        }
    }
}

pub fn checkbox_style(p: Win11Palette) -> impl Fn(&Theme, checkbox::Status) -> checkbox::Style {
    move |_, status| {
        let (is_checked, is_hovered) = match status {
            checkbox::Status::Active { is_checked } => (is_checked, false),
            checkbox::Status::Hovered { is_checked } => (is_checked, true),
            checkbox::Status::Disabled { is_checked } => (is_checked, false),
        };
        checkbox::Style {
            background: Background::Color(if is_checked {
                if is_hovered { p.accent_hover } else { p.accent }
            } else if is_hovered {
                p.control_hover
            } else {
                p.control
            }),
            icon_color: p.accent_text,
            border: Border {
                color: if is_checked { p.accent } else { p.control_border },
                width: 1.0,
                radius: 4.0.into(),
            },
            text_color: Some(p.text),
        }
    }
}

pub fn progress_style(p: Win11Palette) -> impl Fn(&Theme) -> progress_bar::Style {
    move |_| progress_bar::Style {
        background: Background::Color(p.track),
        bar: Background::Color(p.accent),
        border: Border {
            radius: 999.0.into(),
            ..Default::default()
        },
    }
}
