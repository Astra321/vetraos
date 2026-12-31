//! Panel pages for the desktop itself: notifications and calendar, the display question, sound,
//! keyboard and mouse, time zone and default programs.

use super::theme::*;
use super::{slim_scrollable, shorten, spawn_bg, KodaPanel, Message, SettingsTab};
use chrono::Datelike;
use iced::widget::{button, column, container, horizontal_space, row, slider, text, text_input, Space};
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
    OpenRole(usize),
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
    open_role: Option<usize>,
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

fn card<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content).width(Length::Fill).padding(12).style(bento_card_style).into()
}

fn hint<'a>(s: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    text(s).size(11).color(TEXT_MUTED).into()
}

fn pill<'a>(label: impl text::IntoFragment<'a>, active: bool, act: Message) -> Element<'a, Message> {
    button(text(label).size(11))
        .padding([5, 10])
        .style(move |t, s| pill_button_style(t, s, active))
        .on_press(act)
        .into()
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
            DeskMsg::OpenRole(i) => {
                self.desk.open_role = (self.desk.open_role != Some(i)).then_some(i);
            }
            DeskMsg::SetRole(i, opener) => {
                return spawn_bg(move || {
                    let res = set_default_program(i, &opener);
                    msg(DeskMsg::RoleSet(res, default_programs()))
                });
            }
            DeskMsg::RoleSet(res, roles) => {
                self.desk.open_role = None;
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
        let dnd = self.sys_controls.dnd;
        let mut list = column![].spacing(6);
        let mut count = 0;
        match &self.desk.notices {
            None => list = list.push(card(hint("Reading notifications..."))),
            Some(Err(e)) => list = list.push(card(hint(e.as_str()))),
            Some(Ok(all)) if all.is_empty() => list = list.push(card(hint("No notifications."))),
            Some(Ok(all)) => {
                count = all.len();
                for n in all {
                    let app = if n.app.is_empty() { "Program" } else { n.app.as_str() };
                    let color = if n.urgent { ACCENT_AMBER } else { ACCENT_SKY };
                    let mut c = column![
                        text(app).size(9).color(color),
                        text(shorten(&n.title, 90)).size(12),
                    ]
                    .spacing(2);
                    if !n.body.is_empty() {
                        c = c.push(text(shorten(&n.body, 240)).size(11).color(TEXT_SECONDARY));
                    }
                    list = list.push(
                        container(c).width(Length::Fill).padding([8, 11]).style(bento_card_style),
                    );
                }
            }
        }
        column![
            self.header_bar("Notifications", format!("{count} in this session · Win+N")),
            row![
                pill("Do not disturb", dnd, Message::ToggleDnd),
                horizontal_space(),
                button(text("Clear all").size(11))
                    .padding([5, 10])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press_maybe((count > 0).then_some(msg(DeskMsg::ClearNotices))),
            ],
            slim_scrollable(list).height(Length::Fill),
            self.view_calendar(),
        ]
        .spacing(9)
        .into()
    }

    fn view_calendar(&self) -> Element<'_, Message> {
        let today = chrono::Local::now().date_naive();
        let (year, month) = shift_month(today.year(), today.month(), self.desk.month_offset);
        let title = chrono::NaiveDate::from_ymd_opt(year, month, 1)
            .map(|d| d.format("%B %Y").to_string())
            .unwrap_or_default();
        let cell = |label: String, color, marked: bool| {
            let c = container(text(label).size(11).color(color))
                .center_x(Length::FillPortion(1))
                .padding([4, 0]);
            if marked { c.style(badge_chip_style) } else { c }
        };
        let mut grid = column![].spacing(1);
        let mut names = row![];
        for d in ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"] {
            names = names.push(cell(d.into(), TEXT_MUTED, false));
        }
        grid = grid.push(names);
        for week in month_weeks(year, month) {
            let mut r = row![];
            for day in week {
                let is_today = self.desk.month_offset == 0 && day == Some(today.day());
                let color = if is_today { ACCENT_SKY } else { TEXT_PRIMARY };
                r = r.push(cell(day.map(|d| d.to_string()).unwrap_or_default(), color, is_today));
            }
            grid = grid.push(r);
        }
        card(
            column![
                row![
                    button(text(title).size(12))
                        .padding([4, 8])
                        .style(|t, s| ghost_pill_style(t, s, false))
                        .on_press(msg(DeskMsg::Month(0))),
                    horizontal_space(),
                    pill("‹", false, msg(DeskMsg::Month(-1))),
                    pill("›", false, msg(DeskMsg::Month(1))),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
                grid,
            ]
            .spacing(6),
        )
    }

    // ---- Settings pages ---------------------------------------------------------------------

    pub fn view_display_question(&self) -> Option<Element<'_, Message>> {
        let p = self.desk.pending.as_ref()?;
        Some(card(
            row![
                column![
                    text("Keep this display setting?").size(13),
                    hint(format!(
                        "{} · {} · the old one returns in {} s",
                        p.output, p.value, p.seconds_left
                    )),
                ]
                .spacing(2)
                .width(Length::Fill),
                pill("Go back", false, msg(DeskMsg::AnswerDisplay(false))),
                pill("Keep", true, msg(DeskMsg::AnswerDisplay(true))),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ))
    }

    pub fn view_settings_sound(&self) -> Element<'_, Message> {
        let Some(s) = &self.desk.sound else {
            return card(hint("Reading sound devices..."));
        };
        let group = |title: &'static str, list: &[SoundDevice], is_output: bool, none: &'static str| {
            let mut col = column![text(title).size(13)].spacing(6);
            if list.is_empty() {
                col = col.push(hint(none));
            }
            for d in list {
                let active = d.active;
                col = col.push(
                    button(text(shorten(&d.label, 70)).size(11))
                        .width(Length::Fill)
                        .padding([7, 10])
                        .style(move |t, s| pill_button_style(t, s, active))
                        .on_press(msg(DeskMsg::UseSound(d.name.clone(), is_output))),
                );
            }
            card(col)
        };
        let muted = self.sys_controls.muted;
        column![
            card(
                column![
                    row![
                        text("Volume").size(13),
                        horizontal_space(),
                        text(format!("{}%", self.sys_controls.volume_percent)).size(11).color(ACCENT_SKY),
                        pill(if muted { "Unmute" } else { "Mute" }, muted, Message::ToggleMute),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    slider(0..=150, self.sys_controls.volume_percent, Message::VolumeSlide)
                        .style(glass_slider_style),
                ]
                .spacing(8)
            ),
            group("Play sound on", &s.outputs, true, "No speakers or headphones were found."),
            group("Record sound with", &s.inputs, false, "No microphone was found."),
        ]
        .spacing(10)
        .into()
    }

    pub fn view_settings_input(&self) -> Element<'_, Message> {
        let Some(i) = &self.desk.input else {
            return card(hint("Reading keyboard and mouse settings..."));
        };
        let name_of = |code: &str| {
            i.layouts.iter().find(|(c, _)| c == code).map_or(code.to_string(), |(_, n)| n.clone())
        };
        let mut chosen = row![].spacing(6);
        for code in &i.keyboard.layouts {
            let only_one = i.keyboard.layouts.len() == 1;
            chosen = chosen.push(
                button(text(format!("{}{}", name_of(code), if only_one { "" } else { "  ×" })).size(11))
                    .padding([5, 10])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press_maybe((!only_one).then(|| msg(DeskMsg::RemoveLayout(code.clone())))),
            );
        }
        let mut found = row![].spacing(6);
        let q = self.desk.layout_search.trim().to_lowercase();
        if !q.is_empty() {
            for (code, name) in i
                .layouts
                .iter()
                .filter(|(c, n)| (n.to_lowercase().contains(&q) || *c == q) && !i.keyboard.layouts.contains(c))
                .take(4)
            {
                found = found.push(pill(format!("+ {name}"), false, msg(DeskMsg::AddLayout(code.clone()))));
            }
        }
        let mut switches = row![text("Change with").size(11).color(TEXT_SECONDARY)]
            .spacing(6)
            .align_y(Alignment::Center);
        for (option, label) in LAYOUT_SWITCHES {
            switches =
                switches.push(pill(label, i.keyboard.switch == option, msg(DeskMsg::LayoutSwitch(option))));
        }
        column![
            card(
                column![
                    row![text("Keyboard languages").size(13), horizontal_space(), hint("After the next login")],
                    chosen.wrap(),
                    text_input("Add a language, for example French", &self.desk.layout_search)
                        .on_input(|q| msg(DeskMsg::LayoutSearch(q)))
                        .style(glass_input_style)
                        .padding([7, 10])
                        .size(11),
                    found.wrap(),
                    switches.wrap(),
                ]
                .spacing(9)
            ),
            pointer_card("Mouse", Pointer::Mouse, &i.mouse),
            pointer_card("Touchpad", Pointer::Touchpad, &i.touchpad),
        ]
        .spacing(10)
        .into()
    }

    pub fn view_settings_region(&self) -> Element<'_, Message> {
        let Some(r) = &self.desk.region else {
            return card(hint("Reading time zone and programs..."));
        };
        let mut zones = row![].spacing(6);
        let q = self.desk.zone_search.trim().to_lowercase().replace(' ', "_");
        if q.len() >= 2 {
            for z in r.zones.iter().filter(|z| z.to_lowercase().contains(&q)).take(8) {
                zones = zones.push(pill(z.as_str(), *z == r.zone, msg(DeskMsg::SetZone(z.clone()))));
            }
        }
        let zone = if r.zone.is_empty() { "unknown" } else { r.zone.as_str() };
        let mut programs = column![text("Open with").size(13)].spacing(6);
        for (i, (role, choice)) in FILE_ROLES.iter().zip(&r.roles).enumerate() {
            let now = choice
                .openers
                .iter()
                .find(|o| o.id == choice.current)
                .map_or(if choice.current.is_empty() { "nothing" } else { &choice.current }, |o| &o.name);
            let open = self.desk.open_role == Some(i);
            programs = programs.push(
                button(
                    row![
                        text(role.label).size(11).width(Length::Fixed(110.0)),
                        text(shorten(now, 44)).size(11).color(TEXT_SECONDARY),
                    ]
                    .spacing(8),
                )
                .width(Length::Fill)
                .padding([7, 10])
                .style(move |t, s| sidebar_row_style(t, s, open))
                .on_press(msg(DeskMsg::OpenRole(i))),
            );
            if open {
                let mut offers = row![].spacing(6);
                for o in &choice.openers {
                    offers = offers.push(pill(
                        shorten(&o.name, 30),
                        o.id == choice.current,
                        msg(DeskMsg::SetRole(i, o.clone())),
                    ));
                }
                programs = programs.push(if choice.openers.is_empty() {
                    hint("No installed program opens these files.")
                } else {
                    offers.wrap().into()
                });
            }
        }
        column![
            card(
                column![
                    row![
                        text("Time zone").size(13),
                        horizontal_space(),
                        text(zone).size(11).color(ACCENT_SKY),
                    ],
                    text_input("Search a city, for example Cairo", &self.desk.zone_search)
                        .on_input(|q| msg(DeskMsg::ZoneSearch(q)))
                        .style(glass_input_style)
                        .padding([7, 10])
                        .size(11),
                    zones.wrap(),
                ]
                .spacing(9)
            ),
            card(programs),
        ]
        .spacing(10)
        .into()
    }
}

fn pointer_card<'a>(title: &'static str, which: Pointer, p: &PointerSettings) -> Element<'a, Message> {
    let toggle = |label: &'static str, option: &'static str, on: bool| {
        pill(
            label,
            on,
            msg(DeskMsg::PointerSave(which, option, if on { "no" } else { "yes" }.into())),
        )
    };
    let mut switches = row![toggle("Natural scrolling", "naturalScroll", p.natural_scroll)].spacing(6);
    if which == Pointer::Touchpad {
        switches = switches.push(toggle("Tap to click", "tap", p.tap));
    }
    switches = switches.push(toggle("Left-handed", "leftHanded", p.left_handed));
    card(
        column![
            text(title).size(13),
            row![
                text("Speed").size(11).color(TEXT_SECONDARY),
                slider(-1.0_f32..=1.0, p.speed, move |v| msg(DeskMsg::PointerSpeed(which, v)))
                    .step(0.05_f32)
                    .on_release(msg(DeskMsg::PointerSave(which, "accelSpeed", format!("{:.2}", p.speed))))
                    .style(glass_slider_style),
                Space::with_width(4),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            switches,
        ]
        .spacing(9),
    )
}
