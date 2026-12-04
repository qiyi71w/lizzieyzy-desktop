// 引擎包: the engine packages for this platform, one row each, with offline import. Each row names
// the hardware it is for, its state (正在使用, 已安装 or 正在下载) and the one next step; the rest
// is behind 详情. A download or import ends with the engine check the core runs after installing.
import type { Asset, CapabilityStatus, ExperimentalBackend, InstalledPackage, MissingDependency, PackageOption, RecommendationReason, ResourceOutcome, ResourceResult, ResourcesView, ResourceTaskView, RuntimeRequirement, UncheckedRequirement } from "../contract/generated";
import { icon } from "../design/icons";
import { ask, confirm, message } from "../dialogs";
import { segmented } from "../engine/controls";
import { diagnosisText } from "../engine/diagnosis";
import { product, registerProduct, t } from "../i18n";
import { locateControl } from "../search/highlight";
import { tagged, type SetupCard, type SetupContext } from "./card";
import { assetBackends, currentPackage, downloadPackage, packageTarget, planSetup, resourceCommand, resourceView, setupBusy, setupHealthy, setupVerified, starts, taskPlace, taskSpot } from "./dialog";
import { action, node, resourceText, row, section, selectField, size } from "./setupText";

registerProduct({
  ZhCn: {
    pkgLead: "引擎包是 KataGo 引擎程序。下载只安装文件，不改变当前使用的引擎；下载完会自动检查 KataGo 版本，再用「使用此配置…」设为引擎。",
    pkgOffline: "离线安装", pkgOfflineHint: "导入事先下载好的引擎包 ZIP（下载地址见各包的「详情」）。只接受与内置目录一致的官方包。",
    pkgImportIntro: "选择事先下载好的引擎包 ZIP，用于没有网络时安装。只接受与内置目录里本平台引擎包完全一致的文件（大小和 SHA-256 都相同），其他文件不会安装。安装后会自动检查 KataGo 版本，不改变引擎配置。",
    pkgImportKind: "这个 ZIP 是", pkgChooseZip: "选择 ZIP 文件…",
    pkgRecheck: "重新检查本机", pkgRecheckHint: "重新检测本机硬件，并重新读取已安装的引擎、权重和配置。", pkgInspectDone: "本机检查完成。",
    pkgExperimentalNote: "本应用未完整验证这些后端。下载前请确认显卡型号与括号里的一致。", pkgNone: "没有适用于此平台的引擎包。",
    pkgInUse: "正在使用", pkgDownloading: "正在下载", pkgDetails: "详情", pkgReinstall: "重新安装",
    pkgReinstallConfirm: "重新下载并安装 {0}（{1}）？安装后会自动检查 KataGo 版本；引擎配置不变。", pkgViewInPage: "在引擎包页查看",
    pkgRunsOn: "运行于", pkgGpu: "显卡", pkgNpu: "NPU", pkgPrevious: "本机装的是旧版本", pkgCheckFailed: "启动检查未通过：{0}",
    pkgNoConfig: "缺少 GTP 配置（configs/gtp.cfg），重新安装此引擎包会补上。", pkgLocation: "安装位置",
    pkgInstalledChecked: "引擎包已安装，KataGo 版本检查通过。用「使用此配置…」设为引擎。", pkgInstalledCheckFailed: "引擎包已安装，但 KataGo 启动检查没有通过。",
    pkgInUseInstalledChecked: "引擎包已安装，KataGo 版本检查通过。",
    pkgCpuAvx2: "CPU（支持 AVX2 的处理器）", pkgCpu: "CPU（兼容所有处理器，较慢）", pkgOpencl: "OpenCL（多数独立显卡和核显）",
    pkgNvidia: "NVIDIA 显卡（CUDA）", pkgNvidiaVersion: "NVIDIA 显卡（CUDA {0}）", pkgTensorRt: "TensorRT（NVIDIA RTX 30 系及以下更快）",
    pkgDirectMl: "DirectML（任何 DirectX 12 显卡）", pkgOpenVino: "OpenVINO（Intel 显卡或 NPU）",
    pkgRocm103: "ROCm gfx103X（AMD RX 6000 系列）", pkgRocm110: "ROCm gfx110X（AMD RX 7000 系列）", pkgRocm1151: "ROCm gfx1151（AMD Ryzen AI Max 核显）", pkgRocm120: "ROCm gfx120X（AMD RX 9000 系列）",
    pkgMetalArm: "Apple 芯片的 Mac（Metal）", pkgMetalIntel: "Intel 处理器的 Mac（Metal）",
    pkgCheckNvidia: "检查英伟达整合包（CUDA／cuDNN）", pkgCheckNvidiaHint: "「检查英伟达整合包」只下载缺少的 CUDA／cuDNN 运行库（约 1.8 GB），运行库齐全时不可用。",
    pkgRepairHint: "「修复 TensorRT」重新安装 CUDA 引擎包（HumanSL CUDA companion）、TensorRT 引擎包和 TensorRT 运行库，需要时下载，共约 3.7 GB；不改变引擎配置。",
    pkgNvidiaRuntimeMissing: "缺少 {0}。用下方「检查英伟达整合包」下载；如果已在这台电脑上安装，请把这些文件所在的文件夹加入系统 PATH，然后重启本应用。",
  },
  ZhTw: {
    pkgLead: "引擎套件是 KataGo 引擎程式。下載只安裝檔案，不改變目前使用的引擎；下載完會自動檢查 KataGo 版本，再用「使用此設定…」設為引擎。",
    pkgOffline: "離線安裝", pkgOfflineHint: "匯入事先下載好的引擎套件 ZIP（下載網址見各套件的「詳情」）。只接受與內建目錄一致的官方套件。",
    pkgImportIntro: "選擇事先下載好的引擎套件 ZIP，用於沒有網路時安裝。只接受與內建目錄裡本平台引擎套件完全一致的檔案（大小和 SHA-256 都相同），其他檔案不會安裝。安裝後會自動檢查 KataGo 版本，不改變引擎設定。",
    pkgImportKind: "這個 ZIP 是", pkgChooseZip: "選擇 ZIP 檔案…",
    pkgRecheck: "重新檢查本機", pkgRecheckHint: "重新偵測本機硬體，並重新讀取已安裝的引擎、權重和設定。", pkgInspectDone: "本機檢查完成。",
    pkgExperimentalNote: "本應用程式未完整驗證這些後端。下載前請確認顯示卡型號與括號裡的一致。", pkgNone: "沒有適用此平台的引擎套件。",
    pkgInUse: "使用中", pkgDownloading: "正在下載", pkgDetails: "詳情", pkgReinstall: "重新安裝",
    pkgReinstallConfirm: "重新下載並安裝 {0}（{1}）？安裝後會自動檢查 KataGo 版本；引擎設定不變。", pkgViewInPage: "在引擎套件頁查看",
    pkgRunsOn: "執行於", pkgGpu: "顯示卡", pkgNpu: "NPU", pkgPrevious: "本機裝的是舊版本", pkgCheckFailed: "啟動檢查未通過：{0}",
    pkgNoConfig: "缺少 GTP 設定（configs/gtp.cfg），重新安裝此引擎套件會補上。", pkgLocation: "安裝位置",
    pkgInstalledChecked: "引擎套件已安裝，KataGo 版本檢查通過。用「使用此設定…」設為引擎。", pkgInstalledCheckFailed: "引擎套件已安裝，但 KataGo 啟動檢查沒有通過。",
    pkgInUseInstalledChecked: "引擎套件已安裝，KataGo 版本檢查通過。",
    pkgCpuAvx2: "CPU（支援 AVX2 的處理器）", pkgCpu: "CPU（相容所有處理器，較慢）", pkgOpencl: "OpenCL（多數獨立顯示卡和內顯）",
    pkgNvidia: "NVIDIA 顯示卡（CUDA）", pkgNvidiaVersion: "NVIDIA 顯示卡（CUDA {0}）", pkgTensorRt: "TensorRT（NVIDIA RTX 30 系列及以下更快）",
    pkgDirectMl: "DirectML（任何 DirectX 12 顯示卡）", pkgOpenVino: "OpenVINO（Intel 顯示卡或 NPU）",
    pkgRocm103: "ROCm gfx103X（AMD RX 6000 系列）", pkgRocm110: "ROCm gfx110X（AMD RX 7000 系列）", pkgRocm1151: "ROCm gfx1151（AMD Ryzen AI Max 內顯）", pkgRocm120: "ROCm gfx120X（AMD RX 9000 系列）",
    pkgMetalArm: "Apple 晶片的 Mac（Metal）", pkgMetalIntel: "Intel 處理器的 Mac（Metal）",
    pkgCheckNvidia: "檢查 NVIDIA 套件（CUDA／cuDNN）", pkgCheckNvidiaHint: "「檢查 NVIDIA 套件」只下載缺少的 CUDA／cuDNN 執行庫（約 1.8 GB），執行庫齊全時不可用。",
    pkgRepairHint: "「修復 TensorRT」重新安裝 CUDA 引擎套件（HumanSL CUDA companion）、TensorRT 引擎套件和 TensorRT 執行庫，需要時下載，共約 3.7 GB；不改變引擎設定。",
    pkgNvidiaRuntimeMissing: "缺少 {0}。用下方「檢查 NVIDIA 套件」下載；如果已在這台電腦上安裝，請把這些檔案所在的資料夾加入系統 PATH，然後重新啟動本應用程式。",
  },
  EnUs: {
    pkgLead: "Engine packages are KataGo engine programs. A download installs the files only and leaves the engine in use as it is; each downloaded package gets a KataGo version check. Make it your engine with “Use this setup…”.",
    pkgOffline: "Offline install", pkgOfflineHint: "Import an engine package ZIP you downloaded earlier (each package’s Details give its download address). Only official packages that match the built-in catalog are accepted.",
    pkgImportIntro: "Choose an engine package ZIP you downloaded earlier, to install without a network connection. Only a file identical to one of this platform’s packages in the built-in catalog (same size and SHA-256) is accepted; any other file is not installed. Once installed, KataGo’s version is checked; engine profiles are not changed.",
    pkgImportKind: "This ZIP is", pkgChooseZip: "Choose ZIP file…",
    pkgRecheck: "Check this computer again", pkgRecheckHint: "Detect this computer’s hardware again and reread the installed engines, weights and configurations.", pkgInspectDone: "Finished checking this computer.",
    pkgExperimentalNote: "This app has not fully verified these backends. Before downloading, check that your graphics card matches the one in brackets.", pkgNone: "No engine package is available for this platform.",
    pkgInUse: "In use", pkgDownloading: "Downloading", pkgDetails: "Details", pkgReinstall: "Reinstall",
    pkgReinstallConfirm: "Download and install {0} ({1}) again? KataGo’s version is checked afterwards; engine profiles are not changed.", pkgViewInPage: "Show in Engine packages",
    pkgRunsOn: "Runs on", pkgGpu: "GPU", pkgNpu: "NPU", pkgPrevious: "an older version is installed", pkgCheckFailed: "Start-up check failed: {0}",
    pkgNoConfig: "The GTP config (configs/gtp.cfg) is missing; reinstalling this package restores it.", pkgLocation: "Location",
    pkgInstalledChecked: "The engine package is installed and KataGo passed the version check. Make it your engine with “Use this setup…”.", pkgInstalledCheckFailed: "The engine package is installed, but KataGo did not pass the start-up check.",
    pkgInUseInstalledChecked: "The engine package is installed and KataGo passed the version check.",
    pkgCpuAvx2: "CPU (processors with AVX2)", pkgCpu: "CPU (any processor, slower)", pkgOpencl: "OpenCL (most dedicated and integrated GPUs)",
    pkgNvidia: "NVIDIA GPU (CUDA)", pkgNvidiaVersion: "NVIDIA GPU (CUDA {0})", pkgTensorRt: "TensorRT (faster on NVIDIA RTX 30 series and earlier)",
    pkgDirectMl: "DirectML (any DirectX 12 GPU)", pkgOpenVino: "OpenVINO (Intel GPU or NPU)",
    pkgRocm103: "ROCm gfx103X (AMD RX 6000 series)", pkgRocm110: "ROCm gfx110X (AMD RX 7000 series)", pkgRocm1151: "ROCm gfx1151 (AMD Ryzen AI Max integrated GPU)", pkgRocm120: "ROCm gfx120X (AMD RX 9000 series)",
    pkgMetalArm: "Mac with Apple silicon (Metal)", pkgMetalIntel: "Mac with an Intel processor (Metal)",
    pkgCheckNvidia: "Check NVIDIA package (CUDA/cuDNN)", pkgCheckNvidiaHint: "Check NVIDIA package downloads only the missing CUDA/cuDNN runtime (about 1.8 GB); it is unavailable while the runtime is complete.",
    pkgRepairHint: "Repair TensorRT reinstalls the CUDA engine package (HumanSL CUDA companion), the TensorRT engine package and the TensorRT runtime, downloading them as needed (about 3.7 GB in all); engine profiles are not changed.",
    pkgNvidiaRuntimeMissing: "Missing {0}. Download them with Check NVIDIA package below; if they are already installed on this computer, add the folder that holds them to the system PATH, then restart this app.",
  },
  JaJp: {
    pkgLead: "エンジンパッケージは KataGo のエンジンプログラムです。ダウンロードはファイルをインストールするだけで、使用中のエンジンは変わりません。ダウンロード後に KataGo のバージョンを自動で確認します。エンジンとして使うには「この設定を使用…」を押します。",
    pkgOffline: "オフラインインストール", pkgOfflineHint: "事前にダウンロードしたエンジンパッケージの ZIP をインポートします（ダウンロード先は各パッケージの「詳細」にあります）。内蔵カタログと一致する公式パッケージのみ受け付けます。",
    pkgImportIntro: "ネットワークがない環境でインストールするために、事前にダウンロードしたエンジンパッケージの ZIP を選びます。内蔵カタログにあるこのプラットフォームのパッケージと完全に同じファイル（サイズと SHA-256 が一致）だけを受け付け、それ以外はインストールしません。インストール後に KataGo のバージョンを自動で確認します。エンジンプロファイルは変わりません。",
    pkgImportKind: "この ZIP の種類", pkgChooseZip: "ZIP ファイルを選択…",
    pkgRecheck: "このコンピューターを再確認", pkgRecheckHint: "このコンピューターのハードウェアを再検出し、インストール済みのエンジン、重み、設定を読み直します。", pkgInspectDone: "このコンピューターの確認が完了しました。",
    pkgExperimentalNote: "このアプリはこれらのバックエンドを十分に検証していません。ダウンロードする前に、お使いのグラフィックカードが括弧内のものと一致するか確認してください。", pkgNone: "このプラットフォーム向けのエンジンパッケージはありません。",
    pkgInUse: "使用中", pkgDownloading: "ダウンロード中", pkgDetails: "詳細", pkgReinstall: "再インストール",
    pkgReinstallConfirm: "{0}（{1}）をもう一度ダウンロードしてインストールしますか？インストール後に KataGo のバージョンを確認します。エンジンプロファイルは変わりません。", pkgViewInPage: "エンジンパッケージで表示",
    pkgRunsOn: "実行先", pkgGpu: "GPU", pkgNpu: "NPU", pkgPrevious: "古いバージョンがインストール済み", pkgCheckFailed: "起動チェックに失敗しました：{0}",
    pkgNoConfig: "GTP 設定（configs/gtp.cfg）がありません。このパッケージを再インストールすると復元されます。", pkgLocation: "インストール先",
    pkgInstalledChecked: "エンジンパッケージをインストールしました。KataGo のバージョン確認に成功しました。エンジンとして使うには「この設定を使用…」を押します。", pkgInstalledCheckFailed: "エンジンパッケージはインストールしましたが、KataGo の起動チェックに失敗しました。",
    pkgInUseInstalledChecked: "エンジンパッケージをインストールしました。KataGo のバージョン確認に成功しました。",
    pkgCpuAvx2: "CPU（AVX2 対応プロセッサー）", pkgCpu: "CPU（すべてのプロセッサーに対応、低速）", pkgOpencl: "OpenCL（ほとんどの単体 GPU と内蔵 GPU）",
    pkgNvidia: "NVIDIA GPU（CUDA）", pkgNvidiaVersion: "NVIDIA GPU（CUDA {0}）", pkgTensorRt: "TensorRT（NVIDIA RTX 30 シリーズ以前で高速）",
    pkgDirectMl: "DirectML（DirectX 12 対応の GPU）", pkgOpenVino: "OpenVINO（Intel GPU または NPU）",
    pkgRocm103: "ROCm gfx103X（AMD RX 6000 シリーズ）", pkgRocm110: "ROCm gfx110X（AMD RX 7000 シリーズ）", pkgRocm1151: "ROCm gfx1151（AMD Ryzen AI Max 内蔵 GPU）", pkgRocm120: "ROCm gfx120X（AMD RX 9000 シリーズ）",
    pkgMetalArm: "Apple シリコン搭載の Mac（Metal）", pkgMetalIntel: "Intel プロセッサー搭載の Mac（Metal）",
    pkgCheckNvidia: "NVIDIA パッケージを確認（CUDA／cuDNN）", pkgCheckNvidiaHint: "「NVIDIA パッケージを確認」は不足している CUDA／cuDNN ランタイム（約 1.8 GB）だけをダウンロードします。ランタイムがそろっているときは使えません。",
    pkgRepairHint: "「TensorRT を修復」は CUDA エンジンパッケージ（HumanSL CUDA companion）、TensorRT エンジンパッケージ、TensorRT ランタイムを再インストールします。必要に応じてダウンロードし、合計約 3.7 GB です。エンジンプロファイルは変わりません。",
    pkgNvidiaRuntimeMissing: "{0} がありません。下の「NVIDIA パッケージを確認」でダウンロードしてください。すでにこのコンピューターにインストールしている場合は、これらのファイルがあるフォルダーをシステムの PATH に追加してから、このアプリを再起動してください。",
  },
  KoKr: {
    pkgLead: "엔진 패키지는 KataGo 엔진 프로그램입니다. 다운로드는 파일만 설치하며 사용 중인 엔진은 바뀌지 않습니다. 다운로드가 끝나면 KataGo 버전을 자동으로 확인합니다. 엔진으로 쓰려면 「이 설정 사용…」을 누르세요.",
    pkgOffline: "오프라인 설치", pkgOfflineHint: "미리 다운로드한 엔진 패키지 ZIP을 가져옵니다(다운로드 주소는 각 패키지의 「자세히」에 있습니다). 내장 목록과 일치하는 공식 패키지만 받습니다.",
    pkgImportIntro: "네트워크 없이 설치하려고 미리 다운로드한 엔진 패키지 ZIP을 고릅니다. 내장 목록에 있는 이 플랫폼의 패키지와 완전히 같은 파일(크기와 SHA-256 일치)만 받으며, 다른 파일은 설치하지 않습니다. 설치 후 KataGo 버전을 자동으로 확인하며 엔진 프로필은 바뀌지 않습니다.",
    pkgImportKind: "이 ZIP의 종류", pkgChooseZip: "ZIP 파일 선택…",
    pkgRecheck: "이 컴퓨터 다시 확인", pkgRecheckHint: "이 컴퓨터의 하드웨어를 다시 감지하고 설치된 엔진, 가중치, 설정을 다시 읽습니다.", pkgInspectDone: "이 컴퓨터 확인을 마쳤습니다.",
    pkgExperimentalNote: "이 앱은 이 백엔드들을 충분히 검증하지 않았습니다. 다운로드하기 전에 그래픽 카드가 괄호 안의 것과 같은지 확인하세요.", pkgNone: "이 플랫폼용 엔진 패키지가 없습니다.",
    pkgInUse: "사용 중", pkgDownloading: "다운로드 중", pkgDetails: "자세히", pkgReinstall: "다시 설치",
    pkgReinstallConfirm: "{0}({1})을(를) 다시 다운로드해 설치할까요? 설치 후 KataGo 버전을 확인하며 엔진 프로필은 바뀌지 않습니다.", pkgViewInPage: "엔진 패키지에서 보기",
    pkgRunsOn: "실행 장치", pkgGpu: "GPU", pkgNpu: "NPU", pkgPrevious: "이전 버전이 설치됨", pkgCheckFailed: "실행 확인 실패: {0}",
    pkgNoConfig: "GTP 설정(configs/gtp.cfg)이 없습니다. 이 패키지를 다시 설치하면 복구됩니다.", pkgLocation: "설치 위치",
    pkgInstalledChecked: "엔진 패키지를 설치했고 KataGo 버전 확인을 통과했습니다. 엔진으로 쓰려면 「이 설정 사용…」을 누르세요.", pkgInstalledCheckFailed: "엔진 패키지는 설치했지만 KataGo 실행 확인에 실패했습니다.",
    pkgInUseInstalledChecked: "엔진 패키지를 설치했고 KataGo 버전 확인을 통과했습니다.",
    pkgCpuAvx2: "CPU(AVX2 지원 프로세서)", pkgCpu: "CPU(모든 프로세서 호환, 느림)", pkgOpencl: "OpenCL(대부분의 외장·내장 그래픽)",
    pkgNvidia: "NVIDIA 그래픽 카드(CUDA)", pkgNvidiaVersion: "NVIDIA 그래픽 카드(CUDA {0})", pkgTensorRt: "TensorRT(NVIDIA RTX 30 시리즈 이하에서 더 빠름)",
    pkgDirectMl: "DirectML(DirectX 12 지원 그래픽 카드)", pkgOpenVino: "OpenVINO(Intel 그래픽 또는 NPU)",
    pkgRocm103: "ROCm gfx103X(AMD RX 6000 시리즈)", pkgRocm110: "ROCm gfx110X(AMD RX 7000 시리즈)", pkgRocm1151: "ROCm gfx1151(AMD Ryzen AI Max 내장 그래픽)", pkgRocm120: "ROCm gfx120X(AMD RX 9000 시리즈)",
    pkgMetalArm: "Apple 실리콘 Mac(Metal)", pkgMetalIntel: "Intel 프로세서 Mac(Metal)",
    pkgCheckNvidia: "NVIDIA 패키지 확인(CUDA/cuDNN)", pkgCheckNvidiaHint: "「NVIDIA 패키지 확인」은 없는 CUDA/cuDNN 런타임(약 1.8 GB)만 다운로드하며, 런타임이 모두 있으면 쓸 수 없습니다.",
    pkgRepairHint: "「TensorRT 복구」는 CUDA 엔진 패키지(HumanSL CUDA companion), TensorRT 엔진 패키지, TensorRT 런타임을 다시 설치하며 필요하면 다운로드합니다(모두 약 3.7 GB). 엔진 프로필은 바뀌지 않습니다.",
    pkgNvidiaRuntimeMissing: "{0}이(가) 없습니다. 아래 「NVIDIA 패키지 확인」으로 다운로드하세요. 이미 이 컴퓨터에 설치했다면 이 파일이 있는 폴더를 시스템 PATH에 추가한 뒤 앱을 다시 시작하세요.",
  },
  ThTh: {
    pkgLead: "แพ็กเกจเอนจินคือโปรแกรมเอนจิน KataGo การดาวน์โหลดจะติดตั้งเฉพาะไฟล์ ไม่เปลี่ยนเอนจินที่ใช้อยู่ เมื่อดาวน์โหลดเสร็จจะตรวจสอบเวอร์ชัน KataGo โดยอัตโนมัติ จากนั้นกด “ใช้การตั้งค่านี้…” เพื่อใช้เป็นเอนจิน",
    pkgOffline: "ติดตั้งแบบออฟไลน์", pkgOfflineHint: "นำเข้าไฟล์ ZIP ของแพ็กเกจเอนจินที่ดาวน์โหลดไว้ก่อน (ที่อยู่ดาวน์โหลดอยู่ใน “รายละเอียด” ของแต่ละแพ็กเกจ) รับเฉพาะแพ็กเกจทางการที่ตรงกับแค็ตตาล็อกในตัว",
    pkgImportIntro: "เลือกไฟล์ ZIP ของแพ็กเกจเอนจินที่ดาวน์โหลดไว้ก่อน เพื่อติดตั้งโดยไม่ต้องใช้เครือข่าย รับเฉพาะไฟล์ที่ตรงกับแพ็กเกจของแพลตฟอร์มนี้ในแค็ตตาล็อกในตัวทุกประการ (ขนาดและ SHA-256 ตรงกัน) ไฟล์อื่นจะไม่ถูกติดตั้ง หลังติดตั้งจะตรวจสอบเวอร์ชัน KataGo โดยอัตโนมัติ และไม่เปลี่ยนโปรไฟล์เอนจิน",
    pkgImportKind: "ZIP นี้คือ", pkgChooseZip: "เลือกไฟล์ ZIP…",
    pkgRecheck: "ตรวจสอบเครื่องนี้อีกครั้ง", pkgRecheckHint: "ตรวจหาฮาร์ดแวร์ของเครื่องนี้อีกครั้ง และอ่านเอนจิน โมเดล และการตั้งค่าที่ติดตั้งไว้ใหม่", pkgInspectDone: "ตรวจสอบเครื่องนี้เสร็จแล้ว",
    pkgExperimentalNote: "แอปนี้ยังไม่ได้ตรวจสอบแบ็กเอนด์เหล่านี้อย่างครบถ้วน ก่อนดาวน์โหลดโปรดตรวจว่าการ์ดจอของคุณตรงกับที่ระบุในวงเล็บ", pkgNone: "ไม่มีแพ็กเกจเอนจินสำหรับแพลตฟอร์มนี้",
    pkgInUse: "กำลังใช้", pkgDownloading: "กำลังดาวน์โหลด", pkgDetails: "รายละเอียด", pkgReinstall: "ติดตั้งใหม่",
    pkgReinstallConfirm: "ดาวน์โหลดและติดตั้ง {0} ({1}) อีกครั้งหรือไม่ หลังติดตั้งจะตรวจสอบเวอร์ชัน KataGo และไม่เปลี่ยนโปรไฟล์เอนจิน", pkgViewInPage: "ดูในแพ็กเกจเอนจิน",
    pkgRunsOn: "ทำงานบน", pkgGpu: "GPU", pkgNpu: "NPU", pkgPrevious: "ติดตั้งเวอร์ชันเก่าไว้", pkgCheckFailed: "ตรวจสอบการเริ่มทำงานไม่ผ่าน: {0}",
    pkgNoConfig: "ไม่มีการตั้งค่า GTP (configs/gtp.cfg) ติดตั้งแพ็กเกจนี้ใหม่เพื่อกู้คืน", pkgLocation: "ตำแหน่งติดตั้ง",
    pkgInstalledChecked: "ติดตั้งแพ็กเกจเอนจินแล้ว และ KataGo ผ่านการตรวจสอบเวอร์ชัน กด “ใช้การตั้งค่านี้…” เพื่อใช้เป็นเอนจิน", pkgInstalledCheckFailed: "ติดตั้งแพ็กเกจเอนจินแล้ว แต่ KataGo ไม่ผ่านการตรวจสอบการเริ่มทำงาน",
    pkgInUseInstalledChecked: "ติดตั้งแพ็กเกจเอนจินแล้ว และ KataGo ผ่านการตรวจสอบเวอร์ชัน",
    pkgCpuAvx2: "CPU (โปรเซสเซอร์ที่รองรับ AVX2)", pkgCpu: "CPU (ใช้ได้กับทุกโปรเซสเซอร์ ช้ากว่า)", pkgOpencl: "OpenCL (การ์ดจอแยกและการ์ดจอออนบอร์ดส่วนใหญ่)",
    pkgNvidia: "การ์ดจอ NVIDIA (CUDA)", pkgNvidiaVersion: "การ์ดจอ NVIDIA (CUDA {0})", pkgTensorRt: "TensorRT (เร็วกว่าบน NVIDIA RTX 30 ซีรีส์และรุ่นก่อน)",
    pkgDirectMl: "DirectML (การ์ดจอที่รองรับ DirectX 12)", pkgOpenVino: "OpenVINO (Intel GPU หรือ NPU)",
    pkgRocm103: "ROCm gfx103X (AMD RX 6000 ซีรีส์)", pkgRocm110: "ROCm gfx110X (AMD RX 7000 ซีรีส์)", pkgRocm1151: "ROCm gfx1151 (การ์ดจอออนบอร์ด AMD Ryzen AI Max)", pkgRocm120: "ROCm gfx120X (AMD RX 9000 ซีรีส์)",
    pkgMetalArm: "Mac ที่ใช้ชิป Apple (Metal)", pkgMetalIntel: "Mac ที่ใช้โปรเซสเซอร์ Intel (Metal)",
    pkgCheckNvidia: "ตรวจสอบแพ็กเกจ NVIDIA (CUDA/cuDNN)", pkgCheckNvidiaHint: "“ตรวจสอบแพ็กเกจ NVIDIA” จะดาวน์โหลดเฉพาะรันไทม์ CUDA/cuDNN ที่ขาด (ประมาณ 1.8 GB) และใช้ไม่ได้เมื่อรันไทม์ครบแล้ว",
    pkgRepairHint: "“ซ่อม TensorRT” จะติดตั้งแพ็กเกจเอนจิน CUDA (HumanSL CUDA companion) แพ็กเกจเอนจิน TensorRT และรันไทม์ TensorRT ใหม่ โดยดาวน์โหลดเมื่อจำเป็น รวมประมาณ 3.7 GB และไม่เปลี่ยนโปรไฟล์เอนจิน",
    pkgNvidiaRuntimeMissing: "ไม่พบ {0} ให้ดาวน์โหลดด้วย “ตรวจสอบแพ็กเกจ NVIDIA” ด้านล่าง หากติดตั้งไว้ในเครื่องนี้แล้ว ให้เพิ่มโฟลเดอร์ที่มีไฟล์เหล่านี้ลงใน PATH ของระบบ แล้วเริ่มแอปนี้ใหม่",
  },
});

