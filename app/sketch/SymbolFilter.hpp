// SPDX-License-Identifier: MIT
#pragma once

// The Sketch Palette's filter of constraint symbols and projected geometry
// (mitcad#3239, GitHub mitcad/Mitcad#1104): which constraint symbol types
// the overlay draws and lets be picked, and whether the projected points
// and curves are drawn, for the sketch being edited. A display choice
// only: the sketch, its constraints, projections, solve and profiles stay
// as they are. Only the sketch model's data: the app's unit tests take
// this file alone (symbol_filter).

#include <QHash>
#include <QSet>
#include <QString>
#include <QStringList>

namespace mitcad::sketch {

class SketchModel;

// The filter's type of a symbol of type `type` (a constraint's type, or
// "fix" for a fixed point's or curve's symbol): types the palette names
// alike are one ("horizontal_points" is "horizontal", "vertical_points"
// "vertical").
QString symbolFilterType(const QString& type);

// `types` once each, in ascending order of their displayed names
// (`names`: type to name; a type without a name by itself), compared as
// the user's locale sorts text, the type itself breaking a tie.
QStringList sortedSymbolTypes(const QStringList& types, const QHash<QString, QString>& names);

// Whether the point or curve `id` is projected geometry: reference
// geometry, or listed by a projection without the reference flag (as
// SketchModel::convertible tells it, without the offsets' curves).
bool projectedEntity(const SketchModel& model, const QString& id);

class SymbolFilter {
public:
  // Applied (shown as active in the palette) or not.
  bool active() const { return m_active; }
  // Whether a symbol of `type` is drawn: every type while the filter is
  // off; while it is on, every type but those listed and left unchosen
  // when it was applied (a type the sketch gets later is drawn).
  bool shows(const QString& type) const;
  // Whether the projected points and curves are drawn.
  bool showsProjected() const { return !m_active || m_projected; }
  // The last applied choices, offered again when the filter is opened
  // (also while it is off, until the sketch edit ends): whether `type` is
  // chosen, and the Projected geometry choice. Everything is chosen until
  // the first apply.
  bool chosen(const QString& type) const;
  bool projectedChosen() const { return m_projected; }
  // Applies the choices: of the `listed` types those in `shown` are
  // drawn, the others not; `projected`: the projected geometry is drawn.
  void apply(const QStringList& listed, const QStringList& shown, bool projected);
  // Off, its choices kept for the next apply.
  void clear() { m_active = false; }
  // The types it leaves out while on, sorted (for the log).
  QStringList hiddenTypes() const;
  // Whether both draw the same (the overlay's kept layouts, mitcad#6625).
  bool operator==(const SymbolFilter& other) const {
    return m_active == other.m_active && m_projected == other.m_projected && m_hidden == other.m_hidden;
  }
  bool operator!=(const SymbolFilter& other) const { return !(*this == other); }

private:
  bool m_active = false;
  QSet<QString> m_hidden; // filter types
  bool m_projected = true;
};

} // namespace mitcad::sketch
