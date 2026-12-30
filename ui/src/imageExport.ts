import { diagnosticImage, diagnosticImages, type ImageInventory } from "./contract/client";
import type { DiagnosticSelection } from "./contract/generated";
import { actions, button, checkbox, groupNote } from "./engine/controls";
import { product, registerProduct } from "./i18n";

registerProduct({
  ZhCn: {
    imagePreview: "预览截图", imageRisk: "截图可能含账号、聊天或弹窗。请逐张检查，只勾选本次要分享的图片。",
    imageInclude: "附加这张截图", imageCount: "本次已选 {0} 张", imageNone: "该时段没有可预览的截图。",
    imagePrev: "上一张", imageNext: "下一张", imageLoading: "正在读取截图…", imageClose: "取消附图",
    imageFirst: "第一张", imageLast: "最后一张", imageLimit: "每个 ZIP 最多附加 {0} 张。请取消部分勾选，或分批导出。",
    imageGap: "部分截图可能已丢失或无法读取。请稍后重新预览。",
    imageUnavailable: "截图已变化或无法读取。请重新预览并选择。", imageCancelled: "已取消导出。",
  },
  ZhTw: {
    imagePreview: "預覽截圖", imageRisk: "截圖可能含帳號、聊天或彈出視窗。請逐張檢查，只勾選這次要分享的圖片。",
    imageInclude: "附加這張截圖", imageCount: "這次已選 {0} 張", imageNone: "此時段沒有可預覽的截圖。",
    imagePrev: "上一張", imageNext: "下一張", imageLoading: "正在讀取截圖…", imageClose: "取消附圖",
    imageFirst: "第一張", imageLast: "最後一張", imageLimit: "每個 ZIP 最多附加 {0} 張。請取消部分勾選，或分批匯出。",
    imageGap: "部分截圖可能已遺失或無法讀取。請稍後重新預覽。",
    imageUnavailable: "截圖已變更或無法讀取。請重新預覽並選取。", imageCancelled: "已取消匯出。",
  },
  EnUs: {
    imagePreview: "Preview screenshots", imageRisk: "Screenshots may show accounts, chats or pop-ups. Check each image and select only the ones to share this time.",
    imageInclude: "Include this screenshot", imageCount: "Selected this time: {0}", imageNone: "No screenshots to preview for this period.",
    imagePrev: "Previous", imageNext: "Next", imageLoading: "Reading screenshots…", imageClose: "Cancel attachments",
    imageFirst: "First", imageLast: "Last", imageLimit: "Each ZIP can include up to {0} screenshots. Uncheck some or export in batches.",
    imageGap: "Some screenshots may be missing or unreadable. Try previewing again later.",
    imageUnavailable: "A screenshot changed or is unreadable. Preview and select again.", imageCancelled: "Export cancelled.",
  },
  JaJp: {
    imagePreview: "画像をプレビュー", imageRisk: "アカウント、チャット、ポップアップが写ることがあります。1 枚ずつ確認し、今回共有する画像だけを選んでください。",
    imageInclude: "この画像を添付", imageCount: "今回選択した画像：{0} 枚", imageNone: "この期間にプレビューできる画像はありません。",
    imagePrev: "前へ", imageNext: "次へ", imageLoading: "画像を読み込み中…", imageClose: "添付を取り消す",
    imageFirst: "最初", imageLast: "最後", imageLimit: "1 つの ZIP に添付できる画像は {0} 枚までです。一部の選択を解除するか、分けて書き出してください。",
    imageGap: "一部の画像がないか、読み取れません。後でもう一度プレビューしてください。",
    imageUnavailable: "画像が変更されたか読み取れません。もう一度プレビューして選んでください。", imageCancelled: "書き出しをキャンセルしました。",
  },
  KoKr: {
    imagePreview: "스크린샷 미리 보기", imageRisk: "계정, 채팅이나 팝업이 보일 수 있습니다. 한 장씩 확인하고 이번에 공유할 이미지만 선택하세요.",
    imageInclude: "이 스크린샷 첨부", imageCount: "이번에 선택한 이미지: {0}장", imageNone: "이 기간에 미리 볼 스크린샷이 없습니다.",
    imagePrev: "이전", imageNext: "다음", imageLoading: "스크린샷 읽는 중…", imageClose: "첨부 취소",
    imageFirst: "처음", imageLast: "마지막", imageLimit: "ZIP 파일 하나에 최대 {0}장까지 첨부할 수 있습니다. 일부 이미지를 선택 해제하거나 나누어 내보내세요.",
    imageGap: "일부 스크린샷이 없거나 읽을 수 없습니다. 나중에 다시 미리 보세요.",
    imageUnavailable: "스크린샷이 변경되었거나 읽을 수 없습니다. 다시 미리 보고 선택하세요.", imageCancelled: "내보내기를 취소했습니다.",
  },
  ThTh: {
    imagePreview: "ดูตัวอย่างภาพหน้าจอ", imageRisk: "ภาพอาจมีชื่อบัญชี ข้อความแชต หรือหน้าต่างป๊อปอัป ตรวจสอบทีละภาพและเลือกเฉพาะภาพที่ต้องการแชร์ครั้งนี้",
    imageInclude: "แนบภาพนี้", imageCount: "เลือกไว้ครั้งนี้ {0} ภาพ", imageNone: "ไม่มีภาพหน้าจอให้ดูในช่วงเวลานี้",
    imagePrev: "ก่อนหน้า", imageNext: "ถัดไป", imageLoading: "กำลังอ่านภาพหน้าจอ…", imageClose: "ยกเลิกการแนบภาพ",
    imageFirst: "ภาพแรก", imageLast: "ภาพสุดท้าย", imageLimit: "ไฟล์ ZIP แต่ละไฟล์แนบได้สูงสุด {0} ภาพ ยกเลิกการเลือกบางภาพหรือแบ่งส่งออกหลายครั้ง",
    imageGap: "ภาพบางภาพอาจหายไปหรืออ่านไม่ได้ โปรดลองดูตัวอย่างอีกครั้งในภายหลัง",
    imageUnavailable: "ภาพมีการเปลี่ยนแปลงหรืออ่านไม่ได้ โปรดดูตัวอย่างและเลือกอีกครั้ง", imageCancelled: "ยกเลิกการส่งออกแล้ว",
  },
});