/** The hardware a package is for, as its row names it. CUDA builds name their CUDA version when
 *  the platform has more than one. */
export function packageTitle(asset: Asset, assets: readonly Asset[]): string {
  switch (asset.backend) {
    case "eigen": return product(asset.cpuFeatures.includes("avx2") ? "pkgCpuAvx2" : "pkgCpu");
    case "opencl": return product("pkgOpencl");
    case "cuda": return assets.filter((a) => a.platform === asset.platform && a.backend === "cuda").length > 1 && asset.cuda ? product("pkgNvidiaVersion", asset.cuda) : product("pkgNvidia");
    case "tensorrt": return product("pkgTensorRt");
    case "directml": return product("pkgDirectMl");
    case "openvino": return product("pkgOpenVino");
    case "rocm": {
      const family: Record<string, string> = { gfx103x: "pkgRocm103", gfx110x: "pkgRocm110", gfx1151: "pkgRocm1151", gfx120x: "pkgRocm120" };
      const key = family[asset.gpuFamily.toLowerCase()];
      return key ? product(key) : `ROCm ${asset.gpuFamily}`;
    }
    case "metal": return product(asset.platform === "macos-arm64" ? "pkgMetalArm" : "pkgMetalIntel");
    default: return asset.id;
  }
}

/** Java's names of the experimental backends (KataGoAutoSetupDialog's backend list). */
export function backendLabel(backend: ExperimentalBackend): string {
  const keys: Record<ExperimentalBackend, string> = { "direct-ml": "AutoSetup.experimentalDirectMl", "open-vino-gpu": "AutoSetup.experimentalOpenVinoGpu", "open-vino-npu": "AutoSetup.experimentalOpenVinoNpu", "rocm-gfx103x": "AutoSetup.experimentalRocmGfx103x", "rocm-gfx110x": "AutoSetup.experimentalRocmGfx110x", "rocm-gfx1151": "AutoSetup.experimentalRocmGfx1151", "rocm-gfx120x": "AutoSetup.experimentalRocmGfx120x" };
  return t(keys[backend]);
}

