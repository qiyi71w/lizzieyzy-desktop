// 布局编辑模式 (GLOSSARY.md): 窗口 > 面板 > 编辑面板布局… opens an edit bar above the workbench
// and puts a named grip on every shown panel; the panels' content takes no pointer meanwhile.
// Dragging a grip moves the panel to any place in the format's 停靠栏 (two in 默认, 精简 and
// 浮动棋盘, one in 经典, 思考 and 四方图; 双引擎 has none), dragging a divider changes two heights and
// double-clicking it shares them evenly; all of it changes only this session's draft. 完成 commits
// the draft with one SetPanelArrangement (none when it equals the arrangement the session began
// with), 取消 drops it, 恢复初始排列 makes it "no arrangement" (the format as it is), 另存为新布局…
// saves the current layout's definition with the draft as a new custom layout and leaves the
// session and the current layout as they are (layoutMenu.ts asks for its name).
// Another layout or format, an enlarged view, 经典's large sub board turned off or another
// committed arrangement taking over, a modal dialog (the page's other than that name's, or a native
// chooser), or a window too small for the draft ends the session unsaved, with a timed notice, and
// lets go of a held drag. Geometry and fit are arrangement.ts's (arrangedLayout), at the workbench
// height the edit bar leaves; until the first change without a committed arrangement the format
// itself shows. The
// session is a UI draft and never reaches the core.
// By keyboard: the first grip takes the focus, Tab goes round the grips and the bar, Alt+arrows on a
// grip move its panel (a live region says where to, or why not), Enter there is 完成, Esc is 取消.
import { registerViewHandler, run, state } from "../app";
import { appearanceRevision, frameMetrics } from "../appearance/state";
import { COMMANDS } from "../commands";
import { onNativeDialog } from "../contract/client";
import type { ArrangeablePanel, ArrangedPanel, Format, LayoutPanels, PanelArrangement, WorkbenchPanel, WorkbenchView } from "../contract/generated";
import { icon } from "../design/icons";
import { os } from "../design/theme";
import { dialogOpen, timedMessage } from "../dialogs";
import { language, product, registerProduct, t } from "../i18n";
import { arrangedLayout, arrangedShown, dockRects, equalizeDivider, formatDocks, moveDivider, type ArrangementDivider, type ArrangementFallback, type Side } from "./arrangement";
import { workbenchGeometry } from "./geometry";
import { CARD_INSET, cardLayout, SUB_CLEAR, type LayoutRequest, type PanelId, type Panels, type Rect } from "./layout";
import { commitArrangement, layoutRequest, placeHandles, type DividerOwner } from "./panels";
import { definition, presentation } from "./presentation";
import "./editLayout.css";
import { saveLayoutAs } from "./layoutMenu";

