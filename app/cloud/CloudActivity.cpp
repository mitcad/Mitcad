// SPDX-License-Identifier: MIT
#include "CloudActivity.hpp"

#include <utility>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonValue>
#include <QPointer>
#include <QtLogging>

namespace mitcad {
namespace activity {
namespace {

QString errorClass(const QJsonObject& answer) {
  return answer.value(QStringLiteral("error")).toObject().value(QStringLiteral("class")).toString();
}

// A tr() lupdate reads, in the context it gives tr() in this namespace (the catalogue's).
QString tr(const char* source) { return QCoreApplication::translate("mitcad::activity", source); }

} // namespace

QJsonObject fetchCommand(const QString& service, int limit) {
  return {{QStringLiteral("cmd"), QStringLiteral("activity")},
          {QStringLiteral("service"), service},
          {QStringLiteral("limit"), limit}};
}

QJsonObject readCommand(const QString& service, const QStringList& ids) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("activity_read")}, {QStringLiteral("service"), service}};
  if (ids.isEmpty()) {
    command.insert(QStringLiteral("all"), true);
  } else {
    command.insert(QStringLiteral("ids"), QJsonArray::fromStringList(ids));
  }
  return command;
}

Page readPage(const QJsonObject& answer) {
  Page page;
  if (!errorClass(answer).isEmpty()) {
    return page;
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("items")).toArray()) {
    const QJsonObject item = value.toObject();
    Entry entry;
    entry.id = item.value(QStringLiteral("id")).toString();
    entry.kind = item.value(QStringLiteral("kind")).toString();
    entry.actor = item.value(QStringLiteral("actor")).toString();
    entry.title = item.value(QStringLiteral("title")).toString();
    entry.detail = item.value(QStringLiteral("detail")).toString();
    entry.link = item.value(QStringLiteral("link")).toString();
    entry.url = item.value(QStringLiteral("url")).toString();
    entry.subjectKind = item.value(QStringLiteral("subject_kind")).toString();
    entry.subjectRef = item.value(QStringLiteral("subject_ref")).toString();
    entry.read = item.value(QStringLiteral("read")).toBool();
    if (!entry.id.isEmpty()) {
      page.items << entry;
    }
  }
  page.unread = answer.value(QStringLiteral("unread")).toInt();
  return page;
}

bool noAccount(const QJsonObject& answer) {
  return answer.value(QStringLiteral("error"))
             .toObject()
             .value(QStringLiteral("detail"))
             .toObject()
             .value(QStringLiteral("code"))
             .toString() == QLatin1String("no_account");
}

QString iconName(const QString& kind) {
  if (kind == QLatin1String("vote")) {
    return QStringLiteral("activity-vote");
  }
  if (kind == QLatin1String("remix")) {
    return QStringLiteral("activity-remix");
  }
  if (kind == QLatin1String("reply")) {
    return QStringLiteral("activity-reply");
  }
  if (kind == QLatin1String("follow")) {
    return QStringLiteral("activity-follow");
  }
  return QStringLiteral("comment");
}

QString entryText(const Entry& entry) {
  const QString who = entry.actor.isEmpty() ? tr("Someone") : entry.actor;
  if (entry.kind == QLatin1String("vote")) {
    return tr("%1 starred %2").arg(who, entry.title);
  }
  if (entry.kind == QLatin1String("remix")) {
    return tr("%1 remixed %2").arg(who, entry.title);
  }
  if (entry.kind == QLatin1String("reply")) {
    return tr("%1 replied to your report %2").arg(who, entry.title);
  }
  if (entry.kind == QLatin1String("follow")) {
    return tr("%1 follows you").arg(who);
  }
  if (entry.subjectKind == QLatin1String("feedback_issue")) {
    return tr("%1 commented on your report %2").arg(who, entry.title);
  }
  return tr("%1 commented on %2").arg(who, entry.title);
}

QString entryTip(const Entry& entry) {
  QString detail = entry.detail.simplified();
  if (!detail.isEmpty()) {
    // One short line (tooltips without a period of their own).
    if (detail.size() > 90) {
      detail = detail.left(89).trimmed() + QChar(0x2026);
    }
    return detail;
  }
  return clickPath(entry).isEmpty() ? QString() : tr("Opens its page in your browser, signed in");
}

QString clickPath(const Entry& entry) {
  // A path on the service's site, never another address.
  if (!entry.link.startsWith(QLatin1Char('/')) || entry.link.startsWith(QLatin1String("//"))) {
    return {};
  }
  return entry.link;
}

