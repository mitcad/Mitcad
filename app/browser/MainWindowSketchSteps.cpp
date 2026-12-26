// SPDX-License-Identifier: MIT
// A sketch's work steps above the timeline (mitcad#5214, GitHub
// mitcad/Mitcad#1705; app/COMMANDS-2.md "The sketch's work steps in the
// timeline's place", docs/user-guide.md "The timeline"). Preferences ›
// Display › Sketch steps: In place of the timeline (the default) keeps
// today's behaviour (MainWindow::updateTimelinePlace shows the step list in
// the timeline's place while a sketch is edited). Above the timeline:
//
// - While a sketch is edited the timeline stays in its place, its cell (or
//   History list row) marked as selected (TimelineWidget::setEditedFeature)
//   and the timeline read-only (TimelineWidget::setReadOnly: hover and
//   tooltips work, nothing is edited, selected, dragged or rolled back).
//   The step list itself (the edited sketch's SketchItemList, with all its
//   behaviour) is above the timeline: for the strip in the design window a
//   capsule card over the view right above the timeline's card or dock
//   ("sketchStepsAbove"), centred over the sketch's cell and moved left or
//   right where the timeline's ends or the view leave no room; for the
//   History list, and for a strip in a window of its own, a room at the top
//   of the timeline's place (over its buttons' row, the card or panel
//   keeping its size; a window of its own grows by it and gets its height
//   back after). So the Docked panel and the Floating card keep their
//   height, and the view its size and scale.
// - Outside sketch mode, a 2D sketch's steps show in a card above its cell
//   or row ("sketchStepsPreview", a list that opens on hover: the cards'
//   template, the sketch's name its title) while the pointer rests on it
//   (TimelineWidget::sketchStepsRequested), and while it is the one sketch
//   selected in the timeline (a click on its cell counts, also when it was
//   selected already). It goes a moment after the pointer left both the
//   cell and the card unless the sketch was selected while it showed, and
//   when the selection changes. For reading only (SketchItemList's Preview
//   mode): the pointer over a step marks its curves and points in the view
//   while the sketch is shown; a click enters no sketch mode.
// - For the History list that card is at the top of the list, above its
//   buttons' row, as wide as the list and up to two rows high (more scroll),
//   never over its rows, buttons or marker (mitcad#5817, GitHub
//   mitcad/Mitcad#1829; placeSketchStepsPreviewOnList): in the design
//   window over the panel's title and what is above it (the Browser's
//   lowest rows); in a window of its own in a room at the top of the
//   timeline's place, the window growing upward by it so that the buttons'
//   row and the rows stay where they are on the screen, and getting its
//   place back when the card goes. Nothing under a resting pointer moves
//   when the card comes or goes. A selection's card comes after a
//   double-click's time, so that a double-click that opens the sketch (in
//   the list or the Browser) finds no card in its way.
//
// Logged for the UI tests: "Sketch steps of Sketch2 above the timeline
// (over the view)" or "(at the top of the timeline's place)" while editing,
// "Sketch steps above the timeline: none" when that ends, "Sketch steps of
// Sketch2 above the timeline (hover)" and "(selected)" for the card,
// "Sketch steps above the timeline hidden" when it goes, and "Sketch steps
// above at x,y wxh" (the editing card or room, in the window's
// coordinates) when it moves; the lists log their cells as
// SketchItemList says. For the History list's card also "Sketch steps
// preview at x,y wxh (bottom b)" (in the coordinates of the window it is
// in) when it moves, and in a window of its own "Sketch steps preview room
// 96 px at the top of the timeline's place" and "Sketch steps preview room:
// none".
#include "../MainWindow.hpp"

#include <algorithm>
#include <exception>
#include <functional>
#include <utility>

#include <QCursor>
#include <QEvent>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QMargins>
#include <QScreen>
#include <QStackedWidget>
#include <QStyle>
#include <QStyleHints>
#include <QTimer>
#include <QtLogging>

#include "../OcctViewer.hpp"
#include "../framework/ChromeStyle.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/TestSync.hpp"
#include "../sketch/SketchController.hpp"
#include "../sketch/SketchItemList.hpp"
#include "BrowserController.hpp"
#include "BrowserPreferences.hpp"
#include "TimelineWidget.hpp"

