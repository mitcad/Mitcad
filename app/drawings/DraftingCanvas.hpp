// SPDX-License-Identifier: MIT
#pragma once

// The Model tab's drawing area (mitcad#4737, app/COMMANDS.md "2D drafting:
// the Model tab and the drafting view"): a drawing's model space drawn
// from the model's `drafting_view` tiles (DraftingTiles.hpp), panned and
// zoomed as the sheet is (the wheel about the pointer, the middle button
// dragged, Home for the extents) and by the drafting command line's Zoom
// and Pan, on the sheet's background, with the drawing's grid while Snap to
// Grid is on and the pointer's coordinates in the drawing's units and
// precision. A drawing opens on its file's active view when it has one
// (`drafting_named_views`, mitcad#5226), else on its extents; logs
// "Drafting view opened on the active view" or "… on the extents".
//
// It asks for a window three times as wide and high as it shows, at a
// pixel size of a power of two, so that a pan inside it and a zoom inside
// one power of two ask nothing; what it shows is painted into an image once
// per change and moved with the pan and the zoom until it is painted again.
// Logs (for the UI tests): "Drafting view origin <x>,<y> scale <pixels per
// unit>" (in the window) when it moves, "Drafting view: <n> tiles, <m> new,
// <e> entities, pixel <p>" when an answer comes, "Drafting frame: <ms> ms,
// <n> tiles" for each image painted.
//
// Over the image it draws the space's constraints (mitcad#4753,
// DraftConstraintMarks.hpp) at a fixed size on the screen: a click on a
// symbol or a value picks its constraint, Delete deletes it, a
// double-click on a value edits its expression in place. Logs "Drafting
// constraints: <what is drawn>" when that changes, and "Drafting
// constraint symbol <kind> at <x>,<y>" and "Drafting constraint value
// <name> at <x>,<y>" (in the window) for each mark drawn.
//
// It is drawn on the model space background of Preferences › Display
// (mitcad#5227, DraftBackground.hpp; the theme's by default): the ink of
// the entities without a color of their own and the marks over it follow
// the color drawn. A change of it paints the image again from the tiles
// held, asking the model nothing. Logs "Drafting background <#rrggbb>
// (<chosen|theme>), ink <#rrggbb>" when the background painted changes.

#include <algorithm>
#include <functional>
#include <optional>
#include <utility>

#include <QColor>
#include <QElapsedTimer>
#include <QImage>
#include <QJsonObject>
#include <QPointF>
#include <QPointer>
#include <QRectF>
#include <QString>
#include <QVector>
#include <QWidget>

#include "DraftConstraintMarks.hpp"
#include "DraftingTiles.hpp"

class QLineEdit;
class QPainter;
class QTimer;
class QTransform;

namespace mitcad::drawings {

class DraftingCanvas : public QWidget {
  Q_OBJECT
public:
  // Answers a `drafting_view` query; an empty object when the model
  // refused it.
  using Ask = std::function<QJsonObject(const QJsonObject& query)>;

  explicit DraftingCanvas(QWidget* parent = nullptr);

