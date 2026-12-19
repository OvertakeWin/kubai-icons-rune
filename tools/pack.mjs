import { DOMParser } from "linkedom";
import { deflateRawSync } from "node:zlib";

// Decompose a rigid SVG transform relative to its initial geometry. Rune's
// affine origin is the center, and its translation units are logical points.
const slot = /\$\{(\d+)\}/g;
function affine(transform) {
  let angle = 0,
    scale = 1,
    x = 0,
    y = 0;
  function shift(dx, dy) {
    x += scale * (Math.cos(angle) * dx - Math.sin(angle) * dy);
    y += scale * (Math.sin(angle) * dx + Math.cos(angle) * dy);
  }
  const rest = transform.replace(/(rotate|translate|scale)\(([^()]+)\)/g, (_, op, args) => {
    const [a, b, c] = args.trim().split(/[ ,]+/).map(Number);
    if (op === "translate") shift(a, b ?? 0);
    if (op === "scale") scale *= b === undefined || b === a ? a : NaN;
    if (op === "rotate") {
      if (b !== undefined) shift(b, c);
      angle += (a * Math.PI) / 180;
      if (b !== undefined) shift(-b, -c);
    }
    return "";
  });
  if (rest.trim() || ![scale, x, y, angle].every(Number.isFinite)) return;
  return { angle, scale, x, y };
}

function poses(node, tracks, [left, top, side]) {
  const transform = node.getAttribute("transform") ?? "",
    alpha = node.getAttribute("opacity") ?? "1";
  if (!(transform + alpha).includes("${")) return;
  const samples = tracks[0].map((_, i) => {
    const at = (_, j) => tracks[j][i];
    const matrix = affine(transform.replace(slot, at));
    const opacity = Number(alpha.replace(slot, at));
    if (!matrix || !Number.isFinite(opacity)) return;
    return { ...matrix, opacity };
  });
  if (samples.includes(undefined) || samples[0].scale <= 0) return;
  const initial = samples[0],
    cx = left + side / 2,
    cy = top + side / 2;
  return samples.map(({ angle, scale, x, y, opacity }) => {
    const r = angle - initial.angle,
      s = scale / initial.scale;
    const a = Math.cos(r) * s,
      b = Math.sin(r) * s;
    const dx = x - cx + a * (cx - initial.x) - b * (cy - initial.y);
    const dy = y - cy + b * (cx - initial.x) + a * (cy - initial.y);
    return [dx / side, dy / side, r, s, opacity];
  });
}