namespace mitcad {

namespace {

// Between the timeline and the steps above it, and between a cell and its
// card.
constexpr int kGap = 4;
// Rows of cells above the timeline and in the card; more scroll.
constexpr int kAboveRows = 2;
constexpr int kPreviewRows = 3;
// The card's cells in a row at most, and at least its width for.
constexpr int kPreviewWidestCells = 12;
constexpr int kPreviewLeastCells = 4;
// How long the card stays after the pointer left the cell or the card:
// time to move from the cell up into the card.
constexpr int kPreviewClosingMs = 450;
// The room around the cells in the cards.
const QMargins kAboveMargins(8, 4, 8, 4);
const QMargins kPreviewMargins(8, 4, 8, 8);

const QString kHover = QStringLiteral("hover");
const QString kSelected = QStringLiteral("selected");

// Calls `seen` with each of `types` a widget gets.
class EventWatch : public QObject {
public:
  EventWatch(QWidget* widget, QList<QEvent::Type> types, std::function<void(QEvent::Type)> seen)
      : QObject(widget), m_types(std::move(types)), m_seen(std::move(seen)) {
    widget->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (m_types.contains(event->type())) {
      m_seen(event->type());
    }
    return QObject::eventFilter(watched, event);
  }

private:
  QList<QEvent::Type> m_types;
  std::function<void(QEvent::Type)> m_seen;
};

// The rows `count` cells of `cell` take in `width`: at least one, at most
// `most`.
int rowsFor(int count, int width, const QSize& cell, int most) {
  const int perRow = std::max(1, width / std::max(1, cell.width()));
  return std::clamp((std::max(1, count) + perRow - 1) / perRow, 1, most);
}

// The room a step list needs beside its cells: its vertical scroll bar's
// width and a little more. A list as wide as its cells alone wrapped its
// last cell onto a second row while it was laid out (the scroll bar coming
// for that row took the width), out of sight in a card one row high.
int listSlack(const QWidget* list) {
  return list->style()->pixelMetric(QStyle::PM_ScrollBarExtent, nullptr, list) + 4;
}

QString rectText(const QRect& rect) {
  return QStringLiteral("%1,%2 %3x%4").arg(rect.x()).arg(rect.y()).arg(rect.width()).arg(rect.height());
}

} // namespace

void MainWindow::installSketchSteps() {
  if (m_controller == nullptr || m_timelinePlace == nullptr || m_sketchItems == nullptr) {
    return;
  }
  TimelineWidget* timeline = m_controller->timeline();
  // Every window follows a change at once, while a sketch is edited too.
  connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::sketchStepsPlaceChanged, this,
          [this] {
            hideSketchStepsPreview();
            updateTimelinePlace();
          });
  // The strip or the History list: the steps move between the view and
  // the place's top room, once the timeline is placed for it.
  connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::timelinePresentationChanged, this,
          [this] {
            hideSketchStepsPreview();
            TestSync::singleShot(0, this, [this] { placeSketchStepsAbove(); });
          });
  // The timeline's signals to this window are cut first in ~MainWindow
  // (releaseSketchSteps, mitcad#5371), not after the members at QObject's
  // teardown.
  m_stepsConnections << connect(timeline, &TimelineWidget::sketchStepsRequested, this,
                                &MainWindow::requestSketchSteps);
  m_stepsConnections << connect(timeline, &TimelineWidget::sketchHoverLeft, this,
                                &MainWindow::sketchStepsPreviewLeft);
  m_stepsConnections << connect(timeline, &TimelineWidget::selectedFeaturesChanged, this,
                                &MainWindow::followSketchStepsSelection);
  // A click on a sketch's cell selects it for its steps also when it was
  // selected already (the selection then does not change).
  m_stepsConnections << connect(timeline, &TimelineWidget::featuresClicked, this,
                                &MainWindow::followSketchStepsSelection);
  m_stepsConnections << connect(timeline, &TimelineWidget::cellsMoved, this, [this] {
    placeSketchStepsAbove();
    // The History list's card stays at the top of the list while its rows
    // scroll (mitcad#5817).
    if (m_stepsPreviewCard != nullptr && m_stepsPreviewCard->isShown() && m_controller != nullptr &&
        m_controller->timeline()->presentation() == TimelineWidget::Presentation::List) {
      placeSketchStepsPreview();
      return;
    }
    // The card follows its cell; scrolled out of sight, it goes.
    if (m_stepsPreviewCard != nullptr && m_stepsPreviewCard->isShown() && m_controller != nullptr) {
      const QRect anchor = m_controller->timeline()->featureAnchor(m_stepsPreviewSketch);
      if (anchor.isEmpty()) {
        hideSketchStepsPreview();
      } else {
        m_stepsPreviewAnchor = anchor;
        placeSketchStepsPreview();
      }
    }
  });
  // Placed again when the timeline's place moves in its window, or into
  // another window (Timeline in Separate Window), and when the timeline is
  // shown or hidden (View › Panels › Timeline).
  // Both are owned by the widgets they watch, which may outlive the
  // window's members (the timeline in a window of its own): they go first
  // in ~MainWindow (releaseSketchSteps, mitcad#5371).
  m_stepsWatches << new PlaceWatcher(m_timelinePlace, [this] {
    placeSketchStepsAbove();
    // The History list's card follows the list's place and width
    // (mitcad#5817); the list moved into another window, it goes.
    if (m_stepsPreviewCard != nullptr && m_stepsPreviewCard->isShown() && m_controller != nullptr &&
        m_controller->timeline()->presentation() == TimelineWidget::Presentation::List) {
      if (m_stepsPreviewCard->parentWidget() != sketchStepsPreviewHost()) {
        hideSketchStepsPreview();
      } else {
        placeSketchStepsPreview();
      }
    }
  });
  m_stepsWatches << new EventWatch(timeline, {QEvent::Show, QEvent::Hide}, [this](QEvent::Type type) {
    if (type == QEvent::Hide) {
      hideSketchStepsPreview();
    }
    TestSync::singleShot(0, this, [this] { placeSketchStepsAbove(); });
  });
  m_stepsPreviewHide = new QTimer(this);
  m_stepsPreviewHide->setSingleShot(true);
  m_stepsPreviewHide->setInterval(kPreviewClosingMs);
  TestSync::watch(m_stepsPreviewHide);
  connect(m_stepsPreviewHide, &QTimer::timeout, this, [this] {
    if (m_controller == nullptr || m_stepsPreviewCard == nullptr) {
      return;
    }
    // The pointer on the card keeps it (its leaving starts the wait
    // again); told by its Enter and Leave, or read from where the pointer
    // is, should an Enter not have come.
    const QRect onCard(m_stepsPreviewCard->mapToGlobal(QPoint(0, 0)), m_stepsPreviewCard->size());
    if (m_stepsPreviewPointer || onCard.contains(QCursor::pos())) {
      m_stepsPreviewHide->start();
      return;
    }
    // The sketch selected while its steps showed (a click on its cell, a
    // new selection) keeps them; a selection older than the card does not
    // keep a card the pointer opened (the sketch left selected by the
    // click that opened it for editing).
    const QStringList selected = m_controller->timeline()->selectedFeatures();
    if (m_stepsPreviewCause == kSelected && selected.size() == 1 && selected.first() == m_stepsPreviewSketch) {
      return;
    }
    hideSketchStepsPreview();
  });
  // The History list's selected sketch: its card after a double-click's
  // time (mitcad#5817, showSelectedSketchSteps).
  m_stepsSelectionWait = new QTimer(this);
  m_stepsSelectionWait->setSingleShot(true);
  TestSync::watch(m_stepsSelectionWait);
  connect(m_stepsSelectionWait, &QTimer::timeout, this, &MainWindow::showSelectedSketchSteps);
}

