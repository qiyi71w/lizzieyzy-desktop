// 布局设置 (GLOSSARY.md 布局, ADR 0002): one dialog manages every layout, built like 综合设置 — the
// list of the built-in and custom layouts on the left, the selected layout's definition on the
// right, 恢复初始设置 / 保存设置 / 取消 in the footer. It replaces Java's 自定义布局 设置 dialog
// (SetCustomMode) and 可视化面板设置. Everything done here is a draft the dialog owns, taken from
// SettingsView.layouts when it opens: the list (new, copy, rename, delete, order) and the
// definitions. The workbench previews the selected layout's draft (presentation.ts) and the core is
// not written until 保存设置 sends a copy of the whole draft as one SaveLayouts, which then applies
// the selected layout; 取消, Esc and the close box drop the draft and the workbench shows the
// committed layout again (while a save is on its way they wait for it). The diagram is the
// workbench geometry (geometry.ts) of the selected draft at the workbench's size: clicking a panel
// hides it, the hidden ones come back from the list under it.
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { registerViewHandler, run, state } from "../app";
import { COMMANDS } from "../commands";
import type { ArrangeablePanel, CustomLayout, Format, IndependentBoard, LayoutDefinition, LayoutId, LayoutPanels, LayoutsDraft, LayoutsView, WindowPlacement, WorkbenchView } from "../contract/generated";
import { icon, type IconName } from "../design/icons";
import { formPanel, timedMessage } from "../dialogs";
import { button, footer, groupTitle, input, primaryButton, row, switchRow } from "../engine/controls";
import { product, registerProduct, t } from "../i18n";
import { enterEdit, panelName } from "./editLayout";
import { fitLayoutWindow } from "./extraMode";
import { workbenchGeometry, type WorkbenchGeometry } from "./geometry";
import { holdIndependent, independentShown, onDraftClose } from "./independent";
import { INDEPENDENT_LABELS } from "./independentModel";
import type { PanelId, Rect } from "./layout";
import { dualStripHeight } from "./paint";
import { requestFor } from "./panels";
import { setPresentationDraft } from "./presentation";
import "./layoutSettings.css";

