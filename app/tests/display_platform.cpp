// SPDX-License-Identifier: MIT
// Qt's platform plugin on Linux (mitcad#2031, framework/DisplayPlatform.hpp):
// Wayland in a Wayland session with X11 as Qt's fallback, X11 elsewhere,
// the user's QT_QPA_PLATFORM first; Qt's EGL integration on X11 when OCCT
// draws through EGL, never over the user's own; an OCCT built for GLX
// keeps X11 with Qt's default integration. The start-up line says which
// platform runs and why, a fallback included. Applying the choice sets
// only what it names; the environment is put back afterwards.
#include "UnitTests.hpp"
#include "framework/DisplayPlatform.hpp"

#include <cstdio>
#include <optional>

#include <QByteArray>
#include <QString>
#include <QtGlobal>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "display_platform.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// An environment variable as it was, put back when the test ends.
class KeptVariable {
public:
  explicit KeptVariable(const char* name)
      : m_name(name), m_set(qEnvironmentVariableIsSet(name)), m_value(qgetenv(name)) {}
  ~KeptVariable() {
    if (m_set) {
      qputenv(m_name, m_value);
    } else {
      qunsetenv(m_name);
    }
  }
  KeptVariable(const KeptVariable&) = delete;
  KeptVariable& operator=(const KeptVariable&) = delete;

private:
  const char* m_name;
  bool m_set;
  QByteArray m_value;
};

mitcad::DisplayEnvironment environment(const QString& platform, const QString& integration, const QString& wayland,
                                      bool optIn = true) {
  mitcad::DisplayEnvironment result;
  result.qtPlatform = platform;
  result.xcbGlIntegration = integration;
  result.waylandDisplay = wayland;
  result.waylandOptIn = optIn;
  return result;
}

