// Writes one version number into every file that carries it.
// Usage: npm run version:set 0.2.0
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.resolve(__dirname, '..');
const VERSION = String.raw`\d+\.\d+\.\d+(?:-[\w.]+)?`;

// Each pattern has the text before the number as its only group; NUMBER
// stands for a version number.
const PLACES = [
  ['package.json', /^(\s*"version": ")NUMBER/m],
  ['package-lock.json', /^(\{\s*"name": "muthur-os-terminal",\s*"version": ")NUMBER/],
  ['package-lock.json', /("": \{\s*"name": "muthur-os-terminal",\s*"version": ")NUMBER/],
  ['src-tauri/Cargo.toml', /^(\[workspace\.package\]\s*version = ")NUMBER/m],
  ['src-tauri/Cargo.lock', /(name = "muthur-cli"\s*version = ")NUMBER/],
  ['src-tauri/Cargo.lock', /(name = "muthur-core"\s*version = ")NUMBER/],
  ['src-tauri/Cargo.lock', /(name = "muthur-os-terminal"\s*version = ")NUMBER/],
  ['src-tauri/tauri.conf.json', /^(\s*"version": ")NUMBER/m],
  ['scripts/install.sh', /^(VERSION=")NUMBER/m],
  ['packaging/arch/PKGBUILD', /^(pkgver=)NUMBER/m],
];

function setVersion(version, root = ROOT) {
  if (!new RegExp(`^${VERSION}$`).test(version)) throw new Error(`Not a version number: ${version}`);
  for (const [file, pattern] of PLACES) {
    const target = path.join(root, file);
    const before = fs.readFileSync(target, 'utf8');
    const place = new RegExp(pattern.source.replace('NUMBER', VERSION), pattern.flags);
    if (!place.test(before)) throw new Error(`${file}: no version number found`);
    fs.writeFileSync(target, before.replace(place, (_, start) => start + version));
  }
}

if (require.main === module) {
  setVersion(process.argv[2] ?? '');
  console.log(`Version set to ${process.argv[2]}. Next: CHANGELOG.md, SECURITY.md, npm run version:check`);
}

module.exports = { PLACES, setVersion };
