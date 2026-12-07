// The Java import's choice to copy the engine files (javaImport.ts previewParts, so also the guide's
// 导入设置 step): the switch with what the copy takes, the copy's progress with its stop while the
// import runs, the note on a program folder that is this program's own, and what the report says
// about where each engine's files are. The core plans, copies and puts the files in place.
import { registerViewHandler, state } from "./app";
import { dispatch } from "./contract/client";
import type { ImportEngineView, ImportPreviewView, JavaEngineFiles, JavaImportCopyView } from "./contract/generated";
import { button, groupTitle, row, switchRow } from "./engine/controls";
import { product, registerProduct, t } from "./i18n";
import { tagged } from "./setup/card";
import { size } from "./setup/setupText";

/** The refusal of an import whose copy of the engine files was stopped (core IMPORT_COPY_STOPPED). */
export const IMPORT_COPY_STOPPED = "product.importCopyStopped";

registerProduct({
  ZhCn: {
    importCopyEngines: "把引擎文件复制到 LizzieYzy Next",
    importCopyEnginesSub: "从 LizzieYzy Next（Java 版）的文件夹复制这些引擎用到的引擎程序、权重和改过的配置文件，共 {0}。卸载 LizzieYzy Next（Java 版）后，这些引擎仍能使用。",
    importCopyEnginesCopied: "之前的导入已复制过这些文件，引擎将改用这些副本；卸载 LizzieYzy Next（Java 版）后仍能使用。",
    importCopying: "正在复制引擎文件",
    importCopyStop: "停止复制",
    importCopyStopping: "正在停止…",
    importCopyStopped: "已停止复制，没有导入任何设置。",
    importProgramRefused: "{0} 是 LizzieYzy Next 自己的文件夹，不作为 LizzieYzy Next（Java 版）程序文件夹使用。",
    importCopiedTitle: "从 LizzieYzy Next（Java 版）复制来的引擎",
    importCopiedNote: "不由 LizzieYzy Next 管理，可以在{0}里换成 LizzieYzy Next 的包。",
    importCopiedTag: "已复制",
    importUsesJavaTitle: "仍使用 LizzieYzy Next（Java 版）文件的引擎",
    importUsesJavaNote: "卸载 LizzieYzy Next（Java 版）或移动它的文件夹后，此引擎将无法启动。",
    importJavaAppMissing: "此引擎随 LizzieYzy Next（Java 版）安装，已随它被 LizzieYzy Next 替换。请在{0}里下载 LizzieYzy Next 的引擎包。",
  },
  ZhTw: {
    importCopyEngines: "把引擎檔案複製到 LizzieYzy Next",
    importCopyEnginesSub: "從 LizzieYzy Next（Java 版）的資料夾複製這些引擎用到的引擎、權重和改過的引擎設定，共 {0}。解除安裝 LizzieYzy Next（Java 版）後，這些引擎仍能使用。",
    importCopyEnginesCopied: "先前的匯入已複製過這些檔案，引擎將改用這些副本；解除安裝 LizzieYzy Next（Java 版）後仍能使用。",
    importCopying: "正在複製引擎檔案",
    importCopyStop: "停止複製",
    importCopyStopping: "正在停止…",
    importCopyStopped: "已停止複製，沒有匯入任何設定。",
    importProgramRefused: "{0} 是 LizzieYzy Next 自己的資料夾，不作為 LizzieYzy Next（Java 版）程式資料夾使用。",
    importCopiedTitle: "從 LizzieYzy Next（Java 版）複製來的引擎",
    importCopiedNote: "不由 LizzieYzy Next 管理，可以在{0}裡換成 LizzieYzy Next 的套件。",
    importCopiedTag: "已複製",
    importUsesJavaTitle: "仍使用 LizzieYzy Next（Java 版）檔案的引擎",
    importUsesJavaNote: "解除安裝 LizzieYzy Next（Java 版）或移動它的資料夾後，此引擎將無法啟動。",
    importJavaAppMissing: "此引擎隨 LizzieYzy Next（Java 版）安裝，已隨它被 LizzieYzy Next 取代。請在{0}裡下載 LizzieYzy Next 的引擎套件。",
  },
  EnUs: {
    importCopyEngines: "Copy the engine files into LizzieYzy Next",
    importCopyEnginesSub: "Copies the engines, weights and changed engine configs these engines use from the LizzieYzy Next (Java) folders ({0}). The engines then keep working after LizzieYzy Next (Java) is uninstalled.",
    importCopyEnginesCopied: "An earlier import copied these files. The engines use those copies and keep working after LizzieYzy Next (Java) is uninstalled.",
    importCopying: "Copying engine files",
    importCopyStop: "Stop copying",
    importCopyStopping: "Stopping…",
    importCopyStopped: "Copying stopped. Nothing was imported.",
    importProgramRefused: "{0} is the folder of LizzieYzy Next itself, so it is not used as the LizzieYzy Next (Java) program folder.",
    importCopiedTitle: "Engines copied from LizzieYzy Next (Java)",
    importCopiedNote: "Not managed by LizzieYzy Next. You can replace it with a LizzieYzy Next package in {0}.",
    importCopiedTag: "Copied",
    importUsesJavaTitle: "Engines that still use LizzieYzy Next (Java) files",
    importUsesJavaNote: "Stops working when LizzieYzy Next (Java) is uninstalled or its folder is moved.",
    importJavaAppMissing: "This engine came with LizzieYzy Next (Java), which LizzieYzy Next has replaced. Download a LizzieYzy Next engine package in {0}.",
  },
  JaJp: {
    importCopyEngines: "エンジンファイルを LizzieYzy Next にコピー",
    importCopyEnginesSub: "LizzieYzy Next（Java 版）のフォルダーから、これらのエンジンが使うエンジン、ウェイト、変更したエンジン設定をコピーします（{0}）。LizzieYzy Next（Java 版）をアンインストールしても、これらのエンジンを使えます。",
    importCopyEnginesCopied: "以前のインポートでこれらのファイルをコピー済みです。エンジンはそのコピーを使い、LizzieYzy Next（Java 版）をアンインストールしても使えます。",
    importCopying: "エンジンファイルをコピー中",
    importCopyStop: "コピーを停止",
    importCopyStopping: "停止中…",
    importCopyStopped: "コピーを停止しました。何もインポートしていません。",
    importProgramRefused: "{0} は LizzieYzy Next 自身のフォルダーのため、LizzieYzy Next（Java 版）のプログラムフォルダーとしては使いません。",
    importCopiedTitle: "LizzieYzy Next（Java 版）からコピーしたエンジン",
    importCopiedNote: "LizzieYzy Next では管理しません。{0} で LizzieYzy Next のパッケージに置き換えられます。",
    importCopiedTag: "コピー済み",
    importUsesJavaTitle: "LizzieYzy Next（Java 版）のファイルを使うエンジン",
    importUsesJavaNote: "LizzieYzy Next（Java 版）をアンインストールするかフォルダーを移動すると、このエンジンは起動できなくなります。",
    importJavaAppMissing: "このエンジンは LizzieYzy Next（Java 版）に付属していましたが、LizzieYzy Next に置き換えられました。{0} で LizzieYzy Next のエンジンパッケージをダウンロードしてください。",
  },
  KoKr: {
    importCopyEngines: "엔진 파일을 LizzieYzy Next로 복사",
    importCopyEnginesSub: "LizzieYzy Next(Java 판) 폴더에서 이 엔진들이 쓰는 엔진, 가중치, 변경한 엔진 설정을 복사합니다({0}). LizzieYzy Next(Java 판)를 제거해도 이 엔진들을 계속 쓸 수 있습니다.",
    importCopyEnginesCopied: "이전 가져오기에서 이 파일들을 이미 복사했습니다. 엔진은 그 사본을 쓰며 LizzieYzy Next(Java 판)를 제거해도 쓸 수 있습니다.",
    importCopying: "엔진 파일 복사 중",
    importCopyStop: "복사 중지",
    importCopyStopping: "중지하는 중…",
    importCopyStopped: "복사를 중지했습니다. 아무것도 가져오지 않았습니다.",
    importProgramRefused: "{0}은(는) LizzieYzy Next 자체의 폴더이므로 LizzieYzy Next(Java 판) 프로그램 폴더로 쓰지 않습니다.",
    importCopiedTitle: "LizzieYzy Next(Java 판)에서 복사한 엔진",
    importCopiedNote: "LizzieYzy Next가 관리하지 않습니다. {0}에서 LizzieYzy Next 패키지로 바꿀 수 있습니다.",
    importCopiedTag: "복사됨",
    importUsesJavaTitle: "아직 LizzieYzy Next(Java 판) 파일을 쓰는 엔진",
    importUsesJavaNote: "LizzieYzy Next(Java 판)를 제거하거나 폴더를 옮기면 이 엔진을 시작할 수 없습니다.",
    importJavaAppMissing: "이 엔진은 LizzieYzy Next(Java 판)와 함께 설치되었는데, LizzieYzy Next로 교체되면서 없어졌습니다. {0}에서 LizzieYzy Next 엔진 패키지를 내려받으세요.",
  },
  ThTh: {
    importCopyEngines: "คัดลอกไฟล์เอนจินมาไว้ใน LizzieYzy Next",
    importCopyEnginesSub: "คัดลอกเอนจิน โมเดล และการตั้งค่าเอนจินที่แก้ไขแล้วที่เอนจินเหล่านี้ใช้ จากโฟลเดอร์ของ LizzieYzy Next (เวอร์ชัน Java) ({0}) เอนจินจะยังใช้งานได้แม้ถอนการติดตั้ง LizzieYzy Next (เวอร์ชัน Java)",
    importCopyEnginesCopied: "การนำเข้าครั้งก่อนคัดลอกไฟล์เหล่านี้ไว้แล้ว เอนจินจะใช้สำเนาเหล่านั้นและยังใช้งานได้แม้ถอนการติดตั้ง LizzieYzy Next (เวอร์ชัน Java)",
    importCopying: "กำลังคัดลอกไฟล์เอนจิน",
    importCopyStop: "หยุดคัดลอก",
    importCopyStopping: "กำลังหยุด…",
    importCopyStopped: "หยุดคัดลอกแล้ว ยังไม่ได้นำเข้าสิ่งใด",
    importProgramRefused: "{0} เป็นโฟลเดอร์ของ LizzieYzy Next เอง จึงไม่ใช้เป็นโฟลเดอร์โปรแกรมของ LizzieYzy Next (เวอร์ชัน Java)",
    importCopiedTitle: "เอนจินที่คัดลอกมาจาก LizzieYzy Next (เวอร์ชัน Java)",
    importCopiedNote: "LizzieYzy Next ไม่ได้จัดการเอนจินนี้ เปลี่ยนเป็นแพ็กเกจของ LizzieYzy Next ได้ใน {0}",
    importCopiedTag: "คัดลอกแล้ว",
    importUsesJavaTitle: "เอนจินที่ยังใช้ไฟล์ของ LizzieYzy Next (เวอร์ชัน Java)",
    importUsesJavaNote: "เอนจินนี้จะเริ่มไม่ได้เมื่อถอนการติดตั้ง LizzieYzy Next (เวอร์ชัน Java) หรือย้ายโฟลเดอร์ของมัน",
    importJavaAppMissing: "เอนจินนี้มากับ LizzieYzy Next (เวอร์ชัน Java) ซึ่ง LizzieYzy Next ได้แทนที่แล้ว ดาวน์โหลดแพ็กเกจเอนจินของ LizzieYzy Next ได้ใน {0}",
  },
});

