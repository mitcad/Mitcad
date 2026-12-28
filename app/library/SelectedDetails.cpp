// SPDX-License-Identifier: MIT
#include "SelectedDetails.hpp"

#include <utility>

#include <QJsonDocument>
#include <QPointer>

#include "../framework/BackgroundCheck.hpp"
#include "../framework/TestSync.hpp"

namespace mitcad {
namespace {

// How many components' details are kept while the window is open.
constexpr int kMostKept = 200;

QString keyOf(const QJsonObject& question) {
  return QString::fromUtf8(QJsonDocument(question).toJson(QJsonDocument::Compact));
}

} // namespace

SelectedDetails::SelectedDetails(Read read, QObject* parent)
    : QObject(parent), m_read(std::move(read)), m_kept(kMostKept) {
  m_start.setSingleShot(true);
  connect(&m_start, &QTimer::timeout, this, [this] { begin(); });
  TestSync::watch(&m_start);
}

void SelectedDetails::select() {
  drop();
  m_whenShown = {};
}

void SelectedDetails::drop() {
  m_wanted.reset();
  m_start.stop();
}

void SelectedDetails::ask(const QJsonObject& question, Take take, int pause) {
  drop();
  if (const QJsonObject* kept = m_kept.object(keyOf(question)); kept != nullptr) {
    const QJsonObject answer = *kept; // `take` may ask again, which may drop it
    take(answer);
    return;
  }
  m_wanted = Wanted{question, std::move(take)};
  if (m_reading != question) {
    m_start.start(pause);
  }
}

void SelectedDetails::whenShown(std::function<void()> act) {
  if (waiting()) {
    m_whenShown = std::move(act);
  } else {
    act();
  }
}

void SelectedDetails::whenSettled(std::function<void()> act) {
  if (waiting()) {
    m_settled.append(std::move(act));
  } else {
    act();
  }
}

void SelectedDetails::settle() {
  // One of them may ask, select or close the window: the rest waits again.
  const QPointer<SelectedDetails> self = this;
  while (self != nullptr && !waiting() && (!m_settled.isEmpty() || m_whenShown)) {
    const std::function<void()> act = m_settled.isEmpty() ? std::exchange(m_whenShown, {}) : m_settled.takeFirst();
    act();
  }
}

void SelectedDetails::forget() {
  m_kept.clear();
  ++m_generation;
}

void SelectedDetails::begin() {
  if (!m_wanted || m_reading) {
    return; // the reading under way starts the next one as it ends
  }
  const QJsonObject question = m_wanted->question;
  m_reading = question;
  runBackgroundCheck(
      this, QStringLiteral("library details"), [read = m_read, question] { return read(question); },
      [this, question, generation = m_generation](const QJsonObject& answer) { answered(question, answer, generation); });
}

void SelectedDetails::answered(const QJsonObject& question, const QJsonObject& answer, int generation) {
  m_reading.reset();
  const bool current = generation == m_generation;
  // A failure is asked again the next time.
  if (current && !answer.contains(QStringLiteral("error"))) {
    m_kept.insert(keyOf(question), new QJsonObject(answer));
  }
  if (!m_wanted) {
    return;
  }
  if (!current || m_wanted->question != question) {
    if (!m_start.isActive()) {
      begin();
    }
    return;
  }
  const Take take = std::exchange(m_wanted, std::nullopt)->take;
  const QPointer<SelectedDetails> self = this;
  take(answer);
  if (self != nullptr) {
    settle();
  }
}

} // namespace mitcad
