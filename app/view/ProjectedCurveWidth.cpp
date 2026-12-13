// SPDX-License-Identifier: MIT
#include "view/ProjectedCurveWidth.hpp"

#include <QSettings>

namespace mitcad {
namespace {

constexpr const char* kWidthKey = "sketch/projectedLineWidth";

// The application's choice as read or last saved (savedProjectedLineWidth).
std::optional<ProjectedLineWidth>& cachedWidth() {
  static std::optional<ProjectedLineWidth> width;
  return width;
}

} // namespace

QString projectedLineWidthId(ProjectedLineWidth width) {
  switch (width) {
  case ProjectedLineWidth::Normal:
    return QStringLiteral("normal");
  case ProjectedLineWidth::Thick:
    return QStringLiteral("thick");
  case ProjectedLineWidth::Thin:
    break;
  }
  return QStringLiteral("thin");
}

std::optional<ProjectedLineWidth> projectedLineWidthFromId(const QString& id) {
  for (const ProjectedLineWidth width :
       {ProjectedLineWidth::Thin, ProjectedLineWidth::Normal, ProjectedLineWidth::Thick}) {
    if (id == projectedLineWidthId(width)) {
      return width;
    }
  }
  return std::nullopt;
}

double projectedCurveWidth(ProjectedLineWidth width) {
  switch (width) {
  case ProjectedLineWidth::Normal:
    return 3.0;
  case ProjectedLineWidth::Thick:
    return 4.0;
  case ProjectedLineWidth::Thin:
    break;
  }
  return 2.0;
}

ProjectedLineWidth loadProjectedLineWidth(const QSettings& settings) {
  return projectedLineWidthFromId(settings.value(QLatin1String(kWidthKey)).toString())
      .value_or(ProjectedLineWidth::Thin);
}

void storeProjectedLineWidth(QSettings& settings, ProjectedLineWidth width) {
  settings.setValue(QLatin1String(kWidthKey), projectedLineWidthId(width));
}

ProjectedLineWidth savedProjectedLineWidth() {
  std::optional<ProjectedLineWidth>& cached = cachedWidth();
  if (!cached) {
    cached = loadProjectedLineWidth(QSettings());
  }
  return *cached;
}

bool saveProjectedLineWidth(ProjectedLineWidth width) {
  if (savedProjectedLineWidth() == width) {
    return false;
  }
  {
    QSettings settings;
    storeProjectedLineWidth(settings, width);
  }
  cachedWidth() = width;
  emit ProjectedCurveWidthNotifier::instance().changed();
  return true;
}

ProjectedCurveWidthNotifier& ProjectedCurveWidthNotifier::instance() {
  static ProjectedCurveWidthNotifier notifier;
  return notifier;
}

} // namespace mitcad
