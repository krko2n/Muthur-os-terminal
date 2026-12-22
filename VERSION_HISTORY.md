# Version History

Auto-generated from git log.

592323b fix(terminal): closing a tab returns to the one used before
23d3020 fix(terminal): open files and tabs in their folder, show start errors
648cd54 chore: stop tracking generated Tauri schemas
090e21a docs: bring README, changelog and roadmap up to date
0251ea4 fix(desktop): terminal, panels, web tabs, globe and settings
cb0f82b fix(packaging): kys on systemd, honest offline pack manifest
59c4c22 feat(packs): real survival field notes, corrected manual
d758fd8 refactor(backend): split main.rs into modules
aa0a86e docs: auto-update generated docs [skip ci]
a361a09 fix(gui): queued terminal commands always wait for Enter
2ead422 docs: auto-update generated docs [skip ci]
54f6e7c test(distro): read the mount check from its exit code
836542e docs: refresh README stats
c681183 fix(distro): unmount the install target cleanly
7f5d126 fix(distro): copy /boot without owners or ACLs in muthur-install
b418d1c test(distro): UEFI mode for the install test
63b5080 feat(distro): muthur-install, an offline installer to disk
1d9a8ba docs: auto-update generated docs [skip ci]
9b59f55 ci: build and boot-test the Bare Core ISO
3ec1eca feat(distro): kiosk preset with a locked root account
6124446 docs: auto-update generated docs [skip ci]
2c00275 fix(gui): process list visible on 1366x768 and 1280x800 screens
12674a3 docs: auto-update generated docs [skip ci]
359c4b8 fix(gui): setup card footer no longer shows options through it
df9d6cd feat: install muthur-offline-pack as a command
c842b30 fix(deps): serde_json 1.0.157 and unyanked pin-project-lite
8a83bb3 fix(checks): format check skips symlinks
867199e fix(deps): clear new cross-spawn critical advisory (lockfile only)
905ad1b feat(distro): Terminal + Session preset (boots into the MUTHUR desktop)
e409291 fix(session): launch the packaged binary in the fullscreen session
9147ae4 docs: terminal-only commands in README; distro plan status
c0b3005 fix(distro): require grub for the UEFI boot mode
767b60c fix(ai): desktop wiki reads installed packs; no truncate panic
a9d422f feat(distro): MUTHUR OS live ISO, Bare Core preset
9758b00 perf(gui): load three.js only with the globe
4a415ec feat(packaging): install content packs; split CLI and desktop packages
1b5ed33 feat(cli): doctor, config validate, package, permissions and wiki commands
af4da4b docs: auto-update generated docs [skip ci]
22baae7 chore: refresh README code stats
23b4906 docs: auto-update generated docs [skip ci]
9ecf7d6 feat: eDEX-style setup tab, keyboard, sounds, status themes and boot-to-MUTHUR
b2f4ab8 fix(packaging): disable makepkg LTO for the Arch package
b43a2e1 fix(packaging): build Arch package from source; CLI runs on older Node
90d48e4 fix(config): CLI reads the same config.toml as the GUI and installer
006f4c9 fix(installer): terminal-only muthur commands never start the GUI session
707c94a chore: keep AGENTS.md private like CLAUDE.md
2e94a27 test: guard theming against hard-coded accent colours
25930a0 test: replace source-grep checks with behavioural tests
abe3849 feat(gui): eDEX-UI memory grid, network module, skewed tabs, theming fixes
0509b77 fix: stop WebGL context leak, duplicate tab names, and HTML truncation panic
