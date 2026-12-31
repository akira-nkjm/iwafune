import type { commonJa } from "./ja";

export const commonEn: typeof commonJa = {
  common: {
    resizeTree: "Resize tree column",
    expandAll: "Expand all",
    collapseAll: "Collapse all",
    sortColumn: "Sort ascending, descending, then original order",
    working: {
      elapsed: (seconds: number) => `${seconds} s`,
      computing: (name: string) => `Computing ${name}`,
      layingOutDiagram: "Laying out the system diagram",
      drawing3d: "Preparing the 3D view",
    },
    loading: "Loading…",
    cancel: "Cancel",
    apply: "Apply",
    applying: "Applying…",
    add: "Add",
    remove: "Delete",
    change: "Change",
    close: "Close",
    notifications: "Notifications",
    closeNotification: "Close notification",
    undo: "Undo",
    redo: "Redo",
    undoTitle: "Undo the last edit (⌘Z / Ctrl+Z)",
    redoTitle: "Redo the edit you undid (⇧⌘Z / Ctrl+Y)",
    save: "Save",
    saving: "Saving…",
    discard: "Discard",
    all: "All",
    retry: "Retry",
    withNote: (main: string, note: string) => `${main} (${note})`,
    ok: "OK",
    noData: "No data",
    cannotLoadDesign: (msg: string) => `Cannot load the design: ${msg}`,
    language: "Language",
    appearance: "Appearance",
    themeSystem: "Follow the OS",
    themeLight: "Light",
    themeDark: "Dark",
    viewHelp: {
      label: "Controls help",
      title: "View controls",
      zoom: "Zoom",
      pan: "Pan",
      rotate: "Rotate",
      fit: "Fit all",
      zoomDiagramHow: "Trackpad: pinch. Mouse: Ctrl / ⌘ + wheel. Zooms about the pointer.",
      zoom3dHow:
        "Trackpad: pinch. Mouse: wheel (Ctrl / ⌘ + wheel also works). Zooms about the pointer.",
      panDiagramHow:
        "Trackpad: two-finger scroll. Mouse: wheel for up and down, Shift + wheel for left and right. Middle-button drag, or left-drag on empty background, also works.",
      panPlaneHow:
        "Drag. Trackpad: two-finger scroll. Mouse: wheel for up and down, Shift + wheel for left and right.",
      pan3dHow:
        "Trackpad: two-finger scroll. Mouse: middle- or right-button drag, or Shift + left drag.",
      rotateHow:
        "One-finger drag, or left-button drag. Rolls about any axis (upside down too). Click a face, edge or corner of the cube at the bottom right to look from that direction with no tilt.",
      rotateAxesHow:
        "One-finger drag, or left-button drag. Rolls about any axis (upside down too). Click the end of an axis at the bottom right to look from that side with no tilt.",
      fitDiagramHow: "The fit button at the bottom left, or the 0 key.",
      fitPlaneHow: "The home button at the top right.",
      fit3dHow: "The home button at the top right (also resets the direction).",
    },
  },
};
