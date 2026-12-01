// Remote (SSH) engines: the connection fields of 更多引擎 (MoreEngines.java:285-413) and
// 远程引擎设置 (RemoteEngineSettings.java), and the texts of remote failures. Passwords never
// return to the page: the field shows whether one is kept, and a typed one replaces it.
import { run } from "../app";
import type { RemoteFailure, SshPasswordState, SshSettings } from "../contract/generated";
import { formPanel } from "../dialogs";
import { product, registerProduct, t } from "../i18n";
import { button, footer, input, primaryButton, row } from "./controls";
import { icon } from "../design/icons";

registerProduct({
  ZhCn: {
    sshPasswordStored: "已保存在系统凭据库；留空保持不变",
    sshPasswordSession: "本次运行已记住；留空保持不变",
    sshPasswordMissing: "{0} 没有已保存的密码。输入密码并保存后再连接。",
    sshHostKeyChanged: "{0} 提供的主机密钥与之前信任的不同，连接已中止，未发送登录信息。\n之前信任：{1}\n本次提供：{2}\n只有确认服务器确实更换了密钥时，才信任新密钥。",
    sshKnownHostsUnreadable: "无法读取已信任的主机密钥文件，已在发送登录信息前中止与 {0} 的连接，文件未作改动。\n文件：{1}\n请修复或恢复该文件。如果把它移走，下次连接时会直接信任各服务器提供的密钥。",
    sshTrustAndRetry: "信任新密钥并重试",
    sshTrust: "信任新密钥",
    sshEndedStatus: "远程引擎进程已在服务器上结束（退出码 {0}）。",
    sshEndedSignal: "远程引擎进程已在服务器上被信号 {0} 结束。",
    sshEnded: "远程引擎进程已在服务器上结束。",
    sshLost: "与服务器的连接已断开，无法确认远程引擎进程是否仍在运行（{0}）。",
  },
  ZhTw: {
    sshPasswordStored: "已儲存在系統憑據庫；留空保持不變",
    sshPasswordSession: "本次執行已記住；留空保持不變",
    sshPasswordMissing: "{0} 沒有已儲存的密碼。輸入密碼並儲存後再連線。",
    sshHostKeyChanged: "{0} 提供的主機金鑰與之前信任的不同，連線已中止，未傳送登入資訊。\n之前信任：{1}\n本次提供：{2}\n只有確認伺服器確實更換了金鑰時，才信任新金鑰。",
    sshKnownHostsUnreadable: "無法讀取已信任的主機金鑰檔案，已在傳送登入資訊前中止與 {0} 的連線，檔案未作變更。\n檔案：{1}\n請修復或還原該檔案。如果把它移走，下次連線時會直接信任各伺服器提供的金鑰。",
    sshTrustAndRetry: "信任新金鑰並重試",
    sshTrust: "信任新金鑰",
    sshEndedStatus: "遠端引擎行程已在伺服器上結束（結束代碼 {0}）。",
    sshEndedSignal: "遠端引擎行程已在伺服器上被訊號 {0} 結束。",
    sshEnded: "遠端引擎行程已在伺服器上結束。",
    sshLost: "與伺服器的連線已中斷，無法確認遠端引擎行程是否仍在執行（{0}）。",
  },
  EnUs: {
    sshPasswordStored: "Kept in the system credential store; leave empty to keep it",
    sshPasswordSession: "Kept until you quit; leave empty to keep it",
    sshPasswordMissing: "No password is saved for {0}. Enter the password, save, then connect again.",
    sshHostKeyChanged: "{0} offered a host key other than the trusted one. The connection was stopped before any login was sent.\nTrusted: {1}\nOffered: {2}\nTrust the new key only if you know the server's key was changed.",
    sshKnownHostsUnreadable: "The file of trusted host keys could not be read, so the connection to {0} was stopped before any login was sent. The file was left unchanged.\nFile: {1}\nRepair or restore the file. If you move it away instead, the next connection trusts whatever key each server offers.",
    sshTrustAndRetry: "Trust new key and retry",
    sshTrust: "Trust new key",
    sshEndedStatus: "The remote engine process ended on the server (exit code {0}).",
    sshEndedSignal: "The remote engine process on the server was ended by signal {0}.",
    sshEnded: "The remote engine process ended on the server.",
    sshLost: "The connection to the server closed; whether the remote engine process still runs is unknown ({0}).",
  },
  JaJp: {
    sshPasswordStored: "システムの資格情報ストレージに保存済み。空欄のままなら変更なし",
    sshPasswordSession: "今回の実行中のみ保持。空欄のままなら変更なし",
    sshPasswordMissing: "{0} には保存済みのパスワードがありません。パスワードを入力して保存してから接続してください。",
    sshHostKeyChanged: "{0} が提示したホストキーが、以前に信頼したものと異なります。接続を中止しました。ログイン情報は送信していません。\n以前に信頼したキー：{1}\n今回提示されたキー：{2}\nサーバーのキーが実際に変更されたと確認できた場合のみ、新しいキーを信頼してください。",
    sshKnownHostsUnreadable: "信頼済みホストキーのファイルを読み込めないため、ログイン情報を送信する前に {0} への接続を中止しました。ファイルは変更していません。\nファイル：{1}\nファイルを修復するか元に戻してください。ファイルを移動した場合、次回の接続では各サーバーが提示したキーをそのまま信頼します。",
    sshTrustAndRetry: "新しいキーを信頼して再試行",
    sshTrust: "新しいキーを信頼",
    sshEndedStatus: "リモートエンジンのプロセスがサーバー上で終了しました（終了コード {0}）。",
    sshEndedSignal: "リモートエンジンのプロセスがサーバー上でシグナル {0} により終了しました。",
    sshEnded: "リモートエンジンのプロセスがサーバー上で終了しました。",
    sshLost: "サーバーとの接続が切れたため、リモートエンジンのプロセスが動作中か確認できません（{0}）。",
  },
  KoKr: {
    sshPasswordStored: "시스템 자격 증명 저장소에 저장됨. 비워 두면 그대로 유지",
    sshPasswordSession: "이번 실행 동안 기억됨. 비워 두면 그대로 유지",
    sshPasswordMissing: "{0}에 저장된 비밀번호가 없습니다. 비밀번호를 입력해 저장한 뒤 다시 연결하세요.",
    sshHostKeyChanged: "{0}이(가) 제시한 호스트 키가 이전에 신뢰한 키와 다릅니다. 연결을 중단했으며 로그인 정보는 보내지 않았습니다.\n이전에 신뢰한 키: {1}\n이번에 제시된 키: {2}\n서버의 키가 실제로 바뀐 것을 확인한 경우에만 새 키를 신뢰하세요.",
    sshKnownHostsUnreadable: "신뢰한 호스트 키 파일을 읽을 수 없어 로그인 정보를 보내기 전에 {0} 연결을 중단했습니다. 파일은 변경하지 않았습니다.\n파일: {1}\n파일을 복구하거나 이전 상태로 되돌리세요. 파일을 다른 곳으로 옮기면 다음 연결 때 각 서버가 제시한 키를 그대로 신뢰합니다.",
    sshTrustAndRetry: "새 키 신뢰 후 다시 시도",
    sshTrust: "새 키 신뢰",
    sshEndedStatus: "원격 엔진 프로세스가 서버에서 종료되었습니다(종료 코드 {0}).",
    sshEndedSignal: "원격 엔진 프로세스가 서버에서 신호 {0}(으)로 종료되었습니다.",
    sshEnded: "원격 엔진 프로세스가 서버에서 종료되었습니다.",
    sshLost: "서버와의 연결이 끊어져 원격 엔진 프로세스가 아직 실행 중인지 확인할 수 없습니다({0}).",
  },
  ThTh: {
    sshPasswordStored: "บันทึกไว้ในที่เก็บข้อมูลรับรองของระบบ เว้นว่างไว้เพื่อคงเดิม",
    sshPasswordSession: "จำไว้จนกว่าจะปิดโปรแกรม เว้นว่างไว้เพื่อคงเดิม",
    sshPasswordMissing: "ไม่มีรหัสผ่านที่บันทึกไว้สำหรับ {0} โปรดป้อนรหัสผ่านและบันทึก แล้วเชื่อมต่ออีกครั้ง",
    sshHostKeyChanged: "คีย์โฮสต์ที่ {0} ส่งมาไม่ตรงกับคีย์ที่เชื่อถือไว้ก่อนหน้า จึงหยุดการเชื่อมต่อแล้ว และยังไม่ได้ส่งข้อมูลเข้าสู่ระบบ\nคีย์ที่เชื่อถือ: {1}\nคีย์ที่ได้รับครั้งนี้: {2}\nเชื่อถือคีย์ใหม่เฉพาะเมื่อแน่ใจว่าเซิร์ฟเวอร์เปลี่ยนคีย์จริง",
    sshKnownHostsUnreadable: "อ่านไฟล์คีย์โฮสต์ที่เชื่อถือไม่ได้ จึงหยุดการเชื่อมต่อกับ {0} ก่อนส่งข้อมูลเข้าสู่ระบบ และไม่ได้แก้ไขไฟล์\nไฟล์: {1}\nโปรดซ่อมแซมหรือกู้คืนไฟล์ หากย้ายไฟล์ออกไป การเชื่อมต่อครั้งถัดไปจะเชื่อถือคีย์ที่แต่ละเซิร์ฟเวอร์ส่งมาทันที",
    sshTrustAndRetry: "เชื่อถือคีย์ใหม่และลองอีกครั้ง",
    sshTrust: "เชื่อถือคีย์ใหม่",
    sshEndedStatus: "โปรเซสเอนจินระยะไกลบนเซิร์ฟเวอร์สิ้นสุดแล้ว (รหัสออก {0})",
    sshEndedSignal: "โปรเซสเอนจินระยะไกลบนเซิร์ฟเวอร์ถูกสิ้นสุดด้วยสัญญาณ {0}",
    sshEnded: "โปรเซสเอนจินระยะไกลบนเซิร์ฟเวอร์สิ้นสุดแล้ว",
    sshLost: "การเชื่อมต่อกับเซิร์ฟเวอร์ขาดหาย จึงไม่ทราบว่าโปรเซสเอนจินระยะไกลยังทำงานอยู่หรือไม่ ({0})",
  },
});

