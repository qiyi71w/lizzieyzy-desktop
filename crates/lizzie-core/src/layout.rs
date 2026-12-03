//! 布局 (GLOSSARY.md; docs/adr/0002-layouts-are-live-definitions.md): the seven built-in layouts,
//! one per 版式, and the user's named custom layouts, each with its own 布局定义. The workbench is
//! always in exactly one of them; what it shows is that layout's definition, and every change made
//! on the workbench goes into it. This module holds the data, its rules and the upgrade from the
//! settings of earlier versions; the workbench commits them (`workbench/panels.rs`).
use std::borrow::Cow;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::settings::{ArrangeablePanel, Config, Language, PanelArrangement, PanelSizes, Persisted, WindowPlacement};

/// 版式 (GLOSSARY.md): how many boards, the shape of the panel area and the engine behaviour
/// that comes with them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum Format {
    /// 默认模式 (Alt+1, Java `Normal`).
    #[default]
    Default,
    /// 经典模式 (Alt+2): Java's 默认模式 with its classic flag.
    Classic,
    /// 简洁模式 (Alt+3).
    Min,
    /// 思考模式 (Alt+4).
    Thinking,
    /// 四方图模式 (Alt+5).
    FourSub,
    /// 双引擎模式 (Alt+6): two boards, the primary engine's on the left and the secondary engine's
    /// on the right.
    DoubleEngine,
    /// 浮动双棋盘 (Alt+7): the main board in its own window.
    FloatBoard,
}

impl Format {
    /// In the order of their shortcuts, Alt+1 to Alt+7.
    pub const ALL: [Format; 7] =
        [Self::Default, Self::Classic, Self::Min, Self::Thinking, Self::FourSub, Self::DoubleEngine, Self::FloatBoard];

    /// The 停靠栏 an arrangement of this format has (left, right) and the panels it places; 双引擎
    /// has none. 经典, 思考 and 四方图 place the 胜率条 apart from the win-rate graph, which they do
    /// not arrange.
    fn docks(self) -> Option<([bool; 2], &'static [ArrangeablePanel])> {
        use ArrangeablePanel as P;
        const BESIDE: [P; 6] = [P::Captured, P::Winrate, P::Comment, P::SubBoard, P::VariationGraph, P::CandidateList];
        const CLASSIC: [P; 5] = [P::Captured, P::WinrateBar, P::CandidateList, P::VariationGraph, P::Comment];
        const SIDE: [P; 5] = [P::Captured, P::WinrateBar, P::VariationGraph, P::CandidateList, P::Comment];
        match self {
            Self::Default | Self::Min | Self::FloatBoard => Some(([true, true], &BESIDE)),
            Self::Classic => Some(([true, false], &CLASSIC)),
            Self::Thinking | Self::FourSub => Some(([false, true], &SIDE)),
            Self::DoubleEngine => None,
        }
    }

    /// The built-in layout's initial definition: the panels Java's entry into the mode sets
    /// (LizzieFrame.java:3284-3535 for the modes, `classicMode` for 经典, 浮动双棋盘 for the floating
    /// boards), the product defaults for the rest, the default sizes and no arrangement. 经典 hides
    /// the status lines (Java turns `showStatus` off on entry); the comment limits of 思考 and 四方图
    /// are only here.
    pub fn initial(self) -> LayoutDefinition {
        let mut p = LayoutPanels::default();
        match self {
            Self::Default => {}
            Self::Classic => {
                p.variation_graph = false;
                p.large_sub_board = true;
                p.comment = false;
                p.status = false;
            }
            Self::Min | Self::DoubleEngine => {
                p.sub_board = false;
                p.comment = false;
                p.captured = false;
                p.variation_graph = false;
                p.winrate_graph = false;
                if self == Self::Min {
                    p.list = false;
                }
            }
            Self::Thinking | Self::FourSub => {
                p.comment = false;
                if self == Self::Thinking {
                    p.large_sub_board = true;
                }
            }
            Self::FloatBoard => {
                p.sub_board = false;
                p.float_sub_board = true;
            }
        }
        LayoutDefinition { format: self, panels: p, arrangement: None, sizes: PanelSizes::default() }
    }
}