export function reasonText(reason: RecommendationReason): string {
  const keys: Record<RecommendationReason, string> = {
    nvidiaDetected: "setupReasonNvidia", nvidiaNotDetected: "setupReasonNoNvidia", driverSupported: "setupReasonDriver", driverProbeRequired: "setupReasonProbe", driverUnknown: "setupReasonDriverUnknown", driverTooOld: "setupReasonOld",
    openclAvailable: "setupReasonOpencl", openclUnavailable: "setupReasonNoOpencl", cpuFallback: "setupReasonCpu", nativeMetal: "setupReasonMetal", rosettaUseArm64: "setupReasonRosetta", tensorRtAllowed: "setupReasonTrt", tensorRtNotRecommended: "setupReasonNoTrt", computeUnknown: "setupReasonCompute", experimentalManualOnly: "setupReasonExperimental", dependenciesMissing: "setupReasonMissing",
    cpuOptimized: "setupReasonCpuOptimized", cpuFeaturesUnknown: "setupReasonCpuFeaturesUnknown", fuseUnknown: "setupReasonFuseUnknown", libraryVersionUnknown: "setupReasonLibraryVersionUnknown",
  };
  return product(keys[reason]);
}

function missingText(d: MissingDependency): string {
  switch (d.kind) {
    case "nvidiaGpu": return product("setupDependencyGpu");
    case "minimumDriver": return product("setupDependencyDriver", d.detail);
    case "linuxLibrary": return d.detail;
    case "loaderCacheUnknown": return product("setupDependencyLoader");
    case "windowsNvidiaRuntime": return product("setupDependencyNvidia");
    case "tensorRtRuntime": return product("setupDependencyTrt");
    case "openclIcd": return product("setupDependencyOpencl");
    case "cpuFeature": return product("setupDependencyCpu", d.detail);
    case "appImageFuse": return product("setupDependencyFuse");
  }
}

