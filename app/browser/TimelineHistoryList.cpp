// SPDX-License-Identifier: MIT
// The timeline's History list (mitcad#2427, TimelineHistoryList.hpp): the
// strip's items as rows painted as the Browser's, the marker a bar between
// them; every gesture goes to TimelineWidget and its strip.
#include "TimelineHistoryList.hpp"

#include <algorithm>
#include <climits>
#include <cstdlib>
#include <functional>
#include <utility>

#include <QBrush>
#include <QColor>
#include <QContextMenuEvent>
#include <QEvent>
#include <QFocusEvent>
#include <QFont>
#include <QHash>
#include <QHelpEvent>
#include <QIcon>
#include <QItemSelectionModel>
#include <QKeyEvent>
#include <QKeySequence>
#include <QMouseEvent>
#include <QPainter>
#include <QPalette>
#include <QPen>
#include <QPersistentModelIndex>
#include <QScrollBar>
#include <QSet>
#include <QSignalBlocker>
#include <QStyledItemDelegate>
#include <QToolTip>
#include <QTreeWidgetItemIterator>
#include <QVariant>
#include <QtLogging>

#include "BrowserPreferences.hpp"
#include "BrowserRows.hpp"
#include "ComponentColors.hpp"
#include "DocumentSnapshot.hpp"
#include "FeatureStatus.hpp"
#include "MountRows.hpp"
#include "TimelineWidget.hpp"
#include "../framework/ChromeStyle.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Icons.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "../framework/WindowStyle.hpp"

namespace mitcad {
namespace {

// The rows' own data, above the Browser's roles (BrowserRows.hpp): what
// the row is, the items it stands for (first and last, by index) and its
// feature's uid (a group's first feature's).
constexpr int kKindRole = Qt::UserRole + 40;
constexpr int kFirstRole = Qt::UserRole + 41;
constexpr int kLastRole = Qt::UserRole + 42;
constexpr int kUidRole = Qt::UserRole + 43;
// The mounts an operation made (mitcad#7328): the operation's key on its
// row, folded or open; the mounted component on a mount's row under it and
// on its items', whose place among them is the last.
constexpr int kMountSetRole = Qt::UserRole + 44;
constexpr int kMountRole = Qt::UserRole + 45;
constexpr int kMountItemRole = Qt::UserRole + 46;

// A press this many pixels above or below the marker's bar takes it.
constexpr int kMarkerReach = 4;
constexpr int kDragPixels = 6;
// The most rows the "History list:" line names.
constexpr int kLoggedRows = 80;

// Delete deletes; on macOS the delete key of the keyboard (Backspace) too.
bool isDeleteKey(int key) {
#ifdef Q_OS_MACOS
  return key == Qt::Key_Delete || key == Qt::Key_Backspace;
#else
  return key == Qt::Key_Delete;
#endif
}

// A row's name as it is stored, for a rename and the logs: the row's text,
// but a mount frame's joint origin, which shows the frame's name in words
// (mitcad#7050).
QString storedName(const QTreeWidgetItem* row) {
  const QVariant stored = row->data(0, browserRows::kEditNameRole);
  return stored.isValid() ? stored.toString() : row->text(0);
}

// A level's name colour, as the Browser's rows have it.
ColorRole levelTextRole(NoticeLevel level) {
  switch (level) {
  case NoticeLevel::Error:
    return ColorRole::ErrorText;
  case NoticeLevel::Warning:
    return ColorRole::WarningText;
  case NoticeLevel::Success:
    return ColorRole::SuccessText;
  default:
    return ColorRole::InfoText;
  }
}

} // namespace

TimelineHistoryList::TimelineHistoryList(TimelineWidget& owner) : QTreeWidget(&owner), m_owner(owner) {
  setObjectName(QStringLiteral("timelineHistoryList"));
  setAccessibleName(tr("History list"));
  setColumnCount(1);
  setHeaderHidden(true);
  panel::setCompactIndentation(this, panel::Indent::Tree);
  setRootIsDecorated(true);
  setUniformRowHeights(true);
  setExpandsOnDoubleClick(false);
  setSelectionMode(QAbstractItemView::ExtendedSelection);
  setEditTriggers(QAbstractItemView::NoEditTriggers);
  setDragEnabled(false);
  setIconSize(uiIconSize(18, 18)); // the Browser's
  setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  setTextElideMode(Qt::ElideRight);
  setMouseTracking(true);
  viewport()->setMouseTracking(true);
  // Only a click gives it the keyboard, as the Browser's tree.
  setFocusPolicy(Qt::ClickFocus);
  if (chromeStyle() == ChromeStyle::Floating) {
    // On a card: its material shows through, the rows as the Browser's.
    setFrameShape(QFrame::NoFrame);
    setAttribute(Qt::WA_MacShowFocusRect, false);
    QPalette colours = palette();
    for (const QPalette::ColorRole role : {QPalette::Base, QPalette::AlternateBase, QPalette::Highlight}) {
      colours.setColor(role, Qt::transparent);
    }
    setPalette(colours);
    viewport()->setAutoFillBackground(false);
  } else {
    stylePanelTree(this);
  }
  m_delegate = browserRows::installDelegate(this);
  // The light bulb where the Browser's is (mitcad#2223).
  browserRows::setEyeRight(m_delegate, browserEyePlace() == BrowserControlPlace::Right);
  connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::controlPlacesChanged, this, [this] {
    browserRows::setEyeRight(m_delegate, browserEyePlace() == BrowserControlPlace::Right);
    scheduleDelayedItemsLayout();
    viewport()->update();
    TestSync::singleShot(0, &m_owner, [owner = &m_owner] { owner->logLayout(); });
  });
  // The rows' height as Preferences › Display › History list row spacing
  // has it (mitcad#4121), every window's list at once on a change.
  m_spacing = historyRowSpacing();
  browserRows::setSpacing(m_delegate, m_spacing);
  connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::historyRowSpacingChanged, this,
          [this] { setRowSpacing(historyRowSpacing()); });
  // A name typed into a row's editor: the feature renamed as the strip's
  // editor does (after the edit has ended: the rows are made again).
  connect(this, &QTreeWidget::itemChanged, this, [this](QTreeWidgetItem* row, int column) {
    if (m_building || column != 0 || kindOf(row) != Kind::Feature) {
      return;
    }
    const QString uid = uidOf(row);
    const int i = firstOf(row);
    m_renaming.clear();
    if (i < 0 || i >= m_owner.itemCount() || m_owner.itemFeature(i).uid != uid) {
      return;
    }
    const QString before = m_owner.itemFeature(i).name;
    // A mount frame's origin shows the frame in words and is renamed by
    // its stored name, which the editor gives back in this role
    // (mitcad#7050).
    const bool inRole = row->data(0, browserRows::kEditNameRole).isValid();
    const QString name = storedName(row).trimmed();
    if (name.isEmpty() || name == before) {
      const QSignalBlocker blocker(this);
      if (inRole) {
        row->setData(0, browserRows::kEditNameRole, before);
      } else {
        row->setText(0, before);
      }
      return;
    }
    TestSync::singleShot(0, &m_owner, [owner = &m_owner, uid, name] { emit owner->renamed(uid, name); });
  });
  // The places logged again when the rows scroll.
  const auto logLater = [this] { TestSync::singleShot(0, &m_owner, [owner = &m_owner] { owner->logLayout(); }); };
  connect(verticalScrollBar(), &QScrollBar::valueChanged, this, logLater);
  connect(verticalScrollBar(), &QScrollBar::rangeChanged, this, logLater);
}

// ---------------------------------------------------------------------------
// The rows

TimelineHistoryList::Kind TimelineHistoryList::kindOf(const QTreeWidgetItem* row) const {
  return row != nullptr ? static_cast<Kind>(row->data(0, kKindRole).toInt()) : Kind::Run;
}

int TimelineHistoryList::firstOf(const QTreeWidgetItem* row) const {
  return row != nullptr ? row->data(0, kFirstRole).toInt() : -1;
}

int TimelineHistoryList::lastOf(const QTreeWidgetItem* row) const {
  return row != nullptr ? row->data(0, kLastRole).toInt() : -1;
}

QString TimelineHistoryList::uidOf(const QTreeWidgetItem* row) const {
  return row != nullptr ? row->data(0, kUidRole).toString() : QString();
}

bool TimelineHistoryList::foldsMounts(const QTreeWidgetItem* row) {
  return row != nullptr && row->childIndicatorPolicy() == QTreeWidgetItem::ShowIndicator;
}

