// SPDX-License-Identifier: MIT
#include "SocketLifetime.hpp"

#include <QAbstractSocket>

namespace mitcad::mcp {

SocketLifetime::Dispatch::Dispatch(SocketLifetime& lifetime, QAbstractSocket* socket)
    : m_lifetime(lifetime), m_socket(socket) {
  ++m_lifetime.m_dispatching;
}

SocketLifetime::Dispatch::~Dispatch() {
  --m_lifetime.m_dispatching;
  // Posted from the slot of the emission that ends now: run when control is
  // back in the event loop that emitted it, after Qt's emission returned.
  if (m_lifetime.m_dispatching == 0 && m_lifetime.m_ended) m_lifetime.release(m_socket.data());
}

void SocketLifetime::end(QAbstractSocket* socket) {
  m_ended = true;
  if (m_dispatching == 0) release(socket);
}

void SocketLifetime::release(QAbstractSocket* socket) {
  if (m_deleteRequested || socket == nullptr) return;
  m_deleteRequested = true;
  socket->deleteLater();
}

} // namespace mitcad::mcp
