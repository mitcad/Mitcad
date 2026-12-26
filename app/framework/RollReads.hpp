// SPDX-License-Identifier: MIT
#pragma once

// What the window's refresh after a roll of the timeline (set_marker, undo,
// redo) reads of the model, read in the roll's own job (mitcad#5714,
// app/COMMANDS.md "The refresh after a roll read in its job"); since
// mitcad#6624 also after an edit, in the edit's job
// (DocumentSession::AfterCommand).
//
// An edit of a feature on a dense design rolled the timeline back in a job
// and then read everything the scene shows on the window's thread: the
// document's structure, the shown sketches with a shape for each of their
// entities, and the faces of their profiles. The window now says before the
// job which sketches it shows (sketches, keptFaces); the job answers; the
// refresh takes the answers while nothing changed the model since
// (DocumentSession::refreshReadsCurrent), else reads them itself as before.

#include <functional>
#include <optional>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QVector>

#include <TopoDS_Shape.hxx>

#include "../browser/DocumentSnapshot.hpp"
#include "QueryAnswer.hpp"

namespace mitcad {

class CommandContext;

struct RollReads {
  // A 2D sketch the window shows as the job starts.
  struct Sketch {
    QString uid;
    // Its profiles are shown also once a feature used them: its light bulb
    // is on, or a command shows it for its time (MainWindow::showProfiles).
    bool usedProfiles = false;
  };
  // A region whose face the refresh will want.
  struct Region {
    QString key; // "<sketch>|<region>", as the window keeps its faces by
    QString sketch;
    QString region;
    QString hash; // the model's: the region's geometry and place
  };
  // A region's face as the model's numbers make it: flat in the sketch's
  // plane, not placed by an occurrence.
  struct Face {
    QString hash;
    TopoDS_Shape face;
  };

  // Asked, on the window's thread before the job.
  QVector<Sketch> sketches;
  // The faces the window has, by region key: the hash each was built for
  // (with the curved face's signature after a "|" for a sketch on one).
  QHash<QString, QString> keptFaces;

  // Answered by the job.
  std::optional<DocumentSnapshot> snapshot; // none when it could not be read
  QHash<QString, QJsonValue> sketchAnswers; // each sketch's `sketch` query
  QHash<QString, Face> faces;               // by region key

  // The regions of the `profiles` query's answer (with hashes) that a shown
  // sketch shows and whose face the window has not.
  QVector<Region> regionsToBuild(const QJsonArray& profiles) const;

  // Reads the snapshot and each sketch. `profiles` is the profiles' answer
  // read before, which the snapshot takes instead of asking again. A sketch
  // the model refuses (after the marker) is left out. `sketchRead` gets each
  // sketch's answer, to make its entities' shapes.
  using SketchRead = std::function<void(const QString& uid, const QJsonObject& sketch)>;
  void read(const CommandContext& model, const QueryAnswer& profiles, const SketchRead& sketchRead);
};

} // namespace mitcad
