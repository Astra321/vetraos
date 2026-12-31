//! What the Jarvis window shows. Listening, answering and speaking are in jarvis_hud.rs.

use super::*;
use iced::widget::{button, column, container, horizontal_space, row, stack, text, vertical_space};
use jarvis_orb::AMBER;
use ui::glyphs as g;

impl JarvisHud {
    pub fn view(&self) -> Element<'_, Message> {
        let top = row![
            column![ui::title("Jarvis"), ui::status(AMBER, self.orb_mode.label())].spacing(3).width(Length::Fill),
            ui::icon_button(g::DATABASE, "Open what Jarvis remembers", Some(Message::OpenObsidianVault)),
            ui::icon_button(g::SPARKLES, "Open AI Studio", Some(Message::OpenAiStudio)),
        ]
        .align_y(Alignment::Center);

        let stage = column![
            self.hologram(),
            text(&self.status_line).size(BODY).color(TEXT_SECONDARY).align_x(Alignment::Center),
        ]
        .spacing(8)
        .width(Length::Fill)
        .align_x(Alignment::Center);

        // Switching off is never done by voice alone: someone else, or a film, could say it
        let power = self.power.map(|(action, _)| {
            ui::card(
                row![
                    text(action.question()).size(BODY).font(MEDIUM).color(TEXT_PRIMARY).width(Length::Fill),
                    ui::secondary("Keep it on").on_press(Message::KeepOn),
                    ui::danger(action.label()).on_press(Message::ConfirmPower),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
        });

        let listening = self.orb_mode == OrbMode::Listening;
        let (glyph, words, act) = if self.answering {
            (g::STOP, "Stop", Message::StopTurn)
        } else if listening {
            (g::MIC, "Listening...", Message::StartListen)
        } else {
            (g::MIC, "Speak", Message::StartListen)
        };
        let speak = button(
            container(row![ui::icon(glyph, 17.0), text(words).size(BODY).font(MEDIUM)].spacing(8).align_y(Alignment::Center))
                .center_x(Length::Fill),
        )
        .width(Length::Fill)
        .padding([9, 12])
        .style(primary_style)
        .on_press(act);
        let controls = row![
            speak,
            ui::named(
                ui::choice("Keep listening", self.hands_free).on_press(Message::ToggleHandsFree),
                "Answers whenever you say its name"
            ),
            ui::named(ui::choice("Team", self.swarm_mode).on_press(Message::ToggleSwarm), "One plans, one builds, one checks. Slower."),
            ui::icon_button(g::VOLUME_OFF, "Be quiet and stop listening", Some(Message::StopSpeech)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let mic = (!self.mic.ready).then(|| {
            // Repairing turns the sound up. It cannot install what is missing.
            if self.mic.detail.contains("not set up") {
                return ui::notice(g::WARNING, WARNING, self.mic.detail.as_str());
            }
            ui::card(ui::setting(
                "The microphone is not ready",
                self.mic.detail.as_str(),
                ui::secondary(if self.mic_fixing { "Repairing..." } else { "Repair" })
                    .on_press_maybe((!self.mic_fixing && !listening).then_some(Message::FixMic)),
            ))
            .into()
        });

        let mut talk = column![].spacing(10);
        if !self.last_heard.is_empty() {
            talk = talk.push(column![ui::section("You"), text(&self.last_heard).size(BODY).color(TEXT_SECONDARY)].spacing(3));
            talk = talk.push(ui::section("Jarvis"));
        }
        talk = talk.push(text(&self.last_reply).size(14).line_height(1.45).color(TEXT_PRIMARY));
        if !self.recalled_memories.is_empty() {
            let names = self.recalled_memories.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
            talk = talk.push(ui::hint(format!("From memory: {names}")));
        }

        let words = !self.input.trim().is_empty();
        let write = row![
            ui::field("Or write to Jarvis", &self.input).on_input(Message::InputChanged).on_submit(Message::SubmitPrompt),
            ui::icon_button(g::PIN, "Remember this sentence", words.then_some(Message::Remember)),
            ui::icon_button(g::SEND, "Send", (words && !self.busy).then_some(Message::SubmitPrompt)),
        ]
        .spacing(4)
        .align_y(Alignment::Center);

        // In a wide window the sphere grows, the words stay easy to read
        let talk_side = container(
            column![controls]
                .push_maybe(power)
                .push_maybe(mic)
                .push(
                    container(ui::scroll(talk))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .padding(Padding { right: 4.0, ..Padding::new(13.0) })
                        .style(card_style),
                )
                .push(write)
                .spacing(12),
        )
        .max_width(680)
        .height(Length::Fill);

        container(column![top, stage, talk_side].spacing(12).align_x(Alignment::Center))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(16)
            .style(canvas_style)
            .into()
    }
    /// The sphere, as large as the window allows, with the numbers of the computer around it
    fn hologram(&self) -> Element<'_, Message> {
        // Two thirds of what the buttons and the field leave free; the rest is for the words
        let free = self.window.height - 234.0;
        // A card with a question or a warning comes first: the sphere makes room for it, for a line of words and for the field
        let cards = (usize::from(self.power.is_some()) + usize::from(!self.mic.ready)) as f32 * 74.0;
        let height = (free * 0.66).min(free - cards - 60.0).clamp(100.0, 760.0);
        let size = height.min((self.window.width - 32.0) * 0.72);
        let v = &self.vitals;
        let reading = |name: &'static str, value: String, right: bool| {
            let side = if right { Alignment::End } else { Alignment::Start };
            column![ui::hint(name), text(value).size(TITLE).font(MEDIUM).color(AMBER)].spacing(1).align_x(side)
        };
        let known = v.memory > 0.0;
        let percent = |n: f32| if known { format!("{n:.0} %") } else { "–".into() };
        let last = match (v.battery, v.free_gb) {
            (Some((p, charging)), _) => reading(if charging { "Charging" } else { "Battery" }, format!("{p} %"), true),
            (None, Some((free, _))) => reading("Free space", format!("{free} GB"), true),
            (None, None) => reading("Free space", "–".into(), true),
        };
        let numbers = column![
            row![reading("Time", chrono::Local::now().format("%H:%M").to_string(), false), horizontal_space(), reading("Processor", percent(v.processor), true)],
            vertical_space(),
            row![reading("Memory", percent(v.memory), false), horizontal_space(), last],
        ];
        stack![
            container(JarvisOrb::view(self.phase, self.audio_level, self.orb_mode, size)).center(Length::Fill),
            container(numbers.width(Length::Fixed((size + 340.0).min(self.window.width - 32.0))).height(Length::Fill)).center_x(Length::Fill),
        ]
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .into()
    }
}
