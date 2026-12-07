import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// base: './' — файлы грузятся из бандла Tauri по относительным путям.
export default defineConfig({
  base: './',
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { target: 'es2021', outDir: 'dist', sourcemap: false },
});