registerProduct({
  ZhCn: {
    lsTitle: "布局设置",
    lsBuiltIn: "内置布局",
    lsCustom: "自定义布局",
    lsModified: "已修改",
    lsCurrent: "工作台当前所在的布局",
    lsNoCustom: "还没有自定义布局。点下面的「新建布局」添加。",
    lsNew: "新建布局",
    lsCopy: "复制所选布局",
    lsDelete: "删除所选布局",
    lsDeleteBuiltIn: "内置布局不能删除",
    lsUp: "上移",
    lsDown: "下移",
    lsOrderBuiltIn: "只有自定义布局可以调整顺序",
    lsNewName: "新布局",
    lsCopyName: "{0} 副本",
    lsName: "名称",
    lsNameRequired: "请输入布局名称。",
    lsFormat: "版式",
    lsFormatSub: "决定有几块棋盘、面板区的形状和引擎的分析方式。换版式后排列恢复为该版式的初始排列。",
    lsPanels: "面板",
    lsDiagram: "所选布局的示意图",
    lsDiagramTip: "点击图上的面板把它隐藏；面板的位置在「排列」里改。",
    lsDoubleEngine: "双引擎模式只有两块棋盘，没有面板。",
    lsDiagramLarger: "工作台现在较小，图按较大的尺寸画出；有的面板在工作台上可能放不下。",
    lsHidden: "已隐藏：",
    lsHide: "点击隐藏{0}",
    lsWinrateBar: "胜率条",
    lsBoard: "棋盘",
    lsFloatPosition: "浮动棋盘模式下决定左右两栏的宽度。",
    lsArrangement: "排列",
    lsArrangementRow: "面板排列",
    lsArrangementNone: "没有排列，面板按版式原样排布。",
    lsLeftColumn: "左栏：{0}",
    lsRightColumn: "右栏：{0}",
    lsColumnEmpty: "没有面板",
    lsListSeparator: "、",
    lsRestoreArrangement: "恢复初始排列",
    lsEditOnWorkbench: "在工作台上编辑",
    lsEditOnWorkbenchTip: "先保存这里的改动，再在工作台上拖动面板；完成或取消后回到这里。",
    lsWindow: "窗口",
    lsRestoreWindow: "应用时恢复窗口位置",
    lsRestoreWindowSub: "切换到这个布局时，窗口回到下面记录的位置和大小。",
    lsRecorded: "记录的位置",
    lsNotRecorded: "还没有记录",
    lsMainAt: "主窗口 {0} × {1}，位于 ({2}, {3})",
    lsMainMaximized: "主窗口最大化",
    lsFloatMainAt: "浮动主棋盘 {0} × {1}，位于 ({2}, {3})",
    lsFloatSubAt: "浮动小棋盘 {0} × {1}，位于 ({2}, {3})",
    lsUseWindow: "使用当前窗口位置",
    lsRestoreInitial: "恢复初始设置",
    lsSave: "保存设置",
    lsCurrentDeleted: "当前所在的自定义布局已删除，工作台已切到{0}。",
    lsDeletedOne: "已删除自定义布局「{0}」。",
    lsDeletedMany: "已删除 {0} 个自定义布局：{1}。",
    lsRestoredMany: "{0}已恢复初始设置。",
    lsPlacementFailed: "已切换到「{0}」，但窗口没能放回它记录的位置。",
    lsEditNotStarted: "改动已保存，但没能在工作台上开始编辑。{0}",
    lsCommentNeedsArrangement: "「{0}」要和「{1}」同时显示，需要在「{2}」里编辑。",
  },
  ZhTw: {
    lsTitle: "佈局設定",
    lsBuiltIn: "內建佈局",
    lsCustom: "自訂佈局",
    lsModified: "已修改",
    lsCurrent: "工作台目前所在的佈局",
    lsNoCustom: "還沒有自訂佈局。點下面的「新增佈局」加入。",
    lsNew: "新增佈局",
    lsCopy: "複製所選佈局",
    lsDelete: "刪除所選佈局",
    lsDeleteBuiltIn: "內建佈局不能刪除",
    lsUp: "上移",
    lsDown: "下移",
    lsOrderBuiltIn: "只有自訂佈局可以調整順序",
    lsNewName: "新佈局",
    lsCopyName: "{0} 副本",
    lsName: "名稱",
    lsNameRequired: "請輸入佈局名稱。",
    lsFormat: "版式",
    lsFormatSub: "決定有幾塊棋盤、面板區的形狀和引擎的分析方式。換版式後排列恢復為該版式的初始排列。",
    lsPanels: "面板",
    lsDiagram: "所選佈局的示意圖",
    lsDiagramTip: "點擊圖上的面板把它隱藏；面板的位置在「排列」裡改。",
    lsDoubleEngine: "雙引擎模式只有兩塊棋盤，沒有面板。",
    lsDiagramLarger: "工作台現在較小，圖按較大的尺寸繪製；有的面板在工作台上可能放不下。",
    lsHidden: "已隱藏：",
    lsHide: "點擊隱藏{0}",
    lsWinrateBar: "勝率條",
    lsBoard: "棋盤",
    lsFloatPosition: "浮動棋盤模式下決定左右兩欄的寬度。",
    lsArrangement: "排列",
    lsArrangementRow: "面板排列",
    lsArrangementNone: "沒有排列，面板按版式原樣排布。",
    lsLeftColumn: "左欄：{0}",
    lsRightColumn: "右欄：{0}",
    lsColumnEmpty: "沒有面板",
    lsListSeparator: "、",
    lsRestoreArrangement: "恢復初始排列",
    lsEditOnWorkbench: "在工作台上編輯",
    lsEditOnWorkbenchTip: "先儲存這裡的變更，再在工作台上拖動面板；完成或取消後回到這裡。",
    lsWindow: "視窗",
    lsRestoreWindow: "套用時恢復視窗位置",
    lsRestoreWindowSub: "切換到這個佈局時，視窗回到下面記錄的位置和大小。",
    lsRecorded: "記錄的位置",
    lsNotRecorded: "還沒有記錄",
    lsMainAt: "主視窗 {0} × {1}，位於 ({2}, {3})",
    lsMainMaximized: "主視窗最大化",
    lsFloatMainAt: "浮動主棋盤 {0} × {1}，位於 ({2}, {3})",
    lsFloatSubAt: "浮動小棋盤 {0} × {1}，位於 ({2}, {3})",
    lsUseWindow: "使用目前視窗位置",
    lsRestoreInitial: "恢復初始設定",
    lsSave: "儲存設定",
    lsCurrentDeleted: "目前所在的自訂佈局已刪除，工作台已切到{0}。",
    lsDeletedOne: "已刪除自訂佈局「{0}」。",
    lsDeletedMany: "已刪除 {0} 個自訂佈局：{1}。",
    lsRestoredMany: "{0}已恢復初始設定。",
    lsPlacementFailed: "已切換到「{0}」，但視窗沒能放回它記錄的位置。",
    lsEditNotStarted: "變更已儲存，但沒能在工作台上開始編輯。{0}",
    lsCommentNeedsArrangement: "「{0}」要和「{1}」同時顯示，需要在「{2}」裡編輯。",
  },
  EnUs: {
    lsTitle: "Layout settings",
    lsBuiltIn: "Built-in layouts",
    lsCustom: "Custom layouts",
    lsModified: "Modified",
    lsCurrent: "The layout the workbench is in",
    lsNoCustom: "No custom layouts yet. Use New layout below to add one.",
    lsNew: "New layout",
    lsCopy: "Duplicate the selected layout",
    lsDelete: "Delete the selected layout",
    lsDeleteBuiltIn: "Built-in layouts cannot be deleted",
    lsUp: "Move up",
    lsDown: "Move down",
    lsOrderBuiltIn: "Only custom layouts can be reordered",
    lsNewName: "New layout",
    lsCopyName: "{0} copy",
    lsName: "Name",
    lsNameRequired: "Enter a name for the layout.",
    lsFormat: "Format",
    lsFormatSub: "Sets how many boards there are, the shape of the panel area and how the engines analyse. Changing the format resets the arrangement to the format's initial one.",
    lsPanels: "Panels",
    lsDiagram: "Diagram of the selected layout",
    lsDiagramTip: "Click a panel in the diagram to hide it. Change where panels go under Arrangement.",
    lsDoubleEngine: "Double engine mode has two boards and no panels.",
    lsDiagramLarger: "The workbench is small right now, so the diagram is drawn larger; some panels may not fit on the workbench.",
    lsHidden: "Hidden:",
    lsHide: "Click to hide {0}",
    lsWinrateBar: "Win-rate bar",
    lsBoard: "Board",
    lsFloatPosition: "In floating board mode this sets the width of the left and right columns.",
    lsArrangement: "Arrangement",
    lsArrangementRow: "Panel arrangement",
    lsArrangementNone: "No arrangement: the panels are laid out as the format has them.",
    lsLeftColumn: "Left column: {0}",
    lsRightColumn: "Right column: {0}",
    lsColumnEmpty: "no panels",
    lsListSeparator: ", ",
    lsRestoreArrangement: "Restore initial arrangement",
    lsEditOnWorkbench: "Edit on the workbench",
    lsEditOnWorkbenchTip: "Saves the changes made here first, then lets you drag the panels on the workbench. Done or Cancel brings you back here.",
    lsWindow: "Window",
    lsRestoreWindow: "Restore window positions when applied",
    lsRestoreWindowSub: "Switching to this layout puts the windows back at the positions and sizes recorded below.",
    lsRecorded: "Recorded positions",
    lsNotRecorded: "Nothing recorded yet",
    lsMainAt: "Main window {0} × {1} at ({2}, {3})",
    lsMainMaximized: "Main window maximized",
    lsFloatMainAt: "Floating main board {0} × {1} at ({2}, {3})",
    lsFloatSubAt: "Floating sub board {0} × {1} at ({2}, {3})",
    lsUseWindow: "Use current window positions",
    lsRestoreInitial: "Restore initial settings",
    lsSave: "Save settings",
    lsCurrentDeleted: "The custom layout you were in was deleted. The workbench switched to {0}.",
    lsDeletedOne: "Deleted the custom layout “{0}”.",
    lsDeletedMany: "Deleted {0} custom layouts: {1}.",
    lsRestoredMany: "{0} are back to their initial settings.",
    lsPlacementFailed: "Switched to “{0}”, but the windows could not be moved back to its recorded positions.",
    lsEditNotStarted: "Your changes were saved, but editing on the workbench could not start. {0}",
    lsCommentNeedsArrangement: "To show {0} together with {1}, edit it under {2}.",
  },
  JaJp: {
    lsTitle: "レイアウト設定",
    lsBuiltIn: "組み込みレイアウト",
    lsCustom: "カスタムレイアウト",
    lsModified: "変更あり",
    lsCurrent: "ワークベンチで現在使っているレイアウト",
    lsNoCustom: "カスタムレイアウトはまだありません。下の「新しいレイアウト」で追加できます。",
    lsNew: "新しいレイアウト",
    lsCopy: "選択したレイアウトを複製",
    lsDelete: "選択したレイアウトを削除",
    lsDeleteBuiltIn: "組み込みレイアウトは削除できません",
    lsUp: "上へ移動",
    lsDown: "下へ移動",
    lsOrderBuiltIn: "順序を変えられるのはカスタムレイアウトだけです",
    lsNewName: "新しいレイアウト",
    lsCopyName: "{0} のコピー",
    lsName: "名前",
    lsNameRequired: "レイアウトの名前を入力してください。",
    lsFormat: "形式",
    lsFormatSub: "碁盤の数、パネル領域の形、エンジンの解析方法を決めます。形式を変えると、並びはその形式の初期状態に戻ります。",
    lsPanels: "パネル",
    lsDiagram: "選択したレイアウトの図",
    lsDiagramTip: "図のパネルをクリックすると非表示になります。パネルの位置は「並び」で変更します。",
    lsDoubleEngine: "ダブルエンジンモードには碁盤が 2 つだけあり、パネルはありません。",
    lsDiagramLarger: "ワークベンチが小さいため、図は大きめのサイズで描いています。ワークベンチには収まらないパネルがあるかもしれません。",
    lsHidden: "非表示：",
    lsHide: "クリックして{0}を非表示",
    lsWinrateBar: "勝率バー",
    lsBoard: "碁盤",
    lsFloatPosition: "フローティング碁盤モードでは左右の列の幅を決めます。",
    lsArrangement: "並び",
    lsArrangementRow: "パネルの並び",
    lsArrangementNone: "並びはありません。パネルは形式どおりに配置されます。",
    lsLeftColumn: "左の列：{0}",
    lsRightColumn: "右の列：{0}",
    lsColumnEmpty: "パネルなし",
    lsListSeparator: "、",
    lsRestoreArrangement: "初期の並びに戻す",
    lsEditOnWorkbench: "ワークベンチで編集",
    lsEditOnWorkbenchTip: "ここでの変更を先に保存してから、ワークベンチでパネルをドラッグします。完了またはキャンセルするとここに戻ります。",
    lsWindow: "ウィンドウ",
    lsRestoreWindow: "適用時にウィンドウの位置を戻す",
    lsRestoreWindowSub: "このレイアウトに切り替えると、ウィンドウは下に記録された位置とサイズに戻ります。",
    lsRecorded: "記録された位置",
    lsNotRecorded: "まだ記録されていません",
    lsMainAt: "メインウィンドウ {0} × {1}、位置 ({2}, {3})",
    lsMainMaximized: "メインウィンドウ（最大化）",
    lsFloatMainAt: "フローティングメイン碁盤 {0} × {1}、位置 ({2}, {3})",
    lsFloatSubAt: "フローティングサブ碁盤 {0} × {1}、位置 ({2}, {3})",
    lsUseWindow: "現在のウィンドウ位置を使う",
    lsRestoreInitial: "初期設定に戻す",
    lsSave: "設定を保存",
    lsCurrentDeleted: "使用中だったカスタムレイアウトを削除しました。ワークベンチは{0}に切り替わりました。",
    lsDeletedOne: "カスタムレイアウト「{0}」を削除しました。",
    lsDeletedMany: "カスタムレイアウトを {0} 個削除しました：{1}。",
    lsRestoredMany: "{0}を初期設定に戻しました。",
    lsPlacementFailed: "「{0}」に切り替えましたが、ウィンドウを記録された位置に戻せませんでした。",
    lsEditNotStarted: "変更は保存しましたが、ワークベンチで編集を開始できませんでした。{0}",
    lsCommentNeedsArrangement: "「{0}」を「{1}」と同時に表示するには、「{2}」で編集してください。",
  },
  KoKr: {
    lsTitle: "레이아웃 설정",
    lsBuiltIn: "기본 제공 레이아웃",
    lsCustom: "사용자 레이아웃",
    lsModified: "수정됨",
    lsCurrent: "작업대가 현재 사용 중인 레이아웃",
    lsNoCustom: "사용자 레이아웃이 아직 없습니다. 아래의 '새 레이아웃'으로 추가하세요.",
    lsNew: "새 레이아웃",
    lsCopy: "선택한 레이아웃 복제",
    lsDelete: "선택한 레이아웃 삭제",
    lsDeleteBuiltIn: "기본 제공 레이아웃은 삭제할 수 없습니다",
    lsUp: "위로 이동",
    lsDown: "아래로 이동",
    lsOrderBuiltIn: "사용자 레이아웃만 순서를 바꿀 수 있습니다",
    lsNewName: "새 레이아웃",
    lsCopyName: "{0} 사본",
    lsName: "이름",
    lsNameRequired: "레이아웃 이름을 입력하세요.",
    lsFormat: "형식",
    lsFormatSub: "바둑판 수, 패널 영역의 모양, 엔진의 분석 방식을 정합니다. 형식을 바꾸면 배치가 그 형식의 초기 배치로 돌아갑니다.",
    lsPanels: "패널",
    lsDiagram: "선택한 레이아웃의 그림",
    lsDiagramTip: "그림의 패널을 클릭하면 숨겨집니다. 패널 위치는 '배치'에서 바꿉니다.",
    lsDoubleEngine: "더블 엔진 모드에는 바둑판 두 개만 있고 패널이 없습니다.",
    lsDiagramLarger: "작업대가 지금 작아서 그림을 더 큰 크기로 그렸습니다. 작업대에는 일부 패널이 들어가지 않을 수 있습니다.",
    lsHidden: "숨김:",
    lsHide: "클릭해서 {0} 숨기기",
    lsWinrateBar: "승률 막대",
    lsBoard: "바둑판",
    lsFloatPosition: "플로팅 바둑판 모드에서는 왼쪽과 오른쪽 열의 너비를 정합니다.",
    lsArrangement: "배치",
    lsArrangementRow: "패널 배치",
    lsArrangementNone: "배치가 없어 패널이 형식 그대로 놓입니다.",
    lsLeftColumn: "왼쪽 열: {0}",
    lsRightColumn: "오른쪽 열: {0}",
    lsColumnEmpty: "패널 없음",
    lsListSeparator: ", ",
    lsRestoreArrangement: "초기 배치로 복원",
    lsEditOnWorkbench: "작업대에서 편집",
    lsEditOnWorkbenchTip: "여기서 바꾼 내용을 먼저 저장한 뒤 작업대에서 패널을 끌어 옮깁니다. 완료나 취소를 누르면 여기로 돌아옵니다.",
    lsWindow: "창",
    lsRestoreWindow: "적용할 때 창 위치 복원",
    lsRestoreWindowSub: "이 레이아웃으로 바꾸면 창이 아래에 기록된 위치와 크기로 돌아갑니다.",
    lsRecorded: "기록된 위치",
    lsNotRecorded: "아직 기록이 없습니다",
    lsMainAt: "메인 창 {0} × {1}, 위치 ({2}, {3})",
    lsMainMaximized: "메인 창 최대화",
    lsFloatMainAt: "플로팅 메인 바둑판 {0} × {1}, 위치 ({2}, {3})",
    lsFloatSubAt: "플로팅 보조 바둑판 {0} × {1}, 위치 ({2}, {3})",
    lsUseWindow: "현재 창 위치 사용",
    lsRestoreInitial: "초기 설정으로 복원",
    lsSave: "설정 저장",
    lsCurrentDeleted: "사용 중이던 사용자 레이아웃을 삭제했습니다. 작업대를 {0}(으)로 바꿨습니다.",
    lsDeletedOne: "사용자 레이아웃 '{0}'을(를) 삭제했습니다.",
    lsDeletedMany: "사용자 레이아웃 {0}개를 삭제했습니다: {1}.",
    lsRestoredMany: "{0}을(를) 초기 설정으로 복원했습니다.",
    lsPlacementFailed: "'{0}'(으)로 바꿨지만 창을 기록된 위치로 옮기지 못했습니다.",
    lsEditNotStarted: "변경 내용은 저장했지만 작업대에서 편집을 시작하지 못했습니다. {0}",
    lsCommentNeedsArrangement: "'{0}'을(를) '{1}'과(와) 함께 표시하려면 '{2}'에서 편집하세요.",
  },
  ThTh: {
    lsTitle: "การตั้งค่าเค้าโครง",
    lsBuiltIn: "เค้าโครงในตัว",
    lsCustom: "เค้าโครงกำหนดเอง",
    lsModified: "แก้ไขแล้ว",
    lsCurrent: "เค้าโครงที่พื้นที่ทำงานใช้อยู่",
    lsNoCustom: "ยังไม่มีเค้าโครงกำหนดเอง ใช้ \"เค้าโครงใหม่\" ด้านล่างเพื่อเพิ่ม",
    lsNew: "เค้าโครงใหม่",
    lsCopy: "ทำสำเนาเค้าโครงที่เลือก",
    lsDelete: "ลบเค้าโครงที่เลือก",
    lsDeleteBuiltIn: "ลบเค้าโครงในตัวไม่ได้",
    lsUp: "ย้ายขึ้น",
    lsDown: "ย้ายลง",
    lsOrderBuiltIn: "จัดลำดับได้เฉพาะเค้าโครงกำหนดเอง",
    lsNewName: "เค้าโครงใหม่",
    lsCopyName: "สำเนาของ {0}",
    lsName: "ชื่อ",
    lsNameRequired: "ป้อนชื่อเค้าโครง",
    lsFormat: "รูปแบบ",
    lsFormatSub: "กำหนดจำนวนกระดาน รูปร่างของพื้นที่แผง และวิธีวิเคราะห์ของเอนจิน เมื่อเปลี่ยนรูปแบบ การจัดเรียงจะกลับเป็นค่าเริ่มต้นของรูปแบบนั้น",
    lsPanels: "แผง",
    lsDiagram: "ภาพของเค้าโครงที่เลือก",
    lsDiagramTip: "คลิกแผงในภาพเพื่อซ่อน เปลี่ยนตำแหน่งแผงได้ใน \"การจัดเรียง\"",
    lsDoubleEngine: "โหมดเอนจินคู่มีเพียงกระดานสองกระดานและไม่มีแผง",
    lsDiagramLarger: "พื้นที่ทำงานตอนนี้เล็ก จึงวาดภาพในขนาดที่ใหญ่กว่า แผงบางแผงอาจไม่พอดีบนพื้นที่ทำงาน",
    lsHidden: "ซ่อนอยู่:",
    lsHide: "คลิกเพื่อซ่อน{0}",
    lsWinrateBar: "แถบอัตราชนะ",
    lsBoard: "กระดาน",
    lsFloatPosition: "ในโหมดกระดานลอย ค่านี้กำหนดความกว้างของคอลัมน์ซ้ายและขวา",
    lsArrangement: "การจัดเรียง",
    lsArrangementRow: "การจัดเรียงแผง",
    lsArrangementNone: "ไม่มีการจัดเรียง แผงวางตามรูปแบบเดิม",
    lsLeftColumn: "คอลัมน์ซ้าย: {0}",
    lsRightColumn: "คอลัมน์ขวา: {0}",
    lsColumnEmpty: "ไม่มีแผง",
    lsListSeparator: ", ",
    lsRestoreArrangement: "คืนค่าการจัดเรียงเริ่มต้น",
    lsEditOnWorkbench: "แก้ไขบนพื้นที่ทำงาน",
    lsEditOnWorkbenchTip: "บันทึกการเปลี่ยนแปลงที่นี่ก่อน แล้วลากแผงบนพื้นที่ทำงาน กดเสร็จสิ้นหรือยกเลิกเพื่อกลับมาที่นี่",
    lsWindow: "หน้าต่าง",
    lsRestoreWindow: "คืนตำแหน่งหน้าต่างเมื่อใช้เค้าโครง",
    lsRestoreWindowSub: "เมื่อสลับมาใช้เค้าโครงนี้ หน้าต่างจะกลับไปยังตำแหน่งและขนาดที่บันทึกไว้ด้านล่าง",
    lsRecorded: "ตำแหน่งที่บันทึกไว้",
    lsNotRecorded: "ยังไม่ได้บันทึก",
    lsMainAt: "หน้าต่างหลัก {0} × {1} ที่ ({2}, {3})",
    lsMainMaximized: "หน้าต่างหลักขยายเต็มจอ",
    lsFloatMainAt: "กระดานหลักแบบลอย {0} × {1} ที่ ({2}, {3})",
    lsFloatSubAt: "กระดานย่อยแบบลอย {0} × {1} ที่ ({2}, {3})",
    lsUseWindow: "ใช้ตำแหน่งหน้าต่างปัจจุบัน",
    lsRestoreInitial: "คืนค่าการตั้งค่าเริ่มต้น",
    lsSave: "บันทึกการตั้งค่า",
    lsCurrentDeleted: "ลบเค้าโครงกำหนดเองที่ใช้อยู่แล้ว พื้นที่ทำงานสลับไปที่{0}แล้ว",
    lsDeletedOne: "ลบเค้าโครงกำหนดเอง \"{0}\" แล้ว",
    lsDeletedMany: "ลบเค้าโครงกำหนดเอง {0} รายการแล้ว: {1}",
    lsRestoredMany: "คืนค่าการตั้งค่าเริ่มต้นของ{0}แล้ว",
    lsPlacementFailed: "สลับไปที่ \"{0}\" แล้ว แต่ย้ายหน้าต่างกลับไปยังตำแหน่งที่บันทึกไว้ไม่ได้",
    lsEditNotStarted: "บันทึกการเปลี่ยนแปลงแล้ว แต่เริ่มแก้ไขบนพื้นที่ทำงานไม่ได้ {0}",
    lsCommentNeedsArrangement: "หากต้องการแสดง \"{0}\" พร้อมกับ \"{1}\" ให้แก้ไขใน \"{2}\"",
  },
});