/** Where 引擎包 is: 引擎设置 > 引擎包. */
function packagesPage(): string {
  return `${t("Menu.engineSettings")} > ${t("AutoSetup.navPackages")}`;
}

/** The switch to copy the engine files, with what the copy takes; none when no engine uses files
 *  in the Java folders. Off by default. */
export function copyChoice(host: HTMLElement, p: ImportPreviewView): HTMLInputElement | null {
  if (p.engine_copy_bytes == null) return null;
  const sub = p.engine_copy_bytes > 0 ? product("importCopyEnginesSub", size(p.engine_copy_bytes)) : product("importCopyEnginesCopied");
  const box = switchRow(host, product("importCopyEngines"), sub, false).input;
  box.dataset.key = "import-copy-engines";
  return box;
}

/** The program folder the user gave that is this program's own, under the program folder row. */
export function refusedProgramNote(host: HTMLElement, p: ImportPreviewView): void {
  if (!p.program_dir_refused) return;
  const note = document.createElement("p");
  note.className = "java-import-note";
  note.dataset.key = "import-program-refused";
  note.textContent = product("importProgramRefused", p.program_dir_refused);
  host.append(note);
}

/** What the problems cell adds after a missing file of LizzieYzy Next (Java)'s replaced app. */
export function javaAppMissingText(): string {
  return product("importJavaAppMissing", packagesPage());
}

