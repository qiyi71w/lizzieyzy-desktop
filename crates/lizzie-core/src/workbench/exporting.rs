//! 文件 > 更多保存 and the clipboard copies as application operations.
//!
//! A record export is captured like a save (`SgfSaveCoordinator.chooseAndSave` captures on the
//! event thread) and written by the same serial writer; its receipt ([`Workbench::complete_save`])
//! confirms no revision. Pictures are written by the adapter; the workbench remembers the folder.

use std::path::{Path, PathBuf};

use super::analysis::AnalysisStore;
use super::{PendingSave, SaveJob, Workbench};
use crate::api::{CommentLabels, ExportKind, NodeAnalysisView};
use crate::formats::sgf_write::{self, Analysis, Export};
use crate::formats::winrate_comment::{self, NodeEval};
use crate::record::{DocumentEdit, GameRecord, GameType, NodeId, NodeKind, Stone, ROOT};
use crate::viewpoint::Viewpoint;

fn eval(a: &NodeAnalysisView) -> NodeEval {
    NodeEval {
        engine: a.engine.clone(),
        visits: a.visits,
        winrate: a.winrate,
        score_lead: a.score_lead,
        score_stdev: a.score_stdev,
        komi: Some(a.komi),
        // Live results carry no PDA or breadth of their own; the store keeps them.
        pda: 0.0,
        wrn: None,
        to_play: a.to_play,
    }
}

/// The root `DZ` a save writes (SGFParser.java:1443-1470); a record with neither mark gets none.
#[derive(Clone, Copy)]
pub(super) enum SaveMark {
    /// An engine game, scored by no engine (`Y`), Black's (`KB`) or White's (`KW`).
    EngineGame(Option<Stone>),
    /// `G`: a KataGo record (`Board.isKataBoard`).
    KataGo,
}

impl SaveMark {
    pub(super) fn tag(self) -> &'static str {
        match self {
            SaveMark::EngineGame(Some(Stone::White)) => "KW",
            SaveMark::EngineGame(Some(Stone::Black)) => "KB",
            SaveMark::EngineGame(None) => "Y",
            SaveMark::KataGo => "G",
        }
    }
}

/// A string of the fixed-Java localization catalog the UI uses, not a second string table.
/// `tools/extract_java_strings.py` collects the keys passed here.
pub(super) fn java_text(language: crate::settings::Language, key: &str) -> String {
    static CATALOG: std::sync::LazyLock<serde_json::Value> = std::sync::LazyLock::new(|| {
        serde_json::from_str(include_str!("../../../../ui/src/i18n/javaStrings.json"))
            .expect("bundled Java localization catalog")
    });
    CATALOG["strings"][table(language)][key]
        .as_str()
        .expect("Java string in every bundled locale")
        .to_string()
}

/// A string of this product's own key table the UI uses (`ui/src/i18n/productStrings.json`), for
/// text the core writes that has no Java counterpart.
pub(super) fn product_text(language: crate::settings::Language, key: &str) -> String {
    static TABLE: std::sync::LazyLock<serde_json::Value> = std::sync::LazyLock::new(|| {
        serde_json::from_str(include_str!("../../../../ui/src/i18n/productStrings.json"))
            .expect("bundled product string table")
    });
    TABLE["strings"][table(language)][key]
        .as_str()
        .expect("product string in every bundled locale")
        .to_string()
}

/// The bundled tables' name for an interface language.
fn table(language: crate::settings::Language) -> &'static str {
    use crate::settings::Language;
    match language {
        Language::System | Language::ZhCn => "ZhCn",
        Language::EnUs => "EnUs",
        Language::KoKr => "KoKr",
        Language::JaJp => "JaJp",
        Language::ZhTw => "ZhTw",
        Language::ThTh => "ThTh",
    }
}

