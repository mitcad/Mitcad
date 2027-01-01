// SPDX-License-Identifier: MIT
// A simulation study's glyphs in the view (mitcad#1335 section 14,
// mitcad#3881; app/COMMANDS.md "The Simulate workspace"): the simulation_glyphs
// query's answer read (each support's, load's and contact side's places,
// the supports' symbols and the loads' arrows), and the lines that draw
// them: an arrow's shaft and its head (two heads for a moment, an arrow
// turning about its axis for a rotation, mitcad#6149), a support's
// cone standing on the surface (a fixed one with a bar across its base),
// and a pressure's hatching, parallel lines across its faces. Plain Qt
// Core; the overlay that draws them is view/SimulationGlyphsOverlay.cpp.
#pragma once

#include <array>
#include <vector>

#include <QJsonObject>
#include <QString>

namespace mitcad::simulate {

using Point3 = std::array<float, 3>;

struct StudyGlyph {
  // A member is a beam's or a shell's body (mitcad#4809): its segments
  // are the beam's line or the shell's outline on its mid-surface.
  enum class Kind { Support, Load, Contact, Member };
  Kind kind = Kind::Support;
  QString name;
  QString type; // fixed, pressure, bonded, beam, shell, ...
  int side = 0; // a contact's side, 0 or 1
  std::vector<float> triangles; // nine numbers each
  std::vector<float> segments;  // six numbers each
  std::vector<float> points;    // three numbers each
  struct Anchor {
    Point3 at{};
    Point3 normal{};
  };
  std::vector<Anchor> anchors;
  struct Arrow {
    Point3 at{}; // the tip, on the body
    Point3 direction{};
    float length = 0.0f;
    bool twin = false; // a moment's two heads
  };
  std::vector<Arrow> arrows;
  bool hatched = false; // a pressure's faces, a load's area (mitcad#6151)
  // Drawn at the tail of its first arrow (an airflow's "Air 10 m/s",
  // mitcad#6076); empty: none.
  QString caption;
};

struct GlyphSet {
  QString study;
  std::vector<StudyGlyph> glyphs;
  // The symbols' size when it is not by the places (0: by them): a moving
  // shape's symbols keep theirs (mitcad#6728).
  float size = 0.0f;

  bool empty() const { return glyphs.empty(); }
  // The answer of `simulation_glyphs`; a glyph whose arrays do not come
  // in whole triangles, segments or points is left out.
  static GlyphSet of(const QJsonObject& answer);
  // "Simulation glyphs: Simulation1 1 support(s), 2 load(s), 0 contact
  // side(s); 2 symbols, 4 arrows, 1 hatched face triangle(s)",
  // "Simulation glyphs: none": the log line the UI tests read; a study
  // with beams or shells adds ", 1 member(s)".
  QString log() const;
  // The size of a support's symbol and of a hatch's spacing: a
  // fortieth of the box around every place of the glyphs, or `size`.
  float symbolSize() const;
  // The same glyphs with each place `share` of the way from its place in
  // `rest` to its own (mitcad#6728: a shape in motion); as they are when
  // `rest` has not the same ones.
  GlyphSet between(const GlyphSet& rest, float share) const;
};

// What the window wants drawn (mitcad#8221): the `simulation_glyphs` query,
// whether the glyphs go over results or a mesh, and the name of the open
// panel's support or load, empty without one.
struct GlyphsWanted {
  QJsonObject request;
  bool over = false;
  QString draft;
};

// The lines that draw the glyphs, six numbers per segment: the supports'
// symbols, and the loads' arrows with the pressures' and areas' hatching, a
// point mass' mark and its lines to the faces that carry it.
struct GlyphLines {
  std::vector<float> support;
  std::vector<float> load;
};
// `shaded`: only what the solids below do not draw, a pressure's hatching and
// a point mass' lines to its faces.
GlyphLines glyphLines(const GlyphSet& set, bool shaded = false);

// The glyphs as lit solids (mitcad#6728, Preferences' Simulation Glyphs:
// Shaded): cones, shafts and bars as triangles, three points of three
// numbers each, with a normal per point.
struct GlyphSolid {
  std::vector<float> points;
  std::vector<float> normals;
};
struct GlyphSolids {
  GlyphSolid support;
  GlyphSolid load;
};
GlyphSolids glyphSolids(const GlyphSet& set);

} // namespace mitcad::simulate
