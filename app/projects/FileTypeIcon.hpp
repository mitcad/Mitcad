// SPDX-License-Identifier: MIT
#pragma once

// The system's icon of another file's row in the project lists (mitcad#2204:
// the Projects panel, the Project Browser), asked once per file type and
// kept (mitcad#5372): the system's answer for a file may read the file
// itself (its type by its contents) or the system's icon store, and a
// project of many files asked it for every row each time its rows were
// built, on the UI thread. Files whose icon is their own (programs,
// shortcuts, icon files) and files without a suffix are asked each time.
// UI thread only.

#include <QIcon>

class QFileInfo;

namespace mitcad {

QIcon fileTypeIcon(const QFileInfo& file);

} // namespace mitcad