bool MainWindow::sketchStepsReplaceTimeline() const { return sketchStepsPlace() != SketchStepsPlace::Above; }

void MainWindow::followSketchStepsAbove(bool above) {
  if (m_controller == nullptr || m_timelinePlace == nullptr || m_sketchItems == nullptr) {
    return;
  }
  TimelineWidget* timeline = m_controller->timeline();
  timeline->setEditedFeature(above ? m_sketch->uid() : QString());
  timeline->setReadOnly(above);
  if (!above) {
    takeSketchStepsBack();
    if (!m_loggedStepsAbove.isEmpty()) {
      m_loggedStepsAbove.clear();
      qDebug().noquote() << QStringLiteral("Sketch steps above the timeline: none");
    }
    return;
  }
  hideSketchStepsPreview();
  // In the place's top room for the History list and for a timeline in a
  // window of its own; else over the view, right above the strip.
  const bool list = timeline->presentation() == TimelineWidget::Presentation::List;
  const bool ownWindow = GlassCard::hostWindow(m_timelinePlace) != GlassCard::hostWindow(this);
  const bool inRoom = list || ownWindow;
  if (m_stepsMoved && m_stepsInline != inRoom) {
    takeSketchStepsBack();
  }
  if (!m_stepsMoved) {
    m_timelinePlace->removeWidget(m_sketchItems);
    if (inRoom) {
      // A child of the place over its top margin (placeSketchStepsAbove).
      m_sketchItems->setParent(m_timelinePlace);
      QWidget* top = m_timelinePlace->window();
      m_stepsRoomWindowHeight = ownWindow && top != nullptr ? top->height() : 0;
    } else {
      if (m_stepsAboveCard == nullptr) {
        auto* card = new GlassCard(this);
        card->setObjectName(QStringLiteral("sketchStepsAbove"));
        card->setCapsule(true);
        card->hide();
        if (glassActive()) {
          card->setWindowed(true); // as the other cards: the system's glass
        }
        m_stepsAboveCard = card;
      }
      m_stepsAboveCard->setContent(m_sketchItems, kAboveMargins);
    }
    m_sketchItems->show();
    m_stepsMoved = true;
    m_stepsInline = inRoom;
  }
  placeSketchStepsAbove();
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(m_sketch->uid());
  const QString logged = QStringLiteral("Sketch steps of %1 above the timeline (%2)")
                             .arg(feature != nullptr ? feature->name : m_sketch->uid(),
                                  inRoom ? QStringLiteral("at the top of the timeline's place")
                                         : QStringLiteral("over the view"));
  if (logged != m_loggedStepsAbove) {
    m_loggedStepsAbove = logged;
    qDebug().noquote() << logged;
  }
  // Its cells' places once it is laid out there.
  TestSync::singleShot(0, m_sketchItems, [list = m_sketchItems] { list->logPlaces(); });
}

