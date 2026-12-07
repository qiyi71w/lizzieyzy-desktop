// 综合设置 > 主题外观 (ConfigDialog2.rebuildThemeTabLikeDesign, ConfigDialog2.java:3728-3965, with
// the controls of loadThemeTab 4369-5232): the theme's values are a draft read from the chosen
// theme (readThemeValues / readDefaultTheme 6120-6372) and sent with 保存设置 (writeThemeValues /
// writeDefaultTheme 6191-6471, saveConfig 6863-6867); 取消 discards them. 添加 / 删除 manage the
// theme list at once like Java, without touching the committed appearance. 棋盘预览 paints the
// draft on its own canvas (pnlBoardPreview 4980-5197). 选点评估关注外框 (3923-3943) edits the
// 选点重点研究 settings, not the theme, and is saved on its own. Beyond Java: the theme's 界面颜色,
// and 棋盘 / 棋子 chosen from thumbnails of the pictures the program ships, for every theme
// including 默认 (Java fixes the default theme's images, 6313-6324).
import { run, state } from "../app";
import { appearanceCatalog, appearanceImages, chooseAppearanceImage } from "../contract/client";
import type { AppearanceCatalog, AppearanceMode, AppearanceSettings, DarkInterface, LightInterface, ShippedBoard, ShippedStones, ThemeSettings } from "../contract/generated";
import { ask, confirm, message } from "../dialogs";
import { groupTitle, row as groupRow, switchRow } from "../engine/controls";
import { SETTINGS_PAGES, type SettingsDialog, type SettingsPage } from "../engine/settings";
import { registerSettingTargets } from "../engine/settingsTargets";
import { isChinese, product, registerProduct, t } from "../i18n";
import { cssColor, DARK_INTERFACE_SKINS, DEFAULT_BLUNDER_COLORS, DEFAULT_BLUNDER_THRESHOLDS, DEFAULT_THEME, JAVA_CLASSIC_THEME, JAVA_SOFT_THEME, LIGHT_INTERFACE_SKINS, LIZZIE_DEFAULT_FONT, opaque, SYSTEM_DEFAULT_FONT } from "./model";
import { loadVariants, type LoadedImages } from "./state";
import { drawBoardLight, drawStoneHighlight, softStoneShadow, stonePicture, type BoardEffects } from "./stones";
import { icon } from "../design/icons";
import type { InterfaceColors } from "../design/palette";
import { stepper } from "../design/stepper";
import { programStage, stageReady, stageWallpaper } from "../design/stage";
import { javaStage, onThemeChange, resolvedTheme, skinColors, type ResolvedTheme, type Skin } from "../design/theme";

/** ConfigSettingTargets THEME rows this page has (ConfigSettingTargets.java:61-86), in row order,
 *  with 设置 > 界面字体大小's row (its catalog id), which this product keeps here instead of Java's
 *  SetFrameFontSize dialog. */
const TARGETS = [
  "config.theme.current",
  "config.theme.interface",
  "config.theme.winrate-width",
  "config.theme.blunder-width",
  "config.theme.shadow",
  "config.theme.info-font",
  "config.theme.ui-font",
  "menu.frameFontSize",
  "config.theme.winrate-font",
  "config.theme.coordinates",
  "config.theme.background-image",
  "config.theme.board-image",
  "config.theme.black-stone-image",
  "config.theme.white-stone-image",
  "config.theme.background-blur",
  "config.theme.winrate-color",
  "config.theme.missing-color",
  "config.theme.blunder-color",
  "config.theme.score-color",
  "config.theme.comment-background",
  "config.theme.comment-text",
  "config.theme.best-move-color",
  "config.theme.comment-font-size",
  "config.theme.stone-indicator",
  "config.theme.comment-node-color",
  "config.tracking.outline",
  "config.tracking.outline-opacity",
  "config.theme.blunder-rules",
  "config.theme.score-blunders",
] as const;
type Target = (typeof TARGETS)[number];

registerProduct({
  ZhCn: { settingsFrameFont: "界面字体大小", settingsFrameFontSub: "菜单、面板和对话框的文字大小，可设 12–20，重新启动后生效" },
  ZhTw: { settingsFrameFont: "介面字型大小", settingsFrameFontSub: "選單、面板和對話框的文字大小，可設 12–20，重新開啟後生效" },
  EnUs: { settingsFrameFont: "Interface font size", settingsFrameFontSub: "Text size of menus, panels and dialogs, 12–20; takes effect after a restart" },
  JaJp: { settingsFrameFont: "画面の文字サイズ", settingsFrameFontSub: "メニュー、パネル、ダイアログの文字サイズ（12〜20）。再起動後に反映されます" },
  KoKr: { settingsFrameFont: "화면 글꼴 크기", settingsFrameFontSub: "메뉴, 패널, 대화 상자의 글자 크기(12–20). 다시 시작하면 적용됩니다" },
  ThTh: { settingsFrameFont: "ขนาดตัวอักษรของหน้าจอ", settingsFrameFontSub: "ขนาดตัวอักษรของเมนู แผง และกล่องโต้ตอบ (12–20) มีผลหลังเปิดโปรแกรมใหม่" },
});

/** Accessible names of fields that share a row: a colour and its alpha. */
registerProduct({
  ZhCn: { themeFieldColor: "{0}：颜色", themeFieldOpacity: "{0}：不透明度" },
  ZhTw: { themeFieldColor: "{0}：顏色", themeFieldOpacity: "{0}：不透明度" },
  EnUs: { themeFieldColor: "{0}: color", themeFieldOpacity: "{0}: opacity" },
  JaJp: { themeFieldColor: "{0}：色", themeFieldOpacity: "{0}：不透明度" },
  KoKr: { themeFieldColor: "{0}: 색상", themeFieldOpacity: "{0}: 불투명도" },
  ThTh: { themeFieldColor: "{0}: สี", themeFieldOpacity: "{0}: ความทึบ" },
});

/** The visible names of 胜率曲线宽度's two fields: the 胜率图's win rate line and its score line. */
registerProduct({
  ZhCn: { themeWidthWinrate: "胜率", themeWidthScore: "目数" },
  ZhTw: { themeWidthWinrate: "勝率", themeWidthScore: "目數" },
  EnUs: { themeWidthWinrate: "Winrate", themeWidthScore: "Score" },
  JaJp: { themeWidthWinrate: "勝率", themeWidthScore: "目差" },
  KoKr: { themeWidthWinrate: "승률", themeWidthScore: "스코어" },
  ThTh: { themeWidthWinrate: "อัตราชนะ", themeWidthScore: "คะแนน" },
});

/** 棋子阴影's row: the size is a percentage of the stone radius (paintPreview, BoardRenderer), so
 *  the row says so and its field carries the unit. */
registerProduct({
  ZhCn: { themeShadowSub: "开启后按棋子半径的百分比设置阴影大小" },
  ZhTw: { themeShadowSub: "開啟後按棋子半徑的百分比設定陰影大小" },
  EnUs: { themeShadowSub: "Turn on the stone shadow; its size is a percentage of the stone radius" },
  JaJp: { themeShadowSub: "石の影を表示し、大きさを石の半径に対する割合で設定します" },
  KoKr: { themeShadowSub: "돌 그림자를 켜고 크기를 돌 반지름에 대한 비율로 설정합니다" },
  ThTh: { themeShadowSub: "เปิดเงาหิน และกำหนดขนาดเป็นเปอร์เซ็นต์ของรัศมีหิน" },
});

/** 新增 and 删除 reopen the settings (Java's setVisible(false) + openConfigDialog2), dropping the
 *  other pages' unsaved edits: the row and the delete confirmation say so before it happens. */
registerProduct({
  ZhCn: { themeManageSub: "{0}。新增或删除会立即执行，其他设置页未保存的修改会被放弃", themeDeleteDiscards: "删除会立即执行，其他设置页未保存的修改会被放弃。" },
  ZhTw: { themeManageSub: "{0}。新增或刪除會立即執行，其他設定頁未儲存的修改會被捨棄", themeDeleteDiscards: "刪除會立即執行，其他設定頁未儲存的修改會被捨棄。" },
  EnUs: { themeManageSub: "{0}. New and Delete take effect at once and discard unsaved changes on the other pages", themeDeleteDiscards: "Deleting takes effect at once and discards unsaved changes on the other settings pages." },
  JaJp: { themeManageSub: "{0}。新規と削除はすぐに実行され、他のページの未保存の変更は破棄されます", themeDeleteDiscards: "削除はすぐに実行され、他の設定ページの未保存の変更は破棄されます。" },
  KoKr: { themeManageSub: "{0}. 신규생성과 삭제는 바로 실행되며 다른 페이지의 저장하지 않은 변경은 버려집니다", themeDeleteDiscards: "삭제는 바로 실행되며 다른 설정 페이지의 저장하지 않은 변경은 버려집니다." },
  ThTh: { themeManageSub: "{0} การสร้างใหม่และการลบมีผลทันที และจะทิ้งการเปลี่ยนแปลงที่ยังไม่บันทึกในหน้าอื่น", themeDeleteDiscards: "การลบมีผลทันที และจะทิ้งการเปลี่ยนแปลงที่ยังไม่บันทึกในหน้าตั้งค่าอื่น" },
});

/** The names of the bundled themes the list translates: the Java ones, stored as JAVA_CLASSIC_THEME
 *  and JAVA_SOFT_THEME, and this product's textured ones (tools/textured_themes.py). */
const BUNDLED_THEME_NAMES = {
  ZhCn: { themeJavaClassic: "Java 经典", themeJavaSoft: "Java 柔和", themeKaya: "日式榧木", themeWalnut: "胡桃木", themeYunzi: "云子" },
  ZhTw: { themeJavaClassic: "Java 經典", themeJavaSoft: "Java 柔和", themeKaya: "日式榧木", themeWalnut: "胡桃木", themeYunzi: "雲子" },
  EnUs: { themeJavaClassic: "Java Classic", themeJavaSoft: "Java Soft", themeKaya: "Kaya", themeWalnut: "Walnut", themeYunzi: "Yunzi" },
  JaJp: { themeJavaClassic: "Java クラシック", themeJavaSoft: "Java ソフト", themeKaya: "榧", themeWalnut: "ウォールナット", themeYunzi: "雲子" },
  KoKr: { themeJavaClassic: "Java 클래식", themeJavaSoft: "Java 소프트", themeKaya: "비자나무", themeWalnut: "호두나무", themeYunzi: "운자" },
  ThTh: { themeJavaClassic: "Java คลาสสิก", themeJavaSoft: "Java ซอฟต์", themeKaya: "ไม้คายะ", themeWalnut: "ไม้วอลนัต", themeYunzi: "หมากหยุนจื่อ" },
};
registerProduct(BUNDLED_THEME_NAMES);
const BUNDLED_THEME_KEYS: Record<string, string> = {
  [JAVA_CLASSIC_THEME]: "themeJavaClassic",
  [JAVA_SOFT_THEME]: "themeJavaSoft",
  kaya: "themeKaya",
  walnut: "themeWalnut",
  yunzi: "themeYunzi",
};

/** 立体棋子 (AppearanceSettings.enhancedStones): the row in 图片与材质. */
registerProduct({
  ZhCn: { themeDepth: "立体棋子", themeDepthSub: "对所有主题生效：阴影改为贴盘的接触阴影加柔和投影，主题带多张棋子图时各点纹路不同。关闭后按 Java 版画法" },
  ZhTw: { themeDepth: "立體棋子", themeDepthSub: "對所有主題生效：陰影改為貼盤的接觸陰影加柔和投影，主題帶多張棋子圖時各點紋路不同。關閉後按 Java 版畫法" },
  EnUs: { themeDepth: "3D stones", themeDepthSub: "For every theme: stones get a contact shadow and a soft cast shadow, and themes with several stone images vary them from point to point. Off draws stones as the Java version does" },
  JaJp: { themeDepth: "立体的な碁石", themeDepthSub: "すべてのテーマに適用：影を盤に接する影と柔らかな落ち影にし、碁石の画像が複数あるテーマでは点ごとに模様が変わります。オフにすると Java 版と同じ描き方です" },
  KoKr: { themeDepth: "입체 바둑돌", themeDepthSub: "모든 테마에 적용: 그림자를 판에 닿는 그림자와 부드러운 그림자로 그리고, 바둑돌 이미지가 여러 장인 테마는 자리마다 무늬가 달라집니다. 끄면 Java 판과 같게 그립니다" },
  ThTh: { themeDepth: "หมากสามมิติ", themeDepthSub: "ใช้กับทุกธีม: เงาเป็นเงาสัมผัสกระดานและเงาตกกระทบแบบนุ่ม และธีมที่มีภาพหมากหลายภาพจะแสดงลายต่างกันในแต่ละจุด ปิดแล้วจะวาดแบบเวอร์ชัน Java" },
});

/** Java's show-stone-highlight, show-board-light-gradient and show-hover-glow (Config.java:1810-1812,
 *  no Java UI): the rows after 立体棋子. */
