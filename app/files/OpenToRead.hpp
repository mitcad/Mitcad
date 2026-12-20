// SPDX-License-Identifier: MIT
#pragma once

// A file opened to read that another program may still rename over or
// remove (mitcad#5170): the design's file compared before Save
// (DiskChange.hpp) and the owner file beside it (DesignOwner.hpp), which
// mitcad-cli reads too before it replaces a design (mitcad#5703). Qt Core
// only.

class QFile;

namespace mitcad {

// Opens the file to read. On Windows it can be renamed over or removed
// meanwhile, as everywhere else: a reading does not stop another save.
bool openToRead(QFile& file);

} // namespace mitcad
