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
    updateLastTls: "与最后尝试的下载地址建立安全连接失败，或它的证书无效。",
    updateLastRedirect: "最后尝试的下载地址把下载转到了不允许的网站，已拒绝。",
    updateLastRange: "最后尝试的下载地址没能正确接着下载剩下的部分。",
    updateLastContent: "最后尝试的下载地址返回的是网页或其他内容，不是这个文件。",
  },
  ZhTw: {
    updateLastUnreachable: "最後嘗試的下載位址無法連線。",
    updateLastTimedOut: "最後嘗試的下載位址沒有及時回應。",
    updateLastNotFound: "最後嘗試的下載位址上沒有這個檔案（HTTP {0}）。",
    updateLastHttp: "最後嘗試的下載位址傳回了錯誤（HTTP {0}）。",
    updateLastInterrupted: "從最後嘗試的下載位址下載時中途中斷了。",
    updateLastIntercepted: "連線最後嘗試的下載位址時，HTTPS 連線被本機軟體或網路攔截。",
    updateLastTls: "與最後嘗試的下載位址建立安全連線失敗，或它的憑證無效。",
    updateLastRedirect: "最後嘗試的下載位址把下載轉到了不允許的網站，已拒絕。",
    updateLastRange: "最後嘗試的下載位址沒能正確接著下載剩下的部分。",
    updateLastContent: "最後嘗試的下載位址傳回的是網頁或其他內容，不是這個檔案。",
  },
  EnUs: {
    updateLastUnreachable: "The last download address tried could not be reached.",
    updateLastTimedOut: "The last download address tried did not answer in time.",
    updateLastNotFound: "The file is not at the last download address tried (HTTP {0}).",
    updateLastHttp: "The last download address tried returned an error (HTTP {0}).",
    updateLastInterrupted: "The download from the last address tried broke off part-way.",
    updateLastIntercepted: "The HTTPS connection to the last download address tried was intercepted by software on this computer or by the network.",
    updateLastTls: "The secure connection to the last download address tried failed, or its certificate is not valid.",
    updateLastRedirect: "The last download address tried sent the download on to a site that is not allowed, so it was refused.",
    updateLastRange: "The last download address tried did not continue the download correctly.",
    updateLastContent: "The last download address tried returned a web page or other content instead of the file.",
  },
  JaJp: {
    updateLastUnreachable: "最後に試したダウンロード先に接続できませんでした。",
    updateLastTimedOut: "最後に試したダウンロード先から時間内に応答がありませんでした。",
    updateLastNotFound: "最後に試したダウンロード先にファイルがありません（HTTP {0}）。",
    updateLastHttp: "最後に試したダウンロード先がエラーを返しました（HTTP {0}）。",
    updateLastInterrupted: "最後に試したダウンロード先からのダウンロードが途中で切れました。",
    updateLastIntercepted: "最後に試したダウンロード先への HTTPS 接続が、このコンピューターのソフトウェアまたはネットワークに遮断されました。",
    updateLastTls: "最後に試したダウンロード先との安全な接続に失敗したか、その証明書が無効です。",
    updateLastRedirect: "最後に試したダウンロード先が許可されていないサイトへ転送しようとしたため、拒否しました。",
    updateLastRange: "最後に試したダウンロード先が、ダウンロードの続きを正しく送りませんでした。",
    updateLastContent: "最後に試したダウンロード先が返したのは Web ページなどで、このファイルではありませんでした。",
  },
  KoKr: {
    updateLastUnreachable: "마지막으로 시도한 다운로드 주소에 연결할 수 없습니다.",
    updateLastTimedOut: "마지막으로 시도한 다운로드 주소가 제때 응답하지 않았습니다.",
    updateLastNotFound: "마지막으로 시도한 다운로드 주소에 파일이 없습니다(HTTP {0}).",
    updateLastHttp: "마지막으로 시도한 다운로드 주소가 오류를 반환했습니다(HTTP {0}).",
    updateLastInterrupted: "마지막으로 시도한 다운로드 주소에서 다운로드가 중간에 끊겼습니다.",
    updateLastIntercepted: "마지막으로 시도한 다운로드 주소로의 HTTPS 연결이 이 컴퓨터의 소프트웨어나 네트워크에 의해 가로채졌습니다.",
    updateLastTls: "마지막으로 시도한 다운로드 주소와 보안 연결을 맺지 못했거나 인증서가 유효하지 않습니다.",
    updateLastRedirect: "마지막으로 시도한 다운로드 주소가 허용되지 않은 사이트로 다운로드를 넘기려 해서 거부했습니다.",
    updateLastRange: "마지막으로 시도한 다운로드 주소가 다운로드의 나머지 부분을 올바르게 이어 보내지 않았습니다.",
    updateLastContent: "마지막으로 시도한 다운로드 주소가 이 파일이 아닌 웹 페이지 등 다른 내용을 보냈습니다.",
  },
  ThTh: {
    updateLastUnreachable: "เชื่อมต่อที่อยู่ดาวน์โหลดที่ลองล่าสุดไม่ได้",
    updateLastTimedOut: "ที่อยู่ดาวน์โหลดที่ลองล่าสุดไม่ตอบกลับภายในเวลาที่กำหนด",
    updateLastNotFound: "ไม่มีไฟล์นี้ที่ที่อยู่ดาวน์โหลดที่ลองล่าสุด (HTTP {0})",
    updateLastHttp: "ที่อยู่ดาวน์โหลดที่ลองล่าสุดส่งข้อผิดพลาดกลับมา (HTTP {0})",
    updateLastInterrupted: "การดาวน์โหลดจากที่อยู่ที่ลองล่าสุดขาดกลางคัน",
    updateLastIntercepted: "การเชื่อมต่อ HTTPS ไปยังที่อยู่ดาวน์โหลดที่ลองล่าสุดถูกซอฟต์แวร์ในเครื่องนี้หรือเครือข่ายสกัดกั้น",
    updateLastTls: "เชื่อมต่ออย่างปลอดภัยกับที่อยู่ดาวน์โหลดที่ลองล่าสุดไม่สำเร็จ หรือใบรับรองของที่อยู่นั้นไม่ถูกต้อง",
    updateLastRedirect: "ที่อยู่ดาวน์โหลดที่ลองล่าสุดส่งต่อการดาวน์โหลดไปยังเว็บไซต์ที่ไม่อนุญาต จึงถูกปฏิเสธ",
    updateLastRange: "ที่อยู่ดาวน์โหลดที่ลองล่าสุดส่งส่วนที่เหลือของการดาวน์โหลดมาไม่ถูกต้อง",
    updateLastContent: "ที่อยู่ดาวน์โหลดที่ลองล่าสุดส่งหน้าเว็บหรือเนื้อหาอื่นกลับมาแทนไฟล์นี้",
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
    case "Tls": return product("updateLastTls");
    case "RedirectRefused": return product("updateLastRedirect");
    case "InvalidRange": return product("updateLastRange");
    case "UnexpectedContent": return product("updateLastContent");
    case "Other": return null;
  }
}

