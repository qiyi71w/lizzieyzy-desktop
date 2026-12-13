// A download in progress as each place that shows one tells it (引擎设置's footer, the first-use
// guide's footer, 检查更新 and 发现新版本): the source it comes from, its recent speed and the time
// left (only what the core measured: nothing while it cannot tell), a short note when it changed
// source, and the names of the two ways out of a download no address delivered.
import type { DownloadSourceInfo, DownloadSwitchNotice, DownloadSwitchReason } from "./contract/generated";
import { formatBytes } from "./bytes.ts";
import { clockDuration } from "./duration.ts";
import { format, product, registerProduct, t } from "./i18n/index.ts";

registerProduct({
  ZhCn: {
    dlFrom: "来源：{0}",
    dlCustomAt: "自定义加速地址（{0}）",
    dlSwitchSlowConnect: "{0} 连接太慢，已换到 {1}",
    dlSwitchSlowSpeed: "{0} 速度太慢，已换到 {1}",
    dlSwitchStalled: "{0} 长时间没有数据，已换到 {1}",
    dlSwitchFailed: "{0} 下载出错，已换到 {1}",
    dlSwitchSelected: "已换到测得更快的 {1}",
    dlRetry: "重试",
    dlChangeSource: "修改下载源",
  },
  ZhTw: {
    dlFrom: "來源：{0}",
    dlCustomAt: "自訂加速位址（{0}）",
    dlSwitchSlowConnect: "{0} 連線太慢，已換到 {1}",
    dlSwitchSlowSpeed: "{0} 速度太慢，已換到 {1}",
    dlSwitchStalled: "{0} 長時間沒有資料，已換到 {1}",
    dlSwitchFailed: "{0} 下載出錯，已換到 {1}",
    dlSwitchSelected: "已換到測得更快的 {1}",
    dlRetry: "重試",
    dlChangeSource: "修改下載來源",
  },
  EnUs: {
    dlFrom: "Source: {0}",
    dlCustomAt: "Custom accelerator address ({0})",
    dlSwitchSlowConnect: "{0} was slow to connect; switched to {1}",
    dlSwitchSlowSpeed: "{0} was too slow; switched to {1}",
    dlSwitchStalled: "{0} sent no data for a while; switched to {1}",
    dlSwitchFailed: "{0} failed; switched to {1}",
    dlSwitchSelected: "Switched to {1}, which tested faster",
    dlRetry: "Retry",
    dlChangeSource: "Change download source",
  },
  JaJp: {
    dlFrom: "ダウンロード元：{0}",
    dlCustomAt: "カスタム高速化アドレス（{0}）",
    dlSwitchSlowConnect: "{0} の接続が遅いため、{1} に切り替えました",
    dlSwitchSlowSpeed: "{0} が遅すぎるため、{1} に切り替えました",
    dlSwitchStalled: "{0} からしばらくデータが届かないため、{1} に切り替えました",
    dlSwitchFailed: "{0} でエラーが起きたため、{1} に切り替えました",
    dlSwitchSelected: "より速い {1} に切り替えました",
    dlRetry: "再試行",
    dlChangeSource: "ダウンロード元を変更",
  },
  KoKr: {
    dlFrom: "다운로드 소스: {0}",
    dlCustomAt: "사용자 지정 가속 주소({0})",
    dlSwitchSlowConnect: "{0} 연결이 너무 느려 {1}(으)로 바꿨습니다",
    dlSwitchSlowSpeed: "{0} 속도가 너무 느려 {1}(으)로 바꿨습니다",
    dlSwitchStalled: "{0}에서 한동안 데이터가 오지 않아 {1}(으)로 바꿨습니다",
    dlSwitchFailed: "{0}에서 오류가 나 {1}(으)로 바꿨습니다",
    dlSwitchSelected: "더 빠른 {1}(으)로 바꿨습니다",
    dlRetry: "다시 시도",
    dlChangeSource: "다운로드 소스 변경",
  },
  ThTh: {
    dlFrom: "แหล่งดาวน์โหลด: {0}",
    dlCustomAt: "ที่อยู่เร่งความเร็วที่กำหนดเอง ({0})",
    dlSwitchSlowConnect: "{0} เชื่อมต่อช้าเกินไป จึงเปลี่ยนไปใช้ {1}",
    dlSwitchSlowSpeed: "{0} ช้าเกินไป จึงเปลี่ยนไปใช้ {1}",
    dlSwitchStalled: "{0} ไม่ส่งข้อมูลมาสักพัก จึงเปลี่ยนไปใช้ {1}",
    dlSwitchFailed: "{0} ดาวน์โหลดผิดพลาด จึงเปลี่ยนไปใช้ {1}",
    dlSwitchSelected: "เปลี่ยนไปใช้ {1} ซึ่งทดสอบแล้วเร็วกว่า",
    dlRetry: "ลองอีกครั้ง",
    dlChangeSource: "เปลี่ยนแหล่งดาวน์โหลด",
  },
});

