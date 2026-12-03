import { defineConfig } from "vite";

export default defineConfig({
  base: "./",
  build: {
    // wasm·js를 상대 경로로 불러와 Pages 서브패스에서도 동작하게 한다.
    assetsInlineLimit: 0,
  },
});
