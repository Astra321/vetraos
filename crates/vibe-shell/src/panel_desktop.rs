//! Panel pages for the desktop itself: notifications and calendar, the display question, sound,
//! keyboard and mouse, time zone and default programs.

use super::theme::*;
use super::ui::{self, glyphs as g, Pick};
use super::{shorten, spawn_bg, KodaPanel, Message, SettingsTab};
use chrono::Datelike;
use iced::widget::{column, container, horizontal_space, row, slider, text};
use iced::{Alignment, Element, Length, Subscription, Task};
use std::time::Duration;
use vibe_core::calendar::{month_weeks, shift_month};
use vibe_core::displays::{
    answer_display, list_displays, pending_display, try_display, DisplayOutput, PendingDisplay,
};
use vibe_core::labwc::{pointer_settings, set_pointer, Pointer, PointerSettings};
use vibe_core::notices::{clear_notices, mark_read, notices, Notice};
use vibe_core::prefs::{
    default_programs, keyboard_settings, known_layouts, save_keyboard, set_default_program,
    set_time_zone, sound_devices, time_zone, time_zones, use_sound_device, KeyboardSettings, Opener,
    RoleChoice, SoundDevice, SoundDevices, FILE_ROLES, LAYOUT_SWITCHES,
};

#[derive(Debug, Clone)]
pub enum DeskMsg {
    Notices(Result<Vec<Notice>, String>),
    ClearNotices,
    Month(i32),
    TryDisplay { output: String, what: &'static str, new: String, old: String },
    DisplayTried(Result<(), String>, Vec<DisplayOutput>),
    DisplayTick,
    AnswerDisplay(bool),
    DisplayAnswered(Result<String, String>, Vec<DisplayOutput>),
    Sound(SoundDevices),
    UseSound(String, bool),
    SoundUsed(Result<(), String>, SoundDevices),
    Input(Box<InputState>),
    LayoutSearch(String),
    AddLayout(String),
    RemoveLayout(String),
    LayoutSwitch(&'static str),
    PointerSpeed(Pointer, f32),
    PointerSave(Pointer, &'static str, String),
    PointerSaved(Result<(), String>, PointerSettings, PointerSettings),
    Region(Box<RegionState>),
    ZoneSearch(String),
    SetZone(String),
    ZoneSet(Result<(), String>, String),
    SetRole(usize, Opener),
    RoleSet(Result<(), String>, Vec<RoleChoice>),
}

#[derive(Debug, Clone)]
pub struct InputState {
    keyboard: KeyboardSettings,
    layouts: Vec<(String, String)>,
    mouse: PointerSettings,
    touchpad: PointerSettings,
}

#[derive(Debug, Clone)]
pub struct RegionState {
    zone: String,
    zones: Vec<String>,
    roles: Vec<RoleChoice>,
}

/// Everything these pages show. `None` means that it is still being read.
#[derive(Default)]
pub struct Desk {
    notices: Option<Result<Vec<Notice>, String>>,
    month_offset: i32,
    pending: Option<PendingDisplay>,
    sound: Option<SoundDevices>,
    input: Option<Box<InputState>>,
    layout_search: String,
    region: Option<Box<RegionState>>,
    zone_search: String,
}

impl Desk {
    pub fn new() -> Self {
        // A display change may still wait for its answer after the panel was closed
        Self { pending: pending_display(), ..Default::default() }
    }
}

fn msg(m: DeskMsg) -> Message {
    Message::Desk(m)
}

pub fn load_notices() -> Task<Message> {
    spawn_bg(|| {
        let list = notices();
        if let Ok(l) = &list {
            let _ = mark_read(l);
        }
        msg(DeskMsg::Notices(list))
    })
}

/// Reads what a settings page needs when it is opened.
pub fn load_tab(tab: SettingsTab) -> Task<Message> {
    match tab {
        SettingsTab::Sound => spawn_bg(|| msg(DeskMsg::Sound(sound_devices()))),
        SettingsTab::Input => spawn_bg(|| {
            msg(DeskMsg::Input(Box::new(InputState {
                keyboard: keyboard_settings(),
                layouts: known_layouts(),
                mouse: pointer_settings(Pointer::Mouse),
                touchpad: pointer_settings(Pointer::Touchpad),
            })))
        }),
        SettingsTab::Region => spawn_bg(|| {
            msg(DeskMsg::Region(Box::new(RegionState {
                zone: time_zone(),
                zones: time_zones(),
                roles: default_programs(),
            })))
        }),
        _ => Task::none(),
    }
}

impl KodaPanel {
    pub fn desk_ticks(&self) -> Subscription<Message> {
        if self.desk.pending.is_some() {
            iced::time::every(Duration::from_millis(500)).map(|_| msg(DeskMsg::DisplayTick))
        } else {
            Subscription::none()
        }
    }

    fn report<T>(&mut self, res: Result<T, String>, good: &str) {
        self.toast = match res {
            Ok(_) => good.to_string(),
            Err(e) => e,
        };
    }

    pub fn update_desk(&mut self, m: DeskMsg) -> Task<Message> {
        match m {
            DeskMsg::Notices(list) => {
                self.desk.notices = Some(list);
                self.loading = false;
            }
            DeskMsg::ClearNotices => {
                if let Some(Ok(list)) = &self.desk.notices {
                    let list = list.clone();
                    return spawn_bg(move || {
                        msg(DeskMsg::Notices(clear_notices(&list).and_then(|_| notices())))
                    });
                }
            }
            DeskMsg::Month(by) => {
                self.desk.month_offset = if by == 0 { 0 } else { self.desk.month_offset + by };
            }
            DeskMsg::TryDisplay { output, what, new, old } => {
                if new == old {
                    return Task::none();
                }
                self.toast = format!("{output}: {new}");
                return spawn_bg(move || {
                    let res = try_display(&output, what, &new, &old);
                    msg(DeskMsg::DisplayTried(res, list_displays()))
                });
            }
            DeskMsg::DisplayTried(res, displays) => {
                self.displays = displays;
                self.desk.pending = pending_display();
                if let Err(e) = res {
                    self.toast = e;
                }
            }
            DeskMsg::DisplayTick => {
                let was = self.desk.pending.take();
                self.desk.pending = pending_display();
                if was.is_some() && self.desk.pending.is_none() {
                    self.toast = "No answer: the old display setting is back.".into();
                    return spawn_bg(|| {
                        // The helper needs a moment to change it back
                        std::thread::sleep(Duration::from_millis(900));
                        msg(DeskMsg::DisplayTried(Ok(()), list_displays()))
                    });
                }
            }
            DeskMsg::AnswerDisplay(keep) => {
                // No more ticks: they would report the end of the question as "no answer"
                self.desk.pending = None;
                self.toast = if keep { "Saving...".into() } else { "Going back...".into() };
                return spawn_bg(move || {
                    let res = answer_display(keep);
                    msg(DeskMsg::DisplayAnswered(res, list_displays()))
                });
            }
            DeskMsg::DisplayAnswered(res, displays) => {
                self.displays = displays;
                self.toast = res.unwrap_or_else(|e| e);
            }
            DeskMsg::Sound(s) => self.desk.sound = Some(s),
            DeskMsg::UseSound(name, is_output) => {
                return spawn_bg(move || {
                    let res = use_sound_device(&name, is_output);
                    msg(DeskMsg::SoundUsed(res, sound_devices()))
                });
            }
            DeskMsg::SoundUsed(res, now) => {
                self.report(res, "Sound device changed.");
                self.desk.sound = Some(now);
            }
            DeskMsg::Input(i) => self.desk.input = Some(i),
            DeskMsg::LayoutSearch(q) => self.desk.layout_search = q,
            DeskMsg::AddLayout(code) => {
                self.desk.layout_search.clear();
                self.change_keyboard(|k| {
                    if !k.layouts.contains(&code) {
                        k.layouts.push(code);
                    }
                });
            }
            DeskMsg::RemoveLayout(code) => self.change_keyboard(|k| k.layouts.retain(|l| *l != code)),
            DeskMsg::LayoutSwitch(option) => self.change_keyboard(|k| k.switch = option.into()),
            DeskMsg::PointerSpeed(which, v) => {
                if let Some(i) = self.desk.input.as_mut() {
                    match which {
                        Pointer::Mouse => i.mouse.speed = v,
                        Pointer::Touchpad => i.touchpad.speed = v,
                    }
                }
            }
            DeskMsg::PointerSave(which, option, value) => {
                return spawn_bg(move || {
                    let res = set_pointer(which, option, &value);
                    msg(DeskMsg::PointerSaved(
                        res,
                        pointer_settings(Pointer::Mouse),
                        pointer_settings(Pointer::Touchpad),
                    ))
                });
            }
            DeskMsg::PointerSaved(res, mouse, touchpad) => {
                self.report(res, "Saved.");
                if let Some(i) = self.desk.input.as_mut() {
                    i.mouse = mouse;
                    i.touchpad = touchpad;
                }
            }
            DeskMsg::Region(r) => self.desk.region = Some(r),
            DeskMsg::ZoneSearch(q) => self.desk.zone_search = q,
            DeskMsg::SetZone(zone) => {
                self.toast = "Waiting for the password window...".into();
                return spawn_bg(move || {
                    let res = set_time_zone(&zone);
                    msg(DeskMsg::ZoneSet(res, time_zone()))
                });
            }
            DeskMsg::ZoneSet(res, now) => {
                if res.is_ok() {
                    self.desk.zone_search.clear();
                }
                self.report(res, "Time zone changed.");
                if let Some(r) = self.desk.region.as_mut() {
                    r.zone = now;
                }
            }
            DeskMsg::SetRole(i, opener) => {
                return spawn_bg(move || {
                    let res = set_default_program(i, &opener);
                    msg(DeskMsg::RoleSet(res, default_programs()))
                });
            }
            DeskMsg::RoleSet(res, roles) => {
                self.report(res, "Default program changed.");
                if let Some(r) = self.desk.region.as_mut() {
                    r.roles = roles;
                }
            }
        }
        Task::none()
    }

    /// Saves at once; the values on screen follow only when that worked.
    fn change_keyboard(&mut self, change: impl FnOnce(&mut KeyboardSettings)) {
        let Some(input) = self.desk.input.as_mut() else { return };
        let mut new = input.keyboard.clone();
        change(&mut new);
        let res = save_keyboard(&new);
        if res.is_ok() {
            input.keyboard = new;
        }
        self.report(res, "Saved. It applies after the next login.");
    }

    // ---- Notifications and calendar ---------------------------------------------------------

    pub fn view_notices(&self) -> Element<'_, Message> {
        let mut count = 0;
        let list: Element<'_, Message> = match &self.desk.notices {
            None => ui::empty(g::BELL, "Reading notifications...", ""),
            Some(Err(e)) => ui::notice(g::WARNING, WARNING, e.as_str()),
            Some(Ok(all)) if all.is_empty() => {
                ui::empty(g::BELL, "No notifications", "What programs tell you is kept here until you log out.")
            }
            Some(Ok(all)) => {
                count = all.len();
                let mut list = column![].spacing(8);
                for n in all {
                    let app = if n.app.is_empty() { "Program" } else { n.app.as_str() };
                    let mut words = column![
                        row![]
                            .push_maybe(n.urgent.then(|| ui::icon(g::WARNING, 13.0).color(WARNING)))
                            .push(ui::hint(app))
                            .spacing(6)
                            .align_y(Alignment::Center),
                        ui::label(shorten(&n.title, 90)),
                    ]
                    .spacing(3);
                    if !n.body.is_empty() {
                        words = words.push(ui::body(shorten(&n.body, 240)));
                    }
                    list = list.push(ui::card(words).padding([10, 13]));
                }
                ui::scroll(list).into()
            }
        };
        column![
            ui::panel_header("Notifications", self.state(String::new()), Message::Dismiss),
            ui::gutter(row![
                ui::label("Do not disturb"),
                ui::switch(self.sys_controls.dnd, Message::ToggleDnd),
                horizontal_space(),
                ui::ghost("Clear all").on_press_maybe((count > 0).then_some(msg(DeskMsg::ClearNotices))),
            ]
            .spacing(10)
            .align_y(Alignment::Center)),
            container(list).height(Length::Fill),
            ui::gutter(self.view_calendar()),
        ]
        .spacing(12)
        .into()
    }

    fn view_calendar(&self) -> Element<'_, Message> {
        let today = chrono::Local::now().date_naive();
        let (year, month) = shift_month(today.year(), today.month(), self.desk.month_offset);
        let title = chrono::NaiveDate::from_ymd_opt(year, month, 1)
            .map(|d| d.format("%B %Y").to_string())
            .unwrap_or_default();
        let mut names = row![];
        for d in ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"] {
            names = names.push(container(ui::hint(d)).center_x(Length::FillPortion(1)).padding([5, 0]));
        }
        let mut grid = column![names];
        for week in month_weeks(year, month) {
            let mut r = row![];
            for day in week {
                let is_today = self.desk.month_offset == 0 && day == Some(today.day());
                let number = text(day.map(|d| d.to_string()).unwrap_or_default())
                    .size(BODY)
                    .font(if is_today { SEMIBOLD } else { INTER })
                    .color(if is_today { TEXT_ON_LIGHT } else { TEXT_PRIMARY });
                let mut cell = container(number).center(27);
                if is_today {
                    cell = cell.style(today_style);
                }
                r = r.push(container(cell).center_x(Length::FillPortion(1)));
            }
            grid = grid.push(r);
        }
        ui::card(
            column![
                row![
                    ui::label(title).width(Length::Fill),
                    ui::icon_button(g::CHEVRON_LEFT, "Month before", Some(msg(DeskMsg::Month(-1)))),
                    ui::ghost("Today").on_press_maybe((self.desk.month_offset != 0).then(|| msg(DeskMsg::Month(0)))),
                    ui::icon_button(g::CHEVRON_RIGHT, "Next month", Some(msg(DeskMsg::Month(1)))),
                ]
                .align_y(Alignment::Center),
                grid,
            ]
            .spacing(4),
        )
        .padding([8, 12])
        .into()
    }

    // ---- Settings pages ---------------------------------------------------------------------

    pub fn view_display_question(&self) -> Option<Element<'_, Message>> {
        let p = self.desk.pending.as_ref()?;
        Some(
            container(
                row![
                    column![
                        ui::label("Keep this display setting?"),
                        ui::hint(format!("{}: {}. The old one comes back in {} s.", p.output, p.value, p.seconds_left)),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    ui::secondary("Go back").on_press(msg(DeskMsg::AnswerDisplay(false))),
                    ui::primary("Keep").on_press(msg(DeskMsg::AnswerDisplay(true))),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding(14)
            .style(tinted_card_style(ACCENT))
            .into(),
        )
    }

    pub fn view_settings_sound(&self) -> Element<'_, Message> {
        let Some(s) = &self.desk.sound else {
            return ui::empty(g::VOLUME, "Looking for sound devices...", "");
        };
        let devices = |title: &'static str, list: &[SoundDevice], is_output: bool, none: &'static str| {
            let body = if list.is_empty() {
                ui::card(ui::hint(none)).into()
            } else {
                ui::options(
                    list.iter()
                        .map(|d| (shorten(&d.label, 80), d.active, msg(DeskMsg::UseSound(d.name.clone(), is_output)))),
                )
            };
            column![ui::section(title), body].spacing(8)
        };
        let c = &self.sys_controls;
        column![
            ui::titled(
                "Volume",
                vec![
                    row![
                        ui::icon(g::VOLUME, 18.0).color(TEXT_SECONDARY),
                        slider(0..=150, c.volume_percent, Message::VolumeSlide).style(slider_style),
                        ui::body(format!("{}%", c.volume_percent)).width(Length::Fixed(42.0)).align_x(Alignment::End),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .into(),
                    ui::setting("Mute", "", ui::switch(c.muted, Message::ToggleMute)),
                    ui::setting(
                        "Volume of each program",
                        "",
                        ui::secondary("Open mixer").on_press(Message::LaunchApp("pavucontrol".into(), vec![])),
                    ),
                ],
            ),
            devices("Speakers and headphones", &s.outputs, true, "No speakers or headphones were found."),
            devices("Microphone", &s.inputs, false, "No microphone was found."),
        ]
        .spacing(20)
        .into()
    }

    pub fn view_settings_input(&self) -> Element<'_, Message> {
        let Some(i) = &self.desk.input else {
            return ui::empty(g::KEYBOARD, "Reading the settings...", "");
        };
        let name_of = |code: &str| {
            i.layouts.iter().find(|(c, _)| c == code).map_or(code.to_string(), |(_, n)| n.clone())
        };
        let only_one = i.keyboard.layouts.len() == 1;
        let mut rows: Vec<Element<'_, Message>> = i
            .keyboard
            .layouts
            .iter()
            .map(|code| {
                let remove = (!only_one).then(|| msg(DeskMsg::RemoveLayout(code.clone())));
                ui::setting(name_of(code), "", ui::icon_danger(g::TRASH, "Remove", remove))
            })
            .collect();
        let q = self.desk.layout_search.trim().to_lowercase();
        let mut add = column![ui::field("Add a language, for example French", &self.desk.layout_search)
            .on_input(|q| msg(DeskMsg::LayoutSearch(q)))]
        .spacing(8);
        if !q.is_empty() {
            let found: Vec<_> = i
                .layouts
                .iter()
                .filter(|(c, n)| (n.to_lowercase().contains(&q) || *c == q) && !i.keyboard.layouts.contains(c))
                .take(6)
                .map(|(code, name)| ui::with_icon(g::PLUS, name.as_str()).on_press(msg(DeskMsg::AddLayout(code.clone()))).into())
                .collect();
            add = add.push(if found.is_empty() {
                ui::hint("No language with this name.").into()
            } else {
                Element::from(iced::widget::Row::with_children(found).spacing(6).wrap())
            });
        }
        rows.push(add.into());
        let switches = LAYOUT_SWITCHES.iter().map(|(id, name)| Pick { id: id.to_string(), name: name.to_string() }).collect();
        rows.push(ui::setting(
            "Change the language with",
            "",
            ui::select(switches, &i.keyboard.switch, "Nothing", |p| {
                msg(DeskMsg::LayoutSwitch(LAYOUT_SWITCHES.iter().find(|(id, _)| *id == p.id).map_or("", |(id, _)| id)))
            }),
        ));
        column![
            column![ui::titled("Keyboard languages", rows), ui::hint("Changes work after the next login.")].spacing(8),
            pointer_group("Mouse", Pointer::Mouse, &i.mouse),
            pointer_group("Touchpad", Pointer::Touchpad, &i.touchpad),
        ]
        .spacing(20)
        .into()
    }

    pub fn view_settings_region(&self) -> Element<'_, Message> {
        let Some(r) = &self.desk.region else {
            return ui::empty(g::GLOBE, "Reading the settings...", "");
        };
        let mut place = column![ui::field("Search a city, for example Cairo", &self.desk.zone_search)
            .on_input(|q| msg(DeskMsg::ZoneSearch(q)))]
        .spacing(8);
        let q = self.desk.zone_search.trim().to_lowercase().replace(' ', "_");
        if q.len() >= 2 {
            let found: Vec<_> = r
                .zones
                .iter()
                .filter(|z| z.to_lowercase().contains(&q))
                .take(8)
                .map(|z| ui::choice(z.replace('_', " "), *z == r.zone).on_press(msg(DeskMsg::SetZone(z.clone()))).into())
                .collect();
            place = place.push(if found.is_empty() {
                ui::hint("No city with this name. Try a bigger one nearby.").into()
            } else {
                Element::from(iced::widget::Row::with_children(found).spacing(6).wrap())
            });
        }
        let zone = if r.zone.is_empty() { "Unknown".into() } else { r.zone.replace('_', " ") };
        let programs = FILE_ROLES
            .iter()
            .zip(&r.roles)
            .enumerate()
            .map(|(i, (role, choice))| {
                if choice.openers.is_empty() {
                    return ui::setting(role.label, "", ui::hint("No program is installed for this"));
                }
                let picks = choice.openers.iter().map(|o| Pick { id: o.id.clone(), name: shorten(&o.name, 40) }).collect();
                let openers = choice.openers.clone();
                let pick = ui::select(picks, &choice.current, "Not chosen", move |p| {
                    match openers.iter().find(|o| o.id == p.id) {
                        Some(o) => msg(DeskMsg::SetRole(i, o.clone())),
                        None => Message::Toast("This program is no longer installed.".into()),
                    }
                });
                ui::setting(role.label, "", pick)
            })
            .collect();
        column![
            ui::titled("Time zone", vec![ui::setting("Now", "", ui::body(zone)), place.into()]),
            ui::titled("Open with", programs),
        ]
        .spacing(20)
        .into()
    }
}

