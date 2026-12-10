import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { TransformControls } from 'three/addons/controls/TransformControls.js';
import { GLTFLoader, type GLTF } from 'three/addons/loaders/GLTFLoader.js';
import { DRACOLoader } from 'three/addons/loaders/DRACOLoader.js';
import { MeshoptDecoder } from 'three/addons/libs/meshopt_decoder.module.js';
import { RoomEnvironment } from 'three/addons/environments/RoomEnvironment.js';
import { GLTFExporter } from 'three/addons/exporters/GLTFExporter.js';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';
import { renderHelpContent } from './help';

/* ------------------------------------------------------------------ */
/* DOM                                                                 */
/* ------------------------------------------------------------------ */

function byId<T extends HTMLElement>(id: string): T {
  const element = document.getElementById(id);
  if (!element) throw new Error(`Missing #${id}`);
  return element as T;
}

const canvas = byId<HTMLCanvasElement>('viewport');
const fileInput = byId<HTMLInputElement>('model-file');
const frameButton = byId<HTMLButtonElement>('frame-button');
const downloadSceneButton = byId<HTMLButtonElement>('download-scene');
const fileName = byId<HTMLParagraphElement>('file-name');
const statFileSize = byId<HTMLElement>('stat-file-size');
const statMeshes = byId<HTMLElement>('stat-meshes');
const statTriangles = byId<HTMLElement>('stat-triangles');
const statMaterials = byId<HTMLElement>('stat-materials');
const statSize = byId<HTMLElement>('stat-size');
const toggleWireframe = byId<HTMLInputElement>('toggle-wireframe');
const toggleAutorotate = byId<HTMLInputElement>('toggle-autorotate');
const toggleGrid = byId<HTMLInputElement>('toggle-grid');
const toggleBounds = byId<HTMLInputElement>('toggle-bounds');
const toggleAxes = byId<HTMLInputElement>('toggle-axes');
const exposure = byId<HTMLInputElement>('exposure');
const exposureValue = byId<HTMLOutputElement>('exposure-value');
const upAxis = byId<HTMLSelectElement>('up-axis');
const toggleFlip = byId<HTMLInputElement>('toggle-flip');
const empty = byId<HTMLElement>('empty');
const dropOverlay = byId<HTMLElement>('drop-overlay');
const busy = byId<HTMLElement>('busy');
const busyLabel = byId<HTMLElement>('busy-label');
const errorBanner = byId<HTMLElement>('error');
const undoVersionButton = byId<HTMLButtonElement>('undo-version');
const refreshVersionsButton = byId<HTMLButtonElement>('refresh-versions');
const serverStatus = byId<HTMLElement>('server-status');
const versionList = byId<HTMLOListElement>('version-list');
const selectModeButtons = Array.from(document.querySelectorAll<HTMLButtonElement>('[data-select-mode]'));
const transformModeButtons = Array.from(
  document.querySelectorAll<HTMLButtonElement>('[data-transform]'),
);
const transformSnap = byId<HTMLInputElement>('transform-snap');
const transformLocal = byId<HTMLInputElement>('transform-local');
const transformUndoButton = byId<HTMLButtonElement>('transform-undo');
const focusPartButton = byId<HTMLButtonElement>('focus-part');
const soloPartButton = byId<HTMLButtonElement>('solo-part');
const showAllPartsButton = byId<HTMLButtonElement>('show-all-parts');
const selectAllButton = byId<HTMLButtonElement>('select-all');
const selectClearButton = byId<HTMLButtonElement>('select-clear');
const selectUndercarriageButton = byId<HTMLButtonElement>('select-undercarriage');
const separateSelectedButton = byId<HTMLButtonElement>('separate-selected');
const sendSelectionButton = byId<HTMLButtonElement>('send-selection');
const deleteSelectedButton = byId<HTMLButtonElement>('delete-selected');
const fillSelectedHoleButton = byId<HTMLButtonElement>('fill-selected-hole');
const toggleSelect = byId<HTMLInputElement>('toggle-select');
const selectionStatus = byId<HTMLElement>('selection-status');
const workHalfToggle = byId<HTMLInputElement>('work-half');
const workSideSelect = byId<HTMLSelectElement>('work-side');
const completeMirrorButton = byId<HTMLButtonElement>('complete-mirror');
const partList = byId<HTMLUListElement>('part-list');
const partsStatus = byId<HTMLElement>('parts-status');
const savePartsVersionButton = byId<HTMLButtonElement>('save-parts-version');
const separateWheelsButton = byId<HTMLButtonElement>('separate-wheels');
const moveTargetSelect = byId<HTMLSelectElement>('move-target');
const moveSelectedButton = byId<HTMLButtonElement>('move-selected');
const fillHolesButton = byId<HTMLButtonElement>('fill-holes');
const wheelMasterButton = byId<HTMLButtonElement>('wheel-master');
const toastStack = byId<HTMLElement>('toast-stack');
const helpOpenButton = byId<HTMLButtonElement>('help-open');
const helpCloseButton = byId<HTMLButtonElement>('help-close');
const helpDialog = byId<HTMLDialogElement>('help-dialog');
const helpContent = byId<HTMLElement>('help-content');
const sectionHelpButtons = Array.from(
  document.querySelectorAll<HTMLButtonElement>('[data-help-section]'),
);

/* ------------------------------------------------------------------ */
/* Helpers                                                             */
/* ------------------------------------------------------------------ */

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatCount(value: number): string {
  return value.toLocaleString();
}

function niceSize(value: number): number {
  const exponent = Math.floor(Math.log10(value));
  const base = 10 ** exponent;
  const fraction = value / base;
  const step = fraction <= 1 ? 1 : fraction <= 2 ? 2 : fraction <= 5 ? 5 : 10;
  return step * base;
}

function hasFiles(event: DragEvent): boolean {
  return Array.from(event.dataTransfer?.types ?? []).includes('Files');
}

function disposeMaterial(material: THREE.Material | THREE.Material[]): void {
  if (Array.isArray(material)) {
    for (const entry of material) entry.dispose();
    return;
  }
  material.dispose();
}

function disposeObject(root: THREE.Object3D): void {
  root.traverse((child) => {
    const mesh = child as THREE.Mesh;
    if (!mesh.isMesh) return;
    mesh.geometry?.dispose();
    const materials = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
    for (const material of materials) {
      if (!material) continue;
      for (const value of Object.values(material)) {
        if (value && (value as THREE.Texture).isTexture) {
          (value as THREE.Texture).dispose();
        }
      }
      material.dispose();
    }
  });
}

/* ------------------------------------------------------------------ */
/* Toasts + help                                                       */
/* ------------------------------------------------------------------ */

type ToastKind = 'info' | 'success' | 'error';

function showToast(message: string, kind: ToastKind = 'info'): void {
  const toast = document.createElement('div');
  toast.className = `toast toast-${kind}`;
  toast.textContent = message;

  while (toastStack.children.length >= 3) {
    toastStack.firstElementChild?.remove();
  }

  toastStack.append(toast);
  requestAnimationFrame(() => toast.classList.add('toast-visible'));
  window.setTimeout(() => {
    toast.classList.remove('toast-visible');
    toast.classList.add('toast-leaving');
    window.setTimeout(() => toast.remove(), 220);
  }, 2600);
}

let helpTargetTimer: number | undefined;

function openHelp(sectionId?: string): void {
  if (!helpDialog.open) helpDialog.showModal();

  if (!sectionId) {
    helpContent.scrollTop = 0;
    return;
  }

  requestAnimationFrame(() => {
    const target = helpContent.querySelector<HTMLElement>(`#help-${sectionId}`);
    if (!target) return;
    target.scrollIntoView({ block: 'start' });
    target.classList.add('is-target');
    window.clearTimeout(helpTargetTimer);
    helpTargetTimer = window.setTimeout(() => target.classList.remove('is-target'), 900);
  });
}

function closeHelp(): void {
  if (helpDialog.open) helpDialog.close();
}

/* ------------------------------------------------------------------ */
/* Renderer, scene, camera                                             */
/* ------------------------------------------------------------------ */

function createRenderer(): THREE.WebGLRenderer {
  try {
    return new THREE.WebGLRenderer({
      canvas,
      antialias: true,
      powerPreference: 'high-performance',
    });
  } catch (error) {
    showError('This browser could not create a WebGL2 context. Try a recent Chrome, Edge or Firefox.');
    throw error;
  }
}

const renderer = createRenderer();
renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
renderer.setSize(window.innerWidth, window.innerHeight, false);
renderer.outputColorSpace = THREE.SRGBColorSpace;
renderer.toneMapping = THREE.ACESFilmicToneMapping;
renderer.toneMappingExposure = 1;
renderer.shadowMap.enabled = true;
renderer.shadowMap.type = THREE.PCFShadowMap;
renderer.localClippingEnabled = true;

const scene = new THREE.Scene();

function makeBackground(): THREE.Texture {
  const surface = document.createElement('canvas');
  surface.width = 16;
  surface.height = 256;
  const context = surface.getContext('2d');
  if (context) {
    const gradient = context.createLinearGradient(0, 0, 0, surface.height);
    gradient.addColorStop(0, '#232833');
    gradient.addColorStop(0.55, '#15171d');
    gradient.addColorStop(1, '#0a0b0e');
    context.fillStyle = gradient;
    context.fillRect(0, 0, surface.width, surface.height);
  }
  const texture = new THREE.CanvasTexture(surface);
  texture.colorSpace = THREE.SRGBColorSpace;
  return texture;
}

scene.background = makeBackground();

const camera = new THREE.PerspectiveCamera(38, window.innerWidth / window.innerHeight, 0.05, 1000);
camera.position.set(4.5, 3.2, 5.5);

const controls = new OrbitControls(camera, canvas);
controls.enableDamping = true;
controls.dampingFactor = 0.08;
controls.screenSpacePanning = true;
controls.zoomToCursor = true;
controls.minDistance = 0.2;
controls.maxDistance = 50000;
controls.maxPolarAngle = Math.PI * 0.96;
controls.target.set(0, 1, 0);
controls.autoRotateSpeed = 1.4;
controls.update();

const pmrem = new THREE.PMREMGenerator(renderer);
const environment = pmrem.fromScene(new RoomEnvironment(), 0.04);
scene.environment = environment.texture;
scene.environmentIntensity = 0.9;
pmrem.dispose();

const keyLight = new THREE.DirectionalLight(0xfff1e0, 2.4);
keyLight.castShadow = true;
keyLight.shadow.mapSize.set(2048, 2048);
keyLight.shadow.bias = -0.0004;
keyLight.shadow.normalBias = 0.02;
scene.add(keyLight, keyLight.target);

const rimLight = new THREE.DirectionalLight(0xa8c0ff, 0.85);
scene.add(rimLight, rimLight.target);

/* ------------------------------------------------------------------ */
/* Model stage                                                         */
/* ------------------------------------------------------------------ */

const modelSlot = new THREE.Group();
const oriented = new THREE.Group();
modelSlot.add(oriented);
scene.add(modelSlot);

const shadowPlane = new THREE.Mesh(
  new THREE.PlaneGeometry(1, 1),
  new THREE.ShadowMaterial({ color: 0x000000, opacity: 0.34 }),
);
shadowPlane.rotation.x = -Math.PI / 2;
shadowPlane.position.y = -0.002;
shadowPlane.receiveShadow = true;
shadowPlane.renderOrder = -1;
scene.add(shadowPlane);

const axes = new THREE.AxesHelper(1);
axes.visible = false;
scene.add(axes);

let grid: THREE.GridHelper | null = null;
let boxHelper: THREE.Box3Helper | null = null;
let currentRoot: THREE.Group | null = null;
let currentBox: THREE.Box3 | null = null;
let currentStats: { meshes: number; triangles: number; materials: number } | null = null;
let loadToken = 0;
let errorTimer: number | undefined;
let sourceBaseName = 'model';

interface ServerVersion {
  id: string;
  name: string;
  label: string;
  size: number;
  createdAt: string;
  file: string;
}

interface ServerState {
  projectName: string | null;
  currentId: string | null;
  versions: ServerVersion[];
}

let serverState: ServerState | null = null;
let currentVersionId: string | null = null;
let serverPreview = false;
let serverEvents: EventSource | null = null;

type SelectMode = 'face' | 'edge' | 'vertex';

type SelectRef =
  | { kind: 'face'; mesh: THREE.Mesh; faceIndex: number }
  | { kind: 'edge'; mesh: THREE.Mesh; a: number; b: number }
  | { kind: 'vertex'; mesh: THREE.Mesh; index: number };

interface HoleFillSelection {
  edges: Array<{ a: number; b: number }>;
  vertices: number[];
}

interface PartEntry {
  id: string;
  name: string;
  mesh: THREE.Mesh;
}

interface PartBox {
  part: PartEntry;
  center: THREE.Vector3;
  size: THREE.Vector3;
}

const selection = new Map<string, SelectRef>();
let selectMode: SelectMode = 'face';
let parts: PartEntry[] = [];
let activePartId: string | null = null;
let moveTargetId: string | null = null;
let partBoxCache: PartBox[] | null = null;
const hiddenForHalf = new Set<string>();
const PART_COLORS = ['#ff6b35', '#4ea1ff', '#7bd88f', '#ffd166', '#c792ea', '#f78fb3'];
const partByMesh = new Map<string, PartEntry>();
const selectionLayer = new THREE.Group();
selectionLayer.name = 'selection-overlay';
scene.add(selectionLayer);
const raycaster = new THREE.Raycaster();
const pointerNdc = new THREE.Vector2();
let pointerDownAt: { x: number; y: number } | null = null;

type TransformMode = 'select' | 'translate' | 'rotate' | 'scale';

interface TransformSnapshot {
  mesh: THREE.Mesh;
  position: THREE.Vector3;
  quaternion: THREE.Quaternion;
  scale: THREE.Vector3;
}

