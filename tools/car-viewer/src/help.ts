export interface HelpEntry {
  term: string;
  text: string;
}

export interface HelpSection {
  id: string;
  title: string;
  intro?: string;
  entries: HelpEntry[];
}

export const HELP_SECTIONS: HelpSection[] = [
  {
    id: 'model',
    title: 'Model',
    intro: 'Load and orient the source model, then inspect its stats.',
    entries: [
      {
        term: 'Load GLB',
        text: 'Load a .glb or .gltf file, or drop one on the window. Each upload becomes a new server version.',
      },
      { term: 'Frame', text: 'Fit the whole model in view. Keyboard: F.' },
      {
        term: 'Download GLB',
        text: 'Download the complete current scene, including hidden parts, as one GLB file. This does not change the loaded model or version.',
      },
      {
        term: 'Model details',
        text: 'File size, mesh, triangle and material counts, plus real-world length × width × height.',
      },
      {
        term: 'Up axis',
        text: 'Match the source file: Y up for glTF, Z up for Blender.',
      },
      {
        term: 'Flip 180°',
        text: 'Rotate the imported model half a turn when it faces the wrong way.',
      },
      {
        term: 'Stats',
        text: 'Ground contact is snapped to Y = 0 and all dimensions are reported in metres.',
      },
    ],
  },
  {
    id: 'select',
    title: 'Select',
    intro: 'Pick faces, edges or vertices, then act on the selection.',
    entries: [
      { term: 'Face / Edge / Vert', text: 'Choose the selection granularity.' },
      {
        term: 'Click toggles selection',
        text: 'When on, clicking a selected element deselects it; when off, a click replaces the selection.',
      },
      {
        term: 'Shift add · Alt remove',
        text: 'Shift-click adds to the selection, Alt-click removes. Ctrl/Cmd also adds.',
      },
      { term: 'All faces', text: 'Select every face on the active part (up to 20,000).' },
      { term: 'Clear', text: 'Drop the current selection.' },
      {
        term: 'Undercarriage',
        text: 'Select the lower, downward-facing body faces on both sides.',
      },
      {
        term: 'Separate',
        text: 'Split the selected faces into a new part; you choose its name.',
      },
      {
        term: 'Send to agent',
        text: 'Upload the current selection as JSON for the agent to inspect.',
      },
      {
        term: 'Delete selected',
        text: 'Remove the selected faces from their mesh. In vertex mode it removes every face touching a selected vertex, leaving a hole. Save a scene version to keep it.',
      },
      {
        term: 'Fill selected hole',
        text: 'Fill only the open boundary loop containing the selected edge or vertex on the active part. Select an edge or vertex on the boundary first; it makes no change if the selection is not on an open boundary.',
      },
      {
        term: 'Bridge edge',
        text: 'Select exactly two vertices that lie on open boundary edges of the active part to draw a temporary bridge between them. A hole crossing the centerline shows as an open half-hole on Body_+X or Body_-X; bridging its two boundary vertices closes it into a fillable loop. Then select a boundary edge on the hole side and click Fill selected hole. The bridge is only a guide: it is not saved as mesh geometry and is removed when the fill succeeds. Mirror the filled half to the other side when done.',
      },
      {
        term: 'Knife edge',
        text: 'Cut the surface faces traversed by the line between exactly two selected vertices on the active part. The guide is removed after the cut, the selection is cleared, and the resulting cut faces stay selectable for Delete selected.',
      },
    ],
  },
  {
    id: 'parts',
    title: 'Parts',
    intro: 'Transform, organise and edit the individual parts of the model.',
    entries: [
      {
        term: 'Select / Move / Rotate / Scale',
        text: 'Switch transform mode. Move with selected vertices on the active part moves only those vertices; otherwise Move, Rotate and Scale attach a gizmo to the active part.',
      },
      {
        term: 'Snap',
        text: 'Snap moves to 1 cm, rotations to 15° and scale to 5%.',
      },
      {
        term: 'Local space',
        text: 'Transform along the part’s own axes instead of world axes.',
      },
      {
        term: 'Undo transform',
        text: 'Revert the last move, rotation or scale. Keyboard: Ctrl/Cmd+Z.',
      },
      { term: 'Focus', text: 'Frame the active part in view.' },
      {
        term: 'Solo / Show all',
        text: 'Solo shows only the active part; Show all restores every part.',
      },
      {
        term: 'Save scene version',
        text: 'Export all parts, including hidden ones, as a new server version.',
      },
      {
        term: 'Part row',
        text: 'Click the name to activate the part; the checkbox toggles its visibility.',
      },
      {
        term: 'Colour / Flat',
        text: 'Pick a colour, or replace the part’s textures with a flat colour material.',
      },
      {
        term: 'Export / Del',
        text: 'Download the part as GLB, or delete it from the scene.',
      },
      {
        term: 'Move selected',
        text: 'Move the selected faces into the chosen target part (Advanced).',
      },
      {
        term: 'Edit side',
        text: 'Choose the +X or -X half used by Work on half and Complete mirror.',
      },
      {
        term: 'Work on half',
        text: 'Hide the opposite side and split spanning parts so you edit one half.',
      },
      {
        term: 'Complete mirror',
        text: 'Replace the opposite side with a mirrored copy of the edited half.',
      },
      {
        term: 'Separate wheels',
        text: 'Detect the four wheels and split them into their own parts.',
      },
      {
        term: 'Fill holes',
        text: 'Triangulate open boundary loops on the active part.',
      },
      {
        term: 'Remove center caps',
        text: 'Delete only the flat triangles lying on the centerline (x = 0) from visible Body_+X/Body_-X parts, leaving the halves open at the seam. Uses a tight ~0.1 mm world-space tolerance and refuses to remove a part entirely.',
      },
      {
        term: 'Use as wheel master',
        text: 'Replace the other wheel parts with the active wheel’s geometry.',
      },
    ],
  },
  {
    id: 'versions',
    title: 'Versions',
    intro: 'Every upload and saved scene is kept server-side and can be restored.',
    entries: [
      { term: 'Undo', text: 'Step back to the previous server version.' },
      { term: 'Refresh', text: 'Reload the version list and the current model from the server.' },
      {
        term: 'Version list',
        text: 'Click any version to make it current; the highlighted row is the loaded version.',
      },
      {
        term: 'GLB download',
        text: 'Download a single version as GLB without switching to it. The current version and model stay unchanged.',
      },
      {
        term: 'Prompt workflow',
        text: 'Request changes in chat; each processed result appears here as a new version.',
      },
      {
        term: 'Current selection',
        text: 'The version marked “current” is what the viewer loads and what Send to agent references.',
      },
    ],
  },
  {
    id: 'view',
    title: 'View',
    intro: 'Display options that do not change the model.',
    entries: [
      {
        term: 'Show solid',
        text: 'Show or hide the solid model geometry. Turning it off leaves the wireframe overlay visible on its own.',
      },
      {
        term: 'Wireframe overlay',
        text: 'Draw every triangle edge of the visible parts over the model, including while the solid is hidden. Keyboard: W.',
      },
      {
        term: 'Front surface only',
        text: 'When on (default), the wireframe overlay is depth-tested against the solid so only front-facing, visible edges show. Turn it off for an X-ray overlay that draws every edge through the model.',
      },
      { term: 'Auto-rotate', text: 'Slowly orbit the camera around the model.' },
      { term: 'Ground grid', text: 'Show the ground grid; it scales with the model.' },
      { term: 'Bounding box', text: 'Show the model’s world-space bounds.' },
      { term: 'Axes', text: 'Show X (red), Y (green) and Z (blue) axes.' },
      { term: 'Exposure', text: 'Adjust tone-mapping exposure from 0.3 to 2.0.' },
    ],
  },
  {
    id: 'shortcuts',
    title: 'Shortcuts',
    intro: 'Keyboard and pointer shortcuts.',
    entries: [
      { term: 'F', text: 'Frame the selection, the active part, or the whole model.' },
      { term: 'W', text: 'Toggle the wireframe overlay.' },
      { term: 'Ctrl / Cmd + Z', text: 'Undo the last part transform.' },
      { term: 'Orbit', text: 'Drag with the left mouse button.' },
      { term: 'Zoom', text: 'Scroll the wheel; zoom follows the cursor.' },
      { term: 'Pan', text: 'Drag with the right mouse button.' },
      { term: '?', text: 'Open this help.' },
      { term: 'Esc', text: 'Close this help.' },
    ],
  },
];

export function renderHelpContent(root: HTMLElement): void {
  root.replaceChildren();

  for (const section of HELP_SECTIONS) {
    const block = document.createElement('section');
    block.className = 'help-section';
    block.id = `help-${section.id}`;

    const heading = document.createElement('h3');
    heading.textContent = section.title;
    block.append(heading);

    if (section.intro) {
      const intro = document.createElement('p');
      intro.className = 'help-intro';
      intro.textContent = section.intro;
      block.append(intro);
    }

    const list = document.createElement('dl');
    list.className = 'help-list';
    for (const entry of section.entries) {
      const row = document.createElement('div');
      row.className = 'help-row';

      const term = document.createElement('dt');
      term.textContent = entry.term;

      const text = document.createElement('dd');
      text.textContent = entry.text;

      row.append(term, text);
      list.append(row);
    }

    block.append(list);
    root.append(block);
  }
}
