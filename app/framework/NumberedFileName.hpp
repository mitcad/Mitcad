// SPDX-License-Identifier: MIT
#pragma once

// Numbered image files (mitcad#5432, GitHub mitcad/Mitcad#1728): Quick
// Snapshot writes `<design>_001.png`, `<design>_002.png`, … into the
// design's folder without a question, and the Render workspace's Save…
// of a render of the view as it is proposes `<design>-001.png`, … so that
// no name has to be typed and no file is replaced. Qt Core only (the unit
// test numbered_file_name reads it).

#include <QString>

namespace mitcad {

// The next file of the series `<base><separator><number>.<extension>` in
// `folder`: its number one more than the highest one a file of the series
// there has (1 when there is none), written with three digits at least
// (`Snapshot_001.png`, …, `Snapshot_1000.png`). The extension is compared
// without regard to case; a file of another extension or base is not of the
// series. The path is in `folder` (a file name only when `folder` is empty).
QString nextNumberedFile(const QString& folder, const QString& base, const QString& separator,
                         const QString& extension);

} // namespace mitcad
