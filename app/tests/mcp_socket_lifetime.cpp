// SPDX-License-Identifier: MIT
// A live MCP client's socket that closes while a call runs inside its
// readyRead (mitcad#5466): the call waits in a nested event loop, as a
// model command waits for its job, and reads the socket for a cancellation
// meanwhile; the client's disconnect comes in that loop. The socket stays
// until the readyRead slot has returned and is deleted after it, the server
// accepts and answers the next connection, a socket that ends between calls
// is deleted at once, and dispatches one inside another hold it until the
// outer one returns.
#include "UnitTests.hpp"

#include <cstdio>
#include <functional>

#include <QAbstractSocket>
#include <QCoreApplication>
#include <QEvent>
#include <QEventLoop>
#include <QHostAddress>
#include <QObject>
#include <QPointer>
#include <QTcpServer>
#include <QTcpSocket>
#include <QTimer>

#include "mcp/SocketLifetime.hpp"

namespace {

using mitcad::mcp::SocketLifetime;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "mcp_socket_lifetime.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// Runs an event loop until `done` holds or `ms` have passed; whether it
// held.
bool runUntil(const std::function<bool()>& done, int ms) {
  if (done()) return true;
  QEventLoop loop;
  QTimer poll;
  poll.setInterval(5);
  QObject::connect(&poll, &QTimer::timeout, &loop, [&] {
    if (done()) loop.quit();
  });
  QTimer::singleShot(ms, &loop, &QEventLoop::quit);
  poll.start();
  loop.exec();
  return done();
}

// The server's side of a new connection from `peer`, or null.
QTcpSocket* acceptFrom(QTcpServer& server, QTcpSocket& peer) {
  peer.connectToHost(QHostAddress::LocalHost, server.serverPort());
  if (!runUntil([&] { return server.hasPendingConnections() && peer.state() == QAbstractSocket::ConnectedState; },
                5000)) {
    return nullptr;
  }
  return server.nextPendingConnection();
}

// The client closes its connection while the call runs inside the
// socket's readyRead.
void closedDuringCall() {
  QTcpServer server;
  CHECK(server.listen(QHostAddress::LocalHost));
  QTcpSocket peer;
  QTcpSocket* accepted = acceptFrom(server, peer);
  CHECK(accepted != nullptr);
  if (accepted == nullptr) return;
  const QPointer<QTcpSocket> watched(accepted);
  SocketLifetime lifetime;
  bool called = false;
  bool endedInCall = false;
  bool aliveInCall = false;
  bool closedInCall = false;
  int dispatchingInCall = 0;
  QObject context;
  QObject::connect(accepted, &QTcpSocket::disconnected, &context, [&] { lifetime.end(accepted); });
  QObject::connect(accepted, &QTcpSocket::readyRead, &context, [&] {
    const SocketLifetime::Dispatch dispatch(lifetime, accepted);
    if (called) return;
    called = true;
    accepted->readAll();
    // The agent goes while its call's job computes.
    peer.disconnectFromHost();
    QEventLoop job;
    QTimer cancellations;
    cancellations.setInterval(20);
    bool quitting = false;
    QObject::connect(&cancellations, &QTimer::timeout, &job, [&] {
      // As LiveServer's takeCancellation reads the running call's socket.
      if (watched && watched->state() == QAbstractSocket::ConnectedState) watched->waitForReadyRead(0);
      if (lifetime.ended() && !quitting) {
        // The loop goes on a while: a deferred delete made in it would run.
        quitting = true;
        QTimer::singleShot(200, &job, &QEventLoop::quit);
      }
    });
    QTimer::singleShot(5000, &job, &QEventLoop::quit);
    cancellations.start();
    job.exec();
    endedInCall = lifetime.ended();
    aliveInCall = !watched.isNull();
    dispatchingInCall = lifetime.dispatching();
    // The call's result goes nowhere: the socket is closed.
    closedInCall = watched && watched->state() != QAbstractSocket::ConnectedState;
  });
  peer.write("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\"}\n");
  peer.flush();
  CHECK(runUntil([&] { return called && watched.isNull(); }, 10000));
  CHECK(called);
  CHECK(endedInCall);
  CHECK(aliveInCall);
  CHECK(closedInCall);
  CHECK(dispatchingInCall == 1);
  CHECK(watched.isNull());
  CHECK(lifetime.dispatching() == 0);

  // The server goes on: the next connection is accepted and answered.
  QTcpSocket next;
  QTcpSocket* again = acceptFrom(server, next);
  CHECK(again != nullptr);
  if (again == nullptr) return;
  QObject::connect(again, &QTcpSocket::readyRead, &context, [again] {
    again->write(again->readAll());
    again->flush();
  });
  next.write("{\"authenticated\":true}\n");
  next.flush();
  QByteArray echoed;
  CHECK(runUntil([&] {
    echoed += next.readAll();
    return echoed.endsWith('\n');
  }, 5000));
  CHECK(echoed == QByteArray("{\"authenticated\":true}\n"));
}

// A connection that ends between calls is deleted later at once, once.
void closedBetweenCalls() {
  QTcpServer server;
  CHECK(server.listen(QHostAddress::LocalHost));
  QTcpSocket peer;
  QTcpSocket* accepted = acceptFrom(server, peer);
  CHECK(accepted != nullptr);
  if (accepted == nullptr) return;
  const QPointer<QTcpSocket> watched(accepted);
  SocketLifetime lifetime;
  int ends = 0;
  QObject context;
  QObject::connect(accepted, &QTcpSocket::disconnected, &context, [&] {
    ++ends;
    lifetime.end(accepted);
    lifetime.end(accepted);
  });
  peer.disconnectFromHost();
  CHECK(runUntil([&] { return watched.isNull(); }, 5000));
  CHECK(ends == 1);
  CHECK(lifetime.ended());
  CHECK(lifetime.dispatching() == 0);
}

// Dispatches one inside another (a readyRead within a read for a
// cancellation): the socket goes only after the outer one.
void nestedDispatches() {
  auto* socket = new QTcpSocket;
  const QPointer<QTcpSocket> watched(socket);
  SocketLifetime lifetime;
  {
    const SocketLifetime::Dispatch outer(lifetime, socket);
    {
      const SocketLifetime::Dispatch inner(lifetime, socket);
      CHECK(lifetime.dispatching() == 2);
      lifetime.end(socket);
    }
    CHECK(lifetime.dispatching() == 1);
    QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete);
    CHECK(!watched.isNull());
  }
  CHECK(lifetime.dispatching() == 0);
  CHECK(runUntil([&] { return watched.isNull(); }, 5000));
  if (watched) delete watched.data();
}

} // namespace

int mcpSocketLifetimeTests() {
  failures = 0;
  closedDuringCall();
  closedBetweenCalls();
  nestedDispatches();
  return failures;
}
MITCAD_UNIT_TEST(mcpSocketLifetimeTests);
