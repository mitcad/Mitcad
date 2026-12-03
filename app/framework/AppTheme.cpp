// SPDX-License-Identifier: MIT
#include "AppTheme.hpp"

#include <QApplication>
#include <QColor>
#include <QCoreApplication>
#include <QEvent>
#include <QGuiApplication>
#include <QObject>
#include <QPalette>
#include <QSettings>
#include <QString>
#include <QStyleHints>
#include <QTimer>
#include <QWidget>
#include <QWindow>
#include <QtLogging>

#include "../platform/WindowsTheme.hpp"
#include "Theme.hpp"

namespace mitcad {
namespace {

const QString kThemeKey = QStringLiteral("appearance/theme");

// How long the platform has to change its palette after a request before
// MitCad sets its own: its theme change comes as an event of the window
// system, after the request returns.
constexpr int kSettleMs = 250;

struct ThemeState {
  ThemeChoice choice = ThemeChoice::System;
  bool ownPalette = false; // MitCad's palette set over the platform's
  bool pending = false;    // a choice waits for the platform's palette
  // MitCad's own palette set at start, before the first window, while the
  // platform had not answered yet (mitcad#2922): the platform's again once
  // its palette is as wanted.
  bool provisional = false;
  int generation = 0; // the latest choice applied, for its timer
  bool watching = false;
  // The choice is a test's (applyTestColorScheme): logged as the scheme
  // in effect, and MitCad's own palette only where `testOwnPalette`.
  bool test = false;
  bool testOwnPalette = true;
};

ThemeState& state() {
  static ThemeState current;
  return current;
}

QString schemeName(bool dark) { return dark ? QStringLiteral("dark") : QStringLiteral("light"); }

QString ownPaletteLog(bool wanted, bool platformDark) {
  return QStringLiteral("Theme: %1 (preference; MitCad's own palette, window %2 over the platform's %3 one)")
      .arg(schemeName(wanted), themePalette(wanted).color(QPalette::Window).name(), schemeName(platformDark));
}

// The start's own palette (ThemeState::provisional) against the platform:
// once the platform's scheme is the one wanted, its palette is tried under
// it, and kept when it is as wanted; otherwise MitCad's own goes back before
// anything is painted. `deadline`: the platform's time is up, and MitCad's
// own palette stays.
void settleProvisional(bool wanted, bool deadline) {
  ThemeState& current = state();
  const Qt::ColorScheme scheme = QGuiApplication::styleHints()->colorScheme();
  if (scheme == (wanted ? Qt::ColorScheme::Dark : Qt::ColorScheme::Light)) {
    // Windows 10's path sets its own palette for the app mode once more.
    QApplication::setPalette(QPalette());
    win::followAppColorSchemeAgain();
    if (isDarkTheme() == wanted) {
      current.ownPalette = false;
      current.provisional = false;
      current.pending = false;
      qInfo().noquote() << QStringLiteral("Theme: %1 (preference)").arg(schemeName(wanted));
      return;
    }
    QApplication::setPalette(themePalette(wanted));
  }
  if (!deadline) {
    return;
  }
  // The platform's palette is the other scheme: not tried (its scheme is
  // not the one wanted), or tried and not as wanted.
  current.provisional = false;
  current.pending = false;
  qInfo().noquote() << ownPaletteLog(wanted, !wanted);
}

// The palette now against the choice waiting; `deadline`: the platform's
// time is up, so a palette that is not as wanted is replaced by MitCad's
// own, and System's palette is the platform's answer.
void settle(bool deadline) {
  ThemeState& current = state();
  if (!current.pending) {
    return;
  }
  if (current.provisional && current.choice != ThemeChoice::System) {
    settleProvisional(current.choice == ThemeChoice::Dark, deadline);
    return;
  }
  const bool dark = isDarkTheme();
  if (current.choice == ThemeChoice::System) {
    if (deadline) {
      current.pending = false;
      qInfo().noquote() << QStringLiteral("Theme: system (%1)").arg(schemeName(dark));
    }
    return;
  }
  const bool wanted = current.choice == ThemeChoice::Dark;
  if (dark == wanted) {
    current.pending = false;
    if (current.test) {
      qInfo().noquote() << QStringLiteral("Colour scheme in effect: %1 (the platform's palette)").arg(schemeName(wanted));
    } else {
      qInfo().noquote() << QStringLiteral("Theme: %1 (preference)").arg(schemeName(wanted));
    }
    return;
  }
  if (!deadline) {
    return;
  }
  current.pending = false;
  if (current.test && !current.testOwnPalette) {
    qInfo().noquote() << QStringLiteral("Colour scheme in effect: %1 (the platform did not switch to %2)")
                             .arg(schemeName(dark), schemeName(wanted));
    return;
  }
  const QPalette palette = themePalette(wanted);
  QApplication::setPalette(palette);
  current.ownPalette = true;
  if (current.test) {
    qInfo().noquote() << QStringLiteral("Colour scheme in effect: %1 (MitCad's own palette, window %2 over the platform's %3 one)")
                             .arg(schemeName(wanted), palette.color(QPalette::Window).name(), schemeName(dark));
    return;
  }
  qInfo().noquote() << ownPaletteLog(wanted, dark);
}

// Once: a change of the platform's scheme may settle a waiting choice
// early, after the other reactions to it (Windows 10's path sets its
// palette in its own, connected before).
void watch() {
  ThemeState& current = state();
  if (current.watching) {
    return;
  }
  current.watching = true;
  QObject::connect(QGuiApplication::styleHints(), &QStyleHints::colorSchemeChanged, qApp,
                   [] { QTimer::singleShot(0, qApp, [] { settle(false); }); });
}

// The choice asked of the platform, settled by `settle` once the platform
// answers or its time is up; `test`: a test's (applyTestColorScheme).
void apply(ThemeChoice choice, bool test) {
  ThemeState& current = state();
  watch();
  current.choice = choice;
  current.test = test;
  current.provisional = false;
  if (current.ownPalette) {
    // The platform's palette under it again; Windows 10's path sets its
    // own for the app mode once more.
    current.ownPalette = false;
    QApplication::setPalette(QPalette());
    win::followAppColorSchemeAgain();
  }
  QStyleHints* hints = QGuiApplication::styleHints();
  if (choice == ThemeChoice::System) {
    hints->unsetColorScheme();
  } else {
    hints->setColorScheme(choice == ThemeChoice::Dark ? Qt::ColorScheme::Dark : Qt::ColorScheme::Light);
  }
  current.pending = true;
  const int generation = ++current.generation;
  settle(false);
  // The platform's time counts from when the event loop runs: at start the
  // first window is made first, and the theme change waits for the loop.
  QTimer::singleShot(0, qApp, [generation] {
    QTimer::singleShot(kSettleMs, qApp, [generation] {
      if (generation == state().generation) {
        settle(true);
      }
    });
  });
}

// How long a shown top-level may stay unexposed before the first frame's
// theme is logged without a paint: Qt never exposes a window in Windows'
// session 0 (the Windows UI tests over SSH), where nothing paints it for
// the screen (mitcad#3145). A window on a desktop is exposed long before.
constexpr int kUnexposedFrameMs = 2000;

// logThemeAtFirstFrame: the first paint of the document window or of a
// widget in it while its top-level is exposed, seen by an application event
// filter until then; the window's palette then is the one the first frame
// is drawn with. Where the top-level, once shown, stays unexposed, the
// palette it would be drawn with then.
class FirstFrameTheme : public QObject {
public:
  explicit FirstFrameTheme(QWidget* window) : QObject(window), m_window(window) {
    m_unexposed.setSingleShot(true);
    m_unexposed.setInterval(kUnexposedFrameMs);
    connect(&m_unexposed, &QTimer::timeout, this, [this] {
      const QWidget* top = m_window->window();
      const QWindow* surface = top->windowHandle();
      if (!m_done && top->isVisible() && (surface == nullptr || !surface->isExposed())) {
        logTheme();
      }
    });
    qApp->installEventFilter(this);
  }

