import { createHash, createPublicKey, verify } from 'node:crypto';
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
verifyInstaller(join(folder, name), signature);
const url = `https://github.com/Mailo037/riplet/releases/download/v${version}/${name}`;
const manifest = {
  version,
  pub_date: new Date().toISOString(),
  platforms: { 'windows-x86_64': { url, signature } },
};
writeFileSync(join(folder, 'latest.json'), JSON.stringify(manifest, null, 2) + '\n');
console.log(`Upload ${name}, ${name}.sig and latest.json from ${folder} to v${version}.`);

// Check both Minisign signatures before publishing an update to existing clients.
function verifyInstaller(path, encodedSignature) {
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
    throw new Error('Invalid installer signature or signed version');
  }
}
