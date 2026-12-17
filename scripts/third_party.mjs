// Generate THIRD_PARTY_NOTICES.md from the real dependency trees.
//   node scripts/third_party.mjs            (writes THIRD_PARTY_NOTICES.md)
//   node scripts/third_party.mjs --check    (fails if a dependency has an unexpected licence)
import { execSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const ALLOWED = [/MIT/, /Apache-2\.0/, /BSD-[23]-Clause/, /ISC/, /Zlib/, /Unicode-3\.0/, /Unicode-DFS-2016/, /MPL-2\.0/, /BSL-1\.0/, /CC0-1\.0/, /0BSD/, /Unlicense/, /LGPL-2\.1-or-later/, /CDLA-Permissive-2\.0/];
const check = process.argv.includes("--check");

// Rust: runtime (normal) dependencies of the app for every target platform.
const tree = execSync('cargo tree -p modcheckpoint -e normal --target all --prefix none --format "{p}|{l}"', { encoding: "utf8" });
const crates = new Map();
for (const line of tree.split(/\r?\n/)) {
  const [pkg, lic] = line.split("|");
  if (!pkg || pkg.includes("(*)")) continue;
  const m = pkg.trim().match(/^(\S+) v(\S+)/);
  if (!m || m[1].startsWith("modcheckpoint")) continue;
  crates.set(`${m[1]}@${m[2]}`, { name: m[1], version: m[2], license: (lic || "").trim() || "UNKNOWN" });
}

// npm: production dependencies bundled into the UI.
const ls = JSON.parse(execSync("npm ls --omit=dev --all --json", { encoding: "utf8" }));
const npm = new Map();
(function walk(deps) {
  for (const [name, info] of Object.entries(deps || {})) {
    const pj = path.join("node_modules", name, "package.json");
    let license = "UNKNOWN";
    try { license = JSON.parse(fs.readFileSync(pj, "utf8")).license ?? "UNKNOWN"; } catch {}
    npm.set(`${name}@${info.version}`, { name, version: info.version, license: typeof license === "string" ? license : license.type });
    walk(info.dependencies);
  }
})(ls.dependencies);

const all = [...crates.values(), ...npm.values()];
const bad = all.filter((d) => !ALLOWED.some((re) => re.test(d.license)));
if (check) {
  if (bad.length) {
    console.error("Unexpected licences:\n" + bad.map((d) => `  ${d.name} ${d.version}: ${d.license}`).join("\n"));
    process.exit(1);
  }
  console.log(`OK: ${crates.size} crates and ${npm.size} npm packages use allowed licences.`);
  process.exit(0);
}

const summary = {};
for (const d of all) summary[d.license] = (summary[d.license] || 0) + 1;
const table = (rows) => ["| Package | Version | License |", "|---|---|---|", ...rows.sort((a, b) => a.name.localeCompare(b.name)).map((d) => `| ${d.name} | ${d.version} | ${d.license} |`)].join("\n");
const md = `# Third-party notices

ModCheckpoint's own code is released under the [MIT License](LICENSE). The application is built
with the open-source components listed below, each under its own license. This file is generated
from the real dependency trees by \`node scripts/third_party.mjs\` (CI checks it with \`--check\`).

Notable components:

- **Tauri** (MIT / Apache-2.0): desktop application framework. https://tauri.app
- **SQLite** (public domain), bundled through \`rusqlite\` / \`libsqlite3-sys\`. https://sqlite.org
- **BLAKE3** (CC0-1.0 / Apache-2.0): content hashing. https://github.com/BLAKE3-team/BLAKE3
- **React** (MIT): user interface. https://react.dev
- **Microsoft Edge WebView2**: the Windows component that renders the interface. It ships with
  Windows 10/11 and is not redistributed by ModCheckpoint.
- **NSIS** (zlib): used by the Tauri bundler to create the Windows installer.

The logo, banner, icons and screenshots are original works made for this project and are covered
by the MIT License. No game assets are included: game tiles are generated from the game's initials.
Game names in templates are used only to identify games and belong to their respective owners.
ModCheckpoint is not affiliated with Valve, Steam or any game developer.

## License summary

${Object.entries(summary).sort((a, b) => b[1] - a[1]).map(([l, n]) => `- ${l}: ${n}`).join("\n")}

## Rust crates (${crates.size})

${table([...crates.values()])}

## npm packages (${npm.size})

${table([...npm.values()])}
`;
fs.writeFileSync("THIRD_PARTY_NOTICES.md", md);
console.log(`wrote THIRD_PARTY_NOTICES.md: ${crates.size} crates, ${npm.size} npm packages; ${bad.length} need review`);
for (const d of bad) console.log(`  review: ${d.name} ${d.version}: ${d.license}`);
