# Version History

Auto-generated from git log.

d28a017 docs(kms): the light GUI on the trial ISO, measured and pictured
22b7a49 test(distro): the install test expects the light GUI on the first screen
0fa3136 docs: the light GUI, feature by feature, and what is unproven on real hardware
00ed928 test(tui): pixel-screen tests no longer depend on what arrives first
23aeebb feat(kms): start by default with the text interface behind it, and tests for the new parts
d5061c0 feat(kms): the desktop's widgets, own keyboard and mouse, two screens
5dd176f docs: auto-update generated docs [skip ci]
42d742b test: pass where /bin/sh is bash, as on Arch Linux
66e1d47 test(tui): do not depend on the folder's depth or the machine's load
d2a1206 build(arch): install the renderer prototype as the command muthur-kms
5ea0bf7 docs: auto-update generated docs [skip ci]
16c3419 feat(kms): make the renderer prototype ready to try on real machines
c26fd71 docs: auto-update generated docs [skip ci]
76bedb7 feat(kms): prototype of MUTHUR's own renderer
2010965 docs: auto-update generated docs [skip ci]
4dd6db1 ci: remove the temporary repeated boot test
ca71b1d docs: update the README line count
c9a4bfc feat(tui): lay the text interface out like the desktop edition
5e9cd16 docs: update README counters
c029006 test(tui): wait for the prompt before typing or reading the cursor
264b476 ci: temporary repeated boot test
f6b5ef5 test(distro): start iwd after the simulated radios exist
a868be2 docs: update README counters
b5bb07a test(distro): keep the simulated radios' interfaces in the Wi-Fi test
0bd4934 docs: auto-update generated docs [skip ci]
2357ccc test(distro): check the microcode without depending on the runner's CPU
58b7930 test(distro): look up the Wi-Fi interface names instead of assuming them
b6a31de docs: update README counters
815aa16 chore: keep the line endings of tauri.conf.json
9548457 docs: update README counters
88ad55f build(deps): update field-offset to 0.3.8
5c4fa5e chore(deps): update field-offset, 0.3.6 was yanked
631010f fix(distro): reset the screen before falling back to the plain console
c02e236 feat(distro): open the text interface on the first screen and drop Node.js from the packages
82fb43d feat: add muthur shell, the full-screen text interface
728bb1a feat: share the backend in a Rust library and add a native muthur program
57e7993 fix(distro): make the live ISO and installed system usable on real computers
6e2c9cc ci: temporary dump of upstream archiso files
5e0d291 chore(release): 0.2.0
d22c09f docs: auto-update generated docs [skip ci]
ccc4be3 fix(install): install Xwayland on Debian, whose cage needs it
45b26ec fix(install): boot into MUTHUR on Debian and Ubuntu
1b399e0 docs(security): the installer no longer touches the seat group
86ad248 fix(install): one launcher and one update path, without seatd
17bb3ec docs: auto-update generated docs [skip ci]
ca21a71 docs: the edition choice belongs to 0.2.0
ff69ea0 test(distro): allow the journal's one normal restart
d176fa4 fix(distro): do not start seatd on the images
4ace07b fix(distro): installs that stopped halfway, and kiosk services
cfa306a fix(distro): say why when the desktop cannot be removed
