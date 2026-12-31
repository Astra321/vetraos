// Colours, type, spacing and control styles of every VetraOS program.
// docs/DESIGN.md says when to use which; ui.rs builds the shared pieces from them.
#![allow(dead_code)]

use iced::overlay::menu;
use iced::widget::{button, container, pick_list, progress_bar, rule, scrollable, slider, text_input, toggler};
use iced::font::{Family, Weight};
use iced::{Background, Border, Color, Font, Shadow, Theme, Vector};
use std::borrow::Cow;

// ─── Surfaces, from the back to the front ───
pub const BG_CANVAS: Color = Color::from_rgb(0.039, 0.039, 0.047); // #0A0A0C
pub const BG_SIDEBAR: Color = Color::from_rgb(0.059, 0.059, 0.071); // #0F0F12
pub const BG_SURFACE: Color = Color::from_rgb(0.086, 0.086, 0.102); // #16161A
pub const BG_RAISED: Color = Color::from_rgb(0.129, 0.129, 0.153); // #212127, tooltips and menus
pub const HAIRLINE: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.08);

// ─── Text. Solid colours: every one reads at 4.5:1 or better on every surface ───
pub const TEXT_PRIMARY: Color = Color::from_rgb(0.957, 0.957, 0.969); // #F4F4F7
pub const TEXT_SECONDARY: Color = Color::from_rgb(0.722, 0.729, 0.773); // #B8BAC5
pub const TEXT_MUTED: Color = Color::from_rgb(0.561, 0.573, 0.624); // #8F929F
pub const TEXT_DISABLED: Color = Color::from_rgb(0.365, 0.373, 0.412); // #5D5F69
pub const TEXT_ON_LIGHT: Color = Color::from_rgb(0.05, 0.05, 0.07);

// ─── One accent, for what is selected, switched on, focused or a link ───
pub const ACCENT: Color = Color::from_rgb(0.36, 0.76, 0.98); // #5CC2FA
// ─── Meaning. Never the only sign: an icon or a word goes with it ───
pub const SUCCESS: Color = Color::from_rgb(0.24, 0.85, 0.58);
pub const WARNING: Color = Color::from_rgb(0.96, 0.74, 0.28);
pub const DANGER: Color = Color::from_rgb(1.0, 0.45, 0.47);

// ─── Type: four sizes, nothing below 12 ───
pub const CAPTION: f32 = 12.0;
pub const BODY: f32 = 13.0;
pub const TITLE: f32 = 16.0;
pub const DISPLAY: f32 = 22.0;

pub const INTER: Font = Font::with_name("Inter");
pub const MEDIUM: Font = Font { weight: Weight::Medium, ..INTER };
pub const SEMIBOLD: Font = Font { weight: Weight::Semibold, ..INTER };
pub const MONO: Font = Font::with_name("JetBrains Mono");
pub const ICONS: Font = Font { family: Family::Name("Vetra Icons"), ..Font::DEFAULT };

/// The fonts a program has to load itself. Inter and JetBrains Mono come with the system.
pub fn fonts() -> Vec<Cow<'static, [u8]>> {
    vec![Cow::Borrowed(ICON_FONT)]
}
pub const ICON_FONT: &[u8] = include_bytes!("../assets/vetra-icons.ttf");

// ─── Corners ───
pub const R_CONTROL: f32 = 8.0;
pub const R_CARD: f32 = 12.0;
pub const R_PANEL: f32 = 18.0;

fn white(alpha: f32) -> Color {
    Color::from_rgba(1.0, 1.0, 1.0, alpha)
}

fn tint(color: Color, alpha: f32) -> Color {
    Color { a: alpha, ..color }
}

fn border(color: Color, radius: f32) -> Border {
    Border { color, width: if color.a > 0.0 { 1.0 } else { 0.0 }, radius: radius.into() }
}

fn surface(background: Color, line: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(background)),
        border: border(line, radius),
        ..container::Style::default()
    }
}

fn control(background: Color, text: Color, line: Color, radius: f32) -> button::Style {
    button::Style {
        background: Some(Background::Color(background)),
        text_color: text,
        border: border(line, radius),
        shadow: Shadow::default(),
    }
}

pub fn transparent_app_style(_theme: &Theme) -> iced_layershell::Appearance {
    iced_layershell::Appearance {
        background_color: Color::TRANSPARENT,
        text_color: TEXT_PRIMARY,
    }
}

// ─── Containers ───