registerProduct({
  ZhCn: {
    editLayout: "编辑面板布局",
    editHint: "拖动面板标题换位置，拖动面板之间的分隔线调高度。",
    editRestoreInitial: "恢复初始排列",
    editDone: "完成",
    editShowPanel: "显示{0}",
    editGripRole: "可移动的面板",
    editGripHelp: "用 Alt+上下方向键在这一栏里移动这个面板，用 Alt+左右方向键把它移到另一栏。按 Enter 完成，按 Esc 取消。",
    editGripHelpMac: "用 Option+上下方向键在这一栏里移动这个面板，用 Option+左右方向键把它移到另一栏。按 Enter 完成，按 Esc 取消。",
    editGripHelpOneColumn: "用 Alt+上下方向键在这一栏里移动这个面板。按 Enter 完成，按 Esc 取消。",
    editGripHelpOneColumnMac: "用 Option+上下方向键在这一栏里移动这个面板。按 Enter 完成，按 Esc 取消。",
    editMovedLeft: "{0}现在在左栏第 {1} 个，共 {2} 个。",
    editMovedRight: "{0}现在在右栏第 {1} 个，共 {2} 个。",
    editAtTop: "{0}已经在这一栏最上面。",
    editAtBottom: "{0}已经在这一栏最下面。",
    editAlreadyLeft: "{0}已经在左栏。",
    editAlreadyRight: "{0}已经在右栏。",
    editOneColumn: "这个版式只有一栏面板，{0}不能移到另一栏。",
    editNoFitLeft: "左栏放不下{0}，面板没有移动。放大窗口后再试。",
    editNoFitRight: "右栏放不下{0}，面板没有移动。放大窗口后再试。",
    editNoFitHere: "{0}放到这个位置后放不下，面板没有移动。放大窗口后再试。",
    "panel.Captured": "信息面板",
    "panel.Winrate": "胜率图",
    "panel.WinrateBar": "胜率条",
    "panel.Comment": "评论/问题手面板",
    "panel.SubBoard": "小棋盘",
    "panel.VariationGraph": "分支面板",
    "panel.CandidateList": "选点列表面板",
    editUnavailableNoPanels: "双引擎模式没有面板，不能编辑面板布局。",
    editUnavailableClassic: "打开放大小棋盘后才能编辑经典模式的面板布局。",
    editUnavailableEnlarged: "关闭放大小棋盘和放大胜率图后才能编辑面板布局。",
    editUnavailableEnlargedGraph: "关闭放大胜率图后才能编辑面板布局。",
    editUnavailablePortrait: "窗口是竖向的，棋盘两侧放不下面板。把窗口调宽后再试。",
    editUnavailableFit: "窗口太小，放不下面板布局。放大窗口后再试。",
    editExitMode: "布局模式已切换，面板布局的改动没有保存。",
    editExitEnlarged: "已打开放大小棋盘或放大胜率图，面板布局的改动没有保存。",
    editExitClassic: "已关闭放大小棋盘，面板布局的改动没有保存。",
    editExitDialog: "打开对话框时结束了面板布局编辑，改动没有保存。",
    editExitFit: "窗口放不下面板布局了，面板布局的改动没有保存。",
    editExitChanged: "面板布局已被其他操作更改，这次编辑的改动没有保存。",
    editExitLayout: "已应用另一个布局，这次编辑的改动没有保存。",
    arrangedFromJava: "已保存面板布局。要恢复初始排列，打开 窗口 > 面板 > 编辑面板布局…，选「恢复初始排列」，再按「完成」。",
  },
  ZhTw: {
    editLayout: "編輯面板佈局",
    editHint: "拖動面板標題換位置，拖動面板之間的分隔線調高度。",
    editRestoreInitial: "恢復初始排列",
    editDone: "完成",
    editShowPanel: "顯示{0}",
    editGripRole: "可移動的面板",
    editGripHelp: "用 Alt+上下方向鍵在這一欄裡移動這個面板，用 Alt+左右方向鍵把它移到另一欄。按 Enter 完成，按 Esc 取消。",
    editGripHelpMac: "用 Option+上下方向鍵在這一欄裡移動這個面板，用 Option+左右方向鍵把它移到另一欄。按 Enter 完成，按 Esc 取消。",
    editGripHelpOneColumn: "用 Alt+上下方向鍵在這一欄裡移動這個面板。按 Enter 完成，按 Esc 取消。",
    editGripHelpOneColumnMac: "用 Option+上下方向鍵在這一欄裡移動這個面板。按 Enter 完成，按 Esc 取消。",
    editMovedLeft: "{0}現在在左欄第 {1} 個，共 {2} 個。",
    editMovedRight: "{0}現在在右欄第 {1} 個，共 {2} 個。",
    editAtTop: "{0}已經在這一欄最上面。",
    editAtBottom: "{0}已經在這一欄最下面。",
    editAlreadyLeft: "{0}已經在左欄。",
    editAlreadyRight: "{0}已經在右欄。",
    editOneColumn: "這個版式只有一欄面板，{0}不能移到另一欄。",
    editNoFitLeft: "左欄放不下{0}，面板沒有移動。放大視窗後再試。",
    editNoFitRight: "右欄放不下{0}，面板沒有移動。放大視窗後再試。",
    editNoFitHere: "{0}放到這個位置後放不下，面板沒有移動。放大視窗後再試。",
    "panel.Captured": "資訊面板",
    "panel.Winrate": "勝率圖",
    "panel.WinrateBar": "勝率條",
    "panel.Comment": "評論/問題手面板",
    "panel.SubBoard": "小棋盤",
    "panel.VariationGraph": "分支面板",
    "panel.CandidateList": "選點列表面板",
    editUnavailableNoPanels: "雙引擎模式沒有面板，不能編輯面板佈局。",
    editUnavailableClassic: "開啟放大小棋盤後才能編輯經典模式的面板佈局。",
    editUnavailableEnlarged: "關閉放大小棋盤和放大勝率圖後才能編輯面板佈局。",
    editUnavailableEnlargedGraph: "關閉放大勝率圖後才能編輯面板佈局。",
    editUnavailablePortrait: "視窗是直向的，棋盤兩側放不下面板。把視窗調寬後再試。",
    editUnavailableFit: "視窗太小，放不下面板佈局。放大視窗後再試。",
    editExitMode: "佈局模式已切換，面板佈局的變更沒有儲存。",
    editExitEnlarged: "已開啟放大小棋盤或放大勝率圖，面板佈局的變更沒有儲存。",
    editExitClassic: "已關閉放大小棋盤，面板佈局的變更沒有儲存。",
    editExitDialog: "開啟對話框時結束了面板佈局編輯，變更沒有儲存。",
    editExitFit: "視窗放不下面板佈局了，面板佈局的變更沒有儲存。",
    editExitChanged: "面板佈局已被其他操作變更，這次編輯的變更沒有儲存。",
    editExitLayout: "已套用另一個佈局，這次編輯的變更沒有儲存。",
    arrangedFromJava: "已儲存面板佈局。要恢復初始排列，開啟 視窗 > 面板 > 編輯面板佈局…，選「恢復初始排列」，再按「完成」。",
  },
  EnUs: {
    editLayout: "Edit panel layout",
    editHint: "Drag a panel's title to move it. Drag the line between two panels to change their heights.",
    editRestoreInitial: "Restore initial arrangement",
    editDone: "Done",
    editShowPanel: "Show {0}",
    editGripRole: "movable panel",
    editGripHelp: "Press Alt+Up or Alt+Down to move this panel within its column, and Alt+Left or Alt+Right to move it to the other column. Press Enter to finish, or Esc to cancel.",
    editGripHelpMac: "Press Option+Up or Option+Down to move this panel within its column, and Option+Left or Option+Right to move it to the other column. Press Enter to finish, or Esc to cancel.",
    editGripHelpOneColumn: "Press Alt+Up or Alt+Down to move this panel within its column. Press Enter to finish, or Esc to cancel.",
    editGripHelpOneColumnMac: "Press Option+Up or Option+Down to move this panel within its column. Press Enter to finish, or Esc to cancel.",
    editMovedLeft: "{0} is now number {1} of {2} in the left column.",
    editMovedRight: "{0} is now number {1} of {2} in the right column.",
    editAtTop: "{0} is already at the top of its column.",
    editAtBottom: "{0} is already at the bottom of its column.",
    editAlreadyLeft: "{0} is already in the left column.",
    editAlreadyRight: "{0} is already in the right column.",
    editOneColumn: "This mode has only one column of panels, so {0} cannot move to another column.",
    editNoFitLeft: "The left column has no room for {0} at this window size, so the panel did not move. Make the window larger and try again.",
    editNoFitRight: "The right column has no room for {0} at this window size, so the panel did not move. Make the window larger and try again.",
    editNoFitHere: "{0} does not fit in that position at this window size, so the panel did not move. Make the window larger and try again.",
    "panel.Captured": "Information panel",
    "panel.Winrate": "Winrate graph",
    "panel.WinrateBar": "Winrate bar",
    "panel.Comment": "Comment/blunder panel",
    "panel.SubBoard": "Sub board",
    "panel.VariationGraph": "Variation panel",
    "panel.CandidateList": "Candidates list panel",
    editUnavailableNoPanels: "Double engine mode has no panels, so there is no panel layout to edit.",
    editUnavailableClassic: "Turn on Large sub board to edit the panel layout of Classic mode.",
    editUnavailableEnlarged: "Turn off Large sub board and Large winrate graph to edit the panel layout.",
    editUnavailableEnlargedGraph: "Turn off Large winrate graph to edit the panel layout.",
    editUnavailablePortrait: "The window is taller than it is wide, so there is no room for panels beside the board. Make the window wider and try again.",
    editUnavailableFit: "The window is too small for the panel layout. Make the window larger and try again.",
    editExitMode: "The layout mode changed, so the panel layout changes were not saved.",
    editExitEnlarged: "Large sub board or Large winrate graph was turned on, so the panel layout changes were not saved.",
    editExitClassic: "Large sub board was turned off, so the panel layout changes were not saved.",
    editExitDialog: "A dialog opened, so panel layout editing ended without saving the changes.",
    editExitFit: "The window no longer fits the panel layout, so the panel layout changes were not saved.",
    editExitChanged: "Another action changed the panel layout, so the changes from this edit were not saved.",
    editExitLayout: "Another layout was applied, so the changes from this edit were not saved.",
    arrangedFromJava: "The panel layout is saved. To go back to the initial arrangement, open Window > Panel > Edit panel layout…, choose Restore initial arrangement, then Done.",
  },
  JaJp: {
    editLayout: "パネルのレイアウトを編集",
    editHint: "パネルのタイトルをドラッグすると移動し、パネル間の境界線をドラッグすると高さを変えられます。",
    editRestoreInitial: "初期の配置に戻す",
    editDone: "完了",
    editShowPanel: "{0}を表示",
    editGripRole: "移動できるパネル",
    editGripHelp: "Alt+上下の矢印キーでこのパネルを列の中で移動し、Alt+左右の矢印キーでもう一方の列へ移動します。Enter で完了、Esc でキャンセルします。",
    editGripHelpMac: "Option+上下の矢印キーでこのパネルを列の中で移動し、Option+左右の矢印キーでもう一方の列へ移動します。Enter で完了、Esc でキャンセルします。",
    editGripHelpOneColumn: "Alt+上下の矢印キーでこのパネルを列の中で移動します。Enter で完了、Esc でキャンセルします。",
    editGripHelpOneColumnMac: "Option+上下の矢印キーでこのパネルを列の中で移動します。Enter で完了、Esc でキャンセルします。",
    editMovedLeft: "{0}は左の列の {1} 番目になりました（全 {2} 個）。",
    editMovedRight: "{0}は右の列の {1} 番目になりました（全 {2} 個）。",
    editAtTop: "{0}はすでに列のいちばん上にあります。",
    editAtBottom: "{0}はすでに列のいちばん下にあります。",
    editAlreadyLeft: "{0}はすでに左の列にあります。",
    editAlreadyRight: "{0}はすでに右の列にあります。",
    editOneColumn: "このモードにはパネルの列が一つしかないため、{0}を別の列へ移動できません。",
    editNoFitLeft: "左の列に{0}を入れる余裕がないため、パネルは移動しませんでした。ウィンドウを大きくしてからもう一度お試しください。",
    editNoFitRight: "右の列に{0}を入れる余裕がないため、パネルは移動しませんでした。ウィンドウを大きくしてからもう一度お試しください。",
    editNoFitHere: "{0}はその位置に収まらないため、パネルは移動しませんでした。ウィンドウを大きくしてからもう一度お試しください。",
    "panel.Captured": "情報パネル",
    "panel.Winrate": "勝率グラフ",
    "panel.WinrateBar": "勝率バー",
    "panel.Comment": "コメント/問題手パネル",
    "panel.SubBoard": "サブ碁盤",
    "panel.VariationGraph": "バリエーションパネル",
    "panel.CandidateList": "候補手リストパネル",
    editUnavailableNoPanels: "ダブルエンジンモードにはパネルがないため、パネルのレイアウトを編集できません。",
    editUnavailableClassic: "大きいサブ碁盤をオンにすると、クラシックモードのパネルのレイアウトを編集できます。",
    editUnavailableEnlarged: "大きいサブ碁盤と大きい勝率グラフをオフにすると、パネルのレイアウトを編集できます。",
    editUnavailableEnlargedGraph: "大きい勝率グラフをオフにすると、パネルのレイアウトを編集できます。",
    editUnavailablePortrait: "ウィンドウが縦長のため、碁盤の横にパネルを置けません。ウィンドウを横に広げてからもう一度お試しください。",
    editUnavailableFit: "ウィンドウが小さすぎてパネルのレイアウトが収まりません。ウィンドウを大きくしてからもう一度お試しください。",
    editExitMode: "レイアウトモードが切り替わったため、パネルのレイアウトの変更は保存されませんでした。",
    editExitEnlarged: "大きいサブ碁盤または大きい勝率グラフがオンになったため、パネルのレイアウトの変更は保存されませんでした。",
    editExitClassic: "大きいサブ碁盤がオフになったため、パネルのレイアウトの変更は保存されませんでした。",
    editExitDialog: "ダイアログが開いたため、パネルのレイアウトの編集を終了しました。変更は保存されていません。",
    editExitFit: "ウィンドウにパネルのレイアウトが収まらなくなったため、変更は保存されませんでした。",
    editExitChanged: "別の操作でパネルのレイアウトが変わったため、この編集の変更は保存されませんでした。",
    editExitLayout: "別のレイアウトが適用されたため、この編集の変更は保存されませんでした。",
    arrangedFromJava: "パネルのレイアウトを保存しました。初期の配置に戻すには、ウインドウ > パネル > パネルのレイアウトを編集… を開き、「初期の配置に戻す」を選んでから「完了」を押してください。",
  },
  KoKr: {
    editLayout: "패널 레이아웃 편집",
    editHint: "패널 제목을 끌어 위치를 바꾸고, 패널 사이의 구분선을 끌어 높이를 조정합니다.",
    editRestoreInitial: "초기 배치로 복원",
    editDone: "완료",
    editShowPanel: "{0} 표시",
    editGripRole: "이동할 수 있는 패널",
    editGripHelp: "Alt+위/아래 화살표로 이 패널을 같은 열 안에서 옮기고, Alt+왼쪽/오른쪽 화살표로 다른 열로 옮깁니다. Enter를 누르면 완료하고 Esc를 누르면 취소합니다.",
    editGripHelpMac: "Option+위/아래 화살표로 이 패널을 같은 열 안에서 옮기고, Option+왼쪽/오른쪽 화살표로 다른 열로 옮깁니다. Enter를 누르면 완료하고 Esc를 누르면 취소합니다.",
    editGripHelpOneColumn: "Alt+위/아래 화살표로 이 패널을 같은 열 안에서 옮깁니다. Enter를 누르면 완료하고 Esc를 누르면 취소합니다.",
    editGripHelpOneColumnMac: "Option+위/아래 화살표로 이 패널을 같은 열 안에서 옮깁니다. Enter를 누르면 완료하고 Esc를 누르면 취소합니다.",
    editMovedLeft: "{0} 위치는 이제 왼쪽 열의 {2}개 중 {1}번째입니다.",
    editMovedRight: "{0} 위치는 이제 오른쪽 열의 {2}개 중 {1}번째입니다.",
    editAtTop: "{0} 위치가 이미 이 열의 맨 위입니다.",
    editAtBottom: "{0} 위치가 이미 이 열의 맨 아래입니다.",
    editAlreadyLeft: "{0} 위치가 이미 왼쪽 열입니다.",
    editAlreadyRight: "{0} 위치가 이미 오른쪽 열입니다.",
    editOneColumn: "이 모드는 패널 열이 하나뿐이라 {0}을(를) 다른 열로 옮길 수 없습니다.",
    editNoFitLeft: "왼쪽 열에 공간이 부족해 {0}을(를) 옮기지 않았습니다. 창을 키운 뒤 다시 시도하세요.",
    editNoFitRight: "오른쪽 열에 공간이 부족해 {0}을(를) 옮기지 않았습니다. 창을 키운 뒤 다시 시도하세요.",
    editNoFitHere: "그 위치에는 {0}이(가) 들어가지 않아 옮기지 않았습니다. 창을 키운 뒤 다시 시도하세요.",
    "panel.Captured": "정보 영역",
    "panel.Winrate": "승률 그래프",
    "panel.WinrateBar": "승률 막대",
    "panel.Comment": "주석/문제수 패널",
    "panel.SubBoard": "보조바둑판",
    "panel.VariationGraph": "변화도 영역",
    "panel.CandidateList": "후보 수 목록창",
    editUnavailableNoPanels: "듀얼엔진모드에는 패널이 없어 패널 레이아웃을 편집할 수 없습니다.",
    editUnavailableClassic: "보조바둑판 크게를 켜야 클래식모드의 패널 레이아웃을 편집할 수 있습니다.",
    editUnavailableEnlarged: "보조바둑판 크게와 승률 그래프 크게를 꺼야 패널 레이아웃을 편집할 수 있습니다.",
    editUnavailableEnlargedGraph: "승률 그래프 크게를 꺼야 패널 레이아웃을 편집할 수 있습니다.",
    editUnavailablePortrait: "창이 세로로 길어 바둑판 옆에 패널을 둘 수 없습니다. 창을 넓힌 뒤 다시 시도하세요.",
    editUnavailableFit: "창이 너무 작아 패널 레이아웃이 들어가지 않습니다. 창을 키운 뒤 다시 시도하세요.",
    editExitMode: "레이아웃 모드가 바뀌어 패널 레이아웃 변경 사항을 저장하지 않았습니다.",
    editExitEnlarged: "보조바둑판 크게 또는 승률 그래프 크게가 켜져 패널 레이아웃 변경 사항을 저장하지 않았습니다.",
    editExitClassic: "보조바둑판 크게가 꺼져 패널 레이아웃 변경 사항을 저장하지 않았습니다.",
    editExitDialog: "대화 상자가 열려 패널 레이아웃 편집을 끝냈습니다. 변경 사항은 저장하지 않았습니다.",
    editExitFit: "창에 패널 레이아웃이 더 이상 들어가지 않아 변경 사항을 저장하지 않았습니다.",
    editExitChanged: "다른 작업으로 패널 레이아웃이 바뀌어 이번 편집의 변경 사항을 저장하지 않았습니다.",
    editExitLayout: "다른 레이아웃이 적용되어 이번 편집의 변경 사항을 저장하지 않았습니다.",
    arrangedFromJava: "패널 레이아웃을 저장했습니다. 초기 배치로 되돌리려면 윈도우 > 패널 > 패널 레이아웃 편집…을 열고 '초기 배치로 복원'을 선택한 뒤 '완료'를 누르세요.",
  },
  ThTh: {
    editLayout: "แก้ไขเค้าโครงแผง",
    editHint: "ลากชื่อแผงเพื่อย้ายตำแหน่ง ลากเส้นแบ่งระหว่างแผงเพื่อปรับความสูง",
    editRestoreInitial: "คืนค่าการจัดวางเริ่มต้น",
    editDone: "เสร็จสิ้น",
    editShowPanel: "แสดง{0}",
    editGripRole: "แผงที่ย้ายได้",
    editGripHelp: "กด Alt+ลูกศรขึ้นหรือลงเพื่อย้ายแผงนี้ภายในคอลัมน์ กด Alt+ลูกศรซ้ายหรือขวาเพื่อย้ายไปอีกคอลัมน์ กด Enter เพื่อเสร็จสิ้น หรือกด Esc เพื่อยกเลิก",
    editGripHelpMac: "กด Option+ลูกศรขึ้นหรือลงเพื่อย้ายแผงนี้ภายในคอลัมน์ กด Option+ลูกศรซ้ายหรือขวาเพื่อย้ายไปอีกคอลัมน์ กด Enter เพื่อเสร็จสิ้น หรือกด Esc เพื่อยกเลิก",
    editGripHelpOneColumn: "กด Alt+ลูกศรขึ้นหรือลงเพื่อย้ายแผงนี้ภายในคอลัมน์ กด Enter เพื่อเสร็จสิ้น หรือกด Esc เพื่อยกเลิก",
    editGripHelpOneColumnMac: "กด Option+ลูกศรขึ้นหรือลงเพื่อย้ายแผงนี้ภายในคอลัมน์ กด Enter เพื่อเสร็จสิ้น หรือกด Esc เพื่อยกเลิก",
    editMovedLeft: "ตอนนี้{0}อยู่ลำดับที่ {1} จาก {2} ในคอลัมน์ซ้าย",
    editMovedRight: "ตอนนี้{0}อยู่ลำดับที่ {1} จาก {2} ในคอลัมน์ขวา",
    editAtTop: "{0}อยู่บนสุดของคอลัมน์นี้แล้ว",
    editAtBottom: "{0}อยู่ล่างสุดของคอลัมน์นี้แล้ว",
    editAlreadyLeft: "{0}อยู่ในคอลัมน์ซ้ายแล้ว",
    editAlreadyRight: "{0}อยู่ในคอลัมน์ขวาแล้ว",
    editOneColumn: "โหมดนี้มีแผงเพียงคอลัมน์เดียว จึงย้าย{0}ไปคอลัมน์อื่นไม่ได้",
    editNoFitLeft: "คอลัมน์ซ้ายไม่มีที่พอสำหรับ{0} จึงไม่ได้ย้ายแผง ขยายหน้าต่างแล้วลองอีกครั้ง",
    editNoFitRight: "คอลัมน์ขวาไม่มีที่พอสำหรับ{0} จึงไม่ได้ย้ายแผง ขยายหน้าต่างแล้วลองอีกครั้ง",
    editNoFitHere: "{0}ไม่พอดีกับตำแหน่งนั้น จึงไม่ได้ย้ายแผง ขยายหน้าต่างแล้วลองอีกครั้ง",
    "panel.Captured": "แผงข้อมูล",
    "panel.Winrate": "กราฟอัตราชนะ",
    "panel.WinrateBar": "แถบอัตราชนะ",
    "panel.Comment": "แผงความคิดเห็น/ข้อผิดพลาด",
    "panel.SubBoard": "บอร์ดย่อย",
    "panel.VariationGraph": "แผงรูปแบบ",
    "panel.CandidateList": "แผงรายชื่อตาเดินแนะนำ",
    editUnavailableNoPanels: "โหมด DoubleEngine ไม่มีแผง จึงไม่มีเค้าโครงแผงให้แก้ไข",
    editUnavailableClassic: "เปิดบอร์ดย่อยขนาดใหญ่ก่อน จึงจะแก้ไขเค้าโครงแผงของโหมดคลาสสิกได้",
    editUnavailableEnlarged: "ปิดบอร์ดย่อยขนาดใหญ่และกราฟอัตราชนะขนาดใหญ่ก่อน จึงจะแก้ไขเค้าโครงแผงได้",
    editUnavailableEnlargedGraph: "ปิดกราฟอัตราชนะขนาดใหญ่ก่อน จึงจะแก้ไขเค้าโครงแผงได้",
    editUnavailablePortrait: "หน้าต่างสูงกว่ากว้าง จึงไม่มีที่วางแผงข้างกระดาน ขยายหน้าต่างให้กว้างขึ้นแล้วลองอีกครั้ง",
    editUnavailableFit: "หน้าต่างเล็กเกินไปสำหรับเค้าโครงแผง ขยายหน้าต่างแล้วลองอีกครั้ง",
    editExitMode: "โหมดเค้าโครงเปลี่ยนไปแล้ว การเปลี่ยนแปลงเค้าโครงแผงจึงไม่ได้บันทึก",
    editExitEnlarged: "เปิดบอร์ดย่อยขนาดใหญ่หรือกราฟอัตราชนะขนาดใหญ่แล้ว การเปลี่ยนแปลงเค้าโครงแผงจึงไม่ได้บันทึก",
    editExitClassic: "ปิดบอร์ดย่อยขนาดใหญ่แล้ว การเปลี่ยนแปลงเค้าโครงแผงจึงไม่ได้บันทึก",
    editExitDialog: "มีกล่องโต้ตอบเปิดขึ้น จึงจบการแก้ไขเค้าโครงแผงโดยไม่บันทึกการเปลี่ยนแปลง",
    editExitFit: "หน้าต่างไม่พอสำหรับเค้าโครงแผงแล้ว การเปลี่ยนแปลงเค้าโครงแผงจึงไม่ได้บันทึก",
    editExitChanged: "การทำงานอื่นเปลี่ยนเค้าโครงแผงไปแล้ว การเปลี่ยนแปลงจากการแก้ไขครั้งนี้จึงไม่ได้บันทึก",
    editExitLayout: "มีการใช้เค้าโครงอื่นแล้ว การเปลี่ยนแปลงจากการแก้ไขครั้งนี้จึงไม่ได้บันทึก",
    arrangedFromJava: "บันทึกเค้าโครงแผงแล้ว หากต้องการกลับไปใช้การจัดวางเริ่มต้น ให้เปิด หน้าต่าง > แผง > แก้ไขเค้าโครงแผง… เลือก \"คืนค่าการจัดวางเริ่มต้น\" แล้วกด \"เสร็จสิ้น\"",
  },
});

