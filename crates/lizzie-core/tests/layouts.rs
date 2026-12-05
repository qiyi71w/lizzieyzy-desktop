//! 布局 (ADR 0002): the built-in and custom layouts through the workbench's commands, the settings
//! projection and the settings file. Every workbench change goes into the current layout and only
//! there; applying a layout shows its definition as it was left.
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::layout::{Format, LayoutDefinition, LayoutId, LayoutPanels, LayoutsDraft};
use lizzie_core::settings::{ArrangeablePanel as P, ArrangedPanel, BottomToolbar, IndependentBoard, PanelArrangement, PanelSizes, Storage, WindowPlacement, WorkbenchPanel};
use lizzie_core::workbench::Workbench;
use serde_json::Value;
use std::path::Path;

struct NoEngines;
impl Launcher for NoEngines {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        Err(std::io::Error::other("no engines in layout tests"))
    }
}
fn storage(dir: &Path) -> Storage {
    Storage::in_dirs(&dir.join("config"), &dir.join("data"))
}
fn workbench(dir: &Path) -> Workbench {
    Workbench::new(storage(dir), Some("zh-CN"), Box::new(NoEngines), Vec::new())
}
fn definition(wb: &mut Workbench) -> LayoutDefinition {
    wb.view(false).settings.layouts.definition
}
fn current(wb: &mut Workbench) -> LayoutId {
    wb.view(false).settings.layouts.current
}
fn built_in(format: Format) -> LayoutId {
    LayoutId::BuiltIn(format)
}
fn column(panels: &[(P, f64)]) -> Vec<ArrangedPanel> {
    panels.iter().map(|&(panel, weight)| ArrangedPanel { panel, weight }).collect()
}
/// 胜率 on top of the left column, 选点列表 moved into it (默认, 精简, 浮动棋盘).
fn beside() -> PanelArrangement {
    PanelArrangement {
        left: column(&[(P::Winrate, 2.0), (P::Captured, 1.0), (P::CandidateList, 1.5), (P::SubBoard, 3.0)]),
        right: column(&[(P::VariationGraph, 1.0), (P::Comment, 0.75)]),
    }
}
fn json(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}
/// Any write of `file` fails while a directory takes its place; gives back what it held.
fn block(file: &Path) -> Option<Vec<u8>> {
    let saved = std::fs::read(file).ok();
    let _ = std::fs::remove_file(file);
    std::fs::create_dir_all(file).unwrap();
    saved
}
fn unblock(file: &Path, saved: Option<Vec<u8>>) {
    std::fs::remove_dir(file).unwrap();
    if let Some(bytes) = saved {
        std::fs::write(file, bytes).unwrap();
    }
}
fn placement(x: i32, y: i32) -> WindowPlacement {
    WindowPlacement { x, y, width: 1200, height: 800, maximized: false }
}

// ---------------------------------------------------------------- built-in layouts

/// Unchanged, each built-in layout shows Java's entry values (LizzieFrame.java:3284-3535,
/// classicMode, 浮动双棋盘), the default sizes and no arrangement.
#[test]
fn unchanged_built_in_layouts_show_the_java_entry_values() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    assert_eq!(current(&mut wb), built_in(Format::Default));
    let all = LayoutPanels::default();
    for format in Format::ALL {
        wb.apply_layout(built_in(format)).unwrap();
        let d = definition(&mut wb);
        assert_eq!((d.format, d.arrangement.clone(), d.sizes), (format, None, PanelSizes::default()), "{format:?}");
        let expected = match format {
            Format::Default => all,
            Format::Classic => LayoutPanels { variation_graph: false, large_sub_board: true, comment: false, status: false, ..all },
            Format::Min => LayoutPanels { sub_board: false, comment: false, captured: false, variation_graph: false, winrate_graph: false, list: false, ..all },
            Format::DoubleEngine => LayoutPanels { sub_board: false, comment: false, captured: false, variation_graph: false, winrate_graph: false, ..all },
            Format::Thinking => LayoutPanels { comment: false, large_sub_board: true, ..all },
            Format::FourSub => LayoutPanels { comment: false, ..all },
            Format::FloatBoard => LayoutPanels { sub_board: false, float_sub_board: true, ..all },
        };
        assert_eq!(d.panels, expected, "{format:?}");
        let view = wb.view(false).settings.layouts;
        let entry = view.built_in.iter().find(|b| b.format == format).unwrap();
        assert_eq!((&entry.definition, &entry.initial, entry.modified), (&d, &d, false));
    }
    assert!(wb.view(false).settings.panels.showing_independent_main, "浮动棋盘's board is the floating window");
    assert_eq!(wb.view(false).settings.layouts.built_in.iter().map(|b| b.format).collect::<Vec<_>>(), Format::ALL);
    // Nothing was changed: the settings file keeps no built-in definition.
    assert_eq!(json(&storage(dir.path()).config_file)["layouts"]["built_in"], serde_json::json!([]));
}

/// A changed built-in layout keeps its change when entered again and after a restart, is marked
/// modified, and 恢复初始设置 gives its initial definition back.
#[test]
fn a_changed_built_in_layout_is_kept_marked_and_restorable() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.apply_layout(built_in(Format::Thinking)).unwrap();
    // 思考's comment limit is only its initial definition: the comment can be shown with the list.
    assert!(wb.toggle_panel(WorkbenchPanel::Comment).unwrap());
    let changed = definition(&mut wb);
    assert!(changed.panels.comment && changed.panels.list);
    wb.apply_layout(built_in(Format::Default)).unwrap();
    wb.apply_layout(built_in(Format::Thinking)).unwrap();
    assert_eq!(definition(&mut wb), changed, "entering again keeps the change");
    drop(wb);
    let mut wb = workbench(dir.path());
    assert_eq!((current(&mut wb), definition(&mut wb)), (built_in(Format::Thinking), changed.clone()));
    let modified = |wb: &mut Workbench, format: Format| wb.view(false).settings.layouts.built_in.iter().find(|b| b.format == format).unwrap().modified;
    assert!(modified(&mut wb, Format::Thinking) && !modified(&mut wb, Format::Default));
    // 四方图 too.
    wb.apply_layout(built_in(Format::FourSub)).unwrap();
    assert!(wb.toggle_panel(WorkbenchPanel::Comment).unwrap());
    assert!(definition(&mut wb).panels.comment);

    assert!(wb.restore_built_in_layout(Format::Thinking).unwrap());
    assert!(!modified(&mut wb, Format::Thinking));
    assert_eq!(current(&mut wb), built_in(Format::FourSub), "restoring another layout does not apply it");
    wb.apply_layout(built_in(Format::Thinking)).unwrap();
    assert_eq!(definition(&mut wb), Format::Thinking.initial());
    assert!(!wb.restore_built_in_layout(Format::Thinking).unwrap(), "already initial");
}