/// The islands of the dock and the volume display.
pub fn glass_island_style(_theme: &Theme) -> container::Style {
    container::Style {
        shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.5), offset: Vector::new(0.0, 6.0), blur_radius: 18.0 },
        ..surface(Color::from_rgba(0.055, 0.055, 0.066, 0.92), white(0.10), 16.0)
    }
}

/// A panel that floats over the desktop.
pub fn panel_style(_theme: &Theme) -> container::Style {
    surface(Color::from_rgba(0.059, 0.059, 0.071, 0.98), white(0.12), R_PANEL)
}

/// The background of a program with its own window.
pub fn canvas_style(_theme: &Theme) -> container::Style {
    surface(BG_CANVAS, Color::TRANSPARENT, 0.0)
}

/// The side with places, pages or steps.
pub fn rail_style(_theme: &Theme) -> container::Style {
    surface(BG_SIDEBAR, HAIRLINE, R_CARD)
}

pub fn card_style(_theme: &Theme) -> container::Style {
    surface(BG_SURFACE, HAIRLINE, R_CARD)
}

/// A card that carries a warning, an error or good news.
pub fn tinted_card_style(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| surface(tint(color, 0.08), tint(color, 0.28), R_CARD)
}

pub fn composer_card_style(_theme: &Theme) -> container::Style {
    surface(BG_SURFACE, white(0.14), 16.0)
}

pub fn segmented_tray_style(_theme: &Theme) -> container::Style {
    surface(Color::from_rgb(0.047, 0.047, 0.059), HAIRLINE, 10.0)
}

pub fn badge_chip_style(_theme: &Theme) -> container::Style {
    surface(white(0.07), Color::TRANSPARENT, 6.0)
}

pub fn tinted_chip_style(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| surface(tint(color, 0.14), Color::TRANSPARENT, 6.0)
}

/// Today in the calendar.
pub fn today_style(_theme: &Theme) -> container::Style {
    surface(ACCENT, Color::TRANSPARENT, 999.0)
}

pub fn keycap_style(_theme: &Theme) -> container::Style {
    surface(white(0.08), white(0.12), 6.0)
}

pub fn tooltip_style(_theme: &Theme) -> container::Style {
    container::Style { text_color: Some(TEXT_PRIMARY), ..surface(BG_RAISED, white(0.14), R_CONTROL) }
}

pub fn hairline_style(_theme: &Theme) -> rule::Style {
    rule::Style { color: HAIRLINE, width: 1, radius: 0.0.into(), fill_mode: rule::FillMode::Full }
}

// ─── Buttons. A view has one primary button at most ───

/// The one thing this view is for.
pub fn primary_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (bg, text) = match status {
        button::Status::Active => (Color::from_rgb(0.925, 0.925, 0.945), TEXT_ON_LIGHT),
        button::Status::Hovered => (Color::WHITE, TEXT_ON_LIGHT),
        button::Status::Pressed => (Color::from_rgb(0.80, 0.81, 0.85), TEXT_ON_LIGHT),
        button::Status::Disabled => (white(0.10), TEXT_DISABLED),
    };
    control(bg, text, Color::TRANSPARENT, R_CONTROL)
}

/// Everything else that can be pressed.
pub fn secondary_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (bg, text, line) = match status {
        button::Status::Active => (white(0.065), TEXT_PRIMARY, white(0.10)),
        button::Status::Hovered => (white(0.12), TEXT_PRIMARY, white(0.16)),
        button::Status::Pressed => (white(0.18), TEXT_PRIMARY, white(0.18)),
        button::Status::Disabled => (white(0.025), TEXT_DISABLED, white(0.05)),
    };
    control(bg, text, line, R_CONTROL)
}

/// Icons in a toolbar and quiet actions at the end of a row.
pub fn ghost_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (bg, text) = match status {
        button::Status::Active => (Color::TRANSPARENT, TEXT_SECONDARY),
        button::Status::Hovered => (white(0.09), TEXT_PRIMARY),
        button::Status::Pressed => (white(0.15), TEXT_PRIMARY),
        button::Status::Disabled => (Color::TRANSPARENT, TEXT_DISABLED),
    };
    control(bg, text, Color::TRANSPARENT, R_CONTROL)
}

/// Deletes, ends or turns something off. Red before it is touched, not only after.
pub fn danger_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (bg, text, line) = match status {
        button::Status::Active => (tint(DANGER, 0.09), DANGER, tint(DANGER, 0.24)),
        button::Status::Hovered => (Color::from_rgb(0.80, 0.20, 0.24), Color::WHITE, Color::TRANSPARENT),
        button::Status::Pressed => (Color::from_rgb(0.66, 0.15, 0.19), Color::WHITE, Color::TRANSPARENT),
        button::Status::Disabled => (white(0.025), TEXT_DISABLED, white(0.05)),
    };
    control(bg, text, line, R_CONTROL)
}

