// What 存放位置 says: why the 引擎与棋谱文件夹 cannot be used or changed, and what a change does.
import type { FolderEnd, FolderProblem, FolderRefusal, FolderSetting, FolderTask, FolderTaskView, PlaceRefusal } from "../contract/generated";
import { product, registerProduct } from "../i18n/index.ts";

registerProduct({
  ZhCn: {
    folderTitle: "引擎与棋谱文件夹", folderHint: "引擎、权重和自动保存的棋谱都放在这里。设置和日志保存在系统的数据文件夹里，不受影响。",
    folderPath: "位置", folderUsed: "占用空间", folderFree: "磁盘剩余空间", folderMeasuring: "正在计算…", folderRecord: "位置记录文件",
    folderOpenGames: "打开棋谱文件夹", folderOpen: "打开",
    folderPortable: "便携版把引擎和棋谱放在自己的程序文件夹里。要换位置，请关闭程序，再移动整个程序文件夹。",
    folderChangeTitle: "更换位置", folderChangeEmpty: "文件夹还是空的，可以直接换到其他位置，也可以选用别处已有的引擎与棋谱文件夹。",
    folderChangeExisting: "可以改用别处已有的引擎与棋谱文件夹。现在的棋谱会复制过去，引擎、权重和配置不会。",
    folderChange: "更换位置…", folderUseExisting: "选用已有文件夹…", folderUseDefault: "改用默认位置", folderRetry: "重试", folderChooseOther: "选择其他位置…",
    folderLeftTitle: "以前的文件夹", folderLeftHint: "程序不再读写这些文件夹，里面的引擎、权重和棋谱都还在。", folderLeftMissing: "现在无法访问",
    folderPickNew: "选择存放引擎与棋谱文件夹的位置", folderPickExisting: "选择已有的引擎与棋谱文件夹",
    folderPlanning: "正在检查所选位置…",
    folderConfirmNew: "新建引擎与棋谱文件夹", folderConfirmFound: "选用这里已有的引擎与棋谱文件夹？", folderConfirmExisting: "选用已有的引擎与棋谱文件夹", folderConfirmDefault: "改用默认位置",
    folderConfirmNewText: "将新建下面的文件夹并立即使用。放在别处的引擎和权重不会移动。",
    folderConfirmExistingText: "将立即使用下面的文件夹及其中的引擎、权重和配置。",
    folderConfirmGames: "现有棋谱中的 {0} 个文件会复制过去。原文件夹保留不变。",
    folderConfirmUnavailable: "原来的文件夹现在无法使用，其中的引擎和棋谱不会带过来。",
    folderConfirmRemovable: "这个位置在移动硬盘上。断开后，本机引擎无法启动，棋谱无法自动保存。", folderConfirmNetwork: "这个位置在网络共享上。断开后，本机引擎无法启动，棋谱无法自动保存。",
    folderMissingEngines: "以下引擎条目在新文件夹里找不到文件，切换后无法启动。条目会保留：", folderMissingSettings: "以下功能的设置也找不到文件：",
    folderSettingAnalysis: "精析设置", folderSettingContribution: "跑谱贡献", folderSettingHumanSl: "AI 陪练的 HumanSL 模型",
    folderCreate: "新建并使用", folderUse: "使用此文件夹",
    folderTaskName: "正在更换存放位置", folderSaving: "等待棋谱保存完成…", folderChecking: "正在检查…", folderCopying: "正在复制棋谱：{0} / {1}", folderCancelling: "正在取消…",
    folderSwitched: "已改用：{0}", folderCancelled: "已取消，仍使用原来的文件夹。", folderRemaining: "以下复制出的文件未能清除，可以自行删除：",
    folderRefused: "没有更换存放位置", folderCannot: "现在不能更换位置：{0}",
    folderNoLocks: "本机的数据文件夹不支持文件锁，无法确认没有其他窗口在使用这些文件。（{0}）",
    folderBusy: "请先结束正在进行的任务：", folderOtherProcess: "本程序还有其他窗口正在运行。请先关闭它们，再重试。",
    folderDataMove: "0.1.0 版的数据还没有移完。请重新启动程序，等移动完成后再更换位置。", folderArrangement: "启动时的文件整理还没有完成。请重新启动程序，等整理完成后再更换位置。",
    folderNotEmpty: "现在的文件夹里已经有引擎、棋谱或其他文件，不能改用一个空文件夹。请选用已有的引擎与棋谱文件夹。",
    folderLinks: "棋谱文件夹里有链接，链接不会复制。请先移走或删除它们：", folderStale: "情况已有变化，请重新选择位置。", folderFailed: "操作失败，仍使用原来的文件夹。（{0}）",
    placeCurrent: "这就是正在使用的文件夹。", placeInsideCurrent: "所选位置在正在使用的文件夹里面。请选择其他位置。", placeHoldsCurrent: "正在使用的文件夹在所选文件夹里面。请选择其他位置。",
    placeInsideProgram: "所选位置在程序文件夹里面，更新或删除程序时会受影响：{0}", placeInsideSystem: "所选位置在系统的数据文件夹里面：{0}",
    placeCharacter: "路径里有引擎命令无法使用的字符“{0}”。请选择其他位置，或先改文件夹名。", placeEncoding: "路径里有引擎命令无法使用的字符。请选择其他位置，或先改文件夹名。",
    placeNotMarked: "这里没有引擎与棋谱文件夹。请选择本程序用过的文件夹，或它所在的文件夹。", placeTaken: "这里已有同名的文件夹或文件，里面有其他内容。请选择其他位置：{0}",
    placeUnreadable: "无法读取所选位置。（{0}）", placeNotWritable: "无法写入所选位置。（{0}）",
    problemTitle: "引擎与棋谱文件夹无法使用", problemMissing: "找不到这个文件夹。它所在的磁盘可能没有接上。", problemNotMarked: "这个位置上的文件夹不是本程序的引擎与棋谱文件夹。",
    problemUnreadable: "无法读取这个文件夹。（{0}）", problemRecord: "记录文件夹位置的文件无法读取，不知道引擎和棋谱放在哪里。文件保持不变。（{0}）",
    problemEffect: "在恢复之前，本机引擎无法启动，也不能下载引擎或自动保存棋谱。远程引擎、看谱和打谱不受影响。", problemStill: "仍然无法使用。",
    taskGame: "人机对局", taskEngineMatch: "引擎对局", taskCoach: "AI 陪练", taskBatch: "批量分析", taskAutoAnalysis: "自动分析", taskDeepAnalysis: "精析", taskTuning: "测速或调优", taskStrength: "棋力评估", taskContribution: "跑谱贡献",
    taskDownload: "下载", taskInstall: "安装", taskImport: "导入", taskEngineCheck: "引擎检查", taskFoxAi: "野狐直连", taskWebTrial: "网页试下", taskBoardSync: "棋盘同步使用引擎", taskSetupMode: "摆棋",
  },
  ZhTw: {
    folderTitle: "引擎與棋譜資料夾", folderHint: "引擎、權重和自動儲存的棋譜都放在這裡。設定和記錄檔保存在系統的資料資料夾裡，不受影響。",
    folderPath: "位置", folderUsed: "佔用空間", folderFree: "磁碟剩餘空間", folderMeasuring: "正在計算…", folderRecord: "位置記錄檔",
    folderOpenGames: "開啟棋譜資料夾", folderOpen: "開啟",
    folderPortable: "可攜版把引擎和棋譜放在自己的程式資料夾裡。要換位置，請關閉程式，再移動整個程式資料夾。",
    folderChangeTitle: "更換位置", folderChangeEmpty: "資料夾還是空的，可以直接換到其他位置，也可以選用別處現有的引擎與棋譜資料夾。",
    folderChangeExisting: "可以改用別處現有的引擎與棋譜資料夾。目前的棋譜會複製過去，引擎、權重和設定不會。",
    folderChange: "更換位置…", folderUseExisting: "選用現有資料夾…", folderUseDefault: "改用預設位置", folderRetry: "重試", folderChooseOther: "選擇其他位置…",
    folderLeftTitle: "以前的資料夾", folderLeftHint: "程式不再讀寫這些資料夾，裡面的引擎、權重和棋譜都還在。", folderLeftMissing: "目前無法存取",
    folderPickNew: "選擇存放引擎與棋譜資料夾的位置", folderPickExisting: "選擇現有的引擎與棋譜資料夾",
    folderPlanning: "正在檢查所選位置…",
    folderConfirmNew: "新建引擎與棋譜資料夾", folderConfirmFound: "選用這裡現有的引擎與棋譜資料夾？", folderConfirmExisting: "選用現有的引擎與棋譜資料夾", folderConfirmDefault: "改用預設位置",
    folderConfirmNewText: "將新建下面的資料夾並立即使用。放在別處的引擎和權重不會移動。",
    folderConfirmExistingText: "將立即使用下面的資料夾及其中的引擎、權重和設定。",
    folderConfirmGames: "現有棋譜中的 {0} 個檔案會複製過去。原資料夾保留不變。",
    folderConfirmUnavailable: "原來的資料夾目前無法使用，其中的引擎和棋譜不會帶過來。",
    folderConfirmRemovable: "這個位置在行動硬碟上。中斷連接後，本機引擎無法啟動，棋譜無法自動儲存。", folderConfirmNetwork: "這個位置在網路共用上。中斷連線後，本機引擎無法啟動，棋譜無法自動儲存。",
    folderMissingEngines: "以下引擎條目在新資料夾裡找不到檔案，切換後無法啟動。條目會保留：", folderMissingSettings: "以下功能的設定也找不到檔案：",
    folderSettingAnalysis: "精析設定", folderSettingContribution: "跑譜貢獻", folderSettingHumanSl: "AI 陪練的 HumanSL 模型",
    folderCreate: "新建並使用", folderUse: "使用此資料夾",
    folderTaskName: "正在更換存放位置", folderSaving: "等待棋譜儲存完成…", folderChecking: "正在檢查…", folderCopying: "正在複製棋譜：{0} / {1}", folderCancelling: "正在取消…",
    folderSwitched: "已改用：{0}", folderCancelled: "已取消，仍使用原來的資料夾。", folderRemaining: "以下複製出的檔案未能清除，可以自行刪除：",
    folderRefused: "沒有更換存放位置", folderCannot: "目前不能更換位置：{0}",
    folderNoLocks: "本機的資料資料夾不支援檔案鎖定，無法確認沒有其他視窗在使用這些檔案。（{0}）",
    folderBusy: "請先結束正在進行的工作：", folderOtherProcess: "本程式還有其他視窗正在執行。請先關閉它們，再重試。",
    folderDataMove: "0.1.0 版的資料還沒有移完。請重新啟動程式，等移動完成後再更換位置。", folderArrangement: "啟動時的檔案整理還沒有完成。請重新啟動程式，等整理完成後再更換位置。",
    folderNotEmpty: "目前的資料夾裡已經有引擎、棋譜或其他檔案，不能改用一個空資料夾。請選用現有的引擎與棋譜資料夾。",
    folderLinks: "棋譜資料夾裡有連結，連結不會複製。請先移走或刪除它們：", folderStale: "情況已有變化，請重新選擇位置。", folderFailed: "操作失敗，仍使用原來的資料夾。（{0}）",
    placeCurrent: "這就是正在使用的資料夾。", placeInsideCurrent: "所選位置在正在使用的資料夾裡面。請選擇其他位置。", placeHoldsCurrent: "正在使用的資料夾在所選資料夾裡面。請選擇其他位置。",
    placeInsideProgram: "所選位置在程式資料夾裡面，更新或刪除程式時會受影響：{0}", placeInsideSystem: "所選位置在系統的資料資料夾裡面：{0}",
    placeCharacter: "路徑裡有引擎命令無法使用的字元「{0}」。請選擇其他位置，或先改資料夾名稱。", placeEncoding: "路徑裡有引擎命令無法使用的字元。請選擇其他位置，或先改資料夾名稱。",
    placeNotMarked: "這裡沒有引擎與棋譜資料夾。請選擇本程式用過的資料夾，或它所在的資料夾。", placeTaken: "這裡已有同名的資料夾或檔案，裡面有其他內容。請選擇其他位置：{0}",
    placeUnreadable: "無法讀取所選位置。（{0}）", placeNotWritable: "無法寫入所選位置。（{0}）",
    problemTitle: "引擎與棋譜資料夾無法使用", problemMissing: "找不到這個資料夾。它所在的磁碟可能沒有接上。", problemNotMarked: "這個位置上的資料夾不是本程式的引擎與棋譜資料夾。",
    problemUnreadable: "無法讀取這個資料夾。（{0}）", problemRecord: "記錄資料夾位置的檔案無法讀取，不知道引擎和棋譜放在哪裡。檔案保持不變。（{0}）",
    problemEffect: "在恢復之前，本機引擎無法啟動，也不能下載引擎或自動儲存棋譜。遠端引擎、看譜和打譜不受影響。", problemStill: "仍然無法使用。",
    taskGame: "人機對局", taskEngineMatch: "引擎對局", taskCoach: "AI 陪練", taskBatch: "批次分析", taskAutoAnalysis: "自動分析", taskDeepAnalysis: "精析", taskTuning: "測速或調校", taskStrength: "棋力評估", taskContribution: "跑譜貢獻",
    taskDownload: "下載", taskInstall: "安裝", taskImport: "匯入", taskEngineCheck: "引擎檢查", taskFoxAi: "野狐直連", taskWebTrial: "網頁試下", taskBoardSync: "棋盤同步使用引擎", taskSetupMode: "擺棋",
  },
  EnUs: {
    folderTitle: "Engines and games folder", folderHint: "Engines, weights and automatically saved games are kept here. Settings and logs stay in the system's data folders.",
    folderPath: "Location", folderUsed: "Used space", folderFree: "Free disk space", folderMeasuring: "Calculating…", folderRecord: "Location record",
    folderOpenGames: "Open games folder", folderOpen: "Open",
    folderPortable: "The portable version keeps engines and games in its own program folder. To change the location, close the program and move the whole program folder.",
    folderChangeTitle: "Change location", folderChangeEmpty: "The folder is still empty. You can put it in another location, or use an engines and games folder you already have.",
    folderChangeExisting: "You can use an engines and games folder you already have in another location. The current games are copied to it; engines, weights and configurations are not.",
    folderChange: "Change location…", folderUseExisting: "Use existing folder…", folderUseDefault: "Use default location", folderRetry: "Retry", folderChooseOther: "Choose another location…",
    folderLeftTitle: "Earlier folders", folderLeftHint: "The program no longer reads or writes these folders. Their engines, weights and games are still there.", folderLeftMissing: "Not reachable now",
    folderPickNew: "Choose where to put the engines and games folder", folderPickExisting: "Choose an existing engines and games folder",
    folderPlanning: "Checking the chosen location…",
    folderConfirmNew: "Create the engines and games folder", folderConfirmFound: "Use the engines and games folder already here?", folderConfirmExisting: "Use the existing engines and games folder", folderConfirmDefault: "Use the default location",
    folderConfirmNewText: "The folder below is created and used at once. Engines and weights kept elsewhere are not moved.",
    folderConfirmExistingText: "The folder below is used at once, with the engines, weights and configurations in it.",
    folderConfirmGames: "Files of the current games to be copied to it: {0}. The current folder stays as it is.",
    folderConfirmUnavailable: "The current folder cannot be used now; its engines and games are not brought along.",
    folderConfirmRemovable: "This location is on a removable disk. While it is disconnected, local engines cannot start and games cannot be saved automatically.", folderConfirmNetwork: "This location is on a network share. While it is disconnected, local engines cannot start and games cannot be saved automatically.",
    folderMissingEngines: "The files of these engine entries are not in the new folder, so they cannot start after the change. The entries are kept:", folderMissingSettings: "The files these settings name are not there either:",
    folderSettingAnalysis: "Deep analysis settings", folderSettingContribution: "Contribute", folderSettingHumanSl: "HumanSL model of AI Coach",
    folderCreate: "Create and use", folderUse: "Use this folder",
    folderTaskName: "Changing the location", folderSaving: "Waiting for games being saved…", folderChecking: "Checking…", folderCopying: "Copying games: {0} / {1}", folderCancelling: "Cancelling…",
    folderSwitched: "Now using: {0}", folderCancelled: "Cancelled. The folder in use stays the same.", folderRemaining: "These copied files could not be removed. You can delete them yourself:",
    folderRefused: "Location not changed", folderCannot: "The location cannot be changed now: {0}",
    folderNoLocks: "This computer's data folder does not support file locks, so the program cannot make sure that no other window uses these files. ({0})",
    folderBusy: "End these tasks first:", folderOtherProcess: "Other windows of this program are running. Close them, then try again.",
    folderDataMove: "The data of version 0.1.0 is not fully moved yet. Restart the program and change the location once the move is complete.", folderArrangement: "The files are not fully arranged yet. Restart the program and change the location once that is complete.",
    folderNotEmpty: "The current folder already holds engines, games or other files, so an empty folder cannot take its place. Use an existing engines and games folder instead.",
    folderLinks: "The games folder contains links, which are not copied. Move or delete them first:", folderStale: "Something changed in the meantime. Choose the location again.", folderFailed: "The change failed. The folder in use stays the same. ({0})",
    placeCurrent: "This is the folder in use.", placeInsideCurrent: "The chosen location is inside the folder in use. Choose another location.", placeHoldsCurrent: "The folder in use is inside the chosen folder. Choose another location.",
    placeInsideProgram: "The chosen location is inside a program folder and would be affected when the program is updated or deleted: {0}", placeInsideSystem: "The chosen location is inside a system data folder: {0}",
    placeCharacter: "The path contains the character “{0}”, which engine commands cannot use. Choose another location or rename the folder first.", placeEncoding: "The path contains characters engine commands cannot use. Choose another location or rename the folder first.",
    placeNotMarked: "There is no engines and games folder here. Choose a folder this program has used, or the folder that contains it.", placeTaken: "A folder or file with this name already exists and has other content. Choose another location: {0}",
    placeUnreadable: "The chosen location cannot be read. ({0})", placeNotWritable: "The chosen location cannot be written to. ({0})",
    problemTitle: "Engines and games folder unavailable", problemMissing: "The folder was not found. Its disk may not be connected.", problemNotMarked: "The folder in this location is not an engines and games folder of this program.",
    problemUnreadable: "The folder cannot be read. ({0})", problemRecord: "The file that records the folder's location cannot be read, so it is not known where the engines and games are. The file is left as it is. ({0})",
    problemEffect: "Until it is available again, local engines cannot start, and engines cannot be downloaded or games saved automatically. Remote engines and game records work as usual.", problemStill: "It is still unavailable.",
    taskGame: "Game against an engine", taskEngineMatch: "Engine game", taskCoach: "AI Coach", taskBatch: "Batch analysis", taskAutoAnalysis: "Auto analysis", taskDeepAnalysis: "Deep analysis", taskTuning: "Benchmark or optimization", taskStrength: "Strength estimate", taskContribution: "Contribute",
    taskDownload: "Download", taskInstall: "Installation", taskImport: "Import", taskEngineCheck: "Engine check", taskFoxAi: "Fox direct connection", taskWebTrial: "Web trial moves", taskBoardSync: "Engine used by board synchronization", taskSetupMode: "Board setup",
  },
  JaJp: {
    folderTitle: "エンジンと棋譜のフォルダー", folderHint: "エンジン、ウェイト、自動保存された棋譜はここに置かれます。設定とログはシステムのデータフォルダーに保存され、影響を受けません。",
    folderPath: "場所", folderUsed: "使用容量", folderFree: "ディスクの空き容量", folderMeasuring: "計算中…", folderRecord: "場所の記録ファイル",
    folderOpenGames: "棋譜フォルダーを開く", folderOpen: "開く",
    folderPortable: "ポータブル版は、エンジンと棋譜を自分のプログラムフォルダーに置きます。場所を変えるには、プログラムを閉じてから、プログラムフォルダーごと移動してください。",
    folderChangeTitle: "場所の変更", folderChangeEmpty: "フォルダーはまだ空です。別の場所に変更するか、すでにあるエンジンと棋譜のフォルダーを使用できます。",
    folderChangeExisting: "別の場所にすでにあるエンジンと棋譜のフォルダーを使用できます。現在の棋譜はコピーされますが、エンジン、ウェイト、設定ファイルはコピーされません。",
    folderChange: "場所を変更…", folderUseExisting: "既存のフォルダーを使用…", folderUseDefault: "既定の場所を使用", folderRetry: "再試行", folderChooseOther: "別の場所を選択…",
    folderLeftTitle: "以前のフォルダー", folderLeftHint: "プログラムはこれらのフォルダーを読み書きしません。中のエンジン、ウェイト、棋譜は残っています。", folderLeftMissing: "現在アクセスできません",
    folderPickNew: "エンジンと棋譜のフォルダーを置く場所を選択", folderPickExisting: "既存のエンジンと棋譜のフォルダーを選択",
    folderPlanning: "選択した場所を確認しています…",
    folderConfirmNew: "エンジンと棋譜のフォルダーを作成", folderConfirmFound: "ここにあるエンジンと棋譜のフォルダーを使用しますか？", folderConfirmExisting: "既存のエンジンと棋譜のフォルダーを使用", folderConfirmDefault: "既定の場所を使用",
    folderConfirmNewText: "次のフォルダーを作成し、すぐに使用します。別の場所にあるエンジンとウェイトは移動しません。",
    folderConfirmExistingText: "次のフォルダーと、その中のエンジン、ウェイト、設定ファイルをすぐに使用します。",
    folderConfirmGames: "現在の棋譜のうち {0} 個のファイルをコピーします。元のフォルダーはそのまま残ります。",
    folderConfirmUnavailable: "元のフォルダーは現在使用できないため、その中のエンジンと棋譜は引き継がれません。",
    folderConfirmRemovable: "この場所はリムーバブルディスク上にあります。取り外すと、ローカルエンジンを起動できず、棋譜を自動保存できません。", folderConfirmNetwork: "この場所はネットワーク共有上にあります。切断されると、ローカルエンジンを起動できず、棋譜を自動保存できません。",
    folderMissingEngines: "次のエンジン項目のファイルは新しいフォルダーにないため、変更後は起動できません。項目は残ります：", folderMissingSettings: "次の設定のファイルも見つかりません：",
    folderSettingAnalysis: "詳細解析の設定", folderSettingContribution: "貢献", folderSettingHumanSl: "AI コーチの HumanSL モデル",
    folderCreate: "作成して使用", folderUse: "このフォルダーを使用",
    folderTaskName: "保存場所を変更しています", folderSaving: "棋譜の保存を待っています…", folderChecking: "確認しています…", folderCopying: "棋譜をコピーしています：{0} / {1}", folderCancelling: "キャンセルしています…",
    folderSwitched: "使用中のフォルダー：{0}", folderCancelled: "キャンセルしました。元のフォルダーを引き続き使用します。", folderRemaining: "次のコピーしたファイルを削除できませんでした。手動で削除できます：",
    folderRefused: "保存場所は変更されませんでした", folderCannot: "現在、場所を変更できません：{0}",
    folderNoLocks: "このコンピューターのデータフォルダーはファイルロックに対応していないため、ほかのウィンドウがファイルを使用していないことを確認できません。（{0}）",
    folderBusy: "先に次のタスクを終了してください：", folderOtherProcess: "このプログラムの別のウィンドウが動作しています。閉じてから、もう一度お試しください。",
    folderDataMove: "バージョン 0.1.0 のデータの移動が終わっていません。プログラムを再起動し、移動が完了してから場所を変更してください。", folderArrangement: "起動時のファイル整理が終わっていません。プログラムを再起動し、整理が完了してから場所を変更してください。",
    folderNotEmpty: "現在のフォルダーにはエンジン、棋譜、またはほかのファイルがあるため、空のフォルダーには変更できません。既存のエンジンと棋譜のフォルダーを使用してください。",
    folderLinks: "棋譜フォルダーにリンクがあります。リンクはコピーされません。先に移動するか削除してください：", folderStale: "状況が変わりました。もう一度場所を選択してください。", folderFailed: "変更できませんでした。元のフォルダーを引き続き使用します。（{0}）",
    placeCurrent: "これは現在使用中のフォルダーです。", placeInsideCurrent: "選択した場所は使用中のフォルダーの中にあります。別の場所を選択してください。", placeHoldsCurrent: "使用中のフォルダーは選択したフォルダーの中にあります。別の場所を選択してください。",
    placeInsideProgram: "選択した場所はプログラムフォルダーの中にあり、プログラムの更新や削除の影響を受けます：{0}", placeInsideSystem: "選択した場所はシステムのデータフォルダーの中にあります：{0}",
    placeCharacter: "パスに、エンジンのコマンドで使用できない文字「{0}」が含まれています。別の場所を選択するか、先にフォルダー名を変更してください。", placeEncoding: "パスに、エンジンのコマンドで使用できない文字が含まれています。別の場所を選択するか、先にフォルダー名を変更してください。",
    placeNotMarked: "ここにはエンジンと棋譜のフォルダーがありません。このプログラムで使用したフォルダー、またはそれを含むフォルダーを選択してください。", placeTaken: "同じ名前のフォルダーまたはファイルがすでにあり、ほかの内容が含まれています。別の場所を選択してください：{0}",
    placeUnreadable: "選択した場所を読み取れません。（{0}）", placeNotWritable: "選択した場所に書き込めません。（{0}）",
    problemTitle: "エンジンと棋譜のフォルダーを使用できません", problemMissing: "フォルダーが見つかりません。ディスクが接続されていない可能性があります。", problemNotMarked: "この場所のフォルダーは、このプログラムのエンジンと棋譜のフォルダーではありません。",
    problemUnreadable: "フォルダーを読み取れません。（{0}）", problemRecord: "フォルダーの場所を記録したファイルを読み取れないため、エンジンと棋譜の場所がわかりません。ファイルはそのまま残しています。（{0}）",
    problemEffect: "使用できるようになるまで、ローカルエンジンの起動、エンジンのダウンロード、棋譜の自動保存はできません。リモートエンジンと棋譜の表示や編集には影響ありません。", problemStill: "まだ使用できません。",
    taskGame: "エンジンとの対局", taskEngineMatch: "エンジン同士の対局", taskCoach: "AI コーチ", taskBatch: "一括解析", taskAutoAnalysis: "自動分析", taskDeepAnalysis: "詳細解析", taskTuning: "ベンチマークまたは最適化", taskStrength: "棋力推定", taskContribution: "貢献",
    taskDownload: "ダウンロード", taskInstall: "インストール", taskImport: "インポート", taskEngineCheck: "エンジンの確認", taskFoxAi: "野狐への直接接続", taskWebTrial: "Web での試し打ち", taskBoardSync: "碁盤同期によるエンジンの使用", taskSetupMode: "盤面の編集",
  },
  KoKr: {
    folderTitle: "엔진과 기보 폴더", folderHint: "엔진, 가중치, 자동 저장된 기보를 여기에 둡니다. 설정과 로그는 시스템 데이터 폴더에 저장되며 영향을 받지 않습니다.",
    folderPath: "위치", folderUsed: "사용 공간", folderFree: "디스크 남은 공간", folderMeasuring: "계산 중…", folderRecord: "위치 기록 파일",
    folderOpenGames: "기보 폴더 열기", folderOpen: "열기",
    folderPortable: "포터블 버전은 엔진과 기보를 자체 프로그램 폴더에 둡니다. 위치를 바꾸려면 프로그램을 닫고 프로그램 폴더 전체를 옮기세요.",
    folderChangeTitle: "위치 변경", folderChangeEmpty: "폴더가 아직 비어 있습니다. 다른 위치로 바꾸거나 이미 있는 엔진과 기보 폴더를 사용할 수 있습니다.",
    folderChangeExisting: "다른 위치에 이미 있는 엔진과 기보 폴더를 사용할 수 있습니다. 현재 기보는 복사되지만 엔진, 가중치, 설정 파일은 복사되지 않습니다.",
    folderChange: "위치 변경…", folderUseExisting: "기존 폴더 사용…", folderUseDefault: "기본 위치 사용", folderRetry: "다시 시도", folderChooseOther: "다른 위치 선택…",
    folderLeftTitle: "이전 폴더", folderLeftHint: "프로그램은 이 폴더를 더 이상 읽거나 쓰지 않습니다. 안의 엔진, 가중치, 기보는 그대로 있습니다.", folderLeftMissing: "지금 접근할 수 없음",
    folderPickNew: "엔진과 기보 폴더를 둘 위치 선택", folderPickExisting: "기존 엔진과 기보 폴더 선택",
    folderPlanning: "선택한 위치를 확인하는 중…",
    folderConfirmNew: "엔진과 기보 폴더 만들기", folderConfirmFound: "여기에 있는 엔진과 기보 폴더를 사용할까요?", folderConfirmExisting: "기존 엔진과 기보 폴더 사용", folderConfirmDefault: "기본 위치 사용",
    folderConfirmNewText: "아래 폴더를 만들어 바로 사용합니다. 다른 곳에 있는 엔진과 가중치는 옮기지 않습니다.",
    folderConfirmExistingText: "아래 폴더와 그 안의 엔진, 가중치, 설정 파일을 바로 사용합니다.",
    folderConfirmGames: "현재 기보 중 파일 {0}개를 복사합니다. 원래 폴더는 그대로 남습니다.",
    folderConfirmUnavailable: "원래 폴더를 지금 사용할 수 없어 그 안의 엔진과 기보는 가져오지 않습니다.",
    folderConfirmRemovable: "이 위치는 이동식 디스크에 있습니다. 연결이 끊기면 로컬 엔진을 시작할 수 없고 기보를 자동 저장할 수 없습니다.", folderConfirmNetwork: "이 위치는 네트워크 공유에 있습니다. 연결이 끊기면 로컬 엔진을 시작할 수 없고 기보를 자동 저장할 수 없습니다.",
    folderMissingEngines: "다음 엔진 항목의 파일이 새 폴더에 없어 변경 후 시작할 수 없습니다. 항목은 유지됩니다:", folderMissingSettings: "다음 설정의 파일도 찾을 수 없습니다:",
    folderSettingAnalysis: "정밀 분석 설정", folderSettingContribution: "분산훈련기여", folderSettingHumanSl: "AI 코치의 HumanSL 모델",
    folderCreate: "만들어서 사용", folderUse: "이 폴더 사용",
    folderTaskName: "저장 위치를 변경하는 중", folderSaving: "기보 저장이 끝나기를 기다리는 중…", folderChecking: "확인하는 중…", folderCopying: "기보 복사 중: {0} / {1}", folderCancelling: "취소하는 중…",
    folderSwitched: "사용 중인 폴더: {0}", folderCancelled: "취소했습니다. 원래 폴더를 계속 사용합니다.", folderRemaining: "복사한 다음 파일을 지우지 못했습니다. 직접 삭제해도 됩니다:",
    folderRefused: "저장 위치를 변경하지 않았습니다", folderCannot: "지금 위치를 변경할 수 없습니다: {0}",
    folderNoLocks: "이 컴퓨터의 데이터 폴더가 파일 잠금을 지원하지 않아 다른 창이 파일을 사용하지 않는지 확인할 수 없습니다. ({0})",
    folderBusy: "먼저 다음 작업을 끝내세요:", folderOtherProcess: "이 프로그램의 다른 창이 실행 중입니다. 닫은 다음 다시 시도하세요.",
    folderDataMove: "0.1.0 버전의 데이터 이동이 아직 끝나지 않았습니다. 프로그램을 다시 시작하고 이동이 끝난 뒤 위치를 변경하세요.", folderArrangement: "시작할 때의 파일 정리가 아직 끝나지 않았습니다. 프로그램을 다시 시작하고 정리가 끝난 뒤 위치를 변경하세요.",
    folderNotEmpty: "현재 폴더에 엔진, 기보 또는 다른 파일이 있어 빈 폴더로 바꿀 수 없습니다. 기존 엔진과 기보 폴더를 사용하세요.",
    folderLinks: "기보 폴더에 링크가 있습니다. 링크는 복사되지 않습니다. 먼저 옮기거나 삭제하세요:", folderStale: "그사이 상황이 바뀌었습니다. 위치를 다시 선택하세요.", folderFailed: "변경하지 못했습니다. 원래 폴더를 계속 사용합니다. ({0})",
    placeCurrent: "지금 사용 중인 폴더입니다.", placeInsideCurrent: "선택한 위치가 사용 중인 폴더 안에 있습니다. 다른 위치를 선택하세요.", placeHoldsCurrent: "사용 중인 폴더가 선택한 폴더 안에 있습니다. 다른 위치를 선택하세요.",
    placeInsideProgram: "선택한 위치가 프로그램 폴더 안에 있어 프로그램을 업데이트하거나 삭제할 때 영향을 받습니다: {0}", placeInsideSystem: "선택한 위치가 시스템 데이터 폴더 안에 있습니다: {0}",
    placeCharacter: "경로에 엔진 명령에서 쓸 수 없는 문자 “{0}”가 있습니다. 다른 위치를 선택하거나 먼저 폴더 이름을 바꾸세요.", placeEncoding: "경로에 엔진 명령에서 쓸 수 없는 문자가 있습니다. 다른 위치를 선택하거나 먼저 폴더 이름을 바꾸세요.",
    placeNotMarked: "여기에는 엔진과 기보 폴더가 없습니다. 이 프로그램이 사용한 폴더나 그 폴더가 들어 있는 폴더를 선택하세요.", placeTaken: "같은 이름의 폴더나 파일이 이미 있고 다른 내용이 들어 있습니다. 다른 위치를 선택하세요: {0}",
    placeUnreadable: "선택한 위치를 읽을 수 없습니다. ({0})", placeNotWritable: "선택한 위치에 쓸 수 없습니다. ({0})",
    problemTitle: "엔진과 기보 폴더를 사용할 수 없습니다", problemMissing: "폴더를 찾을 수 없습니다. 디스크가 연결되지 않았을 수 있습니다.", problemNotMarked: "이 위치의 폴더는 이 프로그램의 엔진과 기보 폴더가 아닙니다.",
    problemUnreadable: "폴더를 읽을 수 없습니다. ({0})", problemRecord: "폴더 위치를 기록한 파일을 읽을 수 없어 엔진과 기보가 어디에 있는지 알 수 없습니다. 파일은 그대로 두었습니다. ({0})",
    problemEffect: "다시 사용할 수 있을 때까지 로컬 엔진을 시작할 수 없고, 엔진을 다운로드하거나 기보를 자동 저장할 수 없습니다. 원격 엔진과 기보 보기·편집은 평소처럼 사용할 수 있습니다.", problemStill: "아직 사용할 수 없습니다.",
    taskGame: "엔진과의 대국", taskEngineMatch: "인공지능끼리 대국", taskCoach: "AI 코치", taskBatch: "일괄 분석", taskAutoAnalysis: "자동분석", taskDeepAnalysis: "정밀 분석", taskTuning: "벤치마크 또는 최적화", taskStrength: "기력 추정", taskContribution: "분산훈련기여",
    taskDownload: "다운로드", taskInstall: "설치", taskImport: "가져오기", taskEngineCheck: "엔진 확인", taskFoxAi: "Fox 직접 연결", taskWebTrial: "웹 시험 착수", taskBoardSync: "바둑판 동기화의 엔진 사용", taskSetupMode: "돌 배치",
  },
  ThTh: {
    folderTitle: "โฟลเดอร์เอนจินและบันทึกเกม", folderHint: "เอนจิน โมเดล และบันทึกเกมที่บันทึกอัตโนมัติอยู่ที่นี่ การตั้งค่าและล็อกอยู่ในโฟลเดอร์ข้อมูลของระบบและไม่ได้รับผลกระทบ",
    folderPath: "ตำแหน่ง", folderUsed: "พื้นที่ที่ใช้", folderFree: "พื้นที่ว่างในดิสก์", folderMeasuring: "กำลังคำนวณ…", folderRecord: "ไฟล์บันทึกตำแหน่ง",
    folderOpenGames: "เปิดโฟลเดอร์บันทึกเกม", folderOpen: "เปิด",
    folderPortable: "เวอร์ชันพกพาเก็บเอนจินและบันทึกเกมไว้ในโฟลเดอร์โปรแกรมของตัวเอง หากต้องการเปลี่ยนตำแหน่ง ให้ปิดโปรแกรมแล้วย้ายทั้งโฟลเดอร์โปรแกรม",
    folderChangeTitle: "เปลี่ยนตำแหน่ง", folderChangeEmpty: "โฟลเดอร์ยังว่างอยู่ คุณเปลี่ยนไปยังตำแหน่งอื่นได้ หรือใช้โฟลเดอร์เอนจินและบันทึกเกมที่มีอยู่แล้ว",
    folderChangeExisting: "คุณใช้โฟลเดอร์เอนจินและบันทึกเกมที่มีอยู่แล้วในตำแหน่งอื่นได้ บันทึกเกมปัจจุบันจะถูกคัดลอกไป ส่วนเอนจิน โมเดล และไฟล์ตั้งค่าจะไม่ถูกคัดลอก",
    folderChange: "เปลี่ยนตำแหน่ง…", folderUseExisting: "ใช้โฟลเดอร์ที่มีอยู่…", folderUseDefault: "ใช้ตำแหน่งเริ่มต้น", folderRetry: "ลองอีกครั้ง", folderChooseOther: "เลือกตำแหน่งอื่น…",
    folderLeftTitle: "โฟลเดอร์ก่อนหน้า", folderLeftHint: "โปรแกรมไม่อ่านหรือเขียนโฟลเดอร์เหล่านี้อีก เอนจิน โมเดล และบันทึกเกมในนั้นยังอยู่ครบ", folderLeftMissing: "เข้าถึงไม่ได้ในขณะนี้",
    folderPickNew: "เลือกตำแหน่งสำหรับโฟลเดอร์เอนจินและบันทึกเกม", folderPickExisting: "เลือกโฟลเดอร์เอนจินและบันทึกเกมที่มีอยู่",
    folderPlanning: "กำลังตรวจสอบตำแหน่งที่เลือก…",
    folderConfirmNew: "สร้างโฟลเดอร์เอนจินและบันทึกเกม", folderConfirmFound: "ใช้โฟลเดอร์เอนจินและบันทึกเกมที่มีอยู่ที่นี่ไหม", folderConfirmExisting: "ใช้โฟลเดอร์เอนจินและบันทึกเกมที่มีอยู่", folderConfirmDefault: "ใช้ตำแหน่งเริ่มต้น",
    folderConfirmNewText: "โปรแกรมจะสร้างโฟลเดอร์ด้านล่างและใช้ทันที เอนจินและโมเดลที่อยู่ที่อื่นจะไม่ถูกย้าย",
    folderConfirmExistingText: "โปรแกรมจะใช้โฟลเดอร์ด้านล่างพร้อมเอนจิน โมเดล และไฟล์ตั้งค่าในนั้นทันที",
    folderConfirmGames: "จะคัดลอกไฟล์บันทึกเกมปัจจุบัน {0} ไฟล์ไปด้วย โฟลเดอร์เดิมยังคงอยู่เหมือนเดิม",
    folderConfirmUnavailable: "ขณะนี้ใช้โฟลเดอร์เดิมไม่ได้ เอนจินและบันทึกเกมในนั้นจะไม่ถูกนำมาด้วย",
    folderConfirmRemovable: "ตำแหน่งนี้อยู่บนดิสก์แบบถอดได้ เมื่อถอดออก เอนจินในเครื่องจะเริ่มไม่ได้และบันทึกเกมอัตโนมัติไม่ได้", folderConfirmNetwork: "ตำแหน่งนี้อยู่บนโฟลเดอร์ที่แชร์ในเครือข่าย เมื่อขาดการเชื่อมต่อ เอนจินในเครื่องจะเริ่มไม่ได้และบันทึกเกมอัตโนมัติไม่ได้",
    folderMissingEngines: "ไม่พบไฟล์ของรายการเอนจินต่อไปนี้ในโฟลเดอร์ใหม่ จึงเริ่มไม่ได้หลังการเปลี่ยน รายการจะยังคงอยู่:", folderMissingSettings: "ไม่พบไฟล์ของการตั้งค่าต่อไปนี้เช่นกัน:",
    folderSettingAnalysis: "การตั้งค่าการวิเคราะห์แบบละเอียด", folderSettingContribution: "มีส่วนร่วม", folderSettingHumanSl: "โมเดล HumanSL ของโค้ช AI",
    folderCreate: "สร้างและใช้", folderUse: "ใช้โฟลเดอร์นี้",
    folderTaskName: "กำลังเปลี่ยนตำแหน่งจัดเก็บ", folderSaving: "กำลังรอให้บันทึกเกมเสร็จ…", folderChecking: "กำลังตรวจสอบ…", folderCopying: "กำลังคัดลอกบันทึกเกม: {0} / {1}", folderCancelling: "กำลังยกเลิก…",
    folderSwitched: "โฟลเดอร์ที่ใช้อยู่: {0}", folderCancelled: "ยกเลิกแล้ว ยังใช้โฟลเดอร์เดิม", folderRemaining: "ลบไฟล์ที่คัดลอกต่อไปนี้ไม่ได้ คุณลบเองได้:",
    folderRefused: "ไม่ได้เปลี่ยนตำแหน่งจัดเก็บ", folderCannot: "ขณะนี้เปลี่ยนตำแหน่งไม่ได้: {0}",
    folderNoLocks: "โฟลเดอร์ข้อมูลของเครื่องนี้ไม่รองรับการล็อกไฟล์ จึงยืนยันไม่ได้ว่าไม่มีหน้าต่างอื่นใช้ไฟล์เหล่านี้อยู่ ({0})",
    folderBusy: "โปรดจบงานต่อไปนี้ก่อน:", folderOtherProcess: "ยังมีหน้าต่างอื่นของโปรแกรมนี้ทำงานอยู่ โปรดปิดก่อนแล้วลองอีกครั้ง",
    folderDataMove: "ยังย้ายข้อมูลของเวอร์ชัน 0.1.0 ไม่เสร็จ ให้เริ่มโปรแกรมใหม่ แล้วเปลี่ยนตำแหน่งเมื่อย้ายเสร็จแล้ว", folderArrangement: "ยังจัดระเบียบไฟล์ตอนเริ่มโปรแกรมไม่เสร็จ ให้เริ่มโปรแกรมใหม่ แล้วเปลี่ยนตำแหน่งเมื่อจัดเสร็จแล้ว",
    folderNotEmpty: "โฟลเดอร์ปัจจุบันมีเอนจิน บันทึกเกม หรือไฟล์อื่นอยู่แล้ว จึงเปลี่ยนไปใช้โฟลเดอร์ว่างไม่ได้ ให้ใช้โฟลเดอร์เอนจินและบันทึกเกมที่มีอยู่แทน",
    folderLinks: "ในโฟลเดอร์บันทึกเกมมีลิงก์ซึ่งจะไม่ถูกคัดลอก โปรดย้ายหรือลบออกก่อน:", folderStale: "มีการเปลี่ยนแปลงระหว่างนี้ โปรดเลือกตำแหน่งอีกครั้ง", folderFailed: "เปลี่ยนไม่ได้ ยังใช้โฟลเดอร์เดิม ({0})",
    placeCurrent: "นี่คือโฟลเดอร์ที่ใช้อยู่", placeInsideCurrent: "ตำแหน่งที่เลือกอยู่ในโฟลเดอร์ที่ใช้อยู่ โปรดเลือกตำแหน่งอื่น", placeHoldsCurrent: "โฟลเดอร์ที่ใช้อยู่อยู่ภายในโฟลเดอร์ที่เลือก โปรดเลือกตำแหน่งอื่น",
    placeInsideProgram: "ตำแหน่งที่เลือกอยู่ในโฟลเดอร์โปรแกรม และจะได้รับผลกระทบเมื่ออัปเดตหรือลบโปรแกรม: {0}", placeInsideSystem: "ตำแหน่งที่เลือกอยู่ในโฟลเดอร์ข้อมูลของระบบ: {0}",
    placeCharacter: "พาธมีอักขระ “{0}” ซึ่งใช้ในคำสั่งเอนจินไม่ได้ โปรดเลือกตำแหน่งอื่นหรือเปลี่ยนชื่อโฟลเดอร์ก่อน", placeEncoding: "พาธมีอักขระที่ใช้ในคำสั่งเอนจินไม่ได้ โปรดเลือกตำแหน่งอื่นหรือเปลี่ยนชื่อโฟลเดอร์ก่อน",
    placeNotMarked: "ที่นี่ไม่มีโฟลเดอร์เอนจินและบันทึกเกม โปรดเลือกโฟลเดอร์ที่โปรแกรมนี้เคยใช้ หรือโฟลเดอร์ที่มีโฟลเดอร์นั้นอยู่", placeTaken: "มีโฟลเดอร์หรือไฟล์ชื่อเดียวกันอยู่แล้วและมีเนื้อหาอื่น โปรดเลือกตำแหน่งอื่น: {0}",
    placeUnreadable: "อ่านตำแหน่งที่เลือกไม่ได้ ({0})", placeNotWritable: "เขียนลงตำแหน่งที่เลือกไม่ได้ ({0})",
    problemTitle: "ใช้โฟลเดอร์เอนจินและบันทึกเกมไม่ได้", problemMissing: "ไม่พบโฟลเดอร์นี้ ดิสก์ที่เก็บโฟลเดอร์อาจไม่ได้เชื่อมต่ออยู่", problemNotMarked: "โฟลเดอร์ในตำแหน่งนี้ไม่ใช่โฟลเดอร์เอนจินและบันทึกเกมของโปรแกรมนี้",
    problemUnreadable: "อ่านโฟลเดอร์นี้ไม่ได้ ({0})", problemRecord: "อ่านไฟล์ที่บันทึกตำแหน่งของโฟลเดอร์ไม่ได้ จึงไม่ทราบว่าเอนจินและบันทึกเกมอยู่ที่ใด ไฟล์ยังคงอยู่เหมือนเดิม ({0})",
    problemEffect: "จนกว่าจะใช้ได้อีกครั้ง จะเริ่มเอนจินในเครื่อง ดาวน์โหลดเอนจิน หรือบันทึกเกมอัตโนมัติไม่ได้ เอนจินระยะไกลและการดูหรือแก้ไขบันทึกเกมยังใช้ได้ตามปกติ", problemStill: "ยังใช้ไม่ได้",
    taskGame: "เกมกับเอนจิน", taskEngineMatch: "เกมเอนจิน", taskCoach: "โค้ช AI", taskBatch: "วิเคราะห์เป็นชุด", taskAutoAnalysis: "วิเคราะห์อัตโนมัติ", taskDeepAnalysis: "วิเคราะห์แบบละเอียด", taskTuning: "วัดความเร็วหรือปรับประสิทธิภาพ", taskStrength: "การประมาณความแข็งแกร่ง", taskContribution: "มีส่วนร่วม",
    taskDownload: "ดาวน์โหลด", taskInstall: "ติดตั้ง", taskImport: "นำเข้า", taskEngineCheck: "ตรวจสอบเอนจิน", taskFoxAi: "เชื่อมต่อ Fox โดยตรง", taskWebTrial: "ลองเดินบนเว็บ", taskBoardSync: "การซิงโครไนซ์บอร์ดใช้เอนจินอยู่", taskSetupMode: "จัดวางหมาก",
  },
});

