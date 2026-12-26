// SPDX-License-Identifier: MIT
// The simulation's preferences (mitcad#3282, app/COMMANDS.md "The Simulate
// workspace: the GPU" and "Simulate: glyphs as they are made, and what is
// drawn over the results"), settings of this machine on Preferences' Graphics
// page: whether the solver may use the GPU (simulate/gpu, on by default),
// passed on by every solve as solve_simulation_study's `gpu` (the solver
// still keeps small models and the direct solver on the CPU), and how the
// view draws a study's supports and loads (simulate/glyphStyle,
// mitcad#6728): lines, or lit cones and shafts. Plain Qt Core.
#pragma once

#include <QObject>
#include <QString>

namespace mitcad::simulate {

// Whether the solver may use the GPU.
bool gpuAllowed();

// Saves it.
void setGpuAllowed(bool on);

// How a study's supports and loads are drawn (mitcad#6728).
enum class GlyphStyle { Lines, Shaded };

// The id kept in the settings and logged ("lines", "shaded"), and back; any
// other text is Lines.
QString glyphStyleId(GlyphStyle style);
GlyphStyle glyphStyleFromId(const QString& id);

// The choice kept, Lines without one.
GlyphStyle glyphStyle();

// Saves the choice and tells the windows (GlyphStyleNotifier); false when it
// was already so.
bool setGlyphStyle(GlyphStyle style);

// Tells every open window that the choice changed, so that it draws its
// glyphs again.
class GlyphStyleNotifier : public QObject {
  Q_OBJECT

public:
  static GlyphStyleNotifier& instance();

signals:
  void changed();
};

} // namespace mitcad::simulate
