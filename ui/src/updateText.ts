// Why the last of an update package's download addresses failed (`SourceFailure`), the line that
// follows 无法下载更新文件 when no address delivered the package; and the portable update that
// stopped at a link or junction in the program folder.
import type { SourceFailure, UpdateError } from "./contract/generated";
import { product, registerProduct } from "./i18n/index.ts";

registerProduct({
  ZhCn: {
    updateLastUnreachable: "最后尝试的下载地址无法连接。",
    updateLastTimedOut: "最后尝试的下载地址没有及时响应。",
    updateLastNotFound: "最后尝试的下载地址上没有这个文件（HTTP {0}）。",
    updateLastHttp: "最后尝试的下载地址返回了错误（HTTP {0}）。",
    updateLastInterrupted: "从最后尝试的下载地址下载时中途断开了。",
    updateLastIntercepted: "连接最后尝试的下载地址时，HTTPS 连接被本机软件或网络拦截。",
    updateLastWrongSize: "从最后尝试的下载地址得到的文件大小不对。",
  },
  ZhTw: {
    updateLastUnreachable: "最後嘗試的下載位址無法連線。",
    updateLastTimedOut: "最後嘗試的下載位址沒有及時回應。",
    updateLastNotFound: "最後嘗試的下載位址上沒有這個檔案（HTTP {0}）。",
    updateLastHttp: "最後嘗試的下載位址傳回了錯誤（HTTP {0}）。",
    updateLastInterrupted: "從最後嘗試的下載位址下載時中途中斷了。",
    updateLastIntercepted: "連線最後嘗試的下載位址時，HTTPS 連線被本機軟體或網路攔截。",
    updateLastWrongSize: "從最後嘗試的下載位址取得的檔案大小不對。",
  },
  EnUs: {
    updateLastUnreachable: "The last download address tried could not be reached.",
    updateLastTimedOut: "The last download address tried did not answer in time.",
    updateLastNotFound: "The file is not at the last download address tried (HTTP {0}).",
    updateLastHttp: "The last download address tried returned an error (HTTP {0}).",
    updateLastInterrupted: "The download from the last address tried broke off part-way.",
    updateLastIntercepted: "The HTTPS connection to the last download address tried was intercepted by software on this computer or by the network.",
    updateLastWrongSize: "The file from the last download address tried had the wrong size.",
  },
  JaJp: {
    updateLastUnreachable: "最後に試したダウンロード先に接続できませんでした。",
    updateLastTimedOut: "最後に試したダウンロード先から時間内に応答がありませんでした。",
    updateLastNotFound: "最後に試したダウンロード先にファイルがありません（HTTP {0}）。",
    updateLastHttp: "最後に試したダウンロード先がエラーを返しました（HTTP {0}）。",
    updateLastInterrupted: "最後に試したダウンロード先からのダウンロードが途中で切れました。",
    updateLastIntercepted: "最後に試したダウンロード先への HTTPS 接続が、このコンピューターのソフトウェアまたはネットワークに遮断されました。",
    updateLastWrongSize: "最後に試したダウンロード先から取得したファイルのサイズが正しくありません。",
  },
  KoKr: {
    updateLastUnreachable: "마지막으로 시도한 다운로드 주소에 연결할 수 없습니다.",
    updateLastTimedOut: "마지막으로 시도한 다운로드 주소가 제때 응답하지 않았습니다.",
    updateLastNotFound: "마지막으로 시도한 다운로드 주소에 파일이 없습니다(HTTP {0}).",
    updateLastHttp: "마지막으로 시도한 다운로드 주소가 오류를 반환했습니다(HTTP {0}).",
    updateLastInterrupted: "마지막으로 시도한 다운로드 주소에서 다운로드가 중간에 끊겼습니다.",
    updateLastIntercepted: "마지막으로 시도한 다운로드 주소로의 HTTPS 연결이 이 컴퓨터의 소프트웨어나 네트워크에 의해 가로채졌습니다.",
    updateLastWrongSize: "마지막으로 시도한 다운로드 주소에서 받은 파일의 크기가 맞지 않습니다.",
  },
  ThTh: {
    updateLastUnreachable: "เชื่อมต่อที่อยู่ดาวน์โหลดที่ลองล่าสุดไม่ได้",
    updateLastTimedOut: "ที่อยู่ดาวน์โหลดที่ลองล่าสุดไม่ตอบกลับภายในเวลาที่กำหนด",
    updateLastNotFound: "ไม่มีไฟล์นี้ที่ที่อยู่ดาวน์โหลดที่ลองล่าสุด (HTTP {0})",
    updateLastHttp: "ที่อยู่ดาวน์โหลดที่ลองล่าสุดส่งข้อผิดพลาดกลับมา (HTTP {0})",
    updateLastInterrupted: "การดาวน์โหลดจากที่อยู่ที่ลองล่าสุดขาดกลางคัน",
    updateLastIntercepted: "การเชื่อมต่อ HTTPS ไปยังที่อยู่ดาวน์โหลดที่ลองล่าสุดถูกซอฟต์แวร์ในเครื่องนี้หรือเครือข่ายสกัดกั้น",
    updateLastWrongSize: "ไฟล์ที่ได้จากที่อยู่ดาวน์โหลดที่ลองล่าสุดมีขนาดไม่ถูกต้อง",
  },
});

/** The sentence for why the last address failed; nothing more to say for `Other`. */
export function lastAddressText(failure: SourceFailure): string | null {
  switch (failure.type) {
    case "Unreachable": return product("updateLastUnreachable");
    case "TimedOut": return product("updateLastTimedOut");
    case "Http": return product(failure.status === 404 || failure.status === 410 ? "updateLastNotFound" : "updateLastHttp", String(failure.status));
    case "Interrupted": return product("updateLastInterrupted");
    case "Intercepted": return product("updateLastIntercepted");
    case "WrongSize": return product("updateLastWrongSize");
    case "Other": return null;
  }
}

