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
and modal ownership before applying an action. Number edits belong to a problem or study
turn and a node in its move tree. Rebuilding the wall can replace the document while retaining
both. The tool sends edits and presses to the relay in input order. A press carries the
pending text, so a newer draft can remain visible while the main window applies the press.
Snapshots report consumed edits. Rendering a snapshot never sends an edit.

When a tool command changes a number, the desktop reply includes the sequence of the
view sent to the main window. The panel waits for that view or a later one before applying
the next number or switching pages. Depth presets and komi reset participate even
when the field has no focus. They replace earlier drafts of the same parameter.
Once the main window accepts a page switch, it ignores further input from the old page.
It applies earlier confirmations in order before showing the new page. Minimizing drops
unconfirmed text but preserves both the confirmations and the switch across restore.
Typing and the workbench command queue remain independent of that wait. A change of
owner cancels pending input. Updates are full snapshots, so a missed intermediate update
does not leave a partial panel. The tool window can also ask for its own window
to be moved, minimized, closed or fitted to its content; closing is passed to the main window, which
leaves the session. Moving, minimizing and restoring keep the same session; leaving it disposes of
the tool. Window geometry stays outside the record, in the persist file.
The shell reads the saved position before opening the tool and saves its last placement
before closing it. These workbench accesses run outside the UI thread's window callbacks.
Conversely, starting board synchronization queries the main window's display scale before
locking the workbench, so the two operations can overlap without waiting on each other.

Reversible tsumego analysis sessions live in the core (`Command::Tsumego`, projected via
`WorkbenchView.tsumego`), independent of Tauri and DOM. Entering a session moves the pre-session
document, cursor, komi, komi-changed flag, session rules context, pause state, search region and
primary/secondary analysis stores into an atomic snapshot and allocates fresh session document ids,
so returning to the original record restores every node stamp and cached engine result without
loss. Inside the session, the pure problem position is kept separate from tsumego frame parameters.
A problem is either played on or edited (`TsumegoPhase`). Editing sets the trial aside whole
(document, cursor, komi, wall, target and both analysis stores) and finishing puts it back unless
the stones or the side to play changed. The wall is a derived record with its own komi. Both boards
share one move tree: a wall change replays it from the new board under a fresh document id, and
moves the board does not allow are set aside inside the record (`Node::order` keeps their places
among the other variations, also while those are edited), out of reach of
navigation, analysis and saving, until a board allows them again.

The foreground engine analyses the shown position through the ordinary analysis path. The session
contributes a search region per position, which the runtime marks as required: an engine instance
that is not known to keep both players to it, by its dialect, version and transport, or that
refuses it, is not asked to analyse, and the projection says why. A custom cloud service gets
the region as `avoidMoves` for both players after it reported a version that applies it. The
workbench projects at most three legal interior candidates from the current report; the board,
list, previews and commands all read that projection, while stored analysis and root statistics
stay intact. Session entry is refused during
active games, engine matches, AI Coach sessions, whole-game analysis and on Gomoku records;
what takes the record's place (opening a record, starting a new board, switching game type, or
starting a game, engine match or AI Coach session) is run on the record the session set aside
(`workbench/tsumego/leaving.rs`). The session ends only once the record was replaced, changed or
taken by a game; on a question, a refusal or a failed read it stays, or is put back, as it was. A
game, engine match or AI Coach session takes the record when play begins: until its rules are
accepted and its engines are ready the session waits with a copy of the record, and both come back
when the start fails, before the engines are released. An open request belongs to the problem it
was made for. The board sync helper keeps working against the record set aside; its writes are
dropped while a problem is solved, and a new board it asks for waits for that record. The
problem of a session that ends, or that another problem replaces, is kept in memory as the previous
problem, with its trial tree, position, wall and an unfinished edit; engine results are made again.
A local study left for a problem (isolated from it, imported or recalled) stays in the session with
its document and both analysis stores, behind whatever problems follow, until it is returned to or
the session ends; the previous problem never carries one.

The workbench binds target selection to a version of the problem, record position, rules,
turn, range and selection. A target is a set of chains of one color, each identified by a stone
and, for a trial stone, the move that placed it; chains that join are projected as one.
The full-size original position and its available record history
are separate from the framed record. The latter supplies trial moves, including passes,
and a check on captures. Replay uses the original intersections and ko restriction. A setup
edit or a cut-out study starts a new position without inferred history. Neither frame komi
nor temporary study komi participates in the target projection. The search range limits
trial moves, not the flood used to count liberties. A mismatch suspends the projection until
the user returns to a corresponding position.

[Local proof](adr/0015-tsumego-proof.md) runs on an immutable input outside the workbench
lock. The desktop coalesces progress; the workbench accepts replies for the current request
and position only. A trial's moves
belong to the temporary document, not the setup or the pre-session record.
Paired ko exchanges belong to the proof tree only. Replay checks the remaining budget,
next player and lifted ban. Mutual life requires separate survival strategies after each fill.
