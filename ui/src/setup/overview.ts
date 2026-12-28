// 总览 (Java KataGoAutoSetupDialog.createOverviewSection, redesigned): the engine status — the running
// engine, else the default engine and how to start it, else how to get an engine — with 选择已有
// KataGo and the paths behind 技术详情; then this computer and the recommended package, whose row
// is on the packages page.
import { run, state } from "../app";
import type { EngineStatusView, ResourcesView } from "../contract/generated";
import { icon } from "../design/icons";
import { product, registerProduct, t } from "../i18n";
import { tagged, type SetupCard, type SetupContext } from "./card";
import { canChooseSetup, currentPackage, openEngineSettings, planSetup, resourceCommand, resourceShape, resourceView, setupHealthy, setupStatus, starts, taskPlace } from "./dialog";
import { dependencyRows, packageLine, packageTitle, reasonText, recheckButton } from "./packages";
import { action, actions, node, row, section, size } from "./setupText";

registerProduct({
  ZhCn: {
    ovRunning: "运行中的引擎", ovStopped: "引擎未启动", ovNone: "还没有引擎",
    ovNoneLead: "在引擎包页下载引擎包，下载完用「使用此配置…」添加为引擎；电脑上已有 KataGo 的，直接选择它。",
    ovStartsWith: "启动时使用：", ovEngineWeight: "{0}（权重 {1}）",
    ovEngine: "引擎", ovProgram: "程序", ovStatus: "状态", ovRunningTag: "运行中", ovDefaultEngine: "默认引擎",
    ovStart: "启动", ovGoToPackages: "去引擎包页",
  },
  ZhTw: {
    ovRunning: "執行中的引擎", ovStopped: "引擎未啟動", ovNone: "還沒有引擎",
    ovNoneLead: "在引擎套件頁下載引擎套件，下載完用「使用此設定…」加入為引擎；電腦上已有 KataGo 的，直接選擇它。",
    ovStartsWith: "啟動時使用：", ovEngineWeight: "{0}（權重 {1}）",
    ovEngine: "引擎", ovProgram: "程式", ovStatus: "狀態", ovRunningTag: "執行中", ovDefaultEngine: "預設引擎",
    ovStart: "啟動", ovGoToPackages: "前往引擎套件頁",
  },
  EnUs: {
    ovRunning: "Running engine", ovStopped: "Engine not started", ovNone: "No engine yet",
    ovNoneLead: "Download an engine package on the Engine packages page and add it as an engine with “Use this setup…”, or choose a KataGo already on this computer.",
    ovStartsWith: "Starts with: ", ovEngineWeight: "{0} (weight {1})",
    ovEngine: "Engine", ovProgram: "Program", ovStatus: "Status", ovRunningTag: "Running", ovDefaultEngine: "Default engine",
    ovStart: "Start", ovGoToPackages: "Go to Engine packages",
  },
  JaJp: {
    ovRunning: "実行中のエンジン", ovStopped: "エンジンは起動していません", ovNone: "エンジンがまだありません",
    ovNoneLead: "「エンジンパッケージ」でエンジンパッケージをダウンロードし、「この設定を使用…」でエンジンとして追加してください。このコンピューターに KataGo がある場合は、それを選択できます。",
    ovStartsWith: "起動時に使用：", ovEngineWeight: "{0}（ウェイト {1}）",
    ovEngine: "エンジン", ovProgram: "プログラム", ovStatus: "状態", ovRunningTag: "実行中", ovDefaultEngine: "デフォルトエンジン",
    ovStart: "起動", ovGoToPackages: "エンジンパッケージへ",
  },
  KoKr: {
    ovRunning: "실행 중인 엔진", ovStopped: "엔진이 시작되지 않음", ovNone: "아직 엔진이 없습니다",
    ovNoneLead: "엔진 패키지에서 엔진 패키지를 다운로드한 뒤 “이 설정 사용…”으로 엔진에 추가하세요. 이 컴퓨터에 KataGo가 이미 있으면 그것을 선택해도 됩니다.",
    ovStartsWith: "시작 시 사용: ", ovEngineWeight: "{0} (가중치 {1})",
    ovEngine: "엔진", ovProgram: "프로그램", ovStatus: "상태", ovRunningTag: "실행 중", ovDefaultEngine: "기본 엔진",
    ovStart: "시작", ovGoToPackages: "엔진 패키지로 이동",
  },
  ThTh: {
    ovRunning: "เอนจินที่กำลังทำงาน", ovStopped: "ยังไม่ได้เริ่มเอนจิน", ovNone: "ยังไม่มีเอนจิน",
    ovNoneLead: "ดาวน์โหลดแพ็กเกจเอนจินในหน้าแพ็กเกจเอนจิน แล้วเพิ่มเป็นเอนจินด้วย “ใช้การตั้งค่านี้…” หรือเลือก KataGo ที่มีอยู่แล้วในเครื่องนี้",
    ovStartsWith: "เริ่มด้วย: ", ovEngineWeight: "{0} (โมเดล {1})",
    ovEngine: "เอนจิน", ovProgram: "โปรแกรม", ovStatus: "สถานะ", ovRunningTag: "กำลังทำงาน", ovDefaultEngine: "เอนจินเริ่มต้น",
    ovStart: "เริ่ม", ovGoToPackages: "ไปที่แพ็กเกจเอนจิน",
  },
});