QString TimelineHistoryList::mountOf(const QTreeWidgetItem* row) const {
  return row != nullptr ? row->data(0, kMountRole).toString() : QString();
}

int TimelineHistoryList::mountItemOf(const QTreeWidgetItem* row) const {
  return row != nullptr ? row->data(0, kMountItemRole).toInt() : -1;
}

bool TimelineHistoryList::isShownRow(const QTreeWidgetItem* row) {
  for (const QTreeWidgetItem* above = row->parent(); above != nullptr; above = above->parent()) {
    if (!above->isExpanded()) {
      return false;
    }
  }
  return true;
}

QTreeWidgetItem* TimelineHistoryList::standingRow(QTreeWidgetItem* row) {
  QTreeWidgetItem* shown = row;
  for (QTreeWidgetItem* above = row->parent(); above != nullptr; above = above->parent()) {
    if (!above->isExpanded()) {
      shown = above;
    }
  }
  return shown;
}

void TimelineHistoryList::addMountItems(QTreeWidgetItem* row, const QString& component) {
  const DocumentSnapshot& snapshot = m_owner.snapshot();
  const QVector<MountItem> items = mountItems(snapshot, mountOfComponent(snapshot, component), true);
  for (int k = 0; k < items.size(); ++k) {
    const MountItem& item = items[k];
    auto* child = new QTreeWidgetItem(row);
    child->setText(0, item.text);
    if (item.logText() != item.text) {
      child->setData(0, browserRows::kEditNameRole, item.logText()); // storedName()
    }
    child->setData(0, kKindRole, static_cast<int>(Kind::MountItem));
    child->setData(0, kFirstRole, firstOf(row));
    child->setData(0, kLastRole, lastOf(row));
    child->setData(0, kMountRole, component);
    child->setData(0, kMountItemRole, k);
    child->setFlags(Qt::ItemIsEnabled);
    QIcon icon = themeIcon(item.icon);
    // Its feature's state, as a feature's row has it.
    if (const DocumentSnapshot::Feature* feature = snapshot.feature(item.uid); feature != nullptr) {
      FeatureState state = featureState(feature->shownStatus());
      if (!feature->staleMount.isEmpty()) {
        state = std::max(state, FeatureState::Warning); // its mount out of date (mitcad#4374)
      }
      if (state != FeatureState::Ok) {
        const NoticeLevel level = featureStateLevel(state);
        icon = browserRows::levelIcon(icon, level);
        child->setData(0, browserRows::kTextRole, static_cast<int>(levelTextRole(level)));
      } else if (feature->suppressed || feature->index >= snapshot.marker) {
        child->setData(0, browserRows::kTextRole, static_cast<int>(ColorRole::TextHidden));
      }
    }
    child->setIcon(0, icon);
    if (item.colour >= 0 && componentColorsShown()) {
      child->setData(0, browserRows::kComponentColorRole,
                     QVariant::fromValue(componentColor(item.colour, isDarkPalette(palette()))));
    }
  }
}

