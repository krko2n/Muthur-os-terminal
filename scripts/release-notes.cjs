// Prints the text of a GitHub release: the changelog section of a version and
// how to install it. Usage: node scripts/release-notes.cjs 0.2.0 [--final]
//
// --final is used for a real release and wants the release date in the
// changelog heading.
const fs = require('node:fs');
const path = require('node:path');

function changelogSection(changelog, version) {
  const lines = changelog.split(/\r?\n/);
  const start = lines.findIndex((line) => line.startsWith(`## [${version}]`));
  if (start < 0) throw new Error(`CHANGELOG.md has no section for ${version}`);
  const end = lines.findIndex((line, index) => index > start && line.startsWith('## ['));
  const body = lines.slice(start + 1, end < 0 ? undefined : end).join('\n');
  return { heading: lines[start], body: body.replace(/\n---\s*$/, '').trim() };
}

function releaseNotes(changelog, version, { final = false } = {}) {
  const { heading, body } = changelogSection(changelog, version);
  if (!body) throw new Error(`The changelog section for ${version} is empty`);
  if (final && !/ - \d{4}-\d{2}-\d{2}$/.test(heading)) throw new Error(`Set the release date in CHANGELOG.md: ${heading}`);
  // The summary first, then how to get it, then the long list.
  const list = body.search(/^### /m);
  const summary = list < 0 ? body : body.slice(0, list).trim();
  const changes = list < 0 ? '' : `\n## All changes\n\n${body.slice(list)}\n`;
  return `${summary}

## Install

**Arch, Debian, Ubuntu, Fedora, from source (recommended).** Also sets up starting at boot, and \`make update\` keeps it current:

\`\`\`bash
git clone https://github.com/krko2n/Muthur-os-terminal.git
cd Muthur-os-terminal
./install.sh
\`\`\`

**Debian 12+ and Ubuntu 22.04+, as a package.** Download the \`.deb\` below, then:

\`\`\`bash
sudo apt install ./muthur-os-terminal_${version}_amd64.deb
\`\`\`

**Any Linux, without installing.** Download the AppImage below, then:

\`\`\`bash
chmod +x muthur-os-terminal_${version}_amd64.AppImage
./muthur-os-terminal_${version}_amd64.AppImage
\`\`\`

The AppImage has the desktop app and its offline notes, but not the \`muthur\` terminal commands. Those need Node.js 18 or newer, which Ubuntu 22.04 does not have; the app itself works there.

**Check a download** with \`SHA256SUMS\` in the same folder:

\`\`\`bash
sha256sum --check --ignore-missing SHA256SUMS
\`\`\`
${changes}`;
}

if (require.main === module) {
  const [version, ...flags] = process.argv.slice(2);
  const changelog = fs.readFileSync(path.resolve(__dirname, '..', 'CHANGELOG.md'), 'utf8');
  try {
    process.stdout.write(releaseNotes(changelog, version, { final: flags.includes('--final') }));
  } catch (error) {
    console.error(error.message);
    process.exit(1);
  }
}

module.exports = { releaseNotes };
