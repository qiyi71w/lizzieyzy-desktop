# Online records and board sync

Online record sources, live games, **Fox AI direct connection** (野狐 AI 直连), the board
synchronization tool and **Web Viewer** (Web 旁观).

On a Gomoku record, the online record sources (**Fox** (野狐), **Tencent** (腾讯), OGS and
**Yike** (弈客), the toolbar's **Online kifu** (在线棋谱) button included) and **Fox AI direct connection**
are unavailable, since they only have Go games: their menu items and the toolbar button are greyed
out with the reason as their tooltip, function search lists them as unavailable with the same
reason, and their shortcuts show it instead of acting. Going back to a Go record makes them
available again. Board synchronization and **Web Viewer** stay available.

## Online records

- **Online kifu** is one window for getting records from the web, with the program's own
  title bar like the main window's (drag to move, double-click or the button to maximize, minimize,
  close; on macOS the system's buttons over the bar) and five tabs: **Link** (链接) (**File > Open
  from online** (文件 > 打开在线链接), `Q`), **Yike live** (弈客直播) (**Sync** (同步) > **Yike live**,
  `Shift+O` or the bottom bar's **Sync** popup), **Fox** (**Sync** > **Fox kifu** (野狐棋谱) or
  the bottom bar's **Sync** popup), **Tencent** (**Sync** > **Tencent kifu** (腾讯棋谱)) and OGS
  (**Sync** > **OGS game records** (OGS棋谱)). The toolbar's single **Online kifu** button opens
  whichever of **Fox**, **Tencent** and OGS the window showed last (remembered across restarts;
  **Fox** before any was shown), and its tooltip names that platform. Each of these entries, and
  function search for the tab's name, opens the window at its tab, or brings the open window forward
  and switches to that tab; the tab row is one `Tab` stop and `←` `→` `Home` `End` change tabs.
  Switching to **Fox**, **Tencent** or OGS in the row counts as opening it from its entry, so each
  time **Preload on Lizzie start** (启动Lizzie时预加载引擎) may start the analysis process. The first time,
  **Fox** and **Tencent** show the saved account or query at page 1/1 (**Tencent** takes **Fox
  kifu**'s **After opening a game, this window** (打开棋谱后此窗口) then, see below) and OGS an empty field with
  its **Recent searches** (近期搜索) buttons. Closing the window or `Escape` hides it with every tab as it was,
  except OGS, which starts empty next time (see below). The Yike web window, **Yike room** (弈客大厅)
  and **Fox AI direct connection** keep their own windows.
- **Fox kifu** (**Sync** menu, the toolbar's **Online kifu** button or the bottom bar's **Sync**
  popup) opens the **Fox** tab of **Online kifu** (Java's search window); opening it also lets
  **Preload on Lizzie start** start the analysis process, as in Java. Search a Fox account by
  **Nickname** (昵称) or UID (**Search** (搜索) or `Enter`); **Current Fox account** (当前野狐账号) and up to
  eight **Recent searches** buttons (a saved UID searches by UID; **Clear history** (清空历史) asks first) show
  the account. The table lists 25 public games per page with Java's columns, the result of a game
  the account won or lost in the gain or loss colour, and after **Result** (结果) a **Win/Loss** (胜负)
  column: a green check for a win, a red cross for a loss (named `Won` / `Lost` for screen readers),
  empty for a game without a winner; `|<` `<` `>` `>|` page through them, and on the last page (or
  the one before it, once there are four) the next Fox list is fetched, until it shows
  `No more game records.`. **Open** (打开) or a double click downloads a game behind a progress
  overlay; it opens through the ordinary open path as a new unsaved record without a file of its own
  (saving asks for a name), and **After opening a game, this window** then minimizes, hides or keeps the
  window. An unknown account, a network error or an unreadable game shows Java's message and keeps
  the current record. Before the first search, after a search that finds nothing and after a failed
  search, the table area says which it is and what to do. Closing the window or `Escape` hides it
  with its list. The window uses only Fox's public read-only queries, follows **Settings > Network
  proxy** (设置 > 网络代理), tries each request up to three times, and never writes the account or Fox's
  replies to the log. Downloaded SGF is corrected like Java (Fox's windowed variation tree is merged
  back) before the ordinary SGF reader reads it. The searched account, **Search by** (查询方式), **After
  opening a game, this window** and **Recent searches** are kept in the settings and imported from LizzieYzy Next (Java);
  **Help > Clear all personal data** (帮助 > 清除所有个人数据) also clears **Recent searches**. Unlike Java, a failed
  list page does not end a game download that is running. Fox's list currently ignores its paging
  cursor, so the next list repeats the newest games (Java sends the same request).
- **Tencent kifu** (**Sync** menu or the toolbar's **Online kifu** button) opens the **Tencent** tab
  of **Online kifu** (Java's Tencent Weiqi search window), laid out like **Fox kifu**; opening it
  also lets **Preload on Lizzie start** start the analysis process. Enter a Tencent Weiqi nickname
  or numeric UID (**Search** or `Enter`; an all-digit text is also sent as the UID); **Current
  Tencent query** (当前腾讯查询) and up to eight **Recent searches** buttons (**Clear history** asks first) show
  the query. The table lists 25 games per page with Java's columns (time, players with their UIDs,
  ranks, result, moves) and **Fox kifu**'s **Win/Loss** column and result colours for the searched
  player, and the last pages fetch the next Tencent list behind a
  `Loading more Tencent game records...` card until `No more game records.`. **Open** or a double
  click downloads a game; it opens through the ordinary open path as a new unsaved record without a
  file of its own, with every variation and comment the service sends. As in Java, the record's KM
  is not taken as the komi (Tencent writes komi × 100) unless the game starts from setup or
  handicap, so the current komi stays. **After opening a game, this window** minimizes, hides or keeps the
  window; until chosen here it is **Fox kifu**'s choice at the time the window is first opened in
  this run. A network error, a service error or an unreadable game shows Java's message and keeps
  the current record; an empty record reply or a successful reply without a list or record is
  reported as a failure instead of leaving the window waiting as Java did, and a failed list can be
  asked for again. The window uses only Tencent's public read-only queries, follows **Settings >
  Network proxy**, tries each request up to three times and never logs the query or the replies. The
  last query, **After opening a game, this window** and **Recent searches** are kept in the settings and imported
  from LizzieYzy Next (Java); as in Java, **Clear all personal data** does not clear them. The service
  currently answers nicknames (including a player's English name) but returns no games for a numeric
  UID, and shows a resignation as a 0-point win (Java shows the same). The searched player is found
  on a game by the UID (an all-digit search) or by the searched text as any of the side's names
  (nickname, English name, name); Java compared only the shown nickname, so a search by English name
  marked every game lost. A game the player cannot be placed on shows neither win nor loss.
- **OGS game records** (**Sync** menu, the toolbar's **Online kifu** button, or function search)
  opens the OGS tab of **Online kifu** (the online-go.com game browser), laid out like **Fox kifu**;
  opening it also lets **Preload on Lizzie start** start the analysis process. Enter an OGS username
  or numeric player ID (**Search** or `Enter`); the line under the search shows the player found as
  `name (ID)`, and up to eight **Recent searches** buttons repeat earlier searches (**Clear history** clears
  them). The table lists the player's completed public games, 20 per page and newest first: end time
  (in local time), Black, White, result (`B+R`, `W+T`, `B+6.5 points`, `Void`, …; in the gain or
  loss colour when the searched player won or lost, as in **Fox kifu**), **Win/Loss** (the searched
  player's win or loss by player ID, as in **Fox kifu**; empty for a void game, a draw or a game
  without the player) and board size; `|<` `<` `>` `>|` page through them. The table takes keyboard
  focus as one stop: `↑` `↓` `Home` `End` choose a game and `Enter` opens it, as a double click or
  **Open** does. The game is downloaded as SGF and opens through the ordinary open path as a new
  unsaved record (with its komi), so loading and analysis work as for **Fox kifu** and **Tencent
  kifu**; no engine is needed to browse or open a game. **After opening a game, this window** then
  minimizes, closes or keeps the window. While a search, a page or a game is being fetched, the
  search field, **Search**, the **Recent searches** buttons, **Clear history**, the page buttons, each game's
  **Open** and **After opening a game, this window** are disabled until it ends, and the table takes no
  clicks or double clicks and `Enter` opens nothing; `↑` `↓` `Home` `End` still move the selection
  in a table that has the keyboard focus. Java (`OgsKifuBrowser.updateControls`) disables the whole
  table, so there the selection does not move during a request. **Fox kifu** and **Tencent kifu**
  never disable their **After opening a game, this window**, as in Java. An unknown player, a player
  without completed public games, a network error and OGS limiting requests each say so in the table
  area or under the page buttons; OGS limiting requests (HTTP 429) and an unknown player ID (HTTP
  404) are told by the status alone, also when OGS sends no body or breaks it off. A failed download
  keeps the current record. Closing the **Online kifu** window (or `Escape`) cancels OGS's request
  and withdraws a downloaded game that is still waiting to open (for example while a borrowed engine
  is being given back); opening another record meanwhile ends the window's download at once. A reply
  arriving later changes nothing. Closing the window (close box, `Escape` or **After opening a game,
  this window** **Close** (关闭)) leaves the OGS tab as Java's new window starts: an empty field, no player,
  no list and no selection; **Recent searches** and **After opening a game, this window** stay. Minimizing the
  window or switching tabs keeps what was typed, the list and the selection. **File > Open from
  online** also accepts an OGS game address (`https://online-go.com/game/<id>`) or SGF download
  address (`https://online-go.com/api/v1/games/<id>/sgf`), recognized as Java does: the whole text
  must be a valid address, and the game ID may have any number of digits. The game is downloaded
  once and opened the same way, and a failure says so and keeps the current record. Anything that
  ends a follow (reopening **Open from online**, its **Interrupt** (中断), another link, **New board**
  (新建) / **Clear board** (清空棋盘)) also ends an OGS import still running, without a record or a
  message, and so does opening another record meanwhile. Other links are followed as before. Only
  OGS's public API is read (no sign-in, no credentials), each request is sent once without following
  redirects, over **Settings > Network proxy**, and the searched name is never written to the log.
  Differences from Java: **Recent searches** and **After opening a game, this window** are kept in the settings
  (Java forgets them when the window closes; until chosen here, **After opening a game, this window** is
  **Fox kifu**'s choice), and **Help > Clear all personal data** clears **Recent searches**; Java shows one
  message for every failure, while here OGS limiting requests (HTTP 429) has its own message and an
  unknown player ID is reported as no matching player; each game has its own **Open** button, as in
  **Fox kifu**; an OGS import from **Open from online** can be ended, while Java's runs to the end
  once started (Java `OgsKifuImport.download`).
- **Online kifu** and **Yike live** (**Sync** menu, the bottom bar's **Sync** popup, function
  search):
  - **File > Open from online** (`Q`) stops any follow, fills in a link from the clipboard and
    follows what the link names, like Java: Yike new live rooms (`#/live/new-room/…`, read every
    **Refresh** (刷新) seconds from the signed detail service), older Yike live rooms and game rooms
    (the Yike Socket.IO room), a Yike live board (read once), Fox and Tencent share broadcast links
    (the huanle WebSocket), and any other link, which is read once and opened as an SGF record. The
    Yike kinds are recognized only on `https://yikeweiqi.com` and its subdomains, on the default
    port; the same link shape on another host, over `http` or on another port is any other link,
    also when it carries Fox or Tencent share keys (the Yike shapes are checked first, as in Java).
    Java recognized them on every host; its older live-room, live-board and game-room links read the
    `golive/dtl` detail from that host's `api.` server, while new live rooms and game rooms used
    fixed Yike service addresses. Here the `golive/dtl` detail is always read from
    `https://api.yikeweiqi.com`. **Interrupt** stops the follow, empties the link and puts the
    window aside; closing the window leaves the follow running. **New board** / **Clear board** and
    anything else that starts an empty board (games against AI, **AI Coach** (AI 陪练), **Contribute**
    (跑谱贡献)) also ends the follow, as in Java; an engine match keeps it. An unknown link shows
    `Invalid URL.`.
  - **Yike live** (`Shift+O`) opens the **Yike live** tab: the **Recommended** (推荐) / **Local** (地方) /
    **Personal** (个人) lists with Java's columns, filtering, sorting (by clicking a header, or `Tab`
    to the header row, `←`/`→` and `Enter`), **Refresh** / **More** (更多), and **Sync** (or
    double-click / Enter) to follow a room. A window too narrow for every column scrolls sideways
    rather than cut **Game** (棋局) and the players below four characters. The **Winrate** (胜率) column
    reads in the interface language (`Black 1.3% / White 98.7% / -8.9pts`); Java wrote `黑` / `白` /
    `目` in every language. As in Java it is empty without the room's realtime analysis and leaves
    the score out when it is 0. The **Status** (状态) column also reads in the interface language
    (`Upcoming`, `Live`, `Finished`, `Unknown`, with `*` before a pinned game); a finished game
    shows its result as Yike sends it. Java wrote these statuses in Chinese in every language.
  - A followed source only writes the main line. Your variations, comments and marks stay. The
    cursor follows a new move only from the live end, on the first sync, or with **Sync** > **Always
    go to the last move when a new move is played** (有新的一手时总是跳转到最新一手). Java replaced the whole game
    on every update, losing variations and moving the cursor; this client does not. A finished game
    adds its result to the last move's comment.
  - **Open Yike web page** (打开弈客网页版) (on the **Yike live** tab, or **Sync > Open Yike web page**)
    and **Yike room** open a Yike-only web window with the program's own title bar like the main
    window's (drag to move, double-click or the button to maximize, minimize, close; on macOS the
    system's buttons over the bar) and Java's toolbar under it (back, address, **Load** (加载), **Stop
    Sync** (停止同步)). Closing the window hides it; the next opening, and the first one after a
    restart, brings it back where it was. Closed while maximized, it opens maximized again and
    **Restore** (还原) returns it to its position and size from before it was maximized (Java reopened
    it normal at the maximized size and lost those). **Load** (or Enter) of a Yike room address
    follows it, and from then on a Yike room address the page moves to is followed automatically;
    any other address shows `URL not recognized`. The **Board synchronization tool** (棋盘同步工具) helper's Yike
    signals act on this window as in Java: its start follows the room the page shows (reloading it)
    unless it is followed already, and its stop ends the sync. **Stop Sync** also stops the helper
    when it is synchronizing Yike. The window title shows the follow's
    status in the interface language, for example `Yike live (new), room 186031: started` or
    `Yike play, room 66304678: move 37`, with a failed read's detail as it came; Java showed these
    statuses, and **Stop Sync**'s `Sync stopped`, in Chinese in every language.
    Only `https://yikeweiqi.com` and its subdomains load in the window, plus the frames of
    the Tencent captcha the Yike login shows; other links go to the system browser. The page can
    call exactly one bridge command, which reports its address, game room replies and where its
    board is. The client checks these reports again before using them. Following a game room
    (`#/unite/…`) reads the page's own signed-in requests, so it needs a Yike login in that window.
  - With the Windows **Board synchronization tool** synchronizing Yike both ways, a move played here
    in a followed game room is clicked on the page's board and stays once the room's game shows it.
    A move the room does not show within three seconds is taken back, and comes back if the room
    shows it later; when the room went on with another move there, it stays as a variation. Only the
    game's next move is clicked: a variation tried at an earlier move stays here. A move
    is taken back at once while the page has no board to click: the window is minimized or closed,
    the page left the room, something covers the middle or a corner of the board, or the open record
    is not the room's game or is moves ahead of it. A dialog that has just opened, or that covers
    only another part of the board, can still receive the click. Broadcast rooms are followed only:
    turn two-way sync off to try moves of your own there. The tool finds the Yike window by its
    title in the Chinese (Simplified) interface; in other languages it may not. Playing into a room
    was tested on Windows with a stand-in board in the Yike window, not yet in a real Yike game.
  - Reads use **Settings > Network proxy** like Java; the Yike Socket.IO room connects directly, as
    in Java. An unusable manual proxy shows a warning titled `Network proxy settings` (Java's title
    was Chinese in every language) and stops the polling or the broadcast connection.
  - When the Yike Socket.IO server disconnects or refuses the room, the follow stops as it does when
    the server ends the room, and the record is kept (Java kept showing the room as followed with no
    more updates); a dropped connection still reconnects. A Tencent share broadcast or record read
    that the server answers with an HTTP error status fails even when its body could be read (Java
    took the error body as the broadcast or the record).
  - Commentator variations are added as side branches with their own colours, passes and comments. A
    game that arrives while a borrowed engine is being given back waits for it; **Interrupt**
    meanwhile drops it.
  Verified on Linux (X11, WebKitGTK) against the live Yike service: the Yike live list, following a
  live room while browsing, adding a variation and analysing, stopping, **Open from online**, the
  web window's **Load** auto-follow, logging in, and following a game room (new moves, a variation
  of your own kept, moving to another room in the page, **Stop Sync**). Not run live: the Yike
  Socket.IO rooms (the server refused connections during the run) and the huanle broadcasts (session
  tests with constructed frames).

## Fox AI direct play

- Fox AI direct play: **Sync > Fox AI direct connection** opens a modeless session window. It
  listens on `127.0.0.1` (port 7000 by default) for the Fox AI 1.05 protocol. Use an authorized Fox
  AI account and a compatible official client; the application does not obtain account permission.
  Start confirms that moves will be sent automatically. When a record is open, choose to save,
  replace it, or cancel; saving ends that start attempt. The current record remains until a complete
  external game state is available. The dialog reads the foreground KataGo's rules and limits before
  starting. Set the per-move time and visit limits there; 0 means unlimited, but the external turn
  clock still bounds each search and submission. The foreground engine must support cancellable
  search, parameter readback and the required time controls. It is reserved while the live session
  uses it. Sent moves remain pending until the peer confirms them; only confirmed moves and passes
  enter the record. A missing confirmation stops automatic play rather than resending the move. You
  can browse the confirmed history and use **Return to live** (返回实战) to return to the live position;
  browsing does not change the engine's live position or save live candidates into historical nodes.
  While the session owns the engine, toolbar **PDA** (激进度) edits use stop/set/readback. A successful
  readback saves the confirmed PDA preference; rejected or failed edits restore the last confirmed
  toolbar value. Java settings import includes this preference. **Breadth** (广度) is unavailable.
  Closing the dialog leaves the session running. A normal game end restores and releases the engine
  while retaining the listener for another game. Use **Stop** (停止) to also close the listener.
  Restoration confirms the original rules, limits, no-clock state and displayed position before
  returning the engine; failure leaves it unavailable until restarted. An engine that ends while the
  session holds it is not restarted automatically; stop the session and restart it. Reconnection
  resumes automatically only when the confirmed history and engine identity establish a safe
  continuation; scoring and resignation remain actions in the official client. The real Linux
  application and KataGo have been exercised with a controlled local peer, including confirmation,
  reconnect, browsing, PDA and stop/restoration. Authorized official account/client interoperability
  has not yet been verified; controlled-peer checks do not establish it. This TCP integration is
  separate from screen-reading helpers. While a session owns the record, neither boards the **Board
  synchronization tool** reads nor a running **Online kifu**/Yike follow change it.
- **Config** (综合设置) during a session: while the session has the engine (listening or
  playing, and while it reads or restores the engine's settings), the settings dialog still
  opens and saves what the session allows. Opening and closing it no longer asks the engine to
  pause and resume the analysis, which the session refuses, so no refusal message appears.
  Confirming the dialog sends only the settings changed since it was opened; an untouched
  network proxy or analysis setting is not sent. Settings the session allows are saved as
  usual: the board display settings, stone sounds and their switch, the interface language and
  font size, and the quick links. A changed setting it does not allow (the network proxy,
  engine and analysis settings, the editing settings under play and controls, record loading,
  panels, themes) keeps its previous value while everything else is saved and the dialog
  closes; one message then lists what was not saved, a line for each setting by its row's name
  (a change on the theme page as that page): `These settings were not saved and keep their
  previous values:`, the list, and `They cannot be changed during Fox direct connection. Stop
  Fox direct connection, then change them.` After **Stop** the
  dialog saves everything as before. LizzieYzy Next (Java) saves every setting during a Fox direct
  connection; here the settings that reach the engine, the analysis or the board wait until
  the session has stopped. Exercised on Linux with a controlled local peer, in the playing
  phase.

## Board synchronization

- Each platform offers one board synchronization tool: the **Board synchronization tool**
  on Windows and the **Board synchronization tool(Simplified)** (棋盘同步工具(简易版)) on
  macOS and Linux. The **Sync** menu, the bottom bar's **Sync** popup and function search list
  only that one, and `Alt+O` opens it in the main window and in **Independent main board**
  (浮动主棋盘).
- **Board synchronization tool** (Windows): starts the bundled
  ReadBoard helper (`readboard/readboard.exe` next to the program) with Java's arguments; opening it
  again closes the running helper first. The helper gets the program's environment without
  `WEBVIEW2_USER_DATA_FOLDER` and `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`, which configure only the
  program's own WebView, so its WebView2 keeps its own default data folder even when a launcher sets
  them. A stone the helper reads becomes a move of the record only when the helper knows which
  stone was played last (the target board shows a last-move mark it recognises, or the platform
  gives a move number, as Fox does) and the board it read is what one legal move makes of the
  record's position (in Go, with the stones that move captures already gone). A board that is
  the position at the record's end (on Fox, where the move number tells positions apart, also
  an earlier one or one further along the main line) shows that position again, and
  nothing is rebuilt. Any other board, a jump or a changed position among them, rebuilds the
  record as a snapshot of the synced board on its root, without the moves one by one. The
  snapshot's side to play follows what was read: an empty board is Black to play; a Fox
  handicap position at move zero (two or more black stones, no white stone, no mark) is White
  to play; a last-move mark read from the board's picture gives the move to the other colour;
  and on Fox without a mark, a board that adds exactly one stone to the record's position, of
  the colour the move number expects and with no stone gone, leaves the move to the other
  colour (Black after an even number), unless the record has stones placed or removed without
  moves, a handicap declaration, or a declared side to play up to that position. When none of these decides it, the side to play
  stays what it was. A side to play that a snapshot position of the
  record declares itself (`PL`) comes before all of these. Go and Gomoku records behave alike
  here, and
  so do both tools: the simplified tool for macOS and Linux reads the visible screen only,
  and this helper's foreground and background ways of reading another program's board differ
  only in how the picture is taken. LizzieYzy Next (Java) does the
  same. With two-way sync a move played here at the end of the main line is clicked on the target
  window, and the next move waits until the helper confirms it. A variation tried at an earlier move
  stays here; Java clicks it on the target too. The float board follows the helper's
  target rectangle and draws like Java's: candidates, the hovered variation (only its own stones
  over the target's board, captured points as board-coloured discs with a crosshair, step-by-step
  with auto-replay of variations, the wheel setting the depth; without auto-replay a variation
  shortened to one move, as one with too few playouts or beyond **Max candidates** (候选点上限) starts,
  stays hidden until the wheel lengthens it), and the **Move rating** (落子评价) and last-move marks
  only while move numbers are off. Unlike Java's float board, which shades **Move rating** marks
  continuously, they use the main board's six levels and colours, so a move looks the same on both.
  Output of a helper that was replaced or has ended is ignored, and exit stops only the helpers this
  program started. When the helper ends by itself with an error, a message gives the reason it
  printed before starting, if any, and its exit status. Java shows nothing. Diagnostics record
  the outcome, not the helper's output. **Full Logs** (完整日志) can add byte counts; starting
  them does not turn on screenshots. When **Diagnostics and Logs** (诊断与日志) shows that sync frames
  are linked, the exported ZIP can trace a board from capture and recognition through
  delivery to the desktop app. A sent board may never arrive. The app records receipt
  separately from the outcome, such as no change, a move played, a conflict held for
  another look or a rebuild. For automatic moves, an attempted click and a stone seen
  on the board are separate events. A move rolled back after a missing confirmation
  is recorded as a failure. Older helpers can still sync without linking frames.
  For linked boards, match the desktop run and connection in the ZIP, then compare
  `helper_frame` on receipt with the helper's sent frame number. A screenshot's `elapsedUs` and
  the helper journal's `us` have different starting points. Match the host, connection and
  frame number rather than subtracting these timestamps. A missing send record
  can mean it fell outside the chosen period. It does not mean the board was never sent.
  If only the linked helper records diagnostics, its entries can still be exported after
  restarting the app. The desktop app keeps the connection reference but skips its own
  board events. For a helper that recorded only Full Logs, select **Include protocol details
  this time** (仅本次附加协议细节) when exporting. Changes to the helper's switches apply
  only to the instance shown when you changed them.
  A compatible Windows helper negotiates [local screenshots](interface.md) separately
  on the linked connection. Only an explicit permission can enable saving. The older
  screenshot switch stays off. A new connection needs a fresh confirmation, and only
  a matching reply for the current settings can confirm that saving is active.
  **Board synchronization tool settings** (棋盘同步工具选项) keeps Java's **Always keep
  board state synchronized** (总是保持棋盘一致) and **Take focus when the mouse wheel is used on candidates**
  (滚轮控制变化图时自动获取焦点); **Do not play sounds during sync** (同步时不播放落子声) mutes stone sounds while syncing.
- **Board synchronization tool(Simplified)** (macOS and Linux): starts Java's simplified
  readboard tool (`readboard-1.6.2-shaded.jar` in `readboard_java/` next to the program, run by the
  Java runtime bundled there; a Java installed on the system is not used) with Java's arguments:
  the interface language (Thai shows the tool in English), its own look, the frame font size at the
  window's display scale, and the board width and height of the current record (15×15 for a 15×15
  Gomoku record). In its window **Select Board** (框选棋盘) or **Select Row One** (框选1路线) marks
  the board on the screen and **Continuous Sync** (持续同步) reads it: moves the board shows become
  the record's moves as with the Windows tool, and with **Two-Way Sync** (双向同步) a move played
  here is clicked on that board. **Auto Play** (自动落子) with a colour lets the engine play that
  colour's moves with the tool's time and visit limits; they are clicked on the board like a move
  played here. The tool reads only what is visible on the screen: it has no float board, platform
  choice, background reading, logging or update of its own. It keeps its settings (**Two-Way Sync**
  among them, saved when its window closes) in `readboard_java/` of the data directory, where its
  help documents are copied. When its files are missing the menu says so; when it cannot be
  started the message gives the reason. See
  [platform verification](platform-status.md) for where it has been verified.
- **Board synchronization tool(Simplified)** in a Linux Wayland session: the tool is an X11
  program and runs through XWayland. When the program runs in a Wayland session
  (`XDG_SESSION_TYPE` is `wayland` or `WAYLAND_DISPLAY` is not empty), it starts the tool with one Java
  argument the Java version did not give, `-Dawt.robot.screenshotMethod=dbusRemoteDesktop`, so that
  the tool reads the screen and clicks through the desktop's remote desktop permission; without
  it, clicks for **Two-Way Sync** and **Auto Play** reach only other X11 programs, not native
  Wayland windows such as a browser. The first **Select Board** after the tool starts asks for
  that permission in GNOME's **Remote Desktop** dialog: turn on **Allow Remote Interaction**
  (needed for the clicks), keep **Remember This Selection** ticked and choose **Share**. The
  dialog can open behind the tool's full-screen selection layer; bring it forward from the dock
  (its icon is **Portal**) or the Activities overview. With **Remember This Selection** the Java
  runtime keeps the permission (`~/.java/robot/remote-desktop-tokens.properties`) and the tool does
  not ask again when it is opened later. In an X11 session (and on macOS) the tool gets Java's
  arguments, and in a GNOME X11 session this dialog does not appear. This was verified on Ubuntu
  24.04 with GNOME 46; other desktops and newer GNOME versions have not been tried.
- **Board synchronization tool(Simplified)** on macOS needs two permissions, which macOS asks for
  on behalf of the program (the prompts and the lists in *System Settings > Privacy & Security*
  name *LizzieYzy Next*, not Java): screen recording, asked at the first **Select Board**, and
  control of the computer, asked at the first click the tool makes for **Two-Way Sync** or **Auto
  Play** (that first click is lost; play the move again once allowed). In each prompt choose *Open
  System Settings* and switch the program on. When macOS then offers to quit and reopen the program,
  *Later* is enough: the tool reads and clicks without a restart. The tool's window stays above
  other windows and can cover the upper part of a prompt; its buttons stay visible below. After the
  program has been restarted, macOS can also ask whether the program may bypass the system's window
  picker and access the screen directly: allow it. Each version of the app is signed for itself
  (ad hoc), so after an update macOS no longer applies the permissions it gave the previous
  version and asks again, even though *System Settings* still shows the program switched on;
  switching it off and on does not help. Remove the program from both lists with the minus button,
  then allow it again when the tool asks. On macOS 27 with Chinese as the system language, those
  two lists appear as `录屏与系统录音` (screen and system audio recording) and `设备控制和数据访问`
  (device control and data access); their English list names on macOS 27 were not checked.
- On a Gomoku record the synced moves capture nothing, whatever the board size; what the
  helper can read is up to the helper. A 15×15 Gomoku board in another window syncs with the
  Windows tool's **Background** (其他(后台)) platform, a custom 15×15 board size and **Select first row**
  (框选1路线) over the board's outer lines: the record stays 15×15 and the stones match the
  window's, including a stone that Go would capture.
- GMA (the Windows helper's engine auto-play; KataGo with `kata-genmove_analyze` only, otherwise
  `This mode only supports KataGo`, which Java showed in Chinese in every language): each move
  reads the engine's pondering, time and visit parameters, sets the
  helper's limits, asks the move for the synced position, plays it and has the helper click it.
  While GMA holds the engine, games against AI, engine matches and HumanSL games are refused; while
  a move is in flight, switching, restarting or closing the engine (also through **Remote Compute**
  (远程算力) or applying a settings import), **Contribute** and a **Web Viewer** viewer's trial are
  refused too, and an engine that ends meanwhile is not restarted automatically. GMA is not armed
  while a trial holds the engine. Clearing GMA (stopping the sync or the helper ending) gives the
  original parameters back once the engine holds the record's position again; when a trial started
  between two moves holds the engine, they go back as soon as it ends. If the engine refuses them it
  stays unrestored (`Engine not restored (…)`) until it is switched or restarted. Arming GMA leaves
  a running analysis alone, as Java does: it goes on while GMA waits for the opponent, and each
  move's first engine command ends it before the move is asked. After a played move asked with
  pondering the engine goes on pondering by itself on that position; restarting the engine there
  hands the analysis to the new engine once it holds the position. Any other answer of the current
  arming except a failed one (a move played without pondering, a pass, a resignation) leaves the
  analysis paused; Space resumes it, and the helper's resume (`resumeponder`) does so once GMA is
  cleared, as it starts no analysis while GMA is armed. A failed answer (refused, or naming no move
  of the board) pauses nothing, and a move answered after GMA was cleared is neither played nor
  pauses the analysis. Unticking background analysis in the helper (`playpon off`) while GMA is
  armed and no move is in flight, before its first move as between two, turns the engine's pondering
  off at once (its own value goes back when GMA is cleared) and stops a running analysis, as Java
  does; resuming it analyses the same position again, and a **Batch analyze** (批量分析) started
  meanwhile stays paused. The **Custom Compute** (自建算力) engine (**Remote Compute**'s WebSocket link)
  cannot ponder in the background: GMA leaves the pondering parameter alone on it, and when the
  helper asks for pondering (`playpon on`) each arming first shows **ReadBoard pondering
  difference** (ReadBoard 后台思考能力差异). GMA waits for the answer: **Confirm** (确定) or **Do not show
  again** (不再提示) lets it play with the helper's fixed time and visit limits, **Do not show again**
  is saved; closing the notice leaves GMA waiting until the helper arms it again.

## Web Viewer

- **Web Viewer** (**Sync > Web Viewer**, the bottom bar's **Sync** popup, function search): **Start
  Web Viewer** (启动 Web 旁观) serves Java's viewer page to browsers on the network, at the address
  shown after the window title (`| Web: http://<this machine's address>:9998`) and copied by **Copy
  Access URL** (复制访问地址). The address is that of the interface the system routes outward through; on
  a network without a default route it is the first IPv4 address of an interface that is up and not
  loopback, and only without any such interface `127.0.0.1`. The page listens on every network
  interface; the page uses port 9998 and the board stream 9999, each moving up to nine ports further
  when taken. The ports and the limit of 20 viewers come from settings (imported from Java's
  `web-board` section) and are not edited in the client. Viewers see the shown position, its
  candidates, **Kata Position** (Kata形势), win-rate/score graphs and **Problem moves** (问题手) list.
  The page is in the interface language the program runs in when the share starts, with **Follow
  system** (跟随系统) resolved as for the interface, and sets its `lang` to match; changing the
  language takes a restart, so it stays the same for the share. Java's page was Chinese in every
  language. Only the page's fixed texts and its language go into the page, nothing a viewer sends.
  Only the page's own three files are served, never records, settings or anything else, and nothing
  is sent unless the share runs. The page has no password, so anyone who can reach the address can
  watch. A viewer may enter a trial (the page's **Start trial** (进入试下)): one viewer at a time plays variations from
  the shown position; they are added to the open record as side branches, never the main line (a
  position without continuation first gets an end placeholder, removed again when nothing was played
  there). The desktop and every viewer follow them and the foreground engine analyses them. While it
  runs, desktop moves and **Komi** (贴目) changes are refused with Java's 3-second hint (on a Gomoku
  record the **Gomoku rule** (五子棋规则) panel may still change the **Draw bias** (和棋归属), as the
  toolbar may, but not the rule), desktop browsing waits, and the GTP console, switching, restarting
  or closing the foreground engine (also
  through **Remote Compute** or applying a settings import), saving the engine list and modes that
  take the engine (games against AI, **AI Coach**, engine games, flash/automatic/whole-game
  analysis, batch, tracking, benchmark, **Contribute**, GMA) are refused; in **Double engine mode**
  (双引擎模式) restarting or replacing the secondary engine is refused too, closing it is not; an engine
  that ends meanwhile is not restarted automatically. It ends at the viewer's **Exit trial** (退出试下), after five
  idle minutes, by **Force Exit Trial** (强制结束试下) (**Sync > Web Viewer** and the **Sync** popup, one
  action, enabled only while a trial runs), when the share stops or when another record opens;
  browsing then returns to where it started. Automatic moves are not played while a trial runs, as
  desktop moves are refused; they are played again with their settings once the trial ends (Java
  still played, on the position the trial started from). Since Java placed only the first
  placeholder, a trial continued past the record's last move could extend the main line there; here
  it stays a branch. A trial needs a free foreground engine that has finished starting, so none
  starts while the desktop switches or restarts the engine or, in **Double engine mode**, the
  secondary engine, nor while **Fox AI direct connection** owns the record, from **Start** (开启) on,
  before its first position arrives; the viewer gets the engine-busy answer (Java admitted the trial
  while Fox only listened). **Stop Web Viewer** (停止 Web 旁观) or quitting closes both ports and
  disconnects every viewer; messages of a stopped share never reach a later one. A firewall between
  viewer and this machine must allow both ports.
