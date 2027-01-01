// SPDX-License-Identifier: MIT
#include "FloatingLayout.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <limits>
#include <utility>

#include <QEvent>
#include <QShowEvent>
#include <QStringList>
#include <QMainWindow>
#include <QMargins>
#include <QMouseEvent>
#include <QRegion>
#include <QSettings>
#include <QTimer>
#include <QSize>
#include <QVBoxLayout>
#include <QtLogging>

#include "../OcctViewer.hpp"
#include "../view/ViewPanes.hpp"
#include "CardSecondPress.hpp"
#include "ChromeStyle.hpp"
#include "ColumnShare.hpp"
#include "CubeNest.hpp"
#include "Diagnostics.hpp"
#include "GlassCard.hpp"
#include "MessageBand.hpp"
#include "PaneMotion.hpp"
#include "TestSync.hpp"
#include "Theme.hpp"

namespace mitcad {

// ColumnShare.hpp (mitcad#1020): shared with the AppKit frontend's column.
std::vector<int> shareColumn(const std::vector<ColumnClaim>& claims, int available) {
  std::vector<int> heights(claims.size(), 0);
  std::vector<bool> placed(claims.size(), false);
  long long remaining = available;
  for (std::size_t i = 0; i < claims.size(); ++i) {
    if (claims[i].fixed) {
      heights[i] = claims[i].want;
      placed[i] = true;
      remaining -= claims[i].want;
    }
  }
  remaining = std::max(0LL, remaining);
  for (bool again = true; again;) {
    again = false;
    double weights = 0.0;
    for (std::size_t i = 0; i < claims.size(); ++i) {
      if (!placed[i]) {
        weights += claims[i].weight;
      }
    }
    if (weights <= 0.0) {
      break;
    }
    long long kept = 0;
    for (std::size_t i = 0; i < claims.size(); ++i) {
      if (!placed[i] && claims[i].want <= static_cast<double>(remaining) * claims[i].weight / weights) {
        heights[i] = claims[i].want;
        placed[i] = true;
        kept += claims[i].want;
        again = true;
      }
    }
    remaining = std::max(0LL, remaining - kept);
  }
  double weights = 0.0;
  std::size_t last = claims.size();
  for (std::size_t i = 0; i < claims.size(); ++i) {
    if (!placed[i]) {
      weights += claims[i].weight;
      last = i;
    }
  }
  long long given = 0;
  for (std::size_t i = 0; i < claims.size(); ++i) {
    if (placed[i]) {
      continue;
    }
    const long long height =
        i == last ? remaining - given
                  : static_cast<long long>(std::floor(static_cast<double>(remaining) * claims[i].weight / weights));
    heights[i] = static_cast<int>(std::max(0LL, height));
    given += heights[i];
  }
  for (std::size_t i = 0; i < claims.size(); ++i) {
    heights[i] = std::max(heights[i], claims[i].floor);
  }
  return heights;
}

namespace {

// The boundary between two left cards (mitcad#1020): the gap between them,
// which takes the mouse with a resize cursor and paints nothing (the view
// shows through it).
class SplitHandle : public QWidget {
public:
  std::function<void(int)> pressed;
  std::function<void(int)> moved;
  std::function<void()> released;
  std::function<void()> reset;

  explicit SplitHandle(QWidget* parent) : QWidget(parent) {
    setObjectName(QStringLiteral("floatingSplit"));
    setAttribute(Qt::WA_NoSystemBackground);
    setFocusPolicy(Qt::NoFocus);
    setCursor(Qt::SizeVerCursor);
    setToolTip(QObject::tr("Drag to share the height; double-click for the automatic split"));
  }

protected:
  void mousePressEvent(QMouseEvent* event) override {
    if (event->button() != Qt::LeftButton) {
      event->ignore();
      return;
    }
    m_dragging = true;
    pressed(static_cast<int>(std::lround(event->globalPosition().y())));
    event->accept();
  }

  void mouseMoveEvent(QMouseEvent* event) override {
    if (!m_dragging) {
      event->ignore();
      return;
    }
    moved(static_cast<int>(std::lround(event->globalPosition().y())));
    event->accept();
  }

  void mouseReleaseEvent(QMouseEvent* event) override {
    if (!m_dragging) {
      event->ignore();
      return;
    }
    m_dragging = false;
    released();
    event->accept();
  }