QString logLine(const QList<Entry>& entries) {
  QStringList parts;
  for (const Entry& entry : entries) {
    parts << (entry.read ? QString() : QStringLiteral("*")) + entry.kind + QLatin1Char(' ') + entry.title;
  }
  return parts.isEmpty() ? QStringLiteral("none") : parts.join(QStringLiteral(" | "));
}

} // namespace activity

CloudActivity::CloudActivity(Host host, QObject* parent) : QObject(parent), m_host(std::move(host)) {}

bool CloudActivity::available() const {
  return m_host.enabled && m_host.enabled() && m_host.account && m_host.account() && m_host.run && m_host.service;
}

void CloudActivity::clear() {
  ++m_generation;
  m_fetching = false;
  m_marked.clear();
  if (m_entries.isEmpty() && m_unread == 0 && !m_loaded) {
    return;
  }
  m_entries.clear();
  m_unread = 0;
  m_loaded = false;
  emit changed();
}

void CloudActivity::fetch() {
  if (!available()) {
    // Off, signed out or the app's own identity: nothing sent, nothing kept.
    clear();
    return;
  }
  if (m_fetching) {
    return;
  }
  m_fetching = true;
  const int generation = m_generation;
  QPointer<CloudActivity> self(this);
  m_host.run(activity::fetchCommand(m_host.service(), activity::kShown), [self, generation](const QJsonObject& answer) {
    if (self.isNull() || generation != self->m_generation) {
      return;
    }
    self->m_fetching = false;
    if (activity::noAccount(answer)) {
      qInfo().noquote() << QStringLiteral("Cloud activity: no account");
      self->clear();
      return;
    }
    const QString cls = activity::errorClass(answer);
    if (!cls.isEmpty()) {
      // What was shown stays; the next fetch tries again.
      qInfo().noquote() << QStringLiteral("Cloud activity: failed: %1").arg(cls);
      return;
    }
    const activity::Page page = activity::readPage(answer);
    qInfo().noquote()
        << QStringLiteral("Cloud activity: %1 entries, %2 unread").arg(page.items.size()).arg(page.unread);
    self->m_entries = page.items.mid(0, activity::kShown);
    self->m_unread = page.unread;
    self->m_loaded = true;
    emit self->changed();
  });
}

void CloudActivity::markRead(const QStringList& ids) {
  if (!available()) {
    return;
  }
  QStringList marking;
  for (const activity::Entry& entry : std::as_const(m_entries)) {
    if (!entry.read && ids.contains(entry.id) && !m_marked.contains(entry.id)) {
      marking << entry.id;
    }
  }
  if (marking.isEmpty()) {
    return;
  }
  for (const QString& id : std::as_const(marking)) {
    m_marked.insert(id);
  }
  const int generation = m_generation;
  QPointer<CloudActivity> self(this);
  m_host.run(activity::readCommand(m_host.service(), marking), [self, generation, marking](const QJsonObject& answer) {
    if (self.isNull() || generation != self->m_generation) {
      return;
    }
    const QString cls = activity::errorClass(answer);
    if (!cls.isEmpty()) {
      // Not marked: tried again when they show next.
      for (const QString& id : marking) {
        self->m_marked.remove(id);
      }
      qInfo().noquote() << QStringLiteral("Cloud activity: failed: %1").arg(cls);
      return;
    }
    self->m_unread = answer.value(QStringLiteral("unread")).toInt();
    qInfo().noquote()
        << QStringLiteral("Cloud activity: marked read %1, %2 unread").arg(marking.size()).arg(self->m_unread);
    emit self->changed();
  });
}

void CloudActivity::markAllRead() {
  if (!available()) {
    return;
  }
  for (const activity::Entry& entry : std::as_const(m_entries)) {
    m_marked.insert(entry.id);
  }
  const int generation = m_generation;
  QPointer<CloudActivity> self(this);
  m_host.run(activity::readCommand(m_host.service(), {}), [self, generation](const QJsonObject& answer) {
    if (self.isNull() || generation != self->m_generation) {
      return;
    }
    const QString cls = activity::errorClass(answer);
    if (!cls.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Cloud activity: failed: %1").arg(cls);
      return;
    }
    self->m_unread = answer.value(QStringLiteral("unread")).toInt();
    qInfo().noquote() << QStringLiteral("Cloud activity: marked read all, %1 unread").arg(self->m_unread);
    emit self->changed();
  });
}

} // namespace mitcad
