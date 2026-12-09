//! Java EngineManager.writeToFile (1840–2011), fillEngineGameSettingStrings (1449–1549),
//! and SGFParser.formatCommentPk (2546–2689). Text comes from the fixed Java bundles.
use super::*;

impl Workbench {
    pub(super) fn match_text(&self, key: &str) -> String {
        use super::super::exporting::java_text;
        let language = self.active_language;
        match key {
            "EngineManager.doublePassFileName" => java_text(language, "EngineManager.doublePassFileName"),
            "EngineManager.outOfMoveFileName" => java_text(language, "EngineManager.outOfMoveFileName"),
            "Leelaz.black" => java_text(language, "Leelaz.black"),
            "Leelaz.white" => java_text(language, "Leelaz.white"),
            "Leelaz.win" => java_text(language, "Leelaz.win"),
            "Leelaz.result" => java_text(language, "Leelaz.result"),
            // A Gomoku draw (the Go 终局点目 keeps ScoreResult.draw): this product's word.
            "EngineGameInfo.gomokuDraw" => super::super::exporting::product_text(language, key),
            "SGFParse.seconds" => java_text(language, "SGFParse.seconds"),
            "SGFParse.black" => java_text(language, "SGFParse.black"),
            "SGFParse.white" => java_text(language, "SGFParse.white"),
            "SGFParse.winrate" => java_text(language, "SGFParse.winrate"),
            "SGFParse.leadWithKomi" => java_text(language, "SGFParse.leadWithKomi"),
            "SGFParse.leadJustScore" => java_text(language, "SGFParse.leadJustScore"),
            "SGFParse.stdev" => java_text(language, "SGFParse.stdev"),
            "SGFParse.playouts" => java_text(language, "SGFParse.playouts"),
            "SGFParse.komi" => java_text(language, "SGFParse.komi"),
            "SGFParse.pda" => java_text(language, "SGFParse.pda"),
            "SGFParse.wrn" => java_text(language, "SGFParse.wrn"),
            "SGFParse.moveTime" => java_text(language, "SGFParse.moveTime"),
            "SGFParse.startGameSgf" => java_text(language, "SGFParse.startGameSgf"),
            "SGFParse.blackTotalTime" => java_text(language, "SGFParse.blackTotalTime"),
            "SGFParse.whiteTotalTime" => java_text(language, "SGFParse.whiteTotalTime"),
            "SGFParse.totalVisits" => java_text(language, "SGFParse.totalVisits"),
            "LizzieFrame.currentRules.chinese" => java_text(language, "LizzieFrame.currentRules.chinese"),
            "LizzieFrame.currentRules.chn-ancient" => java_text(language, "LizzieFrame.currentRules.chn-ancient"),
            "LizzieFrame.currentRules.goe" => java_text(language, "LizzieFrame.currentRules.goe"),
            "MatchRules.option.japaneseKorean" => java_text(language, "MatchRules.option.japaneseKorean"),
            "MatchRules.option.agaBga" => java_text(language, "MatchRules.option.agaBga"),
            "MatchRules.option.newZealand" => java_text(language, "MatchRules.option.newZealand"),
            "MatchRules.option.trompTaylor" => java_text(language, "MatchRules.option.trompTaylor"),
            "MatchRules.sgf.begin" => java_text(language, "MatchRules.sgf.begin"),
            "MatchRules.sgf.end" => java_text(language, "MatchRules.sgf.end"),
            "MatchRules.details.target" => java_text(language, "MatchRules.details.target"),
            "MatchRules.details.side" => java_text(language, "MatchRules.details.side"),
            "MatchRules.details.status" => java_text(language, "MatchRules.details.status"),
            "MatchRules.details.actual" => java_text(language, "MatchRules.details.actual"),
            "MatchRules.details.unavailable" => java_text(language, "MatchRules.details.unavailable"),
            "MatchRules.details.lastObserved" => java_text(language, "MatchRules.details.lastObserved"),
            "MatchRules.checking" => java_text(language, "MatchRules.checking"),
            "MatchRules.failed" => java_text(language, "MatchRules.failed"),
            "MatchRules.status.CONFIRMED" => java_text(language, "MatchRules.status.CONFIRMED"),
            "MatchRules.status.PENDING" => java_text(language, "MatchRules.status.PENDING"),
            "MatchRules.status.SET_FAILED" => java_text(language, "MatchRules.status.SET_FAILED"),
            "MatchRules.status.QUERY_FAILED" => java_text(language, "MatchRules.status.QUERY_FAILED"),
            "MatchRules.unconfirmed" => java_text(language, "MatchRules.unconfirmed"),
            "MatchRules.reason.QUERY_UNSUPPORTED" => java_text(language, "MatchRules.reason.QUERY_UNSUPPORTED"),
            "MatchRules.reason.QUERY_REJECTED" => java_text(language, "MatchRules.reason.QUERY_REJECTED"),
            "MatchRules.reason.QUERY_TIMEOUT" => java_text(language, "MatchRules.reason.QUERY_TIMEOUT"),
            "MatchRules.reason.INVALID_READBACK" => java_text(language, "MatchRules.reason.INVALID_READBACK"),
            "MatchRules.reason.SET_REJECTED" => java_text(language, "MatchRules.reason.SET_REJECTED"),
            "MatchRules.reason.SET_TIMEOUT" => java_text(language, "MatchRules.reason.SET_TIMEOUT"),
            "MatchRules.black" => java_text(language, "MatchRules.black"),
            "MatchRules.white" => java_text(language, "MatchRules.white"),
            "NewEngineGameDialog.matchRules.custom" => java_text(language, "NewEngineGameDialog.matchRules.custom"),
            _ => java_text(language, key),
        }
    }

