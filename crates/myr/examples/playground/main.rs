use myr::table::Direction as SortDirection;
mod editing;
use editing::{EditKind, EditSession};
mod command_line;
mod history_picker;
mod navigation;
mod routes;
use myr::interaction::{CommandMenu, FilterSession};
use routes::{DemoCatalog, DemoRoute};
mod scrolling;
mod sorting;
mod view;
use navigation::{Page, Screen};

use myr::{
    activation::DelayedActivation,
    commands::{Command as UiCommand, Commands},
    crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind},
    focus::{Context, Direction, Focus, Kind, Mode, PaneId, Target},
    help::Help,
    input::TextInput,
    input_area::{
        InputConfig, InputLine, InputPlacement, InputPresentation, InputRegions, InputScope,
        OverlayStyle,
    },
    keys::{
        Action, Binding, BindingGroup, CommandScope, Dispatch, Key, Keymap, KeymapOptions, Keys,
    },
    picker::{Item, Picker, fuzzy_matches},
    picker_view::{ChoiceListView, PickerView},
    ratatui::{
        Frame,
        layout::{Position, Rect},
        text::Line,
    },
    screen::{Router, ScreenCatalog},
    screen_navigation::{ScreenLink, ScreenNavigation},
    scroll::ScrollState,
    selection::{Motion, Rows},
    table::{Column, Sort, SortChoice, Table, sort_binding},
    terminal::{self, Application},
    theme::{Role, Theme},
};
use std::{
    io,
    process::{Command, ExitStatus},
    time::{Duration, Instant},
};

const TABLE: PaneId = PaneId("table");
const PREVIEW: PaneId = PaneId("preview");
const CHART: PaneId = PaneId("chart");
const DETAILS: PaneId = PaneId("details");
const RELATED: PaneId = PaneId("related");
const FLOATING_RECORD: PaneId = PaneId("floating-record");
const PROMPT: PaneId = PaneId("prompt");
const RESULTS: PaneId = PaneId("results");
const SORT_OPTIONS: PaneId = PaneId("sort-options");
const PICKER_PREVIEW: PaneId = PaneId("picker-preview");
const SAVE: PaneId = PaneId("save");
const NAME: PaneId = PaneId("name");
const PAGES: PaneId = PaneId("pages");
const EDITOR: PaneId = PaneId("editor");
const DESCRIPTION: PaneId = PaneId("description");
const RECORD_TYPE: PaneId = PaneId("record-type");
const RECORD_TYPES: [&str; 3] = ["Guide", "Notes", "Reference"];
const NOTICE: PaneId = PaneId("notice");
const HELP: PaneId = PaneId("help");
const HISTORY: PaneId = PaneId("history");
const DISCARD: PaneId = PaneId("discard");

