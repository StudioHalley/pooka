// Publie une version de Pooka dans les releases GitHub du dépôt, pour l'OS où il tourne :
//   npm run release -- <version> [--beta] [--notes "texte" | --notes-file notes.md]      (dans app/)
// 1. Le dépôt doit être propre et à jour.
// 2. La version va dans tauri.conf.json et Cargo.toml ; l'installeur signé est fabriqué
//    (bundle.mjs) ; la version est commitée (avec Cargo.lock) et poussée.
// 3. Release `v<version>` sur GitHub (pré-version pour le bêta), avec l'installeur et son .sig
//    (macOS : le .dmg, et Pooka.app en .tar.gz pour la mise à jour).
// 4. Annonce dans la release fixe `channels`, que lit l'avatar (voir update.rs) : `beta.json`, et
//    `latest.json` pour une version stable. `channels` est une pré-version : elle ne passe jamais
//    pour la dernière version. Une annonce de la même version garde les autres plateformes :
//    Windows et macOS publient chacun la leur, sur leur machine.
// Par la commande gh (GitHub CLI, <https://cli.github.com>), connectée à un compte qui peut écrire
// sur le dépôt (`gh auth login`). Clé de signature des mises à jour : voir bundle.mjs.
import { execFileSync, execSync } from "node:child_process";
import { copyFileSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const REPO = "StudioHalley/pooka";
/** Release fixe qui porte les annonces des canaux (`UPDATES` de update.rs). */
const CHANNELS = "channels";

const app = join(dirname(fileURLToPath(import.meta.url)), "..");
const tauri = join(app, "src-tauri");
const root = join(app, "..");
const windows = process.platform === "win32";

function die(message) {
  console.error(message);
  process.exit(1);
}

const args = process.argv.slice(2);
const version = args[0];
const beta = args.includes("--beta");
// Notes en Markdown (release de GitHub, annonce lue par l'avatar) ; un fichier évite les guillemets
// et les retours à la ligne sur la ligne de commande.
const option = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);
const notesFile = option("--notes-file");
if (notesFile && !existsSync(notesFile)) die(`Notes introuvables : ${notesFile}`);
const notes = notesFile ? readFileSync(notesFile, "utf8").trim() : (option("--notes") ?? "");
if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(version ?? "")) die('usage : npm run release -- <version> [--beta] [--notes "texte" | --notes-file notes.md]');

/** gh : sur le PATH, sinon (Windows, PATH pas encore relu depuis l'installation) son dossier habituel. */
function findGh() {
  const candidates = ["gh", ...(windows ? [join(process.env.ProgramFiles ?? "C:\\Program Files", "GitHub CLI", "gh.exe")] : [])];
  for (const candidate of candidates) {
    try {
      execFileSync(candidate, ["--version"], { stdio: "ignore" });
      return candidate;
    } catch {}
  }
  die("Commande gh (GitHub CLI) introuvable : https://cli.github.com");
}
const GH = findGh();
try {
  execFileSync(GH, ["auth", "status"], { stdio: "ignore" });
} catch {
  die("gh n'est connecté à aucun compte GitHub : gh auth login");
}
/** gh sur le dépôt ; arguments passés tels quels, sans shell. */
const gh = (ghArgs, options = {}) => execFileSync(GH, [...ghArgs, "--repo", REPO], { encoding: "utf8", ...options })?.trim();

const git = (command) => execSync(`git ${command}`, { cwd: root }).toString().trim();
if (git("status --porcelain")) die("Le dépôt a des changements non commités.");
git("pull --ff-only");