  void setAsk(Ask ask);
  // How the first view's zoom is called after the show event: the workspace's
  // waits for the model (mitcad#6114); a zero timer when not set.
  using AfterEvent = std::function<void(std::function<void()> call)>;
  void setAfterEvent(AfterEvent afterEvent);
  // The drawing whose model space is shown (its id); another drawing is
  // shown whole the first time.
  void setDrawing(const QString& drawing);
  QString drawing() const { return m_drawing; }
  // Where the keys it does not use go (the command line's field, which
  // then takes the keys): what is typed after a click goes on to the
  // command. Not the keys a field open over the drawing leaves (Shift
  // alone): that field keeps the keyboard (mitcad#6765).
  void setKeyTarget(QWidget* target) { m_keyTarget = target; }
  // The drawing's grid step and whether it is shown (Snap to Grid).
  void setGrid(bool shown, double step);
  // The background chosen in Preferences (mitcad#5227); none: the theme's.
  // Painted again at once from the tiles held.
  void setBackground(const std::optional<QColor>& background);
  // The background drawn, and whether it is a dark one.
  QColor backgroundShown() const;
  bool darkBackground() const;
  // 2D drafting snaps (mitcad#4738, DraftSnap.hpp), as the sheet's
  // (DrawingSheetView::DraftHooks) in the space's units: `move` takes the
  // pointer's moves (with the units per pixel), `press` a left press (no
  // `clicked` then), `leave` the pointer leaving, and `paint` draws the
  // snap over the drawing area; `move` and `press` return whether they
  // took the event.
  struct SnapHooks {
    std::function<bool(const QPointF& at, double unitsPerPixel)> move;
    std::function<bool(const QPointF& at, double unitsPerPixel)> press;
    std::function<void()> leave;
    std::function<void(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget)> paint;
  };
  void setSnapHooks(SnapHooks hooks) { m_snapHooks = std::move(hooks); }
  // 2D drafting selection (mitcad#4739, DraftSelection.hpp), in the
  // space's units: `press` a left press no snap took (true when it took
  // it: a grip under it), `click` a left press let go within the click
  // distance (no `clicked` then), `band` a left drag past it from where it
  // was pressed to where it was let go (a window from left to right, a
  // crossing from right to left), `cycle` Tab over the drawing area (true
  // when it took it), `erase` Delete or Backspace (mitcad#6791; true when
  // it took it, otherwise the key goes on to the command line) and `paint`
  // the selection and its grips over the drawing, under the snap. The
  // drag's band is drawn here.
  struct SelectHooks {
    std::function<bool(const QPointF& at, double unitsPerPixel)> press;
    std::function<void(const QPointF& at, double unitsPerPixel, Qt::KeyboardModifiers modifiers)> click;
    std::function<void(const QPointF& from, const QPointF& to, Qt::KeyboardModifiers modifiers)> band;
    std::function<bool()> cycle;
    std::function<bool()> erase;
    std::function<void(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget)> paint;
  };
  void setSelectHooks(SelectHooks hooks) { m_selectHooks = std::move(hooks); }
  // Asks the model again for what it shows: after an edit only the tiles
  // of the chunks it touched come.
  void refresh();
  // The next resizes that change only its height (the command line's
  // strip under it taking or giving back its lines, mitcad#5381, in one
  // or more layout passes) keep the drawing where it is on the screen:
  // only the area's bottom edge moves.
  void holdPlaceOnNextResize() { m_holdPlace = true; }
  // Pixels at its bottom its zooms leave free (the command line's strip
  // takes them when a command first asks, mitcad#5381): the drawing held
  // in place then is not covered.
  void setRoomBelow(int pixels) { m_roomBelow = std::max(0, pixels); }

  // The command line's Zoom and Pan: the extents, a window of the space,
  // a zoom about the middle (2: twice as large), the view before the last
  // change, what is shown moved by `by` (space units).
  void zoomExtents();
  void zoomWindow(const QRectF& window);
  void zoomBy(double factor);
  void zoomPrevious();
  void panBy(const QPointF& by);
  // Applies a command line response's `view` ({"change": …}).
  void applyViewChange(const QJsonObject& change);
  // A named view restored (mitcad#5226): its window shown as Zoom's
  // window is (Zoom Previous gives the view before it back); before the
  // drawing is first shown, the window it opens on.
  void showWindow(const QRectF& window);
  // Whether the drawing's view has been placed since it was set (shown
  // once): what it shows is then the view to write as the file's active
  // view.
  bool placed() const { return m_placed; }

  QPointF toSpace(const QPointF& widget) const;
  QPointF toWidget(const QPointF& space) const;
  QRectF shownWindow() const;
  double pixelsPerUnit() const { return m_scale; }
  const DraftingTiles& tiles() const { return m_tiles; }

