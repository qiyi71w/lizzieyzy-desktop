// 权重管理's words for a catalog model: its tier and architecture, and a recommendation card's title
// and note, all taken from the catalog entry, so a card stays right when the recommended weight
// changes (the catalog's defaultModelId and its entry are updated by the recommended-weight CI).
// Free of the app's modules, so a unit test runs it on catalog entries: the text comes in as `text`
// (the i18n `product`, after these words are registered).
import type { InstalledWeight, Model } from "../contract/generated";

/** Looks a product text up by key with its arguments (i18n `product`). */
export type Text = (key: string, ...args: string[]) => string;
/** The parts of a catalog model these words read. */
export type CardModel = Pick<Model, "architecture" | "displayFamily" | "tier">;
/** A weight's architecture as the catalog writes it: a Transformer, else a residual net. */
export type Architecture = "transformer" | "residual";

/** A custom weight's architecture, when the file tells it: the model name read from a KataGo
 *  weight's header (a Transformer by its tflrs or kata1-tf2/tf3 name, else a residual net). A file
 *  that tells nothing, such as an .onnx model, has none: the page names no architecture it cannot
 *  back, and its file name is no basis. */
export function customArchitecture(weight: Pick<InstalledWeight, "modelName">): Architecture | null {
  if (weight.modelName == null) return null;
  return /tflrs|^kata1-tf[23]-b\d+c\d+-/i.test(weight.modelName) ? "transformer" : "residual";
}

/** The weight table's architecture badge (TF, CNN); none for a weight without an architecture. */
export function architectureBadge(architecture: Architecture | null): string | null {
  return architecture ? architecture === "transformer" ? "TF" : "CNN" : null;
}

/** The catalog's purpose tiers (after the model family in a row's name, so two models of one
 *  family read apart), a card's 推荐 mark, and each tier's trade-off in words that name no family.
 *  Registered with registerProduct by the page. */
export const WEIGHT_TEXT = {
  ZhCn: {
    setupTierStrongest: "棋力优先", setupTierBalanced: "速度均衡", setupTierLightweight: "轻量快速",
    wtRecommendedTitle: "{0}（推荐）",
    wtHintStrongest: "官方旗舰权重：单次搜索更强，复杂局面更好，搜索速度较低。",
    wtHintBalanced: "官方权重，兼顾棋力与搜索吞吐；如果棋力优先的权重在本机偏慢，可选择此项。",
    wtHintLightweight: "官方轻量权重，内存占用更低，适合追求最快的快速分析。",
  },
  ZhTw: {
    setupTierStrongest: "棋力優先", setupTierBalanced: "速度均衡", setupTierLightweight: "輕量快速",
    wtRecommendedTitle: "{0}（推薦）",
    wtHintStrongest: "官方旗艦權重：單次搜尋更強，複雜局面更好，搜尋速度較低。",
    wtHintBalanced: "官方權重，兼顧棋力與搜尋吞吐；若棋力優先的權重在本機偏慢，可選擇此項。",
    wtHintLightweight: "官方輕量權重，記憶體佔用較低，適合追求最快的快速分析。",
  },
  EnUs: {
    setupTierStrongest: "strength first", setupTierBalanced: "balanced speed", setupTierLightweight: "lightweight fast",
    wtRecommendedTitle: "{0} (recommended)",
    wtHintStrongest: "Official flagship weight: stronger per search, especially in complex positions, with a lower search speed.",
    wtHintBalanced: "Official weight that balances strength and throughput. Choose it when the strength-first weight is too slow on your hardware.",
    wtHintLightweight: "Compact official weight for lower memory use and the fastest quick analysis.",
  },
  JaJp: {
    setupTierStrongest: "棋力優先", setupTierBalanced: "速度バランス", setupTierLightweight: "軽量・高速",
    wtRecommendedTitle: "{0}（おすすめ）",
    wtHintStrongest: "公式フラッグシップのウェイト。複雑な局面で1回の探索が強い一方、探索速度は低くなります。",
    wtHintBalanced: "棋力と処理速度を両立する公式ウェイトです。棋力優先のウェイトが遅い場合に選択してください。",
    wtHintLightweight: "メモリ使用量を抑え、快速解析を最速にする公式の軽量ウェイトです。",
  },
  KoKr: {
    setupTierStrongest: "기력 우선", setupTierBalanced: "속도 균형", setupTierLightweight: "경량 고속",
    wtRecommendedTitle: "{0} (추천)",
    wtHintStrongest: "공식 플래그십 가중치는 복잡한 장면에서 탐색당 판단이 더 강하지만 탐색 속도가 낮습니다.",
    wtHintBalanced: "기력과 처리량의 균형을 맞춘 공식 가중치입니다. 기력 우선 가중치가 느릴 때 선택하세요.",
    wtHintLightweight: "메모리 사용량이 낮고 빠른 분석에 적합한 공식 경량 가중치입니다.",
  },
  ThTh: {
    setupTierStrongest: "เน้นความแข็งแกร่ง", setupTierBalanced: "สมดุลความเร็ว", setupTierLightweight: "เบาและเร็ว",
    wtRecommendedTitle: "{0} (แนะนำ)",
    wtHintStrongest: "โมเดลเรือธงทางการ ตัดสินใจต่อการค้นหาได้แข็งแกร่งกว่าในตำแหน่งซับซ้อน แต่ค้นหาช้ากว่า",
    wtHintBalanced: "โมเดลทางการที่สมดุลระหว่างความแข็งแกร่งและความเร็ว เลือกเมื่อโมเดลที่เน้นความแข็งแกร่งช้าเกินไปในเครื่องนี้",
    wtHintLightweight: "โมเดลทางการรุ่นเบา ใช้หน่วยความจำน้อยและเหมาะกับการวิเคราะห์ด่วนที่สุด",
  },
};

const TIERS: Record<string, [name: string, hint: string]> = {
  strongest: ["setupTierStrongest", "wtHintStrongest"],
  balanced: ["setupTierBalanced", "wtHintBalanced"],
  lightweight: ["setupTierLightweight", "wtHintLightweight"],
};

/** A tier's name (棋力优先, 速度均衡, 轻量快速); none for a model without one of the three. */
export function tierName(text: Text, tier: string): string | null {
  return TIERS[tier] ? text(TIERS[tier][0]) : null;
}

/** The architecture as the table and the cards show it: Transformer, else a residual net, CNN. */
export function architectureName(architecture: string): string {
  return architecture === "transformer" ? "Transformer" : "CNN";
}

/** A catalog model as the list, its details, the download question, the window's footer and 引擎列表's 权重 list name
 *  it: its family and, for a tiered model, its tier. */
export function modelName(text: Text, model: CardModel): string {
  const tier = tierName(text, model.tier);
  return tier ? `${model.displayFamily} · ${tier}` : model.displayFamily;
}

/** A recommendation card's title, 「<architecture> <family> <tier>」, ending in （推荐） on the card of
 *  the recommended weight (the catalog's default model). */
export function recommendationTitle(text: Text, model: CardModel, recommended: boolean): string {
  const title = [architectureName(model.architecture), model.displayFamily, tierName(text, model.tier)].filter(Boolean).join(" ");
  return recommended ? text("wtRecommendedTitle", title) : title;
}

/** A recommendation card's note: what its tier trades, whichever model the catalog gives it. */
export function recommendationHint(text: Text, model: CardModel): string {
  return TIERS[model.tier] ? text(TIERS[model.tier][1]) : "";
}
