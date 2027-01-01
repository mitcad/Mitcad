// SPDX-License-Identifier: MIT
#pragma once

// The rings that show cosmetic threads in the 3D view (mitcad#6716): one
// ring per pitch on the threaded face, from where the thread begins to
// where it ends. A part's rings are made once, in its own coordinates, and
// placed for each of its occurrences. The view draws them all as one object,
// and those that a section does not clip as a second one
// (OcctViewer::setThreads, ThreadRingsOverlay.cpp).

#include <cstddef>
#include <functional>
#include <memory>
#include <vector>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include <TopLoc_Location.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

namespace mitcad {

struct ThreadRing {
  gp_Pnt center;
  gp_Dir axis;
  double radius = 0.0;
};

// The rings of a thread of the model's `threads` query; none for a modeled
// thread, which is in the geometry, or one that has no span. `flat`: on its
// Flat Pattern's developed solid (mitcad#5757).
std::vector<ThreadRing> threadRings(const QJsonObject& thread, bool flat = false);

// The rings of one part as they are drawn: closed lines through `points`,
// `corners` of them for each ring in turn.
struct ThreadRingSet {
  explicit ThreadRingSet(const std::vector<ThreadRing>& rings);
  std::vector<gp_Pnt> points;
  std::vector<int> corners;
};

struct PlacedThreadRings {
  std::shared_ptr<const ThreadRingSet> rings;
  TopLoc_Location placement;
  // Not clipped where a section cuts the bodies (mitcad#8186): the section
  // leaves this body whole, or the body is drawn away from where it is cut.
  bool whole = false;
};

// The rings of the parts made in other designs (linked designs, library
// components), by body: the model is asked for the threads of a body when
// it is first shown and when its geometry changed, never for one that is
// not shown, and the body's rings are made then, once.
class LinkedThreadRings {
public:
  // A body as shown: the shape the model has for it tells whether its
  // geometry changed.
  struct Body {
    QString uid;
    std::shared_ptr<const void> geometry;
    TopLoc_Location placement;
    bool whole = false; // PlacedThreadRings::whole
  };
  // What the model is asked: the bodies, with the geometry they had then.
  struct Request {
    std::vector<Body> bodies;
    QStringList uids() const;
  };

  // The bodies whose threads are not known, each once.
  Request unknown(const std::vector<Body>& bodies) const;
  // The model's answer to `asked` (the `threads` query with `linked`).
  void take(const Request& asked, const QJsonArray& threads);
  // The rings of the bodies where they are shown, none for a body whose
  // geometry changed until the model has answered; `threads` counts the
  // threads shown.
  std::vector<PlacedThreadRings> placed(const std::vector<Body>& bodies, int* threads) const;
  // Forgets the bodies `keep` does not have (deleted ones).
  void keepOnly(const std::function<bool(const QString& uid)>& keep);
  // How many ring sets were made, for tests and the log.
  int built() const { return m_built; }

private:
  struct Known {
    // As it was asked: not kept alive by this.
    std::weak_ptr<const void> geometry;
    std::shared_ptr<const ThreadRingSet> rings; // null: no thread
    int threads = 0;
  };
  // What is known of a body in the geometry it is shown in, null for none.
  const Known* knownOf(const Body& body) const;

  QHash<QString, Known> m_known;
  int m_built = 0;
};

} // namespace mitcad
