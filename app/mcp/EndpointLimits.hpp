// SPDX-License-Identifier: MIT
#pragma once

#include <vector>

#include <QByteArray>
#include <QString>
#include <QtGlobal>

namespace mitcad::mcp {

// The live MCP endpoint's limits against a hostile local client
// (mitcad#935): how much of a client's text a refusal repeats, the slots of
// authenticated and waiting connections, and the token's comparison.

// The most characters of a client's own text that a refusal repeats.
constexpr qsizetype kEchoChars = 200;
// The most characters of a refusal that its log line keeps.
constexpr qsizetype kRefusalLogChars = 2000;
// Connections that authenticated (agents, not the bridge's probes,
// mitcad#6605), apart from the chat panel's own bridges (mitcad#5208,
// clientAdmitted).
constexpr int kMaxClients = 8;
// How long a client that has used MitCad goes without another call before
// it can give way to a new one when all slots are taken (mitcad#6605).
constexpr qint64 kIdleReleaseMs = 5 * 60 * 1000;
// What the listener tells a bridge as it lets it go (mitcad#6605): a
// message of the bridge's own, not the client's. Its params say which tools
// the window listed (`input_tools`, `cloud_tools`).
constexpr const char* kReleasedMethod = "notifications/mitcad/released";
// How long the bridge has to close its end after that before the listener
// closes the connection.
constexpr int kReleaseCloseMs = 5000;
// The longest chat marker and bridge id the listener takes.
constexpr qsizetype kMaxChatMarker = 64;
constexpr qsizetype kMaxBridgeId = 64;
// The refusal's error past kMaxClients; the bridge tells it in words
// (mitcad#5208).
constexpr const char* kTooManyClients = "too many clients";
// Connections that have not authenticated yet: they hold no client slot.
constexpr int kMaxPending = 4;
// How long a new connection has to send its authentication line before it
// can give way to newer ones: connections that never authenticate and are
// opened again as soon as they close would otherwise close every agent's
// connection before its line is read.
constexpr qint64 kPendingGraceMs = 250;
// Waiting connections past which the oldest gives way even within its
// grace.
constexpr int kMaxPendingHard = 64;

// `text` as a message repeats it: whole when it has at most `most`
// characters, else its first `most` with "…" and how many were left out.
QString echoed(const QString& text, qsizetype most = kEchoChars);

// For a new connection: the index in `pendingSince` (the order in which
// the connections still to authenticate came, any order of the list) of
// the oldest one, to be closed when `most` already wait; -1 when there is
// room.
int pendingToClose(const std::vector<quint64>& pendingSince, int most = kMaxPending);

// The same with each waiting connection's time so far (`waitedMs`, in the
// same order): when `most` already wait, the oldest of those that waited
// `graceMs` or longer gives way; none while every one is within its grace,
// unless `hardMost` wait, when the oldest gives way whatever its time; -1
// when none.
int pendingToClose(const std::vector<quint64>& pendingSince, const std::vector<qint64>& waitedMs,
                   int most = kMaxPending, qint64 graceMs = kPendingGraceMs, int hardMost = kMaxPendingHard);

// Whether a connection that has just authenticated may stay with
// `authenticated` others in.
bool clientSlotFree(int authenticated, int most = kMaxClients);

// Whether a connection that has just authenticated may stay while
// `counted` others hold the clients' slots (mitcad#5208): the chat panel's
// own bridge (`ownChat`: its marker is owned by an open window's chat)
// always gets in and holds no slot, as it is bounded by the open windows
// with at most one live chat process each; every other client needs a
// free slot.
bool clientAdmitted(int counted, bool ownChat, int most = kMaxClients);

// A client that holds a slot, as clientToRelease sees it (mitcad#6605).
struct SlotUse {
  // It is a bridge that understands kReleasedMethod: one that does not
  // would take the end of its connection for MitCad's.
  bool canBeTold = false;
  // Its handshake is done (notifications/initialized).
  bool ready = false;
  // The chat panel's own bridge.
  bool ownChat = false;
  // A call of it runs, or waits for the user's answer.
  bool running = false;
  bool waiting = false;
  // Input of it the listener has not handled yet.
  bool unread = false;
  // Its stream of camera poses moves a view.
  bool moving = false;
  // It has made a tools/call or a resources/read.
  bool used = false;
  // Since the last of these ended, or since its handshake without one.
  qint64 idleMs = 0;
};

// For a new client with no free slot: the index of the client to let go,
// the one unused the longest among those that may be (the first of equals);
// -1 when none may. One that has used MitCad may be only once `releaseMs`
// have passed without another use.
int clientToRelease(const std::vector<SlotUse>& clients, qint64 releaseMs = kIdleReleaseMs);

// A connection's first line, read (LocalEndpoint.hpp's encodeAuth and
// encodeProbe write it). Not valid with a field it does not know or one of
// the wrong form; the token is still to be compared.
struct AuthLine {
  bool valid = false;
  QString token;
  QString chat;       // the chat panel's marker (mitcad#947)
  QString bridge;     // the id of a bridge that can be released (mitcad#6605)
  bool probe = false; // asks only whether the listener runs and has room
};
AuthLine parseAuthLine(const QByteArray& line);

// Whether `given` is the endpoint's token, in a time that does not depend
// on where they differ: fixed-length digests of both compared byte by
// byte without an early exit. An empty `expected` matches nothing.
bool sameToken(const QString& given, const QString& expected);

} // namespace mitcad::mcp