/** The panels `format` arranges, in the order its own layout lists them (none in 双引擎). */
const panelsOf = (format: Format): readonly ArrangeablePanel[] => formatDocks(format)?.panels ?? [];

/** The panels with a 窗口 > 面板 switch of their own; the 胜率条 has the graph's in 经典 and 对局信息's
 *  in 思考 / 四方图. */
type Switched = Exclude<ArrangeablePanel, "WinrateBar">;
const switched = (format: Format, panel: ArrangeablePanel): Switched =>
  panel !== "WinrateBar" ? panel : format === "Classic" ? "Winrate" : "Captured";

/** Each switch's flag in the layout request, in the layout definition (the saved 窗口 > 面板
 *  choice) and its 窗口 > 面板 toggle (TogglePanel). */
const SWITCH: Record<Switched, { flag: keyof LayoutRequest; saved: keyof LayoutPanels; toggle: WorkbenchPanel }> = {
  Captured: { flag: "showCaptured", saved: "captured", toggle: "Captured" },
  Winrate: { flag: "showWinrateGraph", saved: "winrate_graph", toggle: "WinrateGraph" },
  Comment: { flag: "showComment", saved: "comment", toggle: "Comment" },
  SubBoard: { flag: "showSubBoard", saved: "sub_board", toggle: "SubBoard" },
  VariationGraph: { flag: "showVariationGraph", saved: "variation_graph", toggle: "VariationGraph" },
  CandidateList: { flag: "showListPane", saved: "list", toggle: "ListPane" },
};

