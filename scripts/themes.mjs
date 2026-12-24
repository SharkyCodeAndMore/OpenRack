// Packs themes/<id>.json as themes/<id>.opentheme and writes ui/themes.css, so both always say the same.
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { crc32, deflateRawSync } from "node:zlib";

const { themeCss } = createRequire(import.meta.url)("../ui/theme.js");
const ids = ["vitrina", "nogal", "papel", "arcade", "cenote", "cartucho"];

/** A zip with one file. The date is fixed, so the same theme always gives the same bytes. */
function zip(name, data) {
  const packed = deflateRawSync(data, { level: 9 }), n = Buffer.from(name);
  const common = Buffer.alloc(26);
  common.writeUInt16LE(20, 0); common.writeUInt16LE(0x800, 2); common.writeUInt16LE(8, 4); common.writeUInt16LE(0x5d21, 8);
  common.writeUInt32LE(crc32(data), 10); common.writeUInt32LE(packed.length, 14); common.writeUInt32LE(data.length, 18); common.writeUInt16LE(n.length, 22);
  const local = Buffer.concat([Buffer.from("PK\x03\x04"), common, n, packed]);
  const central = Buffer.concat([Buffer.from("PK\x01\x02"), Buffer.from([20, 0]), common, Buffer.alloc(14), n]);
  const end = Buffer.alloc(22);
  end.write("PK\x05\x06"); end.writeUInt16LE(1, 8); end.writeUInt16LE(1, 10); end.writeUInt32LE(central.length, 12); end.writeUInt32LE(local.length, 16);
  return Buffer.concat([local, central, end]);
}

const css = ids.map(id => {
  const text = readFileSync(`themes/${id}.json`, "utf8").replaceAll("\r\n", "\n");
  writeFileSync(`themes/${id}.opentheme`, zip("theme.json", Buffer.from(text)));
  return themeCss(JSON.parse(text));
});
writeFileSync("ui/themes.css", `/* Written by scripts/themes.mjs from themes/*.json. Change those instead. */\n[data-theme] { color: var(--ink); }\n${css.join("\n")}\n`);
console.log(`${ids.length} themes`);