let transformMode: TransformMode = 'select';
let undoingTransform = false;
const transformUndoStack: TransformSnapshot[] = [];
const transformControls = new TransformControls(camera, canvas);
const transformHelper = transformControls.getHelper();
transformHelper.visible = false;
transformHelper.traverse((child) => {
  if (
    !(
      child instanceof THREE.Mesh ||
      child instanceof THREE.Line ||
      child instanceof THREE.LineSegments ||
      child instanceof THREE.Points
    )
  ) {
    return;
  }
  child.renderOrder = 999;
  const materials = Array.isArray(child.material) ? child.material : [child.material];
  for (const material of materials) {
    material.depthTest = false;
    material.depthWrite = false;
    material.transparent = true;
  }
});
transformControls.setSize(2.5);
scene.add(transformHelper);

transformControls.addEventListener('dragging-changed', (event) => {
  const dragging = Boolean(event.value);
  controls.enabled = !dragging;
  if (dragging && !undoingTransform) {
    const part = activePart();
    if (part) recordTransformUndo(part.mesh);
  }
});

transformControls.addEventListener('objectChange', () => {
  partBoxCache = null;
  const part = activePart();
  if (part) part.mesh.updateWorldMatrix(true, false);
  updateSelectionOverlay();
});

/* ------------------------------------------------------------------ */
/* Loader                                                              */
/* ------------------------------------------------------------------ */

const dracoLoader = new DRACOLoader().setDecoderPath('/draco/');
dracoLoader.preload();

const loader = new GLTFLoader();
loader.setDRACOLoader(dracoLoader);
loader.setMeshoptDecoder(MeshoptDecoder);

/* ------------------------------------------------------------------ */
/* Layout                                                              */
/* ------------------------------------------------------------------ */

function orientationQuaternion(axis: 'y' | 'z', flip: boolean): THREE.Quaternion {
  const tilt = new THREE.Quaternion();
  const spin = new THREE.Quaternion();

  if (axis === 'z') {
    tilt.setFromAxisAngle(new THREE.Vector3(1, 0, 0), -Math.PI / 2);
  }
  if (flip) {
    const spinAxis = axis === 'z' ? new THREE.Vector3(0, 0, 1) : new THREE.Vector3(0, 1, 0);
    spin.setFromAxisAngle(spinAxis, Math.PI);
  }

  return tilt.multiply(spin);
}

function updateStage(maxDim: number, size: THREE.Vector3): void {
  const gridSize = niceSize(Math.max(8, maxDim * 5));

  if (grid) {
    scene.remove(grid);
    grid.geometry.dispose();
    disposeMaterial(grid.material);
  }
  grid = new THREE.GridHelper(gridSize, 24, 0x4a5468, 0x2c313c);
  grid.position.y = 0;
  for (const material of Array.isArray(grid.material) ? grid.material : [grid.material]) {
    material.transparent = true;
    material.opacity = 0.62;
    material.depthWrite = false;
  }
  grid.visible = toggleGrid.checked;
  scene.add(grid);

  shadowPlane.scale.set(gridSize * 1.5, gridSize * 1.5, 1);

  axes.scale.setScalar(maxDim * 0.55);
  axes.visible = toggleAxes.checked;

  const targetY = size.y * 0.45;
  keyLight.position.set(maxDim * 1.6, maxDim * 2.4, maxDim * 1.5);
  keyLight.target.position.set(0, targetY, 0);

  const shadowExtent = maxDim * 1.05;
  const shadowCamera = keyLight.shadow.camera;
  shadowCamera.left = -shadowExtent;
  shadowCamera.right = shadowExtent;
  shadowCamera.top = shadowExtent;
  shadowCamera.bottom = -shadowExtent;
  shadowCamera.near = Math.max(maxDim * 0.02, 0.01);
  shadowCamera.far = maxDim * 9;
  shadowCamera.updateProjectionMatrix();

  rimLight.position.set(-maxDim * 1.8, maxDim * 1.25, -maxDim * 1.5);
  rimLight.target.position.set(0, targetY, 0);
}

function frameBox(box: THREE.Box3): void {
  if (box.isEmpty()) return;

  const sphere = box.getBoundingSphere(new THREE.Sphere());
  if (sphere.radius < 1e-4) sphere.radius = 1e-4;
  const verticalFov = THREE.MathUtils.degToRad(camera.fov);
  const horizontalFov = 2 * Math.atan(Math.tan(verticalFov / 2) * camera.aspect);
  const fitFov = Math.min(verticalFov, horizontalFov);
  const distance = (sphere.radius / Math.sin(fitFov / 2)) * 1.18;

  const direction = new THREE.Vector3(1, 0.62, 1).normalize();
  controls.target.copy(sphere.center);
  camera.position.copy(sphere.center).addScaledVector(direction, Math.max(distance, 0.5));
  camera.near = Math.max(sphere.radius / 500, 0.01);
  camera.far = Math.max(sphere.radius * 80, 50);
  camera.updateProjectionMatrix();
  controls.update();
}

function frameModel(): boolean {
  if (!currentBox) return false;
  frameBox(currentBox);
  return true;
}

function focusPart(part: PartEntry): void {
  focusPartBox(new THREE.Box3().setFromObject(part.mesh));
}

function focusPartBox(box: THREE.Box3): void {
  if (box.isEmpty()) return;
  frameBox(box);
}

function focusActivePart(): void {
  const part = activePart();
  if (!part) return;
  focusPart(part);
  showToast(`Focused ${part.name}.`);
}

function focusSelection(): boolean {
  if (selection.size === 0) return false;

  const box = new THREE.Box3();
  const point = new THREE.Vector3();

  for (const ref of selection.values()) {
    if (!ref.mesh.visible) continue;
    if (ref.kind === 'face') {
      for (const corner of triangleIndices(ref.mesh, ref.faceIndex)) {
        vertexWorld(ref.mesh, corner, point);
        box.expandByPoint(point);
      }
    } else if (ref.kind === 'edge') {
      for (const corner of [ref.a, ref.b]) {
        vertexWorld(ref.mesh, corner, point);
        box.expandByPoint(point);
      }
    } else {
      vertexWorld(ref.mesh, ref.index, point);
      box.expandByPoint(point);
    }
  }

  if (box.isEmpty()) return false;
  focusPartBox(box);
  return true;
}

function focusSelectionOrActive(): void {
  if (focusSelection()) return;
  const part = activePart();
  if (part) focusPart(part);
  else frameModel();
}

function soloActivePart(): void {
  const part = activePart();
  if (!part) return;
  for (const other of parts) other.mesh.visible = other.id === part.id;
  renderParts();
  updateSelectionOverlay();
  partsStatus.textContent = `Solo: showing ${part.name}.`;
  showToast(`Solo: ${part.name}.`);
}

function showAllParts(): void {
  if (parts.length === 0) return;
  for (const part of parts) part.mesh.visible = true;
  renderParts();
  updateSelectionOverlay();
  partsStatus.textContent = 'Showing all parts.';
  showToast('Showing all parts.');
}

function recordTransformUndo(mesh: THREE.Mesh): void {
  if (undoingTransform) return;
  transformUndoStack.push({
    mesh,
    position: mesh.position.clone(),
    quaternion: mesh.quaternion.clone(),
    scale: mesh.scale.clone(),
  });
  if (transformUndoStack.length > 30) transformUndoStack.shift();
  updateTransformUndoButton();
}

function undoTransform(): void {
  let snapshot = transformUndoStack.pop();
  while (snapshot && !parts.some((part) => part.mesh === snapshot?.mesh)) {
    snapshot = transformUndoStack.pop();
  }
  updateTransformUndoButton();
  if (!snapshot) return;

  undoingTransform = true;
  snapshot.mesh.position.copy(snapshot.position);
  snapshot.mesh.quaternion.copy(snapshot.quaternion);
  snapshot.mesh.scale.copy(snapshot.scale);
  snapshot.mesh.updateMatrixWorld(true);
  undoingTransform = false;

  partBoxCache = null;
  syncTransformGizmo();
  updateSelectionOverlay();
  partsStatus.textContent = 'Undid last transform.';
  showToast('Undid the last transform.');
}

function updateTransformUndoButton(): void {
  transformUndoButton.disabled = transformUndoStack.length === 0;
}

function ensurePartOriginAtCenter(part: PartEntry): void {
  const mesh = part.mesh;
  const geometry = mesh.geometry;
  if (!geometry) return;

  geometry.computeBoundingBox();
  const box = geometry.boundingBox;
  if (!box) return;

  const center = box.getCenter(new THREE.Vector3());
  if (center.lengthSq() < 1e-12) return;

  geometry.translate(-center.x, -center.y, -center.z);

  const parentOffset = center.clone().multiply(mesh.scale).applyQuaternion(mesh.quaternion);
  mesh.position.add(parentOffset);
  mesh.updateMatrixWorld(true);

  partBoxCache = null;
  updateSelectionOverlay();
}

function syncTransformGizmo(): void {
  for (const button of transformModeButtons) {
    button.classList.toggle('active', button.dataset.transform === transformMode);
  }

  const part = activePart();
  if (transformMode === 'select' || !part) {
    transformControls.detach();
    transformHelper.visible = false;
    return;
  }

  ensurePartOriginAtCenter(part);
  transformControls.attach(part.mesh);
  transformControls.setMode(transformMode);
  transformControls.setSpace(transformLocal.checked ? 'local' : 'world');
  const snap = transformSnap.checked;
  transformControls.setTranslationSnap(snap ? 0.01 : null);
  transformControls.setRotationSnap(snap ? Math.PI / 12 : null);
  transformControls.setScaleSnap(snap ? 0.05 : null);
  transformHelper.visible = true;
}

function updateBoundsHelper(box: THREE.Box3): void {
  if (boxHelper) {
    scene.remove(boxHelper);
    boxHelper.geometry.dispose();
    disposeMaterial(boxHelper.material);
  }
  boxHelper = new THREE.Box3Helper(box, new THREE.Color(0xff6b35));
  for (const material of Array.isArray(boxHelper.material) ? boxHelper.material : [boxHelper.material]) {
    material.depthTest = false;
    material.transparent = true;
    material.opacity = 0.85;
  }
  boxHelper.renderOrder = 5;
  boxHelper.visible = toggleBounds.checked;
  scene.add(boxHelper);
}

function renderStats(): void {
  if (!currentStats || !currentBox) {
    statFileSize.textContent = '—';
    statMeshes.textContent = '—';
    statTriangles.textContent = '—';
    statMaterials.textContent = '—';
    statSize.textContent = '—';
    return;
  }

  const size = currentBox.getSize(new THREE.Vector3());
  const length = Math.max(size.x, size.z);
  const width = Math.min(size.x, size.z);

  statMeshes.textContent = formatCount(currentStats.meshes);
  statTriangles.textContent = formatCount(currentStats.triangles);
  statMaterials.textContent = formatCount(currentStats.materials);
  statSize.textContent = `${length.toFixed(2)} × ${width.toFixed(2)} × ${size.y.toFixed(2)} m`;
}

function layout(frame = true): void {
  if (!currentRoot) return;

  oriented.quaternion.copy(
    orientationQuaternion(upAxis.value === 'z' ? 'z' : 'y', toggleFlip.checked),
  );

  modelSlot.position.set(0, 0, 0);
  modelSlot.updateMatrixWorld(true);

  let box = new THREE.Box3().setFromObject(modelSlot);
  const center = box.getCenter(new THREE.Vector3());
  modelSlot.position.set(-center.x, -box.min.y, -center.z);
  modelSlot.updateMatrixWorld(true);

  box = new THREE.Box3().setFromObject(modelSlot);
  currentBox = box;

  const size = box.getSize(new THREE.Vector3());
  updateStage(Math.max(size.x, size.y, size.z, 0.5), size);
  renderStats();
  updateBoundsHelper(box);
  if (frame) frameModel();
}

function measure(root: THREE.Object3D): { meshes: number; triangles: number; materials: number } {
  let meshes = 0;
  let triangles = 0;
  const materials = new Set<string>();

  root.traverse((child) => {
    const mesh = child as THREE.Mesh;
    if (!mesh.isMesh) return;
    meshes += 1;

    const geometry = mesh.geometry;
    if (geometry) {
      const count = geometry.index ? geometry.index.count : (geometry.attributes.position?.count ?? 0);
      triangles += Math.floor(count / 3);
    }

    const entries = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
    for (const material of entries) {
      if (material) materials.add(material.uuid);
    }
  });

  return { meshes, triangles, materials: materials.size };
}

function applyWireframe(): void {
  const enabled = toggleWireframe.checked;

  currentRoot?.traverse((child) => {
    const mesh = child as THREE.Mesh;
    if (!mesh.isMesh) return;
    const materials = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
    for (const material of materials) {
      const candidate = material as THREE.Material & { wireframe?: boolean };
      if (typeof candidate.wireframe === 'boolean') candidate.wireframe = enabled;
    }
  });
}

function prepareModel(root: THREE.Object3D): void {
  const maxAnisotropy = renderer.capabilities.getMaxAnisotropy();

  root.traverse((child) => {
    const mesh = child as THREE.Mesh;
    if (!mesh.isMesh) return;

    mesh.castShadow = true;
    mesh.receiveShadow = true;
    mesh.frustumCulled = false;

    const materials = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
    for (const material of materials) {
      if (!material) continue;
      for (const value of Object.values(material)) {
        if (value && (value as THREE.Texture).isTexture) {
          (value as THREE.Texture).anisotropy = Math.min(8, maxAnisotropy);
        }
      }
    }
  });
}