export function imageExport(body: HTMLElement, period: () => DiagnosticSelection | null, local: (ms: number) => string,
  changed: () => void) {
  const start = button(product("imagePreview"), () => void scan());
  start.dataset.key = "diagnostics.preview";
  const summary = document.createElement("span");
  summary.setAttribute("role", "status");
  actions(body, start, summary);
  const panel = document.createElement("div");
  body.append(panel);
  groupNote(panel, product("imageRisk"));
  const gap = groupNote(panel, product("imageGap"));
  const limit = groupNote(panel, "");
  limit.setAttribute("role", "status");
  const status = groupNote(panel, "");
  status.className += " diag-feedback";
  const image = document.createElement("img");
  image.className = "diag-preview";
  panel.append(image);
  const first = button(product("imageFirst"), () => void display(0));
  const last = button(product("imageLast"), () => { if (current) void display(current.total - 1); });
  const previous = button(product("imagePrev"), () => void display(at - 1));
  const next = button(product("imageNext"), () => void display(at + 1));
  const { label, input } = checkbox(product("imageInclude"), false);
  input.dataset.key = "diagnostics.includeImage";
  const close = button(product("imageClose"), () => { clear(); changed(); start.focus(); });
  actions(panel, first, previous, next, last, label, close);
  panel.hidden = true;

  let current: ImageInventory | undefined;
  let at = 0, generation = 0, loading = false, url = "";
  const checked = new Set<number>();
  function indices() { return [...checked].sort((a, b) => a - b); }
  function count() {
    summary.textContent = product("imageCount", checked.size);
    limit.textContent = current && checked.size >= current.limit ? product("imageLimit", current.limit) : "";
    limit.hidden = !limit.textContent;
  }
  input.onchange = () => {
    if (input.checked) checked.add(at); else checked.delete(at);
    count();
    changed();
  };
  function forget() {
    image.hidden = true;
    image.removeAttribute("src");
    if (url) URL.revokeObjectURL(url);
    url = "";
  }
  function discard(id: string) { void diagnosticImage(id, null).catch(() => {}); }
  function clear(consume = false) {
    generation++;
    forget();
    if (current && !consume) discard(current.id);
    current = undefined;
    checked.clear();
    input.checked = false;
    summary.textContent = "";
    panel.hidden = true;
    loading = false;
  }
  function wait() {
    status.setAttribute("role", "status");
    status.textContent = product("imageLoading");
    // Focus before disabling the trigger, once across inventory and decode.
    if (!loading) {
      status.tabIndex = 0;
      status.focus({ preventScroll: true });
    }
    loading = true;
    changed();
    forget();
    first.disabled = last.disabled = previous.disabled = next.disabled = input.disabled = true;
    input.checked = false;
  }
  function finished(error = false) {
    loading = false;
    changed();
    if (error) {
      status.setAttribute("role", "alert");
      status.textContent = product("imageUnavailable");
    }
    status.tabIndex = -1;
    if (document.activeElement !== status) return;
    (input.disabled ? close : input).focus({ preventScroll: true });
    // Keep the focused row and the whole preview above the sticky dialog footer.
    panel.scrollIntoView({ block: "center" });
  }
  async function scan() {
    const s = period();
    if (!s || loading) return;
    clear();
    const request = generation;
    panel.hidden = false;
    gap.hidden = limit.hidden = first.hidden = last.hidden = true;
    wait();
    try {
      const list = await diagnosticImages(s);
      if (request !== generation) { discard(list.id); return; }
      current = list;
      gap.hidden = !list.gaps;
      first.hidden = last.hidden = list.total === list.times.length;
      if (list.times.length) await display(0);
      else { status.textContent = product("imageNone"); finished(); }
    } catch { if (request === generation) finished(true); }
  }
  async function display(index: number) {
    if (!current) return;
    const s = period();
    if (!s) return;
    const request = ++generation;
    wait();
    let failed = false;
    try {
      if (index < current.offset || index >= current.offset + current.times.length) {
        const list = await diagnosticImages(s, [current.id, index, indices()]);
        if (request !== generation) return;
        current = list;
        gap.hidden = !list.gaps;
      }
      at = index;
      const time = current.times[index - current.offset];
      const title = `${index + 1} / ${current.total} · ${local(time)} · ${String(time % 1000).padStart(3, "0")} ms`;
      const png = await diagnosticImage(current.id, index);
      if (request !== generation) return;
      image.src = url = URL.createObjectURL(new Blob([png], { type: "image/png" }));
      await image.decode();
      if (request !== generation) return;
      image.alt = status.textContent = title;
      image.hidden = false;
      input.checked = checked.has(index);
      input.disabled = !input.checked && checked.size >= current.limit;
    } catch {
      if (request !== generation) return;
      failed = true;
      forget();
      if (at === index) checked.delete(index);
    }
    first.disabled = previous.disabled = at === 0;
    last.disabled = next.disabled = at + 1 === current.total;
    count();
    finished(failed);
  }
  return {
    clear,
    update(enabled: boolean) {
      start.disabled = !enabled || loading || !!checked.size;
      return { loading, selected: checked.size > 0 };
    },
    consume(): [string, number[]] | null {
      const result: [string, number[]] | null = current && checked.size ? [current.id, indices()] : null;
      clear(!!result);
      return result;
    },
  };
}
