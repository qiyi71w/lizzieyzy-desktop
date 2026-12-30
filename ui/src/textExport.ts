import { run, state } from "./app";
import { imageExport } from "./imageExport";
import { diagnosticHistory } from "./contract/client";
import type { DiagnosticHistory, DiagnosticSelection } from "./contract/generated";
import { ask } from "./dialogs";
import { actions, button, groupNote, groupTitle, row, switchRow } from "./engine/controls";
import { product, registerProduct, t } from "./i18n";

registerProduct({
  ZhCn: {
    textInventory: "全部文件：未封口或损坏 {0}，无法读取 {1}。",
    textOffset: "重复的本地时间须注明时差，如 01:10:00-04:00 或 01:10:00-05:00。", textPending: "部分记录尚未写完或写入失败。请稍后刷新。",
    textUncertain: "其中 {0} 个文件无法确认是否涉及该时段。", textFrames: "缺少对应助手记录的连接：{0}；缺少发送记录的帧：{1}。",
    textInUse: "已跳过可能仍在使用的记录。请关闭其他实例和助手后重试。",
    textPeriod: "导出时段（本地时间）", textFrom: "开始（含）", textUntil: "结束（不含）",
    textExtra: "仅本次附加协议细节", textScope: "只附加完整日志中的事件和计数，不含报文原文。",
    textDaily: "日常与崩溃记录", textManual: "完整日志", textLoss: "记录丢失", textScan: "正在读取记录…", textRefresh: "刷新时段",
    textSelected: "可导出 {0} 条记录。", textMissing: "该时段没有可导出的记录。请调整时段，记录可能未开启或已过期。",
    textManualOnly: "该时段没有日常或崩溃记录。如需查找完整日志，请勾选“仅本次附加协议细节”。",
    textGap: "未封口或损坏：{0}；无法读取：{1}；无法确认或关联：{2}。", textRead: "无法读取记录，请检查文件夹权限后刷新。",
    textInvalid: "请按 YYYY-MM-DD HH:mm:ss 输入本地时间，结束时间须晚于开始时间。",
    textRemove: "清除以往文字记录", textConfirm: "删除本次启动前各次运行的日常、崩溃和完整日志，包括助手文字记录。图片和旧版文件会保留。此操作无法撤销。",
    textRemoved: "已清除以往文字记录。", textFailed: "清除未完成，请检查文件夹权限后重试。", textSave: "请刷新时段并检查保存位置。",
  },
  ZhTw: {
    textInventory: "所有檔案：未結束或損壞 {0}，無法讀取 {1}。",
    textOffset: "重複的本機時間須註明時差，如 01:10:00-04:00 或 01:10:00-05:00。", textPending: "部分記錄尚未寫完或寫入失敗。請稍後重新整理。",
    textUncertain: "其中 {0} 個檔案無法確認是否涉及此時段。", textFrames: "缺少對應助手記錄的連線：{0}；缺少傳送記錄的畫面：{1}。",
    textInUse: "已略過可能仍在使用的記錄。請關閉其他執行個體和助手後重試。",
    textPeriod: "匯出時段（本機時間）", textFrom: "開始（含）", textUntil: "結束（不含）",
    textExtra: "僅本次附加通訊協定細節", textScope: "只附加完整記錄中的事件和計數，不含訊息原文。",
    textDaily: "日常與當機記錄", textManual: "完整記錄", textLoss: "遺失記錄", textScan: "正在讀取記錄…", textRefresh: "重新整理時段",
    textSelected: "可匯出 {0} 筆記錄。", textMissing: "此時段沒有可匯出的記錄。請調整時段，記錄可能未開啟或已過期。",
    textManualOnly: "此時段沒有日常或當機記錄。若要尋找完整記錄，請勾選「僅本次附加通訊協定細節」。",
    textGap: "未結束或損壞：{0}；無法讀取：{1}；無法確認或關聯：{2}。", textRead: "無法讀取記錄，請檢查資料夾權限後重新整理。",
    textInvalid: "請依 YYYY-MM-DD HH:mm:ss 輸入本機時間，結束時間須晚於開始時間。",
    textRemove: "清除以往文字記錄", textConfirm: "刪除本次啟動前各次執行的日常、當機和完整記錄，包括助手文字記錄。圖片和舊版檔案會保留。此操作無法復原。",
    textRemoved: "已清除以往文字記錄。", textFailed: "清除未完成，請檢查資料夾權限後重試。", textSave: "請重新整理時段並檢查儲存位置。",
  },
  EnUs: {
    textInventory: "All files: {0} open or damaged, {1} unreadable.",
    textOffset: "For a repeated hour, add the UTC offset, e.g. 01:10:00-04:00 or 01:10:00-05:00.", textPending: "Some writes are pending or failed. Refresh in a moment.",
    textUncertain: "Files that may overlap this period: {0}.", textFrames: "Connections without helper logs: {0}. Frames without a send record: {1}.",
    textInUse: "Logs that may still be in use were skipped. Close other instances and ReadBoard, then retry.",
    textPeriod: "Export period (local time)", textFrom: "Start (inclusive)", textUntil: "End (exclusive)",
    textExtra: "Include protocol details this time", textScope: "Adds events and counts from Full Logs, not raw messages.",
    textDaily: "Daily and crash logs", textManual: "Full Logs", textLoss: "Lost records", textScan: "Reading logs…", textRefresh: "Refresh times",
    textSelected: "Records to export: {0}.", textMissing: "No records to export for this period. Try another time. Logging may have been off or the records may have expired.",
    textManualOnly: "No daily or crash records match. To check Full Logs, select Include protocol details this time.",
    textGap: "Open or damaged files: {0}. Unreadable: {1}. Unverified or unlinked records: {2}.", textRead: "Could not read logs. Check folder permissions and refresh.",
    textInvalid: "Use YYYY-MM-DD HH:mm:ss in local time. The end must be later than the start.",
    textRemove: "Clear previous text logs", textConfirm: "Delete daily, crash and full logs from previous runs, including ReadBoard text logs? Images and legacy files will stay. This cannot be undone.",
    textRemoved: "Previous text logs cleared.", textFailed: "Could not clear all logs. Check folder permissions and try again.", textSave: "Refresh the times and check the save location.",
  },
  JaJp: {
    textInventory: "全ファイル：記録中または破損 {0}、読み取り不可 {1}。",
    textOffset: "同じ時刻が繰り返される場合は 01:10:00-04:00 や 01:10:00-05:00 のように時差を付けてください。", textPending: "書き込みが未完了または失敗しました。しばらくしてから更新してください。",
    textUncertain: "期間が重なる可能性のあるファイル：{0}。", textFrames: "補助ツールの記録がない接続：{0}、送信記録のないフレーム：{1}。",
    textInUse: "使用中の可能性がある記録を残しました。他のインスタンスと補助ツールを閉じて再試行してください。",
    textPeriod: "書き出す期間（現地時間）", textFrom: "開始（含む）", textUntil: "終了（含まない）",
    textExtra: "今回のみプロトコルの詳細を追加", textScope: "完全ログのイベントと件数のみを追加します。通信内容は含みません。",
    textDaily: "通常ログとクラッシュ記録", textManual: "完全ログ", textLoss: "記録の欠落", textScan: "ログを読み込み中…", textRefresh: "期間を更新",
    textSelected: "書き出せる記録は {0} 件です。", textMissing: "この期間に書き出せる記録はありません。記録がオフか保存期限を過ぎた可能性があります。期間を変えてください。",
    textManualOnly: "この期間の通常ログとクラッシュ記録はありません。完全ログを探すには、今回の書き出しにプロトコルの詳細を含めてください。",
    textGap: "記録中または破損：{0}、読み取り不可：{1}、確認または関連付けができない記録：{2}。", textRead: "ログを読み取れません。フォルダーの権限を確認し、更新してください。",
    textInvalid: "現地時間を YYYY-MM-DD HH:mm:ss 形式で入力し、終了は開始より後にしてください。",
    textRemove: "過去のテキストログを削除", textConfirm: "今回の起動前の通常ログ、クラッシュ記録、完全ログを ReadBoard のテキストログも含めて削除します。画像と旧版のファイルは残ります。元に戻せません。",
    textRemoved: "過去のテキストログを削除しました。", textFailed: "一部のログを削除できません。フォルダーの権限を確認し、再試行してください。", textSave: "期間を更新し、保存先を確認してください。",
  },
  KoKr: {
    textInventory: "전체 파일: 미완료 또는 손상 {0}개, 읽기 실패 {1}개.",
    textOffset: "시간이 반복되는 경우 01:10:00-04:00 또는 01:10:00-05:00처럼 시차를 붙이세요.", textPending: "일부 기록을 쓰는 중이거나 쓰지 못했습니다. 잠시 후 새로 고치세요.",
    textUncertain: "이 기간과 겹칠 수 있는 파일: {0}개.", textFrames: "도우미 기록이 없는 연결: {0}개. 전송 기록이 없는 프레임: {1}개.",
    textInUse: "사용 중일 수 있는 기록은 건너뛰었습니다. 다른 인스턴스와 도우미를 닫고 다시 시도하세요.",
    textPeriod: "내보낼 기간(현지 시간)", textFrom: "시작(포함)", textUntil: "종료(제외)",
    textExtra: "이번에만 프로토콜 세부 정보 포함", textScope: "전체 로그의 이벤트와 횟수만 추가합니다. 메시지 원문은 제외합니다.",
    textDaily: "일상 및 충돌 기록", textManual: "전체 로그", textLoss: "누락된 기록", textScan: "기록 읽는 중…", textRefresh: "기간 새로 고침",
    textSelected: "내보낼 기록: {0}개", textMissing: "이 기간에 내보낼 기록이 없습니다. 기록이 꺼져 있었거나 만료되었을 수 있습니다. 기간을 바꿔 보세요.",
    textManualOnly: "해당 기간에 일상 로그와 충돌 기록이 없습니다. 전체 로그를 찾으려면 ‘이번에만 프로토콜 세부 정보 포함’을 선택하세요.",
    textGap: "미완료 또는 손상된 파일: {0}, 읽기 실패: {1}, 확인 또는 연결할 수 없는 기록: {2}", textRead: "기록을 읽을 수 없습니다. 폴더 권한을 확인하고 새로 고치세요.",
    textInvalid: "현지 시간을 YYYY-MM-DD HH:mm:ss 형식으로 입력하세요. 종료 시간은 시작 시간보다 늦어야 합니다.",
    textRemove: "이전 텍스트 로그 삭제", textConfirm: "ReadBoard 텍스트 기록을 포함해 이전 실행의 일상, 충돌 및 전체 로그를 삭제할까요? 이미지와 구버전 파일은 유지됩니다. 되돌릴 수 없습니다.",
    textRemoved: "이전 텍스트 로그를 삭제했습니다.", textFailed: "일부 로그를 삭제하지 못했습니다. 폴더 권한을 확인하고 다시 시도하세요.", textSave: "기간을 새로 고치고 저장 위치를 확인하세요.",
  },
  ThTh: {
    textInventory: "ไฟล์ทั้งหมด: ยังไม่ปิดหรือเสียหาย {0} อ่านไม่ได้ {1}",
    textOffset: "หากเวลาซ้ำกัน ให้ระบุผลต่างจาก UTC เช่น 01:10:00-04:00 หรือ 01:10:00-05:00", textPending: "บางรายการยังเขียนไม่เสร็จหรือเขียนไม่สำเร็จ โปรดรีเฟรชอีกครั้งในภายหลัง",
    textUncertain: "ไฟล์ที่อาจอยู่ในช่วงเวลานี้: {0}", textFrames: "การเชื่อมต่อที่ไม่มีบันทึกจากผู้ช่วย: {0} เฟรมที่ไม่มีบันทึกการส่ง: {1}",
    textInUse: "ข้ามบันทึกที่อาจยังใช้งานอยู่ โปรดปิดแอปที่เปิดซ้ำและ ReadBoard แล้วลองอีกครั้ง",
    textPeriod: "ช่วงเวลาที่ส่งออก (เวลาท้องถิ่น)", textFrom: "เริ่ม (รวมเวลานี้)", textUntil: "สิ้นสุด (ไม่รวมเวลานี้)",
    textExtra: "เพิ่มรายละเอียดโปรโตคอลเฉพาะครั้งนี้", textScope: "เพิ่มเฉพาะเหตุการณ์และจำนวนจากบันทึกแบบเต็ม ไม่รวมข้อความต้นฉบับ",
    textDaily: "บันทึกประจำวันและข้อขัดข้อง", textManual: "บันทึกแบบเต็ม", textLoss: "บันทึกที่สูญหาย", textScan: "กำลังอ่านบันทึก…", textRefresh: "รีเฟรชช่วงเวลา",
    textSelected: "บันทึกที่ส่งออกได้: {0} รายการ", textMissing: "ไม่มีบันทึกที่ส่งออกได้ในช่วงนี้ อาจปิดการบันทึกไว้หรือบันทึกหมดอายุแล้ว ลองเปลี่ยนช่วงเวลา",
    textManualOnly: "ไม่พบบันทึกประจำวันหรือข้อขัดข้องในช่วงนี้ หากต้องการค้นหาบันทึกแบบเต็ม ให้เลือกรวมรายละเอียดโปรโตคอลเฉพาะครั้งนี้",
    textGap: "ไฟล์ที่ยังไม่ปิดหรือเสียหาย: {0} อ่านไม่ได้: {1} บันทึกที่ตรวจสอบหรือเชื่อมโยงไม่ได้: {2}", textRead: "อ่านบันทึกไม่ได้ ตรวจสอบสิทธิ์ของโฟลเดอร์แล้วรีเฟรช",
    textInvalid: "ป้อนเวลาท้องถิ่นในรูปแบบ YYYY-MM-DD HH:mm:ss เวลาสิ้นสุดต้องอยู่หลังเวลาเริ่ม",
    textRemove: "ล้างบันทึกข้อความเดิม", textConfirm: "ลบบันทึกประจำวัน ข้อขัดข้อง และบันทึกแบบเต็มจากการเปิดแอปครั้งก่อน รวมถึงบันทึกข้อความของ ReadBoard หรือไม่ ภาพและไฟล์รุ่นเก่าจะยังอยู่ ยกเลิกการลบไม่ได้",
    textRemoved: "ล้างบันทึกข้อความเดิมแล้ว", textFailed: "ล้างไม่ครบ ตรวจสอบสิทธิ์ของโฟลเดอร์แล้วลองอีกครั้ง", textSave: "รีเฟรชช่วงเวลาและตรวจสอบตำแหน่งบันทึก",
  },
});