function setModel(
  root: THREE.Object3D,
  info: { name: string; bytes: number },
  frame = true,
): void {
  if (currentRoot) {
    oriented.remove(currentRoot);
    disposeObject(currentRoot);
  }

  prepareModel(root);
  root.updateMatrixWorld(true);
  const rawBox = new THREE.Box3().setFromObject(root);
  const rawCenter = rawBox.getCenter(new THREE.Vector3());

  const inner = new THREE.Group();
  inner.add(root);
  inner.position.copy(rawCenter).negate();
  oriented.add(inner);
  currentRoot = inner;

  currentStats = measure(root);
  sourceBaseName = info.name.replace(/\.(glb|gltf)$/i, '') || 'model';
  fileName.textContent = info.name;
  fileName.title = info.name;
  statFileSize.textContent = formatBytes(info.bytes);

  empty.classList.add('hidden');
  hideError();
  applyWireframe();
  layout(frame);
  clearSelection();
  rebuildParts();
  workHalfToggle.checked = false;
  hiddenForHalf.clear();
}

/* ------------------------------------------------------------------ */
/* Selection + parts                                                   */
/* ------------------------------------------------------------------ */

function faceCount(mesh: THREE.Mesh): number {
  const geometry = mesh.geometry;
  return geometry.index ? geometry.index.count / 3 : (geometry.attributes.position?.count ?? 0) / 3;
}

function triangleIndices(mesh: THREE.Mesh, faceIndex: number): [number, number, number] {
  const geometry = mesh.geometry;
  const index = geometry.index;
  const base = faceIndex * 3;
  if (index) return [index.getX(base), index.getX(base + 1), index.getX(base + 2)];
  return [base, base + 1, base + 2];
}

function vertexWorld(mesh: THREE.Mesh, index: number, target: THREE.Vector3): THREE.Vector3 {
  target.fromBufferAttribute(mesh.geometry.attributes.position as THREE.BufferAttribute, index);
  return mesh.localToWorld(target);
}

function distancePointSegment(point: THREE.Vector3, a: THREE.Vector3, b: THREE.Vector3): number {
  const ab = new THREE.Vector3().subVectors(b, a);
  const ap = new THREE.Vector3().subVectors(point, a);
  const denominator = ab.lengthSq();
  const t = denominator === 0 ? 0 : THREE.MathUtils.clamp(ap.dot(ab) / denominator, 0, 1);
  return point.distanceTo(a.clone().addScaledVector(ab, t));
}

function activePart(): PartEntry | null {
  return parts.find((part) => part.id === activePartId) ?? null;
}

function partMaterial(part: PartEntry): THREE.Material | null {
  const material = Array.isArray(part.mesh.material) ? part.mesh.material[0] : part.mesh.material;
  return material ?? null;
}

function partColorHex(part: PartEntry): string {
  const material = partMaterial(part) as THREE.MeshStandardMaterial | null;
  return material?.color ? `#${material.color.getHexString()}` : '#d9dde5';
}

function applyFlatMaterial(part: PartEntry): void {
  const source = partMaterial(part);
  const flat = new THREE.MeshStandardMaterial({
    color: partColorHex(part),
    roughness: 0.75,
    metalness: 0,
    flatShading: false,
  });
  if (source) {
    flat.side = source.side;
    flat.transparent = source.transparent;
    flat.opacity = source.opacity;
    flat.alphaTest = source.alphaTest;
    flat.depthWrite = source.depthWrite;
  }
  flat.needsUpdate = true;
  part.mesh.material = flat;
}

function symmetryX(): number {
  return currentBox ? (currentBox.min.x + currentBox.max.x) / 2 : 0;
}

function buildPartBoxCache(): void {
  partBoxCache = parts.map((part) => {
    part.mesh.updateWorldMatrix(true, false);
    const box = new THREE.Box3().setFromObject(part.mesh);
    return {
      part,
      center: box.getCenter(new THREE.Vector3()),
      size: box.getSize(new THREE.Vector3()),
    };
  });
}

function mirrorPartFor(part: PartEntry): PartEntry | null {
  if (!partBoxCache) buildPartBoxCache();
  const source = partBoxCache?.find((entry) => entry.part.id === part.id);
  if (!source) return null;

  const symX = symmetryX();
  if (Math.abs(source.center.x - symX) < Math.max(source.size.x * 0.1, 0.002)) {
    return null;
  }

  const targetX = 2 * symX - source.center.x;
  const tolerance = Math.max(
    0.01,
    Math.max(source.size.x, source.size.y, source.size.z) * 0.15,
  );
  let best: PartBox | null = null;
  let bestDistance = Infinity;

  for (const entry of partBoxCache ?? []) {
    if (entry.part.id === part.id) continue;
    const dx = Math.abs(entry.center.x - targetX);
    const dy = Math.abs(entry.center.y - source.center.y);
    const dz = Math.abs(entry.center.z - source.center.z);
    if (dx > tolerance || dy > tolerance || dz > tolerance) continue;

    const sizeError = Math.max(
      Math.abs(entry.size.x - source.size.x) / Math.max(source.size.x, 0.001),
      Math.abs(entry.size.y - source.size.y) / Math.max(source.size.y, 0.001),
      Math.abs(entry.size.z - source.size.z) / Math.max(source.size.z, 0.001),
    );
    if (sizeError > 0.2) continue;

    const distance = dx + dy + dz;
    if (distance < bestDistance) {
      best = entry;
      bestDistance = distance;
    }
  }

  return best?.part ?? null;
}

function selectedEditSide(): '+x' | '-x' {
  return workSideSelect.value === '-x' ? '-x' : '+x';
}

function splitPartBySide(part: PartEntry): boolean {
  const box = new THREE.Box3().setFromObject(part.mesh);
  const symX = symmetryX();
  if (box.min.x >= symX - 1e-4 || box.max.x <= symX + 1e-4) return false;

  const position = part.mesh.geometry.attributes.position as THREE.BufferAttribute | undefined;
  if (!position) return false;
  const total = Math.floor(faceCount(part.mesh));
  const plus = new Set<number>();
  const minus = new Set<number>();
  const a = new THREE.Vector3();
  const b = new THREE.Vector3();
  const c = new THREE.Vector3();

  for (let face = 0; face < total; face += 1) {
    const [ia, ib, ic] = triangleIndices(part.mesh, face);
    a.fromBufferAttribute(position, ia);
    part.mesh.localToWorld(a);
    b.fromBufferAttribute(position, ib);
    part.mesh.localToWorld(b);
    c.fromBufferAttribute(position, ic);
    part.mesh.localToWorld(c);
    const cx = (a.x + b.x + c.x) / 3;
    if (cx >= symX) plus.add(face);
    else minus.add(face);
  }

  if (plus.size === 0 || minus.size === 0) return false;
  const parent = part.mesh.parent;
  if (!parent) return false;

  const material = partMaterial(part);
  const sourcePosition = part.mesh.position.clone();
  const sourceQuaternion = part.mesh.quaternion.clone();
  const sourceScale = part.mesh.scale.clone();
  const castShadow = part.mesh.castShadow;
  const receiveShadow = part.mesh.receiveShadow;
  const frustumCulled = part.mesh.frustumCulled;

  parent.remove(part.mesh);

  for (const [suffix, faces] of [
    ['+X', plus],
    ['-X', minus],
  ] as const) {
    const geometry = subsetGeometry(part.mesh.geometry, faces, true);
    if (!geometry) continue;
    const clonedMaterial = material ? material.clone() : part.mesh.material;
    const separated = new THREE.Mesh(geometry, clonedMaterial);
    separated.name = `${part.name} ${suffix}`;
    separated.position.copy(sourcePosition);
    separated.quaternion.copy(sourceQuaternion);
    separated.scale.copy(sourceScale);
    separated.castShadow = castShadow;
    separated.receiveShadow = receiveShadow;
    separated.frustumCulled = frustumCulled;
    parent.add(separated);
  }

  part.mesh.geometry.dispose();
  partBoxCache = null;
  return true;
}

function prepareHalf(side: '+x' | '-x' = selectedEditSide()): void {
  if (!currentRoot) return;

  let guard = 0;
  while (guard < 20) {
    guard += 1;
    const symX = symmetryX();
    const spanning = parts.find((part) => {
      const box = new THREE.Box3().setFromObject(part.mesh);
      const sizeX = box.max.x - box.min.x;
      const centerX = (box.min.x + box.max.x) / 2;
      return (
        box.min.x < symX - 1e-4 &&
        box.max.x > symX + 1e-4 &&
        Math.abs(centerX - symX) < sizeX * 0.1
      );
    });
    if (!spanning) break;
    if (!splitPartBySide(spanning)) break;
    rebuildParts();
  }

  hiddenForHalf.clear();
  const symX = symmetryX();
  for (const part of parts) {
    const box = new THREE.Box3().setFromObject(part.mesh);
    const centerX = (box.min.x + box.max.x) / 2;
    const hide = side === '+x' ? centerX < symX - 0.002 : centerX > symX + 0.002;
    if (hide) {
      if (part.mesh.visible) hiddenForHalf.add(part.id);
      part.mesh.visible = false;
    } else {
      part.mesh.visible = true;
    }
  }

  workHalfToggle.checked = true;
  completeMirrorButton.disabled = parts.length === 0;
  clearSelection();
  rebuildParts();
  partsStatus.textContent = `Editing ${side === '+x' ? '+X' : '-X'} half. The other side is hidden; use Complete mirror when done.`;
}

function restoreHalf(): void {
  for (const part of parts) {
    if (hiddenForHalf.has(part.id)) part.mesh.visible = true;
  }
  hiddenForHalf.clear();
  workHalfToggle.checked = false;
  rebuildParts();
  partsStatus.textContent =
    'Showing both halves. Complete mirror will replace the other side with a mirrored copy.';
}

function mirrorGeometry(source: THREE.Mesh): THREE.BufferGeometry {
  const geometry = source.geometry.clone();
  const symX = symmetryX();
  const reflection = new THREE.Matrix4().set(
    -1,
    0,
    0,
    2 * symX,
    0,
    1,
    0,
    0,
    0,
    0,
    1,
    0,
    0,
    0,
    0,
    1,
  );
  const local = new THREE.Matrix4()
    .copy(source.matrixWorld)
    .invert()
    .multiply(reflection)
    .multiply(source.matrixWorld);
  geometry.applyMatrix4(local);

  if (!geometry.index) {
    const count = geometry.attributes.position.count;
    const array = new Uint32Array(count);
    for (let index = 0; index < count; index += 1) array[index] = index;
    geometry.setIndex(new THREE.BufferAttribute(array, 1));
  }
  const index = geometry.index;
  if (index) {
    for (let triangle = 0; triangle < index.count; triangle += 3) {
      const second = index.getX(triangle + 1);
      index.setX(triangle + 1, index.getX(triangle + 2));
      index.setX(triangle + 2, second);
    }
    index.needsUpdate = true;
  }

  geometry.computeBoundingBox();
  geometry.computeBoundingSphere();
  return geometry;
}

function completeMirror(): void {
  if (!currentRoot) return;

  const side = selectedEditSide();
  if (!workHalfToggle.checked) prepareHalf(side);
  buildPartBoxCache();

  const symX = symmetryX();
  const edited = parts.filter((part) => {
    const box = new THREE.Box3().setFromObject(part.mesh);
    const centerX = (box.min.x + box.max.x) / 2;
    return side === '+x' ? centerX > symX + 0.002 : centerX < symX - 0.002;
  });

  if (edited.length === 0) {
    showError(`No ${side === '+x' ? '+X' : '-X'} parts to mirror.`);
    return;
  }

  let mirrored = 0;
  for (const part of edited) {
    const oldMirror = mirrorPartFor(part);
    const geometry = mirrorGeometry(part.mesh);
    const sourceMaterial = partMaterial(part);
    const material = sourceMaterial ? sourceMaterial.clone() : part.mesh.material;
    const mesh = new THREE.Mesh(geometry, material);
    mesh.name = oldMirror?.name ?? `${part.name} mirror`;
    mesh.position.copy(part.mesh.position);
    mesh.quaternion.copy(part.mesh.quaternion);
    mesh.scale.copy(part.mesh.scale);
    mesh.castShadow = part.mesh.castShadow;
    mesh.receiveShadow = part.mesh.receiveShadow;
    mesh.frustumCulled = part.mesh.frustumCulled;

    const parent = part.mesh.parent;
    if (!parent) {
      geometry.dispose();
      continue;
    }

    if (oldMirror) {
      oldMirror.mesh.parent?.remove(oldMirror.mesh);
      oldMirror.mesh.geometry.dispose();
      hiddenForHalf.delete(oldMirror.id);
    }
    parent.add(mesh);
    mirrored += 1;
  }

  hiddenForHalf.clear();
  workHalfToggle.checked = false;
  clearSelection();
  rebuildParts();
  for (const part of parts) part.mesh.visible = true;
  renderParts();
  partsStatus.textContent = `Mirrored ${formatCount(mirrored)} ${
    side === '+x' ? '+X' : '-X'
  } part${mirrored === 1 ? '' : 's'} to the other side. Save a scene version to keep it.`;
  showToast(
    `Mirrored ${formatCount(mirrored)} part${mirrored === 1 ? '' : 's'}.`,
    'success',
  );
}

