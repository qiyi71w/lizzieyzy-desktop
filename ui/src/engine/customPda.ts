// KataGoPda 激进度设置 (SetKataPDA.java), opened from the "..." beside the toolbar's 激进度 with a
// KataGoPda engine, and the board popup's 优先分析此点 / 清除优先分析 (RightClickMenu.java:148-156,
// 318-336). The core owns the saved choice, the engine's read-back and the priority points; this
// window holds its drafts.
import { run, state, subscribe } from "../app";
import type { CustomPdaMode, Point } from "../contract/generated";
import { formPanel, message } from "../dialogs";
import type { ContextEntry } from "../editing/contextMenu";
import { product, registerProduct, t } from "../i18n";
import { javaDouble, parseJavaDouble } from "../workbench/paint";
import { button, footer, groupNote, primaryButton, row, segmented, switchRow } from "./controls";
import { paramCaption } from "./leelaOptions";

/** The window's title and its 当前激进度 row, in the toolbar's word for PDA (Java's title said the
 *  window works only with KataGoPda engines, which are now the only ones it opens for); the row of
 *  the three PDA choices, which Java shows without a caption; and one note on what the setting
 *  does in a KataGoPda engine, from Java's notes (two of them Chinese only, SetKataPDA.java:280-283,
 *  300-303). */
registerProduct({
  ZhCn: {
    customPdaTitle: "KataGoPda 激进度设置",
    customPdaCurrent: "当前激进度",
    customPdaModeGroup: "PDA 方式",
    customPdaAbout: "激进度控制 KataGoPda 行棋的激进或保守程度。分先一般不用开启；让子要激进（正值），被让子要保守（负值）。KataGoPda 一般按白方计算激进度，可在它的配置文件里改为按黑方或按轮到的一方计算；按白方计算时，执黑被让子要保守，需设为正值。",
  },
  ZhTw: {
    customPdaTitle: "KataGoPda 激進度設定",
    customPdaCurrent: "當前激進度",
    customPdaModeGroup: "PDA 方式",
    customPdaAbout: "激進度控制 KataGoPda 行棋的激進或保守程度。分先一般不用開啟；讓子要激進（正值），被讓子要保守（負值）。KataGoPda 一般按白方計算激進度，可在它的設定檔裡改為按黑方或按輪到的一方計算；按白方計算時，執黑被讓子要保守，需設為正值。",
  },
  EnUs: {
    customPdaTitle: "KataGoPda PDA settings",
    customPdaCurrent: "Current PDA",
    customPdaModeGroup: "PDA mode",
    customPdaAbout: "PDA sets how aggressively or defensively KataGoPda plays. Even games usually leave it off; use a positive value when giving handicap and a negative one when receiving it. KataGoPda usually counts PDA from White's side; its config file can count it from Black's side or from the side to play instead. Counted from White's side, a positive value makes Black play defensively when receiving handicap.",
  },
  JaJp: {
    customPdaTitle: "KataGoPda の PDA 設定",
    customPdaCurrent: "現在の PDA",
    customPdaModeGroup: "PDA の方式",
    customPdaAbout: "PDA は KataGoPda の打ち方の攻撃性と守備性を決めます。互先では通常オフにし、置かせるときは正の値、置くときは負の値にします。KataGoPda は通常白番から見て PDA を数えますが、設定ファイルで黒番から、または手番側から数えるように変えられます。白番から数える場合、置石をもらう黒番を守備的にするには正の値にします。",
  },
  KoKr: {
    customPdaTitle: "KataGoPda PDA 설정",
    customPdaCurrent: "현재 PDA",
    customPdaModeGroup: "PDA 방식",
    customPdaAbout: "PDA는 KataGoPda가 얼마나 공격적으로 또는 수비적으로 둘지 정합니다. 호선에서는 보통 끄고, 접어 줄 때는 양수, 접바둑을 받을 때는 음수로 설정합니다. KataGoPda는 보통 백 기준으로 PDA를 계산하며, 설정 파일에서 흑 기준이나 차례인 쪽 기준으로 바꿀 수 있습니다. 백 기준일 때 접바둑을 받는 흑을 수비적으로 두게 하려면 양수로 설정합니다.",
  },
  ThTh: {
    customPdaTitle: "การตั้งค่าพีดีเอของ KataGoPda",
    customPdaCurrent: "พีดีเอปัจจุบัน",
    customPdaModeGroup: "โหมด PDA",
    customPdaAbout: "พีดีเอกำหนดว่า KataGoPda จะเล่นรุกหรือรับมากเพียงใด เกมเสมอกันมักไม่ต้องเปิด เมื่อให้แต้มต่อให้ใช้ค่าบวก เมื่อรับแต้มต่อให้ใช้ค่าลบ KataGoPda มักนับพีดีเอจากฝ่ายขาว และแก้ไฟล์ตั้งค่าให้นับจากฝ่ายดำหรือจากฝ่ายที่ถึงตาเดินได้ เมื่อนับจากฝ่ายขาว ค่าบวกทำให้ฝ่ายดำที่รับแต้มต่อเล่นรับ",
  },
});

/** The window's title, which also names its settings in the LizzieYzy Next import. */
export function customPdaTitle(): string {
  return product("customPdaTitle");
}

/** Leelaz.isKatagoCustom: a `KataGoCustom` build, or a `KataGoPda` one (Leelaz.java:6246-6253). */
export function kataGoCustom(): boolean {
  const name = state.view?.engine.foreground?.gtp_name ?? "";
  return name.startsWith("KataGoCustom") || name.startsWith("KataGoPda");
}

