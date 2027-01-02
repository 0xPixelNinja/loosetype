// Writes latest.json, which installed apps read to find an update, from the signed files in a folder.
// Arguments: the folder, the version, the address the files are downloaded from, tauri.conf.json.
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const PLATFORMS = { "windows-x86_64": "-setup.exe", "darwin-aarch64": ".app.tar.gz" };

const [folder, version, address, config] = process.argv.slice(2);
const fail = (message) => {
  console.error(message);
  process.exit(1);
};

// Tauri wraps minisign's text in base64. Bytes 2 to 10 of its second line name the key pair.
const keyId = (text) => {
  const line = Buffer.from(text, "base64").toString().split("\n")[1];
  return Buffer.from(line, "base64").subarray(2, 10).toString("hex");
};

const pubkey = JSON.parse(readFileSync(config, "utf8")).plugins.updater.pubkey;
if (!pubkey) fail(`${config} has no public key, so no app would take this update.`);

const platforms = {};
for (const [platform, ending] of Object.entries(PLATFORMS)) {
  const name = readdirSync(folder).find((file) => file.endsWith(ending));
  if (!name) fail(`${folder} has no file ending in ${ending}.`);
  const signature = readFileSync(join(folder, `${name}.sig`), "utf8").trim();
  if (keyId(signature) !== keyId(pubkey)) fail(`${name} is signed with a key that the app does not know.`);
  platforms[platform] = { url: `${address}/${name}`, signature };
}
writeFileSync(join(folder, "latest.json"), `${JSON.stringify({ version, platforms }, null, 2)}\n`);
