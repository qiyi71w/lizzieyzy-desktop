// 引擎设置 › 引擎列表 (MoreEngines.java:151-169, 621-877): 程序启动时自动加载 over the page, then the
// catalog (新增 ▾, 复制, 删除 over its entries) on the left and the selected entry's fields in groups
// (程序与命令行, 棋盘, 加载, 远程) on the right, each side scrolling on its own; a narrow window stacks
// them. Catalog operations, moves (a grip's drag, Alt+↑/↓; a group's by its title's grip) and
// 自动加载 apply at once, as Java saves them; the selected entry's fields are a draft that the
// window's footer saves or discards, and so is an entry 从已下载资源新建 adds until it is saved.
// Choosing another entry, a catalog operation and closing the window ask about an unsaved draft
// first; the window's other pages keep it.
import { registerViewHandler, run, state } from "../app";
import { RULE_SETS, type CategoryChoice, type Command, type CommandReading, type EngineCategory, type EngineProfile, type EngineStartup, type InstalledPackage, type KataGoFiles, type NamedFile, type ResourcesView, type WorkbenchView } from "../contract/generated";
import { engineFromResources, readEngineCommand, replaceCommandFile } from "../contract/client";
import { chooseSave, confirm, formPanel, message, options } from "../dialogs";
import { product, registerProduct, t } from "../i18n";
import { activateFirst, bindMenuRows, menuKey } from "../chrome/menuKeys";
import type { SetupCard, SetupContext } from "../setup/card";
import { openEngineSettings, refreshEngineSettings, resourceView, setupBusy } from "../setup/dialog";
import { backendLabel, packageTitle } from "../setup/packages";
import { resourceText } from "../setup/setupText";
import { modelName } from "../setup/weightText";
import { onTuningChange, tuningView } from "../setup/performance";
import { configureGtp } from "./gtpConfig";
import { ikatagoPasswordHint, scanChooserText, scanEngine, settleIkatagoPassword } from "./scan";
import { tuningText } from "./tuningText";
import { stepper } from "../design/stepper";
import { icon } from "../design/icons";
import { os } from "../design/theme";
import { button, footer, groupTitle, input, primaryButton, row, segmented, switchRow } from "./controls";
import { aboutRemoteButton, namedField, RemoteFields } from "./remote";
import { categoryName, categoryNote, ENGINE_CATEGORIES, entryCategory } from "./category";
import { boardFor, categoryMode, type CategoryMode, chosenCategory, movedGroup } from "./gameCategory";

