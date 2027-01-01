// SPDX-License-Identifier: MIT
#include "TimelineWidget.hpp"
#include "framework/ModelMessages.hpp"
#include "Bindings.hpp"
#include "BrowserPreferences.hpp"
#include "TimelineHistoryList.hpp"
#include "TimelinePresentation.hpp"
#include "TimelineTipPlace.hpp"

#include <algorithm>
#include <cmath>
#include <cstdlib>
#include <functional>
#include <utility>

#include <QContextMenuEvent>
#include <QAction>
#include <QCoreApplication>
#include <QCursor>
#include <QApplication>
#include <QDockWidget>
#include <QFocusEvent>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QHelpEvent>
#include <QIcon>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QLineEdit>
#include <QMenu>
#include <QMouseEvent>
#include <QPainter>
#include <QPalette>
#include <QPixmap>
#include <QPointer>
#include <QRegularExpression>
#include <QResizeEvent>
#include <QScreen>
#include <QScrollArea>
#include <QScrollBar>
#include <QSettings>
#include <QStyle>
#include <QStyleOption>
#include <QTimer>
#include <QToolButton>
#include <QToolTip>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QWheelEvent>
#include <QWindow>
#include <QtLogging>

#include "ComponentColors.hpp"
#include "DesignFolds.hpp"
#include "FeatureStatus.hpp"
#include "MountRows.hpp"
#include "TimelineSearch.hpp"
#include "../framework/ChromeStyle.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/InterfaceSize.hpp"
#include "../framework/VisibleTextGuard.hpp"
#include "../framework/Icons.hpp"
#include "../framework/KeyNames.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "../platform/MacChrome.hpp"
#include "../platform/MacDialogs.hpp"

namespace mitcad {
namespace {

// Delete deletes; on macOS the delete key of the keyboard (Backspace) too.
bool isDeleteKey(int key) {
#ifdef Q_OS_MACOS
  return key == Qt::Key_Delete || key == Qt::Key_Backspace;
#else
  return key == Qt::Key_Delete;
#endif
}

constexpr int kPad = timeline::padding;
constexpr int kGap = timeline::gap;
constexpr int kMarkerSlot = timeline::marker;
constexpr int kTop = timeline::top;
constexpr int kBand = 3; // the component colour, in the cell's room under its icon
// The icon at Icon size (mitcad#1556) and the cell, strip and band that
// follow it: the cell keeps its margins around the icon.
int iconSide() { return uiIconSize(timeline::icon); }
int itemSide() { return iconSide() + (timeline::cell - timeline::icon); }
int bandTop() { return kTop + itemSide() - kBand; }
int stripHeight() { return kTop + itemSide() + (timeline::height - timeline::top - timeline::cell); }
constexpr int kDragPixels = 6;
constexpr int kRunMark = 8; // stands for a run of features the filter hides (mitcad#98)
constexpr int kFoldArrow = 14; // the arrow of an operation's mounts, before its first cell (mitcad#7328)

// The colours of the strip's cells and marker, from the role table
// (mitcad#1041). Docked: the roles' fills and rings (light or dark), with
// the selection and the marker's handle in the window's one accent colour
// (mitcad#251). Floating: the status rings and tints over the card's
// material, following the accent colour; the handle stays the handles'
// orange. The status rings at least 3:1 on the strip (mitcad#961).
struct StripColors {
  QColor errorFill, errorBorder, warningFill, warningBorder, selectedFill, selectedBorder, hoverFill, marker;
  QColor found;
  QColor handle = themeColor(ColorRole::Handle, false);
};

StripColors stripColors(const QPalette& palette) {
  const bool dark = isDarkPalette(palette);
  const auto role = [&palette](ColorRole r) { return themeColor(r, palette); };
  if (chromeStyle() != ChromeStyle::Floating) {
    const QColor accent = accentColor(palette); // the system's on macOS (mitcad#852 C3)
    QColor selected = accent;
    selected.setAlphaF(dark ? 0.30f : 0.18f);
    return {role(ColorRole::ErrorFill),   role(ColorRole::ErrorBorder), role(ColorRole::WarningFill),
            role(ColorRole::WarningBorder), selected,                   accent,
            role(ColorRole::HoverFill),   role(ColorRole::TimelineMarker), role(ColorRole::SearchMatch),
            accent};
  }
  const auto tint = [](QColor color, qreal alpha) {
    color.setAlphaF(static_cast<float>(alpha));
    return color;
  };
  const QColor text = palette.color(QPalette::WindowText);
  const QColor accent = accentColor(palette);
  // The status fills stronger on a dark card, where a faint tint vanishes;
  // on a light one the warning's yellow, not the text's brown (mitcad#961).
  return {tint(role(ColorRole::ErrorBorder), dark ? 0.40 : 0.24),
          role(ColorRole::ErrorBorder),
          tint(dark ? role(ColorRole::WarningText) : themeColor(ColorRole::WarningBadge, false), dark ? 0.36 : 0.30),
          role(ColorRole::WarningBorder),
          tint(accent, 0.24),
          accent,
          tint(text, 0.09),
          text,
          role(ColorRole::SearchMatch)};
}

// The cells' colours (FeatureStatus.hpp): the pointer's ring on a failed or
// warned cell the text colour at 80 %, the strip's background around the status
// badge.
timeline::CellColors cellColors(const StripColors& strip, const QPalette& palette) {
  QColor hoverRing = palette.color(QPalette::WindowText);
  hoverRing.setAlphaF(0.8f);
  return {strip.errorFill,    strip.errorBorder,    strip.warningFill, strip.warningBorder,
          strip.selectedFill, strip.selectedBorder, strip.hoverFill,   strip.found,
          hoverRing,          palette.color(QPalette::Window)};
}

// The colours that follow the theme (mitcad#14): a dark theme's palette
// has light text on a dark window, where the light theme's dark marker and
// glyphs would disappear.
bool darkPalette(const QPalette& palette) {
  return palette.color(QPalette::Window).lightness() < palette.color(QPalette::WindowText).lightness();
}

// The history marker's bar and the outline of its handle.
QColor markerColor(const QPalette& palette) { return themeColor(ColorRole::TimelineMarker, darkPalette(palette)); }

// The line across a suppressed feature: between the text and the window
// (#606060 on a light theme's window, as before).
QColor strikeColor(const QPalette& palette) {
  const QColor text = palette.color(QPalette::WindowText);
  const QColor window = palette.color(QPalette::Window);
  const auto mix = [](int a, int b) { return (a * 3 + b * 2 + 2) / 5; };
  return QColor(mix(text.red(), window.red()), mix(text.green(), window.green()), mix(text.blue(), window.blue()));
}

// A playback button's icon: the style's own on a light theme; on a dark
// one its glyph in the palette's button text colour, since the styles draw
// these glyphs dark whatever the palette.
QIcon playbackIcon(const QStyle& style, QStyle::StandardPixmap which, const QPalette& palette) {
  const QIcon icon = style.standardIcon(which);
  if (!darkPalette(palette)) {
    return icon;
  }
  QIcon tinted;
  for (const int size : {16, 20, 24, 32}) {
    QPixmap pixmap = icon.pixmap(QSize(size, size));
    if (pixmap.isNull()) {
      continue;
    }
    QPainter painter(&pixmap);
    painter.setCompositionMode(QPainter::CompositionMode_SourceIn);
    painter.fillRect(pixmap.rect(), palette.color(QPalette::ButtonText));
    painter.end();
    tinted.addPixmap(pixmap);
  }
  return tinted;
}

} // namespace

// The painted row of features with the marker, inside a scroll area.
class TimelineStrip : public QWidget {
  Q_DECLARE_TR_FUNCTIONS(mitcad::TimelineStrip)

public:
  struct Item {
    DocumentSnapshot::Feature feature;
    int colour = -1; // index into the component colours (ComponentColors.hpp), -1 for the root
    int group = -1;  // index into the groups
    bool filtered = false; // a feature the filter hides (mitcad#98)
    // A Build mount's cell (mitcad#4578): the mount it belongs to (index
    // into the mounts, -1 none), and whether it is one of the members the
    // cell stands for, hidden from the strip (the head, the mount's joint,
    // is the cell).
    int mount = -1;
    bool mountMember = false;
    // In a folded operation's cell (mitcad#7328): the joint of one of its
    // mounts after the first. The playback buttons stop before it, as
    // before the mount's own cell while the operation is open; the marker
    // is not dragged there.
    bool mountStart = false;
    // An entry of a made or copied component (mitcad#6671): no feature, not
    // counted, selected as one, dragged, renamed or deleted.
    bool isEntry() const { return feature.isEntry(); }
  };
  // A timeline group (P9): its first and last item, folded or open.
  struct Group {
    QString name;
    int first = 0;
    int last = 0;
    bool collapsed = false;
  };
  // A Build mount shown as one cell (mitcad#4578): the mounted component
  // and its name, the cell (its joint's item) and every item it stands for
  // in timeline order, the cell's own included. Its members need not be
  // one run: a mount's refresh moves its points and holes to the marker.
  // A folded operation's cell (mitcad#7328) is one of these too, for all its
  // mounts: `components` has them, `heads` their joints' items, and the cell
  // is where the first of them is.
  struct Mount {
    QString component;
    QString name;
    int head = -1;
    QVector<int> members;
    QStringList components;
    QVector<int> heads;
    int set = -1; // index into the operations, -1 for a mount alone
    bool piping = false; // a placed piping component's cell, `component` its occurrence
    int count() const { return static_cast<int>(components.size()); }
    QString text() const { return piping ? pipingCellText(name) : mountCellText(name, count()); }
    QString logName() const {
      return piping ? QStringLiteral("Piping %1").arg(name) : mountCellLogName(name, count());
    }
  };
  // The mounts of one operation (mitcad#7328), known by its first mount's
  // component: one cell with the arrow of a folded group, or open, each
  // mount's own cell beside the others under a band.
  struct MountSet {
    QString key;
    QString name;
    QStringList components;
    bool edited = false; // a click on its cell edits it (a Count set)
    bool open = false;
    int head = -1; // the item whose cell the arrow is before
    QVector<int> members;
    QString text() const { return mountCellText(name, static_cast<int>(components.size())); }
    QString logName() const { return mountCellLogName(name, static_cast<int>(components.size())); }
  };

  explicit TimelineStrip(TimelineWidget& owner) : QWidget(&owner), m_owner(owner) {
    setObjectName(QStringLiteral("timelineStrip"));
    setMouseTracking(true);
    setFocusPolicy(Qt::ClickFocus);
    setFixedHeight(stripHeight());
    // The icons' side, for the tests (expect-text-icon-size, mitcad#2092).
    setProperty("iconSide", iconSide());
    m_hoverTimer.setSingleShot(true);
    m_hoverTimer.setInterval(350);
    connect(&m_hoverTimer, &QTimer::timeout, this, [this] {
      if (m_hover < 0 || m_dragItem || m_dragMarker) return;
      // On a feature's fx badge: there, which shows its card (mitcad#862).
      const QPoint pointer = mapFromGlobal(QCursor::pos());
      const QPoint at = badgeAt(pointer) == m_hover ? pointer : cell(m_hover).center();
      QHelpEvent help(QEvent::ToolTip, at, mapToGlobal(at));
      QApplication::sendEvent(this, &help);
    });
  }

  void setItems(QVector<Item> items, int marker, QVector<Group> groups, QVector<Mount> mounts = {},
                QVector<MountSet> sets = {}) {
    setHover(-1);
    m_badgeHover = -1;
    QToolTip::hideText();
    m_items = std::move(items);
    m_groups = std::move(groups);
    m_mounts = std::move(mounts);
    m_sets = std::move(sets);
    m_marker = std::clamp(marker, 0, static_cast<int>(m_items.size()));
    if (m_hasExternalSelection) {
      pruneExternalSelection();
    }
    // A group the marker is inside of shows open.
    for (Group& group : m_groups) {
      group.collapsed = group.collapsed && !(m_marker > group.first && m_marker <= group.last);
    }
    m_reorder.clear();
    if (m_press >= static_cast<int>(m_items.size())) {
      m_press = -1;
      m_dragItem = false;
    }
    // Where each cell starts; the cells of a folded group after its first
    // take no room, nor do those the filter hides: a mark stands for each
    // run of them, with the cells at its left, so that a drop or the
    // marker left of the mark goes before the run and right of it after.
    m_left.assign(m_items.size(), 0);
    m_runs.clear();
    int x = kPad;
    int run = -1; // where the current run's cells are
    for (int i = 0; i <= count(); ++i) {
      if (i == m_marker) {
        m_markerX = x;
        x += kMarkerSlot + kGap;
      }
      if (i < count()) {
        if (m_items[i].filtered) {
          if (run < 0) {
            run = x;
            m_runs.push_back(x);
            x += kRunMark + kGap;
          }
          m_left[static_cast<std::size_t>(i)] = run;
          continue;
        }
        run = -1;
        x += arrowRoom(i);
        m_left[static_cast<std::size_t>(i)] = x;
        if (!hidden(i)) {
          x += itemSide() + kGap;
        }
      }
    }
    setFixedWidth(x + kPad);
    update();
  }

  // The same cells with their features as a snapshot has them now
  // (mitcad#7018: TimelineWidget::refresh).
  void takeFeatures(const DocumentSnapshot& snapshot) {
    for (Item& item : m_items) {
      if (const DocumentSnapshot::Feature* now = item.isEntry() ? nullptr : snapshot.feature(item.feature.uid)) {
        item.feature = *now;
      }
    }
  }

  // The features the filter hides (mitcad#98), and those after the marker.
  int filteredCount() const {
    return static_cast<int>(
        std::count_if(m_items.begin(), m_items.end(), [](const Item& i) { return i.filtered && !i.isEntry(); }));
  }
  int filteredAfter(int position) const {
    int n = 0;
    for (int i = std::max(0, position); i < count(); ++i) {
      n += m_items[i].filtered && !m_items[i].isEntry() ? 1 : 0;
    }
    return n;
  }

  // Where the playback buttons step (mitcad#98): the boundaries of the
  // features shown, so that a run the filter hides is passed in one step.
  int stepBefore(int g) const {
    for (int k = std::min(g, count() + 1) - 1; k > 0; --k) {
      if (shownBoundary(k)) {
        return k;
      }
    }
    return 0;
  }
  int stepAfter(int g) const {
    for (int k = std::max(g, -1) + 1; k < count(); ++k) {
      if (shownBoundary(k)) {
        return k;
      }
    }
    return count();
  }

  // A boundary of the filtered view (mitcad#98): not between two features
  // it hides.
  bool shownBoundary(int g) const {
    // Nor right before a member a mount's cell stands for (mitcad#4578):
    // the marker passes it with the cell before it. Between two mounts of a
    // folded operation it stops (mitcad#7328).
    if (g > 0 && g < count() && m_items[g].mountMember && !m_items[g].mountStart) {
      return false;
    }
    return g <= 0 || g >= count() || !m_items[g].filtered || !m_items[g - 1].filtered;
  }

  int count() const { return static_cast<int>(m_items.size()); }
  int marker() const { return m_marker; }
  const Item* item(int i) const { return i >= 0 && i < count() ? &m_items[i] : nullptr; }
  const QVector<Group>& groups() const { return m_groups; }
  const QVector<Mount>& mounts() const { return m_mounts; }
  const QVector<MountSet>& mountSets() const { return m_sets; }
  // The operation item i's mount is in (mitcad#7328); null for none.
  const MountSet* mountSetOf(int i) const {
    const Mount* mount = mountOf(i);
    return mount != nullptr && mount->set >= 0 ? &m_sets[mount->set] : nullptr;
  }
  // The operation whose fold arrow is before item i's cell, or null.
  const MountSet* arrowSet(int i) const {
    const MountSet* set = mountSetOf(i);
    return set != nullptr && set->head == i && !hidden(i) && !isHead(i) ? set : nullptr;
  }
  int arrowRoom(int i) const { return arrowSet(i) != nullptr ? kFoldArrow : 0; }
  QRect arrowRect(const MountSet& set) const {
    return arrowSet(set.head) == &set ? QRect(cell(set.head).left() - kFoldArrow, kTop, kFoldArrow, itemSide())
                                      : QRect();
  }
  // The bands over an open operation's cells, as an open group's: one, or
  // one for each run of them where another feature's cell is between.
  QVector<QRect> setBands(const MountSet& set) const {
    QVector<QRect> bands;
    if (!set.open || arrowSet(set.head) != &set) {
      return bands;
    }
    bool running = false;
    for (int i = set.head; i < count(); ++i) {
      if (hidden(i)) {
        continue;
      }
      const bool ours = mountSetOf(i) == &set;
      if (ours) {
        const QRect at = cell(i);
        const int left = at.left() - arrowRoom(i);
        if (running) {
          bands.last().setRight(at.right());
        } else {
          bands.append(QRect(left, 1, at.right() + 1 - left, kTop - 2));
        }
      }
      running = ours;
    }
    return bands;
  }
  // The operation whose arrow, or an open one's band, is at a point.
  const MountSet* setAt(const QPoint& at) const {
    for (const MountSet& set : m_sets) {
      if (arrowRect(set).contains(at)) {
        return &set;
      }
      for (const QRect& band : setBands(set)) {
        if (band.adjusted(0, -1, 0, 2).contains(at)) {
          return &set;
        }
      }
    }
    return nullptr;
  }
  int indexOf(const QString& uid) const {
    for (int i = 0; i < count(); ++i) {
      if (m_items[i].feature.uid == uid) {
        return i;
      }
    }
    return -1;
  }

  // The matches of the search (mitcad#179), outlined.
  void setFound(QSet<QString> found) {
    if (found != m_found) {
      m_found = std::move(found);
      update();
    }
  }

  // The features that made what is selected in the view (mitcad#1704),
  // marked; false when they are the same as before.
  bool setMarked(QSet<QString> marked) {
    if (marked == m_marked) {
      return false;
    }
    m_marked = std::move(marked);
    update();
    return true;
  }
  bool isMarked(const QString& uid) const { return m_marked.contains(uid); }

  // How many of the items from `first` to `last` are features.
  int featureCount(int first, int last) const {
    int n = 0;
    for (int i = std::max(0, first); i <= last && i < count(); ++i) {
      n += m_items[i].isEntry() ? 0 : 1;
    }
    return n;
  }
  bool isEntry(int i) const { return i >= 0 && i < count() && m_items[i].isEntry(); }
  // The entry clicked last, until something else is selected (mitcad#6671):
  // drawn as selected, but in no selection of features.
  QString selectedEntry() const {
    return !m_hasExternalSelection && isEntry(indexOf(m_selected)) ? m_selected : QString();
  }

  QString selected() const { return m_selected; }
  void select(const QString& uid) {
    m_hasExternalSelection = false;
    m_externalSelected.clear();
    m_selected = uid;
    m_selectedTo = uid;
    update();
  }
  void selectFeatures(const QStringList& uids) {
    m_externalSelected = QSet<QString>(uids.begin(), uids.end());
    m_hasExternalSelection = true;
    pruneExternalSelection();
    update();
  }
  // An external selection is exact; Qt Shift+click selects an anchor-to-end
  // run without the features the filter hides.
  QStringList selectedRun() const {
    if (m_hasExternalSelection) {
      QStringList selected;
      for (const Item& item : m_items) {
        if (m_externalSelected.contains(item.feature.uid)) {
          selected.append(item.feature.uid);
        }
      }
      return selected;
    }
    const int a = indexOf(m_selected);
    const int b = indexOf(m_selectedTo);
    QStringList run;
    if (a < 0 || b < 0) {
      return run;
    }
    for (int i = std::min(a, b); i <= std::max(a, b); ++i) {
      if (!m_items[i].filtered && !m_items[i].isEntry()) {
        run << m_items[i].feature.uid;
      }
    }
    return run;
  }

  // A cell of a folded group after its first is not shown; the first
  // stands for the group. Nor is one the filter hides.
  bool hidden(int i) const {
    const int g = m_items[i].group;
    return m_items[i].filtered || m_items[i].mountMember ||
           (g >= 0 && m_groups[g].collapsed && i != m_groups[g].first);
  }
  bool filtered(int i) const { return m_items[i].filtered; }
  bool isHead(int i) const {
    const int g = m_items[i].group;
    return g >= 0 && m_groups[g].collapsed && i == m_groups[g].first;
  }
  // The cell of a Build mount (mitcad#4578): its joint's item, shown for
  // the whole mount.
  bool isMountHead(int i) const {
    return i >= 0 && i < count() && m_items[i].mount >= 0 && !m_items[i].mountMember;
  }
  // The cell a feature is drawn on (mitcad#4578): its own, a folded
  // group's first cell, a Build mount's cell (or that one's group's);
  // -1 for a feature the filter hides.
  int shownCell(int i) const {
    if (i < 0 || i >= count() || m_items[i].filtered) {
      return -1;
    }
    if (m_items[i].mountMember && m_items[i].mount >= 0) {
      const int head = m_mounts[m_items[i].mount].head;
      return head == i ? -1 : shownCell(head);
    }
    if (hidden(i) && m_items[i].group >= 0) {
      return m_groups[m_items[i].group].first;
    }
    return i;
  }
  const Mount* mountOf(int i) const {
    return i >= 0 && i < count() && m_items[i].mount >= 0 ? &m_mounts[m_items[i].mount] : nullptr;
  }
  // The items a cell stands for: a folded group's run, a mount's members,
  // else the cell's own item.
  QVector<int> cellMembers(int i) const {
    if (isHead(i)) {
      QVector<int> run;
      for (int k = i; k <= m_groups[m_items[i].group].last; ++k) {
        run.append(k);
      }
      return run;
    }
    if (isMountHead(i)) {
      return m_mounts[m_items[i].mount].members;
    }
    return {i};
  }
  // The item a cell's click, selection, colour and tooltip go by: its own;
  // a folded group's first feature, also when the filter hides the features
  // before an entry and the entry is the group's first item (mitcad#6671).
  int cellItem(int i) const {
    if (isHead(i)) {
      for (const int k : cellMembers(i)) {
        if (!m_items[k].filtered && !m_items[k].isEntry()) {
          return k;
        }
      }
    }
    return i;
  }
  // The mount cell's text (mitcad#4578): "Mount Bracket", a folded
  // operation's "Mount Bracket × 5" (mitcad#7328).
  static QString mountLabel(const Mount& mount) { return mount.text(); }
  // The cell's icon: that of the tool that made what it stands for.
  QString mountIcon(int i) const {
    const Mount* mount = mountOf(i);
    return mount != nullptr && mount->piping ? QStringLiteral("build-piping") : QStringLiteral("build-mount");
  }
  // A folded operation's cell with the marker between its mounts
  // (mitcad#7328): how many of them are after it; 0 when all are, or none.
  int mountsAfterMarker(int i) const {
    const Mount* mount = isMountHead(i) ? mountOf(i) : nullptr;
    if (mount == nullptr || mount->heads.size() < 2) {
      return 0;
    }
    const auto after = std::count_if(mount->heads.begin(), mount->heads.end(),
                                     [this](int head) { return head >= m_marker; });
    return after == mount->heads.size() ? 0 : static_cast<int>(after);
  }

