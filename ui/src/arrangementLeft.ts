// The start that brought what earlier versions kept elsewhere into the 引擎与棋谱文件夹
// (lizzie_core::storage::arrangement) left some of it in its old place: each entry and why, before
// the first-use guide (startNotices.ts). An entry that could not be moved is named at every start
// until it is; the others once.
import { registerViewHandler } from "./app";
import type { ArrangementLeftWhy } from "./contract/generated";
import { message } from "./dialogs";
import { product, registerProduct } from "./i18n";
import { itemList } from "./portableNotCopied";
import { startNotice } from "./startNotices";

registerProduct({
  ZhCn: {
    arrangementLeftTitle: "有些内容没有移入引擎与棋谱文件夹",
    arrangementLeftIntro: "引擎、模型和自动保存的棋谱现在集中放在引擎与棋谱文件夹。以下内容没有丢失，仍在原处：",
    arrangementUnfinished: "{0}（未能移动，下次启动时会继续）",
    arrangementDifferent: "{0}（新位置已有同名但内容不同的文件）",
    arrangementLink: "{0}（链接，链接不会移动）",
  },
  ZhTw: {
    arrangementLeftTitle: "有些內容沒有移入引擎與棋譜資料夾",
    arrangementLeftIntro: "引擎、模型和自動儲存的棋譜現在集中放在引擎與棋譜資料夾。以下內容沒有遺失，仍在原處：",
    arrangementUnfinished: "{0}（未能移動，下次啟動時會繼續）",
    arrangementDifferent: "{0}（新位置已有同名但內容不同的檔案）",
    arrangementLink: "{0}（連結，連結不會移動）",
  },
  EnUs: {
    arrangementLeftTitle: "Some items were not moved to the engines and games folder",
    arrangementLeftIntro: "Engines, models and automatically saved games are now kept together in the engines and games folder. Nothing was lost; these items are still in their old place:",
    arrangementUnfinished: "{0} (could not be moved; the next start tries again)",
    arrangementDifferent: "{0} (the new place has a different file of the same name)",
    arrangementLink: "{0} (a link; links are not moved)",
  },
  JaJp: {
    arrangementLeftTitle: "エンジンと棋譜のフォルダーに移動しなかった項目があります",
    arrangementLeftIntro: "エンジン、モデル、自動保存された棋譜は、エンジンと棋譜のフォルダーにまとめて置かれるようになりました。次の項目は失われておらず、元の場所にあります。",
    arrangementUnfinished: "{0}（移動できませんでした。次回の起動時に続けます）",
    arrangementDifferent: "{0}（移動先に同じ名前で内容の異なるファイルがあります）",
    arrangementLink: "{0}（リンク。リンクは移動されません）",
  },
  KoKr: {
    arrangementLeftTitle: "엔진과 기보 폴더로 옮기지 않은 항목이 있습니다",
    arrangementLeftIntro: "엔진, 모델, 자동 저장된 기보를 이제 엔진과 기보 폴더에 모아 둡니다. 다음 항목은 손실되지 않았으며 원래 위치에 있습니다.",
    arrangementUnfinished: "{0} (옮기지 못했습니다. 다음에 시작할 때 이어서 옮깁니다)",
    arrangementDifferent: "{0} (새 위치에 이름은 같지만 내용이 다른 파일이 있습니다)",
    arrangementLink: "{0} (링크는 옮기지 않습니다)",
  },
  ThTh: {
    arrangementLeftTitle: "มีบางรายการที่ไม่ได้ย้ายไปยังโฟลเดอร์เอนจินและบันทึกเกม",
    arrangementLeftIntro: "ขณะนี้เอนจิน โมเดล และบันทึกเกมที่บันทึกอัตโนมัติรวมอยู่ในโฟลเดอร์เอนจินและบันทึกเกม รายการต่อไปนี้ไม่ได้สูญหายและยังอยู่ที่เดิม:",
    arrangementUnfinished: "{0} (ย้ายไม่ได้ จะย้ายต่อเมื่อเปิดโปรแกรมครั้งถัดไป)",
    arrangementDifferent: "{0} (ตำแหน่งใหม่มีไฟล์ชื่อเดียวกันแต่เนื้อหาต่างกัน)",
    arrangementLink: "{0} (ลิงก์ ลิงก์จะไม่ถูกย้าย)",
  },
});

const LINES: Record<ArrangementLeftWhy, string> = {
  Unfinished: "arrangementUnfinished",
  Different: "arrangementDifferent",
  Link: "arrangementLink",
};

registerViewHandler((view) => {
  const left = view.arrangement_left;
  if (!left.length) return;
  const body = itemList(product("arrangementLeftIntro"), left.map((entry) => product(LINES[entry.why], entry.path)));
  const kind = left.some((entry) => entry.why === "Unfinished") ? "warning" : "info";
  startNotice(message(product("arrangementLeftTitle"), body, kind));
});