fn comment_labels(language: crate::settings::Language) -> CommentLabels {
    CommentLabels {
        black: java_text(language, "SGFParse.black"),
        white: java_text(language, "SGFParse.white"),
        winrate: java_text(language, "SGFParse.winrate"),
        lead: java_text(language, "SGFParse.leadJustScore"),
        lead_with_komi: java_text(language, "SGFParse.leadWithKomi"),
        stdev: java_text(language, "SGFParse.stdev"),
        playouts: java_text(language, "SGFParse.playouts"),
        komi: java_text(language, "SGFParse.komi"),
        pda: java_text(language, "SGFParse.pda"),
        wrn: java_text(language, "SGFParse.wrn"),
    }
}

impl Workbench {
    /// The node's analysis as its comment summary states it; a Gomoku record's has no komi.
    fn node_eval(&self, rec: &GameRecord, store: &AnalysisStore, id: NodeId) -> Option<NodeEval> {
        let mut a = eval(store.get(rec, id)?);
        if rec.game_type() == GameType::Gomoku {
            a.komi = None;
        }
        a.pda = store.pda(id);
        a.wrn = store.wrn(id);
        (a.visits > 0).then_some(a)
    }

    /// The open record's secondary-engine results where they take part in its comments: in
    /// 双引擎模式 only.
    fn comment_secondary(&self) -> Option<&AnalysisStore> {
        self.double_engine().then_some(&self.secondary_store)
    }

    /// The node's comment with its analysis summary (`formatComment`); a node `secondary`
    /// analysed gets that engine's summary instead (`formatComment2`), its changes taken against
    /// the secondary engine's result of the previous node.
    fn formatted_comment(
        &self,
        rec: &GameRecord,
        store: &AnalysisStore,
        secondary: Option<&AnalysisStore>,
        id: NodeId,
        labels: &CommentLabels,
    ) -> Option<String> {
        let store = secondary.filter(|s| self.node_eval(rec, s, id).is_some()).unwrap_or(store);
        let a = self.node_eval(rec, store, id)?;
        let previous = rec.node(id).parent.map(|p| self.node_eval(rec, store, p));
        Some(winrate_comment::format(
            labels,
            Viewpoint::from(&self.config.display),
            &a,
            previous.as_ref().map(Option::as_ref),
            &rec.node(id).comment,
        ))
    }

    /// Both engines' saved-analysis payloads (`LZ`/`LZOP`, `LZ2`/`LZOP2`) of the open record;
    /// none for results made with a komi the record does not keep.
    fn write_payloads<T>(&self, write: impl FnOnce(Analysis) -> T) -> T {
        let rec = &self.doc.record;
        let saved = !self.results_for_another_komi();
        let primary = |id| saved.then(|| self.store.payload(rec, id)).flatten();
        let secondary = |id| saved.then(|| self.secondary_store.payload(rec, id)).flatten();
        write(Analysis {
            primary: &primary,
            secondary: &secondary,
        })
    }

    /// Whether the stores hold results made with a komi the record does not keep: 局部研究's
    /// 平衡贴目 or a komi typed there. Saves and exports carry none of them, as the record they
    /// write keeps the game komi.
    fn results_for_another_komi(&self) -> bool {
        self.tsumego_studying() && self.komi != self.doc.record.info.komi
    }

    /// The comment pane while an engine is loaded (`LizzieFrame.appendComment` writes the
    /// summary into the current move's comment; `setComment` shows the previous move's while
    /// the current one has neither comment nor summary yet). A game of an engine match shows its
    /// own summaries ([`Workbench::match_comment_pane`]).
    pub(super) fn comment_with_analysis(&self) -> Option<String> {
        if let Some(shown) = self.match_comment_pane() {
            return Some(crate::commentary::codec::remove_blocks(&shown));
        }
        if !self.config.record.append_winrate_to_comment || self.engines.foreground().is_none() {
            return None;
        }
        let rec = &self.doc.record;
        let labels = comment_labels(self.active_language);
        let summary = |id: NodeId| {
            (id != ROOT && rec.node(id).kind != NodeKind::Snapshot)
                .then(|| self.formatted_comment(rec, &self.store, self.comment_secondary(), id, &labels))
                .flatten()
        };
        summary(self.cursor).or_else(|| {
            let parent = rec.parent(self.cursor)?;
            (rec.node(self.cursor).comment.is_empty() && self.engines.analysing(self.doc.id, self.cursor))
                .then(|| summary(parent).unwrap_or_else(|| rec.node(parent).comment.clone()))
        }).map(|s| crate::commentary::codec::remove_blocks(&s))
    }