  QRect cell(int i) const {
    return QRect(m_left[static_cast<std::size_t>(i)], kTop, hidden(i) ? 0 : itemSide(), itemSide());
  }
  QRect markerRect() const { return QRect(m_markerX, 0, kMarkerSlot, height()); }
  // Where item i shows (mitcad#4538): its cell, its folded group's cell, a
  // Build mount's cell (mitcad#4578), or the mark of the filter's run it is
  // in. A mount's member is hidden without a group: shownCell finds its
  // cell (indexing the groups with its group -1 read out of bounds and
  // ended MitCad after every Mount, 0.89.0-rc1).
  QRect shownRect(int i) const {
    if (i < 0 || i >= count()) {
      return markerRect();
    }
    if (m_items[i].filtered) {
      return QRect(m_left[static_cast<std::size_t>(i)], kTop, kRunMark, itemSide());
    }
    const int shown = shownCell(i);
    return cell(shown >= 0 ? shown : i);
  }
  bool draggingMarker() const { return m_dragMarker; }
  // The fx badge on the icon of a feature suppressed by a condition
  // (mitcad#809; its card, mitcad#862), as boundIcon draws it; empty for
  // another feature.
  QRect badgeRect(int i) const {
    if (hidden(i) || isHead(i) || isMountHead(i) || m_items[i].feature.suppressedWhen.isEmpty()) {
      return QRect();
    }
    const int margin = (itemSide() - iconSide()) / 2;
    const QRect icon(cell(i).left() + margin, kTop + margin, iconSide(), iconSide());
    const int side = std::max(7, iconSide() * 3 / 5);
    return QRect(icon.right() + 1 - side, icon.bottom() + 1 - side, side, side).adjusted(-1, -1, 1, 1);
  }
  // The feature whose fx badge is at a point, or -1.
  int badgeAt(const QPoint& at) const {
    for (int i = 0; i < count(); ++i) {
      if (badgeRect(i).contains(at)) {
        return i;
      }
    }
    return -1;
  }
  // The features a hover over cell `index` previews (-1: none): the
  // feature, or a folded group's members; only those built before the
  // marker. A failed feature under its own cell too when its error names
  // places: they are painted, though it has no faces of its own to preview
  // (mitcad#6399).
  QStringList hoverFeaturesAt(int index) const {
    if (index < 0 || index >= count()) {
      return QStringList();
    }
    return hoverFeaturesOf(cellMembers(index), isHead(index) || isMountHead(index));
  }
  QStringList hoverFeaturesOf(const QVector<int>& members, bool folded) const {
    QStringList features;
    for (const int i : members) {
      const auto& feature = m_items[i].feature;
      if (feature.isEntry()) continue; // made nothing to show (mitcad#6671)
      const bool failedWithPlaces =
          !folded && feature.status == QStringLiteral("error") && !feature.places.isEmpty();
      if (i < m_marker && !feature.suppressed && (feature.succeeded() || failedWithPlaces)) features << feature.uid;
    }
    return features;
  }
  // The mounted components the cell at `index` stands for when an operation
  // made them with others (mitcad#7328); none for another cell, and for a
  // mount alone.
  QStringList operationMounts(int index) const {
    return isMountHead(index) && !isHead(index) && mountSetOf(index) != nullptr ? mountOf(index)->components
                                                                                : QStringList();
  }
  // A cell's tooltip (rich text): the feature's details, then its state;
  // a folded group's name and size. Logged when it changes; another
  // presentation of the timeline shows the same (mitcad#1076).
  QString cellToolTip(int i, bool logged = true) {
    if (isMountHead(i)) {
      return mountToolTip(i, logged);
    }
    if (isEntry(i) && !isHead(i)) {
      return entryToolTip(i, logged);
    }
    const DocumentSnapshot::Feature& feature = m_items[cellItem(i)].feature;
    const QString title = QStringLiteral("<b>%1</b>").arg(feature.shownName().toHtmlEscaped());
    // The log has the name as it is stored (mitcad#7050).
    const QString loggedTitle = QStringLiteral("<b>%1</b>").arg(feature.name.toHtmlEscaped());
    // The feature's details (its kind, component and sizes), then its
    // state; the log names the feature and its state only.
    const QString details = m_owner.m_featureDetails ? m_owner.m_featureDetails(feature.uid) : title;
    QString state;
    if (isHead(i)) {
      const Group& group = m_groups[m_items[i].group];
      state = tr("<b>%1</b><br>%n feature(s); double-click to open", nullptr, featureCount(group.first, group.last))
                  .arg(group.name.toHtmlEscaped());
    } else if (feature.warningAcknowledged()) {
      // Acknowledged (mitcad#1935): told, marked so, not as a warning.
      state = QStringLiteral("<br>%1").arg(acknowledgedWarningText(feature.error).toHtmlEscaped());
    } else if (feature.status == QStringLiteral("error") || feature.status == QStringLiteral("warning")) {
      // The level's word with the message (mitcad#1040).
      state = QStringLiteral("<br>%1").arg(
          noticeLevelText(featureStateLevel(featureState(feature.status)), feature.error).toHtmlEscaped());
    } else if (!feature.suppressed && i < m_marker && feature.noted()) {
      // An import note or infos: information (mitcad#1040, mitcad#1106).
      state = QStringLiteral("<br>%1").arg(feature.error.toHtmlEscaped());
    } else if (feature.suppressed) {
      // A placeholder says why the import skipped its item (mitcad#170).
      state = feature.error.isEmpty() ? tr("<br>Suppressed")
                                      : tr("<br>Suppressed: %1").arg(feature.error.toHtmlEscaped());
    } else if (i >= m_marker) {
      state = tr("<br>Rolled back");
      if (!feature.error.isEmpty()) {
        state += QStringLiteral("<br>%1").arg(feature.error.toHtmlEscaped());
      }
    }
    if (!isHead(i) && (!feature.succeeded() || feature.suppressed || i >= m_marker)) {
      state += tr("<br>No geometry to show");
    }
    // The condition it is suppressed under (mitcad#809).
    if (!isHead(i) && !feature.suppressedWhen.isEmpty()) {
      state += tr("<br>Suppressed when %1").arg(feature.suppressedWhen.toHtmlEscaped());
    }
    // A sketch whose linked projections no longer follow their sources
    // (mitcad#1303): its context menu repairs them.
    if (!isHead(i) && feature.projectAgain > 0) {
      state += tr("<br>Project Again (right-click) projects them again, keeping their constraints and "
                  "dimensions");
    }
    // A warning Auto Fix can fix (mitcad#1677): its context menu has it.
    if (!isHead(i) && feature.autoFix > 0) {
      state += QStringLiteral("<br>%1").arg(autoFixHint(feature.autoFix).toHtmlEscaped());
    }
    // A linked point or hole of a mount out of date (mitcad#4374): the
    // model's words, and the fix its context menu has.
    if (!isHead(i) && !feature.staleMount.isEmpty()) {
      state += QStringLiteral("<br>%1<br>%2")
                   .arg(noticeLevelText(NoticeLevel::Warning, modelMessage(feature.staleMount)).toHtmlEscaped(),
                        tr("Right-click it and choose Bring the Holes Along.").toHtmlEscaped());
    }
    const QString tip = isHead(i) ? state : details + state;
    if (logged && tip != m_loggedTip) {
      m_loggedTip = tip;
      QString plain = isHead(i) ? state : loggedTitle + state;
      plain.replace(QStringLiteral("<br>"), QStringLiteral(": "));
      plain.remove(QStringLiteral("<b>")).remove(QStringLiteral("</b>"));
      qDebug().noquote() << QStringLiteral("Timeline tooltip: %1").arg(plain);
      // Its details as shown, lines joined by " | " (mitcad#4296: what a
      // sketch lies on, the last line), for UI tests.
      if (!isHead(i)) {
        QString shown = details;
        if (feature.shownName() != feature.name) {
          shown.replace(feature.shownName().toHtmlEscaped() + QStringLiteral("</b>"),
                        feature.name.toHtmlEscaped() + QStringLiteral("</b>"));
        }
        shown.replace(QStringLiteral("<br>"), QStringLiteral(" | "));
        shown.remove(QRegularExpression(QStringLiteral("<[^>]*>")));
        shown.replace(QStringLiteral("&lt;"), QStringLiteral("<"))
            .replace(QStringLiteral("&gt;"), QStringLiteral(">"))
            .replace(QStringLiteral("&quot;"), QStringLiteral("\""))
            .replace(QStringLiteral("&amp;"), QStringLiteral("&"));
        qDebug().noquote() << QStringLiteral("Timeline tooltip details: %1").arg(shown);
      }
    }
    return tip;
  }
  // A mount cell's tooltip (mitcad#4578), for the presentations that show
  // one (the strip itself shows the mount's list instead): its name, how
  // many features it stands for and what a click does, then the worst
  // state among them in words and its holes out of date.
  QString mountToolTip(int i, bool logged) {
    const Mount& mount = m_mounts[m_items[i].mount];
    QString tip = QStringLiteral("<b>%1</b>").arg(mountLabel(mount).toHtmlEscaped());
    const int features = static_cast<int>(mount.members.size());
    // A folded operation (mitcad#7328): a Count set is edited as one, of
    // the others the click shows each mount.
    if (const MountSet* set = mount.count() > 1 ? mountSetOf(i) : nullptr; set != nullptr) {
      tip += set->edited ? tr("<br>%n feature(s); click to edit the set", nullptr, features)
                         : tr("<br>%n feature(s); click to show each mount", nullptr, features);
      if (const int after = mountsAfterMarker(i); after > 0) {
        //: %n of the cell's %1 mounts are after the timeline marker; %1 is 2 or more.
        tip += tr("<br>%n of its %1 mounts rolled back", nullptr, after).arg(mount.heads.size());
      }
    } else if (mount.piping) {
      tip += tr("<br>%n feature(s); click to edit it in Piping", nullptr, features);
    } else {
      tip += tr("<br>%n feature(s); click to edit the mount", nullptr, features);
    }
    bool off = true;
    QString problem;
    QString stale; // the model's words of its holes out of date (mitcad#4374)
    FeatureState worst = FeatureState::Ok;
    for (const int k : mount.members) {
      const DocumentSnapshot::Feature& member = m_items[k].feature;
      off = off && (member.suppressed || k >= m_marker);
      if (stale.isEmpty() && !member.staleMount.isEmpty()) {
        stale = member.staleMount;
      }
      const FeatureState state = featureState(member.shownStatus());
      if (state > worst && !member.error.isEmpty()) {
        worst = state;
        problem = noticeLevelText(featureStateLevel(state), member.error);
      }
    }
    if (!problem.isEmpty()) {
      tip += QStringLiteral("<br>%1").arg(problem.toHtmlEscaped());
    } else if (off) {
      tip += tr("<br>Rolled back");
    }
    // Its points and holes out of date (mitcad#4374): the cell carries
    // their mark, and its menu the fix (mitcad#4578).
    if (!stale.isEmpty()) {
      tip += QStringLiteral("<br>%1<br>%2")
                 .arg(noticeLevelText(NoticeLevel::Warning, modelMessage(stale)).toHtmlEscaped(),
                      tr("Right-click it and choose Bring the Holes Along.").toHtmlEscaped());
    }
    if (logged && tip != m_loggedTip) {
      m_loggedTip = tip;
      QString plain = tip;
      plain.replace(QStringLiteral("<br>"), QStringLiteral(": "));
      plain.remove(QStringLiteral("<b>")).remove(QStringLiteral("</b>"));
      qDebug().noquote() << QStringLiteral("Timeline tooltip: %1").arg(plain);
    }
    return tip;
  }
  // An entry's tooltip (mitcad#6671): the operation and the name, where the
  // component was placed and, after the marker, that it is there all the
  // same.
  QString entryToolTip(int i, bool logged) {
    const DocumentSnapshot::Feature& entry = m_items[i].feature;
    QString tip = QStringLiteral("<b>%1</b>").arg(entry.name.toHtmlEscaped());
    tip += tr("<br>Placed in %1").arg(m_owner.m_snapshot.componentName(entry.component).toHtmlEscaped());
    if (i >= m_marker) {
      tip += tr("<br>After the timeline marker; the component stays in the design");
    }
    if (logged && tip != m_loggedTip) {
      m_loggedTip = tip;
      QString plain = tip;
      plain.replace(QStringLiteral("<br>"), QStringLiteral(": "));
      plain.remove(QStringLiteral("<b>")).remove(QStringLiteral("</b>"));
      qDebug().noquote() << QStringLiteral("Timeline tooltip: %1").arg(plain);
    }
    return tip;
  }
  // The band over an open group's cells.
  QRect bandRect(const Group& group) const {
    const int left = cell(group.first).left();
    return QRect(left, 1, cell(group.last).right() + 1 - left, kTop - 2);
  }
  // Where a group is shown: its folded cell or its band.
  QRect groupRect(const Group& group) const { return group.collapsed ? cell(group.first) : bandRect(group); }

  // A boundary the marker and a dragged feature can take (g = count():
  // after the last): not inside a folded group, not between two features
  // the filter hides. The History list (mitcad#2427) asks the same.
  bool allowedBoundary(int g) const { return g >= 0 && g <= count() && open(g) && shownBoundary(g); }
  // A match of the search (mitcad#179).
  bool isFound(const QString& uid) const { return m_found.contains(uid); }

  // A click on item i: it alone selected, Ctrl toggling it in the
  // selection, Shift a run from the one selected; logged and told
  // (featuresClicked). The strip's and the History list's clicks
  // (mitcad#2427).
  void clickItem(int i, bool shift, bool toggle) {
    if (i < 0 || i >= count()) {
      return;
    }
    i = cellItem(i);
    const QString uid = m_items[i].feature.uid;
    // An entry of a made or copied component (mitcad#6671): its occurrence
    // is selected in the Browser and the view (BrowserController). With
    // Shift it only ends a run of features.
    if (m_items[i].isEntry() && (!shift || m_selected.isEmpty())) {
      select(uid);
      qDebug().noquote() << QStringLiteral("Timeline entry clicked: %1").arg(m_items[i].feature.name);
      emit m_owner.featuresClicked({uid});
      return;
    }
    // A click on a mount's cell edits the mount (mitcad#4578): its joint
    // is a feature Mount Component edits (CommandDef::editsMade). Shift and
    // Ctrl select as on any cell. The cell stays selected, so that Delete
    // then removes the mount.
    // A command whose input takes the mounted component (mitcad#4606: a
    // pattern of components) gets it instead.
    if (isMountHead(i) && !shift && !toggle && m_owner.m_mountCellPicks && m_owner.m_mountCellPicks(uid)) {
      qDebug().noquote() << QStringLiteral("Timeline mount %1 clicked: picked for the command")
                                .arg(m_mounts[m_items[i].mount].logName());
      select(uid);
      emit m_owner.featuresClicked(QStringList{uid});
      return;
    }
    // A folded operation that is no Count set (mitcad#7328): its mounts are
    // edited each on its own, so the click shows them.
    if (const MountSet* set = isMountHead(i) && !shift && !toggle && m_mounts[m_items[i].mount].count() > 1
                                  ? mountSetOf(i)
                                  : nullptr;
        set != nullptr && !set->edited) {
      qDebug().noquote() << QStringLiteral("Timeline mount %1 clicked: show each mount").arg(set->logName());
      // After this event: it makes the items, and the History list's rows,
      // again.
      TestSync::singleShot(0, &m_owner, [owner = &m_owner, key = set->key] { owner->setMountSetOpen(key, true); });
      return;
    }
    if (isMountHead(i) && !shift && !toggle) {
      qDebug().noquote() << QStringLiteral("Timeline mount %1 clicked: edit the mount")
                                .arg(m_mounts[m_items[i].mount].logName());
      select(uid);
      emit m_owner.editRequested(uid);
      return;
    }
    if (toggle && !shift) {
      const QStringList before = selectedRun();
      m_externalSelected = QSet<QString>(before.begin(), before.end());
      if (m_externalSelected.contains(uid)) m_externalSelected.remove(uid);
      else m_externalSelected.insert(uid);
      m_hasExternalSelection = true;
      m_selected = uid;
      m_selectedTo = uid;
      update();
      const QStringList run = selectedRun();
      qDebug().noquote() << QStringLiteral("Timeline selected: %1").arg(run.join(QStringLiteral(", ")));
      emit m_owner.featuresClicked(run);
      return;
    }
    if (shift && !m_selected.isEmpty()) {
      // Shift+click: a run of features from the one selected.
      m_hasExternalSelection = false;
      m_externalSelected.clear();
      m_selectedTo = uid;
      update();
      const QStringList run = selectedRun();
      qDebug().noquote() << QStringLiteral("Timeline selected: %1").arg(run.join(QStringLiteral(", ")));
      emit m_owner.featuresClicked(run);
      return;
    }
    select(uid);
    emit m_owner.featuresClicked({uid});
  }

  // The context menu of item i: in the selected run the run stays;
  // elsewhere the feature is selected.
  void contextItem(int i, const QPoint& globalPosition) {
    if (i < 0 || i >= count()) {
      return;
    }
    if (!selectedRun().contains(m_items[i].feature.uid)) {
      select(m_items[i].feature.uid);
    }
    emit m_owner.contextMenuRequested(m_items[i].feature.uid, globalPosition);
  }

  // Whether item `item` dragged can go to an index; the model's reason when
  // not (asked once per item and index while dragging).
  bool canMove(int item, int index, QString* reason) {
    // A mount's cell stands for features in several places (mitcad#4578).
    if (isMountHead(item)) {
      if (reason != nullptr) {
        *reason = mountOf(item)->piping
                      ? tr("A Piping cell does not move: its features stay where they are.")
                      : tr("A mount's cell does not move: Mount Component keeps its features where they are.");
      }
      return false;
    }
    if (isEntry(item)) {
      if (reason != nullptr) {
        *reason = tr("It stays where the component was made or copied.");
      }
      return false;
    }
    // Among entries the index is that of the features (mitcad#6671).
    index = m_owner.m_snapshot.reorderPlace(m_items[item].feature.uid, index).position;
    const qint64 key = (static_cast<qint64>(item) << 32) | static_cast<quint32>(index);
    auto cached = m_reorder.constFind(key);
    if (cached == m_reorder.cend()) {
      QString error;
      try {
        const QJsonObject answer = m_owner.m_model.queryObject(
            {{QStringLiteral("query"), QStringLiteral("can_reorder")},
             {QStringLiteral("uid"), m_items[item].feature.uid},
             {QStringLiteral("index"), index}});
        if (!answer.value(QStringLiteral("ok")).toBool()) {
          error = answer.value(QStringLiteral("error")).toString(tr("It cannot go there."));
        }
      } catch (const std::exception& e) {
        error = mitcad::modelMessage(e.what());
      }
      cached = m_reorder.insert(key, error);
    }
    if (reason != nullptr) {
      *reason = cached.value();
    }
    return cached.value().isEmpty();
  }

private:
  void pruneExternalSelection() {
    QSet<QString> retained;
    QString first;
    for (const Item& item : m_items) {
      if (!item.isEntry() && m_externalSelected.contains(item.feature.uid)) {
        retained.insert(item.feature.uid);
        if (first.isEmpty()) {
          first = item.feature.uid;
        }
      }
    }
    m_externalSelected = std::move(retained);
    m_selected = first;
    m_selectedTo = first;
  }

  // Where the boundary before feature g is (g = count(): after the last).
  double boundary(int g) const {
    if (g == m_marker) {
      return markerRect().center().x() + 0.5;
    }
    if (g < count()) {
      return cell(g).left() - arrowRoom(g) - kGap / 2.0;
    }
    if (count() > 0 && m_items[count() - 1].filtered && !m_runs.empty()) {
      return m_runs.back() + kRunMark + kGap / 2.0; // after the last run's mark
    }
    return cell(count() - 1).right() + 1 + kGap / 2.0;
  }

  // Not inside a folded group, nor inside a folded operation's cell
  // (mitcad#7328: a drag has one place for the whole cell; opened, its
  // mounts have theirs).
  bool open(int g) const {
    if (g >= 0 && g < count() && m_items[g].mountStart) {
      return false;
    }
    return std::none_of(m_groups.begin(), m_groups.end(),
                        [g](const Group& group) { return group.collapsed && g > group.first && g <= group.last; });
  }

  int nearestBoundary(double x) const {
    int best = 0;
    for (int g = 1; g <= count(); ++g) {
      if (open(g) && shownBoundary(g) && std::abs(boundary(g) - x) < std::abs(boundary(best) - x)) {
        best = g;
      }
    }
    return best;
  }

  // The group whose band or folded cell is at a point, or -1.
  int groupAt(const QPoint& at) const {
    for (int g = 0; g < m_groups.size(); ++g) {
      if (groupRect(m_groups[g]).adjusted(0, -1, 0, 2).contains(at)) {
        return g;
      }
    }
    return -1;
  }

  int itemAt(const QPoint& at) const {
    for (int i = 0; i < count(); ++i) {
      if (cell(i).adjusted(0, 0, 0, 1).contains(at)) {
        return i;
      }
    }
    return -1;
  }