/** Runs `apply` with the copy's progress at the end of `host`: the amount over a 4px bar, and
 *  停止复制, until it ends. A stopped copy leaves a status line saying nothing was imported. */
export async function withCopyProgress<T>(host: HTMLElement, apply: () => Promise<T | "stopped">): Promise<T | null> {
  host.querySelector(".java-import-copy-status")?.remove();
  const block = document.createElement("div");
  block.className = "java-import-progress";
  block.dataset.key = "import-copy-progress";
  const text = document.createElement("div");
  text.className = "setup-progress-text";
  const name = document.createElement("strong");
  const amount = document.createElement("span");
  amount.className = "setup-progress-amount";
  text.append(name, amount);
  const bar = document.createElement("span");
  bar.className = "setup-progress-bar";
  bar.setAttribute("role", "progressbar");
  const fill = document.createElement("span");
  bar.append(fill);
  const line = document.createElement("div");
  line.append(text, bar);
  const stop = button(product("importCopyStop"), () => {
    stop.disabled = true;
    void dispatch({ type: "CancelJavaImportCopy" }, null);
  });
  stop.dataset.key = "import-copy-stop";
  block.append(line, stop);
  const draw = (copy: JavaImportCopyView | null) => {
    const fraction = copy && copy.total ? Math.min(1, copy.bytes / copy.total) : 0;
    name.textContent = copy?.cancelling ? product("importCopyStopping") : product("importCopying");
    amount.textContent = copy ? `${size(copy.bytes)} / ${size(copy.total)} · ${Math.floor(fraction * 100)}%` : "";
    fill.style.width = `${fraction * 100}%`;
    bar.setAttribute("aria-label", name.textContent);
    bar.setAttribute("aria-valuenow", String(Math.floor(fraction * 100)));
    if (copy?.cancelling) {
      stop.disabled = true;
      stop.title = product("importCopyStopping");
    }
  };
  draw(state.view?.java_import.copy ?? null);
  // Above the dialog's footer, which stays last.
  const foot = host.querySelector(":scope > .ds-footer");
  host.insertBefore(block, foot);
  block.scrollIntoView({ block: "nearest" });
  const end = registerViewHandler((view) => draw(view.java_import.copy));
  try {
    const result = await apply();
    if (result !== "stopped") return result;
    const status = document.createElement("p");
    status.className = "java-import-copy-status java-import-note";
    status.setAttribute("role", "status");
    status.textContent = product("importCopyStopped");
    host.insertBefore(status, foot);
    return null;
  } finally {
    end();
    block.remove();
  }
}

