// 下载源: the one setting 综合设置 shows on 高级 (saved with 保存设置, beside the custom accelerator
// address) and in 关于 > 检查更新 (saved at once). The core decides where each download goes
// (`Workbench::download_route`); this module lists the choices in a select, names them, and says
// when the saved setting is not in force: a custom address in another format (saved by an earlier
// version) or a site this version does not offer, both of which download from GitHub alone.
import type { DownloadSettings, DownloadSite, DownloadSource } from "../contract/generated";
import { product, registerProduct } from "../i18n";
import { resourceText } from "../setup/setupText";
import { githubAccelerator } from "./accelerator";

registerProduct({
  ZhCn: {
    downloadSource: "下载源",
    downloadSourceAuto: "自动",
    downloadSourceGithubOnly: "仅 GitHub",
    downloadSourceCustom: "自定义加速地址",
    downloadSiteUnavailable: "{0}（此版本不提供）",
    downloadSourceSub: "自动从官方来源下载。选加速站或自定义加速地址时，GitHub 上的文件先经该第三方下载，不成功再直接从 GitHub 下载；文件都会校验。选“仅 GitHub”则不经过第三方。",
    downloadSourceTiming: "改动只影响之后开始的检查和下载，进行中的下载仍用原来的下载源。",
    downloadSourceWhere: "与“{0}”页是同一项设置，自定义加速地址在那里填写。",
    customPrefixSub: "加在 GitHub 下载地址前面的 https:// 地址，下载源选“自定义加速地址”时使用。",
    customPrefixInvalid: "请按 https://<server>/ 的格式填写，不要带用户名或密码。",
    customPrefixNotUsed: "保存的地址格式不对，改正前直接从 GitHub 下载。请按 https://<server>/ 的格式填写，不要带用户名或密码。",
    customPrefixNotUsedElsewhere: "自定义加速地址格式不对，在“{0}”页改正前直接从 GitHub 下载。",
    downloadSiteNotUsed: "此版本不提供所选的加速站，目前直接从 GitHub 下载。请重新选择下载源。",
    downloadSourceChanged: "下载源刚在“{0}”中改过，现在显示的是保存后的选择。如需更改，请重新选择后再保存。",
  },
  ZhTw: {
    downloadSource: "下載來源",
    downloadSourceAuto: "自動",
    downloadSourceGithubOnly: "僅 GitHub",
    downloadSourceCustom: "自訂加速位址",
    downloadSiteUnavailable: "{0}（此版本未提供）",
    downloadSourceSub: "自動從官方來源下載。選擇加速站或自訂加速位址時，GitHub 上的檔案會先經該第三方下載，不成功再直接從 GitHub 下載；檔案都會校驗。選「僅 GitHub」則不經過第三方。",
    downloadSourceTiming: "變更只影響之後開始的檢查和下載，進行中的下載仍使用原來的下載來源。",
    downloadSourceWhere: "與「{0}」頁是同一項設定，自訂加速位址在那裡填寫。",
    customPrefixSub: "加在 GitHub 下載位址前面的 https:// 位址，下載來源選「自訂加速位址」時使用。",
    customPrefixInvalid: "請按 https://<server>/ 的格式填寫，不要帶使用者名稱或密碼。",
    customPrefixNotUsed: "已儲存的位址格式不正確，修正前直接從 GitHub 下載。請按 https://<server>/ 的格式填寫，不要帶使用者名稱或密碼。",
    customPrefixNotUsedElsewhere: "自訂加速位址格式不正確，在「{0}」頁修正前直接從 GitHub 下載。",
    downloadSiteNotUsed: "此版本未提供所選的加速站，目前直接從 GitHub 下載。請重新選擇下載來源。",
    downloadSourceChanged: "下載來源剛在「{0}」中變更過，現在顯示的是已儲存的選擇。如需更改，請重新選擇後再儲存。",
  },
  EnUs: {
    downloadSource: "Download source",
    downloadSourceAuto: "Automatic",
    downloadSourceGithubOnly: "GitHub only",
    downloadSourceCustom: "Custom accelerator address",
    downloadSiteUnavailable: "{0} (not in this version)",
    downloadSourceSub: "Automatic downloads from the official sources. With an accelerator site or a custom accelerator address, files on GitHub are downloaded through that third party first, and directly from GitHub if that fails; every file is verified. Choose GitHub only to keep third parties out.",
    downloadSourceTiming: "Changes apply to checks and downloads started afterwards; a download in progress keeps the source it started with.",
    downloadSourceWhere: "This is the same setting as on the {0} page, where the custom accelerator address is entered.",
    customPrefixSub: "An https:// address put in front of GitHub download addresses, used when the download source is Custom accelerator address.",
    customPrefixInvalid: "Enter an address in the form https://<server>/, without a user name or password.",
    customPrefixNotUsed: "The saved address has an invalid format, so downloads come directly from GitHub until it is corrected. Enter an address in the form https://<server>/, without a user name or password.",
    customPrefixNotUsedElsewhere: "The custom accelerator address has an invalid format, so downloads come directly from GitHub until it is corrected on the {0} page.",
    downloadSiteNotUsed: "This version does not offer the chosen accelerator site, so downloads come directly from GitHub. Choose another download source.",
    downloadSourceChanged: "The download source was just changed in {0}; the saved choice is shown now. To change it, choose again and save.",
  },
  JaJp: {
    downloadSource: "ダウンロード元",
    downloadSourceAuto: "自動",
    downloadSourceGithubOnly: "GitHub のみ",
    downloadSourceCustom: "カスタム高速化アドレス",
    downloadSiteUnavailable: "{0}（このバージョンでは利用不可）",
    downloadSourceSub: "自動では公式の配布元からダウンロードします。高速化サイトまたはカスタム高速化アドレスを選ぶと、GitHub 上のファイルはまずその第三者を経由してダウンロードし、失敗したら GitHub から直接ダウンロードします。どのファイルも検証します。第三者を経由したくない場合は「GitHub のみ」を選んでください。",
    downloadSourceTiming: "変更はこのあと開始する確認とダウンロードに適用されます。実行中のダウンロードは開始時のダウンロード元のまま続きます。",
    downloadSourceWhere: "「{0}」ページと同じ設定です。カスタム高速化アドレスはそちらで入力します。",
    customPrefixSub: "GitHub のダウンロードアドレスの前に付ける https:// アドレスです。ダウンロード元が「カスタム高速化アドレス」のときに使います。",
    customPrefixInvalid: "https://<server>/ の形式で、ユーザー名やパスワードを含めずに入力してください。",
    customPrefixNotUsed: "保存されているアドレスの形式が正しくないため、修正するまで GitHub から直接ダウンロードします。https://<server>/ の形式で、ユーザー名やパスワードを含めずに入力してください。",
    customPrefixNotUsedElsewhere: "カスタム高速化アドレスの形式が正しくないため、「{0}」ページで修正するまで GitHub から直接ダウンロードします。",
    downloadSiteNotUsed: "選択した高速化サイトはこのバージョンでは利用できないため、GitHub から直接ダウンロードします。ダウンロード元を選び直してください。",
    downloadSourceChanged: "ダウンロード元は「{0}」で変更されたばかりのため、保存済みの選択を表示しています。変更する場合は選び直してから保存してください。",
  },
  KoKr: {
    downloadSource: "다운로드 소스",
    downloadSourceAuto: "자동",
    downloadSourceGithubOnly: "GitHub만",
    downloadSourceCustom: "사용자 지정 가속 주소",
    downloadSiteUnavailable: "{0}(이 버전에서 제공하지 않음)",
    downloadSourceSub: "자동은 공식 소스에서 다운로드합니다. 가속 사이트나 사용자 지정 가속 주소를 선택하면 GitHub에 있는 파일을 먼저 그 제3자를 거쳐 다운로드하고, 실패하면 GitHub에서 직접 다운로드합니다. 모든 파일은 검증합니다. 제3자를 거치지 않으려면 'GitHub만'을 선택하세요.",
    downloadSourceTiming: "변경 내용은 이후에 시작하는 확인과 다운로드에 적용되며, 진행 중인 다운로드는 시작할 때의 다운로드 소스를 계속 사용합니다.",
    downloadSourceWhere: "'{0}' 페이지와 같은 설정이며, 사용자 지정 가속 주소는 그곳에서 입력합니다.",
    customPrefixSub: "GitHub 다운로드 주소 앞에 붙이는 https:// 주소로, 다운로드 소스가 '사용자 지정 가속 주소'일 때 사용합니다.",
    customPrefixInvalid: "https://<server>/ 형식으로 사용자 이름이나 비밀번호 없이 입력하세요.",
    customPrefixNotUsed: "저장된 주소의 형식이 올바르지 않아 고칠 때까지 GitHub에서 직접 다운로드합니다. https://<server>/ 형식으로 사용자 이름이나 비밀번호 없이 입력하세요.",
    customPrefixNotUsedElsewhere: "사용자 지정 가속 주소의 형식이 올바르지 않아 '{0}' 페이지에서 고칠 때까지 GitHub에서 직접 다운로드합니다.",
    downloadSiteNotUsed: "선택한 가속 사이트는 이 버전에서 제공하지 않아 GitHub에서 직접 다운로드합니다. 다운로드 소스를 다시 선택하세요.",
    downloadSourceChanged: "다운로드 소스가 방금 '{0}'에서 변경되어 저장된 선택을 표시하고 있습니다. 바꾸려면 다시 선택한 뒤 저장하세요.",
  },
  ThTh: {
    downloadSource: "แหล่งดาวน์โหลด",
    downloadSourceAuto: "อัตโนมัติ",
    downloadSourceGithubOnly: "GitHub เท่านั้น",
    downloadSourceCustom: "ที่อยู่เร่งความเร็วที่กำหนดเอง",
    downloadSiteUnavailable: "{0} (ไม่มีในรุ่นนี้)",
    downloadSourceSub: "อัตโนมัติจะดาวน์โหลดจากแหล่งทางการ เมื่อเลือกไซต์เร่งความเร็วหรือที่อยู่เร่งความเร็วที่กำหนดเอง ไฟล์บน GitHub จะดาวน์โหลดผ่านบุคคลที่สามนั้นก่อน หากไม่สำเร็จจึงดาวน์โหลดจาก GitHub โดยตรง และทุกไฟล์จะได้รับการตรวจสอบ เลือก “GitHub เท่านั้น” หากไม่ต้องการผ่านบุคคลที่สาม",
    downloadSourceTiming: "การเปลี่ยนแปลงมีผลกับการตรวจสอบและการดาวน์โหลดที่เริ่มหลังจากนี้ การดาวน์โหลดที่กำลังดำเนินอยู่ยังใช้แหล่งดาวน์โหลดเดิม",
    downloadSourceWhere: "เป็นการตั้งค่าเดียวกับในหน้า “{0}” ซึ่งเป็นที่กรอกที่อยู่เร่งความเร็วที่กำหนดเอง",
    customPrefixSub: "ที่อยู่ https:// ที่ใส่ไว้หน้าที่อยู่ดาวน์โหลดของ GitHub ใช้เมื่อแหล่งดาวน์โหลดเป็น “ที่อยู่เร่งความเร็วที่กำหนดเอง”",
    customPrefixInvalid: "ป้อนที่อยู่ในรูปแบบ https://<server>/ โดยไม่ใส่ชื่อผู้ใช้หรือรหัสผ่าน",
    customPrefixNotUsed: "ที่อยู่ที่บันทึกไว้มีรูปแบบไม่ถูกต้อง จึงดาวน์โหลดจาก GitHub โดยตรงจนกว่าจะแก้ไข ป้อนที่อยู่ในรูปแบบ https://<server>/ โดยไม่ใส่ชื่อผู้ใช้หรือรหัสผ่าน",
    customPrefixNotUsedElsewhere: "ที่อยู่เร่งความเร็วที่กำหนดเองมีรูปแบบไม่ถูกต้อง จึงดาวน์โหลดจาก GitHub โดยตรงจนกว่าจะแก้ไขในหน้า “{0}”",
    downloadSiteNotUsed: "รุ่นนี้ไม่มีไซต์เร่งความเร็วที่เลือกไว้ จึงดาวน์โหลดจาก GitHub โดยตรง โปรดเลือกแหล่งดาวน์โหลดใหม่",
    downloadSourceChanged: "แหล่งดาวน์โหลดเพิ่งถูกเปลี่ยนใน “{0}” ตอนนี้แสดงตัวเลือกที่บันทึกไว้ หากต้องการเปลี่ยน โปรดเลือกใหม่แล้วบันทึก",
  },
});

