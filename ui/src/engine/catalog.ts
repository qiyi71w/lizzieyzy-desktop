// 引擎设置 › 引擎列表 (MoreEngines.java:151-169, 621-877): 程序启动时自动加载 over the page, then the
// catalog (新增, 复制, 删除 over its entries) on the left and the selected entry's fields in groups
// (程序与命令行, 棋盘, 加载, 远程) on the right, each side scrolling on its own; a narrow window stacks
// them. Catalog operations, moves (a grip's drag, Alt+↑/↓) and 自动加载 apply at once, as Java saves
// them; the selected entry's fields are a draft that the window's footer saves or discards.
// Choosing another entry, a catalog operation and closing the window ask about an unsaved draft
// first; the window's other pages keep it.
import { registerViewHandler, run, state } from "../app";
import type { CommandFile, EngineProfile, EngineStartup, KataGoFiles, NamedFile, WorkbenchView } from "../contract/generated";
import { engineCommandFiles } from "../contract/client";
import { chooseSave, confirm, formPanel, options } from "../dialogs";
import { product, registerProduct, t } from "../i18n";
import type { SetupCard, SetupContext } from "../setup/card";
import { openEngineSettings, refreshEngineSettings, resourceView, setupBusy } from "../setup/dialog";
import { backendLabel, packageTitle } from "../setup/packages";
import { onTuningChange, tuningView } from "../setup/performance";
import { configureGtp } from "./gtpConfig";
import { scanChooserText, scanEngine } from "./scan";
import { tuningText } from "./tuningText";
import { stepper } from "../design/stepper";
import { icon } from "../design/icons";
import { os } from "../design/theme";
import { button, footer, groupTitle, input, primaryButton, row, segmented, switchRow } from "./controls";
import { aboutRemoteButton, namedField, RemoteFields } from "./remote";

