# Online records and board sync

Online record sources, live games, 野狐 AI 直连, the board synchronization tool and Web 旁观.

## Online records

- 在线棋谱 is one window for getting records from the web, with the program's own title bar like
  the main window's (drag to move, double-click or the button to maximize, minimize, close; on
  macOS the system's buttons over the bar) and five tabs: 链接 (文件 > 打开在线链接, `Q`), 弈客直播
  (同步 > 弈客直播, `Shift+O` or the bottom bar's 同步 popup), 野狐 (同步 > 野狐棋谱 or the bottom
  bar's 同步 popup), 腾讯 (同步 > 腾讯棋谱) and OGS (同步 > OGS棋谱). The toolbar's single 在线棋谱
  button opens whichever of 野狐, 腾讯 and OGS the window showed last (remembered across restarts;
  野狐 before any was shown), and its tooltip names that platform. Each of these entries, and
  function search for the tab's name, opens the window at its tab, or brings the open window
  forward and switches to that tab; the tab row is one `Tab` stop and `←` `→` `Home` `End` change
  tabs. Switching to 野狐, 腾讯 or OGS in the row counts as opening it from its entry, so each time
  启动Lizzie时预加载引擎 may start the analysis process. The first time, 野狐 and 腾讯 show the
  saved account or query at page 1/1 (腾讯 takes 野狐棋谱's 打开棋谱后此窗口 then, see below) and
  OGS an empty field with its 近期搜索 buttons. Closing the window or `Escape` hides it with every
  tab as it was, except OGS, which starts empty next time (see below). 弈客网页版, 弈客大厅 and
  野狐 AI 直连 keep their own windows.
- 野狐棋谱 (同步 menu, the toolbar's 在线棋谱 button or the bottom bar's 同步 popup) opens the 野狐 tab
  of 在线棋谱 (Java's search window); opening it also lets 启动Lizzie时预加载引擎 start the
  analysis process, as in Java.
  Search a Fox account by 昵称 or UID (搜索 or `Enter`); 当前野狐账号 and up to eight 近期搜索
  buttons (a saved UID searches by UID; 清空历史 asks first) show the account. The table lists 25
  public games per page with Java's columns, the result of a game the account won or lost in the
  gain or loss colour, and after 结果 a 胜负 column: a green check for a win, a red cross for a
  loss (named 胜 / 负 for screen readers), empty for a game without a winner; `|<` `<` `>` `>|` page
  through them, and on the last page (or the one before it, once there are four) the next Fox
  list is fetched, until 没有更多棋谱. 打开 or a double click downloads a game behind a progress
  overlay; it opens through the ordinary open path as a new unsaved record without a file of its
  own (saving asks for a name), and 打开棋谱后此窗口 then minimizes, hides or keeps the window. An
  unknown account, a network error or an unreadable game shows Java's message and keeps the
  current record. Before the first search, after a search that finds nothing and after a failed
  search, the table area says which it is and what to do. Closing the window or `Escape` hides it
  with its list. The window uses only
  Fox's public read-only queries, follows Settings > 网络代理, tries each request up to three
  times, and never writes the account or Fox's replies to the log. Downloaded SGF is corrected
  like Java (Fox's windowed variation tree is merged back) before the ordinary SGF reader reads
  it. The searched account, 查询方式, 打开棋谱后此窗口 and 近期搜索 are kept in the settings and
  imported from LizzieYzy Next; Help > 清除所有个人数据 also clears 近期搜索. Unlike Java, a failed
  list page does not end a game download that is running. Fox's list currently ignores its paging
  cursor, so the next list repeats the newest games (Java sends the same request).
- 腾讯棋谱 (同步 menu or the toolbar's 在线棋谱 button) opens the 腾讯 tab of 在线棋谱 (Java's
  Tencent Weiqi search window), laid out like 野狐棋谱; opening it also lets 启动Lizzie时预加载引擎
  start the analysis process.
  Enter a Tencent Weiqi nickname or numeric UID (搜索 or `Enter`; an all-digit text is also sent
  as the UID); 当前腾讯查询 and up to eight 近期搜索 buttons (清空历史 asks first) show the query.
  The table lists 25 games per page with Java's columns (time, players with their UIDs, ranks,
  result, moves) and 野狐棋谱's 胜负 column and result colours for the searched player, and the
  last pages fetch the next Tencent list behind a 正在加载更多腾讯棋谱 card until 没有更多棋谱. 打开
  or a double click downloads a
  game; it opens through the ordinary open path as a new unsaved record without a file of its
  own, with every variation and comment the service sends. As in Java, the record's KM is not
  taken as the komi (Tencent writes komi × 100) unless the game starts from setup or handicap,
  so the current komi stays. 打开棋谱后此窗口 minimizes, hides or keeps the window; until chosen
  here it is 野狐棋谱's choice at the time the window is first opened in this run. A network
  error, a service error or an unreadable game shows Java's message and keeps the current
  record; an empty record reply or a successful reply without a list or record is reported as a
  failure instead of leaving the window waiting as Java did, and a failed list
  can be asked for again. The window uses only Tencent's public read-only queries, follows
  Settings > 网络代理, tries each request up to three times and never logs the query or the
  replies. The last query, 打开棋谱后此窗口 and 近期搜索 are kept in the settings and imported from
  LizzieYzy Next; as in Java, 清除所有个人数据 does not clear them. The service currently answers
  nicknames (including a player's English name) but returns no games for a numeric UID, and
  shows a resignation as a 0-point win (Java shows the same). The searched player is found on a
  game by the UID (an all-digit search) or by the searched text as any of the side's names
  (nickname, English name, name); Java compared only the shown nickname, so a search by English
  name marked every game lost. A game the player cannot be placed on shows neither win nor loss.
- OGS棋谱 (同步 menu, the toolbar's 在线棋谱 button, or function search) opens the OGS tab
  of 在线棋谱 (the online-go.com game browser), laid out like 野狐棋谱; opening it also lets
  启动Lizzie时预加载引擎
  start the analysis process. Enter an OGS username or numeric player ID (搜索 or `Enter`); the
  line under the search shows the player found as `name (ID)`, and up to eight 近期搜索 buttons
  repeat earlier searches (清空历史 clears them). The table lists the player's completed public
  games, 20 per page and newest first: end time (in local time), Black, White, result (`B+R`,
  `W+T`, `B+6.5 points`, `Void`, …; in the gain or loss colour when the searched player won or
  lost, as in 野狐棋谱), 胜负 (the searched player's win or loss by player ID, as in
  野狐棋谱; empty for a void game, a draw or a game without the player) and board size;
  `|<` `<` `>` `>|` page through them. The table
  takes keyboard focus as one stop: `↑` `↓` `Home` `End` choose a game and `Enter` opens it, as a
  double click or 打开 does. The game is downloaded as SGF and opens through the ordinary open
  path as a new unsaved record (with its komi), so loading and analysis work as for 野狐棋谱 and
  腾讯棋谱; no engine is needed to browse or open a game. 打开棋谱后此窗口 then minimizes, closes or
  keeps the window. While a search, a page or a game is being fetched, the search field, 搜索,
  the 近期搜索 buttons, 清空历史, the page buttons, each game's 打开 and 打开棋谱后此窗口 are
  disabled until it ends, and the table takes no clicks or double clicks and `Enter` opens
  nothing; `↑` `↓` `Home` `End` still move the selection in a table that has the keyboard focus.
  Java (`OgsKifuBrowser.updateControls`) disables the whole table, so there the selection does
  not move during a request. 野狐棋谱 and 腾讯棋谱 never disable their 打开棋谱后此窗口, as in Java.
  An unknown player, a player without completed public games, a network error and OGS limiting
  requests each say so in the table area or under the
  page buttons; OGS limiting requests (HTTP 429) and an unknown player ID (HTTP 404) are told by
  the status alone, also when OGS sends no body or breaks it off. A failed download keeps the
  current record. Closing the 在线棋谱
  window (or `Escape`) cancels OGS's request and withdraws a downloaded game that is still waiting
  to open (for example while a borrowed engine is being given back); opening another record
  meanwhile ends the window's download at once. A reply arriving later changes nothing. Closing
  the window (close box, `Escape` or 打开棋谱后此窗口 关闭) leaves the OGS tab as Java's new window
  starts: an empty field, no player, no list and no selection; 近期搜索 and 打开棋谱后此窗口 stay.
  Minimizing the window or switching tabs keeps what was typed, the list and the selection.
  File > 打开在线链接 also accepts an OGS game address (`https://online-go.com/game/<id>`) or SGF
  download address (`https://online-go.com/api/v1/games/<id>/sgf`), recognized as Java does: the
  whole text must be a valid address, and the game ID may have any number of digits. The game is
  downloaded once and opened the same way, and a failure says so and keeps the current record.
  Anything that ends a follow (reopening 打开在线链接, its 中断, another link, 新建 / 清空棋盘) also
  ends an OGS import still running, without a record or a message, and so does opening another
  record meanwhile. Other links are followed as before. Only OGS's public API is read (no
  sign-in, no credentials), each request is sent once without following redirects, over
  Settings > 网络代理, and the searched name is never written to the log. Differences from Java:
  近期搜索 and 打开棋谱后此窗口 are kept in the settings (Java forgets them when the window closes;
  until chosen here, 打开棋谱后此窗口 is 野狐棋谱's choice), and Help > 清除所有个人数据 clears
  近期搜索; Java shows one message for every failure, while here OGS limiting requests (HTTP 429)
  has its own message and an unknown player ID is reported as no matching player; each game has
  its own 打开 button, as in 野狐棋谱; an OGS import from 打开在线链接 can be ended, while Java's
  runs to the end once started (Java `OgsKifuImport.download`).
- 在线棋谱 and 弈客直播 (同步 menu, the bottom bar's 同步 popup, function search):
  - 文件 > 打开在线链接 (`Q`) stops any follow, fills in a link from the clipboard and follows
    what the link names, like Java: 弈客 new live rooms (`#/live/new-room/…`, read every 刷新
    seconds from the signed detail service), older 弈客 live rooms and game rooms (the 弈客
    Socket.IO room), a 弈客 live board (read once), 野狐分享 and 腾讯欢乐 broadcast links (the
    huanle WebSocket), and any other link, which is read once and opened as an SGF record.
    The 弈客 kinds are recognized only on `https://yikeweiqi.com` and its subdomains, on the
    default port; the same link shape on another host, over `http` or on another port is any
    other link, also when it carries 野狐 or 欢乐 share keys (the 弈客 shapes are checked first,
    as in Java). Java recognized them on every host; its older live-room, live-board and
    game-room links read the `golive/dtl` detail from that host's `api.` server, while new live
    rooms and 对局室 used fixed 弈客 service addresses. Here the `golive/dtl` detail is always read
    from `https://api.yikeweiqi.com`.
    中断 stops the follow, empties the link and puts the window aside; closing the window leaves
    the follow running. 新建 / 清空棋盘 and anything else that starts an empty board (人机对弈, AI
    陪练, 跑谱贡献) also ends the follow, as in Java; an engine match keeps it. An unknown link
    shows 无效的链接.
  - 弈客直播 (`Shift+O`) opens the 弈客直播 tab: the 推荐 / 地方 / 个人 lists with Java's columns,
    filtering, sorting (by clicking a header, or `Tab` to the header row, `←`/`→` and `Enter`),
    刷新 / 更多, and 同步 (or double-click / Enter) to follow a room. A window too narrow for
    every column scrolls sideways rather than cut 对局 and the players below four characters. The
    胜率 column reads in the interface language (`Black 1.3% / White 98.7% / -8.9pts`); Java wrote
    黑 / 白 / 目 in every language. As in Java it is empty without the room's realtime analysis and
    leaves the score out when it is 0.
  - A followed source only writes the main line. Your variations, comments and marks stay. The
    cursor follows a new move only from the live end, on the first sync, or with
    同步 > 有新的一手时总是跳转到最新一手. Java replaced the whole game on every update, losing
    variations and moving the cursor; this client does not. A finished game adds its result to
    the last move's comment.
  - 打开弈客网页版 (on the 弈客直播 tab, or 同步 > 弈客网页版) and 弈客大厅 open a 弈客-only web
    window with the program's own title bar like the main window's (drag to move, double-click or
    the button to maximize, minimize, close; on macOS the system's buttons over the bar) and Java's
    toolbar under it (后退, address, 加载, 停止同步). Closing the window hides it; the next
    opening, and the first one after a restart, brings it back where it was. Closed while
    maximized, it opens maximized again and 还原 returns it to its position and size from before
    it was maximized (Java reopened it normal at the maximized size and lost those). 加载 (or
    Enter) of a 弈客 room address follows it, and from then on a 弈客 room
    address the page moves to is followed automatically; any other address shows URL 无法识别.
    The 棋盘同步工具 helper's 弈客 signals act on this window as in Java: its start follows the
    room the page shows (reloading it) unless it is followed already, and its stop ends the sync.
    The window title shows the follow's status. Only `https://yikeweiqi.com` and its
    subdomains load in the window, plus the frames of the 腾讯验证码 the 弈客 login shows; other
    links go to the system browser. The page can call exactly one bridge command, which reports
    its address and 对局室 replies. The client checks these reports again before using them.
    Following a 对局室 (`#/unite/…`) reads the page's own signed-in requests, so it needs a 弈客
    login in that window.
  - Reads use Settings > 网络代理 like Java; the 弈客 Socket.IO room connects directly, as in
    Java. An unusable manual proxy shows Java's 网络代理设置 warning and stops the polling or the
    broadcast connection.
  - When the 弈客 Socket.IO server disconnects or refuses the room, the follow stops as it does
    when the server ends the room, and the record is kept (Java kept showing the room as followed
    with no more updates); a dropped connection still reconnects. A 腾讯欢乐 broadcast or record
    read that the server answers with an HTTP error status fails even when its body could be read
    (Java took the error body as the broadcast or the record).
  - Commentator variations are added as side branches with their own colours, passes and
    comments. A game that arrives while a borrowed engine is being given back waits for it; 中断
    meanwhile drops it.
  Verified on Linux (X11, WebKitGTK) against the live 弈客 service: the 直播中心 list, following
  a live room while browsing, adding a variation and analysing, stopping, 打开在线链接, the web
  window's 加载 auto-follow, logging in, and following a 对局室 (new moves, a variation of your own
  kept, moving to another room in the page, 停止同步). Not run live: the 弈客 Socket.IO rooms
  (the server refused connections during the run) and the huanle broadcasts (session tests with
  constructed frames).

## Fox AI direct play

- Fox AI direct play: 同步 > 野狐 AI 直连 opens a modeless session window. It listens on
  `127.0.0.1` (port 7000 by default) for the Fox AI 1.05 protocol. Use an authorized Fox AI
  account and a compatible official client; the application does not obtain account permission.
  Start confirms that moves will be sent automatically. When a record is open, choose to save,
  replace it, or cancel; saving ends that start attempt. The current record remains until a
  complete external game state is available.
  The dialog reads the foreground KataGo's rules and limits before starting. Set the per-move
  time and visit limits there; 0 means unlimited, but the external turn clock still bounds each
  search and submission. The foreground engine must support cancellable search, parameter
  readback and the required time controls. It is reserved while the live session uses it.
  Sent moves remain pending until the peer confirms them; only confirmed moves and passes enter
  the record. A missing confirmation stops automatic play rather than resending the move.
  You can browse the confirmed history and use 返回实战 to return to the live position; browsing
  does not change the engine's live position or save live candidates into historical nodes.
  While the session owns the engine, toolbar 激进度 edits use stop/set/readback. A successful
  readback saves the confirmed PDA preference; rejected or failed edits restore the last confirmed
  toolbar value. Java settings import includes this preference. 广度 is unavailable. Closing the
  dialog leaves the session running. A normal game end restores and releases the engine while
  retaining the listener for another game. Use 停止 to also close the listener. Restoration confirms
  the original rules, limits, no-clock state and displayed position before returning the engine;
  failure leaves it unavailable until restarted. An engine that ends while the session holds it
  is not restarted automatically; stop the session and restart it. Reconnection resumes
  automatically only when the confirmed history and engine identity establish a safe
  continuation; scoring and resignation remain actions in the official client.
  The real Linux application and KataGo have been exercised with a controlled local peer,
  including confirmation, reconnect, browsing, PDA and stop/restoration. Authorized official
  account/client interoperability has not yet been verified; controlled-peer checks do not
  establish it. This TCP integration is separate from screen-reading helpers. While a session owns
  the record, neither boards the 棋盘同步工具 reads nor a running 在线棋谱／弈客 follow change it.

## Board synchronization

- 棋盘同步工具 (同步 menu and `Alt+O`, Windows only): starts the bundled ReadBoard helper
  (`readboard/readboard.exe` next to the program) with Java's arguments; opening it again closes
  the running helper first. The helper gets the program's environment without
  `WEBVIEW2_USER_DATA_FOLDER` and `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`, which configure only
  the program's own WebView, so its WebView2 keeps its own default data folder even when a
  launcher sets them. Boards the helper reads become the record's moves (a jump or a
  changed position becomes a snapshot of the synced board); with two-way sync a move played here
  is clicked on the target window, and the next move waits until the helper confirms it. The
  float board follows the helper's target rectangle and draws like Java's: candidates, the
  hovered variation (only its own stones over the target's board, captured points as
  board-coloured discs with a crosshair, step-by-step with 自动重放变化图, the wheel setting the
  depth; without auto-replay a variation shortened to one move, as one with too few playouts or
  beyond 最大候选点数 starts, stays hidden until the wheel lengthens it), and the 落子评价 and
  last-move marks only while move numbers are off. Unlike Java's float board, which shades
  落子评价 marks continuously, they use the main board's six levels and colours, so a move looks
  the same on both. Output of a helper that was replaced or has ended is ignored, and exit stops
  only the helpers this program started.
  棋盘同步工具选项 keeps Java's 总是保持棋盘一致 and 滚轮控制变化图时自动获取焦点; 同步时不播放落子声
  mutes stone sounds while syncing.
- GMA (the helper's engine auto-play; KataGo with `kata-genmove_analyze` only, otherwise 该模式仅
  支持 KataGo): each move reads the engine's pondering, time and visit parameters, sets the
  helper's limits, asks the move for the synced position, plays it and has the helper click it.
  While GMA holds the engine, 人机对弈, engine matches and HumanSL games are refused; while a move
  is in flight, switching, restarting or closing the engine (also through 远程算力 or applying a
  settings import), 跑谱贡献 and a Web 旁观 viewer's 试下 are refused too, and an engine that ends
  meanwhile is not restarted automatically. GMA is not armed while a 试下 holds the engine.
  Clearing GMA (stopping the sync or the helper ending) gives the original parameters back once
  the engine holds the record's position again; when a 试下 started between two moves holds the
  engine, they go back as soon as it ends. If the engine refuses them it stays unrestored
  (引擎状态未恢复) until it is switched or restarted. Arming GMA leaves a running analysis alone,
  as Java does: it goes on while GMA waits for the opponent, and each move's first engine command
  ends it before the move is asked. After a played move asked with pondering the engine goes on
  pondering by itself on that position; restarting the engine there hands the analysis to the
  new engine once it holds the position. Any other answer of the current arming except a failed
  one (a move played without pondering, a pass, a resignation) leaves the analysis paused; Space
  resumes it, and the helper's resume (`resumeponder`) does so once GMA is cleared, as it starts
  no analysis while GMA is armed. A failed answer (refused, or naming no move of the board) pauses
  nothing, and a move answered after GMA was cleared is neither played nor pauses the analysis.
  Unticking 后台分析 in the helper
  (`playpon off`) while GMA is armed and no move is in flight, before its first move as between
  two, turns the engine's pondering off at once (its own value goes back when GMA is cleared) and
  stops a running analysis, as Java does; resuming it analyses the same position again, and a
  批量分析 started meanwhile stays paused.
  The 自建算力 engine (远程算力's WebSocket link) cannot ponder in the background: GMA leaves the
  pondering parameter alone on it, and when the helper asks for pondering (`playpon on`) each
  arming first shows ReadBoard 后台思考能力差异. GMA waits for the answer: 确定 or 不再提示 lets it
  play with the helper's fixed time and visit limits, 不再提示 is saved; closing the notice leaves
  GMA waiting until the helper arms it again.

## Web 旁观

- Web 旁观 (同步 > Web 旁观, the bottom bar's 同步 popup, function search): 启动 Web 旁观 serves
  Java's viewer page to browsers on the network, at the address shown after the window title
  (`| Web: http://<this machine's address>:9998`) and copied by 复制访问地址. The address is that of
  the interface the system routes outward through; on a network without a default route it is
  the first IPv4 address of an interface that is up and not loopback, and only without any such
  interface `127.0.0.1`. The page listens on
  every network interface; the page uses port 9998 and the board stream 9999, each moving up to
  nine ports further when taken. The ports and the limit of 20 viewers come from settings
  (imported from Java's `web-board` section) and are not edited in the client. Viewers see the
  shown position, its candidates, Kata形势, win-rate/score graphs and 问题手 list. Only the page's
  own three files are served, never records, settings or anything else, and nothing is sent
  unless the share runs. The page has no password, so anyone who can reach the address can watch.
  A viewer may 进入试下: one viewer at a time plays variations from the shown position; they are
  added to the open record as side branches, never the main line (a position without continuation
  first gets an end placeholder, removed again when nothing was played there). The desktop and
  every viewer follow them and the foreground engine analyses them. While it runs, desktop moves
  and 贴目 changes are refused with Java's 3-second hint, desktop browsing waits, and the GTP
  console, switching, restarting or closing the foreground engine (also through 远程算力 or
  applying a settings import), saving the engine list and modes that take the engine (人机对弈,
  AI 陪练, 引擎对战, flash/automatic/whole-game analysis, batch, tracking, benchmark, 跑谱贡献,
  GMA) are refused; in 双引擎模式 restarting or replacing the secondary engine is refused too,
  closing it is not; an engine that ends meanwhile is not restarted automatically. It ends at the
  viewer's 退出试下, after five idle minutes, by
  强制结束试下 (同步 > Web 旁观 and the 同步 popup, one action, enabled only while a 试下 runs), when
  the share stops or when another record opens; browsing then returns to where
  it started. 自动落子 does not play while a 试下 runs, as desktop moves are refused; it plays
  again with its settings once the 试下 ends (Java still played, on the position the 试下 started
  from).
  Since Java placed only the first placeholder, a 试下 continued past the record's last move could
  extend the main line there; here it stays a branch.
  A 试下 needs a free foreground engine that has finished starting, so none starts while the
  desktop switches or restarts the engine or, in 双引擎模式, the secondary engine, nor while
  野狐 AI 直连 owns the record, from 开始 on,
  before its first position arrives; the viewer gets the engine-busy answer (Java admitted the
  试下 while Fox only listened). 停止 Web 旁观 or quitting closes both ports and disconnects
  every viewer; messages of a stopped share never reach a later one. A firewall between viewer and
  this machine must allow both ports.
