import {
  BoxGeometry,
  CatmullRomCurve3,
  CylinderGeometry,
  Group,
  LatheGeometry,
  LineBasicMaterial,
  LineSegments,
  Mesh,
  MeshPhysicalMaterial,
  MeshStandardMaterial,
  SphereGeometry,
  TorusGeometry,
  TubeGeometry,
  Vector2,
  Vector3,
} from "three";
import { feltFibers } from "./felt-fibers";

export function createGhostModels() {
  const geometries = [];
  const materials = [];
  const geometry = (shape) => {
    geometries.push(shape);
    return shape;
  };
  const material = (color, roughness = 0.52) => {
    const surface = new MeshStandardMaterial({ color, roughness });
    materials.push(surface);
    return surface;
  };

  const orange = material("#f0783b", 0.49);
  const orangeLight = material("#f9a768", 0.45);
  const dark = material("#2b211e", 0.65);
  const lens = material("#48413b", 0.29);
  const pink = material("#efb397", 0.74);
  const paper = material("#fff1d5");

  const sphere = geometry(new SphereGeometry(1, 28, 18));
  const box = geometry(new BoxGeometry(1, 1, 1));
  const cylinder = geometry(new CylinderGeometry(1, 1, 1, 24));
  const band = geometry(new TorusGeometry(0.57, 0.055, 12, 36, Math.PI));
  const wrenchJaw = geometry(new TorusGeometry(0.12, 0.043, 12, 20, Math.PI * 1.43));
  const helmet = geometry(new SphereGeometry(1, 28, 14, 0, 2 * Math.PI, 0, Math.PI / 2));
  const smile = geometry(new TubeGeometry(new CatmullRomCurve3([
    new Vector3(-0.085, 0.135, 0.54),
    new Vector3(0, 0.093, 0.55),
    new Vector3(0.085, 0.135, 0.54),
  ]), 14, 0.023, 8));

  const profile = [[0, -0.66], [0.31, -0.67], [0.49, -0.65], [0.65, -0.59],
    [0.66, -0.49], [0.61, -0.38], [0.56, -0.19], [0.53, 0.04]];
  for (let step = 0; step <= 14; step += 1) {
    const angle = (step / 14) * Math.PI / 2;
    profile.push([0.53 * Math.cos(angle), 0.19 + 0.58 * Math.sin(angle)]);
  }
  const contour = new CatmullRomCurve3(profile.map(([r, y]) => new Vector3(r, y, 0)));
  const body = geometry(new LatheGeometry(
    contour.getPoints(62).map(({ x, y }) => new Vector2(x, y)),
    64,
  ));
  const vertices = body.getAttribute("position");
  for (let i = 0; i < vertices.count; i += 1) {
    const x = vertices.getX(i);
    const y = vertices.getY(i);
    const z = vertices.getZ(i);
    const angle = Math.atan2(z, x);
    const hem = Math.max(0, (-y - 0.15) / 0.53);
    const fold = (0.82 * Math.cos(angle * 5 + 0.45) + 0.18 * Math.sin(angle * 3)) * hem;
    const taper = hem * hem;
    vertices.setXYZ(
      i,
      x * (1 + 0.15 * fold) + taper * 0.09,
      y + 0.124 * fold * Math.min(1, Math.hypot(x, z) * 2),
      z * (0.985 + 0.13 * fold) - taper * 0.07,
    );
  }
  body.computeVertexNormals();
  const bodyFibers = geometry(feltFibers(body, 8100, 0.028));
  const handFibers = geometry(feltFibers(sphere, 1500, 0.13));

  function part(group, shape, surface, position, scale) {
    const mesh = new Mesh(shape, surface);
    mesh.position.set(...position);
    if (scale) mesh.scale.set(...scale);
    group.add(mesh);
    return mesh;
  }

  function ghost(role, color) {
    const wool = new MeshPhysicalMaterial({
      color, roughness: 1, sheen: 0.7, sheenColor: color, sheenRoughness: 0.9,
    });
    const fiberMaterial = new LineBasicMaterial({
      color, vertexColors: true, transparent: true, opacity: 0.44, depthWrite: false,
    });
    materials.push(wool, fiberMaterial);
    const group = new Group();
    const eyes = [];
    const arms = [];
    part(group, body, wool, [0, 0, 0]).add(new LineSegments(bodyFibers, fiberMaterial));
    part(group, smile, dark, [0, 0, 0]);
    for (const side of [-1, 1]) {
      eyes.push(part(group, sphere, dark, [side * 0.16, 0.32, 0.489], [0.073, 0.11, 0.043]));
      part(group, sphere, pink, [side * 0.245, 0.165, 0.451], [0.064, 0.036, 0.021]);
      const pivot = new Group();
      pivot.position.set(side * 0.43, -0.12, 0.115);
      pivot.rotation.z = side * (role === "ghost" ? 0.69 : -0.52);
      const hand = part(pivot, sphere, wool, [side * 0.17, 0, 0.025], [0.265, 0.128, 0.155]);
      hand.rotation.y = -side * 0.21;
      hand.add(new LineSegments(handFibers, fiberMaterial));
      group.add(pivot);
      arms.push(pivot);
    }

    switch (role) {
      case "core":
        part(group, band, dark, [0, 0.255, -0.02]);
        for (const side of [-1, 1]) {
          part(group, sphere, dark, [side * 0.525, 0.22, 0], [0.13, 0.185, 0.16]);
          part(group, sphere, paper, [side * 0.6, 0.22, 0.035], [0.06, 0.12, 0.119]);
        }
        part(group, sphere, dark, [0.38, 0.075, 0.43], [0.2, 0.024, 0.032]).rotation.y = -0.67;
        part(group, sphere, orange, [0.235, 0.075, 0.55], [0.075, 0.038, 0.038]);
        break;
      case "scout": {
        const binoculars = new Group();
        binoculars.position.set(0, 0.31, 0.59);
        binoculars.rotation.z = -0.11;
        group.add(binoculars);
        part(binoculars, sphere, orange, [0, 0, 0], [0.25, 0.071, 0.11]);
        for (const side of [-1, 1]) {
          const barrel = part(binoculars, cylinder, orange, [side * 0.187, 0, 0.08], [0.158, 0.29, 0.158]);
          barrel.rotation.x = Math.PI / 2;
          const rim = part(binoculars, cylinder, orangeLight, [side * 0.187, 0, 0.229], [0.166, 0.044, 0.166]);
          rim.rotation.x = Math.PI / 2;
          const glass = part(binoculars, cylinder, lens, [side * 0.187, 0, 0.254], [0.125, 0.015, 0.125]);
          glass.rotation.x = Math.PI / 2;
        }
        break;
      }
      case "builder": {
        part(group, helmet, orange, [0, 0.51, 0], [0.51, 0.36, 0.52]);
        part(group, sphere, orange, [0, 0.5, 0.085], [0.57, 0.075, 0.59]);
        part(group, sphere, orangeLight, [0, 0.72, 0], [0.073, 0.182, 0.35]);
        const tool = new Group();
        tool.position.set(-0.65, -0.10, 0.31);
        tool.rotation.z = 0.26;
        group.add(tool);
        part(tool, sphere, orangeLight, [0, -0.035, 0], [0.052, 0.245, 0.044]);
        part(tool, wrenchJaw, orange, [0, 0.21, 0]).rotation.z = 0.85 * Math.PI;
        part(group, sphere, wool, [-0.67, -0.22, 0.375], [0.1, 0.112, 0.095]);
        break;
      }
      case "studio": {
        const clipboard = new Group();
        clipboard.position.set(0.235, -0.21, 0.56);
        clipboard.rotation.set(-0.15, -0.15, -0.15);
        group.add(clipboard);
        part(clipboard, box, orange, [0, 0, 0], [0.45, 0.50, 0.065]);
        part(clipboard, box, paper, [0, -0.01, 0.039], [0.351, 0.383, 0.012]);
        part(clipboard, box, dark, [0, 0.19, 0.051], [0.15, 0.066, 0.027]);
        for (const y of [-0.075, 0, 0.075]) {
          part(clipboard, box, pink, [0, y, 0.048], [0.2, 0.018, 0.006]);
        }
        part(group, sphere, wool, [0.46, -0.23, 0.57], [0.096, 0.11, 0.09]);
        break;
      }
    }
    return { group, eyes, arms };
  }

  return {
    ghost,
    dispose() {
      geometries.forEach((shape) => shape.dispose());
      materials.forEach((surface) => surface.dispose());
    },
  };
}