  void mouseDoubleClickEvent(QMouseEvent* event) override {
    if (event->button() != Qt::LeftButton) {
      event->ignore();
      return;
    }
    m_dragging = false;
    reset();
    event->accept();
  }

private:
  bool m_dragging = false;
};

} // namespace

FloatingLayout::FloatingLayout(ViewPanes* panes, QWidget* header, QWidget* parent)
    : QWidget(parent), m_viewer(&panes->viewer()), m_panes(panes), m_header(header), m_windowed(glassActive()) {
  setObjectName(QStringLiteral("floatingLayout"));
  auto* column = new QVBoxLayout(this);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(0);
  if (header != nullptr) {
    column->addWidget(header);
    // The cards start below it (mitcad#419): its size and place are followed
    // too, as the ribbon's groups collapse and notices come and go.
    header->installEventFilter(this);
  }
  column->addWidget(panes, 1);
  // The size and place of the view's area are what the cards follow.
  panes->installEventFilter(this);
  connect(m_viewer, &OcctViewer::badgeWidthChanged, this, &FloatingLayout::requestLayout);
  // The cube's size (mitcad#2071): the upper right cards below it at once.
  connect(m_viewer, &OcctViewer::cubeAreaChanged, this, &FloatingLayout::requestLayout);
  // A double-click stays the view's when its first click brings a card up
  // under the pointer (mitcad#7652).
  new CardSecondPress(m_viewer, this);
  // Multiple Viewports (mitcad#7663): the room between the cards, before the
  // panes' cameras are fitted to it.
  connect(panes, &ViewPanes::multipleChanged, this, &FloatingLayout::layoutNow);
}

void FloatingLayout::adopt(GlassCard* card) {
  card->setParent(this);
  card->setWindowed(m_windowed);
  card->installEventFilter(this);
}

void FloatingLayout::addCard(GlassCard* card, Anchor anchor, const Sizing& sizing) {
  adopt(card);
  connect(card, &GlassCard::collapsedChanged, this, &FloatingLayout::requestLayout);
  // A move to another place ended (setCardAnchor): the cards are logged.
  connect(card, &GlassCard::slotMoveFinished, this, &FloatingLayout::requestLayout);
  // A width the user drags (mitcad#529).
  connect(card, &GlassCard::widthDragged, this, [this, card](int width) { setCardWidth(card, width); });
  m_entries.push_back({card, anchor, sizing, -1});
  card->setVisible(sizing.shown);
  if (!m_windowed) {
    card->raise();
  }
  requestLayout();
}

void FloatingLayout::setStackableSideCards(GlassCard* left, GlassCard* right) {
  m_stackableLeft = left;
  m_stackableRight = right;
  requestLayout();
}

void FloatingLayout::setCardAnchor(GlassCard* card, Anchor anchor, const Sizing& sizing, int moveMs) {
  for (Entry& entry : m_entries) {
    if (entry.card != card) {
      continue;
    }
    entry.anchor = anchor;
    entry.sizing = sizing;
    entry.maxContent = -1;
    entry.want = -1;
    card->animateNextSlot(moveMs);
    layoutCards();
    card->animateNextSlot(0); // not placed (hidden): no move later
    return;
  }
}

void FloatingLayout::watchContent(QWidget* content) { content->installEventFilter(this); }

void FloatingLayout::addTopRow(QWidget* row, RowCards cards, const QList<QWidget*>& parts) {
  row->setParent(this);
  row->installEventFilter(this);
  Row entry{row, std::move(cards), {}, row == m_flushRow.data()};
  for (QWidget* part : parts) {
    entry.parts.emplace_back(part);
    part->installEventFilter(this); // shown and hidden: the row follows
  }
  if (entry.parts.empty()) {
    row->show();
  }
  m_rows.push_back(std::move(entry));
  requestLayout();
}

void FloatingLayout::setFlushRow(QWidget* row) {
  m_flushRow = row;
  for (Row& entry : m_rows) {
    entry.flush = entry.widget == row;
  }
  requestLayout();
}

void FloatingLayout::setRowHidden(QWidget* row, bool hidden, bool overlay) {
  for (Row& entry : m_rows) {
    if (entry.widget != row) {
      continue;
    }
    entry.hidden = hidden;
    entry.overlay = hidden && overlay;
    if (hidden && !entry.overlay) {
      row->hide();
    } else if (entry.parts.empty()) {
      row->show();
    }
    // A row of parts shows while one of them does (layoutCards). At once
    // in a shown window (the reveal raises the row right away), else with
    // the next layout.
    if (isVisible()) {
      layoutCards();
    } else {
      requestLayout();
    }
    return;
  }
}

void FloatingLayout::setRowCubeCorner(QWidget* row, std::function<QRect()> freeCorner,
                                      std::function<void(const QRect&)> setCutout) {
  for (Row& entry : m_rows) {
    if (entry.widget == row) {
      entry.freeCorner = std::move(freeCorner);
      entry.setCutout = std::move(setCutout);
      requestLayout();
      return;
    }
  }
}

void FloatingLayout::setCompactCorner(bool on) {
  if (on == m_compactCorner) {
    return;
  }
  m_compactCorner = on;
  qDebug().noquote() << QStringLiteral("Floating compact view %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  if (isVisible()) {
    layoutCards();
  } else {
    requestLayout();
  }
}

std::vector<std::pair<QString, QRect>> FloatingLayout::cardsOf(const Row& row) {
  if (row.cards) {
    return row.cards();
  }
  return {{row.widget->objectName(), row.widget->rect()}};
}

int FloatingLayout::maximumContentHeight(const QWidget* content) const {
  for (const Entry& entry : m_entries) {
    if (entry.card != nullptr && entry.card->content() == content) {
      return entry.maxContent;
    }
  }
  return -1;
}

void FloatingLayout::setCardWidth(GlassCard* card, int width) {
  const int most = std::max(1, (m_panes->width() - 2 * kMargin) * 2 / 3);
  for (Entry& entry : m_entries) {
    if (entry.card == card) {
      entry.sizing.width = std::clamp(width, 1, std::max(1, most));
      layoutCards();
      return;
    }
  }
}

QString FloatingLayout::splitText(const std::vector<std::pair<QString, int>>& split) {
  QStringList parts;
  for (const auto& [name, height] : split) {
    parts << QStringLiteral("%1 %2").arg(name).arg(height);
  }
  return parts.join(QStringLiteral(", "));
}

void FloatingLayout::setSplitKey(const QString& key) {
  m_splitKey = key;
  m_split.clear();
  const QSettings settings;
  const QStringList kept = settings.value(key).toStringList();
  for (const QString& entry : kept) {
    const qsizetype at = entry.lastIndexOf(QLatin1Char('='));
    bool ok = false;
    const int height = at > 0 ? entry.mid(at + 1).toInt(&ok) : 0;
    if (ok && height > 0) {
      m_split.emplace_back(entry.left(at), height);
    }
  }
  if (!m_split.empty()) {
    qInfo().noquote() << QStringLiteral("Floating split restored: %1").arg(splitText(m_split));
  }
  requestLayout();
}

QWidget* FloatingLayout::splitHandle(int index) {
  const auto at = static_cast<std::size_t>(index);
  if (at >= m_splitHandles.size()) {
    m_splitHandles.resize(at + 1);
  }
  if (m_splitHandles[at] == nullptr) {
    auto* handle = new SplitHandle(this);
    handle->pressed = [this, index](int y) { startSplit(index, y); };
    handle->moved = [this](int y) { moveSplit(y); };
    handle->released = [this] { endSplit(); };
    handle->reset = [this] { resetSplit(); };
    m_splitHandles[at] = handle;
  }
  return m_splitHandles[at];
}

void FloatingLayout::startSplit(int index, int globalY) {
  if (index < 0 || static_cast<std::size_t>(index) >= m_splitPairs.size()) {
    return;
  }
  SplitDrag drag;
  drag.above = m_splitPairs[static_cast<std::size_t>(index)].first;
  drag.below = m_splitPairs[static_cast<std::size_t>(index)].second;
  drag.startY = globalY;
  // The open left cards' heights as they are: the drag moves height
  // between two of them, the others keep theirs.
  for (const Entry& entry : m_entries) {
    if (entry.card != nullptr && entry.card->isShown() && inLeftColumn(entry) && !entry.card->isCollapsed()) {
      drag.heights.emplace_back(entry.card->objectName(), entry.card->slot().height());
    }
  }
  m_drag = drag;
}

void FloatingLayout::moveSplit(int globalY) {
  if (!m_drag) {
    return;
  }
  const auto find = [this](const QString& name) {
    return std::find_if(m_drag->heights.begin(), m_drag->heights.end(),
                        [&name](const std::pair<QString, int>& kept) { return kept.first == name; });
  };
  const auto above = find(m_drag->above);
  const auto below = find(m_drag->below);
  if (above == m_drag->heights.end() || below == m_drag->heights.end()) {
    return;
  }
  const auto least = [this](const QString& name, int height) {
    for (const Entry& entry : m_entries) {
      if (entry.card != nullptr && entry.card->objectName() == name) {
        // Its header and a row, or less when it is that low already.
        return std::min(height, entry.card->heightForContent(kSplitMinimumContent));
      }
    }
    return height;
  };
  // A card's height for its content in the last layout (mitcad#1152): the
  // shares give a card whose weight reaches it exactly that height and the
  // rest to all the other cards, so a drag past it would move the other
  // boundaries instead of this one.
  const auto want = [this](const QString& name) {
    for (const Entry& entry : m_entries) {
      if (entry.card != nullptr && entry.card->objectName() == name && entry.want > 0) {
        return entry.want;
      }
    }
    return std::numeric_limits<int>::max() / 4;
  };
  const int total = above->second + below->second;
  const int lowest = std::max(least(above->first, above->second), total - want(below->first));
  const int highest = std::min(total - least(below->first, below->second), want(above->first));
  const int upper = std::clamp(above->second + globalY - m_drag->startY, std::min(lowest, above->second),
                               std::max(highest, above->second));
  m_drag->moved = m_drag->moved || globalY != m_drag->startY;
  m_split = m_drag->heights;
  for (auto& [name, height] : m_split) {
    if (name == m_drag->above) {
      height = upper;
    } else if (name == m_drag->below) {
      height = total - upper;
    }
  }
  layoutCards();
}

void FloatingLayout::endSplit() {
  if (!m_drag) {
    return;
  }
  const bool moved = m_drag->moved;
  m_drag.reset();
  if (!moved) {
    return;
  }
  if (!m_splitKey.isEmpty()) {
    QStringList kept;
    for (const auto& [name, height] : m_split) {
      kept << QStringLiteral("%1=%2").arg(name).arg(height);
    }
    QSettings settings;
    settings.setValue(m_splitKey, kept);
  }
  qInfo().noquote() << QStringLiteral("Floating split remembered: %1").arg(splitText(m_split));
}

void FloatingLayout::resetSplit() {
  m_drag.reset();
  m_split.clear();
  if (!m_splitKey.isEmpty()) {
    QSettings settings;
    settings.remove(m_splitKey);
  }
  qInfo().noquote() << QStringLiteral("Floating split: automatic");
  layoutCards();
}

void FloatingLayout::setCardOverlay(GlassCard* card, bool overlay) {
  for (Entry& entry : m_entries) {
    if (entry.card == card && entry.overlay != overlay) {
      entry.overlay = overlay;
      layoutCards();
    }
  }
}

void FloatingLayout::showOnlyCards(const QStringList& names) {
  for (const Entry& entry : m_entries) {
    if (entry.card != nullptr) {
      entry.card->setSuppressed(!names.isEmpty() && !names.contains(entry.card->objectName()));
    }
  }
  requestLayout();
}

void FloatingLayout::requestLayout() {
  if (m_layoutQueued || m_inLayout) {
    return;
  }
  m_layoutQueued = true;
  // Watched (the UI tests' sync waits for it): what the layout moves, the
  // cards and the pick places logged clear of them (mitcad#1086), is in the
  // log before a test reads it.
  TestSync::singleShot(0, this, [this] {
    m_layoutQueued = false;
    layoutCards();
  });
}

void FloatingLayout::layoutNow() { layoutCards(); }

void FloatingLayout::holdLeftColumn(bool hold) {
  if (hold) {
    if (std::exchange(m_leftHeld, true)) {
      return;
    }
    // Where the cards are now, as the pointer sees them: a layout already
    // queued keeps them there too.
    m_heldLeft.clear();
    for (const Entry& entry : m_entries) {
      if (entry.card != nullptr && entry.card->isShown() && inLeftColumn(entry)) {
        m_heldLeft.emplace_back(entry.card, entry.card->slot());
      }
    }
    m_heldView = m_panes->geometry();
    qDebug().noquote() << QStringLiteral("Floating left column held");
    return;
  }
  if (!std::exchange(m_leftHeld, false)) {
    return;
  }
  m_heldLeft.clear();
  m_heldView = QRect();
  m_leftLetGo = true;
  qDebug().noquote() << QStringLiteral("Floating left column released");
  // Once, for the contents as they are now (with the other layouts asked
  // for meanwhile).
  requestLayout();
}

void FloatingLayout::showEvent(QShowEvent* event) {
  QWidget::showEvent(event);
  if (!m_windowed) {
    return;
  }
  // The cards' windows follow the window that they are children of.
  if (m_hostWindow != window()) {
    if (m_hostWindow) {
      m_hostWindow->removeEventFilter(this);
    }
    m_hostWindow = window();
    m_hostWindow->installEventFilter(this);
  }
  for (const Entry& entry : m_entries) {
    if (entry.card != nullptr) {
      entry.card->hostVisibilityChanged(true);
    }
  }
  if (m_band != nullptr) {
    m_band->hostVisibilityChanged(true);
  }
  requestLayout();
}

void FloatingLayout::hideEvent(QHideEvent* event) {
  QWidget::hideEvent(event);
  if (!m_windowed) {
    return;
  }
  // Native tool windows do not inherit this page's visibility. A document
  // tab can hide while its containing frame remains visible.
  for (const Entry& entry : m_entries) {
    if (entry.card != nullptr) {
      entry.card->hostVisibilityChanged(false);
    }
  }
  if (m_band != nullptr) {
    m_band->hostVisibilityChanged(false);
  }
}

bool FloatingLayout::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_hostWindow.data()) {
    // The window moved, resized or changed (full screen): the cards' windows
    // are placed again, in screen coordinates.
    if (event->type() == QEvent::Move || event->type() == QEvent::Resize ||
        event->type() == QEvent::WindowStateChange) {
      requestLayout();
    }
    return false;
  }
  switch (event->type()) {
  case QEvent::Resize:
  case QEvent::Move:
    if (watched == m_panes) {
      layoutCards();
    } else if (watched == m_header || qobject_cast<GlassCard*>(watched) != nullptr) {
      // A native card can grow to its layout's minimum after a content or
      // font change. Stack its neighbours against the actual new bounds.
      requestLayout();
    }
    break;
  case QEvent::Show:
  case QEvent::Hide:
  case QEvent::ShowToParent: // a top row's part, also while the row is hidden
  case QEvent::HideToParent:
  case QEvent::LayoutRequest:
    if (watched != m_panes) {
      requestLayout();
    }
    break;
  default:
    break;
  }
  return false;
}

