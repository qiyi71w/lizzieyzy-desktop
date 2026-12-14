// 下载源: the one setting 综合设置 shows on 高级 (saved with 保存设置, beside the custom accelerator
// address) and in 关于 > 检查更新 (saved at once). The core decides where each download goes
// (`Workbench::download_route`); this module lists the choices in a select, names them, and says
// when the saved setting is not in force: a custom address in another format (saved by an earlier
// version) or a site this version does not offer, both of which download from GitHub alone.
import type {
  DownloadSettings,
  DownloadSite,
  DownloadSource,
  SpeedTestEntry,
  SpeedTestFailure,
  SpeedTestTarget,
} from "../contract/generated";
import { formatBytes } from "../bytes.ts";
import { product, registerProduct } from "../i18n/index.ts";
import { resourceText } from "../setup/setupText.ts";
import { githubAccelerator } from "./accelerator.ts";

registerProduct({
  ZhCn: {
    downloadSource: "下载源",
    downloadSourceAuto: "自动",
    downloadSourceGithubOnly: "仅 GitHub",
    downloadSourceCustom: "自定义加速地址",
    downloadSiteUnavailable: "{0}（此版本不提供）",
    downloadSourceSub: "自动模式先从官方来源下载，官方较慢或不可用时可能改用内置第三方加速站；指定加速站或自定义地址时先经该第三方，失败再回 GitHub。所有文件都会校验，选“仅 GitHub”可关闭第三方加速。",
    downloadSourceTiming: "改动只影响之后开始的检查和下载，进行中的下载仍用原来的下载源。",
    downloadSourceWhere: "与“{0}”页是同一项设置，自定义加速地址在那里填写。",
    customPrefixSub: "加在 GitHub 下载地址前面的 https:// 地址，下载源选“自定义加速地址”时使用。",
    customPrefixInvalid: "请按 https://<server>/ 的格式填写，不要带用户名或密码。",
    customPrefixNotUsed: "保存的地址格式不对，改正前直接从 GitHub 下载。请按 https://<server>/ 的格式填写，不要带用户名或密码。",
    customPrefixNotUsedElsewhere: "自定义加速地址格式不对，在“{0}”页改正前直接从 GitHub 下载。",
    downloadSiteNotUsed: "此版本不提供所选的加速站，目前直接从 GitHub 下载。请重新选择下载源。",
    downloadSourceChanged: "下载源刚在“{0}”中改过，现在显示的是保存后的选择。如需更改，请重新选择后再保存。",
    speedTestTitle: "下载源测速",
    speedTestStart: "开始测速",
    speedTestStop: "停止测速",
    speedTestStopping: "正在停止…",
    speedTestRetest: "重新测速",
    speedTestPreview: "将请求：{0}。读取实际 Release 文件分段（每源最多 1 MiB），不会自动保存选择。",
    speedTestPreviewGithubOnly: "仅请求 GitHub (github.com)，不访问第三方站点。读取实际 Release 文件分段（最多 1 MiB），不会自动保存选择。",
    speedTestPreviewCustomInvalid: "请先填写有效的自定义加速地址（https://<server>/）后再测速。",
    speedTestPreviewSiteUnavailable: "此版本不提供所选的加速站，请先重新选择下载源后再测速。",
    speedTestProxyNotice: "测速使用已保存的网络代理。",
    speedTestColSource: "来源",
    speedTestColTtfb: "首字节",
    speedTestColSpeed: "速度",
    speedTestColAction: "操作",
    speedTestPending: "等待中",
    speedTestRunning: "测速中…",
    speedTestCancelled: "已停止",
    speedTestUse: "选择",
    speedTestSelected: "已选",
    speedTestKeepAuto: "改回自动",
    speedTestDraftCurrent: "当前选择：{0}",
    speedTestDraftPending: "已选“{0}”，点击“{1}”保存。",
    speedTestFailHttp: "服务器返回 HTTP {0}",
    speedTestFailUnreachable: "无法连接到服务器",
    speedTestFailTimedOut: "连接或读取超时",
    speedTestFailInterrupted: "连接中断，未读完分段",
    speedTestFailIntercepted: "HTTPS 连接被拦截",
    speedTestFailTls: "HTTPS 证书或安全连接失败",
    speedTestFailRedirect: "重定向到未允许的站点，已拒绝",
    speedTestFailUnexpected: "返回的不是目标文件（如登录页或错误页）",
    speedTestFailRange: "分段响应异常，未计入速度",
    speedTestFailProxy: "已保存的手动代理设置无效",
    speedTestFailOther: "测速失败",
  },
  ZhTw: {
    downloadSource: "下載來源",
    downloadSourceAuto: "自動",
    downloadSourceGithubOnly: "僅 GitHub",
    downloadSourceCustom: "自訂加速位址",
    downloadSiteUnavailable: "{0}（此版本未提供）",
    downloadSourceSub: "自動模式先從官方來源下載，官方較慢或無法使用時可能改用內建第三方加速站；指定加速站或自訂位址時先經該第三方，失敗再回 GitHub。所有檔案都會校驗，選「僅 GitHub」可關閉第三方加速。",
    downloadSourceTiming: "變更只影響之後開始的檢查和下載，進行中的下載仍使用原來的下載來源。",
    downloadSourceWhere: "與「{0}」頁是同一項設定，自訂加速位址在那裡填寫。",
    customPrefixSub: "加在 GitHub 下載位址前面的 https:// 位址，下載來源選「自訂加速位址」時使用。",
    customPrefixInvalid: "請按 https://<server>/ 的格式填寫，不要帶使用者名稱或密碼。",
    customPrefixNotUsed: "已儲存的位址格式不正確，修正前直接從 GitHub 下載。請按 https://<server>/ 的格式填寫，不要帶使用者名稱或密碼。",
    customPrefixNotUsedElsewhere: "自訂加速位址格式不正確，在「{0}」頁修正前直接從 GitHub 下載。",
    downloadSiteNotUsed: "此版本未提供所選的加速站，目前直接從 GitHub 下載。請重新選擇下載來源。",
    downloadSourceChanged: "下載來源剛在「{0}」中變更過，現在顯示的是已儲存的選擇。如需更改，請重新選擇後再儲存。",
    speedTestTitle: "下載來源測速",
    speedTestStart: "開始測速",
    speedTestStop: "停止測速",
    speedTestStopping: "正在停止…",
    speedTestRetest: "重新測速",
    speedTestPreview: "將請求：{0}。讀取實際 Release 檔案分段（每來源最多 1 MiB），不會自動儲存選擇。",
    speedTestPreviewGithubOnly: "僅請求 GitHub (github.com)，不存取第三方站點。讀取實際 Release 檔案分段（最多 1 MiB），不會自動儲存選擇。",
    speedTestPreviewCustomInvalid: "請先填寫有效的自訂加速位址（https://<server>/）後再測速。",
    speedTestPreviewSiteUnavailable: "此版本未提供所選的加速站，請先重新選擇下載來源後再測速。",
    speedTestProxyNotice: "測速使用已儲存的網路代理。",
    speedTestColSource: "來源",
    speedTestColTtfb: "首位元組",
    speedTestColSpeed: "速度",
    speedTestColAction: "操作",
    speedTestPending: "等待中",
    speedTestRunning: "測速中…",
    speedTestCancelled: "已停止",
    speedTestUse: "選擇",
    speedTestSelected: "已選",
    speedTestKeepAuto: "改回自動",
    speedTestDraftCurrent: "目前選擇：{0}",
    speedTestDraftPending: "已選「{0}」，點擊「{1}」儲存。",
    speedTestFailHttp: "伺服器回傳 HTTP {0}",
    speedTestFailUnreachable: "無法連線到伺服器",
    speedTestFailTimedOut: "連線或讀取逾時",
    speedTestFailInterrupted: "連線中斷，未讀完分段",
    speedTestFailIntercepted: "HTTPS 連線遭攔截",
    speedTestFailTls: "HTTPS 憑證或安全連線失敗",
    speedTestFailRedirect: "重新導向至未允許的站點，已拒絕",
    speedTestFailUnexpected: "回傳的不是目標檔案（例如登入頁或錯誤頁）",
    speedTestFailRange: "分段回應異常，未計入速度",
    speedTestFailProxy: "已儲存的手動代理設定無效",
    speedTestFailOther: "測速失敗",
  },
  EnUs: {
    downloadSource: "Download source",
    downloadSourceAuto: "Automatic",
    downloadSourceGithubOnly: "GitHub only",
    downloadSourceCustom: "Custom accelerator address",
    downloadSiteUnavailable: "{0} (not in this version)",
    downloadSourceSub: "Automatic starts from official sources and may use a built-in third-party accelerator when official sources are slow or unavailable. A chosen site or custom address tries that third party first, then GitHub. Every file is verified; choose GitHub only to disable third-party acceleration.",
    downloadSourceTiming: "Changes apply to checks and downloads started afterwards; a download in progress keeps the source it started with.",
    downloadSourceWhere: "This is the same setting as on the {0} page, where the custom accelerator address is entered.",
    customPrefixSub: "An https:// address put in front of GitHub download addresses, used when the download source is Custom accelerator address.",
    customPrefixInvalid: "Enter an address in the form https://<server>/, without a user name or password.",
    customPrefixNotUsed: "The saved address has an invalid format, so downloads come directly from GitHub until it is corrected. Enter an address in the form https://<server>/, without a user name or password.",
    customPrefixNotUsedElsewhere: "The custom accelerator address has an invalid format, so downloads come directly from GitHub until it is corrected on the {0} page.",
    downloadSiteNotUsed: "This version does not offer the chosen accelerator site, so downloads come directly from GitHub. Choose another download source.",
    downloadSourceChanged: "The download source was just changed in {0}; the saved choice is shown now. To change it, choose again and save.",
    speedTestTitle: "Download speed test",
    speedTestStart: "Test speed",
    speedTestStop: "Stop test",
    speedTestStopping: "Stopping…",
    speedTestRetest: "Retest",
    speedTestPreview: "Will request: {0}. Reads up to 1 MiB of an actual Release file per source and does not save your choice.",
    speedTestPreviewGithubOnly: "Requests GitHub (github.com) only, with no third-party sites. Reads up to 1 MiB of an actual Release file and does not save your choice.",
    speedTestPreviewCustomInvalid: "Enter a valid custom accelerator address (https://<server>/) before testing.",
    speedTestPreviewSiteUnavailable: "This version does not offer the chosen accelerator site. Choose another download source before testing.",
    speedTestProxyNotice: "Speed tests use the saved network proxy.",
    speedTestColSource: "Source",
    speedTestColTtfb: "First byte",
    speedTestColSpeed: "Speed",
    speedTestColAction: "Choice",
    speedTestPending: "Waiting",
    speedTestRunning: "Testing…",
    speedTestCancelled: "Stopped",
    speedTestUse: "Use",
    speedTestSelected: "Selected",
    speedTestKeepAuto: "Keep Automatic",
    speedTestDraftCurrent: "Current choice: {0}",
    speedTestDraftPending: "Selected {0}. Click {1} to save.",
    speedTestFailHttp: "Server returned HTTP {0}",
    speedTestFailUnreachable: "Could not connect to server",
    speedTestFailTimedOut: "Connection or read timed out",
    speedTestFailInterrupted: "Connection closed before sample finished",
    speedTestFailIntercepted: "HTTPS connection was intercepted",
    speedTestFailTls: "HTTPS certificate or TLS handshake failed",
    speedTestFailRedirect: "Refused redirect to an unallowed site",
    speedTestFailUnexpected: "Response was not the expected file (login or error page)",
    speedTestFailRange: "Invalid range response; speed not measured",
    speedTestFailProxy: "Saved manual proxy setting is invalid",
    speedTestFailOther: "Speed test failed",
  },
  JaJp: {
    downloadSource: "ダウンロード元",
    downloadSourceAuto: "自動",
    downloadSourceGithubOnly: "GitHub のみ",
    downloadSourceCustom: "カスタム高速化アドレス",
    downloadSiteUnavailable: "{0}（このバージョンでは利用不可）",
    downloadSourceSub: "自動ではまず公式の配布元からダウンロードし、遅いまたは利用できない場合に内蔵の第三者高速化サイトを使うことがあります。サイトまたはカスタムアドレスを選ぶとその第三者を先に試し、失敗時は GitHub に戻ります。すべてのファイルを検証します。第三者を経由しない場合は「GitHub のみ」を選んでください。",
    downloadSourceTiming: "変更はこのあと開始する確認とダウンロードに適用されます。実行中のダウンロードは開始時のダウンロード元のまま続きます。",
    downloadSourceWhere: "「{0}」ページと同じ設定です。カスタム高速化アドレスはそちらで入力します。",
    customPrefixSub: "GitHub のダウンロードアドレスの前に付ける https:// アドレスです。ダウンロード元が「カスタム高速化アドレス」のときに使います。",
    customPrefixInvalid: "https://<server>/ の形式で、ユーザー名やパスワードを含めずに入力してください。",
    customPrefixNotUsed: "保存されているアドレスの形式が正しくないため、修正するまで GitHub から直接ダウンロードします。https://<server>/ の形式で、ユーザー名やパスワードを含めずに入力してください。",
    customPrefixNotUsedElsewhere: "カスタム高速化アドレスの形式が正しくないため、「{0}」ページで修正するまで GitHub から直接ダウンロードします。",
    downloadSiteNotUsed: "選択した高速化サイトはこのバージョンでは利用できないため、GitHub から直接ダウンロードします。ダウンロード元を選び直してください。",
    downloadSourceChanged: "ダウンロード元は「{0}」で変更されたばかりのため、保存済みの選択を表示しています。変更する場合は選び直してから保存してください。",
    speedTestTitle: "ダウンロード速度テスト",
    speedTestStart: "速度テスト",
    speedTestStop: "テスト停止",
    speedTestStopping: "停止しています…",
    speedTestRetest: "再テスト",
    speedTestPreview: "接続先：{0}。実際の Release ファイルの一部（各最大 1 MiB）を読み取り、選択は自動保存しません。",
    speedTestPreviewGithubOnly: "GitHub (github.com) のみに接続し、第三者サイトへはアクセスしません。実際の Release ファイルの一部（最大 1 MiB）を読み取り、選択は自動保存しません。",
    speedTestPreviewCustomInvalid: "テストする前に有効なカスタム高速化アドレス（https://<server>/）を入力してください。",
    speedTestPreviewSiteUnavailable: "選択した高速化サイトはこのバージョンでは利用できません。別のダウンロード元を選んでからテストしてください。",
    speedTestProxyNotice: "速度テストでは保存済みのネットワークプロキシを使用します。",
    speedTestColSource: "接続元",
    speedTestColTtfb: "初回応答",
    speedTestColSpeed: "速度",
    speedTestColAction: "選択",
    speedTestPending: "待機中",
    speedTestRunning: "計測中…",
    speedTestCancelled: "停止しました",
    speedTestUse: "選ぶ",
    speedTestSelected: "選択中",
    speedTestKeepAuto: "自動に戻す",
    speedTestDraftCurrent: "現在の選択：{0}",
    speedTestDraftPending: "「{0}」を選択しました。「{1}」を押すと保存されます。",
    speedTestFailHttp: "サーバーが HTTP {0} を返しました",
    speedTestFailUnreachable: "サーバーに接続できません",
    speedTestFailTimedOut: "接続または読み取りがタイムアウトしました",
    speedTestFailInterrupted: "計測の途中で接続が切れました",
    speedTestFailIntercepted: "HTTPS 接続が傍受されました",
    speedTestFailTls: "HTTPS 証明書または TLS 接続に失敗しました",
    speedTestFailRedirect: "許可されていないサイトへのリダイレクトを拒否しました",
    speedTestFailUnexpected: "対象ファイルではない応答です（ログインページやエラーページなど）",
    speedTestFailRange: "範囲応答が不正なため速度を計測できませんでした",
    speedTestFailProxy: "保存済みの手動プロキシ設定が無効です",
    speedTestFailOther: "速度テストに失敗しました",
  },
  KoKr: {
    downloadSource: "다운로드 소스",
    downloadSourceAuto: "자동",
    downloadSourceGithubOnly: "GitHub만",
    downloadSourceCustom: "사용자 지정 가속 주소",
    downloadSiteUnavailable: "{0}(이 버전에서 제공하지 않음)",
    downloadSourceSub: "자동은 먼저 공식 소스에서 다운로드하며, 느리거나 사용할 수 없을 때 내장 제3자 가속 사이트를 사용할 수 있습니다. 사이트나 사용자 지정 주소를 고르면 그 제3자를 먼저 시도하고 실패하면 GitHub로 돌아갑니다. 모든 파일은 검증합니다. 제3자 가속을 끄려면 'GitHub만'을 선택하세요.",
    downloadSourceTiming: "변경 내용은 이후에 시작하는 확인과 다운로드에 적용되며, 진행 중인 다운로드는 시작할 때의 다운로드 소스를 계속 사용합니다.",
    downloadSourceWhere: "'{0}' 페이지와 같은 설정이며, 사용자 지정 가속 주소는 그곳에서 입력합니다.",
    customPrefixSub: "GitHub 다운로드 주소 앞에 붙이는 https:// 주소로, 다운로드 소스가 '사용자 지정 가속 주소'일 때 사용합니다.",
    customPrefixInvalid: "https://<server>/ 형식으로 사용자 이름이나 비밀번호 없이 입력하세요.",
    customPrefixNotUsed: "저장된 주소의 형식이 올바르지 않아 고칠 때까지 GitHub에서 직접 다운로드합니다. https://<server>/ 형식으로 사용자 이름이나 비밀번호 없이 입력하세요.",
    customPrefixNotUsedElsewhere: "사용자 지정 가속 주소의 형식이 올바르지 않아 '{0}' 페이지에서 고칠 때까지 GitHub에서 직접 다운로드합니다.",
    downloadSiteNotUsed: "선택한 가속 사이트는 이 버전에서 제공하지 않아 GitHub에서 직접 다운로드합니다. 다운로드 소스를 다시 선택하세요.",
    downloadSourceChanged: "다운로드 소스가 방금 '{0}'에서 변경되어 저장된 선택을 표시하고 있습니다. 바꾸려면 다시 선택한 뒤 저장하세요.",
    speedTestTitle: "다운로드 속도 테스트",
    speedTestStart: "속도 테스트",
    speedTestStop: "테스트 중지",
    speedTestStopping: "중지하는 중…",
    speedTestRetest: "다시 테스트",
    speedTestPreview: "요청 대상: {0}. 실제 Release 파일의 일부(소스당 최대 1 MiB)를 읽으며 선택을 자동으로 저장하지 않습니다.",
    speedTestPreviewGithubOnly: "GitHub (github.com)만 요청하며 제3자 사이트에는 접속하지 않습니다. 실제 Release 파일의 일부(최대 1 MiB)를 읽으며 선택을 자동으로 저장하지 않습니다.",
    speedTestPreviewCustomInvalid: "테스트하기 전에 올바른 사용자 지정 가속 주소(https://<server>/)를 입력하세요.",
    speedTestPreviewSiteUnavailable: "선택한 가속 사이트는 이 버전에서 제공하지 않습니다. 다른 다운로드 소스를 선택한 뒤 테스트하세요.",
    speedTestProxyNotice: "속도 테스트는 저장된 네트워크 프록시를 사용합니다.",
    speedTestColSource: "소스",
    speedTestColTtfb: "첫 바이트",
    speedTestColSpeed: "속도",
    speedTestColAction: "선택",
    speedTestPending: "대기 중",
    speedTestRunning: "측정 중…",
    speedTestCancelled: "중지됨",
    speedTestUse: "선택",
    speedTestSelected: "선택됨",
    speedTestKeepAuto: "자동으로 유지",
    speedTestDraftCurrent: "현재 선택: {0}",
    speedTestDraftPending: "'{0}'을(를) 선택했습니다. '{1}'을(를) 눌러 저장하세요.",
    speedTestFailHttp: "서버가 HTTP {0}을(를) 반환했습니다",
    speedTestFailUnreachable: "서버에 연결할 수 없습니다",
    speedTestFailTimedOut: "연결 또는 읽기 시간이 초과되었습니다",
    speedTestFailInterrupted: "구간을 다 읽기 전에 연결이 끊겼습니다",
    speedTestFailIntercepted: "HTTPS 연결이 가로채기되었습니다",
    speedTestFailTls: "HTTPS 인증서 또는 TLS 연결에 실패했습니다",
    speedTestFailRedirect: "허용되지 않은 사이트로의 리디렉션을 거부했습니다",
    speedTestFailUnexpected: "대상 파일이 아닌 응답입니다(로그인 또는 오류 페이지)",
    speedTestFailRange: "범위 응답이 올바르지 않아 속도를 측정하지 않았습니다",
    speedTestFailProxy: "저장된 수동 프록시 설정이 올바르지 않습니다",
    speedTestFailOther: "속도 테스트에 실패했습니다",
  },
  ThTh: {
    downloadSource: "แหล่งดาวน์โหลด",
    downloadSourceAuto: "อัตโนมัติ",
    downloadSourceGithubOnly: "GitHub เท่านั้น",
    downloadSourceCustom: "ที่อยู่เร่งความเร็วที่กำหนดเอง",
    downloadSiteUnavailable: "{0} (ไม่มีในรุ่นนี้)",
    downloadSourceSub: "อัตโนมัติจะเริ่มจากแหล่งทางการ และอาจใช้ไซต์เร่งความเร็วบุคคลที่สามในตัวเมื่อแหล่งทางการช้าหรือใช้งานไม่ได้ หากเลือกไซต์หรือที่อยู่ที่กำหนดเองจะลองผ่านบุคคลที่สามนั้นก่อนแล้วจึงกลับไปที่ GitHub ทุกไฟล์จะได้รับการตรวจสอบ เลือก “GitHub เท่านั้น” เพื่อปิดการเร่งความเร็วผ่านบุคคลที่สาม",
    downloadSourceTiming: "การเปลี่ยนแปลงมีผลกับการตรวจสอบและการดาวน์โหลดที่เริ่มหลังจากนี้ การดาวน์โหลดที่กำลังดำเนินอยู่ยังใช้แหล่งดาวน์โหลดเดิม",
    downloadSourceWhere: "เป็นการตั้งค่าเดียวกับในหน้า “{0}” ซึ่งเป็นที่กรอกที่อยู่เร่งความเร็วที่กำหนดเอง",
    customPrefixSub: "ที่อยู่ https:// ที่ใส่ไว้หน้าที่อยู่ดาวน์โหลดของ GitHub ใช้เมื่อแหล่งดาวน์โหลดเป็น “ที่อยู่เร่งความเร็วที่กำหนดเอง”",
    customPrefixInvalid: "ป้อนที่อยู่ในรูปแบบ https://<server>/ โดยไม่ใส่ชื่อผู้ใช้หรือรหัสผ่าน",
    customPrefixNotUsed: "ที่อยู่ที่บันทึกไว้มีรูปแบบไม่ถูกต้อง จึงดาวน์โหลดจาก GitHub โดยตรงจนกว่าจะแก้ไข ป้อนที่อยู่ในรูปแบบ https://<server>/ โดยไม่ใส่ชื่อผู้ใช้หรือรหัสผ่าน",
    customPrefixNotUsedElsewhere: "ที่อยู่เร่งความเร็วที่กำหนดเองมีรูปแบบไม่ถูกต้อง จึงดาวน์โหลดจาก GitHub โดยตรงจนกว่าจะแก้ไขในหน้า “{0}”",
    downloadSiteNotUsed: "รุ่นนี้ไม่มีไซต์เร่งความเร็วที่เลือกไว้ จึงดาวน์โหลดจาก GitHub โดยตรง โปรดเลือกแหล่งดาวน์โหลดใหม่",
    downloadSourceChanged: "แหล่งดาวน์โหลดเพิ่งถูกเปลี่ยนใน “{0}” ตอนนี้แสดงตัวเลือกที่บันทึกไว้ หากต้องการเปลี่ยน โปรดเลือกใหม่แล้วบันทึก",
    speedTestTitle: "ทดสอบความเร็วแหล่งดาวน์โหลด",
    speedTestStart: "ทดสอบความเร็ว",
    speedTestStop: "หยุดทดสอบ",
    speedTestStopping: "กำลังหยุด…",
    speedTestRetest: "ทดสอบอีกครั้ง",
    speedTestPreview: "จะร้องขอไปยัง: {0} อ่านช่วงข้อมูลของไฟล์ Release จริง (ไม่เกินแหล่งละ 1 MiB) และไม่บันทึกการเลือกโดยอัตโนมัติ",
    speedTestPreviewGithubOnly: "ร้องขอไปยัง GitHub (github.com) เท่านั้น ไม่เชื่อมต่อไปยังไซต์บุคคลที่สาม อ่านช่วงข้อมูลของไฟล์ Release จริง (ไม่เกิน 1 MiB) และไม่บันทึกการเลือกโดยอัตโนมัติ",
    speedTestPreviewCustomInvalid: "โปรดป้อนที่อยู่เร่งความเร็วที่กำหนดเองให้ถูกต้อง (https://<server>/) ก่อนทดสอบ",
    speedTestPreviewSiteUnavailable: "รุ่นนี้ไม่มีไซต์เร่งความเร็วที่เลือกไว้ โปรดเลือกแหล่งดาวน์โหลดใหม่ก่อนทดสอบ",
    speedTestProxyNotice: "การทดสอบความเร็วใช้พร็อกซีเครือข่ายที่บันทึกไว้",
    speedTestColSource: "แหล่งที่มา",
    speedTestColTtfb: "ไบต์แรก",
    speedTestColSpeed: "ความเร็ว",
    speedTestColAction: "การเลือก",
    speedTestPending: "รอทดสอบ",
    speedTestRunning: "กำลังทดสอบ…",
    speedTestCancelled: "หยุดแล้ว",
    speedTestUse: "เลือก",
    speedTestSelected: "เลือกอยู่",
    speedTestKeepAuto: "กลับเป็นอัตโนมัติ",
    speedTestDraftCurrent: "การเลือกปัจจุบัน: {0}",
    speedTestDraftPending: "เลือก “{0}” แล้ว กด “{1}” เพื่อบันทึก",
    speedTestFailHttp: "เซิร์ฟเวอร์ตอบกลับ HTTP {0}",
    speedTestFailUnreachable: "เชื่อมต่อเซิร์ฟเวอร์ไม่ได้",
    speedTestFailTimedOut: "หมดเวลาเชื่อมต่อหรืออ่านข้อมูล",
    speedTestFailInterrupted: "การเชื่อมต่อขาดก่อนอ่านข้อมูลครบ",
    speedTestFailIntercepted: "การเชื่อมต่อ HTTPS ถูกดักจับ",
    speedTestFailTls: "ใบรับรอง HTTPS หรือการเชื่อมต่อปลอดภัยล้มเหลว",
    speedTestFailRedirect: "ปฏิเสธการเปลี่ยนเส้นทางไปยังไซต์ที่ไม่อนุญาต",
    speedTestFailUnexpected: "ผลตอบกลับไม่ใช่ไฟล์เป้าหมาย (เช่น หน้าเข้าสู่ระบบหรือหน้าข้อผิดพลาด)",
    speedTestFailRange: "การตอบกลับช่วงข้อมูลผิดปกติ จึงไม่คำนวณความเร็ว",
    speedTestFailProxy: "การตั้งค่าพร็อกซีแบบกำหนดเองที่บันทึกไว้ไม่ถูกต้อง",
    speedTestFailOther: "ทดสอบความเร็วไม่สำเร็จ",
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

/** Preview of where a manual speed test would send requests for `draft`, matching core's
 *  `speed_test_candidates` mode limits. `blocked` is non-null when the current selection cannot be
 *  tested yet (invalid custom address or unavailable site). */
export function speedTestPlan(
  draft: DownloadSettings,
  sites: DownloadSite[],
): { targets: string[]; githubOnly: boolean; blocked: "custom" | "site" | null } {
  const clean = (prefix: string) => prefix.replace(/\/+$/, "");
  switch (draft.source.type) {
    case "GithubOnly":
      return { targets: ["GitHub (github.com)"], githubOnly: true, blocked: null };
    case "Auto":
      return {
        targets: ["GitHub (github.com)", ...sites.map((s) => `${s.name} (${clean(s.prefix)})`)],
        githubOnly: false,
        blocked: null,
      };
    case "Site": {
      const siteId = draft.source.id;
      const site = sites.find((s) => s.id === siteId);
      if (!site) return { targets: [], githubOnly: false, blocked: "site" };
      return {
        targets: [`${site.name} (${clean(site.prefix)})`, "GitHub (github.com)"],
        githubOnly: false,
        blocked: null,
      };
    }
    case "Custom": {
      const prefix = githubAccelerator(draft.customPrefix);
      if (!prefix) return { targets: [], githubOnly: false, blocked: "custom" };
      return {
        targets: [`${product("downloadSourceCustom")} (${clean(prefix)})`, "GitHub (github.com)"],
        githubOnly: false,
        blocked: null,
      };
    }
  }
}

/** The select value choosing `target` applies to 下载源. */
export function speedTestTargetSelectValue(target: SpeedTestTarget): string {
  if (target.type === "Github") return "GithubOnly";
  if (target.type === "Site") return `site:${target.id}`;
  return "Custom";
}

/** Whether the speed-test row `entry` matches the current Settings `draft`. For a Custom entry,
 *  both the selected mode and the normalized accelerator prefix must match the tested destination. */
export function speedTestEntryMatchesDraft(entry: SpeedTestEntry, draft: DownloadSettings): boolean {
  if (entry.target.type === "Github") return draft.source.type === "GithubOnly";
  if (entry.target.type === "Site") {
    return draft.source.type === "Site" && draft.source.id === entry.target.id;
  }
  if (draft.source.type !== "Custom") return false;
  const tested = githubAccelerator(entry.destination);
  const current = githubAccelerator(draft.customPrefix);
  return tested !== null && tested === current;
}

/** Draft values to apply when the user clicks Use on a speed-test row: always sets the select
 *  value, and for a Custom row restores its normalized tested prefix into the custom input. */
export function speedTestEntryChoice(entry: SpeedTestEntry): {
  sourceValue: string;
  customPrefix: string | null;
} {
  const sourceValue = speedTestTargetSelectValue(entry.target);
  if (entry.target.type === "Custom") {
    return { sourceValue, customPrefix: githubAccelerator(entry.destination) ?? entry.destination };
  }
  return { sourceValue, customPrefix: null };
}

/** Human-readable name of a 下载源 choice for status text. */
export function sourceLabel(value: string, sites: DownloadSite[]): string {
  if (value === "Auto") return product("downloadSourceAuto");
  if (value === "GithubOnly") return product("downloadSourceGithubOnly");
  if (value === "Custom") return product("downloadSourceCustom");
  if (value.startsWith("site:")) {
    const id = value.slice("site:".length);
    return sites.find((s) => s.id === id)?.name ?? id;
  }
  return product("downloadSourceAuto");
}

/** Display name of a speed-test row. */
export function speedTestEntryName(entry: SpeedTestEntry): string {
  return entry.target.type === "Custom" ? product("downloadSourceCustom") : entry.label;
}

/** Formatted time-to-first-byte (`ms` under 1 s, `s` otherwise), or `—` when unavailable. */
export function formatTtfb(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms)) return "—";
  if (ms < 1000) return `${Math.round(ms)} ms`;
  return `${(ms / 1000).toFixed(2)} s`;
}

/** Formatted transfer rate (`B/s`, `KB/s`, `MB/s`, `GB/s`), or `—` when unavailable. */
export function formatSpeed(bytesPerSec: number | null): string {
  if (bytesPerSec === null || !Number.isFinite(bytesPerSec)) return "—";
  return `${formatBytes(bytesPerSec)}/s`;
}

/** Localized explanation of why a source failed its speed test. */
export function speedTestFailureText(failure: SpeedTestFailure | null): string {
  if (!failure) return product("speedTestFailOther");
  switch (failure.kind) {
    case "http": return product("speedTestFailHttp", String(failure.status));
    case "unreachable": return product("speedTestFailUnreachable");
    case "timedOut": return product("speedTestFailTimedOut");
    case "interrupted": return product("speedTestFailInterrupted");
    case "intercepted": return product("speedTestFailIntercepted");
    case "tls": return product("speedTestFailTls");
    case "redirectRefused": return product("speedTestFailRedirect");
    case "unexpectedContent": return product("speedTestFailUnexpected");
    case "invalidRange": return product("speedTestFailRange");
    case "invalidProxy": return product("speedTestFailProxy");
    default: return product("speedTestFailOther");
  }
}
