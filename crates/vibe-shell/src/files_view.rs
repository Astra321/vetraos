//! What the file manager shows: places, folder, preview. The state and the work are in files.rs.

use super::*;
use iced::widget::{button, column, container, horizontal_rule, horizontal_space, image, row, scrollable, text, text_input, Row, Space};
use ui::glyphs as g;

pub const ROW: f32 = 36.0;
pub const TILE: f32 = 116.0;
const TILE_WIDTH: f32 = 118.0;
const PLACES: f32 = 208.0;
const PREVIEW: f32 = 292.0;
/// Below this width the preview makes room for the files
const WIDE: f32 = 980.0;

/// Picture, name and colour of a kind of file.
pub fn kind_of(row: &FileRow) -> (char, &'static str, Color) {
    if row.is_dir {
        return (g::FOLDER, "Folder", ACCENT);
    }
    let (glyph, name) = match row.ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg" | "avif" | "heic" => (g::IMAGE, "Picture"),
        "mp4" | "mkv" | "webm" | "mov" | "avi" => (g::VIDEO, "Video"),
        "mp3" | "flac" | "ogg" | "wav" | "m4a" | "opus" => (g::MUSIC, "Music"),
        "zip" | "tar" | "gz" | "xz" | "zst" | "7z" | "rar" => (g::ARCHIVE, "Archive"),
        "iso" | "img" => (g::DRIVE, "Disk image"),
        "exe" | "msi" => (g::WINDOWS, "Windows program"),
        "pdf" => (g::FILE_TEXT, "PDF"),
        "md" | "txt" | "log" | "doc" | "docx" | "odt" | "rtf" => (g::FILE_TEXT, "Text"),
        "csv" | "xls" | "xlsx" | "ods" => (g::FILE_TEXT, "Table"),
        "deb" | "flatpakref" | "appimage" => (g::PACKAGE, "Program"),
        "sh" | "bash" => (g::TERMINAL, "Script"),
        "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "java" | "go" | "c" | "cpp" | "h" | "css" | "html" | "php" | "json"
        | "toml" | "yaml" | "yml" | "xml" | "sql" => (g::FILE_CODE, "Code"),
        _ => (g::FILE, "File"),
    };
    (glyph, name, TEXT_SECONDARY)
}

/// Today only the time matters, this year only the day.
pub fn short_date(at: SystemTime, now: chrono::DateTime<chrono::Local>) -> String {
    use chrono::Datelike;
    let t = chrono::DateTime::<chrono::Local>::from(at);
    if t.date_naive() == now.date_naive() {
        t.format("Today, %H:%M").to_string()
    } else if t.year() == now.year() {
        t.format("%e %b, %H:%M").to_string().trim().to_string()
    } else {
        t.format("%e %b %Y").to_string().trim().to_string()
    }
}

fn question<'a>(color: Color, title: String, about: String, answers: Row<'a, Message>) -> Element<'a, Message> {
    container(
        column![
            ui::label(title),
            ui::hint(about).color(TEXT_SECONDARY),
            row![horizontal_space(), Element::from(answers.spacing(8))],
        ]
        .spacing(5),
    )
    .padding(14)
    .style(tinted_card_style(color))
    .into()
}

