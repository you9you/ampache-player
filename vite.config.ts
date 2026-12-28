// https://vitejs.dev/config/

// vite.config.ts
import { fileURLToPath, URL } from "node:url";

import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";

import AutoImport from 'unplugin-auto-import/vite'
import Components from 'unplugin-vue-components/vite'
import { ElementPlusResolver } from 'unplugin-vue-components/resolvers'


// https://vitejs.dev/config/
export default defineConfig(({ mode }) => {
  return {
    plugins: [
      vue(),

      // 按需引入
      AutoImport({
        resolvers: [ElementPlusResolver()],
      }),
      Components({
        resolvers: [ElementPlusResolver()],
      })
    ],
    resolve: {
      alias: {
        "@": fileURLToPath(new URL("./src", import.meta.url)),
      },
    },
    esbuild: {
      // Vite 8（rolldown）下默认压缩管线不是 esbuild，drop 会被静默忽略；
      // 显式 minify: "esbuild" 后 drop 才生效（参考 caroline web 的同款配置）。
      drop: mode === "production" ? ["console", "debugger"] : [],
    },
    build: {
      minify: "esbuild",
    },
  };
});