void MainWindow::takeSketchStepsBack() {
  if (!m_stepsMoved || m_sketchItems == nullptr || m_timelinePlace == nullptr) {
    return;
  }
  if (m_stepsInline) {
    m_timelinePlace->setContentsMargins(0, 0, 0, 0);
    // A window of its own gets back the height it had before the room.
    QWidget* top = m_timelinePlace->window();
    if (m_stepsRoomWindowHeight > 0 && top != nullptr && GlassCard::hostWindow(top) != GlassCard::hostWindow(this)) {
      top->resize(top->width(), m_stepsRoomWindowHeight);
    }
    m_stepsRoomWindowHeight = 0;
  } else if (m_stepsAboveCard != nullptr) {
    m_stepsAboveCard->takeContent();
    m_stepsAboveCard->hide();
  }
  // Back as the stack's second page, out of sight until it is the page in
  // sight (updateTimelinePlace).
  m_timelinePlace->addWidget(m_sketchItems);
  m_stepsMoved = false;
  m_stepsInline = false;
  m_loggedStepsPlace.clear();
}

void MainWindow::placeSketchStepsAbove() {
  if (!m_stepsMoved || m_sketchItems == nullptr || m_controller == nullptr || m_timelinePlace == nullptr) {
    return;
  }
  TimelineWidget* timeline = m_controller->timeline();
  // Another home now (the strip or the list, the design window or one of
  // its own): moved there first.
  const bool list = timeline->presentation() == TimelineWidget::Presentation::List;
  const bool ownWindow = GlassCard::hostWindow(m_timelinePlace) != GlassCard::hostWindow(this);
  if (m_stepsInline != (list || ownWindow)) {
    followSketchStepsAbove(true);
    return;
  }
  const QSize cell = m_sketchItems->gridSize();
  const int count = m_sketchItems->count();
  QRect logged;
  if (m_stepsInline) {
    // The room at the top of the place: the card or panel keeps its size,
    // the timeline gives the room (a window of its own grows by it).
    const int width = m_timelinePlace->width();
    const int high = rowsFor(count, width - listSlack(m_sketchItems), cell, kAboveRows) * cell.height();
    const QMargins room(0, high + kGap, 0, 0);
    if (m_timelinePlace->contentsMargins() != room) {
      m_timelinePlace->setContentsMargins(room);
    }
    const QRect area(0, 0, width, high);
    if (m_sketchItems->geometry() != area) {
      m_sketchItems->setGeometry(area);
    }
    m_sketchItems->raise();
    logged = QRect(GlassCard::mapToHost(m_timelinePlace, QPoint(0, 0)), area.size());
  } else {
    GlassCard* card = m_stepsAboveCard;
    if (card == nullptr) {
      return;
    }
    if (!timeline->isVisible()) {
      card->hide(); // the Timeline hidden, or the design window's page not in sight
      return;
    }
    // The bar the timeline is in: its card (Floating) or its dock (Docked).
    QWidget* bar = m_timelinePlace;
    while (bar->parentWidget() != nullptr && bar->objectName() != QLatin1String("timelineDock") && !bar->isWindow()) {
      bar = bar->parentWidget();
    }
    const QRect barArea(bar->mapToGlobal(QPoint(0, 0)), bar->size());
    // Over the view.
    const QWidget* view = m_viewer;
    const QRect room = view != nullptr && view->isVisible() ? QRect(view->mapToGlobal(QPoint(0, 0)), view->size())
                                                            : QRect(mapToGlobal(QPoint(0, 0)), size());
    const int extra = kAboveMargins.left() + kAboveMargins.right() + listSlack(m_sketchItems);
    const int width = std::min(room.width(), std::max(count, kPreviewLeastCells) * cell.width() + extra);
    const int rows = rowsFor(count, width - extra, cell, kAboveRows);
    const int height = card->heightForContent(rows * cell.height());
    // Centred over the sketch's cell (the timeline's middle when it is not
    // in sight), moved left or right where the timeline's ends leave no
    // room, then the view's.
    const QRect anchor = timeline->featureAnchor(m_sketch->uid());
    const int middle = anchor.isEmpty() ? barArea.center().x() : anchor.center().x();
    int x = middle - width / 2;
    const int left = std::max(room.left(), barArea.left());
    const int right = std::min(room.right(), barArea.right());
    if (right - left + 1 >= width) {
      x = std::clamp(x, left, right + 1 - width);
    } else {
      x = std::clamp(x, room.left(), std::max(room.left(), room.right() + 1 - width));
    }
    const int y = std::max(room.top(), barArea.top() - kGap - height);
    QWidget* host = card->parentWidget();
    const QRect slot(host != nullptr ? host->mapFromGlobal(QPoint(x, y)) : QPoint(x, y), QSize(width, height));
    if (card->slot() != slot || !card->isShown()) {
      card->setSlot(slot);
    }
    card->show();
    card->raise();
    logged = QRect(GlassCard::mapToHost(card, QPoint(0, 0)), slot.size());
  }
  const QString line = QStringLiteral("Sketch steps above at %1").arg(rectText(logged));
  if (line != m_loggedStepsPlace) {
    m_loggedStepsPlace = line;
    qDebug().noquote() << line;
    TestSync::singleShot(0, m_sketchItems, [list = m_sketchItems] { list->logPlaces(); });
  }
}

