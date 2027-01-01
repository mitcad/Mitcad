// SPDX-License-Identifier: MIT
// A design's windows that go and come with its tab (mitcad#6691, GitHub
// mitcad/Mitcad#1932): the modeless windows beside the design's page
// (Parameters, Configurations, Materials, …) are top-level windows, so a
// tab chosen in the document window hides the page and not them. Each is
// marked where it is made; the page hides those that are open when another
// design takes its place and shows the same ones again, at their places,
// when it is shown again (MainWindow::setPageWindowsShown), as the Docked
// layout's floating docks do (mitcad#3634).
//
// A window hidden this way is not closed: its hideEvent asks
// hiddenWithDesign() before it does what its closing does. Qt Widgets only,
// so that the unit test design_windows runs it on plain dialogs.
#pragma once

#include <functional>
#include <vector>

#include <QList>
#include <QMetaObject>
#include <QPoint>
#include <QPointer>
#include <QRect>
#include <QSize>
#include <QString>
#include <QStringList>

class QWidget;

namespace mitcad {

// Marks `window`, whose parent is the design's page or in it, as one that
// goes and comes with the design; `logName` names it in the log.
void markDesignWindow(QWidget* window, const QString& logName);

// Whether `window` is hidden with its design: from its hide event until it
// is shown again or closed for good.
bool hiddenWithDesign(const QWidget* window);

// Hides `window` for good, also while it is hidden with its design: it does
// not come back with the design's tab.
void closeDesignWindow(QWidget* window);

// Keeps marked `window` on the screen while another design is shown in its
// page's place, or lets it go with its page again (mitcad#8100: Keep visible
// in the Parameters window). One hidden already stays hidden until its page
// is shown.
void keepDesignWindow(QWidget* window, bool keep);
bool designWindowKept(const QWidget* window);

// Where a window that would open at `window` goes so that it does not cover
// one of `others` (mitcad#8100): its own place while it covers no more than
// half of each, else beside, below or above one of them within `available`,
// where it covers the least; without such a place `step` pixels down and
// right of them (or up and left), so that their title bars stay in sight.
// All are frames in the screen's coordinates.
QPoint placeBeside(const QRect& window, const QList<QRect>& others, const QRect& available, int step);
// Whether a window at `place` is `step` or more above or below each of `others`,
// so that no title bar lies on another.
bool titleBarsClear(const QPoint& place, const QList<QRect>& others, int step);

// How a window is shown: the application's shared dispatch (showDialog).
using PresentWindow = std::function<void(QWidget*)>;

// Shows `window` in front, the keyboard left where it is.
void showWithoutActivating(QWidget* window, const PresentWindow& present);

// The windows one page has hidden.
class DesignWindows {
public:
  // Hides the marked windows of `page` that are open and not kept visible
  // (keepDesignWindow); their log names. Again while the page is hidden: one
  // no longer kept goes too, and comes back with the others.
  QStringList hide(const QWidget* page);
  // Shows again those hide() hid, at their places and sizes, except the
  // ones closed meanwhile; their log names. A window that keeps its own
  // place across openings (Parameters, mitcad#6043) takes that one as it
  // shows.
  QStringList show(const PresentWindow& present);

private:
  struct Hidden {
    QPointer<QWidget> window;
    QPoint place;
    QSize size;
    QMetaObject::Connection finished;
  };
  std::vector<Hidden> m_hidden;
};

} // namespace mitcad