void FloatingLayout::resizeEvent(QResizeEvent* event) {
  QWidget::resizeEvent(event);
  // The view is resized by the layout, which comes after this event.
  requestLayout();
}

void FloatingLayout::setMessageBand(MessageBand* band) {
  m_band = new GlassCard(this);
  m_band->setObjectName(QStringLiteral("messageBandCard"));
  m_band->setWindowed(m_windowed);
  m_band->setContent(band, kBandMargins);
  m_bandContent = band;
  m_band->hide();
  m_band->installEventFilter(this);
  connect(band, &MessageBand::layoutChanged, this, &FloatingLayout::updateBand);
  updateBand();
}

void FloatingLayout::updateBand() {
  if (m_band == nullptr) {
    return;
  }
  const bool wanted = m_bandContent->hasMessage();
  if (wanted != m_band->isShown()) {
    m_band->setVisible(wanted);
  }
  if (wanted && !m_windowed) {
    m_band->raise();
  }
  requestLayout();
}

void FloatingLayout::layoutCards() {
  if (m_inLayout) {
    return;
  }
  m_inLayout = true;
  const QRect view = m_panes->geometry();
  const auto visible = [](const Entry& entry) { return entry.card != nullptr && entry.card->isShown(); };
  const auto sized = [&](const Entry& entry, int width, int limit) {
    GlassCard* card = entry.card;
    const int hint = entry.sizing.contentHeight ? entry.sizing.contentHeight()
                                                : (card->content() != nullptr ? card->content()->sizeHint().height() : 0);
    const int height = std::min(card->heightForContent(hint), std::max(limit, card->heightForContent(0)));
    return QSize(width, height);
  };

  // The bottom card first: the others stay above it. `floor` is the
  // lowest free y (exclusive) for the cards and the message band.
  int floor = view.bottom() + 1 - kMargin;
  bool hasBottom = false;
  int bottomEdge = 0; // the top of the lowest bottom card
  QRect topBottom;    // the highest bottom card (the timeline)
  // A bottom card revealed over the view (setCardOverlay): at the bottom
  // margin, raised at the end, taking no room.
  QPointer<GlassCard> overlayCard;
  for (const Entry& entry : m_entries) {
    if (!visible(entry) || entry.anchor != Anchor::Bottom) {
      continue;
    }
    const int width = entry.sizing.width > 0 ? entry.sizing.width : view.width() - 2 * kMargin;
    const QSize size = sized(entry, width, view.height() / 2);
    if (entry.overlay) {
      const int bottom = view.bottom() + 1 - kMargin;
      entry.card->setSlot(
          QRect(view.left() + (view.width() - size.width()) / 2, bottom - size.height(), size.width(), size.height()));
      overlayCard = entry.card;
      continue;
    }
    entry.card->setSlot(
        QRect(view.left() + (view.width() - size.width()) / 2, floor - size.height(), size.width(), size.height()));
    floor = entry.card->slot().y() - kGap;
    hasBottom = true;
    bottomEdge = entry.card->slot().y() - kGap;
    topBottom = entry.card->slot();
  }
  // The message band (mitcad#1042) right above the timeline, as wide as it
  // and at least as high, room for two lines of text; the other cards stay
  // above it. Its stub keeps the band's room (the cards above do not move
  // as messages come and fade), one line high and as wide as its text,
  // centred on the timeline.
  if (m_band != nullptr && m_band->isShown()) {
    const int left = topBottom.isValid() ? topBottom.left() : view.left() + kMargin;
    const int width = topBottom.isValid() ? topBottom.width() : view.width() - 2 * kMargin;
    m_bandContent->setAvailableWidth(width - kBandMargins.left() - kBandMargins.right());
    const int row = std::max(topBottom.isValid() ? topBottom.height() : 0,
                             m_band->heightForContent(m_bandContent->fullHeight()));
    if (m_bandContent->isStub()) {
      const int high = m_band->heightForContent(m_bandContent->sizeHint().height());
      const int wide = std::min(width, m_band->sizeHint().width());
      m_band->setSlot(QRect(left + (width - wide) / 2, floor - high, wide, high));
    } else {
      m_band->setSlot(QRect(left, floor - row, width, row));
    }
    m_bandRow = QRect(left, floor - row, width, row);
    floor -= row + kGap;
    hasBottom = true;
    bottomEdge = floor;
    const QString placed = QStringLiteral("Message band placed: %1 %2,%3 %4x%5, row %6, timeline %7,%8 %9x%10")
                               .arg(m_bandContent->isStub() ? QStringLiteral("stub") : QStringLiteral("full"))
                               .arg(m_band->slot().x())
                               .arg(m_band->slot().y())
                               .arg(m_band->slot().width())
                               .arg(m_band->slot().height())
                               .arg(row)
                               .arg(topBottom.x())
                               .arg(topBottom.y())
                               .arg(topBottom.width())
                               .arg(topBottom.height());
    if (placed != m_loggedBand && window() != nullptr && window()->isVisible()) {
      m_loggedBand = placed;
      qDebug().noquote() << placed;
    }
  }
  const int cardsBottom = floor;
  // While no message shows, Multiple Viewports' panes and the upper right
  // cards leave the band's row free all the same (mitcad#7663, mitcad#8158):
  // each tool step's hint comes and fades, and they would change their size
  // under the pointer every time.
  int bandRow = 0;
  if (m_band != nullptr && !m_band->isShown()) {
    bandRow = kGap + std::max(topBottom.isValid() ? topBottom.height() : 0,
                                   m_band->heightForContent(m_bandContent->fullHeight()));
  }

  // The top bar above the view (the title bar row, the workspace switch, the
  // ribbon's groups, the notices; mitcad#419): no card reaches under it,
  // whatever the view's top says, at any window size and however the
  // ribbon's groups collapse.
  int barBottom = view.top();
  if (m_header != nullptr && !m_header->isHidden()) {
    barBottom = std::max(barBottom, m_header->geometry().bottom() + 1);
  }
  // The rows floating at the top of the view (mitcad#425): one under the
  // other, as wide as the view less the margins; the other cards and the
  // orientation cube below the last one.
  int rowTop = barBottom + kMargin;
  int rowsBottom = -1; // none shown
  std::vector<QRect> rowCards; // in the view's coordinates
  // A hidden row revealed over the view (setRowHidden): placed where it
  // would be, raised over the cards at the end, taking no room.
  QPointer<QWidget> overlayRow;
  QRect overlaySlot;
  // The lowest row shown, its place and where its whole slot is in
  // rowCards (mitcad#2872: the cube may nest in its free corner).
  Row* lowestRow = nullptr;
  QRect lowestSlot;
  std::optional<std::size_t> lowestWhole;
  for (Row& row : m_rows) {
    QWidget* widget = row.widget;
    if (widget == nullptr) {
      continue;
    }
    if (row.hidden && !row.overlay) {
      if (!widget->isHidden()) {
        widget->hide();
      }
      continue;
    }
    if (!row.parts.empty()) {
      const bool any = std::any_of(row.parts.begin(), row.parts.end(),
                                   [](const QPointer<QWidget>& part) { return part != nullptr && !part->isHidden(); });
      if (widget->isHidden() == any) {
        widget->setVisible(any);
      }
    }
    if (widget->isHidden()) {
      continue;
    }
    // The height it asks for, within its minimum and maximum: a fixed
    // height is not in a layout's size hint (mitcad#429: the title row's
    // card had its layout's hint, lower than the row's fixed height, and cut
    // the row's controls at the bottom).
    const auto hinted = [](const QWidget* hinting) {
      return std::clamp(hinting->sizeHint().height(), hinting->minimumHeight(), hinting->maximumHeight());
    };
    auto* card = qobject_cast<GlassCard*>(widget);
    const int height = card != nullptr && card->content() != nullptr ? card->heightForContent(hinted(card->content()))
                                                                     : hinted(widget);
    // A bar (setFlushRow) from the view's top edge to edge.
    const QRect slot = row.flush ? QRect(view.left(), rowTop - kMargin, view.width(), height)
                                 : QRect(view.left() + kMargin, rowTop, std::max(0, view.width() - 2 * kMargin), height);
    if (card != nullptr) {
      card->setSlot(slot);
    } else {
      widget->setGeometry(slot);
    }
    if (!m_windowed) {
      widget->raise();
    }
    if (row.overlay && !m_windowed) {
      overlayRow = widget;
      overlaySlot = slot;
      continue;
    }
    rowTop = slot.bottom() + 1 + kGap;
    rowsBottom = slot.bottom() + 1;
    lowestRow = &row;
    lowestSlot = slot;
    lowestWhole.reset();
    // (Its mask is the cube's cut-out alone while it gives one, below.)
    if (row.cards && (widget->mask().isEmpty() || !row.cutout.isEmpty())) {
      // A row of parts that is one card (the toolbar panel, mitcad#1990):
      // the view is covered between its parts too.
      lowestWhole = rowCards.size();
      rowCards.push_back(slot.translated(-view.topLeft()));
    }
    for (const auto& named : cardsOf(row)) {
      rowCards.push_back(named.second.translated(slot.topLeft() - view.topLeft()));
    }
  }
  // The cards on the left, then the free area for the view's overlays: the
  // cube's corner, below the rows and pushed down under a card that reaches
  // it.
  const int topLimit = rowsBottom >= 0 ? rowsBottom + kGap : barBottom + kMargin;
  int insetTop = rowsBottom >= 0 ? rowsBottom + kGap - view.top() : 0;
  const Entry* stackableLeft = nullptr;
  const Entry* stackableRight = nullptr;
  for (const Entry& entry : m_entries) {
    if (!visible(entry)) {
      continue;
    }
    if (entry.card == m_stackableLeft) {
      stackableLeft = &entry;
    } else if (entry.card == m_stackableRight) {
      stackableRight = &entry;
    }
  }
  const bool stackable = stackableLeft != nullptr && stackableRight != nullptr;
  const int workspaceWidth = stackable ? std::max(stackableLeft->sizing.width, stackableRight->sizing.width) : 0;
  // The panels on the right edge (the chat, mitcad#947): as high as the
  // room from the rows to the bottom card; the upper right cards and the
  // orientation cube left of them.
  int rightEdge = view.right() + 1 - kMargin;
  Entry* stackedRightPanel = nullptr;
  const int sideRoom = std::max(1, view.width() - 2 * kMargin);
  // As wide as asked or dragged (its left edge, mitcad#3197), at most two
  // thirds of the view; at least the least width its grip allows (the
  // Chat's message field and buttons) while the view has that room.
  const auto rightWidth = [&](const Entry& entry) {
    int wanted = entry.sizing.width > 0 ? entry.sizing.width : 340;
    if (entry.sizing.widthFor) {
      if (const int asked = entry.sizing.widthFor(view.width(), std::max(0, cardsBottom - topLimit)); asked > 0) {
        wanted = asked;
      }
    }
    return std::max(std::min(entry.card->adjustableMinimumWidth(), sideRoom),
                    std::min(wanted, std::max(1, sideRoom * 2 / 3)));
  };
  // A panel that is to leave the view more room than the right edge's
  // panels do goes into the left column (Sizing::leastBeside, mitcad#7743).
  int beside = view.width() - kMargin;
  for (const Entry& entry : m_entries) {
    if (visible(entry) && entry.anchor == Anchor::Right) {
      beside -= rightWidth(entry) + kGap;
    }
  }
  for (Entry& entry : m_entries) {
    const int least = entry.sizing.leastBeside ? entry.sizing.leastBeside() : 0;
    entry.inLeft = visible(entry) && entry.anchor == Anchor::Right && least > 0 && beside < least;
  }
  for (Entry& entry : m_entries) {
    if (!visible(entry) || entry.anchor != Anchor::Right || entry.inLeft) {
      continue;
    }
    int width = rightWidth(entry);
    if (stackable) {
      const int available = sideRoom - workspaceWidth - kGap;
      if (available < entry.card->adjustableMinimumWidth() && stackedRightPanel == nullptr) {
        // Even a narrow Chat would leave the settings card too little
        // room. Give Chat a row below both workspace cards.
        stackedRightPanel = &entry;
        continue;
      }
      width = std::min(width, std::max(1, available));
    }
    const int height = std::max(entry.card->heightForContent(0), cardsBottom - topLimit);
    entry.card->setSlot(QRect(rightEdge - width, topLimit, width, height));
    entry.maxContent = std::max(0, height - entry.card->heightForContent(0));
    rightEdge -= width + kGap;
  }
  // How far the cube and the upper right cards move left (0: none).
  const int rightPanels = view.right() + 1 - kMargin - rightEdge;
  const int workspaceRoom = rightEdge - (view.left() + kMargin);
  const bool stacked = stackable && (stackedRightPanel != nullptr ||
      (rightPanels > 0 && workspaceRoom < stackableLeft->sizing.width + stackableRight->sizing.width + kGap));
  const int cubeShift = rightPanels > 0 ? kMargin + rightPanels : 0;
  const int cubeArea = m_viewer->cubeAreaSize(); // at the cube's size (mitcad#2071)
  // How far down the corner reaches, its axis triad's letters below the
  // square included whichever way the view turns (mitcad#5669): the cards
  // below the cube start there.
  const int cubeDepth = std::max(cubeArea, m_viewer->cubeCornerDepth());
  const int cubeLeft = view.right() + 1 - cubeShift - cubeArea;
  const QRect cubeCorner(cubeLeft, view.top() + insetTop, cubeArea, cubeArea);
  // The cube in the lowest row's upper right corner (mitcad#2872, GitHub
  // mitcad/Mitcad#916; mitcad#3093): only with Compact view, beside the
  // toolbar panel's tabs, the search moved left, when the whole corner fits
  // right of the tab row's contents and the groups; else (and always
  // without Compact view, at any window size) below the rows as before.
  // A cube the user moved elsewhere (mitcad#3347) is not nested, does not
  // push the upper right cards down and is not pushed down by a left card:
  // it keeps off the cards itself (OcctViewer::setCubeRoom, below).
  // A hidden cube (Show the orientation cube off, mitcad#5428) takes no
  // room: as a moved one, the upper right cards start below the rows and
  // no left card pushes the corner down; it is not nested either.
  // With Multiple Viewports (mitcad#7663) it is in the active pane, inside
  // the cards, and takes no room of theirs either.
  const bool cubeShown = m_viewer->cubeShown() && !m_panes->isMultiple();
  const bool cubeAtDefault = cubeShown && m_viewer->cubePlace().isDefault();
  std::optional<CubeNest> nest;
  if (m_compactCorner && cubeAtDefault && lowestRow != nullptr && lowestRow->freeCorner && lowestRow->setCutout) {
    const QRect free = lowestRow->freeCorner();
    if (!free.isEmpty()) {
      nest = nestCube(m_compactCorner, lowestSlot, free.translated(lowestSlot.topLeft()), cubeLeft, cubeArea,
                      topLimit, kGap);
    }
  }
  // The upper left cards (Projects, Configuration, Browser) stack in the
  // order they were added and share the column from the rows down to the
  // bottom card (mitcad#1020): each at most its content's height, the
  // rest shared by the user's split or evenly.
  std::vector<Entry*> left;
  for (Entry& entry : m_entries) {
    if (visible(entry) && (inLeftColumn(entry) || (stacked && &entry == stackableRight))) {
      left.push_back(&entry);
    }
  }
  if (stackedRightPanel != nullptr) {
    left.push_back(stackedRightPanel);
  }
  // Reserve room above a stack that leaves no space for the cube beside
  // it. A saved cube position can then resolve around the stacked cards
  // even when they take the whole width.
  const bool cubeAboveStack =
      cubeShown && stacked && (stackedRightPanel != nullptr || workspaceRoom - workspaceWidth < cubeArea);
  const int cubeTopInStack = nest ? nest->top : topLimit;
  const int columnTop = cubeAboveStack ? std::max(topLimit, cubeTopInStack + cubeDepth + kGap) : topLimit;
  const int column = std::max(0, cardsBottom - columnTop - kGap * std::max(0, static_cast<int>(left.size()) - 1));
  // What an open card has around its content: its header and margins.
  const auto openFrame = [](const GlassCard* card) {
    return card->headerHeight() + card->contentMargins().top() + card->contentMargins().bottom();
  };
  std::vector<ColumnClaim> claims;
  std::vector<int> contents; // the height each card's content asks for, also a collapsed card's
  int open = 0;
  for (const Entry* entry : left) {
    GlassCard* card = entry->card;
    ColumnClaim claim;
    // The column decides a left card's height (mitcad#1020): a card in a
    // native tool window (glassActive) would otherwise keep its layout's
    // minimum whatever its slot, and push the cards below it out of a short
    // window (a 2x macOS one). Its share still keeps that minimum while
    // the column has room for it (its toolbar and a row of its content);
    // when it has not, the lower cards give way (below).
    QLayout* layout = card->layout();
    if (layout != nullptr && layout->sizeConstraint() != QLayout::SetNoConstraint) {
      layout->setSizeConstraint(QLayout::SetNoConstraint);
      card->setMinimumSize(0, 0);
    }
    if (layout != nullptr && !card->isCollapsed()) {
      layout->activate();
    }
    claim.floor = std::max(card->heightForContent(0),
                           layout != nullptr && !card->isCollapsed() ? layout->minimumSize().height() : 0);
    claim.fixed = card->isCollapsed();
    const int share = static_cast<int>((view.height() - 2 * kMargin) * entry->sizing.maxHeightShare);
    const int hint = entry->sizing.contentHeight
                         ? entry->sizing.contentHeight()
                         : (card->content() != nullptr ? card->content()->sizeHint().height() : 0);
    claim.want = std::max(claim.floor, std::min(card->heightForContent(hint), std::max(share, claim.floor)));
    open += claim.fixed ? 0 : 1;
    claims.push_back(claim);
    contents.push_back(std::min(hint, std::max(0, share - openFrame(card))));
  }
  const auto weigh = [this, &left, column](std::vector<ColumnClaim>& shares, int openCards) {
    if (m_split.empty()) {
      return;
    }
    // The user's heights are the shares' weights; a card shown since gets
    // an even share of the column.
    const double even = static_cast<double>(std::max(1, column)) / std::max(1, openCards);
    for (std::size_t i = 0; i < left.size(); ++i) {
      const QString name = left[i]->card->objectName();
      const auto found = std::find_if(m_split.begin(), m_split.end(),
                                      [&name](const std::pair<QString, int>& kept) { return kept.first == name; });
      shares[i].weight = found != m_split.end() ? std::max(1, found->second) : even;
    }
  };
  weigh(claims, open);
  const std::vector<int> heights = shareColumn(claims, column);
  // A held column (holdLeftColumn, mitcad#3799): its cards keep the slots
  // they had at the hold while the view keeps its size.
  const auto heldSlot = [this, &view](const GlassCard* card) -> std::optional<QRect> {
    if (!m_leftHeld || view != m_heldView) {
      return std::nullopt;
    }
    for (const auto& [held, slot] : m_heldLeft) {
      if (held.data() == card) {
        return slot;
      }
    }
    return std::nullopt;
  };
  int leftTop = columnTop;
  for (std::size_t i = 0; i < left.size(); ++i) {
    Entry& entry = *left[i];
    // Within the column, above the card below it (the timeline): when the
    // cards' least heights do not fit, the lower ones give way, as before
    // the column was shared; a card never ends below the column.
    const int height = std::max(1, std::min(heights[i], cardsBottom - leftTop));
    const int frame = openFrame(entry.card);
    const std::optional<QRect> held = heldSlot(entry.card);
    if (!held) {
      // (A held card's as at the hold, until the release lays the column
      // out.)
      entry.want = claims[i].want; // where a split drag stops (mitcad#1152)
      // Its content at its largest: the height it would get wanting all of
      // the column (mitcad#426: the Browser folds a design opened whose rows
      // would not fit it), a collapsed card's as if it were open.
      std::vector<ColumnClaim> greedy = claims;
      if (greedy[i].fixed) {
        greedy[i].fixed = false;
        weigh(greedy, open + 1);
      }
      greedy[i].want = std::numeric_limits<int>::max() / 4;
      entry.maxContent = std::max(0, shareColumn(greedy, column)[i] - frame);
    }
    // The height its content gets; a collapsed card's, the one it would get
    // open, so that its width is the same as when it opens and the History
    // list under the Browser keeps its own (mitcad#7577).
    const int content =
        entry.card->isCollapsed() ? std::min(contents[i], std::max(0, entry.maxContent)) : std::max(0, height - frame);
    // A width the user chose (mitcad#529), or one that follows the card's
    // content (mitcad#1932), within the view.
    int wanted = entry.sizing.width > 0 ? entry.sizing.width : 260;
    if (entry.sizing.widthFor) {
      if (const int asked = entry.sizing.widthFor(view.width(), content); asked > 0) {
        wanted = asked;
      }
    }
    const bool paired = stacked && (&entry == stackableLeft || &entry == stackableRight);
    const bool fullRow = stackedRightPanel != nullptr && (paired || &entry == stackedRightPanel);
    int width = std::min(wanted, std::max(1, view.width() - 2 * kMargin));
    if (fullRow || paired) {
      width = fullRow ? std::max(1, workspaceRoom) : std::min(workspaceWidth, std::max(1, workspaceRoom));
    }
    entry.card->setSlot(held ? *held : QRect(view.left() + kMargin, leftTop, width, height));
    leftTop = entry.card->slot().bottom() + 1 + kGap;
    if (cubeAtDefault && entry.card->slot().intersects(cubeCorner)) {
      insetTop = std::max(insetTop, entry.card->slot().bottom() + 1 + kGap - view.top());
    }
    // A left card that reaches the nested corner (a narrow window): the
    // cube goes below the cards as before.
    if (nest && entry.card->slot().intersects(QRect(cubeLeft, nest->top, cubeArea, cubeArea))) {
      nest.reset();
    }
  }
  // The first layout after a hold let go (mitcad#3842): the column laid out
  // for the latest contents, once.
  if (m_leftLetGo && !m_leftHeld) {
    m_leftLetGo = false;
    qDebug().noquote() << QStringLiteral("Floating left column laid out after the hold");
  }
  // The cube's own top (the free area's for the other overlays stays
  // insetTop), and the cut-out each row is given.
  const int cubeTop = nest ? nest->top - view.top() : insetTop;
  for (Row& row : m_rows) {
    if (!row.setCutout) {
      continue;
    }
    const QRect cutout = nest && &row == lowestRow ? nest->cutout.translated(-lowestSlot.topLeft()) : QRect();
    if (cutout != row.cutout) {
      row.cutout = cutout;
      row.setCutout(cutout);
    }
  }
  if (nest && lowestWhole) {
    // The row covers the view less the cube's corner.
    rowCards.erase(rowCards.begin() + static_cast<std::ptrdiff_t>(*lowestWhole));
    for (const QRect& part : QRegion(lowestSlot).subtracted(QRegion(nest->cutout))) {
      rowCards.push_back(part.translated(-view.topLeft()));
    }
  }
  if (window() != nullptr && window()->isVisible()) {
    QString corner = !cubeShown      ? QStringLiteral("Floating cube corner: hidden")
                     : cubeAtDefault ? QStringLiteral("Floating cube corner: below the rows")
                                     : QStringLiteral("Floating cube corner: moved by the user");
    if (nest && lowestRow != nullptr && lowestRow->widget != nullptr) {
      const QPoint at = mapTo(window(), QPoint(cubeLeft, nest->top));
      corner = QStringLiteral("Floating cube corner: in %1 at %2,%3 %4x%4")
                   .arg(lowestRow->widget->objectName())
                   .arg(at.x())
                   .arg(at.y())
                   .arg(cubeArea);
    }
    if (corner != m_loggedCubeCorner) {
      m_loggedCubeCorner = corner;
      qDebug().noquote() << corner;
    }
  }
  // The boundaries between open neighbours: a handle in each gap.
  m_splitPairs.clear();
  for (std::size_t i = 0; i + 1 < left.size(); ++i) {
    // The automatic workspace stack has no saved split in the Design column.
    if (stacked && (left[i] == stackableRight || left[i + 1] == stackableRight ||
                    left[i + 1] == stackedRightPanel)) {
      continue;
    }
    GlassCard* above = left[i]->card;
    GlassCard* below = left[i + 1]->card;
    if (above->isCollapsed() || below->isCollapsed()) {
      continue;
    }
    const QRect top = above->slot();
    const QRect bottom = below->slot();
    QWidget* handle = splitHandle(static_cast<int>(m_splitPairs.size()));
    handle->setGeometry(top.left(), top.bottom() + 1, std::max(top.width(), bottom.width()),
                        std::max(1, bottom.top() - top.bottom() - 1));
    handle->show();
    if (!m_windowed) {
      handle->raise();
    }
    m_splitPairs.emplace_back(above->objectName(), below->objectName());
  }
  for (std::size_t i = m_splitPairs.size(); i < m_splitHandles.size(); ++i) {
    if (m_splitHandles[i] != nullptr) {
      m_splitHandles[i]->hide();
    }
  }
  int cubeRight = cubeShift; // how far the cube moves left of a tall card on the right
  for (Entry& entry : m_entries) {
    if (!visible(entry) || entry.anchor != Anchor::TopRight || (stacked && &entry == stackableRight)) {
      entry.besideCube = false;
      continue;
    }
    // Under the cube, and its arrows; below the top bar in any case. A card
    // taller than the room under the cube scrolls there, so that the cube
    // stays at the upper right (mitcad#2872, GitHub mitcad/Mitcad#916: it
    // was pushed toward the view's middle), while it keeps at least half
    // the room it would have from the rows down (cardBesideCube); in a
    // shorter window it grows up to the top first, the cube moving to its
    // left, before it scrolls (mitcad#655: 3D Print's panel).
    // Within the view (the Command card grows with Text size and Icon size,
    // mitcad#1846).
    const int width = std::min(entry.sizing.width > 0 ? entry.sizing.width : 300,
                               std::max(1, view.width() - 2 * kMargin));
    const int share = static_cast<int>((view.height() - 2 * kMargin) * entry.sizing.maxHeightShare);
    // A cube nested in the toolbar panel's corner (Compact view,
    // mitcad#2872, mitcad#3093) stays there: the card starts below it and scrolls rather than move up
    // and push the cube into the view.
    // A cube moved elsewhere (mitcad#3347) keeps off the card instead: the
    // card starts below the rows. Below the cube means below its axis
    // triad's lowest reach too (cubeDepth, mitcad#5669): the triad's ends
    // and letters reach below the corner's square in some turns of the
    // view, the X axis's in the default one.
    int top = cubeAtDefault ? std::max(view.top() + cubeTop + cubeDepth, topLimit) : topLimit;
    // Above the message band's row whether a message shows or not: a card as
    // high as its room keeps its height and its side of the cube as hints
    // come and fade (mitcad#8158).
    const int steadyBottom = cardsBottom - bandRow;
    int limit = std::min(share, steadyBottom - top);
    QSize size = sized(entry, width, limit);
    const int tallLimit = std::min(share, steadyBottom - topLimit);
    const QSize tall = sized(entry, width, tallLimit);
    entry.besideCube =
        !nest && top > topLimit && cardBesideCube(tall.height(), limit, tallLimit, entry.besideCube);
    if (entry.besideCube) {
      top = topLimit;
      limit = tallLimit;
      size = tall;
      cubeRight = std::max(cubeRight, kMargin + rightPanels + size.width() + kGap);
    }
    entry.card->setSlot(QRect(rightEdge - size.width(), top, size.width(), size.height()));
    entry.maxContent = std::max(0, limit - entry.card->heightForContent(0));
  }
  // The bottom centre cards (the navigation bar, mitcad#1086): just above
  // the message band's row (mitcad#1042) or, without it, the bottom card,
  // in the middle of the free width between the side cards and the
  // sketch's badge that reach into their row.
  for (Entry& entry : m_entries) {
    if (!visible(entry) || entry.anchor != Anchor::BottomCenter) {
      continue;
    }
    GlassCard* card = entry.card;
    const int hint = entry.sizing.contentHeight
                         ? entry.sizing.contentHeight()
                         : (card->content() != nullptr ? card->content()->sizeHint().height() : 0);
    const int height = card->heightForContent(hint);
    const int width = std::min(entry.sizing.width > 0 ? entry.sizing.width : card->sizeHint().width(),
                               std::max(1, view.width() - 2 * kMargin));
    const int top = floor - height;
    int freeLeft = view.left() + kMargin;
    int freeRight = view.right() + 1 - kMargin;
    if (m_viewer->badgeWidth() > 0 && !m_panes->isMultiple()) { // the sketch's badge, at the bottom left
      freeLeft = std::max(freeLeft, view.left() + m_viewer->badgeWidth() + kGap);
    }
    for (const Entry& other : m_entries) {
      if (!visible(other) || other.anchor == Anchor::Bottom || other.anchor == Anchor::BottomCenter ||
          other.anchor == Anchor::Center) {
        continue;
      }
      const QRect slot = other.card->slot();
      if (slot.bottom() < top - kGap || slot.top() > floor) {
        continue; // not in its row
      }
      if (inLeftColumn(other) || (stacked && &other == stackableRight) || &other == stackedRightPanel) {
        freeLeft = std::max(freeLeft, slot.right() + 1 + kGap);
      } else {
        freeRight = std::min(freeRight, slot.left() - kGap);
      }
    }
    // Centred in the free width; where that is narrower than the card, at
    // its left end.
    const int x = freeLeft + std::max(0, (freeRight - freeLeft - width) / 2);
    card->setSlot(QRect(x, top, width, height));
    floor = top - kGap;
  }
  // The centred cards (mitcad#2367): most of the room between the rows and
  // the bottom card, over the other cards.
  for (Entry& entry : m_entries) {
    if (!visible(entry) || entry.anchor != Anchor::Center) {
      continue;
    }
    const QRect area(view.left() + kMargin, topLimit, std::max(1, view.width() - 2 * kMargin),
                     std::max(1, cardsBottom - topLimit));
    QRect slot = centredPaneRect(area);
    slot.setHeight(std::max(slot.height(), entry.card->heightForContent(0)));
    entry.card->setSlot(slot);
    entry.maxContent = std::max(0, slot.height() - entry.card->heightForContent(0));
  }
  if (!m_windowed) { // the child windows keep their order
    for (const Entry& entry : m_entries) {
      if (visible(entry)) {
        entry.card->raise();
      }
    }
    for (const Entry& entry : m_entries) {
      if (visible(entry) && entry.anchor == Anchor::Center) {
        entry.card->raise();
      }
    }
    if (m_band != nullptr && !m_band->isHidden()) {
      m_band->raise();
    }
    // The revealed bottom card over the message band and the navigation
    // bar (mitcad#3663), under the revealed row.
    if (overlayCard != nullptr && !overlayCard->isHidden()) {
      overlayCard->raise();
    }
    // The revealed row over every card (mitcad#2426).
    if (overlayRow != nullptr && !overlayRow->isHidden()) {
      overlayRow->raise();
    }
  }
  const int overlayBottom = hasBottom ? view.bottom() + 1 - bottomEdge : 0;
  ViewCovering covering; // for the view, or the pane it is over (mitcad#7663)
  // Where a cube the user moved may be (mitcad#3347, view coordinates):
  // below the rows, above the bottom cards, inside the right edge's panels;
  // and the cards it keeps off (the Browser column, the upper right cards,
  // the navigation bar, the message band). The sketch's badge is the
  // view's own (setBadgeArea).
  {
    const int roomTop = topLimit - view.top();
    const QRect room(0, roomTop, std::max(0, view.width() - cubeShift),
                     std::max(0, view.height() - overlayBottom - roomTop));
    std::vector<CubeCard> cubeCards;
    for (const Entry& entry : m_entries) {
      if (visible(entry) && (inLeftColumn(entry) || entry.anchor == Anchor::TopRight ||
                             entry.anchor == Anchor::BottomCenter || &entry == stackedRightPanel)) {
        cubeCards.push_back({entry.card->objectName(), entry.card->slot().translated(-view.topLeft())});
      }
    }
    if (m_band != nullptr && m_band->isShown()) {
      cubeCards.push_back({m_band->objectName(), m_band->slot().translated(-view.topLeft())});
    }
    covering.cubeRoom = room;
    covering.cubeCards = std::move(cubeCards);
  }
  covering.insets = QMargins(0, insetTop, cubeRight, overlayBottom);
  covering.cubeInsets = QMargins(0, cubeTop, cubeRight, overlayBottom);
  covering.messageRow = bandRow;
  std::vector<QRect>& covered = covering.covered;
  for (const Entry& entry : m_entries) {
    if (visible(entry)) {
      // A bare card (the Browser's Rows background) covers only where it
      // takes the mouse (mitcad#1932).
      covered.push_back(entry.card->coveredRect().translated(-view.topLeft()));
    }
  }
  if (m_band != nullptr && m_band->isShown()) {
    covered.push_back(m_band->slot().translated(-view.topLeft()));
  }
  if (overlayRow != nullptr && !overlayRow->isHidden()) {
    covered.push_back(overlaySlot.translated(-view.topLeft()));
  }
  // The rows' cards: the free area starts below them, and the view picks
  // between them.
  covering.topCards = rowCards;
  covering.topBottom = rowsBottom >= 0 ? rowsBottom - view.top() : 0;
  // The cards' whole rectangles, a bare card's too: the view's hint keeps
  // clear of them (mitcad#5568); last, so that the hint placed again then
  // sees the top cards as well.
  std::vector<QRect>& cardSlots = covering.cardSlots;
  for (const Entry& entry : m_entries) {
    if (visible(entry)) {
      cardSlots.push_back(entry.card->slot().translated(-view.topLeft()));
    }
  }
  if (m_band != nullptr && m_band->isShown()) {
    cardSlots.push_back(m_band->slot().translated(-view.topLeft()));
  }
  if (overlayRow != nullptr && !overlayRow->isHidden()) {
    cardSlots.push_back(overlaySlot.translated(-view.topLeft()));
  }
  // Multiple Viewports' panes (mitcad#7663) stand between the side cards,
  // the rows and the lowest cards.
  {
    int left = view.left() + kMargin;
    int right = view.right() + 1 - kMargin;
    for (const Entry& entry : m_entries) {
      if (!visible(entry) || entry.anchor == Anchor::Bottom || entry.anchor == Anchor::BottomCenter ||
          entry.anchor == Anchor::Center) {
        continue;
      }
      const QRect slot = entry.card->slot();
      if (entry.anchor == Anchor::TopLeft || (stacked && &entry == stackableRight) || &entry == stackedRightPanel) {
        left = std::max(left, slot.right() + 1 + kGap);
      } else {
        right = std::min(right, slot.left() - kGap);
      }
    }
    const QRect whole(view.left() + kMargin, topLimit, std::max(0, view.width() - 2 * kMargin),
                      std::max(0, floor - bandRow - topLimit));
    const QRect free(left, whole.top(), std::max(0, right - left), whole.height());
    m_panes->setPaneArea(free.translated(-view.topLeft()), whole.translated(-view.topLeft()));
  }
  m_panes->setCovering(std::move(covering));
  m_inLayout = false;
  logCards();
}

