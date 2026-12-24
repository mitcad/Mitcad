// SPDX-License-Identifier: MIT
#pragma once

// My Part Numbers (mitcad#6168; docs/libraries.md, "The user's own part
// numbers"; app/COMMANDS.md, "My Part Numbers"): the group of Preferences ›
// Suppliers with the suppliers of the user's own list and how many numbers
// each has, and Import…, Export… and Remove. The list, the reading of a CSV
// file and the matching of its rows are the model's (the library commands
// my_part_numbers, import_my_part_numbers and remove_my_part_numbers); here
// they are only asked for and shown.
//
// Import… reads a file, shows how many of its rows are new, changed, the
// same and not matched, with the rows not matched and why, and saves only
// on Import. The list changes at once, not when Preferences is accepted.
//
// Logged for the UI tests: "My Part Numbers: Screw Shop 2" (";"-separated;
// "none") when the group shows the list, "My Part Numbers import read: 2
// new, 0 changed, 0 the same, 1 not matched", "My Part Numbers row not
// matched: line 4, <designation>: <reason>", "My Part Numbers imported: 2
// new, 0 changed", "My Part Numbers exported: <path>" and "My Part Numbers
// removed: Screw Shop, 2".

#include <QByteArray>
#include <QDialog>
#include <QGroupBox>
#include <QJsonObject>
#include <QList>
#include <QString>

class QPushButton;
class QTableWidget;

namespace mitcad {

// A supplier of the list: its id in the Supplier filters, its name and how
// many numbers it has.
struct OwnPartSupplier {
  QString id;
  QString name;
  int count = 0;
};

// The suppliers of the user's list, by name; none when it is empty or
// cannot be read.
QList<OwnPartSupplier> ownPartSuppliers();

// A text file's text: by its byte order mark, else UTF-8, else the
// system's encoding. False when it is no text in any of them.
bool readTableText(const QByteArray& bytes, QString& text);

// What an import would do, from the answer of `import_my_part_numbers`
// with `check`: the counts and the rows not matched with why.
class PartNumberImportDialog : public QDialog {
  Q_OBJECT

public:
  explicit PartNumberImportDialog(const QJsonObject& check, QWidget* parent = nullptr);
};

class MyPartNumbersBox : public QGroupBox {
  Q_OBJECT

public:
  explicit MyPartNumbersBox(QWidget* parent = nullptr);

signals:
  // The list was imported into or a supplier removed from it.
  void listChanged();

private:
  // Reads the list and shows its suppliers.
  void load();
  void importList();
  void exportList();
  void removeSupplier();
  void updateButtons();

  QTableWidget* m_suppliers = nullptr;
  QPushButton* m_import = nullptr;
  QPushButton* m_export = nullptr;
  QPushButton* m_remove = nullptr;
};

} // namespace mitcad