    /// Java mutates move comments on save, but never snapshot comments. Do so through the
    /// document's write entry before capturing the revision that the save will confirm. The
    /// comments belong to the admitted save itself (`SGFParser.prepareCommentForSave` writes
    /// `data.comment` without the Fox session's mutation guard), so they are not refused while
    /// Fox owns the board. An engine game's comments stay as they are (SGFParser.java:1556).
    pub(super) fn prepare_save_comments(&mut self) {
        if self.pk_board_view().is_some() || self.results_for_another_komi() {
            return;
        }
        let edits = self.save_comment_edits(&self.doc.record, &self.store, self.comment_secondary());
        for edit in edits {
            self.apply_edit(edit).expect("save comments target existing nodes");
        }
    }

    /// The comment edits a save of `rec` makes when 记录选点信息到评论中 is on.
    pub(super) fn save_comment_edits(
        &self,
        rec: &GameRecord,
        store: &AnalysisStore,
        secondary: Option<&AnalysisStore>,
    ) -> Vec<DocumentEdit> {
        if !self.config.record.append_winrate_to_comment {
            return Vec::new();
        }
        let labels = comment_labels(self.active_language);
        let mut pending = vec![ROOT];
        let mut edits = Vec::new();
        while let Some(id) = pending.pop() {
            let node = rec.node(id);
            pending.extend(node.children.iter().copied());
            if id != ROOT && node.kind != NodeKind::Snapshot {
                if let Some(comment) = self.formatted_comment(rec, store, secondary, id, &labels).filter(|c| *c != node.comment) {
                    edits.push(DocumentEdit::SetComment { node: id, comment });
                }
            }
        }
        edits
    }
    /// The export text of the current record.
    pub fn export_text(&self, kind: ExportKind, labels: &CommentLabels) -> String {
        let rec = &self.doc.record;
        match kind {
            ExportKind::Raw => self.write_payloads(|a| sgf_write::write_export_analyzed(rec, &Export::Raw, Some(a))),
            ExportKind::Branch => sgf_write::write_export(rec, &Export::Branch { current: self.cursor }),
            ExportKind::RawWithComments => {
                // The store is the one BoardData result: imported data was loaded into it and
                // live analysis replaces it only when stronger.
                let saved = !self.results_for_another_komi();
                let comment = |id| saved.then(|| self.formatted_comment(rec, &self.store, self.comment_secondary(), id, labels)).flatten();
                self.write_payloads(|a| {
                    sgf_write::write_export_analyzed(rec, &Export::RawWithComments { comment: &comment }, Some(a))
                })
            }
        }
    }

    /// Captures export `kind` of the current record for the serial writer, like
    /// [`Workbench::begin_save`].
    pub fn begin_export(&mut self, kind: ExportKind, labels: &CommentLabels, path: &str) -> SaveJob {
        let ticket = self.next_save;
        self.next_save += 1;
        self.saves.push(PendingSave {
            ticket,
            document: self.doc.id,
            revision: self.doc.revision,
            path: path.to_string(),
            export: Some(kind),
            tsumego_problem_export: false,
            tsumego_problem_revision: None,
        });
        SaveJob {
            ticket,
            path: PathBuf::from(path),
            text: self.export_text(kind, labels),
            create_parent: false,
        }
    }

