import {
  BufferGeometry,
  Color,
  Float32BufferAttribute,
  Mesh,
  Vector3,
} from "three";
import { MeshSurfaceSampler } from "three/addons/math/MeshSurfaceSampler.js";

export function feltFibers(surface, count, nap) {
  // Fixed seed keeps the fabric pattern stable across mounts and renders.
  let seed = 71;
  function random() {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 4294967296;
  }

  const sampler = new MeshSurfaceSampler(new Mesh(surface)).setRandomGenerator(random).build();
  const positions = [];
  const colors = [];
  const root = new Vector3();
  const normal = new Vector3();
  const direction = new Vector3();
  const bend = new Vector3();
  const tip = new Vector3();
  const tint = new Color();
  const shade = new Color("#a08a6c");
  const highlight = new Color("#fff0d8");

  for (let i = 0; i < count; i += 1) {
    sampler.sample(root, normal);
    direction.set(random() - 0.5, random() - 0.5, random() - 0.5);
    direction.addScaledVector(normal, -direction.dot(normal)).normalize();
    const length = nap * (0.42 + 0.85 * random());
    bend.copy(root).addScaledVector(normal, length * 0.74).addScaledVector(direction, length * 0.62);
    tip.copy(root).addScaledVector(normal, length).addScaledVector(direction, length * 1.45);
    positions.push(root.x, root.y, root.z, bend.x, bend.y, bend.z,
      bend.x, bend.y, bend.z, tip.x, tip.y, tip.z);

    // Mixed warm strands make the nap visible on both the body and its silhouette.
    tint.copy(shade).lerp(highlight, 0.28 + 0.72 * random());
    colors.push(tint.r, tint.g, tint.b, tint.r, tint.g, tint.b,
      tint.r, tint.g, tint.b, tint.r, tint.g, tint.b);
  }

  return new BufferGeometry()
    .setAttribute("position", new Float32BufferAttribute(positions, 3))
    .setAttribute("color", new Float32BufferAttribute(colors, 3));
}
