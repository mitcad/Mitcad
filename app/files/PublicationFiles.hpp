// SPDX-License-Identifier: MIT
#pragma once

// What goes with a publication to the Community gallery besides its words
// (mitcad#2363, mitcad#2387, mitcad#2487): the designs of a project's
// working copy, their previews as its pictures, and its 3D view, made from
// the designs off the UI thread. Shared by the Start page's project card
// (Publish…) and its add card's publish form (Publish Design to MitCad
// Cloud…, which publishes in one go).
//
// Logs "Start page publish: no 3D view of <file>: <why>" for a design whose
// 3D view could not be made, and "Cloud publish design: the preview copied
// with it" (or "not copied") for a published design's copy.

#include <functional>
#include <memory>

#include <QString>
#include <QStringList>

class QObject;
class QTemporaryDir;

namespace mitcad::publication {

// The designs of the working copy at `root` (absolute paths, sorted, at
// most 24; the project's own `.mitcad/` folder left out).
QStringList projectDesigns(const QString& root);
// Each design's preview made on save (on this computer only; at most 12).
QStringList designPictures(const QStringList& designs);
// Each design's .glb file, written on a worker thread into a temporary
// folder kept until `done` lets it go; `done` on `context`'s thread with
// the files made (none when `context` is gone first, then not called).
void makeViewer(QObject* context, const QStringList& designs,
                std::function<void(std::shared_ptr<QTemporaryDir> folder, const QStringList& files)> done);
// The design's preview copied as the preview of its copy `copy` (previews
// are kept by a design's path): the copy has its picture without being
// opened and saved first (owner 26.11.2026). False when there was none to
// copy or the copy failed.
bool copyPreview(const QString& design, const QString& copy);

} // namespace mitcad::publication
