// The portable program's first start (src-tauri portable_start.rs, lizzie_core::storage::portable):
// before the program starts, this window asks once whether to copy the data of LizzieYzy Next
// installed on this computer into the portable folder's user-data, with the space it needs; the
// copy shows its progress and can be cancelled, which removes what it copied and asks again. The
// program starts when the question is answered and this window closes; closing it unanswered quits,
// and the next start asks again.
import { Channel, invoke } from "@tauri-apps/api/core";
import "./design/window";
import { mountProductBar } from "./chrome/windowBar";
import { formatBytes } from "./bytes";
import type { Language } from "./contract/generated";
import { button, footer, primaryButton } from "./engine/controls";
import { product, registerProduct, setLanguage } from "./i18n";
import "./portableStart.css";

registerProduct({
  ZhCn: {
    portableTitle: "把本机已有的数据复制到便携文件夹？",
    portableBody: "这台电脑上已经在用 LizzieYzy Next。把它的设置、引擎、存档和日志复制到这里的 user-data 文件夹，便携版启动后就能直接使用。原来的数据不会改动。",
    portableSize: "需要空间：{0}",
    portableEmptyNote: "选择“从空白开始”后，以后不再询问。",
    portableCopy: "复制数据",
    portableEmpty: "从空白开始",
    portableCopying: "正在复制数据…",
    portableCopyingNote: "复制完成后 LizzieYzy Next 会自动启动。",
    portableProgress: "已复制 {0}，共 {1}",
    portableCancelling: "正在取消…",
    portableCancelled: "已取消复制，复制了一部分的数据已删除。",
    portableFailed: "数据未能复制（{0}）。这次复制的数据没有留在便携文件夹里。",
    portableFailedLeft: "数据未能复制（{0}）。复制了一部分的数据没能删除，下次启动时会删除。",
    portableEmptyFailed: "无法写入便携文件夹（{0}）。",
    portableMoveUnfinished: "已安装的 LizzieYzy Next 还没完成 0.1.0 数据迁移，暂时不能复制。请先启动一次已安装的 LizzieYzy Next，再重新打开便携版。",
    portableFolderMoving: "已安装的 LizzieYzy Next 正在移动引擎与棋谱文件夹，或上次移动没有完成，所以没有复制任何内容。请等移动完成；如果已安装的 LizzieYzy Next 没有在运行，请先启动一次，再重试。",
    portableFolderUnavailable: "无法读取已安装的 LizzieYzy Next 的引擎与棋谱文件夹，没有复制任何内容。请接上它所在的磁盘，再重试：{0}",
  },
  ZhTw: {
    portableTitle: "把本機已有的資料複製到可攜資料夾？",
    portableBody: "這台電腦上已經在使用 LizzieYzy Next。把它的設定、引擎、存檔和記錄檔複製到這裡的 user-data 資料夾，可攜版啟動後就能直接使用。原來的資料不會變更。",
    portableSize: "需要空間：{0}",
    portableEmptyNote: "選擇「從空白開始」後，之後不再詢問。",
    portableCopy: "複製資料",
    portableEmpty: "從空白開始",
    portableCopying: "正在複製資料…",
    portableCopyingNote: "複製完成後 LizzieYzy Next 會自動啟動。",
    portableProgress: "已複製 {0}，共 {1}",
    portableCancelling: "正在取消…",
    portableCancelled: "已取消複製，複製了一部分的資料已刪除。",
    portableFailed: "資料未能複製（{0}）。這次複製的資料沒有留在可攜資料夾裡。",
    portableFailedLeft: "資料未能複製（{0}）。複製了一部分的資料沒能刪除，下次啟動時會刪除。",
    portableEmptyFailed: "無法寫入可攜資料夾（{0}）。",
    portableMoveUnfinished: "已安裝的 LizzieYzy Next 還沒完成 0.1.0 資料遷移，暫時無法複製。請先啟動一次已安裝的 LizzieYzy Next，再重新開啟可攜版。",
    portableFolderMoving: "已安裝的 LizzieYzy Next 正在移動引擎與棋譜資料夾，或上次移動沒有完成，所以沒有複製任何內容。請等移動完成；如果已安裝的 LizzieYzy Next 沒有在執行，請先啟動一次，再重試。",
    portableFolderUnavailable: "無法讀取已安裝的 LizzieYzy Next 的引擎與棋譜資料夾，沒有複製任何內容。請接上它所在的磁碟，再重試：{0}",
  },
  EnUs: {
    portableTitle: "Copy your existing data into this portable folder?",
    portableBody: "LizzieYzy Next is already set up on this computer. Copy its settings, engines, saved games and logs into the user-data folder here, and the portable version starts with them. The original data is not changed.",
    portableSize: "Space needed: {0}",
    portableEmptyNote: "If you start empty, you won't be asked again.",
    portableCopy: "Copy data",
    portableEmpty: "Start empty",
    portableCopying: "Copying your data…",
    portableCopyingNote: "LizzieYzy Next starts when the copy is done.",
    portableProgress: "{0} of {1} copied",
    portableCancelling: "Cancelling…",
    portableCancelled: "Copy cancelled. The partly copied data was removed.",
    portableFailed: "The data could not be copied ({0}). Nothing from this copy is left in the portable folder.",
    portableFailedLeft: "The data could not be copied ({0}). Part of it could not be removed yet; it is removed at the next start.",
    portableEmptyFailed: "The portable folder cannot be written to ({0}).",
    portableMoveUnfinished: "The installed LizzieYzy Next has not finished its 0.1.0 data migration, so its data cannot be copied yet. Start the installed LizzieYzy Next once, then open the portable version again.",
    portableFolderMoving: "The installed LizzieYzy Next is moving its engines and games folder, or an earlier move did not finish, so nothing was copied. Wait for the move to finish. If the installed LizzieYzy Next is not running, start it once. Then try again.",
    portableFolderUnavailable: "The engines and games folder of the installed LizzieYzy Next cannot be read, so nothing was copied. Connect the disk it is on, then try again: {0}",
  },
  JaJp: {
    portableTitle: "既存のデータをポータブルフォルダーにコピーしますか？",
    portableBody: "このコンピューターでは LizzieYzy Next がすでに使われています。その設定、エンジン、保存データ、ログをここの user-data フォルダーにコピーすると、ポータブル版ですぐに使えます。元のデータは変更されません。",
    portableSize: "必要な空き容量：{0}",
    portableEmptyNote: "「空の状態で開始」を選ぶと、今後は確認しません。",
    portableCopy: "データをコピー",
    portableEmpty: "空の状態で開始",
    portableCopying: "データをコピーしています…",
    portableCopyingNote: "コピーが終わると LizzieYzy Next が起動します。",
    portableProgress: "{1} 中 {0} をコピー済み",
    portableCancelling: "キャンセルしています…",
    portableCancelled: "コピーをキャンセルしました。途中までコピーしたデータは削除しました。",
    portableFailed: "データをコピーできませんでした（{0}）。今回のコピーのデータはポータブルフォルダーに残っていません。",
    portableFailedLeft: "データをコピーできませんでした（{0}）。途中までコピーしたデータを削除できませんでした。次回の起動時に削除します。",
    portableEmptyFailed: "ポータブルフォルダーに書き込めません（{0}）。",
    portableMoveUnfinished: "インストール版の LizzieYzy Next の 0.1.0 データ移行がまだ終わっていないため、今はコピーできません。インストール版の LizzieYzy Next を一度起動してから、ポータブル版を開き直してください。",
    portableFolderMoving: "インストール版の LizzieYzy Next がエンジンと棋譜のフォルダーを移動しているか、前回の移動が終わっていないため、何もコピーしていません。移動が終わるまでお待ちください。インストール版の LizzieYzy Next が起動していない場合は、一度起動してから、もう一度お試しください。",
    portableFolderUnavailable: "インストール版の LizzieYzy Next のエンジンと棋譜のフォルダーを読み取れないため、何もコピーしていません。そのディスクを接続してから、もう一度お試しください：{0}",
  },
  KoKr: {
    portableTitle: "이 컴퓨터의 데이터를 포터블 폴더로 복사할까요?",
    portableBody: "이 컴퓨터에서 이미 LizzieYzy Next를 사용하고 있습니다. 설정, 엔진, 저장 데이터, 로그를 이곳의 user-data 폴더로 복사하면 포터블 버전에서 바로 사용할 수 있습니다. 원래 데이터는 변경되지 않습니다.",
    portableSize: "필요한 공간: {0}",
    portableEmptyNote: "'빈 상태로 시작'을 선택하면 다시 묻지 않습니다.",
    portableCopy: "데이터 복사",
    portableEmpty: "빈 상태로 시작",
    portableCopying: "데이터를 복사하는 중…",
    portableCopyingNote: "복사가 끝나면 LizzieYzy Next가 시작됩니다.",
    portableProgress: "{1} 중 {0} 복사됨",
    portableCancelling: "취소하는 중…",
    portableCancelled: "복사를 취소했습니다. 일부 복사된 데이터는 삭제했습니다.",
    portableFailed: "데이터를 복사하지 못했습니다({0}). 이번 복사의 데이터는 포터블 폴더에 남아 있지 않습니다.",
    portableFailedLeft: "데이터를 복사하지 못했습니다({0}). 일부 복사된 데이터를 아직 삭제하지 못했습니다. 다음 시작 때 삭제합니다.",
    portableEmptyFailed: "포터블 폴더에 쓸 수 없습니다({0}).",
    portableMoveUnfinished: "설치된 LizzieYzy Next의 0.1.0 데이터 이전이 아직 끝나지 않아 지금은 복사할 수 없습니다. 설치된 LizzieYzy Next를 한 번 시작한 다음 포터블 버전을 다시 여세요.",
    portableFolderMoving: "설치된 LizzieYzy Next가 엔진과 기보 폴더를 옮기는 중이거나 이전 이동이 끝나지 않아 아무것도 복사하지 않았습니다. 이동이 끝날 때까지 기다리세요. 설치된 LizzieYzy Next가 실행 중이 아니면 한 번 시작한 다음 다시 시도하세요.",
    portableFolderUnavailable: "설치된 LizzieYzy Next의 엔진과 기보 폴더를 읽을 수 없어 아무것도 복사하지 않았습니다. 폴더가 있는 디스크를 연결한 다음 다시 시도하세요: {0}",
  },
  ThTh: {
    portableTitle: "คัดลอกข้อมูลที่มีอยู่ในเครื่องนี้ไปยังโฟลเดอร์เวอร์ชันพกพาไหม",
    portableBody: "เครื่องนี้ใช้งาน LizzieYzy Next อยู่แล้ว คัดลอกการตั้งค่า เอนจิน เกมที่บันทึกไว้ และล็อกไปยังโฟลเดอร์ user-data ที่นี่ เพื่อให้เวอร์ชันพกพาใช้งานได้ทันที ข้อมูลเดิมจะไม่ถูกเปลี่ยนแปลง",
    portableSize: "พื้นที่ที่ต้องใช้: {0}",
    portableEmptyNote: "หากเลือก \"เริ่มแบบว่างเปล่า\" จะไม่ถามอีก",
    portableCopy: "คัดลอกข้อมูล",
    portableEmpty: "เริ่มแบบว่างเปล่า",
    portableCopying: "กำลังคัดลอกข้อมูล…",
    portableCopyingNote: "LizzieYzy Next จะเริ่มทำงานเมื่อคัดลอกเสร็จ",
    portableProgress: "คัดลอกแล้ว {0} จาก {1}",
    portableCancelling: "กำลังยกเลิก…",
    portableCancelled: "ยกเลิกการคัดลอกแล้ว และลบข้อมูลที่คัดลอกไปบางส่วนแล้ว",
    portableFailed: "คัดลอกข้อมูลไม่ได้ ({0}) ไม่มีข้อมูลจากการคัดลอกครั้งนี้เหลืออยู่ในโฟลเดอร์เวอร์ชันพกพา",
    portableFailedLeft: "คัดลอกข้อมูลไม่ได้ ({0}) ยังลบข้อมูลที่คัดลอกไปบางส่วนไม่ได้ จะลบเมื่อเริ่มโปรแกรมครั้งถัดไป",
    portableEmptyFailed: "เขียนลงโฟลเดอร์เวอร์ชันพกพาไม่ได้ ({0})",
    portableMoveUnfinished: "LizzieYzy Next ที่ติดตั้งไว้ยังย้ายข้อมูล 0.1.0 ไม่เสร็จ จึงยังคัดลอกไม่ได้ ให้เปิด LizzieYzy Next ที่ติดตั้งไว้หนึ่งครั้ง แล้วเปิดเวอร์ชันพกพาอีกครั้ง",
    portableFolderMoving: "LizzieYzy Next ที่ติดตั้งไว้กำลังย้ายโฟลเดอร์เอนจินและบันทึกเกม หรือการย้ายครั้งก่อนยังไม่เสร็จ จึงไม่ได้คัดลอกข้อมูลใด ๆ โปรดรอให้การย้ายเสร็จสิ้น หาก LizzieYzy Next ที่ติดตั้งไว้ไม่ได้ทำงานอยู่ ให้เปิดหนึ่งครั้งแล้วลองอีกครั้ง",
    portableFolderUnavailable: "อ่านโฟลเดอร์เอนจินและบันทึกเกมของ LizzieYzy Next ที่ติดตั้งไว้ไม่ได้ จึงไม่ได้คัดลอกข้อมูลใด ๆ โปรดเชื่อมต่อดิสก์ที่เก็บโฟลเดอร์แล้วลองอีกครั้ง: {0}",
  },
});

