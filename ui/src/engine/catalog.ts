// 引擎设置 › 引擎列表 (MoreEngines.java:151-169, 621-877): the catalog's operations, the catalog
// table, then the selected entry's fields in groups (所选引擎, 棋盘, 远程) and 自动加载. Catalog
// operations and 自动加载 apply at once, as Java saves them; the selected entry's fields are a
// draft that the window's footer saves or discards. Choosing another entry, a catalog operation
// and closing the window ask about an unsaved draft first; the window's other pages keep it.
import { registerViewHandler, run, state } from "../app";
import type { CommandFile, EngineProfile, EngineStartup, NamedFile, WorkbenchView } from "../contract/generated";
import { engineCommandFiles } from "../contract/client";
import { chooseSave, confirm, formPanel, options } from "../dialogs";
import { product, registerProduct, t } from "../i18n";
import type { SetupCard, SetupContext } from "../setup/card";
import { openEngineSettings, refreshEngineSettings, setupBusy } from "../setup/dialog";
import { onTuningChange, tuningView } from "../setup/performance";
import { configureGtp } from "./gtpConfig";
import { scanChooserText, scanEngine } from "./scan";
import { tuningText } from "./tuningText";
import { stepper } from "../design/stepper";
import { icon } from "../design/icons";
import { button, footer, groupTitle, input, primaryButton, row, segmented, switchRow } from "./controls";
import { aboutRemoteButton, namedField, RemoteFields } from "./remote";

