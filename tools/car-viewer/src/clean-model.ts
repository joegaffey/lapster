import * as THREE from 'three';

export interface CleanOptions {
  stations: number;
  profilePoints: number;
  smoothing: number;
  arches: boolean;
  wheels: boolean;
  flatShading: boolean;
  bodyOnly: boolean;
  watertight: boolean;
}

export interface CleanStats {
  bodyTriangles: number;
  totalTriangles: number;
  stations: number;
  wheels: number;
}

export interface CleanAxis {
  along: 0 | 2;
  lateral: 0 | 2;
  side: 1 | -1;
  latCenter: number;
  alongCenter: number;
}

export interface CleanBuild {
  group: THREE.Group;
  outline: THREE.Group;
  stats: CleanStats;
  splitPlane: THREE.Plane;
  axis: CleanAxis;
}

interface WheelInfo {
  center: THREE.Vector3;
  radius: number;
  width: number;
  along: number;
}

interface SectionPoint {
  l: number;
  y: number;
}

interface Station {
  a: number;
  edgeY: number;
  yMax: number;
  profile: SectionPoint[];
}

interface WheelCandidate {
  box: THREE.Box3;
}

const WHEEL_PATTERN = /wheel|tyre|tire|rim|brake|caliper|rotor|hub/i;
const NON_BODY_PATTERN =
  /wheel|tyre|tire|rim|brake|caliper|rotor|hub|mirror|interior|seat|steering|dashboard|dash|carpet|leather/i;
const BODY_ONLY_PATTERN =
  /wheel|tyre|tire|rim|brake|caliper|rotor|hub|mirror|interior|seat|steering|dashboard|dash|carpet|leather|wing|suspension|helmet|halo|exhaust/i;

/**
 * Rebuild the uploaded mesh into a symmetric, lofted body shell.
 *
 * Steps:
 *  1. read world-space triangles and identify wheels by node/material name
 *  2. pick the along/lateral axes and the half with more geometry
 *  3. slice that half into cross-sections
 *  4. reduce each section to a fixed-count outline, raise the lower edge over wheels
 *  5. loft the outlines into quads and cap the ends
 */
export function buildCleanModel(source: THREE.Object3D, options: CleanOptions): CleanBuild | null {
  source.updateMatrixWorld(true);

  const collected = collectGeometry(source, options.bodyOnly);
  const bodyTriangles =
    collected.body.length >= 300 ? collected.body : collected.all;

  if (bodyTriangles.length < 30) return null;

  const worldBox = boundsOf(bodyTriangles);
  const sizeX = worldBox.max.x - worldBox.min.x;
  const sizeZ = worldBox.max.z - worldBox.min.z;
  const along: 0 | 2 = sizeX >= sizeZ ? 0 : 2;
  const lateral: 0 | 2 = along === 0 ? 2 : 0;

  const latCenter = (worldBox.min.getComponent(lateral) + worldBox.max.getComponent(lateral)) / 2;
  const alongCenter = (worldBox.min.getComponent(along) + worldBox.max.getComponent(along)) / 2;
  const alongMin = worldBox.min.getComponent(along);
  const alongMax = worldBox.max.getComponent(along);
  const length = alongMax - alongMin;
  if (length <= 0) return null;

  const side = chooseSide(bodyTriangles, lateral, latCenter);
  const height = worldBox.max.y - worldBox.min.y;
  const maxDim = Math.max(length, sizeX, sizeZ, height, 0.001);

  const wheels = options.arches || options.wheels
    ? detectWheels(collected.wheels, along, lateral, maxDim, height)
    : [];
  const archWheels = dedupeAlong(wheels, maxDim * 0.12);

  const stationPositions = makeStations(
    alongMin + length * 0.006,
    alongMax - length * 0.006,
    options.stations,
    options.arches ? archWheels : [],
  );

  const sillY = worldBox.min.y + height * 0.17;
  const stations: Station[] = [];

  for (const a of stationPositions) {
    const points = sliceAt(bodyTriangles, along, lateral, side, latCenter, a);
    if (points.length < 3) continue;

    let yMax = -Infinity;
    for (const point of points) yMax = Math.max(yMax, point.y);

    let edgeY = sillY;
    if (options.arches) {
      for (const wheel of archWheels) {
        const delta = a - wheel.along;
        const reach = wheel.radius * 1.07;
        if (Math.abs(delta) <= reach) {
          const archTop = wheel.center.y + Math.sqrt(reach * reach - delta * delta);
          if (archTop > edgeY) edgeY = archTop;
        }
      }
    }

    edgeY = Math.min(edgeY, yMax - height * 0.04);
    if (edgeY >= yMax - height * 0.02) continue;

    const profile = extractProfile(
      points,
      edgeY,
      yMax,
      Math.max(4, options.profilePoints),
      height,
      options.smoothing,
    );
    if (!profile) continue;

    stations.push({ a, edgeY, yMax, profile });
  }

  if (stations.length < 3) return null;

  smoothStations(stations, options.smoothing);

  const body = buildBody(
    stations,
    along,
    lateral,
    side,
    latCenter,
    options.flatShading,
    options.watertight,
  );
  const group = new THREE.Group();
  group.name = 'clean-car';
  group.add(body.mesh);

  let wheelTriangles = 0;
  if (options.wheels && wheels.length > 0) {
    const wheelGroup = buildWheels(wheels, lateral);
    group.add(wheelGroup);
    wheelTriangles = wheelGroup.userData.triangles as number;
  }

  const outline = buildOutline(stations, along, lateral, side, latCenter);

  return {
    group,
    outline,
    stats: {
      bodyTriangles: body.triangles,
      totalTriangles: body.triangles + wheelTriangles,
      stations: stations.length,
      wheels: options.wheels ? wheels.length : 0,
    },
    splitPlane: new THREE.Plane(
      new THREE.Vector3().setComponent(lateral, side),
      -side * latCenter,
    ),
    axis: { along, lateral, side, latCenter, alongCenter },
  };
}

