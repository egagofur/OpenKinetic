#!/usr/bin/env node
/**
 * Whole-Screen UI Validator (Loth Pattern)
 * Zero-dependency deterministic checker for tokens, arbitrary values,
 * component replacements, and per-view limits defined in *.meta.json.
 *
 * Usage: node scripts/validate-ui.mjs [target-dir]
 */

import fs from "node:fs";
import path from "node:path";

const ROOT = path.resolve(process.argv[2] || process.cwd());
const IGNORE_DIRS = new Set([
  "node_modules",
  ".git",
  ".next",
  "dist",
  "build",
  "out",
  ".turbo",
  "coverage",
]);

const UI_PRIMITIVE_PATH_HINTS = [
  `${path.sep}components${path.sep}ui${path.sep}`,
  `${path.sep}ui${path.sep}primitives${path.sep}`,
];

function walk(dir, results = []) {
  if (!fs.existsSync(dir)) return results;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (IGNORE_DIRS.has(entry.name)) continue;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) walk(full, results);
    else results.push(full);
  }
  return results;
}

function isPrimitiveFile(filePath) {
  return UI_PRIMITIVE_PATH_HINTS.some((hint) => filePath.includes(hint));
}

function parseTokens(cssFiles) {
  // Map lowercase hex -> semantic token names
  const hexToSemantic = new Map();
  const varValues = new Map();
  const varDeclRegex = /(--[a-zA-Z0-9_-]+)\s*:\s*([^;]+);/g;

  for (const file of cssFiles) {
    const content = fs.readFileSync(file, "utf8");
    let match;
    while ((match = varDeclRegex.exec(content)) !== null) {
      varValues.set(match[1].trim(), match[2].trim());
    }
  }

  for (const [name, rawVal] of varValues.entries()) {
    let resolved = rawVal;
    const varRef = rawVal.match(/^var\(\s*(--[a-zA-Z0-9_-]+)\s*\)$/);
    if (varRef && varValues.has(varRef[1])) {
      resolved = varValues.get(varRef[1]);
    }
    const hexMatch = resolved.match(/^#([0-9a-fA-F]{3,8})$/);
    if (hexMatch) {
      const hex = `#${hexMatch[1].toLowerCase()}`;
      const list = hexToSemantic.get(hex) || [];
      if (!list.includes(name)) list.push(name);
      hexToSemantic.set(hex, list);
    }
  }
  return hexToSemantic;
}

function loadMetaFiles(files) {
  const metas = [];
  for (const file of files) {
    if (!file.endsWith(".meta.json")) continue;
    try {
      const data = JSON.parse(fs.readFileSync(file, "utf8"));
      metas.push({ file, ...data });
    } catch (err) {
      console.error(`Invalid JSON in ${path.relative(ROOT, file)}: ${err.message}`);
    }
  }
  return metas;
}

function getLineNumber(content, index) {
  return content.slice(0, index).split("\n").length;
}

function validate() {
  const allFiles = walk(ROOT);
  const cssFiles = allFiles.filter((f) => f.endsWith(".css"));
  const codeFiles = allFiles.filter(
    (f) =>
      (f.endsWith(".tsx") || f.endsWith(".jsx")) &&
      !f.endsWith(".test.tsx") &&
      !f.endsWith(".spec.tsx") &&
      !f.endsWith(".stories.tsx")
  );

  const hexToSemantic = parseTokens(cssFiles);
  const metas = loadMetaFiles(allFiles);

  // Build replacement rules from *.meta.json
  const tagReplacements = [];
  let maxPrimaryButtons = null;
  for (const meta of metas) {
    if (Array.isArray(meta.replaces) && meta.component) {
      for (const rawTag of meta.replaces) {
        const tag = rawTag.replace(/[<>]/g, "").trim();
        if (tag) tagReplacements.push({ tag, component: meta.component });
      }
    }
    if (meta.component === "Button" && meta.limits?.maxPrimaryPerView != null) {
      maxPrimaryButtons = Number(meta.limits.maxPrimaryPerView);
    }
  }

  const violations = [];

  for (const file of codeFiles) {
    const rel = path.relative(ROOT, file);
    const content = fs.readFileSync(file, "utf8");
    const primitive = isPrimitiveFile(file);

    // 1. Raw hex colors in JSX/TSX
    const hexRegex = /(?:className|style|color|fill|stroke|bg|border|text)[^=\n]*[=:]\s*["'`{][^"'`\n]*?(#[0-9a-fA-F]{3,8})\b/g;
    let m;
    while ((m = hexRegex.exec(content)) !== null) {
      const hex = m[1].toLowerCase();
      const line = getLineNumber(content, m.index);
      const suggestions = hexToSemantic.get(hex);
      const fix = suggestions?.length
        ? `Use semantic token (${suggestions.join(" / ")}) instead of ${hex}`
        : `Replace raw hex ${hex} with a semantic token from your design system`;
      violations.push({ file: rel, line, rule: "no-raw-hex", message: `Raw hex color ${hex}`, fix });
    }

    // 2. Arbitrary Tailwind bracket values like p-[13px], gap-[7px], bg-[#21201c]
    const arbitraryTwRegex = /\b([a-z-]+-\[[^\]]+\])/g;
    while ((m = arbitraryTwRegex.exec(content)) !== null) {
      const cls = m[1];
      // Skip CSS var references like bg-[var(--surface-primary)]
      if (cls.includes("var(--")) continue;
      const line = getLineNumber(content, m.index);
      violations.push({
        file: rel,
        line,
        rule: "no-arbitrary-value",
        message: `One-off arbitrary value "${cls}"`,
        fix: `Use standard spacing/color scale or semantic token instead of "${cls}"`,
      });
    }

    // 3. Raw HTML elements that have a Design System component replacement
    if (!primitive) {
      for (const { tag, component } of tagReplacements) {
        const rawTagRegex = new RegExp(`<${tag}(?:\\s|>)`, "g");
        while ((m = rawTagRegex.exec(content)) !== null) {
          const line = getLineNumber(content, m.index);
          violations.push({
            file: rel,
            line,
            rule: "use-ds-component",
            message: `Plain <${tag}> used instead of <${component} />`,
            fix: `Replace <${tag}> with <${component} />`,
          });
        }
      }
    }

    // 4. Per-view limit check (e.g. maxPrimaryPerView)
    if (!primitive && maxPrimaryButtons !== null) {
      const primaryRegex = /<Button\b[^>]*\bvariant\s*=\s*["']primary["']/g;
      const matches = [...content.matchAll(primaryRegex)];
      if (matches.length > maxPrimaryButtons) {
        const line = getLineNumber(content, matches[maxPrimaryButtons].index);
        violations.push({
          file: rel,
          line,
          rule: "max-primary-per-view",
          message: `Found ${matches.length} primary <Button /> instances in one view (limit: ${maxPrimaryButtons})`,
          fix: `Demote secondary actions to variant="secondary" or variant="ghost"`,
        });
      }
    }
  }

  if (violations.length === 0) {
    console.log(`✓ UI validation passed (${codeFiles.length} files, ${metas.length} metadata contracts checked).`);
    process.exit(0);
  }

  console.error(`✗ Found ${violations.length} UI design system violation(s):\n`);
  for (const v of violations) {
    console.error(`  ${v.file}:${v.line} [${v.rule}]`);
    console.error(`    Problem: ${v.message}`);
    console.error(`    Fix:     ${v.fix}\n`);
  }
  process.exit(1);
}

validate();