  bool eventFilter(QObject* watched, QEvent* event) override {
    if (m_done || !watched->isWidgetType()) {
      return false;
    }
    // The document window's top-level shown (the window itself or the
    // document frame it is a page of): the wait for an unexposed one.
    if (event->type() == QEvent::Show) {
      const auto* shown = static_cast<QWidget*>(watched);
      if (shown->isWindow() && (shown == m_window || shown->isAncestorOf(m_window))) {
        m_unexposed.start();
      }
      return false;
    }
    if (event->type() != QEvent::Paint) {
      return false;
    }
    // The document window or a widget in it: the window may be a page of a
    // document frame (DocumentFrame), whose top-level window() is the frame.
    const auto* painted = static_cast<QWidget*>(watched);
    if (painted != m_window && !m_window->isAncestorOf(painted)) {
      return false;
    }
    // A paint for the screen: the 3D view renders while the window is being
    // shown, before its top-level is exposed and before the widgets after it
    // are visible; that is not yet a frame.
    const QWindow* surface = painted->window()->windowHandle();
    if (surface == nullptr || !surface->isExposed()) {
      return false;
    }
    logTheme();
    return false;
  }

private:
  void logTheme() {
    m_done = true;
    m_unexposed.stop();
    qApp->removeEventFilter(this);
    const QPalette palette = m_window->palette();
    // Shown as MainWindow::startPageShown decides: not hidden.
    const QWidget* startPage = m_window->findChild<QWidget*>(QStringLiteral("startPage"));
    const bool startPageShown = startPage != nullptr && !startPage->isHidden();
    qInfo().noquote() << QStringLiteral("Theme at the first frame: %1 (window %2, %3)")
                             .arg(schemeName(isDarkPalette(palette)), palette.color(QPalette::Window).name(),
                                  startPageShown ? QStringLiteral("the Start page shown")
                                                 : QStringLiteral("the document shown"));
    deleteLater();
  }