registerProduct({
  ZhCn: {
    updateErrorLink: "更新已在“{0}”处停止：它是链接或目录联接，经它更新可能改动程序文件夹以外的文件。已恢复原文件，当前程序未改变。请把它换成普通文件夹或文件后重试，或打开 Release 页面手动下载。",
    updateErrorUnrecoveredLink: "上次更新没有完成，部分原文件暂未恢复：“{0}”是链接或目录联接，经它恢复可能改动程序文件夹以外的文件。请把它换成普通文件夹或文件后重新启动本程序；仍有问题请从 Release 页面重新下载程序。",
  },
  ZhTw: {
    updateErrorLink: "更新已在「{0}」處停止：它是連結或目錄連接，經由它更新可能變更程式資料夾以外的檔案。已還原原檔案，目前的程式未改變。請把它換成一般資料夾或檔案後重試，或開啟 Release 頁面手動下載。",
    updateErrorUnrecoveredLink: "上次更新沒有完成，部分原檔案暫未還原：「{0}」是連結或目錄連接，經由它還原可能變更程式資料夾以外的檔案。請把它換成一般資料夾或檔案後重新啟動本程式；仍有問題請從 Release 頁面重新下載程式。",
  },
  EnUs: {
    updateErrorLink: "The update stopped at {0}: it is a link or a junction, and updating through it could change files outside the program's folder. The original files were restored; the program is unchanged. Replace it with an ordinary folder or file and retry, or download the update from the Release page.",
    updateErrorUnrecoveredLink: "The last update did not finish, and some original files could not be restored yet: {0} is a link or a junction, and restoring through it could change files outside the program's folder. Replace it with an ordinary folder or file and start this program again; if the problem remains, download the program again from the Release page.",
  },
  JaJp: {
    updateErrorLink: "「{0}」で更新を中止しました。ここはリンクまたはジャンクションで、これを経由して更新するとプログラムのフォルダー外のファイルが変更されるおそれがあります。元のファイルを復元したため、プログラムは変更されていません。通常のフォルダーまたはファイルに置き換えてから再試行するか、Release ページから手動でダウンロードしてください。",
    updateErrorUnrecoveredLink: "前回の更新が完了せず、一部の元のファイルをまだ復元できていません。「{0}」はリンクまたはジャンクションで、これを経由して復元するとプログラムのフォルダー外のファイルが変更されるおそれがあります。通常のフォルダーまたはファイルに置き換えてから、本プログラムを再起動してください。解決しない場合は Release ページからプログラムを再ダウンロードしてください。",
  },
  KoKr: {
    updateErrorLink: "'{0}'에서 업데이트를 중단했습니다. 이 위치는 링크 또는 정션이어서, 이를 거쳐 업데이트하면 프로그램 폴더 밖의 파일이 바뀔 수 있습니다. 원래 파일을 복구했으며 현재 프로그램은 변경되지 않았습니다. 일반 폴더나 파일로 바꾼 뒤 다시 시도하거나 Release 페이지에서 직접 다운로드하세요.",
    updateErrorUnrecoveredLink: "지난 업데이트가 완료되지 않아 일부 원래 파일을 아직 복구하지 못했습니다. '{0}'은(는) 링크 또는 정션이어서, 이를 거쳐 복구하면 프로그램 폴더 밖의 파일이 바뀔 수 있습니다. 일반 폴더나 파일로 바꾼 뒤 이 프로그램을 다시 시작하세요. 문제가 계속되면 Release 페이지에서 프로그램을 다시 다운로드하세요.",
  },
  ThTh: {
    updateErrorLink: "หยุดการอัปเดตที่ “{0}” เพราะตำแหน่งนี้เป็นลิงก์หรือจังก์ชัน การอัปเดตผ่านตำแหน่งนี้อาจเปลี่ยนไฟล์นอกโฟลเดอร์ของโปรแกรม กู้คืนไฟล์เดิมแล้ว และโปรแกรมปัจจุบันไม่มีการเปลี่ยนแปลง โปรดเปลี่ยนให้เป็นโฟลเดอร์หรือไฟล์ธรรมดาแล้วลองอีกครั้ง หรือดาวน์โหลดเองจากหน้า Release",
    updateErrorUnrecoveredLink: "การอัปเดตครั้งก่อนไม่เสร็จสมบูรณ์ และยังกู้คืนไฟล์เดิมบางส่วนไม่ได้ เพราะ “{0}” เป็นลิงก์หรือจังก์ชัน การกู้คืนผ่านตำแหน่งนี้อาจเปลี่ยนไฟล์นอกโฟลเดอร์ของโปรแกรม โปรดเปลี่ยนให้เป็นโฟลเดอร์หรือไฟล์ธรรมดา แล้วเปิดโปรแกรมนี้ใหม่ หากยังมีปัญหา โปรดดาวน์โหลดโปรแกรมใหม่จากหน้า Release",
  },
});

/** A portable update that met a link or junction in the program folder, at `location`: `Link`,
 *  the update stopped and the original files were put back; `Unrecovered`, a file could not be
 *  put back through it. Other failures have no location. */
export function linkStopText(error: UpdateError, location: string | null): string | null {
  if (location === null) return null;
  switch (error) {
    case "Link": return product("updateErrorLink", location);
    case "Unrecovered": return product("updateErrorUnrecoveredLink", location);
    default: return null;
  }
}