// ---------------------------------------------------------------- unified write-back

/// Every kind of workbench change goes into the current layout and only there: applying another
/// layout and coming back shows it as it was left; the other layout is untouched.
#[test]
fn every_workbench_change_goes_into_the_current_layout_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let custom = match wb.save_layout_as("复盘".into(), Format::Default.initial(), true).unwrap() {
        true => current(&mut wb),
        false => unreachable!("a new layout is a change"),
    };
    let untouched = |wb: &mut Workbench| {
        wb.apply_layout(built_in(Format::Default)).unwrap();
        let d = definition(wb);
        assert_eq!(d, Format::Default.initial(), "默认 is untouched");
        wb.apply_layout(custom).unwrap();
    };
    wb.toggle_panel(WorkbenchPanel::SubBoard).unwrap();
    wb.toggle_panel(WorkbenchPanel::LargeWinrateGraph).unwrap();
    wb.toggle_panel(WorkbenchPanel::Status).unwrap();
    wb.nudge_board_position(2).unwrap();
    wb.toggle_independent_board(IndependentBoard::Sub).unwrap();
    let expected = definition(&mut wb);
    assert!(!expected.panels.sub_board && expected.panels.large_winrate_graph && !expected.panels.status && expected.panels.float_sub_board);
    assert_eq!(expected.sizes.board_position_proportion, 6);
    untouched(&mut wb);
    assert_eq!(definition(&mut wb), expected);

    let sizes = PanelSizes { leftover_left_share: Some(0.3), board_position_proportion: 2, comment_height_share: Some(0.6), variation_graph_share: Some(0.8) };
    wb.set_panel_sizes(sizes).unwrap();
    wb.set_panel_arrangement(Some(beside())).unwrap();
    untouched(&mut wb);
    let d = definition(&mut wb);
    assert_eq!((d.sizes, d.arrangement), (sizes, Some(beside())));

    // 恢复默认面板尺寸: the default sizes and default weights, columns and order kept.
    wb.restore_default_panel_sizes().unwrap();
    untouched(&mut wb);
    let d = definition(&mut wb);
    assert_eq!(d.sizes, PanelSizes::default());
    let a = d.arrangement.unwrap();
    assert_eq!(a.left.iter().map(|e| e.panel).collect::<Vec<_>>(), [P::Winrate, P::Captured, P::CandidateList, P::SubBoard]);
    assert_eq!(a.left.iter().chain(&a.right).map(|e| e.weight).collect::<Vec<_>>(), [323.0, 93.0, 191.0, 365.0, 191.0, 256.0]);

    // The window-wide settings are the same in every layout.
    wb.toggle_panel(WorkbenchPanel::AlwaysOnTop).unwrap();
    wb.set_bottom_toolbar(BottomToolbar::Hidden).unwrap();
    wb.apply_layout(built_in(Format::Default)).unwrap();
    let s = wb.view(false).settings;
    assert!(s.panels.always_on_top);
    assert_eq!(s.bottom_toolbar, BottomToolbar::Hidden);
}

/// The user's report: an arrangement edited in a custom layout does not show in 默认 (Alt+1),
/// and is still there on coming back (Alt+8); the board position does not leak either.
#[test]
fn an_arrangement_edited_in_a_custom_layout_stays_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.save_layout_as("我的".into(), Format::Default.initial(), true).unwrap();
    let mine = current(&mut wb);
    wb.set_panel_arrangement(Some(beside())).unwrap();
    wb.nudge_board_position(-3).unwrap();
    wb.apply_layout(built_in(Format::Default)).unwrap();
    let d = definition(&mut wb);
    assert_eq!((d.arrangement, d.sizes.board_position_proportion), (None, 4));
    wb.apply_layout(mine).unwrap();
    let d = definition(&mut wb);
    assert_eq!((d.arrangement, d.sizes.board_position_proportion), (Some(beside()), 1));
    drop(wb);
    let mut wb = workbench(dir.path());
    assert_eq!(definition(&mut wb).arrangement, Some(beside()));
}

/// A change that cannot be written leaves the view and the file as they were and says so.
#[test]
fn a_failed_settings_write_keeps_the_previous_layouts() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.set_panel_arrangement(Some(beside())).unwrap();
    let file = storage(dir.path()).config_file;
    let before = wb.view(false).settings.layouts;
    let saved = block(&file);
    assert!(wb.toggle_panel(WorkbenchPanel::Comment).is_err());
    assert!(wb.set_panel_sizes(PanelSizes { board_position_proportion: 1, ..PanelSizes::default() }).is_err());
    assert!(wb.set_panel_arrangement(None).is_err());
    assert!(wb.nudge_board_position(1).is_err());
    assert!(wb.restore_default_panel_sizes().is_err());
    assert!(wb.apply_layout(built_in(Format::Min)).is_err());
    assert!(wb.save_layout_as("x".into(), Format::Min.initial(), true).is_err());
    assert!(wb.restore_built_in_layout(Format::Default).is_err());
    assert_eq!(wb.view(false).settings.layouts, before);
    unblock(&file, saved);
    drop(wb);
    assert_eq!(workbench(dir.path()).view(false).settings.layouts, before);
}