void TimelineHistoryList::rebuild() {
  if (state() == QAbstractItemView::EditingState) {
    cancelRename();
  }
  // A feature pressed or dragged while the items changed (an agent's
  // command, an undo): its press and drop indices would name other items
  // now, and the release would move the wrong feature or to the wrong place;
  // the gesture ends and the release moves nothing (mitcad#2527). The
  // marker's drag goes on: it changes the items' state, not their order.
  if (m_press >= 0 && itemOrder() != m_pressOrder) {
    qDebug().noquote() << "History drag ended: the timeline changed";
    endItemGesture();
  }
  const QSignalBlocker blocker(this);
  m_building = true;
  const int scrolled = verticalScrollBar()->value();
  m_hover = nullptr;
  clear();
  const int count = m_owner.itemCount();
  const int marker = m_owner.markerPosition();
  const DocumentSnapshot& snapshot = m_owner.snapshot();
  const QHash<QString, QStringList> bodies = snapshot.bodiesByFeature();
  const QVector<TimelineWidget::GroupRange> groups = m_owner.groupRanges();
  QHash<int, int> starts; // a group's first item: the group
  for (int g = 0; g < groups.size(); ++g) {
    starts.insert(groups[g].first, g);
  }
  m_topRow.assign(static_cast<std::size_t>(count) + 1, nullptr);
  m_featureRows.assign(static_cast<std::size_t>(count), nullptr);
  // The items a Build mount's row stands for (mitcad#4578), hidden: the
  // boundary before each is at the next row shown.
  std::vector<int> pendingHidden;
  const auto topRow = [this, &pendingHidden](int i, QTreeWidgetItem* row) {
    if (m_topRow[static_cast<std::size_t>(i)] == nullptr) {
      m_topRow[static_cast<std::size_t>(i)] = row;
    }
    for (const int hidden : pendingHidden) {
      if (m_topRow[static_cast<std::size_t>(hidden)] == nullptr) {
        m_topRow[static_cast<std::size_t>(hidden)] = row;
      }
    }
    pendingHidden.clear();
  };
  // A feature's row: its icon and name, its state's colour and badge as
  // the Browser's rows have them, its fx badge, its component's bar and
  // its light bulb.
  const auto featureRow = [&](QTreeWidgetItem* parent, int i) {
    const DocumentSnapshot::Feature& feature = m_owner.itemFeature(i);
    auto* row = parent != nullptr ? new QTreeWidgetItem(parent) : new QTreeWidgetItem(this);
    row->setText(0, feature.shownName());
    if (row->text(0) != feature.name) {
      row->setData(0, browserRows::kEditNameRole, feature.name); // storedName()
    }
    row->setData(0, kKindRole, static_cast<int>(Kind::Feature));
    row->setData(0, kFirstRole, i);
    row->setData(0, kLastRole, i);
    row->setData(0, kUidRole, feature.uid);
    // An entry of a made or copied component (mitcad#6671) is not renamed.
    row->setFlags(feature.isEntry() ? Qt::ItemIsEnabled | Qt::ItemIsSelectable
                                    : Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsEditable);
    QIcon icon = themeIcon(featureIcon(feature.type));
    // An acknowledged warning is shown as ok (mitcad#1935).
    const FeatureState state = featureState(feature.shownStatus());
    const bool off = feature.suppressed || i >= marker;
    if (state != FeatureState::Ok) {
      const NoticeLevel level = featureStateLevel(state);
      icon = browserRows::levelIcon(icon, level);
      row->setData(0, browserRows::kTextRole, static_cast<int>(levelTextRole(level)));
    } else if (off) {
      // Rolled back or suppressed: the hidden rows' grey.
      row->setData(0, browserRows::kTextRole, static_cast<int>(ColorRole::TextHidden));
    }
    row->setIcon(0, icon);
    if (feature.suppressed) {
      QFont font = row->font(0);
      font.setStrikeOut(true); // as the strip's line across its cell
      row->setFont(0, font);
    }
    // Suppressed when a condition holds (mitcad#809): the fx badge.
    if (!feature.suppressedWhen.isEmpty()) {
      row->setData(0, browserRows::kBindingsRole, 1);
    }
    // No bar while None is chosen in Component colors (mitcad#4122).
    if (const int colour = m_owner.itemColour(i); colour >= 0 && componentColorsShown()) {
      row->setData(0, browserRows::kComponentColorRole,
                   QVariant::fromValue(componentColor(colour, isDarkPalette(palette()))));
    }
    setEye(row, i, bodies);
    m_featureRows[static_cast<std::size_t>(i)] = row;
    topRow(i, row);
    return row;
  };
  std::vector<std::pair<QTreeWidgetItem*, bool>> opened; // the group rows: open or folded
  QTreeWidgetItem* group = nullptr;
  int groupLast = -1;
  QTreeWidgetItem* run = nullptr; // the row of the filter's run being filled
  int runCount = 0;
  // The mounts of operations (mitcad#7328): the open ones' rows by key, and
  // the names of their mounted components' rows, read once.
  QHash<QString, TimelineWidget::MountSetRow> sets;
  for (const TimelineWidget::MountSetRow& set : m_owner.mountSetRows()) {
    sets.insert(set.key, set);
  }
  QHash<QString, QTreeWidgetItem*> setRows;
  const QHash<QString, QString> occurrences = sets.isEmpty() ? QHash<QString, QString>() : firstOccurrenceNames(snapshot);
  for (int i = 0; i < count; ++i) {
    if (group != nullptr && i > groupLast) {
      group = nullptr;
      run = nullptr;
    }
    if (const auto start = starts.constFind(i); start != starts.cend()) {
      // A group's folder row, its features under it.
      const TimelineWidget::GroupRange& range = groups[*start];
      group = new QTreeWidgetItem(this);
      group->setText(0, range.name);
      group->setIcon(0, themeIcon(QStringLiteral("folder")));
      group->setData(0, kKindRole, static_cast<int>(Kind::Group));
      group->setData(0, kFirstRole, range.first);
      group->setData(0, kLastRole, range.last);
      group->setData(0, kUidRole, m_owner.itemFeature(range.first).uid);
      group->setFlags(Qt::ItemIsEnabled);
      // Folded: the worst state of its features, grey when none is built,
      // as the strip's folded cell.
      if (range.collapsed) {
        FeatureState worst = FeatureState::Ok;
        bool off = true;
        for (int k = range.first; k <= range.last; ++k) {
          const DocumentSnapshot::Feature& member = m_owner.itemFeature(k);
          worst = std::max(worst, featureState(member.shownStatus()));
          off = off && (member.suppressed || k >= marker);
        }
        if (worst != FeatureState::Ok) {
          const NoticeLevel level = featureStateLevel(worst);
          group->setIcon(0, browserRows::levelIcon(group->icon(0), level));
          group->setData(0, browserRows::kTextRole, static_cast<int>(levelTextRole(level)));
        } else if (off) {
          group->setData(0, browserRows::kTextRole, static_cast<int>(ColorRole::TextHidden));
        }
      }
      opened.emplace_back(group, !range.collapsed);
      groupLast = range.last;
      topRow(i, group);
      run = nullptr;
    }
    if (m_owner.itemFiltered(i)) {
      // A run of features the filter hides (mitcad#98): one grey row.
      if (run == nullptr) {
        run = group != nullptr ? new QTreeWidgetItem(group) : new QTreeWidgetItem(this);
        run->setData(0, kKindRole, static_cast<int>(Kind::Run));
        run->setData(0, kFirstRole, i);
        run->setIcon(0, themeIcon(QStringLiteral("filter")));
        run->setData(0, browserRows::kTextRole, static_cast<int>(ColorRole::TextHidden));
        run->setFlags(Qt::ItemIsEnabled);
        run->setToolTip(0, tr("Features of components the timeline's filter does not show"));
        runCount = 0;
      }
      runCount += m_owner.itemIsEntry(i) ? 0 : 1;
      run->setData(0, kLastRole, i);
      run->setText(0, runCount == 0 ? tr("Hidden by the filter")
                                    : tr("%n feature(s) hidden by the filter", nullptr, runCount));
      topRow(i, run);
      continue;
    }
    run = nullptr;
    // A Build mount (mitcad#4578): one row, at its joint, for everything
    // it made; the features it stands for have none.
    if (m_owner.itemIsMountMember(i)) {
      pendingHidden.push_back(i);
      continue;
    }
    const QString setKey = m_owner.itemMountSet(i);
    const TimelineWidget::MountSetRow set = sets.value(setKey);
    if (set.open && !setRows.contains(setKey)) {
      // The mounts of one operation shown each (mitcad#7328): its row, their
      // rows under it.
      auto* top = group != nullptr ? new QTreeWidgetItem(group) : new QTreeWidgetItem(this);
      top->setText(0, set.text);
      top->setIcon(0, themeIcon(QStringLiteral("build-mount")));
      top->setData(0, browserRows::kEditNameRole, QStringLiteral("Mount %1").arg(set.logName)); // storedName()
      top->setData(0, kKindRole, static_cast<int>(Kind::MountSet));
      top->setData(0, kFirstRole, set.head);
      top->setData(0, kLastRole, set.last);
      top->setData(0, kMountSetRole, setKey);
      top->setFlags(Qt::ItemIsEnabled);
      top->setChildIndicatorPolicy(QTreeWidgetItem::ShowIndicator);
      setRows.insert(setKey, top);
      opened.emplace_back(top, true);
      topRow(i, top);
    }
    QTreeWidgetItem* row = featureRow(set.open ? setRows.value(setKey) : group, i);
    if (m_owner.itemIsMountHead(i)) {
      row->setText(0, m_owner.itemMountLabel(i));
      if (set.open) {
        // A mounted component's row, by its occurrence; its items under it
        // once it is opened.
        const QString component = m_owner.itemMountComponent(i);
        row->setText(0, occurrences.value(component, m_owner.itemMountLogName(i)));
        row->setData(0, browserRows::kEditNameRole, QVariant());
        row->setData(0, kMountRole, component);
        row->setChildIndicatorPolicy(QTreeWidgetItem::ShowIndicator);
        const bool open = m_owner.openMounts().contains(component);
        if (open) {
          addMountItems(row, component);
        }
        opened.emplace_back(row, open);
      } else if (!setKey.isEmpty()) {
        row->setData(0, browserRows::kEditNameRole, QStringLiteral("Mount %1").arg(set.logName));
        row->setData(0, kMountSetRole, setKey);
        row->setChildIndicatorPolicy(QTreeWidgetItem::ShowIndicator);
        // The marker between its mounts.
        if (const int after = m_owner.itemMountsAfterMarker(i); after > 0) {
          //: %1 the cell's name ("Mount Bracket × 5"), %n how many of its mounts are after the timeline marker.
          row->setText(0, tr("%1 (%n rolled back)", nullptr, after).arg(row->text(0)));
        }
      }
      row->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable); // no rename: the mount's name is its component's
      row->setData(0, browserRows::kBindingsRole, QVariant());
      // The worst state of what it made, grey when none is built, as the
      // strip's cell.
      FeatureState worst = FeatureState::Ok;
      bool off = true;
      for (const int k : m_owner.itemCellMembers(i)) {
        const DocumentSnapshot::Feature& member = m_owner.itemFeature(k);
        worst = std::max(worst, featureState(member.shownStatus()));
        // Its points and holes out of date (mitcad#4374): a warning, as the
        // strip's cell marks it.
        if (!member.staleMount.isEmpty()) {
          worst = std::max(worst, FeatureState::Warning);
        }
        off = off && (member.suppressed || k >= marker);
      }
      QIcon icon = themeIcon(QStringLiteral("build-mount"));
      row->setData(0, browserRows::kTextRole, QVariant());
      if (worst != FeatureState::Ok) {
        const NoticeLevel level = featureStateLevel(worst);
        icon = browserRows::levelIcon(icon, level);
        row->setData(0, browserRows::kTextRole, static_cast<int>(levelTextRole(level)));
      } else if (off) {
        row->setData(0, browserRows::kTextRole, static_cast<int>(ColorRole::TextHidden));
      }
      row->setIcon(0, icon);
      QFont font = row->font(0);
      font.setStrikeOut(false);
      row->setFont(0, font);
    }
  }
  for (const auto& [row, open] : opened) {
    row->setExpanded(open);
  }
  doItemsLayout();
  verticalScrollBar()->setValue(scrolled);
  m_building = false;
  updateMarks();
  logRows();
  emit m_owner.listHeightChanged();
}

void TimelineHistoryList::setEye(QTreeWidgetItem* row, int i, const QHash<QString, QStringList>& bodies) const {
  // The light bulb of what it shows at the marker: a sketch's or a
  // construction feature's own, or the bodies it made or last changed. A
  // Build mount's row (mitcad#4578) has none.
  const DocumentSnapshot::Feature& feature = m_owner.itemFeature(i);
  const DocumentSnapshot& snapshot = m_owner.snapshot();
  QVariant eye;
  QVariant tip;
  if (!feature.suppressed && i < m_owner.markerPosition() && feature.isActive() && !m_owner.itemIsMountHead(i)) {
    if (feature.isAnySketch() || feature.isConstruction()) {
      eye = snapshot.isShown(feature.uid);
    } else if (const auto made = bodies.constFind(feature.uid); made != bodies.cend()) {
      bool shown = false;
      for (const QString& uid : *made) {
        const auto body = snapshot.bodies.constFind(uid);
        shown = shown || (body != snapshot.bodies.cend() && body->visible);
      }
      const int n = static_cast<int>(made->size());
      eye = shown;
      tip = shown ? tr("Hide its bodies (%n)", nullptr, n) : tr("Show its bodies (%n)", nullptr, n);
    }
  }
  if (row->data(0, browserRows::kEyeRole) != eye) {
    row->setData(0, browserRows::kEyeRole, eye);
  }
  if (row->data(0, browserRows::kEyeTipRole) != tip) {
    row->setData(0, browserRows::kEyeTipRole, tip);
  }
}

