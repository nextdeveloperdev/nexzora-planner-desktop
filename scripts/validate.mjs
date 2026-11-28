// Config / asset / security validation (no Rust needed). Run locally and in
// CI: node scripts/validate.mjs
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const tauri = join(root, 'src-tauri');
const results = [];
const check = (name, ok, extra = '') => results.push(`${ok ? 'PASS' : 'FAIL'}  ${name}${extra ? '  ' + extra : ''}`);
const read = (...parts) => readFileSync(join(root, ...parts), 'utf8');
const json = (...parts) => JSON.parse(read(...parts));

// --- JSON files parse ------------------------------------------------------------
const jsonFiles = [
  'package.json',
  'src-tauri/tauri.conf.json',
  ...readdirSync(join(tauri, 'capabilities')).map((f) => `src-tauri/capabilities/${f}`),
  ...readdirSync(join(tauri, 'capabilities-dev')).map((f) => `src-tauri/capabilities-dev/${f}`),
];
for (const file of jsonFiles) {
  let ok = true;
  try {
    JSON.parse(read(file));
  } catch (error) {
    ok = false;
    check(`${file} is valid JSON`, false, String(error));
  }
  if (ok) check(`${file} is valid JSON`, true);
}

// --- tauri.conf.json ----------------------------------------------------------------
const conf = json('src-tauri/tauri.conf.json');
check('productName', conf.productName === 'Nexzora Planner');
check('identifier', conf.identifier === 'lk.nexzora.planner');
check('versions match (tauri.conf / Cargo.toml / package.json)', (() => {
  const cargo = read('src-tauri/Cargo.toml').match(/^version = "([^"]+)"/m)?.[1];
  return conf.version === cargo && conf.version === json('package.json').version;
})());
check('no windows from config (built in Rust with navigation guards)', Array.isArray(conf.app.windows) && conf.app.windows.length === 0);
check('withGlobalTauri off', conf.app.withGlobalTauri === false);
check('CSP set for bundled pages', typeof conf.app.security?.csp === 'object' && conf.app.security.csp['script-src'] === "'self'");
check('NSIS installer only', JSON.stringify(conf.bundle.targets) === '["nsis"]');
check('WebView2 bootstrapper embedded', conf.bundle.windows?.webviewInstallMode?.type === 'embedBootstrapper');
check('updater artifacts on', conf.bundle.createUpdaterArtifacts === true);
check(
  'updater endpoint',
  JSON.stringify(conf.plugins.updater.endpoints) ===
    '["https://github.com/nextdeveloperdev/nexzora-planner-desktop/releases/latest/download/latest.json"]',
);
check('updater pubkey present (placeholder or real)', typeof conf.plugins.updater.pubkey === 'string' && conf.plugins.updater.pubkey.length > 10);
check('deep-link scheme', JSON.stringify(conf.plugins['deep-link']?.desktop?.schemes) === '["nexzora-planner"]');
for (const icon of conf.bundle.icon) check(`icon ${icon} exists`, existsSync(join(tauri, icon)));
check('frontendDist exists', existsSync(join(tauri, conf.build.frontendDist)));

// --- Commands, permissions, capabilities -------------------------------------------
const buildRs = read('src-tauri/build.rs');
const commands = [...buildRs.matchAll(/^\s*"([a-z_]+)",/gm)].map((m) => m[1]);
const mainRs = read('src-tauri/src/main.rs');
const handlerBlock = mainRs.match(/generate_handler!\[([\s\S]*?)\]/)?.[1] ?? '';
const handlers = [...handlerBlock.matchAll(/commands::([a-z_]+)/g)].map((m) => m[1]);
check('build.rs lists every registered command', JSON.stringify([...commands].sort()) === JSON.stringify([...handlers].sort()), `${commands.length} / ${handlers.length}`);
const commandsRs = read('src-tauri/src/commands.rs');
for (const name of commands) check(`command ${name} is defined`, new RegExp(`#\\[tauri::command\\]\\s*pub (async )?fn ${name}\\(`).test(commandsRs));

