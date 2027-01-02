// The text a failed command shows. An ApiError's message is one of:
// - display text (shown as it is);
// - an interface text key (`Fox.conflict`, `product.settingsSaveFailed`);
// - a key, a line break, then detail: `"<key>\n<detail>"`. The detail (the operating system's
//   reason for a settings-file write, see `SETTINGS_SAVE_FAILED` in the core's `workbench.rs`)
//   is shown on its own line under the translated text.
// The core also passes such a message on as the detail of a view outcome (a benchmark result, a
// 搜索线程 save, a HumanSL start); those go through `messageText`.
// Every key is written out so the Java string extractor keeps it.
import { isApiError } from "./contract/client";
import { diagnosisText, nvidiaRuntimeMissingText } from "./engine/diagnosis";
import { product, registerProduct, t } from "./i18n";
import { passwordRefusal } from "./javaImportCopy";

registerProduct({
  ZhCn: {
    settingsSaveFailed: "设置未能保存。请解决下面列出的问题（例如确认设置文件夹可以写入），然后重试。",
    settingsFileKept: "本次运行不会保存设置：程序启动时未能使用设置文件，为保留您原有的设置，该文件保持不变。请解决下面列出的问题，然后重新启动程序。",
    windowStateSaveFailed: "窗口位置和面板大小未能保存。请解决下面列出的问题（例如确认设置文件夹可以写入）；下次更改时会再次保存。",
    windowStateResetFailed: "未能重置界面位置。请解决下面列出的问题（例如确认设置文件夹可以写入），然后重试。",
    stoneSoundSaveFailed: "落子声未能保存：下面这个文件已无法读取，或不是 WAV、MP3 文件。请重新选择文件或恢复默认，然后再保存。",
    byoyomiSoundSaveFailed: "读秒声未能保存：下面这个文件已无法读取，或不是 WAV、MP3 文件。请重新选择文件或恢复默认，然后再保存。",
    folderUnavailable: "引擎与棋谱文件夹现在无法使用。请接上它所在的磁盘，或到「引擎设置」的「存放位置」页处理。",
    folderSwitching: "正在更换引擎与棋谱文件夹的存放位置，请等它完成。",
  },
  ZhTw: {
    settingsSaveFailed: "設定未能儲存。請解決下面列出的問題（例如確認設定資料夾可以寫入），然後重試。",
    settingsFileKept: "本次執行不會儲存設定：程式啟動時未能使用設定檔，為保留您原有的設定，該檔案保持不變。請解決下面列出的問題，然後重新啟動程式。",
    windowStateSaveFailed: "視窗位置和面板大小未能儲存。請解決下面列出的問題（例如確認設定資料夾可以寫入）；下次變更時會再次儲存。",
    windowStateResetFailed: "未能重置介面位置。請解決下面列出的問題（例如確認設定資料夾可以寫入），然後重試。",
    stoneSoundSaveFailed: "落子聲未能儲存：下面這個檔案已無法讀取，或不是 WAV、MP3 檔案。請重新選擇檔案或恢復預設，然後再儲存。",
    byoyomiSoundSaveFailed: "讀秒聲未能儲存：下面這個檔案已無法讀取，或不是 WAV、MP3 檔案。請重新選擇檔案或恢復預設，然後再儲存。",
    folderUnavailable: "引擎與棋譜資料夾目前無法使用。請接上它所在的磁碟，或到「引擎設定」的「存放位置」頁處理。",
    folderSwitching: "正在更換引擎與棋譜資料夾的存放位置，請等它完成。",
  },
  EnUs: {
    settingsSaveFailed: "Settings could not be saved. Fix the problem below (for example, make sure the settings folder can be written to), then try again.",
    settingsFileKept: "Settings are not saved in this session: the settings file could not be used when the program started, so it is left unchanged to keep your settings. Fix the problem below, then restart the program.",
    windowStateSaveFailed: "Window positions and panel sizes could not be saved. Fix the problem below (for example, make sure the settings folder can be written to); they are saved again the next time they change.",
    windowStateResetFailed: "The window positions could not be reset. Fix the problem below (for example, make sure the settings folder can be written to), then try again.",
    stoneSoundSaveFailed: "The stone sounds could not be saved: the file below can no longer be read or is not a WAV or MP3 file. Choose the file again or reset the sound, then save.",
    byoyomiSoundSaveFailed: "The byoyomi sounds could not be saved: the file below can no longer be read or is not a WAV or MP3 file. Choose the file again or reset the sound, then save.",
    folderUnavailable: "The engines and games folder is unavailable. Connect the disk it is on, or open the Location page of Engine settings.",
    folderSwitching: "The location of the engines and games folder is being changed. Wait until that is done.",
  },
  JaJp: {
    settingsSaveFailed: "設定を保存できませんでした。下記の問題を解決してから（例: 設定フォルダーに書き込めるか確認）、もう一度お試しください。",
    settingsFileKept: "今回の実行中は設定を保存しません。起動時に設定ファイルを使用できなかったため、元の設定を守るためにファイルはそのまま残しています。下記の問題を解決してから、プログラムを再起動してください。",
    windowStateSaveFailed: "ウィンドウの位置とパネルのサイズを保存できませんでした。下記の問題を解決してください（例: 設定フォルダーに書き込めるか確認）。次に変更したときに改めて保存します。",
    windowStateResetFailed: "フレームの位置をリセットできませんでした。下記の問題を解決してから（例: 設定フォルダーに書き込めるか確認）、もう一度お試しください。",
    stoneSoundSaveFailed: "着手音を保存できませんでした。下記のファイルを読み込めないか、WAV・MP3 ファイルではありません。ファイルを選び直すか既定に戻してから、もう一度保存してください。",
    byoyomiSoundSaveFailed: "秒読み音を保存できませんでした。下記のファイルを読み込めないか、WAV・MP3 ファイルではありません。ファイルを選び直すか既定に戻してから、もう一度保存してください。",
    folderUnavailable: "エンジンと棋譜のフォルダーを使用できません。そのディスクを接続するか、「エンジン設定」の「保存場所」を開いてください。",
    folderSwitching: "エンジンと棋譜のフォルダーの保存場所を変更しています。完了するまでお待ちください。",
  },
  KoKr: {
    settingsSaveFailed: "설정을 저장하지 못했습니다. 아래 문제를 해결한 뒤(예: 설정 폴더에 쓸 수 있는지 확인) 다시 시도하세요.",
    settingsFileKept: "이번 실행에서는 설정을 저장하지 않습니다. 프로그램 시작 시 설정 파일을 사용할 수 없어 기존 설정을 보존하도록 파일을 그대로 두었습니다. 아래 문제를 해결한 뒤 프로그램을 다시 시작하세요.",
    windowStateSaveFailed: "창 위치와 패널 크기를 저장하지 못했습니다. 아래 문제를 해결하세요(예: 설정 폴더에 쓸 수 있는지 확인). 다음에 변경할 때 다시 저장합니다.",
    windowStateResetFailed: "창 위치를 초기화하지 못했습니다. 아래 문제를 해결한 뒤(예: 설정 폴더에 쓸 수 있는지 확인) 다시 시도하세요.",
    stoneSoundSaveFailed: "착수 소리를 저장하지 못했습니다. 아래 파일을 읽을 수 없거나 WAV·MP3 파일이 아닙니다. 파일을 다시 선택하거나 기본값으로 되돌린 뒤 다시 저장하세요.",
    byoyomiSoundSaveFailed: "초읽기 소리를 저장하지 못했습니다. 아래 파일을 읽을 수 없거나 WAV·MP3 파일이 아닙니다. 파일을 다시 선택하거나 기본값으로 되돌린 뒤 다시 저장하세요.",
    folderUnavailable: "엔진과 기보 폴더를 사용할 수 없습니다. 폴더가 있는 디스크를 연결하거나 엔진 설정의 저장 위치를 여세요.",
    folderSwitching: "엔진과 기보 폴더의 저장 위치를 변경하고 있습니다. 완료될 때까지 기다리세요.",
  },
  ThTh: {
    settingsSaveFailed: "บันทึกการตั้งค่าไม่ได้ โปรดแก้ไขปัญหาด้านล่าง (เช่น ตรวจสอบว่าโฟลเดอร์การตั้งค่าเขียนได้) แล้วลองอีกครั้ง",
    settingsFileKept: "รอบการทำงานนี้จะไม่บันทึกการตั้งค่า เนื่องจากใช้ไฟล์การตั้งค่าไม่ได้ตอนเริ่มโปรแกรม จึงคงไฟล์ไว้ตามเดิมเพื่อรักษาการตั้งค่าของคุณ โปรดแก้ไขปัญหาด้านล่าง แล้วเริ่มโปรแกรมใหม่",
    windowStateSaveFailed: "บันทึกตำแหน่งหน้าต่างและขนาดแผงไม่ได้ โปรดแก้ไขปัญหาด้านล่าง (เช่น ตรวจสอบว่าโฟลเดอร์การตั้งค่าเขียนได้) ระบบจะบันทึกอีกครั้งเมื่อมีการเปลี่ยนแปลงครั้งถัดไป",
    windowStateResetFailed: "รีเซ็ตตำแหน่งเฟรมไม่ได้ โปรดแก้ไขปัญหาด้านล่าง (เช่น ตรวจสอบว่าโฟลเดอร์การตั้งค่าเขียนได้) แล้วลองอีกครั้ง",
    stoneSoundSaveFailed: "บันทึกเสียงวางหมากไม่ได้ ไฟล์ด้านล่างอ่านไม่ได้แล้วหรือไม่ใช่ไฟล์ WAV หรือ MP3 โปรดเลือกไฟล์ใหม่หรือคืนค่าเริ่มต้น แล้วบันทึกอีกครั้ง",
    byoyomiSoundSaveFailed: "บันทึกเสียงเบียโยมิไม่ได้ ไฟล์ด้านล่างอ่านไม่ได้แล้วหรือไม่ใช่ไฟล์ WAV หรือ MP3 โปรดเลือกไฟล์ใหม่หรือคืนค่าเริ่มต้น แล้วบันทึกอีกครั้ง",
    folderUnavailable: "ใช้โฟลเดอร์เอนจินและบันทึกเกมไม่ได้ โปรดเชื่อมต่อดิสก์ที่เก็บโฟลเดอร์ หรือเปิดหน้าตำแหน่งจัดเก็บในการตั้งค่าเอนจิน",
    folderSwitching: "กำลังเปลี่ยนตำแหน่งของโฟลเดอร์เอนจินและบันทึกเกม โปรดรอให้เสร็จก่อน",
  },
});

