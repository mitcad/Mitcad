// SPDX-License-Identifier: MIT
#pragma once

// A library component's 3D view on its page in MitCad Cloud (mitcad#8141):
// its design as a binary glTF file (web/GltfExport.hpp), in the size that it
// is inserted in by default, with its appearances and only what the design
// shows. The application's dialogs make it of a design file
// (web/WebPage.hpp, writeComponentViewOfFile), mitcad-cli of the design it
// opened.

#include <functional>

#include <QString>
#include <QtGlobal>

#include "web/GltfExport.hpp"

namespace mitcad {

struct Document;

namespace web {

struct ComponentViewOptions {
  // The largest file taken: one that would be larger is meshed again, more
  // coarsely each time.
  qint64 maxBytes = 0;
  // The root node's name and the folder of relative texture paths, as
  // GltfOptions has them.
  QString title;
  QString designFolder;
  // Asked before each try; empty: never cancelled.
  std::function<bool()> cancelled;
};

// The view of `document` (loaded and computed) at `path`. The document is
// changed: it is in its default size afterwards. No file and the reason in
// `error` when that size cannot be made, a body cannot be meshed, there is
// nothing to show, or the coarsest mesh is still too large.
GltfResult writeComponentView(Document& document, const QString& path, const ComponentViewOptions& options);

} // namespace web
} // namespace mitcad
