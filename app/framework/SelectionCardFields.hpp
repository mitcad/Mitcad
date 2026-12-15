// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Display › Selection card (mitcad#4624, cloud report #1821):
// which lines the selection card shows of the selected items outside a
// command. Component and Body (the owner lines of a face, edge, vertex or
// body), Area and Volume (of faces, profiles and bodies) and the totals of
// several compatible picks are shown by default, as the card showed them
// before (the totals are new); Mass and Material of bodies and components
// are opt-in. Kept in the application's settings under
// `view/selectionCard/` (one bool per line, no key is the default) and
// applied at once: saveSelectionCardFields tells SelectionCardFieldsNotifier,
// which every window's card follows in every layout. Plain Qt Core.

#include <QObject>
#include <QString>
#include <QStringList>

namespace mitcad {

struct SelectionCardFields {
  bool component = true;
  bool body = true;
  bool area = true;
  bool volume = true;
  bool mass = false;
  bool material = false;
  // Total length, area, volume and mass of two or more compatible picks.
  bool totals = true;

  bool operator==(const SelectionCardFields& other) const {
    return component == other.component && body == other.body && area == other.area &&
           volume == other.volume && mass == other.mass && material == other.material && totals == other.totals;
  }
  bool operator!=(const SelectionCardFields& other) const { return !(*this == other); }
  // For the log: the shown lines' ids, "component body area volume totals"
  // ("none" when every line is hidden).
  QString describe() const;
};

// The settings group (`view/selectionCard/`) and its keys, in the order of
// the fields above.
QString selectionCardFieldsGroup();
QStringList selectionCardFieldKeys();
// The saved choice; the defaults for the keys not saved.
SelectionCardFields savedSelectionCardFields();
// Saves it at once and tells SelectionCardFieldsNotifier; false when it was
// already so.
bool saveSelectionCardFields(const SelectionCardFields& fields);

// Tells every window's selection card that the choice changed
// (saveSelectionCardFields, from Preferences, Restore Defaults or an import
// of the settings).
class SelectionCardFieldsNotifier : public QObject {
  Q_OBJECT

public:
  static SelectionCardFieldsNotifier& instance();

signals:
  void selectionCardFieldsChanged();
};

} // namespace mitcad