fn count(n: usize, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

impl VetraFiles {
    fn preview_shown(&self) -> bool {
        self.width >= WIDE && self.trash.is_none()
    }

    /// How many pictures fit side by side.
    pub fn grid_columns(&self) -> usize {
        let used = PLACES + 12.0 * 3.0 + ui::GUTTER + if self.preview_shown() { PREVIEW + 12.0 } else { 0.0 };
        (((self.width - used) / TILE_WIDTH) as usize).max(2)
    }

    pub fn view(&self) -> Element<'_, Message> {
        let main: Element<'_, Message> = if let Some(items) = &self.trash {
            column![self.trash_bar(items), container(view_trash(items)).height(Length::Fill), self.status_line()].spacing(10).into()
        } else {
            column![self.toolbar()]
                .push_maybe(self.question())
                .push_maybe(self.creating_folder.then(|| self.new_folder()))
                .push(if self.grid { self.view_grid() } else { self.view_list() })
                .push(self.status_line())
                .spacing(10)
                .into()
        };
        container(
            row![self.view_places(), container(main).width(Length::Fill)]
                .push_maybe(self.preview_shown().then(|| self.view_preview()))
                .spacing(12),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(12)
        .style(canvas_style)
        .into()
    }

    fn view_places(&self) -> Element<'_, Message> {
        let home = home_folder();
        let mut places = vec![
            (g::HOME, "Home", home.clone()),
            (g::DISPLAY, "Desktop", home.join("Desktop")),
            (g::DOWNLOAD, "Downloads", home.join("Downloads")),
            (g::CODE, "Projects", home.join("Projects")),
            (g::SPARKLES, "Jarvis memory", home.join("VetraMemory")),
        ];
        if self.has_windows_c {
            places.push((g::WINDOWS, "Windows drive", home.join("Windows-C")));
        }
        places.push((g::DRIVE, "This computer", PathBuf::from("/")));

        let in_trash = self.trash.is_some();
        let head = |name| container(ui::section(name)).padding(Padding { top: 6.0, bottom: 4.0, left: 10.0, right: 0.0 });
        let mut rail = column![head("Places")].spacing(1);
        for (glyph, name, path) in places {
            rail = rail.push(ui::nav(glyph, name, !in_trash && self.cwd == path, Message::Navigate(path)));
        }
        rail = rail.push(ui::nav(g::TRASH, "Trash", in_trash, Message::ShowTrash));
        if !self.drives.is_empty() {
            rail = rail.push(Space::with_height(8)).push(head("Drives"));
        }
        for d in &self.drives {
            let here = !in_trash && d.mountpoint.as_ref().is_some_and(|m| self.cwd.starts_with(m));
            let eject = d
                .mountpoint
                .is_some()
                .then(|| ui::icon_button(g::EJECT, "Eject, then pull it out", Some(Message::EjectDrive(d.clone()))));
            rail = rail.push(
                row![container(ui::nav_with(
                    g::DRIVE,
                    d.name.as_str(),
                    here,
                    Some(ui::hint(format_bytes(d.size)).into()),
                    Message::OpenDrive(d.clone())
                ))
                .width(Length::Fill)]
                .push_maybe(eject)
                .align_y(Alignment::Center),
            );
        }
        let terminal = (!in_trash).then(|| ui::nav(g::TERMINAL, "Terminal here", false, Message::OpenTerminalHere));
        let yazi = (!in_trash && self.has_yazi).then(|| ui::nav(g::LIST, "Yazi here", false, Message::OpenYaziHere));
        container(column![ui::scroll(rail)].push_maybe(terminal).push_maybe(yazi).spacing(1))
            .width(Length::Fixed(PLACES))
            .height(Length::Fill)
            .padding(Padding { right: 0.0, ..Padding::new(8.0) })
            .style(rail_style)
            .into()
    }

    /// The way from the home folder, or from the top, to the open folder.
    fn view_path(&self) -> Element<'_, Message> {
        let home = home_folder();
        let (first, start) = if self.cwd.starts_with(&home) { ("Home", home) } else { ("This computer", PathBuf::from("/")) };
        let mut steps = vec![(first.to_string(), start.clone())];
        let mut at = start.clone();
        for part in self.cwd.strip_prefix(&start).unwrap_or(Path::new("")).components() {
            at.push(part);
            steps.push((part.as_os_str().to_string_lossy().to_string(), at.clone()));
        }
        // A deep folder shows its first and last steps only
        let last = steps.len() - 1;
        let mut path = row![].align_y(Alignment::Center);
        for (i, (name, target)) in steps.into_iter().enumerate() {
            let skipped = last > 3 && i > 0 && i < last - 1;
            if skipped && i > 1 {
                continue;
            }
            if i > 0 {
                path = path.push(ui::icon(g::CHEVRON_RIGHT, 13.0).color(TEXT_MUTED));
            }
            let words = if skipped { "…".to_string() } else { name };
            path = path.push(
                button(
                    text(words)
                        .size(BODY)
                        .font(if i == last { SEMIBOLD } else { INTER })
                        .color(if i == last { TEXT_PRIMARY } else { TEXT_SECONDARY }),
                )
                .padding([5, 7])
                .style(ghost_style)
                .on_press(Message::Navigate(target)),
            );
        }
        container(path).width(Length::Fill).clip(true).into()
    }

    fn toolbar(&self) -> Element<'_, Message> {
        let up = self.cwd.parent().is_some().then_some(Message::GoUp);
        let top = row![
            ui::icon_button(g::ARROW_LEFT, "Back", (!self.history.is_empty()).then_some(Message::GoBack)),
            ui::icon_button(g::ARROW_UP, "Folder above (Backspace)", up),
            self.view_path(),
            ui::field("Search this folder", &self.search)
                .on_input(Message::SearchChanged)
                .on_submit(Message::KeyPressed(Key::Named(Named::Enter), Modifiers::default()))
                .width(Length::Fixed(200.0)),
            ui::icon_button(
                if self.grid { g::LIST } else { g::GRID },
                if self.grid { "Show as a list" } else { "Show as pictures" },
                Some(Message::ToggleGrid)
            ),
            ui::icon_button(
                if self.show_hidden { g::EYE } else { g::EYE_OFF },
                if self.show_hidden { "Hide hidden files" } else { "Show hidden files" },
                Some(Message::ToggleHidden)
            ),
            ui::icon_button(g::REFRESH, "Read again (F5)", Some(Message::Refresh)),
        ]
        .spacing(4)
        .align_y(Alignment::Center);

        let some = !self.selected.is_empty();
        let single = self.single();
        let act = |glyph, name, message: Message, on: bool| ui::icon_button(glyph, name, on.then_some(message));
        let path = single.map(|s| s.path.clone()).unwrap_or_default();
        let actions = row![
            ui::with_icon(g::FOLDER_PLUS, "New folder").on_press(Message::ToggleNewFolder),
            Space::with_width(4),
            act(g::CUT, "Cut (Ctrl+X)", Message::PutOnClipboard(true), some),
            act(g::COPY, "Copy (Ctrl+C)", Message::PutOnClipboard(false), some),
            act(g::CLIPBOARD, "Paste (Ctrl+V)", Message::Paste, self.job.is_none()),
            act(g::PENCIL, "Rename (F2)", Message::StartRename, single.is_some()),
            act(g::LINK, "Copy the path", Message::CopyPath(path), single.is_some()),
            ui::icon_danger(g::TRASH, "Move to the Trash (Delete)", some.then_some(Message::RequestDelete)),
            horizontal_space(),
            ui::hint(self.selection_words()),
        ]
        .spacing(2)
        .align_y(Alignment::Center);
        column![top, actions].spacing(8).into()
    }

    fn selection_words(&self) -> String {
        match self.selected.len() {
            0 => String::new(),
            n => {
                let bytes: u64 =
                    self.entries.iter().filter(|e| self.selected.contains(&e.path)).map(|e| e.size_bytes).sum();
                if bytes > 0 { format!("{n} selected, {}", format_bytes(bytes)) } else { format!("{n} selected") }
            }
        }
    }

    /// Something that has to be answered before the files change.
    fn question(&self) -> Option<Element<'_, Message>> {
        if let Some((_, _, dest, taken)) = &self.pending_paste {
            let mut names = taken.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
            if taken.len() > 3 {
                names.push_str(&format!(" and {} more", taken.len() - 3));
            }
            let folder = dest.file_name().map_or("this folder".into(), |n| n.to_string_lossy().to_string());
            let q = question(
                WARNING,
                format!("Already in {folder}: {names}"),
                "Replace deletes the files that are there now.".into(),
                row![
                    ui::secondary("Cancel").on_press(Message::CancelPaste),
                    ui::secondary("Skip these").on_press(Message::ResolvePaste(Conflict::Skip)),
                    ui::danger("Replace").on_press(Message::ResolvePaste(Conflict::Replace)),
                    ui::primary("Keep both").on_press(Message::ResolvePaste(Conflict::KeepBoth)),
                ],
            );
            return Some(q);
        }
        if let Some(paths) = &self.confirm_permanent {
            let q = question(
                DANGER,
                format!("Delete {} for good?", count(paths.len(), "item")),
                "The Trash could not take them. This cannot be undone.".into(),
                row![
                    ui::secondary("Keep").on_press(Message::CancelDelete),
                    ui::danger("Delete for good").on_press(Message::ConfirmPermanentDelete),
                ],
            );
            return Some(q);
        }
        let paths = self.confirm_delete.as_ref()?;
        let name = match paths.as_slice() {
            [one] => one.file_name().map_or("this".into(), |n| n.to_string_lossy().to_string()),
            many => count(many.len(), "item"),
        };
        let q = question(
            DANGER,
            format!("Move {name} to the Trash?"),
            "You can bring it back from there. Pressing Delete again also moves it.".into(),
            row![
                ui::secondary("Cancel").on_press(Message::CancelDelete),
                ui::danger("Move to the Trash").on_press(Message::ConfirmDelete),
            ],
        );
        Some(q)
    }

    fn new_folder(&self) -> Element<'_, Message> {
        let ready = !self.new_folder_name.trim().is_empty();
        row![
            ui::field("Name of the new folder", &self.new_folder_name)
                .id("new-folder")
                .on_input(Message::NewFolderNameChanged)
                .on_submit(Message::CreateNewFolder),
            ui::secondary("Cancel").on_press(Message::ToggleNewFolder),
            ui::primary("Create").on_press_maybe(ready.then_some(Message::CreateNewFolder)),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    }

    fn rename_field<'a>(&self, name: &str) -> Element<'a, Message> {
        row![
            text_input("New name", name)
                .id("rename")
                .on_input(Message::RenameChanged)
                .on_submit(Message::CommitRename)
                .style(input_style)
                .padding([6, 10])
                .size(BODY),
            ui::icon_button(g::CHECK, "Rename", Some(Message::CommitRename)),
            ui::icon_button(g::CLOSE, "Cancel (Esc)", Some(Message::CancelRename)),
        ]
        .spacing(4)
        .height(Length::Fixed(ROW))
        .align_y(Alignment::Center)
        .into()
    }

    /// The first and last line in sight: only these are drawn, so that a folder with
    /// thousands of files stays quick.
    fn in_sight(&self, line: f32, lines: usize) -> (usize, usize) {
        let from = ((self.scroll_y / line) as usize).saturating_sub(4).min(lines);
        let to = (((self.scroll_y + self.scroll_height) / line) as usize + 5).min(lines);
        (from, to.max(from))
    }

    fn empty_folder<'a>(&self) -> Element<'a, Message> {
        let what = if self.search.trim().is_empty() {
            ui::empty(g::FOLDER, "This folder is empty", "Paste files here with Ctrl+V, or create a folder.")
        } else {
            ui::empty(g::SEARCH, "Nothing found", "Only the names in this folder are searched.")
        };
        container(what).height(Length::Fill).into()
    }

    fn files_scroll<'a>(&self, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        ui::scroll(content).id(scrollable::Id::new(LIST_ID)).on_scroll(Message::Scrolled).into()
    }

    fn view_list(&self) -> Element<'_, Message> {
        let head = |name: &'static str, by: Sort| {
            let on = self.sort == by;
            let arrow = on.then(|| ui::icon(if self.descending { g::CHEVRON_DOWN } else { g::CHEVRON_UP }, 12.0).color(ACCENT));
            button(
                row![text(name).size(CAPTION).font(MEDIUM).color(if on { TEXT_PRIMARY } else { TEXT_MUTED })]
                    .push_maybe(arrow)
                    .spacing(5)
                    .align_y(Alignment::Center),
            )
            .padding([4, 10])
            .style(ghost_style)
            .on_press(Message::SortBy(by))
        };
        let heads = ui::gutter(
            row![
                container(head("Name", Sort::Name)).width(Length::Fill),
                container(head("Changed", Sort::Changed)).width(Length::Fixed(139.0)),
                container(head("Size", Sort::Size)).width(Length::Fixed(84.0)).align_x(Alignment::End),
            ]
            .align_y(Alignment::Center),
        );
        let rows: Vec<&FileRow> = self.visible().collect();
        if rows.is_empty() {
            return self.empty_folder();
        }
        let (from, to) = self.in_sight(ROW, rows.len());
        let now = chrono::Local::now();
        let mut list = column![Space::with_height(from as f32 * ROW)];
        for item in &rows[from..to] {
            if let Some((_, name)) = self.renaming.as_ref().filter(|(p, _)| *p == item.path) {
                list = list.push(self.rename_field(name));
                continue;
            }
            let selected = self.selected.contains(&item.path);
            let (glyph, _, color) = kind_of(item);
            list = list.push(
                button(
                    row![
                        ui::icon(glyph, 18.0).color(color),
                        ui::one_line(&item.name).size(BODY).color(TEXT_PRIMARY),
                        ui::hint(item.modified.map(|m| short_date(m, now)).unwrap_or_default()).width(Length::Fixed(118.0)),
                        ui::hint(if item.is_dir { String::new() } else { format_bytes(item.size_bytes) })
                            .width(Length::Fixed(74.0))
                            .align_x(Alignment::End),
                    ]
                    .spacing(11)
                    .height(Length::Fill)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .height(Length::Fixed(ROW))
                .padding([0, 10])
                .style(move |t, s| list_row_style(t, s, selected))
                .on_press(Message::SelectEntry(item.path.clone())),
            );
        }
        list = list.push(Space::with_height((rows.len() - to) as f32 * ROW));
        column![heads, horizontal_rule(1).style(hairline_style), self.files_scroll(list)].spacing(4).height(Length::Fill).into()
    }

    fn view_grid(&self) -> Element<'_, Message> {
        let rows: Vec<&FileRow> = self.visible().collect();
        if rows.is_empty() {
            return self.empty_folder();
        }
        let columns = self.grid_columns();
        let lines = rows.len().div_ceil(columns);
        let (from, to) = self.in_sight(TILE, lines);
        let renaming = self.renaming.as_ref().map(|(_, name)| self.rename_field(name));
        let mut grid = column![Space::with_height(from as f32 * TILE)];
        for line in rows.chunks(columns).skip(from).take(to - from) {
            let mut r = row![].height(Length::Fixed(TILE));
            for item in line {
                let selected = self.selected.contains(&item.path);
                let (glyph, _, color) = kind_of(item);
                let name = if item.name.chars().count() > 32 {
                    let short: String = item.name.chars().take(30).collect();
                    format!("{short}…")
                } else {
                    item.name.clone()
                };
                r = r.push(
                    button(
                        column![
                            ui::icon(glyph, 44.0).color(color),
                            container(
                                text(name)
                                    .size(CAPTION)
                                    .color(TEXT_PRIMARY)
                                    .align_x(Alignment::Center)
                                    .wrapping(text::Wrapping::WordOrGlyph)
                            )
                            .height(Length::Fixed(34.0))
                            .clip(true),
                        ]
                        .spacing(8)
                        .width(Length::Fill)
                        .align_x(Alignment::Center),
                    )
                    .width(Length::FillPortion(1))
                    .height(Length::Fixed(TILE - 4.0))
                    .padding(Padding { top: 12.0, bottom: 4.0, left: 6.0, right: 6.0 })
                    .style(move |t, s| list_row_style(t, s, selected))
                    .on_press(Message::SelectEntry(item.path.clone())),
                );
            }
            for _ in line.len()..columns {
                r = r.push(Space::with_width(Length::FillPortion(1)));
            }
            grid = grid.push(r);
        }
        grid = grid.push(Space::with_height((lines - to) as f32 * TILE));
        column![].push_maybe(renaming).push(self.files_scroll(grid)).spacing(6).height(Length::Fill).into()
    }

    fn status_line(&self) -> Element<'_, Message> {
        let stop = self.job.is_some().then(|| ui::danger("Stop").on_press(Message::CancelJob));
        row![ui::hint(self.status.as_str()).width(Length::Fill)].push_maybe(stop).align_y(Alignment::Center).into()
    }

    fn view_preview(&self) -> Element<'_, Message> {
        let body: Element<'_, Message> = if let Some(sel) = self.single() {
            let (glyph, kind, color) = kind_of(sel);
            let mut facts = vec![kind.to_string()];
            if !sel.is_dir {
                facts.push(format_bytes(sel.size_bytes));
            }
            let changed = sel.modified.map(|m| ui::hint(format!("Changed {}", short_date(m, chrono::Local::now()))));
            // The picture is read by the window itself, so it must not be a big one
            let shows = matches!(sel.ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp") && sel.size_bytes < 3_000_000;
            let content: Element<'_, Message> = if shows {
                container(image(&sel.path).content_fit(iced::ContentFit::Contain)).center(Length::Fill).into()
            } else {
                let words = text(&self.preview_text).size(CAPTION).color(TEXT_SECONDARY);
                ui::scroll(if self.preview_code { words.font(MONO) } else { words }).into()
            };
            let editors = row![
                ui::secondary("VS Code").on_press(Message::OpenInEditor("code", sel.path.clone())),
                ui::secondary("Antigravity").on_press(Message::OpenInEditor("antigravity-app", sel.path.clone())),
            ]
            .spacing(8);
            column![
                row![
                    container(ui::icon(glyph, 26.0).color(color)).center(48).style(badge_chip_style),
                    column![
                        text(&sel.name).size(BODY).font(SEMIBOLD).color(TEXT_PRIMARY).wrapping(text::Wrapping::WordOrGlyph),
                        ui::hint(facts.join(", ")),
                    ]
                    .push_maybe(changed)
                    .spacing(2),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
                button(container(text("Open").size(BODY).font(MEDIUM)).center_x(Length::Fill))
                    .width(Length::Fill)
                    .padding([8, 12])
                    .style(primary_style)
                    .on_press(Message::OpenPath(sel.path.clone())),
                editors,
                container(content)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding(if shows { 6 } else { 11 })
                    .style(card_style),
            ]
            .spacing(12)
            .into()
        } else if self.selected.len() > 1 {
            ui::empty(g::LAYERS, count(self.selected.len(), "item"), self.preview_text.as_str())
        } else {
            ui::empty(g::EYE, "Nothing selected", "Choose a file to look into it. Press it twice to open it.")
        };
        container(body).width(Length::Fixed(PREVIEW)).height(Length::Fill).padding(14).style(rail_style).into()
    }

    fn trash_bar(&self, items: &[TrashItem]) -> Element<'_, Message> {
        let n = items.len();
        let buttons = if n > 0 && self.confirm_empty {
            row![
                ui::secondary("Keep").on_press(Message::ShowTrash),
                ui::danger(format!("Delete {} for good", count(n, "item"))).on_press(Message::EmptyTrash),
            ]
        } else {
            row![].push_maybe((n > 0).then(|| ui::danger("Empty the Trash").on_press(Message::AskEmptyTrash)))
        };
        row![
            column![ui::title("Trash"), ui::hint("What you delete stays here until you empty it.")].spacing(2).width(Length::Fill),
            buttons.spacing(8),
        ]
        .align_y(Alignment::Center)
        .into()
    }
}

fn view_trash(items: &[TrashItem]) -> Element<'_, Message> {
    if items.is_empty() {
        return ui::empty(g::TRASH, "The Trash is empty", "Deleted files come here first.");
    }
    let rows = items
        .iter()
        .map(|item| {
            let from = item.original.parent().unwrap_or(Path::new("/")).display();
            ui::setting(
                item.name.as_str(),
                format!("From {from}, deleted {}", item.deleted.replace('T', " ")),
                ui::secondary("Put back").on_press(Message::RestoreItem(item.clone())),
            )
        })
        .collect();
    ui::scroll(ui::group(rows)).into()
}
