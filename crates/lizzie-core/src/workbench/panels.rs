//! The workbench's 布局 and window presentation: the current layout's definition is the only place a
//! workbench change goes (ADR 0002); no DOM, window handles or drag drafts live here.
use super::Workbench;
use crate::api::{ApiError, ErrorKind, FloatBoardModeItem};
use crate::layout::{enter, Format, LayoutDefinition, LayoutId, LayoutPanels, LayoutsDraft};
use crate::settings::{BigWinrateSettings, BigWinrateStyle, BottomToolbar, Config, IndependentBoard, PanelArrangement, PanelSettings, PanelSizes, Persisted, WindowPlacement, WorkbenchPanel};

fn invalid(what: &str) -> ApiError {
    ApiError::new(ErrorKind::InvalidArgument, what)
}

impl Workbench {
    /// The current layout's format.
    pub(crate) fn format(&self) -> Format {
        self.config.layouts.current().format
    }

    /// Whether the layout command would enter or leave 双引擎 (start or stop the secondary
    /// engine).
    pub(super) fn layout_command_switches_double_engine(&self, command: &crate::api::Command) -> bool {
        use crate::api::Command;
        let target = match command {
            Command::ApplyLayout { id } => self.config.layouts.definition(*id).map(|d| d.format),
            Command::SaveLayouts { draft } => match draft.selected {
                LayoutId::BuiltIn(format) => Some(format),
                LayoutId::Custom(id) => draft.custom.iter().find(|c| c.id == id).map(|c| c.definition.format),
            },
            Command::SaveLayoutAs { definition, apply: true, .. } => Some(definition.format),
            Command::ChooseFloatBoardMode { item } => {
                Some(if *item == FloatBoardModeItem::MainBoard { Format::FloatBoard } else { Format::Default })
            }
            _ => None,
        };
        target.is_some_and(|f| (f == Format::DoubleEngine) != (self.format() == Format::DoubleEngine))
    }

    /// The current layout's definition with `change` made, written as that layout's definition
    /// (the settings file, one write): every workbench change goes here and only here. A
    /// definition that breaks the rules is refused; a failed write keeps the previous one.
    fn commit_definition(&mut self, change: impl FnOnce(&mut LayoutDefinition)) -> Result<bool, ApiError> {
        let current = self.config.layouts.current();
        let mut next = current.clone().into_owned();
        change(&mut next);
        if !next.is_valid() {
            return Err(invalid("layout definition"));
        }
        if next == *current {
            return Ok(false);
        }
        let id = self.config.layouts.current;
        self.commit_config(|c| c.layouts.set(id, next))?;
        Ok(true)
    }

    /// Commits a layout change that may change the current layout: the settings file and, when
    /// the floating boards are to open elsewhere, the window state, as one change. A new format
    /// starts or stops the secondary engine as switching modes always has.
    fn commit_layouts(&mut self, mut next: Config, persisted: Persisted) -> Result<bool, ApiError> {
        if next == self.config && persisted == self.persisted {
            return Ok(false);
        }
        // A layout change keeps the engine entries in force, whose typed passwords are already in
        // the settings file: a failed write loses none.
        let _ = crate::engine::ikatago::migrate(&mut next, self.engines.ikatago_passwords());
        let format_changed = next.layouts.current().format != self.format();
        if persisted == self.persisted {
            self.write_config(&next)?;
            self.config = next;
        } else {
            self.save_settings_files(&next, self.persist_reset.is_none().then_some(&persisted))?;
            self.config = next;
            self.persisted = persisted;
        }
        if format_changed {
            self.sync_engine();
        }
        Ok(true)
    }

    /// Applies layout `id`: the workbench shows its definition (Alt+1 to Alt+9). Applying the
    /// current layout again changes nothing here; the shell still places the windows of a custom
    /// layout that restores them.
    pub fn apply_layout(&mut self, id: LayoutId) -> Result<bool, ApiError> {
        if self.config.layouts.definition(id).is_none() {
            return Err(invalid("no such layout"));
        }
        let (mut next, mut persisted) = (self.config.clone(), self.persisted.clone());
        enter(&mut next, &mut persisted, id);
        self.commit_layouts(next, persisted)
    }

