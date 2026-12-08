// Why the last of an update package's download addresses failed (`SourceFailure`), the line that
// follows 无法下载更新文件 when no address delivered the package.
import type { SourceFailure } from "./contract/generated";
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
