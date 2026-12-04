// SPDX-License-Identifier: MIT
// Set All to Transparent's groups (mitcad#3286; GroupSeeThrough.hpp).
#include "GroupSeeThrough.hpp"

#include <QChar>
#include <QString>

namespace mitcad {

bool SeeThroughGroup::covers(const QString& placedBody, const QString& placedIn) const {
  switch (scope) {
  case Scope::Design:
    return true;
  case Scope::Occurrence:
    // The occurrence itself and those nested in it ("O1" holds "O1/O4",
    // not "O12").
    return occurrence.isEmpty() || placedIn == occurrence ||
           placedIn.startsWith(occurrence + QLatin1Char('/'));
  case Scope::Siblings:
    return placedIn == occurrence && placedBody != body;
  }
  return false;
}

QString SeeThroughGroup::text() const {
  switch (scope) {
  case Scope::Design:
    return QStringLiteral("design");
  case Scope::Occurrence:
    return occurrence;
  case Scope::Siblings:
    return occurrence.isEmpty() ? QStringLiteral("siblings of %1").arg(body)
                                : QStringLiteral("siblings of %1 in %2").arg(body, occurrence);
  }
  return QString();
}

bool GroupSeeThrough::set(const SeeThroughGroup& group, bool on) {
  if (on == isOn(group)) {
    return false;
  }
  if (on) {
    m_groups.append(group);
  } else {
    m_groups.removeAll(group);
  }
  return true;
}

bool GroupSeeThrough::covers(const QString& body, const QString& occurrence) const {
  for (const SeeThroughGroup& group : m_groups) {
    if (group.covers(body, occurrence)) {
      return true;
    }
  }
  return false;
}

} // namespace mitcad