export function disposeCleanBuild(build: CleanBuild): void {
  disposeTree(build.group);
  disposeTree(build.outline);
}

/* ------------------------------------------------------------------ */
/* Source extraction                                                   */
/* ------------------------------------------------------------------ */

function collectGeometry(
  source: THREE.Object3D,
  bodyOnly: boolean,
): {
  all: number[];
  body: number[];
  wheels: WheelCandidate[];
} {
  const all: number[] = [];
  const body: number[] = [];
  const wheels: WheelCandidate[] = [];
  const bodyPattern = bodyOnly ? BODY_ONLY_PATTERN : NON_BODY_PATTERN;

  source.traverse((child) => {
    const mesh = child as THREE.Mesh;
    if (!mesh.isMesh || !mesh.geometry) return;

    const labels = labelsFor(mesh, source);
    const isWheel = WHEEL_PATTERN.test(labels) && !/steering/i.test(labels);
    const isBody = !bodyPattern.test(labels);

    if (isWheel) {
      wheels.push({ box: new THREE.Box3().setFromObject(mesh) });
    }

    appendTriangles(mesh, all, isBody ? body : null);
  });

  return { all, body, wheels };
}

function labelsFor(mesh: THREE.Mesh, root: THREE.Object3D): string {
  const names: string[] = [mesh.name];
  let current: THREE.Object3D | null = mesh.parent;
  while (current && current !== root.parent) {
    names.push(current.name);
    if (current === root) break;
    current = current.parent;
  }

  const materials = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
  for (const material of materials) {
    if (material?.name) names.push(material.name);
  }

  return names.join(' ').toLowerCase();
}

function appendTriangles(mesh: THREE.Mesh, target: number[], body: number[] | null): void {
  const geometry = mesh.geometry;
  const position = geometry.getAttribute('position');
  if (!position) return;

  const index = geometry.getIndex();
  const triangleCount = index ? index.count / 3 : position.count / 3;
  const matrix = mesh.matrixWorld;
  const a = new THREE.Vector3();
  const b = new THREE.Vector3();
  const c = new THREE.Vector3();

  for (let triangle = 0; triangle < triangleCount; triangle += 1) {
    const ia = index ? index.getX(triangle * 3) : triangle * 3;
    const ib = index ? index.getX(triangle * 3 + 1) : triangle * 3 + 1;
    const ic = index ? index.getX(triangle * 3 + 2) : triangle * 3 + 2;

    a.fromBufferAttribute(position, ia).applyMatrix4(matrix);
    b.fromBufferAttribute(position, ib).applyMatrix4(matrix);
    c.fromBufferAttribute(position, ic).applyMatrix4(matrix);

    target.push(a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z);
    if (body) body.push(a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z);
  }
}