/** The select value standing for `source`. */
export function sourceValue(source: DownloadSource): string {
  return source.type === "Site" ? `site:${source.id}` : source.type;
}

/** The source a select value stands for. */
export function sourceOf(value: string): DownloadSource {
  if (value.startsWith("site:")) return { type: "Site", id: value.slice("site:".length) };
  return value === "GithubOnly" ? { type: "GithubOnly" } : value === "Custom" ? { type: "Custom" } : { type: "Auto" };
}

/** Whether the saved custom address is one downloads go through. */
export function customUsable(saved: DownloadSettings): boolean {
  return !!githubAccelerator(saved.customPrefix);
}

/** Fills `select` with 下载源's choices: 自动, 仅 GitHub, the sites this version offers in their
 *  order, then 自定义加速地址, which `custom` false leaves unavailable (检查更新 has no address
 *  field). A saved site this version does not offer stays listed, unavailable, so the select
 *  shows what is saved. Selects the saved source. */
export function fillSources(select: HTMLSelectElement, saved: DownloadSettings, sites: DownloadSite[], custom = true): void {
  const choices: [value: string, text: string, disabled: boolean][] = [
    ["Auto", product("downloadSourceAuto"), false],
    ["GithubOnly", product("downloadSourceGithubOnly"), false],
    ...sites.map((site): [string, string, boolean] => [`site:${site.id}`, site.name, false]),
  ];
  const source = saved.source;
  if (source.type === "Site" && !sites.some((site) => site.id === source.id)) {
    choices.push([sourceValue(source), product("downloadSiteUnavailable", source.id), true]);
  }
  choices.push(["Custom", product("downloadSourceCustom"), !custom]);
  select.replaceChildren(...choices.map(([value, text, disabled]) => {
    const option = document.createElement("option");
    option.value = value; option.textContent = text; option.disabled = disabled;
    return option;
  }));
  select.value = sourceValue(source);
}

/** Why the saved setting downloads from GitHub alone, or null when it is in force:
 *  `customElsewhere` names the page where a custom address is corrected, when that is not here. */
export function notInForce(saved: DownloadSettings, sites: DownloadSite[], customElsewhere?: string): string | null {
  const source = saved.source;
  if (source.type === "Site" && !sites.some((site) => site.id === source.id)) return product("downloadSiteNotUsed");
  if (source.type === "Custom" && !customUsable(saved)) {
    return customElsewhere === undefined ? product("customPrefixNotUsed") : product("customPrefixNotUsedElsewhere", customElsewhere);
  }
  return null;
}

/** What a refusal of `SetDownloadSource` says; `otherPlace` names where the setting was just
 *  changed. */
export function refusalText(key: string, otherPlace: string): string {
  switch (key) {
    case "Network.githubAcceleratorInvalid": return product("customPrefixInvalid");
    case "Network.downloadSiteUnavailable": return product("downloadSiteNotUsed");
    case "Network.downloadSourceChanged": return product("downloadSourceChanged", otherPlace);
    default: return resourceText(key);
  }
}