registerProduct({
  ZhCn: {
    engineCopy: "复制", engineCopyName: "{0} 副本", engineSelectedNone: "所选引擎",
    engineListEmpty: "还没有引擎，点「{0}」添加。", engineBoard: "棋盘", engineBoardSize: "棋盘大小", enginePreloadSub: "程序启动时在后台一起启动这个引擎",
    engineRemote: "远程", engineSsh: "远程引擎（SSH）", engineSshSub: "通过 SSH 在另一台电脑上运行引擎",
    engineStartup: "程序启动时自动加载", engineStartupSub: "选择后立即保存，不受「{0}」影响",
    engineStartupDefault: "默认引擎", engineStartupLast: "上次的引擎", engineStartupEmpty: "不加载", engineStartupManual: "手动",
    engineGroupCommand: "程序与命令行", engineGroupLoad: "加载", engineGripHint: "拖动调整顺序；也可按 {0}+↑／{0}+↓ 移动所选引擎",
    engineListUnsaved: "「{0}」有未保存的修改", engineListDiscard: "放弃修改", engineListSave: "保存修改", engineListClosePrompt: "「{0}」有未保存的修改。关闭窗口前要保存吗？",
    engineListElsewhere: "已在别处修改", engineListUnsavedElsewhere: "「{0}」有未保存的修改。别处也改了：{1}。保存修改会用这里的值，放弃修改则用别处的值。",
    engineModelRow: "权重（{0}）", engineConfigRow: "配置（{0}）", engineChangeFile: "更换…",
    commandFileMissing: "命令行里找不到这个参数，没有更换。", commandFileUnquotable: "所选路径同时含有单引号和双引号，命令行写不进去，没有更换。请换一个文件夹里的文件。",
  },
  ZhTw: {
    engineCopy: "複製", engineCopyName: "{0} 副本", engineSelectedNone: "所選引擎",
    engineListEmpty: "還沒有引擎，按「{0}」加入。", engineBoard: "棋盤", engineBoardSize: "棋盤大小", enginePreloadSub: "程式啟動時在背景一併啟動這個引擎",
    engineRemote: "遠端", engineSsh: "遠端引擎（SSH）", engineSshSub: "透過 SSH 在另一台電腦上執行引擎",
    engineStartup: "程式啟動時自動載入", engineStartupSub: "選擇後立即儲存，不受「{0}」影響",
    engineStartupDefault: "預設引擎", engineStartupLast: "上次的引擎", engineStartupEmpty: "不載入", engineStartupManual: "手動",
    engineGroupCommand: "程式與命令列", engineGroupLoad: "載入", engineGripHint: "拖曳調整順序；也可按 {0}+↑／{0}+↓ 移動所選引擎",
    engineListUnsaved: "「{0}」有未儲存的修改", engineListDiscard: "放棄修改", engineListSave: "儲存修改", engineListClosePrompt: "「{0}」有未儲存的修改。關閉視窗前要儲存嗎？",
    engineListElsewhere: "已在別處修改", engineListUnsavedElsewhere: "「{0}」有未儲存的修改。別處也改了：{1}。儲存修改會用這裡的值，放棄修改則用別處的值。",
    engineModelRow: "權重（{0}）", engineConfigRow: "設定檔（{0}）", engineChangeFile: "更換…",
    commandFileMissing: "命令列裡找不到這個參數，沒有更換。", commandFileUnquotable: "所選路徑同時含有單引號和雙引號，命令列寫不進去，沒有更換。請改選其他資料夾裡的檔案。",
  },
  EnUs: {
    engineCopy: "Duplicate", engineCopyName: "{0} copy", engineSelectedNone: "Selected engine",
    engineListEmpty: "No engines yet. Click {0} to add one.", engineBoard: "Board", engineBoardSize: "Board size", enginePreloadSub: "Starts this engine in the background when the app starts",
    engineRemote: "Remote", engineSsh: "Remote engine (SSH)", engineSshSub: "Runs the engine on another computer over SSH",
    engineStartup: "Load at startup", engineStartupSub: "Saved as soon as you choose, without {0}",
    engineStartupDefault: "Default engine", engineStartupLast: "Last engine", engineStartupEmpty: "Don't load", engineStartupManual: "Manual",
    engineGroupCommand: "Program and command", engineGroupLoad: "Loading", engineGripHint: "Drag to reorder, or press {0}+↑ / {0}+↓ to move the selected engine",
    engineListUnsaved: "“{0}” has unsaved changes", engineListDiscard: "Discard changes", engineListSave: "Save changes", engineListClosePrompt: "“{0}” has unsaved changes. Save them before closing?",
    engineListElsewhere: "Changed elsewhere", engineListUnsavedElsewhere: "“{0}” has unsaved changes. Also changed elsewhere: {1}. Save changes keeps the values here; Discard changes takes the other ones.",
    engineModelRow: "Weights ({0})", engineConfigRow: "Config ({0})", engineChangeFile: "Change…",
    commandFileMissing: "The command doesn't have this option anymore. Nothing was changed.", commandFileUnquotable: "The chosen path has both single and double quotes, which the command can't hold. Nothing was changed; choose a file in another folder.",
  },
  JaJp: {
    engineCopy: "複製", engineCopyName: "{0} のコピー", engineSelectedNone: "選択中のエンジン",
    engineListEmpty: "エンジンはまだありません。「{0}」で追加します。", engineBoard: "碁盤", engineBoardSize: "碁盤のサイズ", enginePreloadSub: "アプリの起動時にこのエンジンもバックグラウンドで起動します",
    engineRemote: "リモート", engineSsh: "リモートエンジン（SSH）", engineSshSub: "SSH で別のコンピューター上のエンジンを動かします",
    engineStartup: "起動時に読み込むエンジン", engineStartupSub: "選ぶとすぐに保存されます（「{0}」は不要）",
    engineStartupDefault: "デフォルトエンジン", engineStartupLast: "前回のエンジン", engineStartupEmpty: "読み込まない", engineStartupManual: "手動",
    engineGroupCommand: "プログラムとコマンド", engineGroupLoad: "読み込み", engineGripHint: "ドラッグで並べ替えます。{0}+↑／{0}+↓ でも選択中のエンジンを移動できます",
    engineListUnsaved: "「{0}」に未保存の変更があります", engineListDiscard: "変更を破棄", engineListSave: "変更を保存", engineListClosePrompt: "「{0}」に未保存の変更があります。閉じる前に保存しますか？",
    engineListElsewhere: "ほかの場所で変更済み", engineListUnsavedElsewhere: "「{0}」に未保存の変更があります。ほかの場所でも変更されています：{1}。「変更を保存」ではここの値を、「変更を破棄」ではほかの場所の値を使います。",
    engineModelRow: "ウェイト（{0}）", engineConfigRow: "設定ファイル（{0}）", engineChangeFile: "変更…",
    commandFileMissing: "コマンドにこのオプションが見つからないため、変更していません。", commandFileUnquotable: "選んだパスにシングルクォートとダブルクォートの両方が含まれていて、コマンドに書き込めません。変更していません。別のフォルダーのファイルを選んでください。",
  },
  KoKr: {
    engineCopy: "복제", engineCopyName: "{0} 사본", engineSelectedNone: "선택한 엔진",
    engineListEmpty: "아직 엔진이 없습니다. 「{0}」을(를) 눌러 추가하세요.", engineBoard: "바둑판", engineBoardSize: "바둑판 크기", enginePreloadSub: "앱을 시작할 때 이 엔진도 백그라운드에서 시작합니다",
    engineRemote: "원격", engineSsh: "원격 엔진(SSH)", engineSshSub: "SSH로 다른 컴퓨터에서 엔진을 실행합니다",
    engineStartup: "앱 시작 시 자동 로드", engineStartupSub: "선택하면 바로 저장됩니다(「{0}」 불필요)",
    engineStartupDefault: "기본 엔진", engineStartupLast: "지난번 엔진", engineStartupEmpty: "로드 안 함", engineStartupManual: "수동",
    engineGroupCommand: "프로그램과 명령어", engineGroupLoad: "로드", engineGripHint: "끌어서 순서를 바꿉니다. {0}+↑/{0}+↓로 선택한 엔진을 옮길 수도 있습니다",
    engineListUnsaved: "「{0}」에 저장하지 않은 변경 사항이 있습니다", engineListDiscard: "변경 취소", engineListSave: "변경 사항 저장", engineListClosePrompt: "「{0}」에 저장하지 않은 변경 사항이 있습니다. 닫기 전에 저장할까요?",
    engineListElsewhere: "다른 곳에서 변경됨", engineListUnsavedElsewhere: "「{0}」에 저장하지 않은 변경 사항이 있습니다. 다른 곳에서도 변경됨: {1}. 「변경 사항 저장」은 여기 값을, 「변경 취소」는 다른 곳의 값을 사용합니다.",
    engineModelRow: "가중치({0})", engineConfigRow: "설정 파일({0})", engineChangeFile: "변경…",
    commandFileMissing: "명령어에서 이 옵션을 찾을 수 없어 변경하지 않았습니다.", commandFileUnquotable: "선택한 경로에 작은따옴표와 큰따옴표가 모두 있어 명령어에 넣을 수 없습니다. 변경하지 않았습니다. 다른 폴더의 파일을 선택하세요.",
  },
  ThTh: {
    engineCopy: "ทำสำเนา", engineCopyName: "{0} (สำเนา)", engineSelectedNone: "เอนจินที่เลือก",
    engineListEmpty: "ยังไม่มีเอนจิน คลิก “{0}” เพื่อเพิ่ม", engineBoard: "กระดาน", engineBoardSize: "ขนาดกระดาน", enginePreloadSub: "เริ่มเอนจินนี้เบื้องหลังเมื่อเปิดโปรแกรม",
    engineRemote: "ระยะไกล", engineSsh: "เอนจินระยะไกล (SSH)", engineSshSub: "เรียกใช้เอนจินบนคอมพิวเตอร์อีกเครื่องผ่าน SSH",
    engineStartup: "โหลดอัตโนมัติเมื่อเปิดโปรแกรม", engineStartupSub: "บันทึกทันทีที่เลือก ไม่ต้องกด “{0}”",
    engineStartupDefault: "เอนจินเริ่มต้น", engineStartupLast: "เอนจินครั้งล่าสุด", engineStartupEmpty: "ไม่โหลด", engineStartupManual: "เลือกเอง",
    engineGroupCommand: "โปรแกรมและคำสั่ง", engineGroupLoad: "การโหลด", engineGripHint: "ลากเพื่อจัดลำดับ หรือกด {0}+↑ / {0}+↓ เพื่อย้ายเอนจินที่เลือก",
    engineListUnsaved: "“{0}” มีการเปลี่ยนแปลงที่ยังไม่ได้บันทึก", engineListDiscard: "ละทิ้งการเปลี่ยนแปลง", engineListSave: "บันทึกการเปลี่ยนแปลง", engineListClosePrompt: "“{0}” มีการเปลี่ยนแปลงที่ยังไม่ได้บันทึก บันทึกก่อนปิดหรือไม่",
    engineListElsewhere: "มีการแก้ไขจากที่อื่นแล้ว", engineListUnsavedElsewhere: "“{0}” มีการเปลี่ยนแปลงที่ยังไม่ได้บันทึก และมีการแก้ไขจากที่อื่นด้วย: {1} “บันทึกการเปลี่ยนแปลง” จะใช้ค่าที่นี่ ส่วน “ละทิ้งการเปลี่ยนแปลง” จะใช้ค่าจากที่อื่น",
    engineModelRow: "โมเดล ({0})", engineConfigRow: "ไฟล์กำหนดค่า ({0})", engineChangeFile: "เปลี่ยน…",
    commandFileMissing: "ไม่พบตัวเลือกนี้ในคำสั่ง จึงไม่ได้เปลี่ยนแปลง", commandFileUnquotable: "พาธที่เลือกมีทั้งอัญประกาศเดี่ยวและอัญประกาศคู่ ซึ่งใส่ในคำสั่งไม่ได้ จึงไม่ได้เปลี่ยนแปลง โปรดเลือกไฟล์จากโฟลเดอร์อื่น",
  },
});

