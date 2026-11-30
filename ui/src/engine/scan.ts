// GetEngineLine.java:57-82,91-105,111-148,154-170. The shell owns native file choosers; their
// titles and filter names come from here.
import { run } from "../app";
import type { ScanChooserText } from "../contract/generated";
import { formPanel } from "../dialogs";
import { product, registerProduct, t } from "../i18n";
import { button, footer, input, primaryButton, row, segmented } from "./controls";

// Java's JFileChooser lists every file besides its filter; the native chooser needs it named.
registerProduct({
  ZhCn: { scanAllFiles: "所有文件" },
  EnUs: { scanAllFiles: "All files" },
  ZhTw: { scanAllFiles: "所有檔案" },
  JaJp: { scanAllFiles: "すべてのファイル" },
  KoKr: { scanAllFiles: "모든 파일" },
  ThTh: { scanAllFiles: "ไฟล์ทั้งหมด" },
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

export async function scanEngine(): Promise<string | null> {
  const body = document.createElement("div");
  body.className = "engine-scan";
  const prompt = document.createElement("p"); prompt.textContent = t("MoreEngines.chooseTypeTitle"); body.append(prompt);
  let type: string | null = null;
  const dialog = formPanel(t("MoreEngines.chooseType"), body);
  // The engine types are the dialog's options, each ending it, in its footer.
  const choices = [["KataGo", "KataGo"], ["LeelaZero", "LeelaZero"], ["ikatago", t("MoreEngines.ikatago")], ["other", t("MoreEngines.other")]].map(([value, label]) => {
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
  } else {
    result = await run({ type: "Tuning", op: { type: "Scan", engine_type: type, analysis: false, text: scanChooserText() } });
  }
  return result?.type === "Tuning" && result.result.type === "Scanned" ? result.result.command : null;
}
