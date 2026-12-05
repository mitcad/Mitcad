// SPDX-License-Identifier: MIT
#pragma once

// Export Drawing Pack (mitcad#3493, app/COMMANDS.md "Export Drawing Pack"):
// the deliverables of several designs of a project written into one folder
// in one run. What the application (files/MainWindowDrawingPack.cpp) and
// `mitcad-cli pack` share with the bridge: a design read without a window,
// as its saved file or a saved version, and computed; what it offers a
// pack (the model's pack_items); the files' names (pack_file_names); the
// items written by their single exports' commands (export_pack_items).
// Qt Core and Gui (the view's colours of the 3MF parts); the files and the
// items chosen are DrawingPackItems.hpp.

#include <QJsonObject>
#include <QString>
#include <QVector>

#include "DrawingPackItems.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"

namespace mitcad::pack {

// Reads the design `path` (in the project `root`) as its saved file, or as
// it was in `version`, without a window, and computes it as opening it
// does: a saved file's linked components follow their files, a version
// keeps the bodies saved with it. `control`, when given, takes the
// computation's progress and cancel request. Throws what reading throws.
rust::Box<Document> readDesign(const QString& root, const QString& path, const QString& version,
                               const JobControl* control);

// What the computed design offers a pack (pack_items), named after its
// file.
QJsonObject survey(const Document& document, const QString& path);

// The bodies' colours a 3MF file gives its parts, the view's (the bodies'
// appearances), as File › Export… writes them.
QJsonObject viewColors(const Document& document);

// The names of `outputs` (pack_file_names) with the prefix and the stamp
// (empty: none), against the files already in `folder`: each output's
// name, conflict and whether it is written. Returns the number of taken
// names without a choice.
int nameOutputs(QVector<Output>& outputs, const QString& prefix, const QString& stamp, const QString& folder);

// Writes the outputs of one design that are to be written (`write`, not
// written yet) into `folder` (export_pack_items), each taking its state and
// error; one not to be written is Skipped. A file that is there is written
// over only when the output's resolution is `replace`. Returns the number
// written.
int writeOutputs(Document& document, QVector<Output*>& outputs, const QString& folder, const Options& options);

} // namespace mitcad::pack