registerProduct({
  ZhCn: {
    updateErrorLink: "更新已在“{0}”处停止：它是链接或目录联接，经它更新可能改动程序文件夹以外的文件。已恢复原文件，当前程序未改变。请把它换成普通文件夹或文件后重试，或打开 Release 页面手动下载。",
    updateErrorUnrecoveredLink: "上次更新没有完成，部分原文件暂未恢复：“{0}”是链接或目录联接，经它恢复可能改动程序文件夹以外的文件。请把它换成普通文件夹或文件后重新启动本程序；仍有问题请从 Release 页面重新下载程序。",
    updateErrorUnrecoveredWorkFolder: "上次更新没有完成，原文件暂未恢复：更新的工作文件夹“{0}”是链接或目录联接，而恢复原文件所需的内容都在这个文件夹里。请把原来的 .lizzieyzy-update 文件夹连同其中的内容放回原处，作为普通文件夹替换这个链接，然后重新启动本程序；如果已经没有这个文件夹，请从 Release 页面重新下载程序。",
  },
  ZhTw: {
    updateErrorLink: "更新已在「{0}」處停止：它是連結或目錄連接，經由它更新可能變更程式資料夾以外的檔案。已還原原檔案，目前的程式未改變。請把它換成一般資料夾或檔案後重試，或開啟 Release 頁面手動下載。",
    updateErrorUnrecoveredLink: "上次更新沒有完成，部分原檔案暫未還原：「{0}」是連結或目錄連接，經由它還原可能變更程式資料夾以外的檔案。請把它換成一般資料夾或檔案後重新啟動本程式；仍有問題請從 Release 頁面重新下載程式。",
    updateErrorUnrecoveredWorkFolder: "上次更新沒有完成，原檔案暫未還原：更新的工作資料夾「{0}」是連結或目錄連接，而還原原檔案所需的內容都在這個資料夾裡。請把原來的 .lizzieyzy-update 資料夾連同其中的內容放回原處，作為一般資料夾取代這個連結，然後重新啟動本程式；如果已經沒有這個資料夾，請從 Release 頁面重新下載程式。",
  },
  EnUs: {
    updateErrorLink: "The update stopped at {0}: it is a link or a junction, and updating through it could change files outside the program's folder. The original files were restored; the program is unchanged. Replace it with an ordinary folder or file and retry, or download the update from the Release page.",
    updateErrorUnrecoveredLink: "The last update did not finish, and some original files could not be restored yet: {0} is a link or a junction, and restoring through it could change files outside the program's folder. Replace it with an ordinary folder or file and start this program again; if the problem remains, download the program again from the Release page.",
    updateErrorUnrecoveredWorkFolder: "The last update did not finish, and the original files could not be restored yet: the update's working folder {0} is a link or a junction, and what restoring them needs is in that folder. Put the original .lizzieyzy-update folder, with its contents, back in place of the link as an ordinary folder, then start this program again. If you no longer have that folder, download the program again from the Release page.",
  },
  JaJp: {
    updateErrorLink: "「{0}」で更新を中止しました。ここはリンクまたはジャンクションで、これを経由して更新するとプログラムのフォルダー外のファイルが変更されるおそれがあります。元のファイルを復元したため、プログラムは変更されていません。通常のフォルダーまたはファイルに置き換えてから再試行するか、Release ページから手動でダウンロードしてください。",
    updateErrorUnrecoveredLink: "前回の更新が完了せず、一部の元のファイルをまだ復元できていません。「{0}」はリンクまたはジャンクションで、これを経由して復元するとプログラムのフォルダー外のファイルが変更されるおそれがあります。通常のフォルダーまたはファイルに置き換えてから、本プログラムを再起動してください。解決しない場合は Release ページからプログラムを再ダウンロードしてください。",
    updateErrorUnrecoveredWorkFolder: "前回の更新が完了せず、元のファイルをまだ復元できていません。更新の作業フォルダー「{0}」がリンクまたはジャンクションになっており、復元に必要な内容はこのフォルダーにあります。元の .lizzieyzy-update フォルダーを中身ごと、リンクの代わりに通常のフォルダーとして元の場所に戻してから、本プログラムを再起動してください。このフォルダーがもうない場合は、Release ページからプログラムを再ダウンロードしてください。",
  },
  KoKr: {
    updateErrorLink: "'{0}'에서 업데이트를 중단했습니다. 이 위치는 링크 또는 정션이어서, 이를 거쳐 업데이트하면 프로그램 폴더 밖의 파일이 바뀔 수 있습니다. 원래 파일을 복구했으며 현재 프로그램은 변경되지 않았습니다. 일반 폴더나 파일로 바꾼 뒤 다시 시도하거나 Release 페이지에서 직접 다운로드하세요.",
    updateErrorUnrecoveredLink: "지난 업데이트가 완료되지 않아 일부 원래 파일을 아직 복구하지 못했습니다. '{0}'은(는) 링크 또는 정션이어서, 이를 거쳐 복구하면 프로그램 폴더 밖의 파일이 바뀔 수 있습니다. 일반 폴더나 파일로 바꾼 뒤 이 프로그램을 다시 시작하세요. 문제가 계속되면 Release 페이지에서 프로그램을 다시 다운로드하세요.",
    updateErrorUnrecoveredWorkFolder: "지난 업데이트가 완료되지 않아 원래 파일을 아직 복구하지 못했습니다. 업데이트 작업 폴더 '{0}'이(가) 링크 또는 정션인데, 복구에 필요한 내용이 이 폴더에 있습니다. 원래의 .lizzieyzy-update 폴더를 내용과 함께 링크 대신 일반 폴더로 원래 위치에 되돌려 놓은 뒤 이 프로그램을 다시 시작하세요. 이 폴더가 더 이상 없다면 Release 페이지에서 프로그램을 다시 다운로드하세요.",
  },
  ThTh: {
    updateErrorLink: "หยุดการอัปเดตที่ “{0}” เพราะตำแหน่งนี้เป็นลิงก์หรือจังก์ชัน การอัปเดตผ่านตำแหน่งนี้อาจเปลี่ยนไฟล์นอกโฟลเดอร์ของโปรแกรม กู้คืนไฟล์เดิมแล้ว และโปรแกรมปัจจุบันไม่มีการเปลี่ยนแปลง โปรดเปลี่ยนให้เป็นโฟลเดอร์หรือไฟล์ธรรมดาแล้วลองอีกครั้ง หรือดาวน์โหลดเองจากหน้า Release",
    updateErrorUnrecoveredLink: "การอัปเดตครั้งก่อนไม่เสร็จสมบูรณ์ และยังกู้คืนไฟล์เดิมบางส่วนไม่ได้ เพราะ “{0}” เป็นลิงก์หรือจังก์ชัน การกู้คืนผ่านตำแหน่งนี้อาจเปลี่ยนไฟล์นอกโฟลเดอร์ของโปรแกรม โปรดเปลี่ยนให้เป็นโฟลเดอร์หรือไฟล์ธรรมดา แล้วเปิดโปรแกรมนี้ใหม่ หากยังมีปัญหา โปรดดาวน์โหลดโปรแกรมใหม่จากหน้า Release",
    updateErrorUnrecoveredWorkFolder: "การอัปเดตครั้งก่อนไม่เสร็จสมบูรณ์ และยังกู้คืนไฟล์เดิมไม่ได้ เพราะโฟลเดอร์ทำงานของการอัปเดต “{0}” เป็นลิงก์หรือจังก์ชัน และสิ่งที่ต้องใช้ในการกู้คืนอยู่ในโฟลเดอร์นี้ โปรดนำโฟลเดอร์ .lizzieyzy-update เดิมพร้อมเนื้อหาข้างในกลับไปไว้ที่เดิมเป็นโฟลเดอร์ธรรมดาแทนลิงก์ แล้วเปิดโปรแกรมนี้ใหม่ หากไม่มีโฟลเดอร์นี้แล้ว โปรดดาวน์โหลดโปรแกรมใหม่จากหน้า Release",
  },
});

/** A portable update that met a link or junction in the program folder, at `location`: `Link`,
 *  the update stopped and the original files were put back; `Unrecovered`, a file could not be
 *  put back through it; `UnrecoveredWorkFolder`, the link is the update's work folder itself,
 *  which has to come back with its contents. Other failures have no location. */
export function linkStopText(error: UpdateError, location: string | null): string | null {
  if (location === null) return null;
  switch (error) {
    case "Link": return product("updateErrorLink", location);
    case "Unrecovered": return product("updateErrorUnrecoveredLink", location);
    case "UnrecoveredWorkFolder": return product("updateErrorUnrecoveredWorkFolder", location);
    default: return null;
  }
}
