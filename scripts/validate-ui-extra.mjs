#!/usr/bin/env node
/**
 * Project rules on top of validate-ui.mjs (design.md D14, D15):
 *  - no-raw-color        literal colors outside src/styles/tokens.css
 *  - no-transition-all   `transition: all` / `transition-all`
 *  - no-ease-in          `ease-in` on UI (ease-in-out is allowed)
 *  - hover-needs-media   `:hover` rules must sit inside @media (hover: hover)
 *
 * Usage: node scripts/validate-ui-extra.mjs [target-dir]
 */
import fs from "node:fs";
import path from "node:path";

const ROOT = path.resolve(process.argv[2] || process.cwd());
const SKIP_DIRS = new Set(["node_modules", ".git", "dist", "target", "gen", "coverage", ".kiro", "docs"]);
const TOKENS_FILE = path.join("src", "styles", "tokens.css");
// The OBS overlay theme is installed outside the app, so it carries its own token file.
const TOKEN_FILES = new Set([TOKENS_FILE, path.join("obs-theme", "ael-live", "tokens.css")]);

function walk(dir, out = []) {
  if (!fs.existsSync(dir)) return out;
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    if (SKIP_DIRS.has(e.name)) continue;
    const full = path.join(dir, e.name);
    if (e.isDirectory()) walk(full, out);
    else out.push(full);
  }
  return out;
}

const lineOf = (text, index) => text.slice(0, index).split("\n").length;
const violations = [];
const add = (file, line, rule, message, fix) =>
  violations.push({ file: path.relative(ROOT, file), line, rule, message, fix });

function stripComments(css) {
  return css.replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, " "));
}

function checkHoverGating(file, css) {
  const stack = [];
  let header = "";
  let headerStart = 0;
  for (let i = 0; i < css.length; i++) {
    const ch = css[i];
    if (ch === "{") {
      const h = header.trim();
      if (/:hover\b/.test(h) && !stack.some((s) => /hover\s*:\s*hover/.test(s))) {
        add(file, lineOf(css, headerStart + header.search(/\S/)), "hover-needs-media", `Hover rule "${h}" is not inside @media (hover: hover)`, "Wrap it in @media (hover: hover) and (pointer: fine)");
      }
      stack.push(h);
      header = "";
      headerStart = i + 1;
    } else if (ch === "}") {
      stack.pop();
      header = "";
      headerStart = i + 1;
    } else if (ch === ";") {
      header = "";
      headerStart = i + 1;
    } else {
      header += ch;
    }
  }
}

for (const file of walk(ROOT)) {
  const rel = path.relative(ROOT, file);
  const isCss = file.endsWith(".css");
  const isCode = /\.(tsx|ts)$/.test(file) && !/\.test\.tsx?$/.test(file);
  if (!isCss && !isCode) continue;
  const raw = fs.readFileSync(file, "utf8");
  const text = isCss ? stripComments(raw) : raw;
  let m;

  if (isCss && !TOKEN_FILES.has(rel)) {
    const colorRe = /#[0-9a-fA-F]{3,8}\b|\b(?:rgba?|hsla?|oklch|oklab|lab|lch)\(/g;
    while ((m = colorRe.exec(text))) {
      add(file, lineOf(text, m.index), "no-raw-color", `Literal color "${m[0]}" outside tokens.css`, "Use a semantic role from src/styles/tokens.css");
    }
  }
  if (isCss || isCode) {
    const allRe = /transition\s*:\s*all\b|\btransition-all\b/g;
    while ((m = allRe.exec(text))) {
      add(file, lineOf(text, m.index), "no-transition-all", "Never animate with transition: all", "List the exact properties, transform and opacity only");
    }
    const easeRe = /\bease-in\b(?!-out)/g;
    while ((m = easeRe.exec(text))) {
      add(file, lineOf(text, m.index), "no-ease-in", "ease-in on UI feels slow", "Use var(--ease-out)");
    }
  }
  if (isCss) checkHoverGating(file, text);
}

if (violations.length === 0) {
  console.log("✓ Extra UI rules passed.");
  process.exit(0);
}
console.error(`✗ Found ${violations.length} extra UI rule violation(s):\n`);
for (const v of violations) {
  console.error(`  ${v.file}:${v.line} [${v.rule}]`);
  console.error(`    Problem: ${v.message}`);
  console.error(`    Fix:     ${v.fix}\n`);
}
process.exit(1);