/** The workbench panel that tells whether each one is drawn (Panels.shown). */
const DRAWN: Record<ArrangeablePanel, PanelId> = {
  Captured: "captured",
  Winrate: "graph",
  WinrateBar: "stat",
  Comment: "comment",
  SubBoard: "sub",
  VariationGraph: "tree",
  CandidateList: "table",
};

/** The menu item's reason when edit mode cannot start: one per fallback, worded for the format
 *  (双引擎 has no panels, 经典 arranges only with its large sub board, 思考 and 四方图 fall back for
 *  放大胜率图 only). */
function unavailableKey(format: Format, why: ArrangementFallback): string {
  switch (why) {
    case "mode": return format === "Classic" ? "editUnavailableClassic" : "editUnavailableNoPanels";
    case "enlarged": return format === "Thinking" || format === "FourSub" ? "editUnavailableEnlargedGraph" : "editUnavailableEnlarged";
    case "portrait": return "editUnavailablePortrait";
    case "fit": return "editUnavailableFit";
  }
}

/** Why a session ended by itself: another layout applied, its format no longer arranges panels
 *  (a dialog's draft), an enlarged view took over, 经典's large sub board was turned off, the
 *  committed arrangement changed outside it (restoring the panel sizes, an import), a modal dialog
 *  opened, or the window no longer fits. */
type ExitReason = "layout" | "mode" | "enlarged" | "classic" | "changed" | "dialog" | "fit";
const EXIT: Record<ExitReason, string> = {
  layout: "editExitLayout",
  mode: "editExitMode",
  enlarged: "editExitEnlarged",
  classic: "editExitClassic",
  changed: "editExitChanged",
  dialog: "editExitDialog",
  fit: "editExitFit",
};
/** How long the notice of an automatic exit shows. */
const EXIT_NOTICE_SECONDS = 5;
/** How long the notice shows after a divider drag in the Java layout saved a panel layout: its
 *  sentence carries a three-step way back. */
const ARRANGED_NOTICE_SECONDS = 8;

export function panelName(panel: ArrangeablePanel): string {
  return product(`panel.${panel}`);
}

const union = (a: Rect, b: Rect): Rect => {
  if (a.w <= 0 || a.h <= 0) return b;
  if (b.w <= 0 || b.h <= 0) return a;
  const x = Math.min(a.x, b.x);
  const y = Math.min(a.y, b.y);
  return { x, y, w: Math.max(a.x + a.w, b.x + b.w) - x, h: Math.max(a.y + a.h, b.y + b.h) - y };
};

/** A panel's rectangle in a layout (the sub board's as the layout gives it). */
function slot(p: Panels, panel: ArrangeablePanel): Rect {
  switch (panel) {
    case "Captured": return p.captured;
    case "Winrate": return union(p.stat, p.graph);
    case "WinrateBar": return p.stat;
    case "Comment": return p.comment;
    case "SubBoard": return p.sub;
    case "VariationGraph": return p.tree;
    case "CandidateList": return p.table;
  }
}

const same = (a: PanelArrangement | null | undefined, b: PanelArrangement | null | undefined) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

// ------------------------------------------------------------------ the arrangement from Java

/** The format laid out as it is: the Java layout of 默认 and 精简, the format's own elsewhere. */
const ownLayout = (width: number, height: number, r: LayoutRequest, format: Format): Panels =>
  workbenchGeometry({ width, height, request: r, format, arrangement: null, dualStrip: 0 }).own;

/** The request with `panel` shown where the format's own layout draws it: its switch on, and in
 *  思考 / 四方图 the comment in the list's place (those layouts show it only without the list). */
function withShown(format: Format, r: LayoutRequest, panel: ArrangeablePanel): LayoutRequest {
  const shown = { ...r, [SWITCH[switched(format, panel)].flag]: true };
  return panel === "Comment" && (format === "Thinking" || format === "FourSub") ? { ...shown, showListPane: false } : shown;
}

/** The 停靠栏 a panel of the format's own layout `p` is in: 默认 and 精简 by the board's side, the
 *  浮动棋盘 by Java's two groups (the right one takes the whole width without the left one). */
function sideIn(format: Format, p: Panels, panel: ArrangeablePanel, rect: Rect): Side {
  const { sides } = formatDocks(format)!;
  if (sides.length === 1) return sides[0];
  if (format === "FloatBoard") return panel === "Captured" || panel === "Winrate" || panel === "Comment" ? "left" : "right";
  return rect.x < p.board.x ? "left" : "right";
}

/** Whether the format's own layout `own` draws every panel an arrangement would show: not 思考 /
 *  四方图's comment beside the list, which only an arrangement shows. */
function drawsAll(own: Panels, r: LayoutRequest, format: Format): boolean {
  return panelsOf(format).every((p) => !arrangedShown(format, r, p) || own.shown[DRAWN[p]]);
}

/** The arrangement the format's own layout shows at this size: each panel's 停靠栏 and order where
 *  it is, a hidden one where it would go once shown, and each weight its height in pixels, the sub
 *  board's being its section (down to the next panel below it, or its column's foot). With these
 *  weights arrangedLayout puts every panel where the format's own layout has it, as long as that
 *  layout leaves no gap in a column (a hidden 信息面板 or 胜率图 keeps its room in Java, and a sub
 *  board narrower than its section leaves the rest of the section empty). 双引擎 has none. */
export function initialArrangement(width: number, height: number, r: LayoutRequest, mode: Format): PanelArrangement {
  const panels = panelsOf(mode);
  const now = ownLayout(width, height, r, mode);
  const placed = panels.map((panel, order) => {
    const p = now.shown[DRAWN[panel]] ? now : ownLayout(width, height, withShown(mode, r, panel), mode);
    const rect = slot(p, panel);
    const side = sideIn(mode, p, panel, rect);
    let h = rect.h;
    if (panel === "SubBoard") {
      const below = panels.filter((q) => q !== panel && p.shown[DRAWN[q]])
        .map((q) => ({ q, at: slot(p, q) }))
        .filter(({ q, at }) => at.h > 0 && sideIn(mode, p, q, at) === side && at.y >= rect.y + rect.h)
        .map(({ at }) => at.y);
      h = Math.min(side === "left" ? p.ponderingY : height, ...below) - rect.y;
    }
    return { side, y: rect.y, order, entry: { panel, weight: Math.max(1, h) } };
  });
  const column = (side: Side): ArrangedPanel[] =>
    placed.filter((p) => p.side === side).sort((a, b) => a.y - b.y || a.order - b.order).map((p) => p.entry);
  return { left: column("left"), right: column("right") };
}

// ------------------------------------------------------------------ the session

interface Session {
  /** The committed arrangement when the session began. */
  base: PanelArrangement | null;
  /** The layout the session edits and its format. */
  layout: string;
  mode: Format;
  /** The arrangement edited; null shows the format as it is (恢复初始排列). */
  draft: PanelArrangement | null;
  /** Nothing changed yet. Without a committed arrangement the workbench then shows the format as
   *  it is, and the draft is the arrangement it gives at the current size (initialArrangement),
   *  so it follows a resize or a panel shown from the edit bar, and 完成 commits nothing. */
  pristine: boolean;
}
let session: Session | null = null;
/** 完成's arrangement, laid out until a published view carries it. */
let sent: { value: PanelArrangement | null } | null = null;
/** What 完成 or 取消 goes back to (布局设置's 在工作台上编辑); a session that ends by itself drops it. */
let returnTo: (() => void) | null = null;

/** The arrangement laid out outside a session: 完成's until a published view carries it, else the
 *  current layout's (布局设置's draft of the selected layout while that dialog previews it). */
function committedArrangement(v: WorkbenchView): PanelArrangement | null {
  return sent ? sent.value : presentation(v).arrangement;
}

/** The layout laid out: the current one, and the format shown (a dialog's draft's while open). */
function layoutOf(v: WorkbenchView): { layout: string; mode: Format } {
  return { layout: JSON.stringify(v.settings.layouts.current), mode: presentation(v).format };
}

/** Why the session `s` no longer edits what is laid out: another layout applied, another format
 *  shown, or a committed arrangement changed by something other than this session (only 完成
 *  commits its draft). */
function superseded(s: Session, v: WorkbenchView): ExitReason | null {
  const now = layoutOf(v);
  if (now.layout !== s.layout) return "layout";
  if (now.mode !== s.mode) return "mode";
  return same(committedArrangement(v), s.base) ? null : "changed";
}

let repaint: () => void = () => {};
/** The grip the keyboard goes to once the overlay is placed next: the first one on entering, a
 *  panel's own once the edit bar's tag chosen by keyboard has shown it. */
let focusNext: ArrangeablePanel | "first" | null = null;

/** What runs once a published view carries 完成's arrangement (布局设置 opened again on it). */
let afterSent: (() => void) | null = null;
registerViewHandler((v) => {
  if (!sent || !same(definition(v).arrangement, sent.value)) return;
  sent = null;
  const then = afterSent;
  afterSent = null;
  then?.();
});

/** Whether 布局编辑模式 is on. */
export function editing(): boolean {
  return session !== null;
}

/** What the last layout in edit mode was made of: the size, the request, the arrangement laid out
 *  (null: the format as it is) and the drawn panels, cards and 停靠栏. */
interface Frame {
  W: number;
  H: number;
  request: LayoutRequest;
  mode: Format;
  arrangement: PanelArrangement | null;
  panels: Panels;
  cards: Rect[];
  columns: Partial<Record<Side, Rect>>;
  /** The format's own panel rectangles at this size (as drawn, in their cards). */
  java: Record<"captured" | "stat" | "graph" | "comment" | "tree" | "table" | "sub", Rect>;
}
let frame: Frame | null = null;

