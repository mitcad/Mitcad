// SPDX-License-Identifier: MIT
#pragma once
// Alt+Shift + click in the 3D view picks a component (mitcad#8142), and where
// several keyboard languages are installed Windows changes the language when
// Alt+Shift is let go. It asks the window with the keyboard first
// (WM_INPUTLANGCHANGEREQUEST, which a program refuses by not handling it): the
// request that follows such a click is refused. Alt+Shift without a click
// changes the language as ever. Nothing to do on Linux and macOS.

#include <QAbstractNativeEventFilter>
#include <QByteArray>
#include <QElapsedTimer>
#include <QObject>

namespace mitcad {

class InputLanguageHold : public QObject, public QAbstractNativeEventFilter {
public:
  static InputLanguageHold& instance();
  // A press with Alt+Shift: the change its keys ask for is refused, until
  // shortly after they are up or another key is pressed.
  void hold();

  bool nativeEventFilter(const QByteArray& eventType, void* message, qintptr* result) override;

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  explicit InputLanguageHold(QObject* parent);

  bool m_held = false;
  QElapsedTimer m_released; // since Alt or Shift went up; invalid while both are down
};

} // namespace mitcad