function rebuildParts(): void {
  partBoxCache = null;
  parts = [];
  partByMesh.clear();

  if (currentRoot) {
    let index = 0;
    currentRoot.traverse((child) => {
      const mesh = child as THREE.Mesh;
      if (!mesh.isMesh) return;
      index += 1;
      let name = mesh.name.trim();
      if (!name) name = `Part ${index}`;
      const used = new Set(parts.map((part) => part.name));
      if (used.has(name)) {
        let suffix = 2;
        const stem = name;
        while (used.has(`${stem} ${suffix}`)) suffix += 1;
        name = `${stem} ${suffix}`;
      }
      mesh.name = name;
      const entry: PartEntry = { id: mesh.uuid, name, mesh };
      parts.push(entry);
      partByMesh.set(mesh.uuid, entry);
    });
  }

  if (activePartId && !parts.some((part) => part.id === activePartId)) activePartId = null;
  if (!activePartId && parts.length > 0) activePartId = parts[0].id;

  const materialUsers = new Map<string, PartEntry[]>();
  for (const part of parts) {
    const material = partMaterial(part);
    if (!material) continue;
    const users = materialUsers.get(material.uuid) ?? [];
    users.push(part);
    materialUsers.set(material.uuid, users);
  }
  for (const users of materialUsers.values()) {
    if (users.length < 2) continue;
    for (const part of users) {
      const source = partMaterial(part);
      if (!source) continue;
      const clone = source.clone();
      part.mesh.material = clone;
      const material = clone as THREE.MeshStandardMaterial;
      if (!/body/i.test(part.name) && material.color) {
        material.color.set(PART_COLORS[parts.indexOf(part) % PART_COLORS.length]);
      }
      material.needsUpdate = true;
    }
  }

  partsStatus.textContent =
    parts.length === 0
      ? 'No parts loaded.'
      : `${formatCount(parts.length)} part${parts.length === 1 ? '' : 's'} · click to activate, checkbox to hide. Saving includes hidden parts.`;

  renderParts();
  updateSelectionUi();
  updateSelectionOverlay();
}

function renderParts(): void {
  partList.replaceChildren();

  for (const part of parts) {
    const row = document.createElement('li');
    row.className = `part-row${part.id === activePartId ? ' active' : ''}`;

    const visibility = document.createElement('input');
    visibility.type = 'checkbox';
    visibility.className = 'part-visibility';
    visibility.checked = part.mesh.visible;
    visibility.title = `Show or hide ${part.name}`;
    visibility.setAttribute('aria-label', `Show or hide ${part.name}`);
    visibility.addEventListener('change', () => {
      part.mesh.visible = visibility.checked;
      updateSelectionOverlay();
    });

    const color = document.createElement('input');
    color.type = 'color';
    color.className = 'part-color';
    color.value = partColorHex(part);
    color.title = `Colour for ${part.name}`;
    color.setAttribute('aria-label', `Colour for ${part.name}`);
    color.addEventListener('input', () => {
      const current = partMaterial(part);
      if (!current) return;
      const shared = parts.some(
        (other) => other.id !== part.id && partMaterial(other) === current,
      );
      let target = current;
      if (shared) {
        target = current.clone();
        part.mesh.material = target;
      }
      const material = target as THREE.MeshStandardMaterial;
      if (material.color) {
        material.color.set(color.value);
        material.needsUpdate = true;
      }
    });

    const main = document.createElement('button');
    main.type = 'button';
    main.className = 'part-main';
    main.title = `Activate ${part.name}`;
    main.setAttribute('aria-label', `Activate ${part.name}`);
    const name = document.createElement('span');
    name.className = 'part-name';
    name.textContent = part.name;
    const meta = document.createElement('span');
    meta.className = 'part-meta';
    meta.textContent = `${formatCount(Math.floor(faceCount(part.mesh)))} tris`;
    main.append(name, meta);
    main.addEventListener('click', () => {
      activePartId = part.id;
      renderParts();
      updateSelectionUi();
    });

    const actions = document.createElement('span');
    actions.className = 'part-actions';
    const flatButton = document.createElement('button');
    flatButton.type = 'button';
    flatButton.className = 'part-action';
    flatButton.textContent = 'Flat';
    flatButton.title = `Replace ${part.name} with a flat colour material (no textures)`;
    flatButton.setAttribute('aria-label', `Apply a flat colour material to ${part.name}`);
    flatButton.addEventListener('click', (event) => {
      event.stopPropagation();
      applyFlatMaterial(part);
      renderParts();
      showToast(`Flat material applied to ${part.name}.`, 'success');
    });
    const exportButton = document.createElement('button');
    exportButton.type = 'button';
    exportButton.className = 'part-action';
    exportButton.textContent = 'Export';
    exportButton.title = `Export ${part.name} as GLB`;
    exportButton.setAttribute('aria-label', `Export ${part.name} as GLB`);
    exportButton.addEventListener('click', (event) => {
      event.stopPropagation();
      exportPart(part);
    });
    const deleteButton = document.createElement('button');
    deleteButton.type = 'button';
    deleteButton.className = 'part-action danger';
    deleteButton.textContent = 'Del';
    deleteButton.title = `Delete ${part.name}`;
    deleteButton.setAttribute('aria-label', `Delete ${part.name}`);
    deleteButton.addEventListener('click', (event) => {
      event.stopPropagation();
      deletePart(part);
    });
    actions.append(flatButton, exportButton, deleteButton);

    row.append(visibility, color, main, actions);
    partList.append(row);
  }

  if (parts.length === 0) {
    const empty = document.createElement('li');
    empty.className = 'version-empty';
    empty.textContent = 'No parts loaded.';
    partList.append(empty);
  }

  savePartsVersionButton.disabled = parts.length === 0 || !currentVersionId;
  savePartsVersionButton.title = 'Saves all parts, including hidden ones';
  downloadSceneButton.disabled = parts.length === 0;
  completeMirrorButton.disabled = parts.length === 0;
  fillHolesButton.disabled = parts.length === 0 || !activePart();
  const active = activePart();
  fillSelectedHoleButton.disabled = !active || selection.size === 0;
  wheelMasterButton.disabled =
    !active ||
    !/wheel/i.test(active.name) ||
    !parts.some((part) => part.id !== active.id && /wheel/i.test(part.name));
  wheelMasterButton.title = active
    ? `Replace the other wheels with ${active.name}`
    : 'Activate a wheel part first';
  focusPartButton.disabled = !active;
  soloPartButton.disabled = !active;
  showAllPartsButton.disabled = parts.length === 0;
  renderMoveTargets();
  syncTransformGizmo();
  updateTransformUndoButton();
}

function renderMoveTargets(): void {
  if (moveTargetId && !parts.some((part) => part.id === moveTargetId)) moveTargetId = null;
  if (!moveTargetId) {
    moveTargetId = parts.find((part) => /body/i.test(part.name))?.id ?? parts[0]?.id ?? null;
  }

  moveTargetSelect.replaceChildren();
  for (const part of parts) {
    const option = document.createElement('option');
    option.value = part.id;
    option.textContent = part.name;
    moveTargetSelect.append(option);
  }
  if (moveTargetId) moveTargetSelect.value = moveTargetId;
  moveTargetSelect.disabled = parts.length === 0;
  moveSelectedButton.disabled = selection.size === 0 || !moveTargetId;
}

function updateSelectionUi(): void {
  const count = selection.size;
  const active = activePart();
  const label = selectMode === 'face' ? 'face' : selectMode === 'edge' ? 'edge' : 'vertex';

  if (count === 0) {
    selectionStatus.textContent = toggleSelect.checked
      ? 'Click toggles selection. Shift adds, Alt removes.'
      : 'Click replaces selection. Shift adds, Alt removes.';
  } else {
    selectionStatus.textContent = `${formatCount(count)} ${label}${
      count === 1 ? '' : 's'
    } selected${active ? ` · ${active.name}` : ''}`;
  }

  separateSelectedButton.disabled = count === 0;
  sendSelectionButton.disabled = count === 0 || !currentVersionId;
  moveSelectedButton.disabled = count === 0 || !moveTargetId;
  deleteSelectedButton.disabled = count === 0;
  fillSelectedHoleButton.disabled = count === 0 || !active;

  for (const button of selectModeButtons) {
    button.classList.toggle('active', button.dataset.selectMode === selectMode);
  }
}

function clearSelection(): void {
  selection.clear();
  updateSelectionUi();
  updateSelectionOverlay();
}

function updateSelectionOverlay(): void {
  for (const child of [...selectionLayer.children]) {
    selectionLayer.remove(child);
    const renderable = child as THREE.Mesh & {
      geometry?: THREE.BufferGeometry;
      material?: THREE.Material | THREE.Material[];
    };
    renderable.geometry?.dispose();
    const materials = Array.isArray(renderable.material)
      ? renderable.material
      : renderable.material
        ? [renderable.material]
        : [];
    for (const material of materials) material.dispose();
  }

  const facePositions: number[] = [];
  const edgePositions: number[] = [];
  const vertexPositions: number[] = [];
  const point = new THREE.Vector3();

  for (const ref of selection.values()) {
    if (!ref.mesh.visible) continue;
    if (ref.kind === 'face') {
      const corners = triangleIndices(ref.mesh, ref.faceIndex);
      for (const corner of corners) {
        vertexWorld(ref.mesh, corner, point);
        facePositions.push(point.x, point.y, point.z);
      }
    } else if (ref.kind === 'edge') {
      for (const corner of [ref.a, ref.b]) {
        vertexWorld(ref.mesh, corner, point);
        edgePositions.push(point.x, point.y, point.z);
      }
    } else {
      vertexWorld(ref.mesh, ref.index, point);
      vertexPositions.push(point.x, point.y, point.z);
    }
  }

  if (facePositions.length > 0) {
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute('position', new THREE.Float32BufferAttribute(facePositions, 3));
    const material = new THREE.MeshBasicMaterial({
      color: 0xff6b35,
      side: THREE.DoubleSide,
      transparent: true,
      opacity: 0.55,
      depthTest: false,
      depthWrite: false,
    });
    const overlay = new THREE.Mesh(geometry, material);
    overlay.renderOrder = 20;
    selectionLayer.add(overlay);
  }

  if (edgePositions.length > 0) {
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute('position', new THREE.Float32BufferAttribute(edgePositions, 3));
    const material = new THREE.LineBasicMaterial({
      color: 0xffd166,
      depthTest: false,
      transparent: true,
      opacity: 0.95,
    });
    const overlay = new THREE.LineSegments(geometry, material);
    overlay.renderOrder = 21;
    selectionLayer.add(overlay);
  }

  if (vertexPositions.length > 0) {
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute('position', new THREE.Float32BufferAttribute(vertexPositions, 3));
    const material = new THREE.PointsMaterial({
      color: 0xff6b35,
      size: 7,
      sizeAttenuation: false,
      depthTest: false,
    });
    const overlay = new THREE.Points(geometry, material);
    overlay.renderOrder = 22;
    selectionLayer.add(overlay);
  }

  updateSelectionUi();
}

function selectAtPointer(event: PointerEvent): void {
  if (transformMode !== 'select' || transformControls.dragging) return;
  if (!currentRoot) return;

  const bounds = canvas.getBoundingClientRect();
  pointerNdc.set(
    ((event.clientX - bounds.left) / bounds.width) * 2 - 1,
    -((event.clientY - bounds.top) / bounds.height) * 2 + 1,
  );
  raycaster.setFromCamera(pointerNdc, camera);

  const visibleMeshes = parts.filter((part) => part.mesh.visible).map((part) => part.mesh);
  const hits = raycaster.intersectObjects(visibleMeshes, false);
  const additive = event.shiftKey || event.ctrlKey || event.metaKey;
  const subtract = event.altKey;
  const toggle = toggleSelect.checked && !additive && !subtract;

  if (hits.length === 0) {
    if (!additive && !subtract) clearSelection();
    return;
  }

  const hit = hits[0];
  const mesh = hit.object as THREE.Mesh;
  const part = partByMesh.get(mesh.uuid);
  if (!part) return;

  activePartId = part.id;
  const faceIndex = hit.faceIndex ?? 0;

  const commit = (key: string, ref: SelectRef): void => {
    if (subtract) {
      selection.delete(key);
      return;
    }
    if (additive) {
      selection.set(key, ref);
      return;
    }
    if (toggle && selection.has(key)) {
      selection.delete(key);
      return;
    }
    if (!toggle) selection.clear();
    selection.set(key, ref);
  };

  if (selectMode === 'face') {
    const key = `f:${mesh.uuid}:${faceIndex}`;
    commit(key, { kind: 'face', mesh, faceIndex });
  } else if (selectMode === 'edge') {
    const [ia, ib, ic] = triangleIndices(mesh, faceIndex);
    const pa = vertexWorld(mesh, ia, new THREE.Vector3());
    const pb = vertexWorld(mesh, ib, new THREE.Vector3());
    const pc = vertexWorld(mesh, ic, new THREE.Vector3());
    const distances: Array<[number, number, number]> = [
      [ia, ib, distancePointSegment(hit.point, pa, pb)],
      [ib, ic, distancePointSegment(hit.point, pb, pc)],
      [ic, ia, distancePointSegment(hit.point, pc, pa)],
    ];
    distances.sort((a, b) => a[2] - b[2]);
    const a = Math.min(distances[0][0], distances[0][1]);
    const b = Math.max(distances[0][0], distances[0][1]);
    const key = `e:${mesh.uuid}:${a}-${b}`;
    commit(key, { kind: 'edge', mesh, a, b });
  } else {
    const [ia, ib, ic] = triangleIndices(mesh, faceIndex);
    const pa = vertexWorld(mesh, ia, new THREE.Vector3());
    const pb = vertexWorld(mesh, ib, new THREE.Vector3());
    const pc = vertexWorld(mesh, ic, new THREE.Vector3());
    const candidates: Array<[number, number]> = [
      [ia, hit.point.distanceTo(pa)],
      [ib, hit.point.distanceTo(pb)],
      [ic, hit.point.distanceTo(pc)],
    ];
    candidates.sort((a, b) => a[1] - b[1]);
    const index = candidates[0][0];
    const key = `v:${mesh.uuid}:${index}`;
    commit(key, { kind: 'vertex', mesh, index });
  }

  renderParts();
  updateSelectionUi();
  updateSelectionOverlay();
}

function selectAllFaces(): void {
  const part = activePart() ?? parts[0];
  if (!part) return;
  if (!part.mesh.visible) {
    showError('Show the active part before selecting all faces.');
    return;
  }

  selectMode = 'face';
  activePartId = part.id;
  selection.clear();

  const total = Math.floor(faceCount(part.mesh));
  const limit = Math.min(total, 20000);
  for (let face = 0; face < limit; face += 1) {
    selection.set(`f:${part.mesh.uuid}:${face}`, {
      kind: 'face',
      mesh: part.mesh,
      faceIndex: face,
    });
  }

  if (total > limit) {
    partsStatus.textContent = `Selected the first ${formatCount(limit)} of ${formatCount(total)} faces.`;
  }

  renderParts();
  updateSelectionUi();
  updateSelectionOverlay();
}