/// Sizes and arrangements a layout cannot use are refused and change nothing.
#[test]
fn invalid_sizes_and_arrangements_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.set_panel_arrangement(Some(beside())).unwrap();
    let before = definition(&mut wb);
    for invalid in [PanelSizes { leftover_left_share: Some(f64::NAN), ..PanelSizes::default() },
        PanelSizes { comment_height_share: Some(1.1), ..PanelSizes::default() },
        PanelSizes { board_position_proportion: 9, ..PanelSizes::default() }] {
        assert!(wb.set_panel_sizes(invalid).is_err());
    }
    let with = |change: &dyn Fn(&mut PanelArrangement)| {
        let mut a = beside();
        change(&mut a);
        a
    };
    for a in [
        with(&|a| a.right[1].panel = P::Captured),
        with(&|a| { a.right.pop(); }),
        with(&|a| a.right.push(ArrangedPanel { panel: P::Comment, weight: 1.0 })),
        with(&|a| a.left[0].panel = P::WinrateBar),
        with(&|a| a.left[0].weight = f64::NAN),
        with(&|a| a.left[1].weight = 0.0),
        with(&|a| a.right[0].weight = -1.0),
    ] {
        assert!(wb.set_panel_arrangement(Some(a.clone())).is_err(), "{a:?}");
    }
    assert_eq!(definition(&mut wb), before);
    // A column may be empty.
    let all_right = PanelArrangement { left: Vec::new(), right: [beside().left, beside().right].concat() };
    assert!(wb.set_panel_arrangement(Some(all_right)).unwrap());
}

/// Each format's 停靠栏 and panels: 默认, 精简 and 浮动棋盘 two columns of six with 胜率 as one;
/// 经典 the left column, 思考 and 四方图 the right one, of five with the 胜率条 apart and no
/// win-rate graph; 双引擎 none.
#[test]
fn arrangement_rules_cover_every_format() {
    let classic = PanelArrangement { left: column(&[(P::Captured, 1.0), (P::WinrateBar, 1.0), (P::CandidateList, 1.0), (P::VariationGraph, 1.0), (P::Comment, 1.0)]), right: Vec::new() };
    let side = PanelArrangement { left: Vec::new(), right: classic.left.clone() };
    let cases = [
        (Format::Default, &beside(), true),
        (Format::Min, &beside(), true),
        (Format::FloatBoard, &beside(), true),
        (Format::Classic, &beside(), false),
        (Format::Classic, &classic, true),
        (Format::Classic, &side, false),
        (Format::Thinking, &side, true),
        (Format::FourSub, &side, true),
        (Format::Thinking, &classic, false),
        (Format::Default, &classic, false),
        (Format::DoubleEngine, &beside(), false),
        (Format::DoubleEngine, &side, false),
    ];
    for (format, a, valid) in cases {
        assert_eq!(a.is_valid_for(format), valid, "{format:?} {a:?}");
    }
    let with_graph = PanelArrangement { left: Vec::new(), right: [side.right.clone(), column(&[(P::Winrate, 1.0)])].concat() };
    assert!(!with_graph.is_valid_for(Format::Thinking), "the win-rate graph is not arranged in 思考");

    // Through the command, in the current layout's format.
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.apply_layout(built_in(Format::Classic)).unwrap();
    assert!(wb.set_panel_arrangement(Some(beside())).is_err());
    assert!(wb.set_panel_arrangement(Some(classic.clone())).unwrap());
    wb.apply_layout(built_in(Format::DoubleEngine)).unwrap();
    assert!(wb.set_panel_arrangement(Some(side)).is_err());
    wb.apply_layout(built_in(Format::Classic)).unwrap();
    assert_eq!(definition(&mut wb).arrangement, Some(classic));
}

/// Arrangement weights as the UI's JSON gives them come back from the projection and the settings
/// file as the same decimals.
#[test]
fn a_committed_arrangement_comes_back_with_the_exact_weights_the_ui_sent() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let sent = r#"{"type":"SetPanelArrangement","arrangement":{"left":[{"panel":"Captured","weight":93},{"panel":"Winrate","weight":200.66666666666723},{"panel":"Comment","weight":100.33333333333307}],"right":[{"panel":"SubBoard","weight":365},{"panel":"VariationGraph","weight":191},{"panel":"CandidateList","weight":191}]}}"#;
    let lizzie_core::api::Command::SetPanelArrangement { arrangement } = serde_json::from_str(sent).unwrap() else { panic!("not SetPanelArrangement") };
    assert!(wb.set_panel_arrangement(arrangement).unwrap());
    let published = serde_json::to_string(&definition(&mut wb).arrangement).unwrap();
    let stored = std::fs::read_to_string(storage(dir.path()).config_file).unwrap();
    for weights in [published, stored] {
        assert!(weights.contains("200.66666666666723") && weights.contains("100.33333333333307"), "{weights}");
    }
    let same = definition(&mut wb).arrangement;
    assert!(!wb.set_panel_arrangement(same).unwrap(), "unchanged writes nothing");
}

/// The window state file holds no layout state any more.
#[test]
fn the_persist_file_keeps_no_sizes_or_arrangement() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.set_panel_sizes(PanelSizes { board_position_proportion: 2, ..PanelSizes::default() }).unwrap();
    wb.set_panel_arrangement(Some(beside())).unwrap();
    wb.set_bottom_toolbar(BottomToolbar::Hidden).unwrap();
    let persist = json(&storage(dir.path()).persist_file);
    assert!(persist.get("panelSizes").is_none() && persist.get("panelArrangement").is_none(), "{persist}");
}

