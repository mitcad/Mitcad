// SPDX-License-Identifier: MIT
#include "IsolationTargets.hpp"

namespace mitcad {

Selection isolationTargetsOf(const Selection& items) {
  Selection targets;
  for (const SelectionItem& item : items) {
    SelectionItem target;
    target.owner = item.owner;
    target.occurrence = item.occurrence;
    if ((item.kind == SelectKind::Face || item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex ||
         item.kind == SelectKind::Body) &&
        !item.owner.isEmpty()) {
      // The body, in the occurrence picked, as its row's Isolate.
      target.kind = SelectKind::Body;
    } else if (item.kind == SelectKind::Component && !item.occurrence.isEmpty()) {
      // An occurrence; the root (no path) is everything already.
      target.kind = SelectKind::Component;
    } else {
      continue;
    }
    if (!targets.contains(target)) {
      targets << target;
    }
  }
  return targets;
}

Selection menuRowItems(const Selection& selected, const SelectionItem& row) {
  Selection items;
  bool listed = false;
  for (const SelectionItem& shown : selected) {
    if (shown.kind == SelectKind::Body || shown.kind == SelectKind::Component) {
      items << shown;
      listed = listed || (shown.kind == row.kind && shown.owner == row.owner && shown.occurrence == row.occurrence);
    }
  }
  if (!listed) {
    items = {row};
  }
  return items;
}

Selection setMemberItems(const QVector<BrowserNode>& members) {
  Selection items;
  for (const BrowserNode& node : members) {
    if (node.type == BrowserNode::Type::Feature) {
      continue;
    }
    if (const SelectionItem item = node.item(); item.isValid() && !items.contains(item)) {
      items << item;
    }
  }
  return items;
}

} // namespace mitcad