/// The panels a layout shows, and how. The floating main board is not here: in 浮动棋盘 it is the
/// board, elsewhere (浮动主棋盘(保留原棋盘)) a window of its own (`PanelSettings`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct LayoutPanels {
    pub sub_board: bool,
    pub winrate_graph: bool,
    pub comment: bool,
    pub variation_graph: bool,
    /// 选点列表 as chosen; [`Self::list_visible`] is whether it shows.
    pub list: bool,
    /// 提子 / 对局信息.
    pub captured: bool,
    pub status: bool,
    pub large_sub_board: bool,
    pub large_winrate_graph: bool,
    /// 浮动小棋盘's window.
    pub float_sub_board: bool,
    /// Java remembers a sub board hidden by 大胜率图 and shows it again when leaving that view.
    pub hide_sub_board_from_large_winrate: bool,
}

impl Default for LayoutPanels {
    fn default() -> Self {
        Self {
            sub_board: true,
            winrate_graph: true,
            comment: true,
            variation_graph: true,
            list: true,
            captured: true,
            status: true,
            large_sub_board: false,
            large_winrate_graph: false,
            float_sub_board: false,
            hide_sub_board_from_large_winrate: false,
        }
    }
}

impl LayoutPanels {
    /// Config.java:2538-2546: 大胜率图 hides, but does not forget, the list in the formats beside
    /// the board; 双引擎 has none.
    pub fn list_visible(&self, format: Format) -> bool {
        self.list
            && match format {
                Format::FourSub | Format::Thinking | Format::FloatBoard => true,
                Format::Default | Format::Classic | Format::Min => !self.large_winrate_graph,
                Format::DoubleEngine => false,
            }
    }

    /// Config.java:2567-2594. Leaving 大胜率图 restores only the sub board it hid.
    pub(crate) fn toggle_large_winrate(&mut self) {
        if !self.large_winrate_graph && self.large_sub_board {
            // toggleLargeSubBoard first makes a hidden sub board visible; in that case its large
            // flag remains set (Config.java:2599-2602).
            if !self.sub_board {
                self.sub_board = true;
            } else {
                self.large_sub_board = false;
            }
            self.large_winrate_graph = true;
        } else {
            self.large_winrate_graph = !self.large_winrate_graph;
        }
        if self.large_winrate_graph {
            if self.variation_graph && self.sub_board {
                self.sub_board = false;
                self.hide_sub_board_from_large_winrate = true;
            }
        } else if self.hide_sub_board_from_large_winrate && !self.sub_board {
            self.sub_board = true;
            self.hide_sub_board_from_large_winrate = false;
        }
    }
}

/// 布局定义 (GLOSSARY.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct LayoutDefinition {
    pub format: Format,
    #[serde(default)]
    pub panels: LayoutPanels,
    /// The 排列 for this format; none lays the format out as it is. A stored one this version
    /// cannot read reads as none.
    #[serde(default, deserialize_with = "readable_arrangement")]
    pub arrangement: Option<PanelArrangement>,
    /// The board position and Java's shares.
    #[serde(default)]
    pub sizes: PanelSizes,
}

impl LayoutDefinition {
    /// Sizes in range and an arrangement this format can use: the rule every committed definition
    /// meets.
    pub fn is_valid(&self) -> bool {
        self.sizes.is_valid() && self.arrangement.as_ref().is_none_or(|a| a.is_valid_for(self.format))
    }
}

fn readable_arrangement<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<PanelArrangement>, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(d)?).ok())
}

impl PanelArrangement {
    /// The one rule every arrangement goes through: each of the format's arrangeable panels
    /// exactly once over its 停靠栏 (hidden ones keep their place too), none in a column the format
    /// does not have, every weight finite and above zero; a column may be empty. 双引擎 takes none.
    pub fn is_valid_for(&self, format: Format) -> bool {
        let Some(([left, right], panels)) = format.docks() else { return false };
        let placed = || self.left.iter().chain(&self.right);
        (left || self.left.is_empty())
            && (right || self.right.is_empty())
            && placed().count() == panels.len()
            && panels.iter().all(|p| placed().any(|a| a.panel == *p))
            && placed().all(|a| a.weight.is_finite() && a.weight > 0.0)
    }
}

/// A layout's stable identity: a built-in layout by its format, a custom layout by an id that
/// stays with it through renaming and reordering and is never given to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum LayoutId {
    BuiltIn(Format),
    Custom(u64),
}

impl Default for LayoutId {
    fn default() -> Self {
        Self::BuiltIn(Format::Default)
    }
}