/// 重置界面位置: the window state file goes; the built-in layouts' sizes and arrangements go back
/// to initial, their panels and the custom layouts stay.
#[test]
fn resetting_the_interface_position_resets_only_the_built_in_sizes_and_arrangements() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let sizes = PanelSizes { board_position_proportion: 2, leftover_left_share: Some(0.25), ..PanelSizes::default() };
    wb.toggle_panel(WorkbenchPanel::Comment).unwrap();
    wb.set_panel_sizes(sizes).unwrap();
    wb.set_panel_arrangement(Some(beside())).unwrap();
    let mine = definition(&mut wb);
    wb.save_layout_as("我的".into(), mine, false).unwrap();
    wb.reset_ui_position().unwrap();
    assert!(!storage(dir.path()).persist_file.exists());
    let s = wb.view(false).settings.layouts;
    assert_eq!((s.definition.sizes, s.definition.arrangement.clone(), s.definition.panels.comment), (PanelSizes::default(), None, false));
    assert_eq!((s.custom[0].definition.sizes, s.custom[0].definition.arrangement.clone()), (sizes, Some(beside())));
    drop(wb);
    let d = definition(&mut workbench(dir.path()));
    assert_eq!((d.sizes, d.arrangement, d.panels.comment), (PanelSizes::default(), None, false));
}

/// 重置界面位置 whose settings write fails changes nothing: both files, the view and the later
/// window-state writes of the session stay as they were.
#[test]
fn a_failed_settings_write_during_a_reset_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.set_panel_sizes(PanelSizes { board_position_proportion: 2, ..PanelSizes::default() }).unwrap();
    wb.set_panel_arrangement(Some(beside())).unwrap();
    wb.set_bottom_toolbar(BottomToolbar::Hidden).unwrap();
    wb.set_replace_file_hint(false).unwrap();
    let files = storage(dir.path());
    let (config, persist) = (std::fs::read(&files.config_file).unwrap(), std::fs::read(&files.persist_file).unwrap());
    let before = wb.view(false).settings;
    let saved = block(&files.config_file);
    assert!(wb.reset_ui_position().is_err());
    unblock(&files.config_file, saved);
    assert_eq!(std::fs::read(&files.config_file).unwrap(), config);
    assert_eq!(std::fs::read(&files.persist_file).unwrap(), persist);
    assert_eq!(wb.view(false).settings, before);
    // The window state is still written as before the attempt.
    wb.set_bottom_toolbar(BottomToolbar::Simple).unwrap();
    assert_eq!(json(&files.persist_file)["bottomToolbar"], serde_json::json!("Simple"));
    wb.persist_ui(Some(placement(5, 6)), None, None).unwrap();
    assert_eq!(json(&files.persist_file)["window"]["x"], serde_json::json!(5));
    drop(wb);
    let s = workbench(dir.path()).view(false).settings;
    assert_eq!((s.layouts, s.bottom_toolbar), (before.layouts, BottomToolbar::Simple));
}

// ---------------------------------------------------------------- custom layouts

/// 另存为新布局 adds a layout at the end with restoring windows off, applied when asked; a name is
/// required; ids are never reused.
#[test]
fn saving_a_layout_as_a_new_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    assert!(wb.save_layout_as("  ".into(), Format::Default.initial(), true).is_err());
    let invalid = LayoutDefinition { arrangement: Some(beside()), ..Format::Classic.initial() };
    assert!(wb.save_layout_as("经典排列".into(), invalid, true).is_err());
    assert!(wb.view(false).settings.layouts.custom.is_empty());

    let thinking = LayoutDefinition { panels: LayoutPanels { comment: true, ..Format::Thinking.initial().panels }, ..Format::Thinking.initial() };
    assert!(wb.save_layout_as("研究".into(), thinking.clone(), false).unwrap());
    assert_eq!(current(&mut wb), built_in(Format::Default), "not applied");
    assert!(wb.save_layout_as("对局".into(), Format::Min.initial(), true).unwrap());
    let s = wb.view(false).settings.layouts;
    assert_eq!(s.custom.iter().map(|c| (c.name.as_str(), c.restore_window)).collect::<Vec<_>>(), [("研究", false), ("对局", false)]);
    let ids = [s.custom[0].id, s.custom[1].id];
    assert_ne!(ids[0], ids[1]);
    assert_eq!(s.current, LayoutId::Custom(ids[1]));
    assert_eq!(s.definition.format, Format::Min);
    wb.apply_layout(LayoutId::Custom(ids[0])).unwrap();
    assert_eq!(definition(&mut wb), thinking);
    assert!(wb.apply_layout(LayoutId::Custom(999)).is_err());
}

fn draft(wb: &mut Workbench, selected: LayoutId) -> LayoutsDraft {
    let s = wb.view(false).settings.layouts;
    LayoutsDraft { built_in: s.built_in.into_iter().map(|b| b.definition).collect(), custom: s.custom, selected, close_float_main: false }
}

