// Fails when the wasm module it is given asks its host for anything.
import { readFileSync } from "node:fs";

const module = new WebAssembly.Module(readFileSync(process.argv[2]));
const imports = WebAssembly.Module.imports(module).map((wanted) => `${wanted.module}.${wanted.name}`);
if (imports.length > 0) {
  console.error(
    `worker: reef-server imports ${imports.join(", ")}, which no Worker provides; run wasm-bindgen over it, as Herald does`,
  );
  process.exit(1);
}
