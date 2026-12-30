// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QString>

class QBoxLayout;
class QRadioButton;
class QWidget;

namespace mitcad {

// What an import does with a feature that does not rebuild as in the file
// (mitcad#7372): Preserve geometry (the default) puts the body the file
// stores in its place, Preserve parametric history keeps the feature and
// those after it in the timeline to be repaired, so the geometry may be
// incomplete. Asked for each import, not remembered.

// Whether a file's import reads a feature history the choice is about:
// an .f3d or .f3z design, an .ipt or .sldprt part, a FreeCAD document or a
// SolidCraft design. (An .iam assembly's own dialog asks it for its
// components; a .sldasm's parts come in as their bodies.)
bool importAsksHistoryChoice(const QString& path);

// The two choices with a line under each saying what it means, for the
// import dialogs.
struct ImportHistoryChoice {
  QWidget* rows = nullptr;
  QRadioButton* geometry = nullptr;
  QRadioButton* history = nullptr;

  // Preserve parametric history is chosen, and can be.
  bool preservesHistory() const;
};
ImportHistoryChoice addImportHistoryChoice(QWidget* dialog, QBoxLayout* layout);

// File > Open and Import of such a file: true for Preserve parametric
// history, nothing when canceled. With `files` above one, the choice is for
// every file of the import. Logs "Import Design dialog opened: <file>" and
// "Import Design: <file>: Preserve geometry" (Preserve parametric history,
// canceled).
std::optional<bool> askImportHistory(QWidget* parent, const QString& file, int files = 1);

// The choice's name in the log.
QString importHistoryChoiceName(bool preserveHistory);

} // namespace mitcad