  // The constraint picked on the canvas (its handle), none after Esc or
  // an edit.
  QString pickedConstraint() const { return m_markPicked; }
  void clearConstraintPick();
  // The colors of the constraints' marks (mitcad#4753): the sketch's
  // roles, the lines of dimensions as on a dark background or a light one.
  static DraftConstraintLook constraintLook(bool darkBackground);
  // An editor of a dynamic constraint's expression over its value `hit`
  // on `parent` (the canvas or a sheet): Enter gives `commit` the
  // expression typed when it changed, Esc or a click elsewhere closes it.
  static QLineEdit* openConstraintEditor(QWidget* parent, const DraftConstraintHit& hit,
                                         std::function<void(const QString&)> commit);

signals:
  // The pointer over the drawing area (space units), and gone from it.
  void pointerMoved(QPointF at);
  void pointerLeft();
  // A left click (space units) and how far a pixel reaches there.
  void clicked(QPointF at, double pixel);
  void escapePressed();
  // A constraint picked on the canvas to delete (Delete), and a dynamic
  // one's expression typed in place (mitcad#4753).
  void constraintDeleteRequested(QString constraint);
  void constraintEditRequested(QString constraint, QString expression);
  // The groups of constraints shown that do not hold, after each answer.
  void constraintsUnmet(int unmet);

protected:
  void paintEvent(QPaintEvent* event) override;
  void changeEvent(QEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;
  void showEvent(QShowEvent* event) override;
  void wheelEvent(QWheelEvent* event) override;
  void mousePressEvent(QMouseEvent* event) override;
  void mouseMoveEvent(QMouseEvent* event) override;
  void mouseReleaseEvent(QMouseEvent* event) override;
  void mouseDoubleClickEvent(QMouseEvent* event) override;
  void leaveEvent(QEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  bool focusNextPrevChild(bool next) override;
  // Typed text is the command line's before the window's shortcuts
  // (mitcad#5739, DraftTypedKey.hpp).
  bool event(QEvent* event) override;

private:
  struct Place {
    QPointF center;
    double scale = 1.0;
  };
  // What is shown moved: logged, painted again once it rests.
  void moved();
  // The drawing's first view (mitcad#5226): a window waiting to be shown,
  // else the file's active view when it has one, else the extents.
  void zoomOpening();
  // Asks for the tiles the window needs, when it needs others (or always).
  void fetch(bool always);
  void paintImage();
  // The grid's points in the current UCS (mitcad#5015); logged when it
  // changes.
  void paintGrid(QPainter& painter);
  // The UCS icon over the drawing (mitcad#4902).
  void paintUcsIcon(QPainter& painter);
  void logPlace();
  QTransform toWidgetTransform() const;
  // The constraints' marks over the drawing (mitcad#4753): drawn, their
  // places kept for the pointer, logged when they change.
  void paintConstraintMarks(QPainter& painter);
  // Edits a dynamic constraint's expression in place.
  void editConstraint(const DraftConstraintHit& hit);

  Ask m_ask;
  AfterEvent m_afterEvent;
  QString m_drawing;
  DraftingTiles m_tiles;
  DraftingViewKey m_key;
  bool m_shownOnce = false;
  // Whether the view was placed for the drawing (zoomOpening), and a
  // window to open on instead (a named view restored before then).
  bool m_placed = false;
  std::optional<QRectF> m_opening;
  // Pixels per unit of the space and the space's point at the middle.
  double m_scale = 1.0;
  QPointF m_center;
  // holdPlaceOnNextResize asked (mitcad#5381), and the settle timers its
  // held resizes started that have not run out.
  bool m_holdPlace = false;
  int m_holdSettling = 0;
  int m_roomBelow = 0; // setRoomBelow
  QVector<Place> m_previous;
  // The image of the tiles and where it was painted.
  QImage m_image;
  Place m_imagePlace;
  bool m_imageCurrent = false;
  QTimer* m_settle = nullptr;
  bool m_gridShown = false;
  double m_gridStep = 10.0;
  // The background chosen (mitcad#5227), none for the theme's, and what
  // the log last said of the one painted.
  std::optional<QColor> m_background;
  QString m_loggedBackground;
  // What the log last said of the grid drawn.
  QString m_loggedGrid;
  // A middle button drag's last point.
  std::optional<QPointF> m_panFrom;
  QPointF m_pointer;
  bool m_pointerIn = false;
  QString m_loggedPlace;
  // What the log last said of the UCS icon.
  QString m_loggedUcsIcon;
  QWidget* m_keyTarget = nullptr;
  SnapHooks m_snapHooks;
  // A left drag's press (widget pixels) and the keys held then, where it
  // is now, and whether it went past the click distance (the band shown).
  SelectHooks m_selectHooks;
  std::optional<QPointF> m_bandFrom;
  QPointF m_bandTo;
  Qt::KeyboardModifiers m_bandModifiers;
  bool m_banding = false;
  // The constraints' marks (mitcad#4753): as the last answer gives them,
  // where they were drawn, the one picked and the one under the pointer,
  // what the log last said, and the in-place editor of an expression.
  DraftConstraintMarks m_marks;
  QVector<DraftConstraintHit> m_markHits;
  QString m_markPicked;
  QString m_markHovered;
  QString m_loggedMarks;
  QString m_loggedMarkPlaces;
  QPointer<QLineEdit> m_markEditor;
};

} // namespace mitcad::drawings
