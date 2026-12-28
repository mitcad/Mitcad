// SPDX-License-Identifier: MIT
#pragma once

// Save As Mesh (mitcad#734): the bodies of what was chosen in a body's or
// a component's context menu (the browser's or the view's) to mesh files,
// written by the model's `export` (core/model-api/src/reference/import-export.md, "Mesh
// files in a unit with a longest edge"). This is what is saved and how the
// files are named, in plain Qt Core; MainWindowSaveAsMesh.cpp asks and writes.

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad {

// What a context menu's Save As Mesh… stands for: a body (of a picked face,
// edge or vertex too) where an occurrence places it, or a component where
// an occurrence places it (the root, without one: the whole design).
struct MeshItem {
  enum class Kind { Body, Component };
  Kind kind = Kind::Body;
  QString uid;        // the body (F2.b0) or the component (C1)
  QString occurrence; // its occurrence uids from the root ("O1/O4"); empty in the root
};

// A body of the design as Save As Mesh needs it.
struct MeshBody {
  QString name;
  // A solid or a mesh body; surface and empty bodies are not saved.
  bool printable = true;
  // It has a print bed face that can lie on the bed (mitcad#731), else why
  // not when it has one ("the print bed face is gone"); both empty: none.
  bool bedFace = false;
  QString bedError;
};

// What Save As Mesh writes.
struct MeshPlan {
  QStringList bodies;   // the solid and mesh bodies, each once, in the items' order
  QStringList names;    // their names
  QStringList skipped;  // the names of surface and empty bodies left out
  // The names of the bodies left out as hidden (mitcad#5366): placed in a
  // component picked only where they are hidden, and not picked otherwise.
  QStringList hidden;
  // What the file says of the wings left out as their structures' references
  // (meshItemsReferences, a sentence each).
  QStringList references;
  // The occurrence every item shares ("O1/O4"), which `export` writes only
  // the placements of; empty: the bodies where the design shows them.
  QString occurrence;
  // Each body's own occurrence for a file per body: the one its items
  // share, else empty.
  QStringList occurrences;
  // The name of one file, without the extension: one body's name, one
  // component's name, else the design's (owner 26.10.2026).
  QString name;
  // Why nothing can be saved (no solid or mesh body); empty when it can.
  QString blocked;
  // Why "On its print bed face" cannot be chosen (no body has a usable
  // print bed face); empty when it can.
  QString bedBlocked;
};

// The plan for `items`: bodies by the `instances` query (with hidden ones:
// `body`, `path`, `visible`; a component's bodies are those placed in its
// occurrence and the occurrences in it, the root's every body), `bodies`
// by uid, `components` the components' names by uid, `design` the
// design's name. A component picked stands for what is shown in it
// (mitcad#5366): a body placed in it only where it is hidden (its light
// bulb, or an occurrence on the way, off) is left out (`hidden`), unless
// nothing in the component is shown, when it stands for all its bodies; a
// body picked is saved even when it is hidden. meshItemsBodies and
// meshItemsOccurrences follow the same rule.
MeshPlan planSaveAsMesh(const QVector<MeshItem>& items, const QJsonArray& instances,
                        const QHash<QString, MeshBody>& bodies, const QHash<QString, QString>& components,
                        const QString& design);

// Every body `items` stand for, each once, in the items' order, as
// planSaveAsMesh finds them (a body of any kind: surface and empty ones
// too): File › Export's and the context menus' Export… "Selected bodies"
// (mitcad#2298), where a component stands for the bodies placed in its
// occurrence and the occurrences in it, the root for every body (those
// shown in it, all of them when none is: mitcad#5366).
QStringList meshItemsBodies(const QVector<MeshItem>& items, const QJsonArray& instances);

// The wings that a component picked is saved or exported without, as they are
// only their structures' references (mitcad#7196): a sentence each
// (LeftOutWings.hpp), none for a wing picked itself or one that is hidden
// where the component shows anything.
QStringList meshItemsReferences(const QVector<MeshItem>& items, const QJsonArray& instances);

// The placements of meshItemsBodies' bodies that Selected bodies writes
// (mitcad#4107), as `export`'s `occurrences` takes them ({"F2.b0": ["O1"]},
// paths of occurrence uids): a body picked in an occurrence its placement
// there; a component's bodies their placements in its occurrence and the
// occurrences in it (the shown ones, all of them when nothing in the
// component is shown, by the `instances`' `visible`; a body shown nowhere
// in it is left out, as meshItemsBodies leaves it out, mitcad#5366); a
// body picked in several, each of them. A body
// picked in the root (a body of the root, or the root component's) is left
// out, written as the design shows it; empty when every body is.
QJsonObject meshItemsOccurrences(const QVector<MeshItem>& items, const QJsonArray& instances);

// The `export` command's Selected bodies scope (mitcad#2298, mitcad#4107),
// added to a command with its other options: `bodies` (meshItemsBodies)
// and, when some body is limited, `occurrences` (meshItemsOccurrences), so
// that only the picked occurrences are written. Not with `coordinates`
// `component` (each body once in its component's coordinates) or the print
// plates (`plates`, `plate`: the bodies where the plates hold them). A 3MF
// file on the print bed (`on_bed`) also gets `whole`, the occurrences of
// the components picked (`components`, paths), so that each stays one
// object as assembled, as 3D Print sends them (mitcad#856).
void insertSelectedBodies(QJsonObject& command, const QStringList& bodies, const QJsonObject& occurrences,
                          const QStringList& components);

// The name of one file for `items`, without the extension (owner
// 26.10.2026; File › Export too since mitcad#1164): one body's name (the
// same body picked twice is one), one component's name where an occurrence
// places it, else `design`; `bodyNames` the bodies' names by uid. An empty
// name is the design's.
QString meshItemsName(const QVector<MeshItem>& items, const QHash<QString, QString>& bodyNames,
                      const QHash<QString, QString>& components, const QString& design);

// The file names Save As Mesh proposes, with the extension: one file named
// after the plan's `name`, or with `perBody` a file per body named after
// it, unique ignoring case ("Body1.stl", "Body1_2.stl"); characters a file
// name cannot hold replaced (safeFileName).
QStringList meshFileNames(const MeshPlan& plan, bool perBody, const QString& extension);

// The dialog's choices.
struct SaveMeshOptions {
  QString format = QStringLiteral("3mf"); // 3mf, stl or obj
  bool ascii = false;                     // STL as text
  QString unit = QStringLiteral("mm");    // mm, cm, m, in or ft
  bool perBody = false;                   // a file per body
  QString refinement = QStringLiteral("medium"); // low, medium, high or custom
  double deviation = 0.03;                // custom: surface deviation, mm
  double angle = 15.0;                    // custom: normal deviation, degrees
  double maxEdge = 0.0;                   // custom: maximum edge length, mm (0: none)
  bool onBed = false;                     // on the print bed face

  // The file extension: 3mf, stl or obj.
  QString extension() const { return format; }
  // "3mf, mm, one file, medium" and so on, for the log.
  QString describe() const;
};

// The model's `export` of `bodies` (uids) to `path` with the options,
// placed by `occurrence` when not empty; `colors` (3MF, OBJ: the colours
// the view shows) when not empty.
QJsonObject meshExportCommand(const QString& path, const QStringList& bodies, const QString& occurrence,
                              const SaveMeshOptions& options, const QJsonObject& colors);

} // namespace mitcad