/** The built-in layouts in list order, which is Alt+1 to Alt+7's (Format::ALL). */
const FORMATS: readonly Format[] = ["Default", "Classic", "Min", "Thinking", "FourSub", "DoubleEngine", "FloatBoard"];
/** Each built-in layout's Java menu item (默认模式(Alt+1) …); its name is the item without the key. */
const MENU_ITEM: Record<Format, string> = {
  Default: "Menu.defaultView",
  Classic: "Menu.classicView",
  Min: "Menu.minView",
  Thinking: "Menu.extraMode3",
  FourSub: "Menu.extraMode1",
  DoubleEngine: "Menu.extraMode2",
  FloatBoard: "Menu.indepBothBoard",
};
/** How long a result notice (a deleted or restored layout, windows not placed) shows. */
const NOTICE_SECONDS = 5;
/** Applying a layout that restores its windows could not place them (lib.rs, independent.rs);
 *  the payload is the layout's name. The layout itself was applied and saved. */
const PLACEMENT_FAILED_EVENT = "layout-placement-failed";
/** How many such notices arrived, and who waits for the next one (restoredWindow). */
let placementFailures = 0;
let onPlacementFailed: (() => void) | null = null;
void listen<string>(PLACEMENT_FAILED_EVENT, (e) => {
  placementFailures++;
  onPlacementFailed?.();
  timedMessage(product("lsPlacementFailed", e.payload), NOTICE_SECONDS);
});
/** The longest restoredWindow waits for a window manager that keeps the window at another size. */
const RESTORE_WAIT_CAP_MS = 3000;