/** What editUnavailable answered last, and for which inputs: measuring the hidden edit bar forces
 *  a layout, and the workbench asks on every frame without an arrangement. */
let unavailableFor: { key: string; value: ArrangementFallback | null } | null = null;

/** Why edit mode cannot start now (null when it can): the arrangement, or the one the Java layout
 *  gives, does not apply or does not fit the workbench the edit bar would leave. Remembered for
 *  the same window size, layout request, mode, committed arrangement and what sets the edit bar's
 *  height (the hidden panels' tags, the language, the font size and the appearance). */
export function editUnavailable(): ArrangementFallback | null {
  const v = state.view;
  const main = document.getElementById("main");
  if (!v || !main || session) return null;
  const r = layoutRequest(v);
  const W = main.clientWidth;
  const committed = committedArrangement(v);
  const mode = presentation(v).format;
  const key = JSON.stringify([W, main.clientHeight, r, mode, committed, definition(v).panels, language(), frameMetrics().frameFontSize, appearanceRevision()]);
  if (unavailableFor?.key === key) return unavailableFor.value;
  const H = editRoom(main.clientHeight);
  const value = arrangedLayout(W, H, r, mode, committed ?? initialArrangement(W, H, r, mode)).fallback;
  unavailableFor = { key, value };
  return value;
}

/** The workbench height of `H` the edit bar leaves (all of it while the bar shows). */
function editRoom(H: number): number {
  return H - barHeight();
}

/** A divider move outside edit mode, kept where its result still fits the workbench the edit bar
 *  would leave (editUnavailable's fit), so a drag alone never makes 编辑面板布局… unavailable; a
 *  start `a` that does not fit there already is limited by the minimum heights only. The bar is
 *  measured once per drag. */
function editable(W: number, H: number, r: LayoutRequest, mode: Format, a: PanelArrangement, move: DividerOwner["move"]): DividerOwner["move"] {
  let room: number | null = null;
  const fits = (b: PanelArrangement, h: number) => arrangedLayout(W, h, r, mode, b).fallback === null;
  return (upper, y, from) => {
    const next = move(upper, y, from);
    if (!next) return next;
    const h = (room ??= editRoom(H));
    if (fits(next, h) || !fits(a, h)) return next;
    // The furthest height towards `y` whose result still fits.
    let ok = from;
    let bad = y;
    while (Math.abs(bad - ok) > 0.25) {
      const mid = (ok + bad) / 2;
      const m = move(upper, mid, from);
      if (!m || fits(m, h)) ok = mid;
      else bad = mid;
    }
    return move(upper, ok, from);
  };
}

/** 窗口 > 面板 > 编辑面板布局…: opens the session with the committed arrangement as its draft.
 *  `then` runs once 完成 has committed or 取消 has dropped the session; it does not run when the
 *  session ends by itself or does not start. Whether the session started. */
export function enterEdit(then: (() => void) | null = null): boolean {
  const v = state.view;
  if (!v || session || editUnavailable()) return false;
  const committed = committedArrangement(v);
  session = { base: committed, ...layoutOf(v), draft: committed, pristine: true };
  returnTo = then;
  focusNext = "first";
  syncTags();
  // The grips' description names Alt+←/→ only where there is another 停靠栏 to move to.
  const oneColumn = formatDocks(session.mode)!.sides.length === 1;
  $(GRIP_HELP_ID).textContent = product(`${oneColumn ? "editGripHelpOneColumn" : "editGripHelp"}${os === "mac" ? "Mac" : ""}`);
  editBar().hidden = false;
  repaint();
  return true;
}

/** Ends the session, its held panel or divider drag included, without committing anything. */
function end(): void {
  session = null;
  focusNext = null;
  showing.clear();
  if (live) live.textContent = "";
  frame = null;
  cancelPanelDrag();
  // A held divider drag (panels.ts) ends uncommitted once no dividers are placed; the next layout
  // places the zones again.
  placeHandles(null, null, null);
  editBar().hidden = true;
  hideOverlay();
  repaint();
}

/** 完成: commits the draft with one SetPanelArrangement, none when it equals the arrangement the
 *  session began with. A session another layout mode or arrangement took over ends unsaved. */
export async function finishEdit(): Promise<void> {
  const s = session;
  const v = state.view;
  if (!s || !v) return;
  const why = superseded(s, v);
  if (why) return exitEdit(why);
  const next = s.draft;
  const back = returnTo;
  returnTo = null;
  end();
  if (!same(next, s.base)) {
    sent = { value: next };
    const result = await run({ type: "SetPanelArrangement", arrangement: next });
    if (!result || result.type === "Refused") sent = null;
    repaint();
  }
  if (sent && back) afterSent = back;
  else back?.();
}

/** 取消: drops every change of the session. */
export function cancelEdit(): void {
  if (!session) return;
  const back = returnTo;
  returnTo = null;
  end();
  back?.();
}

/** 恢复初始排列: the draft becomes "no arrangement" (the format as it is), previewed at once; 完成
 *  then commits that. */
export function restoreInitial(): void {
  if (!session) return;
  session.draft = null;
  session.pristine = false;
  repaint();
}

/** The edit bar's 另存为新布局… is asking for a name: that dialog does not end the session. */
let savingAs = false;

/** 另存为新布局…: the current layout's definition with the draft's arrangement (the format as it is
 *  while nothing changed without a committed one) becomes a new custom layout; the current layout
 *  and the session stay, a draft with no change too. */
async function saveDraftAs(): Promise<void> {
  if (!session || savingAs) return;
  savingAs = true;
  try {
    await saveLayoutAs(false, () => {
      const v = state.view;
      return session && v ? { ...v.settings.layouts.definition, arrangement: session.draft } : null;
    });
  } finally {
    savingAs = false;
  }
}

function exitEdit(reason: ExitReason): void {
  if (!session) return;
  returnTo = null;
  end();
  timedMessage(product(EXIT[reason]), EXIT_NOTICE_SECONDS);
}

/** The arrangement `next` becomes the draft. */
function setDraft(next: PanelArrangement): void {
  if (!session) return;
  session.draft = next;
  session.pristine = false;
  repaint();
}

/** The arrangement edit moves start from: the draft, or for the format as it is the arrangement it
 *  gives at the size laid out. */
function editBase(f: Frame): PanelArrangement {
  return f.arrangement ?? initialArrangement(f.W, f.H, f.request, f.mode);
}

/** `a` with `panel` moved into `side` before its `k`-th shown panel (other than `panel`; `k` past
 *  the last one puts it after that one), keeping its weight; null when that is where it already is
 *  or the result does not fit this size. Callable without a pointer. */
function moved(f: Frame, a: PanelArrangement, panel: ArrangeablePanel, side: Side, k: number): PanelArrangement | null {
  const entry = [...a.left, ...a.right].find((e) => e.panel === panel);
  if (!entry) return null;
  const shown = (e: ArrangedPanel) => e.panel !== panel && arrangedShown(f.mode, f.request, e.panel);
  const list = a[side].filter((e) => e.panel !== panel);
  const others = list.filter(shown);
  const at = k < others.length ? list.indexOf(others[Math.max(0, k)]) : others.length ? list.indexOf(others[others.length - 1]) + 1 : list.length;
  const column = [...list.slice(0, at), entry, ...list.slice(at)];
  const next = {
    left: side === "left" ? column : a.left.filter((e) => e.panel !== panel),
    right: side === "right" ? column : a.right.filter((e) => e.panel !== panel),
  };
  if (same(next, a)) return null;
  return arrangedLayout(f.W, f.H, f.request, f.mode, next).panels ? next : null;
}

/** Moves `panel` in the draft to `side`, before its `k`-th shown panel other than itself; false
 *  (nothing changes) outside edit mode, where it already is, or where the draft would not fit. */
export function movePanel(panel: ArrangeablePanel, side: Side, k: number): boolean {
  const f = frame;
  if (!session || !f) return false;
  const next = moved(f, editBase(f), panel, side, k);
  if (next) setDraft(next);
  return next !== null;
}

// ------------------------------------------------------------------ layout hooks

/** The arrangement the workbench lays out: in edit mode the draft (the arrangement of the format
 *  as it is while nothing changed without a committed one; null for the format as it is), else the
 *  committed one or 完成's until the view carries it. `java`: the workbench shows the format as it
 *  is with that arrangement's dividers (javaPreview), as nothing changed yet without a committed
 *  one. Ends the session first when another layout or format, an enlarged view, 经典 without its
 *  large sub board or another committed arrangement takes over or the draft no longer fits;
 *  `exited` then asks for another layout. A size change in edit mode cancels a held drag. */
export function editArrangement(v: WorkbenchView, W: number, H: number, r: LayoutRequest, mode: Format): { arrangement: PanelArrangement | null; java: boolean; exited: boolean } {
  const committed = committedArrangement(v);
  const s = session;
  if (!s) return { arrangement: committed, java: false, exited: false };
  // A panel the format itself leaves out (思考 / 四方图's comment beside the list) shows in the
  // arrangement, so the session then edits that arrangement from the start and 完成 keeps it.
  if (s.pristine && !s.base && !drawsAll(ownLayout(W, H, r, mode), r, mode)) {
    s.draft = initialArrangement(W, H, r, mode);
    s.pristine = false;
  }
  const java = s.pristine && !s.base;
  const draft = java ? initialArrangement(W, H, r, mode) : s.draft;
  const fallback = arrangedLayout(W, H, r, mode, draft ?? initialArrangement(W, H, r, mode)).fallback;
  const reason: ExitReason | null = superseded(s, v)
    ?? (fallback === "mode" ? (mode === "Classic" ? "classic" : "mode")
      : fallback === "enlarged" ? "enlarged"
      : fallback === "portrait" || (fallback === "fit" && draft) ? "fit" : null);
  if (reason) {
    exitEdit(reason);
    return { arrangement: committed, java: false, exited: true };
  }
  if (frame && (frame.W !== W || frame.H !== H)) {
    cancelPanelDrag();
    placeHandles(null, null, null);
  }
  return { arrangement: draft, java, exited: false };
}

