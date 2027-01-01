// SPDX-License-Identifier: MIT
#pragma once

// A design as one self-contained web page (mitcad#423): the web viewer
// (app/web/viewer, its libraries in third_party/three) with the design's
// bodies as a binary glTF file and its data inlined, so that the file
// opens from the disk in any browser without a server or the internet
// (browsers block module scripts and fetch() from file://). File › Export
// › Web page writes one; a project's web/ folder holds one per design.
//
// The page is the viewer's template.html with its three placeholders
// replaced: <!--MITCAD:IMPORTMAP--> by an import map whose modules
// (modules.txt: "<specifier> <path>" a line, the path relative to the
// repository) are data: URLs, <!--MITCAD:VIEWER--> by viewer.js as a
// module script, <!--MITCAD:DATA--> by the design's data as
// <script id="mitcad-data" type="application/json">, and {{TITLE}} by the
// title, HTML-escaped. The viewer's files are Qt resources under
// :/web-viewer/<repository path> (app/CMakeLists.txt).
//
// The data (format 1): {"format": 1, "title", "units" (mm, cm, m, in or
// ft), "unit_scale" (metres per model unit), "up" ([0, 0, 1]), "glb" (the
// bodies' glTF file, base64, in model units: web/WebGlb.hpp), "tree" (the
// components with the glb's nodes, pageTree), "views" (the named views:
// "name", "eye", "target", "up", "orthographic", "height"; model units),
// "home" ("eye", "target", "up": the named view Home, else the design
// seen from the front, right and above), "created" (UTC, ISO 8601),
// "generator" ("MitCad <version>")}.

#include <functional>
#include <vector>

#include <QByteArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QtGlobal>

#include "web/GltfExport.hpp"
#include "web/WebGlb.hpp"

namespace mitcad {

class CommandContext;

namespace web {

struct PageOptions {
  double linearDeflection = 0.1;  // mm, as Export's mesh quality
  double angularDeflection = 0.5; // radians
  QString title;                  // empty: the design's name
  // The folder that relative texture paths are relative to (the design
  // file's); empty: such textures are left out. writePageOfFile sets it.
  QString designFolder;
  // Only what the view shows while Isolate is on (mitcad#4280: File ›
  // Export's web page and glTF types, as their Visible bodies of STL and
  // 3MF); off: every visible body, whatever is isolated (a project's web
  // viewer pages, mitcad-cli).
  bool followIsolate = false;
  // Also a wing that is only its structure's reference (mitcad#7196): a
  // page shows the design as the view does. A file of the design's bodies
  // (glTF) leaves it out unless it is named.
  bool references = true;
  // Every visible body or none: one that cannot be meshed throws instead of
  // being left out with a warning (mitcad#8141).
  bool whole = false;
};

struct PageResult {
  bool ok = false;
  QString error;
  qint64 bytes = 0;
  // The bodies written (placements of bodies: a component placed twice
  // counts twice).
  int bodies = 0;
  // What is not as in the design: texture images that could not be read.
  QStringList warnings;
};

// The visible bodies of the design in `context` as placed (the `instances`
// query's; with options.followIsolate those its `shown` lists), each body meshed once within the options' deflections (on a
// copy: the design's shapes are not changed), with their appearances and
// their faces' (texture images found as the view finds them, relative ones
// in options.designFolder). What is not as in the design (a body that
// cannot be meshed, a texture image missing) goes to `warnings`. The page
// and the glTF export (web/GltfExport.hpp) write these; web/WebBodies.cpp,
// which `mitcad-cli export` builds without the page (mitcad#2210).
std::vector<PageBody> pageBodies(const CommandContext& context, const PageOptions& options, QStringList& warnings);

// The design open in `context`, as one self-contained HTML page at `path`:
// its visible bodies as placed, meshed within the options' deflections
// (each on a copy: the design's shapes are not changed), with their
// appearances. Reads the model through `context` only.
PageResult writePage(const CommandContext& context, const QString& path, const PageOptions& options);

// A design file (its newest version on disk), loaded without a window
// (as Version History loads other versions: links followed, computed with
// the result store), as one page at `path`. Usable from a worker thread.
PageResult writePageOfFile(const QString& designPath, const QString& path, const PageOptions& options);

// A design file loaded so (as writePageOfFile loads it) as a glTF file at
// `path` (GltfExport.hpp, writeGltf): a publication's 3D view of its
// designs (mitcad#2387). The title and the texture folder default to the
// design's name and folder. Usable from a worker thread.
GltfResult writeGltfOfFile(const QString& designPath, const QString& path, const GltfOptions& options);

// A design file loaded so as a library component's 3D view at `path`
// (web/ComponentView.hpp, mitcad#8141): in its default size, at most
// `maxBytes` large. `cancelled` is asked before each try. Usable from a
// worker thread.
GltfResult writeComponentViewOfFile(const QString& designPath, const QString& path, qint64 maxBytes,
                                    const std::function<bool()>& cancelled);

// The page from a data JSON object (the format above, "glb" filled) — used
// by both and by tests. Empty when a viewer file is missing from the
// build or the template lacks a placeholder, with the reason in `error`
// (the missing file named).
QByteArray pageHtml(const QJsonObject& data, QString* error = nullptr);

// The same with the viewer's files read from `root` (a folder or a
// resource prefix holding app/web/viewer/... and third_party/...): tests
// and pageHtml (":/web-viewer").
QByteArray pageHtmlFrom(const QJsonObject& data, const QString& root, QString* error = nullptr);

} // namespace web
} // namespace mitcad