// Version dans les fichiers, sans les remettre en forme (seule la première `version` change).
const files = { conf: join(tauri, "tauri.conf.json"), cargo: join(tauri, "Cargo.toml") };
const product = JSON.parse(readFileSync(files.conf, "utf8")).productName;
writeFileSync(files.conf, readFileSync(files.conf, "utf8").replace(/"version": "[^"]*"/, `"version": "${version}"`));
writeFileSync(files.cargo, readFileSync(files.cargo, "utf8").replace(/^version = "[^"]*"/m, `version = "${version}"`));
try {
  execSync("node scripts/bundle.mjs", { cwd: app, stdio: "inherit" });
} catch {
  git("checkout -- app/src-tauri/tauri.conf.json app/src-tauri/Cargo.toml app/src-tauri/Cargo.lock");
  die("Échec de la fabrication : version remise comme avant.");
}
git("add app/src-tauri/tauri.conf.json app/src-tauri/Cargo.toml app/src-tauri/Cargo.lock");
git(`commit -m "Version ${version}"`);
git("push");
const commit = git("rev-parse HEAD");

// Ce que publie cette machine (fichier fabriqué, nom dans la release), et la plateforme qu'il met à
// jour. Les noms viennent de `productName` (Pooka).
const bundle = join(tauri, "target", "release", "bundle");
const [platform, update, extra] = windows
  ? ["windows-x86_64", { file: join(bundle, "nsis", `${product}_${version}_x64-setup.exe`), name: `${product}_${version}_x64-setup.exe` }, []]
  : [
      "darwin-aarch64",
      { file: join(bundle, "macos", `${product}.app.tar.gz`), name: `${product}_${version}_aarch64.app.tar.gz` },
      [{ file: join(bundle, "dmg", `${product}_${version}_aarch64.dmg`), name: `${product}_${version}_aarch64.dmg` }],
    ];
const signature = readFileSync(`${update.file}.sig`, "utf8").trim();

// gh envoie un fichier sous son propre nom : chaque envoi passe par une copie au nom voulu.
const work = mkdtempSync(join(tmpdir(), "pooka-release-"));

/** La release de `tag`, créée au besoin sur le commit de la version. */
function release(tag, { title, body, prerelease }) {
  try {
    gh(["release", "view", tag], { stdio: "ignore" });
    return;
  } catch {}
  const bodyFile = join(work, "body.md");
  writeFileSync(bodyFile, body);
  gh(["release", "create", tag, "--title", title, "--notes-file", bodyFile, "--target", commit, ...(prerelease ? ["--prerelease"] : [])]);
}

/** Pose des fichiers dans la release, à la place de ceux du même nom ; `content` ou `file`. */
function upload(tag, items) {
  const paths = items.map(({ name, file, content }) => {
    const path = join(work, name);
    if (file) copyFileSync(file, path);
    else writeFileSync(path, content);
    return path;
  });
  gh(["release", "upload", tag, ...paths, "--clobber"]);
  for (const { name } of items) console.log(`  ${name}`);
}

/** Annonce `file` publiée dans `channels`, ou null. */
function announced(file) {
  try {
    return JSON.parse(gh(["release", "download", CHANNELS, "--pattern", file, "--output", "-"], { stdio: ["ignore", "pipe", "ignore"] }));
  } catch {
    return null;
  }
}

const url = (tag, name) => `https://github.com/${REPO}/releases/download/${tag}/${name}`;

/** `a` plus récente que `b` (x.y.z, une pré-version passant avant la version). */
function newer(a, b) {
  const parse = (v) => {
    const [main, pre] = v.split("-");
    return { numbers: main.split(".").map(Number), pre };
  };
  const [x, y] = [parse(a), parse(b)];
  for (let i = 0; i < 3; i++) if (x.numbers[i] !== y.numbers[i]) return x.numbers[i] > y.numbers[i];
  if (!x.pre || !y.pre) return !x.pre && !!y.pre;
  return x.pre.localeCompare(y.pre, undefined, { numeric: true }) > 0;
}

try {
  console.log(`Release v${version} sur GitHub (${REPO}) :`);
  release(`v${version}`, { title: `${product} ${version}`, body: notes, prerelease: beta });
  upload(`v${version}`, [...[update, ...extra].map(({ file, name }) => ({ file, name })), { name: `${update.name}.sig`, content: signature }]);

  console.log(`Annonces (release ${CHANNELS}) :`);
  release(CHANNELS, { title: "Update channels", body: "Announcements read by Pooka: latest.json, beta.json.", prerelease: true });
  for (const file of beta ? ["beta.json"] : ["latest.json", "beta.json"]) {
    const current = announced(file);
    // Une version stable n'écrase pas un bêta plus récent.
    if (current && newer(current.version, version)) continue;
    const platforms = current?.version === version ? { ...current.platforms } : {};
    platforms[platform] = { signature, url: url(`v${version}`, update.name) };
    const announce = { version, notes, pub_date: new Date().toISOString(), platforms };
    upload(CHANNELS, [{ name: file, content: JSON.stringify(announce, null, 2) }]);
  }
} finally {
  rmSync(work, { recursive: true, force: true });
}
console.log(`${product} ${version} publié${beta ? " (bêta)" : ""}.`);