  // The timeline index a dragged feature would go to at x.
  int dropIndex(double x) const {
    const int gap = nearestBoundary(x);
    return gap <= m_press ? gap : gap - 1;
  }

protected:
  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    const QStringList run = selectedRun();
    const QString chosenEntry = selectedEntry();
    // Open groups: a band over their cells (P9).
    for (const Group& group : std::as_const(m_groups)) {
      if (!group.collapsed) {
        painter.setPen(Qt::NoPen);
        painter.setBrush(themeColor(ColorRole::GroupBand, false));
        painter.drawRoundedRect(QRectF(bandRect(group)).adjusted(1, 0.5, -1, 0), 1.5, 1.5);
      }
    }
    // The mounts of one operation (mitcad#7328): its fold arrow, and open
    // the same band over its cells.
    for (const MountSet& set : std::as_const(m_sets)) {
      painter.setPen(Qt::NoPen);
      painter.setBrush(themeColor(ColorRole::GroupBand, false));
      for (const QRect& band : setBands(set)) {
        painter.drawRoundedRect(QRectF(band).adjusted(1, 0.5, -1, 0), 1.5, 1.5);
      }
      if (const QRect arrow = arrowRect(set); !arrow.isEmpty()) {
        const QPointF middle = QRectF(arrow).center();
        painter.setBrush(Qt::NoBrush);
        painter.setPen(QPen(palette().color(QPalette::WindowText), 1.6, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
        const QPointF rightwards[] = {middle + QPointF(-2, -4), middle + QPointF(2, 0), middle + QPointF(-2, 4)};
        const QPointF downwards[] = {middle + QPointF(-4, -2), middle + QPointF(0, 2), middle + QPointF(4, -2)};
        painter.drawPolyline(set.open ? downwards : rightwards, 3);
      }
    }
    const StripColors colors = stripColors(palette());
    const timeline::CellColors cells = cellColors(colors, palette());
    QHash<QString, QString> cellLines; // the painted state of cells with a status (mitcad#961)
    for (int i = 0; i < count(); ++i) {
      if (hidden(i)) {
        continue;
      }
      const Item& item = m_items[cellItem(i)];
      const DocumentSnapshot::Feature& feature = item.feature;
      const QRectF rect = QRectF(cell(i)).adjusted(0.5, 0.5, -0.5, -0.5);
      const bool head = isHead(i);
      // A mount's cell (mitcad#4578): as a folded group's, for every
      // feature the mount made.
      const bool mountHead = isMountHead(i);
      // A folded group shows the worst of its features.
      timeline::CellState state;
      bool off = true;
      bool memberSelected = false;
      bool edited = false; // the sketch sketch mode edits (mitcad#5214)
      for (const int k : cellMembers(i)) {
        const DocumentSnapshot::Feature& member = m_items[k].feature;
        memberSelected = memberSelected || (mountHead && run.contains(member.uid));
        edited = edited || (!m_owner.m_editedFeature.isEmpty() && member.uid == m_owner.m_editedFeature);
        // An acknowledged warning is painted as ok (mitcad#1935).
        state.state = std::max(state.state, featureState(member.shownStatus()));
        // A linked point or hole of a mount out of date (mitcad#4374):
        // marked as a warning, its menu brings the holes along.
        if (!member.staleMount.isEmpty()) {
          state.state = std::max(state.state, FeatureState::Warning);
        }
        state.acknowledged = state.acknowledged || member.warningAcknowledged();
        // An import note on a feature that is not built (mitcad#170), or
        // infos of one that is (mitcad#1106).
        state.noted = state.noted || member.noted();
        off = off && (member.suppressed || k >= m_marker);
        // A match of the search (mitcad#179).
        state.found = state.found || m_found.contains(member.uid);
        // The owner's mark (mitcad#1704).
        state.marked = state.marked || m_marked.contains(member.uid);
      }
      state.selected = run.contains(feature.uid) || memberSelected || edited ||
                       (!chosenEntry.isEmpty() && chosenEntry == m_items[i].feature.uid);
      state.hovered = i == m_hover;
      state.rolledBack = off;
      // The status ring stays inside the selection's (mitcad#961).
      const timeline::CellLook look = timeline::cellLook(state, cells);
      timeline::paintCellFrame(painter, QRectF(cell(i)), look);
      // The marker between a folded operation's mounts (mitcad#7328).
      const bool partly = !head && mountsAfterMarker(i) > 0;
      if (state.state != FeatureState::Ok || state.noted || state.acknowledged || partly) {
        cellLines.insert(head        ? m_groups[item.group].name
                         : mountHead ? QStringLiteral("Mount %1").arg(m_mounts[item.mount].logName())
                                     : feature.name,
                         partly ? timeline::describeCell(state, look) + QStringLiteral(", partly rolled back")
                                : timeline::describeCell(state, look));
      }
      // No band while None is chosen in Component colors (mitcad#4122).
      if (item.colour >= 0 && componentColorsShown()) {
        const QColor colour = componentColor(item.colour, isDarkPalette(palette()));
        painter.setPen(Qt::NoPen);
        painter.setBrush(colour);
        painter.drawRoundedRect(QRectF(rect.left() + 4, bandTop(), itemSide() - 8, kBand - 0.5), 1.5, 1.5);
      }
      painter.setOpacity(off ? kStateDimOpacity : 1.0);
      // With the thin outline (mitcad#2092), as the toolbar's buttons.
      QIcon icon = themeIcon(head        ? QStringLiteral("folder")
                             : mountHead ? mountIcon(i)
                                         : featureIcon(feature.type),
                             IconBackdrop::Palette, kThinOutlineWeight);
      // Suppressed when a condition holds (mitcad#809): an fx badge.
      if (!head && !mountHead && !feature.suppressedWhen.isEmpty()) {
        icon = boundIcon(icon);
      }
      const QPixmap pixmap = icon.pixmap(QSize(iconSide(), iconSide()), devicePixelRatioF());
      const int margin = (itemSide() - iconSide()) / 2;
      const QRect iconAt(cell(i).left() + margin, kTop + margin, iconSide(), iconSide());
      if (partly) {
        // The half after the marker dimmed, as a rolled back cell's icon.
        const int half = iconSide() / 2;
        painter.save();
        painter.setClipRect(iconAt.adjusted(0, 0, -(iconSide() - half), 0));
        painter.drawPixmap(iconAt.topLeft(), pixmap);
        painter.setClipRect(iconAt.adjusted(half, 0, 0, 0));
        painter.setOpacity(kStateDimOpacity);
        painter.drawPixmap(iconAt.topLeft(), pixmap);
        painter.restore();
      } else {
        painter.drawPixmap(iconAt.topLeft(), pixmap);
      }
      painter.setOpacity(1.0);
      if (!head && !mountHead && feature.suppressed) {
        painter.setPen(QPen(strikeColor(palette()), 1.6));
        painter.drawLine(rect.bottomLeft() + QPointF(4, -4), rect.topRight() + QPointF(-4, 4));
      }
      // The status badge over everything, whatever the cell's state
      // (mitcad#961): a folded group's when one of its features failed.
      if (look.badge) {
        timeline::paintCellBadge(painter, QRectF(cell(i)), look.badgeLevel, cells.halo);
      }
    }
    // The painted state of the cells with a status, for UI tests: logged
    // when it changes (mitcad#961).
    for (auto line = cellLines.cbegin(); line != cellLines.cend(); ++line) {
      if (m_loggedCells.value(line.key()) != line.value()) {
        qDebug().noquote() << QStringLiteral("Timeline cell %1: %2").arg(line.key(), line.value());
      }
    }
    m_loggedCells = std::move(cellLines);
    // A run of features the filter hides (mitcad#98): a dotted bar.
    for (const int at : m_runs) {
      painter.setPen(Qt::NoPen);
      painter.setBrush(strikeColor(palette()));
      const double middle = at + kRunMark / 2.0;
      for (int dot = 0; dot < 4; ++dot) {
        painter.drawEllipse(QPointF(middle, kTop + itemSide() * (dot + 1) / 5.0), 1.3, 1.3);
      }
    }
    // The history marker: a bar with a handle to drag, from the groups'
    // bands down to the cells' bottom.
    const double x = markerRect().center().x() + 1.0; // the 2 px bar on whole pixels
    painter.setPen(QPen(colors.marker, 2.0));
    painter.drawLine(QPointF(x, 4), QPointF(x, kTop + itemSide() - 1)); // square caps
    painter.setPen(QPen(colors.marker, 1.0));
    painter.setBrush(colors.handle);
    painter.drawRoundedRect(QRectF(x - 3.5, 1.5, 7, 8), 1.5, 1.5);
    // Where a dragged feature would go.
    if (m_dragItem && m_dropIndex >= 0 && m_dropIndex != m_press) {
      const int gap = m_dropIndex >= m_press ? m_dropIndex + 1 : m_dropIndex;
      const double at = boundary(gap);
      painter.setPen(QPen(themeColor(m_dropAllowed ? ColorRole::DropAllowed : ColorRole::DropRefused, palette()), 3.0));
      painter.drawLine(QPointF(at, 1), QPointF(at, height() - 1));
    }
  }

  void mousePressEvent(QMouseEvent* event) override {
    // Another press, anywhere: no slow second click waits (mitcad#4576; a
    // quick second click is a double-click, mouseDoubleClickEvent).
    m_owner.cancelSlowRename();
    m_renamePress = false;
    if (event->button() != Qt::LeftButton) {
      QWidget::mousePressEvent(event);
      return;
    }
    setHover(-1);
    QToolTip::hideText();
    const QPoint at = event->position().toPoint();
    // A click on a feature's fx badge pins its bindings card (mitcad#862).
    if (const int bound = badgeAt(at); bound >= 0) {
      m_press = -1;
      m_pressGroup = -1;
      m_dragItem = false;
      const QRect badge = badgeRect(bound);
      qDebug().noquote() << QStringLiteral("Timeline fx click %1").arg(m_items[bound].feature.name);
      emit m_owner.bindingsRequested(m_items[bound].feature.uid,
                                     QRect(mapToGlobal(badge.topLeft()), badge.size()), true);
      return;
    }
    if (markerRect().adjusted(-3, 0, 3, 0).contains(at)) {
      m_dragMarker = true;
      m_dragPosition = m_marker;
      setCursor(Qt::SizeHorCursor);
      emit m_owner.markerDragStarted();
      return;
    }
    // An operation's arrow, or an open one's band, opens or folds its
    // mounts on release (mitcad#7328).
    m_pressSet.clear();
    if (const MountSet* set = setAt(at); set != nullptr) {
      m_pressSet = set->key;
      m_press = -1;
      m_pressGroup = -1;
      m_dragItem = false;
      return;
    }
    m_press = itemAt(at);
    // A folded group's cell is no feature to drag; an open group's band
    // folds it on release.
    m_pressGroup = m_press >= 0 && isHead(m_press) ? m_items[m_press].group : -1;
    if (m_press < 0) {
      m_pressGroup = groupAt(at);
    }
    if (m_pressGroup >= 0) {
      m_press = -1;
    }
    m_pressAt = at;
    m_dragItem = false;
    m_shift = event->modifiers().testFlag(Qt::ShiftModifier);
    m_toggle = event->modifiers().testFlag(Qt::ControlModifier);
    // A plain press on the cell of the feature that is already the only
    // one selected: perhaps the slow second click that renames it
    // (mitcad#4576), decided at the release.
    m_renamePress = m_press >= 0 && (event->modifiers() & ~Qt::KeypadModifier) == Qt::NoModifier &&
                    m_owner.slowRenameTarget(m_items[m_press].feature.uid);
  }

  void mouseMoveEvent(QMouseEvent* event) override {
    const QPoint at = event->position().toPoint();
    if (m_dragMarker) {
      const int position = nearestBoundary(at.x());
      if (position != m_dragPosition) {
        m_dragPosition = position;
        emit m_owner.markerDragged(position);
      }
      return;
    }
    if (m_press >= 0 && (event->buttons() & Qt::LeftButton)) {
      // A mount's cell is not dragged (mitcad#4578), nor an entry of a made
      // or copied component (mitcad#6671).
      if (isMountHead(m_press) || isEntry(m_press)) {
        return;
      }
      if (!m_dragItem && (at - m_pressAt).manhattanLength() > kDragPixels) {
        m_dragItem = true;
        m_renamePress = false; // a drag, no slow second click (mitcad#4576)
        setCursor(Qt::ClosedHandCursor);
      }
      if (m_dragItem) {
        m_dropIndex = dropIndex(at.x());
        QString reason;
        m_dropAllowed = m_dropIndex == m_press || canMove(m_press, m_dropIndex, &reason);
        if (!m_dropAllowed) {
          releaseTip();
          QToolTip::showText(event->globalPosition().toPoint(), reason, this);
        } else {
          QToolTip::hideText();
        }
        // Not by the line's colour alone (mitcad#1041): a refused drop has
        // the "no" cursor and the reason.
        setCursor(m_dropAllowed ? Qt::ClosedHandCursor : Qt::ForbiddenCursor);
        update();
      }
      return;
    }
    const int hover = itemAt(at);
    if (hover != m_hover) {
      setHover(hover);
      update();
    }
    // Onto a feature's fx badge within its cell: the card after the same
    // pause (mitcad#862).
    const int badge = badgeAt(at);
    if (badge != m_badgeHover) {
      m_badgeHover = badge;
      if (badge >= 0 && badge == m_hover) {
        m_hoverTimer.start();
      }
    }
  }

  void mouseReleaseEvent(QMouseEvent* event) override {
    if (event->button() != Qt::LeftButton) {
      QWidget::mouseReleaseEvent(event);
      return;
    }
    unsetCursor();
    if (m_dragMarker) {
      m_dragMarker = false;
      emit m_owner.markerDragFinished(m_dragPosition);
      // Released out of view: the marker comes into view (mitcad#4538).
      m_owner.followMarker(QStringLiteral("drag"));
      return;
    }
    const int pressed = m_press;
    const bool dragged = m_dragItem;
    const int index = dragged ? dropIndex(event->position().x()) : -1;
    const int pressedGroup = m_pressGroup;
    const bool renamePress = m_renamePress;
    m_renamePress = false;
    m_press = -1;
    m_pressGroup = -1;
    m_dragItem = false;
    QToolTip::hideText();
    update();
    if (const QString key = std::exchange(m_pressSet, QString()); !key.isEmpty()) {
      const MountSet* set = setAt(event->position().toPoint());
      if (set != nullptr && set->key == key) {
        const bool unfold = !set->open;
        m_owner.setMountSetOpen(key, unfold);
      }
      return;
    }
    if (pressedGroup >= 0) {
      // A click on an open group's band folds it (P9); a folded group's cell
      // opens with a double-click.
      if (groupAt(event->position().toPoint()) == pressedGroup && !m_groups[pressedGroup].collapsed) {
        m_owner.setGroupCollapsed(m_groups[pressedGroup].name, true);
      }
      return;
    }
    if (pressed < 0 || pressed >= count()) {
      return;
    }
    const QString uid = m_items[pressed].feature.uid;
    if (dragged) {
      if (index != pressed) {
        emit m_owner.reorderRequested(uid, index);
      }
      return;
    }
    if (itemAt(event->position().toPoint()) == pressed) {
      clickItem(pressed, m_shift, m_toggle);
      // The slow second click (mitcad#4576): renamed once the time for a
      // double-click has passed, when the feature is still the one
      // selected.
      if (renamePress) {
        m_owner.armSlowRename(uid);
      }
    }
  }

  void mouseDoubleClickEvent(QMouseEvent* event) override {
    // A double-click keeps its own action: no slow second click
    // (mitcad#4576).
    m_owner.cancelSlowRename();
    m_renamePress = false;
    const QPoint at = event->position().toPoint();
    const int i = itemAt(at);
    if (event->button() != Qt::LeftButton) {
      return;
    }
    // A quick second click on an fx badge pins its card again, no edit.
    if (badgeAt(at) >= 0) {
      m_press = -1;
      return;
    }
    if (i >= 0 && isHead(i)) {
      m_press = -1;
      m_owner.setGroupCollapsed(m_groups[m_items[i].group].name, false);
      return;
    }
    // A mount's cell: its first click opened the mount's edit already
    // (mitcad#4578).
    if (i >= 0 && isMountHead(i)) {
      m_press = -1;
      return;
    }
    // An entry has nothing to edit (mitcad#6671).
    if (isEntry(i)) {
      m_press = -1;
      return;
    }
    if (i >= 0) {
      m_press = -1;
      emit m_owner.editRequested(m_items[i].feature.uid);
    }
  }

  void contextMenuEvent(QContextMenuEvent* event) override {
    m_owner.cancelSlowRename();
    if (const MountSet* set = setAt(event->pos()); set != nullptr) {
      emit m_owner.mountSetMenuRequested(set->key, event->globalPos());
      return;
    }
    const int i = itemAt(event->pos());
    const int group = i >= 0 && isHead(i) ? m_items[i].group : (i < 0 ? groupAt(event->pos()) : -1);
    if (group >= 0) {
      emit m_owner.groupMenuRequested(m_groups[group].name, event->globalPos());
      return;
    }
    if (i < 0) {
      return;
    }
    contextItem(i, event->globalPos());
  }

  void keyPressEvent(QKeyEvent* event) override {
    m_owner.cancelSlowRename(); // a key before it: no slow second click
    if (event->matches(QKeySequence::Find)) {
      m_owner.openSearch(); // Ctrl+F, Cmd+F on macOS (mitcad#179)
      return;
    }
    if (!selectedRun().isEmpty() && isDeleteKey(event->key())) {
      emit m_owner.deleteRequested(selectedRun());
      return;
    }
    if (!m_selected.isEmpty() && event->key() == Qt::Key_F2) {
      m_owner.startRename(m_selected);
      return;
    }
    QWidget::keyPressEvent(event);
  }

  void leaveEvent(QEvent*) override {
    setHover(-1);
    QToolTip::hideText();
    releaseTip();
    update();
  }

  bool event(QEvent* event) override {
    if (event->type() == QEvent::Hide || event->type() == QEvent::WindowDeactivate) {
      setHover(-1);
      QToolTip::hideText();
      // Hidden or its window left: no slow second click (mitcad#4576).
      m_owner.cancelSlowRename();
      m_renamePress = false;
    }
    // The keyboard taken by another control, a click or Tab elsewhere
    // (mitcad#4576); not when a command or the selection's own code moves
    // it.
    if (event->type() == QEvent::FocusOut &&
        TimelineWidget::focusTakenAway(static_cast<QFocusEvent*>(event)->reason())) {
      m_owner.cancelSlowRename();
    }
    if (event->type() == QEvent::WindowBlocked) {
      m_owner.cancelSlowRename();
      m_renamePress = false;
      // A modal dialog took the input (a long computation's progress, P7),
      // and with it the release: the marker stays where it was dragged to,
      // a feature being dragged where it was.
      unsetCursor();
      setHover(-1);
      m_press = -1;
      m_pressGroup = -1;
      m_pressSet.clear();
      m_dragItem = false;
      QToolTip::hideText();
      update();
      if (m_dragMarker) {
        m_dragMarker = false;
        emit m_owner.markerDragFinished(m_dragPosition);
        m_owner.followMarker(QStringLiteral("drag"));
      }
    }
    if (event->type() == QEvent::ToolTip) {
      const auto* help = static_cast<QHelpEvent*>(event);
      // The pointer on a feature's fx badge: its bindings card (mitcad#862).
      if (const int bound = badgeAt(help->pos()); bound >= 0 && !m_dragItem && !m_dragMarker) {
        QToolTip::hideText();
        const QRect badge = badgeRect(bound);
        emit m_owner.bindingsRequested(m_items[bound].feature.uid,
                                       QRect(mapToGlobal(badge.topLeft()), badge.size()), false);
        return true;
      }
      const int i = itemAt(help->pos());
      // The marker rolls back the features the filter hides too
      // (mitcad#98): how many of them are after it.
      const int hiddenAfter = filteredAfter(m_marker);
      if (i < 0 && filteredCount() > 0 && markerRect().adjusted(-3, 0, 3, 0).contains(help->pos())) {
        const QString tip = tr("Timeline marker: %n feature(s) of components not shown are rolled back", nullptr,
                               hiddenAfter);
        showTipClear(help->globalPos(), tip, markerRect(), false);
        if (tip != m_loggedTip) {
          m_loggedTip = tip;
          qDebug().noquote() << QStringLiteral("Timeline tooltip: %1").arg(tip);
        }
        return true;
      }
      // An operation's arrow (mitcad#7328): what a click does.
      if (const MountSet* set = i < 0 ? setAt(help->pos()) : nullptr;
          set != nullptr && arrowRect(*set).contains(help->pos())) {
        showTipClear(help->globalPos(), set->open ? tr("Fold the Mounts") : tr("Show Each Mount"), arrowRect(*set),
                     false);
        return true;
      }
      if (i < 0) {
        QToolTip::hideText();
        return true;
      }
      // A mount's cell: the list of what the mount contains, above the
      // timeline, instead of a tooltip (mitcad#4578).
      if (isMountHead(i) && !m_dragItem && !m_dragMarker) {
        QToolTip::hideText();
        const QRect at = cell(i);
        emit m_owner.mountListRequested(m_items[i].feature.uid, QRect(mapToGlobal(at.topLeft()), at.size()));
        return true;
      }
      // A 2D sketch's cell: its work steps above it too (mitcad#5214); the
      // window shows them while Sketch steps is Above the timeline.
      const bool stepsAbove = m_owner.itemIsStepsSketch(i) && sketchStepsPlace() == SketchStepsPlace::Above;
      if (m_owner.itemIsStepsSketch(i) && !m_dragItem && !m_dragMarker) {
        const QRect at = cell(i);
        emit m_owner.sketchStepsRequested(m_items[i].feature.uid, QRect(mapToGlobal(at.topLeft()), at.size()));
      }
      // Clear of the cell (mitcad#6004); below a sketch's cell whose steps
      // card opens above it.
      showTipClear(help->globalPos(), cellToolTip(i), cell(i), stepsAbove);
      return true;
    }
    return QWidget::event(event);
  }

private:
  // The tooltip of `anchor` (a cell or the marker, in this widget's
  // coordinates) shown clear of it, by the rule of timelineTipPlace. On
  // Wayland the compositor places the tooltip, from the request Qt makes
  // when it shows it; Qt makes that request from the pointer's place and
  // not from the tooltip's own position, so moving the tooltip afterwards
  // changes nothing on the screen (mitcad#6192). There the tooltip's window
  // gets the request before it is shown.
  void showTipClear(const QPoint& at, const QString& text, const QRect& anchor, bool preferBelow) {
    if (!QGuiApplication::platformName().startsWith(QLatin1String("wayland"))) {
      QToolTip::showText(at, text, this, anchor);
      placeTipClear(anchor, preferBelow);
      return;
    }
    const TimelineTipRequest request =
        timelineTipRequest(QRect(mapTo(window(), anchor.topLeft()), anchor.size()),
                           userScaleFactor(qgetenv("QT_SCALE_FACTOR")), kTimelineTipGap, preferBelow);
    // Qt uses a tooltip still shown (the cell's beside this one) again.
    if (const QWidget* shown = shownTip()) {
      requestTipPlace(shown->windowHandle(), request);
    }
    // A new one gets its Show event before Qt shows its window.
    TipShowFilter filter([this, &request](QWindow* tip) { requestTipPlace(tip, request); });
    qApp->installEventFilter(&filter);
    QToolTip::showText(at, text, this, anchor);
  }

  // Calls `shown` with a tooltip's window at its Show event.
  class TipShowFilter : public QObject {
  public:
    explicit TipShowFilter(std::function<void(QWindow*)> shown) : m_shown(std::move(shown)) {}
    bool eventFilter(QObject* watched, QEvent* event) override {
      if (event->type() == QEvent::Show && watched->isWidgetType() && watched->inherits("QTipLabel")) {
        m_shown(static_cast<QWidget*>(watched)->windowHandle());
      }
      return false;
    }

  private:
    std::function<void(QWindow*)> m_shown;
  };

  // The window's own popup request, which Qt's Wayland platform reads in
  // place of the one it makes itself.
  void requestTipPlace(QWindow* tip, const TimelineTipRequest& request) {
    if (tip == nullptr) {
      return;
    }
    const QVariant edge = QVariant::fromValue(Qt::Edges(request.edge));
    tip->setProperty(kPopupAnchorRect, request.anchor);
    tip->setProperty(kPopupAnchor, edge);
    tip->setProperty(kPopupGravity, edge);
    tip->setProperty(kPopupAdjustment, request.adjustment);
    m_placedTip = tip;
  }

  // The tooltip back to Qt's own place: Qt may use the one still shown
  // again, for another widget's text or a refused drop's reason.
  void releaseTip() {
    if (m_placedTip == nullptr) {
      return;
    }
    for (const char* name : {kPopupAnchorRect, kPopupAnchor, kPopupGravity, kPopupAdjustment}) {
      m_placedTip->setProperty(name, QVariant());
    }
    m_placedTip = nullptr;
  }

  // The tooltip shown now, null when there is none.
  static QWidget* shownTip() {
    const QWidgetList windows = QApplication::topLevelWidgets();
    for (QWidget* window : windows) {
      if (window->isVisible() && window->objectName() == QLatin1String("qtooltip_label")) {
        return window;
      }
    }
    return nullptr;
  }

  // The tooltip QToolTip::showText has just shown, moved so that it does not
  // cover `anchor` (a cell or the marker, in this widget's coordinates):
  // right above it, below it only where the screen has no room above
  // (`preferBelow`: the other way round), mitcad#6004. Qt puts a tooltip
  // below and right of the point it is given, over the lower half of the
  // cell's icon, where a click hit the tooltip instead of the cell. Qt
  // places it again only when its text, point or widget change, so the move
  // stays while the pointer rests on the cell.
  void placeTipClear(const QRect& anchor, bool preferBelow) {
    QWidget* label = shownTip();
    if (label == nullptr) {
      return;
    }
    const QRect global(mapToGlobal(anchor.topLeft()), anchor.size());
    const QScreen* screen = QGuiApplication::screenAt(global.center());
    if (screen == nullptr) {
      screen = this->screen();
    }
    if (screen == nullptr) {
      return;
    }
    const QPoint at = timelineTipPlace(label->size(), global, screen->availableGeometry(), kTimelineTipGap, preferBelow);
    if (label->pos() != at) {
      label->move(at);
    }
  }

  void setHover(int index) {
    // The pointer left a mount's cell (mitcad#4578): its list closes unless
    // the pointer goes on into it.
    if (m_hover != index && isMountHead(m_hover)) {
      emit m_owner.mountHoverLeft();
    }
    // The pointer left a 2D sketch's cell (mitcad#5214): its steps go
    // unless the pointer goes on into them.
    if (m_hover != index && m_hover >= 0 && m_owner.itemIsStepsSketch(m_hover)) {
      emit m_owner.sketchHoverLeft();
    }
    m_owner.restOnSketch(index >= 0 && m_owner.itemIsStepsSketch(index) ? m_items[index].feature.uid : QString());
    m_hover = index;
    m_hoverTimer.stop();
    // No cell under the pointer: another control's preview, which the
    // pointer on a cell took over, shows (again) (mitcad#5799, mitcad#6964).
    const QStringList features = index < 0 ? m_owner.m_previewed : hoverFeaturesAt(index);
    if (index >= 0) {
      m_hoverTimer.start();
    }
    if (features != m_owner.m_hoveredFeatures) {
      m_owner.m_hoveredFeatures = features;
      emit m_owner.featuresHovered(features);
    }
    // The components of an operation's cell too (mitcad#7328).
    m_owner.tellMountsHovered(operationMounts(index));
  }
  QTimer m_hoverTimer;
  int m_badgeHover = -1; // the feature whose fx badge has the pointer (mitcad#862)
  TimelineWidget& m_owner;
  QVector<Item> m_items;
  QVector<Group> m_groups;
  QVector<Mount> m_mounts; // the Build mounts shown as one cell each (mitcad#4578)
  QVector<MountSet> m_sets; // the operations that made several (mitcad#7328)
  std::vector<int> m_left; // where each cell starts
  std::vector<int> m_runs; // where the marks of hidden runs are (mitcad#98)
  int m_markerX = kPad;
  int m_marker = 0;
  QString m_selected;   // the anchor of the selection
  QString m_selectedTo; // the other end of a run (Shift+click)
  QSet<QString> m_externalSelected; // exact selection mirrored by another presentation
  bool m_hasExternalSelection = false;
  QSet<QString> m_found; // the search's matches (mitcad#179)
  QSet<QString> m_marked; // the owners' marks (mitcad#1704)
  int m_hover = -1;
  int m_pressGroup = -1; // a press on a group's band or folded cell
  QString m_pressSet;    // a press on an operation's arrow or band (mitcad#7328)
  bool m_shift = false;
  bool m_toggle = false;
  // Dragging the marker.
  bool m_dragMarker = false;
  int m_dragPosition = 0;
  // Pressing and dragging a feature.
  int m_press = -1;
  QPoint m_pressAt;
  bool m_dragItem = false;
  // The press may be the slow second click that renames (mitcad#4576).
  bool m_renamePress = false;
  int m_dropIndex = -1;
  bool m_dropAllowed = true;
  QHash<qint64, QString> m_reorder; // item and index (canMove): why not (empty: allowed)
  // Qt's Wayland platform's names of a popup's request (QWaylandXdgSurface).
  static constexpr const char* kPopupAnchorRect = "_q_waylandPopupAnchorRect";
  static constexpr const char* kPopupAnchor = "_q_waylandPopupAnchor";
  static constexpr const char* kPopupGravity = "_q_waylandPopupGravity";
  static constexpr const char* kPopupAdjustment = "_q_waylandPopupConstraintAdjustment";
  QPointer<QWindow> m_placedTip; // the tooltip with a request of this strip's (mitcad#6192)
  QString m_loggedTip;
  QHash<QString, QString> m_loggedCells; // name: the painted state last logged (mitcad#961)
};

namespace {

// The operations that made several mounts as the strip shows them
// (mitcad#7328): one that is not in `open` gets one cell, where the first of
// its mounts' cells is, for the items of them all; an open one keeps its
// mounts' own cells. A mount the filter hides stays hidden and in no cell.
void foldMountSets(QVector<TimelineStrip::MountSet>& sets, QVector<TimelineStrip::Mount>& mounts,
                   QVector<TimelineStrip::Item>& items, const QSet<QString>& open) {
  QVector<QVector<int>> shown(sets.size());
  for (int k = 0; k < mounts.size(); ++k) {
    const TimelineStrip::Mount& mount = mounts[k];
    if (mount.set >= 0 && items[mount.head].mount == k && !items[mount.head].filtered) {
      shown[mount.set].append(k);
    }
  }
  for (int s = 0; s < sets.size(); ++s) {
    TimelineStrip::MountSet& set = sets[s];
    set.open = open.contains(set.key);
    int first = -1; // the mount whose cell stands first
    for (const int k : std::as_const(shown[s])) {
      set.members += mounts[k].members;
      if (first < 0 || mounts[k].head < mounts[first].head) {
        first = k;
      }
    }
    std::sort(set.members.begin(), set.members.end());
    if (first < 0) {
      continue;
    }
    set.head = mounts[first].head;
    if (set.open || set.components.size() < 2) {
      continue;
    }
    TimelineStrip::Mount cell = mounts[first];
    cell.name = set.name;
    cell.components = set.components;
    cell.members = set.members;
    cell.heads.clear();
    for (const int k : std::as_const(shown[s])) {
      const int head = mounts[k].head;
      cell.heads.append(head);
      items[head].mountStart = k != first;
      mounts[k].members.clear(); // in the one cell from here on
      mounts[k].heads.clear();
    }
    std::sort(cell.heads.begin(), cell.heads.end());
    for (const int member : std::as_const(cell.members)) {
      items[member].mount = first;
      items[member].mountMember = member != cell.head;
    }
    mounts[first] = std::move(cell);
  }
}

} // namespace

TimelineWidget::TimelineWidget(const CommandContext& model, QWidget* parent)
    : QWidget(parent), m_model(model) {
  // The bar's row in a column (mitcad#2427): the History list puts the
  // search's field and the list under it.
  m_outer = new QVBoxLayout(this);
  m_outer->setContentsMargins(0, 0, 0, 0);
  m_outer->setSpacing(2);
  auto* layout = new QHBoxLayout;
  layout->setContentsMargins(2, 0, 2, 0);
  layout->setSpacing(1);
  m_outer->addLayout(layout);
  m_barRow = layout;
  const bool floating = chromeStyle() == ChromeStyle::Floating;
  const auto button = [this, layout, floating](const char* id, QStyle::StandardPixmap icon, const char* symbol,
                                               const QString& tip, std::function<int()> position) {
    auto* step = new QToolButton(this);
    step->setToolTip(tip);
    step->setAutoRaise(true);
    if (floating) {
      setFlatCardButton(step);
    }
    step->setFocusPolicy(Qt::NoFocus);
    // The marker comes into view once it has moved (mitcad#4538): asked for
    // by who moves it, as the move is a job that ends later (mitcad#6609).
    connect(step, &QToolButton::clicked, this, [this, position] { emit markerRequested(position()); });
    layout->addWidget(step);
    m_buttons.append({QString::fromLatin1(id), step});
    m_buttonIcons.append(static_cast<int>(icon));
    m_buttonSymbols.append(floating ? QString::fromLatin1(symbol) : QString());
  };
  button("start", QStyle::SP_MediaSkipBackward, "backward.end.fill", tr("Move to Beginning"), [] { return 0; });
  // A step passes over the features the filter hides (mitcad#98).
  button("back", QStyle::SP_MediaSeekBackward, "backward.fill", tr("Step Back"),
         [this] { return m_strip->stepBefore(m_strip->marker()); });
  button("forward", QStyle::SP_MediaSeekForward, "forward.fill", tr("Step Forward"),
         [this] { return m_strip->stepAfter(m_strip->marker()); });
  button("end", QStyle::SP_MediaSkipForward, "forward.end.fill", tr("Move to End"), [this] { return m_strip->count(); });

  // The filter (mitcad#98): which components' features are shown. A window
  // starts at the saved choice of all or the active component, Active
  // Component with its subcomponents by default (mitcad#1662).
  {
    const QSettings settings;
    m_filter = settings.value(QStringLiteral("timeline/filter"), QStringLiteral("active")).toString() ==
                       QLatin1String("all")
                   ? QString()
                   : kActiveFilter;
    m_subcomponents = settings.value(QStringLiteral("timeline/subcomponents"), true).toBool();
  }
  m_filterButton = new QToolButton(this);
  m_filterButton->setObjectName(QStringLiteral("timelineFilterButton"));
  m_filterButton->setAutoRaise(true);
  m_filterButton->setCheckable(true);
  if (floating) {
    setFlatCardButton(m_filterButton);
  }
  m_filterButton->setFocusPolicy(Qt::NoFocus);
  connect(m_filterButton, &QToolButton::clicked, this, [this] {
    updateFilterButton(); // the click toggled it; the filter decides
    showFilterMenu();
  });
  layout->addWidget(m_filterButton);
  // The filter in words beside its button while it hides features.
  m_filterScope = new QLabel(this);
  m_filterScope->setObjectName(QStringLiteral("timelineFilterScope"));
  m_filterScope->setTextFormat(Qt::PlainText);
  m_filterScope->setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Preferred);
  m_filterScope->setContentsMargins(uiRoomSize(4), 0, uiRoomSize(8), 0);
  layout->addWidget(m_filterScope);
  updateFilterButton();