/** A text, and the items it is about on lines of their own. */
export interface Listed { text: string; items: string[] }

export function problemText(problem: FolderProblem): string {
  switch (problem.type) {
    case "Missing": return product("problemMissing");
    case "NotMarked": return product("problemNotMarked");
    case "Unreadable": return product("problemUnreadable", problem.detail);
    case "Record": return product("problemRecord", problem.detail);
  }
}

function placeText(refusal: PlaceRefusal): string {
  switch (refusal.type) {
    case "Current": return product("placeCurrent");
    case "InsideCurrent": return product("placeInsideCurrent");
    case "HoldsCurrent": return product("placeHoldsCurrent");
    case "InsideProgram": return product("placeInsideProgram", refusal.folder);
    case "InsideSystem": return product("placeInsideSystem", refusal.folder);
    case "Character": {
      const character = refusal.character;
      // A control character shows nothing: it is named by its code.
      return character === null ? product("placeEncoding")
        : product("placeCharacter", character < " " || character === "\x7f" ? `U+${character.charCodeAt(0).toString(16).toUpperCase().padStart(4, "0")}` : character);
    }
    case "NotMarked": return product("placeNotMarked");
    case "Taken": return product("placeTaken", refusal.path);
    case "Unreadable": return product("placeUnreadable", refusal.detail);
    case "NotWritable": return product("placeNotWritable", refusal.detail);
  }
}

