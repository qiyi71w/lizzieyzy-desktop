import { registerViewHandler, run, state } from "./app";
import { CaptureRequests } from "./captureRequests";
import type { CaptureAction, ReadBoardView } from "./contract/generated";
import { stepper } from "./design/stepper";
import { ask, formPanel, message } from "./dialogs";
import { actions, button, footer, groupNote, groupTitle, input, row } from "./engine/controls";
import { product, registerProduct } from "./i18n";

registerProduct({
  ZhCn: {
    shotsTitle: "棋盘截图",
    shotsQuestion: "允许在本机保存棋盘截图？",
    shotsRisk: "为排查同步问题，ReadBoard 会保存所选区域的关键画面，包括遮住棋盘的弹窗、账号或聊天。截图不会随日志自动导出。",
    shotsKeep: "最多 {0} MiB，最长 {1} 天。先达到任一上限就删除最旧的图片。撤销许可后旧图仍按此规则清理。",
    shotsChoice: "不留图也能同步。可随时在“诊断与日志”更改选择。",
    shotsAllow: "允许留图",
    shotsDeny: "不留图",
    shotsRevoke: "撤销留图许可",
    shotsSaveFailed: "上次选择未能保存，请检查设置目录是否可写后重试。",
    shotsUnsaved: "本次已请求停止。撤销未保存，重启后可能恢复留图。请再次撤销。",
    shotsSaving: "正在保存截图设置…",
    shotsBoost: "本次同步保存每张变化的画面",
    shotsStop: "停止加强留图",
    shotsResume: "恢复常规留图",
    shotsClear: "清空截图",
    shotsConfirm: "永久删除受管截图并暂停留图？文字日志和许可不变。下次启动助手时，若仍允许，将恢复常规留图。",
    shotsSize: "容量上限 (MiB)",
    shotsDays: "最多保留天数",
    shotsSave: "保存限额",
    shotsInvalid: "请输入整数：容量 1–1048576 MiB，天数 1–365。",
    shotsUnavailable: "请启动支持容量和期限的 ReadBoard。未确认支持时不能留图。",
    shotsWaiting: "正在等待助手确认",
    shotsUnknown: "未收到确认。如需确保停止留图，请关闭助手。",
    shotsOff: "未留图",
    shotsNormal: "常规留图",
    shotsAll: "加强留图",
    shotsLimit: "超过限额，已暂停。请调整限额。",
    shotsSpace: "磁盘空间不足，已暂停。请释放空间。",
    shotsStorage: "无法写入，请检查存储位置。",
    shotsEmpty: "无可用截图",
    shotsFailed: "采集失败",
    shotsDropped: "丢弃",
    shotsRemoved: "过期或腾位",
    shotsDamaged: "损坏或中断",
  },
  ZhTw: {
    shotsTitle: "棋盤截圖",
    shotsQuestion: "允許在本機儲存棋盤截圖？",
    shotsRisk: "為排查同步問題，ReadBoard 會儲存所選區域的關鍵畫面，包括遮住棋盤的彈窗、帳號或聊天。截圖不會隨記錄自動匯出。",
    shotsKeep: "最多 {0} MiB，最長 {1} 天。先達到任一上限就刪除最舊的圖片。撤銷後舊圖仍按此規則清理。",
    shotsChoice: "不儲存截圖也能同步。可隨時在「診斷與記錄」變更選擇。",
    shotsAllow: "允許儲存截圖",
    shotsDeny: "不儲存截圖",
    shotsRevoke: "撤銷截圖許可",
    shotsSaveFailed: "上次選擇未能儲存，請確認設定資料夾可寫入後重試。",
    shotsUnsaved: "本次已要求停止。撤銷未儲存，重啟後可能恢復截圖。請再次撤銷。",
    shotsSaving: "正在儲存截圖設定…",
    shotsBoost: "本次同步儲存每張變化的畫面",
    shotsStop: "停止加強儲存",
    shotsResume: "恢復一般截圖",
    shotsClear: "清空截圖",
    shotsConfirm: "永久刪除受管截圖並暫停儲存？文字記錄和許可不變。若仍允許，下次啟動助手會恢復儲存。",
    shotsSize: "容量上限 (MiB)",
    shotsDays: "最長保留天數",
    shotsSave: "儲存上限",
    shotsInvalid: "請輸入整數：容量 1–1048576 MiB，天數 1–365。",
    shotsUnavailable: "請啟動支援容量和期限的 ReadBoard。未確認支援時無法儲存。",
    shotsWaiting: "正在等待助手確認",
    shotsUnknown: "未收到確認。若要確保停止儲存，請關閉助手。",
    shotsOff: "未儲存截圖",
    shotsNormal: "一般截圖",
    shotsAll: "加強截圖",
    shotsLimit: "超過上限，已暫停。請調整上限。",
    shotsSpace: "磁碟空間不足，已暫停。請釋出空間。",
    shotsStorage: "無法寫入，請檢查儲存位置。",
    shotsEmpty: "無可用截圖",
    shotsFailed: "擷取失敗",
    shotsDropped: "捨棄",
    shotsRemoved: "過期或騰出空間",
    shotsDamaged: "損壞或中斷",
  },
  EnUs: {
    shotsTitle: "Board screenshots",
    shotsQuestion: "Save board screenshots on this device?",
    shotsRisk: "ReadBoard saves key images of the selected area to diagnose sync problems. They can include pop-ups, account details or chats covering the board. Saving images doesn’t include them in log exports.",
    shotsKeep: "Up to {0} MiB or {1} days. The oldest images are deleted at either limit, even after you revoke permission.",
    shotsChoice: "Sync works either way. Change your choice anytime in Diagnostics and Logs.",
    shotsAllow: "Allow screenshots",
    shotsDeny: "Don’t save",
    shotsRevoke: "Revoke permission",
    shotsSaveFailed: "Could not save your choice. Check that the settings folder is writable and try again.",
    shotsUnsaved: "Stop requested. Revocation was not saved. Saving may resume after restart. Revoke permission again.",
    shotsSaving: "Saving screenshot settings…",
    shotsBoost: "Save every changed image this sync",
    shotsStop: "Return to key images",
    shotsResume: "Resume key images",
    shotsClear: "Clear screenshots",
    shotsConfirm: "Permanently delete managed screenshots and pause saving? Logs and permission stay unchanged. If allowed, saving resumes next time ReadBoard starts.",
    shotsSize: "Storage limit (MiB)",
    shotsDays: "Maximum days",
    shotsSave: "Save limits",
    shotsInvalid: "Enter whole numbers: 1–1048576 MiB and 1–365 days.",
    shotsUnavailable: "Start a ReadBoard version that confirms storage and time limits to enable screenshots.",
    shotsWaiting: "Waiting for ReadBoard",
    shotsUnknown: "No reply. Close ReadBoard to make sure saving stops.",
    shotsOff: "Saving off",
    shotsNormal: "Saving key images",
    shotsAll: "Saving every changed image",
    shotsLimit: "Paused. Increase the storage or time limit.",
    shotsSpace: "Paused. Free up disk space.",
    shotsStorage: "Cannot write. Check the storage folder.",
    shotsEmpty: "No screenshots available",
    shotsFailed: "Failed captures",
    shotsDropped: "Dropped",
    shotsRemoved: "Expired or evicted",
    shotsDamaged: "Damaged or interrupted",
  },
  JaJp: {
    shotsTitle: "盤面のスクリーンショット",
    shotsQuestion: "盤面の画像をこの端末に保存しますか？",
    shotsRisk: "同期の問題を調べるため、ReadBoard は選択範囲の主な場面を保存します。盤面を覆うポップアップ、アカウント情報、チャットも写ることがあります。画像がログと一緒に自動で書き出されることはありません。",
    shotsKeep: "上限は {0} MiB、最長 {1} 日です。いずれかに達すると古い画像から削除します。許可を取り消した後も同じ条件で削除します。",
    shotsChoice: "保存しなくても同期できます。設定は「診断とログ」でいつでも変更できます。",
    shotsAllow: "保存を許可",
    shotsDeny: "保存しない",
    shotsRevoke: "許可を取り消す",
    shotsSaveFailed: "選択を保存できませんでした。設定フォルダーに書き込めることを確認して再試行してください。",
    shotsUnsaved: "停止を要求しましたが、許可の取り消しを保存できませんでした。再起動後に保存が再開する可能性があります。もう一度許可を取り消してください。",
    shotsSaving: "画像の設定を保存中…",
    shotsBoost: "今回の同期で変化した画像をすべて保存",
    shotsStop: "主な場面のみに戻す",
    shotsResume: "保存を再開",
    shotsClear: "画像をすべて削除",
    shotsConfirm: "保存した画像を完全に削除して保存を一時停止しますか？ログと許可は変わりません。許可済みなら次回起動時に保存を再開します。",
    shotsSize: "容量上限 (MiB)",
    shotsDays: "保存日数の上限",
    shotsSave: "上限を保存",
    shotsInvalid: "容量は 1～1048576 MiB、日数は 1～365 の整数を入力してください。",
    shotsUnavailable: "容量と保存期間の制限に対応した ReadBoard を起動してください。",
    shotsWaiting: "ReadBoard の確認待ち",
    shotsUnknown: "応答がありません。確実に停止するには ReadBoard を閉じてください。",
    shotsOff: "保存停止中",
    shotsNormal: "主な場面を保存",
    shotsAll: "変化した画像をすべて保存",
    shotsLimit: "上限を超えたため停止中です。上限を変更してください。",
    shotsSpace: "空き容量不足で停止中です。空き容量を増やしてください。",
    shotsStorage: "書き込めません。保存先を確認してください。",
    shotsEmpty: "画像なし",
    shotsFailed: "取得失敗",
    shotsDropped: "破棄",
    shotsRemoved: "期限・容量で削除",
    shotsDamaged: "破損・中断",
  },
  KoKr: {
    shotsTitle: "바둑판 스크린샷",
    shotsQuestion: "이 기기에 바둑판 스크린샷을 저장할까요?",
    shotsRisk: "ReadBoard는 동기화 문제를 진단하기 위해 선택한 영역의 주요 장면을 저장합니다. 바둑판을 가린 팝업, 계정 정보, 채팅도 포함될 수 있습니다. 로그를 내보낼 때 이미지가 자동으로 포함되지는 않습니다.",
    shotsKeep: "최대 {0} MiB 또는 {1}일입니다. 하나라도 한도에 도달하면 오래된 이미지부터 삭제합니다. 허용을 취소해도 같은 기준을 적용합니다.",
    shotsChoice: "저장하지 않아도 동기화됩니다. 진단 및 로그에서 언제든지 변경할 수 있습니다.",
    shotsAllow: "저장 허용",
    shotsDeny: "저장 안 함",
    shotsRevoke: "허용 취소",
    shotsSaveFailed: "선택을 저장하지 못했습니다. 설정 폴더에 쓸 수 있는지 확인하고 다시 시도하세요.",
    shotsUnsaved: "중지를 요청했지만 취소를 저장하지 못했습니다. 다시 시작하면 저장이 재개될 수 있습니다. 허용을 다시 취소하세요.",
    shotsSaving: "스크린샷 설정 저장 중…",
    shotsBoost: "이번 동기화에서 바뀐 화면 모두 저장",
    shotsStop: "주요 장면만 저장",
    shotsResume: "저장 재개",
    shotsClear: "스크린샷 모두 삭제",
    shotsConfirm: "관리 중인 이미지를 영구 삭제하고 저장을 중지할까요? 로그와 권한은 유지됩니다. 허용 상태이면 다음 실행 시 저장을 재개합니다.",
    shotsSize: "용량 한도 (MiB)",
    shotsDays: "최대 보관 일수",
    shotsSave: "한도 저장",
    shotsInvalid: "1~1048576 MiB 및 1~365일 사이의 정수를 입력하세요.",
    shotsUnavailable: "용량 및 기간 제한을 지원하는 ReadBoard를 실행하세요.",
    shotsWaiting: "ReadBoard 확인 대기 중",
    shotsUnknown: "응답이 없습니다. 확실히 중단하려면 ReadBoard를 닫으세요.",
    shotsOff: "저장 꺼짐",
    shotsNormal: "주요 장면 저장 중",
    shotsAll: "변경된 모든 화면 저장 중",
    shotsLimit: "한도 초과로 중지되었습니다. 한도를 조정하세요.",
    shotsSpace: "디스크 공간이 부족합니다. 공간을 확보하세요.",
    shotsStorage: "쓸 수 없습니다. 저장 폴더를 확인하세요.",
    shotsEmpty: "사용 가능한 이미지 없음",
    shotsFailed: "캡처 실패",
    shotsDropped: "누락",
    shotsRemoved: "기간 또는 용량 초과",
    shotsDamaged: "손상 또는 중단",
  },
  ThTh: {
    shotsTitle: "ภาพหน้าจอกระดาน",
    shotsQuestion: "อนุญาตให้บันทึกภาพกระดานในเครื่องนี้ไหม",
    shotsRisk: "ReadBoard จะเก็บภาพสำคัญของพื้นที่ที่เลือกไว้ตรวจสอบปัญหาการซิงค์ ภาพอาจติดหน้าต่างป๊อปอัป ข้อมูลบัญชี หรือแชตที่บังกระดาน การส่งออกบันทึกจะไม่รวมภาพโดยอัตโนมัติ",
    shotsKeep: "เก็บไม่เกิน {0} MiB หรือ {1} วัน เมื่อถึงขีดจำกัดอย่างใดอย่างหนึ่งจะลบภาพเก่าสุดก่อน แม้จะถอนสิทธิ์แล้ว",
    shotsChoice: "ซิงค์ได้แม้ไม่เก็บภาพ เปลี่ยนได้ทุกเมื่อในส่วนการวินิจฉัยและบันทึก",
    shotsAllow: "อนุญาตให้เก็บภาพ",
    shotsDeny: "ไม่เก็บภาพ",
    shotsRevoke: "ถอนสิทธิ์เก็บภาพ",
    shotsSaveFailed: "บันทึกตัวเลือกไม่ได้ โปรดตรวจสอบว่าเขียนลงในโฟลเดอร์การตั้งค่าได้ แล้วลองอีกครั้ง",
    shotsUnsaved: "ขอให้หยุดแล้ว แต่บันทึกการถอนสิทธิ์ไม่ได้ หลังเริ่มใหม่อาจกลับมาเก็บภาพอีก โปรดถอนสิทธิ์อีกครั้ง",
    shotsSaving: "กำลังบันทึกการตั้งค่าภาพ…",
    shotsBoost: "เก็บทุกภาพที่เปลี่ยนไปในการซิงค์ครั้งนี้",
    shotsStop: "กลับไปเก็บเฉพาะภาพสำคัญ",
    shotsResume: "เก็บภาพสำคัญต่อ",
    shotsClear: "ล้างภาพทั้งหมด",
    shotsConfirm: "ลบภาพที่เก็บไว้ถาวรและพักการบันทึกภาพไหม บันทึกข้อความและสิทธิ์จะไม่เปลี่ยน หากยังอนุญาตจะเก็บภาพต่อเมื่อเริ่ม ReadBoard ครั้งหน้า",
    shotsSize: "พื้นที่สูงสุด (MiB)",
    shotsDays: "จำนวนวันสูงสุด",
    shotsSave: "บันทึกขีดจำกัด",
    shotsInvalid: "ป้อนจำนวนเต็ม 1–1048576 MiB และ 1–365 วัน",
    shotsUnavailable: "เปิด ReadBoard รุ่นที่รองรับการจำกัดพื้นที่และระยะเวลาเพื่อเก็บภาพ",
    shotsWaiting: "กำลังรอ ReadBoard ยืนยัน",
    shotsUnknown: "ไม่มีการตอบกลับ ปิด ReadBoard เพื่อให้แน่ใจว่าหยุดเก็บภาพแล้ว",
    shotsOff: "ปิดการเก็บภาพ",
    shotsNormal: "เก็บภาพสำคัญ",
    shotsAll: "เก็บทุกภาพที่เปลี่ยนไป",
    shotsLimit: "หยุดชั่วคราวเพราะเกินขีดจำกัด โปรดปรับขีดจำกัด",
    shotsSpace: "หยุดชั่วคราว พื้นที่ดิสก์ไม่พอ โปรดเพิ่มพื้นที่ว่าง",
    shotsStorage: "เขียนไม่ได้ โปรดตรวจสอบโฟลเดอร์จัดเก็บ",
    shotsEmpty: "ไม่มีภาพที่ใช้ได้",
    shotsFailed: "จับภาพไม่สำเร็จ",
    shotsDropped: "ตกหล่น",
    shotsRemoved: "หมดอายุหรือถูกลบเพื่อเพิ่มพื้นที่",
    shotsDamaged: "เสียหายหรือขาดช่วง",
  },
});