  // The search (mitcad#179): its button, and the field with the count of
  // matches and the step buttons, shown while it is open.
  const QString findKey = QKeySequence(QKeySequence::Find).toString(QKeySequence::NativeText);
  m_searchButton = new QToolButton(this);
  m_searchButton->setAutoRaise(true);
  m_searchButton->setCheckable(true);
  if (floating) {
    setFlatCardButton(m_searchButton);
  }
  m_searchButton->setFocusPolicy(Qt::NoFocus);
  m_searchButton->setToolTip(findKey.isEmpty() ? tr("Search the Timeline")
                                               : tr("Search the Timeline (%1)").arg(findKey));
  connect(m_searchButton, &QToolButton::clicked, this, [this] {
    if (isSearchOpen()) {
      closeSearch();
    } else {
      openSearch();
    }
  });
  layout->addWidget(m_searchButton);
  m_searchBar = new QWidget(this);
  auto* bar = new QHBoxLayout(m_searchBar);
  bar->setContentsMargins(2, 0, 2, 0);
  bar->setSpacing(1);
  m_searchField = new QLineEdit(m_searchBar);
  m_searchField->setObjectName(QStringLiteral("timelineSearch"));
  m_searchField->setPlaceholderText(tr("Name or type; is:failed, in:component"));
  m_searchField->setToolTip(tr("Finds features by name or type; filters such as is:failed and in:<component>"));
  m_searchField->setClearButtonEnabled(true);
  mac::styleSearchField(m_searchField);
  m_searchField->setFixedWidth(240);
  m_searchField->installEventFilter(this);
  QAction* filters = m_searchField->addAction(themeIcon(QStringLiteral("filter")), QLineEdit::TrailingPosition);
  filters->setToolTip(tr("Filters: component and status"));
  connect(filters, &QAction::triggered, this, [this] { showSearchMenu(); });
  connect(m_searchField, &QLineEdit::textChanged, this, &TimelineWidget::searchTextChanged);
  bar->addWidget(m_searchField);
  m_searchCount = new QLabel(m_searchBar);
  m_searchCount->setMinimumWidth(m_searchCount->fontMetrics().horizontalAdvance(QStringLiteral("888 of 888")) + 8);
  m_searchCount->setAlignment(Qt::AlignCenter);
  bar->addWidget(m_searchCount);
  const auto stepButton = [this, bar, floating](QStyle::StandardPixmap icon, const QString& tip, int delta) {
    auto* step = new QToolButton(m_searchBar);
    step->setAutoRaise(true);
    if (floating) {
      setFlatCardButton(step);
    }
    step->setFocusPolicy(Qt::NoFocus);
    step->setIcon(style()->standardIcon(icon));
    step->setToolTip(tip);
    connect(step, &QToolButton::clicked, this, [this, delta] { stepSearch(delta); });
    bar->addWidget(step);
    return step;
  };
  //: %1 a shortcut, such as Shift+Enter.
  m_searchPrevious = stepButton(QStyle::SP_ArrowLeft,
                                tr("Previous Match (%1)").arg(nativeKeyText(Qt::SHIFT | Qt::Key_Return)), -1);
  //: %1 a key's name, such as Enter.
  m_searchNext = stepButton(QStyle::SP_ArrowRight, tr("Next Match (%1)").arg(nativeKeyText(Qt::Key_Return)), 1);
  m_searchBar->hide();
  layout->addWidget(m_searchBar);

  m_strip = new TimelineStrip(*this);
  // The cells' tooltips for the UI tests' visible-text guard (mitcad#1741):
  // the cells shown, read once after each rebuild, without the log line a
  // shown tooltip writes. Their reads of the model are shared: each joint's
  // tooltip read all joints, components and parameters again (mitcad#6088).
  VisibleTextGuard::addSource(this, [this] {
    if (m_guardTexts.isEmpty()) {
      const auto readCells = [this] {
        constexpr int kMostCells = 100;
        for (int i = 0, read = 0; i < m_strip->count() && read < kMostCells; ++i) {
          if (!m_strip->hidden(i)) {
            m_guardTexts << m_strip->cellToolTip(i, false);
            ++read;
          }
        }
      };
      if (m_readTogether) {
        m_readTogether(readCells);
      } else {
        readCells();
      }
    }
    return m_guardTexts;
  });
  m_scroll = new QScrollArea(this);
  m_scroll->setWidget(m_strip);
  if (floating) {
    // The card's material shows through (setWidget makes both opaque).
    m_scroll->viewport()->setAutoFillBackground(false);
    m_strip->setAutoFillBackground(false);
  }
  m_scroll->setWidgetResizable(false);
  m_scroll->setFrameShape(QFrame::NoFrame);
  m_scroll->setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  m_scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAsNeeded);
  // Room for the scroll bar only while the features do not fit, and no
  // more height than that when the dock is made taller.
  m_scroll->setFixedHeight(stripHeight());
  setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Fixed);
  layout->addWidget(m_scroll, 1);
  // The buttons at the left of the History list's bar (mitcad#2427), where
  // the hidden strip leaves the room: the strip's stretch keeps this one
  // empty beside it.
  layout->addStretch(0);
  QScrollBar* scrollBar = m_scroll->horizontalScrollBar();
  connect(scrollBar, &QScrollBar::rangeChanged, this, [this, scrollBar](int, int maximum) {
    m_scroll->setFixedHeight(stripHeight() + (maximum > 0 ? scrollBar->sizeHint().height() : 0));
  });
  connect(scrollBar, &QScrollBar::valueChanged, this,
          [this] { QTimer::singleShot(0, this, &TimelineWidget::logLayout); });
  // The wheel over the strip and its scroll bar scrolls the strip sideways
  // (mitcad#826): ahead of the scroll area, which gives a vertical delta to
  // its vertical bar, and of a floating card, which swallows the rest.
  m_scroll->viewport()->installEventFilter(this);
  scrollBar->installEventFilter(this);
  // Its places are logged again when it moves in the window (a banner or
  // another panel makes room above or beside it).
  new PlaceWatcher(this, [this] { logLayout(); });

  // The rename editor lies over the strip, in the scroll area's viewport
  // (mitcad#1742): a child of the strip was cut off at the strip's end,
  // which is just after its last item.
  m_editor = new QLineEdit(m_scroll->viewport());
  m_editor->setObjectName(QStringLiteral("timelineRenameEditor"));
  m_editor->hide();
  connect(m_editor, &QLineEdit::textChanged, this, [this] { placeEditor(); });
  connect(scrollBar, &QScrollBar::valueChanged, this, [this] { placeEditor(); });
  connect(m_editor, &QLineEdit::returnPressed, this, [this] {
    const QString uid = m_editing;
    const QString name = m_editor->text().trimmed();
    m_editing.clear();
    m_editor->hide();
    if (!uid.isEmpty() && !name.isEmpty()) {
      emit renamed(uid, name);
    }
  });
  connect(m_editor, &QLineEdit::editingFinished, this, [this] {
    if (!m_editor->hasFocus()) {
      m_editing.clear();
      m_editor->hide();
    }
  });
  // The History list (mitcad#2427), shown with that presentation.
  m_list = new TimelineHistoryList(*this);
  m_list->hide();
  m_outer->addWidget(m_list, 1);
  // A sketch's work steps above the timeline (mitcad#5214): what is placed
  // by the cells or rows follows their scrolling, and the window hears the
  // selection a click makes.
  connect(scrollBar, &QScrollBar::valueChanged, this, &TimelineWidget::cellsMoved);
  connect(m_list->verticalScrollBar(), &QScrollBar::valueChanged, this, &TimelineWidget::cellsMoved);
  connect(this, &TimelineWidget::featuresClicked, this, [this] { noteSelection(); });
  // The slow second click that renames (mitcad#4576): asked once the
  // double-click interval has passed, when the feature is still the only
  // one selected and the timeline shown.
  m_slowRenameTimer = new QTimer(this);
  m_slowRenameTimer->setSingleShot(true);
  connect(m_slowRenameTimer, &QTimer::timeout, this, [this] {
    const QString uid = std::exchange(m_slowRename, QString());
    const int i = m_strip->indexOf(uid);
    if (i < 0 || !isVisible() || !slowRenameTarget(uid)) {
      if (i >= 0) {
        qDebug().noquote() << QStringLiteral("Timeline slow click on %1 cancelled").arg(m_strip->item(i)->feature.name);
      }
      return;
    }
    qDebug().noquote() << QStringLiteral("Timeline slow click renames %1").arg(m_strip->item(i)->feature.name);
    emit renameClicked(uid);
  });
  TestSync::watch(m_slowRenameTimer); // UI tests wait for the rename to start
  // The History list's place held for a double-click's second press
  // (mitcad#7652); a drag of its marker begun meanwhile holds it on, and so
  // does the pointer on the buttons over the list.
  m_listHoldTimer = new QTimer(this);
  m_listHoldTimer->setSingleShot(true);
  connect(m_listHoldTimer, &QTimer::timeout, this, [this] {
    if (listMarkerDragging()) {
      return;
    }
    if (pointerOnListButtons()) {
      m_listButtonsTimer->start(QApplication::doubleClickInterval());
      return;
    }
    emit listMarkerHeld(false);
  });
  // Looked at again and again, as not every end of it sends an event: the
  // pointer from a button to an empty place beside it, a menu or a dialog
  // opened, the button hidden (W-858). Not watched by TestSync: it runs for
  // as long as the pointer rests there.
  m_listButtonsTimer = new QTimer(this);
  connect(m_listButtonsTimer, &QTimer::timeout, this, [this] {
    if (!pointerOnListButtons()) {
      endHoldForButtons();
    }
  });
  TestSync::watch(m_listHoldTimer); // the rows' places are logged after it
  m_list->installEventFilter(this); // the pointer back on the rows
  applyPalette();
}