/** The message of `e` for a dialog or status line (see `messageText`). */
export function errorText(e: unknown, other?: (message: string) => string): string {
  return isApiError(e) ? messageText(e.message, other) : String(e);
}

/** The text of an ApiError message. A message that is no known key goes through `other` (a
 *  feature's own key map, e.g. `tuningText`), which by default shows it as it is. */
export function messageText(message: string, other: (message: string) => string = (text) => text): string {
  const texts: Record<string, string> = {
    // Settings-file writes (with the cause as detail).
    "product.settingsSaveFailed": product("settingsSaveFailed"),
    "product.settingsFileKept": product("settingsFileKept"),
    "product.jei_reopen": product("jei_reopen"),
    "product.windowStateSaveFailed": product("windowStateSaveFailed"),
    "product.windowStateResetFailed": product("windowStateResetFailed"),
    // 落子声 / 读秒声: a file chosen in 综合设置 that could not be kept when it was saved (the path as detail).
    "product.stoneSoundSaveFailed": product("stoneSoundSaveFailed"),
    "product.byoyomiSoundSaveFailed": product("byoyomiSoundSaveFailed"),
    // The 引擎与棋谱文件夹 cannot be used or is changing its place (its path as detail).
    "product.folderUnavailable": product("folderUnavailable"),
    "product.folderSwitching": product("folderSwitching"),
    "product.jei_store": product("jei_store"),
    "product.jei_restore": product("jei_restore"),
    "product.importStale": product("importStale"),
    // Engine and board commands while Fox direct connection, a whole-game analysis, Web 试下,
    // a ReadBoard GMA lease or 跑谱贡献 holds the engine.
    "Fox.conflict": t("Fox.conflict"),
    "WholeGameAnalysis.conflict.analysis": t("WholeGameAnalysis.conflict.analysis"),
    "AnalysisSettings.reuseStatus.application_exclusive_mode": t("AnalysisSettings.reuseStatus.application_exclusive_mode"),
    "AnalysisSettings.reuseStatus.existing_lease": t("AnalysisSettings.reuseStatus.existing_lease"),
    "Contribute.tips.contributingAndStartAnotherLizzieYzy": t("Contribute.tips.contributingAndStartAnotherLizzieYzy"),
    // 引擎对战 with saved match rules that no longer parse.
    "NewEngineGameDialog.matchRulesCorrupt": t("NewEngineGameDialog.matchRulesCorrupt"),
    // A web page the system cannot open (跑谱贡献 links, KataGo downloads).
    "AutoSetup.openBrowserUnsupported": t("AutoSetup.openBrowserUnsupported"),
    // A benchmark or the GTP configuration of a packaged NVIDIA engine without its runtime, with
    // the missing files as detail.
    "product.nvidiaRuntimeMissing": nvidiaRuntimeMissingText(),
    // 继续分析 while the foreground engine is of another 引擎类别 than the record (engine/category.ts).
    "product.categoryMismatchPaused": product("categoryMismatchPaused"),
    // … or the foreground 智子 engine's weight is not for the record (智子模型不适用).
    "product.zhiziWeightMismatchPaused": product("zhiziWeightMismatchPaused"),
  };
  const cut = message.indexOf("\n");
  const key = cut < 0 ? message : message.slice(0, cut);
  if (key === "product.importCopyError") return product("importCopyError", message.slice(cut + 1));
  const refusal = passwordRefusal(message);
  if (refusal !== null) return refusal;
  // The GTP configuration of an iKataGo command without its saved password: the explanation an
  // engine start refused for it gives, with the user name (the detail) in its sentence.
  if (key === "product.ikatagoPasswordMissing" || key === "product.ikatagoUserNameMissing") {
    return diagnosisText({ type: "IkatagoPasswordMissing", user_name: cut < 0 ? null : message.slice(cut + 1) });
  }
  const text = texts[key];
  if (text === undefined) return other(message);
  return cut < 0 ? text : `${text}\n${message.slice(cut + 1)}`;
}