function civil(ms: number, offset: number): string {
  return new Date(ms - offset * 60000).toISOString().slice(0, 19).replace("T", " ");
}

function local(ms: number): string {
  const offset = new Date(ms).getTimezoneOffset();
  const text = civil(ms, offset);
  // Try the offsets on either side of a transition. Not all changes are one hour.
  for (const day of [-1, 1]) {
    const other = new Date(ms + day * 86400000).getTimezoneOffset();
    if (other !== offset && new Date(ms + (other - offset) * 60000).getTimezoneOffset() === other) {
      const minutes = Math.abs(offset);
      const two = (n: number) => String(n).padStart(2, "0");
      return text + (offset > 0 ? "-" : "+") + two(Math.floor(minutes / 60)) + ":" + two(minutes % 60);
    }
  }
  return text;
}

function parse(value: string): number {
  const ms = Date.parse(value.replace(" ", "T"));
  // Round-trip the offset too: a missing hour, an ambiguous bare hour and
  // an offset that does not apply here must not silently change the selection.
  return ms >= 0 && local(ms) === value ? ms : NaN;
}

export function textExport(body: HTMLElement, refreshSize: () => Promise<void>) {
  const open = button(t("DiagnosticsDialog.openLogs"), () => run({ type: "OpenLogFolder" }));
  open.dataset.key = "diagnostics.openLogs";
  const remove = button(product("textRemove"), async () => {
    const message = document.createElement("div");
    message.textContent = product("textConfirm");
    if (!await ask(product("textRemove"), message, product("textRemove"), product("cancel"), true)) return;
    busy(true);
    const result = await run({ type: "ClearDiagnosticHistory" }, undefined,
      key => key === "product.textFailed" || key === "product.textInUse");
    busy(false);
    if (document.activeElement === body) remove.focus({ preventScroll: true });
    extra.checked = false;
    const cleared = result?.type === "Done";
    const skipped = result?.type === "Refused" && result.message_key === "product.textInUse";
    show(product(cleared ? "textRemoved" : skipped ? "textInUse" : "textFailed"), !cleared);
    void refreshSize();
    void check(true);
  });
  remove.dataset.key = "diagnostics.clearText";
  remove.classList.add("danger");
  actions(body, open, remove);
  groupTitle(body, product("textPeriod"));
  const times = groupNote(body, "");
  times.classList.add("diag-feedback");
  const field = (key: string, label: string) => {
    const input = document.createElement("input");
    input.type = "text";
    input.className = "diag-time";
    input.placeholder = "YYYY-MM-DD HH:mm:ss";
    input.dataset.key = `diagnostics.${key}`;
    row(body, label, "", input);
    return input;
  };
  const start = field("start", product("textFrom"));
  const end = field("end", product("textUntil"));
  const extra = switchRow(body, product("textExtra"), product("textScope"), false).input;
  extra.dataset.key = "diagnostics.details";
  let ready = false, hasText = false;
  const images = state.view?.readboard.kind === "Native" ? imageExport(body, selected, local, update) : null;
  function update() {
    const review = images?.update(ready);
    save.disabled = !ready || !!review?.loading || !(hasText || review?.selected);
  }
  const feedback = groupNote(body, "");
  feedback.classList.add("diag-feedback");
  feedback.dataset.key = "diagnostics.rangeStatus";
  groupNote(body, product("diagnosticsShare"));
  const refresh = button(product("textRefresh"), () => { void refreshSize(); void check(!edited && !extra.checked); });
  refresh.dataset.key = "diagnostics.refresh";
  const save = button(t("DiagnosticsDialog.exportDefault"), async () => {
    const selection = selected();
    if (!selection) return;
    busy(true);
    extra.checked = false;
    show(t("DiagnosticsDialog.exporting"));
    const result = await run({ type: "ExportDiagnostics", selection, images: images?.consume() ?? null }, undefined,
      key => key === "product.textSave" || key === "product.imageUnavailable");
    busy(false);
    if (result?.type === "Exported") show(`${t("DiagnosticsDialog.exportSuccess")} ${result.path}`);
    else if (result?.type === "Unchanged") show(product("imageCancelled"));
    else if (result?.type === "Refused" && result.message_key === "product.imageUnavailable") show(product("imageUnavailable"), true);
    else show(`${t("DiagnosticsDialog.exportFailure")} ${product("textSave")}`, true);
    await check(false);
    if (document.activeElement === body) (save.disabled ? refresh : save).focus({ preventScroll: true });
  });
  save.dataset.key = "diagnostics.export";
  actions(body, refresh, save);
  const status = groupNote(body, "");
  status.classList.add("diag-feedback");
  status.dataset.key = "diagnostics.exportStatus";
  function show(text: string, error = false) {
    status.setAttribute("role", error ? "alert" : "status");
    status.textContent = text;
    body.scrollTop = body.scrollHeight;
  }
  function busy(value: boolean) {
    if (value) {
      generation++;
      clearTimeout(timer);
      // Disabling the focused trigger would send Escape and Tab outside the dialog in WebKit.
      body.tabIndex = -1;
      body.focus({ preventScroll: true });
    }
    start.disabled = end.disabled = extra.disabled = remove.disabled = refresh.disabled = value;
    ready = false;
    update();
  }
  function selected(): DiagnosticSelection | null {
    const start_ms = parse(start.value), end_ms = parse(end.value);
    return start_ms < end_ms ? { start_ms, end_ms, details: extra.checked } : null;
  }
  function describe(h: DiagnosticHistory) {
    const spans = (name: string, list: number[][]) => {
      const periods: number[][] = [];
      for (const [a, b] of list.sort(([x], [y]) => x - y)) {
        const last = periods.at(-1);
        if (last && Math.floor(a / 1000) <= Math.floor(last[1] / 1000)) last[1] = Math.max(last[1], b);
        else periods.push([a, b]);
      }
      return periods.length ? `${name}: ${periods.map(([a, b]) => {
        const from = local(a), to = local(b);
        return from === to ? from : `${from} – ${from.slice(0, 10) === to.slice(0, 10) ? to.slice(11) : to}`;
      }).join("\n")}` : "";
    };
    times.textContent = [spans(product("textDaily"), h.daily), spans(product("textManual"), h.details),
      spans(product("textLoss"), h.losses), h.inventory_incomplete || h.inventory_unreadable
        ? product("textInventory", h.inventory_incomplete, h.inventory_unreadable) : ""].filter(Boolean).join("\n");
  }
  let generation = 0, timer = 0, edited = false;
  let pending: Promise<DiagnosticHistory> | undefined;
  async function check(reset: boolean) {
    const id = ++generation;
    clearTimeout(timer);
    if (reset) images?.clear();
    ready = false;
    update();
    feedback.setAttribute("role", "status");
    const choice = reset ? null : selected();
    if (!reset && !choice) {
      start.setAttribute("aria-invalid", String(!Number.isFinite(parse(start.value))));
      end.setAttribute("aria-invalid", String(Number.isFinite(parse(start.value)) || !Number.isFinite(parse(end.value))));
      feedback.setAttribute("role", "alert");
      feedback.textContent = product("textInvalid") + " " + product("textOffset");
      return;
    }
    feedback.textContent = product("textScan");
    try {
      // A slow disk should never build up a queue of scans for stale edits.
      if (pending) {
        await pending.catch(() => undefined);
        if (id !== generation) return;
      }
      pending = diagnosticHistory(choice);
      let h = await pending;
      if (id !== generation) return;
      const atBottom = body.scrollHeight - body.scrollTop - body.clientHeight < 2;
      describe(h);
      if (reset) {
        edited = false;
        start.removeAttribute("aria-invalid");
        end.removeAttribute("aria-invalid");
        const all = [...h.daily, ...h.details];
        start.value = local(all.reduce((n, span) => Math.min(n, span[0]), Date.now()));
        end.value = local(all.reduce((n, span) => Math.max(n, span[1]), Date.now()) + 1000);
        // Inventory includes all channels and even files beyond the last known
        // event. Scope its warnings to the concrete selection before display.
        if (!h.pending_or_failed_writes && (h.incomplete || h.unreadable || h.omitted)) {
          pending = diagnosticHistory(selected());
          h = await pending;
          if (id !== generation) return;
          describe(h);
        }
      }
      const messages: string[] = [];
      if (h.pending_or_failed_writes) messages.push(product("textPending"));
      if (h.selected) messages.push(product("textSelected", h.selected));
      else if (!h.pending_or_failed_writes) {
        if (!choice?.details && h.details.some(([a, b]) => !choice || (b >= choice.start_ms && a < choice.end_ms))) {
          messages.push(product("textManualOnly"));
        } else if (!h.unreadable && !h.incomplete && !h.omitted) messages.push(product("textMissing"));
      }
      if (h.incomplete || h.unreadable || h.omitted) messages.push(product("textGap", h.incomplete, h.unreadable, h.omitted));
      if (h.uncertain_files) messages.push(product("textUncertain", h.uncertain_files));
      if (h.missing_frames || h.missing_connections) messages.push(product("textFrames", h.missing_connections, h.missing_frames));
      feedback.textContent = messages.join(" ");
      ready = true;
      hasText = !!h.selected;
      update();
      if (atBottom) body.scrollTop = body.scrollHeight;
    } catch {
      if (id === generation) feedback.textContent = product("textRead");
    } finally {
      if (id === generation) pending = undefined;
    }
  }
  start.oninput = end.oninput = extra.onchange = (event: Event) => {
    generation++;
    if (event.target !== extra) {
      edited = true;
      images?.clear();
    }
    ready = false;
    update();
    status.textContent = "";
    feedback.textContent = product("textScan");
    start.removeAttribute("aria-invalid");
    end.removeAttribute("aria-invalid");
    clearTimeout(timer);
    timer = window.setTimeout(() => void check(false), 250);
  };
  void check(true);
  return { dispose() { generation++; clearTimeout(timer); images?.clear(); } };
}