void TimelineHistoryList::updateEyes() {
  {
    const QSignalBlocker blocker(this); // not a rename
    const QHash<QString, QStringList> bodies = m_owner.snapshot().bodiesByFeature();
    for (int i = 0; i < static_cast<int>(m_featureRows.size()); ++i) {
      if (QTreeWidgetItem* row = m_featureRows[static_cast<std::size_t>(i)]) {
        setEye(row, i, bodies);
      }
    }
  }
  logRows();
}

void TimelineHistoryList::updateMarks() {
  if (m_building) {
    return;
  }
  const QStringList selected = m_owner.selectedFeatures();
  const QSet<QString> chosen(selected.cbegin(), selected.cend());
  const QString entry = m_owner.selectedEntry(); // mitcad#6671
  QColor found = themeColor(ColorRole::SearchMatch, palette());
  found.setAlphaF(0.22f);
  QStringList names;
  {
    const QSignalBlocker blocker(this);
    const auto mark = [&found](QTreeWidgetItem* row, bool marked, bool matched) {
      row->setData(0, browserRows::kOwnerMarkRole, marked ? QVariant(true) : QVariant());
      row->setData(0, Qt::BackgroundRole, matched ? QVariant(QBrush(found)) : QVariant());
    };
    for (QTreeWidgetItem* row : m_featureRows) {
      if (row == nullptr) {
        continue;
      }
      const QString uid = uidOf(row);
      bool on = chosen.contains(uid) || (!uid.isEmpty() && uid == entry);
      // The sketch sketch mode edits, selected as its mark (mitcad#5214);
      // not logged as selected.
      bool edited = !uid.isEmpty() && uid == m_owner.editedFeature();
      bool marked = m_owner.itemMarked(uid);
      bool matched = m_owner.itemFound(uid);
      // The mounts of an operation, and each of them: when one of what they
      // made is, as the strip's cell (mitcad#7328).
      if (foldsMounts(row)) {
        for (const int k : m_owner.itemCellMembers(firstOf(row))) {
          const QString& member = m_owner.itemFeature(k).uid;
          on = on || chosen.contains(member);
          edited = edited || member == m_owner.editedFeature();
          marked = marked || m_owner.itemMarked(member);
          matched = matched || m_owner.itemFound(member);
        }
      }
      if (row->isSelected() != (on || edited)) {
        row->setSelected(on || edited);
      }
      if (on) {
        names << storedName(row);
      }
      mark(row, marked, matched);
    }
    // A folded group's row: its features' marks and matches.
    for (int t = 0; t < topLevelItemCount(); ++t) {
      QTreeWidgetItem* row = topLevelItem(t);
      if (kindOf(row) != Kind::Group) {
        continue;
      }
      bool marked = false;
      bool matched = false;
      for (int k = firstOf(row); k <= lastOf(row) && !row->isExpanded(); ++k) {
        const QString& uid = m_owner.itemFeature(k).uid;
        marked = marked || (!m_owner.itemFiltered(k) && m_owner.itemMarked(uid));
        matched = matched || (!m_owner.itemFiltered(k) && m_owner.itemFound(uid));
      }
      mark(row, marked, matched);
    }
  }
  const QString logged = QStringLiteral("History selected: %1")
                             .arg(names.isEmpty() ? QStringLiteral("nothing") : names.join(QStringLiteral(", ")));
  if (logged != m_loggedSelection) {
    m_loggedSelection = logged;
    qDebug().noquote() << logged;
  }
  viewport()->update();
}

QTreeWidgetItem* TimelineHistoryList::rowOf(const QString& uid) const {
  QTreeWidgetItem* cell = nullptr; // a mount's or an operation's, that stands for it
  for (QTreeWidgetItem* row : m_featureRows) {
    if (row == nullptr) {
      continue;
    }
    if (uidOf(row) == uid) {
      return row;
    }
    if (cell == nullptr && m_owner.itemIsMountHead(firstOf(row))) {
      const QVector<int> members = m_owner.itemCellMembers(firstOf(row));
      if (std::any_of(members.begin(), members.end(),
                      [this, &uid](int k) { return m_owner.itemFeature(k).uid == uid; })) {
        cell = row;
      }
    }
  }
  return cell;
}

void TimelineHistoryList::scrollToFeature(const QString& uid) {
  if (QTreeWidgetItem* row = rowOf(uid); row != nullptr) {
    scrollToItem(standingRow(row), QAbstractItemView::EnsureVisible);
  }
}

QRect TimelineHistoryList::featureRect(const QString& uid) const {
  QTreeWidgetItem* row = rowOf(uid);
  return row != nullptr ? visualItemRect(standingRow(row)).intersected(viewport()->rect()) : QRect();
}

void TimelineHistoryList::showMarked() {
  QTreeWidgetItem* last = nullptr;
  const QRect shown = viewport()->rect();
  for (QTreeWidgetItemIterator it(this); *it != nullptr; ++it) {
    QTreeWidgetItem* row = *it;
    if (!row->data(0, browserRows::kOwnerMarkRole).toBool() || !isShownRow(row)) {
      continue;
    }
    if (shown.contains(visualItemRect(row).center())) {
      return; // one is in sight
    }
    last = row;
  }
  if (last != nullptr) {
    scrollToItem(last, QAbstractItemView::EnsureVisible);
  }
}

void TimelineHistoryList::showMarker(const QString& cause, const QString& after) {
  // The row that shows item i: its own, else the filter's run's (or the
  // group's, when the run starts the group), its folded group's in place of
  // either.
  const auto shownRow = [this](int i) -> QTreeWidgetItem* {
    if (i < 0 || i >= static_cast<int>(m_featureRows.size())) {
      return nullptr;
    }
    QTreeWidgetItem* row = m_featureRows[static_cast<std::size_t>(i)];
    if (row == nullptr) {
      row = m_topRow[static_cast<std::size_t>(i)];
    }
    return row != nullptr ? standingRow(row) : nullptr;
  };
  const int marker = m_owner.markerPosition();
  if (QTreeWidgetItem* next = shownRow(marker); next != nullptr) {
    scrollToItem(next, QAbstractItemView::EnsureVisible);
  }
  if (QTreeWidgetItem* newest = shownRow(marker - 1); newest != nullptr) {
    scrollToItem(newest, QAbstractItemView::EnsureVisible);
  }
  const QScrollBar* bar = verticalScrollBar();
  qDebug().noquote() << QStringLiteral("History follow (%1): marker after %2, scrolled to %3 of %4")
                            .arg(cause, after)
                            .arg(bar->value())
                            .arg(bar->maximum());
}

void TimelineHistoryList::startRename(const QString& uid) {
  for (QTreeWidgetItem* row : m_featureRows) {
    if (row == nullptr || uidOf(row) != uid) {
      continue;
    }
    if (!isShownRow(row)) {
      return;
    }
    m_renaming = uid;
    setFocus(Qt::OtherFocusReason);
    setCurrentItem(row, 0, QItemSelectionModel::NoUpdate);
    scrollToItem(row);
    editItem(row, 0);
    qDebug().noquote() << QStringLiteral("Renaming %1 in the History list").arg(storedName(row));
    return;
  }
}

bool TimelineHistoryList::cancelRename() {
  if (state() != QAbstractItemView::EditingState) {
    return false;
  }
  if (QWidget* editor = indexWidget(currentIndex())) {
    closeEditor(editor, QAbstractItemDelegate::RevertModelCache);
  }
  m_renaming.clear();
  return true;
}

int TimelineHistoryList::contentHeight() const {
  int rows = 0;
  const std::function<void(const QTreeWidgetItem*)> count = [&rows, &count](const QTreeWidgetItem* row) {
    ++rows;
    for (int c = 0; c < row->childCount() && row->isExpanded(); ++c) {
      count(row->child(c));
    }
  };
  for (int t = 0; t < topLevelItemCount(); ++t) {
    count(topLevelItem(t));
  }
  // Standard as it always was; Compact and Comfortable (mitcad#4121) the
  // rows' own height, which keeps the icon and the name whole.
  const int hinted = sizeHintForRow(0);
  const int row = m_spacing == BrowserRowSpacing::Standard || hinted <= 0
                      ? std::max(hinted, fontMetrics().height() + 8)
                      : hinted;
  return std::max(1, rows) * row + 2 * frameWidth() + 4;
}

