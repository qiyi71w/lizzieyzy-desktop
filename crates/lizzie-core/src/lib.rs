//! LizzieYzy Next domain core. Independent of Tauri, the WebView and any UI toolkit.
//!
//! - [`record`]: game record tree and node semantics (document and rules).
//! - [`availability`]: 功能可用性表: the features a record's 棋类 cannot use, and why.
//! - [`formats`]: SGF / GIB reading into candidate records, SGF writing and exports, pictures.
//! - [`browse`]: where browsing commands land.
//! - [`workbench`]: application flow: open document, browsing position, open and save requests,
//!   engines, settings, Java import.
//! - [`settings`]: committed settings and application data files.
//! - [`layout`]: 布局: built-in and custom layouts, their definitions and the upgrade of earlier
//!   layout settings.
//! - [`java_import`]: reading the fixed Java program's configuration for an explicit import.
//! - [`recovery`]: 存档与读档 slots and the automatic saves.
//! - [`viewpoint`]: whose win rate and score lead the displays and exports show.
//! - [`api`]: the typed cross-language contract.
//! - [`engine`]: engine settings, GTP protocol, running engine instances and processes.
//! - [`resources`]: engine resources: trusted catalog, machine detection, recommendation,
//!   acquisition and verification.
//! - [`web_board`]: Web 旁观's viewer messages and board stream.
//! - [`online`]: 在线棋谱 / 弈客直播 sources (link classification, 弈客 REST, live protocols).
//! - [`diagnostics`]: 诊断与日志's switches and the 完整日志 session.

pub mod api;
pub mod availability;
pub mod appearance;
pub mod browse;
pub mod commentary;
pub mod cloud;
pub mod contribution;
pub mod display;
pub mod diagnostics;
pub mod engine;
pub mod formats;
pub mod fox;
pub mod fox_kifu;
pub mod function_search;
pub mod humansl;
pub mod java_import;
pub mod kifu_web;
pub mod layout;
pub mod ogs_kifu;
pub mod online;
pub mod openings;
pub mod play;
pub mod quick_links;
pub mod readboard;
pub mod record;
pub mod recovery;
pub mod resources;
pub mod sanitize;
pub mod scoring;
pub mod settings;
pub mod stone_sound;
pub mod storage;
pub mod strength;
pub mod tencent_kifu;
pub mod tsumego;
pub mod update;
pub mod version;
pub mod viewpoint;
pub mod web_board;
pub mod workbench;