registerProduct({
  ZhCn: {
    themeHighlight: "棋子高光", themeHighlightSub: "图片棋子左上方加高光和一圈淡淡的边缘光，纯色棋子不加",
    themeBoardLight: "棋盘光照", themeBoardLightSub: "棋盘图片加从左上到右下的光照渐变和四边内阴影，纯色棋盘不加",
    themeHoverGlow: "悬停光晕", themeHoverGlowSub: "鼠标悬停在选点上显示变化图时，该处棋子周围有一圈淡光",
  },
  ZhTw: {
    themeHighlight: "棋子高光", themeHighlightSub: "圖片棋子左上方加高光和一圈淡淡的邊緣光，純色棋子不加",
    themeBoardLight: "棋盤光照", themeBoardLightSub: "棋盤圖片加從左上到右下的光照漸層和四邊內陰影，純色棋盤不加",
    themeHoverGlow: "懸停光暈", themeHoverGlowSub: "滑鼠懸停在選點上顯示變化圖時，該處棋子周圍有一圈淡光",
  },
  EnUs: {
    themeHighlight: "Stone highlight", themeHighlightSub: "Picture stones get a highlight at the upper left and a faint rim; plain stones get none",
    themeBoardLight: "Board lighting", themeBoardLightSub: "A board image gets light from the upper left to the lower right and a soft shadow inside its edges; a plain board gets none",
    themeHoverGlow: "Hover glow", themeHoverGlowSub: "While the pointer rests on a candidate and the board shows its variation, a faint glow surrounds that stone",
  },
  JaJp: {
    themeHighlight: "碁石のハイライト", themeHighlightSub: "画像の碁石に左上のハイライトと淡い縁の光を付けます。単色の碁石には付けません",
    themeBoardLight: "碁盤の光", themeBoardLightSub: "碁盤の画像に左上から右下への光のグラデーションと四辺の内側の影を付けます。単色の碁盤には付けません",
    themeHoverGlow: "マウスオーバーの光", themeHoverGlowSub: "候補手にマウスを重ねて変化図を表示しているとき、その碁石の周りを淡く光らせます",
  },
  KoKr: {
    themeHighlight: "바둑돌 하이라이트", themeHighlightSub: "이미지 바둑돌에 왼쪽 위 하이라이트와 옅은 테두리 빛을 더합니다. 단색 바둑돌에는 없습니다",
    themeBoardLight: "바둑판 조명", themeBoardLightSub: "바둑판 이미지에 왼쪽 위에서 오른쪽 아래로 빛 그라데이션과 네 변의 안쪽 그림자를 더합니다. 단색 바둑판에는 없습니다",
    themeHoverGlow: "마우스 오버 빛", themeHoverGlowSub: "후보 수에 마우스를 올려 변화도를 볼 때 그 돌 둘레에 옅은 빛을 더합니다",
  },
  ThTh: {
    themeHighlight: "ไฮไลต์หมาก", themeHighlightSub: "หมากแบบรูปภาพมีไฮไลต์ที่มุมซ้ายบนและขอบเรืองแสงจาง ๆ หมากสีพื้นไม่มี",
    themeBoardLight: "แสงบนกระดาน", themeBoardLightSub: "กระดานแบบรูปภาพมีแสงไล่จากมุมซ้ายบนไปมุมขวาล่างและเงาด้านในตามขอบทั้งสี่ กระดานสีพื้นไม่มี",
    themeHoverGlow: "แสงเมื่อวางเมาส์", themeHoverGlowSub: "เมื่อวางเมาส์บนตาเดินแนะนำและกระดานแสดงทางแปร หมากตรงนั้นมีแสงจาง ๆ รอบตัว",
  },
});

/** 界面颜色: the card, its four rows and each row's reset. */
registerProduct({
  ZhCn: {
    themeUiTitle: "界面颜色",
    themeUiSub: "条栏、按钮、强调色和文字的颜色，随主题保存，只用于浅色界面主题。未修改的颜色沿用界面主题的配色，工作台面板和棋盘不受影响。",
    themeUiChrome: "条栏底色",
    themeUiChromeSub: "标题栏、菜单栏、工具栏、底栏和各窗口顶部的按钮条",
    themeUiControl: "按钮底色",
    themeUiControlSub: "按钮、输入框、菜单和条栏里的按钮组；对话框底色取在条栏和按钮之间",
    themeUiAccent: "强调色",
    themeUiAccentSub: "主按钮、选中项、开关和焦点框",
    themeUiText: "文字颜色",
    themeUiTextSub: "界面文字和图标；分隔线和悬停效果也随它变化",
    themeUiReset: "恢复默认",
    themeUiResetFor: "{0}：恢复默认",
  },
  ZhTw: {
    themeUiTitle: "介面顏色",
    themeUiSub: "條欄、按鈕、強調色和文字的顏色，隨主題儲存，只用於淺色介面主題。未修改的顏色沿用介面主題的配色，工作台面板和棋盤不受影響。",
    themeUiChrome: "條欄底色",
    themeUiChromeSub: "標題列、選單列、工具列、底欄和各視窗頂部的按鈕列",
    themeUiControl: "按鈕底色",
    themeUiControlSub: "按鈕、輸入框、選單和條欄裡的按鈕組；對話框底色取在條欄和按鈕之間",
    themeUiAccent: "強調色",
    themeUiAccentSub: "主按鈕、選取項目、開關和焦點框",
    themeUiText: "文字顏色",
    themeUiTextSub: "介面文字和圖示；分隔線和懸停效果也隨它變化",
    themeUiReset: "恢復預設",
    themeUiResetFor: "{0}：恢復預設",
  },
  EnUs: {
    themeUiTitle: "Interface colors",
    themeUiSub: "Colors of the bars, buttons, accent and text, saved with the theme and used with the light interface themes only. Colors you leave unchanged keep the interface theme's own; the workbench panels and the board stay as they are.",
    themeUiChrome: "Bar background",
    themeUiChromeSub: "Title bar, menu bar, toolbar, bottom bar and the button strip at the top of each window",
    themeUiControl: "Button background",
    themeUiControlSub: "Buttons, fields, menus and the button groups in the bars; dialogs take a shade between the bars and the buttons",
    themeUiAccent: "Accent",
    themeUiAccentSub: "Main buttons, selected items, switches and the focus ring",
    themeUiText: "Text color",
    themeUiTextSub: "Interface text and icons; separators and hover shading follow it",
    themeUiReset: "Reset",
    themeUiResetFor: "{0}: reset",
  },
  JaJp: {
    themeUiTitle: "画面の色",
    themeUiSub: "バー、ボタン、強調色、文字の色です。テーマと一緒に保存され、ライトの画面テーマでのみ使われます。変更していない色は画面テーマの配色のままで、作業画面のパネルと碁盤は変わりません。",
    themeUiChrome: "バーの背景色",
    themeUiChromeSub: "タイトルバー、メニューバー、ツールバー、下部バー、各ウィンドウ上部のボタン列",
    themeUiControl: "ボタンの背景色",
    themeUiControlSub: "ボタン、入力欄、メニュー、バー内のボタン群。ダイアログの背景はバーとボタンの中間の色になります",
    themeUiAccent: "強調色",
    themeUiAccentSub: "メインボタン、選択項目、スイッチ、フォーカス枠",
    themeUiText: "文字色",
    themeUiTextSub: "画面の文字とアイコン。区切り線やポインターを重ねたときの色もこれに合わせて変わります",
    themeUiReset: "既定に戻す",
    themeUiResetFor: "{0}：既定に戻す",
  },
  KoKr: {
    themeUiTitle: "화면 색상",
    themeUiSub: "바, 버튼, 강조색, 글자의 색상이며 테마와 함께 저장되고 라이트 화면 테마에서만 쓰입니다. 바꾸지 않은 색상은 화면 테마 색을 그대로 쓰고, 작업 화면의 패널과 바둑판은 바뀌지 않습니다.",
    themeUiChrome: "바 배경색",
    themeUiChromeSub: "제목 표시줄, 메뉴 표시줄, 도구 모음, 하단 바와 각 창 위쪽의 버튼 줄",
    themeUiControl: "버튼 배경색",
    themeUiControlSub: "버튼, 입력란, 메뉴와 바 안의 버튼 묶음. 대화 상자 배경은 바와 버튼의 중간 색이 됩니다",
    themeUiAccent: "강조색",
    themeUiAccentSub: "기본 버튼, 선택 항목, 스위치, 포커스 테두리",
    themeUiText: "글자색",
    themeUiTextSub: "화면의 글자와 아이콘. 구분선과 마우스를 올렸을 때의 색도 이에 맞춰 바뀝니다",
    themeUiReset: "기본값으로",
    themeUiResetFor: "{0}: 기본값으로",
  },
  ThTh: {
    themeUiTitle: "สีของหน้าจอ",
    themeUiSub: "สีของแถบ ปุ่ม สีเน้น และตัวอักษร บันทึกไปกับธีมและใช้กับธีมหน้าจอโหมดสว่างเท่านั้น สีที่ไม่ได้เปลี่ยนจะใช้สีของธีมหน้าจอ แผงในพื้นที่ทำงานและกระดานจะไม่เปลี่ยน",
    themeUiChrome: "สีพื้นแถบ",
    themeUiChromeSub: "แถบชื่อเรื่อง แถบเมนู แถบเครื่องมือ แถบล่าง และแถบปุ่มด้านบนของแต่ละหน้าต่าง",
    themeUiControl: "สีพื้นปุ่ม",
    themeUiControlSub: "ปุ่ม ช่องป้อนข้อมูล เมนู และกลุ่มปุ่มในแถบ พื้นกล่องโต้ตอบจะเป็นสีระหว่างแถบกับปุ่ม",
    themeUiAccent: "สีเน้น",
    themeUiAccentSub: "ปุ่มหลัก รายการที่เลือก สวิตช์ และกรอบโฟกัส",
    themeUiText: "สีตัวอักษร",
    themeUiTextSub: "ตัวอักษรและไอคอน เส้นแบ่งและสีเมื่อชี้เมาส์จะเปลี่ยนตามด้วย",
    themeUiReset: "คืนค่าเริ่มต้น",
    themeUiResetFor: "{0}: คืนค่าเริ่มต้น",
  },
});

/** 界面主题: the 外观模式 row, the two lists, and each interface theme's name and note. */
registerProduct({
  ZhCn: {
    themeModeSub: "选“跟随系统”时随系统的浅色、深色设置切换",
    themeLightList: "浅色界面主题",
    themeLightListSub: "外观模式为浅色时使用",
    themeDarkList: "深色界面主题",
    themeDarkListSub: "外观模式为深色时使用",
    themeInUse: "正在使用",
    uiModern: "现代",
    uiModernNote: "暖木色调，本程序默认",
    uiSilver: "银灰",
    uiSilverNote: "Java 版的“经典配色”：浅灰条栏、白色按钮",
    uiMorandi: "莫兰迪",
    uiMorandiNote: "Java 版关闭“经典配色”后的暖灰配色",
    uiWood: "暖木夜",
    uiWoodNote: "胡桃木色的深色，与“现代”同一色调",
    uiGraphite: "石墨",
    uiGraphiteNote: "Java 版的“Apple 风格 UI”",
    uiInk: "墨蓝",
    uiInkNote: "偏蓝的冷色深色",
  },
  ZhTw: {
    themeModeSub: "選「跟隨系統」時隨系統的淺色、深色設定切換",
    themeLightList: "淺色介面主題",
    themeLightListSub: "外觀模式為淺色時使用",
    themeDarkList: "深色介面主題",
    themeDarkListSub: "外觀模式為深色時使用",
    themeInUse: "使用中",
    uiModern: "現代",
    uiModernNote: "暖木色調，本程式預設",
    uiSilver: "銀灰",
    uiSilverNote: "Java 版的「經典配色」：淺灰條欄、白色按鈕",
    uiMorandi: "莫蘭迪",
    uiMorandiNote: "Java 版關閉「經典配色」後的暖灰配色",
    uiWood: "暖木夜",
    uiWoodNote: "胡桃木色的深色，與「現代」同一色調",
    uiGraphite: "石墨",
    uiGraphiteNote: "Java 版的「Apple 風格 UI」",
    uiInk: "墨藍",
    uiInkNote: "偏藍的冷色深色",
  },
  EnUs: {
    themeModeSub: "Match System switches with the system's light or dark setting",
    themeLightList: "Light interface theme",
    themeLightListSub: "Used when Appearance is Light",
    themeDarkList: "Dark interface theme",
    themeDarkListSub: "Used when Appearance is Dark",
    themeInUse: "In use",
    uiModern: "Modern",
    uiModernNote: "Warm wood tones; the program's default",
    uiSilver: "Silver",
    uiSilverNote: "The Java version's Classic colors: light grey bars, white buttons",
    uiMorandi: "Morandi",
    uiMorandiNote: "The Java version's warm grey palette, with Classic colors off",
    uiWood: "Night Wood",
    uiWoodNote: "Dark walnut in the same hue as Modern",
    uiGraphite: "Graphite",
    uiGraphiteNote: "The Java version's Apple-style UI",
    uiInk: "Ink Blue",
    uiInkNote: "A cool dark set in ink-stone blue",
  },
  JaJp: {
    themeModeSub: "「システムに合わせる」ではシステムのライト／ダーク設定に従って切り替わります",
    themeLightList: "ライトの画面テーマ",
    themeLightListSub: "外観モードがライトのときに使います",
    themeDarkList: "ダークの画面テーマ",
    themeDarkListSub: "外観モードがダークのときに使います",
    themeInUse: "使用中",
    uiModern: "モダン",
    uiModernNote: "温かい木の色調。本プログラムの既定",
    uiSilver: "シルバー",
    uiSilverNote: "Java 版の「クラシック配色」：薄い灰色のバーと白いボタン",
    uiMorandi: "モランディ",
    uiMorandiNote: "Java 版で「クラシック配色」をオフにした暖かい灰色の配色",
    uiWood: "ナイトウッド",
    uiWoodNote: "「モダン」と同じ色合いの、胡桃材のようなダーク",
    uiGraphite: "グラファイト",
    uiGraphiteNote: "Java 版の「Apple 風 UI」",
    uiInk: "インクブルー",
    uiInkNote: "青みがかった墨色のダーク",
  },
  KoKr: {
    themeModeSub: "'시스템 설정과 일치'를 고르면 시스템의 라이트/다크 설정에 따라 바뀝니다",
    themeLightList: "라이트 화면 테마",
    themeLightListSub: "화면 모드가 라이트일 때 씁니다",
    themeDarkList: "다크 화면 테마",
    themeDarkListSub: "화면 모드가 다크일 때 씁니다",
    themeInUse: "사용 중",
    uiModern: "모던",
    uiModernNote: "따뜻한 나무 색조. 이 프로그램의 기본값",
    uiSilver: "실버",
    uiSilverNote: "Java 판의 '클래식 색상': 연회색 바와 흰 버튼",
    uiMorandi: "모란디",
    uiMorandiNote: "Java 판에서 '클래식 색상'을 끈 따뜻한 회색 배색",
    uiWood: "나이트 우드",
    uiWoodNote: "'모던'과 같은 색조의 호두나무 빛 다크",
    uiGraphite: "그래파이트",
    uiGraphiteNote: "Java 판의 'Apple 스타일 UI'",
    uiInk: "잉크 블루",
    uiInkNote: "푸른빛이 도는 먹색 다크",
  },
  ThTh: {
    themeModeSub: "\"ตามระบบ\" จะสลับตามการตั้งค่าสว่างหรือมืดของระบบ",
    themeLightList: "ธีมหน้าจอโหมดสว่าง",
    themeLightListSub: "ใช้เมื่อโหมดการแสดงผลเป็นสว่าง",
    themeDarkList: "ธีมหน้าจอโหมดมืด",
    themeDarkListSub: "ใช้เมื่อโหมดการแสดงผลเป็นมืด",
    themeInUse: "กำลังใช้",
    uiModern: "โมเดิร์น",
    uiModernNote: "โทนไม้อบอุ่น ค่าเริ่มต้นของโปรแกรม",
    uiSilver: "ซิลเวอร์",
    uiSilverNote: "\"สีคลาสสิก\" ของเวอร์ชัน Java: แถบสีเทาอ่อน ปุ่มสีขาว",
    uiMorandi: "โมรันดี",
    uiMorandiNote: "โทนเทาอุ่นของเวอร์ชัน Java เมื่อปิด \"สีคลาสสิก\"",
    uiWood: "ไม้ยามค่ำ",
    uiWoodNote: "โทนมืดสีไม้วอลนัต เฉดเดียวกับ \"โมเดิร์น\"",
    uiGraphite: "กราไฟต์",
    uiGraphiteNote: "\"แอปเปิ้ล-style UI\" ของเวอร์ชัน Java",
    uiInk: "น้ำเงินหมึก",
    uiInkNote: "โทนมืดเย็นสีน้ำเงินหมึก",
  },
});

