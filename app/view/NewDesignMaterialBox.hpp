// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Design › Default material (mitcad#6570, app/COMMANDS.md
// "Default material for new designs"): the material new designs start with,
// picked in a searchable picker as the Material tool's: the built-in
// materials, Steel first, then My library's, each with its swatch.

#include <QString>
#include <QVector>

#include "../framework/PickerComboBox.hpp"
#include "../print/PrintLibrary.hpp"

class QWidget;

namespace mitcad {

// The materials the box lists of `items` (by place, queryPlaceItems): the
// built-in ones, Steel first, then My library's; no hidden one but `saved`,
// and none of a project or a design.
QVector<LibraryItem> newDesignMaterials(const QVector<LibraryItem>& items, const QString& saved);

// The box (`newDesignMaterial`), its data the setting's keys. The libraries
// are read off the UI thread (readAhead): until they came it lists the
// saved material alone. A saved material that is not among them is given
// up (newDesignMaterialKey), and the box shows Steel. Logged "Preferences:
// default material lists 40 materials, Shop PLA chosen".
class NewDesignMaterialBox final : public PickerComboBox {
public:
  explicit NewDesignMaterialBox(QWidget* parent = nullptr);

  // The key chosen now.
  QString chosen() const { return currentData().toString(); }
  // Shows `key` as the setting has it now, which is no choice made here.
  void showSaved(const QString& key);

private:
  void list(const QVector<LibraryItem>& items);
};

} // namespace mitcad
