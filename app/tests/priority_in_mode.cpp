// SPDX-License-Identifier: MIT
// The display priority of what is drawn shaded (view/PriorityInMode.hpp,
// W-266): a shape displayed shaded gets it, without a display mode of its own
// (a selected region, a cut's preview) and with another one.
// OCCT's context without a window, a view or an OpenGL context.
#include "UnitTests.hpp"

#include <cstdio>

#include <OpenGl_GraphicDriver.hxx>

#include <AIS_DisplayMode.hxx>
#include <AIS_InteractiveContext.hxx>
#include <AIS_Shape.hxx>
#include <Aspect_DisplayConnection.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <Graphic3d_DisplayPriority.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <V3d_Viewer.hxx>

#include "view/PriorityInMode.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* message, int line) {
  if (!condition) {
    std::fprintf(stderr, "priority_in_mode.cpp:%d: check failed: %s\n", line, message);
    ++failures;
  }
}

#define CHECK(condition, message) check((condition), (message), __LINE__)

} // namespace

int priorityInModeTests() {
  failures = 0;
  const occ::handle<OpenGl_GraphicDriver> driver =
      new OpenGl_GraphicDriver(occ::handle<Aspect_DisplayConnection>(), false);
  const occ::handle<V3d_Viewer> viewer = new V3d_Viewer(driver);
  const occ::handle<AIS_InteractiveContext> context = new AIS_InteractiveContext(viewer);

  for (const bool ownMode : {false, true}) {
    const occ::handle<AIS_Shape> shape = new AIS_Shape(BRepPrimAPI_MakeBox(1.0, 1.0, 1.0).Shape());
    if (ownMode) {
      shape->SetDisplayMode(AIS_WireFrame);
    }
    context->Display(shape, AIS_Shaded, -1, false);
    mitcad::setPriorityInMode(context, shape, AIS_Shaded, Graphic3d_DisplayPriority_Above);
    const occ::handle<PrsMgr_Presentation> drawn = context->MainPrsMgr()->Presentation(shape, AIS_Shaded);
    CHECK(!drawn.IsNull() && drawn->IsDisplayed(), "the shape is displayed shaded");
    CHECK(!drawn.IsNull() && drawn->DisplayPriority() == Graphic3d_DisplayPriority_Above,
          ownMode ? "the priority with another mode of its own" : "the priority without a mode of its own");
    // As a cut's preview while a drag's stand-in is shown (setProvisional).
    context->Erase(shape, false);
    context->Display(shape, AIS_Shaded, -1, false);
    const occ::handle<PrsMgr_Presentation> again = context->MainPrsMgr()->Presentation(shape, AIS_Shaded);
    CHECK(!again.IsNull() && again->IsDisplayed() && again->DisplayPriority() == Graphic3d_DisplayPriority_Above,
          "the priority kept when erased and displayed again");
  }
  return failures;
}
MITCAD_UNIT_TEST(priorityInModeTests);
