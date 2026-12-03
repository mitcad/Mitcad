// SPDX-License-Identifier: MIT
// The 3D view's own EGL context's display where Qt composes the window with
// GLX (mitcad#3052, GitHub mitcad/Mitcad#1022,
// framework/ViewRendererChoice.hpp): ViewEglContext::make offers each
// context it made, in the order tried (the default display, every EGL
// device, Mesa's surfaceless platform). The reported case: the default
// display on Mesa's llvmpipe, the graphics card's EGL device after it; and
// the same with Mesa's software device listed before the graphics card's.
// A graphics card as the default display stays the choice; with no
// graphics card the first software renderer draws.
#include "UnitTests.hpp"
#include "framework/ViewRendererChoice.hpp"

#include <cstddef>
#include <cstdio>
#include <vector>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "view_renderer_choice.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using Offer = mitcad::ViewRendererChoice::Offer;

const QString llvmpipe = QStringLiteral("llvmpipe (LLVM 23.1.4, 256 bits)");
const QString nvidia = QStringLiteral("NVIDIA GeForce RTX 3060/PCIe/SSE2");
const QString radeon = QStringLiteral("AMD Radeon RX 7600 (radeonsi, navi33, LLVM 19.1.7, DRM 3.61, 6.18.0)");

// The candidates' renderers offered in order until the choice stops, as
// ViewEglContext::make does; an empty entry stands for a candidate whose
// context was not made (not offered). Returns the chosen index.
int choose(const std::vector<QString>& renderers, bool& software, int& offered) {
  mitcad::ViewRendererChoice choice;
  offered = 0;
  for (std::size_t index = 0; index < renderers.size(); ++index) {
    if (renderers[index].isEmpty()) {
      continue;
    }
    ++offered;
    if (choice.offer(static_cast<int>(index), renderers[index]) == Offer::KeepAndStop) {
      break;
    }
  }
  software = choice.software();
  return choice.chosen();
}

void softwareNamesTests() {
  CHECK(mitcad::isSoftwareRenderer(llvmpipe));
  CHECK(mitcad::isSoftwareRenderer(QStringLiteral("zink Vulkan 1.3(llvmpipe (LLVM 19.1.7, 256 bits) (MESA_LLVMPIPE))")));
  CHECK(mitcad::isSoftwareRenderer(QStringLiteral("softpipe")));
  CHECK(mitcad::isSoftwareRenderer(QStringLiteral("Software Rasterizer")));
  CHECK(mitcad::isSoftwareRenderer(QStringLiteral("Mesa X11 swrast")));
  CHECK(mitcad::isSoftwareRenderer(QStringLiteral("SWR (LLVM 12.0.0, 256 bits)")));
  CHECK(mitcad::isSoftwareRenderer(QStringLiteral("D3D12 (Microsoft Basic Render Driver)")));
  CHECK(!mitcad::isSoftwareRenderer(nvidia));
  CHECK(!mitcad::isSoftwareRenderer(radeon));
  CHECK(!mitcad::isSoftwareRenderer(QStringLiteral("Mesa Intel(R) UHD Graphics 620 (KBL GT2)")));
  CHECK(!mitcad::isSoftwareRenderer(QStringLiteral("D3D12 (NVIDIA GeForce RTX 3060)")));
  CHECK(!mitcad::isSoftwareRenderer(QStringLiteral("virgl (NVIDIA GeForce RTX 3060/PCIe/SSE2)")));
  CHECK(!mitcad::isSoftwareRenderer(QString()));
}

void choiceTests() {
  bool software = true;
  int offered = 0;

  // The reported case: the default display on llvmpipe, the graphics
  // card's device first, Mesa's software device and surfaceless platform
  // after it. The graphics card, and nothing tried after it.
  CHECK(choose({llvmpipe, nvidia, llvmpipe, llvmpipe}, software, offered) == 1);
  CHECK(!software);
  CHECK(offered == 2);

  // Mesa's software device listed before the graphics card's.
  CHECK(choose({llvmpipe, llvmpipe, nvidia, llvmpipe}, software, offered) == 2);
  CHECK(!software);
  CHECK(offered == 3);

  // The default display not made, a software device first.
  CHECK(choose({QString(), llvmpipe, nvidia}, software, offered) == 2);
  CHECK(!software);

  // A graphics card as the default display stays the choice; nothing else
  // is tried.
  CHECK(choose({radeon, nvidia, llvmpipe}, software, offered) == 0);
  CHECK(!software);
  CHECK(offered == 1);

  // No graphics card: the first software renderer draws.
  CHECK(choose({llvmpipe, llvmpipe, QStringLiteral("softpipe")}, software, offered) == 0);
  CHECK(software);
  CHECK(offered == 3);
  CHECK(choose({QString(), QString(), llvmpipe}, software, offered) == 2);
  CHECK(software);

  // Nothing made.
  CHECK(choose({QString(), QString()}, software, offered) == -1);
  CHECK(!software);
  CHECK(offered == 0);
}

void offersTests() {
  mitcad::ViewRendererChoice choice;
  CHECK(!choice.skipsSoftware());
  CHECK(choice.offer(0, llvmpipe) == Offer::Keep);
  CHECK(choice.chosen() == 0);
  CHECK(choice.software());
  // A software device is not worth a context once one is kept.
  CHECK(choice.skipsSoftware());
  CHECK(choice.offer(1, QStringLiteral("softpipe")) == Offer::Discard);
  CHECK(choice.chosen() == 0);
  CHECK(choice.offer(2, nvidia) == Offer::KeepAndStop);
  CHECK(choice.chosen() == 2);
  CHECK(!choice.software());
}

} // namespace

int viewRendererChoiceTests() {
  softwareNamesTests();
  choiceTests();
  offersTests();
  return failures;
}
MITCAD_UNIT_TEST(viewRendererChoiceTests);
