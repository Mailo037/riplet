import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const read = file => readFileSync(file, 'utf8');
const { version } = JSON.parse(read('package.json'));
const config = JSON.parse(read('src-tauri/tauri.conf.json'));
const cargoVersion = read('src-tauri/Cargo.toml').match(/^version = "(.+)"$/m)?.[1];
if (!/^\d+\.\d+\.\d+$/.test(version) || version !== config.version || version !== cargoVersion) {
  throw new Error('Use the same stable version in package.json, tauri.conf.json and Cargo.toml.');
}

const folder = 'src-tauri/target/release/bundle/nsis';
const name = `Riplet_${version}_x64-setup.exe`;
const signature = read(join(folder, name + '.sig')).trim();
const url = `https://github.com/Mailo037/riplet/releases/download/v${version}/${name}`;
const manifest = {
  version,
  pub_date: new Date().toISOString(),
  platforms: { 'windows-x86_64': { url, signature } },
};
writeFileSync(join(folder, 'latest.json'), JSON.stringify(manifest, null, 2) + '\n');
console.log(`Upload ${name}, ${name}.sig and latest.json from ${folder} to v${version}.`);
