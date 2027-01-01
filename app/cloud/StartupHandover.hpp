// SPDX-License-Identifier: MIT
#pragma once

// A second start while MitCad is still starting (mitcad#8097): starting from
// the icon again before the first window shows hands over to the MitCad that
// is starting and ends, instead of becoming a second MitCad.
//
// The MitCad that starts holds a lock file and answers on a local socket of
// its own, both named by the links socket's key (CloudLinkData.hpp: the same
// user and settings), from before its window is built until that window is
// presented. It answers on a thread, as the UI thread builds the window
// meanwhile. The links' own socket (CloudLinks.hpp) is not touched, and once
// the first window shows, every start is a MitCad of its own as before.
//
// Which starts take part is main.cpp's choice: one that ends without a
// window for a person (a screenshot, a written layout, a check) neither
// answers nor hands over, and only a start without any argument hands over,
// as every argument asks for something of its own.
//
// Logs (for the UI tests): "Start: handed over to the MitCad that is
// starting" (the second start), "Start: a later start handed over" (the
// first one).

#include <atomic>
#include <functional>
#include <memory>

#include <QObject>
#include <QString>

class QLockFile;
class QThread;

namespace mitcad {

class StartupHandover : public QObject {
public:
  // `socket`: the socket's name, links::startSocketName() unless a test
  // gives one.
  explicit StartupHandover(QString socket, QObject* parent = nullptr);
  ~StartupHandover() override;

  enum class Claim {
    Mine,       // no other MitCad is starting: this one answers from now on
    Other,      // another one is starting
    Unavailable // the lock file cannot be made: this start is on its own
  };
  Claim claim();

  // Asks the MitCad that is starting to take this start: true when it did and
  // this start may end. When that one shows its window or ends meanwhile,
  // false, and this start answers in its place.
  bool handOver();

  // What a later start's handover brings to the front, on the UI thread.
  void setFront(std::function<void()> front);
  // The window it brings there while the UI thread is busy (Windows).
  void setFrontWindow(quintptr window) { m_window = window; }

  // The first window is presented: later starts are on their own.
  void finish();

  int taken() const { return m_taken; }
  // UI tests (MITCAD_TEST_START_HOLD=1): the UI thread stands still, as in a
  // slow start, until a later start handed over (at most 30 s).
  void holdForTest() const;

private:
  void answer();
  void took();

  QString m_socket;
  std::unique_ptr<QLockFile> m_lock;
  std::unique_ptr<QThread> m_thread;
  std::function<void()> m_front;
  std::atomic<bool> m_starting{false};
  std::atomic<int> m_taken{0};
  std::atomic<quintptr> m_window{0};
};

} // namespace mitcad