bool TimelineWidget::slowRenameTarget(const QString& uid) const {
  const int i = m_strip->indexOf(uid);
  // Not a folded group's cell, nor a Build mount's (mitcad#4578: a click
  // edits the mount, whose name is its component's).
  if (i < 0 || m_strip->hidden(i) || m_strip->isHead(i) || m_strip->isMountHead(i)) {
    return false;
  }
  // No rename editor open: the strip's, or the History list's.
  if (!m_editing.isEmpty() || m_list->editing()) {
    return false;
  }
  return m_strip->selectedRun() == QStringList{uid};
}

void TimelineWidget::armSlowRename(const QString& uid) {
  const int i = m_strip->indexOf(uid);
  if (i < 0 || !slowRenameTarget(uid)) {
    return;
  }
  m_slowRename = uid;
  qDebug().noquote() << QStringLiteral("Timeline slow click on %1").arg(m_strip->item(i)->feature.name);
  m_slowRenameTimer->start(QApplication::doubleClickInterval());
}

void TimelineWidget::cancelSlowRename() {
  if (m_slowRename.isEmpty()) {
    return;
  }
  const QString uid = std::exchange(m_slowRename, QString());
  m_slowRenameTimer->stop();
  const int i = m_strip->indexOf(uid);
  qDebug().noquote() << QStringLiteral("Timeline slow click on %1 cancelled")
                            .arg(i >= 0 ? m_strip->item(i)->feature.name : uid);
}

void TimelineWidget::followSlowRename() {
  if (!m_slowRename.isEmpty() && !slowRenameTarget(m_slowRename)) {
    cancelSlowRename();
  }
}

bool TimelineWidget::focusTakenAway(Qt::FocusReason reason) {
  return reason == Qt::MouseFocusReason || reason == Qt::TabFocusReason || reason == Qt::BacktabFocusReason ||
         reason == Qt::ActiveWindowFocusReason || reason == Qt::ShortcutFocusReason;
}

// ---------------------------------------------------------------------------
// The History list (mitcad#2427)

void TimelineWidget::setPresentation(Presentation presentation) {
  if (presentation == m_presentation) {
    return;
  }
  m_presentation = presentation;
  const bool list = presentation == Presentation::List;
  cancelSlowRename();
  cancelEditing();
  m_list->cancelRename();
  // The search's field: in the bar's row beside its button (Strip), on a
  // row of its own under the buttons, as wide as the panel (List).
  if (list) {
    m_barRow->removeWidget(m_searchBar);
    m_outer->insertWidget(1, m_searchBar);
    // The filter's note right under the buttons, over the search.
    m_barRow->removeWidget(m_filterScope);
    m_outer->insertWidget(1, m_filterScope);
    m_filterScope->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
    m_searchField->setMinimumWidth(80);
    m_searchField->setMaximumWidth(QWIDGETSIZE_MAX);
  } else {
    m_outer->removeWidget(m_searchBar);
    m_barRow->insertWidget(m_barRow->indexOf(m_searchButton) + 1, m_searchBar);
    m_searchField->setFixedWidth(240);
    m_outer->removeWidget(m_filterScope);
    m_barRow->insertWidget(m_barRow->indexOf(m_filterButton) + 1, m_filterScope);
    m_filterScope->setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Preferred);
  }
  fitFilterScope();
  m_scroll->setVisible(!list);
  m_list->setVisible(list);
  setSizePolicy(QSizePolicy::Preferred, list ? QSizePolicy::Expanding : QSizePolicy::Fixed);
  if (list) {
    m_list->rebuild();
  }
  updateGeometry();
  qDebug().noquote() << QStringLiteral("Timeline presentation: %1")
                            .arg(list ? QStringLiteral("history list") : QStringLiteral("strip"));
  QTimer::singleShot(0, this, &TimelineWidget::logLayout);
  emit listHeightChanged();
}

bool TimelineWidget::listMarkerDragging() const { return m_list != nullptr && m_list->markerDragging(); }

void TimelineWidget::holdListForSecondClick() {
  m_listButtonsTimer->stop(); // the click's timer again
  emit listMarkerHeld(true);
  m_listHoldTimer->start(QApplication::doubleClickInterval());
}

bool TimelineWidget::pointerOnListButtons() const {
  // An open menu or dialog takes the pointer without a Leave (mitcad#2061).
  if (m_presentation != Presentation::List || !isVisible() || !underMouse() ||
      QApplication::activePopupWidget() != nullptr || QApplication::activeModalWidget() != nullptr) {
    return false;
  }
  // By their places, with the gap between them: the buttons' own hover can be
  // left from before a menu, and the timeline has empty places beside them.
  const QPoint at = mapFromGlobal(QCursor::pos());
  const int gap = m_barRow->spacing();
  const auto on = [&at, gap](const QWidget* widget) {
    return widget->isVisible() && widget->geometry().adjusted(-gap, -gap, gap, gap).contains(at);
  };
  return on(m_filterButton) || on(m_searchButton) || on(m_searchBar) ||
         std::any_of(m_buttons.cbegin(), m_buttons.cend(), [&on](const auto& button) { return on(button.second); });
}

void TimelineWidget::endHoldForButtons() {
  if (m_listButtonsTimer == nullptr || !m_listButtonsTimer->isActive()) {
    return;
  }
  m_listButtonsTimer->stop();
  if (!listMarkerDragging()) {
    emit listMarkerHeld(false);
  }
}

bool TimelineWidget::event(QEvent* event) {
  if (event->type() == QEvent::Leave || event->type() == QEvent::Hide) {
    endHoldForButtons();
  }
  return QWidget::event(event);
}

bool TimelineWidget::markerDragging() const {
  return (m_strip != nullptr && m_strip->draggingMarker()) || listMarkerDragging();
}

int TimelineWidget::listContentHeight() const {
  if (m_presentation != Presentation::List) {
    return sizeHint().height();
  }
  int height = 0;
  for (int i = 0; i < m_barRow->count(); ++i) {
    if (QWidget* part = m_barRow->itemAt(i)->widget(); part != nullptr && !part->isHidden()) {
      height = std::max(height, part->sizeHint().height());
    }
  }
  if (!m_searchBar->isHidden()) {
    height += m_outer->spacing() + m_searchBar->sizeHint().height();
  }
  if (!m_filterScope->isHidden()) {
    height += m_outer->spacing() + m_filterScope->sizeHint().height();
  }
  return height + m_outer->spacing() + m_list->contentHeight();
}

int TimelineWidget::itemCount() const { return m_strip->count(); }

const DocumentSnapshot::Feature& TimelineWidget::itemFeature(int i) const { return m_strip->item(i)->feature; }

bool TimelineWidget::itemFiltered(int i) const { return m_strip->filtered(i); }

int TimelineWidget::itemColour(int i) const { return m_strip->item(i)->colour; }

QVector<TimelineWidget::GroupRange> TimelineWidget::groupRanges() const {
  QVector<GroupRange> ranges;
  for (const TimelineStrip::Group& group : m_strip->groups()) {
    ranges.append(GroupRange{group.name, group.first, group.last, group.collapsed});
  }
  return ranges;
}

bool TimelineWidget::itemIsMountHead(int i) const { return m_strip->isMountHead(i); }

bool TimelineWidget::itemIsMountMember(int i) const {
  const TimelineStrip::Item* item = m_strip->item(i);
  return item != nullptr && item->mountMember;
}

bool TimelineWidget::itemIsEntry(int i) const { return m_strip->isEntry(i); }

int TimelineWidget::itemFeatures(int first, int last) const { return m_strip->featureCount(first, last); }

QString TimelineWidget::selectedEntry() const { return m_strip->selectedEntry(); }

QString TimelineWidget::itemMountLabel(int i) const {
  const TimelineStrip::Mount* mount = m_strip->mountOf(i);
  return mount != nullptr ? TimelineStrip::mountLabel(*mount) : QString();
}

QString TimelineWidget::itemMountIcon(int i) const { return m_strip->mountIcon(i); }

QVector<int> TimelineWidget::itemCellMembers(int i) const { return m_strip->cellMembers(i); }

bool TimelineWidget::isMountCell(const QString& uid) const { return m_strip->isMountHead(m_strip->indexOf(uid)); }

bool TimelineWidget::isOneMountCell(const QString& uid) const {
  const int i = m_strip->indexOf(uid);
  return m_strip->isMountHead(i) && m_strip->mountOf(i)->count() == 1;
}

void TimelineWidget::previewFeatures(const QStringList& uids) {
  // Only what is built before the marker shows, as the cells' own hover.
  QStringList features;
  for (const QString& uid : uids) {
    const int i = m_strip->indexOf(uid);
    const TimelineStrip::Item* item = m_strip->item(i);
    if (item != nullptr && i < m_strip->marker() && item->feature.succeeded() && !item->feature.suppressed) {
      features << uid;
    }
  }
  m_previewed = features;
  if (features != m_hoveredFeatures) {
    m_hoveredFeatures = features;
    emit featuresHovered(features);
  }
}

int TimelineWidget::markerPosition() const { return m_strip->marker(); }

bool TimelineWidget::boundaryAllowed(int g) const { return m_strip->allowedBoundary(g); }

bool TimelineWidget::itemFound(const QString& uid) const { return m_strip->isFound(uid); }

bool TimelineWidget::itemMarked(const QString& uid) const { return m_strip->isMarked(uid); }

QString TimelineWidget::itemToolTip(int i) { return m_strip->cellToolTip(i); }

QRect TimelineWidget::requestStripTooltip(const QString& name) {
  if (m_presentation != Presentation::Strip || !m_strip->isVisible()) {
    return QRect();
  }
  QRect at;
  if (name == QLatin1String("marker")) {
    at = m_strip->markerRect();
  } else {
    for (int i = 0; i < m_strip->count() && at.isEmpty(); ++i) {
      if (!m_strip->hidden(i) && !m_strip->isHead(i) && m_strip->item(i)->feature.name == name) {
        at = m_strip->cell(i);
      }
    }
  }
  if (at.isEmpty()) {
    return QRect();
  }
  m_scroll->ensureVisible(at.center().x(), at.center().y(), itemSide() * 2, 0);
  const QPoint middle = at.center();
  QHelpEvent help(QEvent::ToolTip, middle, m_strip->mapToGlobal(middle));
  QApplication::sendEvent(m_strip, &help);
  return QRect(m_strip->mapToGlobal(at.topLeft()), at.size());
}

void TimelineWidget::clickItem(int i, bool shift, bool toggle) {
  m_strip->clickItem(i, shift, toggle);
  followList();
}

void TimelineWidget::contextItem(int i, const QPoint& globalPosition) {
  m_strip->contextItem(i, globalPosition);
  followList();
}

bool TimelineWidget::canMoveItem(int item, int index, QString* reason) {
  return m_strip->canMove(item, index, reason);
}

QColor TimelineWidget::listMarkerColor() const { return stripColors(palette()).marker; }

QColor TimelineWidget::listMarkerHandleColor() const { return stripColors(palette()).handle; }

void TimelineWidget::followList() {
  if (m_presentation == Presentation::List) {
    m_list->updateMarks();
  }
  noteSelection(); // mitcad#5214
}

void TimelineWidget::changeEvent(QEvent* event) {
  QWidget::changeEvent(event);
  // The theme changed while Mitcad runs (mitcad#14): the buttons' glyphs
  // and the marker follow at once.
  if (event->type() == QEvent::PaletteChange || event->type() == QEvent::StyleChange) {
    applyPalette();
  }
  if (event->type() == QEvent::FontChange && m_filterScope != nullptr) {
    fitFilterScope();
  }
}

void TimelineWidget::applyPalette() {
  if (m_strip == nullptr) {
    return; // still being built
  }
  for (int i = 0; i < m_buttons.size(); ++i) {
    // The system's symbols in a floating card (macOS), else the style's.
    const QIcon standard =
        playbackIcon(*style(), static_cast<QStyle::StandardPixmap>(m_buttonIcons[i]), palette());
    m_buttons[i].second->setIcon(m_buttonSymbols[i].isEmpty() ? standard
                                                              : mac::symbolIcon(m_buttonSymbols[i], standard));
  }
  updateFilterButton(); // its icon in the theme's colours
  m_searchButton->setIcon(themeIcon(QStringLiteral("search")));
  m_searchPrevious->setIcon(playbackIcon(*style(), QStyle::SP_ArrowLeft, palette()));
  m_searchNext->setIcon(playbackIcon(*style(), QStyle::SP_ArrowRight, palette()));
  // The search list's failed matches in the new theme's error colour
  // (mitcad#1104: an item keeps the colour it was given).
  if (m_searchList != nullptr) {
    for (int i = 0; i < m_searchList->topLevelItemCount(); ++i) {
      QTreeWidgetItem* row = m_searchList->topLevelItem(i);
      const DocumentSnapshot::Feature* feature = m_snapshot.feature(row->data(0, Qt::UserRole).toString());
      if (feature != nullptr && feature->status == QStringLiteral("error")) {
        row->setForeground(0, errorColor(palette()));
      }
    }
  }
  m_strip->update();
  if (m_list != nullptr) {
    m_list->viewport()->update(); // its marker in the new colours (mitcad#2427)
  }
  // An accessible component palette's values for the new theme
  // (mitcad#3134): the History list's bars and the search results' swatches.
  if (isDarkPalette(palette()) != m_componentColorsDark) {
    m_componentColorsDark = isDarkPalette(palette());
    refreshComponentColors();
  }
  const QString colours = QStringLiteral("Timeline colours: %1, marker %2, buttons %3, window %4, handle %5")
                              .arg(darkPalette(palette()) ? QStringLiteral("dark") : QStringLiteral("light"),
                                   markerColor(palette()).name(),
                                   darkPalette(palette()) ? palette().color(QPalette::ButtonText).name()
                                                          : QStringLiteral("the style's"),
                                   palette().color(QPalette::Window).name(), stripColors(palette()).handle.name());
  if (colours != m_loggedColours) {
    m_loggedColours = colours;
    qDebug().noquote() << colours;
  }
}

void TimelineWidget::refreshComponentColors() {
  if (m_strip == nullptr || m_list == nullptr) {
    return; // still being built
  }
  // The bands, the History list's bars and the logged colours from the
  // palette in effect; the search results' swatches too.
  rebuild(m_snapshot);
  if (m_searchList != nullptr && m_searchList->isVisible()) {
    fillSearchList();
  }
}

bool TimelineWidget::refresh(const DocumentSnapshot& snapshot) {
  // A body's filter asks the model for the body's steps each time
  // (mitcad#3834).
  if (snapshot.timelineKey.isEmpty() || snapshot.timelineKey != m_snapshot.timelineKey || filtersBody()) {
    rebuild(snapshot);
    return true;
  }
  m_snapshot = snapshot;
  m_guardTexts.clear();
  m_strip->takeFeatures(snapshot);
  if (m_presentation == Presentation::List) {
    m_list->updateEyes();
  }
  return false;
}