/** The dividers of the arrangement the format's own layout gives (laid out as `arranged`) on that
 *  layout `java`: each at its lower panel's top there, which is the hairline between the two
 *  panels, or where the format leaves room between them (a hidden 信息面板 or 胜率图, a sub board
 *  narrower than its section) the lower panel's own top. */
function javaEdges(java: Panels, arranged: Panels): ArrangementDivider[] {
  return (arranged.arranged?.dividers ?? []).map((d) => {
    const y = slot(java, d.lower).y;
    return { ...d, y, zone: { ...d.zone, y: y - d.zone.h / 2 } };
  });
}

/** The format's own layout `java` drawn as `drawn` (in its cards) while edit mode has changed
 *  nothing without a committed arrangement: every panel where the format has it, a hidden 信息面板
 *  or 胜率图 keeping its room, with the dividers of the arrangement it gives (laid out as
 *  `arranged`) on its panels' edges. The first drag of one lays the arrangement out. */
export function javaPreview(java: Panels, drawn: Panels, arranged: Panels): Panels {
  return { ...drawn, arranged: { dividers: javaEdges(java, arranged) } };
}

/** A divider drag's move from the arrangement `a` laid out at this size while the format's own
 *  layout may still show: no change (null) while the pointer is at the height it pressed the
 *  divider at (moved sideways, or away and back: the divider is drawn at the own layout's edge,
 *  not where `a` has it) or while the move leaves the weights as they were (against a limit the
 *  divider already stands at), so the layout shown stays as it is. */
function previewMove(W: number, H: number, r: LayoutRequest, mode: Format, a: PanelArrangement): DividerOwner["move"] {
  return (upper, y, from) => {
    if (Math.abs(y - from) < 0.5) return null;
    const next = moveDivider(W, H, r, mode, a, upper, y);
    return same(next, a) ? null : next;
  };
}

/** Who a divider drag of the arrangement `a` laid out at this size works for: in edit mode the
 *  release becomes the draft and a move is previewMove's; otherwise the release is committed (one
 *  SetPanelArrangement). */
export function dividerOwner(W: number, H: number, r: LayoutRequest, mode: Format, a: PanelArrangement): DividerOwner {
  if (!session) return { move: editable(W, H, r, mode, a, (upper, y) => moveDivider(W, H, r, mode, a, upper, y)), release: commitArrangement };
  return {
    move: previewMove(W, H, r, mode, a),
    release: async (next) => {
      setDraft(next);
      return false;
    },
  };
}

/** 版式原样下补齐的分隔线: outside edit mode, without a committed arrangement and while edit mode
 *  could start, the dividers of the arrangement the format's own layout `java` gives at this size,
 *  but for the edges a Java zone works (默认's above the comment and between the variation tree
 *  and the list), on its edges as in javaPreview; null when there is none. Their drag starts from
 *  that arrangement and changes nothing until a height does (previewMove); a changed release
 *  commits it (one SetPanelArrangement) and the notice says how to get the format as it is back. */
export function javaLayoutDividers(v: WorkbenchView, W: number, H: number, r: LayoutRequest, mode: Format, java: Panels): { dividers: ArrangementDivider[]; owner: DividerOwner } | null {
  if (session || committedArrangement(v) || editUnavailable() !== null || !drawsAll(java, r, mode)) return null;
  const a = initialArrangement(W, H, r, mode);
  const laid = arrangedLayout(W, H, r, mode, a).panels;
  if (!laid) return null;
  const zones = java.handles;
  const dividers = javaEdges(java, laid).filter((d) => !(zones?.commentTop && d.lower === "Comment") && !(zones?.variationList && d.upper === "VariationGraph" && d.lower === "CandidateList"));
  if (!dividers.length) return null;
  return {
    dividers,
    owner: {
      move: editable(W, H, r, mode, a, previewMove(W, H, r, mode, a)),
      release: async (next) => {
        const committed = await commitArrangement(next);
        if (committed) timedMessage(product("arrangedFromJava"), ARRANGED_NOTICE_SECONDS);
        return committed;
      },
    },
  };
}

/** A divider's two panels share their heights as evenly as they fit (double-click in edit mode). */
function equalize(name: string): void {
  const f = frame;
  const a = f?.arrangement;
  if (!session || !f || !a) return;
  const divider = f.panels.arranged?.dividers.find((d) => d.name === name);
  if (!divider) return;
  const next = equalizeDivider(f.W, f.H, f.request, f.mode, a, divider.upper);
  if (!same(next, a)) setDraft(next);
}

// ------------------------------------------------------------------ the edit bar

let bar: HTMLElement | null = null;
/** The hidden panels' tags: one capsule, or one per line where they do not fit on one (fitTags). */
let tags: HTMLElement | null = null;
let tagsFor = "";
let tagsFit = "";
/** The panels a tag has asked to show, with their saved switch, until a published view shows them
 *  (or the request fails): TogglePanel flips, so a second activation in between would hide the
 *  panel again. */
const showing = new Map<ArrangeablePanel, keyof LayoutPanels>();

registerViewHandler((v) => {
  for (const [panel, saved] of showing) if (definition(v).panels[saved]) showing.delete(panel);
});

function pill(name: string, text: string, run: () => void): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  // The name is a class as well, so the focus report tells the controls apart.
  b.className = `tb-pill ${name}`;
  b.dataset.name = name;
  b.textContent = text;
  // As in the toolbars, a click does not take the keyboard from the workbench.
  b.addEventListener("mousedown", (e) => e.preventDefault());
  b.addEventListener("click", run);
  return b;
}

function capsule(...items: HTMLElement[]): HTMLElement {
  const cap = document.createElement("span");
  cap.className = "tb-cap";
  cap.append(...items);
  return cap;
}

/** The row above the workbench: what to do, a tag per hidden panel, then 恢复初始排列,
 *  另存为新布局…, 取消 and 完成. Built hidden on first use. */
function editBar(): HTMLElement {
  if (bar) return bar;
  bar = document.createElement("div");
  bar.className = "edit-bar";
  bar.dataset.name = "edit-bar";
  bar.setAttribute("role", "group");
  bar.setAttribute("aria-label", product("editLayout"));
  bar.hidden = true;
  const hint = document.createElement("span");
  hint.className = "edit-bar-hint";
  hint.dataset.name = "edit-bar-hint";
  hint.textContent = product("editHint");
  tags = document.createElement("span");
  tags.className = "edit-bar-tags";
  const actions = document.createElement("span");
  actions.className = "edit-bar-actions";
  actions.append(
    capsule(pill("edit-bar-restore-initial", product("editRestoreInitial"), restoreInitial)),
    capsule(pill("edit-bar-save-as", t("Menu.saveLayoutAs"), () => void saveDraftAs())),
    capsule(pill("edit-bar-cancel", product("cancel"), cancelEdit), pill("edit-bar-done", product("editDone"), () => void finishEdit())),
  );
  // The grips' description (worded for the format on entering), and the live region that says
  // where a keyboard move put a panel or why it did not move.
  const help = document.createElement("span");
  help.id = GRIP_HELP_ID;
  help.hidden = true;
  live = document.createElement("div");
  live.className = "edit-bar-live";
  live.dataset.name = "edit-bar-live";
  live.setAttribute("role", "status");
  live.setAttribute("aria-live", "polite");
  bar.append(hint, tags, actions, help, live);
  // Its buttons keep their own Enter and Space, ahead of the workbench's shortcuts.
  bar.addEventListener("keydown", (e) => {
    const el = e.target as HTMLElement;
    if (!(el instanceof HTMLButtonElement) || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || (e.key !== "Enter" && e.key !== " ")) return;
    e.stopPropagation();
    e.preventDefault();
    el.click();
  });
  document.getElementById("main")!.before(bar);
  return bar;
}

/** One tag per 窗口 > 面板 switch of the format's panels the user has turned off (its saved flag
 *  off; a panel an AI 陪练 game hides for the game has none), named as that menu item's panel:
 *  choosing it is choosing the panel in 窗口 > 面板, which shows it. */
function syncTags(): void {
  editBar();
  const v = state.view;
  if (!v) return;
  const saved = definition(v).panels;
  const format = presentation(v).format;
  const panels = panelsOf(format);
  const hidden = [...new Set(panels.map((p) => switched(format, p)))].filter((s) => !saved[SWITCH[s].saved]);
  const key = `${format}:${hidden.join(",")}`;
  if (key === tagsFor) return;
  tagsFor = key;
  tagsFit = "";
  tags!.replaceChildren(capsule(...hidden.map((s) => {
    // The grip the keyboard goes to once the panel shows.
    const panel = panels.find((p) => switched(format, p) === s)!;
    const b = pill(`edit-bar-show-${s}`, "", () => {
      // Only ever shows it: a tag left from a view the panel was shown in, or one chosen again
      // before the view showing it arrives (a double click, Enter twice), does nothing.
      if (showing.has(panel) || !state.view || definition(state.view).panels[SWITCH[s].saved]) return;
      showing.set(panel, SWITCH[s].saved);
      if (document.activeElement === b) focusNext = panel;
      void run({ type: "TogglePanel", panel: SWITCH[s].toggle }).then((r) => {
        if (!r || r.type === "Refused") showing.delete(panel);
      });
    });
    const name = document.createElement("span");
    name.textContent = panelName(s);
    b.append(icon("plus"), name);
    b.setAttribute("aria-label", product("editShowPanel", panelName(s)));
    b.title = b.getAttribute("aria-label")!;
    return b;
  })));
  tags!.hidden = hidden.length === 0;
}

/** Puts the tags in one capsule while they fit on a line of the bar, else in one capsule per line,
 *  filled in order (DESIGN.md 编辑栏), so every tag shows whole at any width and font size; a tag
 *  wider than the bar by itself wraps its name. The keyboard stays on a tag it was on. */
