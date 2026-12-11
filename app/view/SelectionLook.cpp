// SPDX-License-Identifier: MIT
#include "view/SelectionLook.hpp"

#include <QSettings>

#include "framework/Theme.hpp"

namespace mitcad {
namespace {

constexpr const char* kColorKey = "view/selectionColor";
constexpr const char* kWidthKey = "view/selectedLineWidth";
constexpr const char* kHoverKey = "view/hoverColor";
constexpr const char* kFaceKey = "view/selectedFaceColor"; // mitcad#4295

// The application's choice as read or last saved (savedSelectionLook).
std::optional<SelectionLook>& cachedLook() {
  static std::optional<SelectionLook> look;
  return look;
}

// The hover's colour as read or last saved (savedHoverColor).
std::optional<QColor>& cachedHover() {
  static std::optional<QColor> hover;
  return hover;
}

} // namespace

QColor defaultSelectionColor() { return viewColor(ColorRole::Select, false); }

QString selectedLineWidthId(SelectedLineWidth width) {
  switch (width) {
  case SelectedLineWidth::Thin:
    return QStringLiteral("thin");
  case SelectedLineWidth::Thick:
    return QStringLiteral("thick");
  case SelectedLineWidth::Normal:
    break;
  }
  return QStringLiteral("normal");
}

std::optional<SelectedLineWidth> selectedLineWidthFromId(const QString& id) {
  for (const SelectedLineWidth width : {SelectedLineWidth::Thin, SelectedLineWidth::Normal, SelectedLineWidth::Thick}) {
    if (id == selectedLineWidthId(width)) {
      return width;
    }
  }
  return std::nullopt;
}

double selectedEdgeWidth(SelectedLineWidth width) {
  switch (width) {
  case SelectedLineWidth::Thin:
    return 3.0;
  case SelectedLineWidth::Thick:
    return 6.0;
  case SelectedLineWidth::Normal:
    break;
  }
  return 4.0;
}

double selectedBoundaryWidth(SelectedLineWidth width) {
  switch (width) {
  case SelectedLineWidth::Thin:
    return 2.0;
  case SelectedLineWidth::Thick:
    return 4.0;
  case SelectedLineWidth::Normal:
    break;
  }
  return 3.0;
}

SelectionLook SelectionLook::load(const QSettings& settings) {
  SelectionLook look;
  const QColor color(settings.value(QLatin1String(kColorKey)).toString());
  if (color.isValid()) {
    look.color = QColor(color.rgb()); // opaque
  }
  look.width = selectedLineWidthFromId(settings.value(QLatin1String(kWidthKey)).toString())
                   .value_or(SelectedLineWidth::Normal);
  const QColor faces(settings.value(QLatin1String(kFaceKey)).toString());
  if (faces.isValid()) {
    look.faceColor = QColor(faces.rgb()); // opaque
  }
  return look;
}

void SelectionLook::save(QSettings& settings) const {
  settings.setValue(QLatin1String(kColorKey), color.name());
  settings.setValue(QLatin1String(kWidthKey), selectedLineWidthId(width));
  if (faceColor && faceColor->isValid()) {
    settings.setValue(QLatin1String(kFaceKey), QColor(faceColor->rgb()).name());
  } else {
    settings.remove(QLatin1String(kFaceKey)); // follows Selection color
  }
}

QString SelectionLook::describe() const {
  return QStringLiteral("color %1, line width %2").arg(color.name(), selectedLineWidthId(width));
}

QString SelectionLook::describeFaces() const {
  return faceColor ? QStringLiteral("faces %1").arg(QColor(faceColor->rgb()).name())
                   : QStringLiteral("faces = selection");
}

SelectionLook savedSelectionLook() {
  std::optional<SelectionLook>& cached = cachedLook();
  if (!cached) {
    cached = SelectionLook::load(QSettings());
  }
  return *cached;
}

bool saveSelectionLook(const SelectionLook& look) {
  if (savedSelectionLook() == look) {
    return false;
  }
  {
    QSettings settings;
    look.save(settings);
  }
  cachedLook() = look;
  emit SelectionLookNotifier::instance().changed();
  return true;
}

QColor selectionColor() { return savedSelectionLook().color; }

QColor selectedFaceColor() { return savedSelectionLook().faceFill(); }

QColor defaultHoverColor() { return viewColor(ColorRole::Hover, false); }

QColor loadHoverColor(const QSettings& settings) {
  const QColor color(settings.value(QLatin1String(kHoverKey)).toString());
  return color.isValid() ? QColor(color.rgb()) : defaultHoverColor(); // opaque
}

void storeHoverColor(QSettings& settings, const QColor& color) {
  settings.setValue(QLatin1String(kHoverKey), QColor(color.rgb()).name());
}

QColor savedHoverColor() {
  std::optional<QColor>& cached = cachedHover();
  if (!cached) {
    cached = loadHoverColor(QSettings());
  }
  return *cached;
}

bool saveHoverColor(const QColor& color) {
  const QColor opaque(color.rgb());
  if (!opaque.isValid() || savedHoverColor().rgb() == opaque.rgb()) {
    return false;
  }
  {
    QSettings settings;
    storeHoverColor(settings, opaque);
  }
  cachedHover() = opaque;
  emit SelectionLookNotifier::instance().changed();
  return true;
}

QColor hoverColor() { return savedHoverColor(); }

SelectionLookNotifier& SelectionLookNotifier::instance() {
  static SelectionLookNotifier notifier;
  return notifier;
}

} // namespace mitcad