void MainWindow::requestSketchSteps(const QString& sketch, const QRect& anchor) {
  if (sketchStepsReplaceTimeline() || m_sketch->isActive()) {
    return;
  }
  showSketchStepsPreview(sketch, anchor, kHover);
}

void MainWindow::followSketchStepsSelection(const QStringList& uids) {
  if (sketchStepsReplaceTimeline() || m_sketch->isActive() || m_controller == nullptr) {
    return;
  }
  const DocumentSnapshot::Feature* feature = uids.size() == 1 ? m_snapshot.feature(uids.first()) : nullptr;
  if (feature != nullptr && feature->isSketch()) {
    const QRect anchor = m_controller->timeline()->featureAnchor(feature->uid);
    if (!anchor.isEmpty()) {
      // The History list (mitcad#5817): a card that is not there yet comes
      // after a double-click's time, so that the double-click that opens
      // the sketch, in the list or in the Browser, finds no card in its way.
      const bool shown = m_stepsPreviewCard != nullptr && m_stepsPreviewCard->isShown() &&
                         m_stepsPreviewSketch == feature->uid;
      if (m_controller->timeline()->presentation() == TimelineWidget::Presentation::List && !shown &&
          m_stepsSelectionWait != nullptr) {
        m_stepsSelectionSketch = feature->uid;
        m_stepsSelectionWait->start(std::max(1, QGuiApplication::styleHints()->mouseDoubleClickInterval()));
        return;
      }
      showSketchStepsPreview(feature->uid, anchor, kSelected);
      return;
    }
  }
  if (m_stepsSelectionWait != nullptr) {
    m_stepsSelectionWait->stop();
  }
  // Another selection: a selected sketch's steps go; a hovered one's stay
  // while the pointer is there.
  if (m_stepsPreviewCard != nullptr && m_stepsPreviewCard->isShown() && m_stepsPreviewCause == kSelected) {
    hideSketchStepsPreview();
  }
}

