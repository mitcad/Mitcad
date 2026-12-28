// SPDX-License-Identifier: MIT
// The macOS Settings window over a design in the system's full screen
// (mitcad#7289, GitHub mitcad/Mitcad#2014). A full-screen window has a Space
// of its own, and Qt gives every ordinary window a full screen of its own as
// well: Settings opened from a full-screen design got a new Space and the
// system switched to it. While its design is in full screen, Settings is
// that window's auxiliary window instead, still modeless: shown in the same
// Space, above the design, which stays in use. Outside full screen it is the
// ordinary window it always was.
//
// The design is a page that may move to another document window, so the
// window that shows it is looked up each time.
//
// The system's part is behind System (platform/MacChrome.hpp; nothing on
// other platforms), so that the unit test settings_full_screen runs the
// rest on plain widgets.
#pragma once

#include <functional>

#include <QObject>
#include <QPointer>

class QWidget;

namespace mitcad {

class SettingsFullScreen final : public QObject {
public:
  // `design` below is any widget of the design; its top-level window counts.
  struct System {
    // The design's window is in the system's full screen.
    std::function<bool(QWidget* design)> fullScreen;
    // Settings is on the design's screen, both in the Space now shown.
    std::function<bool(QWidget* settings, QWidget* design)> together;
    // Settings as an auxiliary window of a full screen, or as it was.
    std::function<void(QWidget* settings, bool on)> setAuxiliary;
    // Kept above the design's window and in its Space, until detached.
    std::function<void(QWidget* settings, QWidget* design)> attach;
    std::function<void(QWidget* settings)> detach;
    // mac::followSystemFullScreen.
    std::function<void(QWidget* design, QObject* context, std::function<void(bool on, bool ended)> changed)> follow;
  };
  static System system();

  // `settings`, whose parent is the design's page (none: nothing is done).
  // Owned by `settings`.
  explicit SettingsFullScreen(QWidget* settings, System system = SettingsFullScreen::system());

  // Settings is asked for while it may be open already, maybe in another
  // Space or on another screen: hidden there, so that the show() that
  // follows brings it to the design. Its page, controls and focus stay.
  void beforeShowAgain();
  // From its show event: its system window is there but not yet shown.
  void beforeShown();
  // Once it is shown.
  void afterShown();
  // Before it is hidden: a window hidden while attached could take the
  // design's window along.
  void beforeHidden();
  // Before the user's close hides it: the keyboard goes to the design it is
  // over, not to whichever window the system finds next, maybe in another
  // Space.
  void beforeClosed();

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  // The design's window, null without a design.
  QWidget* designWindow() const;
  // In full screen, or on its way in or out.
  bool overFullScreen() const;
  void systemChanged(bool on, bool ended);
  // The design moved to another document window.
  void designMoved();
  void attachNow();
  void release();
  // An ordinary window again, where the user is now.
  void showInDesignSpace();

  QWidget* m_settings;
  QPointer<QWidget> m_design; // the page, Settings' parent
  System m_system;
  bool m_auxiliary = false;     // an auxiliary window of a full screen now
  QPointer<QWidget> m_over;     // the document window it is that for
  QPointer<QWidget> m_attached; // the one it is attached to
  // The system's animation of the design's window in or out.
  bool m_entering = false;
  bool m_leaving = false;
  bool m_moveQueued = false;
};

} // namespace mitcad