/** 棋盘 and 棋子 chosen from thumbnails: the rows' descriptions and the two tiles beside the
 *  pictures the program ships. */
registerProduct({
  ZhCn: {
    themeBoardPickSub: "选一种自带棋盘或纯色，或用其他图片；路径也可以直接填写",
    themeStones: "棋子",
    themeStonesSub: "选一套自带棋子或纯色；用自己的图片时在下面两行分别指定",
    themeStonePathSub: "图片路径，可直接填写，或点“...”选择文件",
    themePickPure: "纯色",
    themePickOther: "其他图片…",
  },
  ZhTw: {
    themeBoardPickSub: "選一種內建棋盤或純色，或用其他圖片；路徑也可以直接填寫",
    themeStones: "棋子",
    themeStonesSub: "選一套內建棋子或純色；用自己的圖片時在下面兩行分別指定",
    themeStonePathSub: "圖片路徑，可直接填寫，或點「...」選擇檔案",
    themePickPure: "純色",
    themePickOther: "其他圖片…",
  },
  EnUs: {
    themeBoardPickSub: "Pick a built-in board or a plain color, or use another image; you can also type its path",
    themeStones: "Stones",
    themeStonesSub: "Pick a built-in set or plain stones; for your own images, set them in the two rows below",
    themeStonePathSub: "Image path; type it, or click \"...\" to choose a file",
    themePickPure: "Plain",
    themePickOther: "Other image…",
  },
  JaJp: {
    themeBoardPickSub: "内蔵の碁盤か単色を選ぶか、ほかの画像を使います。パスを直接入力することもできます",
    themeStones: "碁石",
    themeStonesSub: "内蔵の碁石か単色を選びます。自分の画像を使うときは下の 2 行で指定します",
    themeStonePathSub: "画像のパス。直接入力するか、「...」でファイルを選びます",
    themePickPure: "単色",
    themePickOther: "ほかの画像…",
  },
  KoKr: {
    themeBoardPickSub: "내장 바둑판이나 단색을 고르거나 다른 이미지를 씁니다. 경로를 직접 입력할 수도 있습니다",
    themeStones: "바둑돌",
    themeStonesSub: "내장 바둑돌이나 단색을 고릅니다. 직접 고른 이미지는 아래 두 줄에서 지정합니다",
    themeStonePathSub: "이미지 경로. 직접 입력하거나 \"...\"을 눌러 파일을 고릅니다",
    themePickPure: "단색",
    themePickOther: "다른 이미지…",
  },
  ThTh: {
    themeBoardPickSub: "เลือกกระดานในตัวหรือสีพื้น หรือใช้รูปภาพอื่น จะพิมพ์ที่อยู่ไฟล์เองก็ได้",
    themeStones: "หมาก",
    themeStonesSub: "เลือกชุดหมากในตัวหรือสีพื้น ถ้าใช้รูปภาพของคุณเอง ให้กำหนดในสองแถวด้านล่าง",
    themeStonePathSub: "ที่อยู่ไฟล์รูปภาพ พิมพ์เอง หรือคลิก \"...\" เพื่อเลือกไฟล์",
    themePickPure: "สีพื้น",
    themePickOther: "รูปภาพอื่น…",
  },
});

/** A theme as the list names it: 默认 and the bundled themes above translated, every other theme as
 *  stored. */
export function themeName(name: string): string {
  if (name === DEFAULT_THEME) return t("LizzieConfig.title.defaultTheme");
  const key = BUNDLED_THEME_KEYS[name];
  return key ? product(key) : name;
}

/** The program's own default images: what the core answers when a theme names no image or one
 *  that does not read (Theme.java:146-204 fallbacks). */
export const DEFAULT_PATHS = { background: "/assets/background.jpg", board: "/assets/board.png", black: "/assets/black0.png", white: "/assets/white0.png" };

/** The address an image value of theme `theme` names, as the core reads it (appearance::images): a
 *  shipped address as it is, a relative path as the theme's own file (a bundled theme's own file is
 *  its shipped picture unless its folder replaces it (`replaced`), when it is no shipped picture:
 *  ""), an empty value as the default picture `fallback`. */
export function pictureAddress(theme: string, replaced: readonly string[], value: string, fallback: string): string {
  const path = value.trim().replaceAll("\\", "/");
  if (path === "") return fallback;
  if (path.startsWith("/")) return path;
  return replaced.includes(path) ? "" : `/themes/${theme}/${path}`;
}

/** The value choosing the shipped picture at `addresses` writes into theme `theme`: the theme's
 *  own file by its name, so a bundled theme keeps its own value, or by its address where the
 *  theme's folder replaces that file (`replaced`); the 默认 theme's default picture as an empty
 *  value; else the picture's first address. */
export function pictureValue(theme: string, replaced: readonly string[], addresses: readonly string[], fallback: string): string {
  const own = `/themes/${theme}/`;
  if (theme === DEFAULT_THEME && addresses[0] === fallback) return "";
  const mine = addresses.find((a) => a.startsWith(own));
  if (!mine) return addresses[0];
  return replaced.includes(mine.slice(own.length)) ? mine : mine.slice(own.length);
}

const el = <K extends keyof HTMLElementTagNameMap>(tag: K, className?: string, text?: string): HTMLElementTagNameMap[K] => {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
};

/** createDesignSettingsCard: a titled group. Texts arrive translated (t with literal keys). */
function card(host: HTMLElement, title: string, subtitle: string): HTMLElement {
  const box = el("section", "appearance-card");
  groupTitle(box, title, subtitle);
  host.append(box);
  return box;
}

/** createDesignRow: a grouped row; rows with a ConfigSettingTargets id carry it for 功能搜索's row
 *  location. Rows holding a path, the preview or the rules table put them under their name
 *  (appearance.css). */
function row(box: HTMLElement, target: Target | null, title: string, subtitle: string, ...controls: (HTMLElement | string)[]): HTMLElement {
  const line = groupRow(box, title, subtitle, ...controls);
  if (target) line.dataset.settingTarget = target;
  return line;
}

/** A check box drawn as a switch. */
function check(key: string, label: string): HTMLInputElement {
  const input = el("input", "ds-switch");
  input.type = "checkbox";
  input.dataset.key = key;
  input.setAttribute("aria-label", label);
  return input;
}

/** A switch row (controls.ts switchRow) carrying the switch's `key` and the row's `target` (none
 *  for a row function search does not reach): the `fields` it turns on first, the switch at the
 *  row's end, on the line of the page's other row-end switches. Switch and fields take the row's
 *  name, the switch also its description. */
function switchLine(box: HTMLElement, target: Target | null, title: string, subtitle: string, key: string, ...fields: (HTMLElement | string)[]): HTMLInputElement {
  const { row: line, input } = switchRow(box, title, subtitle, false, ...fields);
  if (target) line.dataset.settingTarget = target;
  input.dataset.key = key;
  return input;
}

/** A switch after its text, or a radio before it (the radio is drawn by its segmented group). */
function labelled(input: HTMLInputElement, label: string): HTMLLabelElement {
  const wrap = el("label", "appearance-check");
  if (input.type === "checkbox") wrap.append(label, input);
  else wrap.append(input, label);
  return wrap;
}

/** JSpinner(SpinnerNumberModel(value, min, max, step)): a typed value outside the model is
 *  rejected and the last valid one returns. */
function spinner(key: string, min: number, max: number, step: number, label: string): HTMLInputElement {
  const input = el("input");
  input.type = "number";
  input.min = String(min);
  input.max = String(max);
  input.step = String(step);
  input.dataset.key = key;
  input.title = label;
  let last = input.value;
  input.addEventListener("focus", () => (last = input.value));
  input.addEventListener("change", () => {
    const v = Number(input.value);
    if (input.value === "" || !Number.isFinite(v) || v < min || v > max) input.value = last;
    else last = input.value;
  });
  return input;
}

/** JFormattedTextField with DigitOnlyFilter; Utils.txtFieldIntValue reads a blank as 0. */
function digits(key: string): HTMLInputElement {
  const input = el("input", "appearance-number");
  input.type = "text";
  input.inputMode = "numeric";
  input.dataset.key = key;
  input.addEventListener("beforeinput", (e) => {
    if (!e.inputType.startsWith("insert")) return;
    const inserted = e.data ?? e.dataTransfer?.getData("text/plain") ?? "";
    const kept = inserted.replace(/\D+/g, "");
    if (kept === inserted) return;
    e.preventDefault();
    if (kept) input.setRangeText(kept, input.selectionStart ?? input.value.length, input.selectionEnd ?? input.value.length, "end");
  });
  return input;
}
const intValue = (input: HTMLInputElement) => {
  const s = input.value.trim();
  return s === "" || s.length >= 10 ? 0 : Number.parseInt(s, 10);
};

/** ColorLabel + 选择 (createColorControl, 4033-4053): the swatch opens the chooser; with alpha
 *  (ColorLabel useAplha) the alpha is edited beside it and written when not 255 (Theme.color2Array).
 *  `name` names the swatch; the alpha is "`subject`：不透明度". */
interface ColorControl {
  root: HTMLElement;
  swatch: HTMLInputElement;
  get(): number[];
  set(c: readonly number[]): void;
  name(swatchName: string, subject?: string): void;
  /** Enables or disables the swatch, the alpha and 选择. */
  enable(on: boolean): void;
}
function colorControl(key: string, alpha: boolean, chooseButton: boolean, name: string, subject = name): ColorControl {
  const root = el("span", "appearance-color");
  const swatch = el("input");
  swatch.type = "color";
  swatch.dataset.key = key;
  root.append(swatch);
  const opacity = el("input", "appearance-number");
  if (alpha) {
    opacity.type = "number";
    opacity.min = "0";
    opacity.max = "255";
    opacity.step = "1";
    opacity.dataset.key = `${key}.alpha`;
    opacity.addEventListener("change", () => {
      const v = Math.round(Number(opacity.value));
      opacity.value = String(Number.isFinite(v) ? Math.max(0, Math.min(255, v)) : 255);
    });
    root.append(stepper(opacity));
  }
  if (chooseButton) {
    const choose = el("button", "appearance-choose", t("ConfigDialog2.modern.chooseColor"));
    choose.type = "button";
    choose.onclick = () => swatch.click();
    root.append(choose);
  }
  const hex = (v: number) => v.toString(16).padStart(2, "0");
  const control: ColorControl = {
    root,
    swatch,
    get() {
      const v = swatch.value;
      const rgb = [1, 3, 5].map((k) => Number.parseInt(v.slice(k, k + 2), 16));
      const a = alpha ? Number(opacity.value) : 255;
      return a !== 255 ? [...rgb, a] : rgb;
    },
    set(c) {
      swatch.value = `#${hex(c[0])}${hex(c[1])}${hex(c[2])}`;
      opacity.value = String(c[3] ?? 255);
    },
    name(swatchName, about = swatchName) {
      swatch.setAttribute("aria-label", swatchName);
      if (alpha) opacity.setAttribute("aria-label", product("themeFieldOpacity", about));
    },
    enable(on) {
      for (const control of root.querySelectorAll<HTMLInputElement | HTMLButtonElement>("input, button")) control.disabled = !on;
    },
  };
  control.name(name, subject);
  return control;
}

