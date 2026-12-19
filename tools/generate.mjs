// Maintainer-only compiler. Only the pinned Kubai modules execute JavaScript.
import { existsSync, mkdirSync, readFileSync, writeFileSync, readdirSync } from "node:fs";
import { DOMParser } from "linkedom";
import { svgPathProperties } from "svg-path-properties";
import { toSvg } from "./node_modules/kubai-icons/dist/icon.js";
import { DURATION } from "./node_modules/kubai-icons/dist/motion.js";
import { duoPose } from "./node_modules/kubai-icons/dist/duotone.js";
import { attach } from "./node_modules/kubai-icons/dist/line-motion.js";

// Kubai's layered runtime also synchronizes mask paths and underlays. Sample
// it on a virtual clock so phase-dependent effects see the exact same times.
let tick;
globalThis.performance = { now: () => 0 };
globalThis.requestAnimationFrame = (callback) => {
  tick = callback;
  return 1;
};
globalThis.cancelAnimationFrame = () => {
  tick = undefined;
};
const { animate } = await import("./node_modules/kubai-icons/dist/runtime.js");

const root = new URL("../", import.meta.url);
const check = process.argv.includes("--check");
const read = (path) => JSON.parse(readFileSync(new URL(path, import.meta.url)));
const studio = read("icons.json");
function emit(path, text) {
  const file = new URL(path, root);
  if (existsSync(file) && readFileSync(file, "utf8") === text) return;
  if (check) throw Error("Stale or missing " + path);
  writeFileSync(file, text);
}