/// 自定义布局 (GLOSSARY.md). Window placements are physical outer-window bounds, as Java's
/// `setBounds`; they change only when the user records them, never when a window is moved.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct CustomLayout {
    pub id: u64,
    pub name: String,
    pub definition: LayoutDefinition,
    /// 应用时恢复窗口位置: applying the layout puts the windows back where they were recorded.
    pub restore_window: bool,
    pub window: Option<WindowPlacement>,
    pub float_main_window: Option<WindowPlacement>,
    pub float_sub_window: Option<WindowPlacement>,
}

/// Every layout and the one the workbench is in, as stored in the settings file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layouts {
    /// The built-in layouts changed from their initial definition, one per format at most.
    pub built_in: Vec<LayoutDefinition>,
    /// In the user's order.
    pub custom: Vec<CustomLayout>,
    pub current: LayoutId,
    /// The id the next new custom layout gets: ids are never given twice.
    pub next_custom_id: u64,
}

/// What a write of the whole list (布局设置's 保存设置) gives: the built-in definitions (any of them;
/// an unchanged one may be left out), the custom layouts in order, and the layout to apply. A
/// custom layout not in the list now is new; its id is at least the view's `next_custom_id`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct LayoutsDraft {
    pub built_in: Vec<LayoutDefinition>,
    pub custom: Vec<CustomLayout>,
    pub selected: LayoutId,
    /// 浮动主棋盘's window was closed while the dialog previewed: the save also turns the
    /// window-wide 浮动主棋盘(保留原棋盘) off, unless the layout it applies is 浮动棋盘 (whose board
    /// that window is).
    pub close_float_main: bool,
}

/// A built-in layout in the settings projection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct BuiltInLayoutView {
    pub format: Format,
    pub definition: LayoutDefinition,
    pub initial: LayoutDefinition,
    /// 已修改: the definition is not the initial one.
    pub modified: bool,
}

/// The layouts in the settings projection: enough to draft any change without applying a layout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct LayoutsView {
    pub current: LayoutId,
    /// The current layout's definition.
    pub definition: LayoutDefinition,
    /// In the order of [`Format::ALL`].
    pub built_in: Vec<BuiltInLayoutView>,
    pub custom: Vec<CustomLayout>,
    pub next_custom_id: u64,
}