/** A font combo box: Lizzie默认 (stored "Lizzie Default"), 系统默认 (stored "Dialog.plain"), then
 *  the system families (fontList, 4513-4521; getFontItemName 6374-6380). Each shows in its font. */
interface FontCombo {
  select: HTMLSelectElement;
  setFonts(fonts: string[]): void;
  get(): string;
  set(name: string): void;
}
function fontCombo(key: string): FontCombo {
  const select = el("select");
  select.dataset.key = key;
  let fonts: string[] = [];
  let loaded = false;
  // setFontValue (6114-6118): an unknown name selects index 0. "Dialog.plain" selects 系统默认,
  // which Java's combo could not find again (its items are display names).
  const pick = (name: string) => {
    select.value = [...select.options].some((o) => o.value === name) ? name : LIZZIE_DEFAULT_FONT;
    select.style.fontFamily = select.selectedIndex > 1 ? `"${select.value}"` : "";
  };
  const fill = (selected: string) => {
    select.replaceChildren();
    const add = (value: string, text: string) => {
      const option = el("option", undefined, text);
      option.value = value;
      if (value !== LIZZIE_DEFAULT_FONT && value !== SYSTEM_DEFAULT_FONT) option.style.fontFamily = `"${value}"`;
      select.append(option);
    };
    add(LIZZIE_DEFAULT_FONT, t("FontList.lizzieDefault"));
    add(SYSTEM_DEFAULT_FONT, t("FontList.systemDefault"));
    // Java fills the whole list before selecting (4513-4526): until the system list arrives the
    // requested font is kept as its own item instead of falling back to index 0.
    for (const font of loaded ? fonts : [selected]) if (font !== LIZZIE_DEFAULT_FONT && font !== SYSTEM_DEFAULT_FONT) add(font, font);
    pick(selected);
  };
  const combo: FontCombo = {
    select,
    setFonts(next) {
      const selected = combo.get();
      fonts = next;
      loaded = true;
      fill(selected);
    },
    get: () => select.value || LIZZIE_DEFAULT_FONT,
    set: (name) => (loaded ? pick(name) : fill(name)),
  };
  select.addEventListener("change", () => pick(select.value));
  fill(LIZZIE_DEFAULT_FONT);
  return combo;
}

/** An image path field with its "..." chooser (addAssetRow, 4117-4143; getImagePath 5283-5302);
 *  `choose` opens the chooser and tells whether a file was chosen. */
export interface PathControl {
  root: HTMLElement;
  input: HTMLInputElement;
  browse: HTMLButtonElement;
  choose(): Promise<boolean>;
}
export function pathControl(key: string, onChange: () => void): PathControl {
  const root = el("span", "appearance-path");
  const input = el("input");
  input.type = "text";
  input.dataset.key = key;
  input.addEventListener("change", onChange);
  const browse = el("button", undefined, "...");
  browse.type = "button";
  browse.dataset.key = `${key}.browse`;
  const choose = async () => {
    const path = await chooseAppearanceImage();
    if (!path) return false;
    input.value = path;
    onChange();
    return true;
  };
  browse.onclick = () => void choose();
  root.append(input, browse);
  return { root, input, browse, choose };
}

/** A 界面颜色 row's colour: the swatch shows the theme's colour, or the skin's own while the theme
 *  leaves it unset (empty); 恢复默认 unsets it. */
interface InterfaceColorControl {
  root: HTMLElement;
  get(): readonly number[];
  set(value: readonly number[], skin: readonly number[]): void;
}
function interfaceColor(key: string, name: string): InterfaceColorControl {
  const color = colorControl(key, false, false, name);
  const reset = el("button", undefined, product("themeUiReset"));
  reset.type = "button";
  reset.dataset.key = `${key}.reset`;
  reset.setAttribute("aria-label", product("themeUiResetFor", name));
  const root = el("span", "appearance-pair");
  root.append(color.root, reset);
  let value: readonly number[] = [];
  let skin: readonly number[] = [];
  const show = () => {
    color.set(value.length === 3 ? value : skin);
    reset.disabled = value.length !== 3;
  };
  color.swatch.addEventListener("input", () => {
    value = color.get();
    reset.disabled = false;
  });
  reset.onclick = () => {
    value = [];
    show();
    // The button it was on is unavailable now.
    color.swatch.focus();
  };
  return {
    root,
    get: () => value,
    set(next, base) {
      value = next;
      skin = base;
      show();
    },
  };
}

/** 棋盘 or 棋子 chosen by thumbnail (DESIGN.md 图片选择): a radio group of the pictures the program
 *  ships and 纯色, then 其他图片…, a button that opens the file chooser. The page keeps the values;
 *  `show` marks the choice they make. */
export interface Tiles {
  root: HTMLElement;
  /** The 纯色 tile's picture. */
  pure: HTMLElement;
  /** The 其他图片… tile's picture. */
  other: HTMLElement;
  setShipped(list: { id: string; name: string; picture: HTMLElement }[]): void;
  /** Marks `id`: "pure", "other" or a shipped tile's id. */
  show(id: string): void;
}
export function tiles(name: string, keyBase: string, pureKey: string, onPick: (id: string) => void): Tiles {
  const root = el("span", "appearance-tiles");
  const group = el("span", "appearance-tile-group");
  group.setAttribute("role", "radiogroup");
  group.setAttribute("aria-label", name);
  const radioName = `appearance-${keyBase.replace(/\W/g, "-")}-${Math.random().toString(36).slice(2)}`;
  const tile = (id: string, text: string, key: string, picture: HTMLElement) => {
    const label = el("label", "appearance-tile");
    const input = el("input");
    input.type = "radio";
    input.name = radioName;
    input.value = id;
    input.dataset.key = key;
    input.addEventListener("change", () => {
      if (input.checked) onPick(id);
    });
    const frame = el("span", "appearance-tile-picture");
    frame.append(picture);
    label.append(input, frame, el("span", "appearance-tile-name", text));
    return label;
  };
  const pure = el("span", "appearance-tile-fill");
  const pureTile = tile("pure", product("themePickPure"), pureKey, pure);
  const other = el("span", "appearance-tile-picture");
  const otherTile = el("button", "appearance-tile");
  otherTile.type = "button";
  otherTile.dataset.key = `${keyBase}.other`;
  otherTile.append(other, el("span", "appearance-tile-name", product("themePickOther")));
  otherTile.onclick = () => onPick("other");
  group.append(pureTile);
  root.append(group, otherTile);
  let shipped: HTMLElement[] = [];
  return {
    root,
    pure,
    other,
    setShipped(list) {
      for (const old of shipped) old.remove();
      shipped = list.map((s) => tile(s.id, s.name, `${keyBase}.${s.id}`, s.picture));
      pureTile.before(...shipped);
    },
    show(id) {
      for (const input of group.querySelectorAll("input")) input.checked = input.value === id;
      otherTile.classList.toggle("chosen", id === "other");
      if (id === "other") otherTile.setAttribute("aria-current", "true");
      else otherTile.removeAttribute("aria-current");
    },
  };
}

/** A tile's picture: one image (a board), or two side by side (a black and a white stone). */
export function tilePicture(...urls: string[]): HTMLElement {
  const box = el("span", urls.length > 1 ? "appearance-tile-stones" : "appearance-tile-image");
  for (const url of urls) {
    const img = el("img");
    img.src = url;
    img.alt = "";
    img.draggable = false;
    box.append(img);
  }
  return box;
}

// ------------------------------------------------------------------ 界面主题

export const LIGHT_INTERFACES: readonly LightInterface[] = ["Modern", "Silver", "Morandi"];
export const DARK_INTERFACES: readonly DarkInterface[] = ["Wood", "Graphite", "Ink"];
export const MODES: readonly AppearanceMode[] = ["System", "Light", "Dark"];
/** The data-ui value (design/tokens.css) that gives an element an interface theme's own tokens. */
const PREVIEW_UI: Record<LightInterface | DarkInterface, string> = { Modern: "modern", Silver: "silver", Morandi: "morandi", Wood: "wood", Graphite: "graphite", Ink: "ink" };

/** One list of 界面主题: a radio group of tiles, each a miniature window in that theme's colours
 *  (bar, stage, a panel with text and an accent button) over its name and note. The tile of the
 *  theme the interface shows now carries the 正在使用 badge (`mark`). */
export interface InterfaceList<T extends string> {
  root: HTMLElement;
  get(): T;
  set(value: T): void;
  /** Badges the tile of `value`, or none. */
  mark(value: T | null): void;
}
export function interfaceList<T extends LightInterface | DarkInterface>(name: string, keyBase: string, themes: readonly T[], onPick: () => void): InterfaceList<T> {
  const root = el("span", "appearance-ui-list");
  root.setAttribute("role", "radiogroup");
  root.setAttribute("aria-label", name);
  const radioName = `appearance-${keyBase}-${Math.random().toString(36).slice(2)}`;
  const part = (className: string, ...children: HTMLElement[]) => {
    const node = el("span", className);
    node.append(...children);
    return node;
  };
  const badges = new Map<T, HTMLElement>();
  const inputs = themes.map((id) => {
    const tile = el("label", "appearance-ui-tile");
    const input = el("input");
    input.type = "radio";
    input.name = radioName;
    input.value = id;
    input.dataset.key = `${keyBase}.${id}`;
    input.addEventListener("change", onPick);
    const lines = ["wide", "", "short"].map((size) => el("span", `appearance-ui-line ${size}`.trim()));
    const preview = part("appearance-ui-preview",
      part("appearance-ui-bar", el("span", "appearance-ui-line short"), el("span", "appearance-ui-dot")),
      part("appearance-ui-body", el("span", "appearance-ui-stage"), part("appearance-ui-panel", ...lines, el("span", "appearance-ui-button"))));
    preview.dataset.ui = PREVIEW_UI[id];
    preview.setAttribute("aria-hidden", "true");
    const text = part("appearance-ui-text", el("span", "appearance-ui-name", product(`ui${id}`)), el("span", "appearance-ui-note", product(`ui${id}Note`)));
    const badge = el("span", "appearance-ui-current", product("themeInUse"));
    badge.hidden = true;
    badges.set(id, badge);
    tile.append(input, preview, text, badge);
    root.append(tile);
    return input;
  });
  return {
    root,
    get: () => themes.find((id) => inputs.some((input) => input.checked && input.value === id)) ?? themes[0],
    set(value) {
      for (const input of inputs) input.checked = input.value === value;
    },
    mark(value) {
      for (const [id, badge] of badges) badge.hidden = id !== value;
    },
  };
}

// ------------------------------------------------------------------ 棋盘预览

const PREVIEW_W = 220;
const PREVIEW_H = 180;

/** pnlBoardPreview.paintComponent (ConfigDialog2.java:4980-5196) for the draft: the background and
 *  the board from (30, 30), both tiled from the origin or in their pure colours, 19 lines every 30 px
 *  from (60, 60), a black stone at (120, 150) and a white one at (90, 120) with radius 14. The
 *  board effects `fx` show as on the board: 立体棋子's soft shadows under both stones, the board
 *  lighting on a board picture and the highlight on picture stones. */