registerProduct({
  ZhCn: {
    engineCopy: "复制", engineCopyName: "{0} 副本", engineSelectedNone: "所选引擎",
    engineListEmpty: "还没有引擎，点「{0}」添加。", engineBoard: "棋盘", engineBoardSize: "棋盘大小", enginePreloadSub: "程序启动时在后台一起启动这个引擎",
    engineNewGameKomi: "新局贴目", engineKomiFollow: "跟随规则", engineKomiFixed: "固定值", engineKomiFollowSub: "按所选典型规则：{0}", engineKomiFollowNone: "没有选中典型规则，新局用 {0}", engineKomiFixedSub: "新局总用这个贴目，不随规则变化",
    engineRemote: "远程", engineSsh: "远程引擎（SSH）", engineSshSub: "通过 SSH 在另一台电脑上运行引擎",
    engineChooserSearch: "搜索名称或命令行", engineChooserNoMatch: "没有匹配的引擎",
    engineStartup: "程序启动时自动加载", engineStartupSub: "选择后立即保存，不受「{0}」影响",
    engineStartupDefault: "默认引擎", engineStartupLast: "上次的引擎", engineStartupEmpty: "不加载", engineStartupManual: "手动",
    engineGroupCommand: "程序与命令行", engineGroupLoad: "加载", engineGripHint: "拖动调整顺序；也可按 {0}+↑／{0}+↓ 移动所选引擎",
    engineGroupGrip: "移动「{0}」分组", engineGroupGripHint: "拖动调整分组顺序；也可按 {0}+↑／{0}+↓ 移动",
    engineListUnsaved: "「{0}」有未保存的修改", engineListDiscard: "放弃修改", engineListSave: "保存修改", engineListClosePrompt: "「{0}」有未保存的修改。关闭窗口前要保存吗？",
    engineListElsewhere: "已在别处修改", engineListUnsavedElsewhere: "「{0}」有未保存的修改。别处也改了：{1}。保存修改会用这里的值，放弃修改则用别处的值。",
    engineModelRow: "权重（{0}）", engineConfigRow: "配置（{0}）", engineProgramRow: "程序",
    engineOtherFile: "其他文件…", engineDownloadedWeights: "已下载的权重", engineKnownConfigs: "已有配置", engineOtherPlace: "其他位置", engineFileNote: "{0}（{1}）",
    engineAddFromResources: "从已下载资源新建", engineAddBlank: "空白引擎",
    engineNeedsPackage: "没有已安装的引擎包，到「{0}」页下载或离线安装。", engineNeedsWeight: "没有已下载的权重，到「{0}」页下载或导入。", engineNeedsConfig: "缺少 GTP 配置（configs/gtp.cfg），到「{0}」页重新安装引擎包会补上。",
    commandFileMissing: "命令行里找不到这个参数，没有更换。", commandFileUnquotable: "所选路径同时含有单引号和双引号，命令行写不进去，没有更换。请换一个文件夹里的文件。",
  },
  ZhTw: {
    engineCopy: "複製", engineCopyName: "{0} 副本", engineSelectedNone: "所選引擎",
    engineListEmpty: "還沒有引擎，按「{0}」加入。", engineBoard: "棋盤", engineBoardSize: "棋盤大小", enginePreloadSub: "程式啟動時在背景一併啟動這個引擎",
    engineNewGameKomi: "新局貼目", engineKomiFollow: "跟隨規則", engineKomiFixed: "固定值", engineKomiFollowSub: "依所選典型規則：{0}", engineKomiFollowNone: "沒有選中典型規則，新局用 {0}", engineKomiFixedSub: "新局一律用這個貼目，不隨規則變化",
    engineRemote: "遠端", engineSsh: "遠端引擎（SSH）", engineSshSub: "透過 SSH 在另一台電腦上執行引擎",
    engineChooserSearch: "搜尋名稱或命令列", engineChooserNoMatch: "沒有符合的引擎",
    engineStartup: "程式啟動時自動載入", engineStartupSub: "選擇後立即儲存，不受「{0}」影響",
    engineStartupDefault: "預設引擎", engineStartupLast: "上次的引擎", engineStartupEmpty: "不載入", engineStartupManual: "手動",
    engineGroupCommand: "程式與命令列", engineGroupLoad: "載入", engineGripHint: "拖曳調整順序；也可按 {0}+↑／{0}+↓ 移動所選引擎",
    engineGroupGrip: "移動「{0}」分組", engineGroupGripHint: "拖曳調整分組順序；也可按 {0}+↑／{0}+↓ 移動",
    engineListUnsaved: "「{0}」有未儲存的修改", engineListDiscard: "放棄修改", engineListSave: "儲存修改", engineListClosePrompt: "「{0}」有未儲存的修改。關閉視窗前要儲存嗎？",
    engineListElsewhere: "已在別處修改", engineListUnsavedElsewhere: "「{0}」有未儲存的修改。別處也改了：{1}。儲存修改會用這裡的值，放棄修改則用別處的值。",
    engineModelRow: "權重（{0}）", engineConfigRow: "設定檔（{0}）", engineProgramRow: "程式",
    engineOtherFile: "其他檔案…", engineDownloadedWeights: "已下載的權重", engineKnownConfigs: "現有設定檔", engineOtherPlace: "其他位置", engineFileNote: "{0}（{1}）",
    engineAddFromResources: "從已下載資源建立", engineAddBlank: "空白引擎",
    engineNeedsPackage: "沒有已安裝的引擎套件，到「{0}」頁下載或離線安裝。", engineNeedsWeight: "沒有已下載的權重，到「{0}」頁下載或匯入。", engineNeedsConfig: "缺少 GTP 設定（configs/gtp.cfg），到「{0}」頁重新安裝引擎套件會補上。",
    commandFileMissing: "命令列裡找不到這個參數，沒有更換。", commandFileUnquotable: "所選路徑同時含有單引號和雙引號，命令列寫不進去，沒有更換。請改選其他資料夾裡的檔案。",
  },
  EnUs: {
    engineCopy: "Duplicate", engineCopyName: "{0} copy", engineSelectedNone: "Selected engine",
    engineListEmpty: "No engines yet. Click {0} to add one.", engineBoard: "Board", engineBoardSize: "Board size", enginePreloadSub: "Starts this engine in the background when the app starts",
    engineNewGameKomi: "New-game komi", engineKomiFollow: "Follow rules", engineKomiFixed: "Fixed", engineKomiFollowSub: "From the selected classic rules: {0}", engineKomiFollowNone: "No classic rules selected, so new games use {0}", engineKomiFixedSub: "New games always use this komi, whatever the rules",
    engineRemote: "Remote", engineSsh: "Remote engine (SSH)", engineSshSub: "Runs the engine on another computer over SSH",
    engineChooserSearch: "Search names or commands", engineChooserNoMatch: "No matching engines",
    engineStartup: "Load at startup", engineStartupSub: "Saved as soon as you choose, without {0}",
    engineStartupDefault: "Default engine", engineStartupLast: "Last engine", engineStartupEmpty: "Don't load", engineStartupManual: "Manual",
    engineGroupCommand: "Program and command", engineGroupLoad: "Loading", engineGripHint: "Drag to reorder, or press {0}+↑ / {0}+↓ to move the selected engine",
    engineGroupGrip: "Move the {0} group", engineGroupGripHint: "Drag to reorder the groups, or press {0}+↑ / {0}+↓",
    engineListUnsaved: "“{0}” has unsaved changes", engineListDiscard: "Discard changes", engineListSave: "Save changes", engineListClosePrompt: "“{0}” has unsaved changes. Save them before closing?",
    engineListElsewhere: "Changed elsewhere", engineListUnsavedElsewhere: "“{0}” has unsaved changes. Also changed elsewhere: {1}. Save changes keeps the values here; Discard changes takes the other ones.",
    engineModelRow: "Weights ({0})", engineConfigRow: "Config ({0})", engineProgramRow: "Program",
    engineOtherFile: "Other file…", engineDownloadedWeights: "Downloaded weights", engineKnownConfigs: "Existing configs", engineOtherPlace: "Elsewhere", engineFileNote: "{0} ({1})",
    engineAddFromResources: "New from downloaded files", engineAddBlank: "Blank engine",
    engineNeedsPackage: "No engine package is installed. Download one or install it offline in {0}.", engineNeedsWeight: "No weights are downloaded. Download or import some in {0}.", engineNeedsConfig: "The GTP config (configs/gtp.cfg) is missing. Reinstalling an engine package in {0} restores it.",
    commandFileMissing: "The command doesn't have this option anymore. Nothing was changed.", commandFileUnquotable: "The chosen path has both single and double quotes, which the command can't hold. Nothing was changed; choose a file in another folder.",
  },
  JaJp: {
    engineCopy: "複製", engineCopyName: "{0} のコピー", engineSelectedNone: "選択中のエンジン",
    engineListEmpty: "エンジンはまだありません。「{0}」で追加します。", engineBoard: "碁盤", engineBoardSize: "碁盤のサイズ", enginePreloadSub: "アプリの起動時にこのエンジンもバックグラウンドで起動します",
    engineNewGameKomi: "新しい対局のコミ", engineKomiFollow: "ルールに従う", engineKomiFixed: "固定", engineKomiFollowSub: "選択中のルール：{0}", engineKomiFollowNone: "ルールが選ばれていないため、新しい対局のコミは {0} です", engineKomiFixedSub: "新しい対局は、ルールにかかわらず常にこのコミを使います",
    engineRemote: "リモート", engineSsh: "リモートエンジン（SSH）", engineSshSub: "SSH で別のコンピューター上のエンジンを動かします",
    engineChooserSearch: "名前またはコマンドで検索", engineChooserNoMatch: "一致するエンジンはありません",
    engineStartup: "起動時に読み込むエンジン", engineStartupSub: "選ぶとすぐに保存されます（「{0}」は不要）",
    engineStartupDefault: "デフォルトエンジン", engineStartupLast: "前回のエンジン", engineStartupEmpty: "読み込まない", engineStartupManual: "手動",
    engineGroupCommand: "プログラムとコマンド", engineGroupLoad: "読み込み", engineGripHint: "ドラッグで並べ替えます。{0}+↑／{0}+↓ でも選択中のエンジンを移動できます",
    engineGroupGrip: "「{0}」グループを移動", engineGroupGripHint: "ドラッグでグループを並べ替えます。{0}+↑／{0}+↓ でも移動できます",
    engineListUnsaved: "「{0}」に未保存の変更があります", engineListDiscard: "変更を破棄", engineListSave: "変更を保存", engineListClosePrompt: "「{0}」に未保存の変更があります。閉じる前に保存しますか？",
    engineListElsewhere: "ほかの場所で変更済み", engineListUnsavedElsewhere: "「{0}」に未保存の変更があります。ほかの場所でも変更されています：{1}。「変更を保存」ではここの値を、「変更を破棄」ではほかの場所の値を使います。",
    engineModelRow: "ウェイト（{0}）", engineConfigRow: "設定ファイル（{0}）", engineProgramRow: "プログラム",
    engineOtherFile: "その他のファイル…", engineDownloadedWeights: "ダウンロード済みのウェイト", engineKnownConfigs: "既存の設定ファイル", engineOtherPlace: "その他の場所", engineFileNote: "{0}（{1}）",
    engineAddFromResources: "ダウンロード済みのファイルから作成", engineAddBlank: "空のエンジン",
    engineNeedsPackage: "インストール済みのエンジンパッケージがありません。「{0}」でダウンロードするか、オフラインでインストールしてください。", engineNeedsWeight: "ダウンロード済みのウェイトがありません。「{0}」でダウンロードまたはインポートしてください。", engineNeedsConfig: "GTP 設定（configs/gtp.cfg）がありません。「{0}」でエンジンパッケージを再インストールすると復元されます。",
    commandFileMissing: "コマンドにこのオプションが見つからないため、変更していません。", commandFileUnquotable: "選んだパスにシングルクォートとダブルクォートの両方が含まれていて、コマンドに書き込めません。変更していません。別のフォルダーのファイルを選んでください。",
  },
  KoKr: {
    engineCopy: "복제", engineCopyName: "{0} 사본", engineSelectedNone: "선택한 엔진",
    engineListEmpty: "아직 엔진이 없습니다. 「{0}」을(를) 눌러 추가하세요.", engineBoard: "바둑판", engineBoardSize: "바둑판 크기", enginePreloadSub: "앱을 시작할 때 이 엔진도 백그라운드에서 시작합니다",
    engineNewGameKomi: "새 대국 덤", engineKomiFollow: "규칙 따름", engineKomiFixed: "고정", engineKomiFollowSub: "선택한 전통 규칙: {0}", engineKomiFollowNone: "선택한 전통 규칙이 없어 새 대국 덤은 {0}입니다", engineKomiFixedSub: "새 대국은 규칙과 상관없이 항상 이 덤을 씁니다",
    engineRemote: "원격", engineSsh: "원격 엔진(SSH)", engineSshSub: "SSH로 다른 컴퓨터에서 엔진을 실행합니다",
    engineChooserSearch: "이름 또는 명령어 검색", engineChooserNoMatch: "일치하는 엔진이 없습니다",
    engineStartup: "앱 시작 시 자동 로드", engineStartupSub: "선택하면 바로 저장됩니다(「{0}」 불필요)",
    engineStartupDefault: "기본 엔진", engineStartupLast: "지난번 엔진", engineStartupEmpty: "로드 안 함", engineStartupManual: "수동",
    engineGroupCommand: "프로그램과 명령어", engineGroupLoad: "로드", engineGripHint: "끌어서 순서를 바꿉니다. {0}+↑/{0}+↓로 선택한 엔진을 옮길 수도 있습니다",
    engineGroupGrip: "「{0}」 그룹 이동", engineGroupGripHint: "끌어서 그룹 순서를 바꿉니다. {0}+↑/{0}+↓로 옮길 수도 있습니다",
    engineListUnsaved: "「{0}」에 저장하지 않은 변경 사항이 있습니다", engineListDiscard: "변경 취소", engineListSave: "변경 사항 저장", engineListClosePrompt: "「{0}」에 저장하지 않은 변경 사항이 있습니다. 닫기 전에 저장할까요?",
    engineListElsewhere: "다른 곳에서 변경됨", engineListUnsavedElsewhere: "「{0}」에 저장하지 않은 변경 사항이 있습니다. 다른 곳에서도 변경됨: {1}. 「변경 사항 저장」은 여기 값을, 「변경 취소」는 다른 곳의 값을 사용합니다.",
    engineModelRow: "가중치({0})", engineConfigRow: "설정 파일({0})", engineProgramRow: "프로그램",
    engineOtherFile: "다른 파일…", engineDownloadedWeights: "다운로드한 가중치", engineKnownConfigs: "기존 설정 파일", engineOtherPlace: "다른 위치", engineFileNote: "{0}({1})",
    engineAddFromResources: "다운로드한 파일로 만들기", engineAddBlank: "빈 엔진",
    engineNeedsPackage: "설치된 엔진 패키지가 없습니다. 「{0}」에서 다운로드하거나 오프라인으로 설치하세요.", engineNeedsWeight: "다운로드한 가중치가 없습니다. 「{0}」에서 다운로드하거나 가져오세요.", engineNeedsConfig: "GTP 설정(configs/gtp.cfg)이 없습니다. 「{0}」에서 엔진 패키지를 다시 설치하면 복구됩니다.",
    commandFileMissing: "명령어에서 이 옵션을 찾을 수 없어 변경하지 않았습니다.", commandFileUnquotable: "선택한 경로에 작은따옴표와 큰따옴표가 모두 있어 명령어에 넣을 수 없습니다. 변경하지 않았습니다. 다른 폴더의 파일을 선택하세요.",
  },
  ThTh: {
    engineCopy: "ทำสำเนา", engineCopyName: "{0} (สำเนา)", engineSelectedNone: "เอนจินที่เลือก",
    engineListEmpty: "ยังไม่มีเอนจิน คลิก “{0}” เพื่อเพิ่ม", engineBoard: "กระดาน", engineBoardSize: "ขนาดกระดาน", enginePreloadSub: "เริ่มเอนจินนี้เบื้องหลังเมื่อเปิดโปรแกรม",
    engineNewGameKomi: "โคมิของเกมใหม่", engineKomiFollow: "ตามกฎ", engineKomiFixed: "คงที่", engineKomiFollowSub: "ตามกฎคลาสสิกที่เลือก: {0}", engineKomiFollowNone: "ไม่ได้เลือกกฎคลาสสิก เกมใหม่จึงใช้โคมิ {0}", engineKomiFixedSub: "เกมใหม่ใช้โคมินี้เสมอ ไม่ว่าจะใช้กฎใด",
    engineRemote: "ระยะไกล", engineSsh: "เอนจินระยะไกล (SSH)", engineSshSub: "เรียกใช้เอนจินบนคอมพิวเตอร์อีกเครื่องผ่าน SSH",
    engineChooserSearch: "ค้นหาชื่อหรือคำสั่ง", engineChooserNoMatch: "ไม่พบเอนจินที่ตรงกัน",
    engineStartup: "โหลดอัตโนมัติเมื่อเปิดโปรแกรม", engineStartupSub: "บันทึกทันทีที่เลือก ไม่ต้องกด “{0}”",
    engineStartupDefault: "เอนจินเริ่มต้น", engineStartupLast: "เอนจินครั้งล่าสุด", engineStartupEmpty: "ไม่โหลด", engineStartupManual: "เลือกเอง",
    engineGroupCommand: "โปรแกรมและคำสั่ง", engineGroupLoad: "การโหลด", engineGripHint: "ลากเพื่อจัดลำดับ หรือกด {0}+↑ / {0}+↓ เพื่อย้ายเอนจินที่เลือก",
    engineGroupGrip: "ย้ายกลุ่ม{0}", engineGroupGripHint: "ลากเพื่อจัดลำดับกลุ่ม หรือกด {0}+↑ / {0}+↓",
    engineListUnsaved: "“{0}” มีการเปลี่ยนแปลงที่ยังไม่ได้บันทึก", engineListDiscard: "ละทิ้งการเปลี่ยนแปลง", engineListSave: "บันทึกการเปลี่ยนแปลง", engineListClosePrompt: "“{0}” มีการเปลี่ยนแปลงที่ยังไม่ได้บันทึก บันทึกก่อนปิดหรือไม่",
    engineListElsewhere: "มีการแก้ไขจากที่อื่นแล้ว", engineListUnsavedElsewhere: "“{0}” มีการเปลี่ยนแปลงที่ยังไม่ได้บันทึก และมีการแก้ไขจากที่อื่นด้วย: {1} “บันทึกการเปลี่ยนแปลง” จะใช้ค่าที่นี่ ส่วน “ละทิ้งการเปลี่ยนแปลง” จะใช้ค่าจากที่อื่น",
    engineModelRow: "โมเดล ({0})", engineConfigRow: "ไฟล์กำหนดค่า ({0})", engineProgramRow: "โปรแกรม",
    engineOtherFile: "ไฟล์อื่น…", engineDownloadedWeights: "โมเดลที่ดาวน์โหลดแล้ว", engineKnownConfigs: "ไฟล์กำหนดค่าที่มีอยู่", engineOtherPlace: "ตำแหน่งอื่น", engineFileNote: "{0} ({1})",
    engineAddFromResources: "สร้างจากไฟล์ที่ดาวน์โหลดแล้ว", engineAddBlank: "เอนจินเปล่า",
    engineNeedsPackage: "ยังไม่ได้ติดตั้งแพ็กเกจเอนจิน ดาวน์โหลดหรือติดตั้งแบบออฟไลน์ได้ที่ “{0}”", engineNeedsWeight: "ยังไม่ได้ดาวน์โหลดโมเดล ดาวน์โหลดหรือนำเข้าได้ที่ “{0}”", engineNeedsConfig: "ไม่มีการตั้งค่า GTP (configs/gtp.cfg) ติดตั้งแพ็กเกจเอนจินใหม่ที่ “{0}” เพื่อกู้คืน",
    commandFileMissing: "ไม่พบตัวเลือกนี้ในคำสั่ง จึงไม่ได้เปลี่ยนแปลง", commandFileUnquotable: "พาธที่เลือกมีทั้งอัญประกาศเดี่ยวและอัญประกาศคู่ ซึ่งใส่ในคำสั่งไม่ได้ จึงไม่ได้เปลี่ยนแปลง โปรดเลือกไฟล์จากโฟลเดอร์อื่น",
  },
});