function requirementText(r: UncheckedRequirement): string {
  switch (r.kind) {
    case "directX12": return product("setupDependencyDx");
    case "openVinoDevice": return product("setupDependencyIntel");
    case "rocmFamily": return product("setupDependencyRocm", r.detail);
  }
}

/** A package's dependencies as recommendation reports them: what detection found missing, tagged
 *  as such, apart from what the package needs but detection does not check. */
export function dependencyRows(host: HTMLElement, option: PackageOption): void {
  if (option.missingDependencies.length) tagged(row(host, product("setupMissing"), option.missingDependencies.map(missingText).join(" · ")), "missing");
  if (option.uncheckedRequirements.length) row(host, product("setupRequires"), option.uncheckedRequirements.map(requirementText).join(" · "));
}

function runtimeText(asset: Asset): string {
  const runtime: Record<RuntimeRequirement, string> = {
    none: product("none"), "linux-cuda-cudnn": "NVIDIA CUDA / cuDNN", "nvidia-runtime-download": product("setupDependencyNvidia"), "tensorrt-runtime": product("setupDependencyTrt"), "opencl-icd": product("setupDependencyOpencl"), metal: "Metal", directx12: "DirectX 12", openvino: "OpenVINO", "rocm-family": "ROCm",
  };
  const extras = [
    asset.cuda ? `CUDA ${asset.cuda}` : "", asset.cudnn ? `cuDNN ${asset.cudnn}` : "", asset.tensorrt ? `TensorRT ${asset.tensorrt}` : "",
    asset.minimumDriver ? product("setupDependencyDriver", asset.minimumDriver) : "", asset.gpuFamily,
    asset.platform.startsWith("linux-") && asset.externalLibraries.length ? `${product("setupLinuxLibraries")}: ${asset.externalLibraries.join(", ")}` : "",
    asset.appImage ? product("setupAppImage") : "",
    asset.cpuFeatures.length ? `${product("setupCpuFeatures")}: ${asset.cpuFeatures.map((f) => f.toUpperCase()).join(", ")}` : "",
  ].filter(Boolean);
  return [...(asset.runtimeRequirement === "none" && extras.length ? [] : [runtime[asset.runtimeRequirement]]), ...extras].join(" · ");
}