function fitTags(): void {
  const b = editBar();
  const t = tags!;
  const buttons = [...t.querySelectorAll<HTMLButtonElement>("button")];
  if (!buttons.length) return;
  const style = getComputedStyle(b);
  const room = b.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
  const key = `${tagsFor}:${room}:${style.font}`;
  if (key === tagsFit) return;
  tagsFit = key;
  // Each tag's one-line width, as a tag sharing a line would show it.
  t.classList.add("measuring");
  const widths = buttons.map((button) => button.getBoundingClientRect().width);
  t.classList.remove("measuring");
  // Segments overlap by their 1px dividing line (.tb-cap > .tb-pill + *).
  const lines: HTMLButtonElement[][] = [];
  let used = Infinity;
  for (const [k, button] of buttons.entries()) {
    const w = widths[k] - 1;
    if (used + w > room + 1) {
      lines.push([]);
      used = 1;
    }
    lines[lines.length - 1].push(button);
    used += w;
  }
  const now = [...t.children].map((cap) => cap.childElementCount).join(",");
  if (lines.map((line) => line.length).join(",") === now) return;
  const focused = document.activeElement;
  t.replaceChildren(...lines.map((line) => capsule(...line)));
  if (focused instanceof HTMLButtonElement && buttons.includes(focused)) focused.focus({ preventScroll: true });
}

/** The edit bar's height at the window's width while it is hidden (the room edit mode would take
 *  from the workbench); 0 while it shows, being already outside the workbench. */
function barHeight(): number {
  const b = editBar();
  if (!b.hidden) return 0;
  syncTags();
  b.classList.add("measuring");
  b.hidden = false;
  fitTags();
  const h = b.offsetHeight;
  b.hidden = true;
  b.classList.remove("measuring");
  return h;
}

// ------------------------------------------------------------------ the overlay

const $ = (id: string) => document.getElementById(id) as HTMLElement;

let layer: HTMLElement | null = null;
const outlines = new Map<ArrangeablePanel, HTMLElement>();
const grips = new Map<ArrangeablePanel, HTMLButtonElement>();
const drops = new Map<Side, HTMLElement>();
let insertLine: HTMLElement | null = null;
let ghost: HTMLElement | null = null;

function place(el: HTMLElement, r: Rect): void {
  Object.assign(el.style, { left: `${r.x}px`, top: `${r.y}px`, width: `${r.w}px`, height: `${r.h}px` });
}

function show(el: HTMLElement | null | undefined, shown: boolean): void {
  if (!el) return;
  const display = shown ? "" : "none";
  if (el.style.display !== display) el.style.display = display;
}

function overlayElement(cls: string, name: string): HTMLElement {
  const el = document.createElement("div");
  el.className = cls;
  el.dataset.name = name;
  $("main").append(el);
  return el;
}

/** The pane over the workbench that takes the pointer from the board and the panels: no move is
 *  played, the variation tree does not scroll, no list row or comment text is picked. */
function editLayer(): HTMLElement {
  if (layer) return layer;
  layer = overlayElement("edit-layer", "panel-edit-layer");
  for (const type of ["mousedown", "contextmenu", "dblclick"]) layer.addEventListener(type, (e) => e.preventDefault());
  layer.addEventListener("wheel", (e) => {
    e.preventDefault();
    e.stopPropagation();
  }, { passive: false });
  return layer;
}

function grip(panel: ArrangeablePanel): HTMLButtonElement {
  let b = grips.get(panel);
  if (b) return b;
  b = document.createElement("button");
  b.type = "button";
  b.className = "panel-grip";
  b.dataset.name = `panel-grip-${panel}`;
  b.setAttribute("aria-roledescription", product("editGripRole"));
  b.setAttribute("aria-describedby", GRIP_HELP_ID);
  const name = document.createElement("span");
  name.textContent = panelName(panel);
  b.append(icon("move"), name);
  b.title = name.textContent;
  b.addEventListener("mousedown", (e) => e.preventDefault());
  b.addEventListener("pointerdown", (e) => pressGrip(panel, b!, e));
  b.addEventListener("pointermove", (e) => moveGrip(e));
  b.addEventListener("pointerup", (e) => {
    if (panelDrag?.pointer === e.pointerId) dropPanel();
  });
  b.addEventListener("pointercancel", cancelPanelDrag);
  b.addEventListener("lostpointercapture", () => {
    if (panelDrag?.grip === b) cancelPanelDrag();
  });
  grips.set(panel, b);
  $("main").append(b);
  return b;
}

function hideOverlay(): void {
  show(layer, false);
  for (const el of [...outlines.values(), ...grips.values(), ...drops.values()]) show(el, false);
  show(insertLine, false);
  show(ghost, false);
}

/** Each shown panel of the layout `f` drew, with its rectangle as drawn (the sub board's section in
 *  its card) and the 停靠栏 the edited arrangement has it in, left column first, each top to
 *  bottom: the grips' order. */
function shownPanels(f: Frame): { panel: ArrangeablePanel; side: Side; rect: Rect }[] {
  const { panels: P, cards } = f;
  const left = new Set(editBase(f).left.map((e) => e.panel));
  const out = panelsOf(f.mode).flatMap((panel) => {
    let rect = slot(P, panel);
    if (!P.shown[DRAWN[panel]] || rect.w <= 0 || rect.h <= 0) return [];
    if (panel === "SubBoard") {
      const cx = rect.x + rect.w / 2;
      const cy = rect.y + rect.h / 2;
      const card = cards.find((c) => cx >= c.x && cx <= c.x + c.w && cy >= c.y && cy <= c.y + c.h);
      if (card) {
        const top = Math.max(card.y, rect.y - SUB_CLEAR);
        rect = { x: card.x, y: top, w: card.w, h: Math.min(card.y + card.h, rect.y + rect.h + SUB_CLEAR) - top };
      }
    }
    return [{ panel, side: (left.has(panel) ? "left" : "right") as Side, rect }];
  });
  return out.sort((a, b) => (a.side === b.side ? a.rect.y - b.rect.y : a.side === "left" ? -1 : 1));
}

/** Puts the edit overlay over the layout just drawn: the pointer pane, each shown panel's outline
 *  and grip, a dashed drop zone on an empty 停靠栏, and the edit bar's tags. Outside edit mode
 *  nothing shows. A held panel drag ends when the layout under it changed. */
export function placeEdit(P: Panels, cards: Rect[], W: number, H: number, r: LayoutRequest, mode: Format, arrangement: PanelArrangement | null): void {
  if (!session) return;
  const java = cardLayout(ownLayout(W, H, r, mode), H).panels;
  const next: Frame = {
    W,
    H,
    request: r,
    mode,
    arrangement,
    panels: P,
    cards,
    columns: dockRects(W, H, r, mode) ?? {},
    java: { captured: java.captured, stat: java.stat, graph: java.graph, comment: java.comment, tree: java.tree, table: java.table, sub: java.sub },
  };
  if (panelDrag && frame && JSON.stringify([frame.W, frame.H, frame.arrangement, frame.request]) !== JSON.stringify([W, H, arrangement, r])) cancelPanelDrag();
  frame = next;
  syncTags();
  fitTags();
  show(editLayer(), true);
  const shown = shownPanels(next);
  const visible = new Set(shown.map((s) => s.panel));
  for (const [panel, outline] of outlines) if (!visible.has(panel)) show(outline, false);
  for (const [panel, g] of grips) if (!visible.has(panel)) show(g, false);
  const focused = document.activeElement;
  let previous: Element | null = null;
  // A grip taller than its panel (a narrow column, a large interface font) pushes the next one in
  // its column down rather than covering it.
  const below: Record<Side, number> = { left: 0, right: 0 };
  for (const { panel, side, rect } of shown) {
    let outline = outlines.get(panel);
    if (!outline) outlines.set(panel, (outline = overlayElement("panel-outline", `panel-outline-${panel}`)));
    place(outline, { x: rect.x + 3, y: rect.y + 3, w: rect.w - 6, h: rect.h - 6 });
    show(outline, true);
    const b = grip(panel);
    show(b, true);
    Object.assign(b.style, { left: `${rect.x + 6}px`, maxWidth: `${Math.max(0, rect.w - 12)}px` });
    const top = Math.max(rect.y + 6, below[side] + 2);
    b.style.top = `${top}px`;
    below[side] = top + b.offsetHeight;
    // Tab follows the grips left column first, each top to bottom; a held grip keeps its place.
    if (!panelDrag && previous && previous.nextElementSibling !== b) previous.after(b);
    previous = b;
  }
  // The keyboard stays on a grip moved in the DOM (a keyboard move takes it out and back in).
  const keep = focusNext === "first" ? shown[0]?.panel : focusNext ?? [...grips].find(([, g]) => g === focused)?.[0];
  if (keep && visible.has(keep)) {
    focusNext = null;
    const g = grips.get(keep)!;
    if (document.activeElement !== g) g.focus({ preventScroll: true });
  }
  for (const side of ["left", "right"] as const) {
    const c = next.columns[side];
    const empty = !!c && c.w > 2 * CARD_INSET && !shown.some((s) => s.side === side);
    let zone = drops.get(side);
    if (!zone && !empty) continue;
    if (!zone) drops.set(side, (zone = overlayElement("panel-drop", `panel-drop-${side}`)));
    if (c) place(zone, { x: c.x + CARD_INSET, y: c.y + CARD_INSET, w: c.w - 2 * CARD_INSET, h: c.h - 2 * CARD_INSET });
    show(zone, empty);
  }
}

// ------------------------------------------------------------------ dragging a panel

interface Target {
  arrangement: PanelArrangement;
  side: Side;
  /** The insertion line, or null for an empty column's drop zone. */
  line: Rect | null;
}

interface PanelDrag {
  panel: ArrangeablePanel;
  grip: HTMLElement;
  pointer: number;
  /** The pointer's offset in the panel's rectangle. */
  grab: { x: number; y: number };
  rect: Rect;
  target: Target | null;
}
let panelDrag: PanelDrag | null = null;

function pointerIn(e: PointerEvent): { x: number; y: number } {
  const m = $("main").getBoundingClientRect();
  return { x: e.clientX - m.left, y: e.clientY - m.top };
}

function pressGrip(panel: ArrangeablePanel, b: HTMLButtonElement, e: PointerEvent): void {
  const f = frame;
  if (!session || !f || panelDrag || e.button !== 0) return;
  const at = shownPanels(f).find((s) => s.panel === panel);
  if (!at) return;
  e.preventDefault();
  b.setPointerCapture(e.pointerId);
  const p = pointerIn(e);
  panelDrag = { panel, grip: b, pointer: e.pointerId, grab: { x: p.x - at.rect.x, y: p.y - at.rect.y }, rect: at.rect, target: null };
  b.classList.add("held");
}