function selectUndercarriage(): void {
  if (!currentBox) {
    showError('Load a model before selecting the undercarriage.');
    return;
  }

  const candidates = parts.filter(
    (part) => part.mesh.visible && /^Body_[+-]X$/i.test(part.name),
  );
  if (candidates.length === 0) {
    showError('Undercarriage selection needs Body_+X and Body_-X parts.');
    return;
  }

  selectMode = 'face';
  selection.clear();

  const size = currentBox.getSize(new THREE.Vector3());
  const threshold = currentBox.min.y + size.y * 0.2;

  const a = new THREE.Vector3();
  const b = new THREE.Vector3();
  const c = new THREE.Vector3();
  const ab = new THREE.Vector3();
  const ac = new THREE.Vector3();
  const normal = new THREE.Vector3();

  for (const part of candidates) {
    const mesh = part.mesh;
    const total = Math.floor(faceCount(mesh));
    for (let face = 0; face < total; face += 1) {
      const [ia, ib, ic] = triangleIndices(mesh, face);
      vertexWorld(mesh, ia, a);
      vertexWorld(mesh, ib, b);
      vertexWorld(mesh, ic, c);

      const centroidY = (a.y + b.y + c.y) / 3;
      if (centroidY > threshold) continue;

      normal.crossVectors(ab.subVectors(b, a), ac.subVectors(c, a)).normalize();
      if (normal.y >= -0.35) continue;

      selection.set(`f:${mesh.uuid}:${face}`, { kind: 'face', mesh, faceIndex: face });
    }
  }

  activePartId = candidates[0].id;

  renderParts();
  updateSelectionUi();
  updateSelectionOverlay();

  selectionStatus.textContent = `Selected ${formatCount(selection.size)} undercarriage face${
    selection.size === 1 ? '' : 's'
  } across both Body_+X and Body_-X.`;
}

function selectedFacesByMesh(): Map<THREE.Mesh, Set<number>> {
  const result = new Map<THREE.Mesh, Set<number>>();

  if (selectMode === 'face') {
    for (const ref of selection.values()) {
      if (ref.kind !== 'face') continue;
      let faces = result.get(ref.mesh);
      if (!faces) {
        faces = new Set();
        result.set(ref.mesh, faces);
      }
      faces.add(ref.faceIndex);
    }
    return result;
  }

  const byMesh = new Map<THREE.Mesh, { edges: Set<string>; vertices: Set<number> }>();
  for (const ref of selection.values()) {
    let entry = byMesh.get(ref.mesh);
    if (!entry) {
      entry = { edges: new Set(), vertices: new Set() };
      byMesh.set(ref.mesh, entry);
    }
    if (ref.kind === 'edge') {
      entry.edges.add(`${Math.min(ref.a, ref.b)}-${Math.max(ref.a, ref.b)}`);
    } else if (ref.kind === 'vertex') {
      entry.vertices.add(ref.index);
    }
  }

  for (const [mesh, entry] of byMesh) {
    const faces = new Set<number>();
    const total = Math.floor(faceCount(mesh));
    for (let face = 0; face < total; face += 1) {
      const [a, b, c] = triangleIndices(mesh, face);
      if (entry.vertices.has(a) || entry.vertices.has(b) || entry.vertices.has(c)) {
        faces.add(face);
        continue;
      }
      const edges = [`${Math.min(a, b)}-${Math.max(a, b)}`, `${Math.min(b, c)}-${Math.max(b, c)}`, `${Math.min(c, a)}-${Math.max(c, a)}`];
      if (edges.some((edge) => entry.edges.has(edge))) faces.add(face);
    }
    if (faces.size > 0) result.set(mesh, faces);
  }

  return result;
}

function subsetGeometry(
  geometry: THREE.BufferGeometry,
  faces: Set<number>,
  include: boolean,
): THREE.BufferGeometry | null {
  const index = geometry.index;
  const position = geometry.attributes.position as THREE.BufferAttribute | undefined;
  if (!position) return null;

  const total = index ? index.count / 3 : position.count / 3;
  const oldToNew = new Map<number, number>();
  const newIndices: number[] = [];
  const valuesByAttribute = new Map<string, number[]>();
  for (const name of Object.keys(geometry.attributes)) valuesByAttribute.set(name, []);

  for (let face = 0; face < total; face += 1) {
    if (faces.has(face) !== include) continue;
    const corners = index
      ? [index.getX(face * 3), index.getX(face * 3 + 1), index.getX(face * 3 + 2)]
      : [face * 3, face * 3 + 1, face * 3 + 2];

    for (const old of corners) {
      let next = oldToNew.get(old);
      if (next === undefined) {
        next = oldToNew.size;
        oldToNew.set(old, next);
        for (const [name, rawAttribute] of Object.entries(geometry.attributes)) {
          const attribute = rawAttribute as THREE.BufferAttribute;
          const target = valuesByAttribute.get(name)!;
          for (let component = 0; component < attribute.itemSize; component += 1) {
            target.push(attribute.getComponent(old, component));
          }
        }
      }
      newIndices.push(next);
    }
  }

  if (newIndices.length === 0) return null;

  const result = new THREE.BufferGeometry();
  for (const [name, rawAttribute] of Object.entries(geometry.attributes)) {
    const attribute = rawAttribute as THREE.BufferAttribute;
    const values = valuesByAttribute.get(name)!;
    const Constructor = attribute.array.constructor as new (length: number) => Float32Array;
    const array = new Constructor(values.length);
    array.set(values);
    result.setAttribute(
      name,
      new THREE.BufferAttribute(array, attribute.itemSize, attribute.normalized),
    );
  }

  const IndexArray = oldToNew.size > 65535 ? Uint32Array : Uint16Array;
  result.setIndex(new THREE.BufferAttribute(new IndexArray(newIndices), 1));
  if (!result.attributes.normal) result.computeVertexNormals();
  result.computeBoundingBox();
  result.computeBoundingSphere();
  return result;
}

function splitMeshFaces(mesh: THREE.Mesh, faces: Set<number>, name: string): THREE.Mesh | null {
  const selectedGeometry = subsetGeometry(mesh.geometry, faces, true);
  if (!selectedGeometry) return null;
  const remainingGeometry = subsetGeometry(mesh.geometry, faces, false);

  const separated = new THREE.Mesh(selectedGeometry, mesh.material);
  separated.name = name;
  separated.position.copy(mesh.position);
  separated.quaternion.copy(mesh.quaternion);
  separated.scale.copy(mesh.scale);
  separated.castShadow = mesh.castShadow;
  separated.receiveShadow = mesh.receiveShadow;
  separated.frustumCulled = mesh.frustumCulled;

  const parent = mesh.parent;
  if (!parent) {
    selectedGeometry.dispose();
    return null;
  }
  parent.add(separated);

  if (remainingGeometry) {
    mesh.geometry.dispose();
    mesh.geometry = remainingGeometry;
  } else {
    parent.remove(mesh);
    mesh.geometry.dispose();
  }

  return separated;
}

function separateSelected(): void {
  const facesByMesh = selectedFacesByMesh();
  if (facesByMesh.size === 0) {
    showError('Select faces (or edges/vertices) to separate.');
    return;
  }

  const suggested = activePart()?.name ?? 'Part';
  const entered = window.prompt('Name for the separated part', suggested);
  if (entered === null) return;
  const base = entered.trim() || 'Part';

  const usedNames = new Set(parts.map((part) => part.name));
  const makeName = (): string => {
    let name = base;
    let suffix = 2;
    while (usedNames.has(name)) {
      name = `${base} ${suffix}`;
      suffix += 1;
    }
    usedNames.add(name);
    return name;
  };

  const created: THREE.Mesh[] = [];
  for (const [mesh, faces] of facesByMesh) {
    if (faces.size === 0) continue;
    const separated = splitMeshFaces(mesh, faces, makeName());
    if (separated) created.push(separated);
  }

  clearSelection();
  rebuildParts();
  if (created.length > 0) activePartId = created[0].uuid;
  renderParts();
  updateSelectionUi();
  partsStatus.textContent = `Separated ${created.length} part${
    created.length === 1 ? '' : 's'
  }. Save a scene version to keep the change.`;
  if (created.length > 0) {
    showToast(`Separated ${created.length} part${created.length === 1 ? '' : 's'}.`, 'success');
  }
}

interface DetectedWheel {
  x: number;
  y: number;
  z: number;
  radius: number;
  name: string;
}

function detectWheelsFromModel(): DetectedWheel[] {
  const box = currentBox;
  if (!box) return [];

  const size = box.getSize(new THREE.Vector3());
  const height = size.y;
  const width = size.x;
  const length = size.z;
  if (height <= 0 || width <= 0 || length <= 0) return [];

  const radius = Math.max(height * 0.25, 0.005);
  const ground = box.min.y + height * 0.02;
  const contacts: Array<{ x: number; z: number; side: number }> = [];
  const world = new THREE.Vector3();

  for (const part of parts) {
    const position = part.mesh.geometry.attributes.position as THREE.BufferAttribute | undefined;
    if (!position) continue;
    for (let index = 0; index < position.count; index += 1) {
      world.fromBufferAttribute(position, index);
      part.mesh.localToWorld(world);
      if (world.y <= ground && Math.abs(world.x) > width * 0.12) {
        contacts.push({ x: world.x, z: world.z, side: Math.sign(world.x) || 1 });
      }
    }
  }

  contacts.sort((a, b) => a.z - b.z);
  const clusters: Array<Array<{ x: number; z: number; side: number }>> = [];
  for (const contact of contacts) {
    const last = clusters[clusters.length - 1];
    if (last && contact.z - last[last.length - 1].z < length * 0.1) last.push(contact);
    else clusters.push([contact]);
  }

  const detected: DetectedWheel[] = [];
  for (const cluster of clusters) {
    for (const side of [-1, 1]) {
      const points = cluster.filter((point) => point.side === side);
      if (points.length < 8) continue;
      const xs = points.map((point) => point.x);
      const minX = Math.min(...xs);
      const maxX = Math.max(...xs);
      const centerX = (minX + maxX) / 2;
      const meanZ = points.reduce((sum, point) => sum + point.z, 0) / points.length;
      detected.push({ x: centerX, y: box.min.y + radius, z: meanZ, radius, name: '' });
    }
  }

  if (detected.length < 4) {
    const zFront = box.max.z - length * 0.24;
    const zRear = box.min.z + length * 0.24;
    const xSide = width * 0.4;
    for (const entry of [
      { x: xSide, z: zFront },
      { x: -xSide, z: zFront },
      { x: xSide, z: zRear },
      { x: -xSide, z: zRear },
    ]) {
      if (
        !detected.some(
          (wheel) =>
            Math.abs(wheel.x - entry.x) < width * 0.1 &&
            Math.abs(wheel.z - entry.z) < length * 0.1,
        )
      ) {
        detected.push({ ...entry, y: box.min.y + radius, radius, name: '' });
      }
    }
  }

  const unique: DetectedWheel[] = [];
  for (const wheel of detected) {
    if (
      !unique.some(
        (entry) =>
          Math.abs(entry.x - wheel.x) < width * 0.05 &&
          Math.abs(entry.z - wheel.z) < length * 0.05,
      )
    ) {
      unique.push(wheel);
    }
  }

  unique.sort((a, b) => b.z - a.z || a.x - b.x);
  unique.forEach((wheel, index) => {
    const front = wheel.z >= (box.min.z + box.max.z) / 2 ? 'Front' : 'Rear';
    const side = wheel.x >= 0 ? '+X' : '-X';
    wheel.name = `Wheel ${front} ${side}`;
    if (unique.filter((entry) => entry.name === wheel.name).length > 1) {
      wheel.name += ` ${index + 1}`;
    }
  });

  return unique.slice(0, 4);
}

function insideWheelRegion(point: THREE.Vector3, wheel: DetectedWheel): boolean {
  const lateral = Math.abs(point.x - wheel.x);
  const dy = point.y - wheel.y;
  const dz = point.z - wheel.z;
  return (
    lateral <= wheel.radius * 0.38 &&
    Math.sqrt(dy * dy + dz * dz) <= wheel.radius * 1.07
  );
}

