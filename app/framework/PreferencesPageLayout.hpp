// SPDX-License-Identifier: MIT
#pragma once

// What a Preferences page whose list takes the page's height logs for the
// UI tests once it is laid out (mitcad#1394): the list's height and how far
// the page's last line ends above the bottom of the area its window gives
// the page. With MITCAD_TEST_PREFERENCES_SHOTS naming a folder, a picture of
// the window goes there too.

#include <algorithm>

#include <QDebug>
#include <QDir>
#include <QEvent>
#include <QFrame>
#include <QLayout>
#include <QMargins>
#include <QPixmap>
#include <QPoint>
#include <QResizeEvent>
#include <QScrollArea>
#include <QScrollBar>
#include <QShowEvent>
#include <QSize>
#include <QStackedWidget>
#include <QString>
#include <QWidget>
#include <QtGlobal>

#include "../mcp/LogNames.hpp"

namespace mitcad {

// A page of the Preferences dialog or the Settings window (mitcad#1400):
// its minimum height is what its layout needs at the width its window
// shows it in. Qt's minimum size counts a word-wrapped label as one line,
// so a window made as low as it goes squeezed a page whose labels wrap to
// more lines than that, and the list that takes the page's spare height
// (mitcad#1394) then did not get all of it.
class PreferencesPageContent : public QWidget {
public:
  using QWidget::QWidget;
  QSize minimumSizeHint() const override {
    QSize size = QWidget::minimumSizeHint();
    // The width the page's holder (the dialog's stack, the Settings
    // window's pane with its margins) lays it out in, once the holder is
    // shown: a page shown for the first time still has the width it was
    // made with.
    const QWidget* holder = parentWidget();
    if (layout() == nullptr || !layout()->hasHeightForWidth() || holder == nullptr || !holder->isVisible()) {
      return size;
    }
    // A stack lays its page over its whole contents (its layout's margins
    // are not used); a pane within its layout's margins.
    int width = holder->contentsRect().width();
    if (qobject_cast<const QStackedWidget*>(holder) == nullptr && holder->layout() != nullptr) {
      const QMargins margins = holder->layout()->contentsMargins();
      width -= margins.left() + margins.right();
    }
    if (width > 0) size.setHeight(std::max(size.height(), layout()->totalMinimumHeightForWidth(width)));
    return size;
  }

protected:
  void showEvent(QShowEvent* event) override {
    QWidget::showEvent(event);
    updateGeometry();
  }
  void resizeEvent(QResizeEvent* event) override {
    QWidget::resizeEvent(event);
    if (event->size().width() != event->oldSize().width()) updateGeometry();
  }
};

// The most height the Preferences dialog and the Settings window open at:
// what a 1366 x 768 screen shows below a title bar and above a taskbar
// (mitcad#25, mitcad#3285; the Settings window since mitcad#4770). A taller
// page scrolls (PreferencesPageScroll).
constexpr int kPreferencesFitHeight = 690;

// A page of the Preferences dialog, or a pane of the Settings window
// (mitcad#4770), in a scroll area of its own (mitcad#3285):
// the dialog opens no higher than a 1366 x 768 screen shows (mitcad#25,
// the Preferences tests' 1366 x 690), however many rows its pages gain. Up
// to setMostHeight the page asks for its own height and shows whole; a
// page taller than that scrolls up and down, never sideways: it asks for
// its own width, with room for the scroll bar, and at the least for what its
// rows need when they wrap (reflowPreferencesPage, mitcad#8166). The page is laid out at the
// area's width and takes the area's height when the window is made taller
// (the pages whose list takes the spare height, mitcad#1394). The Settings
// window's minimum is the page's own up to the same limit; in the dialog
// the page gives way (setYieldsHeight, mitcad#8157). The area is the
// page's area for logPreferencesPageLayout (a child of the dialog's stack).
class PreferencesPageScroll : public QScrollArea {
public:
  explicit PreferencesPageScroll(QWidget* page, QWidget* parent = nullptr) : QScrollArea(parent) {
    setObjectName(QStringLiteral("preferencesPageScroll"));
    // Shape and shadow: with a shadow left, a style that draws the frame
    // around the contents only (macOS) keeps a space beside the scroll bar,
    // which the page's width does not count.
    setFrameStyle(QFrame::NoFrame);
    setWidgetResizable(true);
    setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    setVerticalScrollBarPolicy(Qt::ScrollBarAsNeeded);
    setWidget(page);
    // The page's own geometry changes (PreferencesPageContent's minimum at
    // the width it is shown at) reach the viewport, which has no layout:
    // passed on, so that the window's minimum follows them.
    viewport()->installEventFilter(this);
  }
  // The most height the page asks for; more scrolls.
  void setMostHeight(int height) {
    m_mostHeight = std::max(1, height);
    updateGeometry();
  }
  // Whether the area may be made lower than the page needs, which then
  // scrolls: the window fits a low screen and can be made low by hand, its
  // buttons in sight (mitcad#8157). The height asked for stays the page's.
  void setYieldsHeight(bool yields) {
    m_yieldsHeight = yields;
    updateGeometry();
  }
  // The least height that shows the page as the window opens with it: whole,
  // or as much of it as setMostHeight allows.
  int wholeHeight() const { return leastOfPage().height(); }
  QSize sizeHint() const override { return fitted(widget() != nullptr ? widget()->sizeHint() : QSize(0, 0)); }
  QSize minimumSizeHint() const override {
    QSize least = leastOfPage();
    if (m_yieldsHeight) {
      least.setHeight(std::min(least.height(), QScrollArea::minimumSizeHint().height()));
    }
    return least;
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == viewport() && event->type() == QEvent::LayoutRequest) {
      updateGeometry();
    }
    return QScrollArea::eventFilter(watched, event);
  }

private:
  QSize leastOfPage() const { return fitted(widget() != nullptr ? widget()->minimumSizeHint() : QSize(0, 0)); }
  QSize fitted(const QSize& page) const {
    // The scroll bar's own width, which the area takes from the page: a style
    // may answer otherwise for the area.
    const int bar = verticalScrollBar()->sizeHint().width();
    return QSize(std::max(0, page.width()) + bar, std::min(std::max(0, page.height()), m_mostHeight));
  }
  int m_mostHeight = QWIDGETSIZE_MAX;
  bool m_yieldsHeight = false;
};