/** A command that runs elsewhere: over `ssh`, or at an address (远程算力). */
function remoteCommand(command: string): boolean {
  return /(?:^|\s)ssh\s|:\/\//i.test(command);
}

/** An entry's tags: 默认, 预加载, 远程. */
function tags(entry: EngineProfile): HTMLElement[] {
  return ([[entry.isDefault, t("MoreEngines.column7"), "default"], [entry.preload, t("MoreEngines.column3"), ""], [!!entry.ssh || remoteCommand(entry.command), product("engineRemote"), ""]] as const)
    .filter(([on]) => on)
    .map(([, text, tone]) => {
      const tag = document.createElement("span");
      tag.className = `setup-tag ${tone}`.trim();
      tag.textContent = text;
      return tag;
    });
}

/** A weight file as the list names it: its network and training steps
 *  (kata1-b18c384nbt-s9996604416-d4316597426.bin.gz → b18c384nbt s9997M; g170 networks keep
 *  g170), or the file's name without its extension when it names no network. */
function weightShort(path: string): string {
  const stem = path.split(/[\\/]/).at(-1)!.replace(/\.(?:bin|txt)\.gz$|\.gz$|\.bin$/i, "");
  const parts = stem.split("-");
  const net = parts.find((part) => /^b\d+c\d+/i.test(part));
  if (!net) return stem;
  const steps = parts.find((part) => /^s\d+M?$/.test(part));
  const millions = !steps ? "" : steps.endsWith("M") ? steps : `s${Math.round(Number(steps.slice(1)) / 1e6)}M`;
  return [parts[0] === "g170" ? "g170" : "", net, millions].filter(Boolean).join(" ");
}