void eglTests() {
  // A Wayland session without MITCAD_WAYLAND=1 (the default until mitcad#2031's
  // toolbar panel shows on Wayland): X11 through XWayland, with the EGL integration.
  {
    mitcad::DisplayPlatformChoice x11 =
        mitcad::chooseDisplayPlatform(environment(QString(), QString(), QStringLiteral("wayland-0"), false), true);
    CHECK(x11.platform == QStringLiteral("xcb"));
    CHECK(x11.xcbGlIntegration == QStringLiteral("xcb_egl"));
    CHECK(!x11.waylandFirst);
  }
  // A Wayland session with MITCAD_WAYLAND=1: Wayland first, X11 (XWayland) as Qt's fallback,
  // which needs the EGL integration.
  mitcad::DisplayPlatformChoice choice =
      mitcad::chooseDisplayPlatform(environment(QString(), QString(), QStringLiteral("wayland-0")), true);
  CHECK(choice.platform == QStringLiteral("wayland;xcb"));
  CHECK(choice.xcbGlIntegration == QStringLiteral("xcb_egl"));
  CHECK(choice.waylandFirst);
  CHECK(mitcad::displayPlatformDescription(choice, QStringLiteral("wayland")) ==
        QStringLiteral("wayland (a Wayland session: WAYLAND_DISPLAY wayland-0)"));
  // The Wayland platform did not start (no plugin, no compositor): the
  // line says Qt fell back, and why it tried.
  CHECK(mitcad::displayPlatformDescription(choice, QStringLiteral("xcb")) ==
        QStringLiteral("xcb (the Wayland platform did not start; Qt fell back to X11 (a Wayland session: "
                       "WAYLAND_DISPLAY wayland-0); OpenGL through xcb_egl)"));

  // An X11 session, the UI tests' Xvfb (ui-test-lib.sh unsets
  // WAYLAND_DISPLAY): X11 with the EGL integration.
  choice = mitcad::chooseDisplayPlatform(environment(QString(), QString(), QString()), true);
  CHECK(choice.platform == QStringLiteral("xcb"));
  CHECK(choice.xcbGlIntegration == QStringLiteral("xcb_egl"));
  CHECK(!choice.waylandFirst);
  CHECK(mitcad::displayPlatformDescription(choice, QStringLiteral("xcb")) ==
        QStringLiteral("xcb (no Wayland session: WAYLAND_DISPLAY is not set; OpenGL through xcb_egl)"));

  // The user's platform wins, also in a Wayland session; on X11 still
  // the EGL integration.
  choice = mitcad::chooseDisplayPlatform(
      environment(QStringLiteral("xcb"), QString(), QStringLiteral("wayland-0")), true);
  CHECK(choice.platform.isEmpty());
  CHECK(choice.xcbGlIntegration == QStringLiteral("xcb_egl"));
  CHECK(mitcad::displayPlatformDescription(choice, QStringLiteral("xcb")) ==
        QStringLiteral("xcb (QT_QPA_PLATFORM xcb; OpenGL through xcb_egl)"));
  // With arguments, and in a list.
  choice = mitcad::chooseDisplayPlatform(
      environment(QStringLiteral("wayland;xcb:nograb"), QString(), QString()), true);
  CHECK(choice.platform.isEmpty());
  CHECK(choice.xcbGlIntegration == QStringLiteral("xcb_egl"));
  // No X11 in it: no integration of X11's.
  choice = mitcad::chooseDisplayPlatform(
      environment(QStringLiteral("wayland"), QString(), QStringLiteral("wayland-1")), true);
  CHECK(choice.platform.isEmpty());
  CHECK(choice.xcbGlIntegration.isEmpty());
  CHECK(mitcad::displayPlatformDescription(choice, QStringLiteral("wayland")) ==
        QStringLiteral("wayland (QT_QPA_PLATFORM wayland)"));
  // Headless runs (offscreen) are left alone.
  choice = mitcad::chooseDisplayPlatform(environment(QStringLiteral("offscreen"), QString(), QString()), true);
  CHECK(choice.platform.isEmpty());
  CHECK(choice.xcbGlIntegration.isEmpty());
  // The user's own integration wins too.
  choice = mitcad::chooseDisplayPlatform(environment(QString(), QStringLiteral("xcb_glx"), QString()), true);
  CHECK(choice.platform == QStringLiteral("xcb"));
  CHECK(choice.xcbGlIntegration.isEmpty());
  // The line names it with its variable (mitcad#5171: a report's "xcb
  // (QT_QPA_PLATFORM xcb)" did not tell which integration drew).
  CHECK(choice.environmentXcbGlIntegration == QStringLiteral("xcb_glx"));
  CHECK(mitcad::displayPlatformDescription(choice, QStringLiteral("xcb")) ==
        QStringLiteral("xcb (no Wayland session: WAYLAND_DISPLAY is not set; OpenGL through xcb_glx "
                       "(QT_XCB_GL_INTEGRATION))"));
  // Not on Wayland, where X11's integration is not used.
  CHECK(mitcad::displayPlatformDescription(
            mitcad::chooseDisplayPlatform(
                environment(QStringLiteral("wayland"), QStringLiteral("xcb_glx"), QStringLiteral("wayland-0")), true),
            QStringLiteral("wayland")) == QStringLiteral("wayland (QT_QPA_PLATFORM wayland)"));

  // The graphics check's start again on X11 with GLX after the EGL
  // integration failed it (GraphicsFallback: QT_QPA_PLATFORM xcb,
  // QT_XCB_GL_INTEGRATION xcb_glx, MITCAD_GRAPHICS_TRIED xcb_egl): the
  // line the report of mitcad#5171 had up to its brackets, which now name
  // the integration and the start again.
  mitcad::DisplayEnvironment restarted =
      environment(QStringLiteral("xcb"), QStringLiteral("xcb_glx"), QStringLiteral("wayland-0"), false);
  restarted.graphicsTried = QStringLiteral("xcb_egl");
  choice = mitcad::chooseDisplayPlatform(restarted, true);
  CHECK(choice.platform.isEmpty());
  CHECK(choice.xcbGlIntegration.isEmpty());
  CHECK(choice.graphicsTried == QStringLiteral("xcb_egl"));
  CHECK(mitcad::displayPlatformDescription(choice, QStringLiteral("xcb")) ==
        QStringLiteral("xcb (QT_QPA_PLATFORM xcb; OpenGL through xcb_glx (QT_XCB_GL_INTEGRATION); started again "
                       "after the graphics check failed on xcb_egl)"));
  // Native Wayland after both X11 options failed.
  restarted = environment(QStringLiteral("wayland;xcb"), QStringLiteral("xcb_glx"), QStringLiteral("wayland-0"));
  restarted.graphicsTried = QStringLiteral("xcb_egl,xcb_glx");
  CHECK(mitcad::displayPlatformDescription(mitcad::chooseDisplayPlatform(restarted, true),
                                           QStringLiteral("wayland")) ==
        QStringLiteral("wayland (QT_QPA_PLATFORM wayland;xcb; started again after the graphics check failed on "
                       "xcb_egl and xcb_glx)"));
  // Started again for the graphics card (mitcad#8086): not a failure; and back
  // on Qt's EGL integration where GLX then failed.
  restarted = environment(QStringLiteral("xcb"), QStringLiteral("xcb_glx"), QString(), false);
  restarted.graphicsTried = QStringLiteral("graphics_card");
  CHECK(mitcad::displayPlatformDescription(mitcad::chooseDisplayPlatform(restarted, true), QStringLiteral("xcb")) ==
        QStringLiteral("xcb (QT_QPA_PLATFORM xcb; OpenGL through xcb_glx (QT_XCB_GL_INTEGRATION); started again to "
                       "draw the 3D view on the graphics card)"));
  const auto back = mitcad::graphicsFallback(QStringLiteral("xcb"), QStringLiteral("xcb_glx"), false,
                                             {QStringLiteral("graphics_card")});
  CHECK(back && back->key == QStringLiteral("xcb_egl"));
}

