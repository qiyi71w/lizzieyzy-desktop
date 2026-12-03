# Engines

Local, remote and cloud engines, engine options, the GTP console, engine resources and 跑谱贡献.

## Engine list and engine options

- Engines: the engine list (the 引擎列表 page of the 引擎设置 window, opened by `Alt+X`, the
  engine menu's 引擎设置(Alt+X) and function search, also while a setup task such as a download
  runs; the window's navigation stays held meanwhile) adds, duplicates, edits, orders and removes
  engine profiles with Java's fields (name, command with Java quoting, initial commands, board
  size, komi, default engine, preload, SSH connection). Under the page title is 程序启动时自动加载
  (默认引擎, 上次的引擎, 不加载, 手动); below it the engines are listed on the left under 新增 ▾, 复制
  and 删除, and the selected engine's fields are on the right, each side scrolling on its own (a
  window 600 px wide or narrower stacks them, the list about four entries high). 新增 ▾ opens a
  menu: 从已下载资源新建 (the default item) adds, right below the selected entry, a KataGo entry
  built from an installed engine package, a downloaded weight and the shared GTP config, with the
  command 确认引擎配置 writes for them and the name `KataGo (<model>)`; it is not saved until
  保存修改. 空白引擎 adds an empty entry at the top of the list and saves it at once.
  从已下载资源新建 is unavailable while a package, a weight or the config is missing; its tooltip
  names what is missing and the page to get it.
  Each entry shows its name (cut short with the whole name in the tooltip) with the tags 默认,
  预加载 and 远程 (an SSH or 远程算力 engine, or a command that starts `ssh` or `plink` by any path:
  the engines whose threads the host manages), and a
  summary: for a KataGo engine on this computer the engine package that holds its program (or the
  program's folder and name) and its weights' short name (network and training steps), for other
  engines the command line. To reorder, drag an entry by its grip (a line shows where it lands) or
  press `Alt+↑` / `Alt+↓` (`Option` on macOS) on the selected entry; `↑` / `↓`, `Home` / `End`
  choose an entry. The selected engine's fields come under its name and tags in the groups
  程序与命令行 (名称, the 程序, 权重 and 配置 rows, 命令行 with 自动生成… and 棋力设置…, 初始命令, the
  thread setting), 棋盘 (棋盘大小 on one line, 贴目), 加载 (预加载, 默认引擎) and 远程. 复制 puts an
  identical entry right below the selected one, named "<name> 副本" (in the interface language)
  with the name ready to edit; it does not take the default mark. 复制 or 删除 on an entry from
  从已下载资源新建 that is not saved yet first asks to save it: saving it copies or deletes that
  entry, not saving drops it and ends there. For a KataGo engine that runs
  on this computer and whose command names its weights (`-model`, also written `--model`,
  `-weights`, `--weights`) exactly once, read with Java's quoting, three lists above the command
  show its program, weights and config (`-config`, `--config`; this row only when the command
  names one exactly once, and an option followed directly by another option names none and still
  counts); none show for remote, 远程算力 and non-KataGo engines. 程序 lists the installed engine
  packages, 权重 the downloaded weights (a catalog weight with what it is), 配置 the shared GTP
  config; a file the command names that is none of these gets a group of its own (外部 KataGo,
  其他位置). Choosing an item replaces only that value in the command (quoted when the path needs
  it; spelling, form and every other part of the command stay as written: in the `-option=value`
  form only what follows the `=` changes, unless that `=` is inside quotes, when the whole token
  is written again), and editing the command reads the rows again. The last item, 其他文件…, opens
  a file chooser: for the weights and config in the current file's folder when the command names
  it by an absolute path whose folder exists (otherwise in the chooser's default starting folder),
  for the program the usual program chooser. A path holding both `'` and `"` cannot be written in
  a command and is refused; the change is part of the draft below. The other catalog operations,
  moves and the start-up choice are saved at once (a move,
  like any catalog operation, first asks about an unsaved draft; the default mark stays with its
  engine); the selected engine's fields are a
  draft: the window's footer says it has unsaved changes and offers 放弃修改 and 保存修改. Choosing
  another engine or a catalog operation (删除 included, before its confirmation) asks to save or
  drop the draft first, as Java does; closing the window asks to save, drop or keep it open (Java
  closed without asking); the window's other pages leave the draft as it is. When the selected
  engine is saved elsewhere meanwhile (使用此权重 or 使用此配置… on another page, for example), the
  fields the draft did not change take the new values (the 权重 and 配置 rows with them); a field
  changed in both places keeps the draft's value, is marked 已在别处修改, and the footer names it:
  保存修改 keeps the values here, 放弃修改 takes the other ones. Unlike Java, which paused analysis
  while its modal dialog was open, the window is non-modal and analysis goes on; saving restarts,
  in its seat, a running
  engine whose command, initial commands, board size or connection changed, and leaves the others
  running. `Ctrl+1`…`Ctrl+0` switch the foreground engine; with fast engine change
  the previous engine keeps running for a quick switch back. Analysis menu items close or
  restart engines. As in Java, an engine's board size applies to a new empty game, and its komi
  becomes the game komi unless the komi was set by hand (an engine that fails to start changes
  nothing). While an engine starts the status area shows 引擎正在加载中; after a failure it shows
  引擎未成功加载. Engines report no percentage, so a section of the left card just above those
  lines (in 双引擎模式, a box above the main engine's strip on the left board) shows how long the
  start has taken, the last line the engine printed on stderr (KataGo's log time stamp removed,
  credentials masked) and 查看 GTP 控制台, which opens the GTP console window (also with Enter or
  Space when it has the keyboard focus). When the start will tune for the GPU it adds that a first
  run tunes and can take several minutes: KataGo OpenCL says so on stderr; a TensorRT KataGo
  (the packaged one) writes it only to its log, so the section says so when its tuning cache
  folder (`trtcache` under KataGo's `homeDataDir`) holds no cache yet — a cache made for another
  GPU or network still counts as one, and that start tunes unannounced. It goes once the engine is
  ready. After a failure it shows why: the engine's last stderr line when the process ended while
  starting, else the failure itself (an exit code, a refused start — a thread policy without a
  recommendation, or a packaged KataGo too new for this macOS, explained as in the failure dialog
  with both versions — a launch error, a remote or 智子 connection failure, an answer the start
  could not use), in the interface's language where the program words it and with credentials
  masked. Its close box hides it; the next failure, also an immediate one with the same reason,
  shows it again. As in Java, an engine that ended and was not started again is still the current
  engine: 重启当前引擎 starts it again. During an engine game the list's changes are refused with a
  message; the list keeps the saved engines and the page keeps the selection and any draft.
- 自动检测引擎是否存活 (综合设置 > 高级 > 日志与分析刷新, on by default, Java's
  `ui.auto-check-engine-alive`): when the foreground engine's process ends unexpectedly after it
  was ready, or a remote engine's command ends on the host or its connection is lost, the same
  engine starts again in the foreground. It is brought to the current position with the game's
  komi, rules and board size (the profile's komi and board size are not applied again), and it
  analyses again unless analysis is paused; a position the user moved to meanwhile is the one
  synced. Java's non-modal 引擎异常关闭 window still reports the end, and the workbench stays
  usable. There is no restart when the setting is off, when the engine failed while starting,
  when it was closed, switched or ended by the user or at exit, when it was not the foreground
  engine, while it was lent to a background analysis (or being given back), or while it was left
  unrestored. An engine restarted this way is restarted again only after it produced an analysis
  line or a legal move, so an engine that keeps crashing is not restarted in a loop; a launch
  failure is reported like any start, and an engine that refuses the position it is brought to,
  or whose rules prompt for a record's rules it cannot apply is answered with No, is left
  unrestored (引擎状态未恢复 in the status area, no dialog, no further attempt). The
  ending is noticed at once from the process or connection, not by polling. Unlike Java, a local
  engine is restarted too (Java's check missed a local process that had ended).
- KataGo search parameters (standard KataGo in the foreground; Leela Zero and Sai have the options
  below, `KataGoPda` builds their own parameters):
  - Top toolbar 激进度 (`playoutDoublingAdvantage`) and 广度 (`analysisWideRootNoise`): ticking the
    box or each edit of the value sends `kata-set-param` at once and the analysis searches again;
    unticking sends 0. 激进度 follows Java: a value outside -3..3 only turns the field red and is
    still sent, and text that is not a number sends 0. 广度 follows the newer Java: while ticked,
    text that is not a number in 0..2 (an empty field too) only turns the field red; nothing is
    sent, the engine keeps the value in effect and the stored results stay, and the next valid
    value is sent as usual. A 广度 change lets every stored result give way to the next one.
    After an engine starts, both values are read back with
    `kata-get-param` and the toolbar shows what the engine holds (it keeps the user's own
    entries otherwise). The groups show only while the foreground engine is KataGo and no
    engine match holds the parameters: from its start until it has ended and given each engine
    its values back; then they show what the engine reports again. In a 人机对弈 game both reach
    the playing engine, except 广度 in a Genmove game. When an analysis game turned 广度 off
    (对局时不使用广度) and the user changed it during
    the game, the end gives back the 广度 field's value and ticks it again if 广度 (or its
    自动加载) was on before the game, else the engine keeps the last value sent. They
    are disabled while the engine is busy elsewhere (GMA, an unrestored engine, and for 广度
    野狐 AI 直连, whose session owns the 激进度 edits; its 激进度 stays shown while it runs).
  - 激进度 黑方／白方 (`playoutDoublingAdvantagePla`, this product's; Java leaves it to KataGo, which
    gives the 激进度 to the side to move, so its bias changes sides with every move): while the
    toolbar's 激进度 is ticked with a nonzero value, two segments after its `...` choose the side
    the 激进度 favours whichever side is to move (default 黑方). Choosing the other side sends
    `kata-set-param playoutDoublingAdvantagePla BLACK|WHITE` at once, without a restart; with a
    nonzero 激进度 the foreground engine's stored results give way (the 双引擎模式 secondary engine
    keeps its side and its results). The choice is saved with the other KataGo
    parameters and every ordinary KataGo gets it first when it starts, so it also decides which
    side KataGo's own moves favour in a 人机对弈 game. An engine kept running (快速切换引擎, 预加载)
    that takes the seat again gets the current side before it analyses when it holds another,
    including after a GTP console write the engine accepted: another side, or an empty value (or
    none), which returns KataGo to favouring the side to move. The program always sends ordinary
    KataGo a side. A `KataGoPda` engine and an engine started for an engine match never get it.
    While the 激进度 is unavailable (GMA, an engine match, another holder) the segments are
    disabled. In GMA or while another holder has the engine, a side changed in the 引擎参数
    window is refused with the same notice, saving nothing; during an engine match the window
    locks the side with its rows (see below).
  - The engine menu's 引擎参数 (`Alt+D`) or the toolbar's 参数 opens 设置KataGo引擎高级参数 (without a loaded
    engine: Java's "no engine" hint). The rows start from the values the engine reports (as the
    toolbar shows them when they are the same value). 确定 applies only what was changed since
    the window opened: a changed row's value (0 when 修改 is off) is sent and saved, a changed
    自动加载 is saved, and an unchanged row never overwrites newer engine or saved values;
    自动加载 makes every KataGo that starts get that value before the read-back (the 激进度
    row is skipped for a `KataGoPda` engine); 在工具栏中控制 shows or hides the toolbar group.
    The 激进度 row also holds the 黑方／白方 choice (shown while the row's 激进度 is nonzero; it follows
    the toolbar's choice until changed here and is applied by 确定) and a note that dynamic PDA
    (`dynamicPlayoutDoublingAdvantageCapPerOppLead`) only affects KataGo's own moves in games
    against it and is set in the engine's configuration file, taking effect after a restart.
    While an engine match holds the parameters both rows are locked, with the line
    “引擎对局中请通过‘对局参数’修改。” under them, and 确定 saves only 自动加载 and 在工具栏中控制.
    Without 自动加载 a starting engine keeps its own configuration values. The eight Java keys of
    these controls are taken over by the LizzieYzy Next import. Function search shows a hidden
    group, and a hidden top toolbar, for the current run without changing the saved choices.
  - 搜索线程数（本次运行） in the same window belongs to the running KataGo process only and is never
    saved. Opening the window shows the last value this process confirmed (读取中／刷新中) and reads
    `kata-get-param numSearchThreads`; a failed read shows 刷新失败. Ticked with a whole number
    1–1024, 确定 sends `kata-set-param numSearchThreads N` (确定, 取消 and closing wait for the
    answer) and saves the other rows once the engine accepts it, as they are then (a row edited
    while waiting is saved and sent as edited); an invalid number or a refusal
    (with the engine's reason) leaves the window open. Unticking an override of a local engine asks
    whether to restore the startup source (KataGo configuration file, saved benchmark
    recommendation with its value, or explicit launch command); confirming restarts the engine,
    brings it back to the current position, reads the new process's value and saves the other
    rows, and only then analyses again (unless analysis was paused). An SSH / 远程算力 / `ssh`
    command engine cannot be restored from here and
    keeps its override ticked; its state is unknown until set. A restarted engine, or another
    engine process, starts without the override, and the window reports a stale engine if the engine changed while
    it was open. Requests are refused while the engine is occupied (games, matches, GMA, a lease,
    an unrestored engine, a restart in progress; AI 陪练 searches with its own engine and does not
    count) and fail after 8 s without an answer.
- Leela Zero / Sai options: with Leela Zero or Sai in the foreground, the engine menu's 引擎参数 (`Alt+D`) or the
  toolbar's 参数 opens 设置Leela(Sai)引擎高级参数 with Java's four rows (最大内存, 访问量, 延迟缓冲,
  认输胜率; the labels give Java's ranges, which are not checked). 确定 saves the rows and sends
  `lz-setoption name <option> value <value>` for each row whose 修改 is ticked, then the analysis
  searches again; an empty value sends nothing. A row with 修改 and 自动加载 is sent to every Leela
  Zero / Sai that starts. In an analysis-mode engine match, 访问量's 自动加载 sends
  `lz-setoption name Visits value 1000000000` to the Leela Zero / Sai participants before the
  game; when the game ends, a participant that keeps running gets back the 访问量 it was last
  given (自动加载 at its start or 确定 here), confirmed before it is handed back (Java left the
  1000000000 in place). The rows are global, as in Java, and the twelve Java keys are taken over
  by the LizzieYzy Next import. Other engines never get `lz-setoption`: for an engine that is neither
  KataGo nor Leela Zero / Sai (Sayuri, Pachi, Leela 0.11, unknown engines) the entry shows Java's
  "not Leela or Sai" notice instead of the window, where Java would open it.
- 激进度's `...` button: with an ordinary KataGo it opens 设置KataGo引擎高级参数 located at the 激进度
  row (scrolled to, outlined and focused, as function search locates a setting); function search's
  打开 PDA 选项 presses the same button. With a `KataGoPda` engine in front it opens the dedicated
  KataGoPda 激进度设置 dialog. The button is hidden while an engine match holds the parameters.
  Choose 不启用PDA, 动态PDA with a nonzero coefficient, or 固定PDA with a value (one of the three,
  as a segmented control).
  确定 saves the choice; 取消 leaves it unchanged. An empty value is saved without sending a
  command. Only an engine whose GTP name begins with `KataGoPda` receives `pda`, `dympdacap`,
  `getpda` or `getdympdacap`.
  自动加载 applies the saved choice after startup read-back and again on the first white move
  of a handicap game. These are the Java implementation's triggers, not every new game. Like
  Java's saved command, the automatic apply of 动态PDA sends only `dympdacap <coefficient>`, so
  the engine keeps (and the toolbar shows) its own PDA; only 确定 also sends `pda 0`.
  The six Java PDA-dialog settings import as a mode, numeric values and an automatic-apply
  choice; an invalid `auto-pda` command is reported as an invalid value, never stored as a raw
  command. Explicit mode/value keys take precedence; a parsed command supplies missing fields.
- With a `KataGoCustom` or `KataGoPda` engine, right-click an empty intersection for
  优先分析此点 (`setmaxpolicy <coordinate> 1.1`) or 清除优先分析 (`clearpolicy`). Choosing a priority
  point starts analysis if it is paused. Reported priority candidates remain visible beyond the
  candidate-count and low-visit display limits, and a result that came while the point was chosen
  keeps it as a candidate for 棋力评估, as Java does. A move clears the temporary priority selection
  without sending `clearpolicy`; it is not saved in the record or preferences.
  The private protocol is covered with controlled engines; acceptance by a real KataGoPda
  binary remains unverified.

## Remote and cloud engines

- <a id="remote-engines"></a>Remote (SSH) engines: the engine list's 远程 group (the 远程引擎（SSH）
  switch, then 地址 with IP and 端口, 用户名, 登录方式 密码 or 密钥, and the 密码 field or the 密钥文件
  with 浏览…; the table's 远程 column) and 精析设置's 远程引擎 (the same rows) run the command on the
  host over SSH (a port that is not a number
  means 22). An engine command runs exactly as written; the analysis command gets the same
  `analysisPVLen` and thread overrides as a local one, like Java. Paths, models and files belong
  to the host, so thread benchmarks, GTP configuration detection, 自动生成 and resource
  management are not offered for such engines. The host key is trusted on first use and kept in
  `ssh-known-hosts.json` beside `config.json`; a different key is refused before anything is
  sent, and the failure dialog shows both SHA-256 fingerprints with 信任新密钥并重试, which trusts
  only the key shown there and starts the engine again in the seat it failed in (in 双引擎模式 a
  secondary engine stays the secondary one). When `ssh-known-hosts.json` exists but cannot be read
  or is not valid, every connection is refused before anything is sent, as in Java, and the file
  is left as it is (信任新密钥并重试 does not rewrite it either); the failure names the file so it
  can be repaired or restored. Moving it away makes the next connection to each host trust the key
  that host offers. The same file holds the key of the 智子 model list's server (Cloud engines,
  below). When `ssh-known-hosts.json` is a symbolic link, a newly trusted key is written to the
  file it points to and the link stays; a link whose target does not exist yet counts as no
  trusted keys, as in Java, and the target is created. The connection offers the SSH library's modern
  algorithms first and, after all of them, the SHA-1 ones older servers may be limited to: the key
  exchanges `diffie-hellman-group14-sha1` and `diffie-hellman-group-exchange-sha1`, and the message
  authentication codes `hmac-sha1-etm@openssh.com` and `hmac-sha1`, as Java offers them. A current
  server still agrees on the same algorithms as before; `diffie-hellman-group1-sha1` is not offered.
  Unlike Java, CBC-mode ciphers (`aes128-cbc` and the like) are not offered, because SSH's CBC mode
  is open to known plaintext-recovery attacks; a host set up to offer only CBC ciphers cannot be
  reached. Passwords never go into `config.json`: they are kept
  by the system credential store (Windows DPAPI, macOS Keychain, Linux Secret Service), or only
  until quitting when that store is unavailable; the password field shows which and is left empty
  to keep it. A typed password replaces the saved one only when its settings are saved. Remote
  engines refresh at 综合设置 > 高级 > SSH 分析刷新间隔. Failures say what happened: a refused login (Java's
  认证失败), a connection or key-exchange failure or timeout (3 s each), a missing password, the
  remote command ending on the host (its exit code or signal), or a connection lost without the
  command's end, when whether it still runs on the host is unknown (keepalive every 10 s, lost
  after three unanswered). A configured engine whose login or connection failed opens the engine
  list with that engine selected afterwards (Java opened its engine dialog). Closing or switching
  the engine sends `quit` and closes its input; a
  command still running 3 s later (also one that has stopped reading its input) is sent `KILL`
  where the server honours signals, and the channel is closed. A remote engine that ends on its
  own or loses its connection is started again over a new connection (自动检测引擎是否存活, above).
- Cloud engines: 远程算力 is the last page of the 引擎设置 window (below). The bottom toolbar's
  远程算力 button and function search open that window at this page,
  or show it in the open window; the window's navigation switches to it in place. While a download,
  check or benchmark runs, the navigation is held (each entry says why) but these entries still
  show 远程算力 and the page stays usable. Its drafts (typed fields, model and plan choice) and
  an engine switch it started stay while the window is open, whichever page shows, and end when
  the window closes; the remembered account fills the sign-in fields only where nothing was typed
  or ticked before it loaded. 智子云算力 supports password/code sign-in,
  password reset, account balances, usage and credit details, available models, membership
  and balance orders. 自建算力 takes a `ws://` or `wss://` KataGo Analysis WebSocket link,
  including one imported from a QR image. It is not a raw GTP-over-WebSocket endpoint. In a
  page area narrower than about 640 px the page stacks its two columns, and a column too narrow
  at the interface font puts the labels of 连接方式, 智子模型 and the sign-in fields above their
  fields, so the fields keep room for their values and the sign-in hints.
  - Sign-in and account refresh do not start an engine. 启用智子云算力 or 使用此远程链接
    explicitly selects and starts the configured service; 创建订单 separately authorizes an
    order. Failed or uncertain order creation is not automatically retried. Closing a payment
    window stops local polling, not an order already created by the service. Check the account
    or order before paying again. Service fees and remote resource lifetime remain with the
    provider; closing a socket is not proof that a billed resource has been released.
  - The 智子模型 list comes from the service over SSH, with the connection account the service
    hands out for the signed-in session: after sign-in, when the center opens with a list that is
    older than six hours or not from the service, and with the refresh button next to the list.
    That server's host key is checked against `ssh-known-hosts.json`, the same trusted keys as
    remote engines (above), before the account's password is sent: the first key is trusted
    without asking; a different key, or a file of trusted keys that cannot be read, refuses the
    refresh. Below the list the center then says why, with both SHA-256 fingerprints and
    信任新密钥并重试 for a changed key, which trusts only the key shown there and refreshes again;
    an unreadable file is only explained. The saved list stays, so 启用智子云算力 still starts with
    it.
  - Remember-token and remember-password choices are independent. Secrets use the native
    credential store, with a visible session-only fallback when it is unavailable; neither is
    written to `config.json`. Logout clears the account credentials. A custom link can itself
    contain a credential: its saved URL is part of this client's private configuration, so do
    not share that file. Diagnostics omit passwords, tokens and credential-bearing URLs.
    When the saved startup choice is Zhizi but no token is available, startup uses the first
    usable local engine for that session, if one exists. The saved provider, default engine and
    last-engine choice stay unchanged.
  - Switching replaces the foreground engine and synchronizes the current board, komi and
    rules. Automatic quick analysis borrows a cloud foreground engine rather than launching a
    separate local process, and so do 闪电分析, 批量精析 and 整盘精析 while 精析设置's command
    was never edited and its 远程引擎 is off. A switch succeeds once the new engine has confirmed the board
    sync; only then does successful cloud/local switching run the normal analysis
    preload entry. 切换到本地引擎 selects the first local profile whose executable and referenced
    model/config/JAR files exist. 引擎 > 关闭当前引擎 disconnects it; closing the center alone
    leaves an established engine running. Closing the engine while a switch is still starting
    it (for example 关闭所有引擎), or switching to another engine, ends that switch: the center
    becomes usable again and reports that the switch did not complete.
  - The center's footer shows the 主/对比智子引擎 connections whatever engine is chosen: 已断开,
    仍保留连接, or 任务或连接切换中 while one is starting, switching, restarting or held by a task.
    断开智子引擎 there ends the connections of the foreground, the comparison (双引擎模式) and
    the kept-for-quick-switch 智子 engines, and drops a 智子 switch the center still has under
    way; a late answer to that switch neither reconnects nor is shown. Function search's
    断开智子引擎 is the same action: while the center is open it runs through the center, so both
    can be used while that switch is under way.
    Local engines and 自建算力 keep running and keep their places. A 智子 seat it empties stays
    empty: the saved provider and engine choices are unchanged and no other engine is started,
    so the footer then reads 当前无活动主引擎, as it does after 关闭所有引擎, and its status dot
    follows the engine again (grey with no foreground engine). A sign-in, verification-code,
    password-reset or sign-out request still under way when the disconnect finishes keeps the
    account controls disabled until it returns, so 发送验证码 cannot be sent a second time
    meanwhile (Java enabled them again as soon as the disconnect finished). It is refused, with a
    message, while a 智子 engine is starting, switching or restarting, takes part in an engine
    game, or is held by a running game or analysis task; finish that first. A switch to 智子
    counts as switching until the new engine has confirmed, or refused, its first board sync.
    Independent analysis work that runs its own engine (精析设置's command) is not covered and is
    ended on its own. The note under the button says so too: closing the connection, or the
    client, does not confirm that the service has stopped billing. Removing a 智子 entry from the
    engine list ends its connection at once. Differences from Java: the footer follows the
    connections as they change (Java reads them every 500 ms); Java does not count an engine
    held by a task as busy; and Java keeps a selected engine that left the engine list. These
    paths were exercised against a local fake service only; a live 智子 session has not been
    tested.
  - Zhizi uses HTTPS account operations and its Socket.IO v4 transport. Like Java's
    socket.io client, the session joins the namespace named by the (decoded) path of the address
    the socket token gives, and an address with its own query sends that query in place of the
    token's. A startup has at most
    three connection attempts with a fresh socket token for each; temporary token-service
    failures share that budget. A refusal that names authentication, the plan, the balance or
    the account (the words Java's transport treats as final) does not retry, nor does a proxy
    that asks for credentials (407), whether to a `ws` upgrade or to the tunnel of a `wss`
    link. Each attempt must receive the Engine.IO open within 30 seconds, as Java's socket.io
    client does, and within 60 seconds join the session's namespace and have the engine report
    ready.
    A 智子 start that fails says why, in the failure window and in the center's status: the
    socket token request failed (with a specific message for the service's known failure keys),
    the service or the proxy could not be reached (also when the session did not open in time),
    the service refused the session, it closed the connection before the engine was ready, or the
    engine was not ready in time. The failure window keeps the plan of the start that failed
    even when it opens after other windows. A
    refusal shows the first line of the service's message only when that line names no
    credential, address, account, long number or structured data. On the VIP plan (also when
    the plan is left empty) a plan or quota refusal adds the hint to try 按量 1x. A proxy setting
    that cannot be used at all (no host or port) fails before any attempt, with the general
    message.
    Account HTTP and both cloud WebSocket transports use the selected direct, system-proxy or
    manual-proxy mode. Invalid or unavailable manual proxies never fall back to a direct connection.
    An established Zhizi analysis that has no accepted visit
    progress for 20 seconds triggers the foreground recovery path, independently of the ordinary
    alive-check preference. Late data from a retired connection cannot update the board. Custom
    WebSocket failures use the normal engine failure/restart policy. On a custom link, any new
    command ends a running analysis query, as on a local KataGo, and the service is told to
    terminate it, so browsing to another position starts that position's search; an engine move
    asked with analysis keeps that move's evaluation. An explicit `stop` is confirmed only after
    the service sends that query's final result and its terminate acknowledgement, even when later
    commands were already answered; when that happens while a newer analysis is reporting, the
    confirmation follows the end of that analysis, so its reports stay with it. A refused
    terminate fails the custom engine, as in Java.
  - Local protocol fixtures, a fake service (see [Development](development.md#acceptance-channel)) and the Linux desktop exercise these paths.
    Signed in to the live 智子 service on Windows, the account, usage and credit details and the
    payment page (without an order) work, and one authorized 按量 1x start analysed through the
    live service before switching back to the local engine. VIP 包月 starts, paid orders, longer
    billed sessions and independently hosted custom-service acceptance have not been run;
    fixture success is not a claim of current provider availability.

## GTP console and logs

- GTP console (`E`; also the engine menu's Gtp控制台, the function search, 跑谱贡献's 完整控制台 and 等待分析's
  GTP控制台) shows the engine traffic and sends commands. It is a window of its own (system title
  bar, resizable, owned by the main window, so it minimizes with it and closes with the program)
  that can be moved off the main window and onto another screen. Its close box, `Esc` (from any
  of its controls) or the same entries again hide it, keeping its text, without stopping the
  engine. It opens again where it was and at the size it had, also after a restart, and a console
  shown when the program closed opens again at the next start (重置界面位置 forgets both). A
  console closed maximized opens maximized, and un-maximizing returns it to where it was last
  moved or resized. On Windows with screens at different scaling it opens on the screen it was
  on, at the same position and content size in that screen's pixels. The first opening places
  it inside the main window's bottom right corner; saved bounds that no longer lie on any screen
  go there too, keeping their size where the screen has room for it (otherwise cut to the
  screen). While a modal dialog is open in the main window, commands typed
  in the console are not sent; while 闪电分析's progress window disables the workbench, the
  console stays usable. Like Java, `komi <v>` sets the
  game komi and `undo` steps back in the record; other commands that would change the engine's
  board (`play`, `clear_board`, `place_free_handicap`, …) are refused because the record owns the
  position. 完整日志 with the 引擎/GTP scope writes the GTP traffic to `logs/engine-trace.log`. With 控制台隐藏时仍记录
  GTP (综合设置 > 高级 > 日志与分析刷新, on by default) turned off, a hidden console records only engines
  that are still starting; once an engine is ready its traffic appears only while the console is
  shown. A failing
  engine shows Java's failure dialog with its output, and 复制错误 and 导出诊断包 at the start of its
  footer (Java keeps those two in a separate 详细信息 window); engines that
  fail together (a startup engine and a preloaded one, say) each get their own. Three causes of a
  failed start get their own explanation in that dialog, in all six languages:
  - Windows error 206 while loading a DLL (a start-up output line such as `Could not load library
    cudnn64_9.dll. Error code 206`): the path is too long; move the engine's whole folder, DLLs
    included, to a shorter path such as `C:\katago` and change the engine's command in the engine list
    to the new path, without moving DLLs on their own. The explanation is added under the failure
    message; Java lists it with the DLL, source and detail of each finding, which this client
    shows in the failure dialog as the engine's output. Path lengths and other numbers in the output, other
    loader errors (a missing DLL, a bad image, an entry point) and success messages do not count.
    The explanation comes with the failure of an engine that ends while starting, such as the
    foreground or comparison engine; of a 闪电分析 analysis process (整盘速览, 局部精析 or
    全部分支精析) or a 批量精析 one that ends before answering its first query; and of 跑谱贡献
    when its last launch ends before it started a game (its `Starting game` line or a game
    snapshot). Each of them is read on its standard output as well as its error output. An
    analysis process that had answered a query, or a 跑谱贡献 launch that had started a game,
    gets the ordinary failure message without it. 整盘精析's own analysis session reports only its
    general error, without these explanations, as in Java.
  - An ONNX Runtime older than the engine needs (a start-up output line such as `The requested API
    version [24] is not available, only API versions [1, 17] are supported in this build. Current
    ORT Version is: 1.17.1`, from KataGo's ONNX builds such as DirectML and OpenVINO). The output
    names only the version that was loaded, and the explanation gives that version, then the
    Windows cause observed with the DirectML package, worded as a possibility: a process started
    with the "prefer system images" mitigation, which child processes inherit and the app cannot
    turn off for the engine, makes KataGo load the older `onnxruntime.dll` in
    `C:\Windows\System32` instead of its own (the same package started without it runs). That
    happens when the app is opened by a program whose processes carry the mitigation, so it
    suggests closing the app and opening it again from the Start menu or File Explorer. It comes
    with the same failures as the error 206 explanation.
  - A downloaded macOS engine on a macOS older than the one it was built for: the start is
    refused before the engine runs, with the required and the running version and what to do
    (upgrade macOS, use 远程算力, or choose a local engine made for this system). See
    [Engine resource sources](#engine-resource-sources).

  Engines are ended (`quit`, then killed after 3 s) when the application exits, including
  application Quit.
- Logs, the full-log files, failure details and exported diagnostics pass through a port of
  Java's credential sanitizer (`--password …`, `token=…`, JSON credential keys, authorization
  headers, URL user info, encoded forms); the live console shows raw traffic like Java. Text
  around the masked values stays as written: Java also decoded `\\`, `\"` and `\u…` escapes
  in any text holding one, turning `\\server\share` into `\server\share`. Only a credential
  that escapes hid (`passw\u006frd=…`) is written in the decoded text, masked. A value between
  escaped quotes (`password=\"two words\"`, `-pw \"two words\"`) is masked up to the closing
  escaped quote, an unquoted value goes on through quoted text joined to it as one launch
  argument (`password=abc"two words"`, `password=abc\"two words\"`, masked whole up to the
  next argument), and a percent-encoded assignment behind `\u0025` (`password\u0025\u0033d…`)
  is found and masked; Java left part of these values visible.

## Engine resources and performance

- Engine resources (the 引擎设置 window, non-modal, with the pages 总览, 引擎列表 | 引擎包, 权重管理,
  英伟达显卡提速组件, 性能优化 | 远程算力: the toolbar 一键设置 button and the "AI 未就绪 - 点击修复"
  banner shown while no engine has a command open it at 总览, the engine menu's 引擎设置 (`Alt+X`)
  at 引擎列表, the bottom bar 更新官方权重 button at the weights page and its 远程算力 button at
  远程算力; function search reaches each page by its name): this client does not bundle an engine.
  Opening the window detects the computer (OS,
  CPU architecture and threads, memory, NVIDIA GPUs through `nvidia-smi` with VRAM, driver and
  compute capability, Apple chip and Rosetta through `sysctl`, CUDA/cuDNN libraries and the OpenCL
  driver on Linux, `OpenCL.dll` on Windows); a value that cannot be read is shown as unknown.
  Without an NVIDIA GPU the 显卡 row (on 总览 and the guide's 引擎 step) names the system's graphics
  adapters instead, one per line, without VRAM: `Win32_VideoController` on Windows (software
  adapters such as virtual or remote displays left out), the DRM cards' PCI IDs looked up in
  `pci.ids` on Linux, `system_profiler` on Intel Macs; Apple silicon shows its chip. These names
  are for display only: the recommendation still follows the NVIDIA, OpenCL, CPU and Apple checks.
  重新检查本机 (on 总览 and 引擎包) detects it again and rereads the installed engines, weights and
  configurations. 总览 starts with the engine status: the running engine (the foreground engine
  once it is ready) with its name, program (the engine package and its version, or 外部 KataGo),
  weight and 运行中, plus 默认引擎 when the running engine is another entry; with no engine running
  (also while a non-default engine is still loading), 引擎未启动 with the default engine (the one
  marked default, else the first) and its weight, and 启动, which switches to the default engine
  (引擎正在加载中 shows while it starts); with no engine entry, 还没有引擎 and 去引擎包页. A remote or
  non-KataGo engine shows its program instead of a weight. Next to it are 选择已有 KataGo (the
  chosen engine and weight then appear below with 使用此配置…) and 技术详情, which opens the engine,
  weight, GTP config and analysis config paths (未找到 when missing) with 复制路径, 打开程序目录
  (the application's resource folder) and 修复分析配置 (available once a GTP config is installed);
  it stays open while the repair it started runs. Then come this computer and the recommended
  package with its reasons and missing dependencies, marked 正在使用 while the running engine is
  that package and 已安装 otherwise; 在引擎包页查看 opens 引擎包 at that package's row. 引擎包 lists
  every KataGo package for this platform in three groups (stable, optional, experimental), one row
  each named by the hardware it is for (for example "CPU (processors with AVX2)", "ROCm gfx110X
  (AMD RX 7000 series)", "DirectML (any DirectX 12 GPU)"), with its package id, KataGo version and
  size beneath; 详情 shows its source, license, runtime needs, capability, the recommendation's
  reasons and, once installed, where it is and the result of its own last start-up check. Both
  总览 and 详情 list under 缺少依赖 what detection reports absent or could not read (an NVIDIA GPU or
  driver, the OpenCL driver, AVX2+FMA, Linux libraries or an unreadable library cache, FUSE) and the
  NVIDIA runtimes Windows downloads separately; what an experimental package needs that detection
  does not check (a DirectX 12 GPU, a matching Intel GPU or NPU, the AMD GPU family) is a separate
  需要 row. A row's state is
  正在使用, 已安装 or 正在下载, and its one action follows from it: 下载 when it is not installed,
  使用此配置… when it is, 重新安装 for the package in use (and in 详情 for any installed one). The
  OpenVINO row chooses between running on the Intel GPU or NPU. A task (download, check, import,
  repair, cleanup) stops where it started: the button that started it becomes 停止下载, 停止检查,
  停止导入, 停止修复 or 停止清理 while it runs, its accessible name too (unavailable, with 正在停止…
  in its tooltip and accessible description, while it stops) and turns back when it ends. A
  reinstall started in a package's 详情 keeps that 详情 open until it ends. A task started outside
  this window (the first-use guide, AI 陪练, the detection when the window opens) stops at the
  resource it works on: the weight's card, table row or 快速曲线 / HumanSL block, the package's row
  (also for the guide's check of an installed package), the heading of 这台电脑 on 总览, or 选择已有
  KataGo. Meanwhile the other buttons that would start a task or change a resource are
  unavailable (their tooltip says why), read-only ones still work, and the window's navigation is
  held. The window's footer shows the task's name, its object, done / total and percentage over a
  thin bar, without a stop button; on another page it is a button back to the task's page, the
  one way past the held navigation, and back on 权重管理 it shows the tab (and the official row)
  the task belongs to; a cleanup reads 正在清理 there. The performance page's benchmark stops with
  its own 停止优化 (unavailable, with 正在停止… in its tooltip, while it stops).
  The model choices (balanced, strongest (default),
  lightweight) are on 权重管理. Nothing is downloaded, installed, switched or replaced without a
  click and a confirmation; experimental packages (Windows DirectML, OpenVINO, ROCm) are never
  recommended and ask first. Downloads resume and can be stopped (the partial file is kept for a
  later resume; a stopped or failed NVIDIA runtime download counts at once toward the download
  cache that 清理 TensorRT 缓存 removes).
  Each request of these tasks (the files, and the NVIDIA manifests before the
  runtime's archives) whose connection cannot be made (refused, or a name that does not resolve)
  or whose HTTPS connection is answered with data that is not TLS is made again after half a
  second, at most twice, a file resuming from its partial file; a timeout, a certificate the
  program does not trust and a failure after the request was sent are not retried. A download
  that still cannot reach its server says why (the network error). One whose HTTPS connection was
  intercepted says so instead and asks, when the computer runs software that filters HTTPS (an ad
  blocker such as AdGuard, or an antivirus scanning encrypted connections), to exclude the
  program from that filtering, otherwise to check the network and proxy settings; the log keeps
  the TLS error. The official weight list and 检查更新 make each request once.
  Engine packages and the three Java models are checked against pinned SHA-256 digests and sizes,
  the NVIDIA runtime against versions and digests built into the program (CUDA runtime, cuBLAS,
  nvJitLink, NVRTC, cuDNN and TensorRT): NVIDIA's release manifests only say where to download,
  and a manifest naming another version or digest is refused with the expected values. The
  strongest network is checked against the digest katagotraining.org reports; other weights
  from the online list are only checked against their download size (at least 1 MiB). The online
  list keeps only rows whose download link is `https://` on katagotraining.org or one of its
  subdomains and ends in a plain weight file name (`.bin.gz` or `.txt.gz`, no folders); other
  rows are left out, as in Java. A mismatch
  deletes the partial file and is reported. 导入引擎包… (离线安装 on 引擎包) installs a package zip
  downloaded earlier, for a computer without network access; the dialog says so first, and the zip
  is accepted only when its size and SHA-256 match one of this platform's packages in the built-in
  catalog. A weight file (`.bin.gz`/`.txt.gz`) can be imported, and an existing KataGo can be
  chosen. Every downloaded or imported package is started right after installing for
  `katago version` (and, for NVIDIA drivers between 528.33 and 570.65, KataGo's one-second
  inference probe); the window's foot reports the install with the check's result (a passed check
  adds that 使用此配置… makes the package the engine, except for the package the engine in use
  already runs), and a package
  that does not start stays installed with the failure on its row, which stays after other packages
  are checked. The version command has 8 s (20 s for NVIDIA packages). When it runs out of time,
  or fails without an answer that names a cause (an unrecognised exit or launch error; a wrong
  architecture or missing library is reported at once), it is run once more after a quarter
  second and that answer stands, because a newly installed KataGo's first run can take 6–8 s in
  macOS's first-launch check, which the second run does not repeat (Java repeats only the start
  failure). Stopping the check before the second run starts keeps the first run's answer and
  starts no second run. Like Java's check, a pass means the version command succeeded (with the
  CUDA probe where it applies), so it reads 版本检查通过 (version check passed); a backend failure
  those commands do not exercise, such as a GPU runtime that fails to load, first shows when the engine
  starts, in its loading card and failure dialog. Reinstalling the
  package the running engine uses starts the newly installed files
  for the check (the running engine is not switched). There is no separate 验证
  button. "使用此配置…" checks an installed package first when it has not been checked since it was
  installed. It and 使用此权重 (权重管理) open 确认引擎配置, where 应用设置 is the main button
  (Enter) and 取消 (Esc) changes nothing: choose the weight and either 新增托管引擎配置 or a profile
  to update. The list holds the profiles this dialog created (by ownership, even after their files
  were changed, while the command is still a KataGo on this computer) and local KataGo profiles
  whose command names one `-model`; remote (SSH, 远程算力, `ssh …`) engines and other programs
  (a profile this dialog created included, once its command became one) and KataGo commands
  without `-model` are not listed. An
  update keeps the profile's name and other fields and changes its command only: 使用此权重
  replaces the `-model` value; 使用此配置… regenerates a managed profile's command and, in a
  profile you wrote, replaces the program, `-model` and `-config` values, leaving every other
  argument as written (the same quoting rules as the engine list's 程序, 权重 and 配置 lists).
  使用此权重 is available for any weight on this computer whatever the engine in use is: the
  profile chosen in the dialog decides, by its own
  KataGo version. When the engine in use is a local KataGo whose command names `-model` but no
  `-config` (so it is in that list), and no installed package or chosen KataGo can run a setup,
  使用此权重 still opens the dialog with that profile selected and no 新增托管引擎配置 (a new
  profile needs a config). The next step shows the name and the command before and after, the
  changed part marked, each line wrapping only at its spaces, also those inside a quoted path (a
  run without spaces, such as `-config` or a folder name, moves to the next line whole when it fits
  there; one longer than the line breaks inside it), and saves only after confirming; a value the
  command does not name exactly once, a path holding both quote kinds, a Transformer weight for a profile
  whose KataGo is older than 1.17 or whose version is not known yet (start that engine once), or a
  new profile (or 使用此配置…) with an engine not checked yet refuses the change with the reason and
  nothing saved. A new profile can be named there; left blank it is `KataGo (<model>)`, the placeholder
  shown. 英伟达显卡提速组件 is about NVIDIA only: on Windows 检查英伟达整合包
  (CUDA／cuDNN) downloads the missing CUDA 12.8 / cuDNN 9 runtime, and 修复 TensorRT reinstalls the
  CUDA engine package (HumanSL CUDA companion), the TensorRT engine package and the TensorRT 10.9
  runtime, each after confirming (drivers are never installed). Opening the 权重管理 page loads the
  official network list from katagotraining.org (its networks table, with the strongest network's
  digest and size from its API); a window open or 刷新 starts one load, and none while one is
  running. The official table is that list in katagotraining's order, with Elo, release date and
  the 「官网最强」「最新」 markers; the recommendation cards stay as quick choices and their weights
  are not repeated as table rows. A card's title and note come from its catalog entry
  (architecture, family and purpose tier, such as Transformer 11B 棋力优先), and the card of the
  catalog's default model ends in 「（推荐）」, so the cards follow an update of the recommended
  weight. The page head shows the running engine's weight (当前使用 … 使用中, 运行中的引擎：<name>),
  else the default engine's (默认引擎「<name>」使用的权重 …, 引擎未启动), and without any engine
  总览's 还没有引擎 with where to get one. The table's 架构 column
  reads TF or CNN; a selected network's details give 架构, Elo, size, date and markers, and
  「来源：katagotraining.org」, a link that opens the network's file address (its tooltip) only
  for a network of the loaded list at its own official address. A Transformer weight with an
  engine older than KataGo 1.17, or of a version not known yet, reads 「该 Transformer 权重需要
  KataGo 1.17 或更高版本。」, with 去引擎包页 when the version is known to be older. The version comes
  from the engine's installed package, the engine in use, or the last check of that same program.
  A failed load shows the
  reason above the table (the cards and a previously loaded list stay). 「已下载」 and 「使用中」
  follow the model's identity: a digest when both sides have one, else a model header naming one
  katagotraining network, else the file name (Transformer headers name only the architecture), so
  the weight in use counts wherever it is; a relative `-model` is the file the engine opens from
  where it starts (the command keeps it as written).
  Official models are named by family and purpose (for example 10B · 速度均衡 and 10B · 轻量快速).
  Selected-move focus is not supported by these releases.
  Network access follows Settings > 网络代理 (direct by default, system, or a manual HTTP proxy).
- Engine performance: the engine list has Java's thread policy (CFG uses the engine's config file;
  Benchmark uses the measured recommendation and sends `kata-set-param numSearchThreads` at start),
  性能测试 opening the performance page, 扫描 to build a command from chosen files (including the
  ikatago account form), and GTP 配置 for engines that publish a configuration schema (saved with
  the profile, the engine's config file is not edited). The official benchmark runs only when
  clicked, or after start-up when "首次启动时引导运行智能测速优化" is turned on (off by default);
  it can be stopped. The performance page keeps the run's whole output (sanitized, each line cut at
  300 characters) in a box that scrolls back to its first line: new lines are followed while the
  box is at the bottom and leave it where it is once scrolled up, the output stays after the run
  until the next one starts, and 复制全部输出 copies it. A run that prints more than 5,000 lines
  keeps the last 5,000 and says how many earlier ones were not kept; the window's footer shows only
  the latest line. Its recommended search threads stay in use until the policy is changed or
  measured again; the measured server threads and batch size apply only while the engine, model
  and config are unchanged, and the page then marks the result as historical. Measured analysis
  settings saved with an engine (for example in a configuration imported from Java) still apply;
  this product does not import measured reports. When the inspected engine has them, the page
  names the scenes (实时分析, 整盘分析) and shows 恢复原配置 beside 重新运行官方快速优化, which
  removes them after a confirmation (a running engine, the 双引擎模式 secondary one included,
  starts again with the restored settings and keeps its seat). They and Apple Silicon tuning apply
  only while the content of the engine, model and config still matches, which is checked before
  the engine starts without blocking the window. Apple Silicon deep tuning is experimental and
  asks first.

## 跑谱贡献

- 跑谱贡献 (KataGo distributed training, the engine menu's 跑谱贡献 submenu; Settings > 显示跑谱贡献菜单 hides it):
  KataGo跑谱贡献设置 keeps Java's fields (engine path, optional config, custom command with the
  Java SSH remote, user name, password, simultaneous games, ownership, no rating games, auto save)
  and 已配置引擎… fills the path from a saved engine. The line under the fields says what this
  client knows: an official package it installed shows its catalog status (a package marked
  unsupported, the Windows DirectML and OpenVINO builds, cannot be started; the others are not
  verified by this client against the training server); any other engine or command is unknown
  and still allowed. 开始跑谱贡献! starts `katago contribute` with Java's command line (the
  password is masked wherever the command is shown) after closing the analysis engines and
  opening a new empty board. The KataGo分布式训练 window shows the console, the tip, the watched
  game (type, komi, result, rules) and Java's game/move navigation, auto play, 暂停/恢复,
  顺序结束(延迟), 强制结束(立刻) and 保存所有棋谱. While it runs the board cannot be edited and
  other engine work (including 远程算力 and applying a settings import) is refused; while paused
  both are free again. A record opened while paused is left alone: the watch's auto play and later
  moves of the watched game only reach the contribution's own board, and choosing the game in the
  list shows it again. 跑谱贡献 does not start while a 试下 or a GMA move holds the engine. A
  crash restarts it up to three times (a missing CA bundle adds KataGo's `cacert.pem` once); a
  build without distributed support or one the server rejects stops at once with the engine
  failure window and 重启引擎.
  A KataGo older than the server accepts is stopped with a link to the releases page. Closing the
  application stops the contribution process.

## Engine resource sources

The trusted catalog (`crates/lizzie-core/resources/catalog.json`) pins qualified official
KataGo release assets separately for each platform and backend: v1.18.2 for CUDA and v1.18.1
for the other upstream packages. The macOS Metal packages are self-contained builds made by
this project from the official v1.18.2 tag (`.github/workflows/katago-macos.yml`,
`tools/katago-macos/build.sh`) and published as release assets of this repository; they carry
the licenses of KataGo, of the components vendored in its source and of every bundled library,
and the build stops when one is missing.
Each package records its own origin, source tag and commit, release, licenses, archive and
executable SHA-256 digests and sizes. Downloads and offline imports must match that identity;
installation checks the root executable and all required files and directories before activation.
Packages live in `engines/<id>-<archive-sha256-prefix>/`, so a new package does not replace one
an existing profile still references.

The two macOS packages also record the oldest macOS they run on (`minimumMacOS`, 15.0: the
`MIN_MACOS` build target of `tools/katago-macos/build.sh`). On an older macOS, read from
`sw_vers -productVersion`, every start of an installed package's engine is refused before its
process runs (the foreground and secondary engines, engine games, the analysis processes,
benchmarks and the GTP configuration), and so is 引擎一键设置's 引擎启动检查. The failure dialog,
or 引擎一键设置's status and message, explains which version is needed and which one runs;
analysis processes other than 整盘精析 and benchmarks report it through their usual failure
message, while 整盘精析 reports only its general engine error, as for any start failure of its
session. Engines the user configured, packages without that record and other systems are not
checked, and an unreadable version is not treated as older. Java runs the same check before
each bundled launch, reading
the oldest version from `macOSMinimumVersion` in the `source-build.json` beside the engine
executable, where this client reads the package's `minimumMacOS` record; its engine check
stopped without an answer there, which this client shows instead. The error 206 explanation
and this refusal have been tried with stand-in engines only, not on a real Windows path that
is too long or on an older macOS.

Official Linux executables are AppImages and require `/dev/fuse` plus `fusermount` or
`fusermount3` on PATH. Recommendations check each package's system libraries, the CUDA/cuDNN
library versions the system loader actually selects (read from its cache and soname links),
minimum NVIDIA driver and CPU AVX2/FMA requirements. Unknown facts remain
unknown and explicit verification reports runtime failures. Windows NVIDIA runtime components
come from NVIDIA's redistributable archives: CUDA runtime 12.8.57, cuBLAS 12.8.3.14, nvJitLink
12.8.61, NVRTC 12.8.61, cuDNN 9.8.0.87 and TensorRT 10.9.0.34 are pinned by version and SHA-256,
with license files kept next to the installed libraries.

Analysis is supported. Point evaluation (选点重点研究) is not supported by these releases. Official
non-ONNX builds include upstream distributed support and are offered to 跑谱贡献 as not verified
by this client; DirectML and OpenVINO builds do not support it and cannot be started there.
Models remain the b11 network from katagotraining.org (KataGo Neural Network License) and the
two b10 networks from the KataGo v1.17.1 release; the HumanSL network `b18c384nbt-humanv0` from
katagotraining.org's extra models is pinned for AI 陪练 only. License references are shown per asset; official
packages do not need the `licenses/` folder or `source-package.json` that LizzieYzy Next packages carry.

### Recommended weight updates

The recommended weight is the model the catalog's `defaultModelId` names; first-run setup and the
recommendation cards read it from the catalog, and the app never asks katagotraining for it at run
time. `.github/workflows/recommended-weight.yml` runs weekly and on demand (`workflow_dispatch`)
on the default branch only (its first step compares the exact ref, case included, before any
repository code runs), with only `contents: write` and `pull-requests: write` and no secrets
besides the workflow's own token. It runs `tools/recommended-weight`, which reads
katagotraining's strongest-network API with the app's own rules: the download URL must be the
network's file name under `https://media.katagotraining.org/uploaded/networks/models/kata1/` and
the name must pass the catalog's name check. When that network is already the recommended weight
the run changes nothing. Otherwise it checks that the API's creation date is a real date and that
the API's Transformer mark (`kata1-tf<n>-`) agrees with the app's Transformer classifier, then
downloads the file, checks its size and SHA-256 against the API, checks that the model header names
the same network, and checks the KataGo version a Transformer network needs (1.17.0) against the
oldest engine package in the catalog. It then changes only that model's file name, download URL,
release date, size, SHA-256, architecture, display family and minimum KataGo version. The body
lists the old and new model, their Elo from katagotraining's networks list (only a plain rating
such as `14637.2 ± 16.0 - (4,338 games)`; 未知 otherwise or when the list has no entry), the
sources and the digests; text from katagotraining is escaped before it reaches the body. A body of
60000 bytes or more, or a title (also the commit message) over GitHub's 256 characters, fails the
check. Any failed check fails the run with the reason in its summary, before anything is pushed.

`tools/recommended-weight/publish.sh` then publishes the change. Before pushing it asks GitHub for
this repository's open pull request from `automation/recommended-weight` to the default branch
(the REST pull request list filtered by `owner:branch`, so a fork's pull request from a branch of
the same name is never touched); a failed query stops the run with nothing pushed. It
force-pushes the fixed branch, then edits that pull request once GitHub reports the pushed commit
as its head, or opens one when there was none. A failure after the push says in the run summary
that the branch head may have changed while the pull request body did not.

A pull request the workflow's token creates or updates runs its `pull_request` workflows only after
a maintainer with write access approves them, and the repository has no pull request check for the
catalog: before merging, a maintainer checks out the pull request's head, runs
`cargo test -p lizzie-core --test resources` and records the head SHA and the result on the pull
request. The repository must allow GitHub Actions to create pull requests (Settings → Actions →
General → Workflow permissions).

The tool runs offline on recorded responses: `cargo run -p recommended-weight -- --catalog <file>
--work-dir <dir> --body <file> --recorded <dir>`, where the directory holds `strongest.json` (the
API answer), optionally `networks.html` (the networks page) and the network file under its own
name. Without `--recorded` it reads katagotraining. `publish.sh` chooses the pull request with
`recommended-weight select-pr` on GitHub's answer. `cargo test -p recommended-weight` covers the
unchanged case, the update, each refusal, the pull request choice and `publish.sh` (on Unix, with
recorded GitHub answers and stand-in `gh` and `git`) with recorded responses and small stand-in
network files.