    /// MatchRulesTexts.replaceSgfComment: the record's 本局规则 (`historyMatchRules`) as one
    /// localized, replaceable block in the root, its body the 本局规则详情 text.
    fn match_rules_comment(&self, current: &str) -> String {
        let Some((_, snapshot)) = self
            .matches
            .rules_record
            .as_ref()
            .filter(|(doc, _)| *doc == self.doc.id)
        else {
            return current.to_string();
        };
        let begin = self.match_text("MatchRules.sgf.begin");
        let end = self.match_text("MatchRules.sgf.end");
        let section = format!("{begin}\n{}\n{end}", self.match_rules_details(snapshot));
        if let Some((start, stop)) = current
            .find(&begin)
            .zip(current.find(&end))
            .filter(|(start, stop)| stop >= start)
        {
            let before = current[..start].trim_end();
            let after = current[stop + end.len()..].trim_start();
            [before, &section, after]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        } else if current.trim_end().is_empty() {
            section
        } else {
            format!("{}\n{section}", current.trim_end())
        }
    }

    /// SGFParser.formatCommentPk: what the game says of `result`, its changes taken against the
    /// same engine's previously recorded result. The pane shows it while the position is searched;
    /// the decided move's record adds its time ([`Self::match_record_analysis`]).
    pub(super) fn match_comment_text(&self, run: &Run, result: &NodeAnalysisView) -> String {
        let index = side_index(run.first_is_black, result.to_play);
        let previous = run.previous[index].as_ref();
        let text = |key| self.match_text(key);
        let side = text(if result.to_play == Stone::Black {
            "SGFParse.black"
        } else {
            "SGFParse.white"
        });
        let difference = previous.map_or_else(String::new, |old| {
            let change = result.winrate - old.winrate;
            format!("({}{:.1}%)", if change > 0.0 { "+" } else { "-" }, change.abs())
        });
        let mut comment = format!(
            "{side} {} {:.1}% {difference}",
            text("SGFParse.winrate"),
            result.winrate
        );
        if let Some(lead) = result.score_lead {
            let mut lead = lead;
            if self.config.display.score_lead_with_komi {
                lead += if result.to_play == Stone::Black {
                    self.komi
                } else {
                    -self.komi
                };
            }
            let difference = previous.and_then(|old| old.score_lead).map_or_else(String::new, |old| {
                let change = result.score_lead.unwrap() - old;
                format!("({}{:.1})", if change > 0.0 { "+" } else { "-" }, change.abs())
            });
            let label = text(if self.config.display.score_lead_with_komi {
                "SGFParse.leadWithKomi"
            } else {
                "SGFParse.leadJustScore"
            });
            comment.push_str(&format!("\n{label} {lead:.1} {difference}"));
            if let Some(stdev) = result.score_stdev {
                comment.push_str(&format!(" {} {stdev:.1}", text("SGFParse.stdev")));
            }
        }
        let engine = result.engine.replace(' ', "");
        let visits = crate::formats::winrate_comment::playouts_text(result.visits);
        comment.push_str(&format!("\n({engine} / {visits} {})", text("SGFParse.playouts")));
        // A Gomoku game has no komi: its summary has no komi line, nor the parameters that follow
        // it, as the analysis summary of a Gomoku record (`winrate_comment::format`).
        if !run.go {
            return comment;
        }
        comment.push_str(&format!("\n{} {:.1}", text("SGFParse.komi"), result.komi));
        if self.engines.is_katago(run.sides[index].instance) && result.score_lead.is_some() {
            let participant = &run.sides[index];
            // An analysis match leaves a `KataGoPda` engine's aggressiveness to the engine, which
            // reports it itself (`BoardData` takes the engine's `pda`).
            let pda = if run.values.kind == GameKind::Analysis && self.engines.is_kata_go_pda(participant.instance) {
                self.engines.custom_pda(participant.instance).0
            } else {
                participant.pda
            };
            for (value, key) in [(pda, "SGFParse.pda"), (participant.wrn, "SGFParse.wrn")] {
                if let Some(value) = value.filter(|value| *value != 0.0) {
                    comment.push_str(&format!(" {}{value:?}", text(key)));
                }
            }
        }
        comment
    }

