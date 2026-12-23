// Copia para ui/estudo/lib só o que o leitor de PDF usa. Rode depois de atualizar pdfjs-dist ou pdf-lib.
import { cpSync, rmSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
const to = "ui/estudo/lib/", pdf = "node_modules/pdfjs-dist/";
rmSync(to, { recursive: true, force: true });
mkdirSync(to, { recursive: true });
cpSync(pdf + "build/pdf.min.mjs", to + "pdf.mjs");
cpSync(pdf + "build/pdf.worker.min.mjs", to + "pdf.worker.mjs");
writeFileSync(to + "pdf_viewer.mjs", readFileSync(pdf + "web/pdf_viewer.mjs", "utf8").replace(/\n\/\/# sourceMappingURL=.*/g, ""));
cpSync(pdf + "web/pdf_viewer.css", to + "pdf_viewer.css");
for (const d of ["cmaps", "standard_fonts", "iccs"]) cpSync(pdf + d, to + d, { recursive: true });
cpSync(pdf + "wasm", to + "wasm", { recursive: true, filter: (f) => !/quickjs/i.test(f) });
cpSync(pdf + "LICENSE", to + "LICENSE-pdfjs");
cpSync("node_modules/pdf-lib/dist/pdf-lib.esm.min.js", to + "pdf-lib.mjs");
cpSync("node_modules/pdf-lib/LICENSE.md", to + "LICENSE-pdf-lib.md");

// Ajustes do Orla: com zoom, a página inteira continua nítida (o original cai para metade ou um
// quarto), e ficam menos páginas prontas na memória, porque cada uma tem mais pontos.
let v = readFileSync(to + "pdf_viewer.mjs", "utf8");
for (const [a, b] of [
  ["const factor = this.enableOptimizedPartialRendering ? 4 : 2;", "const factor = 1.3;"],
  ["const DEFAULT_CACHE_SIZE = 10;", "const DEFAULT_CACHE_SIZE = 5;"],
]) {
  if (v.split(a).length !== 2) throw new Error(`pdf_viewer.mjs mudou: ${a}`);
  v = v.replace(a, b);
}
writeFileSync(to + "pdf_viewer.mjs", v);
for (const f of ["pdf.mjs", "pdf.worker.mjs", "pdf-lib.mjs"]) writeFileSync(to + f, readFileSync(to + f, "utf8").replace(/\n?\/\/# sourceMappingURL=.*/g, ""));
