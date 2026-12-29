use iced::widget::{button, container, scrollable, slider, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

// ─── Neutral Obsidian Surface System (Mobbin v0 / Claude / ChatGPT / Linear) ──
pub const BG_CANVAS: Color = Color::from_rgb(0.039, 0.039, 0.047);   // #0A0A0C True OLED Obsidian
pub const BG_SIDEBAR: Color = Color::from_rgb(0.059, 0.059, 0.071);  // #0F0F12 Recessed Rail
pub const BG_SURFACE: Color = Color::from_rgb(0.086, 0.086, 0.102);  // #16161A Elevated Card

pub const TEXT_PRIMARY: Color = Color::from_rgb(0.96, 0.96, 0.97);   // #F4F4F7 Crisp Neutral White
pub const TEXT_SECONDARY: Color = Color::from_rgba(0.78, 0.79, 0.83, 0.76);
pub const TEXT_MUTED: Color = Color::from_rgba(0.62, 0.64, 0.70, 0.56);

// Semantic accents — reserved strictly for tiny 6px status dots, telemetry & Jarvis states
pub const ACCENT_SKY: Color = Color::from_rgb(0.32, 0.76, 0.98);
pub const ACCENT_COBALT: Color = Color::from_rgb(0.28, 0.56, 0.98);
pub const ACCENT_EMERALD: Color = Color::from_rgb(0.24, 0.85, 0.58);
pub const ACCENT_VIOLET: Color = Color::from_rgb(0.68, 0.55, 0.98);
pub const ACCENT_AMBER: Color = Color::from_rgb(0.96, 0.74, 0.28);

pub fn transparent_app_style(_theme: &Theme) -> iced_layershell::Appearance {
    iced_layershell::Appearance {
        background_color: Color::TRANSPARENT,
        text_color: TEXT_PRIMARY,
    }
}

/// Floating Obsidian Glass Dock Island — pure neutral charcoal with razor-thin top-lit rim.
pub fn glass_island_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.055, 0.055, 0.066, 0.88))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.10),
            width: 1.0,
            radius: 16.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.68),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        },
        ..container::Style::default()
    }
}

/// Outer machined Double-Bezel shell for floating overlays (concentric 20px radius).
pub fn glass_panel_outer_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.048, 0.048, 0.058, 0.95))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.11),
            width: 1.0,
            radius: 20.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.80),
            offset: Vector::new(0.0, 16.0),
            blur_radius: 38.0,
        },
        ..container::Style::default()
    }
}

/// Inner concentric core surface inside a Double-Bezel panel (radius = 20 - 5 = 15px).
pub fn glass_panel_inner_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.068, 0.068, 0.082, 0.72))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.05),
            width: 1.0,
            radius: 15.0.into(),
        },
        ..container::Style::default()
    }
}

/// Clean elevated Obsidian card — neutral charcoal, subtle hairline, zero muddy blue tint.
pub fn bento_card_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.090, 0.090, 0.106, 0.86))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.075),
            width: 1.0,
            radius: 13.0.into(),
        },
        ..container::Style::default()
    }
}

/// Elevated floating prompt composer card (v0 / Claude Mobbin style).
pub fn composer_card_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.095, 0.095, 0.112, 0.96))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.12),
            width: 1.0,
            radius: 16.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 22.0,
        },
        ..container::Style::default()
    }
}

/// Recessed segmented control tray (macOS / Linear neutral dark tray).
pub fn segmented_tray_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.035, 0.035, 0.044, 0.92))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.07),
            width: 1.0,
            radius: 11.0.into(),
        },
        ..container::Style::default()
    }
}

/// Clean neutral segmented item — calm elevated slate on active, transparent on idle (no loud neon blue!).
pub fn segmented_item_style(_theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let bg = if active {
        match status {
            button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.16),
            _ => Color::from_rgba(1.0, 1.0, 1.0, 0.12),
        }
    } else {
        match status {
            button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.06),
            button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.10),
            _ => Color::TRANSPARENT,
        }
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
        border: Border {
            color: if active {
                Color::from_rgba(1.0, 1.0, 1.0, 0.12)
            } else {
                Color::TRANSPARENT
            },
            width: 1.0,
            radius: 8.0.into(),
        },
        shadow: Shadow::default(),
    }
}

/// Borderless flat sidebar nav row (Claude / ChatGPT / Twenty / Graphite Mobbin style).
pub fn sidebar_row_style(_theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let bg = if active {
        Color::from_rgba(1.0, 1.0, 1.0, 0.10)
    } else {
        match status {
            button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.055),
            button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.09),
            _ => Color::TRANSPARENT,
        }
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 9.0.into(),
        },
        shadow: Shadow::default(),
    }
}

/// High-contrast monochrome primary CTA (Pure White pill + deep Obsidian text — v0 / Linear / Apple).
pub fn primary_cta_style(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::from_rgb(1.0, 1.0, 1.0),
        button::Status::Pressed => Color::from_rgb(0.84, 0.85, 0.88),
        _ => Color::from_rgb(0.94, 0.94, 0.96),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: Color::from_rgb(0.05, 0.05, 0.07),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 10.0.into(),
        },
        shadow: Shadow::default(),
    }
}

pub fn badge_chip_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.06))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.10),
            width: 1.0,
            radius: 999.0.into(),
        },
        ..container::Style::default()
    }
}

