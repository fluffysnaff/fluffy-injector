// Renders the README visuals: node render.mjs [hero] [rebuild]
// Needs `npm install --no-save playwright-core` and Microsoft Edge, or BROWSER set to a Chromium executable.
import { chromium } from "playwright-core";
import { fileURLToPath, pathToFileURL } from "node:url";
import path from "node:path";

const here = path.dirname(fileURLToPath(import.meta.url));
const out = path.dirname(here);
const plates = process.argv.length > 2 ? process.argv.slice(2) : ["hero", "rebuild"];
const browser = await chromium.launch(
  process.env.BROWSER ? { executablePath: process.env.BROWSER } : { channel: "msedge" });

for (const plate of plates) {
  for (const theme of ["dark", "light"]) {
    const page = await browser.newPage({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 2 });
    page.on("pageerror", (error) => { throw error; });
    await page.goto(`${pathToFileURL(path.join(here, `${plate}.html`))}?theme=${theme}`);
    await page.waitForFunction("window.ready === true", null, { timeout: 120_000 });
    const problems = await page.evaluate(() => {
      const frame = document.getElementById("frame"), box = frame.getBoundingClientRect(), found = [];
      for (const font of document.fonts) if (font.status !== "loaded") found.push(`font not loaded: ${font.family}`);
      if (frame.scrollHeight > frame.clientHeight + 1 || frame.scrollWidth > frame.clientWidth + 1) found.push("frame overflows");
      for (const el of frame.querySelectorAll("*:not(defs *)")) {
        const r = el.getBoundingClientRect();
        if (r.right > box.right + 1 || r.bottom > box.bottom + 1 || r.left < box.left - 1 || r.top < box.top - 1)
          found.push(`outside the frame: ${el.tagName} ${el.id || el.className?.baseVal || el.className}`);
        if (el.children.length === 0 && el.scrollWidth > el.clientWidth + 1 && el.clientWidth) found.push(`text clipped: ${el.textContent}`);
      }
      return found;
    });
    if (problems.length) throw new Error(`${plate} ${theme}: ${problems.join("; ")}`);
    const file = path.join(out, `${plate}-${theme}.png`);
    await page.locator("#frame").screenshot({ path: file, omitBackground: true });
    console.log(file);
    await page.close();
  }
}
await browser.close();