const VALIDATION_KEYS = { ACTIVE: "AutoSetup.validationRunning", VALID: "AutoSetup.validationPassed", TIMED_OUT: "AutoSetup.validationTimedOut", WRONG_ARCHITECTURE: "AutoSetup.validationWrongArchitecture", MISSING_DEPENDENCY: "AutoSetup.validationMissingDependency", START_FAILED: "AutoSetup.validationStartFailed" } as const;
/** The check's own wording for a verification status (KataGoAutoSetupDialog's validation labels). */
export function validationText(status: keyof typeof VALIDATION_KEYS): string {
  return resourceText(VALIDATION_KEYS[status]);
}

/** 重新检查本机: hardware detection again and a fresh read of what is installed. */
export function recheckButton(key: string): HTMLButtonElement {
  const button = starts(action(key, product("pkgRecheck"), () => resourceCommand({ type: "Inspect", refresh: true }, key)));
  button.className = "setup-recheck"; button.prepend(icon("refresh")); button.title = product("pkgRecheckHint");
  return button;
}

/** One line of the list: the name over its quiet subtitle, its state and buttons at the end. */
export function packageLine(name: string, sub: string, ...controls: HTMLElement[]): HTMLElement {
  const line = node("div", "", "setup-package-line"), text = node("div", "", "setup-package-name");
  text.append(node("strong", name)); if (sub) text.append(node("span", sub, "setup-hint"));
  const end = node("div", "", "setup-package-controls"); end.append(...controls);
  line.append(text, end);
  return line;
}

