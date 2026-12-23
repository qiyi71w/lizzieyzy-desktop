// GetEngineLine.java:57-82,91-105,111-148,154-170. The shell owns native file choosers; their
// titles and filter names come from here. An ikatago command keeps its password apart: the
// command reads `--password "{saved-password}"` and the password goes to the system credential
// store, staged until the engine list is saved.
import { run } from "../app";
import type { ScanChooserText } from "../contract/generated";
import { formPanel } from "../dialogs";
import { product, registerProduct, t } from "../i18n";
import { button, footer, input, primaryButton, row, segmented } from "./controls";

// Java's JFileChooser lists every file besides its filter; the native chooser needs it named.
// Where an ikatago command's password is kept, as the SSH password field says it.
registerProduct({
  ZhCn: {
    scanKatagomo: "KataGomo（五子棋/Caro）",
    scanAllFiles: "所有文件",
    ikatagoPasswordStored: "iKataGo 密码已保存在系统凭据库",
    ikatagoPasswordSession: "iKataGo 密码只在本次运行中记住，退出后需要重新输入",
    ikatagoPasswordNone: "{0} 没有已保存的 iKataGo 密码；请用“{1}”重新输入",
    ikatagoUserNameNone: "命令没有 --username，找不到已保存的 iKataGo 密码；请用“{0}”重新生成",
  },
  EnUs: {
    scanKatagomo: "KataGomo (Gomoku/Caro)",
    scanAllFiles: "All files",
    ikatagoPasswordStored: "The iKataGo password is kept in the system credential store",
    ikatagoPasswordSession: "The iKataGo password is kept only until you quit; enter it again next time",
    ikatagoPasswordNone: "No iKataGo password is saved for {0}; use “{1}” to enter it again",
    ikatagoUserNameNone: "The command has no --username, so no saved iKataGo password can be found; use “{0}” to make it again",
  },
  ZhTw: {
    scanKatagomo: "KataGomo（五子棋/Caro）",
    scanAllFiles: "所有檔案",
    ikatagoPasswordStored: "iKataGo 密碼已儲存在系統憑據庫",
    ikatagoPasswordSession: "iKataGo 密碼只在本次執行中記住，結束後需要重新輸入",
    ikatagoPasswordNone: "{0} 沒有已儲存的 iKataGo 密碼；請用「{1}」重新輸入",
    ikatagoUserNameNone: "命令沒有 --username，找不到已儲存的 iKataGo 密碼；請用「{0}」重新產生",
  },
  JaJp: {
    scanKatagomo: "KataGomo（五目並べ/Caro）",
    scanAllFiles: "すべてのファイル",
    ikatagoPasswordStored: "iKataGo のパスワードはシステムの資格情報ストレージに保存済み",
    ikatagoPasswordSession: "iKataGo のパスワードは今回の実行中のみ保持します。終了後はもう一度入力してください",
    ikatagoPasswordNone: "{0} には保存済みの iKataGo パスワードがありません。「{1}」で入力し直してください",
    ikatagoUserNameNone: "コマンドに --username がないため、保存済みの iKataGo パスワードが見つかりません。「{0}」で作り直してください",
  },
  KoKr: {
    scanKatagomo: "KataGomo(오목/Caro)",
    scanAllFiles: "모든 파일",
    ikatagoPasswordStored: "iKataGo 비밀번호가 시스템 자격 증명 저장소에 저장됨",
    ikatagoPasswordSession: "iKataGo 비밀번호는 이번 실행 동안만 기억합니다. 종료한 뒤에는 다시 입력해야 합니다",
    ikatagoPasswordNone: "{0}에 저장된 iKataGo 비밀번호가 없습니다. '{1}'(으)로 다시 입력하세요",
    ikatagoUserNameNone: "명령에 --username이 없어 저장된 iKataGo 비밀번호를 찾을 수 없습니다. '{0}'(으)로 다시 만드세요",
  },
  ThTh: {
    scanKatagomo: "KataGomo (โกะโมกุ/Caro)",
    scanAllFiles: "ไฟล์ทั้งหมด",
    ikatagoPasswordStored: "บันทึกรหัสผ่าน iKataGo ไว้ในที่เก็บข้อมูลรับรองของระบบแล้ว",
    ikatagoPasswordSession: "จำรหัสผ่าน iKataGo ไว้จนกว่าจะปิดโปรแกรมเท่านั้น ครั้งถัดไปต้องป้อนอีกครั้ง",
    ikatagoPasswordNone: "ไม่มีรหัสผ่าน iKataGo ที่บันทึกไว้สำหรับ {0} โปรดใช้ “{1}” ป้อนอีกครั้ง",
    ikatagoUserNameNone: "คำสั่งไม่มี --username จึงหารหัสผ่าน iKataGo ที่บันทึกไว้ไม่พบ โปรดใช้ “{0}” สร้างใหม่",
  },
});