void MainWindow::showSketchStepsPreview(const QString& sketch, const QRect& anchor, const QString& cause) {
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(sketch);
  if (feature == nullptr || !feature->isSketch() || m_controller == nullptr || modelBusy()) {
    return; // a job computes: the document is the worker's now
  }
  if (m_stepsPreviewHide != nullptr) {
    m_stepsPreviewHide->stop();
  }
  // Over the window the timeline is in: the design window, or the
  // Timeline's own window (a floated dock).
  QWidget* host = sketchStepsPreviewHost();
  if (m_stepsPreviewCard == nullptr) {
    auto* card = new GlassCard(host);
    card->setObjectName(QStringLiteral("sketchStepsPreview"));
    m_stepsPreview = new sketch::SketchItemList(*m_sketch, nullptr, sketch::SketchItemList::Mode::Preview);
    card->setContent(m_stepsPreview, kPreviewMargins);
    card->hide();
    if (glassActive() && host == this) {
      card->setWindowed(true);
    }
    // The card may sit in the Timeline's own window: its watches go first
    // in ~MainWindow too (releaseSketchSteps).
    m_stepsWatches << new EventWatch(card, {QEvent::Enter, QEvent::Leave}, [this](QEvent::Type type) {
      m_stepsPreviewPointer = type == QEvent::Enter;
      if (m_stepsPreviewPointer) {
        if (m_stepsPreviewHide != nullptr) {
          m_stepsPreviewHide->stop();
        }
      } else {
        sketchStepsPreviewLeft();
      }
    });
    // A move over the steps is the pointer on the card too: an Enter may
    // reach only the list the pointer is over and not the card around it
    // (input without a system cursor), and the wait the cell's leaving
    // started must not close the card under the pointer.
    QWidget* steps = m_stepsPreview->viewport();
    m_stepsWatches << new EventWatch(steps, {QEvent::Enter, QEvent::MouseMove}, [this](QEvent::Type) {
      m_stepsPreviewPointer = true;
      if (m_stepsPreviewHide != nullptr) {
        m_stepsPreviewHide->stop();
      }
    });
    connect(m_stepsPreview, &sketch::SketchItemList::previewHovered, this, &MainWindow::highlightSketchSteps);
    m_stepsPreviewCard = card;
  } else if (m_stepsPreviewCard->parentWidget() != host) {
    // Into the other window, as the mount's list moves (MountCard::placeIn);
    // a room it had in the window it leaves goes first (mitcad#5817).
    closeSketchStepsPreviewRoom();
    GlassCard* card = m_stepsPreviewCard;
    const bool windowed = card->isWindowed();
    if (windowed) {
      card->setWindowed(false);
    }
    card->setParent(host);
    card->hide();
    if (windowed && host == this) {
      card->setWindowed(true);
    }
  }
  GlassCard* card = m_stepsPreviewCard;
  const bool same = card->isShown() && m_stepsPreviewSketch == sketch;
  if (!same) {
    QJsonObject sketchData;
    try {
      sketchData = queryObject({{QStringLiteral("query"), QStringLiteral("sketch")}, {QStringLiteral("uid"), sketch}});
    } catch (const std::exception&) {
      hideSketchStepsPreview(); // a sketch the model could not answer for
      return;
    }
    if (!m_stepsPreview->showPreview(sketch, sketchData)) {
      hideSketchStepsPreview(); // no steps or items to show
      return;
    }
    card->setTitle(feature->name);
  }
  const bool told = same && m_stepsPreviewCause == cause;
  m_stepsPreviewSketch = sketch;
  m_stepsPreviewAnchor = anchor;
  // The selection's reason stays while the pointer rests on it too.
  if (!(same && m_stepsPreviewCause == kSelected)) {
    m_stepsPreviewCause = cause;
  }
  placeSketchStepsPreview();
  card->show();
  card->raise();
  if (!told) {
    qDebug().noquote() << QStringLiteral("Sketch steps of %1 above the timeline (%2)")
                              .arg(feature->name, m_stepsPreviewCause);
  }
}

void MainWindow::placeSketchStepsPreview() {
  GlassCard* card = m_stepsPreviewCard;
  if (card == nullptr || m_stepsPreview == nullptr) {
    return;
  }
  // The History list's card at the top of the list (mitcad#5817).
  if (placeSketchStepsPreviewOnList()) {
    return;
  }
  closeSketchStepsPreviewRoom();
  const QRect anchor = m_stepsPreviewAnchor;
  QWidget* host = card->parentWidget();
  // Where the card may be: the screen, and the window it is over (unless
  // it is a window of its own).
  const QScreen* display = QGuiApplication::screenAt(anchor.center());
  QRect room = display != nullptr ? display->availableGeometry() : QRect(QPoint(0, 0), QSize(4096, 4096));
  if (!card->isWindowed() && host != nullptr) {
    room &= QRect(host->mapToGlobal(QPoint(0, 0)), host->size());
  }
  const QSize cell = m_stepsPreview->gridSize();
  const int count = m_stepsPreview->count();
  const int extra = kPreviewMargins.left() + kPreviewMargins.right() + listSlack(m_stepsPreview);
  const int width = std::min(std::max(1, room.width()),
                             std::clamp(count, kPreviewLeastCells, kPreviewWidestCells) * cell.width() + extra);
  const int rows = rowsFor(count, width - extra, cell, kPreviewRows);
  const QSize wanted(width, card->heightForContent(rows * cell.height() + 4));
  // Above the cell, centred on it; below it where there is no room above.
  const int above = anchor.top() - kGap - room.top();
  const int below = room.bottom() - anchor.bottom() - kGap;
  const bool up = wanted.height() <= above || above >= below;
  QPoint at(anchor.center().x() - wanted.width() / 2,
            up ? anchor.top() - kGap - wanted.height() : anchor.bottom() + kGap);
  at.setX(std::clamp(at.x(), room.left(), std::max(room.left(), room.right() + 1 - wanted.width())));
  at.setY(std::clamp(at.y(), room.top(), std::max(room.top(), room.bottom() + 1 - wanted.height())));
  card->setSlot(QRect(host != nullptr ? host->mapFromGlobal(at) : at, wanted));
}