    /// Java writes the match formatter into the live search-position node, not just its saved copy,
    /// and `SGFParser.appendTime` adds the move's `time` from the third move on.
    pub(super) fn match_record_analysis(&mut self, result: &NodeAnalysisView, time: Duration) {
        let Some(run) = self.matches.run.as_ref() else { return };
        let index = side_index(run.first_is_black, result.to_play);
        let text = self.match_comment_text(run, result);
        let mut comment = text.clone();
        let millis = time.as_millis();
        if self.doc.record.node(result.node).move_number >= 3 && millis > 0 {
            // `moveTimeMs / 1000f`: whole milliseconds, as Java's `Float.toString` writes them.
            comment.push_str(&format!(
                "\n{}{:?}{}",
                self.match_text("SGFParse.moveTime"),
                millis as f32 / 1000.0,
                self.match_text("SGFParse.seconds")
            ));
        }
        let _ = self.edit_document(DocumentEdit::SetComment {
            node: result.node,
            comment,
        });
        let doc = self.doc.id;
        let run = self.matches.run.as_mut().unwrap();
        run.previous[index] = Some(result.clone());
        run.recorded = Some((doc, result.node, text));
    }

    /// SGFParser.appendGameTimeAndPlayouts writes totals into the live root before saving; the
    /// save writes the root `DZ` ([`Workbench::save_mark`]).
    pub(super) fn match_record_totals(&mut self) {
        let run = self.matches.run.as_ref().unwrap();
        let black = side_index(run.first_is_black, Stone::Black);
        let white = 1 - black;
        let mut comment = self.doc.record.node(ROOT).comment.clone();
        if let Some(index) = run.opening {
            comment.push_str(&format!("{}{index}\n", self.match_text("SGFParse.startGameSgf")));
        }
        let text = |key| self.match_text(key);
        comment.push_str(&format!(
            "{}{}{}\n{}{}\n{}{}{}\n{}{}",
            text("SGFParse.blackTotalTime"),
            run.sides[black].seconds,
            text("SGFParse.seconds"),
            text("SGFParse.totalVisits"),
            run.sides[black].visits,
            text("SGFParse.whiteTotalTime"),
            run.sides[white].seconds,
            text("SGFParse.seconds"),
            text("SGFParse.totalVisits"),
            run.sides[white].visits
        ));
        let comment = self.match_rules_comment(&comment);
        let _ = self.edit_document(DocumentEdit::SetComment { node: ROOT, comment });
    }

