// SPDX-License-Identifier: MIT
// Modal and buckling results in the Simulate workspace (mitcad#3276, app/COMMANDS.md
// "The Simulate workspace"): a mode's label as the Results panel's Mode choice
// shows it (its frequency or load multiplier, rigid and reversed marked),
// and a mode shape's animation: the results mesh moved back and forth
// between its undeformed and its deformed places. Plain Qt Core; the window
// drives the animation with a timer and shows each frame through the
// results overlay.
#pragma once

#include "SimulationResults.hpp"

#include <vector>

#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad::simulate {

// "Mode 1: 52.2 Hz", "Mode 1: 0 Hz, rigid" (modal); "Mode 1: ×2.7",
// "Mode 1: ×-2.7, reversed" (buckling): one of the `modes` the results
// queries answer with, a frequency kept with its unit on one line
// (withUnit). Empty for an entry without a name.
QString modeLabel(const QJsonObject& mode);

// What a buckling study's multipliers do not say themselves, a line each,
// from the results' answer: when every one is of the loads reversed, how
// far the loads were followed; that they are upper bounds. Empty for the
// others.
QStringList bucklingLines(const QJsonObject& results);

// A mode shape shown moving: the same mesh at rest (scale 0) and deformed
// (at the scale shown), mixed by the phase.
class ModeAnimation {
public:
  ModeAnimation() = default;
  // Empty unless both meshes are of the same triangles and vertices.
  // `swing`: a mode shape, moved to both sides; else a static deformed
  // shape (mitcad#3352), moved from rest to its deformed places and back.
  ModeAnimation(const ResultsMesh& rest, const ResultsMesh& deformed, bool swing = true);
  // A swing whose places each have a phase of their own (a vibration
  // study's, mitcad#6852): `motion` is that of simulation_field's answer,
  // the drawn points at rest and both parts of their swing. The points at a
  // phase φ are those at rest plus the scale shown times
  // (re cos φ − im sin φ). Empty unless it is of `shown`'s vertices.
  static ModeAnimation phased(const QJsonObject& motion, const ResultsMesh& shown);

  // The same places with values that swing (mitcad#7998: a sound pressure):
  // at a phase φ size · (re cos φ − im sin φ) for each vertex. Empty unless
  // there is one of each for `shown`'s vertices.
  static ModeAnimation pulsed(const std::vector<float>& re, const std::vector<float>& im, double size,
                              const ResultsMesh& shown);

  bool empty() const { return m_deformed.empty(); }
  // Whether it moves to both sides.
  bool swings() const { return m_swing; }
  // The mesh at `phase` (0 to 1 a full swing): its points at rest plus
  // sin(2π phase) times the displacement shown, or (1 - cos(2π phase)) / 2
  // times it when it does not swing; a phased swing by its two parts.
  // Values and legend are those of the deformed mesh.
  ResultsMesh frame(double phase) const;
  // "Simulation animation: Bracket Mode 1, 480 vertices": the log line the
  // UI tests read.
  QString log() const;

private:
  std::vector<float> m_rest;
  GlyphSet m_restGlyphs; // the supports and loads at rest (mitcad#6728)
  ResultsMesh m_deformed;
  bool m_swing = true;
  // A phased swing's two parts, x, y, z per vertex; empty: none.
  std::vector<float> m_re;
  std::vector<float> m_im;
  // Swinging values' two parts, one per vertex; empty: none.
  std::vector<float> m_valueRe;
  std::vector<float> m_valueIm;
};

} // namespace mitcad::simulate