/** The failure text: Java's SSHController wording for login and connection failures. */
export function remoteFailureText(r: RemoteFailure): string {
  switch (r.type) {
    case "Authentication": return t("SSHController.connectFailed");
    case "Connect": return `${t("SSHController.engineFailed")}: ${r.detail || t("Leelaz.engineStartNoExceptionMessage")}`;
    case "PasswordMissing": return product("sshPasswordMissing", r.account);
    case "HostKeyChanged": return product("sshHostKeyChanged", `${r.host}:${r.port}`, r.trusted, r.offered);
    case "KnownHostsUnreadable": return product("sshKnownHostsUnreadable", `${r.host}:${r.port}`, r.path);
    case "Ended":
      if (r.status !== null) return product("sshEndedStatus", r.status);
      if (r.signal !== null) return product("sshEndedSignal", r.signal);
      return product("sshEnded");
    case "Lost": return product("sshLost", r.detail);
  }
}

/** The 关于远程引擎 information (MoreEngines btnRemoteEngine, a "?" button): the help icon, named
 *  and titled by the information's title. */
export function aboutRemoteButton(): HTMLButtonElement {
  const about = button("", () => {
    const body = document.createElement("div");
    const text = document.createElement("p"); text.className = "engine-remote-about"; text.textContent = t("MoreEngines.aboutRemoteEngine");
    body.append(text);
    footer(body, { cancel: button(product("close"), () => void dialog.close()) });
    const dialog = formPanel(t("MoreEngines.aboutRemoteEngineTitle"), body);
  });
  about.dataset.key = "engine.remote.about";
  about.className = "engine-help-button";
  about.append(icon("help"));
  about.title = t("MoreEngines.aboutRemoteEngineTitle");
  about.setAttribute("aria-label", about.title);
  return about;
}