    fn match_side_settings(&self, index: usize) -> String {
        let run = self.matches.run.as_ref().unwrap();
        let values = &run.values;
        let settings = &run.settings;
        let text = |key| self.match_text(key);
        let mut line = text(if index == 0 {
            "EngineGameInfo.settingFirst"
        } else {
            "EngineGameInfo.settingSecond"
        });
        let seconds = if index == 0 {
            values.first_seconds
        } else {
            values.second_seconds
        };
        let mode = if index == 0 {
            settings.first_time_mode
        } else {
            settings.second_time_mode
        };
        if values.kind == GameKind::Genmove && mode == MatchTimeMode::RawAdvanced {
            line.push_str(&text("EngineGameInfo.time"));
            line.push_str(if index == 0 {
                &settings.first_time_command
            } else {
                &settings.second_time_command
            });
        } else if values.time_enabled && seconds > 0.0 {
            line.push_str(&format!(
                "{}{seconds}{}",
                text("EngineGameInfo.time"),
                text("SGFParse.seconds")
            ));
        }
        if values.kind == GameKind::Analysis {
            let visits = if index == 0 {
                values.first_visits
            } else {
                values.second_visits
            };
            let first = if index == 0 {
                values.first_move_visits
            } else {
                values.second_move_visits
            };
            if values.visits_enabled && visits > 0 {
                line.push_str(&format!("{}{visits}", text("EngineGameInfo.totalVisits")));
            }
            if values.first_move_visits_enabled && first > 0 {
                line.push_str(&format!("{}{first}", text("EngineGameInfo.firstVisits")));
            }
            let policy = if index == 0 {
                settings.first_resign
            } else {
                settings.second_resign
            };
            line.push_str(&format!(
                "\r\n{}{}{}{}{}{}",
                text("EngineGameInfo.resignThreshold"),
                policy.min_move,
                text("EngineGameInfo.resignThreshold2"),
                policy.consecutive_moves,
                text("EngineGameInfo.resignThreshold3"),
                policy.winrate
            ));
        }
        let identity = if index == 0 { &settings.first } else { &settings.second };
        line.push_str(&format!(
            "\r\n{}{}",
            text("EngineGameInfo.command"),
            crate::sanitize::sanitize(&identity.commands)
        ));
        if let Some(rules) = crate::engine::rules::KataRules::parse(&settings.rules) {
            line.push_str(&format!(
                "\r\n{}: {}",
                text("EngineGameInfo.rules"),
                self.match_rule_name(&rules)
            ));
        }
        line
    }

