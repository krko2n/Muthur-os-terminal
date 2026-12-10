import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },
  build: {
    target: 'esnext',
    minify: 'esbuild',
    sourcemap: false,
    chunkSizeWarningLimit: 1000,
    rollupOptions: {
      output: {
        // Keep three.js and its React bindings in their own chunk, loaded only
        // with the lazy globe. React must not land in that chunk, or the entry
        // has to download all of three.js before the UI can start.
        manualChunks(id) {
          if (!id.includes('node_modules')) return undefined;
          if (/node_modules[\\/](react|react-dom|scheduler)[\\/]/.test(id)) return 'react';
          if (/node_modules[\\/](three|three-[^\\/]+|@react-three|troika-[^\\/]+|meshline|camera-controls|maath|stats-gl|@monogrid)[\\/]/.test(id)) return 'three';
          return undefined;
        },
      },
    },
  },
});