/** A row's 正在下载, with the share once the size is known. */
function downloadingText(task: ResourceTaskView): string {
  return task.phase === "downloading" && task.total ? `${product("pkgDownloading")} ${Math.floor(Math.min(1, Number(task.bytes) / Number(task.total)) * 100)}%` : product("pkgDownloading");
}

/** 导入引擎包… (also 初始化设置's 导入已下载的引擎包): what it does first, then (on Windows) which kind
 *  of package the ZIP is, since an experimental backend installs per device; then the ZIP chooser.
 *  Resolves to the import's result (its task once started), null when not started. `from` is the
 *  引擎设置 control it is started from. */
export async function importPackage(r: ResourcesView, from?: string): Promise<ResourceResult | null> {
  const body = node("div", "", "setup-plan"); body.append(node("p", product("pkgImportIntro")));
  const windows = r.machine?.os === "windows";
  const variants: { backend: ExperimentalBackend | null; label: string }[] = [
    { backend: null, label: product("setupStandardPackage") },
    ...(["direct-ml", "open-vino-gpu", "open-vino-npu", "rocm-gfx103x", "rocm-gfx110x", "rocm-gfx1151", "rocm-gfx120x"] as const).map((backend) => ({ backend, label: backendLabel(backend) })),
  ];
  const selector = node("select"); selector.dataset.key = "setup.importPackage.backend";
  for (const v of variants) { const option = node("option", v.label); option.value = v.backend ?? ""; selector.append(option); }
  if (windows) body.append(selectField(product("pkgImportKind"), selector));
  if (!(await ask(product("setupImportPackage"), body, product("pkgChooseZip"), product("cancel"), true))) return null;
  const variant = windows ? variants.find((v) => (v.backend ?? "") === selector.value) : variants[0]; if (!variant) return null;
  if (variant.backend && !(await confirm(t("AutoSetup.experimentalBackends"), product("setupImportExperimental", variant.label)))) return null;
  return resourceCommand({ type: "ImportPackage", path: null, backend: variant.backend, confirmed: !!variant.backend }, from);
}