void TimelineHistoryList::setRowSpacing(BrowserRowSpacing spacing) {
  if (spacing == m_spacing) {
    return;
  }
  m_spacing = spacing;
  // The row at the top of a scrolled list stays at the top (scrolled per
  // pixel, the same scroll value would show other rows); the selection,
  // the current row and the groups' folding are the items' own and stay.
  const QPersistentModelIndex top =
      verticalScrollBar()->value() > 0 ? QPersistentModelIndex(indexAt(QPoint(1, 1))) : QPersistentModelIndex();
  browserRows::setSpacing(m_delegate, spacing);
  doItemsLayout();
  if (top.isValid()) {
    scrollTo(top, QAbstractItemView::PositionAtTop);
  }
  viewport()->update();
  updateGeometry();
  // The card's height for the rows, and the places logged again.
  emit m_owner.listHeightChanged();
  TestSync::singleShot(0, &m_owner, [owner = &m_owner] { owner->logLayout(); });
}

int TimelineHistoryList::shownRowHeight() const {
  if (topLevelItemCount() == 0) {
    return 0;
  }
  const int laid = rowHeight(indexFromItem(topLevelItem(0), 0));
  return laid > 0 ? laid : std::max(0, sizeHintForRow(0));
}

QTreeWidgetItem* TimelineHistoryList::lastShownRow() const {
  if (topLevelItemCount() == 0) {
    return nullptr;
  }
  QTreeWidgetItem* last = topLevelItem(topLevelItemCount() - 1);
  while (last->isExpanded() && last->childCount() > 0) {
    last = last->child(last->childCount() - 1);
  }
  return last;
}

int TimelineHistoryList::boundaryY(int g) const {
  QTreeWidgetItem* row = g >= 0 && static_cast<std::size_t>(g) < m_topRow.size()
                             ? m_topRow[static_cast<std::size_t>(g)]
                             : nullptr;
  if (row != nullptr) {
    // (Inside a folded group: no boundary the strip allows.)
    return visualItemRect(standingRow(row)).top();
  }
  const QTreeWidgetItem* last = lastShownRow();
  return last != nullptr ? visualItemRect(last).bottom() + 1 : 0;
}

int TimelineHistoryList::nearestBoundary(int y) const {
  const int count = m_owner.itemCount();
  // The boundaries at the edges of the row at y: the nearer one first.
  int nearer = count;
  int other = count;
  if (QTreeWidgetItem* row = itemAt(QPoint(std::max(0, viewport()->width() / 2), y))) {
    const int first = firstOf(row);
    const int last = lastOf(row);
    nearer = first;
    const bool open = (kindOf(row) == Kind::Group || kindOf(row) == Kind::MountSet) && row->isExpanded();
    other = open ? first : last + 1;
    if (y >= visualItemRect(row).center().y()) {
      std::swap(nearer, other);
    }
  } else if (topLevelItemCount() > 0 && y < visualItemRect(topLevelItem(0)).top()) {
    nearer = 0;
    other = 0;
  }
  if (m_owner.boundaryAllowed(nearer)) {
    return nearer;
  }
  if (m_owner.boundaryAllowed(other)) {
    return other;
  }
  // The nearest the strip allows by its place.
  int best = -1;
  int distance = INT_MAX;
  for (int g = 0; g <= count; ++g) {
    if (m_owner.boundaryAllowed(g)) {
      const int d = std::abs(boundaryY(g) - y);
      if (d < distance) {
        distance = d;
        best = g;
      }
    }
  }
  return best;
}

QRect TimelineHistoryList::markerHandle() const {
  const int y = boundaryY(m_dragMarker ? m_dragPosition : m_owner.markerPosition());
  return QRect(2, y - 4, 9, 8);
}

bool TimelineHistoryList::onMarker(const QPoint& at) const {
  const int y = boundaryY(m_dragMarker ? m_dragPosition : m_owner.markerPosition());
  return std::abs(at.y() - y) <= kMarkerReach || markerHandle().adjusted(-3, -3, 3, 3).contains(at);
}

QRect TimelineHistoryList::eyeRect(QTreeWidgetItem* row) const {
  if (row == nullptr || !row->data(0, browserRows::kEyeRole).isValid() || !isShownRow(row)) {
    return QRect();
  }
  const QModelIndex index = indexFromItem(row, 0);
  QStyleOptionViewItem option;
  initViewItemOption(&option);
  option.rect = visualRect(index);
  return browserRows::rowParts(m_delegate, option, index).eye;
}

QRect TimelineHistoryList::fxRect(QTreeWidgetItem* row) const {
  if (row == nullptr || row->data(0, browserRows::kBindingsRole).toInt() <= 0 || !isShownRow(row)) {
    return QRect();
  }
  const QModelIndex index = indexFromItem(row, 0);
  QStyleOptionViewItem option;
  initViewItemOption(&option);
  option.rect = visualRect(index);
  return browserRows::rowParts(m_delegate, option, index).fx;
}

QRect TimelineHistoryList::nameRect(QTreeWidgetItem* row) const {
  if (row == nullptr || !isShownRow(row)) {
    return QRect();
  }
  const QModelIndex index = indexFromItem(row, 0);
  QStyleOptionViewItem option;
  initViewItemOption(&option);
  option.rect = visualRect(index);
  return browserRows::rowParts(m_delegate, option, index).name;
}

void TimelineHistoryList::toggleGroup(QTreeWidgetItem* row) {
  const QString name = row->text(0);
  const bool fold = row->isExpanded();
  qDebug().noquote() << QStringLiteral("History group %1 %2").arg(name, fold ? QStringLiteral("folded")
                                                                              : QStringLiteral("opened"));
  // The strip's one folded state (TimelineWidget::setGroupCollapsed), after
  // this event: it makes the rows again.
  TestSync::singleShot(0, &m_owner, [owner = &m_owner, name, fold] { owner->setGroupCollapsed(name, fold); });
}

void TimelineHistoryList::toggleMounts(QTreeWidgetItem* row) {
  const bool open = !row->isExpanded();
  const QString set = row->data(0, kMountSetRole).toString();
  const QString component = mountOf(row);
  // After this event: it makes the rows again.
  TestSync::singleShot(0, &m_owner, [owner = &m_owner, open, set, component] {
    if (!set.isEmpty()) {
      owner->setMountSetOpen(set, open);
    } else {
      owner->setMountOpen(component, open);
    }
  });
}

void TimelineHistoryList::hoverRow(QTreeWidgetItem* row) {
  // The pointer left an item of a mount (mitcad#7328).
  if (m_hover != nullptr && row != m_hover && kindOf(m_hover) == Kind::MountItem) {
    emit m_owner.mountItemHovered(QString(), -1);
  }
  // The pointer left a Build mount's row (mitcad#4578).
  if (m_hover != nullptr && row != m_hover && kindOf(m_hover) == Kind::Feature) {
    const int first = firstOf(m_hover);
    if (first >= 0 && first < m_owner.itemCount() && m_owner.itemIsMountHead(first)) {
      emit m_owner.mountHoverLeft();
    }
  }
  // The pointer left a 2D sketch's row (mitcad#5214).
  if (m_hover != nullptr && row != m_hover && kindOf(m_hover) == Kind::Feature) {
    const int first = firstOf(m_hover);
    if (first >= 0 && first < m_owner.itemCount() && m_owner.itemFeature(first).uid == uidOf(m_hover) &&
        m_owner.itemIsStepsSketch(first)) {
      emit m_owner.sketchHoverLeft();
    }
  }
  m_hover = row;
  // Resting on a 2D sketch's row brings its steps (mitcad#5214).
  QString sketch;
  if (row != nullptr && kindOf(row) == Kind::Feature) {
    const int first = firstOf(row);
    if (first >= 0 && first < m_owner.itemCount() && m_owner.itemFeature(first).uid == uidOf(row) &&
        m_owner.itemIsStepsSketch(first)) {
      sketch = uidOf(row);
    }
  }
  m_owner.restOnSketch(sketch);
  // An open operation's row marks all its mounts, an item's row that item
  // (mitcad#7328).
  if (row != nullptr && kindOf(row) == Kind::MountSet) {
    m_owner.hoverMountSet(row->data(0, kMountSetRole).toString());
    return;
  }
  if (row != nullptr && kindOf(row) == Kind::MountItem) {
    m_owner.hoverFeature(QString());
    emit m_owner.mountItemHovered(mountOf(row), mountItemOf(row));
    return;
  }
  QString uid;
  if (row != nullptr && kindOf(row) == Kind::Feature) {
    uid = uidOf(row);
  } else if (row != nullptr && kindOf(row) == Kind::Group && !row->isExpanded()) {
    uid = uidOf(row); // the folded group's first: its features, as the strip's cell
  }
  m_owner.hoverFeature(uid);
}

