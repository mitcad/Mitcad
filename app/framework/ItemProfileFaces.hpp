// SPDX-License-Identifier: MIT
#pragma once

#include <algorithm>
#include <functional>
#include <string>

#include <QHash>
#include <QString>
#include <QtGlobal>

#include <TopoDS_Shape.hxx>

namespace mitcad {

// The faces MainWindow::itemShape gives for picked profiles, unplaced (laid
// onto a sketch's curved face where it has one), by "<sketch>|<region>",
// each with what it was built from: the model's stamp of the region's pieces
// (Document::profile_stamp) and the sketch surface's signature. Kept while
// those stay the same (mitcad#2719: a command's arrow, highlights and Cut
// Targets asked for a detailed profile's face about five times per typed
// distance, and each built and checked it anew).
//
// As many are kept as the design has profiles (mitcad#6402): a bound of 64
// was cleared several times in each pass over a whole sketch of 271 picked
// profiles, so every pass built all of them anew, on the window's thread, at
// every typed character.
class ItemProfileFaces {
public:
  // Kept also in a design of fewer profiles: references of a split region.
  static constexpr qsizetype kLeastKept = 64;

  // The face of `key` built from `stamp` and `surface`: the one kept, else
  // the one the view shows of it (`shown`, null when it shows none built
  // from the same), else a new one (`build`). A face without a stamp, or a
  // null one, is not kept. `profiles`: how many the design has now.
  TopoDS_Shape face(const QString& key, const std::string& stamp, const QString& surface, qsizetype profiles,
                    const std::function<TopoDS_Shape()>& shown, const std::function<TopoDS_Shape()>& build) {
    if (!stamp.empty()) {
      const auto kept = m_faces.constFind(key);
      if (kept != m_faces.cend() && kept->stamp == stamp && kept->surface == surface) {
        return kept->face;
      }
    }
    TopoDS_Shape face = stamp.empty() ? TopoDS_Shape() : shown();
    if (face.IsNull()) {
      face = build();
    }
    if (stamp.empty() || face.IsNull()) {
      m_faces.remove(key);
      return face;
    }
    if (m_faces.size() >= std::max(kLeastKept, profiles) && !m_faces.contains(key)) {
      m_faces.clear(); // those of regions the sketches no longer have
    }
    m_faces.insert(key, Kept{stamp, surface, face});
    return face;
  }

  void clear() { m_faces.clear(); }

private:
  struct Kept {
    std::string stamp;
    QString surface;
    TopoDS_Shape face;
  };
  QHash<QString, Kept> m_faces;
};

} // namespace mitcad
