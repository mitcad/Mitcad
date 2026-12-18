// SPDX-License-Identifier: MIT
#pragma once

// View › Quick Snapshot (mitcad#5432, GitHub mitcad/Mitcad#1728;
// ViewController::quickSnapshot in view/ViewSnapshot.cpp): the view as it
// is, at its own size, saved without a dialog as the next numbered file in
// the design's folder. Here its choices: the file format of Preferences ›
// General › Quick Snapshot format, and the file's name. Qt Core only (the
// unit test numbered_file_name reads it).

#include <QSettings>
#include <QString>

namespace mitcad {

// The saved format: "png" (the default) or "jpeg"; anything else is PNG.
QString quickSnapshotFormat(QSettings& settings);
QString quickSnapshotFormat();
void setQuickSnapshotFormat(QSettings& settings, const QString& format);
void setQuickSnapshotFormat(const QString& format);

// The file name extension of a format: "jpg" for JPEG, else "png".
QString quickSnapshotExtension(const QString& format);

// The next file in `folder`: `<name>_001.<extension>`, `<name>_002…`, one
// more than the highest number there (nextNumberedFile), never a file that
// is there; `<name>` the design's name, "Snapshot" for an unnamed design.
QString quickSnapshotPath(const QString& folder, const QString& designName, const QString& format);

} // namespace mitcad