function isolate({ svg, tracks }) {
  if (!tracks.length) return [];
  const root = new DOMParser().parseFromString(svg, "image/svg+xml").documentElement;
  const box = root.getAttribute("viewBox").split(" ").map(Number);
  const header = svg.slice(0, svg.indexOf(">") + 1);
  const defs = [...root.children].filter((n) => n.localName === "defs");
  const definitions = defs.join("");
  let nodes = [...root.children].filter((n) => n.localName !== "defs");
  // Only Kubai's exact circular knockout can become a native Rune cutout.
  // Apply it once to the combined base, never to the badge above it.
  let mask;
  if (
    nodes[0]?.localName === "mask" &&
    nodes[1]?.getAttribute("mask") === "url(#kbk-k)" &&
    nodes[1].attributes.length === 1
  ) {
    const match = nodes[0]
      .toString()
      .replaceAll(" />", "/>")
      .match(
        /^<mask id="kbk-k" maskUnits="userSpaceOnUse" x="-40" y="-40" width="111" height="109"><rect x="-40" y="-40" width="111" height="109" fill="#fff"\/><circle cx="([\d.]+)" cy="([\d.]+)" r="\$\{(\d+)\}" fill="#000"\/><\/mask>$/,
      );
    if (match && tracks[match[3]].every((v) => Number(v) > 0)) {
      const base = [...nodes[1].children];
      mask = {
        center: [(Number(match[1]) - box[0]) / box[2], (Number(match[2]) - box[1]) / box[2]],
        radii: tracks[match[3]].map((r) => Number(r) / box[2]),
        count: base.length,
      };
      nodes = [...base, ...nodes.slice(2)];
    }
  }
  if (definitions.includes("${")) return [];
  while (nodes.length === 1 && nodes[0].localName === "g" && !nodes[0].attributes.length)
    nodes = [...nodes[0].children];
  if (nodes.some((n) => ["clipPath", "mask", "filter", "linearGradient"].includes(n.localName)))
    return [];
  const runs = [];
  for (const [index, group] of nodes.entries()) {
    let node = group;
    const original = group.toString();
    while (
      node.children.length === 1 &&
      node.localName === "g" &&
      (!node.attributes.length ||
        (node.attributes.length === 1 &&
          node.hasAttribute("filter") &&
          (original.includes("rotate(${0} 15.5 12.5)") || original.includes("M${1} 12.5A${2}"))))
    )
      node = node.firstElementChild;
    let motion = poses(node, tracks, box);
    if (motion) {
      if (node.hasAttribute("transform"))
        node.setAttribute(
          "transform",
          node.getAttribute("transform").replace(slot, (_, i) => tracks[i][0]),
        );
      node.removeAttribute("opacity");
      if (group.toString().includes("${")) motion = undefined;
    }
    // The concentric center is a scale about the viewBox center.
    if (
      node.localName === "path" &&
      box[2] === 31 &&
      node.getAttribute("d") ===
        "M${1} 12.5A${2} ${2} 0 1 0 ${3} 12.5A${2} ${2} 0 1 0 ${1} 12.5Z" &&
      tracks[2].every(
        (v, i) =>
          +v > 0 &&
          Math.abs(+tracks[1][i] + Number(v) - 15.5) < 0.001 &&
          Math.abs(+tracks[3][i] - Number(v) - 15.5) < 0.001,
      )
    ) {
      motion = tracks[2].map((v) => [0, 0, 0, v / tracks[2][0], 1]);
      node.setAttribute(
        "d",
        node.getAttribute("d").replace(slot, (_, i) => tracks[i][0]),
      );
    }
    const masked = !!mask && index < mask.count;
    const key = motion ? JSON.stringify(motion) : original.includes("${") ? "morph" : "static";
    const body = motion ? group.toString() : original;
    if (runs.at(-1)?.key === key && runs.at(-1).masked === masked) runs.at(-1).body += body;
    else runs.push({ key, body, motion, masked });
  }
  if (!runs.length || runs.length > 10 || !runs.some((r) => r.motion || r.key === "static"))
    return [];
  if (runs.length === 1 && !runs[0].motion) return [];
  return runs.map(({ motion, body, masked }, i) => ({
    motion,
    mask: masked && !runs[i + 1]?.masked ? mask : undefined,
    svg: header + (body.includes("url(") ? definitions : "") + body + "</svg>",
  }));
}

// KBI1: independently compressed vector template, typed tracks and ordered
// draw runs. No shared blob: references to one constant retain one symbol.
export function pack(def) {
  const parts = [];
  function u16(n) {
    const b = Buffer.alloc(2);
    b.writeUInt16LE(n);
    parts.push(b);
  }
  function text(s) {
    const b = Buffer.from(s);
    u16(b.length);
    parts.push(b);
  }
  function floats(numbers) {
    const b = Buffer.alloc(numbers.length * 4);
    numbers.forEach((v, i) => b.writeFloatLE(v, i * 4));
    parts.push(b);
  }
  parts.push(Buffer.from(def.color.slice(1), "hex"));
  text(def.svg);
  u16(def.tracks.length);
  for (const track of def.tracks) {
    const numeric = track.every((v) => v.trim() !== "" && Number.isFinite(Number(v)));
    u16(track.length | (numeric ? 0 : 32768));
    if (numeric) floats(track.map(Number));
    else track.forEach(text);
  }
  const layers = isolate(def);
  u16(layers.length);
  for (const layer of layers) {
    text(layer.svg);
    u16(layer.motion?.length ?? 0);
    if (layer.motion) floats(layer.motion.flat());
    u16(layer.mask?.radii.length ?? 0);
    if (layer.mask) floats([...layer.mask.center, ...layer.mask.radii]);
  }
  const raw = Buffer.concat(parts);
  if (raw.length > 1024 * 1024) throw Error("Excessive icon data");
  return Buffer.concat([Buffer.from("KBI1"), deflateRawSync(raw, { level: 9 })]);
}
