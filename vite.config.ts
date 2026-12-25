import { resolve } from "node:path";
import { defineConfig } from "vite";

export default defineConfig({
  root: "ui",
  publicDir: "public",
  clearScreen: false,
  server: { host: "127.0.0.1", port: 1420, strictPort: true },
  build: {
    outDir: "../dist",
    emptyOutDir: true,
    target: "es2022",
    // The workbench, the 独立选点列表 window, the 超级鹰眼 window, 批量分析进度表, the
    // 浮动主棋盘 / 浮动小棋盘 windows, 抓取死活题's full-screen overlay, the 死活分析 tool, the AI 解说 window,
    // 棋盘同步工具's float board, 在线棋谱 (链接, 弈客直播, 野狐, 腾讯, OGS), the 弈客 web window's
    // toolbar, 独立棋局控制面板, 黑白胜率大字, GTP 控制台 and the portable program's first-start
    // window.
    rollupOptions: {
      input: {
        main: resolve(__dirname, "ui/index.html"),
        suggestions: resolve(__dirname, "ui/suggestions.html"),
        hawkeye: resolve(__dirname, "ui/hawkeye.html"),
        batch: resolve(__dirname, "ui/batch.html"),
        board: resolve(__dirname, "ui/board.html"),
        capture: resolve(__dirname, "ui/capture.html"),
        tsumegoTool: resolve(__dirname, "ui/tsumego-tool.html"),
        commentary: resolve(__dirname, "ui/commentary.html"),
        floatboard: resolve(__dirname, "ui/floatboard.html"),
        online: resolve(__dirname, "ui/online.html"),
        yikebrowser: resolve(__dirname, "ui/yikebrowser.html"),
        control: resolve(__dirname, "ui/control.html"),
        bigwinrate: resolve(__dirname, "ui/bigwinrate.html"),
        gtpconsole: resolve(__dirname, "ui/gtpconsole.html"),
        portable: resolve(__dirname, "ui/portable.html"),
      },
    },
  },
});
