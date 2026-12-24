// Prepares a folder with nothing but the Tauri CLI, in the version and with the
// checksums from package-lock.json, for the job that signs releases:
//   node scripts/signing-cli.mjs <folder> && npm ci --ignore-scripts --prefix <folder>
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";

const folder = process.argv[2];
const { packages, lockfileVersion } = JSON.parse(readFileSync("package-lock.json", "utf8"));
const cli = "node_modules/@tauri-apps/cli";
const binary = `${cli}-linux-x64-gnu`;
const { version } = packages[cli];
const name = "@tauri-apps/cli";
const only = { ...packages[cli], optionalDependencies: { [`${name}-linux-x64-gnu`]: version } };
const root = { name: "signing-cli", dependencies: { [name]: version } };

mkdirSync(folder, { recursive: true });
writeFileSync(`${folder}/package.json`, JSON.stringify({ ...root, private: true }));
writeFileSync(
  `${folder}/package-lock.json`,
  JSON.stringify({
    name: root.name,
    lockfileVersion,
    requires: true,
    packages: { "": root, [cli]: only, [binary]: packages[binary] },
  }),
);