    /// 布局设置's 保存设置: the list, its order and every definition as one write, then the
    /// selected layout applies; 浮动主棋盘 closed in the preview goes off in the same write. A
    /// draft that breaks the rules is refused and changes nothing.
    pub fn save_layouts(&mut self, draft: LayoutsDraft) -> Result<bool, ApiError> {
        let close_float_main = draft.close_float_main;
        let layouts = self.config.layouts.from_draft(draft).map_err(invalid)?;
        let (mut next, mut persisted) = (self.config.clone(), self.persisted.clone());
        let selected = layouts.current;
        next.layouts = layouts;
        enter(&mut next, &mut persisted, selected);
        if close_float_main && next.layouts.current().format != Format::FloatBoard {
            next.panels.showing_independent_main = false;
        }
        self.commit_layouts(next, persisted)
    }

    /// 另存为新布局…: a new custom layout at the end of the list, applied when `apply`; otherwise
    /// the current layout stays.
    pub fn save_layout_as(&mut self, name: String, definition: LayoutDefinition, apply: bool) -> Result<bool, ApiError> {
        if name.trim().is_empty() {
            return Err(invalid("a custom layout needs a name"));
        }
        if !definition.is_valid() {
            return Err(invalid("layout definition"));
        }
        let (mut next, mut persisted) = (self.config.clone(), self.persisted.clone());
        let id = next.layouts.add(name, definition);
        if apply {
            enter(&mut next, &mut persisted, id);
        }
        self.commit_layouts(next, persisted)
    }

    /// 恢复初始设置: the built-in layout's definition becomes its initial one.
    pub fn restore_built_in_layout(&mut self, format: Format) -> Result<bool, ApiError> {
        let mut next = self.config.clone();
        next.layouts.set(LayoutId::BuiltIn(format), format.initial());
        self.commit_layouts(next, self.persisted.clone())
    }

    /// 浮动棋盘模式's items (Menu.java:1912-1972) on the layouts: Java's 浮动小棋盘 and 额外浮动棋盘
    /// first enter 默认模式 (`defaultMode`), here the built-in 默认 layout; what they then change in
    /// the panels goes into the layout they are in. 浮动主棋盘(保留原棋盘) is window-wide.
    pub fn choose_float_board_mode(&mut self, item: FloatBoardModeItem) -> Result<bool, ApiError> {
        let (mut next, mut persisted) = (self.config.clone(), self.persisted.clone());
        let id = LayoutId::BuiltIn(if item == FloatBoardModeItem::MainBoard { Format::FloatBoard } else { Format::Default });
        enter(&mut next, &mut persisted, id);
        let mut definition = next.layouts.current().into_owned();
        let p = &mut definition.panels;
        match item {
            // independentBoardMode(true): the panels stay with the sub board in the frame, and the
            // floating sub board closes.
            FloatBoardModeItem::MainBoard => {
                p.winrate_graph = true;
                p.comment = true;
                p.captured = true;
                p.variation_graph = true;
                p.list = true;
                p.sub_board = true;
                p.float_sub_board = false;
            }
            FloatBoardModeItem::SubBoard => {
                p.sub_board = !p.sub_board;
                p.float_sub_board = true;
                next.panels.showing_independent_main = false;
            }
            FloatBoardModeItem::ExtraBoard => {
                p.float_sub_board = true;
                next.panels.showing_independent_main = true;
            }
        }
        next.layouts.set(id, definition);
        self.commit_layouts(next, persisted)
    }

    /// Config.java:2530-2667,3915-3931. A single committed operation owns the interplay between
    /// large panels and list visibility, irrespective of menu or shortcut entry; the result is the
    /// current layout's. 总在最前 is window-wide.
    pub fn toggle_panel(&mut self, panel: WorkbenchPanel) -> Result<bool, ApiError> {
        if panel == WorkbenchPanel::AlwaysOnTop {
            self.commit_config(|c| c.panels.always_on_top = !c.panels.always_on_top)?;
            return Ok(true);
        }
        let format = self.format();
        // 双引擎 shows no comment: its menu item is unavailable (Config.isCommentPanelAutoHiddenByMode).
        if panel == WorkbenchPanel::Comment && format == Format::DoubleEngine {
            return Ok(false);
        }
        let mut p = self.config.layouts.current().panels;
        match panel {
            WorkbenchPanel::SubBoard => p.sub_board = !p.sub_board,
            WorkbenchPanel::WinrateGraph => p.winrate_graph = !p.winrate_graph,
            WorkbenchPanel::LargeWinrateGraph => p.toggle_large_winrate(),
            WorkbenchPanel::Comment => p.comment = !p.comment,
            WorkbenchPanel::VariationGraph => p.variation_graph = !p.variation_graph,
            WorkbenchPanel::ListPane => {
                p.list = !p.list_visible(format);
                if p.list && !matches!(format, Format::FourSub | Format::Thinking | Format::FloatBoard) {
                    if format == Format::DoubleEngine {
                        // LizzieFrame.defaultMode (3501-3530): 双引擎 has no list, so the list
                        // shows in the built-in 默认 layout.
                        return self.list_in_default_layout();
                    }
                    // toggleShowListPane clears 大胜率图 directly, not its restoration policy.
                    p.large_winrate_graph = false;
                }
            }
            WorkbenchPanel::Captured => p.captured = !p.captured,
            WorkbenchPanel::Status => p.status = !p.status,
            WorkbenchPanel::LargeSubBoard => {
                if p.large_winrate_graph {
                    p.toggle_large_winrate();
                }
                if !p.sub_board {
                    p.sub_board = true;
                    p.large_sub_board = true;
                } else {
                    p.large_sub_board = !p.large_sub_board;
                }
            }
            WorkbenchPanel::AlwaysOnTop => unreachable!("window-wide, handled above"),
        }
        self.commit_definition(|d| d.panels = p)
    }