// The inset of a Preferences group whose contents would otherwise run to
// its frame (mitcad#2561, GitHub mitcad/Mitcad#738: Navigation's tabs,
// whose controls stood against the group's border): the style's layout
// margins, the ones a form in every other group keeps between its
// controls and the frame. Under a group's title (`titled`: the dialog's
// framed group) there is no top margin: the title already stands between
// the frame and the contents there, and Navigation, the tallest page, keeps
// the height the dialog must fit a 1366 x 768 screen with (mitcad#1751).
// In the Settings window's pane (`titled` false) the group is a plain area,
// inset on every side as the other pages' plain areas are.
inline void insetPreferencesGroup(QLayout* layout, bool titled) {
  QMargins inset = layout->contentsMargins();
  if (titled) inset.setTop(0);
  layout->setContentsMargins(inset);
}

// The page of the window's stack that holds `page` (the Preferences
// dialog's or the Settings window's), or `page` itself outside one.
inline QWidget* preferencesPageArea(QWidget* page) {
  QWidget* area = page->parentWidget();
  while (area != nullptr && area->parentWidget() != nullptr &&
         qobject_cast<QStackedWidget*>(area->parentWidget()) == nullptr) {
    area = area->parentWidget();
  }
  return area != nullptr ? area : page;
}

// Logs "<what> N high, its last line G above the bottom of its area A
// high" for `list` and the page's `last` widget, and saves the window as
// <shot>-<A>.png in MITCAD_TEST_PREFERENCES_SHOTS's folder when it names one.
inline void logPreferencesPageLayout(QWidget* page, const QString& what, const QWidget* list, const QWidget* last,
                                     const QString& shot) {
  QWidget* area = preferencesPageArea(page);
  const int bottom = last->mapTo(area, QPoint(0, last->height())).y();
  qDebug().noquote() << QStringLiteral("%1 %2 high, its last line %3 above the bottom of its area %4 high")
                            .arg(what)
                            .arg(list->height())
                            .arg(area->height() - bottom)
                            .arg(area->height());
  const QString folder = qEnvironmentVariable("MITCAD_TEST_PREFERENCES_SHOTS");
  if (!folder.isEmpty()) {
    QDir().mkpath(folder);
    const QString path = QDir(folder).filePath(QStringLiteral("%1-%2.png").arg(shot).arg(area->height()));
    if (!page->window()->grab().save(path)) {
      qWarning().noquote() << QStringLiteral("Preferences picture not saved: %1").arg(logname::file(path));
    }
  }
}

} // namespace mitcad
