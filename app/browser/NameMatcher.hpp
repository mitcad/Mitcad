// SPDX-License-Identifier: MIT
#pragma once

#include <QRegularExpression>
#include <QString>

namespace mitcad {

// A name filter: the text as a case-insensitive substring, with `*` (any
// characters) and `?` (one character) as wildcards. Find in Design's
// (FindInDesign.hpp) and the Bill of Materials' quick filters'
// (build/BomSortFilter.hpp, mitcad#4627); plain Qt Core.
class NameMatcher {
public:
  explicit NameMatcher(const QString& text);
  bool matches(const QString& name) const;

private:
  QString m_text;
  bool m_wildcards = false;
  QRegularExpression m_pattern;
};

} // namespace mitcad
