// SPDX-License-Identifier: MIT
#pragma once

#include <array>
#include <cstddef>
#include <vector>

#include <QImage>
#include <QMargins>
#include <QRect>
#include <QString>
#include <QWidget>

#include "../sketch/Sketch3dPane.hpp"
#include "CubePlace.hpp"
#include "PaneCamera.hpp"

class QEvent;
class QLabel;
class QPaintEvent;
class QResizeEvent;
class QTimer;

namespace mitcad {

class OcctViewer;
class ViewPanes;

// Multiple Viewports (mitcad#7663, app/command-notes/multiple-viewports.md):
// the place of the window's 3D view, which it fills, or, while a 3D sketch is
// edited and the user asks for it, four panes: Top, Front, Right and
// Isometric, laid out as a drawing's views (Top above Front, Right beside it).
//
// There is one 3D view (OcctViewer) with one scene, one selection and one
// tool. It lies over the active pane with that pane's camera, so that its
// picks, snaps, navigation and drags work there as they do in a single view.
// The pane the pointer enters becomes the active one: the view moves over it
// and takes its camera. While a button is held the view stays where it is, so
// that a drag stays in the pane it began in. The other panes show a picture
// of the same scene by their own cameras, drawn again when the scene changes;
// what moves with the pointer (a tool's pending geometry, a drag) is the
// sketch's overlay, which is drawn over each of them (Sketch3dPane).

// What floats over the area, in its coordinates (FloatingLayout): given on
// to the view for the pane it is over.
struct ViewCovering {
  QRect cubeRoom;
  std::vector<CubeCard> cubeCards;
  QMargins insets;
  QMargins cubeInsets;
  // The message band's row while no message shows, 0 while one does: `insets`
  // have it then (mitcad#8158).
  int messageRow = 0;
  std::vector<QRect> covered;
  std::vector<QRect> topCards;
  int topBottom = 0;
  std::vector<QRect> cardSlots;
};

// A pane while the view is not over it: its camera and its picture.
class ViewPane : public QWidget, public sketch::Sketch3dPane {
public:
  ViewPane(ViewPanes& panes, int index, QWidget* parent);

  QWidget* paneWidget() override { return this; }
  QString paneKey() const override;
  bool paneActive() const override;
  QPointF paneToWidget(const gp_Pnt& design) const override;
  gp_Pnt paneToDesign(const QPointF& at) const override;
  QRectF paneUncovered() const override;

protected:
  bool event(QEvent* event) override;
  void paintEvent(QPaintEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;

private:
  friend class ViewPanes;
  ViewPanes& m_panes;
  int m_index;
  PaneCamera m_camera;
  QImage m_picture;
};

class ViewPanes : public QWidget {
  Q_OBJECT

public:
  static constexpr int kPanes = 4;

  // Takes the view as its child.
  ViewPanes(OcctViewer& viewer, QWidget* parent);

  OcctViewer& viewer() const { return m_viewer; }
  // The area `viewer` stands in, or null for a view that fills its parent
  // itself.
  static ViewPanes* of(const QWidget* viewer);

  bool isMultiple() const { return m_multiple; }
  // The four panes, each with its own camera fitted to what is shown.
  void open();
  // One view again, with the camera it had before open().
  void close();
  int activePane() const { return m_active; }
  // The view over pane `index`; `how` for the log ("the pointer").
  void activate(int index, const QString& how);
  std::vector<sketch::Sketch3dPane*> panes() const;

  // The cards over the area (FloatingLayout). `free` is the part between
  // the side cards and `whole` the part between the top rows and the bottom
  // cards: the panes stand in `free`, or in `whole` where that is too narrow
  // for them. Set first; setCovering lays the view or the panes out.
  void setPaneArea(const QRect& free, const QRect& whole);
  void setCovering(ViewCovering covering);

  QSize sizeHint() const override;
  QSize minimumSizeHint() const override;

signals:
  void multipleChanged(bool multiple);
  void activeChanged(int index);

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;
  void paintEvent(QPaintEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;
  void changeEvent(QEvent* event) override;

private:
  friend class ViewPane;
  // The panes' places in the area, and the view over its own.
  void layoutPanes();
  void coverViewer();
  void retitle();
  void picturesDue();
  void drawPictures();
  void drawPicture(ViewPane& pane);
  void logPanes();
  // An event of a pane the view is not over: the view comes, and gets it.
  bool paneInput(ViewPane& pane, QEvent* event);
  // The pointer left a pane whose event brought the view: so it left the view.
  void paneLeft(const ViewPane& pane);
  void forward(const ViewPane& pane, QEvent* event);
  QString titleOf(const PaneCamera& camera) const;

  OcctViewer& m_viewer;
  std::array<ViewPane*, kPanes> m_panes{};
  std::array<QLabel*, kPanes> m_titles{};
  std::array<QRect, kPanes> m_cells;
  bool m_multiple = false;
  bool m_switching = false;
  int m_active = 0;
  Qt::MouseButtons m_held; // since a press the view got
  PaneCamera m_before; // the single view's
  ViewCovering m_covering;
  bool m_covered = false; // setCovering was called: a layout with cards
  QRect m_free;
  QRect m_whole;
  QTimer* m_pictureTimer;
  bool m_drawing = false;
  qint64 m_drawnMs = 0; // what the pictures took last
  QString m_logged;
};

} // namespace mitcad
