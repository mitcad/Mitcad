// SPDX-License-Identifier: MIT
#pragma once

#include <QByteArray>
#include <QList>
#include <QString>
#include <QStringList>

namespace mitcad::mcp {

// Requests and responses share the Rust protocol's MAX_FRAME_BYTES limit,
// excluding the newline delimiter. Oversized results become tool errors.
constexpr qsizetype kMaxFrameBytes = 8 * 1024 * 1024;

struct Endpoint {
  QString instance;
  qint64 pid = 0;
  quint16 port = 0;
  QString token;
  // Token-free window metadata, stored beside the private endpoint record.
  qint64 activatedAt = 0; // UTC milliseconds; zero means not recorded
  QString title;
  QStringList agents;
  // The record says that its listener lets idle bridges give way and tells
  // probes from clients (mitcad#6605): only such a listener takes the
  // authentication line's fields for them; one before it refuses them.
  bool idleRelease = false;
};

QString discoveryDirectory();
bool prepareDiscoveryDirectory(QString* error);
bool publishEndpoint(const Endpoint& endpoint, QString* error);
void removeEndpoint(const Endpoint& endpoint);
bool publishWindowState(const Endpoint& endpoint, QString* error = nullptr);
// The current user's private records. A record whose process is no longer
// running (a killed or crashed app, mitcad#437) is removed, not returned;
// a returned record is live only once its token authenticates.
QList<Endpoint> discover(QString* error = nullptr);
// The authentication line; `chat`: the chat panel's marker of its own
// bridge connection (mitcad#947), whose tool calls the panel approves.
// `bridge`: the id of a bridge that understands kReleasedMethod
// (EndpointLimits.hpp, mitcad#6605), sent to a listener that knows it.
QByteArray encodeAuth(const Endpoint& endpoint, const QString& chat = QString(), const QString& bridge = QString());
// The same line of a probe, which only asks whether the listener runs and
// has room: it holds no client slot (mitcad#6605).
QByteArray encodeProbe(const Endpoint& endpoint);
// Whether a process with this id is running, without waiting. True when
// the system cannot tell (no right to query it), so that such a record is
// still probed; false for an id no process can have.
bool processRunning(qint64 pid);

} // namespace mitcad::mcp
