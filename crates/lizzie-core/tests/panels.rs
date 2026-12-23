//! Java's workbench presentation through the same operations used by menus and shortcuts.
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::layout::{Format, LayoutId};
use lizzie_core::settings::{BigWinrateFit, BigWinrateSettings, BigWinrateStyle, BottomToolbar, PanelSettings, PanelSizes, Storage, WindowPlacement, WorkbenchPanel};
use lizzie_core::workbench::Workbench;

struct NoEngines;
impl Launcher for NoEngines {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        Err(std::io::Error::other("no engines in panel tests"))
    }
}
fn storage(dir: &std::path::Path) -> Storage {
    Storage::in_dirs(&dir.join("config"), &dir.join("data"))
}
fn workbench(dir: &std::path::Path) -> Workbench {
    Workbench::new(storage(dir), Some("zh-CN"), Box::new(NoEngines), Vec::new())
}

#[test]
fn panel_toggles_are_projected_and_survive_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    assert_eq!(wb.view(false).settings.panels, PanelSettings::default());
    for panel in [WorkbenchPanel::SubBoard, WorkbenchPanel::WinrateGraph, WorkbenchPanel::Comment,
        WorkbenchPanel::VariationGraph, WorkbenchPanel::ListPane, WorkbenchPanel::Captured,
        WorkbenchPanel::Status, WorkbenchPanel::AlwaysOnTop] {
        assert!(wb.toggle_panel(panel).unwrap());
    }
    let s = wb.view(false).settings;
    let p = s.layouts.definition.panels;
    assert!(!p.sub_board && !p.winrate_graph && !p.comment);
    assert!(!p.variation_graph && !p.list && !p.captured && !p.status);
    assert!(s.panels.always_on_top);
    drop(wb);
    let after = workbench(dir.path()).view(false).settings;
    assert_eq!((after.layouts.definition.panels, after.panels), (p, s.panels));
}

#[test]
fn large_graph_and_subboard_use_java_interplay_and_restore_only_auto_hidden_subboard() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let panels = |wb: &mut Workbench| wb.view(false).settings.layouts.definition.panels;
    wb.toggle_panel(WorkbenchPanel::LargeWinrateGraph).unwrap();
    let p = panels(&mut wb);
    assert!(p.large_winrate_graph && p.hide_sub_board_from_large_winrate);
    assert!(!p.sub_board);
    wb.toggle_panel(WorkbenchPanel::LargeWinrateGraph).unwrap();
    let p = panels(&mut wb);
    assert!(p.sub_board && !p.hide_sub_board_from_large_winrate);
    wb.toggle_panel(WorkbenchPanel::SubBoard).unwrap();
    wb.toggle_panel(WorkbenchPanel::LargeWinrateGraph).unwrap();
    wb.toggle_panel(WorkbenchPanel::LargeWinrateGraph).unwrap();
    assert!(!panels(&mut wb).sub_board, "manually hidden stays hidden");
    wb.toggle_panel(WorkbenchPanel::LargeSubBoard).unwrap();
    let p = panels(&mut wb);
    assert!(p.sub_board && p.large_sub_board && !p.large_winrate_graph);
    wb.toggle_panel(WorkbenchPanel::LargeWinrateGraph).unwrap();
    assert!(!panels(&mut wb).large_sub_board);
    wb.toggle_panel(WorkbenchPanel::ListPane).unwrap();
    let p = panels(&mut wb);
    assert!(p.list && !p.large_winrate_graph, "showing a hidden-by-mode list exits large graph");
}

/// 双引擎 shows no comment: the toggle and the settings row change nothing there. Showing the list
/// from 双引擎 applies 默认 with the list shown (LizzieFrame.defaultMode).
#[test]
fn double_engine_has_no_comment_and_its_list_shows_in_default() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.apply_layout(LayoutId::BuiltIn(Format::DoubleEngine)).unwrap();
    let s = wb.view(false).settings;
    assert!(s.comment_panel_auto_hidden && !s.layouts.definition.panels.comment);
    assert!(!wb.toggle_panel(WorkbenchPanel::Comment).unwrap());
    let mut draft = s.layouts.definition.panels;
    draft.comment = true;
    assert!(!wb.set_layout_panels(draft).unwrap());
    wb.toggle_panel(WorkbenchPanel::ListPane).unwrap();
    let s = wb.view(false).settings;
    assert_eq!(s.layouts.current, LayoutId::BuiltIn(Format::Default));
    assert!(!s.comment_panel_auto_hidden && s.layouts.definition.panels.list);
}