void glxTests() {
  // An OCCT built for GLX: X11 also in a Wayland session, Qt's default
  // integration.
  mitcad::DisplayPlatformChoice choice =
      mitcad::chooseDisplayPlatform(environment(QString(), QString(), QStringLiteral("wayland-0")), false);
  CHECK(choice.platform == QStringLiteral("xcb"));
  CHECK(choice.xcbGlIntegration.isEmpty());
  CHECK(!choice.waylandFirst);
  CHECK(mitcad::displayPlatformDescription(choice, QStringLiteral("xcb")) ==
        QStringLiteral("xcb (OCCT draws through GLX, which needs X11)"));
  choice = mitcad::chooseDisplayPlatform(environment(QStringLiteral("offscreen"), QString(), QString()), false);
  CHECK(choice.platform.isEmpty());
  CHECK(choice.xcbGlIntegration.isEmpty());
}

void environmentTests() {
  const KeptVariable platform("QT_QPA_PLATFORM");
  const KeptVariable integration("QT_XCB_GL_INTEGRATION");
  const KeptVariable wayland("WAYLAND_DISPLAY");
  const KeptVariable optIn("MITCAD_WAYLAND");
  const KeptVariable tried(mitcad::kGraphicsTriedVariable);
  // The user's values applyDisplayPlatform keeps (mitcad#4099).
  const KeptVariable userPlatform("MITCAD_USER_QT_QPA_PLATFORM");
  const KeptVariable userIntegration("MITCAD_USER_QT_XCB_GL_INTEGRATION");

  // A Wayland session without the opt-in runs on X11 (XWayland).
  qunsetenv("QT_QPA_PLATFORM");
  qunsetenv("QT_XCB_GL_INTEGRATION");
  qunsetenv("MITCAD_WAYLAND");
  qunsetenv(mitcad::kGraphicsTriedVariable);
  qputenv("WAYLAND_DISPLAY", QByteArray("wayland-0"));
  mitcad::DisplayEnvironment read = mitcad::displayEnvironment();
  CHECK(!read.waylandOptIn);
  CHECK(read.graphicsTried.isEmpty());
  mitcad::applyDisplayPlatform(mitcad::chooseDisplayPlatform(read, true));
  CHECK(qgetenv("QT_QPA_PLATFORM") == QByteArray("xcb"));
  CHECK(qgetenv("QT_XCB_GL_INTEGRATION") == QByteArray("xcb_egl"));

  // MITCAD_WAYLAND=1 opts in to native Wayland.
  qunsetenv("QT_QPA_PLATFORM");
  qunsetenv("QT_XCB_GL_INTEGRATION");
  qputenv("MITCAD_WAYLAND", QByteArray("1"));
  read = mitcad::displayEnvironment();
  CHECK(read.qtPlatform.isEmpty());
  CHECK(read.xcbGlIntegration.isEmpty());
  CHECK(read.waylandDisplay == QStringLiteral("wayland-0"));
  CHECK(read.waylandOptIn);
  mitcad::applyDisplayPlatform(mitcad::chooseDisplayPlatform(read, true));
  CHECK(qgetenv("QT_QPA_PLATFORM") == QByteArray("wayland;xcb"));
  CHECK(qgetenv("QT_XCB_GL_INTEGRATION") == QByteArray("xcb_egl"));

  // A choice that names nothing changes nothing.
  qputenv("QT_QPA_PLATFORM", QByteArray("offscreen"));
  qunsetenv("QT_XCB_GL_INTEGRATION");
  mitcad::applyDisplayPlatform(mitcad::chooseDisplayPlatform(mitcad::displayEnvironment(), true));
  CHECK(qgetenv("QT_QPA_PLATFORM") == QByteArray("offscreen"));
  CHECK(!qEnvironmentVariableIsSet("QT_XCB_GL_INTEGRATION"));

  // A start again of the graphics check reads the options tried
  // (mitcad#5171).
  qputenv(mitcad::kGraphicsTriedVariable, QByteArray("xcb_egl"));
  CHECK(mitcad::displayEnvironment().graphicsTried == QStringLiteral("xcb_egl"));
}