export function packagesCard(_ctx: SetupContext): SetupCard {
  const element = node("div", "", "setup-packages");
  /** Rows whose 详情 is open, and OpenVINO's chosen device; both outlive a redraw. While a task of
   *  a package runs, its row shows the device it works on, and 详情 when it was started there
   *  (the task's spot, which outlives the window): its 停止 stays in view whatever redraws or
   *  reopens the page. */
  const open = new Set<string>(), runsOn = new Map<string, ExperimentalBackend>();
  let drawn = "", disposed = false, progressTag: HTMLElement | null = null;
  // 使用此配置… on an engine not checked since it was installed: the check runs first (a task
  // reported in the view), and the setup is planned once it passes.
  let pending: { task: ResourceOutcome["task"]; next: () => Promise<unknown> } | null = null;
  const complete = () => {
    const outcome = resourceView()?.lastOutcome;
    if (!pending || !outcome || outcome.task !== pending.task) return;
    const next = pending.next; pending = null;
    if (outcome.status === "done" && !disposed) queueMicrotask(() => { if (!disposed) void next(); });
  };
  const use = async (installed: InstalledPackage) => {
    const r = resourceView(), target = packageTarget(installed); if (!r || !target) return;
    const weight = r.currentSetup.weight ?? r.chosenWeight ?? r.inventory.weights[0]?.path ?? null;
    if (!weight) { await message(t("AutoSetup.title"), t("AutoSetup.needWeight"), "warning"); return; }
    if (setupVerified(target)) { await planSetup(target); return; }
    const result = await resourceCommand({ type: "Verify", target, weight }, `setup.package.${installed.receipt.assetId}.use`);
    if (disposed) return;
    if (result?.type === "Started") { pending = { task: result.task, next: () => planSetup(target) }; complete(); }
    else if (result?.type === "Verified" && (result.validation.status === "ACTIVE" || result.validation.status === "VALID")) await planSetup(target);
  };
  const reinstall = async (asset: Asset, title: string, backend: ExperimentalBackend | null, details: boolean) => {
    if (setupBusy()) return;
    if (await ask(product("pkgReinstall"), node("p", product("pkgReinstallConfirm", title, size(asset.sizeBytes))), product("pkgReinstall"), product("cancel"), true)) {
      await resourceCommand({ type: "Download", item: { type: "Package", asset: asset.id, confirmed: true, backend } }, `setup.package.${asset.id}.reinstall`, { package: { asset: asset.id, backend, details } });
    }
  };
  const render = (r: ResourcesView) => {
    const focused = document.activeElement instanceof HTMLElement && element.contains(document.activeElement) ? document.activeElement.dataset.key : undefined;
    element.replaceChildren(); progressTag = null;
    const healthy = setupHealthy();
    const page = section(t("AutoSetup.navPackages"), product("pkgLead"), recheckButton("setup.packages.refresh"));
    const offline = node("article", "", "setup-package");
    // An import started elsewhere (初始化设置) stops here too.
    offline.append(packageLine(product("pkgOffline"), product("pkgOfflineHint"), taskPlace(starts(action("setup.importPackage", product("setupImportPackage"), () => importPackage(r, "setup.importPackage"))), "import", "resource")));
    page.append(offline);
    element.append(page);
    const platform = r.recommendation?.platform;
    const assets = r.packages.filter((a) => a.platform === platform);
    if (!assets.length) { page.append(node("p", r.detecting || !r.machine ? product("setupPhaseDetecting") : product("pkgNone"), "setup-hint")); return; }
    let lead: HTMLButtonElement | null = null;
    for (const [tier, title] of [["stable", product("setupStable")], ["optional", product("setupOptional")], ["experimental", product("setupExperimental")]] as const) {
      const group = assets.filter((a) => a.releaseTier === tier); if (!group.length) continue;
      const list = section(title, tier === "experimental" ? product("pkgExperimentalNote") : "");
      for (const asset of group) {
        const backends = assetBackends(asset);
        // The device a running task of this package works on holds the row, and stays the row's
        // choice once the task ends (its 重新安装 back where its 停止 was); else the one chosen.
        const held = r.task ? taskSpot(r.task.id)?.package : undefined, holds = held?.asset === asset.id;
        if (holds && asset.backend === "openvino" && held.backend) runsOn.set(asset.id, held.backend);
        const backend = holds ? held.backend : asset.backend === "openvino" ? runsOn.get(asset.id) ?? (currentPackage(r, asset.id, "open-vino-npu") && !currentPackage(r, asset.id, "open-vino-gpu") ? "open-vino-npu" : "open-vino-gpu") : backends[0] ?? null;
        const installed = currentPackage(r, asset.id, backend ?? undefined);
        const inUse = !!installed && r.currentSetup.executable === installed.executable;
        const downloading = r.task?.kind === "download" && r.task.item === asset.id ? r.task : null;
        const digest = asset.sha256.toLowerCase();
        const previous = !installed && r.inventory.packages.some((p) => p.receipt.assetId === asset.id && p.receipt.archiveSha256.toLowerCase() !== digest && (!backend || p.receipt.experimentalBackend === backend));
        const option = r.recommendation?.packages.find((p) => p.assetId === asset.id);
        const name = packageTitle(asset, r.packages);
        const item = node("article", "", "setup-package"); item.dataset.package = asset.id;
        const controls: HTMLElement[] = [];
        if (asset.backend === "openvino") {
          const device = segmented(`setup-package-${asset.id}-device`, [["open-vino-gpu", product("pkgGpu")], ["open-vino-npu", product("pkgNpu")]], backend ?? "open-vino-gpu");
          device.el.setAttribute("aria-label", product("pkgRunsOn")); device.el.dataset.key = `setup.package.${asset.id}.device`;
          device.inputs.forEach((input) => { input.disabled = holds; input.addEventListener("change", () => { runsOn.set(asset.id, device.value()); drawn = ""; render(resourceView() ?? r); }); });
          const runs = node("span", "", "setup-package-device"); runs.append(node("span", product("pkgRunsOn")), device.el);
          controls.push(runs);
        }
        if (downloading) controls.push(progressTag = tagged(node("span", downloadingText(downloading)), "neutral"));
        else if (installed) controls.push(tagged(node("span", product(inUse ? "pkgInUse" : "setupInstalled")), "ready"));
        const rowKey = `${asset.id}:${backend ?? ""}`, details = node("div", "", "setup-package-details");
        const holding = holds && held.details;
        if (holding) open.add(rowKey);
        details.id = `setup-package-${asset.id}-details`; details.hidden = !open.has(rowKey);
        const more = action(`setup.package.${asset.id}.details`, product("pkgDetails"), () => {
          details.hidden = !details.hidden; if (details.hidden) open.delete(rowKey); else open.add(rowKey);
          more.setAttribute("aria-expanded", String(!details.hidden));
        }, !holding);
        more.setAttribute("aria-expanded", String(!details.hidden)); more.setAttribute("aria-controls", details.id);
        controls.push(more);
        const target = installed && packageTarget(installed);
        let next: HTMLButtonElement | null = null;
        // The row's next step; while the package downloads (or reinstalls) it is that task's 停止.
        const step = inUse ? action(`setup.package.${asset.id}.reinstall`, product("pkgReinstall"), () => reinstall(asset, name, backend, false))
          : installed ? next = action(`setup.package.${asset.id}.use`, product("setupUse"), () => use(installed), !!target)
          : next = action(`setup.package.${asset.id}.download`, t("AutoSetup.downloadShort"), () => downloadPackage(asset, backend, `setup.package.${asset.id}.download`));
        // The row's place for a download of its package, and for a check of the installed one
        // started elsewhere (初始化设置's).
        taskPlace(starts(step), "download", asset.id); if (installed) taskPlace(step, "verify", asset.id);
        controls.push(step);
        // Without a working setup, the recommended package's next step leads the page.
        if (!healthy && !lead && option?.recommended && next && !next.disabled) lead = next;
        const sub = [asset.id, `KataGo ${asset.version}`, size(asset.sizeBytes), previous ? product("pkgPrevious") : ""].filter(Boolean).join(" · ");
        item.append(packageLine(option?.recommended ? `${name} · ${t("AutoSetup.recommendedBadge")}` : name, sub, ...controls));
        // This package's own last check, whatever was checked since.
        const checked = installed ? r.verifications[installed.executable] ?? null : null;
        if (checked && checked.status !== "VALID" && checked.status !== "ACTIVE") {
          const failed = node("p", product("pkgCheckFailed", validationText(checked.status)), "setup-hint setup-warning"); failed.title = checked.diagnosis ? diagnosisText(checked.diagnosis) : checked.detail; failed.dataset.key = `setup.package.${asset.id}.checkFailed`; item.append(failed);
        }
        if (installed && !target) item.append(node("p", product("pkgNoConfig"), "setup-hint setup-warning"));
        const origin = asset.origin === "official-release" ? product("setupOriginOfficial") : product("setupOriginProject", asset.sourceTag);
        row(details, product("setupSource"), `${origin} · KataGo ${asset.version} · ${asset.sourceTag} ${asset.sourceCommit.slice(0, 12)}\n${r.packageUrls[asset.id] ?? ""}`);
        row(details, product("setupLicense"), `${asset.licenseSummary} · ${asset.licenseTexts.join(", ")}`);
        row(details, product("setupRuntime"), runtimeText(asset));
        const focus: Record<CapabilityStatus, string> = { unsupported: product("setupFocusUnsupported"), unverified: product("setupFocusUnverified") };
        const contribution: Record<CapabilityStatus, string> = { unsupported: product("setupContributionUnsupported"), unverified: product("setupContributionUnverified") };
        details.append(node("p", product("setupCapabilities", focus[asset.focus], contribution[asset.contribution]), "setup-hint"));
        if (option) {
          details.append(node("p", option.reasons.map(reasonText).join(" · "), "setup-hint"));
          dependencyRows(details, option);
        }
        if (installed) {
          row(details, product("pkgLocation"), installed.directory);
          if (checked) row(details, t("AutoSetup.engineValidation"), validationText(checked.status));
          if (!inUse) { const actionsRow = node("div", "", "setup-actions"); actionsRow.append(starts(action(`setup.package.${asset.id}.reinstall`, product("pkgReinstall"), () => reinstall(asset, name, backend, true)))); details.append(actionsRow); }
        }
        item.append(details);
        list.append(item);
      }
      element.append(list);
    }
    lead?.classList.add("primary");
    if (focused) element.querySelector<HTMLElement>(`[data-key="${CSS.escape(focused)}"]`)?.focus();
  };
  return {
    element,
    update() {
      complete();
      const r = resourceView(); if (!r) return;
      // A download's byte count changes only its tag; anything else redraws the list.
      const shape = JSON.stringify([r.inventory, r.packages.length, r.currentSetup.executable, r.verifications, r.recommendation, r.machine?.os, r.detecting, r.task?.id, r.task?.kind, r.task?.item, r.task?.phase, setupHealthy()]);
      if (shape !== drawn) { drawn = shape; render(r); }
      else if (progressTag && r.task) progressTag.textContent = downloadingText(r.task);
    },
    reveal(ctx) {
      const item = ctx.packageId ? element.querySelector<HTMLElement>(`[data-package="${CSS.escape(ctx.packageId)}"]`) : null;
      // The row's next step (or 详情 while it downloads).
      const control = [...item?.querySelectorAll<HTMLButtonElement>(".setup-package-controls button:not(:disabled)") ?? []].at(-1);
      if (item && control) locateControl(control, item);
    },
    dispose() { disposed = true; pending = null; },
  };
}
