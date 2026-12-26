// SPDX-License-Identifier: MIT
#include "RecentEntries.hpp"
#include "../mcp/LogNames.hpp"

#include <algorithm>

#include <QCoreApplication>
#include <QDir>

namespace mitcad {
namespace {

// The file's texts in the context RecentEntries, where lupdate records
// them too.
struct Text {
  Q_DECLARE_TR_FUNCTIONS(RecentEntries)
};

// Whether two folders are the same (case-insensitive on Windows).
bool sameFolder(const QString& a, const QString& b) {
#ifdef _WIN32
  return QDir::cleanPath(a).compare(QDir::cleanPath(b), Qt::CaseInsensitive) == 0;
#else
  return QDir::cleanPath(a) == QDir::cleanPath(b);
#endif
}

} // namespace

namespace recent {

QString kindKey(RecentKind kind) {
  switch (kind) {
  case RecentKind::Design:
    return QStringLiteral("design");
  case RecentKind::Local:
    return QStringLiteral("local");
  case RecentKind::Git:
    return QStringLiteral("git");
  case RecentKind::MitCadCloud:
    return QStringLiteral("mitcad-cloud");
  }
  return QStringLiteral("design");
}

QString kindIcon(RecentKind kind) {
  switch (kind) {
  case RecentKind::Design:
    return QStringLiteral("design");
  case RecentKind::Local:
    return QStringLiteral("home");
  case RecentKind::Git:
    return QStringLiteral("remote-open");
  case RecentKind::MitCadCloud:
    return QStringLiteral("cloud");
  }
  return QStringLiteral("design");
}

QString kindText(RecentKind kind) {
  switch (kind) {
  case RecentKind::Design:
    return Text::tr("Design");
  case RecentKind::Local:
    return Text::tr("Local project");
  case RecentKind::Git:
    return Text::tr("Git project");
  case RecentKind::MitCadCloud:
    return Text::tr("MitCad Cloud project");
  }
  return Text::tr("Design");
}

RecentEntry designEntry(const QString& path, const QString& label) {
  RecentEntry entry;
  entry.kind = RecentKind::Design;
  entry.path = path;
  entry.label = label;
  entry.tooltip = QStringLiteral("%1: %2").arg(kindText(RecentKind::Design), QDir::toNativeSeparators(path));
  return entry;
}

RecentEntry projectEntry(const RecentProject& project) {
  RecentEntry entry;
  entry.kind = project.kind == RecentKind::Design ? RecentKind::Local : project.kind;
  entry.path = project.root;
  entry.label = project.name;
  entry.tooltip = QStringLiteral("%1: %2").arg(kindText(entry.kind), QDir::toNativeSeparators(project.root));
  return entry;
}

QList<RecentEntry> entries(const QList<RecentEntry>& designs, const QList<RecentProject>& projects) {
  QList<RecentEntry> list = designs;
  QStringList roots;
  for (const RecentProject& project : projects) {
    if (roots.size() >= kRecentProjectCount) {
      break;
    }
    if (project.root.isEmpty() ||
        std::any_of(roots.cbegin(), roots.cend(), [&](const QString& root) { return sameFolder(root, project.root); })) {
      continue;
    }
    roots << project.root;
    list << projectEntry(project);
  }
  return list;
}

QString logLine(const QList<RecentEntry>& list) {
  QStringList parts;
  for (const RecentEntry& entry : list) {
    parts << QStringLiteral("%1 %2").arg(kindKey(entry.kind), entry.kind == RecentKind::Design
                                                                        ? logname::design(entry.label)
                                                                        : logname::project(entry.label));
  }
  return parts.join(QStringLiteral(" | "));
}

} // namespace recent
} // namespace mitcad
