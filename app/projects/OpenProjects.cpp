// SPDX-License-Identifier: MIT
#include "OpenProjects.hpp"

#include <utility>

#include <QDir>
#include <QtLogging>

namespace mitcad {
namespace {

QString clean(const QString& path) { return QDir::cleanPath(QDir::fromNativeSeparators(path)); }

bool sameFolder(const QString& a, const QString& b) {
#ifdef _WIN32
  return clean(a).compare(clean(b), Qt::CaseInsensitive) == 0;
#else
  return clean(a) == clean(b);
#endif
}

bool listed(const QStringList& folders, const QString& folder) {
  for (const QString& other : folders) {
    if (sameFolder(other, folder)) {
      return true;
    }
  }
  return false;
}

} // namespace

QStringList openProjectOrder(const QStringList& previous, const QStringList& open) {
  QStringList order;
  for (const QString& root : previous) {
    if (!root.isEmpty() && listed(open, root) && !listed(order, root)) {
      order << clean(root);
    }
  }
  for (const QString& root : open) {
    if (!root.isEmpty() && !listed(order, root)) {
      order << clean(root);
    }
  }
  return order;
}

OpenProjects& OpenProjects::instance() {
  static OpenProjects projects;
  return projects;
}

void OpenProjects::setOpen(const QStringList& open) {
  QStringList order = openProjectOrder(m_roots, open);
  if (order == m_roots) {
    return;
  }
  m_roots = std::move(order);
  qInfo().noquote() << QStringLiteral("Open projects: %1")
                           .arg(m_roots.isEmpty() ? QStringLiteral("none") : m_roots.join(QStringLiteral(" | ")));
  emit changed();
}

} // namespace mitcad
