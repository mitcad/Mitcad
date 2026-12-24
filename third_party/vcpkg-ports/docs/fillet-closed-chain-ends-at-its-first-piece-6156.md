<!-- SPDX-License-Identifier: MIT -->
# A closed chain's last walk ends at its first piece: 6156

mitcad#6156, follow-up of mitcad#6132 (MitCad Cloud report #2360). Back to
the [port's README](../README.md).

## Overview

- **6156** gives the guide that closes a closed chain of roundings or bevels
  the chain's first analytic piece as the one after it, so that the walk
  along it ends where it reaches that piece, as between any other two. Before,
  the last piece went on to the end of its guide and left a strip 0.002 mm
  wide where the chain comes back to its start.

## The case

A pocket 70 x 70 at its floor, its walls leaning by 10 degrees, its corners
rounded with 10, the floor's tangent chain of eight edges rounded with 5. On
the four straight edges the rounding is a cylinder (an analytic piece); round
the corners, between the floor and a slanted cylinder, it is walked along a
guide from the one cylinder's end to the next one's start.

The walk's trace (patch 2141) shows each of the four walks end 0.0026 of its
guide before the guide's end, with both contacts on the next cylinder's first
points: there the contact on the corner leaves its face. That is more than
ten times the walk's tolerance (0.001), at which a walk counts as having come
to its guide's end. `ChFi3d_ReachedAnalyticPiece` ends the walk all the same,
since its contacts are where the piece after the guide starts.

It asks the guide for that piece. `PerformSetOfKPart` gave each guide the
pieces before and after it, but not the one that closes the chain: it is
made after the loop over the edges, from the last piece round to the first,
and only its start and its end were set. On it the walk went on over the last
0.0026: a ninth face 0.002 wide and 6.98 long on the wall where the chain
starts, its two long edges on one line, its two short ones each from a vertex
back to the same vertex and within its tolerance. The section itself always
landed on the first piece; nothing was off by 0.002 but the guide's
parameter.

## 6156-chfi3d-closed-chain-s-last-walk-ends-at-its-first-piece

[The patch](../opencascade/6156-chfi3d-closed-chain-s-last-walk-ends-at-its-first-piece.patch).

- `ChFi3d_Builder::PerformSetOfKPart`: the closing guide's next piece is the
  chain's first one (`SeqSurf.First()`), where the chain has an analytic
  piece and no standing ball's piece comes between them (then that is the
  next one, as before). It is set once the guides' curves are made, so that
  the closing guide keeps its curve: `ChFi3d_UnfoldGuide` (1440) takes only
  guides with a piece at both ends, and set before it, it redrew the closing
  guide over a rib's tip (the lab case of 4255, its tip's ball then 2.8e-5
  off instead of 5e-6).
- `RemoveSD`, which takes the pieces of an earlier walk between a guide's two
  pieces out of the stripe before it is walked again: on the closing guide
  the next piece stands in the stripe's sequence at the same place as the
  one before or earlier, and the pieces between them are those after the one
  before and those before the next one. It looked for the next piece only
  after the one before.
- No tolerance is added or changed. A chain without an analytic piece (one
  periodic guide), open chains and the guides inside a closed chain are
  computed as before.

Bodies that were stored with such a strip keep it; 6132 is what lets their
walls be cut.

## Reports and tests

- `geometry.port.6156` (OCCT alone), the numbers and the OCCT lab's runs:
  [opencascade-patch-tests.md, section 6156](opencascade-patch-tests.md#6156).
- The reporter's design: `cli.fillet_closed_chain_start_reported`.