/** An entry's summary line: for a KataGo engine on this computer (`files`, as the core reads its
 *  command) the engine package that holds its program, or the program's folder and name, then its
 *  weights; for any other engine its command line. */
function summary(entry: EngineProfile, files: KataGoFiles | null | undefined): { text: string; command: boolean } {
  if (!files) return { text: entry.command, command: true };
  const program = files.program.path;
  const r = resourceView();
  const installed = r?.inventory.packages.find((p) => p.executable === program);
  const asset = installed && r?.packages.find((a) => a.id === installed.receipt.assetId);
  const name = installed?.receipt.experimentalBackend ? backendLabel(installed.receipt.experimentalBackend) : asset ? packageTitle(asset, r!.packages) : null;
  const parts = program.split(/([\\/])/);
  const where = name ?? parts.slice(-3).join("");
  return { text: files.model ? `${where} · ${weightShort(files.model.path)}` : where, command: false };
}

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
  title.id = "engine-list-title";
  title.textContent = t("AutoSetup.navEngineList");

  // ---- 程序启动时自动加载: which entry the app loads as it starts. A setting of the whole catalog,
  // over the list; saved once chosen, apart from the selected entry's draft.
  const startupChoice = segmented<EngineStartup>("engine-startup", [
    ["Default", product("engineStartupDefault")], ["Last", product("engineStartupLast")], ["Empty", product("engineStartupEmpty")], ["Manual", product("engineStartupManual")],
  ], startup);
  for (const radio of startupChoice.inputs) {
    radio.dataset.key = `engine.startup.${radio.value}`;
    radio.addEventListener("change", (event) => { event.stopPropagation(); if (radio.checked) void chooseStartup(radio.value as EngineStartup); });
  }
  const startupRow = row(element, product("engineStartup"), product("engineStartupSub", product("engineListSave")), startupChoice.el);
  startupRow.classList.add("engine-list-startup");

  // ---- the catalog beside the selected entry: 新增, 复制, 删除 over the entries
  const add = button(t("MoreEngines.add"), () => void addEngine());
  const copy = button(product("engineCopy"), () => void copyEngine());
  const remove = button(t("MoreEngines.delete"), () => void removeEngine());
  remove.classList.add("danger");
  add.dataset.key = "engine.add"; copy.dataset.key = "engine.copy"; remove.dataset.key = "engine.delete";
  const toolbar = document.createElement("div");
  toolbar.className = "engine-list-toolbar";
  toolbar.append(add, copy, remove);

  // The entries: one Tab stop, the selected entry (DESIGN.md Tables). ↑/↓, Home/End choose an
  // entry; Alt+↑/↓ (Option on macOS) move the chosen one, as dragging its grip does.
  const list = document.createElement("div");
  list.className = "engine-list-items"; list.dataset.key = "engine.items";
  list.setAttribute("role", "listbox"); list.setAttribute("aria-labelledby", title.id);
  list.addEventListener("keydown", (event) => {
    const last = engines.length - 1;
    if (last < 0 || event.ctrlKey || event.metaKey || event.shiftKey) return;
    if (event.altKey) {
      const by = ({ ArrowUp: -1, ArrowDown: 1 } as Record<string, number>)[event.key];
      if (by !== undefined && selected >= 0) { event.preventDefault(); void moveEntry(selected, selected + by); }
      return;
    }
    const target = ({ ArrowUp: Math.max(0, selected - 1), ArrowDown: Math.min(last, selected + 1), Home: 0, End: last } as Record<string, number>)[event.key];
    if (target !== undefined) { event.preventDefault(); void select(target); }
    else if ((event.key === "Enter" || event.key === " ") && event.target instanceof HTMLElement && event.target.dataset.index) { event.preventDefault(); void select(Number(event.target.dataset.index)); }
  });
  const side = document.createElement("div");
  side.className = "engine-list-side";
  side.append(toolbar, list);

  // ---- the selected entry: its name and tags, then 程序与命令行 (名称, 权重, 配置, 命令行, 初始命令,
  // 按引擎设置线程), 棋盘, 加载 and 远程
  const fields = document.createElement("div");
  fields.className = "engine-list-detail"; fields.dataset.key = "engine.detail";
  const head = document.createElement("div"); head.className = "engine-list-head";
  const headName = document.createElement("h3"); headName.dataset.key = "engine.selectedName";
  const headTags = document.createElement("span"); headTags.className = "engine-list-tags";
  head.append(headName, headTags);
  fields.append(head);
  groupTitle(fields, product("engineGroupCommand"));
  const name = input(""); name.dataset.key = "engine.name";
  // 名称 on the line under the row's name, the whole width, as 初始命令.
  const nameRow = row(fields, caption(t("MoreEngines.lblName")), "", name);
  nameRow.classList.add("engine-list-wide");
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
  commandRow.before(...fileRows.map((item) => item.row));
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

  // ---- 棋盘: 棋盘大小 (its name and both fields on one line), 贴目
  groupTitle(fields, product("engineBoard"));
  const width = input(19, "number"); width.min = "2"; width.max = "52";
  const height = input(19, "number"); height.min = "2"; height.max = "52";
  const komi = input(7.5, "number"); komi.step = "0.5";
  width.setAttribute("aria-label", `${product("engineBoardSize")} ${t("MoreEngines.lblWidth")}`);
  height.setAttribute("aria-label", `${product("engineBoardSize")} ${t("MoreEngines.lblHeight")}`);
  width.dataset.key = "engine.width"; height.dataset.key = "engine.height"; komi.dataset.key = "engine.komi";
  const boardRow = row(fields, product("engineBoardSize"), "", namedField(t("MoreEngines.lblWidth"), stepper(width)), namedField(t("MoreEngines.lblHeight"), stepper(height)));
  boardRow.classList.add("engine-list-board"); boardRow.dataset.key = "engine.boardSize";
  const komiRow = row(fields, t("MoreEngines.lblKomi"), "", stepper(komi));

  // ---- 加载: 预加载, 默认引擎
  groupTitle(fields, product("engineGroupLoad"));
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

  const split = document.createElement("div");
  split.className = "engine-list-split";
  split.append(side, fields);
  element.append(title, startupRow, split);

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
    const remoteManaged = remoteEngine.checked || remoteCommand(command.value);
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
  /** The draft's state shows in the detail's head (its name and tags), the footer and its buttons;
   *  a mark goes once its field holds the saved value. */
  const changed = () => {
    const draft = read();
    headName.textContent = !draft ? product("engineSelectedNone") : name.value || engines[selected].name;
    headTags.replaceChildren(...(draft ? tags(draft) : []));
    const entry = engines[selected];
    for (const field of elsewhere) if (!draft || !entry || same(draft[field], entry[field])) elsewhere.delete(field);
    for (const [at, mark] of marks) mark.hidden = !FIELDS.some(([field, shown]) => shown === at && elsewhere.has(field));
    const unsaved = dirty();
    discard.disabled = saveButton.disabled = !unsaved;
    refreshEngineSettings();
  };
  element.addEventListener("input", changed);
  element.addEventListener("change", changed);

  /** What each entry's summary line says, by entry; filled in as the core reads the commands. */
  const commandFiles = new Map<string, KataGoFiles | null>();
  const filesKey = (entry: EngineProfile) => JSON.stringify([entry.command, entry.ssh ?? null]);
  let summaryLines: { entry: EngineProfile; line: HTMLElement }[] = [];
  const showSummaries = () => {
    for (const { entry, line } of summaryLines) {
      const { text, command: raw } = summary(entry, commandFiles.get(filesKey(entry)));
      line.textContent = text; line.classList.toggle("engine-list-command", raw);
    }
  };
  /** Asks the core for the files of the entries it has not read yet, then shows their summaries. */
  const readCommands = () => {
    const missing = engines.filter((entry) => !commandFiles.has(filesKey(entry)));
    if (!missing.length) return;
    for (const entry of missing) commandFiles.set(filesKey(entry), null);
    void Promise.all(missing.map(async (entry) => {
      commandFiles.set(filesKey(entry), await engineCommandFiles(entry).catch(() => null));
    })).then(showSummaries);
  };

  // 拖动排序: pressing an entry's grip and moving the pointer drags the entry at once; a line marks
  // where it lands, and letting go moves it as Alt+↑/↓ does. A press that does not move selects
  // the entry.
  const dropLine = document.createElement("div");
  dropLine.className = "engine-list-drop"; dropLine.dataset.key = "engine.dropLine"; dropLine.hidden = true;
  let drag: { from: number; to: number; item: HTMLElement; y: number; moved: boolean } | null = null;
  const dragTo = (y: number) => {
    if (!drag) return;
    if (Math.abs(y - drag.y) > 3) drag.moved = true;
    // Near the list's ends it scrolls, so an entry can go where the list does not show.
    const box = list.getBoundingClientRect();
    if (y < box.top + 12) list.scrollTop -= 12; else if (y > box.bottom - 12) list.scrollTop += 12;
    const others = [...list.querySelectorAll<HTMLElement>(".engine-list-item")].filter((item) => item !== drag!.item);
    const to = others.filter((item) => { const r = item.getBoundingClientRect(); return r.top + r.height / 2 < y; }).length;
    drag.to = to;
    const edge = to < others.length ? others[to].offsetTop : others.length ? others[others.length - 1].offsetTop + others[others.length - 1].offsetHeight : 0;
    // At the list's ends the line stays inside its frame, dots and all.
    dropLine.style.top = `${Math.min(Math.max(edge, 4), list.scrollHeight - 4)}px`;
    dropLine.hidden = !drag.moved || to === drag.from;
  };
  const endDrag = () => {
    if (!drag) return null;
    const done = drag;
    drag = null;
    done.item.classList.remove("dragging"); element.classList.remove("engine-list-dragging");
    dropLine.hidden = true;
    return done;
  };
  /** Set after a drag ends on its entry, so the click the release makes there does not select it. */
  let dropped = false;
  const gripFor = (item: HTMLElement, index: number) => {
    const grip = document.createElement("span");
    grip.className = "engine-list-grip";
    grip.title = product("engineGripHint", os === "mac" ? "Option" : "Alt");
    grip.append(icon("grip"));
    grip.addEventListener("pointerdown", (event) => {
      if (event.button !== 0 || running) return;
      event.preventDefault();
      grip.setPointerCapture(event.pointerId);
      drag = { from: index, to: index, item, y: event.clientY, moved: false };
      item.classList.add("dragging"); element.classList.add("engine-list-dragging");
    });
    grip.addEventListener("pointermove", (event) => dragTo(event.clientY));
    grip.addEventListener("pointerup", () => {
      const done = endDrag();
      if (!done?.moved) return;
      dropped = true; setTimeout(() => { dropped = false; });
      if (done.to !== done.from) void moveEntry(done.from, done.to);
    });
    grip.addEventListener("pointercancel", endDrag);
    return grip;
  };

  /** The entries: each its grip, its name (cut short with … , the whole of it in the tooltip) and
   *  tags, and under them what it runs. */
  const renderTable = () => {
    summaryLines = [];
    if (!engines.length) {
      const empty = document.createElement("p");
      empty.className = "engine-list-empty";
      empty.textContent = product("engineListEmpty", t("MoreEngines.add"));
      list.replaceChildren(empty);
      return;
    }
    const items = engines.map((engine, index) => {
      const item = document.createElement("div");
      item.className = "engine-list-item";
      item.dataset.key = `engine.row.${index}`; item.dataset.index = String(index);
      item.setAttribute("role", "option");
      item.tabIndex = index === Math.max(0, selected) ? 0 : -1;
      item.classList.toggle("selected", index === selected);
      item.setAttribute("aria-selected", String(index === selected));
      const text = document.createElement("span"); text.className = "engine-list-item-text";
      const top = document.createElement("span"); top.className = "engine-list-item-line";
      const label = document.createElement("span"); label.className = "engine-list-item-name";
      label.textContent = label.title = engine.name;
      const marks = document.createElement("span"); marks.className = "engine-list-tags"; marks.append(...tags(engine));
      top.append(label, marks);
      const line = document.createElement("span"); line.className = "engine-list-item-sum"; line.title = engine.command;
      summaryLines.push({ entry: engine, line });
      text.append(top, line);
      item.append(gripFor(item, index), text);
      item.onclick = () => { if (!dropped) void select(index); };
      return item;
    });
    list.replaceChildren(...items, dropLine);
    showSummaries();
    readCommands();
  };
  /** Fills the fields from the selected entry (or empties and disables them), discarding the draft. */
  const load = () => {
    const entry = engines[selected];
    for (const control of [name, command, initial, width, height, komi, preload.input, defaultEngine.input, remoteEngine]) control.disabled = !entry;
    for (const control of [copy, remove]) control.disabled = !entry;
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
    const item = list.children[selected] as HTMLElement | undefined;
    item?.focus(); item?.scrollIntoView({ block: "nearest" });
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
  /** Moves entry `from` to `to` (Alt+↑/↓, a drag), as Java's 上移 / 下移 did: the selected entry's
   *  draft is settled first, as for every catalog operation, then the new order is saved at once.
   *  The selection and the default mark stay with their entries. */
  const moveEntry = async (from: number, to: number) => {
    if (from < 0 || !(await settled())) return;
    const target = Math.max(0, Math.min(engines.length - 1, to));
    if (target === from || from >= engines.length) return;
    const keep = selected;
    const moved = await edit((next) => {
      const chosen = next[keep];
      next.splice(target, 0, next.splice(from, 1)[0]);
      return next.indexOf(chosen);
    });
    if (moved) (list.children[selected] as HTMLElement | undefined)?.focus();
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
      title: headName.textContent,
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
      // The selected entry's scrolling area (client coordinates): the detail beside the list, or
      // the whole page area when stacked; and whether any part scrolls sideways.
      layout: getComputedStyle(split).display === "grid" ? "split" : "stacked",
      area: (({ x, y, width, height }) => ({ x, y, w: width, h: height }))((getComputedStyle(split).display === "grid" ? fields : element.parentElement!).getBoundingClientRect()),
      // Which parts scroll sideways or hold content wider than themselves (by class); none should.
      sideways: [element.parentElement!, split, side, list, fields].filter((el) => el.scrollWidth > el.clientWidth + 1).map((el) => `${el.className} ${el.scrollWidth}>${el.clientWidth}`),
      // The detail's controls that reach past its right edge (tag, class, key, left-right).
      past: [...fields.querySelectorAll<HTMLElement>("*")].filter((el) => el.getBoundingClientRect().right > fields.getBoundingClientRect().right + 1 && el.getClientRects().length)
        .map((el) => `${el.tagName}.${el.className}[${el.dataset.key ?? ""}] ${Math.round(el.getBoundingClientRect().left)}-${Math.round(el.getBoundingClientRect().right)}`).slice(0, 12),
      // The entries as listed: name (cut short?), tags, summary (a command line?) and its tooltip.
      items: [...list.querySelectorAll<HTMLElement>(".engine-list-item")].map((item) => {
        const label = item.querySelector<HTMLElement>(".engine-list-item-name")!, line = item.querySelector<HTMLElement>(".engine-list-item-sum")!;
        return {
          name: label.textContent, nameTitle: label.title, nameCut: label.scrollWidth > label.clientWidth + 1,
          tags: [...item.querySelectorAll(".setup-tag")].map((tag) => tag.textContent),
          summary: line.textContent, command: line.classList.contains("engine-list-command"), summaryTitle: line.title,
          gripTitle: item.querySelector<HTMLElement>(".engine-list-grip")!.title,
        };
      }),
      headTags: [...headTags.children].map((tag) => tag.textContent),
      drag: drag && { from: drag.from, to: drag.to, line: !dropLine.hidden },
      // 启动方式's choices as shown, and the detail's group titles in order.
      startupChoices: startupChoice.inputs.map((radio) => radio.parentElement!.textContent),
      groups: [...fields.querySelectorAll(".ds-group-title")].map((group) => group.textContent),
    }),
  };
  /** The draft with fields changed elsewhere too: names them and what each answer keeps. */
  const conflictNote = () => product("engineListUnsavedElsewhere", engines[selected].name, new Intl.ListFormat(document.documentElement.lang || undefined, { type: "conjunction" })
    .format([...new Set(FIELDS.filter(([field]) => elsewhere.has(field)).map(([, , label]) => label))]));
  return {
    element,
    // An installed package's name in the summaries comes with the resources the view carries.
    update: (view) => { sync(view); updatePolicy(); showSummaries(); },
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
