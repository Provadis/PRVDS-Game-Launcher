// Checks an update signature like the installed apps do, before it is published:
//   node scripts/verify-signature.mjs <file>        (reads <file>.sig)
// The public key comes from PRVDS_UPDATER_PUBKEY. Both are minisign files,
// base64-encoded once more by Tauri.
import { createHash, createPublicKey, verify } from "node:crypto";
import { readFileSync } from "node:fs";

const lines = (base64) => Buffer.from(base64.trim(), "base64").toString("utf8").split(/\r?\n/);
const raw = (line) => Buffer.from(line ?? "", "base64");

const file = process.argv[2];
const publicKey = raw(lines(process.env.PRVDS_UPDATER_PUBKEY ?? "")[1]);
const [, signatureLine, comment = "", globalLine] = lines(readFileSync(`${file}.sig`, "utf8"));
const signature = raw(signatureLine);
const trusted = comment.replace(/^trusted comment: /, "");

// Algorithm (2 bytes), key id (8), then the key or the signature.
const key = createPublicKey({
  key: { kty: "OKP", crv: "Ed25519", x: publicKey.subarray(10).toString("base64url") },
  format: "jwk",
});
const hash = createHash("blake2b512").update(readFileSync(file)).digest();
const valid =
  signature.subarray(0, 2).toString() === "ED" &&
  signature.subarray(2, 10).equals(publicKey.subarray(2, 10)) &&
  verify(null, hash, key, signature.subarray(10)) &&
  verify(null, Buffer.concat([signature.subarray(10), Buffer.from(trusted)]), key, raw(globalLine));

if (!valid) {
  console.error(`::error::The signature of ${file} does not match TAURI_UPDATER_PUBKEY.`);
  process.exit(1);
}
console.log(`Signature of ${file} is valid (${trusted}).`);