/** 优先分析此点 and 清除优先分析 with the separator after them, for an empty intersection while a
 *  KataGoCustom / KataGoPda engine is in front; nothing otherwise. */
export function priorityMenuEntries(point: Point): ContextEntry[] {
  if (!kataGoCustom()) return [];
  return [
    { key: "RightClickMenu.priority", label: t("RightClickMenu.priority"), icon: "priority-point", run: () => void run({ type: "SetPriorityPoint", point }) },
    { key: "RightClickMenu.clearPriority", label: t("RightClickMenu.clearPriority"), icon: "clear-all", run: () => void run({ type: "ClearPriorityPoints" }) },
    "sep",
  ];
}

/** curPDA of the open window: the engine's PDA as it reports it (String.format("%.3f")). */
let currentPda: HTMLElement | null = null;

function pdaText(): string {
  return (state.view?.engine.custom_pda.pda ?? 0).toFixed(3);
}

subscribe(() => {
  if (currentPda) currentPda.textContent = pdaText();
});

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls = "", text = ""): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text) node.textContent = text;
  return node;
}

/** A typed number of the window; the row it stands in names it. */
function valueField(text: string, key: string): HTMLInputElement {
  const field = el("input");
  field.value = text;
  field.inputMode = "decimal";
  field.dataset.key = key;
  return field;
}

/** Menu.more2 with a `KataGoPda` engine in front (another KataGo's "..." opens the 引擎参数 window
 *  instead); the core sends the commands only to a `KataGoPda` engine. The choice and values start
 *  from the engine's read-back once it reported them, else from the saved settings
 *  (SetKataPDA.java:285-298). */
export async function openCustomPda(): Promise<void> {
  const view = state.view;
  if (!view) return;
  const saved = view.settings.engine.custom_pda;
  const live = view.engine.custom_pda;
  const reported = live.pda !== null || live.cap !== null;
  const mode: CustomPdaMode = reported ? live.mode : saved.mode;
  const capValue = live.cap ?? saved.dynamicCap ?? 0;
  const fixedValue = live.pda ?? saved.fixedValue ?? 0;
  // Java's captions end in a colon; a row's name does not.
  const caption = (text: string) => text.replace(/[:：]\s*$/, "");

  // One group: 当前激进度, the choice, the value each choice uses, 自动加载; the note under it.
  const body = el("div", "custom-pda-dialog");
  const pda = el("span", "custom-pda-current", pdaText());
  pda.dataset.key = "customPda.current";
  row(body, product("customPdaCurrent"), "", pda);

  // ButtonGroup of three JCheckBoxes, one always selected: a segmented control of the three.
  const modes = segmented<CustomPdaMode>("custom-pda-mode", [["Dynamic", t("SetKataPDA.chkDymPda")], ["Fixed", t("SetKataPDA.chkStaticPda")], ["Disabled", t("SetKataPDA.chkNoPDA")]], mode);
  const [dynamic, fixed] = modes.inputs;
  modes.inputs.forEach((radio, k) => (radio.dataset.key = `customPda.${["dynamic", "fixed", "disabled"][k]}`));
  row(body, product("customPdaModeGroup"), "", modes.el);
  const cap = valueField(javaDouble(capValue), "customPda.cap");
  const value = valueField(javaDouble(fixedValue), "customPda.value");
  // 动态系数 with Java's tip on it, then the fixed value; the one the choice does not use is off.
  row(body, caption(t("SetKataPDA.lblDymRatio")), t("SetKataPDA.lblTip"), cap);
  row(body, t("SetKataPDA.chkStaticPda"), "", value);
  const enableFields = () => {
    cap.disabled = !dynamic.checked;
    value.disabled = !fixed.checked;
  };
  for (const radio of modes.inputs) radio.onchange = enableFields;
  enableFields();

  const [autoName, autoSub] = paramCaption(t("SetKataPDA.chkAutoPDA"));
  const auto = switchRow(body, autoName, autoSub, saved.autoApply);
  auto.input.dataset.key = "customPda.autoApply";
  groupNote(body, product("customPdaAbout")).dataset.key = "customPda.about";

  const dialog = formPanel(customPdaTitle(), body);
  currentPda = pda;
  void dialog.closed.then(() => {
    if (currentPda === pda) currentPda = null;
  });
  const apply = primaryButton(t("SetKataPDA.btnApply"), async () => {
    const chosen = modes.value();
    const capText = cap.value.trim();
    const valueText = value.value.trim();
    const dynamicCap = parseJavaDouble(capText);
    const fixedPda = parseJavaDouble(valueText);
    // An empty field is kept as no value and sends nothing; text that is not a number, or a
    // dynamic ratio of 0, is refused like Java's 输入参数有误.
    const wrong = chosen === "Dynamic" ? capText !== "" && (dynamicCap === null || dynamicCap === 0) : chosen === "Fixed" && valueText !== "" && fixedPda === null;
    if (wrong) {
      await message(t("Message.title"), t("SetKataPDA.wrongParameter"));
      return;
    }
    const result = await run({ type: "SaveCustomPda", settings: { mode: chosen, dynamicCap, fixedValue: fixedPda, autoApply: auto.input.checked } });
    if (!result || result.type === "Refused") return;
    await dialog.close();
  });
  apply.dataset.key = "customPda.apply";
  const cancel = button(t("SetKataPDA.btnCancel"), () => void dialog.close());
  cancel.dataset.key = "customPda.cancel";
  footer(body, { primary: apply, cancel });
  await dialog.closed;
}
