import { defineConfig } from "vite";

// Port fixe attendu par tauri.conf.json (devUrl). Six pages : l'avatar, le terminal, le journal,
// les fenêtres de sélection et en grille des réglages, et les cartes détachées.
export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**"] } },
  build: { rollupOptions: { input: { main: "index.html", terminal: "terminal.html", debug: "debug.html", picker: "picker.html", table: "table.html", card: "card.html" } } },
});
