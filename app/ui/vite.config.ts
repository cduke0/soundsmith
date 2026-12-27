import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [react()],
  // Tauri expects this port, so do not quietly use another.
  server: { port: 5173, strictPort: true,
    // Without this, a file can be read while an editor is still writing it.
    watch: { awaitWriteFinish: { stabilityThreshold: 120, pollInterval: 30 } } },
  build: { target: 'chrome120', chunkSizeWarningLimit: 900 },
  clearScreen: false,
});