/// 精简 keeps a panel shown there (Java left 简洁模式 for 默认模式 instead).
#[test]
fn showing_a_panel_in_min_stays_in_min() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.apply_layout(LayoutId::BuiltIn(Format::Min)).unwrap();
    for panel in [WorkbenchPanel::WinrateGraph, WorkbenchPanel::Comment, WorkbenchPanel::ListPane] {
        wb.toggle_panel(panel).unwrap();
    }
    let s = wb.view(false).settings.layouts;
    assert_eq!(s.current, LayoutId::BuiltIn(Format::Min));
    let p = s.definition.panels;
    assert!(p.winrate_graph && p.comment && p.list && !p.sub_board && !p.captured);
}

#[test]
fn display_page_snapshot_and_top_toolbar_are_committed_together() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let mut draft = wb.view(false).settings.panels;
    draft.always_on_top = true;
    draft.show_winrate_in_title = false;
    draft.show_top_toolbar = false;
    draft.show_double_menu = true;
    draft.independent_main_locked = true;
    draft.independent_sub_locked = true;
    draft.independent_main_top = true;
    draft.independent_sub_top = true;
    assert_eq!(wb.config().panels, PanelSettings::default(), "draft is not committed");
    wb.set_panel_settings(draft.clone()).unwrap();
    assert_eq!(wb.view(false).settings.panels, draft);
    drop(wb);
    assert_eq!(workbench(dir.path()).view(false).settings.panels, draft);
}

#[test]
fn size_shares_nudge_restore_and_reset_follow_the_settings_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let shown = |wb: &mut Workbench| wb.view(false).settings.layouts.definition.sizes;
    let sizes = PanelSizes { leftover_left_share: Some(0.3), board_position_proportion: 2,
        comment_height_share: Some(0.6), variation_graph_share: Some(0.8) };
    wb.set_panel_sizes(sizes).unwrap();
    wb.set_bottom_toolbar(BottomToolbar::Hidden).unwrap();
    wb.nudge_board_position(1).unwrap();
    let expected = shown(&mut wb);
    assert_eq!(expected.leftover_left_share, Some(0.425));
    assert_eq!(expected.board_position_proportion, 3);
    drop(wb);
    let mut wb = workbench(dir.path());
    assert_eq!(shown(&mut wb), expected);
    assert_eq!(wb.view(false).settings.bottom_toolbar, BottomToolbar::Hidden);
    wb.restore_default_panel_sizes().unwrap();
    assert_eq!(shown(&mut wb), PanelSizes::default());
    wb.nudge_board_position(-1).unwrap();
    assert_eq!(shown(&mut wb).board_position_proportion, 3);
    assert_eq!(shown(&mut wb).leftover_left_share, None);
    assert!(!wb.nudge_board_position(-4).unwrap());
    wb.set_panel_sizes(sizes).unwrap();
    wb.reset_ui_position().unwrap();
    assert_eq!(shown(&mut wb), PanelSizes::default());
    assert_eq!(wb.view(false).settings.bottom_toolbar, BottomToolbar::Simple);
    assert!(!storage(dir.path()).persist_file.exists());
    // Sizes are the layout's, in the settings file: they are kept after the reset too.
    wb.set_panel_sizes(sizes).unwrap();
    assert!(!storage(dir.path()).persist_file.exists(), "reset disables persist writes until restart");
    drop(wb);
    assert_eq!(workbench(dir.path()).view(false).settings.layouts.definition.sizes, sizes);
}

