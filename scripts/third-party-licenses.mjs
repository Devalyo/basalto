#!/usr/bin/env node
// Writes THIRD_PARTY_LICENSES.txt: the licence texts of the third-party software
// compiled into the Basalto binary (Rust crates, the Rust standard library, npm
// packages in the interface bundle and the CSS Tailwind generates). `--check` only compares; `npm run validate` uses it so the
// file cannot fall behind Cargo.lock or package-lock.json.
//
// Texts come from the packages themselves. Where a package offers a choice
// ("MIT OR Apache-2.0"), MIT is used. A package without a licence text gets the
// standard text, taken from another package's file, never typed here.
import { spawnSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const project = resolve(dirname(fileURLToPath(import.meta.url)), '..');
export const OUTPUT = join(project, 'THIRD_PARTY_LICENSES.txt');
const TARGET = 'x86_64-unknown-linux-gnu';
const LICENSE_FILE = /^(licen[cs]e|copying|unlicense|notice)/i;

/**
 * SPDX ids whose texts must be reproduced for an expression. Of the options in each
 * term, MIT is preferred, then any licence the package ships a text for.
 */
export function chooseLicenses(expression, shipped = null) {
  const normalized = expression.replace(/\//g, ' OR ').replace(/\s+/g, ' ').trim();
  const conjuncts = splitTopLevel(stripParens(normalized), ' AND ');
  return conjuncts.map((term) => {
    const options = splitTopLevel(stripParens(term), ' OR ').map((option) => stripParens(option).trim());
    const available = shipped ? options.filter((option) => shipped.has(option)) : options;
    if (available.includes('MIT')) return 'MIT';
    if (available.length > 0) return available[0];
    return options.includes('MIT') ? 'MIT' : options[0];
  });
}

function stripParens(text) {
  let value = text.trim();
  while (value.startsWith('(') && value.endsWith(')') && balanced(value.slice(1, -1))) value = value.slice(1, -1).trim();
  return value;
}

function balanced(text) {
  let depth = 0;
  for (const char of text) {
    depth += char === '(' ? 1 : char === ')' ? -1 : 0;
    if (depth < 0) return false;
  }
  return depth === 0;
}

function splitTopLevel(text, separator) {
  const parts = [];
  let depth = 0;
  let start = 0;
  for (let index = 0; index < text.length; index += 1) {
    if (text[index] === '(') depth += 1;
    if (text[index] === ')') depth -= 1;
    if (depth === 0 && text.startsWith(separator, index)) {
      parts.push(text.slice(start, index));
      start = index + separator.length;
    }
  }
  parts.push(text.slice(start));
  return parts;
}

/**
 * The licences whose full text a file contains, judged by their operative wording.
 * A file can hold several (one crate ships MIT and Apache-2.0 in one file); a short
 * notice that only names a licence contains none.
 */
export function classify(raw) {
  // Licence files wrap their sentences anywhere; compare the wording on one line.
  const text = raw.replace(/\s+/g, ' ');
  const found = [];
  if (/Mozilla Public License,? (Version|v\.?) ?2\.0/i.test(text) && /Definitions/i.test(text)) found.push('MPL-2.0');
  if (/Apache License,? ?Version 2\.0/i.test(text) && /TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION/i.test(text)) found.push('Apache-2.0');
  if (/UNICODE LICENSE V3|UNICODE, INC\. LICENSE AGREEMENT/i.test(text)) found.push('Unicode-3.0');
  if (/This is free and unencumbered software released into the public domain/i.test(text)) found.push('Unlicense');
  if (/SIL OPEN FONT LICENSE/i.test(text)) found.push('OFL-1.1');
  if (/Permission is hereby granted, free of charge/i.test(text) && !found.includes('Unicode-3.0')) {
    found.push(/The above copyright notice and this permission notice shall be included/i.test(text) ? 'MIT' : 'MIT-0');
  }
  if (/Redistribution and use in source and binary forms/i.test(text)) {
    found.push(/Neither the name/i.test(text) ? 'BSD-3-Clause' : 'BSD-2-Clause');
  }
  if (/Permission to use, copy, modify, and\/or distribute this software for any/i.test(text)) {
    found.push(/provided that the above copyright notice/i.test(text) ? 'ISC' : '0BSD');
  }
  if (/This software is provided ['‘]as-is['’]/i.test(text)) found.push('Zlib');
  if (/CC0 1\.0 Universal|Creative Commons Legal Code/i.test(text)) found.push('CC0-1.0');
  return found;
}

export function normalize(text) {
  return text.replace(/\r\n?/g, '\n').split('\n').map((line) => line.replace(/\s+$/, '')).join('\n')
    .replace(/^\n+/, '').replace(/\n+$/, '');
}

/** Licence and notice files of one package, with what each states. */
function readLicenseFiles(directory) {
  return readdirSync(directory)
    .filter((name) => LICENSE_FILE.test(name) && !name.endsWith('.spdx'))
    .sort()
    .map((name) => {
      const text = normalize(readFileSync(join(directory, name), 'utf8'));
      return { name, text, licenses: classify(text), notice: /^notice/i.test(name) };
    });
}

/**
 * Texts for one package. `fallback(license, pkg)` supplies `{ text, source }` when the
 * package ships no text for a licence it uses; it returns null when none is known.
 */
export function textsFor(pkg, files, fallback) {
  const shipped = new Set(files.filter((file) => !file.notice).flatMap((file) => file.licenses));
  const statements = files.filter((file) => !file.notice && file.licenses.length === 0);
  const texts = [];
  let statementsAdded = false;
  for (const license of chooseLicenses(pkg.license, shipped)) {
    const matching = files.filter((file) => !file.notice && file.licenses.includes(license));
    if (matching.length > 0) {
      texts.push(...matching.map((file) => ({ license, text: file.text, origin: file.name })));
    } else {
      const borrowed = fallback(license, pkg);
      if (!borrowed) throw new Error(`${pkg.name} ${pkg.version}: no ${license} text in the package and no fallback`);
      // The package's own licence statement (such as a COPYING file naming the
      // copyright holders) is kept next to the standard text.
      if (!statementsAdded) texts.push(...statements.map((file) => ({ license: 'STATEMENT', text: file.text, origin: file.name })));
      statementsAdded = true;
      texts.push({ license, ...borrowed, origin: 'fallback' });
    }
    if (license === 'Apache-2.0') {
      texts.push(...files.filter((file) => file.notice).map((file) => ({ license: 'NOTICE', text: file.text, origin: file.name })));
    }
  }
  return texts;
}

// The release build: `cargo build --release -p basalto --features tauri/custom-protocol`.
const RELEASE_FEATURES = 'tauri/custom-protocol';

/** Runs a Rust tool from the project's toolchain (scripts/common.sh). */
function toolchain(command, args) {
  const script = 'source scripts/common.sh && basalto_use_toolchain "$1" && shift && "$@"';
  const result = spawnSync('bash', ['-c', script, '_', project, command, ...args], { cwd: project, encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 });
  if (result.status !== 0) throw new Error(`${command} ${args[0]} failed:\n${result.stderr}`);
  return result.stdout;
}

function cargo(args) {
  return toolchain('cargo', [...args, '--offline', '--locked']);
}

/**
 * Third-party crates compiled into the desktop binary. `cargo tree` gives the exact
 * set for the release features (`cargo metadata` unifies features across the whole
 * workspace and lists crates the binary never builds); `cargo metadata` gives each
 * crate's licence, authors and source folder.
 */
function rustCrates() {
  const tree = cargo(['tree', '-p', 'basalto', '--features', RELEASE_FEATURES, '--target', TARGET, '-e', 'normal', '--prefix', 'none', '-f', '{p}']);
  const compiled = new Set(tree.split('\n').map((line) => line.match(/^(\S+) v(\S+)/)).filter(Boolean).map((match) => `${match[1]} ${match[2]}`));
  const metadata = JSON.parse(cargo(['metadata', '--format-version', '1', '--filter-platform', TARGET]));
  const crates = metadata.packages.filter((pkg) => pkg.source && compiled.has(`${pkg.name} ${pkg.version}`))
    .map((pkg) => ({
      kind: 'crate', name: pkg.name, version: pkg.version, license: pkg.license ?? '',
      authors: pkg.authors ?? [], repository: pkg.repository ?? null, directory: dirname(pkg.manifest_path),
    }))
    .sort(byNameVersion);
  const described = new Set(metadata.packages.map((pkg) => `${pkg.name} ${pkg.version}`));
  const missing = [...compiled].filter((key) => !described.has(key));
  if (missing.length > 0) throw new Error(`cargo metadata does not describe: ${missing.join(', ')}`);
  return crates;
}

/** npm packages that reach the production bundle: `dependencies`, transitively. */
function npmPackages() {
  const manifest = JSON.parse(readFileSync(join(project, 'package.json'), 'utf8'));
  const seen = new Map();
  const stack = Object.keys(manifest.dependencies ?? {});
  while (stack.length > 0) {
    const name = stack.pop();
    if (seen.has(name)) continue;
    const directory = join(project, 'node_modules', name);
    const pkg = JSON.parse(readFileSync(join(directory, 'package.json'), 'utf8'));
    seen.set(name, {
      kind: 'npm', name, version: pkg.version, license: pkg.license, directory,
      authors: [spdxCopyright(directory) ?? (typeof pkg.author === 'string' ? pkg.author : pkg.author?.name)].filter(Boolean),
      repository: null,
    });
    stack.push(...Object.keys(pkg.dependencies ?? {}));
  }
  const tailwind = JSON.parse(readFileSync(join(project, 'node_modules', 'tailwindcss', 'package.json'), 'utf8'));
  seen.set('tailwindcss', {
    kind: 'npm', name: 'tailwindcss', version: tailwind.version, license: tailwind.license,
    directory: join(project, 'node_modules', 'tailwindcss'), authors: [], repository: null,
    note: 'build tool; its generated CSS (Preflight base styles and utilities) is in the interface bundle',
  });
  return [...seen.values()].sort(byNameVersion);
}

/** The copyright line an SPDX metadata file declares (used by packages without a text file). */
function spdxCopyright(directory) {
  const spdx = readdirSync(directory).find((name) => name.endsWith('.spdx'));
  if (!spdx) return null;
  return readFileSync(join(directory, spdx), 'utf8').match(/^PackageCopyrightText:\s*(.+)$/m)?.[1].trim() ?? null;
}

// Code-point order, not localeCompare: the file must not depend on the machine's locale.
function compare(a, b) {
  return a < b ? -1 : a > b ? 1 : 0;
}

function compareVersions(a, b) {
  const left = a.split(/[.+-]/);
  const right = b.split(/[.+-]/);
  for (let index = 0; index < Math.max(left.length, right.length); index += 1) {
    const x = left[index] ?? '';
    const y = right[index] ?? '';
    const difference = /^\d+$/.test(x) && /^\d+$/.test(y) ? Number(x) - Number(y) : compare(x, y);
    if (difference !== 0) return difference;
  }
  return 0;
}

function byNameVersion(a, b) {
  return compare(a.name, b.name) || compareVersions(a.version, b.version);
}

/**
 * Texts for packages that ship none, as `{ text, source }`: a sibling crate's file,
 * the MPL-2.0 text from cssparser, or the MIT text with the package's authors.
 */
function fallbacks(crates, filesOf) {
  const reference = (name, license) => {
    const pkg = crates.find((item) => item.name === name);
    return pkg && filesOf(pkg).find((file) => file.licenses.includes(license) && !file.notice)?.text;
  };
  const mitBody = reference('serde', 'MIT');
  const mpl = reference('cssparser', 'MPL-2.0');
  if (!mitBody?.startsWith('Permission is hereby granted') || !mpl) throw new Error('reference licence texts not found (serde MIT, cssparser MPL-2.0)');
  return (license, pkg) => {
    // A crate from the same repository may ship the file this one lacks (same holder).
    const sibling = pkg.repository && crates.find((item) => item !== pkg && item.repository === pkg.repository
      && filesOf(item).some((file) => file.licenses.includes(license) && !file.notice));
    if (sibling) {
      return { text: filesOf(sibling).find((file) => file.licenses.includes(license) && !file.notice).text, source: `file of ${sibling.name}, same repository` };
    }
    if (license === 'MIT') return { text: mitText(pkg.authors, pkg.name, mitBody), source: 'standard text with the package authors', generated: true };
    if (license === 'MPL-2.0') return { text: mpl, source: 'standard text, as shipped by cssparser' };
    return null;
  };
}

function mitText(authors, name, body) {
  const holders = authors.length > 0 ? authors.map((author) => author.replace(/\s*<[^>]*>/, '')).join(', ') : `the ${name} authors`;
  return `MIT License\n\nCopyright (c) ${holders}\n\n${body}`;
}

/**
 * The Rust standard library, linked into every Rust binary: MIT (chosen from MIT OR
 * Apache-2.0) and Unicode-3.0, with the texts the toolchain ships.
 */
function rustStandardLibrary() {
  const version = toolchain('rustc', ['--version']).match(/^rustc (\S+)/)[1];
  const directory = join(toolchain('rustc', ['--print', 'sysroot']).trim(), 'share', 'doc', 'rust', 'licenses');
  const mit = normalize(readFileSync(join(directory, 'MIT.txt'), 'utf8'));
  const body = mit.slice(mit.indexOf('Permission is hereby granted'));
  const unicode = normalize(readFileSync(join(directory, 'Unicode-3.0.txt'), 'utf8'));
  return {
    kind: 'rust', name: 'Rust standard library', version, license: '(MIT OR Apache-2.0) AND Unicode-3.0',
    authors: [], repository: null, directory,
    files: [
      { name: 'MIT.txt', text: mitText(['The Rust Project Developers (see https://thanks.rust-lang.org)'], 'Rust', body), licenses: ['MIT'], notice: false },
      { name: 'Unicode-3.0.txt', text: unicode, licenses: classify(unicode), notice: false },
    ],
  };
}

export function render(npm, rust, textsOf) {
  const groups = new Map();
  const index = [];
  for (const pkg of [...npm, ...rust]) {
    const entries = [];
    for (const entry of textsOf(pkg)) {
      const key = `${entry.license}\n${entry.text}`;
      if (!groups.has(key)) groups.set(key, { license: entry.license, text: entry.text, users: [], generated: Boolean(entry.generated) });
      const group = groups.get(key);
      group.users.push(`${pkg.name} ${pkg.version}`);
      entries.push({ group, borrowed: entry.source ? `no ${entry.license} text in the package; ${entry.source}` : null });
    }
    index.push({ pkg, entries });
  }
  const ordered = [...groups.values()].sort((a, b) => compare(a.users[0], b.users[0]) || compare(a.license, b.license));
  ordered.forEach((group, position) => { group.number = position + 1; });
  const std = rust.find((pkg) => pkg.kind === 'rust');
  const crates = rust.filter((pkg) => pkg.kind === 'crate');

  const lines = [];
  const rule = (title, mark = '-') => lines.push(title, mark.repeat(title.length), '');
  rule('Third-party licences for Basalto', '=');
  lines.push(
    'Generated by `npm run licenses` (scripts/third-party-licenses.mjs) from Cargo.lock',
    'and package-lock.json. Do not edit by hand: `npm run validate` fails when this file',
    'is out of date.',
    '',
    'It covers the third-party software compiled into the Basalto binary:',
    `- ${npm.length - 1} npm packages in the interface bundle, plus the CSS that Tailwind CSS generates;`,
    `- ${crates.length} Rust crates: the normal dependencies of the desktop application, as built`,
    `  for release (features ${RELEASE_FEATURES}, target ${TARGET});`,
    `- the Rust standard library (Rust ${std.version}). Its MIT text is the toolchain's template`,
    '  with the copyright holder that the library\'s copyright file names. The notices of',
    '  the crates the standard library is itself built from are in',
    '  share/doc/rust/COPYRIGHT-library.html of the Rust toolchain and are not repeated here.',
    '',
    'Where a package offers a choice of licences (for example "MIT OR Apache-2.0"),',
    'Basalto uses the MIT licence, or another offered licence whose text the package',
    'ships, and only that text is reproduced. Identical texts are printed once, with the',
    'packages that use them. Where a package publishes no text for its licence, its index',
    'line says so and names the text used instead: the file of a sibling package from the',
    'same repository, the standard text as another package ships it, or for MIT the',
    'standard text with the package authors as copyright holders.',
    '',
    'Two bundled tools carry their own notices, shown on About and not repeated here:',
    '- the modified vkBasalt build (Zlib, with MIT and BSD-3-Clause parts):',
    '  About > Included vkBasalt build > Build, destination and licences;',
    '- the vkmark preview tool (LGPL-2.1-or-later, complete source included):',
    '  About > Preview scenes > vkmark licences.',
    '',
  );
  const mpl = index.filter((item) => item.entries.some(({ group }) => group.license === 'MPL-2.0'));
  if (mpl.length > 0) {
    rule('Source code of MPL-2.0 components');
    lines.push('These crates are under the Mozilla Public License 2.0 and are used unmodified.', 'Their source code is available at:');
    for (const { pkg } of mpl) {
      lines.push(`- ${pkg.name} ${pkg.version}: https://crates.io/crates/${pkg.name}/${pkg.version}${pkg.repository ? ` (repository ${pkg.repository})` : ''}`);
    }
    lines.push('');
  }
  rule('Package index');
  for (const { pkg, entries } of index) {
    const note = pkg.note ? ` (${pkg.note})` : '';
    const texts = [...entries].sort((a, b) => a.group.number - b.group.number)
      .map(({ group, borrowed }) => `#${group.number}${borrowed ? ` (${borrowed})` : ''}`).join(', ');
    lines.push(`${pkg.kind.padEnd(5)} ${pkg.name} ${pkg.version}${note}: ${pkg.license}; text ${texts}`);
  }
  lines.push('');
  rule('Licence texts');
  for (const group of ordered) {
    const label = { NOTICE: 'Apache-2.0 NOTICE', STATEMENT: 'Licence statement of the package' }[group.license] ?? group.license;
    lines.push(`[#${group.number}] ${label}${group.generated ? ' (standard text with the package authors)' : ''}`);
    lines.push(`Used by: ${group.users.join(', ')}`, '', group.text, '', '-'.repeat(78), '');
  }
  return `${lines.join('\n').replace(/\n+$/, '')}\n`;
}

function generate() {
  const crates = rustCrates();
  const npm = npmPackages();
  const cache = new Map();
  const filesOf = (pkg) => {
    if (pkg.files) return pkg.files;
    if (!cache.has(pkg.directory)) cache.set(pkg.directory, readLicenseFiles(pkg.directory));
    return cache.get(pkg.directory);
  };
  const fallback = fallbacks(crates, filesOf);
  return render(npm, [rustStandardLibrary(), ...crates], (pkg) => textsFor(pkg, filesOf(pkg), fallback));
}

function main() {
  const check = process.argv.includes('--check');
  const text = generate();
  if (check) {
    const current = existsSync(OUTPUT) ? readFileSync(OUTPUT, 'utf8') : '';
    if (current !== text) {
      console.error('THIRD_PARTY_LICENSES.txt is out of date. Run `npm run licenses` and commit the result.');
      process.exit(1);
    }
    console.log('THIRD_PARTY_LICENSES.txt is current.');
    return;
  }
  writeFileSync(OUTPUT, text);
  console.log(`Wrote ${OUTPUT} (${(text.length / 1024).toFixed(0)} KiB).`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    main();
  } catch (error) {
    console.error(error.message);
    process.exit(1);
  }
}
