// The notice after the portable program's first-start copy (lizzie_core::storage::portable): the
// entries of the installed program's folders the copy did not bring, each with why. Said only when
// there are some (portableNotCopied.ts shows it).
import type { PortableNotCopiedView } from "./contract/generated";
import { product, registerProduct } from "./i18n/index.ts";

registerProduct({
  ZhCn: {
    notCopiedTitle: "有些项目没有复制到便携文件夹",
    notCopiedIntro: "复制已安装版的数据时，以下项目没有复制。它们仍在原处，没有改动；需要时可以自己把它们复制到便携文件夹的 user-data 中。这份列表也写在了 app.log 里。",
    notCopiedLink: "{0}（链接，链接不会复制）",
    notCopiedKept: "{0}（0.1.0 数据迁移时留在 Roaming 文件夹）",
  },
  ZhTw: {
    notCopiedTitle: "有些項目沒有複製到可攜資料夾",
    notCopiedIntro: "複製已安裝版的資料時，以下項目沒有複製。它們仍在原處，沒有變更；需要時可以自行把它們複製到可攜資料夾的 user-data 中。這份清單也寫在 app.log 裡。",
    notCopiedLink: "{0}（連結，連結不會複製）",
    notCopiedKept: "{0}（0.1.0 資料遷移時留在 Roaming 資料夾）",
  },
  EnUs: {
    notCopiedTitle: "Some items were not copied",
    notCopiedIntro: "These items of the installed LizzieYzy Next were not copied into the portable folder. They are still where they were, unchanged. If you need them, copy them into the portable folder's user-data yourself. This list is also in app.log.",
    notCopiedLink: "{0} (a link; links are not copied)",
    notCopiedKept: "{0} (left in the Roaming folder by the 0.1.0 data migration)",
  },
  JaJp: {
    notCopiedTitle: "コピーされなかった項目があります",
    notCopiedIntro: "インストール版のデータをコピーした際、次の項目はポータブルフォルダーにコピーされませんでした。これらは変更されずに元の場所にあります。必要な場合は、ポータブルフォルダーの user-data に手動でコピーしてください。この一覧は app.log にも記録されています。",
    notCopiedLink: "{0}（リンク。リンクはコピーされません）",
    notCopiedKept: "{0}（0.1.0 データ移行で Roaming フォルダーに残された項目）",
  },
  KoKr: {
    notCopiedTitle: "복사되지 않은 항목이 있습니다",
    notCopiedIntro: "설치된 버전의 데이터를 복사할 때 다음 항목은 포터블 폴더로 복사되지 않았습니다. 이 항목들은 변경 없이 원래 위치에 있습니다. 필요하면 포터블 폴더의 user-data에 직접 복사하세요. 이 목록은 app.log에도 기록되어 있습니다.",
    notCopiedLink: "{0} (링크는 복사되지 않음)",
    notCopiedKept: "{0} (0.1.0 데이터 이전 때 Roaming 폴더에 남은 항목)",
  },
  ThTh: {
    notCopiedTitle: "มีบางรายการที่ไม่ได้คัดลอก",
    notCopiedIntro: "ขณะคัดลอกข้อมูลของเวอร์ชันที่ติดตั้งไว้ รายการต่อไปนี้ไม่ได้ถูกคัดลอกไปยังโฟลเดอร์เวอร์ชันพกพา รายการเหล่านี้ยังอยู่ที่เดิมโดยไม่มีการเปลี่ยนแปลง หากต้องการใช้ ให้คัดลอกไปไว้ใน user-data ของโฟลเดอร์เวอร์ชันพกพาเอง รายการนี้บันทึกไว้ใน app.log ด้วย",
    notCopiedLink: "{0} (ลิงก์ ซึ่งจะไม่ถูกคัดลอก)",
    notCopiedKept: "{0} (การย้ายข้อมูล 0.1.0 เก็บไว้ในโฟลเดอร์ Roaming)",
  },
});

/** The notice's title, its sentence and one line per entry; null when the copy brought everything. */
export function notCopiedNotice(entries: PortableNotCopiedView[]): { title: string; intro: string; lines: string[] } | null {
  if (entries.length === 0) return null;
  return {
    title: product("notCopiedTitle"),
    intro: product("notCopiedIntro"),
    lines: entries.map((entry) => product(entry.why === "Link" ? "notCopiedLink" : "notCopiedKept", entry.path)),
  };
}