function boundsOf(flat: number[]): THREE.Box3 {
  const box = new THREE.Box3();
  const point = new THREE.Vector3();
  for (let i = 0; i < flat.length; i += 3) {
    point.set(flat[i], flat[i + 1], flat[i + 2]);
    box.expandByPoint(point);
  }
  return box;
}

function chooseSide(flat: number[], lateral: 0 | 2, latCenter: number): 1 | -1 {
  let positive = 0;
  let negative = 0;
  for (let i = 0; i < flat.length; i += 9) {
    const l =
      (flat[i + lateral] + flat[i + 3 + lateral] + flat[i + 6 + lateral]) / 3 - latCenter;
    if (l >= 0) positive += 1;
    else negative += 1;
  }
  return positive >= negative ? 1 : -1;
}

/* ------------------------------------------------------------------ */
/* Wheel detection                                                     */
/* ------------------------------------------------------------------ */

function detectWheels(
  candidates: WheelCandidate[],
  along: 0 | 2,
  lateral: 0 | 2,
  maxDim: number,
  height: number,
): WheelInfo[] {
  if (candidates.length === 0) return [];

  const threshold = maxDim * 0.1;
  const clusters: THREE.Box3[] = [];

  for (const candidate of candidates) {
    const center = candidate.box.getCenter(new THREE.Vector3());
    let merged = false;
    for (const cluster of clusters) {
      const clusterCenter = cluster.getCenter(new THREE.Vector3());
      if (center.distanceTo(clusterCenter) <= threshold) {
        cluster.union(candidate.box);
        merged = true;
        break;
      }
    }
    if (!merged) clusters.push(candidate.box.clone());
  }

  const wheels: WheelInfo[] = [];
  for (const box of clusters) {
    const size = box.getSize(new THREE.Vector3());
    const sizeAlong = size.getComponent(along);
    const sizeUp = size.y;
    const width = size.getComponent(lateral);
    const radius = Math.max(sizeAlong, sizeUp) / 2;
    if (radius < maxDim * 0.035 || radius > maxDim * 0.22) continue;
    if (width < maxDim * 0.01) continue;

    const circularity = 1 - Math.abs(sizeAlong - sizeUp) / Math.max(sizeAlong, sizeUp, 0.001);
    if (circularity < 0.55) continue;

    const center = box.getCenter(new THREE.Vector3());
    if (center.y > height * 0.75) continue;

    wheels.push({ center, radius, width, along: center.getComponent(along) });
  }

  return wheels.sort((a, b) => a.along - b.along);
}

function dedupeAlong(wheels: WheelInfo[], tolerance: number): WheelInfo[] {
  const result: WheelInfo[] = [];
  for (const wheel of wheels) {
    const duplicate = result.some((entry) => Math.abs(entry.along - wheel.along) < tolerance);
    if (!duplicate) result.push(wheel);
  }
  return result;
}

/* ------------------------------------------------------------------ */
/* Cross-sections                                                      */
/* ------------------------------------------------------------------ */

function makeStations(min: number, max: number, count: number, wheels: WheelInfo[]): number[] {
  const positions: number[] = [];
  const baseCount = Math.max(4, Math.round(count));
  for (let i = 0; i < baseCount; i += 1) {
    positions.push(min + ((max - min) * i) / (baseCount - 1));
  }

  for (const wheel of wheels) {
    for (const factor of [-0.95, -0.55, 0, 0.55, 0.95]) {
      const position = wheel.along + wheel.radius * factor;
      if (position > min && position < max) positions.push(position);
    }
  }

  positions.sort((a, b) => a - b);

  const tolerance = (max - min) * 0.004;
  const unique: number[] = [];
  for (const position of positions) {
    if (unique.length === 0 || position - unique[unique.length - 1] > tolerance) {
      unique.push(position);
    }
  }
  return unique;
}