const requests = new CaptureRequests(() => state.view!);

function send(target: ReadBoardView, action: CaptureAction) {
  return requests.send(target.logging?.connection, action, () => run({ type: "ReadBoard", op: {
    type: "Capture", connection: target.logging?.connection ?? null,
    process_session_id: target.logging?.process_session_id ?? "",
    generation: target.capture!.generation, session: target.capture!.session, action,
  } }, null));
}

function retention(target: ReadBoardView) {
  const { mib, days } = target.capture!.settings;
  return product("shotsKeep", mib, days);
}

// The close box and Escape dismiss without consenting. Never focus Allow by default.
let prompt: { connection: string; close: () => Promise<void> } | null = null;
let asked = false;
let reported = false;
function saveStatus(board: ReadBoardView) {
  const c = board.capture;
  if (c?.saving) return product("shotsSaving");
  if (!c?.failed) return "";
  return product(c.unsaved_denial ? "shotsUnsaved" : "shotsSaveFailed");
}
registerViewHandler(({ readboard: board }) => {
  requests.observe();
  if (board.capture?.failed && !reported) void message(product("shotsTitle"), saveStatus(board), "warning");
  reported = !!board.capture?.failed;
  if (prompt && prompt.connection !== board.logging?.connection) void prompt.close();
  if (asked || !board.capture?.generation || board.capture.settings.consent !== "Ask") return;
  asked = true;
  const body = document.createElement("div");
  body.className = "diagnostics";
  groupNote(body, product("shotsRisk"));
  groupNote(body, retention(board));
  groupNote(body, product("shotsChoice"));
  let answer: CaptureAction = "Dismiss";
  const choose = (action: CaptureAction) => { answer = action; void dialog.close(); };
  const deny = button(product("shotsDeny"), () => choose("Revoke"));
  const allow = button(product("shotsAllow"), () => choose("Allow"));
  footer(body, { others: [deny, allow] });
  const dialog = formPanel(product("shotsQuestion"), body);
  prompt = { connection: board.logging!.connection, close: dialog.close };
  void dialog.closed.then(() => {
    prompt = null;
    return send(board, answer);
  });
});

