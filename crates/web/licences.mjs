// Prints the licences of everything that ends up in the page. Each text stands there once, below all that have it.
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";

const TARGET = "wasm32-unknown-unknown";
const wanted = ["metadata", "--format-version=1", "--locked", `--filter-platform=${TARGET}`];
const { packages, resolve } = JSON.parse(execFileSync("cargo", wanted, { maxBuffer: 2 ** 28 }));

// What `web` is made of. What only builds or tests it isn't in the page.
const nodes = new Map(resolve.nodes.map((node) => [node.id, node]));
const used = new Set();
const add = (id) => {
  if (used.has(id)) return;
  used.add(id);
  const isInside = ({ dep_kinds }) => dep_kinds.some(({ kind }) => kind === null);
  nodes.get(id).deps.filter(isInside).forEach(({ pkg }) => add(pkg));
};
add(packages.find(({ name, source }) => name === "web" && !source).id);

const crates = packages
  .filter(({ id, source }) => used.has(id) && source)
  .map(({ name, version, license, manifest_path }) => ({ name, version, license, folder: dirname(manifest_path) }));
const lock = JSON.parse(readFileSync(join(import.meta.dirname, "package-lock.json"), "utf8"));
const scripts = Object.entries(lock.packages)
  .filter(([folder, { dev }]) => folder && !dev)
  .map(([folder, { version, license }]) => ({
    name: folder.replace(/.*node_modules\//, ""), version, license, folder: join(import.meta.dirname, folder),
  }));

const texts = new Map();
for (const { name, version, license, folder } of [...crates, ...scripts]) {
  const files = existsSync(folder) ? readdirSync(folder).filter((file) => /^(licen[cs]e|copying|notice|ofl)/i.test(file)) : [];
  const read = files.sort().flatMap((file) => {
    try {
      return [readFileSync(join(folder, file), "utf8").replace(/\s+$/gm, "").trim()];
    } catch {
      return []; // A folder with all of them, which `license` names as well.
    }
  });
  for (const text of read.length ? read : [`Licence: ${license}`]) {
    texts.set(text, [...(texts.get(text) ?? []), `${name} ${version}`]);
  }
}
const line = "-".repeat(80);
console.log([...texts].map(([text, names]) => `${names.sort().join(", ")}\n\n${text}`).join(`\n\n${line}\n\n`));