/** The titles and filter names of 自动生成's choosers: the executable (ikatago's own for
 *  ikatago), the weight (model) file and the KataGo config file. */
export function scanChooserText(ikatago = false): ScanChooserText {
  return {
    engine: t(ikatago ? "LizzieConfig.prompt.selectikatago" : "LizzieConfig.prompt.selectEngine"),
    engine_filter: ikatago ? "ikatago" : t("LizzieConfig.title.engine"),
    all_files: product("scanAllFiles"),
    weight: t("LizzieConfig.prompt.selectWeight"),
    config: t("MoreEngines.chooseConfig"),
  };
}

/** A generated command line and whether it was asked for as a KataGomo; for ikatago, the user name
 *  whose password it staged. */
export interface Scanned { command: string; katagomo?: boolean; ikatagoUser?: string }

export async function scanEngine(): Promise<Scanned | null> {
  const body = document.createElement("div");
  body.className = "engine-scan";
  const prompt = document.createElement("p"); prompt.textContent = t("MoreEngines.chooseTypeTitle"); body.append(prompt);
  let type: string | null = null;
  const dialog = formPanel(t("MoreEngines.chooseType"), body);
  // The engine types are the dialog's options, each ending it, in its footer.
  const choices = [["KataGo", "KataGo"], ["KataGomo", product("scanKatagomo")], ["LeelaZero", "LeelaZero"], ["ikatago", t("MoreEngines.ikatago")], ["other", t("MoreEngines.other")]].map(([value, label]) => {
    const control = button(label, () => { type = value; void dialog.close(); });
    control.dataset.key = `scan.type.${value}`;
    return control;
  });
  footer(body, { others: choices });
  await dialog.closed;
  if (type === null) return null;
  let result;
  if (type === "ikatago") {
    // Java's captions end in a colon; a row's name does not.
    const caption = (text: string) => text.replace(/[:：]\s*$/, "");
    const credentials = document.createElement("div"); credentials.className = "engine-scan-credentials";
    const platform = segmented("scan-ikatago-platform", [["colab", "Colab"], ["all", t("MoreEngines.otherPlatform")]], "colab");
    platform.el.dataset.key = "scan.ikatago.platform";
    platform.inputs.forEach((radio) => (radio.dataset.key = `scan.ikatago.platform.${radio.value}`));
    const user = input(""); user.autocomplete = "off"; user.dataset.key = "scan.ikatago.username";
    const password = input("", "password"); password.autocomplete = "off"; password.dataset.key = "scan.ikatago.password";
    row(credentials, caption(t("MoreEngines.choosePlatformTitle")), "", platform.el);
    row(credentials, caption(t("MoreEngines.ikatagoUserName")), "", user);
    row(credentials, caption(t("MoreEngines.ikatagoPassWord")), "", password);
    let accepted = false;
    const prompt = formPanel(t("MoreEngines.choosePlatform"), credentials);
    const accept = primaryButton(t("MoreEngines.scan"), () => { accepted = true; void prompt.close(); }); accept.dataset.key = "scan.ikatago.accept";
    footer(credentials, { primary: accept, cancel: button(t("MoreEngines.cancel"), () => prompt.close()) });
    await prompt.closed;
    if (!accepted) return null;
    result = await run({ type: "Tuning", op: { type: "ScanIkatago", platform: platform.value(), user_name: user.value, password: password.value, text: scanChooserText(true) } });
    password.value = "";
    return result?.type === "Tuning" && result.result.type === "IkatagoScanned" ? { command: result.result.command, ikatagoUser: user.value } : null;
  }
  result = await run({ type: "Tuning", op: { type: "Scan", engine_type: type, analysis: false, text: scanChooserText() } });
  return result?.type === "Tuning" && result.result.type === "Scanned" ? { command: result.result.command, katagomo: type === "KataGomo" } : null;
}

/** Ends the staging of `user`'s scanned password: kept once the engine list was saved, else the
 *  previous password comes back. */
export async function settleIkatagoPassword(user: string, keep: boolean): Promise<void> {
  await run({ type: "Tuning", op: { type: "SettleIkatagoPassword", user_name: user, keep } });
}

/** Where the password of an ikatago command with the saved-password placeholder is kept, as a
 *  line for its row; empty for any other command. */
export async function ikatagoPasswordHint(command: string): Promise<string> {
  const r = await run({ type: "Tuning", op: { type: "IkatagoPasswordState", command } });
  if (r?.type !== "Tuning" || r.result.type !== "IkatagoPassword") return "";
  const { user_name: user, state } = r.result;
  if (user === null) return product("ikatagoUserNameNone", t("MoreEngines.scan"));
  switch (state) {
    case "Stored": return product("ikatagoPasswordStored");
    case "Session": return product("ikatagoPasswordSession");
    case "None": return product("ikatagoPasswordNone", user, t("MoreEngines.scan"));
  }
}