const DEMO_PANES: myr::pane_hotkeys::PaneSet<3> = myr::pane_set![
    (TABLE, "Table", 'T'),
    (PREVIEW, "Text preview", 'w'),
    (CHART, "Bar chart"),
];
#[derive(Clone)]
struct Record {
    id: usize,
    name: String,
    kind: &'static str,
    pages: usize,
    description: String,
}
#[derive(Clone, Copy)]
enum Purpose {
    Find,
    Command,
}
enum Overlay {
    #[cfg(feature = "period-picker")]
    Period(Box<myr::period::PeriodPicker>),
    Record {
        id: usize,
        scroll: ScrollState,
    },
    Picker {
        picker: Box<Picker<usize>>,
        purpose: Purpose,
        table: Table<usize>,
        commands: Option<CommandMenu<DemoRoute>>,
        placement: InputPlacement,
        origin: PaneId,
        screen_commands: bool,
        preview_scroll: ScrollState,
        preview_for: Option<usize>,
    },
    Sort {
        picker: Box<Picker<usize>>,
        table: Table<usize>,
        choices: Vec<SortChoice>,
        origin: PaneId,
    },
    History {
        picker: Box<Picker<usize>>,
        table: Table<usize>,
        entries: Vec<myr::navigation::HistoryEntryId>,
    },
    Edit(Box<EditSession>),
    Help(Help),
    Notice {
        title: &'static str,
        message: String,
    },
    Discard,
}
struct FilterDraft {
    area: Rect,
    origin: PaneId,
    session: FilterSession<FilterPosition>,
}
enum FilterPosition {
    Rows(Rows<usize>),
    Scroll(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ExampleMode {
    Screen,
    Pane,
}
impl ExampleMode {
    fn title(self) -> &'static str {
        match self {
            Self::Screen => "Screen Mode",
            Self::Pane => "Pane Mode",
        }
    }
}
#[derive(Clone)]
struct ExampleState {
    records: Vec<Record>,
    rows: Rows<usize>,
    table: Table<usize>,
    query: String,
    sort: Sort,
    chart_totals: [u64; 3],
    page_height: usize,
    preview_scroll: ScrollState,
}
struct Playground {
    state: ExampleState,
    other_state: ExampleState,
    example: ExampleMode,
    screen_navigation: ScreenNavigation<DemoRoute>,
    filter: Option<FilterDraft>,
    router: Router<DemoRoute, Page>,
    input_config: InputConfig<ExampleMode>,
    input_regions: InputRegions,
    keymap: Keymap,
    keys: Keys,
    overlays: Vec<Overlay>,
    theme: Theme,
    quit: bool,
    #[cfg(feature = "period-picker")]
    period: myr::period::Range,
    hints_visible: bool,
    mouse: bool,
    row_activation: DelayedActivation<(PaneId, usize)>,
    pending_editor: Option<Command>,
}
impl Playground {
    fn new(count: usize, color: bool) -> Self {
        let names = [
            "Aster design notes",
            "Birch field guide",
            "Cedar patterns",
            "Delta sketches",
            "Elm reference",
            "Fern atlas",
            "Ginkgo journal",
            "Hazel studies",
            "Iris catalogue",
            "Juniper manual",
            "Kestrel handbook",
            "Linden drawings",
        ];
        let records = (0..count)
            .map(|id| Record {
                id,
                name: names.get(id).map_or_else(|| format!("Sample record {:05}", id + 1), |name| (*name).into()),
                kind: RECORD_TYPES[id % 3],
                pages: (id % 20 + 1) * 12,
                description: format!(
                    "Example row {}. This text preview follows the table cursor.\n\nTable: j/k scroll, Ctrl-d/u move half a page, gg/G jump to either end. Space marks rows; V selects a range.\n\nEnter demonstrates a detail screen with a text viewer and a single-selection list. h opens the parent screen; l opens the current item like Enter.\n\nThe bar chart uses the filtered rows and demonstrates focus without record actions.\n\ne opens a floating form; E opens the same form as a screen. x/X demonstrate the external editor.\n\nAll sample data is in memory.", id + 1
                ),
            })
            .collect::<Vec<_>>();
        let theme = Theme::new(color);
        let mut rows = Rows::new(records.iter().map(|r| r.id).collect()).unwrap();
        let table = Self::build_table(&records, &rows, theme);
        table.sort(&mut rows, None).unwrap();
        rows.move_cursor(Motion::First);
        let sort = table.default_sort().unwrap();
        let screen_navigation = ScreenNavigation::new(vec![
            ScreenLink {
                route: DemoRoute::Root(ExampleMode::Screen),
                title: "Screen Mode",
                hotkey: '1',
                action: Action::Custom("screen-mode"),
            },
            ScreenLink {
                route: DemoRoute::Root(ExampleMode::Pane),
                title: "Pane Mode",
                hotkey: '2',
                action: Action::Custom("pane-mode"),
            },
        ])
        .unwrap();
        let mut bindings = Keymap::standard();
        bindings.extend(screen_navigation.bindings());
        bindings.extend(DEMO_PANES.bindings());
        bindings.extend(myr::form::bindings(&[
            NAME,
            PAGES,
            DESCRIPTION,
            RECORD_TYPE,
            SAVE,
        ]));
        for (key, action, label) in [
            ('q', "quit", "Quit playground"),
            ('f', "find", "Find and mark records"),
        ] {
            let scope = if action == "quit" {
                CommandScope::Application
            } else {
                CommandScope::Pane
            };
            bindings.push(
                Binding::new(vec![Key::char(key)], Action::Custom(action), label)
                    .pane(TABLE)
                    .command_scope(scope),
            );
        }
        bindings.extend([sort_binding(TABLE), sort_binding(RELATED)]);
        for pane in [NAME, PAGES, DESCRIPTION, RECORD_TYPE, SAVE, EDITOR] {
            bindings.push(
                Binding::new(vec![Key::char('s')], Action::Custom("save"), "Save draft")
                    .pane(pane)
                    .command_scope(CommandScope::Pane),
            );
        }
        bindings.push(
            Binding::new(
                vec![Key::char('e')],
                Action::Custom("launch-editor"),
                "Open $EDITOR",
            )
            .pane(EDITOR)
            .command_scope(CommandScope::Pane),
        );
        for (key, action, label) in [
            ('j', Action::Down, "Next result"),
            ('k', Action::Up, "Previous result"),
        ] {
            bindings.push(
                Binding::new(vec![Key::ctrl(key)], action, label)
                    .pane(PROMPT)
                    .modes(&[Mode::Insert, Mode::Command]),
            );
        }
        for (key, action, name, label) in [
            ('j', Action::Down, "scrollDown", "Scroll down"),
            ('k', Action::Up, "scrollUp", "Scroll up"),
        ] {
            bindings.push(
                Binding::new(vec![Key::char(key)], action, label)
                    .kind(Kind::Preview)
                    .command(name)
                    .command_scope(CommandScope::Pane),
            );
        }
        for pane in [TABLE, PREVIEW, DETAILS, RELATED, FLOATING_RECORD] {
            for (key, action, label) in [
                ('e', "edit", "Form in floating pane"),
                ('E', "form-screen", "Form in screen pane"),
                ('x', "external-editor", "$EDITOR in floating pane"),
                ('X', "editor-screen", "$EDITOR in screen pane"),
            ] {
                if pane != FLOATING_RECORD || key.is_lowercase() {
                    bindings.push(
                        Binding::new(vec![Key::char(key)], Action::Custom(action), label)
                            .pane(pane)
                            .modes(&[Mode::Normal, Mode::Visual])
                            .command_scope(CommandScope::Pane),
                    );
                }
            }
        }

        for pane in [PREVIEW, DETAILS, RELATED] {
            bindings.push(
                Binding::new(
                    vec![Key::char('q')],
                    Action::Custom("quit"),
                    "Quit playground",
                )
                .pane(pane),
            );
        }
        for (key, action, label) in [
            (Key::code(KeyCode::Down), Action::Down, "Next result"),
            (Key::code(KeyCode::Up), Action::Up, "Previous result"),
        ] {
            bindings.push(
                Binding::new(vec![key], action, label)
                    .pane(PROMPT)
                    .modes(&[Mode::Command]),
            );
        }
        for binding in &mut bindings {
            if let Action::Custom(action) = binding.action {
                binding.command_name = Some(match action {
                    "form-screen" => "editScreen",
                    "external-editor" => "externalEditor",
                    "editor-screen" => "externalEditorScreen",
                    "launch-editor" => "openEditor",
                    "screen-mode" => "showScreenMode",
                    "pane-mode" => "showPaneMode",
                    _ => action,
                });
                binding.group = match action {
                    "quit" => BindingGroup::Application,
                    "find" => BindingGroup::Search,
                    "screen-mode" | "pane-mode" => BindingGroup::ScreenNavigation,
                    "edit" | "form-screen" | "external-editor" | "editor-screen" | "save"
                    | "launch-editor" => BindingGroup::Editing,
                    _ => BindingGroup::Other,
                };
            }
        }
        let keymap = Keymap::with_options(
            bindings,
            KeymapOptions {
                counted_motions: false,
            },
        )
        .unwrap();
        let state = ExampleState {
            records,
            rows,
            table,
            query: String::new(),
            sort,
            chart_totals: [0; 3],
            page_height: 10,
            preview_scroll: ScrollState::default(),
        };
        let router = Router::new(
            DemoRoute::Root(ExampleMode::Screen),
            &DemoCatalog {
                active: ExampleMode::Screen,
                records: &state.records,
                other_records: &state.records,
                theme,
            },
        )
        .unwrap()
        .protect_history_with(|page| matches!(&page.screen, Screen::Edit(edit) if edit.is_dirty()));
        Self {
            other_state: state.clone(),
            state,
            router,
            example: ExampleMode::Screen,
            screen_navigation,
            filter: None,
            input_config: InputConfig::new(
                InputPlacement::reserved(InputScope::Screen),
                [(ExampleMode::Pane, InputPlacement::bottom_border())],
            ),
            input_regions: InputRegions::new(
                InputPlacement::reserved(InputScope::Screen),
                Rect::default(),
            ),
            keymap,
            keys: Keys::default(),
            overlays: vec![],
            theme,
            quit: false,
            #[cfg(feature = "period-picker")]
            period: myr::period::Range::default(),
            hints_visible: false,
            mouse: true,
            row_activation: DelayedActivation::new(Duration::from_millis(200)),
            pending_editor: None,
        }
    }
    fn build_table(records: &[Record], visible: &Rows<usize>, theme: Theme) -> Table<usize> {
        let total: usize = visible.ids().iter().map(|id| records[*id].pages).sum();
        Table::new(
            vec![
                Column::text("Name", |r: &&Record| theme.line(&r.name, Role::Text))
                    .sort_by(|r| r.name.to_lowercase())
                    .default_sort(SortDirection::Ascending),
                Column::value("Type", |r: &&Record| theme.line(r.kind, Role::Muted))
                    .sort_by(|r| r.kind.to_lowercase())
                    .optional(),
                Column::value("Pages", |r: &&Record| {
                    theme.line(r.pages.to_string(), Role::Strong)
                })
                .sort_by(|r| r.pages),
            ],
            records.iter().map(|r| (r.id, r)).collect(),
            Some(vec![
                theme.line(format!("{} visible", visible.ids().len()), Role::Strong),
                Line::default(),
                theme.line(total.to_string(), Role::Accent),
            ]),
        )
        .unwrap()
    }