    pub(super) fn match_summary(&self) -> String {
        let run = self.matches.run.as_ref().unwrap();
        let score = &run.score;
        let values = &run.values;
        let text = |key| self.match_text(key);
        let yes_no = |value| {
            text(if value {
                "EngineGameInfo.yes"
            } else {
                "EngineGameInfo.no"
            })
        };
        let mut all = text("EngineGameInfo.otherSettings");
        all.push_str(&text(if values.kind == GameKind::Genmove {
            "EngineGameInfo.genmoveMode"
        } else {
            "EngineGameInfo.analyzeMode"
        }));
        all.push_str(&format!("{}{}", text("EngineGameInfo.komi"), self.komi));
        if values.batch_enabled {
            all.push_str(&format!("{}{}", text("EngineGameInfo.totalGames"), run.limit));
        }
        all.push_str(&format!(
            "{}{}{}{}{}{}",
            text("EngineGameInfo.continueGame"),
            yes_no(values.continue_position),
            text("EngineGameInfo.exchange"),
            yes_no(values.exchange_colors),
            text("EngineGameInfo.maxMoves"),
            self.match_max_moves()
        ));
        if values.kind == GameKind::Analysis && values.random_moves_enabled {
            all.push_str(&format!(
                "{}{}{}{}%",
                text("EngineGameInfo.randomPlay1"),
                values.random_moves,
                text("EngineGameInfo.randomPlay2"),
                values.random_winrate_diff
            ));
            if run.settings.check_random_visits {
                all.push_str(&format!(
                    "{}{:.1}%",
                    text("EngineGameInfo.randomPlay3"),
                    run.settings.random_visits_percent
                ));
            }
        }
        all.push_str(&format!(
            "{}{}",
            text("EngineGameInfo.backgroundPonder"),
            yes_no(run.settings.ponder)
        ));
        let first = score.first_black_wins + score.first_white_wins;
        let second = score.second_black_wins + score.second_white_wins;
        let games = f64::from(run.ordinal);
        let rate = if first + second == 0 {
            0.0
        } else {
            f64::from(first) / f64::from(first + second)
        };
        let mut lines = vec![
            all,
            String::new(),
            self.match_side_settings(0),
            String::new(),
            self.match_side_settings(1),
            String::new(),
            format!(
                "{}{}{}{first}:{second}{}{:.2}%",
                text("EngineGameInfo.totalGameResults"),
                run.ordinal,
                text("EngineGameInfo.gameScore"),
                text("EngineGameInfo.gameWinrate"),
                rate * 100.0
            ),
            String::new(),
        ];
        for (index, participant) in run.sides.iter().enumerate() {
            let (wins, black, white, visits) = if index == 0 {
                (
                    first,
                    score.first_black_wins,
                    score.first_white_wins,
                    score.first_visits,
                )
            } else {
                (
                    second,
                    score.second_black_wins,
                    score.second_white_wins,
                    score.second_visits,
                )
            };
            lines.push(format!(
                "{}({}):\n{}: {wins} {}: {black} {}: {white}{}{}{}{}{}",
                text(if index == 0 {
                    "EngineGameInfo.engine1"
                } else {
                    "EngineGameInfo.engine2"
                }),
                participant.name,
                text("EngineGameInfo.allWins"),
                text("EngineGameInfo.sgfStartBlackWin"),
                text("EngineGameInfo.sgfStartWhiteWin"),
                text("EngineGameInfo.totalTime"),
                run.total_seconds[index],
                text("SGFParse.seconds"),
                text("EngineGameInfo.result.totalVisits"),
                visits
            ));
        }
        lines.extend([
            String::new(),
            text("EngineGameInfo.timeVisitsTips"),
            String::new(),
            // A Gomoku batch also counts its draws (full boards, two passes in a row), as `和棋: n`.
            format!(
                "{}{} {}{}{}",
                text("EngineGameInfo.doublePassGame"),
                score.double_passes,
                text("EngineGameInfo.outOfMoveGame"),
                score.max_moves,
                if score.draws > 0 { format!(" {}: {}", text("EngineGameInfo.gomokuDraw"), score.draws) } else { String::new() }
            ),
            String::new(),
        ]);
        let elo = (1.0 / rate - 1.0).log10() * 400.0;
        let interval = |sigma: f64| {
            let squared = sigma * sigma;
            let center = (rate + squared / (2.0 * games)) / (1.0 + squared / games);
            let radius = sigma * (rate * (1.0 - rate) / games + squared / (4.0 * games * games)).sqrt()
                / (1.0 + squared / games);
            (center, radius)
        };
        let (center, radius) = interval(2.0);
        let edge = if center > 0.5 { center + radius } else { center - radius };
        let confidence_elo = (1.0 / edge - 1.0).log10() * 400.0;
        let mut elo_line = text("EngineGameInfo.secondEngineElo");
        if first == 0 {
            elo_line.push_str(&text("EngineGameInfo.elo100Wr"));
        } else {
            let java_number = |value: f64| {
                if value == f64::NEG_INFINITY {
                    "-Infinity".into()
                } else if value == f64::INFINITY {
                    "Infinity".into()
                } else {
                    format!("{value:.2}")
                }
            };
            elo_line.push_str(&format!("{}{} ± ", if elo > 0.0 { "+" } else { "" }, java_number(elo)));
            if (0.0..1.0).contains(&(center + radius)) {
                elo_line.push_str(&java_number((confidence_elo - elo).abs()));
            }
            if games < 50.0 {
                elo_line.push_str(&format!("?({})", text("EngineGameInfo.notEnoughGames")));
            }
        }
        lines.push(elo_line);
        for (sigma, key) in [
            (1.0, "EngineGameInfo.oneStdev"),
            (2.0, "EngineGameInfo.twoStdev"),
            (3.0, "EngineGameInfo.threeStdev"),
        ] {
            let (center, radius) = interval(sigma);
            lines.push(format!("{}{:.2}% ± {:.2}%", text(key), center * 100.0, radius * 100.0));
        }
        let openings = if run.settings.sgf_start {
            Some(self.matches.openings.len())
        } else {
            run.library.as_ref().map(|l| l.openings.len())
        };
        if let Some(count) = openings {
            lines.push(String::new());
            lines.push(format!("{}{}", text("EngineGameInfo.sgfStartNumber"), count));
            for (index, score) in &run.opening_scores {
                lines.push(format!(
                    "{}{}{}:\n{}: {}{}{}{}{}{}   {}: {}{}{}{}{}{}",
                    text("EngineGameInfo.sgfStartOpen"),
                    if matches!(
                        self.active_language,
                        crate::settings::Language::ZhCn | crate::settings::Language::ZhTw
                    ) {
                        ""
                    } else {
                        " "
                    },
                    index,
                    text("EngineGameInfo.engine1"),
                    text("EngineGameInfo.allWins"),
                    score.first_black_wins + score.first_white_wins,
                    text("EngineGameInfo.sgfStartBlackWin"),
                    score.first_black_wins,
                    text("EngineGameInfo.sgfStartWhiteWin"),
                    score.first_white_wins,
                    text("EngineGameInfo.engine2"),
                    text("EngineGameInfo.allWins"),
                    score.second_black_wins + score.second_white_wins,
                    text("EngineGameInfo.sgfStartBlackWin"),
                    score.second_black_wins,
                    text("EngineGameInfo.sgfStartWhiteWin"),
                    score.second_white_wins
                ));
            }
        }
        lines.push(String::new());
        lines.join("\r\n")
    }
}
