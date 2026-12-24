// SPDX-License-Identifier: MIT
#pragma once

// The body kept as the orientation cube (mitcad#6379): the choice of Use
// Body as Orientation Cube… is the application's, not one design's. A copy
// of the fitted body (its triangles with their targets, its colours) is
// shown in the cube's place in every design window, in designs opened later
// and after a restart, until Restore Orientation Cube. While the design that
// holds the body is open, its window follows the body's edits and
// appearances and gives the copy here again (ViewController::followCubeBody);
// a body deleted from its design leaves the last copy.
//
// The copy is a file of its own in the application's data folder, not a
// setting: a body's triangles take from tens of kilobytes to megabytes.
// Nothing is written into any design.
//
// Read by the unit test cube_body and the UI tests cube-body and
// cube-body-kept.

#include <memory>
#include <optional>

#include <QByteArray>
#include <QObject>
#include <QString>

#include "CubeBody.hpp"

namespace mitcad {

struct KeptCubeBody {
  std::shared_ptr<const CubeBodyMesh> mesh; // never null or empty in a kept one
  CubeBodyColors colors;
  // The body it is a copy of: its uid in its design, and the design's file
  // (designSettingsKey, a digest of its path; empty while the design has
  // none), by which the design is known again after a restart.
  QString body;
  QString file;
  // The open design (DocumentHost::designId): this run's only, not written
  // to the file.
  QString design;
};

// The copy as the file holds it, and read back; nothing for bytes that are
// not a whole copy (another format or version, cut short, triangles outside
// the unit sphere or without a normal).
QByteArray cubeBodyBytes(const KeptCubeBody& kept);
std::optional<KeptCubeBody> cubeBodyFromBytes(const QByteArray& bytes);

// The file: orientation-cube-body.bin in MITCAD_SETTINGS_DIR (a test's
// settings of its own) or else in the application's data folder; empty when
// there is no such folder.
QString keptCubeBodyFile();

class CubeBodyKeeper : public QObject {
  Q_OBJECT

public:
  static CubeBodyKeeper& instance();

  // The body kept, or null for the standard cube. The first call reads the
  // file and logs "Orientation cube body loaded: <n> triangles" when it has
  // a body; an unreadable one is the standard cube.
  const KeptCubeBody* kept();
  // Keeps a body from now on. The same mesh, colours and design again change
  // nothing. A change is written, and told to the windows, a moment later
  // (once for the many steps of a drag) or as MitCad quits: "Orientation
  // cube body kept: <n> triangles".
  void keep(KeptCubeBody body);
  // The standard cube again: the file goes, every window is told at once.
  void clear();
  // Writes a change that waits.
  void flush();
  // Reads the file again at the next kept(), as a start does (tests).
  void reload();

signals:
  // Another body, other colours, or none.
  void changed();
  // The copy could not be written: it shows until MitCad quits. Once until
  // a copy is written again.
  void notSaved();

private:
  CubeBodyKeeper();
  bool write() const;

  std::optional<KeptCubeBody> m_kept;
  bool m_loaded = false;
  bool m_waiting = false; // a change not written yet
  bool m_failureTold = false;
};

} // namespace mitcad