fn pointer_group<'a>(title: &'static str, which: Pointer, p: &PointerSettings) -> Element<'a, Message> {
    let toggle = |name: &'static str, about: &'static str, option: &'static str, on: bool| {
        ui::setting(name, about, ui::switch(on, msg(DeskMsg::PointerSave(which, option, if on { "no" } else { "yes" }.into()))))
    };
    let speed = slider(-1.0_f32..=1.0, p.speed, move |v| msg(DeskMsg::PointerSpeed(which, v)))
        .step(0.05_f32)
        .on_release(msg(DeskMsg::PointerSave(which, "accelSpeed", format!("{:.2}", p.speed))))
        .style(slider_style);
    let mut rows = vec![
        ui::setting(
            "Speed",
            "",
            row![ui::hint("Slow"), speed.width(Length::Fixed(200.0)), ui::hint("Fast")].spacing(10).align_y(Alignment::Center),
        ),
        toggle("Natural scrolling", "The page follows your fingers, as on a phone.", "naturalScroll", p.natural_scroll),
    ];
    if which == Pointer::Touchpad {
        rows.push(toggle("Tap to click", "", "tap", p.tap));
    }
    rows.push(toggle("Left-handed", "Swaps the left and right button.", "leftHanded", p.left_handed));
    ui::titled(title, rows)
}
