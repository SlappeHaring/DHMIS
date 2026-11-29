import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

// 'npm run dev' talks to a running dhmis-dash on :8765 for the API and websockets.
export default defineConfig({
  plugins: [react()],
  build: { outDir: 'dist', emptyOutDir: true, chunkSizeWarningLimit: 2000 },
  server: { proxy: { '/api': 'http://127.0.0.1:8765', '/ws': { target: 'ws://127.0.0.1:8765', ws: true } } },
})