/** Resolves once the workbench is laid out at the main window size that applying `id` restores:
 *  at once when it restores none (a built-in layout, 应用时恢复窗口位置 off, nothing recorded);
 *  otherwise when the window has the recorded size (or is maximized) and the page has taken its
 *  inner size, or when placing it failed after `failuresBefore` notices (the window stays). The
 *  native placement comes before the save's result, but the page sees the new size only later. */
async function restoredWindow(id: LayoutId, failuresBefore: number): Promise<void> {
  const c = "Custom" in id ? state.view?.settings.layouts.custom.find((l) => l.id === id.Custom) : null;
  const want = c?.restore_window ? c.window : null;
  if (!want) return;
  const main = getCurrentWindow();
  const there = async () => {
    if (placementFailures !== failuresBefore) return true;
    if (want.maximized) {
      if (!(await main.isMaximized())) return false;
    } else {
      const outer = await main.outerSize();
      if (Math.abs(outer.width - want.width) > 2 || Math.abs(outer.height - want.height) > 2) return false;
    }
    const [inner, scale] = await Promise.all([main.innerSize(), main.scaleFactor()]);
    return Math.abs(window.innerWidth - inner.width / scale) <= 1 && Math.abs(window.innerHeight - inner.height / scale) <= 1;
  };
  const done = Promise.withResolvers<void>();
  const check = () => void there().then((ok) => ok && done.resolve(), () => done.resolve());
  const stopNative = await main.onResized(check);
  window.addEventListener("resize", check);
  onPlacementFailed = check;
  const cap = window.setTimeout(done.resolve, RESTORE_WAIT_CAP_MS);
  check();
  await done.promise;
  window.clearTimeout(cap);
  onPlacementFailed = null;
  window.removeEventListener("resize", check);
  stopNative();
}

/** A built-in layout's name and a format's: the Java menu item without its "(Alt+n)". */
export function formatName(format: Format): string {
  return t(MENU_ITEM[format]).replace(/\s*[(（]Alt\+\d[)）]\s*$/, "");
}

/** What the workbench shows in the diagram and what hides it: each panel by its layout flag. */
type Owner = "Captured" | "Winrate" | "Comment" | "SubBoard" | "VariationGraph" | "CandidateList" | "Status";
const OWNERS: readonly Owner[] = ["Captured", "Winrate", "Comment", "SubBoard", "VariationGraph", "CandidateList", "Status"];
const FLAG: Record<Owner, keyof LayoutPanels> = {
  Captured: "captured",
  Winrate: "winrate_graph",
  Comment: "comment",
  SubBoard: "sub_board",
  VariationGraph: "variation_graph",
  CandidateList: "list",
  Status: "status",
};
/** The drawn panel each flag shows (the statistics strip goes with one of them, by format). */
const DRAWN: Record<Owner, Exclude<PanelId, "stat">> = {
  Captured: "captured",
  Winrate: "graph",
  Comment: "comment",
  SubBoard: "sub",
  VariationGraph: "tree",
  CandidateList: "table",
  Status: "status",
};

function ownerName(owner: Owner): string {
  return owner === "Status" ? t("Menu.statusPanel") : panelName(owner);
}

/** An arranged panel's name (the 胜率条 has its own in 经典, 思考 and 四方图). */
function arrangedName(panel: ArrangeablePanel): string {
  return panel === "WinrateBar" ? product("lsWinrateBar") : panelName(panel);
}

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** The open dialog's draft. */
interface Dialog {
  builtIn: Map<Format, LayoutDefinition>;
  initial: Map<Format, LayoutDefinition>;
  custom: CustomLayout[];
  selected: LayoutId;
  /** The id the next new layout takes; ids are never reused. */
  nextId: number;
  /** The draft as it opened, to tell whether anything changed. */
  saved: string;
  /** The custom layout whose empty name 保存设置 refused, until the name changes. */
  nameError: number | null;
  /** 在工作台上编辑 saved and applied this layout but edit mode could not start: why, shown on it. */
  editNotice: { id: LayoutId; text: string } | null;
  /** 使用当前窗口位置 reads still under way; 保存设置 waits for them. */
  capturing: Promise<unknown>;
  /** A SaveLayouts is on its way: 保存设置, 取消, Esc and the close box wait for it. */
  saving: boolean;
  /** 浮动主棋盘's window was closed while the dialog previewed: off in the preview, and turned off
   *  by 保存设置 unless the layout it applies is 浮动棋盘 (where that window is the board). */
  floatMainClosed: boolean;
  /** Lays the dialog out again for the draft. */
  render: () => void;
}
let open: Dialog | null = null;

function snapshot(d: Dialog): string {
  return JSON.stringify([FORMATS.map((f) => d.builtIn.get(f)), d.custom, d.floatMainClosed]);
}

function customOf(d: Dialog, id: LayoutId): CustomLayout | null {
  return "Custom" in id ? d.custom.find((c) => c.id === id.Custom) ?? null : null;
}

function definitionOf(d: Dialog, id: LayoutId): LayoutDefinition {
  return "BuiltIn" in id ? d.builtIn.get(id.BuiltIn)! : customOf(d, id)!.definition;
}

function setDefinition(d: Dialog, id: LayoutId, def: LayoutDefinition): void {
  const c = customOf(d, id);
  if (c) c.definition = def;
  else if ("BuiltIn" in id) d.builtIn.set(id.BuiltIn, def);
}

function nameOf(d: Dialog, id: LayoutId): string {
  return "BuiltIn" in id ? formatName(id.BuiltIn) : customOf(d, id)?.name ?? "";
}

function modified(d: Dialog, format: Format): boolean {
  return !same(d.builtIn.get(format), d.initial.get(format));
}

/** Stable automation names of the list's items. */
function itemName(id: LayoutId): string {
  return "BuiltIn" in id ? `layout-item-${id.BuiltIn}` : `layout-item-custom-${id.Custom}`;
}

/** The workbench previews the selected layout's draft; the floating main board's window is the
 *  board in 浮动棋盘 and otherwise stays as the window-wide setting has it, unless it was closed
 *  while the dialog previewed. */
function preview(d: Dialog): void {
  const v = state.view;
  if (!v) return;
  const def = definitionOf(d, d.selected);
  setPresentationDraft({ ...structuredClone(def), floatMain: def.format === "FloatBoard" || (v.settings.panels.showingIndependentMain && !d.floatMainClosed) });
}

// ------------------------------------------------------------------ the diagram

/** The size the diagram lays the layout out at: the workbench's, but never below DIAGRAM_FLOOR, so
 *  a small window still shows every panel to hide or move (`larger`: the floor was used). */
const DIAGRAM_FLOOR = { W: 1000, H: 600 };
function diagramSize(): { W: number; H: number; larger: boolean } {
  const main = document.getElementById("main");
  const w = main?.clientWidth ?? 0;
  const h = main?.clientHeight ?? 0;
  return { W: Math.max(w, DIAGRAM_FLOOR.W), H: Math.max(h, DIAGRAM_FLOOR.H), larger: w < DIAGRAM_FLOOR.W || h < DIAGRAM_FLOOR.H };
}

function geometryOf(v: WorkbenchView, def: LayoutDefinition, W: number, H: number): WorkbenchGeometry {
  const strip = (document.getElementById("dualStatus") as HTMLCanvasElement | null)?.getContext("2d");
  return workbenchGeometry({
    width: W,
    height: H,
    request: requestFor(v, { ...def, floatMain: false }),
    format: def.format,
    arrangement: def.arrangement,
    dualStrip: strip ? dualStripHeight(strip) : 0,
  });
}

const positive = (r: Rect | undefined): r is Rect => !!r && r.w > 0 && r.h > 0;

/** The rectangle `id` is drawn at, when it is drawn. */
function drawnRect(g: WorkbenchGeometry, id: PanelId): Rect | null {
  const r = id === "status" ? g.panels.status : g.panels[id];
  return g.panels.shown[id] && positive(r) ? r : null;
}

