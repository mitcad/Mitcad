// SPDX-License-Identifier: MIT
#include "NameMatcher.hpp"

#include <utility>

namespace mitcad {

NameMatcher::NameMatcher(const QString& text) : m_text(text.trimmed()) {
  m_wildcards = m_text.contains(QLatin1Char('*')) || m_text.contains(QLatin1Char('?'));
  if (!m_wildcards) {
    return;
  }
  // Anywhere in the name, as the plain text is.
  QString pattern;
  for (const QChar c : std::as_const(m_text)) {
    if (c == QLatin1Char('*')) {
      pattern += QStringLiteral(".*");
    } else if (c == QLatin1Char('?')) {
      pattern += QLatin1Char('.');
    } else {
      pattern += QRegularExpression::escape(QString(c));
    }
  }
  m_pattern = QRegularExpression(pattern, QRegularExpression::CaseInsensitiveOption |
                                              QRegularExpression::DotMatchesEverythingOption);
}

bool NameMatcher::matches(const QString& name) const {
  if (m_text.isEmpty()) {
    return true;
  }
  return m_wildcards ? m_pattern.match(name).hasMatch() : name.contains(m_text, Qt::CaseInsensitive);
}

} // namespace mitcad