function sliceAt(
  flat: number[],
  along: 0 | 2,
  lateral: 0 | 2,
  side: 1 | -1,
  latCenter: number,
  station: number,
): SectionPoint[] {
  const points: SectionPoint[] = [];

  for (let i = 0; i < flat.length; i += 9) {
    const a0 = flat[i + along];
    const a1 = flat[i + 3 + along];
    const a2 = flat[i + 6 + along];
    const d0 = a0 - station;
    const d1 = a1 - station;
    const d2 = a2 - station;

    if ((d0 > 0 && d1 > 0 && d2 > 0) || (d0 < 0 && d1 < 0 && d2 < 0)) continue;

    const l0 = side * (flat[i + lateral] - latCenter);
    const l1 = side * (flat[i + 3 + lateral] - latCenter);
    const l2 = side * (flat[i + 6 + lateral] - latCenter);
    const y0 = flat[i + 1];
    const y1 = flat[i + 4];
    const y2 = flat[i + 7];

    intersectEdge(points, d0, d1, l0, l1, y0, y1);
    intersectEdge(points, d1, d2, l1, l2, y1, y2);
    intersectEdge(points, d2, d0, l2, l0, y2, y0);

    if (d0 === 0 && l0 >= 0) points.push({ l: l0, y: y0 });
    if (d1 === 0 && l1 >= 0) points.push({ l: l1, y: y1 });
    if (d2 === 0 && l2 >= 0) points.push({ l: l2, y: y2 });
  }

  return points;
}

function intersectEdge(
  points: SectionPoint[],
  d0: number,
  d1: number,
  l0: number,
  l1: number,
  y0: number,
  y1: number,
): void {
  if ((d0 > 0) === (d1 > 0) || d0 === d1) return;
  const t = d0 / (d0 - d1);
  const l = l0 + (l1 - l0) * t;
  if (l >= -1e-6) points.push({ l: Math.max(0, l), y: y0 + (y1 - y0) * t });
}

function extractProfile(
  points: SectionPoint[],
  edgeY: number,
  yMax: number,
  count: number,
  height: number,
  smoothing: number,
): SectionPoint[] | null {
  const span = yMax - edgeY;
  if (span <= height * 0.01) return null;

  const profile: SectionPoint[] = [];
  let baseBand = span / Math.max(count * 2, 1);
  const minBand = height * 0.006;

  for (let i = 0; i < count; i += 1) {
    const y = edgeY + (span * i) / (count - 1);
    if (i === count - 1) {
      profile.push({ l: 0, y: yMax });
      continue;
    }

    let band = Math.max(baseBand, minBand);
    let values = lateralInBand(points, y, band);
    while (values.length === 0 && band < span) {
      band *= 1.8;
      values = lateralInBand(points, y, band);
    }

    if (values.length === 0) {
      const fallback = profile.length > 0 ? profile[profile.length - 1].l : 0;
      profile.push({ l: fallback, y });
      continue;
    }

    profile.push({ l: quantile(values, i === 0 ? 1 : 0.92), y });
  }

  for (let pass = 0; pass < smoothing; pass += 1) {
    for (let i = 1; i < count - 2; i += 1) {
      profile[i].l =
        (profile[i - 1].l + profile[i].l * 2 + profile[i + 1].l) / 4;
    }
  }

  if (profile[0].l < height * 0.01) return null;
  return profile;
}

function lateralInBand(points: SectionPoint[], y: number, band: number): number[] {
  const values: number[] = [];
  for (const point of points) {
    if (Math.abs(point.y - y) <= band) values.push(point.l);
  }
  return values;
}

function quantile(values: number[], q: number): number {
  values.sort((a, b) => a - b);
  const index = Math.min(values.length - 1, Math.floor(q * (values.length - 1)));
  return values[index];
}

function smoothStations(stations: Station[], passes: number): void {
  for (let pass = 0; pass < passes; pass += 1) {
    for (let s = 1; s < stations.length - 1; s += 1) {
      const previous = stations[s - 1];
      const current = stations[s];
      const next = stations[s + 1];

      for (let i = 0; i < current.profile.length - 1; i += 1) {
        current.profile[i].l =
          (previous.profile[i].l + current.profile[i].l * 2 + next.profile[i].l) / 4;
      }
      current.yMax = (previous.yMax + current.yMax * 2 + next.yMax) / 4;
    }
  }

  for (const station of stations) {
    const step = (station.yMax - station.edgeY) / (station.profile.length - 1);
    for (let i = 0; i < station.profile.length; i += 1) {
      station.profile[i].y = station.edgeY + step * i;
    }
  }
}

/* ------------------------------------------------------------------ */
/* Mesh construction                                                   */
/* ------------------------------------------------------------------ */

