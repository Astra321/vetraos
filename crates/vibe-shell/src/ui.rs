//! The pieces every VetraOS screen is built from: labels, buttons, switches,
//! setting rows, lists and empty states. Colours and sizes come from theme.rs.
#![allow(dead_code)]

use crate::theme::*;
use iced::widget::{
    button, column, container, horizontal_rule, horizontal_space, pick_list, progress_bar, row, scrollable, stack, text,
    text_input, toggler, tooltip, Column, Row, Space,
};
use iced::advanced::text::{Paragraph as _, Renderer as _};
use iced::advanced::widget::{tree, Tree};
use iced::advanced::{self, layout, mouse, renderer, Layout, Widget};
use iced::alignment::{Horizontal, Vertical};
use iced::{Alignment, Color, Element, Font, Length, Padding, Rectangle, Size, Theme};

pub(crate) use crate::glyphs;

type Text<'a> = iced::widget::Text<'a>;

/// By this name the dock, the window rules and the menu recognise a window. Titles change.
pub fn window_named(id: &str) -> iced::window::settings::PlatformSpecific {
    #[cfg(target_os = "linux")]
    return iced::window::settings::PlatformSpecific { application_id: id.into(), ..Default::default() };
    #[cfg(not(target_os = "linux"))]
    {
        let _ = id;
        Default::default()
    }
}

// ─── Words ───

pub fn icon<'a>(glyph: char, size: f32) -> Text<'a> {
    text(glyph.to_string()).font(ICONS).size(size).line_height(1.0).shaping(text::Shaping::Basic)
}

pub fn display<'a>(s: impl text::IntoFragment<'a>) -> Text<'a> {
    text(s).size(DISPLAY).font(SEMIBOLD).color(TEXT_PRIMARY)
}

pub fn title<'a>(s: impl text::IntoFragment<'a>) -> Text<'a> {
    text(s).size(TITLE).font(SEMIBOLD).color(TEXT_PRIMARY)
}

/// The name of a row, a card or a thing.
pub fn label<'a>(s: impl text::IntoFragment<'a>) -> Text<'a> {
    text(s).size(BODY).font(MEDIUM).color(TEXT_PRIMARY)
}

pub fn body<'a>(s: impl text::IntoFragment<'a>) -> Text<'a> {
    text(s).size(BODY).color(TEXT_SECONDARY)
}

pub fn hint<'a>(s: impl text::IntoFragment<'a>) -> Text<'a> {
    text(s).size(CAPTION).color(TEXT_MUTED)
}

/// Names a group of rows.
pub fn section<'a>(s: impl text::IntoFragment<'a>) -> Text<'a> {
    text(s).size(CAPTION).font(SEMIBOLD).color(TEXT_MUTED)
}

/// Words that stay on one line and end in "…" when there is no room for all of them.
/// Iced 0.13 breaks every text that is too wide, whatever its `wrapping` says.
pub struct OneLine {
    words: String,
    size: f32,
    font: Font,
    color: Option<Color>,
}

pub fn one_line<'a>(words: impl text::IntoFragment<'a>) -> OneLine {
    OneLine { words: words.into_fragment().replace(['\n', '\r', '\t'], " "), size: BODY, font: INTER, color: None }
}

impl OneLine {
    pub fn size(self, size: impl Into<f32>) -> Self {
        Self { size: size.into(), ..self }
    }

    pub fn font(self, font: Font) -> Self {
        Self { font, ..self }
    }

    pub fn color(self, color: Color) -> Self {
        Self { color: Some(color), ..self }
    }

    fn paragraph(&self, words: &str) -> Paragraph {
        Paragraph::with_text(advanced::Text {
            content: words,
            bounds: Size::INFINITY,
            size: self.size.into(),
            line_height: text::LineHeight::default(),
            font: self.font,
            horizontal_alignment: Horizontal::Left,
            vertical_alignment: Vertical::Top,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::None,
        })
    }
}

/// The longest beginning that still fits, with "…" behind it.
fn shortened(words: &str, fits: impl Fn(&str) -> bool) -> String {
    let ends: Vec<usize> = words.char_indices().map(|(i, _)| i).collect();
    let cut = |n: usize| format!("{}…", words[..ends[n]].trim_end());
    let (mut good, mut bad) = (0, ends.len());
    while bad - good > 1 {
        let middle = (good + bad) / 2;
        if fits(&cut(middle)) {
            good = middle;
        } else {
            bad = middle;
        }
    }
    if ends.is_empty() { String::new() } else { cut(good) }
}

type Paragraph = <iced::Renderer as advanced::text::Renderer>::Paragraph;

