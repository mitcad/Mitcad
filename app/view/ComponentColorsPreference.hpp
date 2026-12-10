// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Display › Component colors (mitcad#3134, GitHub
// mitcad/Mitcad#1072 and #263; app/COMMANDS.md "Component color palettes"):
// the palette every place that shows a component's colour takes (the
// Browser's bars, the timeline's bands, the History list, the timeline's
// search, View › Component Colors and the section caps; framework/Theme.hpp,
// ComponentPalette): Default, Deuteranopia, Protanopia, Tritanopia,
// Monochrome or Custom, eight colours of the user's, or None (mitcad#4122:
// no colours in the Browser, the timeline, the History list and the
// timeline's search; Default's in View › Component Colors and the section
// caps; a colour stored with a component stays in the design). Kept in the
// application's settings ("appearance/componentPalette": the palette's id;
// "appearance/componentCustomColors": Custom's eight "#rrggbb", comma
// separated), so that Custom keeps its colours across starts and while
// another palette is chosen. A change goes to every open window at once
// (ComponentColorsNotifier::changed).

#include <vector>

#include <QColor>
#include <QObject>
#include <QString>

#include "../framework/Theme.hpp"

namespace mitcad {

struct ComponentColorsChoice {
  ComponentPalette palette = ComponentPalette::Default;
  // Custom's eight colours, opaque: Default's where none was chosen.
  std::vector<QColor> custom = defaultCustomComponentColors();

  // The Default palette's eight colours, where Custom starts.
  static std::vector<QColor> defaultCustomComponentColors();

  bool operator==(const ComponentColorsChoice& other) const;
  bool operator!=(const ComponentColorsChoice& other) const { return !(*this == other); }
  // "deuteranopia", or "custom #e0892a, #3aa35b, ...", for the log.
  QString describe() const;
};

// The settings' choice, read anew each time (Import Settings writes them).
ComponentColorsChoice savedComponentColors();
// Saves the choice, puts it in effect (setComponentPalette) and tells
// ComponentColorsNotifier when what the components show changed (the
// palette, or Custom's colours while Custom is chosen); false when it was
// already so.
bool saveComponentColors(const ComponentColorsChoice& choice);
// At the start, before any window: the saved choice in effect, no signal.
void applySavedComponentColors();

// Tells the windows that the component palette in effect changed
// (saveComponentColors): the Browser, the timeline, the History list, the
// search results, Component Colors and the section caps follow.
class ComponentColorsNotifier : public QObject {
  Q_OBJECT

public:
  static ComponentColorsNotifier& instance();

signals:
  void changed();
};

} // namespace mitcad