function buildBody(
  stations: Station[],
  along: 0 | 2,
  lateral: 0 | 2,
  side: 1 | -1,
  latCenter: number,
  flatShading: boolean,
  watertight: boolean,
): { mesh: THREE.Mesh; triangles: number } {
  const positions: number[] = [];
  const indices: number[] = [];
  const ringSize = stations[0].profile.length * 2 - 1;
  const point = new THREE.Vector3();
  const span = Math.abs(stations[stations.length - 1].a - stations[0].a);
  const frames = [
    taperStation(stations[0], stations[0].a - span * 0.012),
    ...stations,
    taperStation(stations[stations.length - 1], stations[stations.length - 1].a + span * 0.012),
  ];

  for (const station of frames) {
    const profile = station.profile;
    for (let i = 0; i < profile.length; i += 1) {
      appendWorldPoint(positions, point, along, lateral, side, latCenter, station.a, profile[i].l, profile[i].y);
    }
    for (let i = profile.length - 2; i >= 0; i -= 1) {
      appendWorldPoint(positions, point, along, lateral, side, latCenter, station.a, -profile[i].l, profile[i].y);
    }
  }

  for (let s = 0; s < frames.length - 1; s += 1) {
    for (let j = 0; j < ringSize - 1; j += 1) {
      const a = s * ringSize + j;
      const b = s * ringSize + j + 1;
      const c = (s + 1) * ringSize + j + 1;
      const d = (s + 1) * ringSize + j;
      indices.push(a, c, b, a, d, c);
    }
  }

  if (watertight) {
    for (let s = 0; s < frames.length - 1; s += 1) {
      const rightA = s * ringSize;
      const leftA = s * ringSize + ringSize - 1;
      const rightB = (s + 1) * ringSize;
      const leftB = (s + 1) * ringSize + ringSize - 1;
      indices.push(rightA, leftA, leftB, rightA, leftB, rightB);
    }
  }

  addCap(indices, frames[0], 0, false);
  addCap(indices, frames[frames.length - 1], (frames.length - 1) * ringSize, true);

  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
  geometry.setIndex(indices);
  geometry.computeVertexNormals();

  const material = new THREE.MeshStandardMaterial({
    color: 0xd9dde5,
    roughness: 0.46,
    metalness: 0.08,
    flatShading,
    side: THREE.DoubleSide,
  });

  const mesh = new THREE.Mesh(geometry, material);
  mesh.name = 'clean-body';
  mesh.castShadow = true;
  mesh.receiveShadow = true;

  return { mesh, triangles: indices.length / 3 };
}

function taperStation(station: Station, a: number): Station {
  const profile = station.profile;
  const midY = (profile[0].y + profile[profile.length - 1].y) / 2;
  const tapered = profile.map((entry) => ({
    l: entry.l * 0.79,
    y: midY + (entry.y - midY) * 0.82,
  }));
  return {
    a,
    edgeY: tapered[0].y,
    yMax: tapered[tapered.length - 1].y,
    profile: tapered,
  };
}

function addCap(indices: number[], station: Station, offset: number, reverse: boolean): void {
  const contour: THREE.Vector2[] = [];
  const profile = station.profile;

  for (let i = 0; i < profile.length; i += 1) {
    contour.push(new THREE.Vector2(profile[i].l, profile[i].y));
  }
  for (let i = profile.length - 2; i >= 0; i -= 1) {
    contour.push(new THREE.Vector2(-profile[i].l, profile[i].y));
  }

  const faces = THREE.ShapeUtils.triangulateShape(contour, []);
  for (const face of faces) {
    if (reverse) {
      indices.push(offset + face[0], offset + face[2], offset + face[1]);
    } else {
      indices.push(offset + face[0], offset + face[1], offset + face[2]);
    }
  }
}

function appendWorldPoint(
  target: number[],
  point: THREE.Vector3,
  along: 0 | 2,
  lateral: 0 | 2,
  side: 1 | -1,
  latCenter: number,
  a: number,
  l: number,
  y: number,
): void {
  point.set(0, 0, 0);
  point.setComponent(along, a);
  point.setComponent(lateral, latCenter + side * l);
  point.y = y;
  target.push(point.x, point.y, point.z);
}