/// Compact rounded squircle icon hit-target for the Smooth bottom dock.
pub fn dock_icon_style(
    _theme: &Theme,
    status: button::Status,
    focused: bool,
    open: bool,
) -> button::Style {
    let base_bg = if focused {
        Color::from_rgba(1.0, 1.0, 1.0, 0.13)
    } else if open {
        Color::from_rgba(1.0, 1.0, 1.0, 0.045)
    } else {
        Color::TRANSPARENT
    };
    let bg = match status {
        button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.11),
        button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.18),
        _ => base_bg,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: if focused {
                Color::from_rgba(1.0, 1.0, 1.0, 0.18)
            } else if matches!(status, button::Status::Hovered) {
                Color::from_rgba(1.0, 1.0, 1.0, 0.10)
            } else {
                Color::TRANSPARENT
            },
            width: 1.0,
            radius: 11.0.into(),
        },
        shadow: Shadow::default(),
    }
}

/// Clean squircle app tile for Start Menu icon grid.
pub fn app_tile_style(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.10),
        button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.16),
        _ => Color::from_rgba(1.0, 1.0, 1.0, 0.035),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: match status {
                button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.16),
                _ => Color::from_rgba(1.0, 1.0, 1.0, 0.06),
            },
            width: 1.0,
            radius: 14.0.into(),
        },
        shadow: Shadow::default(),
    }
}

/// Refined Obsidian pill button: crisp white-on-obsidian when `active`, calm neutral surface when secondary.
pub fn pill_button_style(_theme: &Theme, status: button::Status, active: bool) -> button::Style {
    if active {
        return primary_cta_style(_theme, status);
    }
    let bg = match status {
        button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.11),
        button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.16),
        _ => Color::from_rgba(1.0, 1.0, 1.0, 0.055),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.09),
            width: 1.0,
            radius: 10.0.into(),
        },
        shadow: Shadow::default(),
    }
}

pub fn ghost_pill_style(_theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let bg = if active {
        Color::from_rgba(1.0, 1.0, 1.0, 0.13)
    } else {
        match status {
            button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.08),
            button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.15),
            _ => Color::TRANSPARENT,
        }
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: if active {
                Color::from_rgba(1.0, 1.0, 1.0, 0.16)
            } else {
                Color::TRANSPARENT
            },
            width: 1.0,
            radius: 10.0.into(),
        },
        shadow: Shadow::default(),
    }
}

pub fn danger_close_style(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::from_rgba(0.90, 0.25, 0.29, 0.88),
        button::Status::Pressed => Color::from_rgba(0.76, 0.18, 0.22, 0.96),
        _ => Color::from_rgba(1.0, 1.0, 1.0, 0.05),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
            width: 1.0,
            radius: 999.0.into(),
        },
        shadow: Shadow::default(),
    }
}

/// Minimal neutral Obsidian input — crisp white focus hairline, zero boxy blue glow.
pub fn glass_input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let (border_color, bg) = match status {
        text_input::Status::Focused => (
            Color::from_rgba(1.0, 1.0, 1.0, 0.34),
            Color::from_rgba(0.055, 0.055, 0.068, 0.98),
        ),
        text_input::Status::Hovered => (
            Color::from_rgba(1.0, 1.0, 1.0, 0.16),
            Color::from_rgba(0.055, 0.055, 0.068, 0.94),
        ),
        _ => (
            Color::from_rgba(1.0, 1.0, 1.0, 0.09),
            Color::from_rgba(0.048, 0.048, 0.058, 0.90),
        ),
    };
    text_input::Style {
        background: Background::Color(bg),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 11.0.into(),
        },
        icon: TEXT_MUTED,
        placeholder: TEXT_MUTED,
        value: TEXT_PRIMARY,
        selection: Color::from_rgba(1.0, 1.0, 1.0, 0.22),
    }
}

/// Ultra-thin 4px floating pill scrollbar — invisible track, soft neutral thumb.
pub fn slim_scroll_style(_theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let scroller_color = match status {
        scrollable::Status::Hovered {
            is_vertical_scrollbar_hovered: true,
            ..
        }
        | scrollable::Status::Dragged { .. } => Color::from_rgba(1.0, 1.0, 1.0, 0.38),
        scrollable::Status::Hovered { .. } => Color::from_rgba(1.0, 1.0, 1.0, 0.20),
        _ => Color::from_rgba(1.0, 1.0, 1.0, 0.08),
    };

    let rail = scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller {
            color: scroller_color,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 999.0.into(),
            },
        },
    };

    scrollable::Style {
        container: container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
    }
}

/// Smooth direct-manipulation Apple Control Center style slider (pure white rail + crisp knob).
pub fn glass_slider_style(_theme: &Theme, status: slider::Status) -> slider::Style {
    let handle_border = match status {
        slider::Status::Hovered | slider::Status::Dragged => Color::WHITE,
        _ => Color::from_rgba(1.0, 1.0, 1.0, 0.40),
    };
    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(Color::from_rgb(0.95, 0.95, 0.97)),
                Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.14)),
            ),
            width: 5.0,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 999.0.into(),
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: 7.5 },
            background: Background::Color(Color::WHITE),
            border_width: 1.5,
            border_color: handle_border,
        },
    }
}
