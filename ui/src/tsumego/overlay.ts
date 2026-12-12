// 抓取死活题's overlay (CaptureTsumeGo1.2.jar CaptureTsumego), one on each display: the picture of
// that display, frozen, under the calibration layer the problem pictures use (calibration/view.ts)
// — the grid found in it or the three points, the corners dragged, the magnifier, a right click
// back a step. 导入题面 hands the problem to the main window; Escape or 取消 cancels. Either ends
// the capture on every display (src-tauri tsumego_capture.rs). On a Wayland desktop the one
// overlay shows the whole desktop's picture, fitted like an imported picture.
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import type { CalibrationGrid, CaptureSettings, CapturedProblem, DetectedGrid, Language } from "../contract/generated";
import "../design/window";
import "../design/capsule.css";
import { timedMessage } from "../dialogs";
import { setLanguage } from "../i18n";
import { calibrate, calibrationReport, rgbaPicture, type CalibrationResult, type PictureSource } from "./calibration/view";

/** What the overlay starts from (`tsumego_capture_overlay`). */
interface OverlayStart {
  language: Language;
  settings: CaptureSettings;
  detected: DetectedGrid | null;
  /** The picture is this display's own: shown at its size, frozen. */
  frozen: boolean;
}

/** This overlay's picture, as Rust holds it for the window asking. */
const screenPicture: PictureSource = {
  picture: async () => rgbaPicture(await invoke<ArrayBuffer>("tsumego_capture_picture")),
  preview: (grid: CalibrationGrid, settings: CaptureSettings) => invoke<number[] | null>("tsumego_capture_preview", { grid, settings }),
  problem: (grid: CalibrationGrid, direction: number, settings: CaptureSettings) =>
    invoke<CapturedProblem>("tsumego_capture_problem", { grid, direction, settings }),
};

export async function bootCaptureOverlay(): Promise<void> {
  document.addEventListener("contextmenu", (e) => e.preventDefault());
  document.addEventListener("dragstart", (e) => e.preventDefault());
  // Only acceptance builds ask an overlay for its report, sent to this window alone.
  void getCurrentWebviewWindow().listen("acceptance-window-probe", () => {
    void invoke("acceptance_ui_report", { report: { calibration: calibrationReport(), focused: document.hasFocus() } });
  });
  let result: CalibrationResult | null = null;
  try {
    const start = await invoke<OverlayStart>("tsumego_capture_overlay");
    setLanguage(start.language);
    result = await calibrate(screenPicture, start.detected, start.settings, {
      screen: start.frozen,
      notify: (text) => timedMessage(text, 5),
    });
  } catch (e) {
    // Without the picture nothing can be marked: give the screen back.
    console.error("capture overlay", e);
  }
  if (result) await invoke("tsumego_capture_finish", { problem: result.problem, sensitivity: result.sensitivity });
  else await invoke("tsumego_capture_cancel");
}