const TASKS: Record<FolderTask, string> = {
  Game: "taskGame", EngineMatch: "taskEngineMatch", Coach: "taskCoach", Batch: "taskBatch", AutoAnalysis: "taskAutoAnalysis", DeepAnalysis: "taskDeepAnalysis",
  Tuning: "taskTuning", Strength: "taskStrength", Contribution: "taskContribution", Download: "taskDownload", Install: "taskInstall", Import: "taskImport",
  EngineCheck: "taskEngineCheck", FoxAi: "taskFoxAi", WebTrial: "taskWebTrial", BoardSync: "taskBoardSync", SetupMode: "taskSetupMode",
};

export function refusalText(refusal: FolderRefusal): Listed {
  const only = (text: string): Listed => ({ text, items: [] });
  switch (refusal.type) {
    case "Portable": return only(product("folderPortable"));
    case "NoLocks": return only(product("folderNoLocks", refusal.detail));
    case "Busy": return { text: product("folderBusy"), items: refusal.tasks.map((task) => product(TASKS[task])) };
    case "OtherProcess": return only(product("folderOtherProcess"));
    case "DataMoveUnfinished": return only(product("folderDataMove"));
    case "ArrangementUnfinished": return only(product("folderArrangement"));
    case "NotEmpty": return only(product("folderNotEmpty"));
    case "Place": return only(`${placeText(refusal.refusal)}\n${refusal.path}`);
    case "Links": return { text: product("folderLinks"), items: refusal.paths };
    case "Stale": return only(product("folderStale"));
    case "Failed": return only(product("folderFailed", refusal.detail));
  }
}

const SETTINGS: Record<FolderSetting, string> = { Analysis: "folderSettingAnalysis", Contribution: "folderSettingContribution", HumanSl: "folderSettingHumanSl" };
export function settingName(setting: FolderSetting): string { return product(SETTINGS[setting]); }

/** What the change under way does now. */
export function phaseText(task: FolderTaskView): string {
  switch (task.phase) {
    case "Saving": return product("folderSaving");
    case "Checking": return product("folderChecking");
    case "Copying": return product("folderCopying", String(task.done), String(task.total));
    case "Cancelling": return product("folderCancelling");
  }
}

/** The status line after a change. */
export function endText(end: FolderEnd): string {
  switch (end.type) {
    case "Switched": return product("folderSwitched", end.path);
    case "Cancelled": return product("folderCancelled");
    case "Refused": return product("folderRefused");
  }
}
