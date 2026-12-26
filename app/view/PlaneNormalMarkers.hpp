// SPDX-License-Identifier: MIT
#pragma once

#include <vector>

#include <QString>
#include <QWidget>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

namespace mitcad {

class OcctViewer;

// The normal of the finished construction planes the user points at
// (mitcad#6564, GitHub mitcad/Mitcad#1910; app/COMMANDS.md "The plane normal
// marker"): the one selected and the one under the pointer in the view or in
// the Browser, each a captioned arrow from the plane's origin the way its
// saved normal points, drawn as a command's preview draws it
// (framework/PointingMarker.hpp). Which planes, and when none, is the
// window's (MainWindow::updatePlaneNormals). It shows only: the mouse goes
// through to the view, and nothing is picked on it.
//
// For UI tests, when they change and the view rests: "Plane normal
// <uid>[ in <occurrence>] world x,y,z direction x,y,z color #rrggbb on a
// light|dark view", one line a plane, or "Plane normal none".
class PlaneNormalMarkers : public QWidget {
public:
  struct Marker {
    QString uid;
    QString occurrence; // empty: the root
    // In the design, placed by the occurrence.
    gp_Pnt origin;
    gp_Dir normal;
  };

  explicit PlaneNormalMarkers(OcctViewer& viewer);

  // The planes whose normals show; none hides it.
  void setMarkers(std::vector<Marker> markers);

protected:
  void paintEvent(QPaintEvent* event) override;

private:
  // Each marker's start and head on the screen; painted again only when
  // they moved.
  QString placesKey() const;
  void follow();
  void logMarkers();

  OcctViewer& m_viewer;
  std::vector<Marker> m_markers;
  QString m_drawnKey;
  QString m_logged = QStringLiteral("Plane normal none");
};

} // namespace mitcad