void MainWindow::hideSketchStepsPreview() {
  if (m_stepsPreviewHide != nullptr) {
    m_stepsPreviewHide->stop();
  }
  if (m_stepsSelectionWait != nullptr) {
    m_stepsSelectionWait->stop();
  }
  if (m_stepsPreviewCard != nullptr && m_stepsPreviewCard->isShown()) {
    m_stepsPreviewCard->hide();
    qDebug().noquote() << QStringLiteral("Sketch steps above the timeline hidden");
  }
  // The History list's room in a window of its own goes with it, the
  // window back in its place (mitcad#5817).
  closeSketchStepsPreviewRoom();
  m_loggedStepsPreview.clear();
  // The list lives in the card: a card gone with its window took it along.
  if (m_stepsPreviewCard != nullptr && m_stepsPreview != nullptr && !m_stepsPreview->previewSketch().isEmpty()) {
    m_stepsPreview->clearPreview(); // its highlight in the view goes with it
  }
  m_stepsPreviewSketch.clear();
  m_stepsPreviewCause.clear();
  m_stepsPreviewPointer = false;
}

void MainWindow::releaseSketchSteps() {
  // The watches first: deleting the card below hides it, and the timeline
  // in a window of its own is hidden when that window closes after this
  // one's members are gone.
  for (const QPointer<QObject>& watch : std::as_const(m_stepsWatches)) {
    delete watch.data();
  }
  m_stepsWatches.clear();
  // The timeline's signals to this window (a hover, a selection, a moved
  // cell while the windows close) end here, not at QObject's teardown
  // after the members.
  for (const QMetaObject::Connection& connection : std::as_const(m_stepsConnections)) {
    disconnect(connection);
  }
  m_stepsConnections.clear();
  // The card may sit in the Timeline's own window, its list reading this
  // window's sketch controller: it goes with this window.
  delete m_stepsPreviewCard.data();
  m_stepsPreview = nullptr;
  m_stepsPreviewSketch.clear();
  m_stepsPreviewCause.clear();
  m_stepsPreviewPointer = false;
  delete m_stepsPreviewHide;
  m_stepsPreviewHide = nullptr;
  // The History list's (mitcad#5817): the windows close, nothing is placed
  // again.
  delete m_stepsSelectionWait;
  m_stepsSelectionWait = nullptr;
  m_stepsPreviewRoom = 0;
  m_stepsPreviewRaised = 0;
  m_stepsPreviewGrown = 0;
  m_stepsPreviewRoomWindow = nullptr;
}

void MainWindow::sketchStepsPreviewLeft() {
  if (m_stepsPreviewCard != nullptr && m_stepsPreviewCard->isShown() && m_stepsPreviewHide != nullptr) {
    m_stepsPreviewHide->start();
  }
}

void MainWindow::highlightSketchSteps(const QString& sketch, const QStringList& curves, const QStringList& points) {
  QJsonArray places;
  // Only while the sketch is shown: built, not suppressed, its light bulb
  // on.
  const DocumentSnapshot::Feature* feature = sketch.isEmpty() ? nullptr : m_snapshot.feature(sketch);
  if (feature != nullptr && feature->visible && !feature->suppressed && feature->index < m_snapshot.marker &&
      feature->succeeded()) {
    for (const QString& curve : curves) {
      places.append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("sketch_curve")},
                                {QStringLiteral("sketch"), sketch},
                                {QStringLiteral("name"), curve}});
    }
    for (const QString& point : points) {
      places.append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("sketch_point")},
                                {QStringLiteral("sketch"), sketch},
                                {QStringLiteral("name"), point}});
    }
  }
  hoverNoticePlaces(QStringLiteral("sketch steps"), places, {});
}

QWidget* MainWindow::sketchStepsPreviewHost() {
  QWidget* timelineWindow = m_controller != nullptr ? GlassCard::hostWindow(m_controller->timeline()) : nullptr;
  return timelineWindow == GlassCard::hostWindow(this) || timelineWindow == nullptr ? this : timelineWindow;
}

