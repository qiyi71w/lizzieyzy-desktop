//! Behavioral cases ported from the fixed Java FunctionSearchTest, through the public index seam.
use std::collections::HashSet;
use lizzie_core::function_search::{self, FunctionBundle, FunctionEntry, FunctionIndex, FunctionMatch,
    FunctionTarget, MatchLevel, SettingsSection};
use lizzie_core::settings::Language;

fn entry(id: &str) -> FunctionEntry {
    FunctionEntry { id: id.into(), title: format!("{id}.title"), description: format!("{id}.description"),
        category: "category".into(), target: FunctionTarget::Window, path: vec!["path".into()],
        shortcut: String::new(), aliases: format!("{id}.strong"), weak_aliases: format!("{id}.weak"), section: None }
}
fn bundle(locale: &str, text: &[(&str, &str)]) -> FunctionBundle {
    FunctionBundle { locale: locale.into(), strings: text.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() }
}
fn ranked(matches: Vec<FunctionMatch>) -> Vec<(String, MatchLevel)> {
    matches.into_iter().map(|m| (m.id, m.level)).collect()
}
fn one(level: MatchLevel) -> Vec<(String, MatchLevel)> { vec![("weights.download".into(), level)] }
fn index(text: &[(&str, &str)]) -> FunctionIndex {
    FunctionIndex::new(vec![entry("weights.download")], vec![bundle("en_US", text)])
}

/// The fixed Java program's DisplayStrings bundles with this product's own resource keys, as the
/// UI carries them.
fn java_strings() -> serde_json::Value {
    let mut strings = serde_json::from_str::<serde_json::Value>(include_str!("../../../ui/src/i18n/javaStrings.json")).unwrap()["strings"].take();
    let product = serde_json::from_str::<serde_json::Value>(include_str!("../../../ui/src/i18n/productStrings.json")).unwrap();
    for (language, table) in product["strings"].as_object().unwrap() {
        for (key, text) in table.as_object().unwrap() { strings[language][key] = text.clone(); }
    }
    strings
}

#[test]
fn browse_preserves_java_id_order_and_unique_words_results() {
    assert_eq!(function_search::categories().len(), 6);
    let browse = function_search::search("", Language::EnUs);
    // Java's 360 functions less the three approved exceptions the product does not offer, 五子棋无提子规则
    // (a record's 棋类 here), 记忆评估显示状态 (Kata形势 is always remembered here) and the
    // 详细工具栏's eleven, with Java's two interface-style switches replaced by the three 外观模式
    // choices, and this product's 编辑面板布局…, 黑白胜率大字, 断开智子引擎, 对局参数 and 界面主题,
    // the newer Java's three 自定义内容 items, this product's eight 自定义内容 items for controls Java
    // gave no switch, the later upstream's 棋盘坐标 row, the newer Java commit's OGS棋谱, this
    // product's eight settings found inside their dialogs and windows, the 引擎设置 window's 存放位置,
    // 引擎包 and 性能优化 pages, 窗口 > 布局's 恢复初始设置, 另存为新布局… and 布局设置…, 对局与操作's 开局库,
    // 设置's 达到分析限制时提示, the restored 同步 > 棋盘同步工具(简易版), 分析 > 局部研究, and 分析's
    // 打开图片, 粘贴图片识图 and 回到上一题.
    assert_eq!(browse.len(), 385);
    let ids: Vec<&str> = browse.iter().map(|m| m.id.as_str()).collect();
    assert!(ids.windows(2).all(|w| w[0] < w[1]), "in id order, each once");
    for id in ["game.local-study", "menu.openTsumegoImage", "menu.pasteTsumegoImage", "menu.previousTsumego"] {
        assert!(ids.contains(&id), "{id}");
    }
    assert!(browse.iter().all(|m| function_search::categories().contains(&m.category.as_str())));
    for id in ["share.private-history", "share.public-history", "menu.frameLooks", "menu.kataEstimateSaveState"] {
        assert!(!ids.contains(&id), "{id}");
        assert!(function_search::search(id, Language::EnUs).iter().all(|m| m.id != id), "{id}");
    }
    assert!(browse.iter().all(|m| m.level == MatchLevel::Words));
    for whitespace in ["\u{2003}", "\u{00a0}\u{0085}\u{202f}\u{3000}\t\r\n", "\u{001c}\u{001f}"] {
        assert_eq!(function_search::search(whitespace, Language::EnUs), browse);
    }
}