#[derive(Default)]
struct Line {
    /// Words, size and width that the paragraph was made for
    of: Option<(String, f32, Font, f32)>,
    paragraph: Paragraph,
}

impl<M> Widget<M, Theme, iced::Renderer> for OneLine {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Line>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Line::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(&self, tree: &mut Tree, _: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let line = tree.state.downcast_mut::<Line>();
        let room = limits.max().width;
        let of = (self.words.clone(), self.size, self.font, room);
        if line.of.as_ref() != Some(&of) {
            let whole = self.paragraph(&self.words);
            line.paragraph = if whole.min_width() <= room {
                whole
            } else {
                self.paragraph(&shortened(&self.words, |s| self.paragraph(s).min_width() <= room))
            };
            line.of = Some(of);
        }
        let own = Size::new(line.paragraph.min_width().min(room), self.size * 1.3);
        layout::Node::new(limits.resolve(Length::Fill, Length::Shrink, own))
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        _: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let line = tree.state.downcast_ref::<Line>();
        let color = self.color.unwrap_or(style.text_color);
        renderer.fill_paragraph(&line.paragraph, layout.position(), color, *viewport);
    }
}

impl<'a, M: 'a> From<OneLine> for Element<'a, M> {
    fn from(line: OneLine) -> Self {
        Element::new(line)
    }
}

// ─── Buttons ───

const PAD: Padding = Padding { top: 7.0, bottom: 7.0, left: 13.0, right: 13.0 };
const PAD_SMALL: Padding = Padding { top: 5.0, bottom: 5.0, left: 10.0, right: 10.0 };