// Each CSS color is affine in currentColor. Store coefficients in thousandths
// so Rust only needs a multiply and an offset per channel, even for nested mixes.
function paint(expr, soft) {
  const vars = soft
    ? {
        "--ki-c": "@900@",
        "--ki-e": "@-840@",
        "--ki-w": "@-650@",
        "--ki-l": "72%",
      }
    : {};
  let value = expr.replaceAll("currentColor", "@0@").replace(/\s+/g, "");
  for (;;) {
    const prev = value;
    value = value
      .replace(/var\((--[\w-]+),([^()]+)\)/g, (_, key, fallback) => vars[key] ?? fallback)
      .replace(
        /color-mix\(insrgb,@(-?\d+)(?:,(\d+))?@(?:([.\d]+)%)?,(#fff(?:fff)?|#000)(?:([.\d]+)%)?\)/gi,
        (_, base, offset, pct, other, complement) => {
          const w = (pct ?? 100 - Number(complement)) / 100;
          const factor = Math.abs(+base) || 1000;
          const bias = offset === undefined ? (+base > 0 ? 1000 - factor : 0) : +offset;
          const a = Math.round(factor * w);
          const b = Math.round(bias * w + (other === "#000" ? 0 : 1000 * (1 - w)));
          if (a === 1000) return "@0@";
          if (b === 0) return `@-${a}@`;
          if (a + b === 1000) return `@${a}@`;
          return `@${a},${b}@`;
        },
      );
    if (value === prev) break;
  }
  if (!/^(?:@-?\d+(?:,\d+)?@|#[a-f0-9]+|none)$/i.test(value)) throw Error("Unknown paint " + expr);
  return value;
}

function prepare(svg, soft) {
  for (const key of ["class", "aria-hidden", "style"]) svg.removeAttribute(key);
  for (const el of svg.querySelectorAll("*")) {
    for (const key of ["fill", "stroke", "stop-color", "flood-color"]) {
      const raw = el.getAttribute(key);
      if (raw && !raw.startsWith("url(")) el.setAttribute(key, paint(raw, soft));
    }
    if (el.hasAttribute("style")) {
      for (const rule of el.getAttribute("style").split(";").filter(Boolean)) {
        const [key, raw] = rule.split(":");
        el.setAttribute(key, paint(raw, soft));
      }
      el.removeAttribute("style");
    }
  }
}

function timeline(svg, icon, opts) {
  const all = svg.querySelector('[data-l="all"]');
  if (opts.static) return () => {};
  if (opts.motion && opts.motion !== "trace")
    return (t) => {
      const v = +Math.sin(Math.PI * t).toFixed(4);
      const poses = {
        lift: `translate(0 ${-v})`,
        turn: `rotate(${15 * v} 8 8)`,
        fly: `translate(${v} ${-v})`,
      };
      all.setAttribute("transform", poses[opts.motion]);
    };
  if (icon.style === "line") {
    svg.setAttribute("data-variant", opts.variant ?? "outline");
    const motion = attach(svg, icon.line.fx);
    if (opts.motion === "trace") {
      const under = all.cloneNode(true);
      under.setAttribute("opacity", "0.45");
      svg.insertBefore(under, all);
    }
    // At exactly length, Kubai resets to rest. Interpolating into that
    // sentinel would reverse a completed turn in one keyframe.
    return (t) => (t === 0 ? motion.rest() : motion.at(Math.min(t, 1 - 1e-8) * motion.length));
  }
  if (icon.style === "duotone")
    return (t) => {
      if (!t) return;
      for (const [key, attrs] of Object.entries(duoPose(icon, t))) {
        for (const el of svg.querySelectorAll(`[data-l="${key}"]`))
          for (const [attr, value] of Object.entries(attrs)) el.setAttribute(attr, value);
      }
    };
  const animator = animate(svg, icon);
  animator.hover(true);
  return (t) => tick(t * DURATION);
}

const lengths = new Map();
function lengthOf(d) {
  if (!lengths.has(d)) lengths.set(d, new svgPathProperties(d).getTotalLength());
  return lengths.get(d);
}
const defaults = {
  transform: "translate(0 0)",
  opacity: "1",
  "stroke-opacity": "1",
  "clip-path": "none",
  "stroke-dasharray": "none",
};
function compile(icon, opts) {
  const raw = toSvg(icon, { variant: opts.variant, id: "k" });
  const svg = new DOMParser().parseFromString(raw, "image/svg+xml").documentElement;
  prepare(svg, opts.variant === "soft");
  const draw = timeline(svg, icon, opts);
  const samples = opts.static ? 0 : icon.style ? 16 : 8;
  const history = new Map();
  for (let i = 0; i <= samples; i++) {
    draw(i / (samples || 1));
    // Convert normalized SVG dashes to user units for engines without pathLength.
    const dashes = new Map();
    for (const g of svg.querySelectorAll("g[stroke-dasharray]")) {
      const fraction = parseFloat(g.getAttribute("stroke-dasharray"));
      for (const path of g.querySelectorAll("path")) {
        const len = lengthOf(path.getAttribute("d"));
        dashes.set(path, `${+(fraction * len).toFixed(3)} ${Math.ceil(2 * len)}`);
      }
    }
    for (const el of svg.querySelectorAll("*")) {
      if (!history.has(el)) history.set(el, new Map());
      const attrs = history.get(el);
      for (const { name, value } of el.attributes) {
        if (
          name.startsWith("data-") ||
          name === "pathLength" ||
          (name === "stroke-dasharray" && el.localName === "g")
        )
          continue;
        if (!attrs.has(name)) attrs.set(name, []);
        let actual = value;
        if (
          (name === "stroke-dasharray" || name === "stroke-dashoffset") &&
          el.hasAttribute("pathLength")
        ) {
          const unit = lengthOf(el.getAttribute("d")) / Number(el.getAttribute("pathLength"));
          actual = value
            .split(/[, ]+/)
            .map((v) => +(unit * v).toFixed(3))
            .join(" ");
        }
        attrs.get(name)[i] = actual;
      }
      if (dashes.has(el)) {
        if (!attrs.has("stroke-dasharray")) attrs.set("stroke-dasharray", []);
        attrs.get("stroke-dasharray")[i] = dashes.get(el);
      }
    }
  }
  const tracks = [];
  const unique = new Map();
  function slot(seq) {
    if (seq.every((x) => x === seq[0])) return seq[0];
    const key = JSON.stringify(seq);
    if (!unique.has(key)) unique.set(key, tracks.push(seq) - 1);
    return "${" + unique.get(key) + "}";
  }
  // Extract only varying coordinates when topology stays constant. Keep
  // discrete path changes intact for the runtime's whole-attribute fallback.
  function compact(seq) {
    const rows = seq.map((s) => s.split(/(-?(?:\d*\.)?\d+(?:e[-+]?\d+)?)/i));
    const first = rows[0];
    if (
      rows.some(
        (row) =>
          row.length !== first.length || row.some((part, i) => !(i % 2) && part !== first[i]),
      )
    )
      return slot(seq);
    let arc = -1;
    return first
      .map((part, i) => {
        if (!(i % 2)) {
          if (/[a-z]/i.test(part)) arc = /a/i.test(part) ? 0 : -1;
          return !part && i > 0 && i < first.length - 1 ? " " : part;
        }
        const values = rows.map((row) => row[i]);
        if (arc >= 0) {
          const field = arc++ % 7;
          // SVG arc flags must switch discretely. Different valid separators
          // force the non-matching-template fallback between 0 and 1.
          if ((field === 3 || field === 4) && values.some((v) => v !== part)) {
            if (first[i + 1].includes(",")) throw Error("Unexpected arc separator");
            return slot(values.map((v) => (v === "0" ? "0," : "1")));
          }
        }
        return slot(values);
      })
      .join("");
  }
  for (const [el, attrs] of history) {
    if (el.localName === "g") el.removeAttribute("stroke-dasharray");
    for (const [name, values] of attrs) {
      // Keep the same pivot and transform structure at rest so the first
      // duotone segment is interpolable too.
      if (icon.style === "duotone" && name === "transform" && !values[0] && values[1]) {
        values[0] = values[1].replace(
          /^translate\([^)]+\) rotate\([^)]+\) scale\([^)]+\) translate\(([-.\d]+) ([-.\d]+)\)$/,
          (_, x, y) => `translate(${-x} ${-y}) rotate(0) scale(1 1) translate(${x} ${y})`,
        );
      }
      const seq = Array.from(
        { length: samples + 1 },
        (_, i) => values[i] ?? defaults[name] ?? values.find((v) => v != null),
      );
      if (name === "stroke-dasharray" && seq.includes("none") && el.hasAttribute("d")) {
        // A full-length dash is equivalent to the undashed rest stroke, and
        // unlike "none" it interpolates into the first numeric draw sample.
        const len = lengthOf(el.getAttribute("d"));
        for (const [i, v] of seq.entries())
          if (v === "none") seq[i] = `${+len.toFixed(3)} ${Math.ceil(2 * len)}`;
      }
      if (name === "transform") {
        const rotation = seq.find((v) => /^rotate\([-.\d]+ [-.\d]+ [-.\d]+\)$/.test(v));
        if (rotation && seq.every((v) => !v || v === "translate(0 0)" || v.startsWith("rotate("))) {
          const identity = rotation.replace(/^rotate\([-.\d]+/, "rotate(0");
          for (const [i, v] of seq.entries()) if (!v || v === "translate(0 0)") seq[i] = identity;
        } else if (seq.every((v) => !v || v.startsWith("translate("))) {
          for (const [i, v] of seq.entries()) if (!v) seq[i] = "translate(0 0)";
        }
      }
      if (seq.every((v) => v === seq[0])) {
        el.setAttribute(name, seq[0]);
        continue;
      }
      el.setAttribute(
        name,
        name === "transform" || name === "d" || name === "stroke-dasharray"
          ? compact(seq)
          : slot(seq),
      );
    }
  }
  if (opts.rotate) {
    const body = svg.innerHTML;
    svg.innerHTML = `<g transform="rotate(90 12 12)">${body}</g>`;
  }
  const source = svg
    .toString()
    .replace(/ (?:data-[\w-]+|pathLength)="[^"]*"/g, "")
    .replaceAll(" />", "/>")
    .replace(
      / transform="translate\([-.\d]+ [-.\d]+\) rotate\(0\) scale\(1 1\) translate\([-.\d]+ [-.\d]+\)"/g,
      (attr) => {
        const [x, y, u, v] = attr
          .match(/[-.\d]+/g)
          .map(Number)
          .filter((_, i) => i < 2 || i > 4);
        return x + u === 0 && y + v === 0 ? "" : attr;
      },
    );
  const color = opts.color ?? (opts.duotone ? "#ed8b10" : icon.style ? "#dedbd6" : "#5393ff");
  // The line runtime allocates a random id per SVG, including references in tracks.
  // If one centered rotation moves all the geometry, Rune can turn a
  // retained vector instead of parsing and rasterizing it on every tick.
  const rotation =
    tracks.length === 1 &&
    tracks[0][0] === "0" &&
    svg.getAttribute("viewBox") === "0 0 24 24" &&
    svg.children.length === 1 &&
    svg.firstElementChild.getAttribute("transform") ===
      "translate(12 12) rotate(${0}) scale(1 1) translate(-12 -12)" &&
    source.split("${").length === 2;
  // Separate a rotating assembly from the foreground/background. Only hoist
  // complete groups: no sibling below the transform may stay stationary.
  const layers = rotationLayers(svg, source, tracks);
  const json = JSON.stringify({
    svg: source,
    tracks,
    color,
    rotation: rotation || undefined,
    layers,
  }).replace(/kl-clip-[a-z0-9]+/g, "kl-clip");
  if (/NaN|Infinity|undefined|currentColor|color-mix\(|var\(|__K__/.test(json))
    throw Error("Unresolved SVG value");
  return json + "\n";
}

function rotationLayers(svg, source, tracks) {
  const turn = "rotate(${0} 15.5 12.5)";
  if (
    !source.includes(turn) ||
    tracks[0][0] !== "0" ||
    svg.getAttribute("viewBox") !== "0 -3 31 31"
  )
    return;
  const [defs, ...groups] = svg.children;
  if (defs.localName !== "defs" || defs.toString().includes("${")) return;
  const spins = groups.map((group) => {
    let node = group;
    while (node.getAttribute("transform") !== turn) {
      if (node.children.length !== 1 || node.hasAttribute("transform")) return false;
      node = node.firstElementChild;
    }
    return !group.toString().replace(turn, "").includes("${");
  });
  const start = spins.indexOf(true),
    end = spins.lastIndexOf(true) + 1;
  if (start < 0 || !spins.slice(start, end).every(Boolean)) return;
  const header = source.slice(0, source.indexOf("</defs>") + 7);
  const body = source.slice(header.length, -6);
  const parts = groups.map((node) =>
    node
      .toString()
      .replace(/ (?:data-[\w-]+|pathLength)="[^"]*"/g, "")
      .replaceAll(" />", "/>"),
  );
  if (parts.join("") !== body || !/^\p{ASCII}+$/u.test(source)) return;
  const before = parts.slice(0, start).join(""),
    after = parts.slice(end).join("");
  if (before.includes("${0}") || after.includes("${0}")) return;
  const layers = {
    head: header.length,
    before: before.length,
    turn: parts.slice(start, end).join("").length,
  };
  // A concentric circle with a variable radius is a uniform scale, not
  // a path morph. Keep the stationary ring separate from this moving hub.
  const hub = parts.slice(end + 1).join("");
  const circle = "M${1} 12.5A${2} ${2} 0 1 0 ${3} 12.5A${2} ${2} 0 1 0 ${1} 12.5Z";
  if (
    hub.includes(circle) &&
    !hub.replaceAll(circle, "").includes("${") &&
    tracks[2].every(
      (v, i) =>
        +v > 0 &&
        Math.abs(+tracks[1][i] + Number(v) - 15.5) < 0.001 &&
        Math.abs(+tracks[3][i] - Number(v) - 15.5) < 0.001,
    )
  ) {
    layers.hub = parts[end].length;
  }
  return layers;
}

function rustName(name) {
  return name.replace(/(^|-)(.)/g, (_, sep, ch) => ch.toUpperCase());
}
const rust = ["// Generated by tools/generate.mjs. Each symbol owns an independent asset."];
for (const [family, folder, prefix, variant] of [
  ["Icon", "studio"],
  ["Line", "line", "line/", "outline"],
  ["LineDuo", "line-duo", "line/", "line-duo"],
  ["Fill", "fill", "line/", "fill"],
  ["SolidTint", "solid-tint", "line/", "solid-tint"],
  ["Duotone", "duotone", "duotone/"],
  ["Layered", "layered", "", "color"],
  ["Soft", "soft", "", "soft"],
]) {
  const names =
    prefix === undefined
      ? Object.keys(studio)
      : read(`node_modules/kubai-icons/dist/${prefix}icons.json`).map((x) => x.name);
  // Verify against the public barrel too, so aliases cannot silently disappear.
  if (prefix !== undefined) {
    const barrel = readFileSync(
      new URL(`node_modules/kubai-icons/dist/${prefix}index.js`, import.meta.url),
      "utf8",
    );
    const exports = [...barrel.matchAll(/default as (\w+)}from'\.\/icons\/([^']+)\.js'/g)];
    const modules = readdirSync(
      new URL(`node_modules/kubai-icons/dist/${prefix}icons/`, import.meta.url),
    ).filter((n) => n.endsWith(".js"));
    const expected = new Set(names);
    if (
      modules.length !== names.length ||
      exports.length !== names.length ||
      exports.some(([, symbol, name]) => !expected.delete(name) || symbol !== rustName(name))
    )
      throw Error(`Upstream exports diverged for ${family}`);
  }
  const dir = new URL(`data/${folder}/`, root);
  if (!check) mkdirSync(dir, { recursive: true });
  const symbols = new Set();
  let bytes = 0,
    animated = 0;
  rust.push("#[allow(non_upper_case_globals)]", `impl ${family} {`);
  for (const name of names.sort()) {
    const opts = prefix === undefined ? studio[name] : { variant };
    const style = prefix ?? (opts.duotone ? "duotone/" : "line/");
    const symbol = rustName(name);
    if (!/^[A-Z][A-Za-z0-9]*$/.test(symbol) || symbols.has(symbol)) throw Error(name);
    symbols.add(symbol);
    const file = `data/${folder}/${name}.json`;
    try {
      const icon = (await import(`kubai-icons/${style}icons/${opts.source ?? name}`)).default;
      const data = compile(icon, opts);
      emit(file, data);
      bytes += data.length;
      if (!data.includes('"tracks":[]')) animated++;
      else if (family === "Icon" && !opts.static) throw Error("Missing Studio motion");
    } catch (cause) {
      throw Error(file, { cause });
    }
    rust.push(`    icon!(${symbol}, include_str!("../${file}"));`);
  }
  rust.push("}");
  if (readdirSync(dir).length !== names.length) throw Error("Unexpected files in " + folder);
  console.log({ family, count: names.length, animated, bytes });
}
emit("src/catalog.rs", rust.join("\n") + "\n");