registerProduct({
  ZhCn: { sshAddress: "地址", sshHost: "IP", sshPort: "端口", sshUser: "用户名", sshLogin: "登录方式", sshPassword: "密码", sshKey: "密钥", sshKeyFile: "密钥文件", sshKeyNone: "未选择", sshBrowse: "浏览…" },
  ZhTw: { sshAddress: "位址", sshHost: "IP", sshPort: "連接埠", sshUser: "使用者名稱", sshLogin: "登入方式", sshPassword: "密碼", sshKey: "金鑰", sshKeyFile: "金鑰檔案", sshKeyNone: "未選擇", sshBrowse: "瀏覽…" },
  EnUs: { sshAddress: "Address", sshHost: "IP", sshPort: "Port", sshUser: "User name", sshLogin: "Sign in with", sshPassword: "Password", sshKey: "Key file", sshKeyFile: "Key file", sshKeyNone: "None chosen", sshBrowse: "Browse…" },
  JaJp: { sshAddress: "アドレス", sshHost: "IP", sshPort: "ポート", sshUser: "ユーザー名", sshLogin: "ログイン方法", sshPassword: "パスワード", sshKey: "鍵ファイル", sshKeyFile: "鍵ファイル", sshKeyNone: "未選択", sshBrowse: "参照…" },
  KoKr: { sshAddress: "주소", sshHost: "IP", sshPort: "포트", sshUser: "사용자 이름", sshLogin: "로그인 방식", sshPassword: "비밀번호", sshKey: "키 파일", sshKeyFile: "키 파일", sshKeyNone: "선택 안 함", sshBrowse: "찾아보기…" },
  ThTh: { sshAddress: "ที่อยู่", sshHost: "IP", sshPort: "พอร์ต", sshUser: "ชื่อผู้ใช้", sshLogin: "เข้าสู่ระบบด้วย", sshPassword: "รหัสผ่าน", sshKey: "ไฟล์คีย์", sshKeyFile: "ไฟล์คีย์", sshKeyNone: "ยังไม่ได้เลือก", sshBrowse: "เลือกไฟล์…" },
});