/// 布局设置's 保存设置: the list, its order, names and definitions as one write, then the selected
/// layout applies; a draft that breaks the rules changes nothing.
#[test]
fn saving_the_layout_list_is_one_write_and_applies_the_selection() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.save_layout_as("A".into(), Format::Default.initial(), false).unwrap();
    wb.save_layout_as("B".into(), Format::FourSub.initial(), false).unwrap();
    let mut d = draft(&mut wb, built_in(Format::Default));
    let [a, b] = [d.custom[0].id, d.custom[1].id];
    d.custom.swap(0, 1);
    d.custom[0].name = "B2".into();
    d.custom[1].restore_window = true;
    d.custom[1].window = Some(placement(10, 20));
    let next = wb.view(false).settings.layouts.next_custom_id;
    d.custom.push(lizzie_core::layout::CustomLayout { id: next, name: "C".into(), definition: Format::DoubleEngine.initial(), restore_window: false, window: None, float_main_window: None, float_sub_window: None });
    d.built_in.iter_mut().find(|x| x.format == Format::Min).unwrap().panels.captured = true;
    d.selected = LayoutId::Custom(a);
    assert!(wb.save_layouts(d.clone()).unwrap());
    let s = wb.view(false).settings.layouts;
    assert_eq!(s.custom.iter().map(|c| (c.id, c.name.as_str())).collect::<Vec<_>>(), [(b, "B2"), (a, "A"), (next, "C")]);
    assert_eq!((s.current, s.custom[1].window), (LayoutId::Custom(a), Some(placement(10, 20))));
    assert!(s.built_in.iter().find(|x| x.format == Format::Min).unwrap().modified);

    // Broken drafts: a duplicate id, an empty name, an invalid definition, a selection not in the
    // list.
    let mut broken = Vec::new();
    let base = draft(&mut wb, LayoutId::Custom(a));
    let mut x = base.clone(); x.custom.push(x.custom[0].clone()); broken.push(x);
    let mut x = base.clone(); x.custom[0].name = " ".into(); broken.push(x);
    let mut x = base.clone(); x.custom[0].definition.sizes.board_position_proportion = 12; broken.push(x);
    let mut x = base.clone(); x.selected = LayoutId::Custom(12345); broken.push(x);
    let before = wb.view(false).settings.layouts;
    for x in broken {
        assert!(wb.save_layouts(x.clone()).is_err(), "{x:?}");
        assert_eq!(wb.view(false).settings.layouts, before);
    }

    // Deleting the current layout and selecting 默认.
    let mut x = draft(&mut wb, built_in(Format::Default));
    x.custom.retain(|c| c.id != a);
    wb.save_layouts(x).unwrap();
    let s = wb.view(false).settings.layouts;
    assert_eq!(s.current, built_in(Format::Default));
    assert_eq!(s.custom.len(), 2);
    // A layout brought back under a deleted layout's id is refused.
    let mut x = draft(&mut wb, built_in(Format::Default));
    x.custom.push(base.custom.iter().find(|c| c.id == a).unwrap().clone());
    let before = wb.view(false).settings.layouts;
    assert!(wb.save_layouts(x).is_err());
    assert_eq!(wb.view(false).settings.layouts, before);
    // A deleted layout's id is not given again.
    wb.save_layout_as("D".into(), Format::Default.initial(), false).unwrap();
    assert!(wb.view(false).settings.layouts.custom.iter().all(|c| c.id != a));
}

/// 浮动主棋盘 closed while 布局设置 previewed goes off with 保存设置, in the same write, unless the
/// layout the save applies is 浮动棋盘 (whose board that window is); a refused save leaves it on.
#[test]
fn the_floating_main_board_closed_in_the_preview_goes_off_with_the_save() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.toggle_independent_board(IndependentBoard::Main).unwrap();
    let mut d = draft(&mut wb, LayoutId::Custom(12345));
    d.close_float_main = true;
    assert!(wb.save_layouts(d).is_err());
    assert!(wb.view(false).settings.panels.showing_independent_main, "a refused save changes nothing");

    let mut d = draft(&mut wb, built_in(Format::FloatBoard));
    d.close_float_main = true;
    wb.save_layouts(d).unwrap();
    assert!(wb.view(false).settings.panels.showing_independent_main, "浮动棋盘 keeps its board");

    let mut d = draft(&mut wb, built_in(Format::Default));
    d.close_float_main = true;
    assert!(wb.save_layouts(d).unwrap());
    let again = workbench(dir.path()).view(false).settings;
    assert_eq!((again.layouts.current, again.panels.showing_independent_main), (built_in(Format::Default), false));
}

/// Applying a custom layout that restores its windows opens its floating boards where it recorded
/// them; one that does not leaves them.
#[test]
fn a_custom_layout_restores_its_floating_boards_only_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let float = LayoutDefinition { panels: LayoutPanels { float_sub_board: true, ..Format::FloatBoard.initial().panels }, ..Format::FloatBoard.initial() };
    wb.save_layout_as("浮动".into(), float, false).unwrap();
    let mut d = draft(&mut wb, built_in(Format::Default));
    let id = d.custom[0].id;
    d.custom[0].float_main_window = Some(placement(100, 100));
    d.custom[0].float_sub_window = Some(placement(200, 200));
    wb.save_layouts(d.clone()).unwrap();
    wb.apply_layout(LayoutId::Custom(id)).unwrap();
    let s = wb.view(false).settings;
    assert_eq!((s.independent_main_board, s.independent_sub_board), (None, None), "restoring is off");
    assert!(s.panels.showing_independent_main);

    d.custom[0].restore_window = true;
    d.selected = built_in(Format::Default);
    wb.save_layouts(d).unwrap();
    wb.apply_layout(LayoutId::Custom(id)).unwrap();
    let s = wb.view(false).settings;
    assert_eq!((s.independent_main_board, s.independent_sub_board), (Some(placement(100, 100)), Some(placement(200, 200))));
    // Moving a window does not change the record.
    wb.record_independent_board(IndependentBoard::Main, Some(placement(5, 5))).unwrap();
    assert_eq!(wb.view(false).settings.layouts.custom[0].float_main_window, Some(placement(100, 100)));
}

// ---------------------------------------------------------------- 浮动棋盘模式's items

/// From a custom layout of another format, each item once: 浮动主棋盘 applies 浮动棋盘 with Java's
/// values written into it and the floating sub board closed; 浮动小棋盘 and 额外浮动棋盘 apply 默认
/// first (`defaultMode`) and write into it; the custom layout is left as it was.
#[test]
fn the_float_board_items_follow_java_on_the_layouts() {
    use lizzie_core::api::FloatBoardModeItem as Item;
    for item in [Item::MainBoard, Item::SubBoard, Item::ExtraBoard] {
        let dir = tempfile::tempdir().unwrap();
        let mut wb = workbench(dir.path());
        let thinking = LayoutDefinition { panels: LayoutPanels { comment: true, float_sub_board: true, ..Format::Thinking.initial().panels }, ..Format::Thinking.initial() };
        wb.save_layout_as("研究".into(), thinking.clone(), true).unwrap();
        let start = current(&mut wb);
        wb.choose_float_board_mode(item).unwrap();
        let s = wb.view(false).settings;
        let p = s.layouts.definition.panels;
        match item {
            Item::MainBoard => {
                assert_eq!(s.layouts.current, built_in(Format::FloatBoard));
                assert!(p.sub_board && !p.float_sub_board && p.comment && p.list && p.winrate_graph && p.captured && p.variation_graph);
                assert!(s.panels.showing_independent_main);
            }
            Item::SubBoard => {
                assert_eq!(s.layouts.current, built_in(Format::Default));
                // 默认's in-frame sub board (shown) is turned over, its floating sub board opened.
                assert!(!p.sub_board && p.float_sub_board && !s.panels.showing_independent_main);
            }
            Item::ExtraBoard => {
                assert_eq!(s.layouts.current, built_in(Format::Default));
                assert!(p.sub_board && p.float_sub_board && s.panels.showing_independent_main);
            }
        }
        let entry = s.layouts.built_in.iter().find(|b| b.format == s.layouts.definition.format).unwrap();
        assert_eq!(entry.definition, s.layouts.definition, "{item:?} wrote into the layout it ended in");
        wb.apply_layout(start).unwrap();
        assert_eq!(definition(&mut wb), thinking, "{item:?} left the custom layout");
    }
}