    /// 选点列表 shown from 双引擎: the built-in 默认 layout applies with its list shown and
    /// 大胜率图 off.
    fn list_in_default_layout(&mut self) -> Result<bool, ApiError> {
        let (mut next, mut persisted) = (self.config.clone(), self.persisted.clone());
        let id = LayoutId::BuiltIn(Format::Default);
        enter(&mut next, &mut persisted, id);
        let mut definition = next.layouts.current().into_owned();
        definition.panels.list = true;
        definition.panels.large_winrate_graph = false;
        next.layouts.set(id, definition);
        self.commit_layouts(next, persisted)
    }

    /// The window-wide presentation (综合设置 > 显示, 工具栏, 浮动主棋盘's window and locks).
    pub fn set_panel_settings(&mut self, settings: PanelSettings) -> Result<bool, ApiError> {
        if settings == self.config.panels {
            return Ok(false);
        }
        self.commit_config(|c| c.panels = settings)?;
        Ok(true)
    }

    /// The current layout's panels as a whole (综合设置's draft of panel rows, 保存设置); 双引擎's
    /// comment stays as it is, its row being unavailable there.
    pub fn set_layout_panels(&mut self, mut panels: LayoutPanels) -> Result<bool, ApiError> {
        if self.format() == Format::DoubleEngine {
            panels.comment = self.config.layouts.current().panels.comment;
        }
        self.commit_definition(|d| d.panels = panels)
    }

    /// LizzieFrame.java:7976-8019. A drag commits the complete size snapshot, not intermediate
    /// motion, into the current layout.
    pub fn set_panel_sizes(&mut self, sizes: PanelSizes) -> Result<bool, ApiError> {
        if !sizes.is_valid() {
            return Err(invalid("panel sizes"));
        }
        self.commit_definition(|d| d.sizes = sizes)
    }

    /// Input.java:785-794 / LizzieFrame.java:8025-8035: bracket keys preserve an existing fine
    /// share and otherwise nudge the discrete proportion, bounded to 0..8.
    pub fn nudge_board_position(&mut self, delta: i32) -> Result<bool, ApiError> {
        let mut sizes = self.config.layouts.current().sizes;
        if let Some(share) = sizes.leftover_left_share {
            let share = (share + f64::from(delta) / 8.0).clamp(0.0, 1.0);
            sizes.leftover_left_share = Some(share);
            sizes.board_position_proportion = (share * 8.0).round() as u8;
        } else {
            let next = i32::from(sizes.board_position_proportion).saturating_add(delta);
            if !(0..=8).contains(&next) {
                return Ok(false);
            }
            sizes.board_position_proportion = next as u8;
        }
        self.set_panel_sizes(sizes)
    }

    /// 恢复默认面板尺寸: the default sizes and, in the 排列, every panel's default weight with the
    /// columns and order kept, as one write into the current layout.
    pub fn restore_default_panel_sizes(&mut self) -> Result<bool, ApiError> {
        self.commit_definition(|d| {
            d.sizes = PanelSizes::default();
            d.arrangement = d.arrangement.as_ref().map(PanelArrangement::with_default_weights);
        })
    }

