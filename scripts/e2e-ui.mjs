// End-to-end UI test against the REAL desktop app (Windows / WebView2).
// The app is started with a remote-debugging port and driven through Playwright over CDP.
//
//   node scripts/e2e-ui.mjs <path-to-modcheckpoint.exe> <demo-root-created-by-seed_demo>
//
// Requires `playwright-core` (no browser download needed).
import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { chromium } from "playwright-core";

const [exe, demo] = process.argv.slice(2);
if (!exe || !demo) {
  console.error("usage: node scripts/e2e-ui.mjs <exe> <demo-root>");
  process.exit(2);
}
const data = path.join(demo, "data");
const skyrim = path.join(demo, "games", "Skyrim Special Edition", "Data");
const ini = path.join(demo, "games", "Documents", "My Games", "Skyrim Special Edition");
const port = 9333;
let passed = 0;
const ok = (cond, msg) => {
  if (!cond) throw new Error("FAILED: " + msg);
  passed++;
  console.log("  ✓ " + msg);
};

const app = spawn(exe, [], {
  env: { ...process.env, MODCHECKPOINT_DATA_DIR: data, MODCHECKPOINT_START_VIEW: "changes:Skyrim", WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` },
  stdio: "ignore",
});

async function connect() {
  for (let i = 0; i < 60; i++) {
    try {
      return await chromium.connectOverCDP(`http://127.0.0.1:${port}`);
    } catch {
      await new Promise((r) => setTimeout(r, 500));
    }
  }
  throw new Error("could not connect to the app's webview");
}

let browser;
try {
  browser = await connect();
  const page = browser.contexts()[0].pages()[0];
  page.setDefaultTimeout(15000);
  await page.waitForSelector("text=files changed since your last checkpoint");
  console.log("Changes view");
  ok(await page.locator(".tab .count").innerText() === "2", "unsaved changes badge shows 2");

  console.log("Save a checkpoint");
  await page.locator(".game-header button", { hasText: "Save checkpoint" }).click();
  await page.fill('input[placeholder^="e.g. Added SkyUI"]', "E2E checkpoint");
  await page.locator(".modal-f button", { hasText: "Save checkpoint" }).click();
  await page.waitForSelector("text=Checkpoint “E2E checkpoint” saved.");
  ok(await page.locator(".tl-card.selected", { hasText: "E2E checkpoint" }).count() === 1, "new checkpoint selected on the timeline");
  ok(await page.locator(".tl-card.selected .current-pill").count() === 1, "new checkpoint is marked Current");
  ok(await page.locator(".tab .count").count() === 0, "no unsaved changes after saving");

  console.log("Folder watcher");
  fs.writeFileSync(path.join(ini, "Skyrim.ini"), "[General]\nsLanguage=ENGLISH\n\n[Display]\nfShadowDistance=1.0\n");
  await page.waitForSelector(".tab .count", { timeout: 20000 });
  ok(true, "watcher noticed an external edit and the Changes badge appeared");

  console.log("Restore an older checkpoint");
  await page.locator(".tl-card", { hasText: "Added forest & grass overhaul" }).click();
  await page.locator("button", { hasText: "Restore this checkpoint" }).click();
  await page.waitForSelector(".big-numbers");
  const restored = Number((await page.locator(".big-number b").first().innerText()).replace(/\D/g, ""));
  ok(restored > 0, `restore preview lists ${restored} file(s) to restore`);
  ok(await page.locator("text=Your current files are safe.").count() === 1, "safety explanation is shown");
  await page.locator(".modal-f button", { hasText: "Restore checkpoint" }).click();
  await page.waitForSelector("text=Every file was verified.");
  ok(!fs.existsSync(path.join(skyrim, "textures", "sky", "nebula.dds")), "file added later was removed from disk");
  ok(fs.existsSync(path.join(skyrim, "LushForests.esp")), "checkpoint files present on disk");
  ok(fs.readFileSync(path.join(ini, "Skyrim.ini"), "utf8").includes("fShadowDistance=3000"), "INI restored to the checkpoint's version (3000)");

  console.log("Undo the restore");
  await page.locator(".toast button", { hasText: "Undo" }).click();
  await page.waitForSelector("text=Undone: your files are back to how they were.");
  ok(fs.existsSync(path.join(skyrim, "textures", "sky", "nebula.dds")), "undo brought back the removed file");
  ok(fs.readFileSync(path.join(ini, "Skyrim.ini"), "utf8").includes("fShadowDistance=1.0"), "undo restored the unsaved INI edit");
  ok(await page.locator(".tl-card", { hasText: "Before restoring" }).count() >= 1, "safety checkpoint appears on the timeline");

  console.log("Compare + text diff");
  await page.locator(".tab", { hasText: "Compare" }).click();
  await page.waitForSelector(".change.clickable");
  await page.locator(".change.clickable").first().click();
  await page.locator(".diff tr.insert, .diff tr.delete, .callout.info").first().waitFor();
  ok(true, "text diff viewer opened");
  await page.keyboard.press("Escape");

  console.log("Switch profile");
  await page.locator(".profile-btn").click();
  await page.locator(".menu-item", { hasText: "Survival playthrough" }).click();
  await page.locator(".modal-f button", { hasText: "Switch profile" }).click();
  await page.waitForSelector("text=Switched to “Survival playthrough”.");
  ok((await page.locator(".profile-btn").innerText()).includes("Survival playthrough"), "profile switcher shows the new profile");
  ok(await page.locator(".tab .count").count() === 0, "no unsaved changes right after switching");

  console.log("Storage + verify");
  await page.locator(".nav-btn", { hasText: "Storage" }).click();
  await page.locator("button", { hasText: "Verify backups" }).click();
  await page.waitForSelector("text=stored files are intact.");
  ok(true, "backup verification reports all files intact");

  console.log(`\nE2E PASSED (${passed} checks)`);
} catch (e) {
  console.error("\n" + (e?.stack || e));
  process.exitCode = 1;
} finally {
  await browser?.close().catch(() => {});
  app.kill();
}
