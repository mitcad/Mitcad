// SPDX-License-Identifier: MIT
#include "ModeledThreadsPreview.hpp"

#include <algorithm>
#include <utility>

#include <QtLogging>

#include "../framework/DocumentSession.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/TestSync.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The preview that asks reads the model once more after it (its highlights),
// and a pointer that moves asks for one size after another: the read starts
// a moment later, and again after one that gave way.
constexpr int kSettle = 50;
constexpr int kAskAgain = 150;
// The sizes kept: those a person goes back and forth between.
constexpr std::size_t kKept = 8;

QString sizeName(const QJsonObject& fields) {
  const QJsonObject library = fields.value(QStringLiteral("library")).toObject();
  const QString row = library.value(QStringLiteral("config")).toString();
  const QString component = library.value(QStringLiteral("component")).toString();
  return row.isEmpty() ? component : component + QLatin1Char(' ') + row;
}

} // namespace

ModeledThreadsPreview::ModeledThreadsPreview(DocumentSession& session, QObject* parent)
    : QObject(parent), m_session(&session) {
  m_timer.setSingleShot(true);
  connect(&m_timer, &QTimer::timeout, this, &ModeledThreadsPreview::start);
  TestSync::watch(&m_timer);
}

std::shared_ptr<const ModeledThreadsPreview::Made> ModeledThreadsPreview::made(const QByteArray& key) const {
  const auto found = std::find_if(m_made.cbegin(), m_made.cend(),
                                  [&key](const std::shared_ptr<const Made>& size) { return size->key == key; });
  return found == m_made.cend() ? nullptr : *found;
}

void ModeledThreadsPreview::ask(const QByteArray& key, const QJsonObject& fields, const gp_Trsf& at, bool bodies) {
  if (m_wanted.key == key && (m_asking == key || m_timer.isActive())) {
    return;
  }
  m_wanted = {key, fields, at, bodies};
  m_timer.start(kSettle);
}

void ModeledThreadsPreview::stop() {
  m_timer.stop();
  m_wanted = Wanted();
}

void ModeledThreadsPreview::keep(std::shared_ptr<const Made> size) {
  m_made.push_back(std::move(size));
  if (m_made.size() > kKept) {
    m_made.erase(m_made.begin());
  }
}

void ModeledThreadsPreview::start() {
  if (m_session.isNull() || m_wanted.key.isEmpty()) {
    return;
  }
  if (!m_asking.isEmpty()) {
    if (m_asking != m_wanted.key) {
      m_session->yieldBackgroundJob(); // its end asks for the new one
    }
    return;
  }
  const Wanted wanted = m_wanted;
  const auto read = std::make_shared<Made>();
  read->key = wanted.key;
  read->at = wanted.at;
  const bool started =
      !m_session->busy() &&
      m_session->readAsync(
          QStringLiteral("modeled threads"),
          [read, wanted](const Document& document) -> DisplayShapes {
            QJsonObject fields = wanted.fields;
            fields.insert(QStringLiteral("modeled_threads"), true);
            QJsonObject request = fields;
            request.insert(QStringLiteral("query"), QStringLiteral("mount_preview"));
            request.insert(QStringLiteral("looks"), wanted.bodies);
            const QJsonObject answer = parseJson(document.query(rustStr(compactJson(request)))).object();
            for (const QString& key : {QStringLiteral("cosmetic_threads"), QStringLiteral("cosmetic_threads_message")}) {
              if (answer.contains(key)) {
                read->kept.insert(key, answer.value(key));
              }
            }
            if (!wanted.bodies) {
              return {};
            }
            read->looks = answer.value(QStringLiteral("looks")).toArray();
            fields.insert(QStringLiteral("shape"), QStringLiteral("mount_preview"));
            const std::shared_ptr<geometry::Shape> shape = document.analysis_shape(rustStr(compactJson(fields)));
            if (!shape || shape->occt().IsNull()) {
              return {};
            }
            read->shape = shape->occt();
            return {shape};
          },
          this, [this, read, wanted](const DocumentSession::AsyncResult& result) {
            m_asking.clear();
            if (result.cancelled) {
              if (!m_wanted.key.isEmpty()) {
                m_timer.start(kAskAgain);
              }
              return;
            }
            read->error = result.error;
            keep(read);
            const QString size = sizeName(wanted.fields);
            if (read->error.isEmpty()) {
              qInfo().noquote() << QStringLiteral("Modeled threads preview of %1: made, %2 threads stay cosmetic")
                                       .arg(size)
                                       .arg(read->kept.value(QStringLiteral("cosmetic_threads")).toInt());
            } else {
              qInfo().noquote() << QStringLiteral("Modeled threads preview of %1: refused: %2")
                                       .arg(size, logname::text(read->error));
            }
            if (m_wanted.key == wanted.key) {
              m_wanted = Wanted();
              emit landed();
            } else if (!m_wanted.key.isEmpty()) {
              m_timer.start(kSettle);
            }
          });
  if (started) {
    m_asking = wanted.key;
  } else {
    m_timer.start(kAskAgain);
  }
}

} // namespace mitcad