function replaceWheelsWithMaster(): void {
  const source = activePart();
  if (!source || !/wheel/i.test(source.name)) {
    showError('Activate a wheel part first.');
    return;
  }

  const targets = parts.filter(
    (part) => part.id !== source.id && /wheel/i.test(part.name),
  );
  if (targets.length === 0) {
    showError('There are no other wheel parts.');
    return;
  }

  source.mesh.geometry.computeBoundingBox();
  if (!source.mesh.geometry.boundingBox) return;
  const Vector3 = source.mesh.position.constructor as new () => THREE.Vector3;
  const Matrix4 = source.mesh.matrixWorld.constructor as new () => THREE.Matrix4;
  const sourceCenter = source.mesh.localToWorld(
    source.mesh.geometry.boundingBox.getCenter(new Vector3()),
  );
  const symX = symmetryX();
  const reflection = new Matrix4().set(
    -1,
    0,
    0,
    2 * symX,
    0,
    1,
    0,
    0,
    0,
    0,
    1,
    0,
    0,
    0,
    0,
    1,
  );

  let replaced = 0;
  for (const target of targets) {
    target.mesh.geometry.computeBoundingBox();
    if (!target.mesh.geometry.boundingBox) continue;
    const targetCenter = target.mesh.localToWorld(
      target.mesh.geometry.boundingBox.getCenter(new Vector3()),
    );
    const sameSide = (sourceCenter.x - symX) * (targetCenter.x - symX) >= 0;

    let world: THREE.Matrix4;
    if (sameSide) {
      const delta = targetCenter.clone().sub(sourceCenter);
      world = new Matrix4().makeTranslation(delta.x, delta.y, delta.z);
    } else {
      const mirroredSource = sourceCenter.clone().applyMatrix4(reflection);
      const delta = targetCenter.clone().sub(mirroredSource);
      world = new Matrix4()
        .makeTranslation(delta.x, delta.y, delta.z)
        .multiply(reflection);
    }

    const local = new Matrix4()
      .copy(target.mesh.matrixWorld)
      .invert()
      .multiply(world)
      .multiply(source.mesh.matrixWorld);
    const geometry = source.mesh.geometry.clone();
    geometry.applyMatrix4(local);

    if (local.determinant() < 0) {
      const index = geometry.index;
      if (index) {
        for (let triangle = 0; triangle < index.count; triangle += 3) {
          const second = index.getX(triangle + 1);
          index.setX(triangle + 1, index.getX(triangle + 2));
          index.setX(triangle + 2, second);
        }
        index.needsUpdate = true;
      }
    }

    geometry.computeVertexNormals();
    geometry.computeBoundingBox();
    geometry.computeBoundingSphere();
    target.mesh.geometry.dispose();
    target.mesh.geometry = geometry;
    replaced += 1;
  }

  rebuildParts();
  activePartId = source.id;
  renderParts();
  partsStatus.textContent = `Replaced ${formatCount(replaced)} wheel${
    replaced === 1 ? '' : 's'
  } with ${source.name}. Save a scene version to keep it.`;
  if (replaced > 0) {
    showToast(`Replaced ${formatCount(replaced)} wheel${replaced === 1 ? '' : 's'}.`, 'success');
  }
}

function separateWheels(): void {
  if (!currentRoot || !currentBox) return;

  const wheels = detectWheelsFromModel();
  if (wheels.length === 0) {
    showError('Could not detect wheels on this model.');
    return;
  }

  const meshes = parts.map((part) => part.mesh);
  const usedNames = new Set(parts.map((part) => part.name));
  const uniqueName = (base: string): string => {
    let name = base;
    let suffix = 2;
    while (usedNames.has(name)) {
      name = `${base} ${suffix}`;
      suffix += 1;
    }
    usedNames.add(name);
    return name;
  };

  let createdWheels = 0;
  let createdParts = 0;

  for (const mesh of meshes) {
    const position = mesh.geometry.attributes.position as THREE.BufferAttribute | undefined;
    if (!position) continue;

    const wheelFaces = new Map<string, Set<number>>();
    for (const wheel of wheels) wheelFaces.set(wheel.name, new Set());
    const bodyFaces = new Set<number>();
    const total = Math.floor(faceCount(mesh));
    const a = new THREE.Vector3();
    const b = new THREE.Vector3();
    const c = new THREE.Vector3();

    for (let face = 0; face < total; face += 1) {
      const [ia, ib, ic] = triangleIndices(mesh, face);
      a.fromBufferAttribute(position, ia);
      mesh.localToWorld(a);
      b.fromBufferAttribute(position, ib);
      mesh.localToWorld(b);
      c.fromBufferAttribute(position, ic);
      mesh.localToWorld(c);

      let assigned = false;
      for (const wheel of wheels) {
        if (
          insideWheelRegion(a, wheel) &&
          insideWheelRegion(b, wheel) &&
          insideWheelRegion(c, wheel)
        ) {
          wheelFaces.get(wheel.name)!.add(face);
          assigned = true;
          break;
        }
      }
      if (!assigned) bodyFaces.add(face);
    }

    const pieces: Array<{ name: string; faces: Set<number>; wheel: boolean }> = [];
    for (const wheel of wheels) {
      const faces = wheelFaces.get(wheel.name)!;
      if (faces.size > 0) pieces.push({ name: wheel.name, faces, wheel: true });
    }
    if (pieces.length === 0) continue;
    if (bodyFaces.size > 0) {
      pieces.push({ name: uniqueName('Body'), faces: bodyFaces, wheel: false });
    }

    const parent = mesh.parent;
    if (!parent) continue;
    const material = mesh.material;
    const meshPosition = mesh.position.clone();
    const meshQuaternion = mesh.quaternion.clone();
    const meshScale = mesh.scale.clone();
    const castShadow = mesh.castShadow;
    const receiveShadow = mesh.receiveShadow;
    const frustumCulled = mesh.frustumCulled;

    parent.remove(mesh);
    for (const piece of pieces) {
      const geometry = subsetGeometry(mesh.geometry, piece.faces, true);
      if (!geometry) continue;
      const separated = new THREE.Mesh(geometry, material);
      separated.name = piece.name;
      separated.position.copy(meshPosition);
      separated.quaternion.copy(meshQuaternion);
      separated.scale.copy(meshScale);
      separated.castShadow = castShadow;
      separated.receiveShadow = receiveShadow;
      separated.frustumCulled = frustumCulled;
      parent.add(separated);
      createdParts += 1;
      if (piece.wheel) createdWheels += 1;
    }
    mesh.geometry.dispose();
  }

  clearSelection();
  rebuildParts();
  partsStatus.textContent = `Separated ${createdWheels} wheel part${
    createdWheels === 1 ? '' : 's'
  } (${createdParts} parts total). Save a scene version to keep it.`;

  if (createdWheels === 0) {
    showError('No wheel faces were detected.');
  } else {
    showToast(
      `Separated ${createdWheels} wheel part${createdWheels === 1 ? '' : 's'}.`,
      'success',
    );
  }
}

function deleteSelectedFaces(): void {
  const facesByMesh = selectedFacesByMesh();
  if (facesByMesh.size === 0) {
    showError('Select faces to delete.');
    return;
  }

  let deleted = 0;
  for (const [mesh, faces] of facesByMesh) {
    if (faces.size === 0) continue;
    const remaining = subsetGeometry(mesh.geometry, faces, false);
    const parent = mesh.parent;
    if (remaining) {
      mesh.geometry.dispose();
      mesh.geometry = remaining;
    } else if (parent) {
      parent.remove(mesh);
      mesh.geometry.dispose();
    }
    deleted += faces.size;
  }

  clearSelection();
  rebuildParts();
  partsStatus.textContent = `Deleted ${formatCount(deleted)} face${
    deleted === 1 ? '' : 's'
  }. Save a scene version to keep it.`;
}

function fillHolesInPart(part: PartEntry, selectedHole?: HoleFillSelection): void {
  const geometry = part.mesh.geometry;
  const index = geometry.index;
  const position = geometry.attributes.position as THREE.BufferAttribute | undefined;
  if (!index || !position) {
    showError('Fill holes needs indexed geometry.');
    return;
  }

  const quantize = 100000;
  const canonical = new Int32Array(position.count);
  const representative: number[] = [];
  const canonicalMap = new Map<string, number>();
  for (let vertex = 0; vertex < position.count; vertex += 1) {
    const key = `${Math.round(position.getX(vertex) * quantize)},${Math.round(
      position.getY(vertex) * quantize,
    )},${Math.round(position.getZ(vertex) * quantize)}`;
    let id = canonicalMap.get(key);
    if (id === undefined) {
      id = representative.length;
      canonicalMap.set(key, id);
      representative.push(vertex);
    }
    canonical[vertex] = id;
  }

  const edgeKey = (a: number, b: number): string => (a < b ? `${a}-${b}` : `${b}-${a}`);
  const edgeMap = new Map<string, { a: number; b: number; count: number; face: number }>();
  const faceNormals: THREE.Vector3[] = [];
  const p0 = new THREE.Vector3();
  const p1 = new THREE.Vector3();
  const p2 = new THREE.Vector3();

  for (let triangle = 0; triangle < index.count; triangle += 3) {
    const ia = index.getX(triangle);
    const ib = index.getX(triangle + 1);
    const ic = index.getX(triangle + 2);
    const corners = [canonical[ia], canonical[ib], canonical[ic]];
    for (let edge = 0; edge < 3; edge += 1) {
      const a = corners[edge];
      const b = corners[(edge + 1) % 3];
      const key = edgeKey(a, b);
      const existing = edgeMap.get(key);
      if (existing) existing.count += 1;
      else edgeMap.set(key, { a, b, count: 1, face: triangle / 3 });
    }
    p0.fromBufferAttribute(position, ia);
    p1.fromBufferAttribute(position, ib);
    p2.fromBufferAttribute(position, ic);
    faceNormals[triangle / 3] = new THREE.Vector3()
      .subVectors(p1, p0)
      .cross(new THREE.Vector3().subVectors(p2, p0));
  }

  const boundary = [...edgeMap.values()].filter((edge) => edge.count === 1);
  if (boundary.length === 0) {
    partsStatus.textContent = `${part.name} has no open holes.`;
    if (selectedHole) {
      showError(`${part.name} has no open boundary loop to fill.`);
      return;
    }
    showToast(`${part.name} has no open holes.`, 'info');
    return;
  }

  const byStart = new Map<number, Array<{ a: number; b: number }>>();
  for (const edge of boundary) {
    const list = byStart.get(edge.a) ?? [];
    list.push({ a: edge.a, b: edge.b });
    byStart.set(edge.a, list);
  }

  const unused = new Set(boundary.map((edge) => edgeKey(edge.a, edge.b)));
  const loops: number[][] = [];

  for (const edge of boundary) {
    if (!unused.has(edgeKey(edge.a, edge.b))) continue;
    const loop: number[] = [];
    let current: { a: number; b: number } | null = { a: edge.a, b: edge.b };
    let guard = 0;
    while (current && guard < boundary.length + 1) {
      guard += 1;
      const key = edgeKey(current.a, current.b);
      if (!unused.delete(key)) break;
      loop.push(current.a);
      const next: { a: number; b: number } | undefined = (
        byStart.get(current.b) ?? []
      ).find((candidate) => unused.has(edgeKey(candidate.a, candidate.b)));
      current = next ?? null;
    }
    if (loop.length >= 3 && loop.length <= 64) loops.push(loop);
  }

  if (loops.length === 0) {
    partsStatus.textContent = `${part.name}: found boundaries but no fillable loops.`;
    if (selectedHole) {
      showError(`${part.name} has no fillable open boundary loop.`);
      return;
    }
    showToast(`${part.name}: no fillable loops found.`, 'info');
    return;
  }

  let loopsToFill = loops;

  if (selectedHole) {
    const selectedEdges = new Set<string>();
    for (const edge of selectedHole.edges) {
      selectedEdges.add(edgeKey(canonical[edge.a], canonical[edge.b]));
    }
    const selectedVertices = new Set<number>();
    for (const vertex of selectedHole.vertices) {
      selectedVertices.add(canonical[vertex]);
    }

    const matched = new Set<number>();
    for (let index = 0; index < loops.length; index += 1) {
      const loop = loops[index];
      let hit = loop.some((vertex) => selectedVertices.has(vertex));
      if (!hit && selectedEdges.size > 0) {
        for (let i = 0; i < loop.length; i += 1) {
          if (selectedEdges.has(edgeKey(loop[i], loop[(i + 1) % loop.length]))) {
            hit = true;
            break;
          }
        }
      }
      if (hit) matched.add(index);
    }

    if (matched.size === 0) {
      partsStatus.textContent = `${part.name}: selection is not on an open boundary loop.`;
      showError(
        `No fillable open boundary loop on ${part.name} contains the selected edge or vertex.`,
      );
      return;
    }

    loopsToFill = loops.filter((_, index) => matched.has(index));
  }

  const newIndices: number[] = [];
  let holes = 0;

  for (const loop of loopsToFill) {
    const contour = [...loop].reverse();
    const centroid = new THREE.Vector3();
    for (const vertex of contour) {
      centroid.add(p0.fromBufferAttribute(position, representative[vertex]));
    }
    centroid.divideScalar(contour.length);

    const normal = new THREE.Vector3();
    for (let i = 0; i < contour.length; i += 1) {
      p0.fromBufferAttribute(position, representative[contour[i]]);
      p1.fromBufferAttribute(
        position,
        representative[contour[(i + 1) % contour.length]],
      );
      normal.x += (p0.y - p1.y) * (p0.z + p1.z);
      normal.y += (p0.z - p1.z) * (p0.x + p1.x);
      normal.z += (p0.x - p1.x) * (p0.y + p1.y);
    }
    if (normal.lengthSq() < 1e-12) normal.set(0, 1, 0);
    else normal.normalize();

    const reference =
      Math.abs(normal.y) < 0.9 ? new THREE.Vector3(0, 1, 0) : new THREE.Vector3(1, 0, 0);
    const u = new THREE.Vector3().crossVectors(normal, reference).normalize();
    const v = new THREE.Vector3().crossVectors(normal, u).normalize();
    const points2D = contour.map((vertex) => {
      p0.fromBufferAttribute(position, representative[vertex]).sub(centroid);
      return new THREE.Vector2(p0.dot(u), p0.dot(v));
    });

    const faces = THREE.ShapeUtils.triangulateShape(points2D, []);
    if (faces.length === 0) continue;
    holes += 1;

    for (const face of faces) {
      const ca = contour[face[0]];
      const cb = contour[face[1]];
      const cc = contour[face[2]];
      let a = representative[ca];
      let b = representative[cb];
      let c = representative[cc];

      p0.fromBufferAttribute(position, a);
      p1.fromBufferAttribute(position, b);
      p2.fromBufferAttribute(position, c);
      const newNormal = new THREE.Vector3()
        .subVectors(p1, p0)
        .cross(new THREE.Vector3().subVectors(p2, p0));

      for (const [uCanonical, vCanonical] of [
        [ca, cb],
        [cb, cc],
        [cc, ca],
      ] as const) {
        const entry = edgeMap.get(edgeKey(uCanonical, vCanonical));
        if (!entry || entry.count !== 1) continue;
        const referenceNormal = faceNormals[entry.face];
        if (referenceNormal && newNormal.dot(referenceNormal) < 0) {
          const swap = b;
          b = c;
          c = swap;
          break;
        }
      }

      newIndices.push(a, b, c);
    }
  }

  if (newIndices.length === 0) {
    partsStatus.textContent = `${part.name}: no fillable holes.`;
    if (selectedHole) {
      showError(`The selected open boundary loop on ${part.name} could not be filled.`);
      return;
    }
    showToast(`${part.name}: no fillable holes.`, 'info');
    return;
  }

  const oldArray = index.array;
  const Constructor = oldArray.constructor as new (length: number) => Float32Array;
  const combined = new Constructor(index.count + newIndices.length);
  combined.set(oldArray as unknown as Float32Array, 0);
  combined.set(newIndices, index.count);
  geometry.setIndex(new THREE.BufferAttribute(combined, 1));
  geometry.computeVertexNormals();
  geometry.computeBoundingBox();
  geometry.computeBoundingSphere();

  rebuildParts();

  if (selectedHole) clearSelection();

  partsStatus.textContent = `Filled ${formatCount(holes)} hole${
    holes === 1 ? '' : 's'
  } on ${part.name}. Save a scene version to keep it.`;
  showToast(
    `Filled ${formatCount(holes)} hole${holes === 1 ? '' : 's'} on ${part.name}.`,
    'success',
  );
}

