use iced::widget::{button, container, scrollable, slider, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

pub const TEXT_PRIMARY: Color = Color::from_rgb(0.95, 0.97, 1.0);
pub const TEXT_SECONDARY: Color = Color::from_rgba(0.76, 0.84, 0.96, 0.72);
pub const TEXT_MUTED: Color = Color::from_rgba(0.68, 0.76, 0.88, 0.50);
pub const ACCENT_SKY: Color = Color::from_rgb(0.22, 0.74, 0.98);
pub const ACCENT_COBALT: Color = Color::from_rgb(0.20, 0.52, 0.98);
pub const ACCENT_EMERALD: Color = Color::from_rgb(0.20, 0.88, 0.58);
pub const ACCENT_VIOLET: Color = Color::from_rgb(0.68, 0.52, 0.99);
pub const ACCENT_AMBER: Color = Color::from_rgb(0.98, 0.76, 0.28);

pub fn transparent_app_style(_theme: &Theme) -> iced_layershell::Appearance {
    iced_layershell::Appearance {
        background_color: Color::TRANSPARENT,
        text_color: TEXT_PRIMARY,
    }
}

/// Slim floating Smooth dock glass island — dark obsidian OLED tint with crisp top-lit rim.
pub fn glass_island_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.035, 0.048, 0.082, 0.86))),
        border: Border {
            color: Color::from_rgba(0.70, 0.85, 1.0, 0.14),
            width: 1.0,
            radius: 16.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.62),
            offset: Vector::new(0.0, 6.0),
            blur_radius: 20.0,
        },
        ..container::Style::default()
    }
}

/// Outer machined Double-Bezel shell for floating overlays (concentric 22px radius).
pub fn glass_panel_outer_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.032, 0.044, 0.076, 0.92))),
        border: Border {
            color: Color::from_rgba(0.66, 0.83, 1.0, 0.16),
            width: 1.0,
            radius: 22.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.78),
            offset: Vector::new(0.0, 14.0),
            blur_radius: 34.0,
        },
        ..container::Style::default()
    }
}

/// Inner concentric core surface inside a Double-Bezel panel (radius = 22 - 5 = 17px).
pub fn glass_panel_inner_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.050, 0.068, 0.112, 0.68))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.055),
            width: 1.0,
            radius: 17.0.into(),
        },
        ..container::Style::default()
    }
}

/// Sleek dark obsidian bento module — subtle contrast without muddy gray fill.
pub fn bento_card_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.075, 0.100, 0.158, 0.56))),
        border: Border {
            color: Color::from_rgba(0.75, 0.88, 1.0, 0.075),
            width: 1.0,
            radius: 13.0.into(),
        },
        ..container::Style::default()
    }
}

/// Machined tray for segmented pill controls (Hub tabs, Obsidian/Aurora toggle).
pub fn segmented_tray_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.020, 0.028, 0.050, 0.78))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.065),
            width: 1.0,
            radius: 12.0.into(),
        },
        ..container::Style::default()
    }
}

pub fn segmented_item_style(_theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let bg = if active {
        match status {
            button::Status::Hovered => Color::from_rgba(0.22, 0.56, 1.0, 0.94),
            _ => Color::from_rgba(0.18, 0.48, 0.95, 0.86),
        }
    } else {
        match status {
            button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.07),
            button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.12),
            _ => Color::TRANSPARENT,
        }
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
        border: Border {
            color: if active {
                Color::from_rgba(0.50, 0.84, 1.0, 0.42)
            } else {
                Color::TRANSPARENT
            },
            width: 1.0,
            radius: 9.0.into(),
        },
        shadow: Shadow::default(),
    }
}

pub fn badge_chip_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.22, 0.65, 1.0, 0.11))),
        border: Border {
            color: Color::from_rgba(0.45, 0.80, 1.0, 0.18),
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
        Color::from_rgba(0.22, 0.64, 1.0, 0.18)
    } else if open {
        Color::from_rgba(1.0, 1.0, 1.0, 0.055)
    } else {
        Color::TRANSPARENT
    };
    let bg = match status {
        button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.12),
        button::Status::Pressed => Color::from_rgba(0.22, 0.60, 1.0, 0.28),
        _ => base_bg,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: if focused {
                Color::from_rgba(0.38, 0.80, 1.0, 0.34)
            } else if matches!(status, button::Status::Hovered) {
                Color::from_rgba(1.0, 1.0, 1.0, 0.12)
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
        button::Status::Hovered => Color::from_rgba(0.18, 0.48, 0.92, 0.24),
        button::Status::Pressed => Color::from_rgba(0.18, 0.48, 0.92, 0.36),
        _ => Color::from_rgba(0.08, 0.11, 0.18, 0.52),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: match status {
                button::Status::Hovered => Color::from_rgba(0.42, 0.80, 1.0, 0.34),
                _ => Color::from_rgba(0.70, 0.84, 1.0, 0.08),
            },
            width: 1.0,
            radius: 14.0.into(),
        },
        shadow: Shadow::default(),
    }
}

