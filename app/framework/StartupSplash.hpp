// SPDX-License-Identifier: MIT
#pragma once

// The splash screen (mitcad#8097): MitCad's icon and "Starting MitCad…" in a
// small window of its own while the first window is built, so that a slow
// start is seen and MitCad is not started a second time. main.cpp decides
// whether a start shows one (splashSkipped, StartupTimes.hpp).
//
// It blocks nothing, has no shortest time and goes with the first presented
// window, or with the start when that ends early. A dialog of the start (a
// question or an error of the launch file) takes its place while it is open,
// so the splash never covers one.
//
// Logs (for the UI tests): "Splash screen: shown", "Splash screen: closed".

#include <QPointer>
#include <QWidget>

namespace mitcad {

class StartupSplash : public QWidget {
  Q_OBJECT

public:
  StartupSplash();
  ~StartupSplash() override;

  // Shows it and has it drawn before this returns: what follows keeps the
  // event loop from drawing it.
  void present();
  // A second start asked for MitCad: the splash, or the dialog open in its
  // place, in front.
  void bringToFront();
  // The first window shows.
  void finish();

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  bool m_finished = false;
};

} // namespace mitcad
