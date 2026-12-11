import type { StartupDiagnosis } from "../contract/generated";
import { format, product, registerProduct, t } from "../i18n";

// Windows error 206 while an engine loads a DLL: what to do, with the names of 设置引擎
// (MoreEngines.title) and its 命令行 (MoreEngines.lblCommand). Java's text sends the user to a
// portable package, which does not hold this product's engines. An ONNX Runtime older than the
// engine needs: the output proves only the version; on Windows an inherited "prefer System32"
// launch policy makes a same-named system DLL win, which a launch from the Start menu or File
// Explorer does not carry.
registerProduct({
  ZhCn: {
    enginePathTooLong: "Windows 报告路径过长（错误 206），引擎未能启动。请把引擎所在的整个文件夹（连同其中的 DLL）移到路径更短的位置，例如 C:\\katago，然后在“设置引擎”中把命令行改为新路径。不要单独移动其中的 DLL。",
    engineOldOnnxRuntime: "KataGo 加载的 ONNX Runtime（{0}）比它需要的版本旧，因此无法启动。在 Windows 上，如果本应用是由浏览器下载列表等其他程序直接打开的，引擎可能会优先使用系统目录里的旧版同名文件；请关闭本应用，从开始菜单或文件资源管理器重新打开。",
    engineNvidiaRuntimeMissing: "缺少英伟达加速运行库，引擎没有启动。请在“{0}”的“{1}”页安装；如果已在这台电脑上安装，请把下列文件所在的文件夹加入系统 PATH，然后重启本应用：",
    engineIkatagoPasswordMissing: "{0} 没有已保存的 iKataGo 密码，引擎没有启动。请用“{1}”重新输入密码，保存后再启动。",
    engineIkatagoUserNameMissing: "这条 iKataGo 命令没有 --username，找不到已保存的密码，引擎没有启动。请用“{0}”重新生成命令，保存后再启动。",
  },
  ZhTw: {
    enginePathTooLong: "Windows 回報路徑過長（錯誤 206），引擎未能啟動。請把引擎所在的整個資料夾（連同其中的 DLL）移到路徑更短的位置，例如 C:\\katago，然後在「設定引擎」中把命令列改為新路徑。不要單獨移動其中的 DLL。",
    engineOldOnnxRuntime: "KataGo 載入的 ONNX Runtime（{0}）比它需要的版本舊，因此無法啟動。在 Windows 上，如果本應用程式是由瀏覽器下載清單等其他程式直接開啟的，引擎可能會優先使用系統資料夾裡的舊版同名檔案；請關閉本應用程式，從開始功能表或檔案總管重新開啟。",
    engineNvidiaRuntimeMissing: "缺少 NVIDIA 執行環境，引擎沒有啟動。請在「{0}」的「{1}」頁安裝；如果已在這台電腦上安裝，請把下列檔案所在的資料夾加入系統 PATH，然後重新啟動本應用程式：",
    engineIkatagoPasswordMissing: "{0} 沒有已儲存的 iKataGo 密碼，引擎沒有啟動。請用「{1}」重新輸入密碼，儲存後再啟動。",
    engineIkatagoUserNameMissing: "這條 iKataGo 命令沒有 --username，找不到已儲存的密碼，引擎沒有啟動。請用「{0}」重新產生命令，儲存後再啟動。",
  },
  EnUs: {
    enginePathTooLong: "Windows reported a path that is too long (error 206), so the engine could not start. Move the engine's whole folder, with the DLLs in it, to a shorter path such as C:\\katago, then change its command in Engine Management to the new path. Do not move the DLLs on their own.",
    engineOldOnnxRuntime: "KataGo loaded ONNX Runtime {0}, older than the version it needs, so it could not start. On Windows, when another program such as a browser’s download list opened this app, the engine may prefer an older same-named file in the system folder; close this app and open it again from the Start menu or File Explorer.",
    engineNvidiaRuntimeMissing: "The NVIDIA runtime is missing, so the engine was not started. Install it on the {1} page of {0}; if it is already installed on this computer, add the folder that holds the files below to the system PATH, then restart this app:",
    engineIkatagoPasswordMissing: "No iKataGo password is saved for {0}, so the engine was not started. Use “{1}” to enter the password again, save, then start the engine.",
    engineIkatagoUserNameMissing: "This iKataGo command has no --username, so no saved password can be found and the engine was not started. Use “{0}” to make the command again, save, then start the engine.",
  },
  JaJp: {
    enginePathTooLong: "Windows がパスが長すぎると報告したため（エラー 206）、エンジンを起動できませんでした。エンジンのあるフォルダーを中の DLL ごと C:\\katago などの短いパスに移動し、「エンジン管理」でコマンドを新しいパスに変更してください。DLL だけを移動しないでください。",
    engineOldOnnxRuntime: "KataGo が読み込んだ ONNX Runtime（{0}）が必要なバージョンより古いため、起動できませんでした。Windows では、ブラウザーのダウンロード一覧など別のプログラムからこのアプリを開くと、エンジンがシステムフォルダーにある古い同名ファイルを優先して使うことがあります。このアプリを閉じ、スタートメニューまたはエクスプローラーから開き直してください。",
    engineNvidiaRuntimeMissing: "NVIDIA ランタイムがないため、エンジンを起動しませんでした。「{0}」の「{1}」ページでインストールしてください。すでにこのコンピューターにインストールしている場合は、次のファイルがあるフォルダーをシステムの PATH に追加してから、このアプリを再起動してください：",
    engineIkatagoPasswordMissing: "{0} には保存済みの iKataGo パスワードがないため、エンジンを起動しませんでした。「{1}」でパスワードを入力し直し、保存してから起動してください。",
    engineIkatagoUserNameMissing: "この iKataGo コマンドには --username がないため、保存済みのパスワードが見つからず、エンジンを起動しませんでした。「{0}」でコマンドを作り直し、保存してから起動してください。",
  },
  KoKr: {
    enginePathTooLong: "Windows에서 경로가 너무 길다고 보고하여(오류 206) 엔진을 시작하지 못했습니다. 엔진이 있는 폴더 전체를 안의 DLL과 함께 C:\\katago처럼 경로가 짧은 곳으로 옮긴 뒤 '인공지능 엔진 설정'에서 명령어를 새 경로로 바꾸세요. DLL만 따로 옮기지 마세요.",
    engineOldOnnxRuntime: "KataGo가 불러온 ONNX Runtime({0})이 필요한 버전보다 오래되어 시작하지 못했습니다. Windows에서 브라우저의 다운로드 목록 같은 다른 프로그램으로 이 앱을 열면 엔진이 시스템 폴더에 있는 오래된 같은 이름 파일을 우선 사용할 수 있습니다. 이 앱을 닫고 시작 메뉴나 파일 탐색기에서 다시 여세요.",
    engineNvidiaRuntimeMissing: "NVIDIA 런타임이 없어 엔진을 시작하지 않았습니다. '{0}'의 '{1}' 페이지에서 설치하세요. 이미 이 컴퓨터에 설치했다면 아래 파일이 있는 폴더를 시스템 PATH에 추가한 뒤 앱을 다시 시작하세요:",
    engineIkatagoPasswordMissing: "{0}에 저장된 iKataGo 비밀번호가 없어 엔진을 시작하지 않았습니다. '{1}'(으)로 비밀번호를 다시 입력하고 저장한 뒤 시작하세요.",
    engineIkatagoUserNameMissing: "이 iKataGo 명령에 --username이 없어 저장된 비밀번호를 찾을 수 없으므로 엔진을 시작하지 않았습니다. '{0}'(으)로 명령을 다시 만들고 저장한 뒤 시작하세요.",
  },
  ThTh: {
    enginePathTooLong: "Windows รายงานว่าเส้นทางยาวเกินไป (ข้อผิดพลาด 206) จึงเริ่มเอนจินไม่ได้ ให้ย้ายโฟลเดอร์ของเอนจินทั้งโฟลเดอร์พร้อมไฟล์ DLL ข้างในไปยังเส้นทางที่สั้นกว่า เช่น C:\\katago แล้วแก้คำสั่งใน “การจัดการเอนจิน” เป็นเส้นทางใหม่ อย่าย้ายเฉพาะไฟล์ DLL",
    engineOldOnnxRuntime: "ONNX Runtime ที่ KataGo โหลด ({0}) เก่ากว่ารุ่นที่ต้องใช้ จึงเริ่มทำงานไม่ได้ บน Windows เมื่อโปรแกรมอื่น เช่น รายการดาวน์โหลดของเบราว์เซอร์ เป็นผู้เปิดแอปนี้ เอนจินอาจใช้ไฟล์ชื่อเดียวกันรุ่นเก่าในโฟลเดอร์ระบบก่อน ให้ปิดแอปนี้แล้วเปิดใหม่จากเมนู Start หรือ File Explorer",
    engineNvidiaRuntimeMissing: "ไม่พบ NVIDIA รันไทม์ จึงไม่ได้เริ่มเอนจิน ให้ติดตั้งในหน้า “{1}” ของ “{0}” หากติดตั้งไว้ในเครื่องนี้แล้ว ให้เพิ่มโฟลเดอร์ที่มีไฟล์ต่อไปนี้ลงใน PATH ของระบบ แล้วเริ่มแอปนี้ใหม่:",
    engineIkatagoPasswordMissing: "ไม่มีรหัสผ่าน iKataGo ที่บันทึกไว้สำหรับ {0} จึงไม่ได้เริ่มเอนจิน โปรดใช้ “{1}” ป้อนรหัสผ่านอีกครั้ง บันทึก แล้วเริ่มเอนจิน",
    engineIkatagoUserNameMissing: "คำสั่ง iKataGo นี้ไม่มี --username จึงหารหัสผ่านที่บันทึกไว้ไม่พบ และไม่ได้เริ่มเอนจิน โปรดใช้ “{0}” สร้างคำสั่งใหม่ บันทึก แล้วเริ่มเอนจิน",
  },
});