/** `def` with the panel of `owner` shown or hidden as its 窗口 > 面板 item would (the list shown
 *  beside the board leaves 大胜率图, as TogglePanel does). */
function withPanel(def: LayoutDefinition, owner: Owner, on: boolean): LayoutDefinition {
  const next = structuredClone(def);
  next.panels[FLAG[owner]] = on;
  if (owner === "CandidateList" && on && def.format !== "FourSub" && def.format !== "Thinking" && def.format !== "FloatBoard") next.panels.large_winrate_graph = false;
  return next;
}

interface Block {
  owner: Owner;
  rect: Rect;
  /** The 胜率条 drawn apart from the panel it goes with: a block of its own, still hidden by that
   *  panel's flag. */
  bar: boolean;
}

/** The panels of `def` as drawn, one block per flag where its parts touch (the statistics strip
 *  over the graph is one 胜率 block, under 对局信息 one 信息 block); the strip apart from what it
 *  goes with is the 胜率条. */
function blocks(v: WorkbenchView, def: LayoutDefinition, g: WorkbenchGeometry, W: number, H: number): Block[] {
  if (def.format === "DoubleEngine") return [];
  const out: Block[] = [];
  const add = (owner: Owner, rect: Rect, bar: boolean) => {
    const touching = out.find((b) => b.owner === owner
      && Math.min(b.rect.x + b.rect.w, rect.x + rect.w) - Math.max(b.rect.x, rect.x) > 0
      && (Math.abs(b.rect.y + b.rect.h - rect.y) <= 2 || Math.abs(rect.y + rect.h - b.rect.y) <= 2));
    if (!touching) return void out.push({ owner, rect, bar });
    const r = touching.rect;
    const x = Math.min(r.x, rect.x);
    const y = Math.min(r.y, rect.y);
    touching.rect = { x, y, w: Math.max(r.x + r.w, rect.x + rect.w) - x, h: Math.max(r.y + r.h, rect.y + rect.h) - y };
    touching.bar = false;
  };
  for (const owner of OWNERS) {
    const r = drawnRect(g, DRAWN[owner]);
    if (r) add(owner, r, false);
  }
  const stat = drawnRect(g, "stat");
  if (stat) {
    // The strip goes with the graph where hiding the graph hides it, otherwise with 对局信息.
    const withoutGraph = geometryOf(v, withPanel(def, "Winrate", false), W, H);
    const owner: Owner = drawnRect(withoutGraph, "stat") ? "Captured" : "Winrate";
    add(owner, stat, true);
  }
  return out;
}

/** The panels `def` could show that it does not: each listed under the diagram to add back. */
function hiddenOwners(v: WorkbenchView, def: LayoutDefinition, g: WorkbenchGeometry, W: number, H: number): Owner[] {
  if (def.format === "DoubleEngine") return [];
  return OWNERS.filter((owner) => !drawnRect(g, DRAWN[owner]) && drawnRect(geometryOf(v, withPanel(def, owner, true), W, H), DRAWN[owner]));
}

function place(el: HTMLElement, r: Rect, W: number, H: number): HTMLElement {
  const pct = (n: number, of: number) => `${(n / of) * 100}%`;
  Object.assign(el.style, { left: pct(r.x, W), top: pct(r.y, H), width: pct(r.w, W), height: pct(r.h, H) });
  return el;
}

/** The selected layout drawn small: cards, boards and panels where the workbench puts them. */
function drawDiagram(host: HTMLElement, d: Dialog): void {
  const v = state.view;
  host.replaceChildren();
  if (!v) return;
  const def = definitionOf(d, d.selected);
  const { W, H, larger } = diagramSize();
  const g = geometryOf(v, def, W, H);
  const sketch = document.createElement("div");
  sketch.className = "layout-diagram";
  sketch.dataset.name = "layout-diagram";
  sketch.setAttribute("role", "group");
  sketch.setAttribute("aria-label", product("lsDiagram"));
  sketch.style.aspectRatio = `${W} / ${H}`;
  for (const card of g.cards?.cards ?? []) {
    const c = document.createElement("div");
    c.className = "layout-diagram-card";
    sketch.append(place(c, card, W, H));
  }
  const boards = g.dual
    ? [g.dual.left, g.dual.right]
    : [...(g.side ? (def.format === "FourSub" ? g.side.quadrants : [g.side.aux]) : []), g.panels.board];
  for (const r of boards.filter(positive)) {
    const b = document.createElement("div");
    b.className = "layout-diagram-board";
    b.dataset.name = "layout-diagram-board";
    sketch.append(place(b, r, W, H));
  }
  for (const block of blocks(v, def, g, W, H)) {
    const name = block.bar ? product("lsWinrateBar") : ownerName(block.owner);
    const b = document.createElement("button");
    b.type = "button";
    b.className = "layout-diagram-panel";
    b.dataset.name = `layout-diagram-${block.bar ? "WinrateBar" : block.owner}`;
    const label = document.createElement("span");
    label.className = "layout-diagram-label";
    label.textContent = name;
    b.append(label);
    b.title = product("lsHide", name);
    b.setAttribute("aria-label", b.title);
    b.onclick = () => {
      setDefinition(d, d.selected, withPanel(def, block.owner, false));
      d.render();
    };
    sketch.append(place(b, block.rect, W, H));
  }
  host.append(sketch);
  if (def.format === "DoubleEngine") {
    host.append(note(product("lsDoubleEngine")));
    return;
  }
  const hidden = hiddenOwners(v, def, g, W, H);
  if (hidden.length) {
    const chips = document.createElement("div");
    chips.className = "layout-diagram-hidden";
    const label = document.createElement("span");
    label.textContent = product("lsHidden");
    chips.append(label);
    for (const owner of hidden) {
      const chip = document.createElement("button");
      chip.type = "button";
      chip.dataset.name = `layout-show-${owner}`;
      chip.title = product("editShowPanel", ownerName(owner));
      chip.setAttribute("aria-label", chip.title);
      chip.append(icon("plus"), ownerName(owner));
      chip.onclick = () => {
        setDefinition(d, d.selected, withPanel(def, owner, true));
        d.render();
      };
      chips.append(chip);
    }
    host.append(chips);
  }
  // 思考 and 四方图 as Java draws them (no arrangement) give 评论 no place beside the list.
  const p = def.panels;
  if ((def.format === "Thinking" || def.format === "FourSub") && !def.arrangement && p.list && p.comment) {
    const n = note(product("lsCommentNeedsArrangement", panelName("Comment"), panelName("CandidateList"), product("lsArrangement")));
    n.dataset.name = "layout-comment-note";
    host.append(n);
  }
  if (larger) host.append(note(product("lsDiagramLarger")));
  host.append(note(product("lsDiagramTip")));
}

function note(text: string): HTMLParagraphElement {
  const p = document.createElement("p");
  p.className = "ds-note";
  p.textContent = text;
  return p;
}

/** Why 编辑面板布局… cannot start at the workbench's size for the previewed draft, or null. */
function editWhy() {
  return COMMANDS["menu.editPanelLayout"]?.disabledReason?.() ?? null;
}

// ------------------------------------------------------------------ windows

/** A window's outer bounds in physical pixels, as Config.saveCustomMode records the frames. */
async function bounds(w: { outerPosition(): Promise<{ x: number; y: number }>; outerSize(): Promise<{ width: number; height: number }> }, maximized: boolean): Promise<WindowPlacement> {
  const [pos, size] = await Promise.all([w.outerPosition(), w.outerSize()]);
  return { x: pos.x, y: pos.y, width: size.width, height: size.height, maximized };
}

/** The acceptance channel's `window_capture` fault (acceptance.rs): while on, 使用当前窗口位置
 *  answers this late, as a slow window system would. Only acceptance builds send the event. */
let captureDelayMs = 0;
void listen<boolean>("acceptance-window-capture", (e) => {
  captureDelayMs = e.payload ? 3000 : 0;
});

/** 使用当前窗口位置 (Config.saveCustomMode) for a layout of `format`: the main window, and each
 *  floating board window that is open; a closed one is not recorded. The floating main board is
 *  the layout's only in 浮动棋盘; beside the main window's board it is the window-wide setting's. */
async function currentWindows(format: Format): Promise<Pick<CustomLayout, "window" | "float_main_window" | "float_sub_window">> {
  const main = getCurrentWindow();
  const floating = async (board: IndependentBoard) => {
    const w = independentShown(board) ? await WebviewWindow.getByLabel(INDEPENDENT_LABELS[board]) : null;
    return w ? bounds(w, false) : null;
  };
  const [window, float_main_window, float_sub_window] = await Promise.all([
    bounds(main, await main.isMaximized()),
    format === "FloatBoard" ? floating("Main") : null,
    floating("Sub"),
  ]);
  if (captureDelayMs) {
    const late = Promise.withResolvers<void>();
    setTimeout(late.resolve, captureDelayMs);
    await late.promise;
  }
  return { window, float_main_window, float_sub_window };
}

/** What a custom layout recorded, one line per window (the floating main board only in 浮动棋盘,
 *  the one format that restores it). */
