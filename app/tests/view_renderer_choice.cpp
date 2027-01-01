// SPDX-License-Identifier: MIT
// The 3D view's own EGL context's display where Qt composes the window with
// GLX (mitcad#3052, GitHub mitcad/Mitcad#1022,
// framework/ViewRendererChoice.hpp): ViewEglContext::make offers each
// context it made, in the order tried (the default display, every EGL
// device, Mesa's surfaceless platform). The reported case: the default
// display on Mesa's llvmpipe, the graphics card's EGL device after it; and
// the same with Mesa's software device listed before the graphics card's.
// A graphics card as the default display stays the choice; with no
// graphics card the first software renderer draws. And a launch with a render
// offload (mitcad#8180): the card it asks for, and the window's id as EGL takes it.
#include "UnitTests.hpp"
#include "framework/DisplayPlatform.hpp"
#include "framework/GraphicsEnvironment.hpp"
#include "framework/ViewRendererChoice.hpp"
#include "framework/X11WindowSurface.hpp"

#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>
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

// The reported start (mitcad#8086, GitHub mitcad/Mitcad#2133): the window on
// Qt's X11 EGL display draws on llvmpipe, and an EGL device answers with the
// Quadro K4100M (4.6.0 NVIDIA 470.256.02). `displays` as choose() takes them.
bool startsAgain(const mitcad::GraphicsCardStart& start, const std::vector<QString>& displays) {
  bool software = false;
  int offered = 0;
  const int chosen = choose(displays, software, offered);
  return mitcad::startsAgainForGraphicsCard(start, chosen >= 0, software);
}

void graphicsCardStartTests() {
  const QString quadro = QStringLiteral("Quadro K4100M/PCIe/SSE2");
  mitcad::GraphicsCardStart start;
  start.windowRenderer = llvmpipe;
  CHECK(startsAgain(start, {llvmpipe, quadro, llvmpipe}));
  // Only software renderers, or no display at all: the window's draws.
  CHECK(!startsAgain(start, {llvmpipe, llvmpipe, llvmpipe}));
  CHECK(!startsAgain(start, {QString()}));
  // Once in a run.
  mitcad::GraphicsCardStart again = start;
  again.tried = true;
  CHECK(!startsAgain(again, {llvmpipe, quadro}));
  // The user's own choice of a renderer.
  mitcad::GraphicsCardStart asked = start;
  asked.alwaysSoftware = QStringLiteral("1");
  CHECK(!startsAgain(asked, {llvmpipe, quadro}));
  asked.alwaysSoftware = QStringLiteral("0");
  CHECK(startsAgain(asked, {llvmpipe, quadro}));
  asked = start;
  asked.eglVendorFiles = QStringLiteral("/usr/share/glvnd/egl_vendor.d/50_mesa.json");
  CHECK(!startsAgain(asked, {llvmpipe, quadro}));
  asked = start;
  asked.xcbGlIntegration = QStringLiteral("xcb_egl");
  CHECK(!startsAgain(asked, {llvmpipe, quadro}));
  // A window on a graphics card, and one not on Qt's X11 EGL display.
  mitcad::GraphicsCardStart other = start;
  other.windowRenderer = radeon;
  CHECK(!startsAgain(other, {radeon, quadro}));
  other.windowRenderer.clear();
  CHECK(!startsAgain(other, {llvmpipe, quadro}));
}

// The reported Wayland session (mitcad#8159, GitHub mitcad/Mitcad#2161): Qt runs on
// XWayland with its EGL integration, whose display answers with llvmpipe, and
// both cards have an EGL device.
void waylandSessionTests() {
  const QString intel = QStringLiteral("Mesa Intel(R) HD Graphics 610 (KBL GT2)");
  const QString geforce = QStringLiteral("NVIDIA GeForce GTX 1050/PCIe/SSE2");
  mitcad::DisplayEnvironment environment;
  environment.waylandDisplay = QStringLiteral("wayland-0");
  const mitcad::DisplayPlatformChoice platform = mitcad::chooseDisplayPlatform(environment, true);
  CHECK(platform.platform == QLatin1String("xcb") && platform.xcbGlIntegration == QLatin1String("xcb_egl"));
  mitcad::GraphicsCardStart start;
  start.windowRenderer = llvmpipe;
  start.xcbGlIntegration = platform.environmentXcbGlIntegration; // as main.cpp fills it
  CHECK(startsAgain(start, {llvmpipe, intel, geforce, llvmpipe}));
  CHECK(startsAgain(start, {llvmpipe, llvmpipe, geforce, intel}));
  CHECK(mitcad::graphicsCardFallback().platform == QLatin1String("xcb"));
  CHECK(!startsAgain(start, {llvmpipe, llvmpipe}));
  start.alwaysSoftware = QStringLiteral("1");
  CHECK(!startsAgain(start, {llvmpipe, intel, geforce}));
  // QT_XCB_GL_INTEGRATION from the user is kept in that session too.
  environment.xcbGlIntegration = QStringLiteral("xcb_egl");
  start.alwaysSoftware.clear();
  start.xcbGlIntegration = mitcad::chooseDisplayPlatform(environment, true).environmentXcbGlIntegration;
  CHECK(!startsAgain(start, {llvmpipe, intel, geforce}));
}

// The reported launch (mitcad#8180, GitHub mitcad/Mitcad#2161): prime-run on a laptop
// whose default display and first EGL device are Intel's, NVIDIA's after them.
struct Candidate {
  QString renderer;
  QString vendor;
  QString card;
};

