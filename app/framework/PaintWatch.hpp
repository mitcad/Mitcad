// SPDX-License-Identifier: MIT
// Whether the widgets over the 3D view reach the screen (mitcad#2031,
// GitHub mitcad/Mitcad#434). On native Wayland the 3D view drew but the
// toolbar panel was not seen after the Start page, and that desktop lets no
// screenshot or synthetic input reach the window: the session log has to
// say it. The window composes the view (a QOpenGLWidget's texture) with the
// widgets painted over and around it and presents the frame; this watch
// logs both steps for the widgets it is given (the toolbar panel, the title
// row, the Start page, the Floating layout's rows and cards):
//
// - "Painted: toolbar panel at 12,48 1000x121, scale 2 (the window exposed,
//   platform wayland)": the first paint of the widget or of a widget in it
//   since the watch was armed, where in the window and at which device
//   pixel ratio;
// - "Frame presented with: toolbar panel, title row (platform wayland)": the
//   window composed and presented the first frame after those paints (the
//   view's QOpenGLWidget::frameSwapped, which Qt emits once the window's
//   frame with the view and the widgets is flushed);
// - "Window exposed: yes, 1280x800 at scale 2 on a 2560x1600 screen
//   (platform wayland)" when the window's exposure changes while armed;
// - "Paint check <reason>: painted and presented: …; not painted: …;
//   painted, not presented: …; shown but covered: … (the window exposed,
//   platform wayland, scale 2)": once every widget shown at the arming was
//   painted and presented, else after kCheckMs. "Shown but covered": shown
//   and not painted, with nothing of it unobscured (QWidget::visibleRegion:
//   other widgets over it, or outside the window); the widgets hidden
//   meanwhile are left out.
//
// Armed when the window first shows and when the Start page is left; each
// arming repaints the watched widgets that are shown, so each is painted
// again whether or not its content changed. While armed an application
// event filter sees the paints; otherwise only the window's own update
// requests are watched (below).
//
// A repaint of the whole window (mitcad#4349, GitHub mitcad/Mitcad#1454):
// on native Wayland the title bar's window buttons, which Qt draws itself,
// ask the window for a new frame on hover (QWindow::requestUpdate), and Qt
// repaints the whole window for it. Such a request starts a round of its
// own, "after a repaint of the whole window", that forces no paint: it
// logs what that repaint painted and presented. Qt keeps an opaque widget
// (opaqueCover) as it was drawn and paints the rest, so the widgets inside
// an opaque one are not expected to be painted; but when the opaque
// widgets cover all of a window that holds the view's texture, Qt clears
// the whole window and still leaves them unpainted: the Start page went
// blank over the view. The round then expects every widget shown and adds
// "opaque widgets cover the whole window: startPage". One such round per
// run for each set of widgets shown and covering widgets, so hovering does
// not fill the log.
#pragma once

#include <QObject>
#include <QPointer>
#include <QRegion>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QTimer>

#include <vector>

class QOpenGLWidget;
class QWidget;
class QWindow;

namespace mitcad {

class PaintWatch : public QObject {
  Q_OBJECT

public:
  // How long an arming waits for the paints and the frame.
  static constexpr int kCheckMs = 5000;

  // `view`: the 3D view the window composes the widgets with; null where no
  // frame is presented through it (a headless test): a paint then counts as
  // presented.
  explicit PaintWatch(QOpenGLWidget* view, QObject* parent = nullptr);
  ~PaintWatch() override;
  PaintWatch(const PaintWatch&) = delete;
  PaintWatch& operator=(const PaintWatch&) = delete;

  // `widget` (and the widgets in it) logged as `name`; a widget given again
  // keeps its first name.
  void watch(QWidget* widget, const QString& name);
  // A new round (`reason`: "after the Start page was left"), once the
  // layouts queued before it have run.
  void arm(const QString& reason);
  // The last round's result in this run, for a report's diagnostics
  // (mitcad#3565): "after the Start page was left: painted, not presented:
  // toolbar panel, title row", the widgets by name without their places;
  // empty before the first round ends.
  static QString lastCheck();
  // Whether a round runs (between its start and its "Paint check" line).
  bool running() const { return m_armed; }
  // Asks the window for a frame of its own (QWindow::requestUpdate), as the
  // title bar's buttons do on hover on native Wayland, so that Qt repaints
  // the whole window; the rounds seen before are forgotten, so the request
  // starts a round "after a repaint of the whole window" even for widgets
  // already checked so (the test driver's window-repaint step, mitcad#4388).
  // False when the window has no native window yet.
  bool requestWindowRepaint();

  // Whether Qt counts `widget` as painting all of itself opaque, so that a
  // repaint of what is under it leaves it as it was drawn (Qt's own rule:
  // Qt::WA_OpaquePaintEvent or Qt::WA_PaintOnScreen, an auto-filled
  // background of an opaque brush, a window's opaque Window brush unless
  // Qt::WA_NoSystemBackground; never with a graphics effect).
  static bool paintsOpaque(const QWidget* widget);
  // The part of `widget` (its own coordinates) that its shown opaque
  // descendants cover, as Qt takes it out of a repaint of `widget`: each
  // opaque child whole (within its mask), else that child's own opaque
  // descendants. `covering` gets the opaque widgets, outermost ones only.
  static QRegion opaqueChildren(const QWidget* widget, std::vector<const QWidget*>* covering = nullptr);
  // The opaque widgets that together cover all of `window` (outermost
  // ones only), empty when some of it is not covered. Qt clears such a
  // window as a whole when it is repainted as a whole and has a widget that
  // draws into a texture (the 3D view), but paints none of them again.
  static std::vector<const QWidget*> opaqueCover(const QWidget* window);

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  struct Entry {
    QPointer<QWidget> widget;
    QString name;
    bool expected = false; // shown at the arming, or painted since
    bool painted = false;
    bool presented = false;
  };

  // `repaint`: the watched widgets are repainted (an arming); otherwise the
  // round only sees what the window paints by itself (a repaint of the
  // whole window).
  void start(const QString& reason, bool repaint = true);
  void watchWindowRepaints();
  void windowRepaintRequested();
  QString widgetName(const QWidget* widget) const;
  void painted(QWidget* widget);
  void framePresented();
  void finishIfDone();
  void finish();
  void logExposure();
  QString windowText() const;
  // The window the view (or else the first watched widget) is in.
  const QWidget* topWidget() const;
  QWindow* viewWindow() const;

  QPointer<QOpenGLWidget> m_view;
  std::vector<Entry> m_entries;
  QString m_reason;
  bool m_armed = false;
  bool m_filtering = false;
  // The exposure last logged, -1 none yet.
  int m_exposed = -1;
  QTimer m_check;
  // The window whose update requests start a round (windowRepaintRequested).
  QPointer<QWindow> m_repaintWindow;
  // The widgets that cover the whole window at the round's start, by name
  // (opaqueCover); empty when the window is not covered.
  QStringList m_cover;
  // The repaint rounds this run had: the widgets shown and covering.
  QSet<QString> m_repaintRounds;
};

} // namespace mitcad
