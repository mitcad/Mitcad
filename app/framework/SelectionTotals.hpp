// SPDX-License-Identifier: MIT
#pragma once

// The selection card's totals, Mass and Material (mitcad#4624, cloud report
// #1821): what the card adds up of the selected items outside a command,
// and a body's or a component's Mass and Material lines. Plain Qt Core:
// the card (MainWindow::updateIdleCard) asks the model and gives the
// values here; the texts are rich text as the card's other lines
// ("Total length: <b>5736 mm</b>").
//
// Each kind of pick adds to a scope of its own, so that different things
// never become one number: edges and sketch curves (lengths), faces and
// profiles (areas) and bodies with components (areas, volumes, masses).
// A total shows for two or more picks of its scope, over every pick of the
// selection (not only the card's first eight); a scope with picks of
// another scope of the same quantity says which it adds ("Total area of
// faces", "Total area of bodies"). Bodies and components add their placed
// bodies, each placement once: a body picked with its component, or two
// components that share a placement, count it once. A pick that could not
// be measured, a body without a volume or a body without a mass makes its
// total unavailable, never a total of the rest.

#include <functional>
#include <optional>

#include <QHash>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QVector>

#include "LengthUnits.hpp"
#include "SelectionCardFields.hpp"

namespace mitcad {

// A body at one placement: its values from the model's `measure` or
// `properties` query (mm³, mm², kg).
struct PlacedBodyValues {
  std::optional<double> volume;
  std::optional<double> area;
  // None without a material (the properties query's `no_material`) or a
  // mass the model could not give.
  std::optional<double> mass;
  bool noMaterial = false;
  // The material as the interface names it; empty with noMaterial.
  QString material;
};

// A body's or a component's Mass and Material lines for its own block on
// the card: the mass of its placed bodies together (unavailable when one
// has none: "Mass: unavailable (no material)"), and their material ("Mixed"
// for several, "none" when none is set). `massText` writes a mass in kg as
// the design shows masses. Empty for a pick that places no body.
QStringList placedMassMaterialLines(const QVector<PlacedBodyValues>& placed, bool mass, bool material,
                                    const std::function<QString(double)>& massText);

class SelectionTotals {
public:
  enum class Scope { Edges, Curves, Faces, Profiles };

  // A pick's length or area; none when it could not be measured.
  void addLength(Scope scope, std::optional<double> millimetres);
  void addArea(Scope scope, std::optional<double> squareMillimetres);
  // A body or component pick: the bodies it places, by a key of the body
  // and its placement ("uid@O1/O4"); none when they could not be read.
  void addBodies(const std::optional<QVector<QPair<QString, PlacedBodyValues>>>& placed);

  // How many picks a scope has; bodyPicks the bodies and components.
  int picks(Scope scope) const;
  int bodyPicks() const { return m_bodyPicks; }

  // The total lines that `fields` show (none without fields.totals): Total
  // length, area, volume and mass in the design's length unit `unit` and
  // its display; `massText` as placedMassMaterialLines'.
  QStringList lines(const SelectionCardFields& fields, const QString& unit, LengthDisplay display,
                    const std::function<QString(double)>& massText) const;

private:
  struct Sum {
    int picks = 0;
    double value = 0.0;
    bool unavailable = false;
  };
  static constexpr int kScopes = 4;
  Sum m_length[kScopes];
  Sum m_area[kScopes];
  int m_bodyPicks = 0;
  bool m_bodiesUnavailable = false;
  QStringList m_placedOrder;
  QHash<QString, PlacedBodyValues> m_placed;
};

} // namespace mitcad