QStringList TimelineHistoryList::layoutLines() const {
  QStringList lines;
  const QRect shown = viewport()->rect();
  const auto place = [this](const QPoint& at) { return GlassCard::mapToHost(viewport(), at); };
  const auto line = [&lines, &place](const QString& what, const QPoint& at) {
    const QPoint host = place(at);
    lines << QStringLiteral("%1 at %2,%3").arg(what).arg(host.x()).arg(host.y());
  };
  // The rows' spacing and the height it gives them (mitcad#4121), as the
  // Browser logs its own.
  if (const int height = shownRowHeight(); height > 0) {
    lines << QStringLiteral("History list row spacing %1: rows %2 px high")
                 .arg(browserRowSpacingId(m_spacing))
                 .arg(height);
  }
  for (QTreeWidgetItemIterator it(const_cast<TimelineHistoryList*>(this)); *it != nullptr; ++it) {
    QTreeWidgetItem* row = *it;
    if (!isShownRow(row)) {
      continue;
    }
    const QRect rect = visualItemRect(row);
    if (!rect.isValid() || !shown.contains(rect.center())) {
      continue;
    }
    const QModelIndex index = indexFromItem(row, 0);
    QStyleOptionViewItem option;
    initViewItemOption(&option);
    option.rect = rect;
    const browserRows::RowParts parts = browserRows::rowParts(m_delegate, option, index);
    const QPoint name = parts.name.isValid() ? parts.name.center() : rect.center();
    switch (kindOf(row)) {
    case Kind::Feature:
      line(QStringLiteral("History row %1").arg(storedName(row)), name);
      if (!parts.eye.isEmpty()) {
        line(QStringLiteral("History eye %1").arg(storedName(row)), parts.eye.center());
      }
      if (!parts.fx.isEmpty()) {
        line(QStringLiteral("History fx %1").arg(storedName(row)), parts.fx.center());
      }
      break;
    case Kind::Group:
      line(QStringLiteral("History group %1").arg(row->text(0)), name);
      line(QStringLiteral("History group %1 arrow").arg(row->text(0)),
           QPoint(rect.left() - indentation() / 2, rect.center().y()));
      break;
    case Kind::Run:
      break;
    case Kind::MountSet:
      line(QStringLiteral("History row %1").arg(storedName(row)), name);
      break;
    case Kind::MountItem:
      line(QStringLiteral("History row %1 > %2").arg(storedName(row->parent()), storedName(row)), name);
      break;
    }
    // The arrow of an operation's mounts or of a mount's items.
    if (foldsMounts(row)) {
      line(QStringLiteral("History row %1 arrow").arg(storedName(row)),
           QPoint(rect.left() - indentation() / 2, rect.center().y()));
    }
  }
  const QRect handle = markerHandle();
  if (shown.contains(QPoint(shown.center().x(), handle.center().y()))) {
    line(QStringLiteral("History marker"), handle.center());
  }
  // Where the rows are scrolled to, and a place just inside each edge,
  // where a drag scrolls them (mitcad#3842: the edges still scroll while
  // the Floating left column is held).
  const QScrollBar* bar = verticalScrollBar();
  lines << QStringLiteral("History list scroll %1 of %2").arg(bar->value()).arg(bar->maximum());
  if (shown.height() > 8) {
    line(QStringLiteral("History list top edge"), QPoint(shown.center().x(), shown.top() + 2));
    line(QStringLiteral("History list bottom edge"), QPoint(shown.center().x(), shown.bottom() - 2));
  }
  return lines;
}

void TimelineHistoryList::logRows() {
  // An operation's open row has its mounts after it, an open mount its items
  // (mitcad#7328).
  const std::function<QString(QTreeWidgetItem*)> text = [this, &text](QTreeWidgetItem* row) {
    if (kindOf(row) == Kind::Run) {
      return QStringLiteral("(%1 hidden)").arg(lastOf(row) - firstOf(row) + 1);
    }
    if (!row->isExpanded() || row->childCount() == 0) {
      return storedName(row);
    }
    QStringList under;
    for (int c = 0; c < row->childCount(); ++c) {
      under << text(row->child(c));
    }
    return (kindOf(row) == Kind::MountSet ? QStringLiteral("[%1: %2]") : QStringLiteral("%1 {%2}"))
        .arg(storedName(row), under.join(QStringLiteral(", ")));
  };
  QStringList parts;
  for (int t = 0; t < topLevelItemCount() && parts.size() < kLoggedRows; ++t) {
    QTreeWidgetItem* row = topLevelItem(t);
    if (kindOf(row) != Kind::Group) {
      parts << text(row);
      continue;
    }
    if (!row->isExpanded()) {
      parts << QStringLiteral("[%1 folded]").arg(row->text(0));
      continue;
    }
    QStringList members;
    for (int c = 0; c < row->childCount(); ++c) {
      members << text(row->child(c));
    }
    parts << QStringLiteral("[%1: %2]").arg(row->text(0), members.join(QStringLiteral(", ")));
  }
  if (parts.size() >= kLoggedRows) {
    parts << QStringLiteral("...");
  }
  const int marker = m_owner.markerPosition();
  const QString where = marker <= 0 || marker > m_owner.itemCount()
                            ? QStringLiteral("marker at the start")
                            : QStringLiteral("marker after %1").arg(m_owner.itemFeature(marker - 1).name);
  const QString logged = QStringLiteral("History list: %1; %2")
                             .arg(parts.isEmpty() ? QStringLiteral("no rows") : parts.join(QStringLiteral(", ")),
                                  where);
  if (logged != m_loggedRows) {
    m_loggedRows = logged;
    qDebug().noquote() << logged;
  }
  // The light bulbs' states, each when it changed.
  QStringList eyes;
  for (QTreeWidgetItem* row : m_featureRows) {
    if (row != nullptr && row->data(0, browserRows::kEyeRole).isValid()) {
      eyes << QStringLiteral("History eye %1: %2")
                  .arg(storedName(row), row->data(0, browserRows::kEyeRole).toBool() ? QStringLiteral("shown")
                                                                                   : QStringLiteral("hidden"));
    }
  }
  for (const QString& eye : std::as_const(eyes)) {
    if (!m_loggedEyes.contains(eye)) {
      qDebug().noquote() << eye;
    }
  }
  m_loggedEyes = eyes;
}

// ---------------------------------------------------------------------------
// Painting and the gestures

void TimelineHistoryList::drawRow(QPainter* painter, const QStyleOptionViewItem& option,
                                  const QModelIndex& index) const {
  QTreeWidget::drawRow(painter, option, index);
  // The component's colour bar, as the Browser's rows have it (mitcad#1876).
  const QVariant colour = index.data(browserRows::kComponentColorRole);
  if (colour.isValid()) {
    browserRows::paintComponentBar(painter, visualRect(index), indentation(), colour.value<QColor>());
  }
}

void TimelineHistoryList::paintEvent(QPaintEvent* event) {
  QTreeWidget::paintEvent(event);
  QPainter painter(viewport());
  painter.setRenderHint(QPainter::Antialiasing);
  const int width = viewport()->width();
  // Where a dragged feature would go: a line between the rows.
  if (m_dragItem && m_dropIndex >= 0 && m_dropIndex != m_press) {
    const int gap = m_dropIndex >= m_press ? m_dropIndex + 1 : m_dropIndex;
    const double y = std::max(1, boundaryY(gap));
    painter.setPen(QPen(themeColor(m_dropAllowed ? ColorRole::DropAllowed : ColorRole::DropRefused, palette()), 3.0));
    painter.drawLine(QPointF(1, y), QPointF(width - 1, y));
  }
  // The history marker: a bar between the rows, its handle at the left.
  const double y = std::max(1, boundaryY(m_dragMarker ? m_dragPosition : m_owner.markerPosition()));
  const QColor bar = m_owner.listMarkerColor();
  painter.setPen(QPen(bar, 2.0));
  painter.drawLine(QPointF(4, y), QPointF(width - 2, y));
  painter.setPen(QPen(bar, 1.0));
  painter.setBrush(m_owner.listMarkerHandleColor());
  painter.drawRoundedRect(QRectF(markerHandle()).adjusted(0.5, 0.5, -0.5, -0.5), 1.5, 1.5);
}

