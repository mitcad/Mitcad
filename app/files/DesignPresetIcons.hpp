// SPDX-License-Identifier: MIT
#pragma once

// A design's preset as the design lists (the Projects panel, File › Open
// from Project…) and the Browser's Root row show it (mitcad#3547): the
// preset's id as the core reads it from the design (`DesignPreset::id`,
// `of_layout`: "hybrid", "assembly", "part", "drawing"; "" for a custom layout or a
// design that could not be read), its icon's key and its name. Header only,
// so that the panels and their unit tests need no source of its own.

#include <QObject>
#include <QString>

namespace mitcad {

// The icon's key: design-hybrid, design-assembly, design-component; the
// plain design page (design) for a custom layout or an unread design.
inline QString designPresetIcon(const QString& id) {
  if (id == QLatin1String("hybrid")) {
    return QStringLiteral("design-hybrid");
  }
  if (id == QLatin1String("assembly")) {
    return QStringLiteral("design-assembly");
  }
  if (id == QLatin1String("part")) {
    return QStringLiteral("design-component");
  }
  // Drawing Only (mitcad#5815): the drawing's page.
  if (id == QLatin1String("drawing")) {
    return QStringLiteral("drawing");
  }
  return QStringLiteral("design");
}

// Its name, the icon's accessible text and the tooltip's words: Hybrid
// design, Assembly design, Component design, Custom design; "Design" for a
// design whose file could not be read (`readable` false).
inline QString designPresetName(const QString& id, bool readable = true) {
  if (id == QLatin1String("hybrid")) {
    return QObject::tr("Hybrid design");
  }
  if (id == QLatin1String("assembly")) {
    return QObject::tr("Assembly design");
  }
  if (id == QLatin1String("part")) {
    return QObject::tr("Component design");
  }
  if (id == QLatin1String("drawing")) {
    return QObject::tr("Drawing Only design");
  }
  return readable ? QObject::tr("Custom design") : QObject::tr("Design");
}

} // namespace mitcad