void TimelineWidget::rebuild(const DocumentSnapshot& snapshot) {
  // The follow (mitcad#4538): the marker moved while Undo, Redo or a
  // playback button refreshes, or a feature that was not there before just
  // before the marker (a command's OK). Not a design opened (nothing was
  // there), nor a marker moved otherwise (an edit's roll back and forward, a
  // drag in progress) or an older feature changed, deleted or restored.
  QString follow;
  // (A feature, or the entry of a component made or copied, mitcad#6671.)
  const QString newest = snapshot.itemBeforeMarker();
  if (!m_markerMoveCause.isEmpty() &&
      (snapshot.marker != m_snapshot.marker || newest != m_snapshot.itemBeforeMarker())) {
    follow = m_markerMoveCause;
  } else if (!newest.isEmpty() && !(m_snapshot.features.isEmpty() && m_snapshot.timelineEntries.isEmpty()) &&
             m_snapshot.timelineIndex(newest) < 0) {
    follow = QStringLiteral("added");
  }
  m_snapshot = snapshot;
  m_componentColorsDark = isDarkPalette(palette());
  m_guardTexts.clear();
  const QHash<QString, int> colours = componentColorIndices(snapshot.components);
  QStringList bands;
  // Each component's palette colour (ComponentColors.hpp): the one chosen
  // for it (mitcad#3134), else its own by its place; a variant its family's.
  // While None is chosen in Component colors (mitcad#4122) no band is drawn:
  // logged as "none".
  const bool dark = isDarkPalette(palette());
  const bool colorsShown = componentColorsShown();
  const auto shownColour = [dark, colorsShown](int colour) {
    return colorsShown ? componentColor(colour, dark).name() : QStringLiteral("none");
  };
  for (int i = 1; i < snapshot.components.size(); ++i) {
    const int colour = colours.value(snapshot.components[i].uid, -1);
    bands << QStringLiteral("%1 %2").arg(snapshot.components[i].name, shownColour(colour));
  }
  // The components' band colours, which the Browser's bars take too
  // (mitcad#1876), when they changed.
  const QString bandLine = QStringLiteral("Timeline component colors: %1")
                               .arg(bands.isEmpty() ? QStringLiteral("none") : bands.join(QStringLiteral(", ")));
  if (bandLine != m_loggedComponentColors) {
    m_loggedComponentColors = bandLine;
    qDebug().noquote() << bandLine;
  }
  // A filter of a component that is gone shows everything again.
  // A body's filter reads its steps again (mitcad#3834); a body that is
  // gone shows everything again too.
  const bool byBody = filtersBody();
  if (byBody ? !readBodySteps()
             : !m_filter.isEmpty() && m_filter != kActiveFilter && snapshot.component(m_filter) == nullptr) {
    m_filter.clear();
    updateFilterButton();
  }
  const bool bodySteps = byBody && filtersBody();
  const QSet<QString> shown = filteredComponents();
  const QSet<QString> bodyComponents{m_bodyComponent};
  QHash<QString, QString> occurrenceComponents;
  std::function<void(const QVector<DocumentSnapshot::Occurrence>&)> collect =
      [&](const QVector<DocumentSnapshot::Occurrence>& occurrences) {
        for (const DocumentSnapshot::Occurrence& occurrence : occurrences) {
          occurrenceComponents.insert(occurrence.uid, occurrence.component);
          collect(occurrence.children);
        }
      };
  collect(snapshot.occurrences);
  QVector<TimelineStrip::Item> items;
  QHash<QString, int> index;
  int hidden = 0;
  QStringList marks;
  // The features and, between them, the entries of made and copied
  // components (mitcad#6671), filtered by the component they were placed in
  // and the one they placed.
  const QVector<DocumentSnapshot::Feature> shownItems = snapshot.timelineItems();
  for (const DocumentSnapshot::Feature& feature : shownItems) {
    index.insert(feature.uid, static_cast<int>(items.size()));
    if (feature.isEntry()) {
      const bool filtered = bodySteps ? feature.madeComponent != m_bodyComponent
                                      : !shown.isEmpty() && !passesFilter(feature, shown, occurrenceComponents);
      items.append({feature, colours.value(feature.markComponent(), -1), -1, filtered, -1, false, false});
      continue;
    }
    // A body's: its steps, and the joints that place its component (the
    // root's own joints place none of its occurrences).
    const bool filtered =
        bodySteps ? !m_bodySteps.contains(feature.uid) &&
                        (m_bodyComponent == QStringLiteral("C0") ||
                         !jointReaches(feature, bodyComponents, occurrenceComponents))
                  : !shown.isEmpty() && !passesFilter(feature, shown, occurrenceComponents);
    hidden += filtered ? 1 : 0;
    // A new-component operation is marked in the colour of the component
    // it makes (mitcad#2185), which its bodies are in.
    const int colour = colours.value(feature.markComponent(), -1);
    items.append({feature, colour, -1, filtered, -1, false, false});
    marks << QStringLiteral("%1 %2").arg(feature.name, colour < 0 ? QStringLiteral("root") : shownColour(colour));
  }
  const QString markLine = QStringLiteral("Timeline feature colors: %1")
                               .arg(marks.isEmpty() ? QStringLiteral("none") : marks.join(QStringLiteral(", ")));
  if (markLine != m_loggedFeatureColors) {
    m_loggedFeatureColors = markLine;
    qDebug().noquote() << markLine;
  }
  // The linked points and holes of mounts out of date it marks
  // (mitcad#4374), for UI tests: "Timeline holes out of date: Point3, Hole2".
  QStringList stale;
  for (const DocumentSnapshot::Feature& feature : snapshot.features) {
    if (!feature.staleMount.isEmpty()) {
      stale << feature.name;
    }
  }
  const QString staleLine = QStringLiteral("Timeline holes out of date: %1")
                                .arg(stale.isEmpty() ? QStringLiteral("none") : stale.join(QStringLiteral(", ")));
  if (staleLine != m_loggedStaleMounts) {
    m_loggedStaleMounts = staleLine;
    qDebug().noquote() << staleLine;
  }
  // Timeline groups (P9): runs of features, folded or open; with a filter,
  // of the features it shows (a group with none is not shown) and the
  // entries it shows between the group's features (mitcad#6671), also when
  // the feature before or after one is hidden.
  QVector<TimelineStrip::Group> groups;
  QSet<QString> names;
  QSet<QString> seen;
  for (const DocumentSnapshot::Group& group : snapshot.groups) {
    names.insert(group.name);
    // A group the model made folded (mitcad#5579: a BUILD frame along
    // sketch lines) is folded the first time it is shown, by its name and
    // its first feature; Expand opens it for good.
    const QString key = DesignFolds::groupKey(group.name, group.features.value(0));
    seen.insert(key);
    if (!m_seenGroups.contains(key)) {
      m_seenGroups.insert(key);
      if (group.folded && !m_collapsed.contains(group.name)) {
        m_collapsed.insert(group.name);
        qDebug().noquote() << QStringLiteral("Timeline group %1 folded at first").arg(group.name);
      }
    }
    int first = static_cast<int>(items.size());
    int last = -1;
    int wholeFirst = first; // with the features the filter hides
    int wholeLast = last;
    for (const QString& uid : group.features) {
      const auto at = index.constFind(uid);
      if (at == index.cend()) {
        continue;
      }
      wholeFirst = std::min(wholeFirst, *at);
      wholeLast = std::max(wholeLast, *at);
      if (!items[*at].filtered) {
        first = std::min(first, *at);
        last = std::max(last, *at);
      }
    }
    if (last < 0) {
      continue;
    }
    for (int i = wholeFirst; i <= wholeLast; ++i) {
      if (items[i].isEntry() && !items[i].filtered) {
        first = std::min(first, i);
        last = std::max(last, i);
      }
    }
    for (int i = first; i <= last; ++i) {
      if (!items[i].filtered) {
        items[i].group = static_cast<int>(groups.size());
      }
    }
    groups.append({group.name, first, last, m_collapsed.contains(group.name)});
  }
  m_collapsed.intersect(names); // groups that are gone
  m_seenGroups.intersect(seen);
  // Build mounts (mitcad#4578): one cell each, at the mount's joint, for
  // every feature the mount made (the build_mounts query: its joint, its
  // points and holes, its hardware's derived parts and joints) and what it
  // packed with them (its component's setup frames, a copy's features). Read from
  // the mount's record, not from a timeline group: the members need not be
  // one run. A mount whose joint the filter hides is hidden whole.
  QVector<TimelineStrip::Mount> mounts;
  // The operations that made several (mitcad#7328): the model's, by their
  // first mount's component.
  QVector<TimelineStrip::MountSet> sets;
  QHash<QString, int> setIndex;
  for (const QJsonValue& value : snapshot.buildMounts) {
    const QJsonObject entry = value.toObject();
    const QString joint = entry.value(QStringLiteral("joint")).toString();
    // (Its every mount counts, also one whose joint is not here.)
    int set = -1;
    if (const QString key = entry.value(QStringLiteral("operation")).toString(); !key.isEmpty()) {
      const QString component = entry.value(QStringLiteral("component")).toString();
      const auto known = setIndex.constFind(key);
      set = known != setIndex.cend() ? *known : static_cast<int>(sets.size());
      if (known == setIndex.cend()) {
        setIndex.insert(key, set);
        TimelineStrip::MountSet made;
        made.key = key;
        made.edited = entry.value(QStringLiteral("operation_kind")).toString() == QStringLiteral("repeat");
        sets.append(made);
      }
      TimelineStrip::MountSet& operation = sets[set];
      if (component == key) {
        operation.name = entry.value(QStringLiteral("name")).toString();
        operation.components.prepend(component);
      } else {
        operation.components.append(component);
      }
    }
    if (joint.isEmpty() || !index.contains(joint)) {
      continue;
    }
    if (items[index.value(joint)].mount >= 0) {
      continue; // in another cell already
    }
    const QStringList uids = mountFeatures(entry);
    TimelineStrip::Mount mount;
    mount.piping = isPipingCell(entry);
    mount.component = entry.value(QStringLiteral("component")).toString();
    mount.name = entry.value(QStringLiteral("name")).toString();
    mount.head = index.value(joint);
    mount.components = QStringList{mount.component};
    mount.heads = {mount.head};
    mount.set = set;
    for (const QString& uid : uids) {
      const auto at = index.constFind(uid);
      if (at == index.cend() || items[*at].mount >= 0 || mount.members.contains(*at)) {
        continue; // not in the timeline, or another mount's already
      }
      mount.members.append(*at);
    }
    std::sort(mount.members.begin(), mount.members.end());
    const int k = static_cast<int>(mounts.size());
    // Its members follow its joint's filter: the cell is shown or hidden
    // whole.
    const bool headFiltered = items[mount.head].filtered;
    for (const int member : std::as_const(mount.members)) {
      items[member].mount = k;
      items[member].mountMember = member != mount.head;
      if (items[member].filtered != headFiltered) {
        hidden += headFiltered ? 1 : -1;
        items[member].filtered = headFiltered;
      }
    }
    mounts.append(std::move(mount));
  }
  carryMountFolds();
  foldMountSets(sets, mounts, items, m_openMountSets);
  // Each mount's cell, a folded operation's once: "Bracket x3 (43
  // features)".
  QStringList mountLines;
  for (const TimelineStrip::Mount& mount : std::as_const(mounts)) {
    if (!mount.members.isEmpty()) {
      mountLines << QStringLiteral("%1 (%2 features)").arg(mount.logName()).arg(mount.members.size());
    }
  }
  const QString mountLine = QStringLiteral("Timeline mounts: %1")
                                .arg(mountLines.isEmpty() ? QStringLiteral("none") : mountLines.join(QStringLiteral(", ")));
  if (mountLine != m_loggedMounts) {
    m_loggedMounts = mountLine;
    qDebug().noquote() << mountLine;
  }
  m_strip->setItems(std::move(items), snapshot.markerPlace(), std::move(groups), std::move(mounts), std::move(sets));
  if (m_strip->indexOf(m_strip->selected()) < 0 ||
      (!m_strip->selected().isEmpty() && m_strip->filtered(m_strip->indexOf(m_strip->selected())))) {
    m_strip->select(QString());
  }
  // A slow second click whose feature is gone, hidden or no longer the
  // only one selected renames nothing (mitcad#4576).
  followSlowRename();
  if (m_searching) {
    updateMatches(); // the features, their names and states may have changed
  }
  // The button is highlighted while features are hidden, not merely while
  // a filter is set (mitcad#1662).
  m_featureCount = static_cast<int>(snapshot.features.size());
  m_hiddenCount = hidden;
  updateFilterButton();
  const QString logged = m_filter.isEmpty() ? QStringLiteral("all components")
                                            : QStringLiteral("%1: %2 of %3 features")
                                                  .arg(filterLabel())
                                                  .arg(m_featureCount - m_hiddenCount)
                                                  .arg(m_featureCount);
  if (logged != m_loggedFilter) {
    m_loggedFilter = logged;
    qDebug().noquote() << QStringLiteral("Timeline filter: %1").arg(logged);
  }
  // The History list's rows from the strip's items (mitcad#2427).
  if (m_presentation == Presentation::List) {
    m_list->rebuild();
  }
  if (!follow.isEmpty()) {
    followMarker(follow); // before the layout's log, which shows where it scrolled
  }
  QTimer::singleShot(0, this, &TimelineWidget::logLayout);
}

void TimelineWidget::followMarker(const QString& cause) {
  const bool asked = !m_followCause.isEmpty();
  m_followCause = cause;
  if (!asked) {
    // Once the scroll area has taken the strip's new width; watched, so that
    // a UI test's next click waits for it.
    TestSync::singleShot(0, this, [this] { showMarker(); });
  }
}

void TimelineWidget::showMarker() {
  const QString cause = std::exchange(m_followCause, QString());
  if (cause.isEmpty() || m_strip->draggingMarker() || listMarkerDragging()) {
    return;
  }
  const int marker = m_strip->marker();
  const auto* newest = m_strip->item(marker - 1);
  const QString after = newest != nullptr ? newest->feature.name : QStringLiteral("the start");
  if (m_presentation == Presentation::List) {
    m_list->showMarker(cause, after);
    return;
  }
  // The feature before the marker (or what stands for it), then the marker,
  // with the margin of a selection's scroll.
  if (marker > 0) {
    const QRect shown = m_strip->shownRect(marker - 1);
    m_scroll->ensureVisible(shown.center().x(), shown.center().y(), itemSide() * 2, 0);
  }
  const QRect at = m_strip->markerRect();
  m_scroll->ensureVisible(at.center().x(), at.center().y(), itemSide() * 2, 0);
  const QScrollBar* bar = m_scroll->horizontalScrollBar();
  qDebug().noquote() << QStringLiteral("Timeline follow (%1): marker after %2, scrolled to %3 of %4")
                            .arg(cause, after)
                            .arg(bar->value())
                            .arg(bar->maximum());
}

const QString TimelineWidget::kActiveFilter = QStringLiteral("active");
const QString TimelineWidget::kBodyFilterPrefix = QStringLiteral("body:");

bool TimelineWidget::readBodySteps() {
  const QString body = m_filter.mid(kBodyFilterPrefix.size());
  m_bodySteps.clear();
  m_bodyComponent.clear();
  QJsonObject answer;
  try {
    answer = m_model.queryObject({{QStringLiteral("query"), QStringLiteral("body_timeline")},
                                  {QStringLiteral("body"), body}});
  } catch (const std::exception&) {
    qDebug().noquote() << QStringLiteral("Timeline filter: body %1 is gone").arg(body);
    return false;
  }
  for (const QJsonValue& uid : answer.value(QStringLiteral("features")).toArray()) {
    m_bodySteps.insert(uid.toString());
  }
  m_bodyComponent = answer.value(QStringLiteral("component")).toString();
  m_bodyName = answer.value(QStringLiteral("name")).toString(body);
  return true;
}

void TimelineWidget::setFilter(const QString& filter, bool subcomponents, bool remember) {
  if (filter == m_filter && subcomponents == m_subcomponents) {
    return;
  }
  m_filter = filter;
  m_subcomponents = subcomponents;
  // All or the active component is the user's choice for the next window;
  // one named component is this window's only (mitcad#1662).
  if (remember && (m_filter.isEmpty() || m_filter == kActiveFilter)) {
    saveFilter();
  }
  updateFilterButton();
  rebuild(DocumentSnapshot(m_snapshot));
  emit filterChanged();
}

void TimelineWidget::saveFilter() const {
  const QString filter = m_filter.isEmpty() ? QStringLiteral("all") : QStringLiteral("active");
  QSettings settings;
  settings.setValue(QStringLiteral("timeline/filter"), filter);
  settings.setValue(QStringLiteral("timeline/subcomponents"), m_subcomponents);
  settings.sync(); // kept even when the application is ended without quitting
  qDebug().noquote() << QStringLiteral("Timeline filter saved: %1, %2")
                            .arg(filter, m_subcomponents ? QStringLiteral("subcomponents")
                                                         : QStringLiteral("no subcomponents"));
}

QSet<QString> TimelineWidget::filteredFeatures() const {
  QSet<QString> hidden;
  for (int index = 0; index < m_strip->count(); ++index) {
    if (m_strip->filtered(index)) {
      hidden.insert(m_strip->item(index)->feature.uid);
    }
  }
  return hidden;
}

QSet<QString> TimelineWidget::filteredComponents() const {
  // A body's filter goes by its steps instead (mitcad#3834).
  if (m_filter.isEmpty() || filtersBody()) {
    return {};
  }
  const QString component = m_filter == kActiveFilter ? m_snapshot.activeComponent : m_filter;
  // The root with every component in it shows every feature, also those of
  // components placed nowhere (mitcad#1662: the default with the root
  // active); so does no active component yet.
  if (component.isEmpty() || (m_subcomponents && component == QStringLiteral("C0"))) {
    return {};
  }
  QSet<QString> components{component};
  if (!m_subcomponents) {
    return components;
  }
  // The components placed in it, at any depth.
  std::function<void(const QVector<DocumentSnapshot::Occurrence>&, bool)> walk =
      [&](const QVector<DocumentSnapshot::Occurrence>& occurrences, bool inside) {
        for (const DocumentSnapshot::Occurrence& occurrence : occurrences) {
          const bool in = inside || occurrence.component == component;
          if (inside) {
            components.insert(occurrence.component);
          }
          walk(occurrence.children, in);
        }
      };
  walk(m_snapshot.occurrences, component == QStringLiteral("C0"));
  return components;
}

bool TimelineWidget::passesFilter(const DocumentSnapshot::Feature& feature, const QSet<QString>& components,
                                  const QHash<QString, QString>& occurrenceComponents) const {
  // A new-component operation also shows with the component it makes
  // (mitcad#2185), New Components with each of its (mitcad#7513).
  if (components.contains(feature.component) ||
      (!feature.madeComponent.isEmpty() && components.contains(feature.madeComponent)) ||
      std::any_of(feature.madeComponents.cbegin(), feature.madeComponents.cend(),
                  [&components](const QString& made) { return components.contains(made); })) {
    return true;
  }
  return jointReaches(feature, components, occurrenceComponents);
}

bool TimelineWidget::jointReaches(const DocumentSnapshot::Feature& feature, const QSet<QString>& components,
                                  const QHash<QString, QString>& occurrenceComponents) const {
  if (!feature.isJoint()) {
    return false;
  }
  // A joint or rigid group of another component that places occurrences of
  // a shown one: its sides' paths or its members.
  const auto reaches = [&](const QJsonArray& occurrences) {
    return std::any_of(occurrences.begin(), occurrences.end(), [&](const QJsonValue& uid) {
      return components.contains(occurrenceComponents.value(uid.toString()));
    });
  };
  const QJsonObject joint = m_snapshot.joint(feature.uid);
  if (!joint.isEmpty()) {
    return reaches(joint.value(QStringLiteral("a")).toObject().value(QStringLiteral("path")).toArray()) ||
           reaches(joint.value(QStringLiteral("b")).toObject().value(QStringLiteral("path")).toArray());
  }
  for (const QJsonValue& value : m_snapshot.joints.value(QStringLiteral("rigid_groups")).toArray()) {
    const QJsonObject group = value.toObject();
    if (group.value(QStringLiteral("uid")).toString() == feature.uid) {
      return reaches(group.value(QStringLiteral("occurrences")).toArray());
    }
  }
  return false;
}

QString TimelineWidget::filterLabel() const {
  if (m_filter.isEmpty()) {
    return tr("All Components");
  }
  // A body's own steps (mitcad#3834), whatever Include Subcomponents says.
  if (filtersBody()) {
    return tr("Steps of %1").arg(m_bodyName);
  }
  const QString component = m_filter == kActiveFilter ? m_snapshot.activeComponent : m_filter;
  QString label = m_filter != kActiveFilter ? m_snapshot.componentName(component)
                  : component.isEmpty()     ? tr("Active Component")
                                            : tr("Active Component (%1)").arg(m_snapshot.componentName(component));
  if (m_subcomponents) {
    label = tr("%1 with Subcomponents").arg(label);
  }
  return label;
}

void TimelineWidget::updateFilterButton() {
  if (m_filterButton == nullptr) {
    return;
  }
  m_filterButton->setIcon(themeIcon(QStringLiteral("filter")));
  // Highlighted while it hides features (mitcad#1662); the tooltip names
  // the filter and how many features it shows.
  m_filterButton->setChecked(m_hiddenCount > 0);
  m_filterButton->setToolTip(m_filter.isEmpty() ? tr("Timeline Filter: all components")
                                                : tr("Timeline Filter: %1: %2 of %3 features")
                                                      .arg(filterLabel())
                                                      .arg(m_featureCount - m_hiddenCount)
                                                      .arg(m_featureCount));
  m_filterButton->setAccessibleName(m_filterButton->toolTip());
  m_filterScope->setToolTip(m_filterButton->toolTip());
  m_filterScope->setAccessibleName(filterLabel());
  fitFilterScope();
}

void TimelineWidget::fitFilterScope() {
  const bool shown = m_hiddenCount > 0;
  if (shown) {
    // At most a third of the strip's bar, so that the features keep the
    // rest; the whole width on its own row above the History list.
    const QMargins margins = m_filterScope->contentsMargins();
    const int room = (m_presentation == Presentation::List ? width() : width() / 3) - margins.left() - margins.right();
    m_filterScope->setText(
        m_filterScope->fontMetrics().elidedText(filterLabel(), Qt::ElideRight, std::max(0, room)));
  }
  m_filterScope->setVisible(shown);
}

void TimelineWidget::showFilterMenu() {
  showFilterMenu(m_filterButton->mapToGlobal(QPoint(0, m_filterButton->height())));
}

void TimelineWidget::showFilterMenu(const QPoint& globalPosition) {
  QMenu menu(this);
  QStringList entries;
  const auto add = [&](const QString& text, bool checked, std::function<void()> call) {
    QAction* action = menu.addAction(text);
    action->setCheckable(true);
    action->setChecked(checked);
    connect(action, &QAction::triggered, this, std::move(call));
    entries << text;
  };
  add(tr("All Components"), m_filter.isEmpty(), [this] { setFilter(QString(), m_subcomponents); });
  add(tr("Active Component"), m_filter == kActiveFilter, [this] { setFilter(kActiveFilter, m_subcomponents); });
  // A body's filter while it is set (mitcad#3834): checked, and it stays.
  if (filtersBody()) {
    add(filterLabel(), true, [] {});
  }
  menu.addSeparator();
  for (const DocumentSnapshot::Component& component : std::as_const(m_snapshot.components)) {
    const QString uid = component.uid;
    add(component.name, m_filter == uid, [this, uid] { setFilter(uid, m_subcomponents); });
  }
  menu.addSeparator();
  add(tr("Include Subcomponents"), m_subcomponents, [this] { setFilter(m_filter, !m_subcomponents); });
  qDebug().noquote() << QStringLiteral("Context menu: %1").arg(entries.join(QStringLiteral(" | ")));
  execMenu(&menu, globalPosition);
}

void TimelineWidget::setGroupCollapsed(const QString& name, bool collapsed) {
  if (m_collapsed.contains(name) == collapsed) {
    return;
  }
  if (collapsed) {
    m_collapsed.insert(name);
  } else {
    m_collapsed.remove(name);
  }
  qDebug().noquote() << QStringLiteral("Timeline group %1 %2").arg(name, collapsed ? QStringLiteral("collapsed")
                                                                                   : QStringLiteral("expanded"));
  rebuild(DocumentSnapshot(m_snapshot));
  emit groupCollapsedChanged(name, collapsed);
}

void TimelineWidget::carryMountFolds() {
  QHash<QString, QString> now; // each mount's operation
  QSet<QString> keys;
  for (const QJsonValue& value : std::as_const(m_snapshot.buildMounts)) {
    const QJsonObject entry = value.toObject();
    if (const QString key = entry.value(QStringLiteral("operation")).toString(); !key.isEmpty()) {
      now.insert(entry.value(QStringLiteral("component")).toString(), key);
      keys.insert(key);
    }
  }
  // An open operation whose first mount changed (it was taken out, or an
  // undo brought it back) stays open under its new first mount.
  QSet<QString> carried;
  for (auto it = now.cbegin(); it != now.cend(); ++it) {
    const QString before = m_mountSetOf.value(it.key());
    if (!before.isEmpty() && !keys.contains(before) && m_openMountSets.contains(before)) {
      carried.insert(it.value());
    }
  }
  m_openMountSets.unite(carried);
  m_openMountSets.intersect(keys); // operations that are gone
  QSet<QString> mounted;
  for (auto it = now.cbegin(); it != now.cend(); ++it) {
    mounted.insert(it.key());
  }
  m_openMounts.intersect(mounted);
  m_mountSetOf = std::move(now);
}

void TimelineWidget::setMountSetOpen(const QString& key, bool open) {
  if (m_openMountSets.contains(key) == open || !m_mountSetOf.values().contains(key)) {
    return;
  }
  if (open) {
    m_openMountSets.insert(key);
  } else {
    m_openMountSets.remove(key);
  }
  const MountOperation operation = mountOperation(m_snapshot, key);
  qDebug().noquote() << QStringLiteral("Timeline mounts of %1 %2")
                            .arg(mountCellLogName(operation.name, static_cast<int>(operation.mounts.size())),
                                 open ? QStringLiteral("shown") : QStringLiteral("folded"));
  rebuild(DocumentSnapshot(m_snapshot));
}

void TimelineWidget::setMountOpen(const QString& component, bool open) {
  if (m_openMounts.contains(component) == open) {
    return;
  }
  if (open) {
    m_openMounts.insert(component);
  } else {
    m_openMounts.remove(component);
  }
  qDebug().noquote() << QStringLiteral("History mount %1 %2")
                            .arg(mountOfComponent(m_snapshot, component).value(QStringLiteral("name")).toString(),
                                 open ? QStringLiteral("opened") : QStringLiteral("folded"));
  // Only the History list shows a mount's items.
  if (m_presentation == Presentation::List) {
    m_list->rebuild();
    TestSync::singleShot(0, this, [this] { logLayout(); });
  }
}

QStringList TimelineWidget::mountCellMounts(const QString& uid) const {
  const int i = m_strip->indexOf(uid);
  return m_strip->isMountHead(i) ? m_strip->mountOf(i)->components : QStringList();
}

QVector<TimelineWidget::MountSetRow> TimelineWidget::mountSetRows() const {
  QVector<MountSetRow> rows;
  for (const TimelineStrip::MountSet& set : m_strip->mountSets()) {
    rows.append(MountSetRow{set.key, set.text(), set.logName(), set.edited, set.open, set.head,
                            set.members.isEmpty() ? set.head : set.members.last()});
  }
  return rows;
}

QString TimelineWidget::itemMountSet(int i) const {
  const TimelineStrip::MountSet* set = m_strip->isMountHead(i) ? m_strip->mountSetOf(i) : nullptr;
  return set != nullptr ? set->key : QString();
}

QString TimelineWidget::itemMountComponent(int i) const {
  const TimelineStrip::Mount* mount = m_strip->mountOf(i);
  return mount != nullptr ? mount->component : QString();
}

QString TimelineWidget::itemMountLogName(int i) const {
  const TimelineStrip::Mount* mount = m_strip->mountOf(i);
  return mount != nullptr ? mount->logName() : QString();
}

int TimelineWidget::itemMountsAfterMarker(int i) const { return m_strip->mountsAfterMarker(i); }

