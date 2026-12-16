// SPDX-License-Identifier: MIT
// The Sketch Palette's filter of constraint symbols and projected geometry
// (mitcad#3239, GitHub mitcad/Mitcad#1104). Only the sketch model's data:
// the app's unit tests take this file alone.
#include "SymbolFilter.hpp"

#include <algorithm>

#include "SketchModel.hpp"

namespace mitcad::sketch {

QString symbolFilterType(const QString& type) {
  if (type == QStringLiteral("horizontal_points")) {
    return QStringLiteral("horizontal");
  }
  if (type == QStringLiteral("vertical_points")) {
    return QStringLiteral("vertical");
  }
  return type;
}

QStringList sortedSymbolTypes(const QStringList& types, const QHash<QString, QString>& names) {
  QStringList sorted;
  for (const QString& type : types) {
    if (!type.isEmpty() && !sorted.contains(type)) {
      sorted.append(type);
    }
  }
  const auto name = [&names](const QString& type) { return names.value(type, type); };
  std::sort(sorted.begin(), sorted.end(), [&name](const QString& a, const QString& b) {
    const int order = QString::localeAwareCompare(name(a), name(b));
    return order != 0 ? order < 0 : a < b;
  });
  return sorted;
}

bool projectedEntity(const SketchModel& model, const QString& id) {
  if (id.isEmpty()) {
    return false;
  }
  for (const ProjectionData& projection : model.projections) {
    if (projection.entities.contains(id)) {
      return true;
    }
  }
  // By the model's index (mitcad#4966): asked for each entity the view
  // draws.
  if (const PointData* p = model.point(id)) {
    return p->reference;
  }
  if (const CurveData* c = model.curve(id)) {
    return c->reference;
  }
  return false;
}

bool SymbolFilter::shows(const QString& type) const {
  return !m_active || !m_hidden.contains(symbolFilterType(type));
}

bool SymbolFilter::chosen(const QString& type) const { return !m_hidden.contains(symbolFilterType(type)); }

void SymbolFilter::apply(const QStringList& listed, const QStringList& shown, bool projected) {
  QSet<QString> chosen;
  for (const QString& type : shown) {
    chosen.insert(symbolFilterType(type));
  }
  // Only the listed types the user left unchosen are left out: a type the
  // sketch gets later is drawn.
  m_hidden.clear();
  for (const QString& type : listed) {
    const QString key = symbolFilterType(type);
    if (!chosen.contains(key)) {
      m_hidden.insert(key);
    }
  }
  m_projected = projected;
  m_active = true;
}

QStringList SymbolFilter::hiddenTypes() const {
  QStringList types(m_hidden.cbegin(), m_hidden.cend());
  types.sort();
  return types;
}

} // namespace mitcad::sketch