function paintPreview(canvas: HTMLCanvasElement, v: ThemeSettings, images: LoadedImages, fx: BoardEffects): void {
  const dpr = window.devicePixelRatio || 1;
  canvas.width = PREVIEW_W * dpr;
  canvas.height = PREVIEW_H * dpr;
  const g = canvas.getContext("2d")!;
  g.setTransform(dpr, 0, 0, dpr, 0, 0);
  g.clearRect(0, 0, PREVIEW_W, PREVIEW_H);
  const tiled = (img: HTMLImageElement, x: number) => {
    g.fillStyle = g.createPattern(img, "repeat")!;
    g.fillRect(x, x, Math.max(img.naturalWidth, PREVIEW_W), Math.max(img.naturalHeight, PREVIEW_H));
  };
  const pureBackground = cssColor(opaque(v.pureBackgroundColor));
  if (!images.background || v.usePureBackground) {
    g.fillStyle = pureBackground;
    g.fillRect(0, 0, PREVIEW_W, PREVIEW_H);
  } else tiled(images.background, 0);
  const pureBoard = cssColor(opaque(v.pureBoardColor));
  if (!images.board || v.usePureBoard) {
    g.fillStyle = pureBoard;
    g.fillRect(30, 30, PREVIEW_W, PREVIEW_H);
  } else {
    tiled(images.board, 30);
    if (fx.boardLight) drawBoardLight(g, 30, 30, PREVIEW_W, PREVIEW_H);
  }
  const [x, y, square] = [60, 60, 30];
  const radius = square / 2 - 1;
  g.strokeStyle = "#000";
  g.lineWidth = 1;
  g.beginPath();
  for (let k = 0; k < 19; k++) {
    g.moveTo(x, y + square * k + 0.5);
    g.lineTo(PREVIEW_H, y + square * k + 0.5);
    g.moveTo(x + square * k + 0.5, y);
    g.lineTo(x + square * k + 0.5, PREVIEW_W);
  }
  g.stroke();
  // The two stones stand on points (2, 3) and (1, 2) of the grid; 立体棋子 picks their pictures there
  // as the board does.
  const stones = [[x + square * 2, y + square * 3, 2, 3], [x + square, y + square * 2, 1, 2]];
  const pictures = [
    previewPicture(images.black, images.blackVariants, stones[0][2], stones[0][3], fx.enhanced),
    previewPicture(images.white, images.whiteVariants, stones[1][2], stones[1][3], fx.enhanced),
  ];
  // pnlBoardPreview draws each stone right after its own shadow; 立体棋子's shadows lie under both.
  if (fx.enhanced) for (const [sx, sy] of stones) drawPreviewShadow(g, sx, sy, radius, v, true);
  stones.forEach(([sx, sy], k) => {
    if (!fx.enhanced) drawPreviewShadow(g, sx, sy, radius, v, false);
    drawPreviewStone(g, sx, sy, radius, k === 0, pictures[k], v, fx.highlight);
  });
}

/** The picture a stone on grid point (`px`, `py`) shows: its own, or with 立体棋子 (`enhanced`) the
 *  one of its pictures that point picks, as the board does. */
export function previewPicture(own: HTMLImageElement | undefined, others: HTMLImageElement[] | undefined, px: number, py: number, enhanced: boolean): HTMLImageElement | undefined {
  if (!enhanced || !others?.length) return own;
  const pick = stonePicture(others.length + 1, px, py);
  return pick === 0 ? own : others[pick - 1];
}

function fillOval(g: CanvasRenderingContext2D, cx: number, cy: number, rr: number): void {
  g.beginPath();
  g.ellipse(cx + 0.5, cy + 0.5, rr + 0.5, rr + 0.5, 0, 0, Math.PI * 2);
  g.fill();
}

/** The shadow of a preview stone of `radius` at (`sx`, `sy`) when the theme shows shadows: the soft
 *  one with 立体棋子 (`enhanced`), else pnlBoardPreview's Java shadow. */
export function drawPreviewShadow(g: CanvasRenderingContext2D, sx: number, sy: number, radius: number, v: ThemeSettings, enhanced: boolean): void {
  if (!v.showStoneShadow) return;
  if (enhanced) {
    softStoneShadow(g, sx + 0.5, sy + 0.5, radius, v.shadowSize);
    return;
  }
  const r = (radius * v.shadowSize) / 100;
  const shadow = Math.trunc(r * 0.2) || 1;
  const farther = Math.trunc(r * 0.17) || 1;
  const top = g.createRadialGradient(sx, sy, 0, sx, sy, radius + shadow);
  top.addColorStop(0.3, "rgba(50,50,50,0.588)");
  top.addColorStop(1, "rgba(0,0,0,0)");
  g.fillStyle = top;
  fillOval(g, sx, sy, radius + shadow);
  const lower = g.createRadialGradient(sx + shadow, sy + shadow, 0, sx + shadow, sy + shadow, radius + farther);
  lower.addColorStop(0.6, "rgba(0,0,0,0.549)");
  lower.addColorStop(1, "rgba(0,0,0,0)");
  g.fillStyle = lower;
  fillOval(g, sx + shadow, sy + shadow, radius + farther);
}

/** One preview stone of `radius` at (`sx`, `sy`) over its shadow (drawPreviewShadow): the picture
 *  `img` with the stone `highlight`, or a plain stone for 纯色 or a picture that does not read
 *  (drawStoneSimple, 5264-5273). */
export function drawPreviewStone(g: CanvasRenderingContext2D, sx: number, sy: number, radius: number, black: boolean, img: HTMLImageElement | undefined, v: ThemeSettings, highlight: boolean): void {
  const size = radius * 2 + 1;
  if (v.usePureStone || !img) {
    g.fillStyle = black ? "#000" : "#fff";
    fillOval(g, sx, sy, radius);
    if (!black) {
      g.strokeStyle = "#000";
      g.lineWidth = Math.max(radius / 16, 1);
      g.beginPath();
      g.arc(sx, sy, radius, 0, Math.PI * 2);
      g.stroke();
    }
  } else {
    g.drawImage(img, sx - radius, sy - radius, size, size);
    if (highlight) drawStoneHighlight(g, sx, sy, radius, black);
  }
}

/** The draft's preview images. An image the theme names that does not read is left out, so the
 *  preview shows the pure colour or the plain stone instead (pnlBoardPreview 4994-5049, 5113-5115);
 *  the core answers the default image only when neither the custom override nor the theme's own
 *  file reads. An empty path, or the default image's own address, is the default image, as on the
 *  board, and where the workbench shows the program's own wallpaper for that default background
 *  (a 界面主题 other than the Java ones) the preview shows that wallpaper for colour mode `shown`
 *  and 界面主题 skin `which`. `variants` (立体棋子's other stone pictures) settles separately, so the
 *  preview need not wait for pictures it may not show. */
export async function loadPreviewImages(settings: AppearanceSettings, draft: ThemeSettings, shown: ResolvedTheme, which: Skin): Promise<{ images: LoadedImages; variants: Promise<Pick<LoadedImages, "blackVariants" | "whiteVariants">> }> {
  const urls = await appearanceImages(settings, draft).catch(() => null);
  if (!urls) return { images: {}, variants: Promise.resolve({}) };
  const unread = (url: string, path: string, fallback: string) => path !== "" && path !== fallback && url === fallback;
  const decoded = (url: string, path: string, fallback: string): Promise<HTMLImageElement | undefined> => {
    if (unread(url, path, fallback)) return Promise.resolve(undefined);
    const img = new Image();
    img.src = url;
    return img.decode().then(() => img, () => undefined);
  };
  const variants = Promise.all([loadVariants(urls.blackVariants), loadVariants(urls.whiteVariants)])
    .then(([blackVariants, whiteVariants]) => ({ blackVariants, whiteVariants }));
  const linen = !unread(urls.background, draft.backgroundImage, DEFAULT_PATHS.background) && programStage(javaStage(which), false, urls.background);
  const [background, board, black, white] = await Promise.all([
    linen ? stageReady.then(() => stageWallpaper(shown, which)) : decoded(urls.background, draft.backgroundImage, DEFAULT_PATHS.background),
    decoded(urls.board, draft.boardImage, DEFAULT_PATHS.board),
    decoded(urls.black, draft.blackStoneImage, DEFAULT_PATHS.black),
    decoded(urls.white, draft.whiteStoneImage, DEFAULT_PATHS.white),
  ]);
  return { images: { background, board, black, white }, variants };
}

// ------------------------------------------------------------------ page

/** JOptionPane.showInputDialog(dialog, null, ConfigDialog2.inputThemeNameTitle, INFORMATION_MESSAGE)
 *  (ConfigDialog2.java:4456-4461): the title alone, no message above the field. */
async function themeNameDialog(): Promise<string | null> {
  const body = document.createElement("div");
  body.className = "display-input";
  const field = document.createElement("input");
  field.type = "text";
  field.setAttribute("aria-label", t("ConfigDialog2.inputThemeNameTitle"));
  body.append(field);
  queueMicrotask(() => field.focus());
  return (await ask(t("ConfigDialog2.inputThemeNameTitle"), body, product("ok"), product("cancel"))) ? field.value : null;
}