registerProduct({
  ZhCn: {
    engineCopy: "复制", engineCopyName: "{0} 副本", engineSelected: "所选引擎：{0}", engineSelectedNone: "所选引擎",
    engineListEmpty: "还没有引擎，点「{0}」添加。", engineBoard: "棋盘", engineBoardSize: "棋盘大小", enginePreloadSub: "程序启动时在后台一起启动这个引擎",
    engineRemote: "远程", engineSsh: "远程引擎（SSH）", engineSshSub: "通过 SSH 在另一台电脑上运行引擎",
    engineStartup: "程序启动时", engineStartupSub: "选择后立即保存，不受「{0}」影响",
    engineListUnsaved: "「{0}」有未保存的修改", engineListDiscard: "放弃修改", engineListSave: "保存修改", engineListClosePrompt: "「{0}」有未保存的修改。关闭窗口前要保存吗？",
    engineListElsewhere: "已在别处修改", engineListUnsavedElsewhere: "「{0}」有未保存的修改。别处也改了：{1}。保存修改会用这里的值，放弃修改则用别处的值。",
    engineModelRow: "权重（{0}）", engineConfigRow: "配置（{0}）", engineChangeFile: "更换…",
    commandFileMissing: "命令行里找不到这个参数，没有更换。", commandFileUnquotable: "所选路径同时含有单引号和双引号，命令行写不进去，没有更换。请换一个文件夹里的文件。",
  },
  ZhTw: {
    engineCopy: "複製", engineCopyName: "{0} 副本", engineSelected: "所選引擎：{0}", engineSelectedNone: "所選引擎",
    engineListEmpty: "還沒有引擎，按「{0}」加入。", engineBoard: "棋盤", engineBoardSize: "棋盤大小", enginePreloadSub: "程式啟動時在背景一併啟動這個引擎",
    engineRemote: "遠端", engineSsh: "遠端引擎（SSH）", engineSshSub: "透過 SSH 在另一台電腦上執行引擎",
    engineStartup: "程式啟動時", engineStartupSub: "選擇後立即儲存，不受「{0}」影響",
    engineListUnsaved: "「{0}」有未儲存的修改", engineListDiscard: "放棄修改", engineListSave: "儲存修改", engineListClosePrompt: "「{0}」有未儲存的修改。關閉視窗前要儲存嗎？",
    engineListElsewhere: "已在別處修改", engineListUnsavedElsewhere: "「{0}」有未儲存的修改。別處也改了：{1}。儲存修改會用這裡的值，放棄修改則用別處的值。",
    engineModelRow: "權重（{0}）", engineConfigRow: "設定檔（{0}）", engineChangeFile: "更換…",
    commandFileMissing: "命令列裡找不到這個參數，沒有更換。", commandFileUnquotable: "所選路徑同時含有單引號和雙引號，命令列寫不進去，沒有更換。請改選其他資料夾裡的檔案。",
  },
  EnUs: {
    engineCopy: "Duplicate", engineCopyName: "{0} copy", engineSelected: "Selected engine: {0}", engineSelectedNone: "Selected engine",
    engineListEmpty: "No engines yet. Click {0} to add one.", engineBoard: "Board", engineBoardSize: "Board size", enginePreloadSub: "Starts this engine in the background when the app starts",
    engineRemote: "Remote", engineSsh: "Remote engine (SSH)", engineSshSub: "Runs the engine on another computer over SSH",
    engineStartup: "When the app starts", engineStartupSub: "Saved as soon as you choose, without {0}",
    engineListUnsaved: "“{0}” has unsaved changes", engineListDiscard: "Discard changes", engineListSave: "Save changes", engineListClosePrompt: "“{0}” has unsaved changes. Save them before closing?",
    engineListElsewhere: "Changed elsewhere", engineListUnsavedElsewhere: "“{0}” has unsaved changes. Also changed elsewhere: {1}. Save changes keeps the values here; Discard changes takes the other ones.",
    engineModelRow: "Weights ({0})", engineConfigRow: "Config ({0})", engineChangeFile: "Change…",
    commandFileMissing: "The command doesn't have this option anymore. Nothing was changed.", commandFileUnquotable: "The chosen path has both single and double quotes, which the command can't hold. Nothing was changed; choose a file in another folder.",
  },
  JaJp: {
    engineCopy: "複製", engineCopyName: "{0} のコピー", engineSelected: "選択中のエンジン：{0}", engineSelectedNone: "選択中のエンジン",
    engineListEmpty: "エンジンはまだありません。「{0}」で追加します。", engineBoard: "碁盤", engineBoardSize: "碁盤のサイズ", enginePreloadSub: "アプリの起動時にこのエンジンもバックグラウンドで起動します",
    engineRemote: "リモート", engineSsh: "リモートエンジン（SSH）", engineSshSub: "SSH で別のコンピューター上のエンジンを動かします",
    engineStartup: "アプリの起動時", engineStartupSub: "選ぶとすぐに保存されます（「{0}」は不要）",
    engineListUnsaved: "「{0}」に未保存の変更があります", engineListDiscard: "変更を破棄", engineListSave: "変更を保存", engineListClosePrompt: "「{0}」に未保存の変更があります。閉じる前に保存しますか？",
    engineListElsewhere: "ほかの場所で変更済み", engineListUnsavedElsewhere: "「{0}」に未保存の変更があります。ほかの場所でも変更されています：{1}。「変更を保存」ではここの値を、「変更を破棄」ではほかの場所の値を使います。",
    engineModelRow: "ウェイト（{0}）", engineConfigRow: "設定ファイル（{0}）", engineChangeFile: "変更…",
    commandFileMissing: "コマンドにこのオプションが見つからないため、変更していません。", commandFileUnquotable: "選んだパスにシングルクォートとダブルクォートの両方が含まれていて、コマンドに書き込めません。変更していません。別のフォルダーのファイルを選んでください。",
  },
  KoKr: {
    engineCopy: "복제", engineCopyName: "{0} 사본", engineSelected: "선택한 엔진: {0}", engineSelectedNone: "선택한 엔진",
    engineListEmpty: "아직 엔진이 없습니다. 「{0}」을(를) 눌러 추가하세요.", engineBoard: "바둑판", engineBoardSize: "바둑판 크기", enginePreloadSub: "앱을 시작할 때 이 엔진도 백그라운드에서 시작합니다",
    engineRemote: "원격", engineSsh: "원격 엔진(SSH)", engineSshSub: "SSH로 다른 컴퓨터에서 엔진을 실행합니다",
    engineStartup: "앱을 시작할 때", engineStartupSub: "선택하면 바로 저장됩니다(「{0}」 불필요)",
    engineListUnsaved: "「{0}」에 저장하지 않은 변경 사항이 있습니다", engineListDiscard: "변경 취소", engineListSave: "변경 사항 저장", engineListClosePrompt: "「{0}」에 저장하지 않은 변경 사항이 있습니다. 닫기 전에 저장할까요?",
    engineListElsewhere: "다른 곳에서 변경됨", engineListUnsavedElsewhere: "「{0}」에 저장하지 않은 변경 사항이 있습니다. 다른 곳에서도 변경됨: {1}. 「변경 사항 저장」은 여기 값을, 「변경 취소」는 다른 곳의 값을 사용합니다.",
    engineModelRow: "가중치({0})", engineConfigRow: "설정 파일({0})", engineChangeFile: "변경…",
    commandFileMissing: "명령어에서 이 옵션을 찾을 수 없어 변경하지 않았습니다.", commandFileUnquotable: "선택한 경로에 작은따옴표와 큰따옴표가 모두 있어 명령어에 넣을 수 없습니다. 변경하지 않았습니다. 다른 폴더의 파일을 선택하세요.",
  },
  ThTh: {
    engineCopy: "ทำสำเนา", engineCopyName: "{0} (สำเนา)", engineSelected: "เอนจินที่เลือก: {0}", engineSelectedNone: "เอนจินที่เลือก",
    engineListEmpty: "ยังไม่มีเอนจิน คลิก “{0}” เพื่อเพิ่ม", engineBoard: "กระดาน", engineBoardSize: "ขนาดกระดาน", enginePreloadSub: "เริ่มเอนจินนี้เบื้องหลังเมื่อเปิดโปรแกรม",
    engineRemote: "ระยะไกล", engineSsh: "เอนจินระยะไกล (SSH)", engineSshSub: "เรียกใช้เอนจินบนคอมพิวเตอร์อีกเครื่องผ่าน SSH",
    engineStartup: "เมื่อเปิดโปรแกรม", engineStartupSub: "บันทึกทันทีที่เลือก ไม่ต้องกด “{0}”",
    engineListUnsaved: "“{0}” มีการเปลี่ยนแปลงที่ยังไม่ได้บันทึก", engineListDiscard: "ละทิ้งการเปลี่ยนแปลง", engineListSave: "บันทึกการเปลี่ยนแปลง", engineListClosePrompt: "“{0}” มีการเปลี่ยนแปลงที่ยังไม่ได้บันทึก บันทึกก่อนปิดหรือไม่",
    engineListElsewhere: "มีการแก้ไขจากที่อื่นแล้ว", engineListUnsavedElsewhere: "“{0}” มีการเปลี่ยนแปลงที่ยังไม่ได้บันทึก และมีการแก้ไขจากที่อื่นด้วย: {1} “บันทึกการเปลี่ยนแปลง” จะใช้ค่าที่นี่ ส่วน “ละทิ้งการเปลี่ยนแปลง” จะใช้ค่าจากที่อื่น",
    engineModelRow: "โมเดล ({0})", engineConfigRow: "ไฟล์กำหนดค่า ({0})", engineChangeFile: "เปลี่ยน…",
    commandFileMissing: "ไม่พบตัวเลือกนี้ในคำสั่ง จึงไม่ได้เปลี่ยนแปลง", commandFileUnquotable: "พาธที่เลือกมีทั้งอัญประกาศเดี่ยวและอัญประกาศคู่ ซึ่งใส่ในคำสั่งไม่ได้ จึงไม่ได้เปลี่ยนแปลง โปรดเลือกไฟล์จากโฟลเดอร์อื่น",
  },
});