  QWidget* m_window;
  QTimer m_unexposed;
  bool m_done = false;
};

} // namespace

ThemeChoice themePreference() { return themeChoiceFromName(QSettings().value(kThemeKey).toString()); }

void setThemePreference(ThemeChoice choice) { QSettings().setValue(kThemeKey, themeChoiceName(choice)); }

QString themeChoiceName(ThemeChoice choice) {
  switch (choice) {
  case ThemeChoice::Light:
    return QStringLiteral("light");
  case ThemeChoice::Dark:
    return QStringLiteral("dark");
  case ThemeChoice::System:
    break;
  }
  return QStringLiteral("system");
}

ThemeChoice themeChoiceFromName(const QString& name) {
  if (name == QLatin1String("light")) {
    return ThemeChoice::Light;
  }
  if (name == QLatin1String("dark")) {
    return ThemeChoice::Dark;
  }
  return ThemeChoice::System;
}

void startThemePreference() {
  const ThemeChoice choice = themePreference();
  if (choice != ThemeChoice::System) {
    applyThemePreference(choice);
    ThemeState& current = state();
    if (current.pending) {
      // The platform's palette is not as wanted yet (mitcad#2922, GitHub
      // mitcad/Mitcad#944): it answers the request with an event once the
      // loop runs, or keeps its own. No window exists yet: MitCad's own
      // palette from the first frame on, the platform's once it follows.
      const bool wanted = choice == ThemeChoice::Dark;
      QApplication::setPalette(themePalette(wanted));
      current.ownPalette = true;
      current.provisional = true;
      qInfo().noquote() << QStringLiteral("Theme: %1 at start, MitCad's own palette until the platform's follows")
                               .arg(schemeName(wanted));
    }
    return;
  }
  // The platform's scheme, as before the preference: nothing asked.
  state().choice = choice;
  qInfo().noquote() << QStringLiteral("Theme: system (%1)").arg(schemeName(isDarkTheme()));
}

void applyThemePreference(ThemeChoice choice) { apply(choice, false); }

void applyTestColorScheme(bool dark) {
  // Qt's Windows and macOS platform themes follow the request themselves
  // (their tests compare the platform's own dark palette); on Linux Qt's
  // GTK theme does not always (mitcad#2404: under Xvfb with the caller's
  // desktop session the palette stayed light), and its generic theme has
  // no dark palette at all.
#if defined(Q_OS_WIN) || defined(Q_OS_MACOS)
  state().testOwnPalette = false;
#else
  state().testOwnPalette = true;
#endif
  apply(dark ? ThemeChoice::Dark : ThemeChoice::Light, true);
}

void logThemeAtFirstFrame(QWidget* window) {
  if (window != nullptr) {
    new FirstFrameTheme(window);
  }
}

} // namespace mitcad
