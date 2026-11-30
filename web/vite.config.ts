/// <reference types="vitest/config" />
import { defineConfig } from 'vite'
import preact from '@preact/preset-vite'
import tailwindcss from '@tailwindcss/vite'

// Preact (through preact/compat) keeps the React API with a much smaller runtime.
export default defineConfig({
  plugins: [preact(), tailwindcss()],
  server: {
    port: 5173,
    proxy: {
      '/api': { target: 'http://localhost:8025', changeOrigin: false },
      '/healthz': 'http://localhost:8025',
    },
  },
  build: {
    target: 'es2022',
    cssMinify: true,
    reportCompressedSize: true,
    chunkSizeWarningLimit: 200,
  },
  test: {
    environment: 'node',
  },
})
