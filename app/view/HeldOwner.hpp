// SPDX-License-Identifier: MIT
#pragma once

// A pick's owner that the view keeps after the pick that found it: the item
// the mouse was last over, the rows of an open pick list (mitcad#7824,
// GitHub mitcad/Mitcad#2086).
//
// SelectMgr_EntityOwner has only a plain pointer to the object it belongs
// to, and Selectable() makes a new handle of it. OCCT forgets its own owners
// of an object that leaves the view (AIS_InteractiveContext::Remove); the
// view's own stay until the next frame finds another. A selected face's
// highlight goes as a command starts, before that frame, and the hover's
// owner was the highlight's: the handle made of the freed object freed it
// once more. The object is therefore kept with its owner. One that has left
// the view is in no pick record any more (OcctViewer::remove), so that its
// owner names no item and no input accepts it.

#include <SelectMgr_EntityOwner.hxx>
#include <SelectMgr_SelectableObject.hxx>
#include <Standard_Handle.hxx>

namespace mitcad {

class HeldOwner {
public:
  HeldOwner() = default;
  // `owner` as a pick just gave it, its object still in the view.
  explicit HeldOwner(const occ::handle<SelectMgr_EntityOwner>& owner) : m_owner(owner) {
    if (!owner.IsNull()) {
      m_object = owner->Selectable();
    }
  }

  bool isNull() const { return m_owner.IsNull(); }
  const occ::handle<SelectMgr_EntityOwner>& owner() const { return m_owner; }
  const occ::handle<SelectMgr_SelectableObject>& object() const { return m_object; }

private:
  occ::handle<SelectMgr_SelectableObject> m_object;
  occ::handle<SelectMgr_EntityOwner> m_owner;
};

} // namespace mitcad
