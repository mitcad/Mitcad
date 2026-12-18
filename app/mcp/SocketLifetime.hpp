// SPDX-License-Identifier: MIT
#pragma once

#include <QPointer>

class QAbstractSocket;

namespace mitcad::mcp {

// When a live client's socket may be deleted (mitcad#5466). A tools/call
// runs inside its socket's readyRead, and a model command waits for its
// job in a nested event loop there (MainWindow::waitForJob; the UI tools'
// short waits likewise). When the client closes its connection meanwhile,
// the socket's disconnected comes in that nested loop; a deleteLater made
// then is run by the same nested loop, and the socket was freed while Qt's
// readyRead emission, still on the stack below the call, went on to use it
// when the call returned (an access violation in Qt's signal code).
//
// One per connection, beside its socket: the readyRead slot holds a
// Dispatch while it runs, and the disconnected slot calls end(). A socket
// that ends while a dispatch runs is deleted (deleteLater) when the last
// dispatch returns, when its emission has nothing more to run in the event
// loop it came from; one that ends between calls is deleted later at once,
// as before. Plain Qt Network, no window: read by the unit test
// mcp_socket_lifetime.
class SocketLifetime {
public:
  // One run of a slot of the socket's own signal (its readyRead).
  class Dispatch {
  public:
    Dispatch(SocketLifetime& lifetime, QAbstractSocket* socket);
    ~Dispatch();
    Dispatch(const Dispatch&) = delete;
    Dispatch& operator=(const Dispatch&) = delete;

  private:
    SocketLifetime& m_lifetime;
    QPointer<QAbstractSocket> m_socket;
  };

  // The socket's disconnected: deleted later now when no dispatch runs,
  // else once the last one returns. Once per socket; again does nothing.
  void end(QAbstractSocket* socket);

  // Whether the socket has ended (end() was called).
  bool ended() const { return m_ended; }
  // How many dispatches of the socket run now, one inside another.
  int dispatching() const { return m_dispatching; }

private:
  void release(QAbstractSocket* socket);

  int m_dispatching = 0;
  bool m_ended = false;
  bool m_deleteRequested = false;
};

} // namespace mitcad::mcp
