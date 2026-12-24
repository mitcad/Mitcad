<!-- SPDX-License-Identifier: MIT -->
# Versions of the pneumatic cylinder library

The version of the next build is `library_version` in `designs.json`; its
section here is the text of the published version's notes.

## 0.1.2

- Every body has a physical material with its density, Young's modulus
  and Poisson's ratio: the barrels of the ISO 15552 and ISO 21287
  cylinders and the rear clevis are aluminum, the rods, the ISO 6432
  barrel and nut and the other mountings steel or stainless steel. Before,
  the bodies had only a look, so the aluminum parts weighed and simulated
  as steel.
- The ISO 6432 barrel looks like stainless steel and the rear clevis like
  aluminum, as their materials. A look or a material set by hand on an
  inserted cylinder stays when its link is updated.
- The foot and the flange have hole frames at their mounting holes, so
  that Mount Component puts them on a profile without the setup step.
- Names, options, rows, dimensions, frames and joints are unchanged.

## 0.1.1

- The interface dimensions checked against the standards, and the turning
  frames (`clevis`, `pin`, `eye`) along their pins.

## 0.1.0

- The first version.