/// The same, for an icon at the end of a row: quiet until the pointer is on it.
pub fn danger_ghost_style(theme: &Theme, status: button::Status) -> button::Style {
    match status {
        button::Status::Active | button::Status::Disabled => ghost_style(theme, status),
        _ => danger_style(theme, status),
    }
}

/// The last line of a menu: ends something.
pub fn danger_row_style(_theme: &Theme, status: button::Status) -> button::Style {
    match status {
        button::Status::Active | button::Status::Disabled => control(Color::TRANSPARENT, DANGER, Color::TRANSPARENT, R_CONTROL),
        _ => control(tint(DANGER, 0.16), DANGER, Color::TRANSPARENT, R_CONTROL),
    }
}

/// One of several values, or a tile that is on. Selected is the accent, never the primary white.
pub fn choice_style(theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    if !selected {
        return secondary_style(theme, status);
    }
    let bg = match status {
        button::Status::Hovered => 0.26,
        button::Status::Pressed => 0.32,
        _ => 0.17,
    };
    control(tint(ACCENT, bg), TEXT_PRIMARY, tint(ACCENT, 0.55), R_CONTROL)
}

pub fn segmented_item_style(_theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let (bg, text) = match (active, status) {
        (true, _) => (white(0.13), TEXT_PRIMARY),
        (_, button::Status::Hovered) => (white(0.06), TEXT_PRIMARY),
        (_, button::Status::Pressed) => (white(0.10), TEXT_PRIMARY),
        (_, button::Status::Disabled) => (Color::TRANSPARENT, TEXT_DISABLED),
        _ => (Color::TRANSPARENT, TEXT_SECONDARY),
    };
    control(bg, text, Color::TRANSPARENT, 7.0)
}

/// A page or place in the rail, and a row of a list.
pub fn sidebar_row_style(_theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let (bg, text) = match (active, status) {
        (true, _) => (white(0.11), TEXT_PRIMARY),
        (_, button::Status::Hovered) => (white(0.06), TEXT_PRIMARY),
        (_, button::Status::Pressed) => (white(0.10), TEXT_PRIMARY),
        (_, button::Status::Disabled) => (Color::TRANSPARENT, TEXT_DISABLED),
        _ => (Color::TRANSPARENT, TEXT_SECONDARY),
    };
    control(bg, text, Color::TRANSPARENT, R_CONTROL)
}

/// A row in a list of files or results: the selection is the accent, so that it is found at once.
pub fn list_row_style(theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    if selected {
        return control(tint(ACCENT, 0.18), TEXT_PRIMARY, Color::TRANSPARENT, R_CONTROL);
    }
    button::Style { text_color: TEXT_PRIMARY, ..sidebar_row_style(theme, status, false) }
}

pub fn dock_icon_style(_theme: &Theme, status: button::Status, focused: bool) -> button::Style {
    let bg = match status {
        button::Status::Hovered => white(0.12),
        button::Status::Pressed => white(0.18),
        _ if focused => white(0.12),
        _ => Color::TRANSPARENT,
    };
    control(bg, if focused { TEXT_PRIMARY } else { TEXT_SECONDARY }, Color::TRANSPARENT, 10.0)
}

pub fn app_tile_style(_theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    let bg = match status {
        button::Status::Hovered => white(0.09),
        button::Status::Pressed => white(0.14),
        _ if selected => white(0.09),
        _ => Color::TRANSPARENT,
    };
    control(bg, TEXT_PRIMARY, Color::TRANSPARENT, R_CARD)
}

// ─── Inputs ───

pub fn input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let line = match status {
        text_input::Status::Focused => ACCENT,
        text_input::Status::Hovered => white(0.22),
        text_input::Status::Active => white(0.13),
        text_input::Status::Disabled => white(0.06),
    };
    text_input::Style {
        background: Background::Color(Color::from_rgb(0.047, 0.047, 0.059)),
        border: border(line, R_CONTROL),
        icon: TEXT_MUTED,
        placeholder: TEXT_MUTED,
        value: if matches!(status, text_input::Status::Disabled) { TEXT_DISABLED } else { TEXT_PRIMARY },
        selection: tint(ACCENT, 0.35),
    }
}

/// A search field that fills the top of a panel: no box around it.
pub fn bare_input_style(theme: &Theme, status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        ..input_style(theme, status)
    }
}

