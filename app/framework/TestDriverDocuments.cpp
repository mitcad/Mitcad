// SPDX-License-Identifier: MIT
// Real portable document-frame input and observations (mitcad#1172).
#include "TestDriver.hpp"
#include "GlassCard.hpp"
#include "MainWindow.hpp"
#include "DocumentFrame.hpp"
#include "OcctViewer.hpp"
#include "WindowManager.hpp"
#include "CommandPanel.hpp"
#include "CommandSession.hpp"

#include <QApplication>
#include <QContextMenuEvent>
#include <QDragEnterEvent>
#include <QDragMoveEvent>
#include <QDropEvent>
#include <QElapsedTimer>
#include <QListWidget>
#include <QMimeData>
#include <QMouseEvent>
#include <QOpenGLWidget>
#include <QPointer>
#include <QRegularExpression>
#include <QSet>
#include <QTabBar>
#include <QtLogging>
#include <algorithm>
#include <cmath>
#include <initializer_list>
#include <memory>
#include <type_traits>

namespace mitcad {
namespace {
QTabBar* tabsOf(DocumentFrame* frame) {
  return frame ? frame->findChild<QTabBar*>(QStringLiteral("documentTabs")) : nullptr;
}

bool liveBar(QTabBar* tabs) {
  return tabs && tabs->isVisible() && tabs->isEnabled() && tabs->window()->isVisible();
}

// The frame is shown, and its tab bar is shown exactly when the frame's
// policy shows tabs for its documents (one document: no tab bar, but in a
// Floating title row, mitcad#1990, where each design is a tab).
bool barAsPolicy(DocumentFrame* frame, QTabBar* tabs) {
  if (!frame || !tabs || !frame->isVisible()) return false;
  return frame->showsTabs() ? liveBar(tabs) : tabs->isHidden();
}

template<class Event> auto dragPosition(const QPoint& point) {
  // Retain Qt 6.8 support while using the non-deprecated overload on newer Qt.
  if constexpr (std::is_constructible_v<Event, QPointF, Qt::DropActions, const QMimeData*,
                                        Qt::MouseButtons, Qt::KeyboardModifiers>) return QPointF(point);
  else return point;
}
} // namespace

bool TestDriver::runDocumentFrameStep(const QString& name, const QStringList& a, int line) {
  const bool matches = name.startsWith(QLatin1String("document-tab-")) ||
                       name.startsWith(QLatin1String("expect-document-frame-")) ||
                       name == QLatin1String("observe-document-frame-close-all") ||
                       name == QLatin1String("expect-document-hidden-quiet");
  if (!matches) return false;
  auto* current = qobject_cast<MainWindow*>(m_main.data());
  QPointer<DocumentFrame> frame = DocumentFrame::containing(current);
  QPointer<QTabBar> tabs = tabsOf(frame);
  // Expectations also hold for a frame with one document and no tab bar
  // (Docked), and a drop needs only the destination's bar; other tab input
  // needs this frame's shown bar.
  const bool ownBar = !name.startsWith(QLatin1String("expect-document-")) && name != QLatin1String("document-tab-drop");
  if (!frame || !tabs || (ownBar ? !liveBar(tabs) : !frame->isVisible())) {
    fail(line, QStringLiteral("%1 requires a visible portable document frame%2").arg(name, ownBar ? QStringLiteral(" and tab bar") : QString()));
    return true;
  }
  const auto indexOf = [this, line, tabs](const QString& text, int& index) {
    bool ok = false;
    index = text.toInt(&ok);
    if (!ok || index < 0 || !tabs || index >= tabs->count() || !tabs->isTabVisible(index) ||
        !tabs->isTabEnabled(index) || !tabs->rect().contains(tabs->tabRect(index).center())) {
      fail(line, QStringLiteral("no visible enabled document tab at index '%1'").arg(text));
      return false;
    }
    return true;
  };
  if (name == QLatin1String("observe-document-frame-close-all")) {
    QPointer<WindowManager> manager = WindowManager::instance();
    if (!manager || manager->windows().size() != frame->documents().size()) {
      fail(line, QStringLiteral("Close All process observation requires all documents in this frame")); return true;
    }
    struct Closes { QSet<MainWindow*> remaining; int count = 0; QMetaObject::Connection connection; };
    auto closes = std::make_shared<Closes>();
    for (MainWindow* document : frame->documents()) closes->remaining.insert(document);
    closes->count = int(closes->remaining.size());
    closes->connection = connect(manager, &WindowManager::windowRemoved, this,
                                [this, closes, manager, line](MainWindow* document) {
      closes->remaining.remove(document);
      if (!closes->remaining.isEmpty()) return;
      disconnect(closes->connection);
      if (!manager || !manager->windows().isEmpty()) {
        fail(line, QStringLiteral("Close All left documents in the process registry"));
      } else qInfo().noquote() << QStringLiteral("TestDriver: observed Close All: %1 accepted document closes, empty process registry")
                                     .arg(closes->count);
    });
  } else if (name == QLatin1String("expect-document-frame-tabs")) {
    bool ok = false;
    const int expected = a.at(0).toInt(&ok);
    if (!ok || expected < 1) { fail(line, QStringLiteral("expected a positive document tab count")); return true; }
    whenReady([this, expected] {
      auto* document = qobject_cast<MainWindow*>(m_main.data());
      auto* host = DocumentFrame::containing(document);
      auto* bar = tabsOf(host);
      m_waitDetail = QStringLiteral("actual bar %1 tabs, stack %2 documents")
          .arg(bar ? bar->count() : -1).arg(host ? host->documents().size() : -1);
      return barAsPolicy(host, bar) && bar->count() == expected && host->documents().size() == expected &&
             host->activeDocument() == document && bar->currentIndex() == host->documents().indexOf(document);
    }, 6, QStringLiteral("document frame did not show %1 tabs").arg(expected));
  } else if (name == QLatin1String("expect-document-frame-order")) {
    QList<QPointer<QWidget>> expected;
    for (const QString& capture : a) {
      const auto document = m_documentWindows.value(capture);
      if (!document) { fail(line, QStringLiteral("unknown or closed document capture '%1'").arg(capture)); return true; }
      expected.append(document);
    }
    whenReady([this, frame, tabs, expected] {
      if (!barAsPolicy(frame, tabs) || frame->documents().size() != expected.size() || tabs->count() != expected.size()) return false;
      const auto actual = frame->documents();
      for (qsizetype i = 0; i < expected.size(); ++i) {
        if (!expected.at(i) || actual.at(i) != expected.at(i).data() || !tabs->isTabVisible(int(i))) {
          m_waitDetail = QStringLiteral("document order differs at actual tab %1").arg(i);
          return false;
        }
      }
      return true;
    }, 6, QStringLiteral("actual document frame order differs from '%1'").arg(a.join(QLatin1Char(' '))));
  } else if (name == QLatin1String("document-tab-click") || name == QLatin1String("document-tab-click-now") ||
             name == QLatin1String("document-tab-context")) {
    int index = -1;
    if (!indexOf(a.at(0), index)) return true;
    const QPoint point = tabs->tabRect(index).center();
    if (name == QLatin1String("document-tab-context")) {
      queue([this, tabs, point, line] {
        if (!liveBar(tabs)) { fail(line, QStringLiteral("document tab bar disappeared before its context event")); return; }
        QContextMenuEvent event(QContextMenuEvent::Mouse, point, tabs->mapToGlobal(point));
        QCoreApplication::sendEvent(tabs, &event);
      });
    } else {
      const QString buttonName = a.size() > 1 ? a.at(1) : QStringLiteral("left");
      if (buttonName != QLatin1String("left") && buttonName != QLatin1String("middle")) {
        fail(line, QStringLiteral("document-tab-click <index> [left|middle]")); return true;
      }
      const Qt::MouseButton button = buttonName == QLatin1String("middle") ? Qt::MiddleButton : Qt::LeftButton;
      for (const bool press : {true, false}) queue([this, tabs, point, button, press, line] {
        if (!liveBar(tabs)) { fail(line, QStringLiteral("document tab bar disappeared during its click")); return; }
        QMouseEvent event(press ? QEvent::MouseButtonPress : QEvent::MouseButtonRelease,
                          QPointF(point), QPointF(tabs->mapToGlobal(point)), button,
                          press ? Qt::MouseButtons(button) : Qt::NoButton, Qt::NoModifier);
        QCoreApplication::sendEvent(tabs, &event);
      });
    }
  } else if (name == QLatin1String("document-tab-list-click")) {
    // A click on the open designs' list's line (mitcad#4515: Open Designs…
    // or a held Next Design) whose name matches the regular expression.
    const QRegularExpression re(a.at(0));
    if (!re.isValid()) { fail(line, QStringLiteral("bad regular expression '%1'").arg(a.at(0))); return true; }
    queue([this, re, line] {
      QWidget* popup = QApplication::activePopupWidget();
      auto* list = popup != nullptr ? popup->findChild<QListWidget*>(QStringLiteral("openDesignsListView")) : nullptr;
      if (list == nullptr) { fail(line, QStringLiteral("no open designs list is shown")); return; }
      QListWidgetItem* found = nullptr;
      for (int row = 0; row < list->count() && found == nullptr; ++row) {
        QListWidgetItem* item = list->item(row);
        if (!item->isHidden() && (item->flags() & Qt::ItemIsEnabled) && re.match(item->text()).hasMatch()) found = item;
      }
      if (found == nullptr) { fail(line, QStringLiteral("no line of the open designs list matches")); return; }
      list->scrollToItem(found);
      const QPoint point = list->visualItemRect(found).center();
      QPointer<QWidget> viewport = list->viewport();
      for (const bool press : {true, false}) {
        if (!viewport) return;
        QMouseEvent event(press ? QEvent::MouseButtonPress : QEvent::MouseButtonRelease, QPointF(point),
                          QPointF(viewport->mapToGlobal(point)), Qt::LeftButton,
                          press ? Qt::MouseButtons(Qt::LeftButton) : Qt::NoButton, Qt::NoModifier);
        QCoreApplication::sendEvent(viewport, &event);
      }
    });
  } else if (name == QLatin1String("expect-document-frame-list-button")) {
    // The open designs' ˅ after the tabs (mitcad#4515): "shown" wholly in
    // its window, beside the tab bar, or "hidden".
    const bool shown = a.at(0) == QLatin1String("shown");
    if (!shown && a.at(0) != QLatin1String("hidden")) {
      fail(line, QStringLiteral("expect-document-frame-list-button shown|hidden")); return true;
    }
    whenReady([this, frame, tabs, shown] {
      const auto* button = frame ? frame->findChild<QWidget*>(QStringLiteral("documentTabsList")) : nullptr;
      const bool visible = button != nullptr && button->isVisible();
      if (!shown) return !visible;
      if (!visible || !tabs || !button->isEnabled()) return false;
      const QWidget* window = button->window();
      const QRect place(button->mapTo(window, QPoint(0, 0)), button->size());
      const QRect bar(tabs->mapTo(window, QPoint(0, 0)), tabs->size());
      m_waitDetail = QStringLiteral("the button at %1..%2, the bar at %3..%4, the window %5 wide")
                         .arg(place.left()).arg(place.right()).arg(bar.left()).arg(bar.right()).arg(window->width());
      return window->rect().contains(place) && place.left() >= bar.right();
    }, 6, QStringLiteral("the open designs' list button is not %1").arg(a.at(0)));
  } else if (name == QLatin1String("expect-document-frame-tab-whole")) {
    // The tab wholly in sight in its bar, with its × (mitcad#4515).
    bool ok = false;
    const int index = a.at(0).toInt(&ok);
    if (!ok || index < 0) { fail(line, QStringLiteral("expect-document-frame-tab-whole <index>")); return true; }
    whenReady([this, tabs, index] {
      if (!tabs || index >= tabs->count()) return false;
      const QRect tab = tabs->tabRect(index);
      const QWidget* close = tabs->tabButton(index, QTabBar::RightSide);
      m_waitDetail = QStringLiteral("tab %1..%2 in a bar %3 wide").arg(tab.left()).arg(tab.right()).arg(tabs->width());
      return tabs->rect().contains(tab) && close != nullptr && close->isVisible() &&
             tabs->rect().contains(close->geometry());
    }, 6, QStringLiteral("document tab %1 is not wholly in sight").arg(index));
  } else if (name == QLatin1String("expect-document-frame-tab-name-whole")) {
    // The tab as wide as it asks for and its name drawn whole (mitcad#5570):
    // waits for it, so a tab left squeezed after a theme or font change, or
    // after the first design opened, fails.
    bool ok = false;
    const int index = a.at(0).toInt(&ok);
    if (!ok || index < 0) { fail(line, QStringLiteral("expect-document-frame-tab-name-whole <index>")); return true; }
    whenReady([this, frame, index] {
      if (!frame) return false;
      QString detail;
      const bool whole = frame->documentTabNameWhole(index, &detail);
      m_waitDetail = detail;
      if (whole) qInfo().noquote() << QStringLiteral("TestDriver: document tab %1 whole: %2").arg(index).arg(detail);
      return whole;
    }, 6, QStringLiteral("document tab %1 does not show its whole name").arg(index));
  } else if (name == QLatin1String("expect-document-frame-synced")) {
    // Every sign of the design in sight names the same one (mitcad#8175):
    // the tab, the page, the view that draws, the active window, the title
    // and each design's modified mark, with a command's panel or none.
    bool ok = false;
    const int wanted = a.at(0).toInt(&ok);
    const QString panel = a.at(1);
    const QStringList marks = a.mid(2);
    if (!ok || (panel != QLatin1String("panel") && panel != QLatin1String("none")) ||
        std::any_of(marks.begin(), marks.end(), [](const QString& mark) {
          return mark != QLatin1String("yes") && mark != QLatin1String("no");
        })) {
      fail(line, QStringLiteral("expect-document-frame-synced <index> panel|none <modified yes|no of each tab>...")); return true;
    }
    whenReady([this, frame, tabs, wanted, panel, marks] {
      if (!frame || !tabs) return false;
      const QList<MainWindow*> pages = frame->documents();
      if (pages.size() != marks.size() || wanted < 0 || wanted >= pages.size()) {
        m_waitDetail = QStringLiteral("the frame has %1 designs").arg(pages.size());
        return false;
      }
      MainWindow* shown = pages.at(wanted);
      QStringList wrong;
      if (tabs->currentIndex() != wanted) wrong << QStringLiteral("tab %1").arg(tabs->currentIndex());
      if (frame->activeDocument() != shown) wrong << QStringLiteral("page");
      if (!WindowManager::instance() || WindowManager::instance()->activeWindow() != shown) wrong << QStringLiteral("active window");
      if (frame->windowTitle() != shown->windowTitle()) wrong << QStringLiteral("title '%1'").arg(frame->windowTitle());
      if (frame->isWindowModified() != shown->isWindowModified()) wrong << QStringLiteral("title's modified mark");
      for (int i = 0; i < pages.size(); ++i) {
        const bool modified = marks.at(i) == QLatin1String("yes");
        const auto* view = pages.at(i)->findChild<OcctViewer*>();
        if (!view || view->documentVisible() != (i == wanted) || view->isVisible() != (i == wanted)) {
          wrong << QStringLiteral("view of tab %1").arg(i);
        }
        if (pages.at(i)->isWindowModified() != modified) wrong << QStringLiteral("modified flag of tab %1").arg(i);
        if (tabs->tabText(i).endsWith(QStringLiteral(" •")) != modified) wrong << QStringLiteral("mark on tab %1").arg(i);
      }
      const auto panels = shown->findChildren<CommandPanel*>();
      const bool open = std::any_of(panels.begin(), panels.end(), [](const CommandPanel* p) { return p->isVisible(); });
      if (open != (panel == QLatin1String("panel"))) wrong << QStringLiteral("command panel");
      if ((shown->documentSession().state().activeCommand != nullptr) != open) wrong << QStringLiteral("command");
      m_waitDetail = QStringLiteral("not of tab %1: %2").arg(wanted).arg(wrong.join(QStringLiteral(", ")));
      return wrong.isEmpty();
    }, 10, QStringLiteral("the tab, the view, the title, the marks and the command panel are not of one design"));
  } else if (name == QLatin1String("document-tab-close")) {
    // The tab's × (mitcad#2142): a press and a release on its close button.
    int index = -1;
    if (!indexOf(a.at(0), index)) return true;
    QPointer<QWidget> button = tabs->tabButton(index, QTabBar::RightSide);
    if (!button || !button->isVisible()) {
      fail(line, QStringLiteral("document tab %1 has no visible close button").arg(index)); return true;
    }
    const QPoint point = button->rect().center();
    for (const bool press : {true, false}) queue([this, button, point, press, line] {
      if (!button || !button->isVisible()) { fail(line, QStringLiteral("the tab's close button disappeared during its click")); return; }
      QMouseEvent event(press ? QEvent::MouseButtonPress : QEvent::MouseButtonRelease,
                        QPointF(point), QPointF(button->mapToGlobal(point)), Qt::LeftButton,
                        press ? Qt::MouseButtons(Qt::LeftButton) : Qt::NoButton, Qt::NoModifier);
      QCoreApplication::sendEvent(button, &event);
    });
  } else if (name == QLatin1String("expect-document-frame-design")) {
    // "open": the window shows a design; "none": the Start page with no
    // design or document tab and the Start title (mitcad#2142, mitcad#5671).
    const QString wanted = a.at(0);
    if (wanted != QLatin1String("open") && wanted != QLatin1String("none")) {
      fail(line, QStringLiteral("expect-document-frame-design open|none")); return true;
    }
    const bool none = wanted == QLatin1String("none");
    whenReady([this, none] {
      auto* document = qobject_cast<MainWindow*>(m_main.data());
      auto* host = DocumentFrame::containing(document);
      auto* bar = tabsOf(host);
      const bool open = document != nullptr && document->hasDesign();
      const QString title = host != nullptr ? host->windowTitle() : QString();
      m_waitDetail = QStringLiteral("actual design %1, tab bar %2, title '%3'")
                         .arg(open ? QStringLiteral("open") : QStringLiteral("none"),
                              bar != nullptr && bar->isVisible() ? QStringLiteral("shown") : QStringLiteral("hidden"),
                              title);
      if (document == nullptr || host == nullptr || !host->isVisible() || open == none) return false;
      const QString startTitle =
          QStringLiteral("%1[*] - MitCad %2").arg(MainWindow::tr("Start"), QApplication::applicationVersion());
      return !none || (bar != nullptr && bar->isHidden() && !host->showsTabs() && title == startTitle);
    }, 6, QStringLiteral("the window did not show %1").arg(none ? QStringLiteral("the Start page with no design open")
                                                                 : QStringLiteral("a design")));
  } else if (name == QLatin1String("document-tab-drag")) {
    int from = -1, to = -1;
    if (!indexOf(a.at(0), from) || !indexOf(a.at(1), to)) return true;
    if (from == to) { fail(line, QStringLiteral("document tab reorder requires different indices")); return true; }
    const QPoint start = tabs->tabRect(from).center();
    const QPoint end = tabs->tabRect(to).center();
    for (int step = 0; step <= 7; ++step) queue([this, tabs, start, end, step, line] {
      if (!liveBar(tabs)) { fail(line, QStringLiteral("document tab bar disappeared during its drag")); return; }
      const QPoint point = step == 7 ? end : start + (end - start) * step / 6;
      const auto type = step == 0 ? QEvent::MouseButtonPress : step == 7 ? QEvent::MouseButtonRelease : QEvent::MouseMove;
      QMouseEvent event(type, QPointF(point), QPointF(tabs->mapToGlobal(point)),
                        step == 0 || step == 7 ? Qt::LeftButton : Qt::NoButton,
                        step == 7 ? Qt::NoButton : Qt::LeftButton, Qt::NoModifier);
      QCoreApplication::sendEvent(tabs, &event);
    });
  } else if (name == QLatin1String("document-tab-drop")) {
    auto* document = qobject_cast<MainWindow*>(m_documentWindows.value(a.at(0)).data());
    auto* destination = qobject_cast<MainWindow*>(m_documentWindows.value(a.at(1)).data());
    auto* manager = WindowManager::instance();
    QPointer<QTabBar> destinationTabs = tabsOf(DocumentFrame::containing(destination));
    int index = -1;
    bool ok = false;
    index = a.at(2).toInt(&ok);
    if (!manager || !document || !destination || !liveBar(destinationTabs) || !ok || index < 0 || index >= destinationTabs->count()) {
      fail(line, QStringLiteral("document-tab-drop <document capture> <destination capture> <visible tab index>")); return true;
    }
    const QPoint point = destinationTabs->tabRect(index).center();
    auto mime = std::make_shared<QMimeData>();
    mime->setData("application/x-mitcad-document-window", manager->handle(document).toUtf8());
    queue([this, destinationTabs, point, mime, line] {
      if (!liveBar(destinationTabs)) { fail(line, QStringLiteral("destination tab bar disappeared")); return; }
      QDragEnterEvent enter(dragPosition<QDragEnterEvent>(point), Qt::MoveAction, mime.get(), Qt::LeftButton, Qt::NoModifier);
      QCoreApplication::sendEvent(destinationTabs, &enter);
      if (!enter.isAccepted()) { fail(line, QStringLiteral("real tab drag-enter refused the document MIME")); return; }
      QDragMoveEvent move(dragPosition<QDragMoveEvent>(point), Qt::MoveAction, mime.get(), Qt::LeftButton, Qt::NoModifier);
      QCoreApplication::sendEvent(destinationTabs, &move);
      QDropEvent drop(QPointF(point), Qt::MoveAction, mime.get(), Qt::LeftButton, Qt::NoModifier);
      QCoreApplication::sendEvent(destinationTabs, &drop);
      if (!drop.isAccepted()) fail(line, QStringLiteral("real tab drop refused the document MIME"));
    });
  } else if (name == QLatin1String("expect-document-hidden-quiet")) {
    auto* document = qobject_cast<MainWindow*>(m_documentWindows.value(a.at(0)).data());
    bool ok = false;
    const double seconds = a.at(1).toDouble(&ok);
    if (!document || !ok || !std::isfinite(seconds) || seconds < 0.2 || seconds > 5 ||
        document == current || document->viewerWidget()->documentVisible() || document->isVisible()) {
      fail(line, QStringLiteral("expect-document-hidden-quiet requires a hidden captured document and 0.2..5 seconds")); return true;
    }
    struct Observation {
      QPointer<MainWindow> document;
      QElapsedTimer clock;
      int frames = 0;
      QSet<QString> visibleCards;
      QMetaObject::Connection connection;
      void sampleCards() {
        if (!document) return;
        for (GlassCard* card : document->findChildren<GlassCard*>()) {
          if (card->isWindow() && card->isVisible()) visibleCards.insert(card->objectName());
        }
      }
    };
    auto observation = std::make_shared<Observation>();
    observation->document = document;
    observation->clock.start();
    observation->sampleCards();
    observation->connection = connect(document->viewerWidget(), &QOpenGLWidget::frameSwapped, this,
                                     [observation] { ++observation->frames; });
    whenReady([observation, seconds] {
      observation->sampleCards();
      return observation->clock.elapsed() >= qint64(seconds * 1000);
    }, seconds + 2,
              QStringLiteral("hidden document observation did not complete"), [this, observation, line] {
      disconnect(observation->connection);
      if (!observation->document || observation->frames != 0 || observation->document->viewerWidget()->documentVisible() ||
          observation->document->isVisible()) {
        fail(line, QStringLiteral("hidden document rendered %1 actual frameSwapped events").arg(observation->frames));
      } else if (!observation->visibleCards.isEmpty()) {
        fail(line, QStringLiteral("hidden document showed native card windows: %1")
                       .arg(QStringList(observation->visibleCards.values()).join(QStringLiteral(", "))));
      } else qInfo().noquote() << QStringLiteral("TestDriver: hidden document quiet: %1 ms, 0 frameSwapped events, 0 visible native card windows")
                                     .arg(observation->clock.elapsed());
    });
  } else return false;
  return true;
}
// This file's steps (mitcad#2173): their specs, run by its run function before the others.
namespace {

const TestDriver::StepSpec kStepSpecs[] = {
    // Portable document frame input/observations (mitcad#1172).
    {"expect-document-frame-tabs", 1, 1, TestDriver::kIdle},
    {"expect-document-frame-order", 1, -1, TestDriver::kIdle},
    {"document-tab-click", 1, 2, TestDriver::kInputOfMain},
    {"document-tab-click-now", 1, 2, TestDriver::kPlain},
    {"document-tab-drag", 2, 2, TestDriver::kInputOfMain},
    {"document-tab-context", 1, 1, TestDriver::kInputOfMain},
    {"document-tab-drop", 3, 3, TestDriver::kInputOfMain},
    {"expect-document-hidden-quiet", 2, 2, TestDriver::kIdle},
    {"observe-document-frame-close-all", 0, 0, TestDriver::kIdle},
    // The last design closed (mitcad#2142, TestDriverDocuments.cpp): a
    // document tab's × clicked, and whether the window shows a design or
    // the Start page with no design open.
    {"document-tab-close", 1, 1, TestDriver::kInputOfMain},
    {"expect-document-frame-design", 1, 1, TestDriver::kIdle},
    {"expect-document-frame-synced", 3, -1, TestDriver::kIdle},
    // The open designs' list (mitcad#4515): a click on a line by its name,
    // and a tab wholly in sight in the row.
    {"document-tab-list-click", 1, 1, TestDriver::kInputOfMain},
    {"expect-document-frame-tab-whole", 1, 1, TestDriver::kIdle},
    {"expect-document-frame-list-button", 1, 1, TestDriver::kIdle},
    // A design's tab as wide as it asks for, its name whole (mitcad#5570).
    {"expect-document-frame-tab-name-whole", 1, 1, TestDriver::kIdle},
};

} // namespace

const TestDriver::StepArea TestDriver::kDocumentFrameSteps{
    kStepSpecs, std::size(kStepSpecs), nullptr};

} // namespace mitcad