#[test]
fn bottom_buttons_survive_restart() {
    use lizzie_core::settings::BottomButtonSettings;
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    assert_eq!(wb.view(false).settings.bottom_buttons, BottomButtonSettings::default());
    let buttons = BottomButtonSettings { refresh: true, try_play: true, bad_moves: Some(false), ..Default::default() };
    assert!(wb.set_bottom_buttons(buttons).unwrap());
    drop(wb);
    assert_eq!(workbench(dir.path()).view(false).settings.bottom_buttons, buttons);
}

/// The 自定义内容 choices for the controls Java gave no switch (AI 陪练, AI 解说, 贴目, 在线棋谱,
/// 棋力评估, 一键设置; 远程算力, 更新官方权重) show their controls by default, also for a saved file
/// written before they existed, and are read back after a restart.
#[test]
fn own_toolbar_choices_default_shown_and_survive_restart() {
    use lizzie_core::settings::{BottomButtonSettings, TopToolbarSettings};
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let v = wb.view(false).settings;
    let top = v.top_toolbar;
    assert!(top.show_ai_coach && top.show_commentary && top.show_komi);
    assert!(top.show_online_kifu && top.show_strength && top.show_auto_setup);
    assert!(v.bottom_buttons.remote_compute && v.bottom_buttons.download_weight);
    let top = TopToolbarSettings { show_ai_coach: false, show_komi: false, show_strength: false, ..top };
    let bottom = BottomButtonSettings { download_weight: false, ..v.bottom_buttons };
    assert!(wb.set_top_toolbar_settings(top).unwrap());
    assert!(wb.set_bottom_buttons(bottom).unwrap());
    drop(wb);
    let v = workbench(dir.path()).view(false).settings;
    assert_eq!((v.top_toolbar, v.bottom_buttons), (top, bottom));

    let file = storage(dir.path()).config_file;
    let mut stored: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    for key in ["showAiCoach", "showCommentary", "showKomi", "showOnlineKifu", "showStrength", "showAutoSetup"] {
        stored["topToolbar"].as_object_mut().unwrap().remove(key);
    }
    for key in ["remoteCompute", "downloadWeight"] {
        stored["bottomButtons"].as_object_mut().unwrap().remove(key);
    }
    std::fs::write(&file, serde_json::to_vec(&stored).unwrap()).unwrap();
    let v = workbench(dir.path()).view(false).settings;
    assert_eq!(v.top_toolbar, TopToolbarSettings::default());
    assert_eq!(v.bottom_buttons, BottomButtonSettings { bad_moves: v.bottom_buttons.bad_moves, ..Default::default() });
}