function range(first: number | null, last: number | null) {
  if (first == null || last == null) return "";
  const start = new Date(first).toLocaleString();
  return first === last ? start : start + " – " + new Date(last).toLocaleString();
}

export function captureControls(body: HTMLElement, signal?: AbortSignal) {
  const current = () => state.view!.readboard;
  groupTitle(body, product("shotsTitle"));
  const status = groupNote(body, "");
  status.setAttribute("role", "status");
  status.tabIndex = -1;
  const persistence = groupNote(body, "");
  persistence.setAttribute("role", "alert");
  const stats = groupNote(body, "");
  const details = document.createElement("div");
  body.append(details);
  groupNote(details, product("shotsRisk"));
  const keep = groupNote(details, "");
  const change = (action: CaptureAction) => void send(current(), action);
  const allow = button(product("shotsAllow"), () => change("Allow"));
  const revoke = button(product("shotsRevoke"), () => change("Revoke"));
  const boost = button("", () => change(current().capture!.boosted ? "Normal" : "Boost"));
  const resume = button(product("shotsResume"), () => change("Normal"));
  actions(body, allow, revoke, boost, resume);
  const controls = document.createElement("div");
  body.append(controls);
  const field = (key: string, max: number) => {
    const el = input("", "number");
    el.required = true;
    el.min = "1";
    el.max = String(max);
    el.setAttribute("aria-label", product(key));
    row(controls, product(key), "", stepper(el));
    return el;
  };
  const mib = field("shotsSize", 1048576);
  const days = field("shotsDays", 365);
  const error = groupNote(controls, product("shotsInvalid"));
  error.setAttribute("role", "alert");
  error.className += " shots-error";
  error.hidden = true;
  const save = button(product("shotsSave"), () => {
    change({ Limits: { mib: mib.valueAsNumber, days: days.valueAsNumber } });
  });
  const clear = button(product("shotsClear"), async () => {
    const target = current();
    const message = document.createElement("div");
    message.textContent = product("shotsConfirm");
    if (await ask(product("shotsClear"), message, product("shotsClear"), product("cancel"), true)) {
      await send(target, "Clear");
    }
  });
  clear.classList.add("danger");
  actions(controls, save, clear);
  const inputs = new Set<Element>([allow, revoke, boost, resume, mib, days, save, clear]);
  const validate = () => {
    for (const el of [mib, days]) el.setAttribute("aria-invalid", String(!el.validity.valid));
    error.hidden = mib.validity.valid && days.validity.valid;
    const c = current().capture!;
    save.disabled = requests.busy || !error.hidden || c.saving || c.clearing || (mib.valueAsNumber === c.settings.mib && days.valueAsNumber === c.settings.days);
  };
  mib.oninput = days.oninput = validate;
  let previous = "";
  let lastCapture: ReadBoardView["capture"] = null;
  let lastConnection: string | undefined;
  const refresh = () => {
    const board = current();
    const c = board.capture!;
    const last = lastCapture;
    const connection = board.logging?.connection;
    if (last && connection === lastConnection && c.generation === last.generation && c.state === last.state
        && c.session === last.session && c.saving === last.saving && c.failed === last.failed && c.unsaved_denial === last.unsaved_denial
        && c.settings.mib === last.settings.mib && c.settings.days === last.settings.days
        && c.settings.consent === last.settings.consent && c.boosted === last.boosted && c.clearing === last.clearing
        && JSON.stringify(c.stats) === JSON.stringify(last.stats)) return;
    lastCapture = c;
    lastConnection = connection;
    const allowed = c.settings.consent === "Allowed";
    persistence.textContent = saveStatus(board);
    persistence.hidden = !persistence.textContent;
    const key = [connection, c.settings.mib, c.settings.days].join(":");
    if (key !== previous) {
      previous = key;
      mib.value = String(c.settings.mib);
      days.value = String(c.settings.days);
      keep.textContent = retention(board);
    }
    const focused = document.activeElement;
    const label = product("shots" + c.state);
    if (status.textContent !== label) status.textContent = label;
    details.hidden = !c.generation && !allowed;
    controls.hidden = !c.generation;
    allow.hidden = !c.generation || allowed;
    revoke.hidden = !requests.allowing && !requests.revoking && !allowed && !c.unsaved_denial;
    revoke.disabled = requests.revoking || (!requests.allowing && c.unsaved_denial && c.saving);
    boost.hidden = !allowed || !c.generation || c.state === "Off" || c.clearing;
    boost.disabled = requests.busy || c.saving || (!c.boosted && (c.state !== "Normal" || !c.session));
    boost.textContent = product(c.boosted ? "shotsStop" : "shotsBoost");
    resume.hidden = !allowed || c.state !== "Off";
    clear.disabled = allow.disabled = resume.disabled = requests.busy || c.clearing || c.saving;
    validate();
    // Disabling or hiding the invoking control would send Escape and Tab outside the dialog.
    if (focused && inputs.has(focused) && (focused.matches(":disabled") || focused.closest("[hidden]"))) {
      status.focus();
    }
    const s = c.stats;
    stats.hidden = !s;
    if (!s) return;
    const lines = [(range(s.first_ms, s.last_ms) || product("shotsEmpty")) + " · " + (s.used / 1048576).toFixed(2) + " MiB"];
    for (const [key, gap] of [["shotsFailed", s.failed], ["shotsDropped", s.dropped], ["shotsRemoved", s.removed], ["shotsDamaged", s.damaged]] as const) {
      if (gap.count) lines.push(product(key) + ": " + gap.count + "  " + range(gap.first_ms, gap.last_ms));
    }
    stats.textContent = lines.join("\n");
  };
  requests.addEventListener("change", () => {
    lastCapture = null;
    refresh();
  }, { signal });
  return refresh;
}