/** A field with its own short visible name before it, kept together when the row wraps (DESIGN.md
 *  Inputs: 一行几个框). */
export function namedField(name: string, field: HTMLElement): HTMLSpanElement {
  const pair = document.createElement("span");
  pair.className = "engine-pair";
  const label = document.createElement("span");
  label.textContent = name;
  pair.append(label, field);
  return pair;
}

/** The connection rows of an SSH engine, each on its own row: 地址 (IP and 端口), 用户名, 登录方式
 *  (密码 / 密钥 as a segmented control), then the chosen way's row: 密码 with its field, or
 *  密钥文件 with the chosen file under its name and 浏览…. 更多引擎 shows them only while 远程引擎
 *  is on. */
export class RemoteFields {
  readonly host = input("");
  readonly port = input("");
  readonly user = input("");
  readonly usePassword = input("", "radio");
  readonly useKey = input("", "radio");
  readonly password = input("", "password");
  readonly browse: HTMLButtonElement;
  private readonly rows: HTMLElement[];
  /** 密码 or 密钥文件: one row whose name and control follow the choice, so the group stays whole. */
  private readonly credentialName: HTMLElement;
  private readonly keyText: HTMLElement;
  private keyPath = "";
  private shown = true;
  private checked = 0;

  /** Appends the rows to `host`; automation keys are `<prefix>.host` and so on. */
  constructor(host: ParentNode, readonly prefix: string) {
    this.usePassword.name = this.useKey.name = `${prefix}-auth`;
    const passwordLabel = document.createElement("label"), keyLabel = document.createElement("label");
    passwordLabel.append(this.usePassword, product("sshPassword"));
    keyLabel.append(this.useKey, product("sshKey"));
    const auth = document.createElement("span"); auth.className = "ds-seg"; auth.setAttribute("role", "radiogroup");
    auth.append(passwordLabel, keyLabel);
    this.password.autocomplete = "off";
    this.port.inputMode = "numeric";
    this.host.setAttribute("aria-label", product("sshHost"));
    this.port.setAttribute("aria-label", product("sshPort"));
    for (const [el, key] of [[this.host, "host"], [this.port, "port"], [this.user, "user"], [this.password, "password"], [this.usePassword, "usePassword"], [this.useKey, "useKey"]] as const) el.dataset.key = `${prefix}.${key}`;
    this.browse = button(product("sshBrowse"), async () => {
      const r = await run({ type: "SshCredential", op: { type: "ChooseKeyFile", title: t("MoreEngines.chooseKeygen") } });
      if (r?.type !== "FileChosen") return;
      this.setKeyPath(r.path);
      // The page around the fields sees the chosen file as an edit.
      this.browse.dispatchEvent(new Event("change", { bubbles: true }));
    });
    this.browse.dataset.key = `${prefix}.browse`;
    this.rows = [
      row(host, product("sshAddress"), "", namedField(product("sshHost"), this.host), namedField(product("sshPort"), this.port)),
      row(host, product("sshUser"), "", this.user),
      row(host, product("sshLogin"), "", auth),
    ];
    const credential = row(host, "", " ", this.password, this.browse);
    credential.classList.add("engine-remote-credential");
    this.rows.push(credential);
    this.credentialName = credential.querySelector(".ds-row-title")!;
    // The chosen key file under the row's name, whole however long its path.
    this.keyText = credential.querySelector(".ds-row-sub")!;
    this.keyText.dataset.key = `${prefix}.keyPath`;
    this.usePassword.onchange = this.useKey.onchange = () => this.update();
    for (const el of [this.host, this.port, this.user]) el.addEventListener("change", () => void this.refreshPassword());
  }