/// Closing 浮动棋盘's board goes back to 默认; closing its floating sub board shows the sub board
/// in the frame, in 浮动棋盘.
#[test]
fn closing_the_floating_boards_follows_java() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.apply_layout(built_in(Format::FloatBoard)).unwrap();
    wb.close_independent_board(IndependentBoard::Sub).unwrap();
    let s = wb.view(false).settings;
    assert_eq!(s.layouts.current, built_in(Format::FloatBoard));
    assert!(s.layouts.definition.panels.sub_board && !s.layouts.definition.panels.float_sub_board);
    wb.close_independent_board(IndependentBoard::Main).unwrap();
    let s = wb.view(false).settings;
    assert_eq!(s.layouts.current, built_in(Format::Default));
    assert!(!s.panels.showing_independent_main);
    // Alt+Q in 浮动棋盘 returns to 默认 with the window kept.
    wb.apply_layout(built_in(Format::FloatBoard)).unwrap();
    wb.toggle_independent_board(IndependentBoard::Main).unwrap();
    let s = wb.view(false).settings;
    assert_eq!(s.layouts.current, built_in(Format::Default));
    assert!(s.panels.showing_independent_main);
}

// ---------------------------------------------------------------- upgrade

/// Settings of an earlier version: its mode and panels in config.json, its sizes and one 排列 in
/// persist.json, its two slots in config.json.
fn old_files(dir: &Path, config: Value, persist: Option<Value>) {
    let s = storage(dir);
    std::fs::create_dir_all(s.config_file.parent().unwrap()).unwrap();
    std::fs::write(&s.config_file, config.to_string()).unwrap();
    if let Some(p) = persist {
        std::fs::create_dir_all(s.persist_file.parent().unwrap()).unwrap();
        std::fs::write(&s.persist_file, p.to_string()).unwrap();
    }
}
fn old_panels(classic: bool, large_sub: bool) -> Value {
    serde_json::json!({ "classicMode": classic, "showSubBoard": true, "showWinrateGraph": true, "showComment": false, "showVariationGraph": true,
        "showListPane": true, "showCaptured": true, "showStatus": true, "largeSubBoard": large_sub, "alwaysOnTop": true })
}
fn old_slot(arrangement: Option<&PanelArrangement>, float: bool, position: u8) -> Value {
    serde_json::json!({ "panels": { "showSubBoard": !float, "showComment": true, "showingIndependentMain": float, "showStatus": false },
        "board_position_proportion": position, "window": placement(30, 40), "independent_main": float.then(|| placement(50, 60)), "independent_sub": null,
        "panel_arrangement": arrangement })
}
fn old_sizes() -> Value {
    serde_json::json!({ "leftoverLeftShare": 0.3, "boardPositionProportion": 2, "commentHeightShare": 0.6, "variationGraphShare": null })
}

/// The global 排列 and two slots with arrangements: the current layout is what showed before,
/// 默认 and 精简 get the 排列, the slots are the first two custom layouts restoring their windows.
#[test]
fn an_upgrade_keeps_what_showed_and_turns_slots_into_custom_layouts() {
    let dir = tempfile::tempdir().unwrap();
    let other = PanelArrangement { left: Vec::new(), right: [beside().left, beside().right].concat() };
    old_files(dir.path(), serde_json::json!({ "ui": { "extraMode": "Normal" }, "panels": old_panels(false, false),
        "customLayouts": [old_slot(Some(&other), false, 6), old_slot(Some(&beside()), true, 1)] }),
        Some(serde_json::json!({ "panelSizes": old_sizes(), "panelArrangement": beside(), "bottomToolbar": "Hidden" })));
    let mut wb = workbench(dir.path());
    let s = wb.view(false).settings;
    assert_eq!(s.layouts.current, built_in(Format::Default));
    let d = &s.layouts.definition;
    assert_eq!(d.arrangement, Some(beside()));
    assert_eq!((d.sizes.board_position_proportion, d.sizes.leftover_left_share, d.sizes.comment_height_share), (2, Some(0.3), Some(0.6)));
    assert!(!d.panels.comment && d.panels.status && d.panels.list);
    assert!(s.panels.always_on_top, "the window-wide flags stay");
    assert_eq!(s.bottom_toolbar, BottomToolbar::Hidden);
    let min = s.layouts.built_in.iter().find(|b| b.format == Format::Min).unwrap();
    assert_eq!(min.definition, LayoutDefinition { arrangement: Some(beside()), ..Format::Min.initial() });
    let custom: Vec<_> = s.layouts.custom.iter().map(|c| (c.name.as_str(), c.restore_window, c.definition.format, c.definition.arrangement.clone(), c.definition.sizes.board_position_proportion, c.window)).collect();
    assert_eq!(custom, [
        ("自定义布局 1", true, Format::Default, Some(other), 6, Some(placement(30, 40))),
        ("自定义布局 2", true, Format::FloatBoard, Some(beside()), 1, Some(placement(30, 40))),
    ]);
    assert_eq!(s.layouts.custom[1].float_main_window, Some(placement(50, 60)));
    // The first write puts the new form on disk, the persist file without the old sizes.
    wb.set_bottom_toolbar(BottomToolbar::Simple).unwrap();
    let files = storage(dir.path());
    let config = json(&files.config_file);
    assert!(config.get("layouts").is_some() && config.get("customLayouts").is_none(), "{config}");
    let persist = json(&files.persist_file);
    assert!(persist.get("panelSizes").is_none() && persist.get("panelArrangement").is_none());
    // The new file is not upgraded again: a restart shows the same layouts.
    let layouts = wb.view(false).settings.layouts;
    drop(wb);
    assert_eq!(workbench(dir.path()).view(false).settings.layouts, layouts);
}

