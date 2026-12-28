// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QByteArray>
#include <QHash>
#include <QtGlobal>

#include "QueryAnswer.hpp"

namespace mitcad {

// What a job may do to the document it has.
enum class JobEffect {
  MayChange, // a command, a preview, an open
  ReadsOnly, // queries (a joint drag's steps, mitcad#7018)
};

// The answers to queries kept for the document as it is
// (DocumentSession::keptRead, mitcad#5649), and how often it may have
// changed: each change drops them; a job that only reads drops nothing.
class KeptAnswers {
public:
  void modelChanged() {
    ++m_changes;
    m_answers.clear();
  }
  void jobStarts(JobEffect effect) {
    if (effect == JobEffect::MayChange) {
      modelChanged();
    }
  }
  quint64 changes() const { return m_changes; }

  // `document` tells documents apart; it is not read.
  std::optional<QueryAnswer> find(const void* document, const QByteArray& request) const {
    if (document != m_document) {
      return std::nullopt;
    }
    const auto kept = m_answers.constFind(request);
    return kept == m_answers.cend() ? std::nullopt : std::optional<QueryAnswer>(kept.value());
  }
  void keep(const void* document, const QByteArray& request, const QueryAnswer& answer) {
    if (document != m_document) {
      m_answers.clear();
      m_document = document;
    }
    m_answers.insert(request, answer);
  }

private:
  quint64 m_changes = 0;
  const void* m_document = nullptr;
  QHash<QByteArray, QueryAnswer> m_answers;
};

} // namespace mitcad
