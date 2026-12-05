import assert from 'node:assert/strict';
// Deliberately outside Vitest's *.test / *.spec discovery: this uses node:test.
import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { chooseLicenses, classify, textsFor } from './third-party-licenses.mjs';

const project = resolve(dirname(fileURLToPath(import.meta.url)), '..');
function fixture(t) {
  const root = mkdtempSync(join(tmpdir(), 'basalto workflow '));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  mkdirSync(join(root, 'scripts'));
  for (const name of ['common.sh', 'desktop.sh', 'test-native.sh', 'validate.sh']) {
    copyFileSync(join(project, 'scripts', name), join(root, 'scripts', name));
  }
  return root;
}
function executable(path, body = 'exit 0') {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, `#!/bin/bash\n${body}\n`, { mode: 0o755 });
}
function invoke(root, script, args = [], extra = {}) {
  const env = { ...process.env };
  delete env.CARGO_HOME;
  delete env.RUSTUP_HOME;
  return spawnSync('/bin/bash', [join(root, 'scripts', script), ...args], {
    env: { ...env, ...extra }, encoding: 'utf8', timeout: 5000, cwd: tmpdir(),
  });
}
function toolchain(root, extra = {}) {
  const env = { ...process.env };
  delete env.CARGO_HOME;
  delete env.RUSTUP_HOME;
  return spawnSync('/bin/bash', ['-c',
    'source "$1/scripts/common.sh"; basalto_use_toolchain "$1"; printf "%s\\n%s\\n%s\\n" "${CARGO_HOME:-unset}" "${RUSTUP_HOME:-unset}" "$RUSTUP_AUTO_INSTALL"',
    'test', root], { env: { ...env, ...extra }, encoding: 'utf8', timeout: 5000 });
}

test('selects the repository toolchain with space-containing paths', (t) => {
  const root = fixture(t);
  executable(join(root, '.tooling/cargo/bin/cargo'));
  mkdirSync(join(root, '.tooling/rustup/toolchains'), { recursive: true });
  const result = toolchain(root);
  assert.equal(result.status, 0);
  assert.equal(result.stdout, `${root}/.tooling/cargo\n${root}/.tooling/rustup\n0\n`);
});
test('incomplete local tooling falls back without changing homes', (t) => {
  const root = fixture(t);
  executable(join(root, '.tooling/cargo/bin/cargo'));
  assert.equal(toolchain(root).stdout, 'unset\nunset\n0\n');
});
test('explicit toolchain homes are respected', (t) => {
  const root = fixture(t);
  executable(join(root, '.tooling/cargo/bin/cargo'));
  mkdirSync(join(root, '.tooling/rustup/toolchains'), { recursive: true });
  assert.equal(toolchain(root, { CARGO_HOME: '/custom/cargo', RUSTUP_HOME: '/custom/rustup' }).stdout,
    '/custom/cargo\n/custom/rustup\n0\n');
});
test('one explicit home is never mixed with repository tooling', (t) => {
  const root = fixture(t);
  executable(join(root, '.tooling/cargo/bin/cargo'));
  mkdirSync(join(root, '.tooling/rustup/toolchains'), { recursive: true });
  assert.equal(toolchain(root, { RUSTUP_HOME: '/custom/rustup' }).stdout, 'unset\n/custom/rustup\n0\n');
});
test('help does not need Rust or frontend dependencies', (t) => {
  const result = invoke(fixture(t), 'desktop.sh', ['dev', '--help']);
  assert.equal(result.status, 0);
  assert.match(result.stdout, /npm start/);
});
test('unknown modes and missing release binaries fail actionably', (t) => {
  const root = fixture(t);
  assert.equal(invoke(root, 'desktop.sh', ['unknown']).status, 2);
  const missing = invoke(root, 'desktop.sh', ['run']);
  assert.equal(missing.status, 1);
  assert.match(missing.stderr, /desktop:build/);
});
test('release invocation forwards arguments literally and preserves exit status', (t) => {
  const root = fixture(t);
  executable(join(root, 'target/release/basalto'), 'printf "ARG=%s\\n" "$@"; exit 7');
  const result = invoke(root, 'desktop.sh', ['run', 'argument with spaces', '$(not-a-command)']);
  assert.equal(result.status, 7);
  assert.match(result.stdout, /ARG=argument with spaces\nARG=\$\(not-a-command\)/);
});
test('development and package commands use the local CLI with exact arguments', (t) => {
  const root = fixture(t);
  executable(join(root, 'scripts/doctor.sh'));
  executable(join(root, 'node_modules/.bin/tauri'), 'printf "ARG=%s\\n" "$@"');
  assert.equal(invoke(root, 'desktop.sh', ['dev', '--no-watch']).stdout, 'ARG=dev\nARG=--no-watch\n');
  assert.equal(invoke(root, 'desktop.sh', ['build']).stdout, 'ARG=build\nARG=--bundles\nARG=deb,rpm\n');
});
test('failed prerequisite check stops before running the CLI', (t) => {
  const root = fixture(t);
  executable(join(root, 'scripts/doctor.sh'), 'exit 3');
  executable(join(root, 'node_modules/.bin/tauri'), 'echo SHOULD_NOT_RUN');
  const result = invoke(root, 'desktop.sh', ['dev']);
  assert.equal(result.status, 3);
  assert.doesNotMatch(result.stdout, /SHOULD_NOT_RUN/);
});
test('native capture rejects a personal display and unknown options', (t) => {
  const root = fixture(t);
  const result = invoke(root, 'test-native.sh', ['--capture']);
  assert.equal(result.status, 2);
  assert.match(result.stderr, /private test display/);
  assert.equal(invoke(root, 'test-native.sh', ['--unknown']).status, 2);
});