void TimelineWidget::clickMountSet(const QString& key) {
  for (const TimelineStrip::MountSet& set : m_strip->mountSets()) {
    if (set.key != key || set.head < 0) {
      continue;
    }
    const QString uid = m_strip->item(set.head)->feature.uid;
    // A Count set is edited as one, also while its mounts are shown; a
    // command that takes mounts gets them all (mitcad#7845).
    if (set.edited && !(m_mountCellPicks && m_mountCellPicks(uid))) {
      qDebug().noquote() << QStringLiteral("Timeline mount %1 clicked: edit the mount").arg(set.logName());
      m_strip->select(uid);
      followList();
      emit editRequested(uid);
      return;
    }
    // The others have nothing to edit as one: all their mounts selected.
    QStringList joints;
    for (const int member : set.members) {
      if (m_strip->isMountHead(member)) {
        joints << m_strip->item(member)->feature.uid;
      }
    }
    m_strip->selectFeatures(joints);
    qDebug().noquote() << QStringLiteral("Timeline mount %1 clicked: its mounts selected").arg(set.logName());
    followList();
    emit featuresClicked(joints);
    return;
  }
}

void TimelineWidget::hoverMountSet(const QString& key) {
  for (const TimelineStrip::MountSet& set : m_strip->mountSets()) {
    if (set.key == key) {
      hoverFeatures(m_strip->hoverFeaturesOf(set.members, true));
      tellMountsHovered(set.components);
      return;
    }
  }
}

void TimelineWidget::tellMountsHovered(const QStringList& components) {
  if (components != m_hoveredMounts) {
    m_hoveredMounts = components;
    emit mountsHovered(components);
  }
}

void TimelineWidget::groupRenamed(const QString& name, const QString& newName) {
  if (m_collapsed.remove(name)) {
    m_collapsed.insert(newName);
  }
}

void TimelineWidget::designOpened(const QHash<QString, bool>& folds, const QSet<QString>& openMountSets,
                                  const QSet<QString>& openMounts) {
  m_collapsed.clear();
  m_seenGroups.clear();
  m_openMountSets = openMountSets;
  m_openMounts = openMounts;
  m_mountSetOf.clear();
  for (auto it = folds.cbegin(); it != folds.cend(); ++it) {
    m_seenGroups.insert(it.key()); // not folded at first again (mitcad#5579)
    if (it.value()) {
      m_collapsed.insert(DesignFolds::groupName(it.key()));
    }
  }
  if (!folds.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Timeline groups opened as left: %1 remembered").arg(folds.size());
  }
}

QHash<QString, bool> TimelineWidget::groupFolds() const {
  QHash<QString, bool> folds;
  for (const DocumentSnapshot::Group& group : m_snapshot.groups) {
    if (const bool folded = m_collapsed.contains(group.name); folded != group.folded) {
      folds.insert(DesignFolds::groupKey(group.name, group.features.value(0)), folded);
    }
  }
  return folds;
}

QVector<TimelineWidget::ShownGroup> TimelineWidget::shownGroups() const {
  QVector<ShownGroup> groups;
  for (const TimelineStrip::Group& group : m_strip->groups()) {
    groups.append(ShownGroup{group.name, m_strip->item(group.first)->feature.uid,
                             m_strip->item(group.last)->feature.uid, group.collapsed});
  }
  return groups;
}

void TimelineWidget::hoverFeature(const QString& uid) {
  // The pointer off the other presentation's rows: another control's
  // preview shows (again) (mitcad#5799, mitcad#6964).
  const int i = uid.isEmpty() ? -1 : m_strip->indexOf(uid);
  hoverFeatures(uid.isEmpty() ? m_previewed : m_strip->hoverFeaturesAt(i));
  tellMountsHovered(m_strip->operationMounts(i));
}

void TimelineWidget::hoverFeatures(const QStringList& features) {
  if (features != m_hoveredFeatures) {
    m_hoveredFeatures = features;
    emit featuresHovered(features);
  }
}

QString TimelineWidget::featureToolTip(const QString& uid) {
  const int i = m_strip->indexOf(uid);
  return i < 0 ? QString() : m_strip->cellToolTip(i);
}

QStringList TimelineWidget::selectedFeatures() const { return m_strip->selectedRun(); }

void TimelineWidget::setSelectedFeatures(const QStringList& uids) {
  const QStringList before = m_strip->selectedRun();
  m_strip->selectFeatures(uids);
  // Logged when it changed (the browser's rows select here, mitcad#177).
  const QStringList after = m_strip->selectedRun();
  if (after != before) {
    qDebug().noquote() << QStringLiteral("Timeline selected: %1")
                              .arg(after.isEmpty() ? QStringLiteral("nothing") : after.join(QStringLiteral(", ")));
    // The first in sight, unless a folded group or the filter hides it.
    const int first = after.isEmpty() ? -1 : m_strip->indexOf(after.first());
    if (first >= 0 && !m_strip->hidden(first)) {
      const QRect cell = m_strip->cell(first);
      m_scroll->ensureVisible(cell.center().x(), cell.center().y(), itemSide() * 2, 0);
    }
  }
  // Another selection (the Browser's rows, the view): no slow second click
  // renames (mitcad#4576).
  followSlowRename();
  followList();
  if (after != before && !after.isEmpty() && m_presentation == Presentation::List) {
    m_list->scrollToFeature(after.first());
  }
}

void TimelineWidget::selectEntry(const QString& uid) {
  const int i = m_strip->indexOf(uid);
  if (!m_strip->isEntry(i) || m_strip->filtered(i) || m_strip->selectedEntry() == uid) {
    return;
  }
  m_strip->select(uid);
  qDebug().noquote() << QStringLiteral("Timeline entry selected: %1").arg(m_strip->item(i)->feature.name);
  const int shown = m_strip->shownCell(i);
  if (shown >= 0 && !m_strip->hidden(shown)) {
    const QRect cell = m_strip->cell(shown);
    m_scroll->ensureVisible(cell.center().x(), cell.center().y(), itemSide() * 2, 0);
  }
  followSlowRename();
  followList();
  if (m_presentation == Presentation::List) {
    m_list->scrollToFeature(uid);
  }
}

void TimelineWidget::dropSelectedEntry() {
  if (!m_strip->selectedEntry().isEmpty()) {
    m_strip->select(QString());
    followList();
  }
}

void TimelineWidget::setMarkedFeatures(const QStringList& uids) {
  if (!m_strip->setMarked(QSet<QString>(uids.cbegin(), uids.cend()))) {
    return;
  }
  // Logged in timeline order, each "uid name".
  QStringList logged;
  int last = -1; // the last marked cell shown
  bool inSight = false;
  const int left = m_scroll->horizontalScrollBar()->value();
  const int right = left + m_scroll->viewport()->width();
  for (int i = 0; i < m_strip->count(); ++i) {
    const DocumentSnapshot::Feature& feature = m_strip->item(i)->feature;
    if (!m_strip->isMarked(feature.uid)) {
      continue;
    }
    logged << QStringLiteral("%1 %2").arg(feature.uid, feature.name);
    // A folded group's member shows on its first cell, a Build mount's
    // member on the mount's cell (mitcad#4578); a feature the filter hides
    // has none.
    const int shown = m_strip->shownCell(i);
    if (shown < 0 || m_strip->hidden(shown)) {
      continue;
    }
    last = shown;
    const int middle = m_strip->cell(shown).center().x();
    inSight = inSight || (middle >= left && middle < right);
  }
  qDebug().noquote() << QStringLiteral("Timeline owner marks: %1")
                            .arg(logged.isEmpty() ? QStringLiteral("none") : logged.join(QStringLiteral(", ")));
  if (m_presentation == Presentation::List) {
    // The History list's rows marked, the last one scrolled to when none
    // is in sight (mitcad#2427).
    m_list->updateMarks();
    m_list->showMarked();
    return;
  }
  // None in sight: the last one scrolled to.
  if (!inSight && last >= 0) {
    const QRect cell = m_strip->cell(last);
    m_scroll->ensureVisible(cell.center().x(), cell.center().y(), itemSide() * 2, 0);
  }
}

void TimelineWidget::selectFeature(const QString& uid) {
  // A feature the filter hides shows everything again (mitcad#98).
  if (const int at = m_strip->indexOf(uid); at >= 0 && m_strip->filtered(at)) {
    qDebug().noquote() << QStringLiteral("Timeline filter cleared to show %1").arg(m_strip->item(at)->feature.name);
    setFilter(QString(), m_subcomponents, false); // not the user's choice for the next window
  }
  // A feature in a folded group opens it; a Build mount's member shows on
  // the mount's cell (mitcad#4578), which a folded group opens for too.
  int i = m_strip->indexOf(uid);
  const auto openGroupOf = [this](int k) {
    if (k >= 0 && m_strip->hidden(k) && !m_strip->filtered(k) && m_strip->item(k)->group >= 0) {
      setGroupCollapsed(m_strip->groups()[m_strip->item(k)->group].name, false);
    }
  };
  if (const TimelineStrip::Mount* mount = i >= 0 && m_strip->item(i)->mountMember ? m_strip->mountOf(i) : nullptr) {
    openGroupOf(mount->head);
  } else {
    openGroupOf(i);
  }
  i = m_strip->indexOf(uid);
  m_strip->select(i >= 0 ? uid : QString());
  if (i >= 0) {
    const int shown = m_strip->shownCell(i);
    const QRect cell = m_strip->cell(shown >= 0 ? shown : i);
    m_scroll->ensureVisible(cell.center().x(), cell.center().y(), itemSide() * 2, 0);
  }
  followSlowRename();
  followList();
  if (i >= 0 && m_presentation == Presentation::List) {
    m_list->scrollToFeature(uid);
  }
}

QString TimelineWidget::selectedFeature() const { return m_strip->selected(); }

void TimelineWidget::startRename(const QString& uid) {
  // F2 or the menu's Rename before a slow second click's wait ended
  // (mitcad#4576): one editor.
  cancelSlowRename();
  if (m_presentationRenamer) {
    m_presentationRenamer(uid);
    return;
  }
  const int i = m_strip->indexOf(uid);
  // (An entry is named after its occurrence, mitcad#6671: renamed there.)
  if (i < 0 || m_strip->isEntry(i)) {
    return;
  }
  // In its row of the History list (mitcad#2427).
  if (m_presentation == Presentation::List) {
    selectFeature(uid);
    m_list->startRename(uid);
    return;
  }
  selectFeature(uid);
  m_editing = uid;
  m_loggedEditor.clear();
  {
    const QSignalBlocker blocker(m_editor); // placed once, below
    m_editor->setText(m_strip->item(i)->feature.name);
  }
  qDebug().noquote() << QStringLiteral("Renaming %1 in the timeline").arg(m_strip->item(i)->feature.name);
  m_editor->show();
  placeEditor();
  m_editor->raise();
  m_editor->setFocus();
  m_editor->selectAll();
}

void TimelineWidget::placeEditor() {
  if (m_editor == nullptr || m_editing.isEmpty() || m_editor->isHidden()) {
    return;
  }
  const int i = m_strip->indexOf(m_editing);
  if (i < 0 || m_strip->hidden(i)) {
    return;
  }
  // As wide as the name needs, at least 140 px, at most the visible
  // timeline; moved left when it would run past the visible right edge
  // (mitcad#1742).
  const QWidget* viewport = m_scroll->viewport();
  const QRect visible = viewport->rect();
  const QRect cell(m_strip->mapTo(viewport, m_strip->cell(i).topLeft()), m_strip->cell(i).size());
  const int textWidth = m_editor->fontMetrics().horizontalAdvance(m_editor->text());
  // The frame around the text as the style draws it, plus the line
  // edit's own 2 px a side and a few for the cursor, as its size hint has
  // them.
  QStyle* editorStyle = m_editor->style();
  QStyleOptionFrame option;
  option.initFrom(m_editor);
  option.lineWidth =
      m_editor->hasFrame() ? editorStyle->pixelMetric(QStyle::PM_DefaultFrameWidth, &option, m_editor) : 0;
  option.midLineWidth = 0;
  option.state |= QStyle::State_Sunken;
  const QMargins textPad = m_editor->textMargins();
  const QMargins contentsPad = m_editor->contentsMargins();
  const int inner =
      textWidth + 2 * 2 + 4 + textPad.left() + textPad.right() + contentsPad.left() + contentsPad.right();
  const int needed =
      editorStyle->sizeFromContents(QStyle::CT_LineEdit, &option, QSize(inner, cell.height() - 4), m_editor).width();
  const int editorWidth = std::max(1, std::min(visible.width(), std::max({140, cell.width(), needed})));
  const int left = std::max(visible.left(), std::min(cell.left(), visible.right() + 1 - editorWidth));
  const QRect place(left, cell.top() + 2, editorWidth, cell.height() - 4);
  if (m_editor->geometry() != place) {
    m_editor->setGeometry(place);
  }
  // For the UI tests: the editor in the visible timeline's coordinates.
  const QString logged = QStringLiteral("Timeline rename editor at %1,%2 %3x%4 in the visible %5x%6, text %7 wide")
                             .arg(place.x())
                             .arg(place.y())
                             .arg(place.width())
                             .arg(place.height())
                             .arg(visible.width())
                             .arg(visible.height())
                             .arg(textWidth);
  if (logged != m_loggedEditor) {
    m_loggedEditor = logged;
    qDebug().noquote() << logged;
  }
}

bool TimelineWidget::cancelEditing() {
  if (m_list != nullptr && m_list->cancelRename()) {
    return true; // the History list's editor (mitcad#2427)
  }
  if (m_editing.isEmpty()) {
    return false;
  }
  m_editing.clear();
  m_editor->hide();
  return true;
}

void TimelineWidget::logLayout() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible()) {
    return;
  }
  QStringList lines;
  // The History list's rows, marker and eyes instead of the strip's cells
  // (mitcad#2427): "History row …", "History marker at …".
  if (m_presentation == Presentation::List) {
    lines = m_list->layoutLines();
  }
  for (int i = 0; i < m_strip->count() && m_presentation == Presentation::Strip; ++i) {
    if (m_strip->hidden(i) || m_strip->isHead(i)) {
      continue; // in a folded group
    }
    const QPoint at = GlassCard::mapToHost(m_strip, m_strip->cell(i).center());
    // A mount's cell by its mount (mitcad#4578).
    if (const TimelineStrip::Mount* mount = m_strip->mountOf(i); mount != nullptr && m_strip->isMountHead(i)) {
      lines << QStringLiteral("Timeline mount %1 at %2,%3").arg(mount->logName()).arg(at.x()).arg(at.y());
      // The arrow of an operation's mounts (mitcad#7328), before its first.
      if (const TimelineStrip::MountSet* set = m_strip->arrowSet(i); set != nullptr) {
        const QPoint arrow = GlassCard::mapToHost(m_strip, m_strip->arrowRect(*set).center());
        lines << QStringLiteral("Timeline mount %1 arrow at %2,%3").arg(set->logName()).arg(arrow.x()).arg(arrow.y());
      }
      continue;
    }
    lines << QStringLiteral("Timeline %1 at %2,%3").arg(m_strip->item(i)->feature.name).arg(at.x()).arg(at.y());
    // A feature's fx badge (mitcad#862).
    if (const QRect badge = m_strip->badgeRect(i); !badge.isEmpty()) {
      const QPoint fx = GlassCard::mapToHost(m_strip, badge.center());
      lines << QStringLiteral("Timeline fx %1 at %2,%3").arg(m_strip->item(i)->feature.name).arg(fx.x()).arg(fx.y());
    }
  }
  if (m_presentation == Presentation::Strip) {
    for (const TimelineStrip::Group& group : m_strip->groups()) {
      const QPoint at = GlassCard::mapToHost(m_strip, m_strip->groupRect(group).center());
      lines << QStringLiteral("Timeline group %1 at %2,%3").arg(group.name).arg(at.x()).arg(at.y());
    }
    const QPoint marker = GlassCard::mapToHost(m_strip, m_strip->markerRect().center());
    lines << QStringLiteral("Timeline marker at %1,%2").arg(marker.x()).arg(marker.y());
  }
  for (const auto& [id, button] : std::as_const(m_buttons)) {
    const QPoint at = GlassCard::mapToHost(button, button->rect().center());
    lines << QStringLiteral("Timeline button %1 at %2,%3").arg(id).arg(at.x()).arg(at.y());
  }
  const QPoint filterAt = GlassCard::mapToHost(m_filterButton, m_filterButton->rect().center());
  lines << QStringLiteral("Timeline button filter at %1,%2").arg(filterAt.x()).arg(filterAt.y());
  const QPoint searchAt = GlassCard::mapToHost(m_searchButton, m_searchButton->rect().center());
  lines << QStringLiteral("Timeline button search at %1,%2").arg(searchAt.x()).arg(searchAt.y());
  if (m_searchBar->isVisible()) {
    for (const auto& [id, widget] : {std::pair<const char*, QWidget*>{"search field", m_searchField},
                                     std::pair<const char*, QWidget*>{"button search-previous", m_searchPrevious},
                                     std::pair<const char*, QWidget*>{"button search-next", m_searchNext}}) {
      const QPoint at = GlassCard::mapToHost(widget, widget->rect().center());
      lines << QStringLiteral("Timeline %1 at %2,%3").arg(QLatin1String(id)).arg(at.x()).arg(at.y());
    }
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_logged) {
    m_logged = logged;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
  }
}

// ---------------------------------------------------------------------------
// The search (mitcad#179)

bool TimelineWidget::isSearchOpen() const { return m_externalSearch || !m_searchBar->isHidden(); }

void TimelineWidget::beginExternalSearch() {
  m_externalSearch = true;
  updateMatches(); // Publish an empty initial presentation too.
}
void TimelineWidget::setSearchText(const QString& text) { m_searchField->setText(text); }
QString TimelineWidget::searchText() const { return m_searchField->text(); }
QString TimelineWidget::searchCountText() const { return m_searchCount->text(); }

void TimelineWidget::openSearch() {
  // A closed timeline dock opens again (the docked layout).
  for (QWidget* parent = parentWidget(); parent != nullptr; parent = parent->parentWidget()) {
    if (auto* dock = qobject_cast<QDockWidget*>(parent)) {
      if (dock->isHidden()) {
        dock->show();
      }
      break;
    }
  }
  const bool wasOpen = isSearchOpen();
  m_searchBar->show();
  m_searchButton->setChecked(true);
  m_searchField->setFocus(Qt::ShortcutFocusReason);
  m_searchField->selectAll();
  if (!wasOpen) {
    qDebug().noquote() << QStringLiteral("Timeline search opened");
  }
  if (m_searching) {
    showSearchList();
  }
  if (m_presentation == Presentation::List) {
    emit listHeightChanged(); // the search's row under the buttons (mitcad#2427)
  }
  QTimer::singleShot(0, this, &TimelineWidget::logLayout);
}

void TimelineWidget::closeSearch() {
  if (!isSearchOpen()) {
    return;
  }
  const bool focused = m_searchField->hasFocus();
  m_searchField->clear(); // ends the search (searchTextChanged)
  m_externalSearch = false;
  hideSearchList();
  m_searchBar->hide();
  m_searchButton->setChecked(false);
  if (focused) {
    m_strip->setFocus(Qt::OtherFocusReason);
  }
  qDebug().noquote() << QStringLiteral("Timeline search closed");
  if (m_presentation == Presentation::List) {
    emit listHeightChanged();
  }
  QTimer::singleShot(0, this, &TimelineWidget::logLayout);
}

void TimelineWidget::searchTextChanged() {
  const bool searching = !m_searchField->text().trimmed().isEmpty();
  if (searching && !m_searching) {
    // Where the timeline was and what was selected, for when it is cleared.
    m_searching = true;
    m_savedScroll = m_scroll->horizontalScrollBar()->value();
    m_savedSelection = m_strip->selectedRun();
    m_searchSelected.clear();
    m_match = -1;
    emit searchStarted();
  } else if (!searching && m_searching) {
    m_searching = false;
    endSearch();
  }
  updateMatches();
  if (m_searching && m_searchField->hasFocus()) {
    showSearchList();
  } else {
    hideSearchList();
  }
}

void TimelineWidget::endSearch() {
  // Back to the selection and the scroll position from before the search,
  // unless something other than its match was selected since.
  const bool restore = !m_searchSelected.isEmpty() && m_strip->selectedRun() == QStringList{m_searchSelected};
  m_searchSelected.clear();
  m_match = -1;
  if (!restore) {
    qDebug().noquote() << QStringLiteral("Timeline search cleared");
    return;
  }
  if (m_savedSelection.size() > 1) {
    m_strip->selectFeatures(m_savedSelection);
  } else {
    const QString uid = m_savedSelection.value(0);
    m_strip->select(m_strip->indexOf(uid) >= 0 ? uid : QString());
  }
  m_scroll->horizontalScrollBar()->setValue(m_savedScroll);
  followList();
  QStringList names;
  for (const QString& uid : m_strip->selectedRun()) {
    names << m_strip->item(m_strip->indexOf(uid))->feature.name;
  }
  qDebug().noquote() << QStringLiteral("Timeline search cleared: selected %1 again, scrolled to %2")
                            .arg(names.isEmpty() ? QStringLiteral("nothing") : names.join(QStringLiteral(", ")))
                            .arg(m_scroll->horizontalScrollBar()->value());
  emit searchRestored();
}

