// Windows: start-up could not finish moving version 0.1.0's engines, logs and saved games from
// Roaming to the local app data folder (storage/migration.rs). Said once, before the first-use
// guide (startNotices.ts); the next start goes on.
import { registerViewHandler } from "./app";
import { message } from "./dialogs";
import { messageText } from "./errorText";
import { product, registerProduct, t } from "./i18n";
import { startNotice } from "./startNotices";

registerProduct({
  ZhCn: {
    dataMoveTitle: "0.1.0 版的数据未能移完",
    dataMoveUnfinished: "未能把 0.1.0 版的引擎、日志和存档全部移到本机的应用数据文件夹。数据没有丢失：已移动的在新文件夹里，其余的仍在原处。下次启动 LizzieYzy Next 时会继续移动；在此之前，用 0.1.0 版下载的引擎可能无法启动。",
  },
  ZhTw: {
    dataMoveTitle: "0.1.0 版的資料未能移完",
    dataMoveUnfinished: "未能把 0.1.0 版的引擎、記錄檔和存檔全部移到本機的應用程式資料資料夾。資料沒有遺失：已移動的在新資料夾裡，其餘的仍在原處。下次啟動 LizzieYzy Next 時會繼續移動；在此之前，用 0.1.0 版下載的引擎可能無法啟動。",
  },
  EnUs: {
    dataMoveTitle: "Data of version 0.1.0 not fully moved",
    dataMoveUnfinished: "LizzieYzy Next could not finish moving the engines, logs and saved games of version 0.1.0 to this computer's local app data folder. Nothing was lost: what was moved is in the new folder, and the rest is still in the old one. The move continues the next time LizzieYzy Next starts. Until then, engines downloaded with version 0.1.0 may not start.",
  },
  JaJp: {
    dataMoveTitle: "バージョン 0.1.0 のデータを移動しきれませんでした",
    dataMoveUnfinished: "バージョン 0.1.0 のエンジン、ログ、保存データを、このコンピューターのローカルのアプリデータフォルダーへ移動しきれませんでした。データは失われていません。移動済みのものは新しいフォルダーに、残りは元の場所にあります。次に LizzieYzy Next を起動したときに移動を続けます。それまでは、バージョン 0.1.0 でダウンロードしたエンジンが起動しないことがあります。",
  },
  KoKr: {
    dataMoveTitle: "0.1.0 버전의 데이터를 다 옮기지 못했습니다",
    dataMoveUnfinished: "0.1.0 버전의 엔진, 로그, 저장 데이터를 이 컴퓨터의 로컬 앱 데이터 폴더로 모두 옮기지 못했습니다. 데이터는 손실되지 않았습니다. 옮겨진 것은 새 폴더에, 나머지는 원래 위치에 있습니다. 다음에 LizzieYzy Next를 시작할 때 이어서 옮깁니다. 그때까지 0.1.0 버전에서 다운로드한 엔진이 시작되지 않을 수 있습니다.",
  },
  ThTh: {
    dataMoveTitle: "ย้ายข้อมูลของเวอร์ชัน 0.1.0 ไม่ครบ",
    dataMoveUnfinished: "ย้ายเอนจิน ล็อก และเกมที่บันทึกไว้ของเวอร์ชัน 0.1.0 ไปยังโฟลเดอร์ข้อมูลแอปในเครื่องนี้ได้ไม่ครบ ข้อมูลไม่ได้สูญหาย ส่วนที่ย้ายแล้วอยู่ในโฟลเดอร์ใหม่ ส่วนที่เหลือยังอยู่ที่เดิม และจะย้ายต่อเมื่อเปิด LizzieYzy Next ครั้งถัดไป ระหว่างนี้เอนจินที่ดาวน์โหลดด้วยเวอร์ชัน 0.1.0 อาจเริ่มทำงานไม่ได้",
  },
});

registerViewHandler((view) => {
  if (view.data_move_unfinished) startNotice(message(product("dataMoveTitle"), product("dataMoveUnfinished"), "warning"));
  if (view.migration_save_error) startNotice(message(t("Message.title"), messageText(view.migration_save_error), "warning"));
});
