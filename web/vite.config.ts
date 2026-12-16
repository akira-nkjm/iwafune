import { fileURLToPath, URL } from "node:url";
import { reactRouter } from "@react-router/dev/vite";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [tailwindcss(), reactRouter()],
  resolve: {
    alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) },
  },
  server: {
    port: 5173,
    // `fune gui --no-open`（既定 3000。FUNE_API で変えられる）に API を任せる
    // 文字列の短縮形は changeOrigin: true になり Host が API 側に書き換わる。ページの Origin（localhost:5173）と
    // 食い違ってサーバーの Origin 検査で 403 になるので、Host はそのまま渡す。
    proxy: {
      "/api": { target: process.env.FUNE_API ?? "http://127.0.0.1:3000", changeOrigin: false },
    },
  },
  preview: { host: "127.0.0.1" },
  build: { chunkSizeWarningLimit: 2000 },
});