/// The top toolbar's 候选点 field choice (off by default), its 激进度 / 广度 choices (shown by
/// default; the same pair as the 引擎参数 window's 在工具栏中控制) and the 候选点上限 the field
/// edits are read back after a restart; a value that cannot be read gives that setting its
/// default and keeps the rest of the file.
#[test]
fn toolbar_candidate_limit_and_parameter_choices_survive_restart() {
    use lizzie_core::engine::runtime::KataParam;
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let v = wb.view(false).settings;
    assert!(!v.top_toolbar.show_suggestion_limit);
    assert!(v.engine.kata_params.show_pda && v.engine.kata_params.show_wrn);
    assert_eq!(v.engine.analysis.limit_max_suggestion, 10);
    assert!(wb.set_top_toolbar_settings(lizzie_core::settings::TopToolbarSettings { show_suggestion_limit: true, ..v.top_toolbar }).unwrap());
    // Neither choice needs an engine; choosing the saved value again changes nothing.
    assert!(wb.set_kata_param_shown(KataParam::Pda, false).unwrap());
    assert!(wb.set_kata_param_shown(KataParam::Wrn, false).unwrap());
    assert!(!wb.set_kata_param_shown(KataParam::Wrn, false).unwrap());
    assert!(wb.set_analysis_settings(lizzie_core::engine::profile::AnalysisSettings { limit_max_suggestion: 3, ..v.engine.analysis }).unwrap());
    drop(wb);
    let v = workbench(dir.path()).view(false).settings;
    assert!(v.top_toolbar.show_suggestion_limit);
    assert_eq!((v.engine.kata_params.show_pda, v.engine.kata_params.show_wrn), (false, false));
    assert_eq!(v.engine.analysis.limit_max_suggestion, 3);

    let file = storage(dir.path()).config_file;
    let mut stored: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    stored["topToolbar"]["showSuggestionLimit"] = "yes".into();
    stored["engine"]["kataParams"]["showPda"] = 1.into();
    stored["engine"]["analysis"]["limitMaxSuggestion"] = (-3).into();
    std::fs::write(&file, serde_json::to_vec(&stored).unwrap()).unwrap();
    let v = workbench(dir.path()).view(false).settings;
    assert!(!v.top_toolbar.show_suggestion_limit);
    assert!(v.engine.kata_params.show_pda);
    assert_eq!(v.engine.analysis.limit_max_suggestion, 10);
    assert!(!v.engine.kata_params.show_wrn, "the readable choices beside them stay");
    assert!(!file.with_file_name("config.json.unreadable-backup").exists());

    for limit in [serde_json::json!(2.5), serde_json::json!("3"), serde_json::json!(5_000_000_000u64)] {
        let mut stored: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        stored["engine"]["analysis"]["limitMaxSuggestion"] = limit.clone();
        std::fs::write(&file, serde_json::to_vec(&stored).unwrap()).unwrap();
        assert_eq!(workbench(dir.path()).view(false).settings.engine.analysis.limit_max_suggestion, 10, "{limit}");
    }
}

#[test]
fn every_layout_selection_and_panel_preference_is_reloaded() {
    let dir = tempfile::tempdir().unwrap();
    for format in Format::ALL {
        let mut wb = workbench(dir.path());
        wb.apply_layout(LayoutId::BuiltIn(format)).unwrap();
        wb.toggle_panel(WorkbenchPanel::AlwaysOnTop).unwrap();
        let before = wb.view(false).settings;
        drop(wb);
        let s = workbench(dir.path()).view(false).settings;
        assert_eq!(s.layouts.current, LayoutId::BuiltIn(format));
        assert_eq!((s.layouts.definition, s.panels), (before.layouts.definition, before.panels));
    }
}

/// 黑白胜率大字's look and 窗口置顶 are kept as soon as they are chosen and come back after a
/// restart with the bounds it closed at; 重置界面位置 leaves them. Bounds too small to use, and
/// stored values this version cannot read, come back as none or the default without stopping the
/// rest of the settings from loading.
#[test]
fn big_winrate_settings_survive_restart_and_unreadable_values_fall_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    assert_eq!(wb.view(false).settings.big_winrate, BigWinrateSettings::default());
    assert_eq!(BigWinrateSettings::default().style, BigWinrateStyle::Plain);
    assert!(wb.set_big_winrate(BigWinrateStyle::Led, true).unwrap());
    assert!(!wb.set_big_winrate(BigWinrateStyle::Led, true).unwrap(), "unchanged");
    wb.record_big_winrate_bounds([40, 50, 600, 300], [0, 37]).unwrap();
    wb.reset_ui_position().unwrap();
    drop(wb);
    let mut wb = workbench(dir.path());
    let kept = BigWinrateSettings { style: BigWinrateStyle::Led, on_top: true, bounds: Some([40, 50, 600, 300]), frame: Some([0, 37]) };
    assert_eq!(wb.view(false).settings.big_winrate, kept);
    wb.record_big_winrate_bounds([40, 50, 119, 300], [0, 37]).unwrap();
    assert_eq!(wb.view(false).settings.big_winrate.bounds, None, "narrower than 120");
    wb.record_big_winrate_bounds([40, 50, 120, 60], [0, 37]).unwrap();
    assert_eq!(wb.view(false).settings.big_winrate.bounds, Some([40, 50, 120, 60]));
    wb.toggle_panel(WorkbenchPanel::AlwaysOnTop).unwrap();
    drop(wb);

    let file = dir.path().join("config").join("config.json");
    let mut config: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    config["bigWinrate"] = serde_json::json!({ "style": "Neon", "onTop": "yes", "bounds": [1, 2, 300, 59] });
    std::fs::write(&file, config.to_string()).unwrap();
    let s = workbench(dir.path()).view(false).settings;
    assert_eq!(s.big_winrate, BigWinrateSettings::default());
    assert!(s.panels.always_on_top, "the rest still loads");
    config["bigWinrate"] = serde_json::json!("damaged");
    std::fs::write(&file, config.to_string()).unwrap();
    let s = workbench(dir.path()).view(false).settings;
    assert_eq!(s.big_winrate, BigWinrateSettings::default());
    assert!(s.panels.always_on_top, "the rest still loads");
}