test('native close guard has permission to destroy only the main window', () => {
  const capability = JSON.parse(readFileSync(join(project, 'src-tauri/capabilities/default.json'), 'utf8'));
  assert.deepEqual(capability.windows, ['main']);
  assert.ok(capability.permissions.includes('core:window:allow-destroy'));
  assert.ok(capability.permissions.includes('dialog:allow-message'));
});

test('quality gate rejects arguments and runs locked offline checks', (t) => {
  const root = fixture(t);
  assert.equal(invoke(root, 'validate.sh', ['--unknown']).status, 2);
  for (const name of ['vitest', 'tsc', 'vite']) executable(join(root, 'node_modules/.bin', name));
  executable(join(root, 'bin/cargo'), 'printf "CARGO=%s\\n" "$*"');
  executable(join(root, 'bin/npm'), 'printf "NPM=%s\\n" "$*"');
  const result = invoke(root, 'validate.sh', [], { PATH: `${root}/bin:${process.env.PATH}` });
  assert.equal(result.status, 0);
  assert.match(result.stdout, /NPM=run licenses -- --check/);
  assert.match(result.stdout, /NPM=run check/);
  assert.match(result.stdout, /CARGO=test --workspace --locked --offline/);
  assert.match(result.stdout, /CARGO=clippy --workspace --locked --offline --all-targets -- -D warnings/);
  executable(join(root, 'bin/cargo'), 'exit 9');
  assert.equal(invoke(root, 'validate.sh', [], { PATH: `${root}/bin:${process.env.PATH}` }).status, 9);
});

const MIT_WRAPPED = `Copyright (c) 2020 Example

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software. The above copyright notice and this permission
notice shall be included in all copies or substantial portions of the Software.`;
const APACHE = `Apache License
Version 2.0, January 2004

TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION`;

test('licence choice prefers MIT, then a licence whose text the package ships', () => {
  assert.deepEqual(chooseLicenses('MIT OR Apache-2.0'), ['MIT']);
  assert.deepEqual(chooseLicenses('Apache-2.0/MIT'), ['MIT']);
  assert.deepEqual(chooseLicenses('(MIT OR Apache-2.0) AND Unicode-3.0'), ['MIT', 'Unicode-3.0']);
  assert.deepEqual(chooseLicenses('Apache-2.0 AND MIT'), ['Apache-2.0', 'MIT']);
  // brotli-decompressor: offers MIT but ships only the BSD text.
  assert.deepEqual(chooseLicenses('BSD-3-Clause/MIT', new Set(['BSD-3-Clause'])), ['BSD-3-Clause']);
  // No text shipped at all: MIT, so the standard text can be supplied.
  assert.deepEqual(chooseLicenses('Unlicense OR MIT', new Set()), ['MIT']);
});

test('licence texts are recognised by their wording, wherever lines wrap', () => {
  assert.deepEqual(classify(MIT_WRAPPED), ['MIT']);
  assert.deepEqual(classify('Permission is hereby granted, free of charge, to any person.'), ['MIT-0']);
  // chrono ships MIT and Apache-2.0 in one file; both count.
  assert.deepEqual(classify(`${MIT_WRAPPED}\n\n${APACHE}`).sort(), ['Apache-2.0', 'MIT']);
  // A statement that only names licences holds no licence text.
  assert.deepEqual(classify('Licensed under the Apache License, Version 2.0 <LICENSE-APACHE> or the MIT license'), []);
  // The Unicode licence uses MIT-like wording but is not MIT-0.
  assert.deepEqual(classify('UNICODE LICENSE V3\n\nPermission is hereby granted, free of charge, to any person'), ['Unicode-3.0']);
});

test('a package without its licence text gets the fallback after its own statement', () => {
  const statement = { name: 'COPYING', text: 'Copyright 2016 Example.\nLicensed under MIT or Apache-2.0.', licenses: [], notice: false };
  const fallback = (license) => (license === 'MIT' ? { text: 'MIT standard text', source: 'standard text with the package authors' } : null);
  const texts = textsFor({ name: 'siphasher', version: '1.0.3', license: 'MIT/Apache-2.0' }, [statement], fallback);
  assert.deepEqual(texts.map((entry) => [entry.license, entry.origin]), [['STATEMENT', 'COPYING'], ['MIT', 'fallback']]);
  assert.equal(texts[1].source, 'standard text with the package authors');
  assert.throws(() => textsFor({ name: 'x', version: '1.0.0', license: 'ISC' }, [], fallback), /no ISC text in the package and no fallback/);
});

test('an Apache-2.0 package keeps its NOTICE file', () => {
  const files = [
    { name: 'LICENSE', text: APACHE, licenses: ['Apache-2.0'], notice: false },
    { name: 'NOTICE', text: 'Example notice', licenses: [], notice: true },
  ];
  const texts = textsFor({ name: 'y', version: '1.0.0', license: 'Apache-2.0' }, files, () => null);
  assert.deepEqual(texts.map((entry) => [entry.license, entry.origin]), [['Apache-2.0', 'LICENSE'], ['NOTICE', 'NOTICE']]);
});
