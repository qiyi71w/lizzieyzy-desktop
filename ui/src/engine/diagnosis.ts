import type { StartupDiagnosis } from "../contract/generated";
import { format, product, registerProduct, t } from "../i18n";

// Windows error 206 while an engine loads a DLL: what to do, with the names of 设置引擎
// (MoreEngines.title) and its 命令行 (MoreEngines.lblCommand). Java's text sends the user to a
// portable package, which does not hold this product's engines. An ONNX Runtime older than the
// package's: Windows preferred a same-named system DLL, which an inherited "prefer System32"
// launch policy causes and a launch from the Start menu or File Explorer does not carry.
registerProduct({
  ZhCn: {
    enginePathTooLong: "Windows 报告路径过长（错误 206），引擎未能启动。请把引擎所在的整个文件夹（连同其中的 DLL）移到路径更短的位置，例如 C:\\katago，然后在“设置引擎”中把命令行改为新路径。不要单独移动其中的 DLL。",
    engineOldOnnxRuntime: "KataGo 加载了旧版 ONNX Runtime（{0}），不是引擎包自带的版本，因此无法启动。本应用由浏览器下载列表等其他程序直接打开时，Windows 可能让引擎优先使用系统目录里的同名文件。请关闭本应用，从开始菜单或文件资源管理器重新打开。",
  },
  ZhTw: {
    enginePathTooLong: "Windows 回報路徑過長（錯誤 206），引擎未能啟動。請把引擎所在的整個資料夾（連同其中的 DLL）移到路徑更短的位置，例如 C:\\katago，然後在「設定引擎」中把命令列改為新路徑。不要單獨移動其中的 DLL。",
    engineOldOnnxRuntime: "KataGo 載入了舊版 ONNX Runtime（{0}），不是引擎套件附帶的版本，因此無法啟動。本應用程式由瀏覽器下載清單等其他程式直接開啟時，Windows 可能讓引擎優先使用系統資料夾裡的同名檔案。請關閉本應用程式，從開始功能表或檔案總管重新開啟。",
  },
  EnUs: {
    enginePathTooLong: "Windows reported a path that is too long (error 206), so the engine could not start. Move the engine's whole folder, with the DLLs in it, to a shorter path such as C:\\katago, then change its command in Engine Management to the new path. Do not move the DLLs on their own.",
    engineOldOnnxRuntime: "KataGo loaded an older ONNX Runtime ({0}) instead of the one in its engine package, so it could not start. When another program, such as a browser’s download list, opens this app, Windows may make the engine prefer same-named files in the system folder. Close this app and open it again from the Start menu or File Explorer.",
  },
  JaJp: {
    enginePathTooLong: "Windows がパスが長すぎると報告したため（エラー 206）、エンジンを起動できませんでした。エンジンのあるフォルダーを中の DLL ごと C:\\katago などの短いパスに移動し、「エンジン管理」でコマンドを新しいパスに変更してください。DLL だけを移動しないでください。",
    engineOldOnnxRuntime: "KataGo がエンジンパッケージ付属のものではなく古い ONNX Runtime（{0}）を読み込んだため、起動できませんでした。ブラウザーのダウンロード一覧など別のプログラムからこのアプリを開くと、Windows がエンジンにシステムフォルダーの同名ファイルを優先させることがあります。このアプリを閉じ、スタートメニューまたはエクスプローラーから開き直してください。",
  },
  KoKr: {
    enginePathTooLong: "Windows에서 경로가 너무 길다고 보고하여(오류 206) 엔진을 시작하지 못했습니다. 엔진이 있는 폴더 전체를 안의 DLL과 함께 C:\\katago처럼 경로가 짧은 곳으로 옮긴 뒤 '인공지능 엔진 설정'에서 명령어를 새 경로로 바꾸세요. DLL만 따로 옮기지 마세요.",
    engineOldOnnxRuntime: "KataGo가 엔진 패키지에 포함된 것이 아닌 이전 버전 ONNX Runtime({0})을 불러와 시작하지 못했습니다. 브라우저의 다운로드 목록 같은 다른 프로그램에서 이 앱을 열면 Windows가 엔진에 시스템 폴더의 같은 이름 파일을 우선 사용하게 할 수 있습니다. 이 앱을 닫고 시작 메뉴나 파일 탐색기에서 다시 여세요.",
  },
  ThTh: {
    enginePathTooLong: "Windows รายงานว่าเส้นทางยาวเกินไป (ข้อผิดพลาด 206) จึงเริ่มเอนจินไม่ได้ ให้ย้ายโฟลเดอร์ของเอนจินทั้งโฟลเดอร์พร้อมไฟล์ DLL ข้างในไปยังเส้นทางที่สั้นกว่า เช่น C:\\katago แล้วแก้คำสั่งใน “การจัดการเครื่องยนต์” เป็นเส้นทางใหม่ อย่าย้ายเฉพาะไฟล์ DLL",
    engineOldOnnxRuntime: "KataGo โหลด ONNX Runtime รุ่นเก่า ({0}) แทนรุ่นที่มากับแพ็กเกจเอนจิน จึงเริ่มทำงานไม่ได้ เมื่อโปรแกรมอื่น เช่น รายการดาวน์โหลดของเบราว์เซอร์ เป็นผู้เปิดแอปนี้ Windows อาจให้เอนจินใช้ไฟล์ชื่อเดียวกันในโฟลเดอร์ระบบก่อน ให้ปิดแอปนี้แล้วเปิดใหม่จากเมนู Start หรือ File Explorer",
  },
});

/** What to do about an engine start that failed for a known reason: Windows error 206, an ONNX
 *  Runtime older than the package's, or a packaged engine too new for this macOS
 *  (MacOsEngineCompatibility, KataGoSetup.macos.minimumVersion). */
export function diagnosisText(diagnosis: StartupDiagnosis): string {
  switch (diagnosis.type) {
    case "PathTooLong": return product("enginePathTooLong");
    case "OldOnnxRuntime": return product("engineOldOnnxRuntime", diagnosis.loaded);
    case "MacOsTooOld": return format(t("KataGoSetup.macos.minimumVersion"), diagnosis.minimum, diagnosis.actual);
  }
}