/// Closing and opening 黑白胜率大字 again, in one session or after a restart, keeps the whole
/// window's size: the window opens with the kept bounds less the kept frame. Modelled on a window
/// system that adds the frame around the content it is given: none, a server-side title bar, and
/// GTK's own header bar and shadow on Wayland, which is told only once the window is shown.
#[test]
fn big_winrate_size_does_not_drift_over_reopens_and_restarts() {
    for frame in [[0, 0], [2, 25], [52, 89]] {
        let dir = tempfile::tempdir().unwrap();
        let mut wb = workbench(dir.path());
        // First open: no frame known yet, the content is Java's whole size.
        let mut content = [520, 260];
        let mut sizes = vec![];
        // The first open, three reopens in the session, then three restarts.
        for round in 0..7 {
            if round >= 4 {
                drop(wb);
                wb = workbench(dir.path());
            }
            let saved = wb.view(false).settings.big_winrate;
            if let (Some([_, _, w, h]), Some(kept)) = (saved.bounds, saved.frame) {
                content = BigWinrateSettings::content_for([w, h], kept);
            }
            let outer = [content[0] + frame[0], content[1] + frame[1]];
            assert_eq!(BigWinrateSettings::frame_of(outer, content), frame);
            wb.record_big_winrate_bounds([10, 20, outer[0], outer[1]], BigWinrateSettings::frame_of(outer, content)).unwrap();
            sizes.push(outer);
        }
        assert!(sizes.iter().all(|s| *s == sizes[0]), "frame {frame:?}: {sizes:?}");
        assert_eq!(sizes[0], [520 + frame[0], 260 + frame[1]]);
    }
    assert_eq!(BigWinrateSettings::content_for([130, 70], [52, 89]), [120, 60], "never under 120 × 60");
    assert_eq!(BigWinrateSettings::content_for([600, 300], [-5, -5]), [600, 300], "a frame is never negative");
    assert_eq!(BigWinrateSettings::frame_of([600, 300], [610, 300]), [0, 0]);
}

/// One session of a window system that frames windows with `frame`, as the shell opens
/// 黑白胜率大字 on Linux: from the kept bounds less the kept frame, refitted as the window system
/// reports the window. Its reports come first before the window manager has framed it (as on
/// X11), and a report of the content asked for before may still come after a new one was asked
/// for. The user may then give it `resize` (content). It closes and its bounds are kept. Returns
/// the whole size it was shown at before any resize.
fn big_winrate_session(wb: &mut Workbench, frame: [i32; 2], resize: Option<[i32; 2]>) -> [i32; 2] {
    let whole = |c: [i32; 2]| [c[0] + frame[0], c[1] + frame[1]];
    let saved = wb.view(false).settings.big_winrate;
    let [_, _, w, h] = saved.bounds.unwrap();
    let mut fit = BigWinrateFit::new([w, h], saved.frame.unwrap());
    let mut content = fit.content();
    let mut reports = std::collections::VecDeque::from([(content, content), (whole(content), content)]);
    while let Some((outer, reported)) = reports.pop_front() {
        if let Some(asked) = fit.measured(outer, reported) {
            reports.extend([(whole(content), content), (whole(asked), asked)]);
            content = asked;
        }
    }
    let shown = whole(content);
    if let Some(resized) = resize {
        content = resized;
        assert_eq!(fit.measured(whole(content), content), None, "a size the user gave is left alone");
    }
    let outer = whole(content);
    let [w, h] = fit.kept_outer(outer, content);
    wb.record_big_winrate_bounds([490, 320, w, h], BigWinrateSettings::frame_of(outer, content)).unwrap();
    shown
}