function buildWheels(wheels: WheelInfo[], lateral: 0 | 2): THREE.Group {
  const group = new THREE.Group();
  group.name = 'clean-wheels';

  const tireMaterial = new THREE.MeshStandardMaterial({
    color: 0x17191d,
    roughness: 0.88,
    metalness: 0.02,
  });
  const rimMaterial = new THREE.MeshStandardMaterial({
    color: 0xc7ccd5,
    roughness: 0.28,
    metalness: 0.85,
  });
  const hubMaterial = new THREE.MeshStandardMaterial({
    color: 0x3a3f48,
    roughness: 0.35,
    metalness: 0.7,
  });

  let triangles = 0;

  for (let i = 0; i < wheels.length; i += 1) {
    const wheel = wheels[i];
    const holder = new THREE.Group();
    holder.name = `wheel-${i + 1}`;
    holder.position.copy(wheel.center);

    const tireGeometry = new THREE.CylinderGeometry(wheel.radius, wheel.radius, wheel.width, 28, 1, false);
    const rimGeometry = new THREE.CylinderGeometry(
      wheel.radius * 0.62,
      wheel.radius * 0.62,
      wheel.width * 1.02,
      22,
      1,
      false,
    );
    const hubGeometry = new THREE.CylinderGeometry(
      wheel.radius * 0.2,
      wheel.radius * 0.2,
      wheel.width * 1.05,
      16,
      1,
      false,
    );

    for (const geometry of [tireGeometry, rimGeometry, hubGeometry]) {
      const triangleCount = geometry.getIndex()
        ? geometry.getIndex()!.count / 3
        : geometry.getAttribute('position').count / 3;
      triangles += triangleCount;
    }

    const tire = new THREE.Mesh(tireGeometry, tireMaterial);
    const rim = new THREE.Mesh(rimGeometry, rimMaterial);
    const hub = new THREE.Mesh(hubGeometry, hubMaterial);

    const rotation = new THREE.Euler();
    if (lateral === 0) rotation.z = Math.PI / 2;
    else rotation.x = Math.PI / 2;

    for (const mesh of [tire, rim, hub]) {
      mesh.rotation.copy(rotation);
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      holder.add(mesh);
    }

    tire.name = 'tire';
    rim.name = 'rim';
    hub.name = 'hub';
    group.add(holder);
  }

  group.userData.triangles = triangles;
  return group;
}

function buildOutline(
  stations: Station[],
  along: 0 | 2,
  lateral: 0 | 2,
  side: 1 | -1,
  latCenter: number,
): THREE.Group {
  const positions: number[] = [];
  const point = new THREE.Vector3();

  const push = (a: number, l: number, y: number): void => {
    point.set(0, 0, 0);
    point.setComponent(along, a);
    point.setComponent(lateral, latCenter + side * l);
    point.y = y;
    positions.push(point.x, point.y, point.z);
  };

  for (const station of stations) {
    const profile = station.profile;
    const ring: SectionPoint[] = [];
    for (const entry of profile) ring.push(entry);
    for (let i = profile.length - 2; i >= 0; i -= 1) {
      ring.push({ l: -profile[i].l, y: profile[i].y });
    }

    for (let i = 0; i < ring.length - 1; i += 1) {
      push(station.a, ring[i].l, ring[i].y);
      push(station.a, ring[i + 1].l, ring[i + 1].y);
    }
  }

  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));

  const material = new THREE.LineBasicMaterial({
    color: 0xff6b35,
    transparent: true,
    opacity: 0.65,
    depthTest: false,
  });

  const lines = new THREE.LineSegments(geometry, material);
  lines.name = 'clean-outline';
  lines.renderOrder = 10;

  const group = new THREE.Group();
  group.name = 'clean-outline-group';
  group.add(lines);
  return group;
}

/* ------------------------------------------------------------------ */
/* Disposal                                                            */
/* ------------------------------------------------------------------ */

function disposeTree(root: THREE.Object3D): void {
  root.traverse((child) => {
    const renderable = child as THREE.Object3D & {
      geometry?: THREE.BufferGeometry;
      material?: THREE.Material | THREE.Material[];
    };
    renderable.geometry?.dispose();
    if (!renderable.material) return;
    const materials = Array.isArray(renderable.material)
      ? renderable.material
      : [renderable.material];
    for (const material of materials) material.dispose();
  });
}