impl Layouts {
    /// The definition of `id`, none for a custom layout that is not in the list.
    pub fn definition(&self, id: LayoutId) -> Option<Cow<'_, LayoutDefinition>> {
        match id {
            LayoutId::BuiltIn(format) => Some(
                self.built_in.iter().find(|d| d.format == format).map_or_else(|| Cow::Owned(format.initial()), Cow::Borrowed),
            ),
            LayoutId::Custom(id) => self.custom.iter().find(|c| c.id == id).map(|c| Cow::Borrowed(&c.definition)),
        }
    }

    /// The definition the workbench shows.
    pub fn current(&self) -> Cow<'_, LayoutDefinition> {
        self.definition(self.current).unwrap_or_else(|| Cow::Owned(Format::Default.initial()))
    }

    pub fn custom_layout(&self, id: LayoutId) -> Option<&CustomLayout> {
        match id {
            LayoutId::Custom(id) => self.custom.iter().find(|c| c.id == id),
            LayoutId::BuiltIn(_) => None,
        }
    }

    /// Replaces the definition of `id` (an existing layout; a built-in one keeps its format). A
    /// built-in layout stores only a definition that differs from its initial one.
    pub(crate) fn set(&mut self, id: LayoutId, definition: LayoutDefinition) {
        match id {
            LayoutId::BuiltIn(format) => {
                debug_assert_eq!(definition.format, format);
                let initial = definition == format.initial();
                match self.built_in.iter().position(|d| d.format == format) {
                    Some(i) if initial => {
                        self.built_in.remove(i);
                    }
                    Some(i) => self.built_in[i] = definition,
                    None if initial => {}
                    None => self.built_in.push(definition),
                }
            }
            LayoutId::Custom(id) => {
                if let Some(c) = self.custom.iter_mut().find(|c| c.id == id) {
                    c.definition = definition;
                }
            }
        }
    }

    /// A new custom layout named `name` with `definition` at the end of the list, without
    /// recorded windows: its id.
    pub(crate) fn add(&mut self, name: String, definition: LayoutDefinition) -> LayoutId {
        let id = self.next_custom_id.max(1);
        self.next_custom_id = id + 1;
        self.custom.push(CustomLayout { id, name, definition, restore_window: false, window: None, float_main_window: None, float_sub_window: None });
        LayoutId::Custom(id)
    }

    /// The layouts read from the settings file made usable: definitions that break the rules lose
    /// what breaks them (an arrangement that does not fit the format, sizes out of range), a
    /// built-in definition is kept once and only when changed, custom ids are unique and below
    /// the next id, and the current layout exists (else 默认).
    pub(crate) fn normalized(self) -> Self {
        fn usable(mut d: LayoutDefinition) -> LayoutDefinition {
            if !d.sizes.is_valid() {
                d.sizes = PanelSizes::default();
            }
            if d.arrangement.as_ref().is_some_and(|a| !a.is_valid_for(d.format)) {
                d.arrangement = None;
            }
            d
        }
        let mut out = Layouts { built_in: Vec::new(), custom: Vec::new(), current: self.current, next_custom_id: self.next_custom_id.max(1) };
        for d in self.built_in {
            if !out.built_in.iter().any(|b| b.format == d.format) {
                out.set(LayoutId::BuiltIn(d.format), usable(d));
            }
        }
        for mut c in self.custom {
            if c.id == 0 || out.custom.iter().any(|o| o.id == c.id) {
                continue;
            }
            c.definition = usable(c.definition);
            out.next_custom_id = out.next_custom_id.max(c.id + 1);
            out.custom.push(c);
        }
        if out.definition(out.current).is_none() {
            out.current = LayoutId::default();
        }
        out
    }

    /// The list a [`LayoutsDraft`] gives, or what is wrong with it.
    pub(crate) fn from_draft(&self, draft: LayoutsDraft) -> Result<Layouts, &'static str> {
        let mut next = Layouts { built_in: Vec::new(), custom: Vec::new(), current: draft.selected, next_custom_id: self.next_custom_id };
        let mut given: Vec<Format> = Vec::new();
        for d in draft.built_in {
            if given.contains(&d.format) {
                return Err("a built-in layout is given twice");
            }
            if !d.is_valid() {
                return Err("layout definition");
            }
            given.push(d.format);
            next.set(LayoutId::BuiltIn(d.format), d);
        }
        for c in draft.custom {
            if next.custom.iter().any(|o| o.id == c.id) {
                return Err("a custom layout id is given twice");
            }
            if c.id == 0 || (c.id < self.next_custom_id && !self.custom.iter().any(|o| o.id == c.id)) {
                return Err("a new custom layout needs an unused id");
            }
            if c.name.trim().is_empty() {
                return Err("a custom layout needs a name");
            }
            if !c.definition.is_valid() {
                return Err("layout definition");
            }
            next.next_custom_id = next.next_custom_id.max(c.id + 1);
            next.custom.push(c);
        }
        if next.definition(next.current).is_none() {
            return Err("the selected layout is not in the list");
        }
        Ok(next)
    }

    pub fn view(&self) -> LayoutsView {
        LayoutsView {
            current: self.current,
            definition: self.current().into_owned(),
            built_in: Format::ALL
                .iter()
                .map(|&format| {
                    let initial = format.initial();
                    let definition = self.definition(LayoutId::BuiltIn(format)).map_or_else(|| initial.clone(), Cow::into_owned);
                    BuiltInLayoutView { format, modified: definition != initial, definition, initial }
                })
                .collect(),
            custom: self.custom.clone(),
            next_custom_id: self.next_custom_id.max(1),
        }
    }
}

/// Makes `id` the current layout in `config`, as applying it does: 浮动棋盘's board is the floating
/// main board's window, which opens; a custom layout that restores its windows has its floating
/// boards open where it recorded them (`persisted`). The main window itself is placed by the shell.
pub(crate) fn enter(config: &mut Config, persisted: &mut Persisted, id: LayoutId) {
    let Some((float_main, float_sub)) = config.layouts.definition(id).map(|d| (d.format == Format::FloatBoard, d.panels.float_sub_board)) else { return };
    if float_main {
        config.panels.showing_independent_main = true;
    }
    if let Some(c) = config.layouts.custom_layout(id).filter(|c| c.restore_window) {
        if let (true, Some(p)) = (float_main, c.float_main_window) {
            persisted.independent_main_board = Some(p);
        }
        if let (true, Some(p)) = (float_sub, c.float_sub_window) {
            persisted.independent_sub_board = Some(p);
        }
    }
    config.layouts.current = id;
}

/// The name a 自定义布局 slot (1 or 2) of earlier versions or of Java gets as a custom layout, in
/// the interface language: Java's 自定义布局 menu text and the slot number.
pub(crate) fn slot_name(language: Language, slot: usize) -> String {
    let text = match language {
        Language::ZhTw => "自定義佈局",
        Language::EnUs => "Custom layout",
        Language::JaJp => "個別設定",
        Language::KoKr => "맞춤 설정",
        Language::ThTh => "เค้าโครงที่กำหนดเอง",
        Language::System | Language::ZhCn => "自定义布局",
    };
    format!("{text} {slot}")
}

