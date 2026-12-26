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

#include <QMetaObject>
#include <QPoint>
#include <QPointer>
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

// How a window is shown: the application's shared dispatch (showDialog).
using PresentWindow = std::function<void(QWidget*)>;

// Shows `window` in front, the keyboard left where it is.
void showWithoutActivating(QWidget* window, const PresentWindow& present);

// The windows one page has hidden.
class DesignWindows {
public:
  // Hides the marked windows of `page` that are open; their log names.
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
