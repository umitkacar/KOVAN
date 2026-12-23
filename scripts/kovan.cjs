#!/usr/bin/env node
// No postinstall, shell, network requests, credentials or platform fallback.
const { spawnSync } = require('node:child_process');
const { join } = require('node:path');
const target = { 'linux:x64': 'Linux-x86_64', 'darwin:arm64': 'Darwin-arm64' }[process.platform + ':' + process.arch];
if (!target || (process.platform === 'linux' && !process.report.getReport().header.glibcVersionRuntime)) {
  console.error('KOVAN requires Linux x64 with glibc or macOS arm64. See https://github.com/umitkacar/kovan-z/blob/main/docs/install.md');
  process.exit(1);
}
const program = join(__dirname, 'native', target, 'release', 'kovan');
const args = process.argv.slice(2);
try {
  if (typeof process.execve === 'function') {
    process.execve(program, [program, ...args], process.env);
  } else {
    const child = spawnSync(program, args, {stdio: 'inherit', shell: false});
    if (child.error) throw child.error;
    if (child.signal) process.kill(process.pid, child.signal);
    process.exitCode = child.status ?? 1;
  }
} catch (err) {
  console.error('Cannot start the bundled KOVAN binary (' + (err.code || 'unknown error') + '). Check your platform and reinstall.');
  process.exitCode = 1;
}