    fn rebuild(&mut self) {
        let ids: Vec<_> = self
            .state
            .records
            .iter()
            .filter(|r| fuzzy_matches(&self.state.query, &format!("{} {}", r.name, r.kind)))
            .map(|r| r.id)
            .collect();
        self.state.rows.set_visible(ids).unwrap();
        self.state.table = Self::build_table(&self.state.records, &self.state.rows, self.theme);
        self.state
            .table
            .sort(&mut self.state.rows, self.state.sort)
            .unwrap();
        self.state.chart_totals = ["Guide", "Notes", "Reference"].map(|kind| {
            self.state
                .rows
                .ids()
                .iter()
                .map(|id| &self.state.records[*id])
                .filter(|r| r.kind == kind)
                .map(|r| r.pages as u64)
                .sum()
        });
    }
    fn context(&self) -> Context {
        #[cfg(feature = "period-picker")]
        if let Some(Overlay::Period(picker)) = self.overlays.last() {
            return Context {
                pane: PaneId("period"),
                kind: Kind::Input,
                mode: picker.mode(),
            };
        }
        self.router.current().state.focus.context()
    }
    fn close(&mut self) {
        self.overlays.pop();
        self.router.current_mut().state.focus.pop();
        self.keys.reset();
        self.hints_visible = false;
    }
    fn open_picker(&mut self, purpose: Purpose) {
        let origin = self.context().pane;
        let primary_screen = self.overlays.is_empty()
            && matches!(self.router.current().state.screen, Screen::Examples);
        let placement = match purpose {
            Purpose::Find => InputPlacement {
                scope: InputScope::Screen,
                presentation: InputPresentation::Overlay(OverlayStyle::Floating),
            },
            Purpose::Command => self.input_config.placement_for_pane(&self.example, origin),
        };
        let screen_commands = primary_screen
            && placement.scope == InputScope::Screen
            && matches!(purpose, Purpose::Command);
        let (picker, table, commands) = if matches!(purpose, Purpose::Command) {
            let mut menu = CommandMenu::new(self.command_catalog(screen_commands, origin));
            let (picker, table) = menu.refresh(
                &TextInput::default(),
                &self.catalog(),
                self.router.current().route(),
                self.theme,
            );
            (picker, table, Some(menu))
        } else {
            let items = self
                .state
                .records
                .iter()
                .map(|r| Item::new(r.id, &r.name, &r.description))
                .collect();
            let picker = Picker::new(items).unwrap();
            let table = Table::new(
                vec![
                    Column::text("Result", |i: &&Item<usize>| {
                        self.theme.line(&i.label, Role::Text)
                    })
                    .unsortable(),
                ],
                picker.items().iter().map(|i| (i.id, i)).collect(),
                None,
            )
            .unwrap();
            (picker, table, None)
        };
        self.router
            .current_mut()
            .state
            .focus
            .push(
                vec![
                    Target::new(
                        RESULTS,
                        if !matches!(purpose, Purpose::Find) {
                            Kind::List
                        } else {
                            Kind::Rows
                        },
                    ),
                    Target::new(PICKER_PREVIEW, Kind::Preview),
                    Target::new(PROMPT, Kind::Input),
                ],
                PROMPT,
                if matches!(purpose, Purpose::Command) {
                    Mode::Command
                } else {
                    Mode::Insert
                },
            )
            .unwrap();
        self.overlays.push(Overlay::Picker {
            picker: Box::new(picker),
            purpose,
            table,
            commands,
            placement,
            origin,
            screen_commands,
            preview_scroll: ScrollState::default(),
            preview_for: None,
        });
        self.keys.reset();
    }
    fn command_catalog(&self, screen_commands: bool, origin: PaneId) -> Commands {
        let mut entries = if screen_commands {
            vec![
                UiCommand::new("sort", "Sort by column", Action::Sort),
                UiCommand::new(
                    "clearSelection",
                    "Clear record selection",
                    Action::Custom("clear-marks"),
                ),
                UiCommand::new("find", "Find and mark records", Action::Custom("find")),
                UiCommand::new("edit", "Form in floating pane", Action::Custom("edit")),
                UiCommand::new(
                    "editScreen",
                    "Form in screen pane",
                    Action::Custom("form-screen"),
                ),
                UiCommand::new(
                    "externalEditor",
                    "$EDITOR in floating pane",
                    Action::Custom("external-editor"),
                ),
                UiCommand::new(
                    "externalEditorScreen",
                    "$EDITOR in screen pane",
                    Action::Custom("editor-screen"),
                ),
            ]
        } else {
            self.keymap
                .command_catalog(self.context(), CommandScope::Pane)
                .entries()
                .to_vec()
        };
        #[cfg(feature = "period-picker")]
        if screen_commands || origin == TABLE {
            entries.push(UiCommand::new(
                "period",
                "Choose a date range",
                Action::Custom("period"),
            ));
        }
        entries.push(UiCommand::new(
            "goto",
            "Go to a screen",
            Action::Custom("goto"),
        ));
        entries.push(
            UiCommand::new(
                "history",
                "Browse screen history",
                Action::Custom("history"),
            )
            .aliases(&["h"]),
        );
        if self.editing().is_some() {
            entries.extend(myr::form::commands());
        }
        if screen_commands || [TABLE, PREVIEW, DETAILS, RELATED].contains(&origin) {
            entries.push(UiCommand::new(
                "floatingDetails",
                "Floating details",
                Action::Custom("floating-record"),
            ));
        }
        Commands::new(entries).expect("Demo commands have unique names")
    }
    fn open_help(&mut self) {
        let context = self.context();
        let pane_name = match context.pane {
            TABLE | PREVIEW | CHART => DEMO_PANES.get(context.pane).title(),
            DETAILS => "Text viewer",
            RELATED => "List",
            FLOATING_RECORD => "Floating details",
            NAME => "Name",
            PAGES => "Pages",
            DESCRIPTION => "Description",
            RECORD_TYPE => "Type",
            EDITOR => "$EDITOR",
            SAVE => "Save",
            RESULTS => "Results",
            HISTORY => "History",
            SORT_OPTIONS => "Sort options",
            PICKER_PREVIEW => "Preview",
            PROMPT => "Search",
            _ => "Help",
        };
        let pane_title = format!("Focused pane · {pane_name}");
        let screen_title = format!("Screen · {}", self.router.title(&self.catalog()));
        let groups = [
            (pane_title.as_str(), CommandScope::Pane),
            (screen_title.as_str(), CommandScope::Screen),
            ("Application", CommandScope::Application),
        ]
        .map(|(title, scope)| (title, self.keymap.commands(context, scope).collect()));
        self.overlays.push(Overlay::Help(Help::new(&groups)));
        self.router
            .current_mut()
            .state
            .focus
            .push(vec![Target::new(HELP, Kind::List)], HELP, Mode::Normal)
            .unwrap();
        self.keys.reset();
    }
    fn move_rows(&mut self, action: Action, count: Option<usize>) {
        if self.editing().is_some() {
            self.scroll_edit(action, count.unwrap_or(1));
            return;
        }
        let n = count.unwrap_or(1);
        let page_height = match self.overlays.last() {
            Some(Overlay::Help(help)) => help.page_height(),
            Some(Overlay::Sort { picker, .. } | Overlay::History { picker, .. }) => {
                picker.rows.scroll_metrics().visible
            }
            _ => self.state.page_height,
        };
        let motion = match action {
            Action::Up => Motion::Up(n),
            Action::Down => Motion::Down(n),
            Action::First => Motion::First,
            Action::Last => count.map_or(Motion::Last, Motion::Line),
            Action::HalfUp => Motion::Up(n.saturating_mul((page_height / 2).max(1))),
            _ => Motion::Down(n.saturating_mul((page_height / 2).max(1))),
        };
        let target = self.context().pane;
        let amount = n.min(i32::MAX as usize) as i32 * if action == Action::Up { -1 } else { 1 };
        match self.overlays.last_mut() {
            Some(Overlay::Picker {
                picker,
                preview_scroll,
                ..
            }) => {
                if target == PICKER_PREVIEW {
                    preview_scroll.scroll(amount);
                } else {
                    picker.rows.move_cursor(motion);
                }
            }
            Some(Overlay::Help(help)) => help.move_view(motion),
            Some(Overlay::Sort { picker, .. } | Overlay::History { picker, .. }) => {
                picker.rows.move_cursor(motion)
            }
            Some(Overlay::Record { scroll, .. }) => {
                scroll.scroll(amount);
            }
            None => match &mut self.router.current_mut().state.screen {
                Screen::Edit(_) => {}
                Screen::Examples if target == PREVIEW => {
                    self.state.preview_scroll.scroll(amount);
                }
                Screen::Examples => {
                    self.state.rows.move_cursor(motion);
                    self.state.preview_scroll.restore_offset(0);
                }
                Screen::Record {
                    related, scroll, ..
                } => {
                    if target == RELATED {
                        related.move_cursor(motion);
                    } else {
                        scroll.scroll(amount);
                    }
                }
            },
            _ => {}
        }
    }