/// Destinations as the fixed Java `FunctionCatalog` / `ConfigSettingTargets` declare them, under the
/// menus that now hold their items (the engine menu, 棋局's 编辑棋局信息).
#[test]
fn representative_functions_lead_to_their_java_destinations() {
    use FunctionTarget::*;
    fn comprehensive(page: &'static str, title: &'static str) -> Vec<&'static str> {
        vec!["Menu.settings", "Menu.comprehensiveSettings", page, title]
    }
    let cases: [(&str, FunctionTarget, Option<SettingsSection>, Vec<&str>); 9] = [
        ("weights.download", Window, None,
            vec!["FunctionSearch.path.engineMenu", "Menu.engineSettings", "AutoSetup.navWeights", "AutoSetup.officialWeightTab"]),
        ("menu.gtpPanel", Setting, None, vec!["Menu.window", "Menu.panel", "Menu.gtpPanel"]),
        ("game.komi", Setting, None, vec!["Menu.game", "Menu.setInfo", "GameInfoDialog.komi"]),
        ("sync.board", Window, None, vec!["Menu.sync", "Menu.readBoard"]),
        ("menu.webBoardToggle", Action, None, vec!["Menu.sync", "Menu.webBoard", "Menu.webBoardStart"]),
        ("files.recent", Navigation, None, vec!["Menu.fileMenu", "Menu.openRecent"]),
        ("config.kifu.read-komi", Setting, Some(SettingsSection::Kifu),
            comprehensive("ConfigDialog2.modern.nav.kifu", "ConfigDialog2.modern.kifu.readKomi")),
        ("config.engine.always-gtp", Setting, Some(SettingsSection::Advanced),
            comprehensive("ConfigDialog2.modern.nav.advanced", "ConfigDialog2.modern.engineHealth.alwaysGtp")),
        ("config.theme.shadow", Setting, Some(SettingsSection::Theme),
            comprehensive("ConfigDialog2.modern.nav.theme", "ConfigDialog2.modern.theme.shadow")),
    ];
    let browse = function_search::search("", Language::EnUs);
    for (id, target, section, path) in cases {
        let found = browse.iter().find(|m| m.id == id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!((found.target, found.section, found.path.iter().map(String::as_str).collect::<Vec<_>>()), (target, section, path), "{id}");
    }
}