/** The 引擎列表 page while the window holds it, for the acceptance report. */
let current: { element: HTMLElement; report(): object } | null = null;
/** What the 引擎列表 page shows, or null when it is not shown. */
export function engineListReport(): object | null {
  return current?.element.isConnected ? current.report() : null;
}

export function engineListCard(): SetupCard {
  const element = document.createElement("div");
  element.className = "engine-list";
  element.dataset.key = "engine.list";
  // Java's labels end in a colon; a row's name does not.
  const caption = (text: string) => text.replace(/[:：]\s*$/, "");
  /** The saved catalog as last published, the selected entry's index in it, 自动加载. */
  let engines: EngineProfile[] = [];
  let published = "";
  let selected = -1;
  let startup: EngineStartup = "Default";
  /** The save or catalog operation under way (the page is inert meanwhile); the views published
   *  meanwhile are taken up when it ends. */
  let running: Promise<boolean> | null = null;

  const title = document.createElement("h2");
  title.textContent = t("AutoSetup.navEngineList");

  // ---- 新增, 复制, 删除 | 置顶, 上移5, 上移 | 下移, 下移5, 置底
  const add = button(t("MoreEngines.add"), () => void addEngine());
  const copy = button(product("engineCopy"), () => void copyEngine());
  const remove = button(t("MoreEngines.delete"), () => void removeEngine());
  remove.classList.add("danger");
  const move = (key: string, text: string, to: (from: number) => number) => {
    const b = button(text, () => void reorder(to));
    b.dataset.key = `engine.${key}`;
    return b;
  };
  const moves = [
    move("moveFirst", t("MoreEngines.moveFirst"), () => 0), move("moveUp5", t("MoreEngines.moveUp5"), (from) => from - 5), move("moveUp", t("MoreEngines.moveUp"), (from) => from - 1),
    move("moveDown", t("MoreEngines.moveDown"), (from) => from + 1), move("moveDown5", t("MoreEngines.moveDown5"), (from) => from + 5), move("moveLast", t("MoreEngines.moveLast"), () => engines.length - 1),
  ];
  add.dataset.key = "engine.add"; copy.dataset.key = "engine.copy"; remove.dataset.key = "engine.delete";
  const toolbar = document.createElement("div");
  toolbar.className = "engine-list-toolbar";
  const joined = (...buttons: HTMLButtonElement[]) => {
    const group = document.createElement("span"); group.className = "engine-list-joined"; group.append(...buttons); return group;
  };
  const edits = document.createElement("span"); edits.className = "engine-list-edits"; edits.append(add, copy, remove);
  const order = document.createElement("span"); order.className = "engine-list-order"; order.append(joined(...moves.slice(0, 3)), joined(...moves.slice(3)));
  toolbar.append(edits, order);

  // ---- the catalog: one Tab stop, the selected row (DESIGN.md Tables)
  const tableWrap = document.createElement("div"); tableWrap.className = "engine-table-wrap";
  const table = document.createElement("table"); table.className = "engine-table";
  tableWrap.append(table);
  const headers = [t("MoreEngines.column0"), t("MoreEngines.column1"), t("MoreEngines.column2"), t("MoreEngines.column3"), t("MoreEngines.column4"), t("MoreEngines.column5"), t("MoreEngines.column6"), t("MoreEngines.column7"), t("MoreEngines.column8")];
  const header = table.createTHead().insertRow();
  for (const text of headers) { const th = document.createElement("th"); th.textContent = text; header.append(th); }
  const rows = table.createTBody();
  rows.addEventListener("keydown", (event) => {
    const last = engines.length - 1;
    const target = ({ ArrowUp: Math.max(0, selected - 1), ArrowDown: Math.min(last, selected + 1), Home: 0, End: last } as Record<string, number>)[event.key];
    if (target !== undefined && last >= 0) { event.preventDefault(); void select(target); }
    else if ((event.key === "Enter" || event.key === " ") && event.target instanceof HTMLTableRowElement) { event.preventDefault(); void select(event.target.sectionRowIndex); }
  });

  // ---- 所选引擎: 名称, 命令行, 初始命令, 按引擎设置线程
  const fields = document.createElement("div");
  const selection = groupTitle(fields, "");
  const name = input(""); name.dataset.key = "engine.name";
  const nameRow = row(fields, caption(t("MoreEngines.lblName")), "", name);
  const command = document.createElement("textarea");
  command.rows = 3; command.dataset.key = "engine.command";
  command.setAttribute("aria-label", caption(t("MoreEngines.lblCommand")));
  let scanBusy = false, gtpBusy = false;
  const scan = button(`${t("MoreEngines.scan")}…`, async () => {
    const entryId = engines[selected]?.id; scanBusy = true; updatePolicy();
    try {
      const scanned = await scanEngine();
      if (scanned !== null && engines[selected]?.id === entryId) { command.value = scanned; updatePolicy(); void refreshFiles(); changed(); }
    } finally { scanBusy = false; updatePolicy(); }
  });
  scan.dataset.key = "engine.scan";
  const gtpText = `${t("MoreEngines.gtpConfig")}…`;
  const gtp = button(gtpText, async () => {
    const entry = engines[selected]; if (!entry) return;
    gtpBusy = true; updatePolicy(); gtp.textContent = t("GtpEngineConfig.detecting");
    try { await configureGtp(entry.id); }
    finally { gtpBusy = false; gtp.textContent = gtpText; updatePolicy(); }
  });
  gtp.dataset.key = "engine.gtpConfig";
  // 命令行 takes the line under the row's name, its two helpers under it at the end.
  const commandRow = row(fields, caption(t("MoreEngines.lblCommand")), "");
  const commandActions = document.createElement("span"); commandActions.className = "engine-list-command-actions"; commandActions.append(scan, gtp);
  commandRow.classList.add("engine-list-wide");
  commandRow.append(command, commandActions);
  // 权重 and 配置: a local KataGo entry's -model and -config as the core reads the command, each
  // with 更换…, whose file replaces only that option's value. A row shows while the command names
  // its file once; a remote or other engine shows neither.
  const fileRows = ([["Model", "model", "engineModelRow"], ["Config", "config", "engineConfigRow"]] as const).map(([file, key, label]) => {
    const title = document.createElement("span");
    const path = document.createElement("span"); path.className = "engine-list-file"; path.dataset.key = `engine.${key}.path`;
    const change = button(product("engineChangeFile"), () => void replaceFile(file));
    change.dataset.key = `engine.${key}.change`;
    const fileRow = row(fields, title, "", path, change);
    fileRow.dataset.key = `engine.${key}`; fileRow.hidden = true;
    // Both buttons read 更换…: each also takes its row's name.
    change.id = `engine-${key}-change`;
    change.setAttribute("aria-labelledby", `${change.id} ${fileRow.querySelector(".ds-row-title")!.id}`);
    return { file, key, label, row: fileRow, title, path, change, named: null as NamedFile | null };
  });
  /** Whether a 更换… chooser is open: the command is read-only meanwhile, so the line that comes
   *  back replaces the line it was chosen for. */
  let choosing = false;
  let filesAsked = 0;
  /** The rows follow the draft's command and its 远程 switch (the core answers; the latest ask wins). */
  const refreshFiles = async () => {
    const asked = ++filesAsked;
    const entry = engines[selected];
    const files = entry ? await engineCommandFiles({ ...entry, command: command.value, ssh: remoteEngine.checked ? remote.read() : undefined }).catch(() => null) : null;
    if (asked !== filesAsked) return;
    for (const item of fileRows) {
      item.named = (item.file === "Model" ? files?.model : files?.config) ?? null;
      item.row.hidden = !item.named;
      item.title.textContent = item.named ? product(item.label, item.named.option) : "";
      item.path.textContent = item.path.title = item.named?.path ?? "";
      item.change.disabled = choosing;
    }
  };
  /** 更换…: the chooser for the draft command's `file`; the line it gives back is the draft's. */
  const replaceFile = async (file: CommandFile) => {
    const entryId = engines[selected]?.id;
    if (entryId === undefined || choosing) return;
    choosing = true; command.readOnly = true;
    for (const item of fileRows) item.change.disabled = true;
    try {
      const result = await run({ type: "Tuning", op: { type: "ReplaceCommandFile", command: command.value, file, text: scanChooserText() } });
      if (result?.type === "Tuning" && result.result.type === "Scanned" && engines[selected]?.id === entryId) { command.value = result.result.command; updatePolicy(); changed(); }
    } finally {
      choosing = false; command.readOnly = false;
      void refreshFiles();
    }
  };
  const initial = input("");
  initial.placeholder = t("MoreEngines.initialCommandHint"); initial.dataset.key = "engine.initialCommand";
  // 初始命令 too: its hint names the separator in full.
  const initialRow = row(fields, caption(t("MoreEngines.lblInitialCommand")), "", initial);
  initialRow.classList.add("engine-list-wide");
  const cfg = input("CFG", "radio"), benchmark = input("BENCHMARK", "radio");
  cfg.name = benchmark.name = "engine-thread-source";
  cfg.dataset.key = "engine.thread.cfg"; benchmark.dataset.key = "engine.thread.benchmark";
  const cfgLabel = document.createElement("label"); cfgLabel.append(cfg, t("EngineThreadPolicy.cfg"));
  const benchmarkLabel = document.createElement("label"); const benchmarkText = document.createTextNode(""); benchmarkLabel.append(benchmark, benchmarkText);
  const threadSource = document.createElement("span"); threadSource.className = "ds-seg"; threadSource.setAttribute("role", "radiogroup"); threadSource.append(cfgLabel, benchmarkLabel);
  const benchmarkButton = button(t("EngineThreadPolicy.startBenchmark"), async () => {
    const entry = engines[selected]; if (!entry) return;
    if (dirty() && (!(await chooseSave(t("EngineThreadPolicy.settings"), t("EngineThreadPolicy.benchmarkSavePrompt"), t("EngineThreadPolicy.saveAndBenchmark"), t("MoreEngines.cancel"))) || !(await save()))) return;
    await openEngineSettings("performance", { engineId: entry.id });
  });
  benchmarkButton.dataset.key = "engine.performance";
  // 按引擎设置线程: CFG or the benchmark's recommendation; what the choice means under the name.
  const policyRow = row(fields, t("EngineThreadPolicy.settings"), "", threadSource, benchmarkButton);
  const policyStatus = document.createElement("span"); policyStatus.className = "ds-row-sub engine-thread-status"; policyRow.firstElementChild!.append(policyStatus);
  const selectSource = async (source: "CFG" | "BENCHMARK") => {
    const entry = engines[selected]; if (!entry) return;
    await run({ type: "Tuning", op: { type: "SetThreadSource", engine_id: entry.id, source } });
    updatePolicy();
  };
  cfg.onchange = () => { if (cfg.checked) void selectSource("CFG"); };
  benchmark.onchange = () => { if (benchmark.checked) void selectSource("BENCHMARK"); };

  // ---- 棋盘: 棋盘大小, 贴目, 预加载, 默认引擎
  groupTitle(fields, product("engineBoard"));
  const width = input(19, "number"); width.min = "2"; width.max = "52";
  const height = input(19, "number"); height.min = "2"; height.max = "52";
  const komi = input(7.5, "number"); komi.step = "0.5";
  width.setAttribute("aria-label", `${product("engineBoardSize")} ${t("MoreEngines.lblWidth")}`);
  height.setAttribute("aria-label", `${product("engineBoardSize")} ${t("MoreEngines.lblHeight")}`);
  width.dataset.key = "engine.width"; height.dataset.key = "engine.height"; komi.dataset.key = "engine.komi";
  const boardRow = row(fields, product("engineBoardSize"), "", namedField(t("MoreEngines.lblWidth"), stepper(width)), namedField(t("MoreEngines.lblHeight"), stepper(height)));
  const komiRow = row(fields, t("MoreEngines.lblKomi"), "", stepper(komi));
  const preload = switchRow(fields, t("MoreEngines.column3"), product("enginePreloadSub"), false);
  const defaultEngine = switchRow(fields, t("MoreEngines.lblrdoDefault"), "", false);
  preload.input.dataset.key = "engine.preload"; defaultEngine.input.dataset.key = "engine.default";

  // ---- 远程 (MoreEngines.java:479-493): the command runs on the SSH host as written.
  groupTitle(fields, product("engineRemote"));
  const remoteRow = switchRow(fields, product("engineSsh"), product("engineSshSub"), false, aboutRemoteButton());
  const remoteEngine = remoteRow.input;
  remoteEngine.dataset.key = "engine.remoteEngine";
  const remote = new RemoteFields(fields, "engine.remote");
  remoteEngine.addEventListener("change", () => { remote.setShown(remoteEngine.checked); updatePolicy(); void refreshFiles(); });

  // ---- 程序启动时: 自动加载, saved once chosen
  groupTitle(fields, product("engineStartup"));
  const startupChoice = segmented<EngineStartup>("engine-startup", [
    ["Default", t("MoreEngines.lblrdoDefault")], ["Last", t("ChooseMoreEngine.lblrdoLast")], ["Empty", t("ChooseMoreEngine.lblrdoNone")], ["Manual", t("ChooseMoreEngine.lblrdoMannul")],
  ], startup);
  for (const radio of startupChoice.inputs) {
    radio.dataset.key = `engine.startup.${radio.value}`;
    radio.addEventListener("change", (event) => { event.stopPropagation(); if (radio.checked) void chooseStartup(radio.value as EngineStartup); });
  }
  row(fields, caption(t("ChooseMoreEngine.lblchooseStart")), product("engineStartupSub", product("engineListSave")), startupChoice.el);
  element.append(title, toolbar, tableWrap, fields);

  // ---- the footer's part: the draft's state, 放弃修改, 保存修改
  const discard = button(product("engineListDiscard"), () => load());
  discard.dataset.key = "engine.discard";
  const saveButton = primaryButton(product("engineListSave"), () => void save());
  saveButton.dataset.key = "engine.save";

  const updatePolicy = () => {
    const entry = engines[selected];
    const profile = tuningView()?.profiles.find((item) => item.engineId === entry?.id);
    const policy = profile?.policy;
    const recommendation = policy?.["katago-benchmark-threads"] ?? 0;
    const local = !!entry && /^(?:"[^"\n]*katago[^"\n]*"|'[^'\n]*katago[^'\n]*'|\S*katago\S*)(?:\s|$)/i.test(command.value.trim()) && !command.value.includes("://");
    const remoteManaged = remoteEngine.checked || /(?:^|\s)ssh\s|:\/\//i.test(command.value);
    policyRow.hidden = !entry || (!local && !remoteManaged && !!command.value.trim() && !/katago/i.test(command.value));
    threadSource.hidden = benchmarkButton.hidden = remoteManaged;
    cfg.checked = !local || policy?.source !== "BENCHMARK"; benchmark.checked = local && policy?.source === "BENCHMARK";
    cfg.disabled = !local;
    benchmark.disabled = !local || (recommendation <= 0 && policy?.source !== "BENCHMARK");
    benchmarkText.textContent = recommendation > 0 ? t("EngineThreadPolicy.benchmarkWithThreads").replace("%d", String(recommendation)) : t("EngineThreadPolicy.benchmarkNotDetected");
    benchmarkButton.textContent = recommendation > 0 ? t("EngineThreadPolicy.rerunBenchmark") : t("EngineThreadPolicy.startBenchmark");
    // A benchmark is a setup task: while another one runs it waits, as the window's navigation does.
    benchmarkButton.disabled = !entry || !local || setupBusy();
    benchmarkButton.title = setupBusy() ? t("AutoSetup.taskAlreadyRunning") : "";
    policyStatus.textContent = remoteManaged ? t("EngineThreadPolicy.remoteManaged") : local ? [policy?.source === "BENCHMARK" && recommendation <= 0 ? t("EngineThreadPolicy.invalidRecommendation") : policy?.source === "BENCHMARK" ? t("EngineThreadPolicy.benchmarkDescription") : t("EngineThreadPolicy.cfgDescription"), profile?.environmentStatus ? tuningText(profile.environmentStatus) : "", /(?:numSearchThreads\s*=\s*[1-9]|--?threads\s+[1-9])/i.test(command.value) ? t("EngineThreadPolicy.explicitOverride") : ""].filter(Boolean).join(" · ") : "";
    scan.disabled = !entry || scanBusy; gtp.disabled = !entry || gtpBusy;
  };
  command.addEventListener("input", updatePolicy);
  command.addEventListener("input", () => void refreshFiles());

  /** The draft: the selected entry with the fields' values; the fields this page does not edit
   *  (resource ownership, thread policy, GTP configuration) stay. */
  const read = (): EngineProfile | null => selected < 0 ? null : ({
    ...engines[selected], name: name.value, command: command.value, initialCommand: initial.value,
    preload: preload.input.checked, isDefault: defaultEngine.input.checked,
    width: Number(width.value), height: Number(height.value), komi: Number(komi.value),
    ssh: remoteEngine.checked ? remote.read() : undefined,
  });
  const dirty = (): boolean => selected >= 0 && (JSON.stringify(read()) !== JSON.stringify(engines[selected]) || remote.typedPassword() !== null);

  // The draft's fields, each with the row that shows it and the name the footer gives it. A field
  // that the draft and another part of the program (another page of this window, another window)
  // both changed keeps the draft's value; its row says 已在别处修改 and the footer (and the question
  // on closing the window) names it until it is saved, dropped or set back to the saved value.
  type Field = "name" | "command" | "initialCommand" | "width" | "height" | "komi" | "preload" | "isDefault" | "ssh";
  const FIELDS: [Field, HTMLElement, string][] = [
    ["name", nameRow, caption(t("MoreEngines.lblName"))], ["command", commandRow, caption(t("MoreEngines.lblCommand"))],
    ["initialCommand", initialRow, caption(t("MoreEngines.lblInitialCommand"))],
    ["width", boardRow, product("engineBoardSize")], ["height", boardRow, product("engineBoardSize")], ["komi", komiRow, t("MoreEngines.lblKomi")],
    ["preload", preload.row, t("MoreEngines.column3")], ["isDefault", defaultEngine.row, t("MoreEngines.lblrdoDefault")], ["ssh", remoteRow.row, product("engineSsh")],
  ];
  const elsewhere = new Set<Field>();
  const marks = new Map<HTMLElement, HTMLElement>();
  for (const [field, at] of FIELDS) {
    if (marks.has(at)) continue;
    const mark = document.createElement("span");
    mark.className = "engine-list-elsewhere"; mark.dataset.key = `engine.elsewhere.${field}`; mark.hidden = true;
    mark.textContent = product("engineListElsewhere");
    at.firstElementChild!.append(mark);
    marks.set(at, mark);
  }
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
  /** Shows `field` of `entry` (an empty form without one). */
  const fill = (field: Field, entry: EngineProfile | undefined) => {
    switch (field) {
      case "name": name.value = entry?.name ?? ""; break;
      case "command": command.value = entry?.command ?? ""; break;
      case "initialCommand": initial.value = entry?.initialCommand ?? ""; break;
      case "width": width.value = String(entry?.width ?? 19); break;
      case "height": height.value = String(entry?.height ?? 19); break;
      case "komi": komi.value = String(entry?.komi ?? 7.5); break;
      case "preload": preload.input.checked = entry?.preload ?? false; break;
      case "isDefault": defaultEngine.input.checked = entry?.isDefault ?? false; break;
      case "ssh": remoteEngine.checked = !!entry?.ssh; remote.set(entry?.ssh); remote.setShown(!!entry?.ssh); break;
    }
  };
  /** The draft's state shows in the selected group's title, the footer and its buttons; a mark
   *  goes once its field holds the saved value. */
  const changed = () => {
    selection.textContent = selected < 0 ? product("engineSelectedNone") : product("engineSelected", name.value || engines[selected].name);
    const draft = read(), entry = engines[selected];
    for (const field of elsewhere) if (!draft || !entry || same(draft[field], entry[field])) elsewhere.delete(field);
    for (const [at, mark] of marks) mark.hidden = !FIELDS.some(([field, shown]) => shown === at && elsewhere.has(field));
    const unsaved = dirty();
    discard.disabled = saveButton.disabled = !unsaved;
    refreshEngineSettings();
  };
  element.addEventListener("input", changed);
  element.addEventListener("change", changed);

  const renderTable = () => {
    rows.replaceChildren();
    if (!engines.length) {
      const cell = rows.insertRow().insertCell();
      cell.colSpan = headers.length; cell.className = "engine-list-empty";
      cell.textContent = product("engineListEmpty", t("MoreEngines.add"));
      return;
    }
    engines.forEach((engine, index) => {
      const tr = rows.insertRow();
      tr.dataset.key = `engine.row.${index}`;
      tr.tabIndex = index === Math.max(0, selected) ? 0 : -1;
      tr.classList.toggle("selected", index === selected);
      if (index === selected) tr.setAttribute("aria-selected", "true");
      // 预加载 / 默认 / SSH: a check for yes, named by its column for assistive technology; empty for no.
      [index + 1, engine.name, engine.command, engine.preload, engine.width, engine.height, engine.komi, engine.isDefault, !!engine.ssh].forEach((value, column) => {
        const cell = tr.insertCell();
        if (typeof value !== "boolean") { cell.textContent = String(value); if (column === 1 || column === 2) cell.title = String(value); }
        else if (value) {
          const mark = icon("check");
          mark.removeAttribute("aria-hidden"); mark.setAttribute("role", "img"); mark.setAttribute("aria-label", headers[column]);
          cell.append(mark);
        }
      });
      tr.onclick = () => void select(index);
    });
  };
  /** Fills the fields from the selected entry (or empties and disables them), discarding the draft. */
  const load = () => {
    const entry = engines[selected];
    for (const control of [name, command, initial, width, height, komi, preload.input, defaultEngine.input, remoteEngine]) control.disabled = !entry;
    for (const control of [copy, remove, ...moves]) control.disabled = !entry;
    for (const [field] of FIELDS) fill(field, entry);
    elsewhere.clear();
    updatePolicy();
    void refreshFiles();
    renderTable();
    changed();
  };
  /** 自动加载 as the core keeps it. */
  const takeStartup = (value: EngineStartup) => {
    startup = value;
    for (const radio of startupChoice.inputs) radio.checked = radio.value === startup;
  };
  /** Takes up the catalog the core keeps now (after an operation, or as another window changed it). */
  const adopt = (view: WorkbenchView | null) => {
    if (!view) return;
    engines = view.settings.engine.engines.map((entry) => ({ ...entry }));
    published = JSON.stringify(view.settings.engine.engines);
    takeStartup(view.settings.engine.startup);
    selected = Math.min(selected, engines.length - 1);
    if (selected < 0 && engines.length) selected = 0;
  };
  /** The selected entry was saved elsewhere while the fields hold a draft of it (`draft`, made
   *  from `base`): a field the draft left as it was shows the new value; one both changed keeps
   *  the draft's and is marked. A typed password stays. */
  const follow = (base: EngineProfile, draft: EngineProfile, next: EngineProfile) => {
    const password = remote.password.value;
    for (const [field] of FIELDS) {
      if (same(draft[field], base[field])) fill(field, next);
      else if (!same(next[field], base[field]) && !same(next[field], draft[field])) elsewhere.add(field);
    }
    remote.password.value = password;
    updatePolicy();
    void refreshFiles();
    renderTable();
    changed();
  };
  /** Saves the catalog and the start-up choice; false when the core refused (an active engine
   *  game) or failed. A change is published apart from the command's result: true once the
   *  current view holds it. */
  const persist = async (next: EngineProfile[], nextStartup: EngineStartup): Promise<boolean> => {
    const kept = () => JSON.stringify(state.view && [state.view.settings.engine.engines, state.view.settings.engine.startup]);
    const before = kept();
    const result = await run({ type: "SaveEngineSettings", engines: next, startup: nextStartup });
    if (!result || result.type === "Refused") return false;
    while (result.type === "Done" && kept() === before) {
      const { promise, resolve } = Promise.withResolvers<void>();
      const stop = registerViewHandler(() => { stop(); resolve(); });
      await promise;
    }
    return true;
  };
  /** One save or operation at a time, with the page inert until it ends (Java saves on the event
   *  thread): a staged password belongs to the save that staged it. */
  const exclusive = (work: () => Promise<boolean>): Promise<boolean> => {
    if (running) return Promise.resolve(false);
    element.inert = true;
    running = (async () => {
      try { return await work(); }
      finally {
        running = null; element.inert = false;
        if (state.view) sync(state.view);
      }
    })();
    return running;
  };
  /** 保存修改: the draft into the catalog. A refused or failed save keeps the draft. */
  const save = () => exclusive(async () => {
    const draft = read();
    if (!draft || ![width, height, komi].every((el) => el.reportValidity())) return false;
    const next = engines.map((entry, index) => index === selected ? draft : { ...entry, isDefault: draft.isDefault ? false : entry.isDefault });
    // A typed password is staged first, as an engine this save starts looks it up when
    // connecting; a refused or failed save puts the previous one back.
    const settle = draft.ssh ? await remote.stagePassword() : null;
    const saved = (!draft.ssh || settle !== null) && await persist(next, startup);
    await settle?.(saved);
    if (saved) { adopt(state.view); load(); }
    return saved;
  });
  /** A catalog operation on the saved catalog; `change` edits the copy and returns the entry to
   *  select after it. A refusal (an active engine game) leaves the catalog and the page as they
   *  are. */
  const edit = (change: (list: EngineProfile[]) => number) => exclusive(async () => {
    const next = engines.map((entry) => ({ ...entry }));
    const target = change(next);
    const saved = await persist(next, startup);
    if (saved) {
      adopt(state.view);
      selected = Math.min(target, engines.length - 1);
      load();
    }
    return saved;
  });
  /** Before the selection changes or the catalog does: an unsaved draft is saved or dropped
   *  (MoreEngines.checkSave); false when saving it failed. */
  const settled = async (): Promise<boolean> => {
    if (!dirty()) return true;
    if (await chooseSave(t("AutoSetup.navEngineList"), t("MoreEngines.saveHint3"), t("MoreEngines.saveHint"), t("MoreEngines.saveHint2"))) return save();
    load();
    return true;
  };
  const select = async (index: number) => {
    if (index !== selected) {
      if (!(await settled())) return;
      selected = index;
      load();
    }
    (rows.rows[selected] as HTMLElement | undefined)?.focus();
  };
  const addEngine = async () => {
    if (!(await settled())) return;
    await edit((list) => {
      list.unshift({ id: "", name: t("MoreEngines.newEngine"), command: "", initialCommand: "", preload: false, isDefault: list.length === 0, width: 19, height: 19, komi: 7.5 });
      return 0;
    });
  };
  /** 复制: the saved entry once more right below it, all but its identity, its name and the
   *  default mark; the copy's name is then ready to edit. */
  const copyEngine = async () => {
    if (selected < 0 || !(await settled())) return;
    const at = selected;
    const copied = await edit((list) => {
      list.splice(at + 1, 0, { ...structuredClone(list[at]), id: "", name: product("engineCopyName", list[at].name), isDefault: false });
      return at + 1;
    });
    if (copied) { name.focus(); name.select(); }
  };
  // 删除 removes the entry from the catalog: the danger button, after the draft is settled as for
  // every catalog operation, then its confirmation.
  const removeEngine = async () => {
    if (selected < 0 || !(await settled()) || !(await confirm(t("MoreEngines.deleteHint6"), t("MoreEngines.deleteHint5")))) return;
    const at = selected;
    await edit((list) => { list.splice(at, 1); return Math.min(at, list.length - 1); });
  };
  const reorder = async (to: (from: number) => number) => {
    if (selected < 0 || !(await settled())) return;
    const from = selected, target = Math.max(0, Math.min(engines.length - 1, to(from)));
    if (target !== from) await edit((list) => { list.splice(target, 0, list.splice(from, 1)[0]); return target; });
  };
  const chooseStartup = (value: EngineStartup) => exclusive(async () => {
    const saved = await persist(engines, value);
    // A refusal puts the choice back to the one the core keeps; a saved one comes with the view.
    if (!saved) takeStartup(startup);
    return saved;
  });

  /** The catalog as another part of the program changed it: the table follows, and so do the
   *  fields, except where they hold a draft of an entry that is still there (`follow`). */
  const sync = (view: WorkbenchView) => {
    if (running) return;
    const text = JSON.stringify(view.settings.engine.engines);
    if (text !== published) {
      const base = engines[selected], draft = dirty() ? read() : null;
      adopt(view);
      const at = base ? engines.findIndex((entry) => entry.id === base.id) : -1;
      if (at >= 0) selected = at;
      if (base && draft && at >= 0) follow(base, draft, engines[at]); else load();
    } else if (view.settings.engine.startup !== startup) {
      takeStartup(view.settings.engine.startup);
    }
  };
  if (state.view) sync(state.view);
  else load();
  const unsubscribe = onTuningChange(updatePolicy);
  void run({ type: "Tuning", op: { type: "Refresh" } });

  let revealed: SetupContext | null = null;
  current = {
    element,
    report: () => ({
      selected,
      title: selection.textContent,
      dirty: dirty(),
      // The fields marked 已在别处修改.
      elsewhere: [...elsewhere],
      usable: { save: !saveButton.disabled, discard: !discard.disabled, copy: !copy.disabled, delete: !remove.disabled },
      // Whether the fields take input (not under a disabled window area or an operation).
      editable: !name.matches(":disabled") && !element.closest("[inert]"),
      startup,
      rows: engines.map((entry) => ({
        id: entry.id, name: entry.name, command: entry.command, initialCommand: entry.initialCommand, preload: entry.preload,
        width: entry.width, height: entry.height, komi: entry.komi, isDefault: entry.isDefault, ssh: entry.ssh ?? null,
      })),
      draft: { name: name.value, command: command.value },
      // 权重 / 配置 rows: what each shows, null while hidden.
      files: Object.fromEntries(fileRows.map((item) => [item.key, item.row.hidden ? null : { title: item.title.textContent, path: item.path.textContent, enabled: !item.change.disabled }])),
      choosing,
      nameFocused: document.activeElement === name,
      nameSelected: document.activeElement === name ? name.value.slice(name.selectionStart ?? 0, name.selectionEnd ?? 0) : null,
      // The window's page area (client coordinates) and whether it scrolls sideways.
      area: (({ x, y, width, height }) => ({ x, y, w: width, h: height }))(element.parentElement!.getBoundingClientRect()),
      sideways: element.parentElement!.scrollWidth > element.parentElement!.clientWidth + 1,
    }),
  };
  /** The draft with fields changed elsewhere too: names them and what each answer keeps. */
  const conflictNote = () => product("engineListUnsavedElsewhere", engines[selected].name, new Intl.ListFormat(document.documentElement.lang || undefined, { type: "conjunction" })
    .format([...new Set(FIELDS.filter(([field]) => elsewhere.has(field)).map(([, , label]) => label))]));
  return {
    element,
    update: (view) => { sync(view); updatePolicy(); },
    footer: {
      status: () => !dirty() ? "" : elsewhere.size ? conflictNote() : product("engineListUnsaved", engines[selected].name),
      primary: saveButton, others: [discard],
    },
    // Closing while a save runs waits for it: what it leaves unsaved is asked about after. A draft
    // whose fields were changed elsewhere too is asked about as the footer describes it, since the
    // question covers the footer.
    unsaved: () => !!running || dirty(),
    async settle() {
      if (running) await running;
      if (!dirty()) return true;
      const choice = await options(t("AutoSetup.navEngineList"), elsewhere.size ? conflictNote() : product("engineListClosePrompt", engines[selected].name), [
        [product("engineListSave"), "engine.closing.save"], [product("engineListDiscard"), "engine.closing.discard"], [product("cancel"), "engine.closing.cancel"],
      ], 0);
      if (choice === 0) return save();
      if (choice === 1) { load(); return true; }
      return false;
    },
    /** Opened for an entry (a remote engine that failed to connect): that entry is selected. */
    reveal(ctx) {
      if (ctx === revealed) return;
      revealed = ctx;
      const at = ctx.engineId ? engines.findIndex((entry) => entry.id === ctx.engineId) : -1;
      if (at >= 0) void select(at);
    },
    dispose() {
      unsubscribe();
      if (current?.element === element) current = null;
    },
  };
}