pub fn select_style(_theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let (bg, line) = match status {
        pick_list::Status::Active => (white(0.065), white(0.10)),
        pick_list::Status::Hovered => (white(0.12), white(0.16)),
        pick_list::Status::Opened => (white(0.12), ACCENT),
    };
    pick_list::Style {
        text_color: TEXT_PRIMARY,
        placeholder_color: TEXT_MUTED,
        handle_color: TEXT_SECONDARY,
        background: Background::Color(bg),
        border: border(line, R_CONTROL),
    }
}

pub fn select_menu_style(_theme: &Theme) -> menu::Style {
    menu::Style {
        background: Background::Color(BG_RAISED),
        border: border(white(0.16), R_CONTROL),
        text_color: TEXT_PRIMARY,
        selected_text_color: TEXT_PRIMARY,
        selected_background: Background::Color(tint(ACCENT, 0.28)),
    }
}

pub fn switch_style(_theme: &Theme, status: toggler::Status) -> toggler::Style {
    let (on, hovered, enabled) = match status {
        toggler::Status::Active { is_toggled } => (is_toggled, false, true),
        toggler::Status::Hovered { is_toggled } => (is_toggled, true, true),
        toggler::Status::Disabled => (false, false, false),
    };
    let background = match (enabled, on) {
        (false, _) => white(0.06),
        (_, true) => if hovered { Color::from_rgb(0.45, 0.81, 1.0) } else { ACCENT },
        (_, false) => white(if hovered { 0.24 } else { 0.17 }),
    };
    toggler::Style {
        background,
        background_border_width: 0.0,
        background_border_color: Color::TRANSPARENT,
        foreground: if !enabled { TEXT_DISABLED } else if on { TEXT_ON_LIGHT } else { TEXT_PRIMARY },
        foreground_border_width: 0.0,
        foreground_border_color: Color::TRANSPARENT,
    }
}

pub fn slider_style(_theme: &Theme, status: slider::Status) -> slider::Style {
    slider::Style {
        rail: slider::Rail {
            backgrounds: (Background::Color(ACCENT), Background::Color(white(0.16))),
            width: 5.0,
            border: border(Color::TRANSPARENT, 999.0),
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: if matches!(status, slider::Status::Active) { 8.0 } else { 9.0 } },
            background: Background::Color(Color::WHITE),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
    }
}

pub fn progress_style(color: Color) -> impl Fn(&Theme) -> progress_bar::Style {
    move |_| progress_bar::Style {
        background: Background::Color(white(0.12)),
        bar: Background::Color(color),
        border: border(Color::TRANSPARENT, 999.0),
    }
}

/// A thin scrollbar that is always there when there is more to see.
pub fn slim_scroll_style(_theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let color = match status {
        scrollable::Status::Hovered { is_vertical_scrollbar_hovered: true, .. } | scrollable::Status::Dragged { .. } => white(0.45),
        scrollable::Status::Hovered { .. } => white(0.28),
        _ => white(0.16),
    };
    let rail = scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller { color, border: border(Color::TRANSPARENT, 999.0) },
    };
    scrollable::Style { container: container::Style::default(), vertical_rail: rail, horizontal_rail: rail, gap: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(c: Color) -> f32 {
        let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
    }

    fn contrast(a: Color, b: Color) -> f32 {
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_can_be_read_on_every_surface() {
        for (name, text) in [
            ("primary", TEXT_PRIMARY),
            ("secondary", TEXT_SECONDARY),
            ("muted", TEXT_MUTED),
            ("accent", ACCENT),
            ("success", SUCCESS),
            ("warning", WARNING),
            ("danger", DANGER),
        ] {
            for (ground, color) in [("canvas", BG_CANVAS), ("sidebar", BG_SIDEBAR), ("surface", BG_SURFACE), ("raised", BG_RAISED)] {
                let c = contrast(text, color);
                assert!(c >= 4.5, "{name} on {ground} is only {c:.1}:1");
            }
        }
    }

    #[test]
    fn button_labels_can_be_read() {
        for status in [button::Status::Active, button::Status::Hovered, button::Status::Pressed] {
            let style = primary_style(&Theme::Dark, status);
            let Some(Background::Color(bg)) = style.background else { panic!("no background") };
            assert!(contrast(style.text_color, bg) >= 4.5);
        }
        for status in [button::Status::Hovered, button::Status::Pressed] {
            let style = danger_style(&Theme::Dark, status);
            let Some(Background::Color(bg)) = style.background else { panic!("no background") };
            assert!(contrast(style.text_color, bg) >= 4.5);
        }
    }
}
