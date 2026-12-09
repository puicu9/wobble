import { defineConfig } from "vite";
// @ts-expect-error type error without @types/node package
import process from "node:process";
const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig(() => ({

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },
  // onnxruntime-web은 wasm을 직접 불러오므로 사전 번들링에서 제외
  optimizeDeps: {
    exclude: ["onnxruntime-web"],
  },
  // 설정 창(index), 오버레이 창(overlay), 펫 창(pet), 말풍선 창(pet-bubble), 스포트라이트·클릭 물결 창을 각각 빌드
  build: {
    rolldownOptions: {
      input: {
        main: "index.html",
        overlay: "overlay.html",
        pet: "pet.html",
        petBubble: "pet-bubble.html",
        regionSelect: "region-select.html",
        spotlight: "spotlight.html",
        ripple: "ripple.html",
      },
    },
  },
}));