/** ChooseMoreEngine (and loadEngine at a manual start): picks a catalog entry for the foreground
 *  engine, or with `secondary` for the 双引擎模式 secondary slot (ChooseMoreEngine.createDialog(2)). */
export async function chooseEngine(manual = false, secondary = false): Promise<void> {
  const engines = state.view?.engine.engines ?? [];
  const body = document.createElement("div"); body.className = "engine-chooser";
  const select = document.createElement("select"); select.size = Math.min(16, Math.max(3, engines.length));
  engines.forEach((engine, index) => { const option = new Option(`[${index + 1}] ${engine.name}    ${engine.command}`, String(index)); select.add(option); });
  body.append(select);
  const dialog = formPanel(manual ? t("loadEngine.title") : t("ChooseMoreEngine.title"), body);
  const load = async () => {
    if (select.selectedIndex < 0) return;
    const index = Number(select.value);
    await run(secondary ? { type: "SwitchSecondaryEngine", index } : { type: "SwitchEngine", index });
    await dialog.close();
  };
  select.ondblclick = load;
  footer(body, { primary: primaryButton(manual ? t("loadEngine.ok") : t("ChooseMoreEngine.ok"), load), cancel: button(t("loadEngine.noEngine"), () => dialog.close()) });
  await dialog.closed;
}