int chooseFor(const mitcad::RenderOffload& offload, const std::vector<Candidate>& candidates, bool& software) {
  mitcad::ViewRendererChoice choice(offload);
  for (std::size_t index = 0; index < candidates.size(); ++index) {
    const Candidate& candidate = candidates[index];
    if (choice.offer(static_cast<int>(index), candidate.renderer, candidate.vendor, candidate.card) ==
        Offer::KeepAndStop) {
      break;
    }
  }
  software = choice.software();
  return choice.chosen();
}

void renderOffloadTests() {
  const QString mesaVendor = QStringLiteral("Mesa");
  const Candidate intelDefault{QStringLiteral("Mesa Intel(R) HD Graphics 610 (KBL GT1)"), QStringLiteral("Intel"),
                               QString()};
  const Candidate intelDevice{intelDefault.renderer, intelDefault.vendor, QStringLiteral("card0")};
  const Candidate geforce{QStringLiteral("NVIDIA GeForce GTX 1050/PCIe/SSE2"), QStringLiteral("NVIDIA Corporation"),
                          QStringLiteral("card1")};
  const Candidate software{llvmpipe, mesaVendor, QString()};
  std::vector<mitcad::GraphicsCard> cards(2);
  cards[0].name = QStringLiteral("card0");
  cards[0].bootDisplay = true;
  cards[0].address = QStringLiteral("0000:00:02.0");
  cards[0].ids = QStringLiteral("8086:5902");
  cards[1].name = QStringLiteral("card1");
  cards[1].address = QStringLiteral("0000:01:00.0");
  cards[1].ids = QStringLiteral("10DE:1C8D");

  const std::vector<Candidate> laptop{intelDefault, intelDevice, geforce};
  bool onSoftware = true;
  mitcad::OffloadLaunch prime;
  prime.nvOffload = QStringLiteral("1");
  prime.glxVendor = QStringLiteral("nvidia");
  const mitcad::RenderOffload nvidiaOffload = mitcad::renderOffload(prime, cards);
  CHECK(chooseFor(nvidiaOffload, laptop, onSoftware) == 2);
  CHECK(!onSoftware);
  // Not asked for, or another renderer the user's own choice: the first card.
  CHECK(chooseFor(mitcad::renderOffload(mitcad::OffloadLaunch(), cards), laptop, onSoftware) == 0);
  mitcad::OffloadLaunch vendorAlone;
  vendorAlone.glxVendor = QStringLiteral("nvidia");
  CHECK(!mitcad::renderOffload(vendorAlone, cards).asked());
  for (QString mitcad::OffloadLaunch::*own :
       {&mitcad::OffloadLaunch::alwaysSoftware, &mitcad::OffloadLaunch::eglVendorFiles,
        &mitcad::OffloadLaunch::xcbGlIntegration}) {
    mitcad::OffloadLaunch kept = prime;
    kept.*own = QStringLiteral("1");
    CHECK(!mitcad::renderOffload(kept, cards).asked());
  }
  // The card asked for does not answer: the first graphics card, also after a
  // software renderer; the first software renderer where there is no other.
  CHECK(chooseFor(nvidiaOffload, {software, intelDefault, intelDevice}, onSoftware) == 1);
  CHECK(!onSoftware);
  CHECK(chooseFor(nvidiaOffload, {software, software}, onSoftware) == 0);
  CHECK(onSoftware);

  // Mesa's DRI_PRIME, in each of its forms.
  for (const char* value : {"1", "1!", "pci-0000_01_00_0", "10de:1c8d"}) {
    mitcad::OffloadLaunch dri;
    dri.driPrime = QString::fromLatin1(value);
    CHECK(chooseFor(mitcad::renderOffload(dri, cards), laptop, onSoftware) == 2);
  }
  mitcad::OffloadLaunch dri;
  dri.driPrime = QStringLiteral("0");
  CHECK(!mitcad::renderOffload(dri, cards).asked());
  // A card that this computer does not have.
  dri.driPrime = QStringLiteral("2");
  CHECK(chooseFor(mitcad::renderOffload(dri, cards), laptop, onSoftware) == 0);
}

// EGL's side of the reported launch: a driver that reads a whole Window at the
// pointer it is given, as NVIDIA's does.
unsigned long readWindow(int, int, void* nativeWindow, const int*) {
  unsigned long window = 0;
  std::memcpy(&window, nativeWindow, sizeof(window));
  return window;
}

void windowIdTests() {
  // Qt's 32-bit id with another member behind it: read as a Window it is an
  // id above 32 bits, of no window.
  const std::uint32_t members[2] = {0x0460000aU, 0x0460000bU};
  const int* const attributes = nullptr;
  CHECK(mitcad::createX11WindowSurface(&readWindow, 0, 0, members, attributes) == 0x0460000aUL);
  // A caller that passes a Window already.
  const unsigned long window = 0x0460000aUL;
  CHECK(mitcad::createX11WindowSurface(&readWindow, 0, 0, &window, attributes) == window);
}

} // namespace

int viewRendererChoiceTests() {
  softwareNamesTests();
  choiceTests();
  offersTests();
  graphicsCardStartTests();
  waylandSessionTests();
  renderOffloadTests();
  windowIdTests();
  return failures;
}
MITCAD_UNIT_TEST(viewRendererChoiceTests);
