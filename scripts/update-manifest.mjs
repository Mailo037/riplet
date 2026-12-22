// Checks the finished files of one version and writes the latest.json that every installed Riplet reads.
// Run: node scripts/update-manifest.mjs <folder with all files>, or --list for the names of the files that need a signature
// Add one system, such as windows-x86_64, to only check its file. That writes no latest.json, because a release needs every system.
import { createHash, createPublicKey, verify } from 'node:crypto';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const read = file => readFileSync(file, 'utf8');
const { version } = JSON.parse(read('package.json'));
const config = JSON.parse(read('src-tauri/tauri.conf.json'));
const cargoVersion = read('src-tauri/Cargo.toml').match(/^version = "(.+)"$/m)?.[1];
if (!/^\d+\.\d+\.\d+$/.test(version) || version !== config.version || version !== cargoVersion) {
  throw new Error('Use the same stable version in package.json, tauri.conf.json and Cargo.toml.');
}

// Every system that updates itself. One new line here and one build job in release.yml add another.
const updates = {
  'windows-x86_64': `Riplet_${version}_x64-setup.exe`,
  'darwin-aarch64': `Riplet_${version}_aarch64.app.tar.gz`,
  'linux-x86_64': `Riplet_${version}_amd64.AppImage`,
  // An installed package asks for its own kind first.
  'linux-x86_64-deb': `Riplet_${version}_amd64.deb`,
};

const [folder, only] = process.argv.slice(2);
if (folder === '--list') {
  console.log(Object.values(updates).join('\n'));
  process.exit();
}
if (!folder || !existsSync(folder)) throw new Error('Name the folder with the finished files.');
if (only && !Object.hasOwn(updates, only)) throw new Error('Unknown system. Use one of ' + Object.keys(updates).join(', ') + '.');
const platforms = {};
for (const [system, name] of Object.entries(updates)) {
  if (only && system !== only) continue;
  const signature = read(join(folder, name + '.sig')).trim();
  verifyFile(join(folder, name), signature);
  platforms[system] = { url: `https://github.com/Mailo037/riplet/releases/download/v${version}/${name}`, signature };
}
if (only) {
  console.log(`${updates[only]} in ${folder} is signed correctly.`);
  process.exit();
}
const manifest = { version, pub_date: new Date().toISOString(), platforms };
writeFileSync(join(folder, 'latest.json'), JSON.stringify(manifest, null, 2) + '\n');
console.log(`Upload everything in ${folder} to v${version}. It updates ${Object.keys(updates).join(', ')}.`);

// Check both Minisign signatures before publishing an update to existing clients.
function verifyFile(path, encodedSignature) {
  const decode = value => Buffer.from(value, 'base64');
  const lines = value => decode(value).toString().trim().split(/\r?\n/);
  const key = decode(lines(config.plugins.updater.pubkey)[1]);
  const [, encoded, comment, globalSignature] = lines(encodedSignature);
  const signed = decode(encoded);
  const algorithm = signed.toString('ascii', 0, 2);
  if (!['ED', 'Ed'].includes(algorithm) || !signed.subarray(2, 10).equals(key.subarray(2, 10))) {
    throw new Error('Unexpected updater signing key or format');
  }
  const publicKey = createPublicKey({
    key: { kty: 'OKP', crv: 'Ed25519', x: key.subarray(10).toString('base64url') },
    format: 'jwk',
  });
  const bytes = readFileSync(path);
  const data = algorithm === 'ED' ? createHash('blake2b512').update(bytes).digest() : bytes;
  const signature = signed.subarray(10);
  const trusted = comment.replace(/^trusted comment: /, '');
  if (!verify(null, data, publicKey, signature) ||
      !verify(null, Buffer.concat([signature, Buffer.from(trusted)]), publicKey, decode(globalSignature)) ||
      !trusted.split('\t').includes('version:' + version)) {
    throw new Error('Invalid signature or signed version of ' + path);
  }
}