function fillSelectedHole(): void {
  const part = activePart();
  if (!part) {
    showError('Activate a part before filling a selected hole.');
    return;
  }

  const edges: Array<{ a: number; b: number }> = [];
  const vertices: number[] = [];
  for (const ref of selection.values()) {
    if (ref.mesh !== part.mesh) continue;
    if (ref.kind === 'edge') edges.push({ a: ref.a, b: ref.b });
    else if (ref.kind === 'vertex') vertices.push(ref.index);
  }

  if (edges.length === 0 && vertices.length === 0) {
    showError('Select an edge or vertex on an open boundary of the active part.');
    return;
  }

  fillHolesInPart(part, { edges, vertices });
}

function moveSelectionToPart(): void {
  if (!moveTargetId) {
    showError('Choose a target part.');
    return;
  }
  const target = parts.find((part) => part.id === moveTargetId);
  if (!target) {
    showError('Choose a target part.');
    return;
  }

  const facesByMesh = selectedFacesByMesh();
  if (facesByMesh.size === 0) {
    showError('Select faces to move.');
    return;
  }

  const targetMaterial = target.mesh.material;
  const baseGeometry = target.mesh.geometry;
  let mergedGeometry = baseGeometry;
  let movedFaces = 0;

  for (const [mesh, faces] of facesByMesh) {
    if (mesh === target.mesh || faces.size === 0) continue;

    const selected = subsetGeometry(mesh.geometry, faces, true);
    if (!selected) continue;
    const remaining = subsetGeometry(mesh.geometry, faces, false);
    const sourceToTarget = new THREE.Matrix4()
      .copy(target.mesh.matrixWorld)
      .invert()
      .multiply(mesh.matrixWorld);
    selected.applyMatrix4(sourceToTarget);

    const merged = mergeGeometries([mergedGeometry, selected], false);
    if (!merged) {
      selected.dispose();
      showError('Those faces could not be merged into the target part.');
      continue;
    }
    if (mergedGeometry !== baseGeometry) mergedGeometry.dispose();
    mergedGeometry = merged;
    selected.dispose();

    const parent = mesh.parent;
    if (remaining) {
      mesh.geometry.dispose();
      mesh.geometry = remaining;
    } else if (parent) {
      parent.remove(mesh);
      mesh.geometry.dispose();
    }
    movedFaces += faces.size;
  }

  if (movedFaces === 0) {
    if (mergedGeometry !== baseGeometry) mergedGeometry.dispose();
    showError('No faces were moved. Select faces on another part.');
    return;
  }

  target.mesh.geometry = mergedGeometry;
  target.mesh.geometry.computeBoundingBox();
  target.mesh.geometry.computeBoundingSphere();
  target.mesh.material = targetMaterial;
  target.mesh.visible = true;

  clearSelection();
  rebuildParts();
  activePartId = target.id;
  renderParts();
  updateSelectionUi();
  partsStatus.textContent = `Moved ${formatCount(movedFaces)} face${
    movedFaces === 1 ? '' : 's'
  } to ${target.name}. Save a scene version to keep it.`;
  showToast(
    `Moved ${formatCount(movedFaces)} face${movedFaces === 1 ? '' : 's'} to ${target.name}.`,
    'success',
  );
}

function downloadBuffer(buffer: ArrayBuffer, filename: string): void {
  const blob = new Blob([buffer], { type: 'model/gltf-binary' });
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  link.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 2000);
}

function downloadScene(): void {
  if (!currentRoot) return;

  const wasVisible = modelSlot.visible;
  modelSlot.visible = true;

  new GLTFExporter().parse(
    modelSlot,
    (result) => {
      modelSlot.visible = wasVisible;
      if (!(result instanceof ArrayBuffer)) {
        showError('Scene export returned an unexpected format.');
        return;
      }
      const currentVersion =
        serverState?.versions.find((version) => version.id === currentVersionId) ?? null;
      const rawBase =
        currentVersion?.label ||
        currentVersion?.name ||
        sourceBaseName;
      const base =
        rawBase
          .replace(/[^a-z0-9._-]+/gi, '-')
          .replace(/^-+|-+$/g, '')
          .slice(0, 80) || 'model';
      downloadBuffer(result, `${base}-scene.glb`);
      showToast('Downloaded scene GLB.', 'success');
    },
    (error) => {
      modelSlot.visible = wasVisible;
      console.error(error);
      showError('Could not export the scene.');
    },
    { binary: true, onlyVisible: false },
  );
}

async function downloadVersion(version: ServerVersion): Promise<void> {
  try {
    const response = await fetch(`/api/model/file/${encodeURIComponent(version.id)}`);
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    const buffer = await response.arrayBuffer();
    const raw = (version.label || version.name || version.id).replace(/\.(glb|gltf)$/i, '');
    const safe =
      raw.replace(/[^a-z0-9._-]+/gi, '-').replace(/^-+|-+$/g, '') || version.id;
    downloadBuffer(buffer, `${safe}.glb`);
    showToast('Downloaded version GLB.', 'success');
  } catch (error) {
    console.error(error);
    showError(error instanceof Error ? error.message : String(error));
  }
}

function exportPart(part: PartEntry): void {
  const clone = new THREE.Mesh(part.mesh.geometry.clone(), part.mesh.material);
  clone.name = part.name;
  clone.applyMatrix4(part.mesh.matrixWorld);

  new GLTFExporter().parse(
    clone,
    (result) => {
      if (!(result instanceof ArrayBuffer)) {
        showError('Part export returned an unexpected format.');
        return;
      }
      const safe = part.name.replace(/[^a-z0-9._-]+/gi, '-') || 'part';
      downloadBuffer(result, `${safe}.glb`);
      partsStatus.textContent = `Exported ${part.name}.`;
      showToast(`Exported ${part.name}.`, 'success');
    },
    (error) => {
      console.error(error);
      showError('Could not export the part.');
    },
    { binary: true },
  );
}

function deletePart(part: PartEntry): void {
  part.mesh.parent?.remove(part.mesh);
  part.mesh.geometry.dispose();
  for (const [key, ref] of selection) {
    if (ref.mesh === part.mesh) selection.delete(key);
  }
  rebuildParts();
  updateSelectionOverlay();
  partsStatus.textContent = `Deleted ${part.name}.`;
  showToast(`Deleted ${part.name}.`, 'success');
}

async function saveSceneVersion(): Promise<void> {
  if (!currentRoot || parts.length === 0) return;
  const entered = window.prompt('Version label', `Parts · ${parts.length}`);
  if (entered === null) return;
  const label = entered.trim() || `Parts · ${parts.length}`;

  busyLabel.textContent = 'Saving scene version…';
  busy.hidden = false;
  const wasVisible = modelSlot.visible;
  modelSlot.visible = true;

  new GLTFExporter().parse(
    modelSlot,
    (result) => {
      modelSlot.visible = wasVisible;
      if (!(result instanceof ArrayBuffer)) {
        busy.hidden = true;
        showError('Scene export returned an unexpected format.');
        return;
      }

      void (async () => {
        try {
          const base = sourceBaseName.replace(/\.(glb|gltf)$/i, '') || 'model';
          const name = `${base}-parts.glb`;
          const response = await fetch(
            `/api/model/version?label=${encodeURIComponent(label)}&name=${encodeURIComponent(name)}`,
            {
              method: 'POST',
              body: result,
              headers: { 'content-type': 'model/gltf-binary' },
            },
          );
          const payload = (await response.json()) as {
            ok?: boolean;
            error?: string;
            state?: ServerState;
          };
          if (!response.ok || !payload.ok || !payload.state) {
            throw new Error(payload.error ?? 'Could not save the scene version.');
          }
          applyServerState(payload.state, false, true);
          partsStatus.textContent = `Saved ${label}.`;
          showToast(`Saved ${label}.`, 'success');
        } catch (error) {
          showError(error instanceof Error ? error.message : String(error));
        } finally {
          busy.hidden = true;
        }
      })();
    },
    (error) => {
      modelSlot.visible = wasVisible;
      busy.hidden = true;
      console.error(error);
      showError('Could not export the scene.');
    },
    { binary: true, onlyVisible: false },
  );
}

async function sendSelection(): Promise<void> {
  if (selection.size === 0) return;
  if (!currentVersionId) {
    showError('Load a server version before sending a selection.');
    return;
  }

  const limit = 2000;
  const items: unknown[] = [];
  const point = new THREE.Vector3();
  const rounded = (value: number): number => Math.round(value * 100000) / 100000;

  for (const ref of selection.values()) {
    if (items.length >= limit) break;
    const part = partByMesh.get(ref.mesh.uuid);
    const partName = part?.name ?? ref.mesh.name;
    if (ref.kind === 'face') {
      const corners = triangleIndices(ref.mesh, ref.faceIndex);
      const points = corners.map((corner) => {
        vertexWorld(ref.mesh, corner, point);
        return [rounded(point.x), rounded(point.y), rounded(point.z)];
      });
      items.push({
        part: partName,
        kind: 'face',
        faceIndex: ref.faceIndex,
        vertices: corners,
        points,
      });
    } else if (ref.kind === 'edge') {
      const points = [ref.a, ref.b].map((corner) => {
        vertexWorld(ref.mesh, corner, point);
        return [rounded(point.x), rounded(point.y), rounded(point.z)];
      });
      items.push({
        part: partName,
        kind: 'edge',
        vertices: [ref.a, ref.b],
        points,
      });
    } else {
      vertexWorld(ref.mesh, ref.index, point);
      items.push({
        part: partName,
        kind: 'vertex',
        vertex: ref.index,
        points: [[rounded(point.x), rounded(point.y), rounded(point.z)]],
      });
    }
  }

  const payload = {
    versionId: currentVersionId,
    versionName: sourceBaseName,
    mode: selectMode,
    activePart: activePart()?.name ?? null,
    createdAt: new Date().toISOString(),
    truncated: selection.size > limit,
    totalSelected: selection.size,
    items,
  };

  try {
    const response = await fetch('/api/selection', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(payload),
    });
    const result = (await response.json()) as { ok?: boolean; error?: string };
    if (!response.ok || !result.ok) {
      throw new Error(result.error ?? 'Could not send the selection.');
    }
    selectionStatus.textContent = `Selection sent to agent (${formatCount(items.length)} item${
      items.length === 1 ? '' : 's'
    }${payload.truncated ? ' · truncated' : ''}).`;
    showToast(
      `Sent ${formatCount(items.length)} item${items.length === 1 ? '' : 's'} to the agent.`,
      'success',
    );
  } catch (error) {
    showError(error instanceof Error ? error.message : String(error));
  }
}

/* ------------------------------------------------------------------ */
/* Loading                                                             */
/* ------------------------------------------------------------------ */

async function uploadModel(file: File): Promise<void> {
  if (!/\.(glb|gltf)$/i.test(file.name)) {
    showError(`"${file.name}" is not a .glb or .gltf file.`);
    return;
  }

  serverPreview = false;
  hideError();
  busyLabel.textContent = `Uploading ${file.name}…`;
  busy.hidden = false;

  try {
    const response = await fetch(`/api/model?name=${encodeURIComponent(file.name)}`, {
      method: 'POST',
      body: file,
      headers: {
        'content-type': file.name.toLowerCase().endsWith('.gltf')
          ? 'model/gltf+json'
          : 'model/gltf-binary',
      },
    });
    const payload = (await response.json()) as {
      ok?: boolean;
      error?: string;
      state?: ServerState;
    };
    if (!response.ok || !payload.ok || !payload.state) {
      throw new Error(payload.error ?? `Upload failed (HTTP ${response.status}).`);
    }
    currentVersionId = null;
    applyServerState(payload.state, true, true);
    showToast(`Uploaded ${file.name}.`, 'success');
  } catch (error) {
    console.error(error);
    const detail = error instanceof Error ? error.message : String(error);
    showError(`Could not upload ${file.name}. ${detail}`);
  } finally {
    busy.hidden = true;
  }
}

async function loadModelFromUrl(url: string, name: string, frame = true): Promise<void> {
  const token = ++loadToken;
  hideError();
  busyLabel.textContent = `Loading ${name}…`;
  busy.hidden = false;

  try {
    const response = await fetch(url, { cache: 'no-store' });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    const buffer = await response.arrayBuffer();
    const gltf = await new Promise<GLTF>((resolve, reject) => {
      loader.parse(buffer, '', resolve, (error: unknown) => {
        reject(error instanceof Error ? error : new Error(String(error)));
      });
    });
    if (token !== loadToken) {
      disposeObject(gltf.scene);
      return;
    }
    setModel(gltf.scene, { name, bytes: buffer.byteLength }, frame);
  } catch (error) {
    if (token === loadToken) {
      const detail = error instanceof Error ? error.message : String(error);
      showError(`Could not load ${name}. ${detail}`);
    }
  } finally {
    if (token === loadToken) busy.hidden = true;
  }
}