/// A slot without an arrangement (saved before slots kept one), or with one this version cannot
/// use, has none.
#[test]
fn an_upgraded_slot_without_a_usable_arrangement_has_none() {
    let dir = tempfile::tempdir().unwrap();
    let unknown = serde_json::json!({ "left": [{ "panel": "Clock", "weight": 1.0 }], "right": [] });
    let mut slot2 = old_slot(None, false, 3);
    slot2["panel_arrangement"] = unknown;
    let mut slot1 = old_slot(None, false, 5);
    slot1.as_object_mut().unwrap().remove("panel_arrangement");
    old_files(dir.path(), serde_json::json!({ "ui": { "extraMode": "Min" }, "panels": old_panels(false, false), "customLayouts": [slot1, slot2] }), None);
    let s = workbench(dir.path()).view(false).settings;
    assert_eq!(s.layouts.current, built_in(Format::Min));
    assert_eq!(s.layouts.custom.iter().map(|c| (c.definition.arrangement.clone(), c.definition.sizes.board_position_proportion)).collect::<Vec<_>>(), [(None, 5), (None, 3)]);
    // No persist file: the default sizes, no arrangement anywhere.
    assert_eq!(s.layouts.definition.sizes, PanelSizes::default());
    assert!(s.layouts.built_in.iter().all(|b| b.definition.arrangement.is_none()));
}

/// D2: an earlier 经典 with 放大小棋盘 off shows 经典 as its format (no arrangement); the
/// arrangement still goes to 默认 and 精简. With 放大小棋盘 on (where the arrangement did not apply
/// either) 经典 shows as before.
#[test]
fn an_upgraded_classic_state_shows_the_classic_format() {
    for large in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        old_files(dir.path(), serde_json::json!({ "ui": { "extraMode": "Normal" }, "panels": old_panels(true, large) }),
            Some(serde_json::json!({ "panelSizes": old_sizes(), "panelArrangement": beside() })));
        let s = workbench(dir.path()).view(false).settings;
        assert_eq!(s.layouts.current, built_in(Format::Classic));
        let d = &s.layouts.definition;
        assert_eq!((d.arrangement.clone(), d.panels.large_sub_board, d.panels.status), (None, large, false));
        assert_eq!(d.sizes.board_position_proportion, 2);
        for format in [Format::Default, Format::Min] {
            assert_eq!(s.layouts.built_in.iter().find(|b| b.format == format).unwrap().definition.arrangement, Some(beside()));
        }
    }
}

/// 四方图 and 双引擎 hid the comment without changing the stored flag: the upgraded layout does not
/// show it.
#[test]
fn an_upgraded_mode_that_hid_the_comment_keeps_it_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let mut panels = old_panels(false, false);
    panels["showComment"] = true.into();
    old_files(dir.path(), serde_json::json!({ "ui": { "extraMode": "FourSub" }, "panels": panels }), None);
    let s = workbench(dir.path()).view(false).settings;
    assert_eq!(s.layouts.current, built_in(Format::FourSub));
    assert!(!s.layouts.definition.panels.comment);
}

/// The status lines of an earlier version showed only without its classic flag, in any mode
/// (`showStatus && !classicMode`): such a state upgrades without them; turning them on afterwards
/// works as in any layout.
#[test]
fn an_upgraded_classic_flag_hides_the_status_in_every_mode() {
    let dir = tempfile::tempdir().unwrap();
    old_files(dir.path(), serde_json::json!({ "ui": { "extraMode": "FloatBoard" }, "panels": old_panels(true, false) }), None);
    let mut wb = workbench(dir.path());
    assert_eq!(current(&mut wb), built_in(Format::FloatBoard));
    assert!(!definition(&mut wb).panels.status);
    wb.toggle_panel(WorkbenchPanel::Status).unwrap();
    assert!(definition(&mut wb).panels.status);
    drop(wb);
    let mut wb = workbench(dir.path());
    assert_eq!(current(&mut wb), built_in(Format::FloatBoard));
    assert!(definition(&mut wb).panels.status);
}

/// An earlier version that left only its window state (no settings file): its sizes go to the
/// current 默认, its 排列 to 默认 and 精简; the first write keeps them and a restart shows the same
/// layouts. Once the settings file holds the layouts, the old persist file is not read again.
#[test]
fn a_legacy_persist_file_without_settings_is_upgraded() {
    let dir = tempfile::tempdir().unwrap();
    let files = storage(dir.path());
    std::fs::create_dir_all(files.persist_file.parent().unwrap()).unwrap();
    std::fs::write(&files.persist_file, serde_json::json!({ "panelSizes": old_sizes(), "panelArrangement": beside(), "bottomToolbar": "Hidden" }).to_string()).unwrap();
    let mut wb = workbench(dir.path());
    let s = wb.view(false).settings;
    assert_eq!(s.layouts.current, built_in(Format::Default));
    let d = &s.layouts.definition;
    assert_eq!((d.sizes.board_position_proportion, d.sizes.leftover_left_share, d.arrangement.clone()), (2, Some(0.3), Some(beside())));
    let min = s.layouts.built_in.iter().find(|b| b.format == Format::Min).unwrap();
    assert_eq!(min.definition.arrangement, Some(beside()));
    assert_eq!(s.bottom_toolbar, BottomToolbar::Hidden);
    // The first write is the settings file alone: the persist file keeps its old keys.
    wb.toggle_panel(WorkbenchPanel::Comment).unwrap();
    assert!(json(&files.config_file).get("layouts").is_some());
    assert!(json(&files.persist_file).get("panelSizes").is_some());
    let layouts = wb.view(false).settings.layouts;
    assert_eq!(layouts.definition.sizes.board_position_proportion, 2);
    drop(wb);
    let mut wb = workbench(dir.path());
    assert_eq!(wb.view(false).settings.layouts, layouts);
    // Changed in the new form, the layouts are not replaced by the old persist file again.
    wb.set_panel_sizes(PanelSizes::default()).unwrap();
    wb.set_panel_arrangement(None).unwrap();
    let layouts = wb.view(false).settings.layouts;
    drop(wb);
    assert_eq!(workbench(dir.path()).view(false).settings.layouts, layouts);
    // A window state write drops the old keys.
    let mut wb = workbench(dir.path());
    wb.set_bottom_toolbar(BottomToolbar::Simple).unwrap();
    assert!(json(&files.persist_file).get("panelSizes").is_none());
    drop(wb);
    assert_eq!(workbench(dir.path()).view(false).settings.layouts, layouts);
}

