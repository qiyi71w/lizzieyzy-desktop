// Windows: start-up could not finish moving version 0.1.0's engines, logs and saved games from
// Roaming to the local app data folder (storage/migration.rs). Said once; the next start goes on.
import { registerViewHandler } from "./app";
import { message } from "./dialogs";
import { product, registerProduct } from "./i18n";

registerProduct({
  ZhCn: {
    dataMoveTitle: "0.1.0 版的数据未能移完",
    dataMoveUnfinished: "未能把 0.1.0 版的引擎、日志和存档全部移到本机的应用数据文件夹。没有删除任何文件，下次启动 LizzieYzy Next 时会继续移动；在此之前，用 0.1.0 版下载的引擎可能无法启动。",
  },
  ZhTw: {
    dataMoveTitle: "0.1.0 版的資料未能移完",
    dataMoveUnfinished: "未能把 0.1.0 版的引擎、記錄檔和存檔全部移到本機的應用程式資料資料夾。沒有刪除任何檔案，下次啟動 LizzieYzy Next 時會繼續移動；在此之前，用 0.1.0 版下載的引擎可能無法啟動。",
  },
  EnUs: {
    dataMoveTitle: "Data of version 0.1.0 not fully moved",
    dataMoveUnfinished: "LizzieYzy Next could not finish moving the engines, logs and saved games of version 0.1.0 to this computer's local app data folder. No files were deleted, and the move continues the next time LizzieYzy Next starts. Until then, engines downloaded with version 0.1.0 may not start.",
  },
  JaJp: {
    dataMoveTitle: "バージョン 0.1.0 のデータを移動しきれませんでした",
    dataMoveUnfinished: "バージョン 0.1.0 のエンジン、ログ、保存データを、このコンピューターのローカルのアプリデータフォルダーへ移動しきれませんでした。削除されたファイルはありません。次に LizzieYzy Next を起動したときに移動を続けます。それまでは、バージョン 0.1.0 でダウンロードしたエンジンが起動しないことがあります。",
  },
  KoKr: {
    dataMoveTitle: "0.1.0 버전의 데이터를 다 옮기지 못했습니다",
    dataMoveUnfinished: "0.1.0 버전의 엔진, 로그, 저장 데이터를 이 컴퓨터의 로컬 앱 데이터 폴더로 모두 옮기지 못했습니다. 삭제된 파일은 없으며, 다음에 LizzieYzy Next를 시작할 때 이어서 옮깁니다. 그때까지 0.1.0 버전에서 다운로드한 엔진이 시작되지 않을 수 있습니다.",
  },
  ThTh: {
    dataMoveTitle: "ย้ายข้อมูลของเวอร์ชัน 0.1.0 ไม่ครบ",
    dataMoveUnfinished: "ย้ายเอนจิน ล็อก และเกมที่บันทึกไว้ของเวอร์ชัน 0.1.0 ไปยังโฟลเดอร์ข้อมูลแอปในเครื่องนี้ได้ไม่ครบ ไม่มีไฟล์ใดถูกลบ และจะย้ายต่อเมื่อเปิด LizzieYzy Next ครั้งถัดไป ระหว่างนี้เอนจินที่ดาวน์โหลดด้วยเวอร์ชัน 0.1.0 อาจเริ่มทำงานไม่ได้",
  },
});

registerViewHandler((view) => {
  if (view.data_move_unfinished) void message(product("dataMoveTitle"), product("dataMoveUnfinished"), "warning");
});