function recorded(c: CustomLayout): string {
  const at = (key: string, p: WindowPlacement) => product(key, p.width, p.height, p.x, p.y);
  const floatMain = c.definition.format === "FloatBoard" ? c.float_main_window : null;
  if (!c.window && !floatMain && !c.float_sub_window) return product("lsNotRecorded");
  return [
    c.window && (c.window.maximized ? product("lsMainMaximized") : at("lsMainAt", c.window)),
    floatMain && at("lsFloatMainAt", floatMain),
    c.float_sub_window && at("lsFloatSubAt", c.float_sub_window),
  ].filter(Boolean).join("\n");
}

// ------------------------------------------------------------------ the dialog

function iconButton(glyph: IconName, name: string, label: string, enabled: boolean, action: () => void): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.dataset.name = name;
  b.title = label;
  b.setAttribute("aria-label", label);
  b.disabled = !enabled;
  b.append(icon(glyph));
  b.onclick = action;
  return b;
}

/** 布局设置, with `select` selected (the current layout when it is not given or not there). The
 *  workbench's analysis holds while it is open, as in 综合设置. `editNotice`: why 在工作台上编辑 on
 *  `select` saved and applied it without starting edit mode, shown under its 排列. */
export function openLayoutSettings(select?: LayoutId, editNotice?: string): void {
  const v = state.view;
  if (!v || open) return;
  const layouts = v.settings.layouts;
  const d: Dialog = {
    builtIn: new Map(layouts.built_in.map((b) => [b.format, structuredClone(b.definition)])),
    initial: new Map(layouts.built_in.map((b) => [b.format, structuredClone(b.initial)])),
    custom: structuredClone(layouts.custom),
    selected: layouts.current,
    nextId: Math.max(1, layouts.next_custom_id),
    saved: "",
    nameError: null,
    editNotice: null,
    capturing: Promise.resolve(),
    saving: false,
    floatMainClosed: false,
    render: () => {},
  };
  if (select && ("BuiltIn" in select || customOf(d, select))) d.selected = select;
  if (select && editNotice && same(d.selected, select)) d.editNotice = { id: select, text: editNotice };
  d.saved = snapshot(d);
  open = d;
  void run({ type: "HoldAnalysis", held: true });

  const body = document.createElement("div");
  body.className = "layout-settings";
  const nav = document.createElement("nav");
  nav.className = "layout-settings-nav";
  const list = document.createElement("div");
  list.className = "layout-settings-list";
  const tools = document.createElement("div");
  tools.className = "layout-settings-tools";
  nav.append(list, tools);
  const pane = document.createElement("div");
  pane.className = "layout-settings-pane";
  body.append(nav, pane);

  const choose = (id: LayoutId) => {
    if (!same(id, d.selected)) d.editNotice = null;
    d.selected = id;
    pane.scrollTop = 0;
    d.render();
  };

  const renderList = () => {
    const current = state.view?.settings.layouts.current;
    const heading = (text: string) => {
      const h = document.createElement("h4");
      h.textContent = text;
      return h;
    };
    const item = (id: LayoutId, name: string, mark: boolean, key: string) => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "layout-settings-item";
      b.dataset.name = itemName(id);
      if (same(id, d.selected)) b.setAttribute("aria-current", "true");
      const isCurrent = !!current && same(id, current);
      const check = document.createElement("span");
      check.className = "layout-settings-check";
      if (isCurrent) {
        check.append(icon("check"));
        check.setAttribute("role", "img");
        check.setAttribute("aria-label", product("lsCurrent"));
        check.title = product("lsCurrent");
      }
      const label = document.createElement("span");
      label.className = "layout-settings-name";
      label.textContent = name;
      label.title = name;
      b.append(check, label);
      if (mark) {
        const m = document.createElement("span");
        m.className = "layout-settings-mark";
        m.textContent = product("lsModified");
        b.append(m);
      }
      if (key) {
        const k = document.createElement("span");
        k.className = "layout-settings-key";
        k.textContent = key;
        b.append(k);
      }
      b.onclick = () => choose(id);
      return b;
    };
    list.replaceChildren(
      heading(product("lsBuiltIn")),
      ...FORMATS.map((f, k) => item({ BuiltIn: f }, formatName(f), modified(d, f), `Alt+${k + 1}`)),
      heading(product("lsCustom")),
      ...(d.custom.length
        ? d.custom.map((c, k) => item({ Custom: c.id }, c.name, false, k < 2 ? `Alt+${k + 8}` : ""))
        : [Object.assign(document.createElement("p"), { className: "layout-settings-empty", textContent: product("lsNoCustom") })]),
    );
  };

  const renderTools = () => {
    const selectedCustom = customOf(d, d.selected);
    const at = selectedCustom ? d.custom.indexOf(selectedCustom) : -1;
    const add = (layout: CustomLayout) => {
      d.custom.push(layout);
      choose({ Custom: layout.id });
    };
    const move = (by: number) => {
      const [moved] = d.custom.splice(at, 1);
      d.custom.splice(at + by, 0, moved);
      d.render();
    };
    const edits = document.createElement("span");
    edits.className = "layout-settings-group";
    edits.append(
      iconButton("plus", "layout-new", product("lsNew"), true, () => add({
        id: d.nextId++,
        name: product("lsNewName"),
        definition: structuredClone(d.initial.get("Default")!),
        restore_window: false,
        window: null,
        float_main_window: null,
        float_sub_window: null,
      })),
      iconButton("duplicate", "layout-copy", product("lsCopy"), true, () => {
        const source = customOf(d, d.selected);
        add({
          id: d.nextId++,
          name: product("lsCopyName", nameOf(d, d.selected)),
          definition: structuredClone(definitionOf(d, d.selected)),
          restore_window: source?.restore_window ?? false,
          window: source ? structuredClone(source.window) : null,
          float_main_window: source ? structuredClone(source.float_main_window) : null,
          float_sub_window: source ? structuredClone(source.float_sub_window) : null,
        });
      }),
      // Deleting is part of the draft (取消 brings it back), so it asks nothing; the selection goes
      // to the built-in 默认 (user decision D1).
      iconButton("minus", "layout-delete", selectedCustom ? product("lsDelete") : product("lsDeleteBuiltIn"), !!selectedCustom, () => {
        d.custom.splice(at, 1);
        choose({ BuiltIn: "Default" });
      }),
    );
    const order = document.createElement("span");
    order.className = "layout-settings-group";
    order.append(
      iconButton("chevron-up", "layout-up", selectedCustom ? product("lsUp") : product("lsOrderBuiltIn"), at > 0, () => move(-1)),
      iconButton("chevron-down", "layout-down", selectedCustom ? product("lsDown") : product("lsOrderBuiltIn"), at >= 0 && at < d.custom.length - 1, () => move(1)),
    );
    tools.replaceChildren(edits, order);
  };

  let diagram: HTMLElement | null = null;
  /** 在工作台上编辑's availability (editWhy) as the pane was last laid out with it. */
  let shownWhy = "";
  /** After an edit that only changes values (the slider, the name): the list, the footer, the
   *  preview and the diagram follow; the pane keeps its controls. */
  const refresh = () => {
    const focused = (document.activeElement as HTMLElement | null)?.dataset.name;
    preview(d);
    renderList();
    syncFooter();
    if (diagram) drawDiagram(diagram, d);
    keepFocus(focused);
  };

  const renderPane = () => {
    const v = state.view;
    if (!v) return;
    const id = d.selected;
    const def = definitionOf(d, id);
    const custom = customOf(d, id);
    const update = (change: (next: LayoutDefinition) => void) => {
      const next = structuredClone(definitionOf(d, id));
      change(next);
      setDefinition(d, id, next);
      d.render();
    };
    pane.replaceChildren();
    const why = editWhy();
    shownWhy = JSON.stringify(why);

    const title = document.createElement("h2");
    title.className = "layout-settings-title";
    const titleName = document.createElement("span");
    titleName.textContent = nameOf(d, id);
    const tag = (text: string) => {
      const s = document.createElement("span");
      s.className = "layout-settings-tag";
      s.textContent = text;
      return s;
    };
    title.append(titleName, tag(custom ? product("lsCustom") : product("lsBuiltIn")));
    if ("BuiltIn" in id && modified(d, id.BuiltIn)) title.append(tag(product("lsModified")));
    pane.append(title);

    if (custom) {
      const name = input(custom.name);
      name.dataset.name = "layout-name";
      name.maxLength = 80;
      const invalid = d.nameError === custom.id;
      name.classList.toggle("invalid", invalid);
      name.setAttribute("aria-invalid", String(invalid));
      name.oninput = () => {
        custom.name = name.value;
        titleName.textContent = name.value;
        if (d.nameError === custom.id) {
          d.nameError = null;
          name.classList.remove("invalid");
          name.setAttribute("aria-invalid", "false");
          pane.querySelector(".layout-settings-error")?.remove();
        }
        refresh();
      };
      row(pane, product("lsName"), "", name);
      if (invalid) {
        const error = note(product("lsNameRequired"));
        error.className = "layout-settings-error";
        error.setAttribute("role", "alert");
        pane.append(error);
      }
      const format = document.createElement("select");
      format.dataset.name = "layout-format";
      for (const f of FORMATS) format.append(new Option(formatName(f), f, false, f === def.format));
      // 换版式: the arrangement becomes the new format's initial one (none).
      format.onchange = () => update((next) => {
        next.format = format.value as Format;
        next.arrangement = null;
      });
      row(pane, product("lsFormat"), product("lsFormatSub"), format);
    }

    groupTitle(pane, product("lsPanels"));
    diagram = document.createElement("div");
    diagram.className = "layout-diagram-host";
    pane.append(diagram);
    drawDiagram(diagram, d);

    const floatSub = switchRow(pane, t("SetCustomMode.floatSubBoard"), "", def.panels.float_sub_board);
    floatSub.input.dataset.name = "layout-float-sub";
    floatSub.input.onchange = () => update((next) => {
      next.panels.float_sub_board = floatSub.input.checked;
    });

    const p = def.panels;
    // Every 棋盘 switch that changes how the selected format lays out: an enlarged view stands in
    // for an arrangement where it applies (arrangement.ts), so one a layout kept from another
    // format can be turned off here. 思考 and 四方图 are enlarged by 放大胜率图 only and have no
    // board position to set.
    const side = def.format === "Thinking" || def.format === "FourSub";
    if (def.format !== "DoubleEngine") {
      groupTitle(pane, product("lsBoard"));
      if (!side) {
        // SetCustomMode: 放大小棋盘 shows the sub board and leaves 放大胜率图, and the other way round.
        const bigSub = switchRow(pane, t("SetCustomMode.bigSubBoard"), "", p.sub_board && p.large_sub_board);
        bigSub.input.dataset.name = "layout-large-sub";
        bigSub.input.onchange = () => update((next) => {
          next.panels.large_sub_board = bigSub.input.checked;
          if (bigSub.input.checked) Object.assign(next.panels, { sub_board: true, large_winrate_graph: false });
        });
      }
      const bigWinrate = switchRow(pane, t("SetCustomMode.bigWinrate"), "", p.winrate_graph && p.large_winrate_graph);
      bigWinrate.input.dataset.name = "layout-large-winrate";
      bigWinrate.input.onchange = () => update((next) => {
        next.panels.large_winrate_graph = bigWinrate.input.checked;
        if (bigWinrate.input.checked) Object.assign(next.panels, { winrate_graph: true, large_sub_board: false });
      });
      if (!side) {
        // The board position's JSlider (0 to 8 eighths); an enlarged view has no position to set.
        const enlarged = (p.sub_board && p.large_sub_board) || (p.winrate_graph && p.large_winrate_graph);
        const slider = document.createElement("input");
        slider.type = "range";
        slider.min = "0";
        slider.max = "8";
        slider.step = "1";
        slider.value = String(def.sizes.boardPositionProportion);
        slider.dataset.name = "layout-board-position";
        slider.disabled = def.format !== "FloatBoard" && enlarged;
        slider.oninput = () => {
          const next = definitionOf(d, id);
          next.sizes = { ...next.sizes, boardPositionProportion: Number(slider.value), leftoverLeftShare: null };
          refresh();
        };
        slider.onchange = () => d.render();
        row(pane, t("SetCustomMode.sldBoardPositionProportion"), def.format === "FloatBoard" ? product("lsFloatPosition") : "", slider);
      }
    }

    if (def.format !== "DoubleEngine") {
      groupTitle(pane, product("lsArrangement"));
      const a = def.arrangement;
      const column = (key: string, panels: { panel: ArrangeablePanel }[]) =>
        product(key, panels.length ? panels.map((e) => arrangedName(e.panel)).join(product("lsListSeparator")) : product("lsColumnEmpty"));
      const summary = a
        ? [a.left.length ? column("lsLeftColumn", a.left) : "", a.right.length ? column("lsRightColumn", a.right) : ""].filter(Boolean).join("\n")
        : product("lsArrangementNone");
      const restore = button(product("lsRestoreArrangement"), () => update((next) => {
        next.arrangement = null;
      }));
      restore.dataset.name = "layout-restore-arrangement";
      restore.disabled = !a;
      // Edit mode's own availability at the workbench's size, for the previewed draft.
      const reason = why ? (why.product ? product(why.key) : t(why.key)) : "";
      const edit = button(product("lsEditOnWorkbench"), () => void editOnWorkbench());
      edit.dataset.name = "layout-edit-on-workbench";
      edit.disabled = !!why;
      edit.title = reason || product("lsEditOnWorkbenchTip");
      const r = row(pane, product("lsArrangementRow"), summary, restore, edit);
      r.classList.add("layout-settings-lines");
      const notice = d.editNotice && same(d.editNotice.id, id) ? d.editNotice.text : "";
      if (notice) {
        // Says the reason too (a whole sentence after 改动已保存…), so it stands for the note.
        const n = note(notice);
        n.dataset.name = "layout-edit-notice";
        n.setAttribute("role", "status");
        pane.append(n);
      } else if (reason) pane.append(note(reason));
    }

    if (custom) {
      groupTitle(pane, product("lsWindow"));
      const restore = switchRow(pane, product("lsRestoreWindow"), product("lsRestoreWindowSub"), custom.restore_window);
      restore.input.dataset.name = "layout-restore-window";
      restore.input.onchange = () => {
        custom.restore_window = restore.input.checked;
        refresh();
      };
      // A late answer belongs to this dialog only: once it is closed (or another one opened) it
      // changes nothing. 保存设置 waits for it, so a capture just before saving is in the save.
      const use = button(product("lsUseWindow"), () => {
        const capture = currentWindows(custom.definition.format).then((windows) => {
          if (open !== d) return;
          Object.assign(custom, windows);
          d.render();
        });
        d.capturing = Promise.allSettled([d.capturing, capture]);
      });
      use.dataset.name = "layout-use-window";
      const r = row(pane, product("lsRecorded"), recorded(custom), use);
      r.classList.add("layout-settings-lines");
      r.dataset.name = "layout-recorded";
    }
  };

  const restoreInitial = button(product("lsRestoreInitial"), () => {
    if (!("BuiltIn" in d.selected)) return;
    d.builtIn.set(d.selected.BuiltIn, structuredClone(d.initial.get(d.selected.BuiltIn)!));
    d.render();
  });
  restoreInitial.dataset.name = "layout-restore-initial";
  const syncFooter = () => {
    const id = d.selected;
    restoreInitial.hidden = !("BuiltIn" in id);
    restoreInitial.disabled = !("BuiltIn" in id && modified(d, id.BuiltIn));
  };
  const save = primaryButton(product("lsSave"), () => void saveAndClose());
  save.dataset.name = "layout-save";
  const cancel = button(product("cancel"), () => void dialog.close());
  cancel.dataset.name = "layout-cancel";
  footer(body, { start: [restoreInitial], primary: save, cancel });

  /** After the dialog is laid out again, the focus stays in it, so Esc and Tab still reach it: on
   *  the control of the same name when it is still there and usable, else on the dialog itself. A
   *  control that just became unusable (恢复初始设置 once used) gives its focus up too. */
  const keepFocus = (focused: string | undefined) => {
    const active = document.activeElement as HTMLButtonElement | null;
    if (active && body.contains(active) && !active.disabled) return;
    const again = focused ? body.querySelector<HTMLButtonElement>(`[data-name="${CSS.escape(focused)}"]`) : null;
    (again && !again.disabled ? again : body.closest<HTMLElement>(".modal-box"))?.focus();
  };
  d.render = () => {
    const focused = (document.activeElement as HTMLElement | null)?.dataset.name;
    const scroll = pane.scrollTop;
    preview(d);
    renderList();
    renderTools();
    renderPane();
    syncFooter();
    pane.scrollTop = scroll;
    if (body.isConnected) keepFocus(focused);
  };
  d.render();

  // The workbench's size changes under the open dialog (the window resized, maximized or
  // restored): the diagram and its notes follow it, and the pane is laid out again when that
  // changes whether 在工作台上编辑 can start. The draft, the controls and the focus stay.
  let sizeFrame = 0;
  const followSize = () => {
    if (sizeFrame) return;
    sizeFrame = requestAnimationFrame(() => {
      sizeFrame = 0;
      if (open !== d) return;
      if (JSON.stringify(editWhy()) !== shownWhy) d.render();
      else if (diagram) {
        const focused = (document.activeElement as HTMLElement | null)?.dataset.name;
        drawDiagram(diagram, d);
        keepFocus(focused);
      }
    });
  };
  window.addEventListener("resize", followSize);

  // A floating window closed while it previews the draft (its close button or the system's)
  // changes the draft as closing it changes the layout (Workbench::close_independent_board):
  // nothing is saved before 保存设置, and 取消 shows the windows as saved again. While a save is on
  // its way the draft it sent stands, so the window stays as 取消 and Escape do.
  onDraftClose((board) => {
    if (d.saving) return;
    const def = definitionOf(d, d.selected);
    if (board === "Sub") {
      const next = structuredClone(def);
      next.panels.float_sub_board = false;
      // In 浮动棋盘 the sub board shows in the frame instead.
      if (def.format === "FloatBoard") next.panels.sub_board = true;
      setDefinition(d, d.selected, next);
      d.render();
      return;
    }
    d.floatMainClosed = true;
    // 浮动棋盘's board closed: the built-in 默认 instead.
    if (def.format === "FloatBoard") choose({ BuiltIn: "Default" });
    else d.render();
  });

  // While a save is on its way it is the dialog's outcome: 取消, Escape and the close box wait.
  const dialog = formPanel(product("lsTitle"), body, async () => !d.saving);
  // 取消, Escape and the close box drop the draft; the workbench shows the committed layout again.
  void dialog.closed.then(() => {
    onDraftClose(null);
    window.removeEventListener("resize", followSize);
    cancelAnimationFrame(sizeFrame);
    setPresentationDraft(null);
    open = null;
    void run({ type: "HoldAnalysis", held: false });
  });
  if (d.editNotice) body.querySelector('[data-name="layout-edit-notice"]')?.scrollIntoView({ block: "nearest" });

  /** 保存设置's checks: every custom layout has a name. The first without one is selected with
   *  the reason under its field. */
  const valid = (): boolean => {
    const unnamed = d.custom.find((c) => !c.name.trim());
    if (!unnamed) return true;
    d.nameError = unnamed.id;
    choose({ Custom: unnamed.id });
    pane.querySelector<HTMLInputElement>('[data-name="layout-name"]')?.focus();
    return false;
  };

  /** Runs `step`, a save and what must follow it before the dialog may close, as the save under
   *  way: 保存设置, 取消 and the close box are unavailable and Escape does nothing until it ends.
   *  Undefined when a save is already on its way. */
  const whileSaving = async <T>(step: () => Promise<T>): Promise<T | undefined> => {
    if (d.saving) return undefined;
    const focused = (document.activeElement as HTMLElement | null)?.dataset.name;
    const busy = (on: boolean) => {
      d.saving = on;
      for (const b of [save, cancel, dialog.closeButton]) b.disabled = on;
      body.setAttribute("aria-busy", String(on));
    };
    busy(true);
    try {
      return await step();
    } finally {
      busy(false);
      if (open === d) keepFocus(focused);
    }
  };

  /** The result notice of a committed save, one sentence per line in one message so that none
   *  covers another (spec 文案): the current layout deleted (user decision D1), other custom
   *  layouts deleted, built-in layouts restored to their initial settings. `layouts`: what was
   *  committed before it. */
  const announce = (layouts: LayoutsView, draft: LayoutsDraft) => {
    const before = layouts.current;
    const lines: string[] = [];
    if ("Custom" in before && !draft.custom.some((c) => c.id === before.Custom)) lines.push(product("lsCurrentDeleted", nameOf(d, draft.selected)));
    const list = (names: string[]) => names.join(product("lsListSeparator"));
    const deleted = layouts.custom.filter((c) => !draft.custom.some((n) => n.id === c.id) && !same({ Custom: c.id }, before)).map((c) => c.name);
    if (deleted.length === 1) lines.push(product("lsDeletedOne", deleted[0]));
    else if (deleted.length) lines.push(product("lsDeletedMany", deleted.length, list(deleted)));
    const restored = layouts.built_in
      .filter((b) => b.modified && same(draft.built_in.find((def) => def.format === b.format), b.initial))
      .map((b) => formatName(b.format));
    if (restored.length === 1) lines.push(product("lmRestored", restored[0]));
    else if (restored.length) lines.push(product("lsRestoredMany", list(restored)));
    if (lines.length) timedMessage(lines.join("\n"), NOTICE_SECONDS);
  };

  /** The whole draft as one SaveLayouts, applying `selected`: the draft sent (the save done or
   *  nothing to change), or null when a refused or failed save keeps the dialog, its draft and the
   *  workbench as they are (the reason shows in a message). A 使用当前窗口位置 still reading goes
   *  into it; what is sent is a copy of the draft taken then. */
  const commit = async (selected: LayoutId): Promise<LayoutsDraft | null> => {
    await d.capturing;
    const layouts = state.view?.settings.layouts;
    if (open !== d || !layouts || !valid()) return null;
    const draft: LayoutsDraft = structuredClone({ built_in: FORMATS.map((f) => d.builtIn.get(f)!), custom: d.custom, selected, close_float_main: d.floatMainClosed });
    const result = await holdIndependent(() => run({ type: "SaveLayouts", draft }));
    if (result?.type !== "Done" && result?.type !== "Unchanged") return null;
    if (result.type === "Done") announce(layouts, draft);
    return draft;
  };

  const saveAndClose = async () => {
    const selected = d.selected;
    if (!(await whileSaving(() => commit(selected)))) return;
    await dialog.close();
    await fitLayoutWindow(selected);
  };

  /** 在工作台上编辑: the dialog's changes saved with the selected layout applied, then 布局编辑模式
   *  on it; 完成 or 取消 opens 布局设置 again on the same layout. The session starts once a
   *  published view has the layout current with the format and arrangement the save sent (the
   *  save's view comes after its result; a format changed while a 使用当前窗口位置 was still
   *  reading is in what is sent), else it would end at once as another layout applied or another
   *  arrangement committed. Edit mode is tried once the window the layout restores has reached
   *  the page (restoredWindow), unless another layout or arrangement took over meanwhile (then
   *  neither edit mode nor 布局设置 follows); when the applied layout leaves it unavailable (its
   *  restored window too small, say), 布局设置 opens again on it saying why. */
  const editOnWorkbench = async () => {
    const selected = d.selected;
    const failures = placementFailures;
    let want: LayoutDefinition | null = null;
    const holds = (v: WorkbenchView) => {
      const now = v.settings.layouts;
      return want !== null && same(now.current, selected) && now.definition.format === want.format && same(now.definition.arrangement, want.arrangement);
    };
    const committed = await whileSaving(async () => {
      const draft = await commit(selected);
      if (!draft) return false;
      want = "BuiltIn" in selected
        ? draft.built_in.find((def) => def.format === selected.BuiltIn)!
        : draft.custom.find((c) => c.id === selected.Custom)!.definition;
      const published = Promise.withResolvers<void>();
      const check = (v: WorkbenchView) => {
        if (!holds(v)) return;
        end();
        published.resolve();
      };
      const end = registerViewHandler(check);
      if (state.view) check(state.view);
      await published.promise;
      return true;
    });
    if (!committed) return;
    await dialog.close();
    await fitLayoutWindow(selected);
    await restoredWindow(selected, failures);
    if (!state.view || !holds(state.view)) return;
    if (enterEdit(() => openLayoutSettings(selected))) return;
    const why = editWhy();
    openLayoutSettings(selected, product("lsEditNotStarted", why ? (why.product ? product(why.key) : t(why.key)) : "").trim());
  };
}