/** Writes `text` only when it differs. Views arrive about ten times a second while an engine
 *  analyses, and WebKitGTK drops the click whose pressed text node was replaced before the release. */
function setText(el: HTMLElement, text: string): void {
  if (el.textContent !== text) el.textContent = text;
}

/** 未识别 as a tag of the list's entries whose 棋类 is not known yet, which stand among the Go ones. */
function categoryTags(entry: EngineProfile): string[] {
  return entry.category ? [] : [product("categoryUnknownTag")];
}

/** Shows an entry's tags in `at` (默认, 预加载, 远程: `remote` as the core reads the entry, then
 *  `extra` as neutral tags), replacing them only when they change, as `setText` writes. */
function showTags(at: HTMLElement, entry: EngineProfile, remote: boolean, extra: string[] = []): void {
  const want: [on: boolean, text: string, tone: string][] = [
    [entry.startupDefault, product("startupDefault"), "default"],
    [entry.isDefault, t("MoreEngines.column7"), "default"], [entry.preload, t("MoreEngines.column3"), ""], [remote, product("engineRemote"), ""],
    ...extra.map((text): [boolean, string, string] => [true, text, ""]),
  ];
  const shown = want.filter(([on]) => on);
  if (shown.length === at.children.length && shown.every(([, text], i) => at.children[i].textContent === text)) return;
  at.replaceChildren(...shown.map(([, text, tone]) => {
    const tag = document.createElement("span");
    tag.className = `setup-tag ${tone}`.trim();
    tag.textContent = text;
    return tag;
  }));
}

/** An entry's board size and new-game komi as tags where they differ from the usual 19×19 and a
 *  komi that follows the rules (Java's 宽, 高 and 贴目 columns). */
