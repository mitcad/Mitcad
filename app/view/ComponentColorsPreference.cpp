// SPDX-License-Identifier: MIT
#include "view/ComponentColorsPreference.hpp"

#include <cstddef>

#include <QLatin1String>
#include <QSettings>
#include <QStringList>

namespace mitcad {

namespace {

constexpr const char* kPaletteKey = "appearance/componentPalette";
constexpr const char* kCustomKey = "appearance/componentCustomColors";

bool sameColors(const std::vector<QColor>& a, const std::vector<QColor>& b) {
  if (a.size() != b.size()) {
    return false;
  }
  for (std::size_t i = 0; i < a.size(); ++i) {
    if (a[i].rgb() != b[i].rgb()) {
      return false;
    }
  }
  return true;
}

// Eight opaque colours: `given`'s valid ones, Default's for the rest.
std::vector<QColor> completed(const std::vector<QColor>& given) {
  std::vector<QColor> colors = ComponentColorsChoice::defaultCustomComponentColors();
  for (std::size_t i = 0; i < colors.size() && i < given.size(); ++i) {
    if (given[i].isValid()) {
      colors[i] = QColor(given[i].rgb());
    }
  }
  return colors;
}

QString colorList(const std::vector<QColor>& colors) {
  QStringList names;
  for (const QColor& color : colors) {
    names << color.name();
  }
  return names.join(QStringLiteral(", "));
}

} // namespace

std::vector<QColor> ComponentColorsChoice::defaultCustomComponentColors() {
  std::vector<QColor> colors;
  for (int i = 0; i < kComponentPaletteSize; ++i) {
    colors.push_back(componentPaletteColor(ComponentPalette::Default, i, false));
  }
  return colors;
}

bool ComponentColorsChoice::operator==(const ComponentColorsChoice& other) const {
  return palette == other.palette && sameColors(completed(custom), completed(other.custom));
}

QString ComponentColorsChoice::describe() const {
  if (palette != ComponentPalette::Custom) {
    return componentPaletteId(palette);
  }
  return QStringLiteral("custom %1").arg(colorList(completed(custom)));
}

ComponentColorsChoice savedComponentColors() {
  const QSettings settings;
  ComponentColorsChoice choice;
  choice.palette = componentPaletteFromId(settings.value(QLatin1String(kPaletteKey)).toString());
  std::vector<QColor> custom;
  const QStringList names =
      settings.value(QLatin1String(kCustomKey)).toString().split(QLatin1Char(','), Qt::SkipEmptyParts);
  for (const QString& name : names) {
    custom.push_back(QColor(name.trimmed())); // an invalid one is Default's
  }
  choice.custom = completed(custom);
  return choice;
}

bool saveComponentColors(const ComponentColorsChoice& choice) {
  const ComponentColorsChoice chosen{choice.palette, completed(choice.custom)};
  const ComponentPalette before = componentPalette();
  const std::vector<QColor> beforeCustom = customComponentColors();
  const bool savedSame = savedComponentColors() == chosen && QSettings().contains(QLatin1String(kPaletteKey));
  if (!savedSame) {
    QSettings settings;
    settings.setValue(QLatin1String(kPaletteKey), componentPaletteId(chosen.palette));
    QStringList names;
    for (const QColor& color : chosen.custom) {
      names << color.name();
    }
    settings.setValue(QLatin1String(kCustomKey), names.join(QLatin1Char(',')));
  }
  setComponentPalette(chosen.palette, chosen.custom);
  // What the components show changed: the palette, or Custom's colours
  // while Custom is in effect.
  const bool shown = before != chosen.palette ||
                     (chosen.palette == ComponentPalette::Custom && !sameColors(beforeCustom, chosen.custom));
  if (shown) {
    emit ComponentColorsNotifier::instance().changed();
  }
  return !savedSame || shown;
}

void applySavedComponentColors() {
  const ComponentColorsChoice choice = savedComponentColors();
  setComponentPalette(choice.palette, choice.custom);
}

ComponentColorsNotifier& ComponentColorsNotifier::instance() {
  static ComponentColorsNotifier notifier;
  return notifier;
}

} // namespace mitcad