fn face<'a, M: 'a>(glyph: Option<char>, words: impl text::IntoFragment<'a>) -> Row<'a, M> {
    let mut r = Row::new().spacing(7).align_y(Alignment::Center);
    if let Some(g) = glyph {
        r = r.push(icon(g, 15.0));
    }
    r.push(text(words).size(BODY).font(MEDIUM))
}

pub fn primary<'a, M: Clone + 'a>(words: impl text::IntoFragment<'a>) -> button::Button<'a, M> {
    button(face(None, words)).padding(PAD).style(primary_style)
}

pub fn secondary<'a, M: Clone + 'a>(words: impl text::IntoFragment<'a>) -> button::Button<'a, M> {
    button(face(None, words)).padding(PAD).style(secondary_style)
}

pub fn danger<'a, M: Clone + 'a>(words: impl text::IntoFragment<'a>) -> button::Button<'a, M> {
    button(face(None, words)).padding(PAD).style(danger_style)
}

pub fn ghost<'a, M: Clone + 'a>(words: impl text::IntoFragment<'a>) -> button::Button<'a, M> {
    button(face(None, words)).padding(PAD_SMALL).style(ghost_style)
}

pub fn with_icon<'a, M: Clone + 'a>(glyph: char, words: impl text::IntoFragment<'a>) -> button::Button<'a, M> {
    button(face(Some(glyph), words)).padding(PAD).style(secondary_style)
}

/// One value of several.
pub fn choice<'a, M: Clone + 'a>(words: impl text::IntoFragment<'a>, selected: bool) -> button::Button<'a, M> {
    button(face(None, words)).padding(PAD_SMALL).style(move |t, s| choice_style(t, s, selected))
}

/// A picture alone is a riddle, so it always comes with its name.
pub fn icon_button<'a, M: Clone + 'a>(glyph: char, name: &'a str, on_press: Option<M>) -> Element<'a, M> {
    named(button(icon_face(glyph)).padding(0).style(ghost_style).on_press_maybe(on_press), name)
}

pub fn icon_danger<'a, M: Clone + 'a>(glyph: char, name: &'a str, on_press: Option<M>) -> Element<'a, M> {
    named(button(icon_face(glyph)).padding(0).style(danger_ghost_style).on_press_maybe(on_press), name)
}

pub fn icon_face<'a, M: 'a>(glyph: char) -> Element<'a, M> {
    container(icon(glyph, 17.0)).center(32).into()
}

pub fn named<'a, M: 'a>(what: impl Into<Element<'a, M>>, name: &'a str) -> Element<'a, M> {
    tooltip(what, container(text(name).size(CAPTION)).padding([5, 9]).style(tooltip_style), tooltip::Position::Bottom)
        .gap(4)
        .into()
}

/// Two to five values of which one holds, side by side.
pub fn segmented<'a, M: Clone + 'a>(items: impl IntoIterator<Item = (&'a str, bool, M)>) -> Element<'a, M> {
    let mut r = Row::new().spacing(2);
    for (words, active, message) in items {
        r = r.push(
            button(container(text(words).size(BODY).font(MEDIUM)).center_x(Length::Fill))
                .width(Length::Fill)
                .padding([6, 10])
                .style(move |t, s| segmented_item_style(t, s, active))
                .on_press(message),
        );
    }
    container(r).padding(3).style(segmented_tray_style).into()
}

/// A page, place or step in the rail.
pub fn nav<'a, M: Clone + 'a>(glyph: char, words: impl text::IntoFragment<'a>, active: bool, message: M) -> Element<'a, M> {
    nav_with(glyph, words, active, None, message)
}

/// The same with something at its end: a count, or a dot for news.
pub fn nav_with<'a, M: Clone + 'a>(
    glyph: char,
    words: impl text::IntoFragment<'a>,
    active: bool,
    end: Option<Element<'a, M>>,
    message: M,
) -> Element<'a, M> {
    button(
        row![
            icon(glyph, 17.0).color(if active { ACCENT } else { TEXT_MUTED }),
            one_line(words).size(BODY).font(if active { MEDIUM } else { INTER }),
        ]
        .push_maybe(end)
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([7, 10])
    .style(move |t, s| sidebar_row_style(t, s, active))
    .on_press(message)
    .into()
}

// ─── Settings ───

pub fn switch<'a, M: Clone + 'a>(on: bool, message: M) -> Element<'a, M> {
    toggler(on).size(22).spacing(0).style(switch_style).on_toggle(move |_| message.clone()).into()
}

/// What it is and what it does on the left, the one control on the right.
pub fn setting<'a, M: 'a>(
    name: impl text::IntoFragment<'a>,
    about: impl text::IntoFragment<'a>,
    control: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let about = about.into_fragment();
    let mut words = column![label(name)].spacing(2);
    if !about.is_empty() {
        words = words.push(hint(about));
    }
    row![words.width(Length::Fill), control.into()].spacing(16).align_y(Alignment::Center).into()
}

/// One card with rows and a hairline between them.
pub fn group<'a, M: 'a>(rows: Vec<Element<'a, M>>) -> Element<'a, M> {
    let mut c = Column::new();
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            c = c.push(horizontal_rule(1).style(hairline_style));
        }
        c = c.push(container(r).padding([11, 14]).width(Length::Fill));
    }
    container(c).width(Length::Fill).style(card_style).into()
}

/// One value of a longer list, chosen in place.
pub fn options<'a, M: Clone + 'a>(items: impl IntoIterator<Item = (String, bool, M)>) -> Element<'a, M> {
    let mut c = Column::new().spacing(2);
    for (words, selected, message) in items {
        c = c.push(
            button(
                row![
                    one_line(words).size(BODY).font(if selected { MEDIUM } else { INTER }),
                ]
                .push_maybe(selected.then(|| icon(glyphs::CHECK, 16.0).color(ACCENT)))
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 10])
            .style(|t, s| list_row_style(t, s, false))
            .on_press(message),
        );
    }
    container(c).width(Length::Fill).padding(4).style(card_style).into()
}

/// What a drop-down shows for a value.
#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    pub id: String,
    pub name: String,
}

impl std::fmt::Display for Pick {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

/// One of many values in a drop-down list.
pub fn select<'a, M: Clone + 'a>(
    values: Vec<Pick>,
    chosen: &str,
    none: &str,
    on_pick: impl Fn(Pick) -> M + 'a,
) -> Element<'a, M> {
    let now = values.iter().find(|v| v.id == chosen).cloned();
    pick_list(values, now, on_pick)
        .placeholder(none)
        .text_size(BODY)
        .padding([7, 11])
        .handle(pick_list::Handle::Static(pick_list::Icon {
            font: ICONS,
            code_point: glyphs::CHEVRON_DOWN,
            size: Some(14.0.into()),
            line_height: text::LineHeight::Relative(1.0),
            shaping: text::Shaping::Basic,
        }))
        .style(select_style)
        .menu_style(select_menu_style)
        .into()
}

/// A named group.
pub fn titled<'a, M: 'a>(name: impl text::IntoFragment<'a>, rows: Vec<Element<'a, M>>) -> Element<'a, M> {
    column![section(name), group(rows)].spacing(8).into()
}

pub fn card<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> container::Container<'a, M> {
    container(content).width(Length::Fill).padding(14).style(card_style)
}

// ─── State ───

/// A dot with its word: colour is never the only sign.
pub fn status<'a, M: 'a>(color: Color, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
    row![dot(color), text(words).size(CAPTION).color(TEXT_SECONDARY)].spacing(7).align_y(Alignment::Center).into()
}

pub fn dot<'a, M: 'a>(color: Color) -> Element<'a, M> {
    container(Space::new(7, 7))
        .style(move |_| container::Style {
            background: Some(color.into()),
            border: iced::Border { radius: 4.0.into(), ..Default::default() },
            ..Default::default()
        })
        .into()
}

pub fn badge<'a, M: 'a>(words: impl text::IntoFragment<'a>) -> Element<'a, M> {
    container(text(words).size(CAPTION).color(TEXT_SECONDARY)).padding([2, 7]).style(badge_chip_style).into()
}

pub fn badge_in<'a, M: 'a>(color: Color, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
    container(text(words).size(CAPTION).color(color)).padding([2, 7]).style(tinted_chip_style(color)).into()
}

/// Something to know before going on.
pub fn notice<'a, M: 'a>(glyph: char, color: Color, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
    container(
        row![icon(glyph, 17.0).color(color), text(words).size(BODY).color(TEXT_PRIMARY).width(Length::Fill)]
            .spacing(10)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([10, 14])
    .style(tinted_card_style(color))
    .into()
}

/// What belongs here, and how to get it here.
pub fn empty<'a, M: 'a>(glyph: char, name: impl text::IntoFragment<'a>, how: impl text::IntoFragment<'a>) -> Element<'a, M> {
    container(
        column![
            icon(glyph, 30.0).color(TEXT_MUTED),
            Space::with_height(2),
            label(name),
            hint(how).align_x(Alignment::Center),
        ]
        .spacing(5)
        .max_width(340)
        .align_x(Alignment::Center),
    )
    .center_x(Length::Fill)
    .padding([28, 16])
    .into()
}

pub fn meter<'a, M: 'a>(share: f32, color: Color) -> Element<'a, M> {
    // The renderer cannot draw a bar without any width
    progress_bar(0.0..=1.0, share.clamp(0.02, 1.0)).height(6).style(progress_style(color)).into()
}

/// "Win + Shift + S" as three keys.
pub fn keys<'a, M: 'a>(combination: &str) -> Element<'a, M> {
    let mut r = Row::new().spacing(4);
    for key in combination.split('+').map(str::trim) {
        r = r.push(
            container(text(key.to_string()).size(CAPTION).font(MEDIUM).color(TEXT_SECONDARY))
                .padding([2, 7])
                .style(keycap_style),
        );
    }
    r.into()
}

// ─── Frames ───

/// A field in a frame that cuts off what is too long. The software renderer, as in a virtual
/// machine, otherwise draws a long value over what stands next to it.
pub fn framed<'a, M: 'a>(field: impl Into<Element<'a, M>>) -> Element<'a, M> {
    stack![Space::new(Length::Fill, 34), field.into()].into()
}

pub fn field<'a, M: Clone + 'a>(placeholder: &str, value: &str) -> text_input::TextInput<'a, M> {
    text_input(placeholder, value).padding([8, 11]).size(BODY).style(input_style)
}

/// The top of a panel: its name, what it says at the moment, and the way out.
pub fn panel_header<'a, M: Clone + 'a>(name: &'a str, state: impl text::IntoFragment<'a>, close: M) -> Element<'a, M> {
    let state = state.into_fragment();
    let mut words = column![title(name)].spacing(2);
    let align = if state.is_empty() { Alignment::Center } else { Alignment::Start };
    if !state.is_empty() {
        words = words.push(hint(state));
    }
    gutter(row![words.width(Length::Fill), icon_button(glyphs::CLOSE, "Close (Esc)", Some(close))].spacing(8).align_y(align))
}