pub fn pill_button_style(_theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let base_bg = if active {
        Color::from_rgba(0.18, 0.50, 0.96, 0.88)
    } else {
        Color::from_rgba(0.09, 0.12, 0.20, 0.62)
    };
    let bg = match status {
        button::Status::Hovered => {
            if active {
                Color::from_rgba(0.26, 0.58, 1.0, 0.96)
            } else {
                Color::from_rgba(0.16, 0.23, 0.36, 0.78)
            }
        }
        button::Status::Pressed => Color::from_rgba(0.14, 0.44, 0.88, 0.96),
        _ => base_bg,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: if active {
                Color::from_rgba(0.50, 0.84, 1.0, 0.52)
            } else {
                Color::from_rgba(0.72, 0.86, 1.0, 0.10)
            },
            width: 1.0,
            radius: 10.0.into(),
        },
        shadow: Shadow::default(),
    }
}

pub fn ghost_pill_style(_theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let bg = if active {
        Color::from_rgba(0.20, 0.56, 1.0, 0.24)
    } else {
        match status {
            button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.10),
            button::Status::Pressed => Color::from_rgba(0.20, 0.56, 1.0, 0.30),
            _ => Color::TRANSPARENT,
        }
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: if active {
                Color::from_rgba(0.45, 0.82, 1.0, 0.38)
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
        button::Status::Hovered => Color::from_rgba(0.92, 0.26, 0.30, 0.88),
        button::Status::Pressed => Color::from_rgba(0.76, 0.18, 0.22, 0.96),
        _ => Color::from_rgba(1.0, 1.0, 1.0, 0.055),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.09),
            width: 1.0,
            radius: 999.0.into(),
        },
        shadow: Shadow::default(),
    }
}

/// Custom rounded Obsidian search & text input — ZERO sharp rectangular corners!
pub fn glass_input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let (border_color, bg) = match status {
        text_input::Status::Focused => (
            Color::from_rgba(0.32, 0.78, 1.0, 0.62),
            Color::from_rgba(0.024, 0.036, 0.066, 0.94),
        ),
        text_input::Status::Hovered => (
            Color::from_rgba(0.65, 0.84, 1.0, 0.24),
            Color::from_rgba(0.028, 0.040, 0.072, 0.88),
        ),
        _ => (
            Color::from_rgba(1.0, 1.0, 1.0, 0.10),
            Color::from_rgba(0.022, 0.032, 0.058, 0.82),
        ),
    };
    text_input::Style {
        background: Background::Color(bg),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 12.0.into(),
        },
        icon: TEXT_MUTED,
        placeholder: TEXT_MUTED,
        value: TEXT_PRIMARY,
        selection: Color::from_rgba(0.22, 0.65, 1.0, 0.35),
    }
}

/// Ultra-thin 4px floating pill scrollbar — invisible track, soft frost thumb.
pub fn slim_scroll_style(_theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let scroller_color = match status {
        scrollable::Status::Hovered {
            is_vertical_scrollbar_hovered: true,
            ..
        }
        | scrollable::Status::Dragged { .. } => Color::from_rgba(0.65, 0.86, 1.0, 0.45),
        scrollable::Status::Hovered { .. } => Color::from_rgba(1.0, 1.0, 1.0, 0.22),
        _ => Color::from_rgba(1.0, 1.0, 1.0, 0.10),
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

/// Smooth direct-manipulation Apple Control Center style slider.
pub fn glass_slider_style(_theme: &Theme, status: slider::Status) -> slider::Style {
    let handle_border = match status {
        slider::Status::Hovered | slider::Status::Dragged => ACCENT_SKY,
        _ => Color::from_rgba(0.40, 0.82, 1.0, 0.55),
    };
    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(ACCENT_SKY),
                Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.12)),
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
            background: Background::Color(Color::from_rgb(0.96, 0.98, 1.0)),
            border_width: 1.5,
            border_color: handle_border,
        },
    }
}
