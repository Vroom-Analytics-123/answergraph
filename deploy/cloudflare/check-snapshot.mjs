import assert from 'node:assert/strict';
import { existsSync, lstatSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';

const path = fileURLToPath(new URL('./snapshot/guides.db', import.meta.url));
assert(lstatSync(path).isFile(), 'Export a regular snapshot/guides.db file first (not a symlink).');
for (const suffix of ['-wal', '-shm', '-journal']) {
  assert(!existsSync(path + suffix), 'Snapshot must be a closed, standalone SQLite database.');
}
// Immutable avoids creating WAL sidecars while inspecting this already-closed build input.
const sql = query => execFileSync('sqlite3', [`file:${path}?mode=ro&immutable=1`, query], { encoding: 'utf8' }).trim();
assert.equal(sql('PRAGMA integrity_check;'), 'ok');
assert.equal(sql("SELECT count(*) FROM events WHERE type != 'guide_version_published' OR actor_ref IS NOT NULL;"), '0');
assert.equal(sql('SELECT count(*) FROM private_identities;'), '0');
assert(Number(sql('SELECT count(*) FROM events;')) > 0, 'Refusing an empty public snapshot.');
const tables = sql("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name;").split('\n');
assert.deepEqual(tables, ['assertions', 'claims', 'commands', 'content_markers', 'dependencies', 'events', 'private_identities']);
assert.equal(sql("SELECT count(*) FROM events WHERE json_extract(payload, '$.view.synthetic') IS NOT 0;"), '0',
  'Production bundles only real saved guides, not synthetic or unlabeled views.');
console.log(`Public snapshot OK: ${sql('SELECT count(*) FROM events;')} published guide versions; no operational tables/events.`);