  private setKeyPath(path: string): void {
    this.keyPath = path;
    this.keyText.textContent = path || product("sshKeyNone");
  }

  /** The fields of `ssh`; without one, empty fields and 密码 chosen (`useKey` false). */
  set(ssh: SshSettings | undefined): void {
    this.host.value = ssh?.host ?? ""; this.port.value = ssh?.port ?? ""; this.user.value = ssh?.user ?? "";
    this.useKey.checked = ssh?.useKey ?? false;
    this.usePassword.checked = !this.useKey.checked;
    this.setKeyPath(ssh?.keyPath ?? "");
    this.password.value = "";
    this.update();
    void this.refreshPassword();
  }

  read(): SshSettings {
    return { host: this.host.value, port: this.port.value, user: this.user.value, useKey: this.useKey.checked, keyPath: this.keyPath };
  }

  /** A password typed to replace the kept one. */
  typedPassword(): string | null {
    return !this.useKey.checked && this.password.value ? this.password.value : null;
  }

  /** Shows or hides the rows (更多引擎's 远程引擎 switch). */
  setShown(on: boolean): void {
    this.shown = on;
    this.update();
  }

  private update(): void {
    for (const el of this.rows) el.hidden = !this.shown;
    const key = this.useKey.checked;
    this.credentialName.textContent = product(key ? "sshKeyFile" : "sshPassword");
    this.keyText.hidden = !key;
    this.password.hidden = key;
    this.browse.hidden = !key;
  }

  /** Shows whether a password is kept for the account the fields name. */
  async refreshPassword(): Promise<void> {
    const ticket = ++this.checked;
    const ssh = this.read();
    if (!ssh.host.trim() || !ssh.user.trim()) { this.password.placeholder = ""; return; }
    const r = await run({ type: "SshCredential", op: { type: "PasswordState", ssh } });
    if (ticket !== this.checked || r?.type !== "SshPassword") return;
    this.password.placeholder = passwordHint(r.state);
  }

  /** Stages the typed password for the saving of the settings that use it (`stagePassword`);
   *  a kept one empties the field and shows where it is kept. */
  async stagePassword(): Promise<Settle | null> {
    const settle = await stagePassword(this.read(), this.typedPassword());
    if (!settle) return null;
    return async (keep) => {
      await settle(keep);
      if (!keep) return;
      this.password.value = "";
      await this.refreshPassword();
    };
  }
}

function passwordHint(state: SshPasswordState): string {
  switch (state) {
    case "Stored": return product("sshPasswordStored");
    case "Session": return product("sshPasswordSession");
    case "None": return "";
  }
}

/** 远程引擎设置 for 精析设置 (RemoteEngineSettings(owner, initialData, consumer)): 确定 hands the
 *  fields back as pending data; nothing is kept until 精析设置 is saved. */
export async function editRemoteEngine(initial: SshSettings, password: string | null): Promise<{ ssh: SshSettings; password: string | null } | null> {
  // One group: the connection rows as 更多引擎 has them.
  const body = document.createElement("div"); body.className = "engine-remote";
  const fields = new RemoteFields(body, "remoteEngineSettings");
  fields.set(initial);
  if (password !== null) fields.password.value = password;
  let result: { ssh: SshSettings; password: string | null } | null = null;
  const dialog = formPanel(t("RemoteEngineSettings.title"), body);
  const ok = primaryButton(t("RemoteEngineSettings.okButton"), () => {
    result = { ssh: fields.read(), password: fields.typedPassword() };
    void dialog.close();
  });
  ok.dataset.key = "remoteEngineSettings.ok";
  const cancel = button(product("cancel"), () => void dialog.close());
  cancel.dataset.key = "remoteEngineSettings.cancel";
  footer(body, { primary: ok, cancel });
  await dialog.closed;
  return result;
}

/** Ends a staged password: `keep` once the settings were saved, else the previous comes back. */
export type Settle = (keep: boolean) => Promise<void>;

/** Keeps a typed password for `ssh` while the settings that use it are saved, so an engine that
 *  save starts finds it; with nothing to stage it settles as a no-op. Null when it could not be
 *  kept. */
export async function stagePassword(ssh: SshSettings, password: string | null): Promise<Settle | null> {
  if (password === null || ssh.useKey) return async () => {};
  const r = await run({ type: "SshCredential", op: { type: "StagePassword", ssh, password } });
  if (r?.type !== "SshPassword") return null;
  return async (keep) => { await run({ type: "SshCredential", op: { type: "SettlePassword", ssh, keep } }); };
}