async function fetchServerState(): Promise<ServerState | null> {
  try {
    const response = await fetch('/api/model', { cache: 'no-store' });
    if (!response.ok) return null;
    const payload = (await response.json()) as { ok?: boolean; state?: ServerState };
    return payload.ok && payload.state ? payload.state : null;
  } catch {
    return null;
  }
}

function renderServerState(state: ServerState | null): void {
  serverState = state;
  versionList.replaceChildren();

  if (!state || state.versions.length === 0) {
    serverStatus.textContent = state ? 'No versions yet.' : 'Server store offline.';
    const empty = document.createElement('li');
    empty.className = 'version-empty';
    empty.textContent = 'Upload a GLB to start.';
    versionList.append(empty);
    undoVersionButton.disabled = true;
    return;
  }

  const currentIndex = state.versions.findIndex((version) => version.id === state.currentId);
  const count = state.versions.length;
  serverStatus.textContent = `${count} version${count === 1 ? '' : 's'} · ${
    state.projectName ?? 'model'
  }`;
  undoVersionButton.disabled = currentIndex <= 0;

  for (let index = state.versions.length - 1; index >= 0; index -= 1) {
    const version = state.versions[index];
    const item = document.createElement('li');
    item.className = 'version-item';

    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'version-button';
    if (version.id === state.currentId) button.classList.add('current');

    const label = document.createElement('span');
    label.className = 'version-label';
    label.textContent = version.label || version.name;

    const meta = document.createElement('span');
    meta.className = 'version-meta';
    const time = new Date(version.createdAt).toLocaleTimeString([], {
      hour: '2-digit',
      minute: '2-digit',
    });
    meta.textContent = `${time} · ${formatBytes(version.size)}${
      version.id === state.currentId ? ' · current' : ''
    }`;

    button.append(label, meta);
    button.title = `Load version ${label.textContent} (${time})`;
    button.setAttribute('aria-label', button.title);
    button.addEventListener('click', () => void selectVersion(version.id));

    const download = document.createElement('button');
    download.type = 'button';
    download.className = 'version-download';
    download.textContent = 'GLB';
    download.title = `Download version ${label.textContent} as GLB without switching to it`;
    download.setAttribute('aria-label', download.title);
    download.addEventListener('click', (event) => {
      event.stopPropagation();
      void downloadVersion(version);
    });

    const row = document.createElement('div');
    row.className = 'version-row';
    row.append(button, download);
    item.append(row);
    versionList.append(item);
  }
}

async function loadServerVersion(version: ServerVersion, frame: boolean): Promise<void> {
  if (version.id === currentVersionId) return;
  currentVersionId = version.id;
  await loadModelFromUrl(`/api/model/file/${encodeURIComponent(version.id)}`, version.name, frame);
  renderServerState(serverState);
}

function applyServerState(state: ServerState, frame: boolean, loadCurrent: boolean): void {
  renderServerState(state);
  if (!loadCurrent || !state.currentId) return;
  const version = state.versions.find((entry) => entry.id === state.currentId);
  if (version && version.id !== currentVersionId) void loadServerVersion(version, frame);
}

async function refreshFromServer(frame = false, loadCurrent = true): Promise<void> {
  const state = await fetchServerState();
  if (!state) {
    renderServerState(null);
    return;
  }
  applyServerState(state, frame, loadCurrent);
}

async function selectVersion(id: string): Promise<void> {
  if (id === currentVersionId) return;
  serverPreview = false;
  try {
    const response = await fetch('/api/model/current', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ id }),
    });
    const payload = (await response.json()) as {
      ok?: boolean;
      error?: string;
      state?: ServerState;
    };
    if (!response.ok || !payload.ok || !payload.state) {
      throw new Error(payload.error ?? 'Could not switch version.');
    }
    applyServerState(payload.state, false, true);
    const current = payload.state.versions.find(
      (version) => version.id === payload.state?.currentId,
    );
    showToast(`Loaded ${current?.label ?? current?.name ?? 'version'}.`, 'success');
  } catch (error) {
    showError(error instanceof Error ? error.message : String(error));
  }
}

async function undoVersion(): Promise<void> {
  serverPreview = false;
  try {
    const response = await fetch('/api/model/undo', { method: 'POST' });
    const payload = (await response.json()) as {
      ok?: boolean;
      error?: string;
      state?: ServerState;
    };
    if (!response.ok || !payload.ok || !payload.state) {
      throw new Error(payload.error ?? 'Could not undo.');
    }
    applyServerState(payload.state, false, true);
    showToast('Reverted to the previous version.', 'success');
  } catch (error) {
    showError(error instanceof Error ? error.message : String(error));
  }
}

function connectServerEvents(): void {
  serverEvents?.close();
  serverEvents = new EventSource('/api/events');
  serverEvents.onmessage = (event) => {
    try {
      const payload = JSON.parse(event.data) as { type?: string; state?: ServerState };
      if (payload.type === 'state' && payload.state) {
        applyServerState(payload.state, false, !serverPreview);
      }
    } catch (error) {
      console.error(error);
    }
  };
  serverEvents.onerror = () => {
    serverStatus.textContent = 'Server connection lost — retrying…';
  };
}

function showError(message: string): void {
  errorBanner.textContent = message;
  errorBanner.hidden = false;
  window.clearTimeout(errorTimer);
  errorTimer = window.setTimeout(() => {
    errorBanner.hidden = true;
  }, 8000);
}

function hideError(): void {
  window.clearTimeout(errorTimer);
  errorBanner.hidden = true;
}

/* ------------------------------------------------------------------ */
/* Events                                                              */
/* ------------------------------------------------------------------ */

fileInput.addEventListener('change', () => {
  const file = fileInput.files?.[0];
  fileInput.value = '';
  if (file) void uploadModel(file);
});

undoVersionButton.addEventListener('click', () => void undoVersion());

refreshVersionsButton.addEventListener('click', () => {
  serverPreview = false;
  void refreshFromServer(false, true);
});

helpOpenButton.addEventListener('click', () => openHelp());
helpCloseButton.addEventListener('click', closeHelp);

for (const button of sectionHelpButtons) {
  button.addEventListener('click', (event) => {
    event.preventDefault();
    event.stopPropagation();
    const id = button.dataset.helpSection;
    if (id) openHelp(id);
  });
}

helpDialog.addEventListener('click', (event) => {
  if (event.target !== helpDialog) return;
  const rect = helpDialog.getBoundingClientRect();
  if (
    event.clientX < rect.left ||
    event.clientX > rect.right ||
    event.clientY < rect.top ||
    event.clientY > rect.bottom
  ) {
    closeHelp();
  }
});

for (const button of selectModeButtons) {
  button.addEventListener('click', () => {
    const mode = button.dataset.selectMode;
    if (mode === 'face' || mode === 'edge' || mode === 'vertex') {
      selectMode = mode;
      clearSelection();
      updateSelectionUi();
    }
  });
}

for (const button of transformModeButtons) {
  button.addEventListener('click', () => {
    const mode = button.dataset.transform;
    if (mode === 'select' || mode === 'translate' || mode === 'rotate' || mode === 'scale') {
      transformMode = mode;
      syncTransformGizmo();
    }
  });
}

transformSnap.addEventListener('change', syncTransformGizmo);
transformLocal.addEventListener('change', syncTransformGizmo);
transformUndoButton.addEventListener('click', undoTransform);
focusPartButton.addEventListener('click', focusActivePart);
soloPartButton.addEventListener('click', soloActivePart);
showAllPartsButton.addEventListener('click', showAllParts);

toggleSelect.addEventListener('change', updateSelectionUi);

selectAllButton.addEventListener('click', selectAllFaces);
selectUndercarriageButton.addEventListener('click', selectUndercarriage);
selectClearButton.addEventListener('click', clearSelection);
separateSelectedButton.addEventListener('click', () => separateSelected());
sendSelectionButton.addEventListener('click', () => void sendSelection());
deleteSelectedButton.addEventListener('click', deleteSelectedFaces);
fillHolesButton.addEventListener('click', () => {
  const part = activePart();
  if (part) fillHolesInPart(part);
});
fillSelectedHoleButton.addEventListener('click', fillSelectedHole);
moveTargetSelect.addEventListener('change', () => {
  moveTargetId = moveTargetSelect.value || null;
  updateSelectionUi();
});
moveSelectedButton.addEventListener('click', moveSelectionToPart);
savePartsVersionButton.addEventListener('click', () => void saveSceneVersion());
separateWheelsButton.addEventListener('click', separateWheels);
wheelMasterButton.addEventListener('click', replaceWheelsWithMaster);

workHalfToggle.addEventListener('change', () => {
  if (workHalfToggle.checked) prepareHalf();
  else restoreHalf();
});

workSideSelect.addEventListener('change', () => {
  if (workHalfToggle.checked) {
    restoreHalf();
    prepareHalf(selectedEditSide());
  }
});

completeMirrorButton.addEventListener('click', completeMirror);

canvas.addEventListener('pointerdown', (event) => {
  if (event.button !== 0) return;
  pointerDownAt = { x: event.clientX, y: event.clientY };
});

window.addEventListener('pointerup', (event) => {
  if (!pointerDownAt || event.button !== 0) {
    pointerDownAt = null;
    return;
  }
  const dx = event.clientX - pointerDownAt.x;
  const dy = event.clientY - pointerDownAt.y;
  pointerDownAt = null;
  if (event.target !== canvas) return;
  if (dx * dx + dy * dy > 25) return;
  selectAtPointer(event);
});

frameButton.addEventListener('click', () => {
  if (frameModel()) showToast('Framed the model.');
});

downloadSceneButton.addEventListener('click', downloadScene);

toggleWireframe.addEventListener('change', applyWireframe);

toggleAutorotate.addEventListener('change', () => {
  controls.autoRotate = toggleAutorotate.checked;
});

toggleGrid.addEventListener('change', () => {
  if (grid) grid.visible = toggleGrid.checked;
});

toggleBounds.addEventListener('change', () => {
  if (boxHelper) boxHelper.visible = toggleBounds.checked;
});

toggleAxes.addEventListener('change', () => {
  axes.visible = toggleAxes.checked;
});

exposure.addEventListener('input', () => {
  const value = Number.parseFloat(exposure.value);
  renderer.toneMappingExposure = value;
  exposureValue.textContent = value.toFixed(2);
});

function refreshOrientation(): void {
  if (!currentRoot) return;
  layout();
}

upAxis.addEventListener('change', refreshOrientation);
toggleFlip.addEventListener('change', refreshOrientation);

let dragDepth = 0;

window.addEventListener('dragenter', (event) => {
  if (!hasFiles(event)) return;
  event.preventDefault();
  dragDepth += 1;
  dropOverlay.classList.add('active');
});

window.addEventListener('dragover', (event) => {
  if (!hasFiles(event)) return;
  event.preventDefault();
  if (event.dataTransfer) event.dataTransfer.dropEffect = 'copy';
});

window.addEventListener('dragleave', (event) => {
  if (!hasFiles(event)) return;
  event.preventDefault();
  dragDepth = Math.max(0, dragDepth - 1);
  if (dragDepth === 0) dropOverlay.classList.remove('active');
});

window.addEventListener('drop', (event) => {
  if (!hasFiles(event)) return;
  event.preventDefault();
  dragDepth = 0;
  dropOverlay.classList.remove('active');

  const file = event.dataTransfer?.files?.[0];
  if (file) void uploadModel(file);
});

window.addEventListener('keydown', (event) => {
  if (event.key === 'Escape' && helpDialog.open) {
    event.preventDefault();
    closeHelp();
    return;
  }
  if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return;
  const target = event.target as HTMLElement | null;
  if (target && ['INPUT', 'SELECT', 'TEXTAREA'].includes(target.tagName)) return;

  if (event.key === '?') {
    event.preventDefault();
    openHelp();
  } else if (event.key.toLowerCase() === 'f') {
    event.preventDefault();
    focusSelectionOrActive();
    if (currentRoot) showToast('Framed the view.');
  } else if (event.key.toLowerCase() === 'w') {
    event.preventDefault();
    toggleWireframe.checked = !toggleWireframe.checked;
    applyWireframe();
  }
});

window.addEventListener('keydown', (event) => {
  if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
  if (event.key.toLowerCase() !== 'z') return;
  const target = event.target as HTMLElement | null;
  if (target && ['INPUT', 'SELECT', 'TEXTAREA'].includes(target.tagName)) return;
  if (transformUndoStack.length === 0) return;
  event.preventDefault();
  undoTransform();
});

/* ------------------------------------------------------------------ */
/* Resize + loop                                                       */
/* ------------------------------------------------------------------ */

function resize(): void {
  camera.aspect = window.innerWidth / window.innerHeight;
  camera.updateProjectionMatrix();
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
  renderer.setSize(window.innerWidth, window.innerHeight, false);
}

window.addEventListener('resize', resize);

updateStage(2, new THREE.Vector3(4, 1.5, 4));
resize();
rebuildParts();
renderHelpContent(helpContent);

async function start(): Promise<void> {
  const requestedModel = new URLSearchParams(window.location.search).get('model');
  if (requestedModel) {
    serverPreview = true;
    await loadModelFromUrl(
      requestedModel,
      requestedModel.split('/').pop() ?? 'model.glb',
    );
    await refreshFromServer(false, false);
  } else {
    await refreshFromServer(true, true);
  }
  connectServerEvents();
}
void start();

// Scratch-only debug handle for camera/view iteration from the console.
Object.assign(window, { carLab: { scene, camera, controls, renderer, modelSlot } });

renderer.setAnimationLoop(() => {
  controls.update();
  renderer.render(scene, camera);
});
