// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>

#include <QHash>
#include <QString>
#include <QVector>

#include "MissingLinks.hpp"

class QWidget;

namespace mitcad {

// What Resolve Missing Links decided (mitcad#7826).
struct MissingLinksChoice {
  // The files given to the linked components, by their uids.
  QHash<QString, QString> files;
  // The project's other designs that link the same files get them too.
  bool project = false;
};

// The Resolve Missing Links dialog (mitcad#7826): a row per linked component
// whose file is not there (its name, the file, where it is expected, the
// designs that link it, what is decided), each with Locate… (a file chosen,
// which may have another name; the rows of the same missing file without a
// file yet take it too); Search a Folder… looks for every row without a file
// by name in a folder and its subfolders. Repair goes on with the rows that
// have a file; none: cancelled. `design`: the open design's name; `refusal`:
// why a component cannot take a file, empty when it can; `inProject`: offers
// to repair the project's other designs.
std::optional<MissingLinksChoice>
askMissingLinks(QWidget* parent, const QString& design, const QVector<MissingLink>& links, bool inProject,
                const std::function<QString(const QString& component, const QString& file)>& refusal);

} // namespace mitcad
