import { resolve } from 'path'
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

// Renderer build for the Tauri shell (the Electron build keeps using electron.vite.config.ts)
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