function buildThemePage(host: HTMLElement, dialog: SettingsDialog): SettingsPage {
  const view = state.view!;
  const committed = { name: view.settings.appearance.theme, values: view.settings.theme };
  let catalog: AppearanceCatalog | null = null;
  let selected = committed.name;
  /** The values of the selected theme as read; fields the page does not show round-trip. */
  let base: ThemeSettings = structuredClone(committed.values);
  /** The draft as `fill` showed it, to tell the fields the user changed from those left alone. */
  let shown: ThemeSettings = base;
  const redraw = () => schedulePreview();

  // 主题外观: 当前主题 and 棋盘预览.
  const profile = card(host, t("ConfigDialog2.modern.theme.title"), t("ConfigDialog2.modern.theme.subtitle"));
  const themes = el("select");
  themes.dataset.key = "settings.theme.current";
  const add = el("button", undefined, t("ConfigDialog2.addTheme"));
  add.type = "button";
  add.dataset.key = "ConfigDialog2.addTheme";
  const remove = el("button", "danger", t("ConfigDialog2.deleteTheme"));
  remove.type = "button";
  remove.dataset.key = "ConfigDialog2.deleteTheme";
  row(profile, "config.theme.current", t("ConfigDialog2.modern.theme.current"), product("themeManageSub", t("ConfigDialog2.modern.theme.currentSub")), themes, add, remove);
  const preview = el("canvas", "appearance-preview");
  preview.style.width = `${PREVIEW_W}px`;
  preview.style.height = `${PREVIEW_H}px`;
  preview.dataset.key = "settings.theme.preview";
  row(profile, null, t("ConfigDialog2.modern.theme.preview"), t("ConfigDialog2.modern.theme.previewSub"), preview);

  // 界面主题 (this product's own): 外观模式 and the light and dark interface theme, saved with
  // the page like the theme.
  const committedAppearance = view.settings.appearance;
  const interfaceThemes = card(host, t("ConfigDialog2.modern.theme.interface"), t("ConfigDialog2.modern.theme.interfaceSub"));
  const mode = el("select");
  mode.dataset.key = "settings.appearance.mode";
  for (const value of MODES) {
    const option = el("option", undefined, t(`Menu.appearanceMode${value}`));
    option.value = value;
    mode.append(option);
  }
  mode.value = committedAppearance.mode;
  row(interfaceThemes, "config.theme.interface", t("Menu.appearanceMode"), product("themeModeSub"), mode);
  const lightList = interfaceList(product("themeLightList"), "settings.appearance.lightInterface", LIGHT_INTERFACES, () => lightChanged());
  lightList.set(committedAppearance.lightInterface);
  row(interfaceThemes, null, product("themeLightList"), product("themeLightListSub"), lightList.root);
  const darkList = interfaceList(product("themeDarkList"), "settings.appearance.darkInterface", DARK_INTERFACES, () => undefined);
  darkList.set(committedAppearance.darkInterface);
  row(interfaceThemes, null, product("themeDarkList"), product("themeDarkListSub"), darkList.root);
  // 正在使用 follows the interface, also a system change of colour while the page is open; the
  // draft does not move it. The preview redraws on the webview's colour scheme, which is the
  // system's only while 跟随系统 is saved: with 浅色 or 深色 saved the program's own colour is fixed
  // (set_window_appearance), so a draft of 跟随系统 shows that colour until it is saved. Both stop
  // once the dialog closed (`closed` below).
  const markInUse = () => {
    const shown = resolvedTheme();
    lightList.mark(shown === "light" ? committedAppearance.lightInterface : null);
    darkList.mark(shown === "dark" ? committedAppearance.darkInterface : null);
  };
  markInUse();
  const stopMarking = onThemeChange(markInUse);
  const systemDark = window.matchMedia("(prefers-color-scheme: dark)");
  systemDark.addEventListener("change", redraw);
  const stopFollowing = () => {
    stopMarking();
    systemDark.removeEventListener("change", redraw);
  };

  // 界面颜色 (this product's own): each swatch shows the theme's colour, or the skin's while unset.
  const interfaceCard = card(host, product("themeUiTitle"), product("themeUiSub"));
  const interfaceRow = (key: string, title: string, sub: string) => {
    const control = interfaceColor(`settings.theme.${key}`, title);
    row(interfaceCard, null, title, sub, control.root);
    return control;
  };
  const interfaceColors: Record<keyof InterfaceColors, InterfaceColorControl> = {
    chrome: interfaceRow("uiChromeColor", product("themeUiChrome"), product("themeUiChromeSub")),
    control: interfaceRow("uiControlColor", product("themeUiControl"), product("themeUiControlSub")),
    accent: interfaceRow("uiAccentColor", product("themeUiAccent"), product("themeUiAccentSub")),
    text: interfaceRow("uiTextColor", product("themeUiText"), product("themeUiTextSub")),
  };
  /** A light interface theme picked: unset 界面颜色 swatches show its own colours. */
  const lightChanged = () => {
    const skin = skinColors(LIGHT_INTERFACE_SKINS[lightList.get()]);
    for (const key of ["chrome", "control", "accent", "text"] as const) interfaceColors[key].set([...interfaceColors[key].get()], skin[key]);
  };

  // 线条与字体.
  const lines = card(host, t("ConfigDialog2.modern.theme.lines"), t("ConfigDialog2.modern.theme.linesSub"));
  const winrateWidth = spinner("settings.theme.winrateStrokeWidth", 0.1, 10, 0.1, t("LizzieConfig.title.winrateStrokeWidth"));
  const scoreWidth = spinner("settings.theme.scoreLeadStrokeWidth", 0.1, 10, 0.1, t("LizzieConfig.title.scoreLeadStrokeWidth"));
  // Two widths in one row: each field has its line's name before it, the two kept together when
  // the row wraps, and that line's name as its accessible name.
  winrateWidth.setAttribute("aria-label", t("LizzieConfig.title.winrateStrokeWidth"));
  scoreWidth.setAttribute("aria-label", t("LizzieConfig.title.scoreLeadStrokeWidth"));
  const named = (name: string, field: HTMLInputElement) => {
    const pair = el("span", "appearance-pair", name);
    pair.append(stepper(field));
    return pair;
  };
  row(lines, "config.theme.winrate-width", t("ConfigDialog2.modern.theme.winrateWidth"), t("ConfigDialog2.modern.theme.winrateWidthSub"),
    named(product("themeWidthWinrate"), winrateWidth), named(product("themeWidthScore"), scoreWidth));
  const barWidth = spinner("settings.theme.minimumBlunderBarWidth", 1, 10, 1, t("LizzieConfig.title.minimumBlunderBarWidth"));
  row(lines, "config.theme.blunder-width", t("ConfigDialog2.modern.theme.blunderWidth"), t("ConfigDialog2.modern.theme.blunderWidthSub"), stepper(barWidth));
  const shadowSize = spinner("settings.theme.shadowSize", 1, 150, 1, t("LizzieConfig.title.shadowSize"));
  const showShadow = switchLine(lines, "config.theme.shadow", t("ConfigDialog2.modern.theme.shadow"), product("themeShadowSub"), "settings.theme.showStoneShadow", stepper(shadowSize), "%");
  showShadow.addEventListener("change", () => (shadowSize.disabled = !showShadow.checked));
  const infoFont = fontCombo("settings.theme.fontName");
  row(lines, "config.theme.info-font", t("ConfigDialog2.modern.theme.infoFont"), t("ConfigDialog2.modern.theme.infoFontSub"), infoFont.select);
  const uiFont = fontCombo("settings.theme.uiFontName");
  row(lines, "config.theme.ui-font", t("ConfigDialog2.modern.theme.uiFont"), t("ConfigDialog2.modern.theme.uiFontSub"), uiFont.select);
  // 设置 > 界面字体大小 (SetFrameFontSize.java:31-146): 12-20, saved for the next start.
  const savedFrameSize = view.settings.appearance.frameFontSize;
  const frameSize = spinner("settings.appearance.frameFontSize", 12, 20, 1, product("settingsFrameFont"));
  frameSize.value = String(savedFrameSize);
  row(lines, "menu.frameFontSize", product("settingsFrameFont"), product("settingsFrameFontSub"), stepper(frameSize));
  const winrateFont = fontCombo("settings.theme.winrateFontName");
  row(lines, "config.theme.winrate-font", t("ConfigDialog2.modern.theme.winrateFont"), t("ConfigDialog2.modern.theme.winrateFontSub"), winrateFont.select);
  // 棋盘坐标 (ConfigDialog2 config.theme.coordinates): the size list (CoordinateLabels.SIZES) and 加粗.
  const coordinateSize = el("select");
  coordinateSize.dataset.key = "settings.theme.coordinateSize";
  coordinateSize.setAttribute("aria-label", t("ConfigDialog2.modern.theme.coordinates"));
  for (const [size, key] of [[100, "ConfigDialog2.modern.theme.coordinateSize.standard"], [140, "ConfigDialog2.modern.theme.coordinateSize.large"], [200, "ConfigDialog2.modern.theme.coordinateSize.extraLarge"]] as const) {
    const option = el("option", undefined, t(key));
    option.value = String(size);
    coordinateSize.append(option);
  }
  const boldLabel = t("ConfigDialog2.modern.theme.coordinateBold");
  const coordinateBold = check("settings.theme.coordinateBold", boldLabel);
  row(lines, "config.theme.coordinates", t("ConfigDialog2.modern.theme.coordinates"), t("ConfigDialog2.modern.theme.coordinatesSub"), coordinateSize, labelled(coordinateBold, boldLabel));

  // 图片与材质.
  const assets = card(host, t("ConfigDialog2.modern.theme.assets"), t("ConfigDialog2.modern.theme.assetsSub"));
  const assetHint = t("ConfigDialog2.modern.theme.assetHint");
  const pureBackgroundLabel = t("LizzieConfig.title.chkPureBackground");
  const pureBackground = check("settings.theme.usePureBackground", pureBackgroundLabel);
  const pureBackgroundColor = colorControl("settings.theme.pureBackgroundColor", false, false, product("themeFieldColor", pureBackgroundLabel));
  const backgroundPath = pathControl("settings.theme.backgroundImage", redraw);
  // The path, then the colour 纯色背景 uses, then its switch, which ends the row as every switch does.
  row(assets, "config.theme.background-image", t("ConfigDialog2.modern.theme.backgroundImage"), assetHint, backgroundPath.root, pureBackgroundColor.root, labelled(pureBackground, pureBackgroundLabel));
  // 棋盘 and 棋子: thumbnails of the pictures the program ships, 纯色 and 其他图片… over the paths,
  // which stay editable for typing a path.
  let pureBoard = false;
  let pureStone = false;
  let boards: ShippedBoard[] = [];
  let stoneSets: ShippedStones[] = [];
  const boardTitle = t("ConfigDialog2.modern.theme.boardImage");
  const pureBoardColor = colorControl("settings.theme.pureBoardColor", false, false, product("themeFieldColor", t("LizzieConfig.title.chkPureBoard")));
  // The paths' own edits and their "..." choices mark the tile they make.
  const boardPath = pathControl("settings.theme.boardImage", () => syncPictures());
  const boardTiles = tiles(boardTitle, "settings.theme.board", "settings.theme.usePureBoard", (id) => void pickBoard(id));
  row(assets, "config.theme.board-image", boardTitle, product("themeBoardPickSub"), boardTiles.root, pureBoardColor.root, boardPath.root);
  const stoneTiles = tiles(product("themeStones"), "settings.theme.stones", "settings.theme.usePureStone", (id) => void pickStones(id));
  stoneTiles.pure.append(el("span", "appearance-flat-stone black"), el("span", "appearance-flat-stone white"));
  row(assets, null, product("themeStones"), product("themeStonesSub"), stoneTiles.root);
  const blackPath = pathControl("settings.theme.blackStoneImage", () => syncPictures());
  row(assets, "config.theme.black-stone-image", t("ConfigDialog2.modern.theme.blackStoneImage"), product("themeStonePathSub"), blackPath.root);
  const whitePath = pathControl("settings.theme.whiteStoneImage", () => syncPictures());
  row(assets, "config.theme.white-stone-image", t("ConfigDialog2.modern.theme.whiteStoneImage"), product("themeStonePathSub"), whitePath.root);
  // 立体棋子 and Java's three board effects are the appearance's, not the theme's: they stay when
  // another theme is chosen.
  const depth = switchLine(assets, null, product("themeDepth"), product("themeDepthSub"), "settings.appearance.enhancedStones");
  depth.checked = view.settings.appearance.enhancedStones;
  const stoneHighlight = switchLine(assets, null, product("themeHighlight"), product("themeHighlightSub"), "settings.appearance.showStoneHighlight");
  stoneHighlight.checked = view.settings.appearance.showStoneHighlight;
  const boardLight = switchLine(assets, null, product("themeBoardLight"), product("themeBoardLightSub"), "settings.appearance.showBoardLightGradient");
  boardLight.checked = view.settings.appearance.showBoardLightGradient;
  const hoverGlow = switchLine(assets, null, product("themeHoverGlow"), product("themeHoverGlowSub"), "settings.appearance.showHoverGlow");
  hoverGlow.checked = view.settings.appearance.showHoverGlow;
  /** The board effects the preview shows: the switches as set. */
  const effects = (): BoardEffects => ({ enhanced: depth.checked, highlight: stoneHighlight.checked, boardLight: boardLight.checked });
  const backgroundFilter = digits("settings.theme.backgroundFilter");
  row(assets, "config.theme.background-blur", t("ConfigDialog2.modern.theme.blur"), t("ConfigDialog2.modern.theme.blurSub"), backgroundFilter);
  /** The pure toggles' listeners (4934-4976): the paths follow them, the 默认 theme's too (Java
   *  fixes its images); the filter follows 纯色背景. */
  const syncEnabled = () => {
    backgroundPath.input.disabled = backgroundPath.browse.disabled = pureBackground.checked;
    boardPath.input.disabled = boardPath.browse.disabled = pureBoard;
    for (const p of [blackPath, whitePath]) p.input.disabled = p.browse.disabled = pureStone;
    backgroundFilter.disabled = pureBackground.checked;
    shadowSize.disabled = !showShadow.checked;
  };
  pureBackground.addEventListener("change", syncEnabled);
  /** The selected theme's bundled pictures its folder replaces with the user's own of that name. */
  const replaced = () => catalog?.themes.find((e) => e.name === selected)?.replaced_images ?? [];
  /** The address an image value names and the value a shipped picture writes, for the selected
   *  theme (pictureAddress, pictureValue). */
  const addressOf = (value: string, fallback: string) => pictureAddress(selected, replaced(), value, fallback);
  const valueFor = (addresses: readonly string[], fallback: string) => pictureValue(selected, replaced(), addresses, fallback);
  /** The tile the draft's values make: 纯色, a shipped picture, or 其他图片… for the user's own;
   *  none until the shipped pictures are known. */
  const boardChoice = () => {
    if (pureBoard) return "pure";
    if (boards.length === 0) return "";
    const at = addressOf(boardPath.input.value, DEFAULT_PATHS.board);
    return boards.find((b) => b.addresses.includes(at))?.theme ?? "other";
  };
  const stonesChoice = () => {
    if (pureStone) return "pure";
    if (stoneSets.length === 0) return "";
    const black = addressOf(blackPath.input.value, DEFAULT_PATHS.black);
    const white = addressOf(whitePath.input.value, DEFAULT_PATHS.white);
    return stoneSets.find((s) => s.pairs.some(([b, w]) => b === black && w === white))?.theme ?? "other";
  };
  /** 其他图片… shows the user's own picture while it is the choice. */
  const otherPictures = () => {
    const board = boardChoice() === "other" ? previewImages.board : undefined;
    boardTiles.other.replaceChildren(board ? tilePicture(board.src) : icon("open"));
    const stones = stonesChoice() === "other" ? [previewImages.black, previewImages.white].filter((img) => img !== undefined) : [];
    stoneTiles.other.replaceChildren(stones.length > 0 ? tilePicture(...stones.map((img) => img.src)) : icon("open"));
  };
  /** The tiles, the paths' availability and the preview after the values changed. */
  const syncPictures = () => {
    boardTiles.show(boardChoice());
    stoneTiles.show(stonesChoice());
    otherPictures();
    syncEnabled();
    redraw();
  };
  async function pickBoard(id: string) {
    if (id === "pure") pureBoard = true;
    else if (id === "other") {
      if (await boardPath.choose()) pureBoard = false;
    } else {
      const board = boards.find((b) => b.theme === id);
      if (board) {
        pureBoard = false;
        boardPath.input.value = valueFor(board.addresses, DEFAULT_PATHS.board);
      }
    }
    syncPictures();
  }
  async function pickStones(id: string) {
    if (id === "pure") pureStone = true;
    else if (id === "other") {
      if (await blackPath.choose()) pureStone = false;
    } else {
      const set = stoneSets.find((s) => s.theme === id);
      if (set) {
        const [black, white] = set.pairs.find(([b]) => b.startsWith(`/themes/${selected}/`)) ?? set.pairs[0];
        pureStone = false;
        blackPath.input.value = valueFor([black], DEFAULT_PATHS.black);
        whitePath.input.value = valueFor([white], DEFAULT_PATHS.white);
      }
    }
    syncPictures();
  }
  for (const p of [boardPath, blackPath, whitePath]) p.input.addEventListener("input", syncPictures);
  pureBoardColor.swatch.addEventListener("input", () => (boardTiles.pure.style.backgroundColor = pureBoardColor.swatch.value));

  // 颜色与标记.
  const colors = card(host, t("ConfigDialog2.modern.theme.colors"), t("ConfigDialog2.modern.theme.colorsSub"));
  const colorHint = t("ConfigDialog2.modern.colorRowHint");
  const colorRow = (target: Target, title: string, key: string) => {
    const control = colorControl(key, true, true, title);
    row(colors, target, title, colorHint, control.root);
    return control;
  };
  const winrateColor = colorRow("config.theme.winrate-color", t("ConfigDialog2.modern.theme.winrateColor"), "settings.theme.winrateLineColor");
  const missColor = colorRow("config.theme.missing-color", t("ConfigDialog2.modern.theme.missingColor"), "settings.theme.winrateMissLineColor");
  const blunderColor = colorRow("config.theme.blunder-color", t("ConfigDialog2.modern.theme.blunderColor"), "settings.theme.blunderBarColor");
  const scoreColor = colorRow("config.theme.score-color", t("ConfigDialog2.modern.theme.scoreColor"), "settings.theme.scoremeanLineColor");
  const commentBackground = colorRow("config.theme.comment-background", t("ConfigDialog2.modern.theme.commentBackground"), "settings.theme.commentBackgroundColor");
  const commentText = colorRow("config.theme.comment-text", t("ConfigDialog2.modern.theme.commentText"), "settings.theme.commentFontColor");
  const bestMove = colorRow("config.theme.best-move-color", t("ConfigDialog2.modern.theme.bestMove"), "settings.theme.bestMoveColor");
  const commentFontSize = digits("settings.theme.commentFontSize");
  row(colors, "config.theme.comment-font-size", t("ConfigDialog2.modern.theme.commentFontSize"), t("ConfigDialog2.modern.theme.commentFontSizeSub"), commentFontSize);
  // rdoStoneIndicator* in rowOf order; values per getStoneIndicatorType (6098-6106).
  const indicators: [number, string][] = [[1, t("ConfigDialog2.circle")], [0, t("ConfigDialog2.triangle")], [2, t("ConfigDialog2.solid")], [3, t("ConfigDialog2.empty")]];
  const indicatorGroup = `appearance-indicator-${Math.random().toString(36).slice(2)}`;
  const indicatorInputs = indicators.map(([value, text]) => {
    const input = el("input");
    input.type = "radio";
    input.name = indicatorGroup;
    input.value = String(value);
    input.dataset.key = `settings.theme.stoneIndicatorType.${value}`;
    return labelled(input, text);
  });
  const indicatorChoices = el("span", "ds-seg");
  indicatorChoices.setAttribute("role", "radiogroup");
  indicatorChoices.append(...indicatorInputs);
  row(colors, "config.theme.stone-indicator", t("ConfigDialog2.modern.theme.indicator"), t("ConfigDialog2.modern.theme.indicatorSub"), indicatorChoices);
  const commentNodeTitle = t("ConfigDialog2.modern.theme.commentNode");
  const commentNodeColor = colorControl("settings.theme.commentNodeColor", true, false, product("themeFieldColor", commentNodeTitle), commentNodeTitle);
  const showCommentNode = switchLine(colors, "config.theme.comment-node-color", commentNodeTitle, t("ConfigDialog2.modern.theme.commentNodeSub"), "settings.theme.showCommentNodeColor", commentNodeColor.root);
  showCommentNode.addEventListener("change", () => commentNodeColor.enable(showCommentNode.checked));

  // 选点评估关注外框.
  const tracking = view.settings.tracking;
  const trackingCard = card(host, t("ConfigDialog2.modern.trackingAppearance.title"), t("ConfigDialog2.modern.trackingAppearance.subtitle"));
  const outlineTitle = t("ConfigDialog2.modern.trackingAppearance.outline");
  const outline = check("settings.tracking.showOutline", outlineTitle);
  outline.checked = tracking.showOutline;
  row(trackingCard, "config.tracking.outline", outlineTitle, t("ConfigDialog2.modern.trackingAppearance.outlineSub"), outline);
  const opacity = el("input");
  opacity.type = "range";
  opacity.min = "0";
  opacity.max = "100";
  opacity.step = "1";
  opacity.value = String(tracking.outlineOpacity);
  opacity.dataset.key = "settings.tracking.outlineOpacity";
  opacity.setAttribute("aria-label", t("ConfigDialog2.modern.trackingAppearance.outlineOpacity"));
  const opacityValue = el("span", undefined, `${opacity.value}%`);
  opacity.oninput = () => (opacityValue.textContent = `${opacity.value}%`);
  row(trackingCard, "config.tracking.outline-opacity", t("ConfigDialog2.modern.trackingAppearance.outlineOpacity"), t("ConfigDialog2.modern.trackingAppearance.outlineOpacitySub"), opacity, opacityValue);

  // 错误节点.
  const blunders = card(host, t("ConfigDialog2.modern.theme.blunders"), t("ConfigDialog2.modern.theme.blundersSub"));
  const tableWrap = el("div", "appearance-blunder-table");
  const table = el("table", "appearance-rules");
  const head = el("tr");
  head.append(el("th", undefined, t("LizzieConfig.title.blunderThresholds")), el("th", undefined, t("LizzieConfig.title.blunderColor")));
  const thead = el("thead");
  thead.append(head);
  const tbody = el("tbody");
  table.append(thead, tbody);
  tableWrap.append(table);
  interface RuleRow { tr: HTMLTableRowElement; threshold: HTMLInputElement; color: ColorControl }
  let rules: RuleRow[] = [];
  let selectedRule = -1;
  const selectRule = (k: number) => {
    selectedRule = k;
    rules.forEach((rule, n) => rule.tr.classList.toggle("selected", n === k));
  };
  /** The fields of each rule carry its row number, so the rules' fields stay apart. */
  const numberRules = () => rules.forEach((rule, k) => {
    rule.threshold.setAttribute("aria-label", `${t("LizzieConfig.title.blunderThresholds")} ${k + 1}`);
    rule.color.name(`${t("LizzieConfig.title.blunderColor")} ${k + 1}`);
  });
  /** BlunderNodeTableModel.addRow: a threshold (empty for 添加) and its colour. */
  const addRule = (threshold: number | null, color: readonly number[]) => {
    const tr = el("tr");
    const input = el("input");
    input.type = "number";
    input.step = "any";
    input.dataset.key = "settings.theme.blunderWinrateThreshold";
    input.value = threshold === null ? "" : String(threshold);
    const control = colorControl("settings.theme.blunderNodeColor", true, false, t("LizzieConfig.title.blunderColor"));
    control.set(color);
    const a = el("td");
    a.append(stepper(input));
    const b = el("td");
    b.append(control.root);
    tr.append(a, b);
    const rule = { tr, threshold: input, color: control };
    tr.addEventListener("pointerdown", () => selectRule(rules.indexOf(rule)));
    tr.addEventListener("focusin", () => selectRule(rules.indexOf(rule)));
    rules.push(rule);
    tbody.append(tr);
    numberRules();
  };
  const setRules = (thresholds: readonly number[], colorsByRow: readonly (readonly number[])[]) => {
    tbody.replaceChildren();
    rules = [];
    selectedRule = -1;
    thresholds.forEach((v, k) => addRule(v, colorsByRow[k]));
  };
  const addRow = el("button", undefined, t("LizzieConfig.button.add"));
  addRow.type = "button";
  addRow.dataset.key = "LizzieConfig.button.add";
  addRow.onclick = () => addRule(null, [255, 255, 255]);
  const removeRow = el("button", undefined, t("LizzieConfig.button.remove"));
  removeRow.type = "button";
  removeRow.dataset.key = "LizzieConfig.button.remove";
  removeRow.onclick = () => {
    if (selectedRule < 0 || selectedRule >= rules.length) return;
    rules[selectedRule].tr.remove();
    rules.splice(selectedRule, 1);
    numberRules();
    selectRule(-1);
  };
  const resetRows = el("button", undefined, t("LizzieConfig.button.reset"));
  resetRows.type = "button";
  resetRows.dataset.key = "LizzieConfig.button.reset";
  // 重置 (ConfigDialog2.java:4826-4835): saveConfig commits the whole dialog, resetBlunderColor
  // (Config.java:1491-1508) then writes the default rules into the active theme and the dialog
  // reopens on 主题. Saving the draft with the default rules is that same end state.
  resetRows.onclick = async () => {
    setRules(DEFAULT_BLUNDER_THRESHOLDS, DEFAULT_BLUNDER_COLORS);
    await dialog.saveAndReopen("theme");
  };
  const ruleButtons = el("div", "appearance-rule-buttons");
  ruleButtons.append(addRow, removeRow, resetRows);
  row(blunders, "config.theme.blunder-rules", t("ConfigDialog2.modern.theme.blunderRules"), t("ConfigDialog2.modern.theme.blunderRulesSub"), tableWrap, ruleButtons);
  // DoubleDocument: the field takes a decimal number.
  const scoreDiffPercent = el("input", "appearance-number");
  scoreDiffPercent.type = "text";
  scoreDiffPercent.inputMode = "decimal";
  scoreDiffPercent.dataset.key = "settings.theme.scorediffInVariationTreeFactor";
  scoreDiffPercent.title = t("LizzieConfig.lblUseScoreDiffPercent");
  scoreDiffPercent.addEventListener("beforeinput", (e) => {
    if (e.inputType.startsWith("insert") && /[^\d.\-]/.test(e.data ?? "")) e.preventDefault();
  });
  const useScoreDiff = switchLine(blunders, "config.theme.score-blunders", t("ConfigDialog2.modern.theme.scoreBlunders"), t("ConfigDialog2.modern.theme.scoreBlundersSub"), "settings.theme.useScorediffInVariationTree", scoreDiffPercent);
  useScoreDiff.addEventListener("change", () => (scoreDiffPercent.disabled = !useScoreDiff.checked));

  /** readThemeValues / readDefaultTheme: the controls show `v`. */
  const fill = (v: ThemeSettings) => {
    base = structuredClone(v);
    const skin = skinColors(LIGHT_INTERFACE_SKINS[lightList.get()]);
    interfaceColors.chrome.set(v.uiChromeColor, skin.chrome);
    interfaceColors.control.set(v.uiControlColor, skin.control);
    interfaceColors.accent.set(v.uiAccentColor, skin.accent);
    interfaceColors.text.set(v.uiTextColor, skin.text);
    pureStone = v.usePureStone;
    pureBackground.checked = v.usePureBackground;
    pureBackgroundColor.set(opaque(v.pureBackgroundColor));
    pureBoard = v.usePureBoard;
    pureBoardColor.set(opaque(v.pureBoardColor));
    boardTiles.pure.style.backgroundColor = cssColor(opaque(v.pureBoardColor));
    showShadow.checked = v.showStoneShadow;
    winrateWidth.value = String(v.winrateStrokeWidth);
    scoreWidth.value = String(v.scoreLeadStrokeWidth);
    barWidth.value = String(v.minimumBlunderBarWidth);
    shadowSize.value = String(v.shadowSize);
    infoFont.set(v.fontName);
    uiFont.set(v.uiFontName);
    winrateFont.set(v.winrateFontName);
    coordinateSize.value = String(v.coordinateSize);
    coordinateBold.checked = v.coordinateBold;
    backgroundPath.input.value = v.backgroundImage;
    boardPath.input.value = v.boardImage;
    blackPath.input.value = v.blackStoneImage;
    whitePath.input.value = v.whiteStoneImage;
    winrateColor.set(v.winrateLineColor);
    missColor.set(v.winrateMissLineColor);
    blunderColor.set(v.blunderBarColor);
    scoreColor.set(v.scoremeanLineColor);
    commentBackground.set(v.commentBackgroundColor);
    commentText.set(v.commentFontColor);
    // The best move swatch shows the colour at alpha 240 (6171-6173, 6350-6352).
    bestMove.set([...v.bestMoveColor.slice(0, 3), 240]);
    commentFontSize.value = String(v.commentFontSize);
    backgroundFilter.value = String(v.backgroundFilter);
    for (const label of indicatorInputs) {
      const input = label.querySelector("input")!;
      input.checked = Number(input.value) === v.stoneIndicatorType;
    }
    showCommentNode.checked = v.showCommentNodeColor;
    commentNodeColor.set(v.commentNodeColor);
    commentNodeColor.enable(showCommentNode.checked);
    useScoreDiff.checked = v.useScorediffInVariationTree;
    scoreDiffPercent.value = String(v.scorediffInVariationTreeFactor * 100);
    scoreDiffPercent.disabled = !useScoreDiff.checked;
    setRules(v.blunderWinrateThresholds, v.blunderNodeColors);
    remove.disabled = selected === DEFAULT_THEME;
    syncPictures();
    shown = collect();
  };

  /** writeThemeValues / writeDefaultTheme: the draft as the controls show it. */
  const collect = (): ThemeSettings => {
    const number = (input: HTMLInputElement, fallback: number) => (input.value === "" || !Number.isFinite(Number(input.value)) ? fallback : Number(input.value));
    // finalizeEditedBlunderColors (6473-6479): the rows sorted by threshold, a blank one as 0.
    const rows = rules
      .map((rule) => ({ threshold: rule.threshold.value.trim() === "" || !Number.isFinite(Number(rule.threshold.value)) ? 0 : Number(rule.threshold.value), color: rule.color.get() }))
      .sort((a, b) => a.threshold - b.threshold);
    // Theme.parseBlunderNodeRuleSet (385-423) only accepts strictly increasing thresholds; Java saves
    // other tables and then reads the default rules back, which is what is saved here.
    const valid = rows.length > 0 && rows.every((r, k) => k === 0 || r.threshold > rows[k - 1].threshold);
    const checkedIndicator = indicatorInputs.map((l) => l.querySelector("input")!).find((input) => input.checked);
    // Utils.parseTextToDouble(txtPercentScoreDiff, previous * 100) / 100.
    const percent = Number.parseFloat(scoreDiffPercent.value);
    return {
      ...base,
      usePureStone: pureStone,
      usePureBoard: pureBoard,
      pureBoardColor: pureBoardColor.get(),
      usePureBackground: pureBackground.checked,
      pureBackgroundColor: pureBackgroundColor.get(),
      showStoneShadow: showShadow.checked,
      winrateStrokeWidth: number(winrateWidth, base.winrateStrokeWidth),
      scoreLeadStrokeWidth: number(scoreWidth, base.scoreLeadStrokeWidth),
      minimumBlunderBarWidth: number(barWidth, base.minimumBlunderBarWidth),
      shadowSize: number(shadowSize, base.shadowSize),
      fontName: infoFont.get(),
      uiFontName: uiFont.get(),
      winrateFontName: winrateFont.get(),
      coordinateSize: Number(coordinateSize.value),
      coordinateBold: coordinateBold.checked,
      backgroundImage: backgroundPath.input.value.trim(),
      boardImage: boardPath.input.value.trim(),
      blackStoneImage: blackPath.input.value.trim(),
      whiteStoneImage: whitePath.input.value.trim(),
      winrateLineColor: winrateColor.get(),
      winrateMissLineColor: missColor.get(),
      blunderBarColor: blunderColor.get(),
      scoremeanLineColor: scoreColor.get(),
      stoneIndicatorType: checkedIndicator ? Number(checkedIndicator.value) : base.stoneIndicatorType,
      showCommentNodeColor: showCommentNode.checked,
      commentNodeColor: commentNodeColor.get(),
      commentBackgroundColor: commentBackground.get(),
      commentFontColor: commentText.get(),
      bestMoveColor: bestMove.get(),
      commentFontSize: intValue(commentFontSize),
      backgroundFilter: intValue(backgroundFilter),
      blunderWinrateThresholds: valid ? rows.map((r) => r.threshold) : [...DEFAULT_BLUNDER_THRESHOLDS],
      blunderNodeColors: valid ? rows.map((r) => r.color) : DEFAULT_BLUNDER_COLORS.map((c) => [...c]),
      useScorediffInVariationTree: useScoreDiff.checked,
      scorediffInVariationTreeFactor: (Number.isFinite(percent) ? percent : base.scorediffInVariationTreeFactor * 100) / 100,
      uiChromeColor: [...interfaceColors.chrome.get()],
      uiControlColor: [...interfaceColors.control.get()],
      uiAccentColor: [...interfaceColors.accent.get()],
      uiTextColor: [...interfaceColors.text.get()],
    };
  };
  /** The draft to save: a field left as `fill` showed it keeps the value the theme holds, so the
   *  theme is written only when a value changed (the best move swatch shows alpha 240, the score
   *  percentage passes through × 100, a colour of alpha 255 shows as three channels). */
  const edited = (): ThemeSettings => {
    const now = collect();
    const keys = Object.keys(now) as (keyof ThemeSettings)[];
    return Object.fromEntries(keys.map((k) => [k, JSON.stringify(now[k]) === JSON.stringify(shown[k]) ? base[k] : now[k]])) as ThemeSettings;
  };
  /** The rows of the appearance command whose values were changed, by the names they show, in
   *  page order: the theme chosen, the interface theme and the four switches against the current
   *  appearance (`now`), the theme's fields against what `fill` showed. */
  const appearanceRows = (now: AppearanceSettings, chosen: Pick<AppearanceSettings, "mode" | "lightInterface" | "darkInterface">,
    switches: Pick<AppearanceSettings, "enhancedStones" | "showStoneHighlight" | "showBoardLightGradient" | "showHoverGlow">): string[] => {
    const draft = collect();
    const field = (...keys: (keyof ThemeSettings)[]) => keys.some((k) => JSON.stringify(draft[k]) !== JSON.stringify(shown[k]));
    const rows: [Element, boolean][] = [
      [themes, selected !== committed.name],
      [mode, chosen.mode !== now.mode],
      [lightList.root, chosen.lightInterface !== now.lightInterface],
      [darkList.root, chosen.darkInterface !== now.darkInterface],
      [interfaceColors.chrome.root, field("uiChromeColor")],
      [interfaceColors.control.root, field("uiControlColor")],
      [interfaceColors.accent.root, field("uiAccentColor")],
      [interfaceColors.text.root, field("uiTextColor")],
      [winrateWidth, field("winrateStrokeWidth", "scoreLeadStrokeWidth")],
      [barWidth, field("minimumBlunderBarWidth")],
      [showShadow, field("showStoneShadow", "shadowSize")],
      [infoFont.select, field("fontName")],
      [uiFont.select, field("uiFontName")],
      [winrateFont.select, field("winrateFontName")],
      [coordinateSize, field("coordinateSize", "coordinateBold")],
      [backgroundPath.root, field("backgroundImage", "usePureBackground", "pureBackgroundColor")],
      [boardTiles.root, field("boardImage", "usePureBoard", "pureBoardColor")],
      [stoneTiles.root, field("usePureStone")],
      [blackPath.root, field("blackStoneImage")],
      [whitePath.root, field("whiteStoneImage")],
      [depth, switches.enhancedStones !== now.enhancedStones],
      [stoneHighlight, switches.showStoneHighlight !== now.showStoneHighlight],
      [boardLight, switches.showBoardLightGradient !== now.showBoardLightGradient],
      [hoverGlow, switches.showHoverGlow !== now.showHoverGlow],
      [backgroundFilter, field("backgroundFilter")],
      [winrateColor.root, field("winrateLineColor")],
      [missColor.root, field("winrateMissLineColor")],
      [blunderColor.root, field("blunderBarColor")],
      [scoreColor.root, field("scoremeanLineColor")],
      [commentBackground.root, field("commentBackgroundColor")],
      [commentText.root, field("commentFontColor")],
      [bestMove.root, field("bestMoveColor")],
      [commentFontSize, field("commentFontSize")],
      [indicatorChoices, field("stoneIndicatorType")],
      [showCommentNode, field("showCommentNodeColor", "commentNodeColor")],
      [tableWrap, field("blunderWinrateThresholds", "blunderNodeColors")],
      [useScoreDiff, field("useScorediffInVariationTree", "scorediffInVariationTreeFactor")],
    ];
    // A row's name without the 棋类 tag after it, as the other pages name theirs.
    return rows.filter(([, changed]) => changed).map(([control]) => control.closest(".ds-row")?.querySelector(".ds-row-title")?.firstChild?.textContent?.trim() ?? "");
  };

  // 棋盘预览 repaints with the draft at once. Its images are decoded again 100 ms after the image
  // choices last changed, typing included (Java repaints on a 100 ms timer, 5220-5231), and only
  // the newest request paints.
  let previewKey = "";
  let previewImages: LoadedImages = {};
  let previewGeneration = 0;
  let previewPending = false;
  let previewTimer = 0;
  function schedulePreview() {
    if (previewPending) return;
    previewPending = true;
    requestAnimationFrame(() => {
      previewPending = false;
      if (!preview.isConnected && !host.isConnected) return;
      const draft = collect();
      // The default theme previews its own images without the custom overrides (readDefaultTheme),
      // a named theme its effective ones (Theme.backgroundPath / boardPath with the override); the
      // program's wallpaper is the one the draft's colour mode and 界面主题 show now.
      const settings = selected === DEFAULT_THEME
        ? { ...view.settings.appearance, theme: selected, customBoardImage: "", customBackgroundImage: "" }
        : { ...view.settings.appearance, theme: selected };
      const shown = resolvedTheme(mode.value as AppearanceMode);
      const which = shown === "light" ? LIGHT_INTERFACE_SKINS[lightList.get()] : DARK_INTERFACE_SKINS[darkList.get()];
      const key = JSON.stringify([settings, shown, which, draft.backgroundImage, draft.boardImage, draft.blackStoneImage, draft.whiteStoneImage]);
      if (key === previewKey) {
        paintPreview(preview, draft, previewImages, effects());
        return;
      }
      // The first images load at once; until new ones arrive the preview keeps its last paint.
      const delay = previewKey === "" ? 0 : 100;
      previewKey = key;
      const mine = ++previewGeneration;
      window.clearTimeout(previewTimer);
      previewTimer = window.setTimeout(async () => {
        const { images, variants } = await loadPreviewImages(settings, draft, shown, which);
        const stale = () => mine !== previewGeneration || (!preview.isConnected && !host.isConnected);
        if (stale()) return;
        previewImages = images;
        paintPreview(preview, collect(), previewImages, effects());
        otherPictures();
        // 立体棋子's other stone pictures follow; until then each stone shows its first picture.
        const more = await variants;
        if (stale() || !(more.blackVariants?.length || more.whiteVariants?.length)) return;
        previewImages = { ...previewImages, ...more };
        paintPreview(preview, collect(), previewImages, effects());
      }, delay);
    });
  }
  // Every control's edit repaints the preview with the draft.
  host.addEventListener("input", redraw);
  host.addEventListener("change", redraw);

  /** The theme combo box: 默认 first, then the catalog's themes (loadThemeTab 4372-4384). */
  const fillThemes = () => {
    themes.replaceChildren();
    const names = catalog?.themes.map((e) => e.name) ?? [DEFAULT_THEME, ...(committed.name !== DEFAULT_THEME ? [committed.name] : [])];
    for (const name of names) {
      const option = el("option", undefined, themeName(name));
      option.value = name;
      themes.append(option);
    }
    // A theme gone from the list (deleted) leaves the combo on its first item, 默认.
    if (!names.includes(selected)) {
      selected = DEFAULT_THEME;
      const values = entry(DEFAULT_THEME);
      if (values) fill(values);
    }
    themes.value = selected;
  };
  const entry = (name: string) => catalog?.themes.find((e) => e.name === name)?.values;
  themes.addEventListener("change", () => {
    selected = themes.value;
    const values = selected === committed.name ? committed.values : entry(selected);
    if (values) fill(values);
  });
  const reloadCatalog = async () => {
    try {
      catalog = await appearanceCatalog();
    } catch {
      return;
    }
    for (const combo of [infoFont, uiFont, winrateFont]) combo.setFonts(catalog.fonts);
    boards = catalog.boards;
    stoneSets = catalog.stones;
    boardTiles.setShipped(boards.map((b) => ({ id: b.theme, name: themeName(b.theme), picture: tilePicture(b.addresses[0]) })));
    stoneTiles.setShipped(stoneSets.map((s) => ({ id: s.theme, name: themeName(s.theme), picture: tilePicture(...s.pairs[0]) })));
    fillThemes();
    syncPictures();
  };

  // 添加 (4449-4477): a name not yet in the list, compared case-insensitively; then
  // setVisible(false) + openConfigDialog2(1) (4471-4472) drops every unsaved edit.
  add.onclick = async () => {
    const name = await themeNameDialog();
    if (name === null) return;
    // Java compares the list's names. The core judges the stored ones (默认 and every bundled theme
    // stay taken after they are deleted) and refuses a taken name with Java's message; the names
    // the list shows for 默认 and the bundled themes, in every language, are taken too.
    const names = [t("LizzieConfig.title.defaultTheme"), ...Object.values(BUNDLED_THEME_NAMES).flatMap((n) => Object.values(n))];
    if (names.some((n) => n.toLowerCase() === name.toLowerCase())) {
      await message(t("Message.title"), t("ConfigDialog2.duplicateThemeName"));
      return;
    }
    const result = await run({ type: "AddTheme", name });
    if (result && result.type !== "Refused") await dialog.reopen("theme");
  };
  // 删除 (4391-4435): asks first; the default theme cannot be deleted. Reopens like 添加
  // (4424-4425): the committed theme, or 默认 when it was the one deleted.
  remove.onclick = async () => {
    if (selected === DEFAULT_THEME) return;
    if (!(await confirm(t("LizzieFrame.warning"), `${t("ConfigDialog2.deleteThemeWarning")}'${themeName(selected)}' ?\n${product("themeDeleteDiscards")}`))) return;
    const result = await run({ type: "DeleteTheme", name: selected });
    if (result && result.type !== "Refused") await dialog.reopen("theme");
  };

  fillThemes();
  fill(committed.values);
  void reloadCatalog();

  return {
    closed: stopFollowing,
    save: async (saving) => {
      const size = Number(frameSize.value);
      if (size !== (state.view?.settings.appearance.frameFontSize ?? savedFrameSize)) {
        const sent = await saving.send({ type: "SetFrameFontSize", size }, [product("settingsFrameFont")]);
        if (sent === "failed") return false;
        // LizzieFrame.java:20751-20768: outside Chinese a size over 12 may not fit every label.
        if (sent === "saved" && !isChinese() && size > 12) await message(t("Message.title"), t("menu.setFrameSizeAlart"));
      }
      const nowTracking = state.view?.settings.tracking ?? tracking;
      if ((outline.checked !== nowTracking.showOutline || Number(opacity.value) !== nowTracking.outlineOpacity)
        && (await saving.send({ type: "SetTrackingSettings", settings: { ...nowTracking, showOutline: outline.checked, outlineOpacity: Number(opacity.value) } }, [outlineTitle])) === "failed") return false;
      const values = edited();
      const now = state.view?.settings.appearance ?? view.settings.appearance;
      const chosen = { mode: mode.value as AppearanceMode, lightInterface: lightList.get(), darkInterface: darkList.get() };
      const switches = { enhancedStones: depth.checked, showStoneHighlight: stoneHighlight.checked, showBoardLightGradient: boardLight.checked, showHoverGlow: hoverGlow.checked };
      const settings = { ...view.settings.appearance, ...state.view?.settings.appearance, theme: selected, ...switches, ...chosen };
      const unchanged = selected === committed.name && (Object.keys(switches) as (keyof typeof switches)[]).every((k) => switches[k] === now[k])
        && chosen.mode === now.mode && chosen.lightInterface === now.lightInterface && chosen.darkInterface === now.darkInterface;
      if (unchanged && JSON.stringify(values) === JSON.stringify(committed.values)) return true;
      // The theme, its colors, fonts and pictures, the interface theme and the switches go as one
      // command, named by the rows changed in it.
      return (await saving.send({ type: "SetAppearanceSettings", settings, theme: values }, appearanceRows(now, chosen, switches))) !== "failed";
    },
  };
}

SETTINGS_PAGES.theme = buildThemePage;
// validateSettingRows(content, SettingSection.THEME): every row id is known to 功能搜索 from start-up,
// before the page is ever built (registration is metadata only).
registerSettingTargets("theme", TARGETS);