/** Acceptance probe: whether 布局设置 is open, the selected layout, whether the draft differs from
 *  what it opened with, the list as shown with the selected layout's draft definition, and what
 *  runs past its box sideways (px the list, the right side and the dialog scroll by, and the
 *  automation names of controls reaching past the dialog's right edge). */
export function layoutSettingsReport() {
  const d = open;
  if (!d) return { open: false, selected: null, dirty: false, items: [], definition: null, custom: null, overflow: null };
  const current = state.view?.settings.layouts.current;
  const item = (id: LayoutId, key: string, mark: boolean) => ({ id, name: nameOf(d, id), current: !!current && same(id, current), modified: mark, key });
  const custom = customOf(d, d.selected);
  const body = document.querySelector<HTMLElement>(".layout-settings");
  const box = body?.closest<HTMLElement>(".modal-box");
  const over = (el: Element | null | undefined) => (el ? el.scrollWidth - el.clientWidth : 0);
  const right = box?.getBoundingClientRect().right ?? Infinity;
  return {
    open: true,
    selected: d.selected,
    dirty: snapshot(d) !== d.saved,
    items: [
      ...FORMATS.map((f, k) => ({ ...item({ BuiltIn: f }, `Alt+${k + 1}`, modified(d, f)), group: "builtIn" })),
      ...d.custom.map((c, k) => ({ ...item({ Custom: c.id }, k < 2 ? `Alt+${k + 8}` : "", false), group: "custom" })),
    ],
    definition: definitionOf(d, d.selected),
    custom: custom && { restore_window: custom.restore_window, window: custom.window, float_main_window: custom.float_main_window, float_sub_window: custom.float_sub_window },
    /** Every named control shown in the dialog, footer included: whether it can be used. */
    disabled: Object.fromEntries([...(box?.querySelectorAll<HTMLElement>("button[data-name], input[data-name], select[data-name]") ?? [])]
      .filter((el) => el.getClientRects().length > 0)
      .map((el) => [el.dataset.name, (el as HTMLButtonElement).disabled])),
    overflow: {
      list: over(body?.querySelector(".layout-settings-list")),
      pane: over(body?.querySelector(".layout-settings-pane")),
      dialog: over(box),
      window: box ? Math.max(0, right - window.innerWidth) : 0,
      past: [...(body?.querySelectorAll<HTMLElement>("[data-name], .ds-row") ?? [])]
        .filter((el) => el.getClientRects().length > 0 && el.getBoundingClientRect().right > right + 0.5)
        .map((el) => el.dataset.name ?? el.className),
    },
  };
}
