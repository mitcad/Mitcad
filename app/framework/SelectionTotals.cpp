// SPDX-License-Identifier: MIT
#include "SelectionTotals.hpp"

#include <algorithm>
#include <cmath>

#include <QCoreApplication>

#include "Selection.hpp"

namespace mitcad {

namespace {

QString valueLine(const QString& label, const QString& value) {
  return QStringLiteral("%1: <b>%2</b>").arg(label.toHtmlEscaped(), value);
}

QString nameLine(const QString& label, const QString& name) {
  return QStringLiteral("%1: %2").arg(label.toHtmlEscaped(), name.toHtmlEscaped());
}

// "Total mass: unavailable (a body has no material)": never a total of
// the rest, never zero.
QString unavailableLine(const QString& label, const QString& why = QString()) {
  if (why.isEmpty()) {
    return QCoreApplication::translate("Selection", "%1: unavailable").arg(label.toHtmlEscaped());
  }
  return QCoreApplication::translate("Selection", "%1: unavailable (%2)")
      .arg(label.toHtmlEscaped(), why.toHtmlEscaped());
}

bool usable(std::optional<double> value) { return value.has_value() && std::isfinite(*value); }

} // namespace

QStringList placedMassMaterialLines(const QVector<PlacedBodyValues>& placed, bool mass, bool material,
                                    const std::function<QString(double)>& massText) {
  QStringList lines;
  if (placed.isEmpty()) {
    return lines;
  }
  if (mass) {
    const QString label = QCoreApplication::translate("Selection", "Mass");
    double kilograms = 0.0;
    bool missing = false;
    bool noMaterial = false;
    for (const PlacedBodyValues& body : placed) {
      noMaterial = noMaterial || body.noMaterial;
      if (usable(body.mass)) {
        kilograms += *body.mass;
      } else {
        missing = true;
      }
    }
    if (noMaterial) {
      const QString why = placed.size() == 1 ? QCoreApplication::translate("Selection", "no material")
                                             : QCoreApplication::translate("Selection", "a body has no material");
      lines << unavailableLine(label, why);
    } else if (missing) {
      lines << unavailableLine(label);
    } else {
      lines << valueLine(label, massText(kilograms).toHtmlEscaped());
    }
  }
  if (material) {
    // The materials of its bodies at their placements; an empty name for a
    // body without one.
    QStringList materials;
    for (const PlacedBodyValues& body : placed) {
      const QString name = body.noMaterial ? QString() : body.material;
      if (!materials.contains(name)) {
        materials << name;
      }
    }
    const QString label = QCoreApplication::translate("Selection", "Material");
    if (materials.size() > 1) {
      lines << nameLine(label, QCoreApplication::translate("Selection", "Mixed"));
    } else if (materials.first().isEmpty()) {
      lines << nameLine(label, QCoreApplication::translate("Selection", "none"));
    } else {
      lines << nameLine(label, materials.first());
    }
  }
  return lines;
}

void SelectionTotals::addLength(Scope scope, std::optional<double> millimetres) {
  Sum& sum = m_length[static_cast<int>(scope)];
  ++sum.picks;
  if (usable(millimetres)) {
    sum.value += *millimetres;
  } else {
    sum.unavailable = true;
  }
}

void SelectionTotals::addArea(Scope scope, std::optional<double> squareMillimetres) {
  Sum& sum = m_area[static_cast<int>(scope)];
  ++sum.picks;
  if (usable(squareMillimetres)) {
    sum.value += *squareMillimetres;
  } else {
    sum.unavailable = true;
  }
}

void SelectionTotals::addBodies(const std::optional<QVector<QPair<QString, PlacedBodyValues>>>& placed) {
  ++m_bodyPicks;
  if (!placed) {
    m_bodiesUnavailable = true;
    return;
  }
  for (const QPair<QString, PlacedBodyValues>& body : *placed) {
    if (!m_placed.contains(body.first)) {
      m_placed.insert(body.first, body.second);
      m_placedOrder << body.first;
    }
  }
}

int SelectionTotals::picks(Scope scope) const {
  const int index = static_cast<int>(scope);
  return std::max(m_length[index].picks, m_area[index].picks);
}

QStringList SelectionTotals::lines(const SelectionCardFields& fields, const QString& unit, LengthDisplay display,
                                   const std::function<QString(double)>& massText) const {
  QStringList lines;
  if (!fields.totals) {
    return lines;
  }
  const auto add = [&](const QString& label, const Sum& sum, int power) {
    if (sum.picks < 2) {
      return;
    }
    lines << (sum.unavailable ? unavailableLine(label)
                              : valueLine(label, selectionQuantityText(sum.value, power, unit, display)));
  };
  // Lengths: edges and sketch curves, each on its own.
  const QString totalLength = QCoreApplication::translate("Selection", "Total length");
  const Sum& edges = m_length[static_cast<int>(Scope::Edges)];
  const Sum& curves = m_length[static_cast<int>(Scope::Curves)];
  const bool bothLengths = edges.picks > 0 && curves.picks > 0;
  add(bothLengths ? QCoreApplication::translate("Selection", "Total length of edges") : totalLength, edges, 1);
  add(bothLengths ? QCoreApplication::translate("Selection", "Total length of curves") : totalLength, curves, 1);
  // The bodies' and components' placed bodies, each placement once.
  Sum bodyArea;
  Sum bodyVolume;
  bool massMissing = false;
  bool noMaterial = false;
  double mass = 0.0;
  bodyArea.picks = bodyVolume.picks = m_bodyPicks;
  bodyArea.unavailable = bodyVolume.unavailable = m_bodiesUnavailable;
  for (const QString& key : m_placedOrder) {
    const PlacedBodyValues body = m_placed.value(key);
    if (usable(body.area)) {
      bodyArea.value += *body.area;
    } else {
      bodyArea.unavailable = true;
    }
    if (usable(body.volume)) {
      bodyVolume.value += *body.volume;
    } else {
      bodyVolume.unavailable = true;
    }
    noMaterial = noMaterial || body.noMaterial;
    if (usable(body.mass)) {
      mass += *body.mass;
    } else {
      massMissing = true;
    }
  }
  // No placed body at all (empty components): nothing to add up.
  const bool bodies = m_bodyPicks >= 2 && (m_bodiesUnavailable || !m_placedOrder.isEmpty());
  if (fields.area) {
    const QString totalArea = QCoreApplication::translate("Selection", "Total area");
    const Sum& faces = m_area[static_cast<int>(Scope::Faces)];
    const Sum& profiles = m_area[static_cast<int>(Scope::Profiles)];
    const int areaScopes = (faces.picks > 0 ? 1 : 0) + (profiles.picks > 0 ? 1 : 0) + (m_bodyPicks > 0 ? 1 : 0);
    const bool qualified = areaScopes > 1;
    add(qualified ? QCoreApplication::translate("Selection", "Total area of faces") : totalArea, faces, 2);
    add(qualified ? QCoreApplication::translate("Selection", "Total area of profiles") : totalArea, profiles, 2);
    if (bodies) {
      add(qualified ? QCoreApplication::translate("Selection", "Total area of bodies") : totalArea, bodyArea, 2);
    }
  }
  if (fields.volume && bodies) {
    add(QCoreApplication::translate("Selection", "Total volume"), bodyVolume, 3);
  }
  if (fields.mass && bodies) {
    const QString label = QCoreApplication::translate("Selection", "Total mass");
    if (noMaterial && !m_bodiesUnavailable) {
      lines << unavailableLine(label, QCoreApplication::translate("Selection", "a body has no material"));
    } else if (m_bodiesUnavailable || massMissing) {
      lines << unavailableLine(label);
    } else {
      lines << valueLine(label, massText(mass).toHtmlEscaped());
    }
  }
  return lines;
}

} // namespace mitcad