void TimelineHistoryList::mousePressEvent(QMouseEvent* event) {
  // Another press, anywhere: no slow second click waits (mitcad#4576; a
  // quick second click is a double-click, mouseDoubleClickEvent).
  m_owner.cancelSlowRename();
  m_renamePress = false;
  if (event->button() != Qt::LeftButton) {
    event->accept(); // no selection of its own: the context menu follows
    return;
  }
  setFocus(Qt::MouseFocusReason);
  QToolTip::hideText();
  const QPoint at = event->position().toPoint();
  m_press = -1;
  m_pressRow.clear();
  m_dragItem = false;
  if (onMarker(at)) {
    m_dragMarker = true;
    m_dragPosition = m_owner.markerPosition();
    m_dragMoves = 0;
    m_dragTurns = 0;
    m_dragDirection = 0;
    setCursor(Qt::SizeVerCursor);
    emit m_owner.markerDragStarted();
    // The list's place held until the drag ends (mitcad#3799): the rows
    // the rollback adds to or takes from the Browser do not move the list
    // under the pointer.
    emit m_owner.listMarkerHeld(true);
    return;
  }
  QTreeWidgetItem* row = itemAt(at);
  if (row == nullptr) {
    return;
  }
  const Kind kind = kindOf(row);
  // A group's fold arrow, left of its row.
  if (kind == Kind::Group && at.x() < visualItemRect(row).left()) {
    toggleGroup(row);
    return;
  }
  // The arrow of an operation's mounts or of a mount's items (mitcad#7328).
  if (foldsMounts(row) && at.x() < visualItemRect(row).left()) {
    toggleMounts(row);
    return;
  }
  if (kind == Kind::MountSet || kind == Kind::MountItem) {
    m_pressRow = rowKey(row); // clicked on release
    return;
  }
  if (kind != Kind::Feature) {
    return;
  }
  if (eyeRect(row).contains(at)) {
    qDebug().noquote() << QStringLiteral("History eye click %1").arg(storedName(row));
    emit m_owner.eyeClicked(uidOf(row));
    return;
  }
  // A click on the fx badge pins its bindings card (mitcad#862).
  if (const QRect fx = fxRect(row); fx.contains(at)) {
    qDebug().noquote() << QStringLiteral("History fx click %1").arg(storedName(row));
    emit m_owner.bindingsRequested(uidOf(row), QRect(viewport()->mapToGlobal(fx.topLeft()), fx.size()), true);
    return;
  }
  m_press = firstOf(row);
  m_pressOrder = itemOrder();
  m_pressAt = at;
  m_shift = event->modifiers().testFlag(Qt::ShiftModifier);
  m_toggle = event->modifiers().testFlag(Qt::ControlModifier);
  // A plain press on the name of the feature that is already the only one
  // selected: perhaps the slow second click that renames it (mitcad#4576),
  // decided at the release.
  m_renamePress = (event->modifiers() & ~Qt::KeypadModifier) == Qt::NoModifier && nameRect(row).contains(at) &&
                  m_owner.slowRenameTarget(uidOf(row));
}

void TimelineHistoryList::mouseMoveEvent(QMouseEvent* event) {
  const QPoint at = event->position().toPoint();
  // Near the top or the bottom while dragging: the rows scroll.
  if (m_dragMarker || m_dragItem) {
    QScrollBar* bar = verticalScrollBar();
    const int edge = std::max(8, sizeHintForRow(0) / 2);
    if (at.y() < edge) {
      bar->setValue(bar->value() - bar->singleStep());
    } else if (at.y() > viewport()->height() - edge) {
      bar->setValue(bar->value() + bar->singleStep());
    }
  }
  if (m_dragMarker) {
    const int position = nearestBoundary(at.y());
    if (position >= 0 && position != m_dragPosition) {
      // A boundary against the drag's direction so far: the list moved
      // under a pointer that went on (mitcad#3842, GitHub mitcad/Mitcad#1310).
      const int direction = position > m_dragPosition ? 1 : -1;
      if (m_dragDirection != 0 && direction != m_dragDirection) {
        ++m_dragTurns;
      }
      m_dragDirection = direction;
      ++m_dragMoves;
      m_dragPosition = position;
      viewport()->update();
      qDebug().noquote() << QStringLiteral("History marker dragged to %1").arg(position);
      emit m_owner.markerDragged(position);
    }
    return;
  }
  if (m_press >= 0 && (event->buttons() & Qt::LeftButton)) {
    // A Build mount's row is not dragged (mitcad#4578), as the strip's cell,
    // nor an entry's (mitcad#6671).
    if (m_owner.itemIsMountHead(m_press) || m_owner.itemIsEntry(m_press)) {
      return;
    }
    if (!m_dragItem && (at - m_pressAt).manhattanLength() > kDragPixels) {
      m_dragItem = true;
      m_renamePress = false; // a drag, no slow second click (mitcad#4576)
      setCursor(Qt::ClosedHandCursor);
    }
    if (m_dragItem) {
      const int gap = nearestBoundary(at.y());
      m_dropIndex = gap < 0 ? -1 : (gap <= m_press ? gap : gap - 1);
      QString reason;
      m_dropAllowed = m_dropIndex < 0 || m_dropIndex == m_press || m_owner.canMoveItem(m_press, m_dropIndex, &reason);
      if (!m_dropAllowed) {
        QToolTip::showText(event->globalPosition().toPoint(), reason, this);
      } else {
        QToolTip::hideText();
      }
      // Not by the line's colour alone (mitcad#1041): a refused drop has
      // the "no" cursor and the reason.
      setCursor(m_dropAllowed ? Qt::ClosedHandCursor : Qt::ForbiddenCursor);
      viewport()->update();
    }
    return;
  }
  QTreeWidgetItem* row = itemAt(at);
  if (row != m_hover) {
    hoverRow(row);
  }
  if (onMarker(at)) {
    setCursor(Qt::SizeVerCursor);
  } else {
    unsetCursor();
  }
}

void TimelineHistoryList::mouseReleaseEvent(QMouseEvent* event) {
  if (event->button() != Qt::LeftButton) {
    return;
  }
  unsetCursor();
  if (m_dragMarker) {
    m_dragMarker = false;
    viewport()->update();
    logMarkerDragEnd(QStringLiteral("released"));
    emit m_owner.markerDragFinished(m_dragPosition);
    emit m_owner.listMarkerHeld(false);
    // Released out of view: the marker comes into view (mitcad#4538).
    m_owner.followMarker(QStringLiteral("drag"));
    return;
  }
  const int pressed = m_press;
  const bool dragged = m_dragItem;
  const int index = m_dropIndex;
  const bool renamePress = m_renamePress;
  m_renamePress = false;
  m_press = -1;
  m_dragItem = false;
  m_dropIndex = -1;
  QToolTip::hideText();
  viewport()->update();
  // An open operation's row, or an item's under a mount (mitcad#7328).
  if (const QString key = std::exchange(m_pressRow, QString()); !key.isEmpty()) {
    QTreeWidgetItem* on = itemAt(event->position().toPoint());
    if (on == nullptr || rowKey(on) != key) {
      return;
    }
    if (kindOf(on) == Kind::MountSet) {
      m_owner.clickMountSet(on->data(0, kMountSetRole).toString());
    } else {
      emit m_owner.mountItemClicked(mountOf(on), mountItemOf(on));
    }
    return;
  }
  if (pressed < 0 || pressed >= m_owner.itemCount()) {
    return;
  }
  if (dragged) {
    if (index >= 0 && index != pressed) {
      emit m_owner.reorderRequested(m_owner.itemFeature(pressed).uid, index);
    }
    return;
  }
  QTreeWidgetItem* row = itemAt(event->position().toPoint());
  if (row != nullptr && kindOf(row) == Kind::Feature && firstOf(row) == pressed) {
    const QString uid = uidOf(row);
    const bool onName = renamePress && nameRect(row).contains(event->position().toPoint());
    // The rows stay where they are for a second press (mitcad#7652).
    m_owner.holdListForSecondClick();
    m_owner.clickItem(pressed, m_shift, m_toggle);
    // The slow second click (mitcad#4576): renamed in its row once the time
    // for a double-click has passed, when it is still the one selected.
    if (onName) {
      m_owner.armSlowRename(uid);
    }
  }
}