// ---------------------------------------------------------------- earlier versions and Java

/// The fixed layout of earlier versions (`ui.extraMode`) and of Java (`ui.extra-mode`); 经典 was
/// 默认 with the classic flag.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub(crate) enum LegacyMode {
    #[default]
    Normal,
    DoubleEngine,
    FourSub,
    Thinking,
    Min,
    FloatBoard,
}

impl LegacyMode {
    pub(crate) fn format(self, classic: bool) -> Format {
        match self {
            Self::Normal if classic => Format::Classic,
            Self::Normal => Format::Default,
            Self::DoubleEngine => Format::DoubleEngine,
            Self::FourSub => Format::FourSub,
            Self::Thinking => Format::Thinking,
            Self::Min => Format::Min,
            Self::FloatBoard => Format::FloatBoard,
        }
    }
}

/// The workbench panel flags of earlier versions' `panels` and of Java's `ui` keys
/// (Config.java:1609-1613,1677-1683,1828,1939,1981), with their defaults. The window-wide ones
/// stay in `PanelSettings` under the same names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct LegacyPanels {
    pub classic_mode: bool,
    pub showing_independent_main: bool,
    pub showing_independent_sub: bool,
    pub show_sub_board: bool,
    pub show_winrate_graph: bool,
    pub large_winrate_graph: bool,
    pub show_comment: bool,
    pub show_variation_graph: bool,
    pub show_list_pane: bool,
    pub show_captured: bool,
    pub show_status: bool,
    pub large_sub_board: bool,
    pub hide_sub_board_from_large_winrate: bool,
}

impl Default for LegacyPanels {
    fn default() -> Self {
        Self::of(&LayoutPanels::default(), Format::Default, false)
    }
}

impl LegacyPanels {
    /// The flags as a layout of `format` shows them: the classic flag hid the status lines in every
    /// mode (`showStatus && !classicMode`), 四方图 / 双引擎 the comment, without changing the stored
    /// flags (Config.java:1609, 3907-3912).
    pub(crate) fn layout_panels(&self, format: Format) -> LayoutPanels {
        LayoutPanels {
            sub_board: self.show_sub_board,
            winrate_graph: self.show_winrate_graph,
            comment: self.show_comment && !matches!(format, Format::FourSub | Format::DoubleEngine),
            variation_graph: self.show_variation_graph,
            list: self.show_list_pane,
            captured: self.show_captured,
            status: self.show_status && !self.classic_mode,
            large_sub_board: self.large_sub_board,
            large_winrate_graph: self.large_winrate_graph,
            float_sub_board: self.showing_independent_sub,
            hide_sub_board_from_large_winrate: self.hide_sub_board_from_large_winrate,
        }
    }

    /// The flags of a layout of `format` showing `panels`, with the floating main board `float_main`.
    pub(crate) fn of(panels: &LayoutPanels, format: Format, float_main: bool) -> Self {
        Self {
            classic_mode: format == Format::Classic,
            showing_independent_main: float_main,
            showing_independent_sub: panels.float_sub_board,
            show_sub_board: panels.sub_board,
            show_winrate_graph: panels.winrate_graph,
            large_winrate_graph: panels.large_winrate_graph,
            show_comment: panels.comment,
            show_variation_graph: panels.variation_graph,
            show_list_pane: panels.list,
            show_captured: panels.captured,
            show_status: panels.status,
            large_sub_board: panels.large_sub_board,
            hide_sub_board_from_large_winrate: panels.hide_sub_board_from_large_winrate,
        }
    }
}

/// A 自定义布局 slot of earlier versions (`customLayouts`) or of Java (`ui.custom-layout-N`): the
/// snapshot Java's `Config.loadCustomLayout` applies, 默认 or (with the floating main board)
/// 浮动棋盘 with the panel flags and the board position, and the windows' bounds.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(crate) struct LegacySlot {
    pub panels: LegacyPanels,
    pub board_position_proportion: u8,
    pub window: Option<WindowPlacement>,
    pub independent_main: Option<WindowPlacement>,
    pub independent_sub: Option<WindowPlacement>,
    /// Earlier versions kept the 排列 committed when the slot was saved; one this version cannot
    /// use, or none (saved before slots kept it), is none.
    #[serde(default, deserialize_with = "readable_arrangement")]
    pub panel_arrangement: Option<PanelArrangement>,
}