/** Where dropping at `p` puts the panel: the 停靠栏 whose region holds the pointer, before the
 *  first shown panel whose middle is below it; null anywhere else (the board, the edit bar, the
 *  toolbars, outside the window), where it already is, or where it would not fit. */
function targetAt(f: Frame, panel: ArrangeablePanel, p: { x: number; y: number }): Target | null {
  const inside = (c: Rect) => p.x >= c.x && p.x < c.x + c.w && p.y >= c.y && p.y < c.y + c.h;
  const side = (["left", "right"] as const).find((s) => { const c = f.columns[s]; return !!c && inside(c); });
  if (!side) return null;
  const others = shownPanels(f).filter((s) => s.side === side && s.panel !== panel);
  const k = others.filter((s) => s.rect.y + s.rect.h / 2 < p.y).length;
  const arrangement = moved(f, editBase(f), panel, side, k);
  if (!arrangement) return null;
  if (!others.length) return { arrangement, side, line: null };
  const first = others[0].rect;
  const y = k < others.length ? others[k].rect.y : others[k - 1].rect.y + others[k - 1].rect.h;
  return { arrangement, side, line: { x: first.x, y: y - 1, w: first.w, h: 2 } };
}

function moveGrip(e: PointerEvent): void {
  const d = panelDrag;
  const f = frame;
  if (!d || !f || d.pointer !== e.pointerId) return;
  const p = pointerIn(e);
  if (!ghost) {
    ghost = overlayElement("panel-ghost", "panel-ghost");
    ghost.append(icon("move"), document.createElement("span"));
  }
  ghost.lastElementChild!.textContent = panelName(d.panel);
  place(ghost, { x: p.x - d.grab.x, y: p.y - d.grab.y, w: d.rect.w, h: d.rect.h });
  show(ghost, true);
  d.target = targetAt(f, d.panel, p);
  if (!insertLine) insertLine = overlayElement("panel-insert", "panel-insert");
  if (d.target?.line) place(insertLine, d.target.line);
  show(insertLine, !!d.target?.line);
  for (const [side, zone] of drops) zone.classList.toggle("target", d.target?.side === side && !d.target.line);
}

/** Ends a held panel drag; the drag it ended, if any. */
function cancelPanelDrag(): PanelDrag | null {
  const d = panelDrag;
  if (!d) return null;
  panelDrag = null;
  d.grip.classList.remove("held");
  if (d.grip.hasPointerCapture(d.pointer)) d.grip.releasePointerCapture(d.pointer);
  show(ghost, false);
  show(insertLine, false);
  for (const zone of drops.values()) zone.classList.remove("target");
  return d;
}

/** Releasing a grip: the panel goes where the insertion line (or the drop zone) showed; elsewhere
 *  it stays where it was. */
function dropPanel(): void {
  const d = cancelPanelDrag();
  if (d?.target) setDraft(d.target.arrangement);
}

// Escape during a pointer drag cancels that drag only.
document.addEventListener("keydown", (e) => {
  if (panelDrag && e.key === "Escape") {
    e.preventDefault();
    e.stopPropagation();
    cancelPanelDrag();
  }
}, true);
window.addEventListener("blur", cancelPanelDrag);

// ------------------------------------------------------------------ the keyboard

const GRIP_HELP_ID = "edit-grip-help";
let live: HTMLElement | null = null;

/** Says `text` in the edit bar's live region; the same sentence twice in a row is said again. */
function announce(text: string): void {
  if (live) live.textContent = live.textContent === text ? `${text}\u00a0` : text;
}

type Step = "up" | "down" | Side;
const STEPS: Record<string, Step> = { ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right" };

/** Alt+arrow on a grip: the panel one place up or down in its 停靠栏, or into the other one at the
 *  same place where there is one (else at its end); then the live region says where it is now, or
 *  why it did not move (a format with one 停靠栏 has no other one to move to). */
function moveByKey(panel: ArrangeablePanel, step: Step): void {
  const f = frame;
  if (!f) return;
  const a = editBase(f);
  const isShown = (e: ArrangedPanel) => arrangedShown(f.mode, f.request, e.panel);
  const side: Side = a.left.some((e) => e.panel === panel) ? "left" : "right";
  const column = a[side].filter(isShown);
  const i = column.findIndex((e) => e.panel === panel);
  const name = panelName(panel);
  if (i < 0) return;
  let to: Side = side;
  let k: number;
  if (step === "up") {
    if (i === 0) return announce(product("editAtTop", name));
    k = i - 1;
  } else if (step === "down") {
    if (i === column.length - 1) return announce(product("editAtBottom", name));
    k = i + 1;
  } else {
    if (formatDocks(f.mode)!.sides.length === 1) return announce(product("editOneColumn", name));
    if (step === side) return announce(product(side === "left" ? "editAlreadyLeft" : "editAlreadyRight", name));
    to = step;
    k = Math.min(i, a[to].filter(isShown).length);
  }
  if (!movePanel(panel, to, k)) return announce(product(to === side ? "editNoFitHere" : to === "left" ? "editNoFitLeft" : "editNoFitRight", name));
  const now = session!.draft![to].filter(isShown);
  announce(product(to === "left" ? "editMovedLeft" : "editMovedRight", name, now.findIndex((e) => e.panel === panel) + 1, now.length));
}

/** Edit mode's keys, ahead of the workbench's (main.ts), so Alt+arrows on a grip do not also
 *  browse the record: on a grip Alt+arrows move its panel and Enter is 完成; Esc outside a pointer
 *  drag is 取消 (one in a drag cancels the drag only, above); Tab and Shift+Tab go round the grips
 *  and the edit bar's controls, whose buttons keep their own Enter and Space (editBar). Whether
 *  the key was taken. */
export function handleEditLayoutKey(e: KeyboardEvent): boolean {
  if (!session || savingAs || panelDrag || e.ctrlKey || e.metaKey) return false;
  if (e.key === "Escape") {
    cancelEdit();
    return true;
  }
  const target = e.target as HTMLElement;
  // Shift+Tab can arrive as another key (X11's ISO_Left_Tab); its code is still Tab.
  if (e.key === "Tab" || e.code === "Tab") {
    // The stops: the shown grips (left column first, each top to bottom), then the bar's controls.
    const all = [...$("main").querySelectorAll<HTMLElement>(":scope > .panel-grip"), ...editBar().querySelectorAll<HTMLElement>("button")]
      .filter((el) => el.getClientRects().length > 0);
    const at = all.indexOf(target);
    if (e.altKey || at < 0) return false;
    all[(at + (e.shiftKey ? all.length - 1 : 1)) % all.length].focus();
    return true;
  }
  const panel = [...grips].find(([, g]) => g === target)?.[0];
  if (!panel || e.shiftKey) return false;
  if (e.key === "Enter" && !e.altKey) {
    void finishEdit();
    return true;
  }
  const step = e.altKey ? STEPS[e.key] : undefined;
  if (!step) return false;
  moveByKey(panel, step);
  return true;
}

// ------------------------------------------------------------------ wiring

Object.assign(COMMANDS, {
  "menu.editPanelLayout": {
    run: () => void enterEdit(),
    disabledReason: () => {
      const why = editUnavailable();
      return why && state.view ? { key: unavailableKey(presentation(state.view).format, why), product: true } : null;
    },
  },
});

/** Connects edit mode to the workbench: `schedule` lays it out again. A modal dialog ends the
 *  session before it shows: one of the page's (function search included) other than the edit bar's
 *  另存为新布局… asking for a name, or a native chooser (client.ts onNativeDialog). The window
 *  merely losing the focus does not. */
export function bindEditLayout(schedule: () => void): void {
  repaint = schedule;
  const host = $("dialog");
  new MutationObserver(() => {
    if (session && dialogOpen() && !savingAs) exitEdit("dialog");
  }).observe(host, { childList: true, attributes: true, attributeFilter: ["hidden"] });
  onNativeDialog(() => exitEdit("dialog"));
  $("main").addEventListener("dblclick", (e) => {
    const name = (e.target as HTMLElement).closest<HTMLElement>(".panel-handle.divider")?.dataset.name;
    if (session && name) equalize(name);
  });
}

/** Acceptance probe: whether edit mode is on and its draft, the Java layout's rectangles at this
 *  size, why it cannot start (outside it), and a held panel drag with where dropping would put it. */
export function editReport() {
  return {
    active: session !== null,
    pristine: session?.pristine ?? null,
    /** The format the session edits. */
    mode: session?.mode ?? null,
    /** The arrangement laid out (null: the Java layout). */
    draft: session ? frame?.arrangement ?? null : null,
    java: session ? frame?.java ?? null : null,
    unavailable: session ? null : editUnavailable(),
    drag: panelDrag && { panel: panelDrag.panel, target: panelDrag.target && { side: panelDrag.target.side, line: panelDrag.target.line, arrangement: panelDrag.target.arrangement } },
    /** The edit bar while it shows: its height, and the controls or the sentence whose text does
     *  not fit their box or the window (none when nothing is cut). */
    bar: bar && !bar.hidden ? {
      height: bar.offsetHeight,
      clipped: [...bar.querySelectorAll<HTMLElement>("button, .edit-bar-hint")]
        .filter((el) => el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 1 || el.getBoundingClientRect().right > window.innerWidth)
        .map((el) => el.dataset.name),
    } : null,
    /** The control with the keyboard focus (its data-name, accessible name and description), and
     *  the live region's sentence. */
    focus: session ? (() => {
      const el = document.activeElement as HTMLElement | null;
      const described = el?.getAttribute("aria-describedby");
      return el && {
        name: el.dataset.name ?? null,
        label: el.getAttribute("aria-label") ?? el.textContent?.trim() ?? "",
        description: described ? document.getElementById(described)?.textContent ?? null : null,
      };
    })() : null,
    live: session ? live?.textContent?.trim() || null : null,
  };
}