/// 黑白胜率大字 keeps the whole size it was closed at when the window manager's decorations
/// change between sessions (a title bar on, then off, then a different one), and the size kept
/// is not rewritten by the change; a size the user gives it is kept and comes back whole under
/// other decorations.
#[test]
fn big_winrate_whole_size_survives_a_change_of_decorations() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    // Closed at 520 × 260 whole under a server-side title bar.
    wb.record_big_winrate_bounds([490, 320, 520, 260], [2, 25]).unwrap();
    for frame in [[0, 0], [2, 25], [52, 89], [0, 0], [2, 25]] {
        drop(wb);
        wb = workbench(dir.path());
        assert_eq!(big_winrate_session(&mut wb, frame, None), [520, 260], "shown whole under {frame:?}");
        let saved = wb.view(false).settings.big_winrate;
        assert_eq!(saved.bounds, Some([490, 320, 520, 260]), "kept under {frame:?}");
        assert_eq!(saved.frame, Some(frame));
    }
    // The user makes it 600 × 300 whole without decorations; with a title bar it is 600 × 300 whole.
    drop(wb);
    wb = workbench(dir.path());
    big_winrate_session(&mut wb, [0, 0], Some([600, 300]));
    assert_eq!(wb.view(false).settings.big_winrate.bounds, Some([490, 320, 600, 300]));
    drop(wb);
    wb = workbench(dir.path());
    assert_eq!(big_winrate_session(&mut wb, [2, 25], None), [600, 300]);
    assert_eq!(wb.view(false).settings.big_winrate.bounds, Some([490, 320, 600, 300]));
}

/// A window system whose reports keep disagreeing about the frame gets the content set again at
/// most twice; once the window has another size than the one asked for, it is left alone.
#[test]
fn big_winrate_refits_a_bounded_number_of_times_and_never_after_another_size() {
    let mut fit = BigWinrateFit::new([520, 260], [2, 25]);
    assert_eq!(fit.content(), [518, 235]);
    assert_eq!(fit.measured([518, 235], [518, 235]), Some([520, 260]));
    assert_eq!(fit.measured([520, 260], [518, 235]), None, "the content asked for before is still reported");
    assert_eq!(fit.measured([522, 285], [520, 260]), Some([518, 235]));
    assert_eq!(fit.measured([518, 235], [518, 235]), None, "no third refit");
    assert_eq!(fit.kept_outer([518, 235], [518, 235]), [520, 260], "still the size asked for");

    let mut fit = BigWinrateFit::new([520, 260], [0, 0]);
    assert_eq!(fit.measured([530, 290], [528, 265]), None, "another size: left alone");
    assert_eq!(fit.measured([522, 285], [520, 260]), None, "and stays left alone");
    assert_eq!(fit.kept_outer([530, 290], [528, 265]), [530, 290]);

    let mut fit = BigWinrateFit::new([520, 260], [0, 0]);
    fit.settle();
    assert_eq!(fit.measured([522, 285], [520, 260]), None, "settled: no refit");
    assert_eq!(fit.kept_outer([522, 285], [520, 260]), [520, 260], "the size asked for keeps the kept whole size");
}

fn placement(x: i32, y: i32, width: u32, height: u32) -> WindowPlacement {
    WindowPlacement { x, y, width, height, maximized: false }
}