void TimelineHistoryList::mouseDoubleClickEvent(QMouseEvent* event) {
  // A double-click keeps its own action: no slow second click
  // (mitcad#4576).
  m_owner.cancelSlowRename();
  m_renamePress = false;
  if (event->button() != Qt::LeftButton) {
    return;
  }
  m_press = -1;
  const QPoint at = event->position().toPoint();
  if (onMarker(at)) {
    return;
  }
  QTreeWidgetItem* row = itemAt(at);
  if (row == nullptr || eyeRect(row).contains(at) || fxRect(row).contains(at)) {
    return; // a quick second click on the light bulb or the badge: nothing more
  }
  if (kindOf(row) == Kind::Group) {
    // The arrow's own press folded or opened it already.
    if (at.x() >= visualItemRect(row).left()) {
      toggleGroup(row);
    }
    return;
  }
  // (The mounts of an operation: a click did it already, mitcad#7328.)
  if (kindOf(row) == Kind::Feature && !foldsMounts(row) && !m_owner.itemIsEntry(firstOf(row))) {
    emit m_owner.editRequested(uidOf(row));
  }
}

QString TimelineHistoryList::rowKey(const QTreeWidgetItem* row) const {
  return QStringLiteral("%1|%2|%3|%4")
      .arg(static_cast<int>(kindOf(row)))
      .arg(row->data(0, kMountSetRole).toString(), mountOf(row))
      .arg(mountItemOf(row));
}

void TimelineHistoryList::contextMenuEvent(QContextMenuEvent* event) {
  m_owner.cancelSlowRename();
  QTreeWidgetItem* row = itemAt(event->pos());
  if (row == nullptr) {
    return;
  }
  switch (kindOf(row)) {
  case Kind::Group:
    emit m_owner.groupMenuRequested(row->text(0), event->globalPos());
    break;
  case Kind::Feature:
    m_owner.contextItem(firstOf(row), event->globalPos());
    break;
  case Kind::MountItem:
    m_owner.contextItem(firstOf(row), event->globalPos()); // its mount's
    break;
  case Kind::MountSet:
    emit m_owner.mountSetMenuRequested(row->data(0, kMountSetRole).toString(), event->globalPos());
    break;
  case Kind::Run:
    break;
  }
}

void TimelineHistoryList::keyPressEvent(QKeyEvent* event) {
  m_owner.cancelSlowRename(); // a key before it: no slow second click
  if (event->matches(QKeySequence::Find)) {
    m_owner.openSearch(); // Ctrl+F, Cmd+F on macOS (mitcad#179)
    return;
  }
  const QStringList selected = m_owner.selectedFeatures();
  if (!selected.isEmpty() && isDeleteKey(event->key())) {
    emit m_owner.deleteRequested(selected);
    return;
  }
  if (event->key() == Qt::Key_F2 && !m_owner.selectedFeature().isEmpty()) {
    m_owner.startRename(m_owner.selectedFeature());
    return;
  }
  // No selection or current row of its own: the strip's is the one.
  event->ignore();
}

void TimelineHistoryList::leaveEvent(QEvent* event) {
  QTreeWidget::leaveEvent(event);
  if (!m_dragMarker && !m_dragItem) {
    hoverRow(nullptr);
    unsetCursor();
  }
}

bool TimelineHistoryList::viewportEvent(QEvent* event) {
  if (event->type() == QEvent::ToolTip) {
    const auto* help = static_cast<QHelpEvent*>(event);
    QTreeWidgetItem* row = itemAt(help->pos());
    if (row == nullptr || m_dragItem || m_dragMarker) {
      QToolTip::hideText();
      return true;
    }
    // The light bulb says what a click does (the Browser's delegate).
    if (eyeRect(row).contains(help->pos())) {
      return QTreeWidget::viewportEvent(event);
    }
    // The pointer on the fx badge: its bindings card (mitcad#862).
    if (const QRect fx = fxRect(row); fx.contains(help->pos())) {
      QToolTip::hideText();
      emit m_owner.bindingsRequested(uidOf(row), QRect(viewport()->mapToGlobal(fx.topLeft()), fx.size()), false);
      return true;
    }
    QString tip;
    const int first = firstOf(row);
    const bool current = first >= 0 && first < m_owner.itemCount() && m_owner.itemFeature(first).uid == uidOf(row);
    // A Build mount's row: the list of what it contains, as the strip's
    // cell (mitcad#4578).
    if (kindOf(row) == Kind::Feature && current && m_owner.itemIsMountHead(first)) {
      QToolTip::hideText();
      const QRect rect = visualItemRect(row);
      emit m_owner.mountListRequested(uidOf(row), QRect(viewport()->mapToGlobal(rect.topLeft()), rect.size()));
      return true;
    }
    // A 2D sketch's row: its work steps above it too (mitcad#5214), as the
    // strip's cell; the tooltip as before.
    if (kindOf(row) == Kind::Feature && current && m_owner.itemIsStepsSketch(first)) {
      const QRect rect = visualItemRect(row);
      emit m_owner.sketchStepsRequested(uidOf(row), QRect(viewport()->mapToGlobal(rect.topLeft()), rect.size()));
    }
    switch (kindOf(row)) {
    case Kind::Feature:
      tip = current ? m_owner.itemToolTip(first) : QString();
      break;
    case Kind::Group:
      // Folded: the strip's folded cell's tooltip; open: its name and size.
      tip = !row->isExpanded() && current
                ? m_owner.itemToolTip(first)
                : tr("<b>%1</b><br>%n feature(s)", nullptr, m_owner.itemFeatures(first, lastOf(row)))
                      .arg(row->text(0).toHtmlEscaped());
      break;
    case Kind::Run:
      tip = row->toolTip(0);
      break;
    case Kind::MountSet:
    case Kind::MountItem:
      tip = row->text(0).toHtmlEscaped(); // whole, where the row cuts it
      break;
    }
    if (tip.isEmpty()) {
      QToolTip::hideText();
    } else {
      QToolTip::showText(help->globalPos(), tip, viewport(), visualItemRect(row));
    }
    return true;
  }
  return QTreeWidget::viewportEvent(event);
}

QStringList TimelineHistoryList::itemOrder() const {
  QStringList uids;
  const int count = m_owner.itemCount();
  uids.reserve(count);
  for (int i = 0; i < count; ++i) {
    uids << m_owner.itemFeature(i).uid;
  }
  return uids;
}

void TimelineHistoryList::endItemGesture() {
  unsetCursor();
  m_press = -1;
  m_pressOrder.clear();
  m_dragItem = false;
  m_dropIndex = -1;
  QToolTip::hideText();
  viewport()->update();
}

void TimelineHistoryList::endGestures() {
  endItemGesture();
  if (m_dragMarker) {
    m_dragMarker = false;
    logMarkerDragEnd(QStringLiteral("interrupted"));
    emit m_owner.markerDragFinished(m_dragPosition);
    emit m_owner.listMarkerHeld(false);
    m_owner.followMarker(QStringLiteral("drag"));
  }
}

void TimelineHistoryList::logMarkerDragEnd(const QString& how) const {
  qDebug().noquote() << QStringLiteral("History marker drag %1 at %2: %3 boundaries, %4 back")
                            .arg(how)
                            .arg(m_dragPosition)
                            .arg(m_dragMoves)
                            .arg(m_dragTurns);
}

bool TimelineHistoryList::event(QEvent* event) {
  if ((event->type() == QEvent::Hide || event->type() == QEvent::WindowDeactivate) && m_hover != nullptr) {
    m_hover = nullptr;
    m_owner.hoverFeature(QString());
    QToolTip::hideText();
  }
  // Hidden, its window left or blocked, or the keyboard taken by another
  // control (a click or Tab elsewhere): no slow second click renames
  // (mitcad#4576).
  if (event->type() == QEvent::Hide || event->type() == QEvent::WindowDeactivate ||
      event->type() == QEvent::WindowBlocked ||
      (event->type() == QEvent::FocusOut &&
       TimelineWidget::focusTakenAway(static_cast<QFocusEvent*>(event)->reason()))) {
    m_renamePress = false;
    m_owner.cancelSlowRename();
  }
  // A modal dialog took the input (a long computation's progress) and with
  // it the release: the marker stays where it was dragged to, as the
  // strip's.
  if (event->type() == QEvent::WindowBlocked) {
    endGestures();
  }
  // Hidden while the marker is dragged (its place taken by a sketch's items
  // that a command opened): the release will not come to it. The drag ends
  // there as by a modal dialog, and the window's held column with it
  // (mitcad#3799).
  if (event->type() == QEvent::Hide && m_dragMarker) {
    unsetCursor();
    endGestures();
  }
  return QTreeWidget::event(event);
}

} // namespace mitcad