    /// 复制棋谱到剪贴板 (`SGFParser.saveToString(false)`): the record as a save writes it.
    pub fn record_text(&self, application: &str) -> String {
        if self.results_for_another_komi() {
            let none = AnalysisStore::default();
            return self.analyzed_text(&self.doc.record, &none, None, None, application, self.save_mark());
        }
        self.analyzed_text(
            &self.doc.record,
            &self.store,
            Some(&self.secondary_store),
            self.comment_secondary(),
            application,
            self.save_mark(),
        )
    }

    /// The mark a save of the open document writes: the engine-game marks while it is an engine
    /// game, else `G` for a KataGo record ([`Workbench::kata_record`]) or one marked as such.
    pub(super) fn save_mark(&self) -> Option<SaveMark> {
        if let Some(pk) = self.pk_board_view() {
            return Some(SaveMark::EngineGame(pk.score_side));
        }
        (self.kata_board == Some(self.doc.id) || self.kata_record(&self.store, &self.secondary_store))
            .then_some(SaveMark::KataGo)
    }

    /// `leelaz.isKatago || board.isKataBoard` (SGFParser.java:1465) for a record with no marks of
    /// its own: the foreground engine is KataGo, or the stores hold KataGo data, live, read from
    /// the record or from an analysis process (MoveData.java:543/563, AnalysisEngine.java:1223).
    pub(super) fn kata_record(&self, store: &AnalysisStore, secondary: &AnalysisStore) -> bool {
        self.engines.foreground().is_some_and(|f| self.engines.is_katago(f)) || store.has_scores() || secondary.has_scores()
    }

    /// `rec` as a save writes it: `store`'s and `payload_secondary`'s analysis payloads, `mark` as
    /// the root `DZ` and, when 记录选点信息到评论中 is on and `rec` is no engine game, the comments
    /// with `store`'s (or `comment_secondary`'s) summary (SGFParser.java:1443-1470, 1556).
    pub(super) fn analyzed_text(
        &self,
        rec: &GameRecord,
        store: &AnalysisStore,
        payload_secondary: Option<&AnalysisStore>,
        comment_secondary: Option<&AnalysisStore>,
        application: &str,
        mark: Option<SaveMark>,
    ) -> String {
        let labels = comment_labels(self.active_language);
        let engine_game = matches!(mark, Some(SaveMark::EngineGame(_)));
        let comment = |id| {
            (!engine_game && self.config.record.append_winrate_to_comment && id != ROOT && rec.node(id).kind != NodeKind::Snapshot)
                .then(|| self.formatted_comment(rec, store, comment_secondary, id, &labels))
                .flatten()
        };
        let primary = |id| store.payload(rec, id);
        let secondary = |id| payload_secondary.and_then(|s| s.payload(rec, id));
        let analysis = Analysis { primary: &primary, secondary: &secondary };
        sgf_write::write_analyzed(rec, application, analysis, &comment, mark.map(SaveMark::tag))
    }

    /// Where the picture chooser starts: the last picture folder, else the last record folder
    /// (`filesystem.optString("last-image-folder", last-folder)`).
    pub fn picture_folder(&self) -> Option<String> {
        self.persisted
            .last_image_folder
            .clone()
            .or_else(|| self.persisted.last_folder.clone())
    }

    /// The picture chooser was confirmed with `path` (`filesystem.put("last-image-folder", …)`,
    /// before the write and any replace prompt).
    pub fn remember_picture_folder(&mut self, path: &str) {
        if let Some(parent) = Path::new(path).parent().filter(|p| !p.as_os_str().is_empty()) {
            let folder = parent.to_string_lossy().into_owned();
            if self.persisted.last_image_folder.as_deref() != Some(&folder) {
                self.persisted.last_image_folder = Some(folder);
                let _ = self.save_persisted();
            }
        }
    }
}