/// Java `LizzieFrameWindowBoundsTest`, and a display taken away.
#[test]
fn main_window_opens_fitted_onto_a_displays_work_area() {
    let laptop = [[0, 0, 1280, 760]];
    assert_eq!(placement(321, 159, 1065, 700).fit(&laptop), placement(215, 60, 1065, 700), "moved up and left onto it");
    assert_eq!(placement(-200, -100, 1800, 1000).fit(&laptop), placement(0, 0, 1280, 760), "larger: cut to it");
    assert_eq!(placement(107, 10, 1065, 700).fit(&[[0, 0, 1280, 672]]), placement(107, 0, 1065, 672), "kept above the taskbar");
    let fits = placement(40, 30, 1000, 700);
    assert_eq!(fits.fit(&laptop), fits, "bounds that fit stay");
    let west = placement(-1700, 100, 1200, 700);
    assert_eq!(west.fit(&[[0, 0, 1280, 760], [-1920, 0, 1920, 1040]]), west, "the display it overlaps most");
    // The reported case: dragged down until only the bar showed, then reopened.
    let low = WindowPlacement { maximized: true, ..placement(100, 1900, 1500, 900) };
    assert_eq!(low.fit(&[[0, 0, 2560, 1392]]), WindowPlacement { maximized: true, ..placement(100, 492, 1500, 900) });
    assert_eq!(placement(2500, 300, 1500, 900).fit(&[[0, 0, 1920, 1040]]), placement(420, 140, 1500, 900),
        "its display taken away: onto the nearest one");
    assert_eq!(placement(2500, 300, 1500, 900).fit(&[]), placement(2500, 300, 1500, 900), "no display known: as it is");
    // The work area the bounds went onto, also where another one overlaps it: a panel takes the
    // left 48 px of one screen, and a smaller screen without one overlaps it from x = 48.
    let default = placement(0, 0, 1240, 750);
    let (panel, other) = ([48, 0, 1652, 1100], [48, 0, 800, 600]);
    assert_eq!(default.fit_onto(&[panel, other]), (placement(48, 0, 1240, 750), Some(0)));
    assert_eq!(default.fit_onto(&[other, panel]), (placement(48, 0, 1240, 750), Some(1)), "whatever the order");
    assert_eq!(default.fit_onto(&[]), (default, None));
}

#[test]
fn gtp_console_opens_at_its_saved_bounds_only_while_they_show_on_a_screen() {
    let screens = [[0, 0, 1920, 1080], [1920, 0, 2560, 1440]];
    let second = placement(2500, 300, 760, 420);
    assert_eq!(second.on_screens(&screens, [80, 40]), Some(second), "moved onto the second screen");
    assert_eq!(second.on_screens(&screens[..1], [80, 40]), None, "the second screen taken away");
    assert_eq!(placement(1900, 100, 760, 420).on_screens(&screens[..1], [80, 40]), None, "only a sliver shows");
    let edge = placement(1840, 1040, 760, 420);
    assert_eq!(edge.on_screens(&screens[..1], [80, 40]), Some(edge), "80 x 40 of it shows");
    let left = [[-1280, 0, 1280, 1024], [0, 0, 1920, 1080]];
    let west = placement(-1000, 200, 760, 420);
    assert_eq!(west.on_screens(&left, [80, 40]), Some(west), "a screen left of the primary one");
}

#[test]
fn gtp_console_otherwise_opens_in_the_main_windows_corner_on_its_screen() {
    let area = Some([0, 0, 1920, 1040]);
    assert_eq!(WindowPlacement::main_corner([100, 50, 1500, 900], area, [760, 420], [12, 52]), placement(828, 478, 760, 420));
    assert_eq!(WindowPlacement::main_corner([1500, 800, 1500, 900], area, [760, 420], [12, 52]), placement(1160, 620, 760, 420),
        "a main window partly off its screen: the console stays on the screen");
    assert_eq!(WindowPlacement::main_corner([0, 0, 800, 600], Some([0, 0, 640, 480]), [760, 420], [12, 52]), placement(0, 60, 640, 420),
        "wider than the screen: cut to its width, its left edge on it");
    assert_eq!(WindowPlacement::main_corner([-1280, 0, 1280, 1024], None, [760, 420], [12, 52]), placement(-772, 552, 760, 420),
        "without the screen's work area, the corner as it is");
}