/// The Java dialogs this product folds into 综合设置 are found at their rows there; a catalog dumped
/// again from Java (tools/function_catalog) would lose these in-place sections.
#[test]
fn folded_dialogs_lead_to_their_settings_page() {
    let browse = function_search::search("", Language::EnUs);
    for (id, section) in [
        ("menu.maxTreeWidth", SettingsSection::Engine), ("menu.initialMaxScoreLead", SettingsSection::Engine),
        ("menu.setReplayInterval", SettingsSection::Engine), ("menu.minPlayoutsForNextMove", SettingsSection::Engine),
        ("menu.setCandidatesDelay", SettingsSection::Engine),
        ("menu.frameFontSize", SettingsSection::Theme),
    ] {
        let found = browse.iter().find(|m| m.id == id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(found.section, Some(section), "{id}");
    }
}

/// 远程算力's 断开智子引擎 is an action of its own, found by its title in every language and by
/// what people call it.
#[test]
fn disconnecting_zhizi_is_found_as_an_action() {
    let id = "engine.disconnect-zhizi";
    let browse = function_search::search("", Language::EnUs);
    let found = browse.iter().find(|m| m.id == id).expect(id);
    assert_eq!(
        (found.target, found.section, found.path.iter().map(String::as_str).collect::<Vec<_>>(), found.title.as_str()),
        (FunctionTarget::Action, None, vec!["FunctionSearch.path.engineMenu", "Menu.engineSettings", "Menu.remoteCompute", "RemoteCompute.disconnectZhizi"], "RemoteCompute.disconnectZhizi"),
    );
    for (query, language) in [
        ("断开智子引擎", Language::ZhCn), ("中斷智子引擎連線", Language::ZhTw), ("Disconnect Zhizi engines", Language::EnUs),
        ("智子エンジンを切断", Language::JaJp), ("즈즈 엔진 연결 끊기", Language::KoKr), ("ตัดการเชื่อมต่อเอนจิน Zhizi", Language::ThTh),
        ("断开智子", Language::ZhCn), ("disconnect zhizi", Language::EnUs),
    ] {
        assert_eq!(function_search::search(query, language)[0].id, id, "{query}");
    }
}

/// Each page of the 引擎设置 window is found by the name its navigation shows, in every language,
/// and leads there through the engine menu's 引擎设置 and that page's name (the menu has no item of
/// its own for 总览 or 远程算力).
#[test]
fn engine_settings_pages_are_found_by_their_names() {
    let browse = function_search::search("", Language::EnUs);
    let strings = java_strings();
    for (id, nav) in [
        ("engine.setup", "AutoSetup.navOverview"), ("engine.location", "AutoSetup.navLocation"), ("engine.packages", "AutoSetup.navPackages"),
        ("weights.download", "AutoSetup.navWeights"), ("engine.acceleration", "AutoSetup.navAcceleration"),
        ("engine.performance", "AutoSetup.navBenchmark"), ("engine.remote", "Menu.remoteCompute"),
    ] {
        let found = browse.iter().find(|m| m.id == id).expect(id);
        assert_eq!((found.target, &found.path[..3]), (FunctionTarget::Window, &["FunctionSearch.path.engineMenu".to_string(), "Menu.engineSettings".to_string(), nav.to_string()][..]), "{id}");
        for (language, table) in [(Language::ZhCn, "ZhCn"), (Language::ZhTw, "ZhTw"), (Language::EnUs, "EnUs"),
            (Language::JaJp, "JaJp"), (Language::KoKr, "KoKr"), (Language::ThTh, "ThTh")] {
            let name = strings[table][nav].as_str().unwrap_or_else(|| panic!("{table} {nav}"));
            assert!(function_search::search(name, language).iter().any(|m| m.id == id), "{table}: {name} must find {id}");
        }
    }
}

/// Each tab of the 在线棋谱 window is found, in every language, by the name its tab shows and by
/// the window's name with it, and is a window destination (its entry opens the window there).
#[test]
fn online_kifu_tabs_are_found_by_their_names() {
    let browse = function_search::search("", Language::EnUs);
    let strings = java_strings();
    for (id, tab) in [
        ("files.url", "OnlineKifu.tab.link"), ("menu.yikeLive", "OnlineKifu.tab.live"), ("menu.foxKifu", "OnlineKifu.tab.fox"),
        ("menu.tencentKifu", "OnlineKifu.tab.tencent"), ("menu.ogsKifu", "OnlineKifu.tab.ogs"),
    ] {
        assert_eq!(browse.iter().find(|m| m.id == id).expect(id).target, FunctionTarget::Window, "{id}");
        for (language, table) in [(Language::ZhCn, "ZhCn"), (Language::ZhTw, "ZhTw"), (Language::EnUs, "EnUs"),
            (Language::JaJp, "JaJp"), (Language::KoKr, "KoKr"), (Language::ThTh, "ThTh")] {
            let name = strings[table][tab].as_str().unwrap_or_else(|| panic!("{table} {tab}"));
            let window = strings[table]["OnlineKifu.title"].as_str().unwrap_or_else(|| panic!("{table} title"));
            for query in [name.to_string(), format!("{window} {name}")] {
                assert!(function_search::search(&query, language).iter().any(|m| m.id == id), "{table}: {query} must find {id}");
            }
        }
    }
}

/// Labels whose English this product corrected (the English group of the extraction's
/// `CORRECTIONS`) find their function by the corrected text the menu shows, as the English search
/// bundles carry it.
#[test]
fn corrected_english_labels_find_their_functions() {
    let strings = java_strings();
    for (id, key) in [
        ("menu.gtpPanel", "Menu.gtpPanel"),
        ("menu.checkUpdate", "Menu.checkUpdate"),
        ("menu.shutdownAllEngine", "Menu.shutdownAllEngine"),
        ("menu.frameFontSize", "menu.frameFontSize"),
        ("tools.quick-start", "Menu.quickLinks"),
        ("menu.deletePersistFile", "Menu.deletePersistFile"),
        ("menu.continueGameAgainstAi", "Menu.continueGenmoveGameAsBlack"),
        ("menu.continueGameAgainstAi", "Menu.continueGenmoveGameAsWhite"),
        ("menu.continueGameAgainstAi", "Menu.continueAnalyzeGameAsBlack"),
        ("menu.continueGameAgainstAi", "Menu.continueAnalyzeGameAsWhite"),
    ] {
        let label = strings["EnUs"][key].as_str().unwrap_or_else(|| panic!("{key}"));
        let found = function_search::search(label, Language::EnUs);
        assert_eq!(
            found.first().map(|m| m.id.as_str()),
            Some(id),
            "{label} must find {id} first"
        );
    }
    // Windows whose corrected title differs from the menu item that opens them are found by the
    // title too, and a function is found by its corrected description.
    for (id, key) in [
        ("menu.customInfoOrdr", "SuggestionInfoOrderSettings.title"),
        ("lightning-analysis-settings", "AnalysisSettings.title"),
        ("menu.deletePersistFile", "FunctionSearch.description.menu.deletePersistFile"),
    ] {
        let title = strings["EnUs"][key].as_str().unwrap_or_else(|| panic!("{key}"));
        let found = function_search::search(title, Language::EnUs);
        assert!(found.iter().any(|m| m.id == id), "{title} must find {id}");
    }
}

/// 引擎列表, the 引擎设置 window's page that the engine menu's 引擎设置(Alt+X) opens, is found by
/// its navigation name in every language and leads to that menu item.
#[test]
fn engine_list_page_is_found_by_its_name() {
    let id = "engine.configuration";
    let found = function_search::search("", Language::EnUs).into_iter().find(|m| m.id == id).expect(id);
    assert_eq!((found.target, found.path.iter().map(String::as_str).collect::<Vec<_>>()),
        (FunctionTarget::Window, vec!["FunctionSearch.path.engineMenu", "Menu.engineSettings"]));
    let strings = java_strings();
    for (language, table) in [(Language::ZhCn, "ZhCn"), (Language::ZhTw, "ZhTw"), (Language::EnUs, "EnUs"),
        (Language::JaJp, "JaJp"), (Language::KoKr, "KoKr"), (Language::ThTh, "ThTh")] {
        let name = strings[table]["AutoSetup.navEngineList"].as_str().unwrap_or_else(|| panic!("{table}"));
        assert!(function_search::search(name, language).iter().any(|m| m.id == id), "{table}: {name} must find {id}");
    }
}

/// 设置's 达到分析限制时提示 (this product's switch for the analysis limit notice) is found by its
/// menu name and by the notice's own title in every language, under 设置.
#[test]
fn analysis_limit_notice_switch_is_found_by_its_name_and_the_notice_title() {
    let id = "menu.showPonderLimitTips";
    let found = function_search::search("", Language::EnUs).into_iter().find(|m| m.id == id).expect(id);
    assert_eq!((found.target, found.path.iter().map(String::as_str).collect::<Vec<_>>()),
        (FunctionTarget::Setting, vec!["Menu.settings", "Menu.showPonderLimitTips"]));
    let strings = java_strings();
    for (language, table) in [(Language::ZhCn, "ZhCn"), (Language::ZhTw, "ZhTw"), (Language::EnUs, "EnUs"),
        (Language::JaJp, "JaJp"), (Language::KoKr, "KoKr"), (Language::ThTh, "ThTh")] {
        for key in ["Menu.showPonderLimitTips", "leelaz.stopByLimitTitle"] {
            let name = strings[table][key].as_str().unwrap_or_else(|| panic!("{table} {key}"));
            assert!(function_search::search(name, language).iter().any(|m| m.id == id), "{table}: {name} must find {id}");
        }
    }
}

/// 界面主题 (this product's own row on 主题外观) is found by its title in every language and by
/// the interface themes' names, and leads to its row on the theme page.
#[test]
fn interface_theme_row_is_found_on_the_theme_page() {
    let id = "config.theme.interface";
    let browse = function_search::search("", Language::EnUs);
    let found = browse.iter().find(|m| m.id == id).expect(id);
    assert_eq!(
        (found.target, found.section, found.path.iter().map(String::as_str).collect::<Vec<_>>()),
        (FunctionTarget::Setting, Some(SettingsSection::Theme),
            vec!["Menu.settings", "Menu.comprehensiveSettings", "ConfigDialog2.modern.nav.theme", "ConfigDialog2.modern.theme.interface"]),
    );
    for (query, language) in [
        ("界面主题", Language::ZhCn), ("介面主題", Language::ZhTw), ("Interface theme", Language::EnUs),
        ("画面テーマ", Language::JaJp), ("화면 테마", Language::KoKr), ("ธีมหน้าจอ", Language::ThTh),
        ("墨蓝", Language::ZhCn), ("graphite", Language::EnUs),
    ] {
        assert_eq!(function_search::search(query, language)[0].id, id, "{query}");
    }
    assert!(function_search::search("深色模式", Language::ZhCn).iter().any(|m| m.id == id));
    // 现代, the default light theme, is found by its tile name too.
    for (query, language) in [
        ("现代", Language::ZhCn), ("現代", Language::ZhTw), ("Modern", Language::EnUs),
        ("モダン", Language::JaJp), ("모던", Language::KoKr), ("โมเดิร์น", Language::ThTh),
    ] {
        assert!(function_search::search(query, language).iter().any(|m| m.id == id), "{query}");
    }
}

/// The newer Java's 激进度 / 广度 / 候选点上限 items of 顶部工具栏 > 自定义内容, which its catalog
/// leaves out, are found under that menu by their menu text in every language.
#[test]
fn later_top_toolbar_items_lead_to_custom_items() {
    let browse = function_search::search("", Language::EnUs);
    for id in ["menu.showPDAInMenu", "menu.showWRNInMenu", "menu.showSuggestionLimit"] {
        let found = browse.iter().find(|m| m.id == id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(found.target, FunctionTarget::Setting, "{id}");
        assert_eq!(found.path[..4], ["Menu.window", "Menu.toolbar", "Menu.topToolBar", "Menu.customToolbar"], "{id}");
    }
    for (query, language, id) in [
        ("候选点上限", Language::ZhCn, "menu.showSuggestionLimit"),
        ("Max candidates", Language::EnUs, "menu.showSuggestionLimit"),
        ("工具栏广度", Language::ZhCn, "menu.showWRNInMenu"),
        ("探索幅", Language::JaJp, "menu.showWRNInMenu"),
        ("工具列激進度", Language::ZhTw, "menu.showPDAInMenu"),
    ] {
        assert!(function_search::search(query, language).iter().any(|m| m.id == id), "{query} must find {id}");
    }
}

/// 窗口 > 布局 (Java's 布局模式 renamed, with the custom layouts in it): the menu is found by every
/// built-in layout's menu text, 浮动双棋盘 leads there and no longer to 浮动棋盘模式; the first and
/// second custom layout carry Alt+8 / Alt+9; 恢复初始设置, 另存为新布局… and 布局设置… are found by
/// their titles in every language, all under 窗口 > 布局.
#[test]
fn layout_menu_items_are_found_under_layouts() {
    use FunctionTarget::*;
    let browse = function_search::search("", Language::EnUs);
    let layouts = ["Menu.window", "Menu.layouts"];
    for (id, target, shortcut, title) in [
        ("menu.layoutModeMenu", Setting, "", "Menu.layouts"),
        ("menu.custom-layout-1", Setting, "Alt+8", "FunctionSearch.title.customLayoutFirst"),
        ("menu.custom-layout-2", Setting, "Alt+9", "FunctionSearch.title.customLayoutSecond"),
        ("menu.restoreLayout", Navigation, "", "Menu.restoreLayout"),
        ("menu.saveLayoutAs", Window, "", "Menu.saveLayoutAs"),
        ("menu.layoutSettings", Window, "", "Menu.layoutSettings"),
    ] {
        let found = browse.iter().find(|m| m.id == id).unwrap_or_else(|| panic!("{id}"));
        let mut path = layouts.to_vec();
        if title != "Menu.layouts" { path.push(title); }
        assert_eq!((found.target, found.shortcut.as_str(), found.title.as_str(), found.path.iter().map(String::as_str).collect::<Vec<_>>()),
            (target, shortcut, title, path), "{id}");
    }
    let strings = java_strings();
    for (language, table) in [(Language::ZhCn, "ZhCn"), (Language::ZhTw, "ZhTw"), (Language::EnUs, "EnUs"),
        (Language::JaJp, "JaJp"), (Language::KoKr, "KoKr"), (Language::ThTh, "ThTh")] {
        for key in ["Menu.defaultView", "Menu.classicView", "Menu.minView", "Menu.extraMode3", "Menu.extraMode1",
            "Menu.extraMode2", "Menu.indepBothBoard"] {
            let name = strings[table][key].as_str().unwrap_or_else(|| panic!("{table} {key}"));
            let found = function_search::search(name, language);
            assert!(found.iter().any(|m| m.id == "menu.layoutModeMenu"), "{table}: {name} must find 布局");
            if key == "Menu.indepBothBoard" {
                assert!(found.iter().all(|m| m.id != "menu.independentBoardMode"), "{table}: {name} must not find 浮动棋盘模式");
            }
        }
    }
    for (query, language, id) in [
        ("布局设置", Language::ZhCn, "menu.layoutSettings"), ("另存为新布局", Language::ZhCn, "menu.saveLayoutAs"),
        ("恢复初始设置", Language::ZhCn, "menu.restoreLayout"), ("自定义布局 1", Language::ZhCn, "menu.custom-layout-1"),
        ("Layout settings", Language::EnUs, "menu.layoutSettings"), ("Save as new layout", Language::EnUs, "menu.saveLayoutAs"),
        ("佈局設定", Language::ZhTw, "menu.layoutSettings"), ("新しいレイアウトとして保存", Language::JaJp, "menu.saveLayoutAs"),
        ("布局模式", Language::ZhCn, "menu.layoutModeMenu"),
    ] {
        assert_eq!(function_search::search(query, language).first().map(|m| m.id.as_str()), Some(id), "{query}");
    }
}

/// This product's 自定义内容 items for the toolbar controls Java gave no switch are found under
/// their toolbar's 自定义内容 by the text the control shows, in every language.
#[test]
fn own_toolbar_items_lead_to_custom_items() {
    let browse = function_search::search("", Language::EnUs);
    let strings = java_strings();
    for (id, bar, text) in [
        ("menu.showAiCoachButton", "Menu.topToolBar", "Menu.aiCoach"),
        ("menu.showCommentaryButton", "Menu.topToolBar", "Menu.aiCommentary"),
        ("menu.showKomi", "Menu.topToolBar", "GameInfoDialog.komi"),
        ("menu.showOnlineKifuButton", "Menu.topToolBar", "OnlineKifu.title"),
        ("menu.showStrengthButton", "Menu.topToolBar", "Menu.playerStrengthEstimateButton"),
        ("menu.showAutoSetupButton", "Menu.topToolBar", "Menu.engineSettingsButton"),
        ("menu.customToolbar.remoteCompute", "Menu.bottomToolBar", "Menu.remoteCompute"),
        ("menu.customToolbar.downloadWeight", "Menu.bottomToolBar", "BottomToolbar.downloadWeight"),
    ] {
        let found = browse.iter().find(|m| m.id == id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(found.target, FunctionTarget::Setting, "{id}");
        assert_eq!(found.path, ["Menu.window", "Menu.toolbar", bar, "Menu.customToolbar", text], "{id}");
        for (language, table) in [(Language::ZhCn, "ZhCn"), (Language::ZhTw, "ZhTw"), (Language::EnUs, "EnUs"),
            (Language::JaJp, "JaJp"), (Language::KoKr, "KoKr"), (Language::ThTh, "ThTh")] {
            let name = strings[table][text].as_str().unwrap_or_else(|| panic!("{table} {text}"));
            assert!(function_search::search(name, language).iter().any(|m| m.id == id), "{table}: {name} must find {id}");
        }
    }
    // The windows and actions those controls open keep the first place for their own names.
    for (query, language, id) in [
        ("远程算力", Language::ZhCn, "engine.remote"),
        ("AI 陪练", Language::ZhCn, "game.ai-coach"),
        ("引擎设置", Language::ZhCn, "engine.configuration"),
        ("引擎設定", Language::ZhTw, "engine.configuration"),
        ("Engine settings", Language::EnUs, "engine.configuration"),
        ("エンジン設定", Language::JaJp, "engine.configuration"),
        ("엔진 설정", Language::KoKr, "engine.configuration"),
        ("การตั้งค่าเอนจิน", Language::ThTh, "engine.configuration"),
    ] {
        assert_eq!(function_search::search(query, language)[0].id, id, "{query}");
    }
    // The old button name still finds the toolbar switch.
    for (query, language) in [("一键设置按钮", Language::ZhCn), ("Setup button", Language::EnUs)] {
        assert!(function_search::search(query, language).iter().any(|m| m.id == "menu.showAutoSetupButton"), "{query}");
    }
}

/// Settings that live inside a dialog or a child window (开局广度 / 开局激进度 of 引擎对局, 分阶段 of
/// 棋力评估, 训练方式 of AI 陪练 and the three 打开棋谱后此窗口 choices) and the action that shows or
/// hides the win rates beside the names are found by what they are called in every language; a
/// catalog dumped again from Java (tools/function_catalog) would lose them.
#[test]
fn settings_inside_dialogs_and_windows_are_found() {
    use FunctionTarget::*;
    let browse = function_search::search("", Language::EnUs);
    for (id, target, path) in [
        ("match.opening-wrn", Setting, vec!["Menu.game", "Menu.newGame", "Menu.newEngineGame", "NewEngineGameDialog.lblOpeningWrn"]),
        ("match.opening-pda", Setting, vec!["Menu.game", "Menu.newGame", "Menu.newEngineGame", "NewEngineGameDialog.lblOpeningPda"]),
        ("strength.phase-bounds", Setting, vec!["Menu.analyze", "Menu.playerStrengthEstimate", "PlayerStrengthEstimate.tab.phases"]),
        ("humansl.training-mode", Setting, vec!["Menu.aiCoach", "HumanSlTraining.mode"]),
        ("fox.after-get", Setting, vec!["Menu.sync", "Menu.foxKifu", "FoxKifuDownload.lblAfterGet"]),
        ("tencent.after-get", Setting, vec!["Menu.sync", "Menu.tencentKifu", "TencentKifuDownload.lblAfterGet"]),
        ("ogs.after-get", Setting, vec!["Menu.sync", "Menu.ogsKifu", "TencentKifuDownload.lblAfterGet"]),
        ("board.name-winrates", Action, vec!["FunctionSearch.path.board", "NameWinrates.title"]),
    ] {
        let found = browse.iter().find(|m| m.id == id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!((found.target, found.section, found.path.iter().map(String::as_str).collect::<Vec<_>>()), (target, None, path), "{id}");
    }
    for (query, language, id) in [
        ("开局广度", Language::ZhCn, "match.opening-wrn"), ("开局激进度", Language::ZhCn, "match.opening-pda"),
        ("opening breadth", Language::EnUs, "match.opening-wrn"), ("開始時の積極性", Language::JaJp, "match.opening-pda"),
        ("分阶段", Language::ZhCn, "strength.phase-bounds"), ("阶段分界", Language::ZhCn, "strength.phase-bounds"),
        ("phase boundaries", Language::EnUs, "strength.phase-bounds"),
        ("姓名旁胜率", Language::ZhCn, "board.name-winrates"), ("win rates beside names", Language::EnUs, "board.name-winrates"),
        ("训练方式", Language::ZhCn, "humansl.training-mode"), ("边下边提醒", Language::ZhCn, "humansl.training-mode"),
        ("training mode", Language::EnUs, "humansl.training-mode"),
        ("OGS 打开棋谱后此窗口", Language::ZhCn, "ogs.after-get"), ("OGS after opening a game", Language::EnUs, "ogs.after-get"),
        ("野狐 打开棋谱后此窗口", Language::ZhCn, "fox.after-get"), ("腾讯 打开棋谱后此窗口", Language::ZhCn, "tencent.after-get"),
        ("Tencent after opening a game", Language::EnUs, "tencent.after-get"), ("野狐棋譜 棋譜を開いた後", Language::JaJp, "fox.after-get"),
    ] {
        assert_eq!(function_search::search(query, language).first().map(|m| m.id.as_str()), Some(id), "{query}");
    }
}

#[test]
fn curated_pinyin_and_distinct_cross_language_intents() {
    for (query, id) in [
        ("quanzhong", "weights.download"), ("qz", "weights.download"),
        ("全盘深度分析", "whole-game-deep-analysis"), ("批量分析", "batch-analysis"),
        ("配置同步", "sync.settings"), ("远程算力", "engine.remote"),
        ("引擎选择", "engine.select"), ("最近棋谱", "files.recent"), ("快速启动", "tools.quick-start"),
        ("终止人机对局", "game.stop-human"), ("暂停分析", "analysis.toggle"),
    ] {
        assert_eq!(function_search::search(query, Language::EnUs)[0].id, id, "{query}");
    }
    // Board synchronization: both tools lead; the caller keeps the one the platform offers.
    for query in ["lianpan", "同步棋盘"] {
        let top: Vec<String> = function_search::search(query, Language::EnUs).iter().take(2).map(|m| m.id.clone()).collect();
        assert_eq!(top, ["menu.readBoardJava", "sync.board"], "{query}");
    }
    assert!(function_search::search("GTP", Language::JaJp).iter().any(|m| m.id == "config.engine.always-gtp"));
}

#[test]
fn every_java_title_finds_its_function() {
    // Java FunctionSearchTest.everyLocalizedDestinationCanBeRenderedAndFoundByItsRealTitle.
    let strings = java_strings();
    let browse = function_search::search("", Language::EnUs);
    for (language, name) in [
        (Language::EnUs, "EnUs"), (Language::ZhCn, "ZhCn"), (Language::ZhTw, "ZhTw"),
        (Language::JaJp, "JaJp"), (Language::KoKr, "KoKr"), (Language::ThTh, "ThTh"),
    ] {
        for function in &browse {
            let title = strings[name][&function.title].as_str().unwrap_or_else(|| panic!("{name}: {}", function.title));
            assert!(
                function_search::search(title, language).iter().any(|m| m.id == function.id),
                "{name}: {title} must find {}", function.id
            );
        }
    }
}

/// The search shows every result's title, path and description as text in every interface
/// language, never as the resource key (FunctionSearchDialog renders them from the bundles).
#[test]
fn every_function_shows_its_texts_in_every_language() {
    let strings = java_strings();
    for name in ["EnUs", "ZhCn", "ZhTw", "JaJp", "KoKr", "ThTh"] {
        for function in function_search::search("", Language::EnUs) {
            for key in [&function.title, &function.description].into_iter().chain(&function.path) {
                assert!(strings[name][key.as_str()].is_string(), "{name}: {} shows {key}", function.id);
            }
        }
    }
}

#[test]
fn nfkc_whitespace_case_and_accents_retain_meaningful_marks() {
    let search = index(&[("weights.download.title", "Ｕｐｄａｔｅ\u{00a0}Ｗｅｉｇｈｔ"),
        ("weights.download.description", "Official café weights")]);
    assert_eq!(ranked(search.search(" update\u{2003}weight ", Language::EnUs)), one(MatchLevel::Exact));
    assert!(search.search("cafe", Language::EnUs).is_empty());
    assert_eq!(ranked(search.search("café", Language::EnUs)), one(MatchLevel::Phrase));
    assert_eq!(ranked(search.search("cafe\u{301}", Language::EnUs)), one(MatchLevel::Phrase));
}

#[test]
fn multilingual_strong_alias_outranks_active_language_weak_alias() {
    let search = FunctionIndex::new(vec![entry("engine.acceleration"), entry("settings.black-winrate")], vec![
        bundle("en_US", &[("engine.acceleration.title", "Turbo setup"),
            ("settings.black-winrate.title", "Black display"), ("settings.black-winrate.weak", "gpu")]),
        bundle("zh_CN", &[("engine.acceleration.title", "显卡配置"),
            ("engine.acceleration.strong", "显卡加速|gpu"), ("settings.black-winrate.title", "黑方显示")]),
        bundle("", &[("engine.acceleration.title", "Turbo setup"), ("settings.black-winrate.title", "Black display")]),
    ]);
    assert_eq!(ranked(search.search("gpu", Language::EnUs)), vec![
        ("engine.acceleration".into(), MatchLevel::Exact), ("settings.black-winrate".into(), MatchLevel::WeakAlias)]);
    assert_eq!(ranked(search.search("显卡加速", Language::EnUs)), vec![("engine.acceleration".into(), MatchLevel::Exact)]);
}

#[test]
fn tokens_use_and_across_fields_and_languages() {
    let search = FunctionIndex::new(vec![entry("weights.download")], vec![
        bundle("en_US", &[("weights.download.title", "Official weights"),
            ("weights.download.description", "Download models"), ("category", "engine"), ("path", "Settings")]),
        bundle("zh_CN", &[("weights.download.title", "官方权重")]),
    ]);
    for query in ["download weights", "weights download", "download 权重"] {
        assert_eq!(ranked(search.search(query, Language::EnUs)), one(MatchLevel::Words));
    }
    assert!(search.search("download missing", Language::EnUs).is_empty());
}

#[test]
fn typo_transposition_insertion_deletion_substitution_and_length_boundaries() {
    let search = index(&[("weights.download.title", "weights")]);
    for query in ["weihgts", "weigths", "weightss", "weighxs"] {
        assert_eq!(ranked(search.search(query, Language::EnUs)), one(MatchLevel::Typo), "{query}");
    }
    for query in ["wet", "wets", "wigt"] { assert!(search.search(query, Language::EnUs).is_empty()); }
    let deletion = index(&[("weights.download.title", "weight")]);
    assert_eq!(ranked(deletion.search("wight", Language::EnUs)), one(MatchLevel::Typo));
    let short = index(&[("weights.download.title", "cat")]);
    assert!(short.search("cot", Language::EnUs).is_empty());
}

#[test]
fn duplicate_ids_collapse_to_the_best_single_match_including_browse() {
    let search = FunctionIndex::new(vec![entry("weights.download"), entry("weights.download")], vec![
        bundle("en_US", &[("weights.download.title", "Download weights")]),
    ]);
    assert_eq!(ranked(search.search("download weights", Language::EnUs)), one(MatchLevel::Exact));
    assert_eq!(ranked(search.search("\u{2003}", Language::EnUs)), one(MatchLevel::Words));
    let mut stronger = entry("weights.download");
    stronger.title = "other.title".into();
    let search = FunctionIndex::new(vec![entry("weights.download"), stronger], vec![
        bundle("en_US", &[("weights.download.title", "Download weights now"), ("other.title", "weights")]),
    ]);
    assert_eq!(ranked(search.search("weights", Language::EnUs)), one(MatchLevel::Exact));
}

#[test]
fn title_and_strong_alias_phrase_outrank_description_regardless_of_field_order() {
    let search = FunctionIndex::new(vec![entry("a-description"), entry("z-alias"), entry("y-title")], vec![
        bundle("en_US", &[("a-description.title", "Device configuration"), ("a-description.description", "Configure gpu"),
            ("z-alias.title", "Acceleration"), ("z-alias.description", "Configure gpu"), ("z-alias.strong", "gpu acceleration"),
            ("y-title.title", "gpu setup")]),
    ]);
    assert_eq!(ranked(search.search("gpu", Language::EnUs)), vec![
        ("y-title".into(), MatchLevel::Phrase), ("z-alias".into(), MatchLevel::Phrase),
        ("a-description".into(), MatchLevel::Phrase)]);
}

#[test]
fn active_language_breaks_equal_score_ties_before_id() {
    let search = FunctionIndex::new(vec![entry("a-chinese"), entry("z-english")], vec![
        bundle("en_US", &[("a-chinese.title", "Other"), ("z-english.title", "Device setup")]),
        bundle("zh_CN", &[("a-chinese.title", "Device setup"), ("z-english.title", "Other")]),
    ]);
    assert_eq!(search.search("Device", Language::EnUs)[0].id, "z-english");
    assert_eq!(search.search("Device", Language::ZhCn)[0].id, "a-chinese");
    assert_eq!(search.search("Device", Language::ZhTw)[0].id, "a-chinese");
    assert_eq!(search.search("Device", Language::EnUs).iter().map(|m| &m.id).collect::<HashSet<_>>().len(), 2);
}

#[test]
fn cross_locale_aggregate_distance_uses_the_worst_token_distance() {
    let search = FunctionIndex::new(vec![entry("a-root"), entry("z-active")], vec![
        bundle("en_US", &[("a-root.title", "first")]),
        bundle("zh_TW", &[("z-active.title", "first")]),
        bundle("", &[("a-root.description", "second")]),
        bundle("zh_CN", &[("z-active.description", "second")]),
    ]);
    assert_eq!(search.search("first second", Language::EnUs)[0].id, "a-root");
    assert_eq!(search.search("first second", Language::ZhCn)[0].id, "z-active");
}

/// 综合设置 > 对局与操作 > 开局库 (this product's group, tagged 仅五子棋) is a 对局与操作 setting found by
/// the name the group shows, in every language.
#[test]
fn the_opening_library_group_is_found_by_its_name() {
    for (language, name) in [(Language::ZhCn, "开局库"), (Language::ZhTw, "開局庫"), (Language::EnUs, "Opening library"),
        (Language::JaJp, "開局ライブラリ"), (Language::KoKr, "오프닝 라이브러리"), (Language::ThTh, "คลังหมากเปิด")] {
        let found = function_search::search(name, language);
        let entry = found.iter().find(|m| m.id == "config.play.opening-library");
        assert!(entry.is_some_and(|m| m.target == FunctionTarget::Setting && m.section == Some(SettingsSection::Play)),
            "{name} must find the 开局库 group: {:?}", found.iter().map(|m| &m.id).collect::<Vec<_>>());
    }
}
