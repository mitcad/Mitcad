// SPDX-License-Identifier: MIT
#include "LinkedSource.hpp"

namespace mitcad {
namespace {

const DocumentSnapshot::Component* findComponent(const DocumentSnapshot& snapshot, const QString& uid) {
  if (uid.isEmpty()) {
    return nullptr;
  }
  for (const DocumentSnapshot::Component& c : snapshot.components) {
    if (c.uid == uid) {
      return &c;
    }
  }
  return nullptr;
}

bool linkedDesign(const DocumentSnapshot::Component* c) {
  return c != nullptr && c->linked && !c->library && !c->link.isEmpty();
}

} // namespace

QString linkedSourceOwner(const DocumentSnapshot& snapshot, const QString& component) {
  const DocumentSnapshot::Component* c = findComponent(snapshot, component);
  if (c == nullptr) {
    return QString();
  }
  if (linkedDesign(c)) {
    return c->uid;
  }
  // A component of a design linked with its components is that design's.
  if (!c->linkedIn.isEmpty()) {
    const DocumentSnapshot::Component* owner = findComponent(snapshot, c->linkedIn);
    if (linkedDesign(owner)) {
      return owner->uid;
    }
  }
  return QString();
}

QString linkedRefusalOwner(const DocumentSnapshot& snapshot, const QString& owner, const QString& path) {
  if (owner.isEmpty() || path.isEmpty()) {
    return QString();
  }
  QString found;
  for (const DocumentSnapshot::Component& c : snapshot.components) {
    if (linkedDesign(&c) && c.name == owner && c.link == path) {
      if (!found.isEmpty()) {
        return QString(); // ambiguous: never guessed
      }
      found = c.uid;
    }
  }
  return found;
}

QString linkedRefusalPart(const DocumentSnapshot& snapshot, const QString& owner, const QString& part) {
  if (owner.isEmpty() || part.isEmpty()) {
    return QString();
  }
  QString found;
  for (const DocumentSnapshot::Component& c : snapshot.components) {
    if (c.linkedIn == owner && c.name == part) {
      if (!found.isEmpty()) {
        return QString(); // ambiguous: never guessed
      }
      found = c.uid;
    }
  }
  return found;
}

LinkedSourceCommands linkedSourceCommands(const DocumentSnapshot& snapshot, const QString& owner, bool readOnly,
                                          const std::function<bool(const QString&)>& withoutAccess) {
  LinkedSourceCommands commands;
  const DocumentSnapshot::Component* c = findComponent(snapshot, owner);
  if (!linkedDesign(c) || (withoutAccess && withoutAccess(c->link))) {
    return commands;
  }
  commands.open = true;
  commands.editInPlace = !readOnly;
  return commands;
}

QString selectedComponent(const DocumentSnapshot& snapshot, const Selection& selection) {
  if (selection.size() != 1) {
    return QString();
  }
  const SelectionItem& item = selection.first();
  switch (item.kind) {
  case SelectKind::Component:
    return item.owner;
  case SelectKind::Body:
  case SelectKind::Face:
  case SelectKind::Edge:
  case SelectKind::Vertex:
    return snapshot.bodies.value(item.owner).component;
  default:
    return QString();
  }
}

QString linkedDesignToOpen(const DocumentSnapshot& snapshot, const QString& component,
                           const std::function<bool(const QString&)>& withoutAccess) {
  const QString owner = linkedSourceOwner(snapshot, component);
  // Opening it changes nothing here: the same in a read-only window.
  return linkedSourceCommands(snapshot, owner, true, withoutAccess).open ? owner : QString();
}

} // namespace mitcad