// The start again when the window cannot draw with OpenGL (mitcad#2292):
// the first option not tried yet of X11 with the EGL integration, X11 with
// GLX, native Wayland (in a Wayland session only); nothing after an X11
// integration the user chose other than those; the note keeps each
// earlier start's.
void graphicsFallbackTests() {
  const QString xcb = QStringLiteral("xcb");
  const QString wl = QStringLiteral("wayland");
  const QString egl = QStringLiteral("xcb_egl");
  const QString glx = QStringLiteral("xcb_glx");
  CHECK(mitcad::graphicsOption(wl, egl) == wl);
  CHECK(mitcad::graphicsOption(xcb, egl) == egl);
  CHECK(mitcad::graphicsOption(xcb, QString()) == egl);
  CHECK(mitcad::graphicsOption(xcb, glx) == glx);
  CHECK(mitcad::graphicsOption(xcb, QStringLiteral("none")).isEmpty());
  CHECK(mitcad::graphicsOption(QStringLiteral("offscreen"), QString()).isEmpty());

  // The reported case (mitcad#2292): XWayland with the EGL integration in
  // a Wayland session, the window without an EGL surface: X11 with GLX
  // next, as 0.69 drew, not native Wayland (opt-in, mitcad#2031).
  const std::optional<mitcad::GraphicsFallback> toGlxInSession = mitcad::graphicsFallback(xcb, egl, true, {});
  CHECK(toGlxInSession.has_value());
  if (toGlxInSession) {
    CHECK(toGlxInSession->key == glx);
    CHECK(toGlxInSession->platform == xcb);
    CHECK(toGlxInSession->xcbGlIntegration == glx);
    CHECK(toGlxInSession->description.contains(QStringLiteral("its own EGL context")));
  }
  // GLX failing after it in a Wayland session: native Wayland last.
  const std::optional<mitcad::GraphicsFallback> toWayland = mitcad::graphicsFallback(xcb, glx, true, {egl});
  CHECK(toWayland.has_value());
  if (toWayland) {
    CHECK(toWayland->key == wl);
    CHECK(toWayland->platform == QStringLiteral("wayland;xcb"));
    CHECK(toWayland->xcbGlIntegration.isEmpty());
  }
  // Native Wayland chosen by MITCAD_WAYLAND=1 failing: X11 with EGL first,
  // then GLX.
  const std::optional<mitcad::GraphicsFallback> toEgl = mitcad::graphicsFallback(wl, egl, true, {});
  CHECK(toEgl.has_value());
  if (toEgl) {
    CHECK(toEgl->key == egl);
    CHECK(toEgl->platform == xcb);
    CHECK(toEgl->xcbGlIntegration == egl);
  }
  const std::optional<mitcad::GraphicsFallback> afterWayland = mitcad::graphicsFallback(wl, egl, true, {egl});
  CHECK(afterWayland.has_value() && afterWayland->key == glx);
  // An X11 session: GLX after the EGL integration, never Wayland.
  const std::optional<mitcad::GraphicsFallback> toGlx = mitcad::graphicsFallback(xcb, QString(), false, {});
  CHECK(toGlx.has_value());
  if (toGlx) {
    CHECK(toGlx->key == glx);
    CHECK(toGlx->platform == xcb);
    CHECK(toGlx->xcbGlIntegration == glx);
  }
  // Nothing left.
  CHECK(!mitcad::graphicsFallback(xcb, glx, false, {egl}).has_value());
  CHECK(!mitcad::graphicsFallback(xcb, glx, true, {egl, wl}).has_value());
  CHECK(!mitcad::graphicsFallback(wl, egl, true, {egl, glx}).has_value());
  CHECK(!mitcad::graphicsFallback(xcb, QStringLiteral("none"), true, {}).has_value());
  CHECK(!mitcad::graphicsFallback(QStringLiteral("offscreen"), QString(), true, {}).has_value());

  if (toWayland && toGlx) {
    const QString first = mitcad::graphicsFallbackNote(QString(), QStringLiteral("no surface"), *toGlx);
    CHECK(first == QStringLiteral("no surface; started again on X11 with GLX, the 3D view through its own EGL "
                                  "context"));
    const QString second = mitcad::graphicsFallbackNote(first, QStringLiteral("no context"), *toWayland);
    CHECK(second == first + QStringLiteral("; then no context; started again on native Wayland"));
  }

  // The note is read back from the environment by the next start.
  const KeptVariable note(mitcad::kGraphicsFallbackVariable);
  qunsetenv(mitcad::kGraphicsFallbackVariable);
  CHECK(mitcad::graphicsStartFailure().isEmpty());
  qputenv(mitcad::kGraphicsFallbackVariable, QByteArray("no context"));
  CHECK(mitcad::graphicsStartFailure() == QStringLiteral("no context"));
  CHECK(mitcad::kGraphicsRestartLimit == 2);
}

} // namespace

int displayPlatformTests() {
  eglTests();
  glxTests();
  environmentTests();
  graphicsFallbackTests();
  return failures;
}
MITCAD_UNIT_TEST(displayPlatformTests);
