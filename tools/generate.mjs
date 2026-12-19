import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { chromium } from "playwright-core";
import { PNG } from "pngjs";
import { Resvg } from "@resvg/resvg-js";
import { svgPathProperties } from "svg-path-properties";
import { DOMParser } from "linkedom";
import { toSvg } from "kubai-icons/line";
import { attach } from "./node_modules/kubai-icons/dist/line-motion.js";
import { duoPose } from "./node_modules/kubai-icons/dist/duotone.js";
import { lineIconMarkup } from "./node_modules/kubai-icons/dist/line.js";

const root = new URL("../", import.meta.url);
const catalog = JSON.parse(readFileSync(new URL("tools/icons.json", root)));
const entries = [];
const size = 48;
const check = process.argv.includes("--check");
const browser = await chromium.launch({
  executablePath: process.env.CHROMIUM ?? chromium.executablePath(),
  args: ["--disable-gpu"],
});
try {
  const page = await browser.newPage();
  await page.context().setOffline(true);
  for (const [name, options] of Object.entries(catalog).sort()) {
    if (!/^[a-z][a-z0-9]*(-[a-z0-9]+)*$/.test(name)) throw Error(`Invalid icon name ${name}`);
    const source = options.source ?? name;
    const style = options.duotone ? "duotone" : "line";
    const icon = (await import(`kubai-icons/${style}/icons/${source}`)).default;
    const color = options.color ?? (options.duotone ? "#ed8b10" : "#dedbd6");
    const variant = options.variant ?? "outline";
    const markup = options.librsvg
      ? `<svg xmlns="http://www.w3.org/2000/svg" data-variant="${variant}" viewBox="${icon.viewBox}" width="48" height="48" fill="none">${lineIconMarkup(icon, { variant })}</svg>`
      : toSvg(icon, { size, color, variant: options.variant });
    const svg = new DOMParser().parseFromString(markup, "image/svg+xml").documentElement;
    const motion = options.duotone || options.static ? null : attach(svg, icon.line.fx);
    const frames = [];
    for (let i = 0; i <= (options.static ? 0 : 80); i++) {
      const v = Math.sin((Math.PI * i) / 80);
      if (options.motion === "lift")
        svg.querySelector('[data-l="all"]').setAttribute("transform", `translate(0 ${-v})`);
      else if (motion) {
        if (i || options.librsvg) motion.at((i * motion.length) / 80);
        else motion.rest();
      }
      const pose = svg.cloneNode(true);
      if (options.motion === "fly" || options.motion === "turn") {
        pose
          .querySelector('[data-l="all"]')
          .setAttribute(
            "transform",
            options.motion === "fly" ? `translate(${v} ${-v})` : `rotate(${15 * v} 8 8)`,
          );
      } else if (i && options.duotone) {
        for (const [key, attrs] of Object.entries(duoPose(icon, i / 80))) {
          for (const group of pose.querySelectorAll(`[data-l="${key}"]`)) {
            for (const [attr, value] of Object.entries(attrs)) group.setAttribute(attr, value);
          }
        }
      }
      if (options.resvg || options.static) {
        // resvg does not normalize dash lengths via pathLength="1".
        for (const group of pose.querySelectorAll("[stroke-dasharray]")) {
          const dash = parseFloat(group.getAttribute("stroke-dasharray"));
          group.removeAttribute("stroke-dasharray");
          for (const path of group.querySelectorAll("path")) {
            const length = new svgPathProperties(path.getAttribute("d")).getTotalLength();
            path.setAttribute("stroke-dasharray", `${dash * length} ${2 * length}`);
          }
        }
      }
      if (options.motion === "trace") {
        for (const group of pose.querySelectorAll("[stroke-dasharray]")) {
          const len =
            group.getAttribute("data-l") === "slash" ? Math.hypot(2, 16) : Math.hypot(9, 10);
          group.setAttribute(
            "stroke-dasharray",
            `${parseFloat(group.getAttribute("stroke-dasharray")) * len} 36`,
          );
        }
        frames.push(
          `<svg width="48" height="48" viewBox="0 0 24 24" fill="none" opacity="${i === 0 ? 1 : 0.45}">${icon.markup}</svg>${i ? pose.toString() : ""}`,
        );
      } else frames.push(pose.toString());
    }
    const strip = new PNG({ width: size, height: size * frames.length });
    if (options.librsvg) {
      const body = frames
        .map((frame, i) => `<g transform="translate(0 ${size * i})">${frame}</g>`)
        .join("")
        .replaceAll("currentColor", color);
      const input = `<svg width="48" height="${strip.height}" xmlns="http://www.w3.org/2000/svg">${body}</svg>`;
      strip.data = PNG.sync.read(execFileSync("rsvg-convert", [], { input })).data;
    } else if (options.resvg || options.static) {
      frames.forEach((frame, i) =>
        PNG.sync.read(new Resvg(frame).render().asPng()).data.copy(strip.data, i * size * size * 4),
      );
    } else {
      const png = await page.evaluate(
        async ({ frames, size, rotate }) => {
          const canvas = document.createElement("canvas");
          canvas.width = size;
          canvas.height = size * frames.length;
          const ctx = canvas.getContext("2d");
          for (const [i, frame] of frames.entries()) {
            const image = new Image();
            image.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(frame);
            await image.decode();
            ctx.save();
            ctx.translate(size / 2, (i + 0.5) * size);
            if (rotate) ctx.rotate(Math.PI / 2);
            ctx.drawImage(image, -size / 2, -size / 2);
            ctx.restore();
          }
          return canvas.toDataURL().split(",")[1];
        },
        { frames, size, rotate: options.rotate },
      );
      strip.data = PNG.sync.read(Buffer.from(png, "base64")).data;
    }
    const first = strip.data.subarray(0, size * size * 4);
    if (!first.some((v, i) => i % 4 === 3 && v)) throw Error(`Empty rest frame: ${name}`);
    if (!options.static && !strip.data.some((v, i) => v !== first[i % first.length]))
      throw Error(`No motion for ${name}; mark it static in icons.json`);
    const file = new URL(`assets/${name}.png`, root);
    const original = existsSync(file) ? PNG.sync.read(readFileSync(file)) : undefined;
    if (
      original?.width !== size ||
      original.height !== strip.height ||
      !original.data.equals(strip.data)
    ) {
      if (check) {
        console.error(`Missing or changed pixels: ${name}`);
        process.exitCode = 1;
      } else writeFileSync(file, PNG.sync.write(strip));
    }
    const rust = name
      .split("-")
      .map((w) => w[0].toUpperCase() + w.slice(1))
      .join("");
    entries.push(`    ${rust} => ("${name}", ${!options.static}),`);
  }
} finally {
  await browser.close();
}
const code = `icons! {\n${entries.join("\n")}\n}\n`;
const output = new URL("src/catalog.rs", root);
if (check) {
  if (readFileSync(output, "utf8") !== code) throw Error("Catalog out of date");
} else writeFileSync(output, code);
if (!process.exitCode) console.log(`${check ? "Verified" : "Generated"} ${entries.length} icons`);
