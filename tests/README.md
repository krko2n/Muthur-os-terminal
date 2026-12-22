# tests

Test suite for MUTHUR OS Terminal.

## Structure

- `unit/`     - Isolated function/module tests
- `integration/` - Cross-module and backend integration tests
- `smoke/`    - Quick sanity checks (existing: scripts/smoke-test.cjs)
- `gui/`      - The built interface in a real browser, with a stand-in backend

## Running

```sh
npm test              # repo checks, then every tests/unit/*.test.cjs
npm run lint          # type checking via tsc --noEmit
```

`npm test` must not require network access or a GUI.

### GUI tests

They need Playwright, which is deliberately not a dependency of the app:

```sh
npm install --no-save playwright && npx playwright install chromium
npm run build && npm run test:gui
```

CI runs them on every pull request. When you fix an interface bug, add a test
here and check that it fails without the fix. The stand-in backend
(`gui/backend-stub.js`) has to follow the commands in `src-tauri/src/main.rs`.
