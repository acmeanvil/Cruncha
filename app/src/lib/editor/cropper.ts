// SPDX-License-Identifier: GPL-3.0-or-later
// Cropper.js 2 (MIT, fengyuanchen/cropperjs; ADR-0031 §5): its web components, registered once.
// Only the selection is used as a crop tool; the image under it is fixed (no zoom or pan), so a
// selection maps to the image's pixels by scale alone.
import {
  CropperCanvas, CropperCrosshair, CropperGrid, CropperHandle, CropperImage, CropperSelection, CropperShade,
} from "cropperjs";

let defined = false;

/** Register `<cropper-canvas>`, `<cropper-image>`, `<cropper-selection>` and the rest. */
export function defineCropper() {
  if (defined || typeof customElements === "undefined") return;
  defined = true;
  for (const E of [CropperCanvas, CropperImage, CropperShade, CropperHandle, CropperSelection, CropperGrid, CropperCrosshair]) {
    E.$define();
  }
}

/** What the crop dialog uses of `<cropper-selection>`. */
export type SelectionElement = HTMLElement & {
  aspectRatio: number;
  $change(x: number, y: number, width?: number, height?: number, aspectRatio?: number, force?: boolean): unknown;
};
