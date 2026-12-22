// Empaquette Pooka pour l'OS où il tourne : `npm run bundle` (dans app/).
// Compile les plugins livrés (et les exe qu'ils lancent) et les pose dans src-tauri/binaries/ sous le nom qu'attend Tauri
// (`<nom>-<cible>`), puis lance `tauri build` avec une config de plus qui les joint à l'avatar
// (`bundle.externalBin`) : installés à côté de pooka-app, où le cœur les trouve. pooka-mcp, second
// exe du paquet, y est mis par Tauri lui-même. Windows : installeur NSIS ; macOS : Pooka.app et
// .dmg. Les builds de tous les jours (`tauri build --no-bundle`) ne dépendent pas de ce script.
// Avec la clé de signature des mises à jour (`TAURI_SIGNING_PRIVATE_KEY`, sinon
// ~/.pooka/updater.key, hors du dépôt), l'installeur est signé : son `.sig` va avec lui dans
// l'annonce d'une version (voir release.mjs). `--version x.y.z` fabrique une autre version que
// celle de tauri.conf.json, sans y toucher.
import { execSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const app = join(dirname(fileURLToPath(import.meta.url)), "..");
const tauri = join(app, "src-tauri");
const plugins = join(app, "..", "plugins");
const windows = process.platform === "win32";
const ext = windows ? ".exe" : "";

/** Plugins livrés ; celui des notifications n'existe que sous Windows. */
const PLUGINS = [
  "pooka-plugin-chat",
  "pooka-plugin-clock",
  "pooka-plugin-context",
  "pooka-plugin-files",
  "pooka-plugin-ha",
  "pooka-plugin-keep-awake",
  "pooka-plugin-lua",
  "pooka-plugin-screenshot",
  "pooka-plugin-terminal",
  "pooka-plugin-web",
  ...(windows ? ["pooka-plugin-notifications"] : []),
];
/** Exe lancés par les plugins, livrés à côté d'eux : l'éditeur des captures (pooka-plugin-screenshot). */
const HELPERS = ["pooka-annotate"];
const SHIPPED = [...PLUGINS, ...HELPERS];

const args = process.argv.slice(2);
const version = args.includes("--version") ? args[args.indexOf("--version") + 1] : null;
const defaultKey = join(homedir(), ".pooka", "updater.key");
const key = process.env.TAURI_SIGNING_PRIVATE_KEY ?? (existsSync(defaultKey) ? defaultKey : null);
const env = key ? { ...process.env, TAURI_SIGNING_PRIVATE_KEY: key, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? "" } : process.env;

const run = (command, cwd) => execSync(command, { cwd, stdio: "inherit", env });
const target = execSync("rustc -vV").toString().match(/^host: (.+)$/m)[1].trim();

run(`cargo build --release ${SHIPPED.map((p) => `-p ${p}`).join(" ")}`, plugins);
mkdirSync(join(tauri, "binaries"), { recursive: true });
for (const name of SHIPPED) {
  copyFileSync(join(plugins, "target", "release", name + ext), join(tauri, "binaries", `${name}-${target}${ext}`));
}
const config = join(tauri, "target", "bundle.conf.json");
mkdirSync(dirname(config), { recursive: true });
const extra = { bundle: { externalBin: SHIPPED.map((p) => `binaries/${p}`), createUpdaterArtifacts: !!key }, ...(version && { version }) };
writeFileSync(config, JSON.stringify(extra, null, 2));
if (!key) console.warn("Pas de clé de signature des mises à jour : installeur sans .sig.");
run(`npx tauri build --bundles ${windows ? "nsis" : "app,dmg"} --config "${config}"`, app);
