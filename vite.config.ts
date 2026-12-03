import { resolve } from 'path'
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

// Builds the React renderer that Tauri serves (src-tauri/tauri.conf.json: build.frontendDist)
export default defineConfig({
  root: resolve('src/renderer'),
  base: './',
  clearScreen: false,
  resolve: {
    alias: {
      '@renderer': resolve('src/renderer/src'),
      '@shared': resolve('src/shared')
    }
  },
  plugins: [react()],
  server: {
    port: 5173,
    strictPort: true
  },
  build: {
    outDir: resolve('out/tauri-renderer'),
    emptyOutDir: true,
    target: 'chrome120'
  }
})