/** src-tauri portable_start::FirstStartView. */
interface FirstStartView {
  language: Language;
  /** The space the copy needs. */
  bytes: number;
  /** Where the installed program's 引擎与棋谱文件夹 should be while it cannot be read; the space
   *  needed is not known then. */
  folder_unavailable: string | null;
  /** The installed program has not finished moving that folder. */
  folder_moving: boolean;
}

/** src-tauri portable_start::CopyEvent. */
type CopyEvent =
  | { kind: "progress"; copied: number; total: number }
  | { kind: "cancelled" }
  | { kind: "failed"; detail: string; left: boolean; move_unfinished: boolean; folder_unavailable: boolean; folder_moving: boolean };

/** A note under the question: what happened to the last attempt. */
interface Status {
  text: string;
  warning: boolean;
}

function element<K extends keyof HTMLElementTagNameMap>(tag: K, className: string, text = ""): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  el.className = className;
  el.textContent = text;
  return el;
}

export async function bootPortableStart(): Promise<void> {
  let view = await invoke<FirstStartView>("portable_start_view");
  setLanguage(view.language);
  const heading = document.createElement("div");
  document.body.append(heading);
  await mountProductBar(heading, document.title);
  const content = element("main", "portable-content");
  const bar = element("footer", "portable-footer");
  document.body.append(content, bar);

  /** What Esc does: at the question, close the window as its close box does; during the copy, stop it as its Cancel button does. */
  let escape: (() => void) | null = null;
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") escape?.();
  });

  const show = (parts: HTMLElement[], buttons: Parameters<typeof footer>[1], onEscape: (() => void) | null = null) => {
    content.replaceChildren(...parts);
    bar.replaceChildren();
    footer(bar, buttons);
    escape = onEscape;
  };

  /** A status line, in the document and empty before its text comes, so a screen reader reads
   *  the text out when it is set. */
  const statusLine = () => {
    const said = element("p", "portable-status");
    said.setAttribute("role", "status");
    return said;
  };
  const say = (said: HTMLElement, status: Status) => {
    said.classList.toggle("warning", status.warning);
    said.textContent = status.text;
  };

  const ask = async (status: Status | null = null) => {
    view = await invoke<FirstStartView>("portable_start_view");
    if (view.folder_moving) status ??= { text: product("portableFolderMoving"), warning: true };
    if (view.folder_unavailable !== null) status ??= { text: product("portableFolderUnavailable", view.folder_unavailable), warning: true };
    const title = element("h1", "portable-title", product("portableTitle"));
    const body = element("p", "portable-text", product("portableBody"));
    const size = element("p", "portable-size", view.folder_unavailable === null ? product("portableSize", formatBytes(view.bytes)) : "");
    const note = element("p", "portable-note", product("portableEmptyNote"));
    const said = statusLine();
    const copy = primaryButton(product("portableCopy"), () => void start());
    const empty = button(product("portableEmpty"), () => {
      copy.disabled = empty.disabled = true;
      invoke("portable_start_empty").catch((e: unknown) => ask({ text: product("portableEmptyFailed", String(e)), warning: true }));
    });
    // What happened to the last attempt comes first: a long failure must not sink below the fold.
    show([said, title, body, size, note], { primary: copy, others: [empty] }, () => void invoke("portable_start_close"));
    copy.focus();
    // Once the region is in the accessibility tree, so the change is announced.
    if (status) setTimeout(() => say(said, status), 100);
  };

  const start = async () => {
    const title = element("h1", "portable-title", product("portableCopying"));
    title.id = "portable-copying";
    const note = element("p", "portable-text", product("portableCopyingNote"));
    const progress = element("progress", "");
    progress.max = Math.max(view.bytes, 1);
    progress.value = 0;
    const amount = element("span", "portable-amount", product("portableProgress", formatBytes(0), formatBytes(view.bytes)));
    amount.id = "portable-amount";
    progress.setAttribute("aria-labelledby", title.id);
    progress.setAttribute("aria-describedby", amount.id);
    const meter = element("div", "portable-progress");
    meter.append(progress, amount);
    const said = statusLine();
    const cancel = button(product("cancel"), () => {
      cancel.disabled = true;
      say(said, { text: product("portableCancelling"), warning: false });
      void invoke("portable_start_cancel");
    });
    show([title, note, meter, said], { cancel }, () => cancel.click());
    cancel.focus();
    const events = new Channel<CopyEvent>();
    events.onmessage = (event) => {
      switch (event.kind) {
        case "progress":
          progress.max = Math.max(event.total, 1);
          progress.value = event.copied;
          amount.textContent = product("portableProgress", formatBytes(event.copied), formatBytes(event.total));
          break;
        case "cancelled":
          ask({ text: product("portableCancelled"), warning: false });
          break;
        case "failed":
          if (event.move_unfinished) ask({ text: product("portableMoveUnfinished"), warning: true });
          else if (event.folder_moving) ask({ text: product("portableFolderMoving"), warning: true });
          else if (event.folder_unavailable) ask({ text: product("portableFolderUnavailable", event.detail), warning: true });
          else ask({ text: product(event.left ? "portableFailedLeft" : "portableFailed", event.detail), warning: true });
          break;
      }
    };
    await invoke("portable_start_copy", { events });
  };

  await ask();
}