    fn rows_for_pane(&mut self, pane: PaneId) -> Option<&mut Rows<usize>> {
        match self.overlays.last_mut() {
            Some(Overlay::Picker { picker, .. }) if pane == RESULTS => Some(&mut picker.rows),
            Some(Overlay::Sort { picker, .. }) if pane == SORT_OPTIONS => Some(&mut picker.rows),
            Some(Overlay::History { picker, .. }) if pane == HISTORY => Some(&mut picker.rows),
            None => match &mut self.router.current_mut().state.screen {
                Screen::Examples if pane == TABLE => Some(&mut self.state.rows),
                Screen::Record { related, .. } if pane == RELATED => Some(related),
                _ => None,
            },
            _ => None,
        }
    }
    fn rows_mut(&mut self) -> Option<&mut Rows<usize>> {
        match self.overlays.last_mut() {
            Some(Overlay::Picker { picker, .. }) => Some(&mut picker.rows),
            None if self.router.current_mut().state.focus.is_focused(TABLE) => {
                Some(&mut self.state.rows)
            }
            _ => None,
        }
    }
    fn action(&mut self, action: Action, count: Option<usize>) {
        use Action::*;
        match action {
            Up | Down | First | Last | HalfUp | HalfDown => self.move_rows(action, count),
            Toggle => {
                let visual = self.context().mode == Mode::Visual;
                if let Some(rows) = self.rows_mut() {
                    if visual {
                        rows.commit_visual();
                    } else {
                        rows.toggle();
                    }
                }
                if visual {
                    self.router.current_mut().state.focus.set_mode(Mode::Normal);
                }
            }
            Visual => {
                if let Some(rows) = self.rows_mut() {
                    rows.begin_visual();
                    self.router.current_mut().state.focus.set_mode(Mode::Visual);
                }
            }
            Filter => {
                if self.overlays.is_empty()
                    || matches!(
                        self.overlays.last(),
                        Some(Overlay::Help(_) | Overlay::Sort { .. } | Overlay::History { .. })
                    )
                {
                    self.begin_filter();
                } else if matches!(self.overlays.last(), Some(Overlay::Picker { .. })) {
                    self.router.current_mut().state.focus.focus(PROMPT);
                    let mode = if matches!(
                        self.overlays.last(),
                        Some(Overlay::Picker {
                            purpose: Purpose::Command,
                            ..
                        })
                    ) {
                        Mode::Command
                    } else {
                        Mode::Insert
                    };
                    self.router.current_mut().state.focus.set_mode(mode);
                }
            }
            Insert => self.begin_form_input(),
            NextField | PreviousField => self.move_field(action == PreviousField),
            PaneMode => {
                self.router.current_mut().state.focus.set_mode(Mode::Pane);
            }
            NormalMode => {
                self.router.current_mut().state.focus.set_mode(Mode::Normal);
            }
            Escape => self.escape(),
            Parent => self.parent(),
            Back => self.back(),
            Forward => self.forward(),
            Accept => self.accept(),
            FocusPane(id) => {
                self.router.current_mut().state.focus.focus_visible(id);
            }
            FocusNext | FocusPrevious | FocusLeft | FocusRight | FocusUp | FocusDown => {
                if action == FocusNext && self.complete_destination() {
                    return;
                }
                if self.bottom_commands() && matches!(action, FocusNext | FocusPrevious) {
                    self.move_rows(if action == FocusNext { Down } else { Up }, None);
                    self.router.current_mut().state.focus.focus(PROMPT);
                    self.router
                        .current_mut()
                        .state
                        .focus
                        .set_mode(Mode::Command);
                    return;
                }
                if self.context().mode == Mode::Visual
                    && let Some(rows) = self.rows_mut()
                {
                    rows.cancel_visual();
                }
                self.cancel_form_input();
                if matches!(action, FocusNext | FocusPrevious) {
                    let current = self.context().pane;
                    if let Some(form) = self.edit_form() {
                        if let Some(next) = form.cycle_field(current, action == FocusPrevious) {
                            self.router.current_mut().state.focus.focus(next);
                        }
                        return;
                    }
                }
                match action {
                    FocusNext => self.router.current_mut().state.focus.cycle(false),
                    FocusPrevious => self.router.current_mut().state.focus.cycle(true),
                    FocusLeft => self
                        .router
                        .current_mut()
                        .state
                        .focus
                        .move_to(Direction::Left),
                    FocusRight => self
                        .router
                        .current_mut()
                        .state
                        .focus
                        .move_to(Direction::Right),
                    FocusUp => self.router.current_mut().state.focus.move_to(Direction::Up),
                    _ => self
                        .router
                        .current_mut()
                        .state
                        .focus
                        .move_to(Direction::Down),
                }
                self.resume_command_input();
            }
            Help => self.open_help(),
            Commands => self.open_picker(Purpose::Command),
            Custom("clear-marks") => self.state.rows.clear_marks(),
            Custom("find") => self.open_picker(Purpose::Find),
            #[cfg(feature = "period-picker")]
            Custom("period") => {
                let today = "2026-09-18".parse().unwrap();
                self.overlays
                    .push(Overlay::Period(Box::new(myr::period::PeriodPicker::new(
                        self.period,
                        myr::period::Context::new(today),
                        myr::period::calendar_presets(),
                    ))));
            }
            Custom("history") => self.open_history(),
            Custom("edit") => self.open_edit(EditKind::Form, true),
            Custom("form-screen") => self.open_edit(EditKind::Form, false),
            Custom("external-editor") => self.open_edit(EditKind::External, true),
            Custom("editor-screen") => self.open_edit(EditKind::External, false),
            Custom("launch-editor") => self.launch_editor(),
            Custom("floating-record") => self.floating_record(),
            Sort => self.open_sort(),
            Custom("quit") => self.quit = true,
            Custom("screen-mode") => self.visit_example(ExampleMode::Screen),
            Custom("pane-mode") => self.visit_example(ExampleMode::Pane),
            Action::Save | Custom("save") => self.save(false),
            Action::SaveClose => self.save(true),
            Left | Right | Yank | Custom(_) | Refresh(_) => {}
        }
    }
    fn resume_command_input(&mut self) {
        if self.context().pane == PROMPT
            && matches!(
                self.overlays.last(),
                Some(Overlay::Picker {
                    purpose: Purpose::Command,
                    ..
                })
            )
        {
            self.router
                .current_mut()
                .state
                .focus
                .set_mode(Mode::Command);
        }
    }
    fn bottom_commands(&self) -> bool {
        matches!(
            self.overlays.last(),
            Some(Overlay::Picker {
                purpose: Purpose::Command,
                placement: InputPlacement {
                    presentation: InputPresentation::Reserved
                        | InputPresentation::BottomBorder
                        | InputPresentation::Overlay(OverlayStyle::Bottom),
                    ..
                },
                ..
            })
        )
    }
    fn escape(&mut self) {
        if matches!(
            self.overlays.last(),
            Some(Overlay::Picker {
                purpose: Purpose::Command,
                ..
            })
        ) {
            self.close();
            return;
        }
        match self.context().mode {
            Mode::Visual => {
                if let Some(rows) = self.rows_mut() {
                    rows.cancel_visual();
                }
                self.router.current_mut().state.focus.set_mode(Mode::Normal);
            }
            Mode::Filter => {
                if let Some(filter) = self.filter.take() {
                    self.restore_filter(filter);
                }
                self.router.current_mut().state.focus.set_mode(Mode::Normal);
            }
            Mode::Insert | Mode::Command | Mode::Pane => {
                self.cancel_form_input();
                self.router.current_mut().state.focus.set_mode(Mode::Normal);
            }
            Mode::Normal => {
                if matches!(self.overlays.last(), Some(Overlay::Edit(_))) {
                    self.request_close_edit();
                } else if !self.overlays.is_empty() {
                    self.close();
                } else if matches!(self.router.current().state.screen, Screen::Examples) {
                    self.state.rows.clear_marks();
                }
            }
        }
    }
    fn accept(&mut self) {
        if self.context().mode == Mode::Filter {
            self.filter = None;
            self.router.current_mut().state.focus.set_mode(Mode::Normal);
            return;
        }
        if self.accept_command() {
            return;
        }
        if self.editing().is_some() {
            self.accept_edit();
            return;
        }
        match self.overlays.last() {
            Some(Overlay::Picker {
                picker, purpose, ..
            }) => {
                let purpose = *purpose;
                let ids: Vec<_> = if picker.rows.marked().is_empty() {
                    picker.rows.current().copied().into_iter().collect()
                } else {
                    picker.rows.marked().iter().copied().collect()
                };
                if ids.is_empty() {
                    return;
                }
                self.close();
                match purpose {
                    Purpose::Find => {
                        for id in &ids {
                            self.state.rows.mark(*id);
                        }
                        self.state.rows.select(&ids[0]);
                    }
                    Purpose::Command => unreachable!("Commands handled above"),
                }
            }
            Some(Overlay::History { .. }) => self.accept_history(),
            Some(Overlay::Sort {
                picker,
                choices,
                origin,
                ..
            }) => {
                if let Some(sort) = picker
                    .rows
                    .current()
                    .and_then(|id| choices.get(*id))
                    .map(|choice| choice.sort)
                {
                    let origin = *origin;
                    self.close();
                    self.sort_table(origin, sort);
                }
            }
            Some(Overlay::Discard) => {
                self.close();
                self.finish_edit();
            }
            Some(Overlay::Edit(_)) => unreachable!("Editing handled above"),
            #[cfg(feature = "period-picker")]
            Some(Overlay::Period(_)) => unreachable!("Period input handled directly"),
            Some(Overlay::Help(_) | Overlay::Notice { .. }) => self.close(),
            Some(Overlay::Record { id, .. }) => {
                let id = *id;
                self.close();
                self.visit_record(id);
            }
            None => {
                let id = match &self.router.current().state.screen {
                    Screen::Examples => self.state.rows.current().copied(),
                    Screen::Record { related, .. }
                        if self.router.current().state.focus.is_focused(RELATED) =>
                    {
                        related.current().copied()
                    }
                    _ => None,
                };
                if let Some(id) = id {
                    self.visit_record(id);
                }
            }
        }
    }
    fn text_input(&mut self) -> Option<&mut TextInput> {
        match self.overlays.last_mut() {
            Some(Overlay::Picker { picker, .. }) => Some(&mut picker.query),
            None | Some(Overlay::Help(_) | Overlay::Sort { .. } | Overlay::History { .. }) => {
                self.filter.as_mut().map(|f| &mut f.session.input)
            }
            _ => None,
        }
    }
    fn input_changed(&mut self) {
        if self.refresh_command_input() {
            return;
        }
        if let Some(Overlay::Picker { picker, .. }) = self.overlays.last_mut() {
            picker.refresh();
        } else if let Some(filter) = &self.filter {
            self.apply_filter(filter.session.input.value().into());
        }
    }
}
impl Application for Playground {
    fn draw(&mut self, frame: &mut Frame) {
        view::draw(self, frame);
    }
    fn event(&mut self, event: Event) -> bool {
        #[cfg(feature = "period-picker")]
        if let Some(Overlay::Period(picker)) = self.overlays.last_mut() {
            use myr::period::Outcome;
            let result = match event {
                Event::Key(key) if key.kind != KeyEventKind::Release => {
                    if key.code == KeyCode::Char('c')
                        && key.modifiers.contains(KeyModifiers::CONTROL)
                    {
                        self.quit = true;
                        return true;
                    }
                    picker.key(key)
                }
                Event::Paste(text) => {
                    picker.paste(&text);
                    Outcome::Pending
                }
                Event::Mouse(mouse) if self.mouse => picker.mouse(mouse),
                _ => Outcome::Pending,
            };
            match result {
                Outcome::Pending => (),
                Outcome::Cancel => {
                    self.overlays.pop();
                }
                Outcome::Apply { range, close } => {
                    self.period = range;
                    if close {
                        self.overlays.pop();
                        self.overlays.push(Overlay::Notice {
                            title: "Applied period",
                            message: range.label(),
                        });
                    }
                }
            }
            return true;
        }
        let interrupts_activation = match &event {
            Event::Key(key) => key.kind != KeyEventKind::Release,
            Event::Mouse(mouse) => {
                !matches!(mouse.kind, MouseEventKind::Up(_) | MouseEventKind::Moved)
            }
            Event::FocusGained => false,
            _ => true,
        };
        if interrupts_activation {
            self.row_activation.cancel();
        }
        match event {
            Event::Key(key) => {
                if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
                    self.quit = true;
                    return true;
                }
                let context = self.context();
                match self.keys.feed(&self.keymap, context, key, Instant::now()) {
                    Dispatch::Action(action, count) => self.action(action, count),
                    Dispatch::Text(key) => {
                        if let Some(form) = self.edit_form() {
                            form.edit(context.pane, key);
                        } else if let Some(input) = self.text_input() {
                            input.edit(key);
                            self.input_changed();
                        }
                    }
                    Dispatch::Pending => {}
                    Dispatch::Ignored => return false,
                }
                true
            }
            Event::Paste(value) if self.context().mode.is_text() => {
                let pane = self.context().pane;
                if let Some(form) = self.edit_form() {
                    form.insert(pane, &value);
                } else if let Some(input) = self.text_input() {
                    input.insert(&value);
                    self.input_changed();
                }
                true
            }
            Event::Mouse(mouse) if self.mouse && myr::scroll::wheel_delta(mouse).is_some() => {
                self.scroll_at(mouse)
            }
            Event::Mouse(mouse)
                if self.mouse
                    && mouse.kind == MouseEventKind::Down(MouseButton::Left)
                    && mouse.modifiers.is_empty() =>
            {
                let position = Position::new(mouse.column, mouse.row);
                if self
                    .filter
                    .as_ref()
                    .is_some_and(|filter| filter.area.contains(position))
                {
                    return false;
                }
                if let Some(mode) = self.screen_navigation.target_at(position) {
                    self.visit_route(mode);
                    return true;
                }
                let focus = &self.router.current().state.focus;
                let Some(target) = focus.target_at(position) else {
                    return false;
                };
                let already_focused = focus.is_focused(target);
                let row = self
                    .rows_for_pane(target)
                    .and_then(|rows| rows.row_at(position).copied());
                if already_focused && self.context().kind != Kind::Button && row.is_none() {
                    return false;
                }
                if self.context().mode == Mode::Visual
                    && let Some(rows) = self.rows_mut()
                {
                    rows.cancel_visual();
                }
                // Moving focus accepts a live filter, just like Enter; its rows stay filtered.
                self.filter = None;
                self.cancel_form_input();
                self.router.current_mut().state.focus.focus(target);
                if let Some(id) = row {
                    self.rows_for_pane(target).unwrap().select(&id);
                }
                if row.is_some() || self.context().kind == Kind::Button {
                    self.router.current_mut().state.focus.set_mode(Mode::Normal);
                    if let Some(id) = row {
                        self.row_activation.schedule((target, id), Instant::now());
                    } else {
                        self.accept();
                    }
                }
                self.resume_command_input();
                self.keys.reset();
                self.hints_visible = false;
                true
            }
            Event::Resize(..) => true,
            _ => false,
        }
    }
    fn take_terminal_command(&mut self) -> Option<Command> {
        self.take_editor_command()
    }
    fn terminal_command_finished(&mut self, result: io::Result<ExitStatus>) {
        self.editor_finished(result);
    }
    fn capture_mouse(&self) -> bool {
        self.mouse
    }
    fn tick(&mut self, now: Instant) -> bool {
        if let Some((pane, id)) = self.row_activation.take_due(now)
            && self.context().pane == pane
            && self.context().mode == Mode::Normal
            && self
                .rows_for_pane(pane)
                .and_then(|rows| rows.current().copied())
                == Some(id)
        {
            self.accept();
            return true;
        }
        let visible = !self
            .keys
            .hints(&self.keymap, self.context(), now)
            .is_empty();
        let changed = visible != self.hints_visible;
        self.hints_visible = visible;
        changed
    }
    fn finished(&self) -> bool {
        self.quit
    }
}
fn main() -> io::Result<()> {
    let mut count = 500;
    let mut mouse = true;
    let mut color = std::env::var_os("NO_COLOR").is_none();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--no-color" => color = false,
            "--no-mouse" => mouse = false,
            "--rows" => {
                count = args
                    .next()
                    .and_then(|s| s.parse().ok())
                    .filter(|n| *n <= 100_000)
                    .ok_or_else(|| io::Error::other("--rows requires 0..100000"))?;
            }
            "--help" | "-h" => {
                println!(
                    "UI framework playground\n\nUsage: playground [--no-color] [--no-mouse] [--rows N]\n\n500 sample rows by default; edits are held in memory.\n? help · : commands · / filter · f find · e edit · q quit\np pane mode · click a row to open · click pane chrome to focus · Shift-drag to select text"
                );
                return Ok(());
            }
            _ => return Err(io::Error::other(format!("Unknown argument: {arg}"))),
        }
    }
    let mut app = Playground::new(count, color);
    app.mouse = mouse;
    app.rebuild();
    terminal::run(&mut app)
}