void FloatingLayout::logCards() {
  if (!uiPlacesLogged()) {
    return;
  }
  QWidget* host = window();
  if (host == nullptr || !host->isVisible()) {
    return;
  }
  // A card on its way to another slot (mitcad#2367): logged where it ends,
  // not at each step of the move (its last step lays the cards out again).
  if (std::any_of(m_entries.begin(), m_entries.end(),
                  [](const Entry& entry) { return entry.card != nullptr && entry.card->slotMoving(); })) {
    return;
  }
  // The bottom of the bar above the cards in the window: the menu bar (none
  // on macOS) and the header, as they are placed. The document's own main
  // window may sit in a document frame (mitcad#1172), below the frame's menu
  // bar and tabs: the bar ends at its top, or at its own menu bar's bottom.
  int barBottom = 0;
  const QMainWindow* mainWindow = nullptr;
  for (QWidget* parent = parentWidget(); parent != nullptr && mainWindow == nullptr; parent = parent->parentWidget()) {
    mainWindow = qobject_cast<const QMainWindow*>(parent);
  }
  if (mainWindow != nullptr) {
    barBottom = mainWindow == host ? 0 : mainWindow->mapTo(host, QPoint(0, 0)).y();
    if (mainWindow->menuWidget() != nullptr && mainWindow->menuWidget()->isVisible()) {
      barBottom = mainWindow->menuWidget()->mapTo(host, QPoint(0, mainWindow->menuWidget()->height())).y();
    }
  }
  if (m_header != nullptr && m_header->isVisible()) {
    barBottom = std::max(barBottom, m_header->mapTo(host, QPoint(0, m_header->height())).y());
  }
  const auto entryText = [](const QString& name, const QPoint& at, const QSize& size) {
    return QStringLiteral("%1 %2,%3 %4x%5").arg(name).arg(at.x()).arg(at.y()).arg(size.width()).arg(size.height());
  };
  // The rows' cards first (mitcad#425), and the bottom of the lowest.
  QStringList cards;
  int rowsBottom = barBottom;
  QString gap;
  for (const Row& row : m_rows) {
    if (row.widget == nullptr || !row.widget->isVisible()) {
      continue;
    }
    const auto named = cardsOf(row);
    if (row.overlay && !m_windowed) {
      // Revealed over the view (mitcad#2426): its card alone, marked, and
      // not a row the other cards keep below.
      const QPoint at = GlassCard::mapToHost(row.widget.data(), QPoint(0, 0));
      cards << entryText(row.widget->objectName() + QStringLiteral(" (over the view)"), at, row.widget->size());
      continue;
    }
    if (row.cards) {
      // A row of cards of its own (the title row, the ribbon), then its
      // cards.
      const QPoint at = GlassCard::mapToHost(row.widget.data(), QPoint(0, 0));
      cards << entryText(row.widget->objectName(), at, row.widget->size());
      rowsBottom = std::max(rowsBottom, at.y() + row.widget->height());
    }
    for (const auto& [name, rect] : named) {
      const QPoint at = GlassCard::mapToHost(row.widget.data(), rect.topLeft());
      cards << entryText(name, at, rect.size());
      rowsBottom = std::max(rowsBottom, at.y() + rect.height());
    }
    // Only a row that takes the mouse on its cards alone (a mask): the
    // toolbar panel takes it on its whole card (mitcad#1990).
    // (A mask that only leaves the cube's corner, mitcad#2872, is not one.)
    if (named.size() >= 2 && !row.widget->mask().isEmpty() && row.cutout.isEmpty() &&
        named[1].second.left() - named[0].second.right() > 2) {
      // A click here reaches the view, between two cards: of the lowest row
      // that has a gap (none in the toolbar panel's layout, mitcad#1990: the
      // title row is a bar, the panel one card).
      const QRect& first = named[0].second;
      const QPoint at = GlassCard::mapToHost(
          row.widget.data(), QPoint((first.right() + 1 + named[1].second.left()) / 2, first.center().y()));
      gap = QStringLiteral("Floating view between the cards at %1,%2").arg(at.x()).arg(at.y());
    }
  }
  for (const Entry& entry : m_entries) {
    if (entry.card == nullptr || !entry.card->isShown()) {
      continue;
    }
    // Revealed over the view (setCardOverlay, mitcad#3663): marked.
    const QString name = entry.overlay ? entry.card->objectName() + QStringLiteral(" (over the view)")
                                       : entry.card->objectName();
    cards << entryText(name, GlassCard::mapToHost(entry.card.data(), QPoint(0, 0)), entry.card->size());
  }
  if (m_band != nullptr && m_band->isShown()) {
    cards << entryText(m_band->objectName(), GlassCard::mapToHost(m_band, QPoint(0, 0)), m_band->size());
    // The row it keeps (its stub is smaller): the other cards end above it.
    cards << entryText(QStringLiteral("messageBandRow"), mapTo(host, m_bandRow.topLeft()), m_bandRow.size());
  }
  const QString line = QStringLiteral("Floating cards: window %1x%2, top bar bottom %3, view top %4, floating rows "
                                      "bottom %5; %6")
                           .arg(host->width())
                           .arg(host->height())
                           .arg(barBottom)
                           .arg(m_panes->mapTo(host, QPoint(0, 0)).y())
                           .arg(rowsBottom)
                           .arg(cards.join(QStringLiteral("; ")));
  if (line != m_loggedCards) {
    m_loggedCards = line;
    qDebug().noquote() << line;
  }
  if (!gap.isEmpty() && gap != m_loggedGap) {
    m_loggedGap = gap;
    qDebug().noquote() << gap;
  }
  // The left column's boundaries (mitcad#1020), where a drag starts:
  // "Floating split configurationDock/browserDock at x,y".
  QStringList splits;
  for (std::size_t i = 0; i < m_splitPairs.size() && i < m_splitHandles.size(); ++i) {
    const QWidget* handle = m_splitHandles[i];
    if (handle == nullptr || handle->isHidden()) {
      continue;
    }
    const QPoint at = GlassCard::mapToHost(handle, handle->rect().center());
    splits << QStringLiteral("Floating split %1/%2 at %3,%4")
                  .arg(m_splitPairs[i].first, m_splitPairs[i].second)
                  .arg(at.x())
                  .arg(at.y());
  }
  const QString splitLines = splits.join(QLatin1Char('\n'));
  if (splitLines != m_loggedSplits) {
    m_loggedSplits = splitLines;
    for (const QString& split : std::as_const(splits)) {
      qDebug().noquote() << split;
    }
  }
}

} // namespace mitcad
