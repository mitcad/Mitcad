// SPDX-License-Identifier: MIT
// The 3D view's pick list (mitcad#1703, app/COMMANDS.md "Selection"): a
// left press held still for about half a second lists everything under the
// pointer that the filter takes, nearest first, beside it (view/PickList);
// the pointer over a row highlights that item in the view, a click on a row
// reports it as a click on it would, so the selection, a command's active
// input or the sketch takes it as such a click.
#include <algorithm>
#include <array>
#include <cstddef>
#include <map>
#include <optional>
#include <utility>

#include <QTimer>
#include <QtLogging>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Prs3d_Drawer.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <SelectMgr_SelectableObject.hxx>
#include <SelectMgr_SortCriterion.hxx>
#include <StdSelect_ViewerSelector3d.hxx>

#include "../OcctViewer.hpp"
#include "PickCloseUp.hpp"
#include "PickList.hpp"

namespace mitcad {

void OcctViewer::setPickListNames(std::function<QString(const SelectionItem&)> names) {
  m_pickListNames = std::move(names);
}

void OcctViewer::setPickListThings(std::optional<PickListThings> things) {
  if (m_pickListThings || things) {
    closePickList(QStringLiteral("another input"));
  }
  m_pickListThings = std::move(things);
}

bool OcctViewer::pickListOpen() const { return m_pickList != nullptr && m_pickList->isOpen(); }

QString OcctViewer::pickListWords(const SelectionItem& item) const {
  if (m_pickListThings) {
    return m_pickListThings->name(item);
  }
  if (m_pickListNames) {
    const QString words = m_pickListNames(item);
    if (!words.isEmpty()) {
      return words;
    }
  }
  QString kind = SelectionItem::kindText(item.kind);
  if (!kind.isEmpty()) {
    kind[0] = kind[0].toUpper();
  }
  return kind;
}

void OcctViewer::armPickList(Qt::MouseButton button, Qt::MouseButtons buttons) {
  disarmPickList();
  // The left button alone; a drawing tool takes its presses itself.
  if (button != Qt::LeftButton || buttons != Qt::LeftButton || m_sketchInput) {
    return;
  }
  if (m_pickListTimer == nullptr) {
    m_pickListTimer = new QTimer(this);
    m_pickListTimer->setSingleShot(true);
    m_pickListTimer->setInterval(kPickListHoldMs);
    connect(m_pickListTimer, &QTimer::timeout, this, &OcctViewer::openPickList);
  }
  m_pickListPosition = m_pressPosition;
  m_pickListArmed = true;
  m_pickListTimer->start();
}

void OcctViewer::disarmPickList() {
  m_pickListArmed = false;
  if (m_pickListTimer != nullptr) {
    m_pickListTimer->stop();
  }
}

std::vector<OcctViewer::PickListEntry> OcctViewer::pickListAt(const QPointF& position) {
  std::vector<PickListEntry> entries;
  if (m_view->Window().IsNull() || !QRectF(rect()).contains(position) || isCovered(position)) {
    return entries;
  }
  const NCollection_Vec2<int> pixel = toDevicePixels(position);
  settleEntityPicks(); // mitcad#6402
  m_context->MoveTo(pixel.x(), pixel.y(), m_view, false);
  // How far each owner lies along the pointer's ray, as the pick found it:
  // the order the list shows, whatever the click's own priorities put
  // first (an edge before its face, a region before a nearer face).
  const occ::handle<StdSelect_ViewerSelector3d>& selector = m_context->MainSelector();
  std::map<const SelectMgr_EntityOwner*, double> depths;
  for (int rank = 1; rank <= selector->NbPicked(); ++rank) {
    depths.emplace(selector->Picked(rank).get(), selector->PickedData(rank).Depth);
  }
  for (m_context->InitDetected(); m_context->MoreDetected(); m_context->NextDetected()) {
    const occ::handle<SelectMgr_EntityOwner> owner = m_context->DetectedCurrentOwner();
    if (owner.IsNull() || owner->Selectable() == m_orientationCube || !accepts(owner)) {
      continue;
    }
    std::optional<SelectionItem> item = itemFor(owner);
    if (!item) {
      continue;
    }
    item->at = pickedPoint(owner);
    *item = wholeItem(*item); // held with Alt: bodies or components (mitcad#8142)
    const auto found = depths.find(owner.get());
    const double depth = found != depths.end() ? found->second : 0.0;
    // Each item once, where it is nearest (a selected item's highlight
    // takes the picks of its body's item).
    const auto same = std::find_if(entries.begin(), entries.end(),
                                   [&item](const PickListEntry& entry) { return entry.item == *item; });
    // The point a click on it takes, for Move/Copy's close-up (mitcad#3544).
    const std::optional<gp_Pnt> point = m_pointPickInput.isEmpty() ? std::nullopt : pointPickAt(owner);
    if (same == entries.end()) {
      entries.push_back({*item, HeldOwner(owner), depth, point});
    } else if (depth < same->depth) {
      *same = {*item, HeldOwner(owner), depth, point};
    }
  }
  m_context->ClearDetected(false);
  ResetPreviousMoveTo(); // the hover picks again as before
  // An input that takes points from edges and faces too (Move/Copy's
  // points, mitcad#5474): its corners first, each the exact point, then the
  // edges' and faces' middles, each group nearest first. The close-up keeps
  // one mark per place, the first row's, so a corner is not hidden under an
  // edge's middle drawn at the same place.
  const bool cornersFirst = !m_pointPickInput.isEmpty() && !m_exactFacePicks;
  const auto corner = [cornersFirst](const PickListEntry& entry) {
    return cornersFirst && (entry.item.kind == SelectKind::Vertex || entry.item.kind == SelectKind::SketchPoint ||
                            entry.item.kind == SelectKind::Point);
  };
  std::stable_sort(entries.begin(), entries.end(), [&corner](const PickListEntry& a, const PickListEntry& b) {
    const bool aCorner = corner(a);
    const bool bCorner = corner(b);
    if (aCorner != bCorner) {
      return aCorner;
    }
    return a.depth < b.depth;
  });
  if (!m_pickListThings) {
    return entries;
  }
  // The whole things at those items instead (mitcad#7845), the nearest
  // item's first.
  std::vector<PickListEntry> things;
  for (const PickListEntry& entry : entries) {
    for (const SelectionItem& thing : m_pickListThings->at(entry.item)) {
      if (std::none_of(things.begin(), things.end(),
                       [&thing](const PickListEntry& listed) { return listed.item == thing; })) {
        things.push_back({thing, entry.owner, entry.depth, std::nullopt});
      }
    }
  }
  return things;
}

void OcctViewer::openPickList() {
  if (!m_pickListArmed) {
    return;
  }
  m_pickListArmed = false;
  if (m_pickingSuspended || m_dragging) {
    return;
  }
  std::vector<PickListEntry> entries = pickListAt(m_pickListPosition);
  if (entries.empty()) {
    return; // nothing under it: the release clicks on nothing, as before
  }
  // The press is the list's now: its moves orbit nothing, and its release
  // neither ends a window selection nor clicks.
  cancelPointerInteraction();
  m_pickListHeld = true;
  m_pickListEntries = std::move(entries);
  if (m_pickList == nullptr) {
    m_pickList = new PickList(this);
    connect(m_pickList, &PickList::rowHovered, this, &OcctViewer::hoverPickListRow);
    connect(m_pickList, &PickList::rowChosen, this, &OcctViewer::choosePickListRow);
    connect(m_pickList, &PickList::dismissed, this, [this](const QString& why) { closePickList(why); });
  }
  QStringList rows;
  QStringList logged;
  for (const PickListEntry& entry : m_pickListEntries) {
    const QString words = pickListWords(entry.item);
    rows << words;
    logged << QStringLiteral("%1 [%2]").arg(entry.item.logDescription(), words);
  }
  m_pickList->open(rows, m_pickListPosition.toPoint(), rect().marginsRemoved(m_overlayInsets), coveredRects());
  m_context->ClearDetected(false); // no hover beside the row's highlight
  requestFrame();
  const QPoint at = mapTo(window(), m_pickListPosition.toPoint());
  qDebug().noquote() << QStringLiteral("Pick list at %1,%2: %3 items: %4")
                            .arg(QString::number(at.x()), QString::number(at.y()), QString::number(rows.size()),
                                 logged.join(QStringLiteral("; ")));
  // Where a click takes each row, for UI tests.
  for (int row = 0; row < m_pickList->rowCount(); ++row) {
    const QRect place = m_pickList->rowRect(row);
    if (place.isEmpty()) {
      continue; // scrolled out of sight
    }
    const QPoint middle = m_pickList->mapTo(window(), place.center());
    qDebug().noquote() << QStringLiteral("Pick list row %1 %2 at %3,%4")
                              .arg(QString::number(row + 1), logged.at(row), QString::number(middle.x()),
                                   QString::number(middle.y()));
  }
  // Move/Copy's points: the close-up beside the list (mitcad#3544).
  if (!m_pointPickInput.isEmpty()) {
    openPickCloseUp();
  }
}

void OcctViewer::closePickList(const QString& why) {
  disarmPickList();
  if (m_pickListEntries.empty()) {
    return;
  }
  if (m_pickList != nullptr) {
    m_pickList->dismiss();
  }
  closePickCloseUp(); // with the list (mitcad#3544)
  m_context->MainPrsMgr()->ClearImmediateDraw();
  m_pickListEntries.clear();
  m_pickListHovered = HeldOwner();
  if (m_pickListThings) {
    m_pickListThings->hovered(SelectionItem());
  }
  requestFrame();
  qDebug().noquote() << QStringLiteral("Pick list closed: %1").arg(why);
}

void OcctViewer::hoverPickListRow(int row) {
  // The row's item in the hover's look, as the view's own hover draws it.
  const occ::handle<PrsMgr_PresentationManager>& manager = m_context->MainPrsMgr();
  manager->ClearImmediateDraw();
  m_pickListHovered = HeldOwner();
  if (m_pickListThings) {
    const SelectionItem thing = row >= 0 && row < static_cast<int>(m_pickListEntries.size())
                                    ? m_pickListEntries[static_cast<std::size_t>(row)].item
                                    : SelectionItem();
    m_pickListThings->hovered(thing);
    if (thing.isValid()) {
      qDebug().noquote() << QStringLiteral("Pick list hover %1").arg(thing.logDescription());
    }
    requestFrame();
    return;
  }
  if (row >= 0 && row < static_cast<int>(m_pickListEntries.size())) {
    const PickListEntry& entry = m_pickListEntries[static_cast<std::size_t>(row)];
    // Its object may have left the view since the list opened (mitcad#7824).
    const occ::handle<SelectMgr_EntityOwner>& owner = entry.owner.owner();
    const occ::handle<AIS_InteractiveObject> object =
        occ::handle<AIS_InteractiveObject>::DownCast(entry.owner.object());
    if (!object.IsNull() && m_context->IsDisplayed(object)) {
      const occ::handle<Prs3d_Drawer>& style = m_context->HighlightStyle(
          owner->ComesFromDecomposition() ? Prs3d_TypeOfHighlight_LocalDynamic : Prs3d_TypeOfHighlight_Dynamic);
      const int mode = style->DisplayMode() >= 0 ? style->DisplayMode()
                       : object->HasHilightMode() ? object->HilightMode()
                       : object->HasDisplayMode() ? object->DisplayMode()
                                                  : m_context->DisplayMode();
      // In sight as the view's hover draws it, against the scene's depth;
      // then again through the bodies (mitcad#4237, GitHub
      // mitcad/Mitcad#1460): an item behind a body is why the list was
      // opened, so the whole edge, face, vertex or sketch item shows, its
      // hidden part too, in the hover's colour (a face fainter there, its
      // boundary opaque), as the Browser's hover draws a row's bodies.
      // That layer writes no depth and nothing in it can be picked.
      const std::array<occ::handle<Prs3d_Drawer>, 2> looks{{style, hoverThroughStyle(style)}};
      manager->BeginImmediateDraw();
      for (const occ::handle<Prs3d_Drawer>& look : looks) {
        if (owner->IsAutoHilight()) {
          owner->HilightWithColor(manager, look, mode);
        } else {
          object->HilightOwnerWithColor(manager, look, owner);
        }
      }
      manager->EndImmediateDraw(m_viewer);
      m_pickListHovered = entry.owner; // on its body (markHoveredItem)
    }
    qDebug().noquote() << QStringLiteral("Pick list hover %1").arg(entry.item.logDescription());
  }
  // The same point marked in the close-up and in the view (mitcad#3544).
  if (m_pickCloseUp != nullptr && m_pickCloseUp->isOpen()) {
    const bool inList = row >= 0 && row < static_cast<int>(m_pickListEntries.size());
    const int shown = inList ? row : -1;
    m_pickCloseUp->showRow(shown);
    if (inList) {
      const PickListEntry& entry = m_pickListEntries[static_cast<std::size_t>(row)];
      setPointCueAt(entry.point, entry.item.logDescription());
    } else {
      setPointCueAt(std::nullopt, QString());
    }
    if (shown != m_loggedCloseUpRow) {
      m_loggedCloseUpRow = shown;
      qDebug().noquote() << QStringLiteral("Pick close-up shows %1").arg(shown + 1);
    }
  }
  requestFrame();
}

void OcctViewer::choosePickListRow(int row, Qt::KeyboardModifiers modifiers) {
  if (row < 0 || row >= static_cast<int>(m_pickListEntries.size())) {
    return;
  }
  const SelectionItem item = m_pickListEntries[static_cast<std::size_t>(row)].item;
  const QPointF position = m_pickListPosition;
  qDebug().noquote() << QStringLiteral("Pick list chose %1 [%2]").arg(item.logDescription(), pickListWords(item));
  closePickList(QStringLiteral("chosen"));
  clickItem(item, position, modifiers);
}

void OcctViewer::clickItem(const SelectionItem& item, const QPointF& position, Qt::KeyboardModifiers modifiers) {
  // As a click on it would (OnSelectionChanged): where it was, with the
  // keys held as the row was clicked (Ctrl or Shift adds), then the item.
  m_clickPosition = position;
  m_pressModifiers = modifiers;
  m_windowPick = false;
  m_clickPickedNothing = false;
  const quint64 click = ++m_clickSerial;
  m_namedClick = click; // its item is the row's, not what the position hits first
  if (!isCovered(position)) {
    emit clickedAt(position, modifiers, click, Selection{item});
  }
  emit picked(Selection{item}, modifiers, false, click);
}

} // namespace mitcad