const capabilityFiles = [
  ...readdirSync(join(tauri, 'capabilities')).map((f) => ['capabilities', f]),
  ...readdirSync(join(tauri, 'capabilities-dev')).map((f) => ['capabilities-dev', f]),
];
const capabilities = Object.fromEntries(capabilityFiles.map(([dir, f]) => [`${dir}/${f}`, json('src-tauri', dir, f)]));
const granted = new Set();
const FORBIDDEN = /^(shell|fs|http|process|opener|updater|autostart|notification|global-shortcut|deep-link|window-state|single-instance|clipboard-manager|dialog):/;
for (const [file, cap] of Object.entries(capabilities)) {
  for (const permission of cap.permissions) {
    const id = typeof permission === 'string' ? permission : permission.identifier;
    check(`${file}: no plugin permission exposed to pages (${id})`, !FORBIDDEN.test(id));
    if (id.startsWith('core:')) {
      check(`${file}: core permission is narrow (${id})`, /^core:(event:allow-(listen|unlisten)|window:allow-start-dragging)$/.test(id));
    } else {
      const command = id.replace(/^allow-/, '').replaceAll('-', '_');
      check(`${file}: ${id} maps to a command`, commands.includes(command));
      granted.add(command);
    }
  }
}
for (const name of commands) check(`command ${name} is granted somewhere`, granted.has(name));