    /// The current layout's 排列 (`None`: its format as it is). One its format cannot use is
    /// refused; a failed write keeps the previous one.
    pub fn set_panel_arrangement(&mut self, arrangement: Option<PanelArrangement>) -> Result<bool, ApiError> {
        if arrangement.as_ref().is_some_and(|a| !a.is_valid_for(self.format())) {
            return Err(invalid("panel arrangement"));
        }
        self.commit_definition(|d| d.arrangement = arrangement)
    }

    /// Menu.java:4532-4551: bottom visibility is remembered as window presentation
    /// (`Config.java:3113`), independently of domain settings.
    pub fn set_bottom_toolbar(&mut self, mode: BottomToolbar) -> Result<bool, ApiError> {
        if self.persisted.bottom_toolbar == mode {
            return Ok(false);
        }
        let old = self.persisted.bottom_toolbar;
        self.persisted.bottom_toolbar = mode;
        if let Err(error) = self.save_persisted() {
            self.persisted.bottom_toolbar = old;
            return Err(error);
        }
        Ok(true)
    }

    /// 自定义内容 of the top toolbar (Menu.java:4643-4847) and 自动换行 (Menu.java:4457-4467):
    /// each check is written at once.
    pub fn set_top_toolbar_settings(&mut self, settings: crate::settings::TopToolbarSettings) -> Result<bool, ApiError> {
        if self.config.top_toolbar == settings {
            return Ok(false);
        }
        self.commit_config(|c| c.top_toolbar = settings)?;
        Ok(true)
    }

    /// 自定义内容 of the bottom toolbar (Menu.java:4896-5156): each check is written at once.
    pub fn set_bottom_buttons(&mut self, settings: crate::settings::BottomButtonSettings) -> Result<bool, ApiError> {
        if self.config.bottom_buttons == settings {
            return Ok(false);
        }
        self.commit_config(|c| c.bottom_buttons = settings)?;
        Ok(true)
    }

    /// Alt+Q / Alt+A (`toggleShowIndependMainBoard` / `toggleIndependentSubBoard`). In 浮动棋盘 the
    /// floating main board is the board: toggling it returns to the built-in 默认 layout with the
    /// window kept. The floating sub board is the current layout's.
    pub fn toggle_independent_board(&mut self, board: IndependentBoard) -> Result<bool, ApiError> {
        let (mut next, mut persisted) = (self.config.clone(), self.persisted.clone());
        match board {
            IndependentBoard::Main if next.panels.showing_independent_main && self.format() == Format::FloatBoard => {
                enter(&mut next, &mut persisted, LayoutId::BuiltIn(Format::Default));
            }
            IndependentBoard::Main => next.panels.showing_independent_main = !next.panels.showing_independent_main,
            IndependentBoard::Sub => {
                let mut definition = next.layouts.current().into_owned();
                definition.panels.float_sub_board = !definition.panels.float_sub_board;
                next.layouts.set(next.layouts.current, definition);
            }
        }
        self.commit_layouts(next, persisted)
    }

    /// Native close differs from the panel toggle (IndependentMainBoard.java:194-196): closing
    /// 浮动棋盘's board returns to the built-in 默认 layout (`defaultMode`); closing the floating
    /// sub board there shows the sub board in the frame.
    pub fn close_independent_board(&mut self, board: IndependentBoard) -> Result<bool, ApiError> {
        let floating = self.format() == Format::FloatBoard;
        let (mut next, mut persisted) = (self.config.clone(), self.persisted.clone());
        match board {
            IndependentBoard::Main => {
                next.panels.showing_independent_main = false;
                if floating {
                    enter(&mut next, &mut persisted, LayoutId::BuiltIn(Format::Default));
                }
            }
            IndependentBoard::Sub => {
                let mut definition = next.layouts.current().into_owned();
                definition.panels.float_sub_board = false;
                if floating {
                    definition.panels.sub_board = true;
                }
                next.layouts.set(next.layouts.current, definition);
            }
        }
        self.commit_layouts(next, persisted)
    }

    pub fn record_independent_board(&mut self, board: IndependentBoard, placement: Option<WindowPlacement>) -> Result<(), ApiError> {
        if self.persist_reset.is_some() || placement.is_none() { return Ok(()); }
        let target = match board {
            IndependentBoard::Main => &mut self.persisted.independent_main_board,
            IndependentBoard::Sub => &mut self.persisted.independent_sub_board,
        };
        let previous = std::mem::replace(target, placement);
        if let Err(error) = self.save_persisted() {
            match board {
                IndependentBoard::Main => self.persisted.independent_main_board = previous,
                IndependentBoard::Sub => self.persisted.independent_sub_board = previous,
            }
            return Err(error);
        }
        Ok(())
    }