/** A packaged NVIDIA engine refused without its runtime (ensureBundledRuntimeReady): where to
 *  install it (英伟达显卡提速组件 in 引擎设置) or what to do on the system PATH. The missing files
 *  follow on the next line, here and in a command error (`product.nvidiaRuntimeMissing`). */
export function nvidiaRuntimeMissingText(): string {
  return product("engineNvidiaRuntimeMissing", product("engineSettingsTitle"), t("AutoSetup.navAcceleration"));
}

/** What to do about an engine start that failed for a known reason: Windows error 206, an ONNX
 *  Runtime older than the package's, a packaged engine too new for this macOS
 *  (MacOsEngineCompatibility, KataGoSetup.macos.minimumVersion), a packaged NVIDIA engine
 *  without its runtime, or an iKataGo command without its saved password (scan it again with
 *  自动生成 in the engine list). */
export function diagnosisText(diagnosis: StartupDiagnosis): string {
  switch (diagnosis.type) {
    case "PathTooLong": return product("enginePathTooLong");
    case "OldOnnxRuntime": return product("engineOldOnnxRuntime", diagnosis.loaded);
    case "MacOsTooOld": return format(t("KataGoSetup.macos.minimumVersion"), diagnosis.minimum, diagnosis.actual);
    case "NvidiaRuntimeMissing": return `${nvidiaRuntimeMissingText()}\n${diagnosis.missing.join(", ")}`;
    case "IkatagoPasswordMissing": return diagnosis.user_name === null
      ? product("engineIkatagoUserNameMissing", t("MoreEngines.scan"))
      : product("engineIkatagoPasswordMissing", diagnosis.user_name, t("MoreEngines.scan"));
  }
}