/// The first write after an upgrade fails: the old files stay as they were and so does the view;
/// the next write that succeeds upgrades them.
#[test]
fn a_failed_first_write_after_an_upgrade_keeps_the_old_files() {
    let dir = tempfile::tempdir().unwrap();
    old_files(dir.path(), serde_json::json!({ "ui": { "extraMode": "Normal" }, "panels": old_panels(false, false), "customLayouts": [old_slot(None, false, 6)] }),
        Some(serde_json::json!({ "panelSizes": old_sizes(), "panelArrangement": beside() })));
    let files = storage(dir.path());
    let (config, persist) = (std::fs::read(&files.config_file).unwrap(), std::fs::read(&files.persist_file).unwrap());
    let mut wb = workbench(dir.path());
    let before = wb.view(false).settings;
    // The window state write goes with the settings file; the persist file cannot be written.
    let saved = block(&files.persist_file);
    assert!(wb.set_bottom_toolbar(BottomToolbar::Hidden).is_err());
    unblock(&files.persist_file, saved);
    assert_eq!(std::fs::read(&files.config_file).unwrap(), config);
    assert_eq!(std::fs::read(&files.persist_file).unwrap(), persist);
    assert_eq!(wb.view(false).settings, before);
    // The settings file cannot be written.
    let saved = block(&files.config_file);
    assert!(wb.toggle_panel(WorkbenchPanel::Comment).is_err());
    unblock(&files.config_file, saved);
    assert_eq!(std::fs::read(&files.config_file).unwrap(), config);
    assert_eq!(std::fs::read(&files.persist_file).unwrap(), persist);
    assert_eq!(wb.view(false).settings, before);
    // A restart upgrades again from the same files.
    drop(wb);
    let mut wb = workbench(dir.path());
    assert_eq!(wb.view(false).settings.layouts, before.layouts);
    wb.toggle_panel(WorkbenchPanel::Comment).unwrap();
    assert!(json(&files.config_file).get("layouts").is_some());
}

/// 重置界面位置 right after an upgrade, its settings written but the window state file not
/// deleted: the old files stay as they were (an absent settings file stays absent), the view too,
/// and the first write once the fault is gone still upgrades both files as one change.
#[test]
fn a_reset_that_cannot_delete_the_window_state_after_an_upgrade_keeps_the_old_files() {
    let old_persist = serde_json::json!({ "panelSizes": old_sizes(), "panelArrangement": beside(), "bottomToolbar": "Hidden" });
    for with_settings in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let files = storage(dir.path());
        if with_settings {
            old_files(dir.path(), serde_json::json!({ "ui": { "extraMode": "Normal" }, "panels": old_panels(false, false), "customLayouts": [old_slot(None, false, 6)] }),
                Some(old_persist.clone()));
        } else {
            std::fs::create_dir_all(files.persist_file.parent().unwrap()).unwrap();
            std::fs::write(&files.persist_file, old_persist.to_string()).unwrap();
        }
        let config = std::fs::read(&files.config_file).ok();
        let persist = std::fs::read(&files.persist_file).unwrap();
        let mut wb = workbench(dir.path());
        let before = wb.view(false).settings;
        let saved = block(&files.persist_file);
        let e = wb.reset_ui_position().unwrap_err();
        unblock(&files.persist_file, saved);
        assert!(e.message.starts_with("product.windowStateResetFailed\n"), "{}", e.message);
        assert_eq!(std::fs::read(&files.config_file).ok(), config, "settings file put back (with settings: {with_settings})");
        assert_eq!(std::fs::read(&files.persist_file).unwrap(), persist);
        assert_eq!(wb.view(false).settings, before);
        // The next write is still the upgrade's first: both files in the new form, as one change.
        wb.set_bottom_toolbar(BottomToolbar::Simple).unwrap();
        assert!(json(&files.config_file).get("layouts").is_some());
        let written = json(&files.persist_file);
        assert!(written.get("panelSizes").is_none() && written.get("panelArrangement").is_none(), "{written}");
        assert_eq!(written["bottomToolbar"], serde_json::json!("Simple"));
        drop(wb);
        assert_eq!(workbench(dir.path()).view(false).settings.layouts, before.layouts);
    }
}

/// A file already in the new form is read as it is, never upgraded again, even beside an old
/// persist file.
#[test]
fn a_new_settings_file_is_not_upgraded_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.apply_layout(built_in(Format::Thinking)).unwrap();
    let layouts = wb.view(false).settings.layouts;
    drop(wb);
    let files = storage(dir.path());
    let mut config = json(&files.config_file);
    config["ui"]["extraMode"] = "Min".into();
    config["customLayouts"] = serde_json::json!([old_slot(Some(&beside()), false, 6)]);
    std::fs::write(&files.config_file, config.to_string()).unwrap();
    std::fs::write(&files.persist_file, serde_json::json!({ "panelSizes": old_sizes(), "panelArrangement": beside() }).to_string()).unwrap();
    assert_eq!(workbench(dir.path()).view(false).settings.layouts, layouts);
}