    /// 独立棋局控制面板 hidden or at exit (Config.persist `ctrl-position`, Lizzie.shutdown
    /// `is-ctrl-opened`): whether it is shown, so the next start reopens it, and the bounds of a
    /// panel built this session (`None` keeps the saved ones). After 重置界面位置 the bounds are
    /// not written; whether it is shown is a configuration value and still is.
    pub fn record_control_panel(&mut self, placement: Option<WindowPlacement>, open: bool) -> Result<(), ApiError> {
        if self.config.ui.control_panel_open != open {
            self.commit_config(|c| c.ui.control_panel_open = open)?;
        }
        if self.persist_reset.is_some() || placement.is_none() { return Ok(()); }
        let previous = std::mem::replace(&mut self.persisted.control_panel, placement);
        if let Err(error) = self.save_persisted() {
            self.persisted.control_panel = previous;
            return Err(error);
        }
        Ok(())
    }

    /// The 死活分析 panel's window closed, or the program did: the next one opens there. Nothing is
    /// written after 重置界面位置.
    pub fn record_tsumego_panel(&mut self, placement: WindowPlacement) -> Result<(), ApiError> {
        if self.persist_reset.is_some() || self.persisted.tsumego_panel == Some(placement) { return Ok(()); }
        let previous = self.persisted.tsumego_panel.replace(placement);
        if let Err(error) = self.save_persisted() {
            self.persisted.tsumego_panel = previous;
            return Err(error);
        }
        Ok(())
    }

    /// GTP 控制台 moved or resized while not maximized: its latest normal bounds, kept for
    /// [`Self::record_gtp_console`] (a maximized window shows other bounds, Java `noneMax`).
    pub fn track_gtp_console(&mut self, normal: WindowPlacement) {
        self.gtp_console_normal = Some(WindowPlacement { maximized: false, ..normal });
    }

    /// GTP 控制台 hidden or at exit (Config.persist `gtp-console-position`, `gtp-console-opened`):
    /// whether it is shown, so the next start reopens it, and for a console built this session
    /// (`maximized` is whether it is maximized; `None` keeps the saved bounds as they are) its
    /// latest normal bounds with that state, else the saved ones with it. Nothing is written after
    /// 重置界面位置.
    pub fn record_gtp_console(&mut self, maximized: Option<bool>, open: bool) -> Result<(), ApiError> {
        if self.persist_reset.is_some() { return Ok(()); }
        let placement = match maximized {
            Some(maximized) => self.gtp_console_normal.or(self.persisted.gtp_console).map(|p| WindowPlacement { maximized, ..p }),
            None => self.persisted.gtp_console,
        };
        if self.persisted.gtp_console == placement && self.persisted.gtp_console_open == open { return Ok(()); }
        let previous = (self.persisted.gtp_console, self.persisted.gtp_console_open);
        (self.persisted.gtp_console, self.persisted.gtp_console_open) = (placement, open);
        if let Err(error) = self.save_persisted() {
            (self.persisted.gtp_console, self.persisted.gtp_console_open) = previous;
            return Err(error);
        }
        Ok(())
    }

    /// 黑白胜率大字's right-click menu (Java `BigWinrateWindow.menu`): 简洁 / 数码管 and 窗口置顶, kept
    /// as soon as they are chosen.
    pub fn set_big_winrate(&mut self, style: BigWinrateStyle, on_top: bool) -> Result<bool, ApiError> {
        let current = self.config.big_winrate;
        if current.style == style && current.on_top == on_top { return Ok(false); }
        self.commit_config(|c| { c.big_winrate.style = style; c.big_winrate.on_top = on_top; })?;
        Ok(true)
    }

    /// 黑白胜率大字's bounds (logical pixels, the whole window) and its frame as it closes or the
    /// application exits; Java keeps the bounds on every move and resize and writes them with the
    /// settings. Bounds too small to use replace the saved ones with none, as Java reads such
    /// bounds back.
    pub fn record_big_winrate_bounds(&mut self, bounds: [i32; 4], frame: [i32; 2]) -> Result<(), ApiError> {
        let kept = Some(bounds).filter(|b| BigWinrateSettings::usable(*b));
        let saved = &self.config.big_winrate;
        if saved.bounds == kept && saved.frame == Some(frame) { return Ok(()); }
        self.commit_config(|c| {
            c.big_winrate.bounds = kept;
            c.big_winrate.frame = Some(frame);
        })
    }
}
