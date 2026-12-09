import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..');

test('every #[contracterror] variant in errors.rs is documented in docs/ERRORS.md', () => {
  const errRs = fs.readFileSync(path.join(root, 'contracts/kinlock/src/errors.rs'), 'utf8');
  const errMd = fs.readFileSync(path.join(root, 'docs/ERRORS.md'), 'utf8');
  const matches = [...errRs.matchAll(/^\s*([A-Z][A-Za-z0-9_]+)\s*=\s*(\d+)/gm)];
  assert.ok(matches.length >= 34, `Expected >=34 Error variants, found ${matches.length}`);
  const missing = matches.filter(([, name]) => !errMd.includes(name)).map(([, name, code]) => `${name}=${code}`);
  assert.deepEqual(missing, [], `Undocumented Error variants: ${missing.join(', ')}`);
});

test('every #[contractevent] struct in events.rs is documented in docs/EVENTS.md', () => {
  const evtRs = fs.readFileSync(path.join(root, 'contracts/kinlock/src/events.rs'), 'utf8');
  const evtMd = fs.readFileSync(path.join(root, 'docs/EVENTS.md'), 'utf8');
  const matches = [...evtRs.matchAll(/pub struct\s+([A-Z][A-Za-z0-9_]+)/g)];
  assert.ok(matches.length >= 7, `Expected >=7 Event structs, found ${matches.length}`);
  const missing = matches.filter(([, name]) => !evtMd.includes(name)).map(([, name]) => name);
  assert.deepEqual(missing, [], `Undocumented Event structs: ${missing.join(', ')}`);
});
