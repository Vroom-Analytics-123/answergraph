import { spawn, spawnSync } from 'node:child_process';

// The API reads credentials from its environment, so the root .env is loaded here, once, for every child.
if (typeof process.loadEnvFile === 'function') {
  try { process.loadEnvFile('.env'); } catch { /* no .env is the normal case: the shell supplies the variables */ }
}

const build = spawnSync(process.execPath, ['node_modules/vite/bin/vite.js', 'build', 'web'], { stdio: 'inherit' });
if (build.status !== 0) process.exit(build.status ?? 1);
const children = [
  spawn(process.execPath, ['node_modules/vite/bin/vite.js', 'build', 'web', '--watch'], { stdio: 'inherit' }),
  spawn('cargo', ['run', '--locked', '-p', 'answergraph-api'], { stdio: 'inherit' }),
];
let stopping = false;
function stop(code: number) {
  if (stopping) return;
  stopping = true;
  process.exitCode = code;
  for (const child of children) child.kill('SIGINT');
}
for (const child of children) {
  child.on('error', error => { console.error(error); stop(1); });
  child.on('exit', code => stop(code ?? 1));
}
process.on('SIGINT', () => stop(0));
process.on('SIGTERM', () => stop(0));