void TimelineWidget::updateMatches() {
  if (!m_searching) {
    m_matches.clear();
    m_match = -1;
    m_strip->setFound({});
    followList();
    m_loggedSearch.clear();
    updateSearchCount();
    fillSearchList();
    return;
  }
  const QString text = m_searchField->text().trimmed();
  const TimelineQuery query = TimelineQuery::parse(text);
  const QString current = m_match >= 0 && m_match < m_matches.size() ? m_matches[m_match] : QString();
  // Among the features the filter shows (mitcad#98), in timeline order.
  QStringList matches;
  QStringList listed;
  for (int i = 0; i < m_strip->count(); ++i) {
    if (m_strip->filtered(i)) {
      continue;
    }
    const DocumentSnapshot::Feature& feature = m_strip->item(i)->feature;
    TimelineSearchItem item;
    item.name = feature.name;
    item.shownName = feature.shownName(); // mitcad#7050
    item.type = feature.type;
    item.component = m_snapshot.componentName(feature.component);
    item.failed = feature.status == QStringLiteral("error");
    // As the warnings badge counts them; an import note is information
    // (mitcad#1040).
    // An acknowledged one is not (mitcad#1935).
    item.warned = !item.failed && feature.warned();
    item.noted = feature.noted();
    item.suppressed = feature.suppressed;
    item.rolledBack = i >= m_strip->marker();
    if (query.matches(item)) {
      matches << feature.uid;
      listed << QStringLiteral("%1 (%2)").arg(item.name, item.component);
    }
  }
  m_matches = matches;
  m_match = current.isEmpty() ? -1 : static_cast<int>(matches.indexOf(current));
  m_strip->setFound(QSet<QString>(matches.begin(), matches.end()));
  followList(); // the History list's matches (mitcad#2427)
  updateSearchCount();
  fillSearchList();
  constexpr int kLoggedMatches = 30;
  if (listed.size() > kLoggedMatches) {
    listed = listed.mid(0, kLoggedMatches) << QStringLiteral("...");
  }
  const QString found =
      !query.unknown.isEmpty()
          ? QStringLiteral("unknown filter %1").arg(query.unknown.join(QStringLiteral(", ")))
          : matches.isEmpty() ? QStringLiteral("no matches")
                              : QStringLiteral("%1 %2: %3")
                                    .arg(matches.size())
                                    .arg(matches.size() == 1 ? QStringLiteral("match") : QStringLiteral("matches"))
                                    .arg(listed.join(QStringLiteral(", ")));
  const QString logged = QStringLiteral("Timeline search \"%1\": %2").arg(text, found);
  if (logged != m_loggedSearch) {
    m_loggedSearch = logged;
    qDebug().noquote() << logged;
  }
}

void TimelineWidget::updateSearchCount() {
  QString count;
  QString tip;
  if (m_searching) {
    const TimelineQuery query = TimelineQuery::parse(m_searchField->text());
    if (!query.unknown.isEmpty()) {
      count = tr("Unknown: %1").arg(query.unknown.join(QStringLiteral(", ")));
      tip = tr("Statuses: is:failed, is:warning, is:suppressed, is:rolled-back");
    } else if (m_matches.isEmpty()) {
      count = tr("No matches");
    } else if (m_match >= 0) {
      count = tr("%1 of %2").arg(m_match + 1).arg(m_matches.size());
    } else {
      count = m_matches.size() == 1 ? tr("1 match") : tr("%1 matches").arg(m_matches.size());
    }
  }
  m_searchCount->setText(count);
  m_searchCount->setToolTip(tip);
  m_searchPrevious->setEnabled(!m_matches.isEmpty());
  m_searchNext->setEnabled(!m_matches.isEmpty());
  emit searchChanged();
}

void TimelineWidget::stepSearch(int delta) {
  if (m_matches.isEmpty()) {
    return;
  }
  const int count = static_cast<int>(m_matches.size());
  goToMatch(m_match < 0 ? (delta > 0 ? 0 : count - 1) : ((m_match + delta) % count + count) % count);
}

void TimelineWidget::goToMatch(int index) {
  if (index < 0 || index >= m_matches.size()) {
    return;
  }
  m_match = index;
  const QString uid = m_matches[index];
  // Scrolled to and selected, a folded group opened (which finds the
  // matches again, the same one stepped to).
  selectFeature(uid);
  m_searchSelected = uid;
  if (const TimelineStrip::Item* item = m_strip->item(m_strip->indexOf(uid))) {
    const DocumentSnapshot::Feature* feature = &item->feature;
    qDebug().noquote() << QStringLiteral("Timeline search match %1 of %2: %3 (%4)")
                              .arg(m_match + 1)
                              .arg(m_matches.size())
                              .arg(feature->name, m_snapshot.componentName(feature->component));
  }
  updateSearchCount();
  if (m_searchList != nullptr && m_match < m_searchList->topLevelItemCount()) {
    m_searchList->setCurrentItem(m_searchList->topLevelItem(m_match));
    m_searchList->scrollToItem(m_searchList->currentItem());
  }
  emit featuresClicked({uid}); // selected as a click selects it
}

void TimelineWidget::fillSearchList() {
  if (m_searchList == nullptr) {
    return; // made when first shown
  }
  m_searchList->clear();
  for (const QString& uid : std::as_const(m_matches)) {
    const TimelineStrip::Item* item = m_strip->item(m_strip->indexOf(uid));
    if (item == nullptr) {
      continue;
    }
    const DocumentSnapshot::Feature* feature = &item->feature;
    auto* row = new QTreeWidgetItem(m_searchList, {feature->shownName(), m_snapshot.componentName(feature->component)});
    row->setIcon(0, themeIcon(featureIcon(feature->type)));
    const QColor colour = searchResultColor(uid);
    row->setIcon(1, swatchIcon(colour.isValid() ? colour : QColor(Qt::transparent)));
    row->setData(0, Qt::UserRole, uid);
    row->setToolTip(0, searchResultToolTip(uid));
    if (feature->status == QStringLiteral("error")) {
      row->setForeground(0, errorColor(palette()));
    }
  }
  if (m_match >= 0 && m_match < m_searchList->topLevelItemCount()) {
    m_searchList->setCurrentItem(m_searchList->topLevelItem(m_match));
  }
  if (m_matches.isEmpty()) {
    hideSearchList();
  } else if (m_searchList->isVisible()) {
    placeSearchList();
    QTimer::singleShot(0, this, &TimelineWidget::logSearchList);
  }
}

QColor TimelineWidget::searchResultColor(const QString& uid) const {
  const TimelineStrip::Item* item = m_strip->item(m_strip->indexOf(uid));
  const DocumentSnapshot::Feature* feature = item != nullptr ? &item->feature : nullptr;
  // The strip's bands (ComponentColors.hpp): none for the root, none at all
  // while None is chosen in Component colors (mitcad#4122).
  const int index = feature != nullptr ? componentColorIndex(m_snapshot.components, feature->component) : -1;
  return index >= 0 && componentColorsShown() ? componentColor(index, isDarkPalette(palette())) : QColor();
}

QString TimelineWidget::searchResultToolTip(const QString& uid) const {
  const int at = m_strip->indexOf(uid);
  const TimelineStrip::Item* item = m_strip->item(at);
  if (item == nullptr) {
    return QString();
  }
  const DocumentSnapshot::Feature* feature = &item->feature;
  QString state;
  if (feature->warningAcknowledged()) {
    state = acknowledgedWarningText(feature->error); // mitcad#1935
  } else if (feature->status == QStringLiteral("error") || feature->status == QStringLiteral("warning")) {
    state = noticeLevelText(featureStateLevel(featureState(feature->status)), feature->error);
  } else if (feature->suppressed) {
    state = feature->error.isEmpty() ? tr("Suppressed") : tr("Suppressed: %1").arg(feature->error);
  } else if (at >= m_strip->marker()) {
    state = tr("Rolled back");
  }
  return state.isEmpty() ? feature->shownName() : QStringLiteral("%1: %2").arg(feature->shownName(), state);
}

void TimelineWidget::showSearchList() {
  if (m_externalSearch) return;
  // Over the window (the main window, also from a floating card's own
  // window), so that it is not clipped to the timeline's dock or card.
  QWidget* host = GlassCard::hostWindow(this);
  if (m_searchList == nullptr) {
    auto* list = new QTreeWidget(host);
    list->setObjectName(QStringLiteral("timelineSearchResults"));
    panel::setCompactIndentation(list, panel::Indent::Flat);
    list->setColumnCount(2);
    list->setHeaderHidden(true);
    list->setRootIsDecorated(false);
    list->setUniformRowHeights(true);
    list->setFocusPolicy(Qt::NoFocus); // the field keeps the keys
    list->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    list->header()->setStretchLastSection(false);
    list->header()->setSectionResizeMode(0, QHeaderView::Stretch);
    list->header()->setSectionResizeMode(1, QHeaderView::ResizeToContents);
    list->hide();
    connect(list, &QTreeWidget::itemClicked, this, [this](QTreeWidgetItem* row) {
      goToMatch(m_searchList->indexOfTopLevelItem(row));
      // The keys back to the field (from a floating card's own window, the
      // click activated the main window).
      if (!m_searchField->hasFocus()) {
        m_searchField->activateWindow();
        m_searchField->setFocus(Qt::PopupFocusReason);
      }
    });
    connect(list->verticalScrollBar(), &QScrollBar::valueChanged, this,
            [this] { QTimer::singleShot(0, this, &TimelineWidget::logSearchList); });
    m_searchList = list;
    host->installEventFilter(this);
  } else if (m_searchList->parentWidget() != host) {
    m_searchList->setParent(host); // a floated dock went back, or the other way
    host->installEventFilter(this);
  }
  fillSearchList();
  if (m_matches.isEmpty()) {
    hideSearchList();
    return;
  }
  placeSearchList();
  m_searchList->show();
  m_searchList->raise();
  QTimer::singleShot(0, this, &TimelineWidget::logSearchList);
}

void TimelineWidget::hideSearchList() {
  if (m_searchList != nullptr && !m_searchList->isHidden()) {
    m_searchList->hide();
    m_loggedResults.clear();
    qDebug().noquote() << QStringLiteral("Timeline search results hidden");
  }
}

void TimelineWidget::placeSearchList() {
  if (m_searchList == nullptr || m_searchList->topLevelItemCount() == 0) {
    return;
  }
  // Up to eight rows above the field, below it when there is no room.
  QWidget* host = m_searchList->parentWidget();
  const int rows = std::min(m_searchList->topLevelItemCount(), 8);
  const int rowHeight = std::max(m_searchList->sizeHintForRow(0), fontMetrics().height() + 4);
  const int height = rows * rowHeight + 2 * m_searchList->frameWidth() + 2;
  const int width = std::max(m_searchField->width() + 100, 340);
  const QPoint field = GlassCard::mapToHost(m_searchField, QPoint(0, 0));
  QPoint at(field.x(), field.y() - height - 2);
  if (at.y() < 0) {
    at.setY(field.y() + m_searchField->height() + 2);
  }
  at.setX(std::clamp(at.x(), 0, std::max(0, host->width() - width)));
  m_searchList->setGeometry(QRect(at, QSize(width, height)));
}

void TimelineWidget::logSearchList() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (m_searchList == nullptr || !m_searchList->isVisible()) {
    return;
  }
  QStringList lines;
  const QRect shown = m_searchList->viewport()->rect();
  for (int i = 0; i < m_searchList->topLevelItemCount(); ++i) {
    QTreeWidgetItem* row = m_searchList->topLevelItem(i);
    const QRect rect = m_searchList->visualItemRect(row);
    if (!rect.isValid() || !shown.contains(rect.center())) {
      continue;
    }
    const QPoint at = GlassCard::mapToHost(m_searchList->viewport(), rect.center());
    lines << QStringLiteral("Timeline search result %1 (%2) at %3,%4")
                 .arg(row->text(0), row->text(1))
                 .arg(at.x())
                 .arg(at.y());
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_loggedResults) {
    m_loggedResults = logged;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
  }
}

void TimelineWidget::showSearchMenu() {
  showSearchMenu(m_searchField->mapToGlobal(QPoint(0, m_searchField->height())));
}

void TimelineWidget::showSearchMenu(const QPoint& globalPosition) {
  QMenu menu(this);
  QStringList entries;
  const QString text = m_searchField->text();
  const auto add = [&](const QString& label, const QString& token) {
    QAction* action = menu.addAction(label);
    action->setCheckable(true);
    action->setChecked(hasTimelineToken(text, token));
    connect(action, &QAction::triggered, this, [this, token] {
      m_searchField->setText(toggleTimelineToken(m_searchField->text(), token));
      if (!m_externalSearch) m_searchField->setFocus(Qt::PopupFocusReason);
    });
    entries << label;
  };
  add(tr("Failed"), timelineStatusToken(TimelineQuery::Failed));
  add(tr("Warnings"), timelineStatusToken(TimelineQuery::Warning));
  // Import notes are information (mitcad#1040). The states read as the
  // tooltips and the browser name them, in sentence case (mitcad#1675).
  add(tr("Import notes"), timelineStatusToken(TimelineQuery::Info));
  add(tr("Suppressed"), timelineStatusToken(TimelineQuery::Suppressed));
  add(tr("Rolled back"), timelineStatusToken(TimelineQuery::RolledBack));
  menu.addSeparator();
  for (const DocumentSnapshot::Component& component : std::as_const(m_snapshot.components)) {
    add(component.name, timelineComponentToken(component.name));
  }
  qDebug().noquote() << QStringLiteral("Context menu: %1").arg(entries.join(QStringLiteral(" | ")));
  execMenu(&menu, globalPosition);
}

bool TimelineWidget::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_list && event->type() == QEvent::Enter) {
    endHoldForButtons();
  }
  // Read-only while a sketch is edited with its steps above (mitcad#5214).
  if (m_readOnly && readOnlyEvent(watched, event)) {
    return true;
  }
  // The rename editor kept inside the visible timeline as it changes size
  // (mitcad#1742).
  if (event->type() == QEvent::Resize && m_scroll != nullptr && watched == m_scroll->viewport()) {
    placeEditor();
  }
  if (event->type() == QEvent::Wheel && m_scroll != nullptr &&
      (watched == m_scroll->viewport() || watched == m_scroll->horizontalScrollBar())) {
    wheelStrip(static_cast<QWheelEvent*>(event));
    event->accept();
    return true;
  }
  if (watched == m_searchField) {
    switch (event->type()) {
    case QEvent::ShortcutOverride: {
      // The field's own keys, not the window's OK and Cancel (Enter, Esc).
      const int key = static_cast<QKeyEvent*>(event)->key();
      if (key == Qt::Key_Return || key == Qt::Key_Enter || key == Qt::Key_Escape || key == Qt::Key_Up ||
          key == Qt::Key_Down) {
        event->accept();
        return true;
      }
      break;
    }
    case QEvent::KeyPress: {
      const auto* key = static_cast<QKeyEvent*>(event);
      switch (key->key()) {
      case Qt::Key_Return:
      case Qt::Key_Enter:
        stepSearch(key->modifiers().testFlag(Qt::ShiftModifier) ? -1 : 1);
        return true;
      case Qt::Key_Down:
        stepSearch(1);
        return true;
      case Qt::Key_Up:
        stepSearch(-1);
        return true;
      case Qt::Key_Escape:
        closeSearch();
        return true;
      default:
        break;
      }
      break;
    }
    case QEvent::FocusIn:
      if (m_searching) {
        showSearchList();
      }
      break;
    case QEvent::FocusOut: {
      // Not for the field's menu of filters, nor for a click on the list
      // that activated its window (a floating card's field is in a window
      // of its own).
      const Qt::FocusReason reason = static_cast<QFocusEvent*>(event)->reason();
      const bool onList = reason == Qt::ActiveWindowFocusReason && m_searchList != nullptr &&
                          m_searchList->isVisible() && m_searchList->underMouse();
      if (reason != Qt::PopupFocusReason && !onList) {
        hideSearchList();
      }
      break;
    }
    default:
      break;
    }
  } else if (m_searchList != nullptr && watched == m_searchList->parentWidget() &&
             event->type() == QEvent::Resize && m_searchList->isVisible()) {
    placeSearchList();
  }
  return QWidget::eventFilter(watched, event);
}

void TimelineWidget::wheelStrip(QWheelEvent* event) {
  QScrollBar* bar = m_scroll->horizontalScrollBar();
  // The larger of the two deltas, so that a diagonal swipe does not jitter.
  // Down (negative) and a tilt or swipe to the right (negative) both move
  // towards the newer features, to the right.
  const auto larger = [](const QPoint& delta) {
    return std::abs(delta.y()) > std::abs(delta.x()) ? delta.y() : delta.x();
  };
  double pixels = 0;
  if (event->phase() != Qt::NoScrollPhase && !event->pixelDelta().isNull()) {
    // A trackpad's stream of scrolling: its own pixels. (A wheel's pixel
    // delta, where one comes, depends on the driver.)
    pixels = larger(event->pixelDelta());
  } else {
    // A wheel: the bar's single step for each of the wheel's lines a notch
    // (120 eighths of a degree).
    pixels = larger(event->angleDelta()) / 120.0 * QApplication::wheelScrollLines() * bar->singleStep();
  }
  if (pixels * m_wheelRemainder < 0) {
    m_wheelRemainder = 0; // turned the other way
  }
  m_wheelRemainder += pixels;
  // Whole pixels only, the rest kept for the next event; no more than a page.
  const int step = std::clamp(static_cast<int>(m_wheelRemainder), -bar->pageStep(), bar->pageStep());
  m_wheelRemainder -= static_cast<int>(m_wheelRemainder);
  if (step == 0) {
    return;
  }
  const int before = bar->value();
  bar->setValue(before - step); // the bar stops at both ends
  if (bar->value() == before) {
    m_wheelRemainder = 0;
  }
  qDebug().noquote()
      << QStringLiteral("Timeline wheel: scrolled to %1 of %2").arg(bar->value()).arg(bar->maximum());
}

void TimelineWidget::resizeEvent(QResizeEvent* event) {
  QWidget::resizeEvent(event);
  fitFilterScope();
  if (m_searchList != nullptr && m_searchList->isVisible()) {
    placeSearchList();
  }
}

// ---------------------------------------------------------------------------
// A sketch's work steps above the timeline (mitcad#5214)

bool TimelineWidget::itemIsStepsSketch(int i) const {
  const TimelineStrip::Item* item = m_strip->item(i);
  if (item == nullptr || m_strip->isHead(i) || m_strip->isMountHead(i) || item->mountMember) {
    return false;
  }
  return item->feature.isAnySketch() && !item->feature.isSpatialSketch();
}

void TimelineWidget::noteSelection() {
  const QStringList run = m_strip->selectedRun();
  if (run == m_noticedSelection) {
    return;
  }
  m_noticedSelection = run;
  emit selectedFeaturesChanged(run);
}

void TimelineWidget::setEditedFeature(const QString& uid) {
  if (uid == m_editedFeature) {
    return;
  }
  m_editedFeature = uid;
  m_strip->update();
  if (m_presentation == Presentation::List) {
    m_list->updateMarks();
    m_list->viewport()->update();
  }
  const int i = uid.isEmpty() ? -1 : m_strip->indexOf(uid);
  if (i >= 0) {
    // In sight: its cell (or the one standing for it), or its row.
    const QRect cell = m_strip->shownRect(i);
    m_scroll->ensureVisible(cell.center().x(), cell.center().y(), itemSide() * 2, 0);
    if (m_presentation == Presentation::List) {
      m_list->scrollToFeature(uid);
    }
  }
  qDebug().noquote() << QStringLiteral("Timeline edited mark: %1")
                            .arg(i >= 0 ? m_strip->item(i)->feature.name : QStringLiteral("none"));
}

void TimelineWidget::setReadOnly(bool readOnly) {
  if (readOnly == m_readOnly) {
    return;
  }
  m_readOnly = readOnly;
  if (readOnly) {
    // Ahead of the strip's and the list's own handling (a filter installed
    // again is moved to the front, not added twice).
    m_strip->installEventFilter(this);
    m_list->installEventFilter(this);
    m_list->viewport()->installEventFilter(this);
    // No rename editor or slow click waits on, no search list over it.
    cancelSlowRename();
    cancelEditing();
    m_list->cancelRename();
  }
  // The playback buttons move the marker.
  for (const auto& button : std::as_const(m_buttons)) {
    button.second->setEnabled(!readOnly);
  }
  qDebug().noquote() << QStringLiteral("Timeline read-only: %1")
                            .arg(readOnly ? QStringLiteral("on") : QStringLiteral("off"));
}

bool TimelineWidget::readOnlyEvent(QObject* watched, QEvent* event) {
  const bool ours = watched == m_strip || watched == m_list || watched == m_list->viewport();
  if (!ours) {
    return false;
  }
  switch (event->type()) {
  case QEvent::MouseButtonPress:
  case QEvent::MouseButtonDblClick:
    qDebug().noquote() << QStringLiteral("Timeline read-only: click not taken");
    return true;
  case QEvent::MouseButtonRelease:
  case QEvent::ContextMenu:
  case QEvent::KeyPress:
  case QEvent::DragEnter:
  case QEvent::Drop:
    return true;
  case QEvent::MouseMove:
    // A move with a button held (a drag) moves nothing; the hover's plain
    // move goes on.
    return static_cast<QMouseEvent*>(event)->buttons() != Qt::NoButton;
  default:
    return false;
  }
}

void TimelineWidget::restOnSketch(const QString& uid) {
  if (uid == m_sketchRestUid) {
    return;
  }
  m_sketchRestUid = uid;
  if (m_sketchRest == nullptr) {
    m_sketchRest = new QTimer(this);
    m_sketchRest->setSingleShot(true);
    TestSync::watch(m_sketchRest); // UI tests wait for the card to come
    connect(m_sketchRest, &QTimer::timeout, this, [this] {
      const QRect anchor = featureAnchor(m_sketchRestUid);
      if (!m_sketchRestUid.isEmpty() && !anchor.isEmpty()) {
        emit sketchStepsRequested(m_sketchRestUid, anchor);
      }
    });
  }
  m_sketchRest->stop();
  // Only while the steps show above the timeline: no wait otherwise.
  if (!uid.isEmpty() && sketchStepsPlace() == SketchStepsPlace::Above) {
    const int wait = style()->styleHint(QStyle::SH_ToolTip_WakeUpDelay, nullptr, this);
    m_sketchRest->start(wait > 0 ? wait : 700);
  }
}

QRect TimelineWidget::featureAnchor(const QString& uid) const {
  const int i = uid.isEmpty() ? -1 : m_strip->indexOf(uid);
  if (i < 0) {
    return QRect();
  }
  if (m_presentation == Presentation::List) {
    const QRect row = m_list->featureRect(uid);
    return row.isEmpty() ? QRect() : QRect(m_list->viewport()->mapToGlobal(row.topLeft()), row.size());
  }
  // The cell standing for it, as much of it as the strip shows.
  const QRect cell = m_strip->shownRect(i);
  const QRect sight(m_strip->mapFrom(m_scroll->viewport(), QPoint(0, 0)), m_scroll->viewport()->size());
  const QRect shown = cell.intersected(sight);
  return shown.isEmpty() ? QRect() : QRect(m_strip->mapToGlobal(shown.topLeft()), shown.size());
}

} // namespace mitcad