function boardTags(entry: EngineProfile): string[] {
  const tags: string[] = [];
  if (entry.width !== 19 || entry.height !== 19) tags.push(`${entry.width}×${entry.height}`);
  if (entry.komi !== "followRules") tags.push(`${t("MoreEngines.lblKomi")} ${entry.komi.fixed}`);
  return tags;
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

/** An installed engine package as the list names it: the hardware it is for (the experimental
 *  backend it was installed for), or null for a package the catalog does not describe. */
function packageName(r: ResourcesView, installed: InstalledPackage): string | null {
  if (installed.receipt.experimentalBackend) return backendLabel(installed.receipt.experimentalBackend);
  const asset = r.packages.find((a) => a.id === installed.receipt.assetId);
  return asset ? packageTitle(asset, r.packages) : null;
}

/** A program as the list names one that is no engine package: its folder and file name. */
function programPlace(program: string): string {
  return program.split(/([\\/])/).slice(-3).join("");
}

function fileName(path: string): string {
  return path.split(/[\\/]/).at(-1)!;
}

/** An entry's summary line: for a KataGo engine on this computer (`files`, as the core reads its
 *  command) the engine package that holds its program, or the program's folder and name, then its
 *  weights; for any other engine its command line. */
function summary(entry: EngineProfile, files: KataGoFiles | undefined): { text: string; command: boolean } {
  if (!files) return { text: entry.command, command: true };
  const program = files.program.path;
  const r = resourceView();
  const installed = r?.inventory.packages.find((p) => p.executable === program);
  const where = (installed && packageName(r!, installed)) ?? programPlace(program);
  return { text: files.model ? `${where} · ${weightShort(files.model.path)}` : where, command: false };
}

/** The value of a list's last choice, 其他文件…: no file path is this. */
const OTHER_FILE = "\0other";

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
  /** The catalog as the list shows it: the saved one as last published, with `fresh` where it was
   *  added; the selected entry's index in it; 自动加载. */
  let engines: EngineProfile[] = [];
  let published = "";
  let selected = -1;
  let startup: EngineStartup = "Default";
  /** The entry 从已下载资源新建 added, not saved yet, and the saved entry it was added from (null: an
   *  empty list). It is selected until it is saved or dropped, as the selected entry's draft is. */
  let fresh: { entry: EngineProfile; after: string | null } | null = null;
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

  // ---- the catalog beside the selected entry: 新增 ▾ (从已下载资源新建, 空白引擎), 复制, 删除 over
  // the entries. 新增's menu is a dropdown under it (DESIGN.md Menus) whose first item, the default
  // one, is active as it opens; an item that cannot be used says why in its tooltip.
  const add = button(t("MoreEngines.add"), () => { if (addMenu.hidden) openAddMenu(); else closeAddMenu(true); });
  add.append(icon("chevron-down"));
  add.setAttribute("aria-haspopup", "menu"); add.setAttribute("aria-expanded", "false");
  add.addEventListener("keydown", (event) => {
    // Its own key: the menu's keys (on 新增's wrapper) must not move the row it activates.
    if (event.key === "ArrowDown" && addMenu.hidden) { event.preventDefault(); event.stopPropagation(); openAddMenu(); }
  });
  const addMenu = document.createElement("div");
  addMenu.className = "dropdown engine-add-menu"; addMenu.hidden = true;
  const menuItem = (key: string, text: string, action: () => void) => {
    const item = document.createElement("div");
    item.className = "mi"; item.dataset.key = key;
    const mark = document.createElement("span"); mark.className = "mark";
    item.append(mark, text);
    item.onclick = () => { if (!item.classList.contains("disabled")) { closeAddMenu(true); action(); } };
    return item;
  };
  const addFromFiles = menuItem("engine.add.resources", product("engineAddFromResources"), () => void addFromResources());
  const addBlank = menuItem("engine.add.blank", product("engineAddBlank"), () => void addEngine());
  addMenu.append(addFromFiles, addBlank);
  bindMenuRows(addMenu);
  const addWrap = document.createElement("span");
  addWrap.className = "engine-add";
  addWrap.append(add, addMenu);
  addWrap.addEventListener("keydown", (event) => {
    if (addMenu.hidden) return;
    if (event.key === "Tab") closeAddMenu(false);
    else if (menuKey(event, addMenu, () => closeAddMenu(true))) { event.preventDefault(); event.stopPropagation(); }
  });
  // A press or the focus anywhere else closes it.
  addWrap.addEventListener("focusout", (event) => {
    if (!(event.relatedTarget instanceof Node && addWrap.contains(event.relatedTarget))) closeAddMenu(false);
  });
  /** Why 从已下载资源新建 cannot make an entry now (each line names what is missing and the page to
   *  get it on); empty when it can. */
  const missingFiles = (): string[] => {
    const r = resourceView();
    if (!r?.machine) return [product("setupPhaseDetecting")];
    return [
      !r.inventory.packages.some((p) => p.usable) && product("engineNeedsPackage", t("AutoSetup.navPackages")),
      !r.inventory.weights.length && product("engineNeedsWeight", t("AutoSetup.navWeights")),
      !r.inventory.gtpConfig && product("engineNeedsConfig", t("AutoSetup.navPackages")),
    ].filter((why): why is string => !!why);
  };
  const refreshAddMenu = () => {
    const why = missingFiles();
    addFromFiles.classList.toggle("disabled", why.length > 0);
    addFromFiles.setAttribute("aria-disabled", String(why.length > 0));
    addFromFiles.title = why.join("\n");
  };
  const openAddMenu = () => {
    refreshAddMenu();
    addMenu.hidden = false; add.setAttribute("aria-expanded", "true");
    activateFirst(addMenu);
  };
  /** Closes 新增's menu; `refocus` puts the focus back on 新增 (Escape, a second press). */
  const closeAddMenu = (refocus: boolean) => {
    if (addMenu.hidden) return;
    addMenu.hidden = true; add.setAttribute("aria-expanded", "false");
    addMenu.querySelectorAll(".mi.active").forEach((item) => item.classList.remove("active"));
    if (refocus) add.focus();
  };
  const copy = button(product("engineCopy"), () => void copyEngine());
  const remove = button(t("MoreEngines.delete"), () => void removeEngine());
  remove.classList.add("danger");
  add.dataset.key = "engine.add"; copy.dataset.key = "engine.copy"; remove.dataset.key = "engine.delete";
  const toolbar = document.createElement("div");
  toolbar.className = "engine-list-toolbar";
  toolbar.append(addWrap, copy, remove);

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
      // An entry moves within its category's group only.
      if (by !== undefined && selected >= 0) { event.preventDefault(); if (kindOf(selected + by) === kindOf(selected)) void moveEntry(selected, selected + by); }
      return;
    }
    const target = ({ ArrowUp: Math.max(0, selected - 1), ArrowDown: Math.min(last, selected + 1), Home: 0, End: last } as Record<string, number>)[event.key];
    if (target !== undefined) { event.preventDefault(); void select(target); }
    else if ((event.key === "Enter" || event.key === " ") && event.target instanceof HTMLElement && event.target.dataset.index) { event.preventDefault(); void select(Number(event.target.dataset.index)); }
  });
  const side = document.createElement("div");
  side.className = "engine-list-side";
  side.append(toolbar, list);

  // ---- the selected entry: its name and tags, then 程序与命令行 (名称, 程序, 权重, 配置, 命令行,
  // 初始命令, 按引擎设置线程), 棋盘, 加载 and 远程
  const fields = document.createElement("div");
  fields.className = "engine-list-detail"; fields.dataset.key = "engine.detail";
  const head = document.createElement("div"); head.className = "engine-list-head";
  const headName = document.createElement("h3"); headName.dataset.key = "engine.selectedName";
  const headTags = document.createElement("span"); headTags.className = "engine-list-tags";
  head.append(headName, headTags);
  fields.append(head);
  groupTitle(fields, product("engineGroupCommand"));
  const name = input(""); name.dataset.key = "engine.name";
  // 名称, 程序, 权重 and 配置 share one name column, so their fields start and end on one line.
  const nameRow = row(fields, caption(t("MoreEngines.lblName")), "", name);
  nameRow.classList.add("engine-list-field");
  const command = document.createElement("textarea");
  command.rows = 3; command.dataset.key = "engine.command";
  command.setAttribute("aria-label", caption(t("MoreEngines.lblCommand")));
  let scanBusy = false, gtpBusy = false;
  // An ikatago scan stages its user name's password until the draft is saved (kept) or dropped
  // (the previous password comes back).
  const stagedIkatago = new Set<string>();
  const settleIkatago = async (keep: boolean) => {
    const users = [...stagedIkatago];
    stagedIkatago.clear();
    for (const user of users) await settleIkatagoPassword(user, keep);
    void refreshIkatago();
  };
  const scan = button(`${t("MoreEngines.scan")}…`, async () => {
    const entryId = engines[selected]?.id; scanBusy = true; updatePolicy();
    try {
      const scanned = await scanEngine();
      if (scanned !== null && engines[selected]?.id === entryId) {
        command.value = scanned.command;
        if (scanned.ikatagoUser !== undefined) stagedIkatago.add(scanned.ikatagoUser);
        // A KataGomo plays no Go: an entry the user had set to 围棋 is identified by its report.
        if (scanned.katagomo && chosenMode() === "Go") { chooseMode("Auto"); fitBoard(); }
        updatePolicy(); void refreshFiles(); void refreshIkatago(); changed();
      } else if (scanned?.ikatagoUser !== undefined) await settleIkatagoPassword(scanned.ikatagoUser, false);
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
  // Where an ikatago command's password is kept, under the row's name (as the SSH password
  // field says it): the system credential store, this run only, or nowhere (scan it again).
  const ikatagoHint = document.createElement("span");
  ikatagoHint.className = "ds-row-sub"; ikatagoHint.id = "engine-ikatago-password";
  ikatagoHint.dataset.key = "engine.ikatagoPassword"; ikatagoHint.hidden = true;
  commandRow.querySelector(".ds-row-text")!.append(ikatagoHint);
  command.setAttribute("aria-describedby", ikatagoHint.id);
  let ikatagoTicket = 0;
  const refreshIkatago = async () => {
    const ticket = ++ikatagoTicket;
    const text = selected >= 0 && command.value.trim() ? await ikatagoPasswordHint(command.value) : "";
    if (ticket !== ikatagoTicket) return;
    ikatagoHint.textContent = text;
    ikatagoHint.hidden = !text;
  };
  command.addEventListener("input", () => void refreshIkatago());
  // 程序, 权重 and 配置: a local KataGo entry's program, -model and -config as the core reads the
  // command, each a list of what is installed or downloaded here, the file the command names when
  // it is none of them (外部 KataGo / 其他位置), and 其他文件… (the file chooser). A choice replaces
  // only that value of the draft command. The rows show while the command names one -model; 配置
  // also needs one -config; a remote or other engine shows none. They stand above the command.
  const fileRows = ([["Program", "program", "engineProgramRow"], ["Model", "model", "engineModelRow"], ["Config", "config", "engineConfigRow"]] as const).map(([file, key, label]) => {
    const title = document.createElement("span");
    const choice = document.createElement("select");
    choice.className = "engine-list-choice"; choice.dataset.key = `engine.${key}.choice`;
    const fileRow = row(fields, title, "", choice);
    fileRow.classList.add("engine-list-field");
    fileRow.dataset.key = `engine.${key}`; fileRow.hidden = true;
    const item = { file, key, label, row: fileRow, title, choice, named: null as NamedFile | null, shown: "" };
    choice.addEventListener("change", (event) => { event.stopPropagation(); void pick(item); });
    return item;
  });
  nameRow.after(...fileRows.map((item) => item.row));
  // 棋类: how the entry's 引擎类别 (its engine list group) is decided, with what it is under the name:
  // 自动识别, by the engine's report at each start, or the category chosen here, which the report
  // never replaces.
  const categoryChoice = segmented<CategoryMode>("engine-category", [["Auto", product("categoryAuto")], ...ENGINE_CATEGORIES.map((c): [CategoryMode, string] => [c, categoryName(c)])], "Auto");
  categoryChoice.el.dataset.key = "engine.category";
  for (const radio of categoryChoice.inputs) {
    radio.dataset.key = `engine.category.${radio.value}`;
    radio.addEventListener("change", () => fitBoard());
  }
  const categoryRow = row(fields, product("gameType"), categoryNote(undefined), categoryChoice.el);
  categoryRow.dataset.key = "engine.categoryRow";
  const categorySub = categoryRow.querySelector<HTMLElement>(".ds-row-sub")!;
  categorySub.dataset.key = "engine.categoryNote";
  commandRow.before(categoryRow);
  const chosenMode = categoryChoice.value;
  const chooseMode = (mode: CategoryMode) => { for (const radio of categoryChoice.inputs) radio.checked = radio.value === mode; };
  const draftCategory = (): CategoryChoice | undefined => chosenCategory(chosenMode(), engines[selected]?.category);
  /** The category the draft's board size goes with. */
  let boardCategory: EngineCategory = "Go";
  /** The draft's category changed: a default board size follows it. */
  const fitBoard = () => {
    const kind = entryCategory(draftCategory());
    const [w, h] = boardFor([Number(width.value), Number(height.value)], boardCategory, kind);
    width.value = String(w); height.value = String(h);
    boardCategory = kind;
  };
  type FileRow = (typeof fileRows)[number];
  /** `item`'s list: the installed engine packages (their names and versions), the downloaded
   *  weights (short name and, for a catalog weight, what it is) or the shared GTP config; the file
   *  the command names in a group of its own when it is none of these; 其他文件… last. Rebuilt only
   *  when it changes, so an open list stays open as views arrive. */
  const fillChoice = (item: FileRow) => {
    const r = resourceView();
    const current = item.named?.path ?? "";
    const known: [string, string][] = [];
    let group: string;
    if (item.file === "Program") {
      group = t("AutoSetup.navPackages");
      for (const p of r?.inventory.packages ?? []) {
        if (p.usable || p.executable === current) known.push([p.executable, `${packageName(r!, p) ?? p.receipt.assetId} ${p.receipt.version}`]);
      }
    } else if (item.file === "Model") {
      group = product("engineDownloadedWeights");
      for (const w of r?.inventory.weights ?? []) {
        const model = w.catalogModelId ? r!.models.find((m) => m.id === w.catalogModelId) : undefined;
        known.push([w.path, model ? product("engineFileNote", weightShort(w.path), modelName(product, model)) : weightShort(w.path)]);
      }
    } else {
      group = product("engineKnownConfigs");
      if (r?.inventory.gtpConfig) known.push([r.inventory.gtpConfig, fileName(r.inventory.gtpConfig)]);
    }
    // Two files that would read the same also show their file names.
    for (const option of known) if (known.filter(([, text]) => text === option[1]).length > 1) option[1] = product("engineFileNote", option[1], fileName(option[0]));
    const groups: [string, [string, string][]][] = known.length ? [[group, known]] : [];
    if (current && !known.some(([path]) => path === current)) {
      groups.push(item.file === "Program" ? [t("AutoSetup.packageExternal"), [[current, programPlace(current)]]] : [product("engineOtherPlace"), [[current, fileName(current)]]]);
    }
    const shown = JSON.stringify([groups, current]);
    if (shown === item.shown) return;
    item.shown = shown;
    item.choice.replaceChildren(...groups.map(([label, choices]) => {
      const optgroup = document.createElement("optgroup");
      optgroup.label = label;
      optgroup.append(...choices.map(([value, text]) => new Option(text, value)));
      return optgroup;
    }), new Option(product("engineOtherFile"), OTHER_FILE));
    item.choice.value = current;
    item.choice.title = current;
  };
  /** Whether a file is being chosen (其他文件…) or put in: the command is read-only meanwhile, so the
   *  line that comes back replaces the line it was chosen for. */
  let choosing = false;
  let filesAsked = 0;
  /** The core's reading of the draft (远程, and a local KataGo's files): the selected entry's as the
   *  list read it until the draft's own answer comes. */
  let draftReading: CommandReading | null = null;
  /** The rows, the 远程 tag and the thread note follow the draft's command and its 远程 switch (the
   *  core answers; the latest ask wins). */
  const refreshFiles = async () => {
    const asked = ++filesAsked;
    const entry = engines[selected];
    const reading = entry ? await readEngineCommand({ ...entry, command: command.value, ssh: remoteEngine.checked ? remote.read() : undefined }).catch(() => null) : null;
    if (asked !== filesAsked) return;
    draftReading = reading;
    const files = reading?.files;
    for (const item of fileRows) {
      item.named = (files?.model && files[item.key]) ?? null;
      item.row.hidden = !item.named;
      item.title.textContent = !item.named ? "" : item.file === "Program" ? product(item.label) : product(item.label, item.named.option);
      fillChoice(item);
      item.choice.disabled = choosing;
    }
    updatePolicy();
    showHead();
  };
  /** Runs `work` on the draft command with the lists and the command held; the line it gives back
   *  becomes the draft's command if the same entry is still selected. */
  const putFile = async (work: () => Promise<string | null>) => {
    const entryId = engines[selected]?.id;
    if (entryId === undefined || choosing) return;
    choosing = true; command.readOnly = true;
    for (const item of fileRows) item.choice.disabled = true;
    try {
      const next = await work();
      if (next !== null && engines[selected]?.id === entryId) { command.value = next; updatePolicy(); changed(); }
    } finally {
      choosing = false; command.readOnly = false;
      void refreshFiles();
    }
  };
  /** A choice in `item`'s list: a listed file goes into the command in place of the current one;
   *  其他文件… opens the file chooser for it (the weights' and the config's in the current file's
   *  folder, the program's as 自动生成's). The list shows the current file until the command changes. */
  const pick = (item: FileRow) => {
    const value = item.choice.value;
    item.choice.value = item.named?.path ?? "";
    if (value === OTHER_FILE) {
      return putFile(async () => {
        const result = await run({ type: "Tuning", op: { type: "ReplaceCommandFile", command: command.value, file: item.file, text: scanChooserText() } });
        return result?.type === "Tuning" && result.result.type === "Scanned" ? result.result.command : null;
      });
    }
    if (!item.named || value === item.named.path) return;
    return putFile(() => replaceCommandFile(command.value, item.file, value).catch(async (key: string) => {
      await message(t("Message.title"), product(key), "error");
      return null;
    }));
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
  const benchmarkLabel = document.createElement("label"); benchmarkLabel.append(benchmark, t("EngineThreadPolicy.benchmark"));
  const threadSource = document.createElement("span"); threadSource.className = "ds-seg"; threadSource.setAttribute("role", "radiogroup"); threadSource.append(cfgLabel, benchmarkLabel);
  const benchmarkButton = button(t("EngineThreadPolicy.startBenchmark"), async () => {
    const entry = engines[selected]; if (!entry) return;
    if (dirty() && (!(await chooseSave(t("EngineThreadPolicy.settings"), t("EngineThreadPolicy.benchmarkSavePrompt"), t("EngineThreadPolicy.saveAndBenchmark"), t("MoreEngines.cancel"))) || !(await save()))) return;
    await openEngineSettings("performance", { engineId: entry.id });
  });
  benchmarkButton.dataset.key = "engine.performance";
  // 按引擎设置线程: CFG or the benchmark's recommendation at the row's end; under the name, what the
  // choice means, then the recommendation's state with the button that measures it.
  const policyRow = row(fields, t("EngineThreadPolicy.settings"), "", threadSource);
  const policyStatus = document.createElement("span"); policyStatus.className = "ds-row-sub engine-thread-status";
  const benchmarkState = document.createElement("span"); benchmarkState.id = "engine-thread-benchmark-state";
  benchmark.setAttribute("aria-describedby", benchmarkState.id);
  const benchmarkLine = document.createElement("span"); benchmarkLine.className = "ds-row-sub engine-thread-benchmark"; benchmarkLine.append(benchmarkState, benchmarkButton);
  policyRow.firstElementChild!.append(policyStatus, benchmarkLine);
  const selectSource = async (source: "CFG" | "BENCHMARK") => {
    const entry = engines[selected]; if (!entry) return;
    await run({ type: "Tuning", op: { type: "SetThreadSource", engine_id: entry.id, source } });
    updatePolicy();
  };
  cfg.onchange = () => { if (cfg.checked) void selectSource("CFG"); };
  benchmark.onchange = () => { if (benchmark.checked) void selectSource("BENCHMARK"); };

  // ---- 棋盘: 棋盘大小 (its name and both fields on one line), 新局贴目
  groupTitle(fields, product("engineBoard"));
  const width = input(19, "number"); width.min = "2"; width.max = "52";
  const height = input(19, "number"); height.min = "2"; height.max = "52";
  const komi = input(7.5, "number"); komi.step = "0.5"; komi.required = true;
  width.setAttribute("aria-label", `${product("engineBoardSize")} ${t("MoreEngines.lblWidth")}`);
  height.setAttribute("aria-label", `${product("engineBoardSize")} ${t("MoreEngines.lblHeight")}`);
  width.dataset.key = "engine.width"; height.dataset.key = "engine.height"; komi.dataset.key = "engine.komi";
  const boardRow = row(fields, product("engineBoardSize"), "", namedField(t("MoreEngines.lblWidth"), stepper(width)), namedField(t("MoreEngines.lblHeight"), stepper(height)));
  boardRow.classList.add("engine-list-board"); boardRow.dataset.key = "engine.boardSize";
  // 新局贴目: 跟随规则 shows, not to be edited, the komi the chosen rule set gives new games and
  // says where it comes from; 固定值 keeps the entry's own, starting from the value shown.
  const komiMode = segmented<"follow" | "fixed">("engine-komi-mode", [["follow", product("engineKomiFollow")], ["fixed", product("engineKomiFixed")]], "follow");
  komiMode.el.dataset.key = "engine.komiMode";
  const komiRow = row(fields, product("engineNewGameKomi"), product("engineKomiFixedSub"), komiMode.el, stepper(komi));
  komiRow.dataset.key = "engine.komiRow";
  const komiNote = komiRow.querySelector<HTMLElement>(".ds-row-sub")!;
  komiNote.id = "engine-komi-note";
  for (const control of [komiMode.el, komi]) control.setAttribute("aria-describedby", komiNote.id);
  const followsRules = () => komiMode.inputs[0].checked;
  const showKomi = () => {
    const settings = state.view?.settings.engine;
    const rulesKomi = settings?.rules_komi ?? 7.5;
    const set = RULE_SETS.find((s) => s.id === settings?.chosen_rule_set);
    if (followsRules()) komi.value = String(rulesKomi);
    komi.disabled = !engines[selected] || followsRules();
    setText(komiNote, !followsRules() ? product("engineKomiFixedSub") : set ? product("engineKomiFollowSub", t(set.labelKey)) : product("engineKomiFollowNone", String(rulesKomi)));
  };
  for (const radio of komiMode.inputs) radio.addEventListener("change", showKomi);

  // ---- 加载: 预加载, 默认引擎, 启动默认
  groupTitle(fields, product("engineGroupLoad"));
  const preload = switchRow(fields, t("MoreEngines.column3"), product("enginePreloadSub"), false);
  const defaultEngine = switchRow(fields, t("MoreEngines.lblrdoDefault"), product("engineDefaultSub", categoryName("Go")), false);
  const defaultSub = defaultEngine.row.querySelector<HTMLElement>(".ds-row-sub")!;
  const startupDefault = switchRow(fields, product("startupDefault"), product("startupDefaultHint"), false);
  startupDefault.input.dataset.key = "engine.startupDefault";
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
  const discard = button(product("engineListDiscard"), () => discardDraft());
  discard.dataset.key = "engine.discard";
  const saveButton = primaryButton(product("engineListSave"), () => void save());
  saveButton.dataset.key = "engine.save";

  const updatePolicy = () => {
    const entry = engines[selected];
    const profile = tuningView()?.profiles.find((item) => item.engineId === entry?.id);
    const policy = profile?.policy;
    const recommendation = policy?.["katago-benchmark-threads"] ?? 0;
    const local = !!entry && !!draftReading?.files;
    const remoteManaged = !!entry && !!draftReading?.remote;
    policyRow.hidden = !entry || (!local && !remoteManaged && !!command.value.trim() && !/katago/i.test(command.value));
    threadSource.hidden = benchmarkLine.hidden = remoteManaged;
    cfg.checked = !local || policy?.source !== "BENCHMARK"; benchmark.checked = local && policy?.source === "BENCHMARK";
    cfg.disabled = !local;
    benchmark.disabled = !local || (recommendation <= 0 && policy?.source !== "BENCHMARK");
    setText(benchmarkState, recommendation > 0 ? t("EngineThreadPolicy.benchmarkWithThreads").replace("%d", String(recommendation)) : t("EngineThreadPolicy.benchmarkNotDetected"));
    setText(benchmarkButton, recommendation > 0 ? t("EngineThreadPolicy.rerunBenchmark") : t("EngineThreadPolicy.startBenchmark"));
    // A benchmark is a setup task: while another one runs it waits, as the window's navigation does.
    benchmarkButton.disabled = !entry || !local || setupBusy();
    benchmarkButton.title = setupBusy() ? t("AutoSetup.taskAlreadyRunning") : "";
    setText(policyStatus, remoteManaged ? t("EngineThreadPolicy.remoteManaged") : local ? [policy?.source === "BENCHMARK" && recommendation <= 0 ? t("EngineThreadPolicy.invalidRecommendation") : policy?.source === "BENCHMARK" ? t("EngineThreadPolicy.benchmarkDescription") : t("EngineThreadPolicy.cfgDescription"), profile?.environmentStatus ? tuningText(profile.environmentStatus) : "", /(?:numSearchThreads\s*=\s*[1-9]|--?threads\s+[1-9])/i.test(command.value) ? t("EngineThreadPolicy.explicitOverride") : ""].filter(Boolean).join(" · ") : "");
    scan.disabled = !entry || scanBusy; gtp.disabled = !entry || gtpBusy;
  };
  command.addEventListener("input", updatePolicy);
  command.addEventListener("input", () => void refreshFiles());

  /** The draft: the selected entry with the fields' values; the fields this page does not edit
   *  (resource ownership, thread policy, GTP configuration) stay. */
  const read = (): EngineProfile | null => selected < 0 ? null : ({
    ...engines[selected], name: name.value, command: command.value, initialCommand: initial.value,
    preload: preload.input.checked, isDefault: defaultEngine.input.checked, startupDefault: startupDefault.input.checked,
    width: Number(width.value), height: Number(height.value), komi: followsRules() ? "followRules" : { fixed: Number(komi.value) },
    ssh: remoteEngine.checked ? remote.read() : undefined, category: draftCategory(),
  });
  /** An entry 从已下载资源新建 added is unsaved until it is saved, whatever its fields hold. */
  const dirty = (): boolean => selected >= 0 && (engines[selected] === fresh?.entry || JSON.stringify(read()) !== JSON.stringify(engines[selected]) || remote.typedPassword() !== null || stagedIkatago.size > 0);

  // The draft's fields, each with the row that shows it and the name the footer gives it. A field
  // that the draft and another part of the program (another page of this window, another window)
  // both changed keeps the draft's value; its row says 已在别处修改 and the footer (and the question
  // on closing the window) names it until it is saved, dropped or set back to the saved value.
  type Field = "name" | "category" | "command" | "initialCommand" | "width" | "height" | "komi" | "preload" | "isDefault" | "startupDefault" | "ssh";
  const FIELDS: [Field, HTMLElement, string][] = [
    ["name", nameRow, caption(t("MoreEngines.lblName"))], ["category", categoryRow, product("gameType")], ["command", commandRow, caption(t("MoreEngines.lblCommand"))],
    ["initialCommand", initialRow, caption(t("MoreEngines.lblInitialCommand"))],
    ["width", boardRow, product("engineBoardSize")], ["height", boardRow, product("engineBoardSize")], ["komi", komiRow, product("engineNewGameKomi")],
    ["preload", preload.row, t("MoreEngines.column3")], ["isDefault", defaultEngine.row, t("MoreEngines.lblrdoDefault")],
    ["startupDefault", startupDefault.row, product("startupDefault")],
    ["ssh", remoteRow.row, product("engineSsh")],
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
      case "category": chooseMode(categoryMode(entry?.category)); boardCategory = entryCategory(entry?.category); break;
      case "command": command.value = entry?.command ?? ""; break;
      case "initialCommand": initial.value = entry?.initialCommand ?? ""; break;
      case "width": width.value = String(entry?.width ?? 19); break;
      case "height": height.value = String(entry?.height ?? 19); break;
      case "komi": {
        const value = entry?.komi ?? "followRules";
        komiMode.inputs[0].checked = value === "followRules";
        komiMode.inputs[1].checked = value !== "followRules";
        if (value !== "followRules") komi.value = String(value.fixed);
        showKomi();
        break;
      }
      case "preload": preload.input.checked = entry?.preload ?? false; break;
      case "isDefault": defaultEngine.input.checked = entry?.isDefault ?? false; break;
      case "startupDefault": startupDefault.input.checked = entry?.startupDefault ?? false; break;
      case "ssh": remoteEngine.checked = !!entry?.ssh; remote.set(entry?.ssh); remote.setShown(!!entry?.ssh); break;
    }
  };
  /** The detail's head: the draft's name and tags; the notes that follow its category. */
  const showHead = () => {
    const draft = read();
    setText(headName, !draft ? product("engineSelectedNone") : name.value || engines[selected].name);
    if (draft) showTags(headTags, draft, !!draftReading?.remote, categoryTags(draft)); else headTags.replaceChildren();
    setText(categorySub, categoryNote(draft?.category));
    setText(defaultSub, product("engineDefaultSub", categoryName(entryCategory(draft?.category))));
  };
  /** The draft's state shows in the detail's head, the footer and its buttons; a mark goes once its
   *  field holds the saved value. */
  const changed = () => {
    const draft = read();
    showHead();
    const entry = engines[selected];
    for (const field of elsewhere) if (!draft || !entry || same(draft[field], entry[field])) elsewhere.delete(field);
    for (const [at, mark] of marks) mark.hidden = !FIELDS.some(([field, shown]) => shown === at && elsewhere.has(field));
    const unsaved = dirty();
    discard.disabled = saveButton.disabled = !unsaved;
    refreshEngineSettings();
  };
  element.addEventListener("input", changed);
  element.addEventListener("change", changed);

  /** The core's reading of each entry (its summary line and 远程 tag), by what it reads; filled in as
   *  the core answers. */
  const readings = new Map<string, CommandReading | null>();
  const readingKey = (entry: EngineProfile) => JSON.stringify([entry.command, entry.ssh ?? null, entry.cloud ?? null]);
  let summaryLines: { entry: EngineProfile; line: HTMLElement; marks: HTMLElement }[] = [];
  /** The entries' summaries and tags, written only where they change (`setText`): this runs on every
   *  view, and an entry is chosen by a click on its text. */
  const showSummaries = () => {
    for (const { entry, line, marks } of summaryLines) {
      const reading = readings.get(readingKey(entry));
      const { text, command: raw } = summary(entry, reading?.files);
      setText(line, text); line.classList.toggle("engine-list-command", raw);
      showTags(marks, entry, !!reading?.remote, categoryTags(entry));
    }
  };
  /** Asks the core to read the entries it has not read yet, then shows their summaries and tags. */
  const readCommands = () => {
    const missing = engines.filter((entry) => !readings.has(readingKey(entry)));
    if (!missing.length) return;
    for (const entry of missing) readings.set(readingKey(entry), null);
    void Promise.all(missing.map(async (entry) => {
      readings.set(readingKey(entry), await readEngineCommand(entry).catch(() => null));
    })).then(showSummaries);
  };

  // 拖动排序: pressing an entry's grip and moving the pointer drags the entry at once; a line marks
  // where it lands, and letting go moves it as Alt+↑/↓ does. A press that does not move selects
  // the entry.
  const dropLine = document.createElement("div");
  dropLine.className = "engine-list-drop"; dropLine.dataset.key = "engine.dropLine"; dropLine.hidden = true;
  let drag: { from: number; to: number; item: HTMLElement; y: number; moved: boolean } | null = null;
  /** The order of the list's groups, those without entries included. */
  const groupOrder = (): readonly EngineCategory[] => state.view?.settings.engine.category_order ?? ENGINE_CATEGORIES;
  /** The groups that have entries, in the list's order. */
  const shownGroups = () => groupOrder().filter((kind) => engines.some((entry) => entryCategory(entry.category) === kind));
  /** Entry `index`'s place in the list's group order, -1 past either end. */
  const kindOf = (index: number) => index < 0 || index >= engines.length ? -1 : groupOrder().indexOf(entryCategory(engines[index].category));
  /** The list's row for entry `index` (group titles stand between the rows). */
  const itemAt = (index: number) => list.querySelector<HTMLElement>(`.engine-list-item[data-index="${index}"]`) ?? undefined;
  /** Near the list's ends a drag scrolls it, so what is dragged can go where it does not show. */
  const scrollNear = (y: number) => {
    const box = list.getBoundingClientRect();
    if (y < box.top + 12) list.scrollTop -= 12; else if (y > box.bottom - 12) list.scrollTop += 12;
  };
  const dragTo = (y: number) => {
    if (!drag) return;
    if (Math.abs(y - drag.y) > 3) drag.moved = true;
    scrollNear(y);
    // It lands among its own group's entries: the list stays grouped by category.
    const kind = kindOf(drag.from);
    const others = [...list.querySelectorAll<HTMLElement>(".engine-list-item")].filter((item) => item !== drag!.item && kindOf(Number(item.dataset.index)) === kind);
    const before = engines.filter((_, index) => index !== drag!.from && kindOf(index) < kind).length;
    const above = others.filter((item) => { const r = item.getBoundingClientRect(); return r.top + r.height / 2 < y; }).length;
    drag.to = before + above;
    const edge = above < others.length ? others[above].offsetTop : others.length ? others[others.length - 1].offsetTop + others[others.length - 1].offsetHeight : drag.item.offsetTop;
    // At the list's ends the line stays inside its frame, dots and all.
    dropLine.style.top = `${Math.min(Math.max(edge, 4), list.scrollHeight - 4)}px`;
    dropLine.hidden = !drag.moved || drag.to === drag.from;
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

  // A group's title has a grip too, a Tab stop of its own, while another group stands in the list:
  // dragging it, or Alt+↑/↓ on it, moves the group with its entries.
  let groupDrag: { kind: EngineCategory; from: number; to: number; rows: HTMLElement[]; y: number; moved: boolean } | null = null;
  /** How far the pointer goes into another group before the dragged one lands past it: less than
   *  an entry's height, since a group can be taller than the list. */
  const GROUP_REACH = 24;
  const dragGroupTo = (y: number) => {
    if (!groupDrag) return;
    if (Math.abs(y - groupDrag.y) > 3) groupDrag.moved = true;
    scrollNear(y);
    const { kind, from } = groupDrag;
    const others = shownGroups().filter((other) => other !== kind).map((other) => {
      const rows = list.querySelectorAll<HTMLElement>(`[data-group="${other}"]`), first = rows[0], last = rows[rows.length - 1];
      return { top: first.offsetTop, bottom: last.offsetTop + last.offsetHeight, from: first.getBoundingClientRect().top, to: last.getBoundingClientRect().bottom };
    });
    const above = others.filter((group, at) => at < from ? y > group.to - GROUP_REACH : y > group.from + GROUP_REACH).length;
    groupDrag.to = above;
    const edge = above < others.length ? others[above].top : others[others.length - 1].bottom;
    // A tall group's far end may be out of sight: the line then stands at the visible end.
    dropLine.style.top = `${Math.min(Math.max(edge, list.scrollTop + 4), list.scrollTop + list.clientHeight - 4)}px`;
    dropLine.hidden = !groupDrag.moved || above === from;
  };
  const endGroupDrag = () => {
    if (!groupDrag) return null;
    const done = groupDrag;
    groupDrag = null;
    for (const el of done.rows) el.classList.remove("dragging");
    element.classList.remove("engine-list-dragging");
    dropLine.hidden = true;
    return done;
  };
  const groupGrip = (kind: EngineCategory) => {
    const grip = document.createElement("span");
    grip.className = "engine-list-grip"; grip.dataset.key = `engine.groupGrip.${kind}`;
    grip.setAttribute("role", "button"); grip.tabIndex = 0;
    grip.title = product("engineGroupGripHint", os === "mac" ? "Option" : "Alt");
    grip.setAttribute("aria-label", product("engineGroupGrip", categoryName(kind)));
    grip.append(icon("grip"));
    grip.addEventListener("keydown", (event) => {
      const by = ({ ArrowUp: -1, ArrowDown: 1 } as Record<string, number>)[event.key];
      if (by === undefined || !event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
      event.preventDefault(); event.stopPropagation();
      void moveGroup(kind, shownGroups().indexOf(kind) + by);
    });
    grip.addEventListener("pointerdown", (event) => {
      if (event.button !== 0 || running) return;
      event.preventDefault();
      grip.setPointerCapture(event.pointerId);
      const from = shownGroups().indexOf(kind), rows = [...list.querySelectorAll<HTMLElement>(`[data-group="${kind}"]`)];
      groupDrag = { kind, from, to: from, rows, y: event.clientY, moved: false };
      for (const el of rows) el.classList.add("dragging");
      element.classList.add("engine-list-dragging");
    });
    grip.addEventListener("pointermove", (event) => dragGroupTo(event.clientY));
    grip.addEventListener("pointerup", () => {
      const done = endGroupDrag();
      if (done?.moved && done.to !== done.from) void moveGroup(kind, done.to);
    });
    grip.addEventListener("pointercancel", endGroupDrag);
    return grip;
  };

  /** The entries by category (in the order of the groups, as the core keeps them), each group under
   *  its title: each entry its grip, its name (cut short with … , the whole of it in the tooltip)
   *  and tags, and under them what it runs. */
  const renderTable = () => {
    // The rows a drag held are gone, and with them the grip that would end it.
    endDrag(); endGroupDrag();
    summaryLines = [];
    if (!engines.length) {
      const empty = document.createElement("p");
      empty.className = "engine-list-empty";
      empty.textContent = product("engineListEmpty", t("MoreEngines.add"));
      list.replaceChildren(empty);
      return;
    }
    const rows: HTMLElement[] = [];
    const groups = shownGroups();
    engines.forEach((engine, index) => {
      const kind = entryCategory(engine.category);
      if (index === 0 || kind !== entryCategory(engines[index - 1].category)) {
        const head = document.createElement("div");
        head.className = "engine-list-group"; head.dataset.key = `engine.group.${kind}`;
        head.setAttribute("role", "presentation");
        head.dataset.group = kind;
        if (groups.length > 1) head.append(groupGrip(kind));
        head.append(categoryName(kind));
        rows.push(head);
      }
      const item = document.createElement("div");
      item.className = "engine-list-item"; item.dataset.group = kind;
      item.dataset.key = `engine.row.${index}`; item.dataset.index = String(index);
      item.setAttribute("role", "option");
      item.tabIndex = index === Math.max(0, selected) ? 0 : -1;
      item.classList.toggle("selected", index === selected);
      item.setAttribute("aria-selected", String(index === selected));
      const text = document.createElement("span"); text.className = "engine-list-item-text";
      const top = document.createElement("span"); top.className = "engine-list-item-line";
      const label = document.createElement("span"); label.className = "engine-list-item-name";
      label.textContent = label.title = engine.name;
      const marks = document.createElement("span"); marks.className = "engine-list-tags";
      top.append(label, marks);
      const line = document.createElement("span"); line.className = "engine-list-item-sum"; line.title = engine.command;
      summaryLines.push({ entry: engine, line, marks });
      text.append(top, line);
      item.append(gripFor(item, index), text);
      item.onclick = () => { if (!dropped) void select(index); };
      rows.push(item);
    });
    list.replaceChildren(...rows, dropLine);
    showSummaries();
    readCommands();
  };
  /** Fills the fields from the selected entry (or empties and disables them), discarding the draft. */
  const load = () => {
    const entry = engines[selected];
    for (const control of [name, ...categoryChoice.inputs, command, initial, width, height, komi, ...komiMode.inputs, preload.input, defaultEngine.input, startupDefault.input, remoteEngine]) control.disabled = !entry;
    for (const control of [copy, remove]) control.disabled = !entry;
    for (const [field] of FIELDS) fill(field, entry);
    elsewhere.clear();
    // The entry as the list read it, until the core reads the draft.
    draftReading = entry ? readings.get(readingKey(entry)) ?? null : null;
    updatePolicy();
    void refreshFiles();
    // A dropped draft's scanned ikatago passwords go back to what they were.
    if (stagedIkatago.size) void settleIkatago(false);
    else void refreshIkatago();
    renderTable();
    changed();
  };
  /** 放弃修改 (and dropping a draft when asked): the selected entry's fields back to its saved
   *  values; an entry 从已下载资源新建 added goes, and the entry it was added from is selected. */
  const discardDraft = () => {
    if (fresh) {
      const { entry, after } = fresh;
      engines.splice(engines.indexOf(entry), 1);
      fresh = null;
      selected = Math.min(Math.max(engines.findIndex(({ id }) => id === after), 0), engines.length - 1);
    }
    load();
  };
  /** Puts the entry not saved yet into the list where saving it leaves it: under the entry it was
   *  added from (at the top once that is gone), or in its own group's place nearest to it. */
  const placeFresh = () => {
    if (!fresh) return;
    const { entry, after } = fresh;
    engines.splice(after === null ? 0 : engines.findIndex(({ id }) => id === after) + 1, 0, entry);
    const order = groupOrder(), rank = (e: EngineProfile) => order.indexOf(entryCategory(e.category));
    engines.sort((a, b) => rank(a) - rank(b));
  };
  /** 自动加载 as the core keeps it. */
  const takeStartup = (value: EngineStartup) => {
    startup = value;
    for (const radio of startupChoice.inputs) radio.checked = radio.value === startup;
  };
  /** Takes up the catalog the core keeps now (after an operation, or as another window changed it),
   *  with the entry not saved yet in its place. */
  const adopt = (view: WorkbenchView | null) => {
    if (!view) return;
    // The selected entry stays selected where the list has it now: an entry identified meanwhile
    // moves to its 引擎类别's group.
    const kept = engines[selected]?.id;
    engines = view.settings.engine.engines.map((entry) => ({ ...entry }));
    placeFresh();
    published = JSON.stringify(view.settings.engine.engines);
    takeStartup(view.settings.engine.startup);
    const at = kept ? engines.findIndex((entry) => entry.id === kept) : -1;
    selected = at >= 0 ? at : Math.min(selected, engines.length - 1);
    if (selected < 0 && engines.length) selected = 0;
  };
  /** After a save: takes up the catalog and selects the saved `entry` where the list has it now
   *  (the core keeps it grouped by category); one new to the catalog is the entry whose identity
   *  the list did not have. */
  const adoptSelecting = (entry: EngineProfile | undefined) => {
    const known = new Set(engines.map(({ id }) => id));
    adopt(state.view);
    const at = entry ? engines.findIndex(({ id }) => entry.id ? id === entry.id : !known.has(id)) : -1;
    if (at >= 0) selected = at;
    load();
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
  /** Runs `command`, which changes the saved catalog; false when the core refused (an active engine
   *  game) or failed. A change is published apart from the command's result: true once the
   *  current view holds it. */
  const apply = async (command: Command): Promise<boolean> => {
    const kept = () => JSON.stringify(state.view && [state.view.settings.engine.engines, state.view.settings.engine.startup, state.view.settings.engine.category_order]);
    const before = kept();
    const result = await run(command);
    if (!result || result.type === "Refused") return false;
    while (result.type === "Done" && kept() === before) {
      const { promise, resolve } = Promise.withResolvers<void>();
      const stop = registerViewHandler(() => { stop(); resolve(); });
      await promise;
    }
    return true;
  };
  /** Saves the catalog and the start-up choice. */
  const persist = (next: EngineProfile[], nextStartup: EngineStartup) => apply({ type: "SaveEngineSettings", engines: next, startup: nextStartup });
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
  /** 保存修改: the draft into the catalog (an entry 从已下载资源新建 added where it stands). A refused
   *  or failed save keeps the draft. */
  const save = () => exclusive(async () => {
    const draft = read();
    if (!draft || ![width, height, komi].every((el) => el.reportValidity())) return false;
    // One default per category: the draft's takes over from the one of the category it is saved in.
    const kind = entryCategory(draft.category);
    const next = engines.map((entry, index) => index === selected ? draft : {
      ...entry,
      isDefault: draft.isDefault && entryCategory(entry.category) === kind ? false : entry.isDefault,
      startupDefault: !draft.startupDefault && entry.startupDefault,
    });
    // A typed password is staged first, as an engine this save starts looks it up when
    // connecting; a refused or failed save puts the previous one back.
    const settle = draft.ssh ? await remote.stagePassword() : null;
    const saved = (!draft.ssh || settle !== null) && await persist(next, startup);
    await settle?.(saved);
    if (saved) await settleIkatago(true);
    if (saved) {
      fresh = null;
      adoptSelecting(draft);
      itemAt(selected)?.scrollIntoView({ block: "nearest" });
    }
    return saved;
  });
  /** A catalog operation on the saved catalog; `change` edits the copy and returns the entry to
   *  select after it. A refusal (an active engine game) leaves the catalog and the page as they
   *  are. */
  const edit = (change: (list: EngineProfile[]) => EngineProfile | undefined) => exclusive(async () => {
    const next = engines.map((entry) => ({ ...entry }));
    const target = change(next);
    const saved = await persist(next, startup);
    if (saved) adoptSelecting(target);
    return saved;
  });
  /** Before the selection changes or the catalog does: an unsaved draft is saved or dropped
   *  (MoreEngines.checkSave); false when saving it failed. */
  const settled = async (): Promise<boolean> => {
    if (!dirty()) return true;
    if (await chooseSave(t("AutoSetup.navEngineList"), t("MoreEngines.saveHint3"), t("MoreEngines.saveHint"), t("MoreEngines.saveHint2"))) return save();
    discardDraft();
    return true;
  };
  /** Selects entry `index`, the same entry after the draft is settled (dropping an unsaved new
   *  entry moves the ones under it). */
  const select = async (index: number) => {
    if (index !== selected) {
      const id = engines[index]?.id;
      if (!(await settled())) return;
      const at = engines.findIndex((entry) => entry.id === id && entry !== fresh?.entry);
      selected = at >= 0 ? at : Math.min(index, engines.length - 1);
      load();
    }
    const item = itemAt(selected);
    item?.focus(); item?.scrollIntoView({ block: "nearest" });
  };
  const addEngine = async () => {
    if (!(await settled())) return;
    await edit((list) => {
      const blank: EngineProfile = { id: "", name: t("MoreEngines.newEngine"), command: "", initialCommand: "", startupDefault: false, preload: false, isDefault: list.length === 0, width: 19, height: 19, komi: "followRules" };
      list.unshift(blank);
      return blank;
    });
  };
  /** 从已下载资源新建: an entry for an installed engine package (the one this computer is
   *  recommended, else the first usable one), a downloaded weight (the recommended one, else the
   *  first) and the shared GTP config, made as 确认引擎配置 adds one (the core composes it). It stands
   *  under the selected entry, or in the Go group where another group's is selected, selected and
   *  unsaved, its name ready to edit; 保存修改 saves it and 放弃修改 drops it, as any draft. */
  const addFromResources = async () => {
    if (!(await settled())) return;
    const r = resourceView();
    if (!r || missingFiles().length) return;
    const usable = r.inventory.packages.filter((p) => p.usable);
    const recommended = r.recommendation?.packages.find((p) => p.recommended)?.assetId;
    const pkg = usable.find((p) => p.receipt.assetId === recommended) ?? usable[0];
    const model = r.recommendation?.models.find((m) => m.isDefault)?.id;
    const weight = r.inventory.weights.find((w) => !!model && w.catalogModelId === model) ?? r.inventory.weights[0];
    let entry: EngineProfile;
    try {
      entry = await engineFromResources({ assetId: pkg.receipt.assetId, executable: pkg.executable, config: r.inventory.gtpConfig!, backend: pkg.receipt.experimentalBackend, updateProfileId: null }, weight.path);
    } catch (key) {
      await message(t("Message.title"), resourceText(String(key)), "error");
      return;
    }
    // Something else began meanwhile (a draft typed, an operation): it is not overwritten.
    if (running || dirty()) return;
    fresh = { entry, after: engines[selected]?.id ?? null };
    placeFresh();
    selected = engines.indexOf(entry);
    load();
    itemAt(selected)?.scrollIntoView({ block: "nearest" });
    name.focus(); name.select();
  };
  /** 复制: the saved entry once more right below it, all but its identity, its name and the
   *  default mark; the copy's name is then ready to edit. */
  const copyEngine = async () => {
    const count = engines.length;
    // Dropping an unsaved new entry selects another: copying that one is not what was asked.
    if (selected < 0 || !(await settled()) || engines.length !== count) return;
    const at = selected;
    const copied = await edit((list) => {
      const copy = { ...structuredClone(list[at]), id: "", name: product("engineCopyName", list[at].name), startupDefault: false, isDefault: false };
      list.splice(at + 1, 0, copy);
      return copy;
    });
    if (copied) { name.focus(); name.select(); }
  };
  // 删除 removes the entry from the catalog: the danger button, after the draft is settled as for
  // every catalog operation, then its confirmation. Dropping an unsaved new entry ends it there: the
  // entry asked about is gone, and another is selected.
  const removeEngine = async () => {
    const count = engines.length;
    if (selected < 0 || !(await settled()) || engines.length !== count || !(await confirm(t("MoreEngines.deleteHint6"), t("MoreEngines.deleteHint5")))) return;
    const at = selected;
    await edit((list) => { list.splice(at, 1); return list[Math.min(at, list.length - 1)]; });
  };
  /** Moves entry `from` to `to` (Alt+↑/↓, a drag), as Java's 上移 / 下移 did: the selected entry's
   *  draft is settled first, as for every catalog operation, then the new order is saved at once.
   *  The selection and the default mark stay with their entries. */
  const moveEntry = async (from: number, to: number) => {
    const count = engines.length;
    // Dropping an unsaved new entry moves the others: the move is then not the one asked for.
    if (from < 0 || !(await settled()) || engines.length !== count) return;
    const target = Math.max(0, Math.min(engines.length - 1, to));
    if (target === from || from >= engines.length) return;
    const keep = selected;
    const moved = await edit((next) => {
      const chosen = next[keep];
      next.splice(target, 0, next.splice(from, 1)[0]);
      return chosen;
    });
    if (moved) itemAt(selected)?.focus();
  };
  /** Moves the group `kind` to place `to` among the groups shown, after the draft is settled (which
   *  may leave other groups: the move is then not the one asked for); saved at once. */
  const moveGroup = async (kind: EngineCategory, to: number) => {
    const shown = shownGroups();
    if (to < 0 || to >= shown.length || !(await settled()) || !same(shownGroups(), shown)) return;
    const moved = await exclusive(async () => {
      const saved = await apply({ type: "SetEngineCategoryOrder", order: movedGroup(groupOrder(), shown, kind, to) });
      if (saved) { adopt(state.view); load(); }
      return saved;
    });
    if (moved) list.querySelector<HTMLElement>(`[data-key="engine.groupGrip.${kind}"]`)?.focus();
  };
  const chooseStartup = (value: EngineStartup) => exclusive(async () => {
    const saved = await persist(engines.filter((entry) => entry !== fresh?.entry), value);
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
        width: entry.width, height: entry.height, komi: entry.komi, startupDefault: entry.startupDefault, isDefault: entry.isDefault, ssh: entry.ssh ?? null,
        category: entry.category ?? null,
      })),
      draft: { name: name.value, command: command.value, category: draftCategory() ?? null },
      // The list's category titles in order; 棋类's note and 默认引擎's line as shown.
      listGroups: [...list.querySelectorAll<HTMLElement>(".engine-list-group")].map((head) => head.textContent),
      categoryNote: categorySub.textContent, defaultSub: defaultSub.textContent,
      // The entry 从已下载资源新建 added and not saved yet: its index, or null.
      fresh: fresh && engines.indexOf(fresh.entry),
      // 程序 / 权重 / 配置 rows: what each shows (its name, the file the command names, its list's
      // groups and choices), null while hidden.
      files: Object.fromEntries(fileRows.map((item) => [item.key, item.row.hidden ? null : {
        title: item.title.textContent, path: item.named?.path ?? "", value: item.choice.value, enabled: !item.choice.disabled,
        groups: [...item.choice.querySelectorAll("optgroup")].map((group) => ({ label: group.label, options: [...group.querySelectorAll("option")].map((option) => ({ text: option.text, value: option.value })) })),
        last: item.choice.options[item.choice.options.length - 1]?.text ?? null,
      }])),
      // 新增's menu: open or not, its items (text, usable, the tooltip of one that is not, active).
      addMenu: {
        open: !addMenu.hidden, expanded: add.getAttribute("aria-expanded") === "true",
        items: [...addMenu.querySelectorAll<HTMLElement>(".mi")].map((item) => ({
          key: item.dataset.key, text: item.textContent, enabled: !item.classList.contains("disabled"), title: item.title, active: item.classList.contains("active"),
        })),
        box: addMenu.hidden ? null : (({ x, y, width, height }) => ({ x, y, w: width, h: height }))(addMenu.getBoundingClientRect()),
      },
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
      // The entries as listed: name (cut short?), tags, summary (a command line?) and its tooltip;
      // where the name's and the summary's text show (client coordinates).
      items: [...list.querySelectorAll<HTMLElement>(".engine-list-item")].map((item) => {
        const label = item.querySelector<HTMLElement>(".engine-list-item-name")!, line = item.querySelector<HTMLElement>(".engine-list-item-sum")!;
        const textBox = (el: HTMLElement) => {
          const range = document.createRange(); range.selectNodeContents(el);
          const text = range.getBoundingClientRect(), shown = el.getBoundingClientRect();
          const x = Math.max(text.left, shown.left), right = Math.min(text.right, shown.right);
          return { x, y: shown.top, w: Math.max(0, right - x), h: shown.height };
        };
        return {
          name: label.textContent, nameTitle: label.title, nameCut: label.scrollWidth > label.clientWidth + 1,
          tags: [...item.querySelectorAll(".setup-tag")].map((tag) => tag.textContent),
          summary: line.textContent, command: line.classList.contains("engine-list-command"), summaryTitle: line.title,
          gripTitle: item.querySelector<HTMLElement>(".engine-list-grip")!.title,
          nameBox: textBox(label), sumBox: textBox(line),
        };
      }),
      headTags: [...headTags.children].map((tag) => tag.textContent),
      // 按引擎设置线程: what the note under it says, and whether CFG / the benchmark can be chosen.
      thread: { note: policyStatus.textContent, choice: !threadSource.hidden },
      drag: drag && { from: drag.from, to: drag.to, line: !dropLine.hidden },
      groupDrag: groupDrag && { kind: groupDrag.kind, from: groupDrag.from, to: groupDrag.to, line: !dropLine.hidden },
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
    // An installed package's name in the summaries, and the 程序 / 权重 / 配置 lists, come with the
    // resources the view carries.
    update: (view) => {
      sync(view); updatePolicy(); showSummaries(); showKomi();
      for (const item of fileRows) if (!item.row.hidden) fillChoice(item);
      if (!addMenu.hidden) refreshAddMenu();
    },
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
      if (choice === 1) { discardDraft(); return true; }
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

/** The rows 选择引擎's list shows before it scrolls; a longer catalog gets the filter. */
const CHOOSER_ROWS = 10;

/** ChooseMoreEngine (and loadEngine at a manual start): picks a catalog entry for the foreground
 *  engine, or with `secondary` for the 双引擎模式 secondary slot (ChooseMoreEngine.createDialog(2)).
 *  Each entry is its 序号, name and tags (默认, 预加载, 远程, a board size or fixed komi) over its
 *  summary, as 引擎列表 shows it. As in Java's table no entry is chosen at first: a press chooses
 *  one, a double press or Enter loads it. A catalog longer than the list shows gets a filter on
 *  names, summaries and commands that keeps each entry's 序号. */
export async function chooseEngine(manual = false, secondary = false): Promise<void> {
  const engines = state.view?.settings.engine.engines ?? [];
  // The command lines as the engine menu shows them, credentials masked: what the list shows and
  // the filter matches. The profiles' own commands are only read (the summaries, the tags).
  const shownCommands = state.view?.engine.engines.map((entry) => entry.command) ?? [];
  const title = manual ? t("loadEngine.title") : t("ChooseMoreEngine.title");
  const body = document.createElement("div"); body.className = "engine-chooser";
  const list = document.createElement("div");
  list.className = "engine-chooser-list"; list.id = "engine-chooser-list"; list.dataset.key = "engine.chooser.list";
  list.setAttribute("role", "listbox"); list.setAttribute("aria-label", title); list.tabIndex = 0;
  const empty = document.createElement("p");
  empty.className = "engine-chooser-empty"; empty.textContent = product("engineChooserNoMatch"); empty.hidden = true;

  let selected = -1;
  let loading = false;
  /** Set once the filter has been typed in: from then on the list always has a choice to load. */
  let filtered = false;
  const rows = engines.map((entry, index) => {
    const item = document.createElement("div");
    item.className = "engine-chooser-item"; item.id = `engine-chooser-${index}`; item.dataset.key = `engine.chooser.row.${index}`;
    item.setAttribute("role", "option"); item.setAttribute("aria-selected", "false");
    const number = document.createElement("span"); number.className = "engine-chooser-index"; number.textContent = String(index + 1);
    const text = document.createElement("span"); text.className = "engine-list-item-text";
    const top = document.createElement("span"); top.className = "engine-list-item-line";
    const label = document.createElement("span"); label.className = "engine-list-item-name";
    label.textContent = label.title = entry.name;
    const marks = document.createElement("span"); marks.className = "engine-list-tags";
    top.append(label, marks);
    const command = shownCommands[index] ?? entry.command;
    const line = document.createElement("span"); line.className = "engine-list-item-sum"; line.title = command;
    text.append(top, line);
    item.append(number, text);
    item.onclick = () => choose(index);
    item.ondblclick = () => { choose(index); void load(); };
    return { entry, command, item, line, marks, haystack: "" };
  });
  list.append(...rows.map((row) => row.item), empty);

  const field = engines.length > CHOOSER_ROWS ? input("", "search") : null;
  const count = document.createElement("span"); count.className = "engine-chooser-count";
  if (field) {
    field.placeholder = product("engineChooserSearch"); field.dataset.key = "engine.chooser.search";
    field.setAttribute("aria-label", product("engineChooserSearch"));
    // The field drives the list (↑/↓, Enter): assistive technology hears the chosen entry from it.
    field.setAttribute("role", "combobox"); field.setAttribute("aria-controls", list.id);
    field.setAttribute("aria-expanded", "true"); field.setAttribute("aria-autocomplete", "list");
    const search = document.createElement("label"); search.className = "settings-search";
    search.append(icon("search"), field, count);
    body.append(search);
  }
  body.append(list);
  const primary = primaryButton(manual ? t("loadEngine.ok") : t("ChooseMoreEngine.ok"), () => void load());
  footer(body, { primary, cancel: button(t("loadEngine.noEngine"), () => void dialog.close()) });

  const choose = (index: number) => {
    if (selected >= 0) { rows[selected].item.classList.remove("selected"); rows[selected].item.setAttribute("aria-selected", "false"); }
    selected = index;
    primary.disabled = index < 0;
    const owners = field ? [list, field] : [list];
    if (index < 0) { for (const owner of owners) owner.removeAttribute("aria-activedescendant"); return; }
    const { item } = rows[index];
    item.classList.add("selected"); item.setAttribute("aria-selected", "true");
    for (const owner of owners) owner.setAttribute("aria-activedescendant", item.id);
    item.scrollIntoView({ block: "nearest" });
  };
  /** Shows the entries the filter matches; once the filter has been used, the choice goes to the
   *  first shown entry when the filter leaves out the chosen one (or none was chosen), so Enter
   *  loads what the list shows. */
  const filter = () => {
    const query = field?.value.trim().toLocaleLowerCase() ?? "";
    let shown = 0;
    for (const row of rows) {
      row.item.hidden = !!query && !row.haystack.includes(query);
      if (!row.item.hidden) shown++;
    }
    empty.hidden = shown > 0;
    count.textContent = query ? `${shown} / ${rows.length}` : String(rows.length);
    if (selected >= 0 && !rows[selected].item.hidden) return;
    choose(filtered ? rows.findIndex((row) => !row.item.hidden) : -1);
  };
  /** An entry's summary and tags, as the core's reading of its command (null before it answers)
   *  gives them, and the text the filter matches. */
  const show = (row: (typeof rows)[number], reading: CommandReading | null) => {
    const { text, command: raw } = summary({ ...row.entry, command: row.command }, reading?.files);
    setText(row.line, text); row.line.classList.toggle("engine-list-command", raw);
    showTags(row.marks, row.entry, !!reading?.remote, boardTags(row.entry));
    row.haystack = `${row.entry.name}\n${text}\n${row.command}`.toLocaleLowerCase();
  };
  for (const row of rows) {
    show(row, null);
    void readEngineCommand(row.entry).catch(() => null).then((reading) => { show(row, reading); filter(); });
  }
  filter();

  /** ↑/↓ (and in the list Home/End) move the choice among the shown entries; Enter loads it. */
  const keys = (e: KeyboardEvent, ends: boolean) => {
    if (e.isComposing) return;
    if (e.key === "Enter") { e.preventDefault(); void load(); return; }
    const shown = rows.flatMap((row, index) => (row.item.hidden ? [] : [index]));
    const at = shown.indexOf(selected);
    const to = e.key === "ArrowDown" ? shown[at < 0 ? 0 : Math.min(at + 1, shown.length - 1)]
      : e.key === "ArrowUp" ? shown[Math.max(at - 1, 0)]
      : ends && e.key === "Home" ? shown[0]
      : ends && e.key === "End" ? shown.at(-1)
      : undefined;
    if (to === undefined) return;
    e.preventDefault();
    choose(to);
  };
  list.addEventListener("keydown", (e) => keys(e, true));
  field?.addEventListener("keydown", (e) => keys(e, false));
  // While the filter narrows the list it keeps the height it had when typing began, so the dialog
  // does not shrink under the typing. Measured then, not at opening: a chooser opened at start-up
  // is built before the window has laid out.
  field?.addEventListener("input", () => {
    if (!list.style.height) list.style.height = `${list.getBoundingClientRect().height}px`;
    filtered = true;
    filter();
  });

  const dialog = formPanel(title, body);
  const load = async () => {
    if (selected < 0 || loading) return;
    // The chosen row keeps its entry's identity: the list may regroup while the chooser is open.
    const id = rows[selected].entry.id;
    const index = state.view?.settings.engine.engines.findIndex((entry) => entry.id === id) ?? -1;
    if (index < 0) return;
    loading = true;
    try {
      await run(secondary ? { type: "SwitchSecondaryEngine", index } : { type: "SwitchEngine", index });
      await dialog.close();
    } finally { loading = false; }
  };
  // The filter takes the focus where there is one, else the list.
  if (!field) list.focus();
  await dialog.closed;
}
