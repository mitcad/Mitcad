// SPDX-License-Identifier: MIT
#pragma once

// Simulate's tool as solids (simulation S4a, docs/cam.md "Simulation
// playback"): the `cam_tool_bodies` query's body of an operation's tool
// turned into lit triangle meshes in the tool's own frame. A milling tool's
// revolved outline (the flutes and the shank apart), its holder of the
// holder library above its stick-out or else the machine's spindle nose;
// a turning tool's insert and holder outlines given depth (the insert's
// thickness, the holder's size). The frame: the tip (the controlled point)
// at the origin and the setup's work axes, so the view only moves it to
// the tip. Plain Qt Core and arithmetic: no view, no model.

#include <array>
#include <vector>

#include <QJsonObject>
#include <QString>

namespace mitcad::cam {

// A part of the tool drawn in its own colour.
struct SolidPart {
  enum class Kind {
    Flutes,      // a milling tool's cutting end, up to the flute length
    Shank,       // above it: the neck and the shank
    Holder,      // its holder of the holder library
    Spindle,     // the machine's spindle nose, without a library holder
    Insert,      // a lathe tool's insert
    LatheHolder, // a lathe tool's holder or boring bar
    Table,       // the machine's table (FX1, cam::TableSolid)
    Fixture,     // what holds the stock (FX2, cam::fixturesSolid)
  };
  Kind kind = Kind::Flutes;
  std::vector<float> points;  // x, y, z per vertex
  std::vector<float> normals; // x, y, z per vertex
  std::vector<int> triangles; // three vertices each, from 0

  int vertices() const { return static_cast<int>(points.size() / 3); }
  int triangleCount() const { return static_cast<int>(triangles.size() / 3); }
  bool empty() const { return triangles.empty(); }
};

struct ToolSolid {
  std::vector<SolidPart> parts;
  // The body's kind ("mill", "turn") and the holder's name or "spindle
  // nose", for the log.
  QString kind;
  QString holder;

  bool empty() const { return parts.empty(); }
  int triangleCount() const;
  // "CAM tool solid: Pocket 1: mill, flutes, shank, holder (BT40-ER32-70),
  // 768 triangles", "CAM tool solid: Pocket 1: none": the log line.
  QString log(const QString& operation) const;
};

// The solid of a `cam_tool_bodies` body (empty when it has none, e.g. a
// grooving tool's null). Without `holder` the holder (or spindle nose)
// is left out: a milling tool's cutter alone, a lathe tool's insert alone.
// `segments` steps round a revolved outline.
ToolSolid toolSolid(const QJsonObject& body, bool holder, int segments = 32);

// A revolved outline (`[r, h]` points, r from the axis, h up it) as a lit
// surface about the Z axis, `base` added to h.
SolidPart revolvedPart(const std::vector<std::array<double, 2>>& profile, double base, int segments);

// A polygon of `[x, z]` points (closed, either way round) as a slab from
// y = -depth / 2 to depth / 2: its two faces and its sides.
SolidPart extrudedPart(const std::vector<std::array<double, 2>>& polygon, double depth);

// A holder of the user's own's picture (TL6b): `mesh`'s `vertices` (x, y,
// h flat, h up from the nose's face) and `triangles` (indices flat), its
// nose's face at height `base`; empty when it cannot be read.
SolidPart meshPart(const QJsonObject& mesh, double base);

} // namespace mitcad::cam
