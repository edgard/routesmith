import { defineConfig } from 'vitest/config'
import { svelte } from '@sveltejs/vite-plugin-svelte'
export default defineConfig({
  root: 'ui',
  plugins: [svelte()],
  server: { port: 1420, strictPort: true, host: '127.0.0.1' },
  build: { outDir: '../dist', emptyOutDir: true, target: ['es2022', 'safari16'] },
  test: { include: ['src/**/*.test.ts'] },
})
