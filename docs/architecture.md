# Architecture

| Path | Contents |
| --- | --- |
| `crates/lizzie-core` | Platform-independent core: game record model, SGF/GIB readers and SGF writer, browsing, settings, the LizzieYzy Next (Java) settings reader (`java_import`), the engine runtime (GTP framing, launch, analysis requests, rules, the foreground lease, KataGo analysis processes, thread policy and benchmark), automatic quick analysis, engine resources (`resources`: trusted package/model catalog, machine detection, recommendation, downloads, installs, verification), online sources (`online`: link classification, the Yike REST client and the sans-IO Yike Socket.IO and huanle sessions; the workbench's follow flow writes their main line), the credential sanitizer and the workbench command/view contract. No Tauri or DOM dependency. |
| `src-tauri` | Desktop shell: window, file dialogs, drag and drop, engine and helper processes, HTTP downloads, logging, diagnostics export, the **Capture Tsumego** (抓取死活题) screen picture (`screen.rs`) and overlay, the **Web Viewer** (Web 旁观) page and board-stream servers (`web_board.rs`, Java's viewer page in `src-tauri/web`), the online transports (`online.rs`: GETs and WebSockets for the follow flow), the **Online kifu** (在线棋谱) window (`online_kifu.rs`) and the Fox / Tencent / OGS request workers, the Yike web window and the remote page's one-command bridge (`yike_browser.rs`, `capabilities/yike-page.json`), and the optional acceptance channel. |
| `ui` | Web UI: menus, toolbars, canvas painters, dialogs and the Java UI strings. |
| `fixtures` | Sample records used by tests and manual checks. |
| `tools` | Maintenance scripts. |

The core owns the open record. The UI only renders `WorkbenchView` projections and sends
`Command` values through one Tauri command (`dispatch_command`); menus, toolbar buttons,
shortcuts and automated acceptance all use the same commands. Views carry an increasing `seq`,
and an open runs in the background under a ticket so a late result from an older open is
dropped. Engine results carry the record, position and komi they were requested for; the core
drops any that no longer match and sends the engine only the moves that changed.

The desktop shell sends view updates in order: on Windows as WebView2 web messages carrying the
view's JSON, elsewhere through a Tauri IPC channel. Engine-driven
updates are coalesced at 50 ms; user commands publish immediately. Startup subscribes before
taking a full snapshot, then discards older queued views by sequence number. Analysis and
history panels compare their fields to decide whether to repaint, including changes to a
variation or its captures when the visit count stays the same.

Record content changes only through the core's document edit operation, which raises the
document `revision`. A save captures the text, document and revision when it starts and is
written by one background writer in order; its receipt (`save_outcome`) confirms only that
revision of that document. `DocumentView` reports `revision`, `saved_revision` (the revision that
is the content of the document's file) and `unsaved`, so edits made while a save runs, or a
record opened meanwhile, stay unsaved. Every node carries a stamp that changes whenever its
position changes (or it is removed); stored analysis and the engine's synced position are keyed
by node and stamp, so an edit drops exactly the analysis of the positions it changed.

Edits that ask first (delete with following moves, new board, setup mode, starting-position
conversion) answer `NeedsEditConfirmation` with an `EditTarget` (document, revision, current
node); the confirmed command carries that target back and does nothing once any of them has
changed. Menus, toolbars, keys, context menus and automation all send the same `Edit` command.
Every record carries its game type (Go or Gomoku) and Gomoku rule, changed only through the
document edit operation; one rules seam (`GameRules`) decides whether a move is legal and which
stones it removes. Readers take the game type from what they read (`GM` in SGF; GIB and online
sources are always Go) and place each move as Java does while reading.

The tsumego tool window presents a versioned snapshot of the main window's controls. It
relays field edits and control activations rather than issuing workbench commands or choosing
file paths. The main window checks the tool instance, current document, node, session state
and modal ownership before applying an action. Updates are full snapshots, so a missed
intermediate update does not leave a partial panel. Hiding, detaching and docking keep the
same session; leaving it disposes of the tool. Window geometry stays outside the record.

Reversible tsumego analysis sessions live in the core (`Command::Tsumego`, projected via
`WorkbenchView.tsumego`), independent of Tauri and DOM. Entering a session moves the pre-session
document, cursor, komi, komi-changed flag, session rules context, pause state, search region and
primary/secondary analysis stores into an atomic snapshot and allocates fresh session document ids,
so returning to the original record restores every node stamp and cached engine result without
loss. Inside the session, the pure problem position is kept separate from tsumego frame parameters
across explicit editing (live frame preview, engines paused by default) and
analysis (derived framed record with frame komi and optional box-only `allow` search region
covering the problem interior and placed ko-threat points) phases. The workbench projects
legal interior candidates and simulated ko threats separately for each engine at the analysed
node. Only interior candidates receive display ranks; stored analysis, root statistics and
search permissions stay intact. Session entry is refused during
active games, engine matches, AI Coach sessions, whole-game analysis and on Gomoku records;
cross-action triggers (opening a record, starting a new board, switching game type, or starting a
game, engine match or AI Coach session) guard unsaved problem edits with a confirmation result or
cleanly close a clean session before continuing.

The workbench binds target selection to a version of the problem, record position, rules,
turn, range and selection. A target is a chain, identified by a stone and, for a trial stone,
the move that placed it. The full-size original position and its available record history
are separate from the framed record. The latter supplies trial moves, including passes,
and a check on captures. Replay uses the original intersections and ko restriction. A setup
edit or a cut-out study starts a new position without inferred history. Neither frame komi
nor temporary study komi participates in the target projection. The search range limits
trial moves, not the flood used to count liberties. A mismatch suspends the projection until
the user returns to a corresponding position.

Manual and automatic reading share a single foreground lease. A confirmed picture can
start one timed request. Verified local launches use a saved preference; remote grants
are bound to the live connection. A skip cancels that problem only. Revocation invalidates
queued writes and returns an active lease without changing normal synchronization.
A separate request replays only setup and
moves, with original komi, rules and bilateral geometric limits. Manual remote confirmation is
bound to the instance and position. A new position invalidates the request before the
lease is returned. Failed restoration blocks reuse. Reports stay outside the analysis
cache. The workbench owns the selection and derives previews, rankings and trial eligibility
from the same report. Changing the target affects the ranking, not the search.
The workbench retains at most one parent report and one child report. A reply search
replays the selected move on a copy. Changing that move retires the child lease before
returning to the parent. An explicit matching trial can promote the child report to the
new node without a second request. Preview paths never become verification inputs.

An explicit reference request uses the foreground KataGo. Candidate eligibility is a display
projection: each variation belongs to its first move. The engine's cached statistics keep
their original meaning. The proof supplies a separate default move; an explicit suggestion
trial checks the current target and engine result again before playing.

[Local proof](adr/0015-tsumego-proof.md) runs on an immutable input outside the workbench
lock. The desktop coalesces progress; the workbench accepts replies for the current request
and position only. A pure trial uses the analyzing phase without an applied frame. Its moves
belong to the temporary document, not the setup or the pre-session record.
Paired ko exchanges belong to the proof tree only. Replay checks the remaining budget,
next player and lifted ban. Mutual life requires separate survival strategies after each fill.