/** The last part of a path, either separator. */
function fileName(path: string): string {
  return path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1);
}

/** The weight as the status names it: the model name from its header, else its file name. */
function weightName(s: EngineStatusView): string {
  return s.modelName ?? (s.weight ? fileName(s.weight) : t("AutoSetup.notFound"));
}

/** 程序: the engine package with its version, 外部 KataGo, the remote kind, or the program file. */
function programText(r: ResourcesView, s: EngineStatusView): string {
  if (s.remote) return state.view?.settings.engine.engines[s.index]?.cloud ? t("Menu.remoteCompute") : product("engineSsh");
  const installed = s.executable ? r.inventory.packages.find((p) => p.executable === s.executable) : undefined;
  if (installed) {
    const asset = r.packages.find((a) => a.id === installed.receipt.assetId);
    return `${asset ? packageTitle(asset, r.packages) : installed.receipt.assetId} ${installed.receipt.version}`;
  }
  if (s.katago) return t("AutoSetup.packageExternal");
  return s.executable ? fileName(s.executable) : t("AutoSetup.notFound");
}

/** A remote engine or another program has no weight row (its files are not this app's to read). */
function showsWeight(s: EngineStatusView): boolean {
  return !s.remote && s.katago;
}

export function overviewCard(_ctx: SetupContext): SetupCard {
  const element = node("div", "", "setup-overview");
  let last = "", detailsOpen = false;
  /** A task 技术详情 started (修复分析配置): while it runs the section stays open, so its button,
   *  and the way to stop it there, stay in view whatever redraws the page. */
  let detailsTask: number | null = null;
  /** The weight whose model name was last asked for: the core reads weight headers off the UI
   *  thread on request, and another engine may have started since the window opened. */
  let headerAsked: string | null = null;
  return { element, update(view) {
    const r = resourceView(), foreground = view.engine.foreground;
    // Drawn again when what it shows changes, not on each step of a task's progress: a page redrawn
    // that often drops presses on it (its 停止 among them).
    const shape = r ? `${foreground?.index}:${foreground?.ready}\n${resourceShape(r)}` : "";
    if (!r || shape === last) return; last = shape;
    if (detailsTask !== null && r.task?.id !== detailsTask) detailsTask = null;
    const holding = detailsTask !== null;
    if (holding) detailsOpen = true;
    element.replaceChildren();
    const s = r.engineStatus, recheck = recheckButton("setup.refresh");
    if (s?.weight && !s.modelName && headerAsked !== s.weight) { headerAsked = s.weight; void run({ type: "Tuning", op: { type: "Refresh" } }); }
    const healthy = setupHealthy();
    let primary: HTMLButtonElement | null = null;
    // 选择已有 KataGo is also where 初始化设置's choice of a local KataGo stops.
    const chooseLocal = taskPlace(starts(action("setup.chooseLocal", t("AutoSetup.chooseExistingKataGo"), () => resourceCommand({ type: "ChooseLocalEngine", choice: { executable: null, config: null, weight: null } }, "setup.chooseLocal"))), "choose", "local");
    taskPlace(chooseLocal, "verify", "local");
    let status: HTMLElement;
    const lead: HTMLElement[] = [];
    if (s?.running) {
      status = section(product("ovRunning"), "", recheck);
      row(status, product("setupName"), s.name);
      row(status, product("ovProgram"), programText(r, s));
      if (showsWeight(s)) row(status, product("setupPlanWeight"), weightName(s));
      const running = node("div", "", "setup-info-row");
      running.append(node("span", product("ovStatus")), tagged(node("span", product("ovRunningTag")), "ready")); status.append(running);
      if (s.defaultIndex !== s.index) row(status, product("ovDefaultEngine"), s.defaultName);
    } else if (s) {
      status = section(product("ovStopped"), "", recheck);
      const line = node("p", "", "setup-lead");
      line.append(node("span", product("ovStartsWith"), "setup-lead-label"), showsWeight(s) ? product("ovEngineWeight", s.name, weightName(s)) : s.name);
      // The default engine starting in the foreground: the workbench's 引擎正在加载中 until it is ready.
      const loading = !!foreground && foreground.index === s.index && !foreground.ready;
      if (loading) line.append(" ", tagged(node("span", t("LizzieFrame.display.loading")), "neutral"));
      status.append(line);
      if (!showsWeight(s)) row(status, product("ovProgram"), programText(r, s));
      const index = s.index;
      primary = starts(action("setup.start", product("ovStart"), () => run({ type: "SwitchEngine", index }), !loading));
      lead.push(primary);
    } else {
      status = section(product("ovNone"), "", recheck);
      status.append(node("p", product("ovNoneLead"), "setup-lead"));
      primary = starts(action("setup.goPackages", product("ovGoToPackages"), () => openEngineSettings("packages")));
      lead.push(primary);
    }
    // 技术详情: the paths of the engine above, and what keeps them working.
    const details = node("div", "", "setup-technical"); details.id = "setup-technical-details"; details.dataset.key = "setup.technicalDetails"; details.hidden = !detailsOpen;
    const paths: [string, string | null | undefined][] = [
      [product("ovEngine"), s?.executable], [product("setupPlanWeight"), s?.weight],
      [t("AutoSetup.gtpConfig"), s?.config], [t("AutoSetup.analysisConfig"), r.inventory.analysisConfig],
    ];
    for (const [label, value] of paths) row(details, label, value ?? t("AutoSetup.notFound"));
    const disclose = action("setup.technical", t("AutoSetup.technicalDetails"), () => {
      detailsOpen = !detailsOpen; details.hidden = !detailsOpen; disclose.setAttribute("aria-expanded", String(detailsOpen));
    }, !holding);
    disclose.classList.add("setup-disclose"); disclose.append(icon("chevron-down"));
    disclose.setAttribute("aria-expanded", String(detailsOpen)); disclose.setAttribute("aria-controls", details.id);
    actions(status, ...lead, chooseLocal, disclose);
    actions(details,
      action("setup.copyPaths", t("AutoSetup.copyPaths"), async () => {
        try { await navigator.clipboard.writeText(paths.map(([label, value]) => `${label}: ${value ?? ""}`).join("\n")); setupStatus(product("setupCopied")); }
        catch { setupStatus(product("setupCopyFailed")); }
      }),
      action("setup.openFolder", t("AutoSetup.openAppFolder"), () => resourceCommand({ type: "OpenResourceFolder" })),
      starts(action("setup.repairAnalysis", t("AutoSetup.repairAnalysisConfig"), async () => {
        const started = await resourceCommand({ type: "RepairAnalysisConfig" }, "setup.repairAnalysis");
        // Held only while it still runs: an end already drawn would not draw the page again.
        if (started?.type === "Started" && resourceView()?.task?.id === started.task) detailsTask = started.task;
      }, !!r.inventory.gtpConfig)));
    status.append(details);
    // 选择已有 KataGo's result: the engine and weight chosen, and 使用此配置… to set it up.
    if (r.chosenEngine) {
      const chosen = section(t("AutoSetup.sourceManualSelection"));
      row(chosen, t("AutoSetup.localEngine"), r.chosenEngine.executable); row(chosen, t("AutoSetup.localWeight"), r.chosenWeight ?? t("AutoSetup.notFound"));
      const useLocal = starts(action("setup.useLocal", product("setupUse"), () => planSetup(r.chosenEngine!, r.chosenWeight ?? undefined), canChooseSetup(r.chosenEngine)));
      // The KataGo just chosen is the next thing to set up.
      if (!healthy && !useLocal.disabled) primary = useLocal;
      actions(chosen, useLocal); status.append(chosen);
    }
    primary?.classList.add("primary");
    status.dataset.key = "setup.engineStatus";
    element.append(status);
    // The detection run when the window opens (or started elsewhere) stops at this section's title.
    const machinePlace = taskPlace(node("span", "", "setup-task-place"), "inspect", "machine");
    const machine = section(product("setupComputer"), product("setupSeparate"), machinePlace), m = r.machine;
    row(machine, product("setupOsArch"), m ? `${m.os} / ${m.arch}${m.rosetta ? " (Rosetta)" : ""}` : product("setupUnknown"));
    row(machine, product("setupCpu"), m ? `${m.cpuName ?? product("setupUnknown")}${m.logicalCpus ? ` · ${m.logicalCpus}` : ""}` : product("setupUnknown"));
    row(machine, product("setupMemory"), size(m?.totalMemoryBytes));
    row(machine, product("setupGpu"), m?.nvidiaGpus.length ? m.nvidiaGpus.map((g) => `${g.name} · ${product("setupVram")}: ${g.memoryMib == null ? product("setupUnknown") : size(Number(g.memoryMib) * 1024 ** 2)} · ${product("setupDriver")}: ${g.driver ?? product("setupUnknown")}`).join("\n") : m?.gpuNames.length ? m.gpuNames.join("\n") : m?.apple?.chip ? `${m.apple.chip} · Metal · ${product("setupVram")}: ${product("setupUnknown")}` : product("setupUnknown"));
    element.append(machine);
    // The recommended package: its hardware, why, its state, and the way to its row. 正在使用 only
    // while the running engine is this package (GLOSSARY 运行中的引擎); installed, it is 已安装.
    const recommended = r.recommendation?.packages.find((p) => p.recommended);
    const asset = recommended && r.packages.find((a) => a.id === recommended.assetId);
    const recommendation = section(product("setupRecommended"));
    if (recommended && asset) {
      const installed = currentPackage(r, asset.id), inUse = !!installed && !!s?.running && s.executable === installed.executable;
      const view = starts(action("setup.recommended.view", product("pkgViewInPage"), () => openEngineSettings("packages", { packageId: asset.id })));
      const controls: HTMLElement[] = installed ? [tagged(node("span", product(inUse ? "pkgInUse" : "setupInstalled")), "ready"), view] : [view];
      const item = node("article", "", "setup-package");
      item.append(packageLine(packageTitle(asset, r.packages), recommended.reasons.map(reasonText).join(" · "), ...controls));
      recommendation.append(item);
      dependencyRows(recommendation, recommended);
    } else {
      recommendation.append(node("p", r.recommendation?.packages.length ? product("setupNoEligible") : product("setupUnknown")));
      if (r.recommendation?.packages.length) actions(recommendation, starts(action("setup.recommended.view", product("pkgViewInPage"), () => openEngineSettings("packages"))));
    }
    element.append(recommendation);
  } };
}
