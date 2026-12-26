// SPDX-License-Identifier: MIT
#include "EndpointLimits.hpp"

#include <algorithm>
#include <cstddef>

#include <QByteArray>
#include <QCryptographicHash>
#include <QJsonDocument>
#include <QJsonObject>

namespace mitcad::mcp {

QString echoed(const QString& text, qsizetype most) {
  if (text.size() <= most) {
    return text;
  }
  qsizetype cut = most;
  // Not between the halves of a surrogate pair.
  if (cut > 0 && text.at(cut - 1).isHighSurrogate()) {
    --cut;
  }
  return text.left(cut) + QStringLiteral("… (%1 more characters)").arg(text.size() - cut);
}

int pendingToClose(const std::vector<quint64>& pendingSince, int most) {
  if (pendingSince.empty() || static_cast<qsizetype>(pendingSince.size()) < static_cast<qsizetype>(most)) {
    return -1;
  }
  std::size_t oldest = 0;
  for (std::size_t index = 1; index < pendingSince.size(); ++index) {
    if (pendingSince[index] < pendingSince[oldest]) {
      oldest = index;
    }
  }
  return static_cast<int>(oldest);
}

int pendingToClose(const std::vector<quint64>& pendingSince, const std::vector<qint64>& waitedMs, int most,
                   qint64 graceMs, int hardMost) {
  const auto count = static_cast<qsizetype>(pendingSince.size());
  if (count < static_cast<qsizetype>(most) || waitedMs.size() != pendingSince.size()) {
    return pendingToClose(pendingSince, most);
  }
  if (count >= static_cast<qsizetype>(hardMost)) {
    return pendingToClose(pendingSince, 1);
  }
  int oldest = -1;
  for (std::size_t index = 0; index < pendingSince.size(); ++index) {
    if (waitedMs[index] >= graceMs &&
        (oldest < 0 || pendingSince[index] < pendingSince[static_cast<std::size_t>(oldest)])) {
      oldest = static_cast<int>(index);
    }
  }
  return oldest;
}

bool clientSlotFree(int authenticated, int most) { return authenticated < most; }

bool clientAdmitted(int counted, bool ownChat, int most) { return ownChat || clientSlotFree(counted, most); }

int clientToRelease(const std::vector<SlotUse>& clients, qint64 releaseMs) {
  int chosen = -1;
  for (std::size_t index = 0; index < clients.size(); ++index) {
    const SlotUse& client = clients[index];
    if (!client.canBeTold || !client.ready || client.ownChat || client.running || client.waiting || client.unread ||
        client.moving || (client.used && client.idleMs < releaseMs)) {
      continue;
    }
    if (chosen < 0 || client.idleMs > clients[static_cast<std::size_t>(chosen)].idleMs) {
      chosen = static_cast<int>(index);
    }
  }
  return chosen;
}

AuthLine parseAuthLine(const QByteArray& line) {
  const QJsonObject object = QJsonDocument::fromJson(line).object();
  AuthLine read;
  read.valid = object.contains(QStringLiteral("mitcadAuth"));
  for (auto field = object.constBegin(); field != object.constEnd(); ++field) {
    const QString name = field.key();
    const QString text = field.value().toString();
    if (name == QLatin1String("mitcadAuth")) {
      read.token = text;
    } else if (name == QLatin1String("mitcadChat")) {
      read.chat = text;
      read.valid = read.valid && !text.isEmpty() && text.size() <= kMaxChatMarker;
    } else if (name == QLatin1String("mitcadBridge")) {
      read.bridge = text;
      read.valid = read.valid && !text.isEmpty() && text.size() <= kMaxBridgeId;
    } else if (name == QLatin1String("mitcadProbe")) {
      read.probe = true;
      read.valid = read.valid && field.value().toBool();
    } else {
      read.valid = false;
    }
  }
  // A probe is no client: it has neither a chat nor a bridge to name.
  read.valid = read.valid && !(read.probe && (!read.chat.isEmpty() || !read.bridge.isEmpty()));
  return read;
}

bool sameToken(const QString& given, const QString& expected) {
  const QByteArray a = QCryptographicHash::hash(given.toUtf8(), QCryptographicHash::Sha256);
  const QByteArray b = QCryptographicHash::hash(expected.toUtf8(), QCryptographicHash::Sha256);
  unsigned int difference = a.size() == b.size() ? 0U : 1U;
  const qsizetype length = std::min(a.size(), b.size());
  for (qsizetype index = 0; index < length; ++index) {
    difference |= static_cast<unsigned int>(static_cast<unsigned char>(a.at(index)) ^
                                            static_cast<unsigned char>(b.at(index)));
  }
  return difference == 0U && !expected.isEmpty();
}

} // namespace mitcad::mcp