/** A source by the name the user knows it by: GitHub, a site's name, the official host, or the
 *  custom accelerator with its host (the core gives it no name of its own). */
export function sourceName(source: DownloadSourceInfo): string {
  return source.kind.kind === "custom" ? product("dlCustomAt", source.destination) : source.label || source.destination;
}

/** What a running download shows beside its bytes: where it comes from, how fast it went lately
 *  and how long is left, each null while the core has no such measure (a paused, verifying or
 *  just started transfer, or one whose total it does not know). */
export interface TransferText { source: string | null; speed: string | null; remaining: string | null }
export function transferText(transfer: { source?: DownloadSourceInfo; bytesPerSec?: number; etaSecs?: number }): TransferText {
  return {
    source: transfer.source ? product("dlFrom", sourceName(transfer.source)) : null,
    speed: transfer.bytesPerSec == null ? null : `${formatBytes(transfer.bytesPerSec)}/s`,
    remaining: transfer.etaSecs == null ? null : format(t("WholeGameAnalysis.remaining"), clockDuration(transfer.etaSecs * 1000)),
  };
}

const SWITCH_TEXT: Record<DownloadSwitchReason, string> = {
  slowConnect: "dlSwitchSlowConnect",
  slowSpeed: "dlSwitchSlowSpeed",
  stalled: "dlSwitchStalled",
  failed: "dlSwitchFailed",
  selected: "dlSwitchSelected",
};
/** Why and where a download changed source; null for its first source (no switch to report). */
export function switchText(notice: DownloadSwitchNotice): string | null {
  return notice.from ? product(SWITCH_TEXT[notice.reason], sourceName(notice.from), sourceName(notice.to)) : null;
}

/** How long a switch stays told: long enough to read, then the line shows the source again. */
const NOTICE_MS = 8000;
/** The switch told last, per kind of download (the part of `owner` before its `:`; one resource
 *  task runs at a time, one update download): whose it was, which one and until when. A later
 *  transfer of the kind replaces it, so ended transfers leave nothing behind. */
const told = new Map<string, { owner: string; id: string; until: number }>();
/** The switch `owner`'s download made lately, for `NOTICE_MS` after it is first shown, else null.
 *  `repaint` draws the place again once the note is over (a stalled transfer sends no view then).
 *  A download that has not switched (`notice` undefined) forgets the last one, so the next
 *  transfer of the same file tells its own switch again. */
export function recentSwitch(owner: string, notice: DownloadSwitchNotice | undefined, repaint: () => void): string | null {
  const kind = owner.split(":")[0]!;
  if (!notice) { told.delete(kind); return null; }
  const text = switchText(notice);
  if (!text) return null;
  const id = JSON.stringify(notice), now = Date.now();
  let entry = told.get(kind);
  if (entry?.owner !== owner || entry.id !== id) {
    entry = { owner, id, until: now + NOTICE_MS };
    told.set(kind, entry);
    setTimeout(repaint, NOTICE_MS + 50);
  }
  return now < entry.until ? text : null;
}
