// Signs dist/OpenRack-Setup-<version>.exe and writes latest.json, which installed copies read to update.
// Push latest.json only after the release is public.
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

const { version } = JSON.parse(readFileSync("package.json"));
const file = `OpenRack-Setup-${version}.exe`;
const [url = `https://github.com/SharkyCodeAndMore/OpenRack/releases/download/v${version}/${file}`, out = "latest.json"] = process.argv.slice(2);
const key = process.env.OPENRACK_KEY || join(homedir(), ".tauri", "openrack.key");
execFileSync(process.execPath, ["node_modules/@tauri-apps/cli/tauri.js", "signer", "sign", "-f", key, "-p", "", "--app-version", version, `dist/${file}`], { stdio: ["ignore", "ignore", "inherit"] });
const signature = readFileSync(`dist/${file}.sig`, "utf8").trim();
writeFileSync(out, JSON.stringify({ version, platforms: { "windows-x86_64": { url, signature } } }, null, 2) + "\n");
console.log(`${out}: ${version}`);