impl LegacySlot {
    /// The slot as a custom layout: its 排列 as it was (one this version cannot use read as none)
    /// and 应用时恢复窗口位置 on, as Java applies a slot's windows.
    pub(crate) fn custom(self, id: u64, name: String) -> CustomLayout {
        let format = if self.panels.showing_independent_main { Format::FloatBoard } else { Format::Default };
        let panels = LegacyPanels { classic_mode: false, ..self.panels };
        let definition = LayoutDefinition {
            format,
            panels: panels.layout_panels(format),
            arrangement: self.panel_arrangement.filter(|a| a.is_valid_for(format)),
            sizes: PanelSizes { board_position_proportion: self.board_position_proportion.min(8), ..PanelSizes::default() },
        };
        CustomLayout {
            id,
            name,
            definition,
            restore_window: true,
            window: self.window,
            float_main_window: self.independent_main,
            float_sub_window: self.independent_sub,
        }
    }
}

/// What the settings file of an earlier version says about the layout, read from its JSON
/// leniently: a part this version cannot read is its default.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LegacyConfig {
    pub mode: LegacyMode,
    pub panels: LegacyPanels,
    pub slots: [Option<LegacySlot>; 2],
}

impl LegacyConfig {
    /// None when the file already holds the layouts (`layouts`).
    pub(crate) fn read(config: &Value) -> Option<Self> {
        if config.get("layouts").is_some() {
            return None;
        }
        let part = |value: Option<&Value>| value.cloned().unwrap_or(Value::Null);
        let slots = part(config.get("customLayouts"));
        let slot = |i: usize| slots.get(i).and_then(|s| serde_json::from_value(s.clone()).ok());
        Some(Self {
            mode: serde_json::from_value(part(config.get("ui").and_then(|u| u.get("extraMode")))).unwrap_or_default(),
            panels: serde_json::from_value(part(config.get("panels"))).unwrap_or_default(),
            slots: [slot(0), slot(1)],
        })
    }
}

/// What `persist.json` of an earlier version kept of the layout: the sizes and the one 排列.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct LegacyPersist {
    pub panel_sizes: PanelSizes,
    #[serde(deserialize_with = "readable_arrangement")]
    pub panel_arrangement: Option<PanelArrangement>,
}

impl LegacyPersist {
    /// The persist file at `path` when an earlier version wrote its layout state there (this
    /// version's never holds it), read leniently as [`crate::settings::load_json`] reads.
    pub(crate) fn load(path: &std::path::Path) -> Option<Self> {
        let raw: Value = crate::settings::load_json(path);
        if raw.get("panelSizes").is_none() && raw.get("panelArrangement").is_none() {
            return None;
        }
        Some(serde_json::from_value(raw).unwrap_or_default())
    }
}

/// The layouts of an earlier version's settings: its state at the time goes into the built-in
/// layout of that format, which becomes the current one; its one 排列 goes to 默认 and 精简 (the
/// only formats it applied in by itself); its two slots become the first custom layouts, named
/// [`slot_name`]. The workbench then shows what it showed before, except that 经典 lays out its
/// own format without the 排列.
pub(crate) fn migrate(config: LegacyConfig, persist: LegacyPersist, language: Language) -> Layouts {
    let format = config.mode.format(config.panels.classic_mode);
    let arrangement = persist.panel_arrangement.filter(|a| a.is_valid_for(Format::Default));
    let mut layouts = Layouts::default();
    for f in [Format::Default, Format::Min] {
        layouts.set(LayoutId::BuiltIn(f), LayoutDefinition { arrangement: arrangement.clone(), ..f.initial() });
    }
    let current = LayoutDefinition {
        format,
        panels: config.panels.layout_panels(format),
        arrangement: arrangement.filter(|_| matches!(format, Format::Default | Format::Min)),
        sizes: if persist.panel_sizes.is_valid() { persist.panel_sizes } else { PanelSizes::default() },
    };
    layouts.set(LayoutId::BuiltIn(format), current);
    layouts.current = LayoutId::BuiltIn(format);
    layouts.next_custom_id = 1;
    for (i, slot) in config.slots.into_iter().enumerate() {
        if let Some(slot) = slot {
            let id = layouts.next_custom_id;
            layouts.next_custom_id += 1;
            layouts.custom.push(slot.custom(id, slot_name(language, i + 1)));
        }
    }
    layouts
}
