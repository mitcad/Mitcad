// SPDX-License-Identifier: MIT
#include "MoveProject.hpp"

#include <algorithm>

#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QSet>

namespace mitcad::moving {
namespace {

// The context lupdate gives tr() in this namespace, where the catalogue keeps these texts.
QString tr(const char* text) { return QCoreApplication::translate("mitcad::moving", text); }

// The most files read of a project.
constexpr int kMaxFiles = 100000;

void sortPaths(QStringList& paths) {
  std::sort(paths.begin(), paths.end(), [](const QString& a, const QString& b) {
    const int folded = a.compare(b, Qt::CaseInsensitive);
    return folded != 0 ? folded < 0 : a < b;
  });
}

// A path left out of the listing: git's folders and the project's own
// `.mitcad/` folder (its marker, B-rep store and this computer's state).
bool leftOut(const QString& path) {
  if (path.isEmpty() || path.startsWith(QLatin1String(".mitcad/")) || path == QLatin1String(".mitcad")) {
    return true;
  }
  const QStringList parts = path.split(QLatin1Char('/'));
  return std::any_of(parts.begin(), parts.end(), [](const QString& part) { return part == QLatin1String(".git"); });
}

// The folders of the project's releases (mitcad#3548, core/vcs's
// RELEASES_DIR) and milestones (mitcad#8118, MILESTONES_DIR), each marked in
// a file of its own.
constexpr QLatin1String kReleases(".mitcad/releases/");
constexpr QLatin1String kMilestones(".mitcad/milestones/");

bool isMark(const QString& path, QLatin1String folder) {
  return path.startsWith(folder) && path.endsWith(QLatin1String(".json")) &&
         path.indexOf(QLatin1Char('/'), folder.size()) < 0;
}

QString designsText(int n) { return QCoreApplication::translate("mitcad::moving", "%n designs", nullptr, n); }

// Only the second value of "%1 in %2": a catalogue gives it in the case that
// text needs.
QString foldersText(int n) { return QCoreApplication::translate("mitcad::moving", "%n folders", nullptr, n); }

// At most five of `names`, then how many more.
QString listedText(const QStringList& names) {
  constexpr qsizetype kNamed = 5;
  const QString listed = names.mid(0, kNamed).join(QStringLiteral(", "));
  if (names.size() <= kNamed) {
    return listed;
  }
  return QCoreApplication::translate("mitcad::moving", "%1 and %n more", nullptr,
                                     static_cast<int>(names.size() - kNamed))
      .arg(listed);
}

// Where an answer lists the designs whose saved versions wait, and those
// whose older ones could not go (mitcad#6491).
struct VersionList {
  QLatin1String object;
  QLatin1String list;
};
constexpr VersionList kWaiting{QLatin1String("status"), QLatin1String("history_waiting")};
constexpr VersionList kLeftOut{QLatin1String("uploaded"), QLatin1String("history_left_out")};

QJsonArray versionsOf(const QJsonObject& answer, const VersionList& where) {
  return answer.value(where.object).toObject().value(where.list).toArray();
}

QStringList designNames(const QJsonArray& paths) {
  QStringList names;
  for (const QJsonValue& path : paths) {
    names << designName(path.toString());
  }
  return names;
}

} // namespace

QStringList Listing::folders() const {
  QSet<QString> seen;
  QStringList out;
  for (const QString& path : designs) {
    const qsizetype slash = path.lastIndexOf(QLatin1Char('/'));
    const QString folder = slash < 0 ? QString() : path.left(slash);
    if (!seen.contains(folder)) {
      seen.insert(folder);
      out << folder;
    }
  }
  sortPaths(out);
  return out;
}

bool isDesign(const QString& path) {
  const QString name = path.section(QLatin1Char('/'), -1);
  return name.size() > 7 && name.endsWith(QLatin1String(".mitcad"), Qt::CaseInsensitive);
}

Listing listingOf(const QStringList& paths) {
  Listing listing;
  for (const QString& raw : paths) {
    const QString path = QDir::fromNativeSeparators(raw);
    if (isMark(path, kReleases)) {
      ++listing.releases;
    }
    listing.milestones = listing.milestones || isMark(path, kMilestones);
    if (leftOut(path)) {
      continue;
    }
    (isDesign(path) ? listing.designs : listing.others) << path;
  }
  sortPaths(listing.designs);
  sortPaths(listing.others);
  return listing;
}

Listing listProject(const QString& root) {
  QStringList paths;
  // Folders to read, relative to `root` ("" its top); git's folders and
  // the project's `.mitcad/` folder are never entered.
  QStringList pending{QString()};
  while (!pending.isEmpty() && paths.size() < kMaxFiles) {
    const QString relative = pending.takeLast();
    const QDir dir(relative.isEmpty() ? root : QDir(root).filePath(relative));
    const QFileInfoList entries =
        dir.entryInfoList(QDir::Files | QDir::Dirs | QDir::Hidden | QDir::NoSymLinks | QDir::NoDotAndDotDot);
    for (const QFileInfo& entry : entries) {
      const QString path = relative.isEmpty() ? entry.fileName() : relative + QLatin1Char('/') + entry.fileName();
      if (leftOut(path)) {
        continue;
      }
      if (entry.isDir()) {
        pending << path;
      } else if (paths.size() < kMaxFiles) {
        paths << path;
      }
    }
  }
  // Its releases and milestones, the parts of `.mitcad/` the form names.
  for (const QLatin1String folder : {kReleases, kMilestones}) {
    const QStringList marks =
        QDir(QDir(root).filePath(QString(folder))).entryList(QDir::Files | QDir::Hidden | QDir::NoSymLinks);
    for (const QString& name : marks) {
      paths << QString(folder + name);
    }
  }
  return listingOf(paths);
}

QString titleText(const QString& name) { return tr("Move the project “%1” to MitCad Cloud").arg(name); }

QString countText(const Listing& listing) {
  const int designs = static_cast<int>(listing.designs.size());
  const QStringList folders = listing.folders();
  if (folders.isEmpty() || (folders.size() == 1 && folders.first().isEmpty())) {
    return designsText(designs);
  }
  return tr("%1 in %2").arg(designsText(designs), foldersText(static_cast<int>(folders.size())));
}

QString designLine(const QString& path) {
  const qsizetype slash = path.lastIndexOf(QLatin1Char('/'));
  if (slash < 0) {
    return path;
  }
  const QString folder = path.left(slash).split(QLatin1Char('/')).join(QStringLiteral(" › "));
  return tr("%1 — in %2").arg(path.mid(slash + 1), folder);
}

QString othersText(const Listing& listing) {
  if (listing.others.isEmpty()) {
    return {};
  }
  return QCoreApplication::translate("mitcad::moving",
                                     "%n other files stay on this computer: only designs are uploaded.", nullptr,
                                     static_cast<int>(listing.others.size()));
}

QString releasesText(const Listing& listing) {
  if (listing.releases == 0) {
    return {};
  }
  return QCoreApplication::translate(
      "mitcad::moving", "%n releases stay marked only in the local project: MitCad Cloud keeps no releases.", nullptr,
      listing.releases);
}

QString milestonesText(const Listing& listing) {
  return listing.milestones
             ? tr("Milestones stay marked only in the local project: MitCad Cloud keeps no milestones.")
             : QString();
}

QString noDesignsText(const QString& name) {
  return tr("“%1” has no designs to move: only designs go to MitCad Cloud.").arg(name);
}

QString remoteText(const QString& host, bool publicCopy) {
  if (host.isEmpty()) {
    return publicCopy ? tr("Its versions are also in a git remote: the copy in MitCad Cloud is public.")
                      : tr("Its versions are also in a git remote: the copy in MitCad Cloud is private to the "
                           "organization.");
  }
  return (publicCopy ? tr("Its versions are also on %1: the copy in MitCad Cloud is public.")
                     : tr("Its versions are also on %1: the copy in MitCad Cloud is private to the organization."))
      .arg(host);
}

QString whereText(const QString& where, bool publicCopy, int projects) {
  if (!publicCopy) {
    return tr("In %1: private to the organization.").arg(where);
  }
  return (projects > 1 ? tr("In %1 as drafts: public from their first save; Publish lists each in the gallery.")
                       : tr("In %1 as a draft: public from its first save; Publish lists it in the gallery."))
      .arg(where);
}

QString movedText(const QString& name, const QString& where, bool publicCopy) {
  return tr("“%1” moved to MitCad Cloud.").arg(name) + QLatin1Char(' ') + whereText(where, publicCopy);
}

QString versionsWaitText(const QJsonObject& answer) {
  const QStringList names = designNames(versionsOf(answer, kWaiting));
  return names.isEmpty() ? QString()
                         : tr("The saved versions of %1 are not all in MitCad Cloud yet. The project's next upload "
                              "goes on with them.")
                               .arg(listedText(names));
}

QString versionsLeftOutText(const QJsonObject& answer) {
  const QStringList names = designNames(versionsOf(answer, kLeftOut));
  return names.isEmpty() ? QString()
                         : tr("MitCad Cloud gets only the newest version of %1: the earlier saved versions could not "
                              "all be uploaded.")
                               .arg(listedText(names));
}

QString savedVersionsText(const QJsonObject& answer) {
  QStringList texts{versionsWaitText(answer), versionsLeftOutText(answer)};
  texts.removeAll(QString());
  return texts.join(QLatin1Char(' '));
}

QJsonObject withSavedVersions(const QJsonObject& sum, const QJsonObject& answer) {
  QJsonObject out = sum;
  for (const VersionList& where : {kWaiting, kLeftOut}) {
    QJsonArray paths = versionsOf(sum, where);
    const QJsonArray more = versionsOf(answer, where);
    for (const QJsonValue& path : more) {
      paths.append(path);
    }
    if (!paths.isEmpty()) {
      out.insert(where.object, QJsonObject{{where.list, paths}});
    }
  }
  return out;
}

QString projectPage(const QString& projectId) {
  return projectId.isEmpty() ? QString() : QStringLiteral("/p/%1").arg(projectId);
}

QString newestText() { return tr("The newest version of each design"); }

QString historyText() { return tr("All saved history (every saved version, oldest first)"); }

QString noHistoryText() { return tr("This project keeps no versions on this computer."); }

QString staysText() {
  return tr("The local folder stays as it is; MitCad works in the MitCad Cloud copy from now on.");
}

int topFolders(const QVector<spaces::Part>& parts) {
  return static_cast<int>(std::count_if(parts.begin(), parts.end(),
                                        [](const spaces::Part& part) { return part.part != QLatin1String("/"); }));
}

QString oneProjectText(const QString& name, int folders) {
  return QCoreApplication::translate(
             "mitcad::moving", "%1 with its %n folders is one project: one license, one history, one card in the gallery",
             nullptr, folders)
      .arg(name);
}

QString perFolderText(const QString& name, int folders) {
  return QCoreApplication::translate(
             "mitcad::moving", "A folder %1 with one project for each of its %n top-level folders", nullptr, folders)
      .arg(name);
}

QString partsText(const QVector<spaces::Part>& parts) {
  QStringList shown;
  for (qsizetype i = 0; i < parts.size() && i < 3; ++i) {
    shown << QCoreApplication::translate("mitcad::moving", "%1: %n designs", nullptr, parts.at(i).designs)
                 .arg(parts.at(i).name);
  }
  if (parts.size() > 3) {
    shown << QCoreApplication::translate("mitcad::moving", "and %n more projects", nullptr,
                                         static_cast<int>(parts.size()) - 3);
  }
  return shown.join(QLatin1Char('\n'));
}

QString movedFolderText(const QString& name, const QString& where, bool publicCopy, int made) {
  return QCoreApplication::translate("mitcad::moving", "“%1” is in MitCad Cloud as a folder with %n projects.",
                                     nullptr, made)
             .arg(name) +
         QLatin1Char(' ') +
         whereText(placeText(where, name), publicCopy, made);
}

QString designName(const QString& path) {
  const QString name = QFileInfo(path).fileName();
  return isDesign(name) ? name.left(name.size() - 7) : name;
}

QString publishTitleText(const QString& design) { return tr("Publish “%1” to MitCad Cloud").arg(design); }

QString publishCopyText() {
  return tr("A copy of this design becomes a project of its own; the design here stays as it is.");
}

QString publishReviewText() {
  return tr("The project is made at once, with no review; Submit to Community Library sends a library to review "
            "first.");
}

QString placeText(const QString& group, const QString& folder) {
  return folder.isEmpty() ? group : group + QStringLiteral(" › ") + folder;
}

QString publishedText(const QString& name, const QString& where, bool publicCopy) {
  return tr("A copy of “%1” is in MitCad Cloud as a project of its own.").arg(name) + QLatin1Char(' ') +
         whereText(where, publicCopy);
}

QString galleryText(const QString& name, const QString& where) {
  return tr("A copy of “%1” is published in the Community gallery as a project of its own, kept in %2.")
      .arg(name, where);
}

QString notPublishedText(const QString& name, const QString& error) {
  QString why = error.trimmed();
  while (why.endsWith(QLatin1Char('.'))) {
    why.chop(1);
  }
  return tr("“%1” is in MitCad Cloud as a draft but could not be published: %2. Publish… on its card on the Start "
            "page tries again.")
      .arg(name, why);
}

QString publicationPage(const QString& shortId) {
  return shortId.isEmpty() ? QString() : QStringLiteral("/m/%1").arg(shortId);
}

QString publishSaveText() {
  return tr("This design is saved in MitCad Cloud as a project of its own; every save of it goes there.");
}

QString savedText(const QString& name, const QString& where, bool publicCopy) {
  return tr("“%1” is saved in MitCad Cloud as a project of its own; every save goes there.").arg(name) +
         QLatin1Char(' ') + whereText(where, publicCopy);
}

QString savedGalleryText(const QString& name, const QString& where) {
  return tr("“%1” is published in the Community gallery and saved in %2; every save goes there.").arg(name, where);
}

QString stagedDesignFileName(const QString& name) {
  QString file;
  for (const QChar c : name.trimmed()) {
    file += (c < QLatin1Char(' ') || QStringLiteral("\\/:*?\"<>|").contains(c)) ? QLatin1Char('-') : c;
  }
  while (file.endsWith(QLatin1Char('.')) || file.endsWith(QLatin1Char(' '))) {
    file.chop(1);
  }
  if (file.isEmpty()) {
    file = QStringLiteral("Design");
  }
  return isDesign(file) ? file : file + QStringLiteral(".mitcad");
}

} // namespace mitcad::moving
