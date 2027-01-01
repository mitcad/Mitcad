// SPDX-License-Identifier: MIT
//
// The display priority of an object in its layer, by the mode it is displayed
// in (W-266).
//
// OCCT's AIS_InteractiveContext::SetDisplayPriority changes the presentation
// of the object's own display mode, or of the context's (wireframe) when it
// has none, and does nothing without a word when that one was never made: a
// shape displayed with Display(object, AIS_Shaded, ...) and no SetDisplayMode
// kept the default priority.
#pragma once

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Graphic3d_DisplayPriority.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Standard_Handle.hxx>

namespace mitcad {

// `object`, displayed in `mode` already, drawn at `priority` among what its
// layer holds.
inline void setPriorityInMode(const occ::handle<AIS_InteractiveContext>& context,
                              const occ::handle<AIS_InteractiveObject>& object, int mode,
                              Graphic3d_DisplayPriority priority) {
  context->MainPrsMgr()->SetDisplayPriority(object, mode, priority);
}

}  // namespace mitcad
