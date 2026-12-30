// SPDX-License-Identifier: MIT
// The 3D view's OpenGL state after another view let go of its context
// (mitcad#5171): viewGlBroken and viewGlStateLine in view/ViewGlState.hpp,
// which OcctViewer::checkAfterOtherViewGone feeds with what it reads.
#include "UnitTests.hpp"
#include "view/ViewGlState.hpp"

#include <cstdio>

namespace {

int failures = 0;

// A failed check names its file and line, then what was expected.
void check(bool condition, const char* message, int line) {
  if (!condition) {
    std::fprintf(stderr, "view_gl_state.cpp:%d: check failed: %s\n", line, message);
    ++failures;
  }
}

#define CHECK(condition, message) check((condition), (message), __LINE__)

} // namespace

int viewGlStateTests() {
  using namespace mitcad;
  failures = 0;

  // A view that draws: its context current, its framebuffer complete, in
  // a core profile its vertex array bound. Nothing broken, one line.
  ViewGlState fine;
  fine.framebuffer = 3;
  fine.coreProfile = true;
  fine.vertexArray = 1;
  fine.vertexArrayValid = true;
  CHECK(viewGlBroken(fine).isEmpty(), "a view that draws is not broken");
  CHECK(viewGlStateLine(1, 2, fine) ==
            QStringLiteral("3D view 1: first frame after 3D view 2 let go of its OpenGL context: drawn in the "
                           "view's context, framebuffer 3 complete, vertex array 1, no GL errors"),
        "the line of a view that draws");

  // A compatibility profile has no vertex array to read: none is named.
  ViewGlState compatibility;
  compatibility.framebuffer = 1;
  CHECK(viewGlBroken(compatibility).isEmpty(), "a compatibility profile needs no vertex array");
  CHECK(viewGlStateLine(4, 5, compatibility) ==
            QStringLiteral("3D view 4: first frame after 3D view 5 let go of its OpenGL context: drawn in the "
                           "view's context, framebuffer 1 complete, no GL errors"),
        "the line of a compatibility profile");
  // The first frame after the view is shown (mitcad#7300).
  CHECK(viewGlShownLine(4, compatibility, true) ==
            QStringLiteral("3D view 4: first frame after it was shown: drawn in the view's context, framebuffer 1 "
                           "complete, no GL errors, axis letters as pictures"),
        "the line of a view shown again");

  // GL errors alone are said, not counted as broken: a driver may leave
  // some that do not hurt.
  ViewGlState errors = fine;
  errors.errors = {0x0502, 0x0506, 0x9999};
  CHECK(viewGlBroken(errors).isEmpty(), "GL errors alone do not make a rebuild");
  CHECK(viewGlStateLine(1, 2, errors).endsWith(
            QStringLiteral("vertex array 1, GL errors GL_INVALID_OPERATION, GL_INVALID_FRAMEBUFFER_OPERATION, 0x9999")),
        "the errors by name, an unknown one by its number");

  // Another context current: broken.
  ViewGlState other = fine;
  other.contextCurrent = false;
  CHECK(viewGlBroken(other) == QStringLiteral("another OpenGL context than the view's is current"),
        "another context current is broken");
  CHECK(viewGlStateLine(1, 2, other).contains(QStringLiteral(": another context current, framebuffer 3")),
        "the line says another context was current");

  // An incomplete framebuffer: broken, with its status.
  ViewGlState incomplete = fine;
  incomplete.framebufferStatus = 0x8CD6; // GL_FRAMEBUFFER_INCOMPLETE_ATTACHMENT
  CHECK(viewGlBroken(incomplete) == QStringLiteral("its framebuffer 3 is incomplete (status 0x8cd6)"),
        "an incomplete framebuffer is broken");
  CHECK(viewGlStateLine(1, 2, incomplete).contains(QStringLiteral("framebuffer 3 incomplete (status 0x8cd6)")),
        "the line gives the framebuffer's status");

  // A core profile without its vertex array: none bound, or a name that
  // is no vertex array any more.
  ViewGlState noArray = fine;
  noArray.vertexArray = 0;
  noArray.vertexArrayValid = false;
  CHECK(viewGlBroken(noArray) == QStringLiteral("no vertex array is bound in its core profile"),
        "no vertex array in a core profile is broken");
  CHECK(viewGlStateLine(1, 2, noArray).contains(QStringLiteral("complete, no vertex array, no GL errors")),
        "the line says no vertex array is bound");
  ViewGlState goneArray = fine;
  goneArray.vertexArrayValid = false;
  CHECK(viewGlBroken(goneArray) == QStringLiteral("its vertex array 1 is gone"),
        "a vertex array name that is gone is broken");
  CHECK(viewGlStateLine(1, 2, goneArray).contains(QStringLiteral("vertex array 1 gone")),
        "the line says the vertex array is gone");

  // Everything at once: each said, in order.
  ViewGlState all = goneArray;
  all.contextCurrent = false;
  all.framebufferStatus = 0x8CDD; // GL_FRAMEBUFFER_UNSUPPORTED
  CHECK(viewGlBroken(all) == QStringLiteral("another OpenGL context than the view's is current; its framebuffer 3 "
                                            "is incomplete (status 0x8cdd); its vertex array 1 is gone"),
        "every cause said, in order");

  // The names of the errors OpenGL has.
  CHECK(glErrorName(0x0500) == QStringLiteral("GL_INVALID_ENUM"), "GL_INVALID_ENUM by name");
  CHECK(glErrorName(0x0505) == QStringLiteral("GL_OUT_OF_MEMORY"), "GL_OUT_OF_MEMORY by name");
  CHECK(glErrorName(0x0507) == QStringLiteral("GL_CONTEXT_LOST"), "GL_CONTEXT_LOST by name");
  CHECK(glErrorName(0x12) == QStringLiteral("0x0012"), "an unknown error by its number");
  return failures;
}
MITCAD_UNIT_TEST(viewGlStateTests);