/** The report's word on the engines' files: the copied engines are not managed here and can be
 *  replaced by a package of this program; without the copy, the engines (and the customized
 *  精析 command) that still use files in the Java folders are named. */
export function engineFilesReport(host: HTMLElement, engines: ImportEngineView[], analysis: JavaEngineFiles): void {
  const imported = engines.filter((e) => e.status === "Imported");
  const copied = imported.filter((e) => e.java_files === "Copied");
  const uses = imported.filter((e) => e.java_files === "InJavaFolders");
  if (copied.length || analysis === "Copied") {
    groupTitle(host, product("importCopiedTitle"));
    const copiedRow = (title: string) => {
      const tag = tagged(document.createElement("span"), "neutral");
      tag.textContent = product("importCopiedTag");
      row(host, title, product("importCopiedNote", packagesPage()), tag);
    };
    for (const e of copied) copiedRow(product("attnEngine", e.name));
    if (analysis === "Copied") copiedRow(t("Menu.flashAnalyzeSettings"));
  }
  if (uses.length || analysis === "InJavaFolders") {
    groupTitle(host, product("importUsesJavaTitle"));
    for (const e of uses) row(host, product("attnEngine", e.name), product("importUsesJavaNote"));
    if (analysis === "InJavaFolders") row(host, t("Menu.flashAnalyzeSettings"), product("importUsesJavaNote"));
  }
}