const main = capabilities['capabilities/default.json'];
check('main capability: window "main" only', JSON.stringify(main.windows) === '["main"]');
check('main capability: no local access', main.local === false);
check('main capability: only https://plan.nexzora.lk/*', JSON.stringify(main.remote?.urls) === '["https://plan.nexzora.lk/*"]');
const dev = capabilities['capabilities-dev/dev.json'];
check('dev capability: only http://localhost:3002/*, outside the auto-loaded folder', JSON.stringify(dev.remote?.urls) === '["http://localhost:3002/*"]');
check('dev capability added only in debug builds', /#\[cfg\(debug_assertions\)\][\s\S]{0,200}add_capability\(include_str!\("\.\.\/capabilities-dev\/dev\.json"\)\)/.test(read('src-tauri/src/shell.rs')));
const mini = capabilities['capabilities/mini-focus.json'];
check('mini-focus capability: local window only', JSON.stringify(mini.windows) === '["mini-focus"]' && !mini.remote);
const offline = capabilities['capabilities/offline.json'];
check('offline capability: retry only', JSON.stringify(offline.permissions) === '["allow-retry-connect"]' && !offline.remote);
const mainPerms = new Set(main.permissions);
for (const localOnly of ['allow-mini-focus-action', 'allow-get-focus-state', 'allow-retry-connect']) {
  check(`main page cannot call ${localOnly}`, !mainPerms.has(localOnly));
}

// --- Cargo.toml hardening ---------------------------------------------------------------
const cargo = read('src-tauri/Cargo.toml');
const release = cargo.split('[profile.release]')[1] ?? '';
for (const line of ['opt-level = "s"', 'lto = true', 'codegen-units = 1', 'panic = "abort"', 'strip = "symbols"']) {
  check(`release profile: ${line}`, release.includes(line));
}
check('tauri devtools feature not enabled', !/features\s*=\s*\[[^\]]*"devtools"/.test(cargo));
check('no shell / fs / http plugins', !/tauri-plugin-(shell|fs|http)\b/.test(cargo));
check('zeroize, subtle, sha2, getrandom present', ['zeroize', 'subtle', 'sha2', 'getrandom'].every((dep) => new RegExp(`^${dep} =`, 'm').test(cargo)));

// --- Bridge contract ------------------------------------------------------------------------
const bridgeJs = read('src-tauri/src/bridge.js');
const bridgeRs = read('src-tauri/src/bridge.rs');
const plannerFile = resolve(root, '../nexzora-planner/src/lib/desktop-bridge.ts');
let expected = [...bridgeRs.matchAll(/^\s*"([A-Za-z]+)",$/gm)].map((m) => m[1]);
if (existsSync(plannerFile)) {
  const planner = readFileSync(plannerFile, 'utf8');
  const methods = [...(planner.match(/const METHODS = \[([\s\S]*?)\]/)?.[1] ?? '').matchAll(/'([A-Za-z]+)'/g)].map((m) => m[1]);
  check('nexzora-planner METHODS found', methods.length > 0, `${methods.length}`);
  const fromPlanner = ['version', 'platform', ...methods];
  check('bridge member list equals the planner contract', JSON.stringify([...expected].sort()) === JSON.stringify([...fromPlanner].sort()));
  expected = fromPlanner;
} else {
  check('nexzora-planner checkout not found next to this repo (contract compared with bridge.rs only)', true);
}
for (const member of expected) check(`bridge.js defines ${member}`, new RegExp(`\\b${member}:`).test(bridgeJs));
check('bridge is frozen and non-writable', bridgeJs.includes('Object.freeze(bridge)') && bridgeJs.includes('writable: false') && bridgeJs.includes('configurable: false'));
check('bridge only on the planner origin', bridgeJs.includes('window.location.origin !== PLANNER_ORIGIN'));
const invoked = [...bridgeJs.matchAll(/call\('([a-z_]+)'/g)].map((m) => m[1]);
for (const name of invoked) check(`bridge calls a granted main-window command (${name})`, mainPerms.has(`allow-${name.replaceAll('_', '-')}`));

// --- Bundled UI ------------------------------------------------------------------------------
for (const page of ['mini-focus.html', 'offline.html']) {
  const html = read('ui', page);
  for (const ref of [...html.matchAll(/(?:src|href)="([^"]+)"/g)].map((m) => m[1])) {
    check(`ui/${page} -> ${ref} exists`, existsSync(join(root, 'ui', ref)));
  }
  check(`ui/${page} has no inline script`, !/<script(?![^>]*\bsrc=)[^>]*>/.test(html));
}
check("offline screen text", read('ui', 'offline.html').includes("Can't reach Nexzora Planner") && read('ui', 'offline.html').includes('Retry Now'));
for (const file of ['ui/shared.js', 'ui/mini-focus.js', 'ui/offline.js', 'src-tauri/src/bridge.js']) {
  let ok = true;
  try {
    execFileSync(process.execPath, ['--check', join(root, file)], { stdio: 'pipe' });
  } catch {
    ok = false;
  }
  check(`${file} parses`, ok);
}

// --- No secrets ------------------------------------------------------------------------------------
const scanned = [
  ...readdirSync(join(tauri, 'src')).map((f) => `src-tauri/src/${f}`),
  'src-tauri/tauri.conf.json',
  'src-tauri/build.rs',
  ...readdirSync(join(root, 'ui')).filter((f) => !f.endsWith('.svg')).map((f) => `ui/${f}`),
];
const SECRET = /-----BEGIN [A-Z ]*PRIVATE KEY-----|\bAKIA[0-9A-Z]{16}\b|\bghp_[A-Za-z0-9]{30,}|\bsk_(live|test)_[A-Za-z0-9]{10,}|client_secret|api[_-]?key\s*[:=]/i;
for (const file of scanned) check(`${file}: no secret-looking strings`, !SECRET.test(read(file)));

// --- Workflows ------------------------------------------------------------------------------------
const releaseYml = read('.github/workflows/release.yml');
const ciYml = read('.github/workflows/ci.yml');
check('release: tag v* + manual', /tags:\s*\n\s*-\s*['"]?v\*/.test(releaseYml) && releaseYml.includes('workflow_dispatch'));
check('release: windows-latest + tauri-action', releaseYml.includes('windows-latest') && releaseYml.includes('tauri-apps/tauri-action@v0'));
check('release: signing secrets wired', releaseYml.includes('secrets.TAURI_SIGNING_PRIVATE_KEY') && releaseYml.includes('secrets.TAURI_SIGNING_PRIVATE_KEY_PASSWORD'));
check('ci: cargo check + cargo test + validate', ciYml.includes('cargo check') && ciYml.includes('cargo test') && ciYml.includes('scripts/validate.mjs'));
for (const yml of [releaseYml, ciYml]) check('workflow uses spaces, not tabs', !yml.includes('\t'));

console.log(results.join('\n'));
const failed = results.filter((r) => r.startsWith('FAIL'));
console.log(`\n${results.length - failed.length}/${results.length} passed`);
if (failed.length) console.log('\nFailed:\n' + failed.join('\n'));
process.exit(failed.length ? 1 : 0);