#[test]
fn gtp_console_off_every_screen_keeps_its_saved_size_in_the_main_windows_corner() {
    let area = Some([0, 0, 2600, 1200]);
    // Review R09-2: saved 700 x 380 bounds that lie on no screen come back at that size.
    assert_eq!(WindowPlacement::main_corner([0, 0, 1500, 900], area, [700, 380], [12, 52]), placement(788, 468, 700, 380));
    // A saved size the work area cannot hold is cut to it, the window kept on the screen.
    assert_eq!(WindowPlacement::main_corner([0, 0, 1500, 900], Some([0, 0, 1280, 720]), [1600, 900], [12, 52]), placement(0, 0, 1280, 720));
}

#[test]
fn gtp_console_bounds_and_shown_state_survive_a_restart_until_the_ui_position_is_reset() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    assert_eq!((wb.persisted().gtp_console, wb.persisted().gtp_console_open), (None, false));
    let at = placement(2500, 300, 900, 500);
    wb.track_gtp_console(at);
    wb.record_gtp_console(Some(false), true).unwrap();
    drop(wb);
    let mut wb = workbench(dir.path());
    assert_eq!((wb.persisted().gtp_console, wb.persisted().gtp_console_open), (Some(at), true));
    // Hidden without a console of this session: the saved bounds stay.
    wb.record_gtp_console(None, false).unwrap();
    drop(wb);
    let mut wb = workbench(dir.path());
    assert_eq!((wb.persisted().gtp_console, wb.persisted().gtp_console_open), (Some(at), false));
    wb.reset_ui_position().unwrap();
    assert_eq!(wb.persisted().gtp_console, None, "the next opening uses the default place");
    wb.track_gtp_console(placement(0, 0, 800, 400));
    wb.record_gtp_console(Some(false), true).unwrap();
    drop(wb);
    let wb = workbench(dir.path());
    assert_eq!((wb.persisted().gtp_console, wb.persisted().gtp_console_open), (None, false), "nothing written after the reset");
}

#[test]
fn the_tsumego_panels_place_survives_a_restart_until_the_ui_position_is_reset() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let at = placement(-900, 120, 342, 470);
    wb.record_tsumego_panel(at).unwrap();
    drop(wb);
    let mut wb = workbench(dir.path());
    assert_eq!(wb.persisted().tsumego_panel, Some(at));
    wb.reset_ui_position().unwrap();
    wb.record_tsumego_panel(at).unwrap();
    assert_eq!(wb.persisted().tsumego_panel, None);
    drop(wb);
    assert_eq!(workbench(dir.path()).persisted().tsumego_panel, None);
}

#[test]
fn gtp_console_closed_maximized_keeps_its_latest_normal_bounds() {
    let maximized = |p: WindowPlacement| WindowPlacement { maximized: true, ..p };
    // Review R09-1 a: first opening, moved and resized, then maximized and the program closed.
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.track_gtp_console(placement(729, 448, 760, 420));
    let latest = placement(1580, 130, 960, 680);
    wb.track_gtp_console(latest);
    wb.record_gtp_console(Some(true), true).unwrap();
    drop(wb);
    let mut wb = workbench(dir.path());
    assert_eq!(wb.persisted().gtp_console, Some(maximized(latest)), "the restart opens maximized over these normal bounds");
    // Review R09-1 b: bounds kept by an earlier hide are not what a later maximized close keeps.
    let newer = placement(200, 100, 820, 500);
    wb.track_gtp_console(newer);
    wb.record_gtp_console(Some(true), true).unwrap();
    drop(wb);
    let mut wb = workbench(dir.path());
    assert_eq!(wb.persisted().gtp_console, Some(maximized(newer)));
    // Opened maximized and closed so without a move: the saved normal bounds stay, still maximized;
    // un-maximized and closed: the same bounds, normal.
    wb.record_gtp_console(Some(true), true).unwrap();
    assert_eq!(wb.persisted().gtp_console, Some(maximized(newer)));
    wb.record_gtp_console(Some(false), false).unwrap();
    drop(wb);
    assert_eq!(workbench(dir.path()).persisted().gtp_console, Some(newer));
}