pub fn scroll<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> scrollable::Scrollable<'a, M> {
    // Room on the right, so that the bar never lies on the content
    scrollable(gutter(content))
        .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(6).scroller_width(6)))
        .style(slim_scroll_style)
        .height(Length::Fill)
}

/// The strip on the right that a scrollbar needs. What stands above or below a scrolled list
/// gets the same strip, so that their edges are in line.
pub const GUTTER: f32 = 10.0;

pub fn gutter<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(content).padding(Padding { right: GUTTER, ..Padding::ZERO }).into()
}

pub fn spread<'a, M: 'a>(left: impl Into<Element<'a, M>>, right: impl Into<Element<'a, M>>) -> Element<'a, M> {
    row![left.into(), horizontal_space(), right.into()].spacing(8).align_y(Alignment::Center).into()
}

#[cfg(test)]
mod tests {
    use super::shortened;

    #[test]
    fn a_long_name_ends_in_dots_and_fits() {
        let fits = |n: usize| move |s: &str| s.chars().count() <= n;
        assert_eq!(shortened("Invoice December.pdf", fits(9)), "Invoice…");
        assert_eq!(shortened("éééééé", fits(4)), "ééé…");
        assert_eq!(shortened("abc", fits(0)), "…");
        assert_eq!(shortened("", fits(5)), "");
    }
}