bool MainWindow::placeSketchStepsPreviewOnList() {
  GlassCard* card = m_stepsPreviewCard;
  if (card == nullptr || m_stepsPreview == nullptr || m_controller == nullptr || m_timelinePlace == nullptr ||
      m_controller->timeline()->presentation() != TimelineWidget::Presentation::List) {
    return false;
  }
  QWidget* place = m_timelinePlace;
  QWidget* host = card->parentWidget();
  // As wide as the list, up to two rows of steps (more scroll), as the
  // steps above the list while a sketch is edited.
  const QSize cell = m_stepsPreview->gridSize();
  const int count = m_stepsPreview->count();
  const int width = std::max(1, place->width());
  const int extra = kPreviewMargins.left() + kPreviewMargins.right() + listSlack(m_stepsPreview);
  const int rows = rowsFor(count, width - extra, cell, kAboveRows);
  const auto heightFor = [card, cell](int many) { return card->heightForContent(many * cell.height() + 4); };
  int high = heightFor(rows);
  QPoint at;
  if (GlassCard::hostWindow(place) != GlassCard::hostWindow(this)) {
    // A window of its own: a room at the top of the timeline's place, the
    // window grown upward by it.
    if (m_stepsPreviewRoom != high + kGap) {
      openSketchStepsPreviewRoom(high + kGap);
    }
    at = place->mapToGlobal(QPoint(0, 0));
  } else {
    // The design window: right above the place, over the panel's title and
    // what is above it, nothing in the panel moved. One row of steps where
    // the window has no room for two above the list.
    closeSketchStepsPreviewRoom();
    const QPoint top = place->mapToGlobal(QPoint(0, 0));
    const int ceiling = host != nullptr ? host->mapToGlobal(QPoint(0, 0)).y() : top.y() - kGap - high;
    if (rows > 1 && top.y() - kGap - high < ceiling) {
      high = heightFor(1);
    }
    at = QPoint(top.x(), std::max(ceiling, top.y() - kGap - high));
  }
  const QRect slot(host != nullptr ? host->mapFromGlobal(at) : at, QSize(width, high));
  if (card->slot() != slot) {
    card->setSlot(slot);
  }
  const QRect logged(host != nullptr ? GlassCard::mapToHost(host, slot.topLeft()) : slot.topLeft(), slot.size());
  const QString line =
      QStringLiteral("Sketch steps preview at %1 (bottom %2)").arg(rectText(logged)).arg(logged.bottom());
  if (line != m_loggedStepsPreview) {
    m_loggedStepsPreview = line;
    qDebug().noquote() << line;
  }
  return true;
}

void MainWindow::openSketchStepsPreviewRoom(int room) {
  if (m_timelinePlace == nullptr || m_stepsMoved || room == m_stepsPreviewRoom) {
    return; // the room of the sketch edited is its own
  }
  const int grow = room - m_stepsPreviewRoom;
  m_timelinePlace->setContentsMargins(0, room, 0, 0);
  // The window grows upward by the room, as far as the screen lets it, so
  // that the buttons' row and the rows stay where they are on the screen.
  QWidget* top = m_timelinePlace->window();
  if (top != nullptr && top != this && !top->isMaximized() && !top->isFullScreen()) {
    int up = 0;
    if (grow > 0) {
      const QScreen* screen = top->screen();
      const int least = screen != nullptr ? screen->availableGeometry().top() : top->frameGeometry().top() - grow;
      up = std::clamp(top->frameGeometry().top() - least, 0, grow);
    } else {
      up = -std::min(-grow, m_stepsPreviewRaised);
    }
    const QRect area = top->geometry();
    top->setGeometry(area.x(), area.y() - up, area.width(), area.height() + grow);
    m_stepsPreviewRaised += up;
    m_stepsPreviewGrown += grow;
    m_stepsPreviewRoomWindow = top;
  }
  m_stepsPreviewRoom = room;
  qDebug().noquote()
      << QStringLiteral("Sketch steps preview room %1 px at the top of the timeline's place").arg(room);
}

void MainWindow::closeSketchStepsPreviewRoom() {
  if (m_stepsPreviewRoom <= 0) {
    return;
  }
  m_stepsPreviewRoom = 0;
  const int raised = std::exchange(m_stepsPreviewRaised, 0);
  const int grown = std::exchange(m_stepsPreviewGrown, 0);
  QWidget* top = m_stepsPreviewRoomWindow.data();
  m_stepsPreviewRoomWindow = nullptr;
  if (m_timelinePlace != nullptr && !m_stepsMoved) {
    m_timelinePlace->setContentsMargins(0, 0, 0, 0);
  }
  // The window back where and as high as it was (a move or a resize by the
  // user meanwhile kept).
  if (top != nullptr && m_timelinePlace != nullptr && m_timelinePlace->window() == top && !top->isMaximized() &&
      !top->isFullScreen()) {
    const QRect area = top->geometry();
    top->setGeometry(area.x(), area.y() + raised, area.width(),
                     std::max(top->minimumHeight(), area.height() - grown));
  }
  qDebug().noquote() << QStringLiteral("Sketch steps preview room: none");
}

void MainWindow::showSelectedSketchSteps() {
  const QString sketch = std::exchange(m_stepsSelectionSketch, QString());
  if (m_controller == nullptr || sketch.isEmpty() || sketchStepsReplaceTimeline() || m_sketch->isActive()) {
    return;
  }
  // Still the one sketch selected.
  const QStringList selected = m_controller->timeline()->selectedFeatures();
  if (selected.size() != 1 || selected.first() != sketch) {
    return;
  }
  const QRect anchor = m_controller->timeline()->featureAnchor(sketch);
  if (!anchor.isEmpty()) {
    showSketchStepsPreview(sketch, anchor, kSelected);
  }
}

} // namespace mitcad
