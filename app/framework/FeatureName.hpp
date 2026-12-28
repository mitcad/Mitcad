// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QString>

namespace mitcad {

// The name of the feature a command's panel makes or edits, or of the open
// sketch, as its title row's field shows it (mitcad#6699, GitHub
// mitcad/Mitcad#1925): the session's or the window's state, which every
// frontend's field only shows.
struct FeatureName {
  // Whether there is a feature to name: not in Measure, an inspection or a
  // command that makes several features.
  bool shown = false;
  // No single feature to name as the inputs are now (a second row in Points
  // from Coordinates), in a panel that names one otherwise: the field keeps
  // its place, empty and disabled, so that the rows under it do not move.
  bool several = false;
  // The field names a sketch: its tooltip says so.
  bool sketch = false;
  // What it names, in the interface's language ("Extrude", "Sketch"), for
  // the field's accessible name.
  QString kind;
  // The feature is in the design already (an edit, an open sketch).
  bool existing = false;
  // Its name without anything typed: the one it has, or the default one a
  // new feature gets.
  QString name;
  // What an empty field gives; empty while it is not known (a command whose
  // picks decide what it makes).
  QString defaultName;
  // What was typed into the field; none while it was not touched.
  std::optional<QString> typed;

  QString text() const { return typed.value_or(name); }

  // The name OK (Finish Sketch) has to give; empty: none, the feature keeps
  // its own or gets the default one by itself. Spaces around it go, as
  // spaces alone are no name.
  QString toGive() const {
    if (!shown || !typed) {
      return QString();
    }
    const QString given = typed->trimmed();
    const QString wanted = given.isEmpty() ? (existing ? defaultName : QString()) : given;
    return wanted == name ? QString() : wanted;
  }
};

} // namespace mitcad
