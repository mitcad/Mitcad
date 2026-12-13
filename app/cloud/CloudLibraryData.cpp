// SPDX-License-Identifier: MIT
#include "CloudLibraryData.hpp"

#include <algorithm>

#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDir>
#include <QJsonArray>
#include <QJsonValue>
#include <QStandardPaths>

namespace mitcad::cloudlibrary {
namespace {

// The context lupdate gives tr() in this namespace.
QString tr(const char* text) { return QCoreApplication::translate("mitcad::cloudlibrary", text); }

QStringList strings(const QJsonValue& value) {
  QStringList list;
  for (const QJsonValue& item : value.toArray()) {
    if (item.isString()) {
      list << item.toString();
    }
  }
  return list;
}

QString str(const QJsonObject& object, const char* key) {
  return object.value(QLatin1String(key)).toString();
}

QJsonObject withService(const char* cmd, const QString& service) {
  return {{QStringLiteral("cmd"), QLatin1String(cmd)}, {QStringLiteral("service"), service}};
}

// "Fasteners / Screws" and "fasteners/screws" are one place.
QString placeKey(const QString& path) {
  QStringList names;
  for (const QString& name : path.split(QLatin1Char('/'), Qt::SkipEmptyParts)) {
    if (!name.trimmed().isEmpty()) {
      names << name.trimmed().toLower();
    }
  }
  return names.join(QLatin1Char('/'));
}

} // namespace

QJsonObject groupsCommand(const QString& service, const QString& q) {
  QJsonObject command = withService("community_groups", service);
  if (!q.trimmed().isEmpty()) {
    command.insert(QStringLiteral("q"), q.trimmed());
  }
  return command;
}

QJsonObject componentsCommand(const QString& service, const QString& q, const QString& category) {
  QJsonObject command = withService("library_components", service);
  if (!q.trimmed().isEmpty()) {
    command.insert(QStringLiteral("q"), q.trimmed());
  }
  if (!category.trimmed().isEmpty()) {
    command.insert(QStringLiteral("category"), category.trimmed());
  }
  command.insert(QStringLiteral("limit"), 48);
  return command;
}

QJsonObject libraryComponentsCommand(const QString& service, const QString& library) {
  QJsonObject command = withService("library_components", service);
  command.insert(QStringLiteral("library"), library);
  command.insert(QStringLiteral("limit"), 48);
  return command;
}

QJsonObject infoCommand(const QString& service, const QString& library) {
  QJsonObject command = withService("library_info", service);
  command.insert(QStringLiteral("library"), library);
  return command;
}

QJsonObject placementCommand(const QString& service, const QString& library) {
  QJsonObject command = withService("library_placement", service);
  command.insert(QStringLiteral("library"), library);
  return command;
}

QJsonObject changesCommand(const QString& service, const QString& dir) {
  QJsonObject command = withService("library_changes", service);
  command.insert(QStringLiteral("dir"), dir);
  return command;
}

QJsonObject submitCommand(const QString& service, const QString& dir, const QString& stage, const QString& notes) {
  QJsonObject command = withService("library_submit", service);
  command.insert(QStringLiteral("dir"), dir);
  command.insert(QStringLiteral("stage"), stage);
  if (!notes.trimmed().isEmpty()) {
    command.insert(QStringLiteral("notes"), notes.trimmed());
  }
  return command;
}

QJsonObject fetchCommand(const QString& service, const QString& library, const QString& version,
                         const QString& cache) {
  QJsonObject command = withService("community_library_fetch", service);
  command.insert(QStringLiteral("library"), library);
  if (!version.isEmpty()) {
    command.insert(QStringLiteral("version"), version);
  }
  command.insert(QStringLiteral("cache"), cache);
  return command;
}

QList<Group> readGroups(const QJsonObject& answer) {
  QList<Group> groups;
  for (const QJsonValue& value : answer.value(QStringLiteral("items")).toArray()) {
    const QJsonObject item = value.toObject();
    Group group;
    group.id = str(item, "id");
    group.parentId = str(item, "parent_id");
    group.name = str(item, "name");
    group.path = str(item, "path");
    group.synonyms = strings(item.value(QStringLiteral("synonyms")));
    group.components = item.value(QStringLiteral("components")).toInt();
    if (!group.path.isEmpty()) {
      groups << group;
    }
  }
  return groups;
}

QList<Component> readComponents(const QJsonObject& answer) {
  QList<Component> components;
  for (const QJsonValue& value : answer.value(QStringLiteral("items")).toArray()) {
    const QJsonObject item = value.toObject();
    const QJsonObject library = item.value(QStringLiteral("library")).toObject();
    Component component;
    component.library = str(library, "key");
    component.libraryName = str(library, "name");
    component.version = str(library, "version");
    component.official = library.value(QStringLiteral("official")).toBool();
    component.key = str(item, "key");
    component.name = str(item, "name");
    component.standard = str(item, "standard");
    component.category = str(item, "category");
    component.groupPath = item.value(QStringLiteral("group")).toObject().value(QStringLiteral("path")).toString();
    component.licence = str(item, "licence");
    component.tags = strings(item.value(QStringLiteral("tags")));
    component.verified = item.value(QStringLiteral("verified")).toBool();
    component.previewUrl = str(item, "preview_url");
    component.rows = item.value(QStringLiteral("rows")).toInt();
    if (!component.library.isEmpty() && !component.key.isEmpty()) {
      components << component;
    }
  }
  return components;
}

Review readReview(const QJsonObject& review) {
  Review out;
  out.version = str(review, "version");
  out.state = str(review, "state");
  out.reason = str(review, "reason");
  for (const QJsonValue& value : review.value(QStringLiteral("rejected")).toArray()) {
    const QJsonObject item = value.toObject();
    out.rejected << qMakePair(str(item, "component"), str(item, "reason"));
  }
  return out;
}

Changes readChanges(const QJsonObject& answer) {
  Changes changes;
  changes.baseVersion = str(answer, "base_version");
  changes.version = str(answer, "version");
  changes.added = strings(answer.value(QStringLiteral("added")));
  changes.removed = strings(answer.value(QStringLiteral("removed")));
  changes.changed = strings(answer.value(QStringLiteral("changed")));
  changes.fields = strings(answer.value(QStringLiteral("fields")));
  changes.missing = strings(answer.value(QStringLiteral("missing")));
  changes.review = readReview(answer.value(QStringLiteral("review")).toObject());
  changes.published = answer.value(QStringLiteral("published")).toBool();
  return changes;
}

QList<Placed> readPlacement(const QJsonObject& answer) {
  QList<Placed> placement;
  for (const QJsonValue& value : answer.value(QStringLiteral("items")).toArray()) {
    const QJsonObject item = value.toObject();
    Placed placed;
    placed.category = str(item, "category");
    placed.path = str(item, "path");
    placed.groupPath = item.value(QStringLiteral("group")).toObject().value(QStringLiteral("path")).toString();
    if (!placed.category.isEmpty() && !placed.groupPath.isEmpty()) {
      placement << placed;
    }
  }
  return placement;
}

QList<LibraryVersion> readVersions(const QJsonObject& answer) {
  QList<LibraryVersion> versions;
  const QJsonObject library = answer.value(QStringLiteral("library")).toObject();
  for (const QJsonValue& value : library.value(QStringLiteral("versions")).toArray()) {
    const QJsonObject item = value.toObject();
    LibraryVersion version;
    version.version = str(item, "version");
    version.state = str(item, "state");
    version.sizeBytes = static_cast<qint64>(item.value(QStringLiteral("size_bytes")).toDouble());
    version.components = item.value(QStringLiteral("components")).toInt();
    const bool approved = version.state.isEmpty() || version.state == QLatin1String("approved");
    if (!version.version.isEmpty() && approved && !item.value(QStringLiteral("hidden")).toBool()) {
      versions << version;
    }
  }
  return versions;
}

QString sizeText(qint64 bytes) {
  if (bytes < 1000) {
    return tr("%1 bytes").arg(std::max<qint64>(bytes, 0));
  }
  if (bytes < 1000 * 1000) {
    return tr("%1 kB").arg(qRound(static_cast<double>(bytes) / 1000.0));
  }
  return tr("%1 MB").arg(QString::number(static_cast<double>(bytes) / (1000.0 * 1000.0), 'f', 1));
}

QString previewAddress(const QString& service, const QString& previewUrl) {
  const QString url = previewUrl.trimmed();
  if (url.isEmpty()) {
    return {};
  }
  if (url.startsWith(QLatin1String("https://")) || url.startsWith(QLatin1String("http://"))) {
    return url;
  }
  QString base = service.trimmed();
  while (base.endsWith(QLatin1Char('/'))) {
    base.chop(1);
  }
  // The service's address may name a path of its own; the preview's path
  // is from the host's root.
  const int scheme = static_cast<int>(base.indexOf(QStringLiteral("://")));
  const int path = scheme < 0 ? -1 : static_cast<int>(base.indexOf(QLatin1Char('/'), scheme + 3));
  if (path >= 0 && url.startsWith(QLatin1Char('/'))) {
    base = base.left(path);
  }
  return url.startsWith(QLatin1Char('/')) ? base + url : base + QLatin1Char('/') + url;
}

QString previewPath(const QString& folder, const QString& service, const QString& library, const QString& version,
                    const QString& component) {
  const QByteArray text = QStringList{service, library, version, component}.join(QLatin1Char('\n')).toUtf8();
  const QString key = QString::fromLatin1(QCryptographicHash::hash(text, QCryptographicHash::Sha1).toHex());
  return QDir(folder).filePath(QStringLiteral("library-previews/%1.png").arg(key));
}

bool placementChangesPlaces(const QList<Placed>& placement) {
  for (const Placed& placed : placement) {
    if (placeKey(placed.path) != placeKey(placed.groupPath)) {
      return true;
    }
  }
  return false;
}

QJsonObject placementApplyCommand(const QString& dir, const QList<Placed>& placement) {
  QJsonArray entries;
  for (const Placed& placed : placement) {
    if (placeKey(placed.path) == placeKey(placed.groupPath)) {
      continue;
    }
    entries.append(QJsonObject{{QStringLiteral("category"), placed.category},
                               {QStringLiteral("path"), placed.path},
                               {QStringLiteral("group"), placed.groupPath}});
  }
  return {{QStringLiteral("cmd"), QStringLiteral("library_placement_apply")},
          {QStringLiteral("dir"), dir},
          {QStringLiteral("placement"), entries}};
}

QString reviewText(const Review& review) {
  if (review.state == QLatin1String("in_review")) {
    return tr("Version %1 is in review: nobody else sees it until a curator approves it.").arg(review.version);
  }
  if (review.state == QLatin1String("approved")) {
    return tr("Version %1 is approved and listed in the Community library.").arg(review.version);
  }
  if (review.state == QLatin1String("rejected")) {
    return review.reason.trimmed().isEmpty()
               ? tr("Version %1 was not approved.").arg(review.version)
               : tr("Version %1 was not approved: %2").arg(review.version, review.reason.trimmed());
  }
  return {};
}

QStringList rejectedLines(const Review& review, const QList<QPair<QString, QString>>& names) {
  QStringList lines;
  for (const auto& [component, reason] : review.rejected) {
    QString name;
    for (const auto& [id, shown] : names) {
      if (id == component) {
        name = shown;
      }
    }
    if (name.isEmpty()) {
      name = tr("A component no longer in the library");
    }
    lines << (reason.trimmed().isEmpty() ? name : QStringLiteral("%1: %2").arg(name, reason.trimmed()));
  }
  return lines;
}

QString errorText(const QJsonObject& answer) {
  const QJsonObject error = answer.value(QStringLiteral("error")).toObject();
  if (error.isEmpty()) {
    return {};
  }
  const QString cls = error.value(QStringLiteral("class")).toString();
  const QString code = error.value(QStringLiteral("detail")).toObject().value(QStringLiteral("code")).toString();
  if (code == QLatin1String("cloud_off")) {
    return tr("MitCad Cloud is off.");
  }
  if (cls == QLatin1String("network") || cls == QLatin1String("timed_out")) {
    return tr("MitCad Cloud is not reachable just now.");
  }
  if (cls == QLatin1String("too_many_requests")) {
    return tr("MitCad Cloud has had many requests from this computer. Try again in a while.");
  }
  if (cls == QLatin1String("signed_out")) {
    return tr("Sending a library needs a MitCad Cloud account: sign in first.");
  }
  if (cls == QLatin1String("sign_in_ended")) {
    return tr("Your MitCad Cloud sign-in has ended. Sign in again.");
  }
  if (cls == QLatin1String("not_found")) {
    return tr("MitCad Cloud does not have it, or you cannot see it.");
  }
  if (cls == QLatin1String("forbidden")) {
    return tr("You do not have the right for this.");
  }
  if (cls == QLatin1String("quota_exceeded")) {
    return tr("Your MitCad Cloud storage is full.");
  }
  if (cls == QLatin1String("cancelled")) {
    return tr("Stopped.");
  }
  // The library's own problems and the service's refusals of a version
  // come in words (the library check, a version sent before).
  const QString message = error.value(QStringLiteral("message")).toString().trimmed();
  if ((cls == QLatin1String("invalid") || cls == QLatin1String("bad_request") || cls == QLatin1String("other")) &&
      !message.isEmpty()) {
    QString sentence = message;
    sentence[0] = sentence[0].toUpper();
    if (!sentence.endsWith(QLatin1Char('.'))) {
      sentence += QLatin1Char('.');
    }
    return sentence;
  }
  return tr("MitCad Cloud could not answer this just now.");
}

QString stageFolder(const QString& service, const QString& library) {
  const QString key = QString::fromLatin1(
      QCryptographicHash::hash(service.toUtf8(), QCryptographicHash::Sha1).toHex().left(12));
  QString base = qEnvironmentVariable("MITCAD_COMMUNITY_LIBRARIES_DIR");
  if (base.isEmpty()) {
    base = QDir(QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation))
               .filePath(QStringLiteral("community-libraries"));
  }
  return QDir(base).filePath(QStringLiteral("%1/%2").arg(key, library));
}

QJsonObject myLibrariesCommand(const QString& service) { return withService("my_libraries", service); }

QList<AccountLibrary> readMyLibraries(const QJsonObject& answer) {
  QList<AccountLibrary> libraries;
  for (const QJsonValue& value : answer.value(QStringLiteral("items")).toArray()) {
    const QJsonObject item = value.toObject();
    AccountLibrary library;
    library.key = str(item, "key");
    library.name = str(item, "name");
    library.version = str(item, "version");
    library.newestVersion = str(item, "newest_version");
    library.newestState = str(item, "newest_state");
    library.newestReason = str(item, "newest_reason");
    if (!library.key.isEmpty()) {
      libraries << library;
    }
  }
  return libraries;
}

QStringList missingOf(const QJsonObject& answer) {
  return strings(answer.value(QStringLiteral("error"))
                     .toObject()
                     .value(QStringLiteral("detail"))
                     .toObject()
                     .value(QStringLiteral("missing")));
}

QString idFromName(const QString& name, const QStringList& taken, const QString& fallback) {
  // Accents apart from their letters, then dropped.
  const QString plain = name.normalized(QString::NormalizationForm_KD);
  QString base;
  for (const QChar c : plain) {
    const char16_t u = c.unicode();
    if ((u >= u'a' && u <= u'z') || (u >= u'0' && u <= u'9')) {
      base += c;
    } else if (u >= u'A' && u <= u'Z') {
      base += QChar(char16_t(u - u'A' + u'a'));
    } else if (c.category() == QChar::Mark_NonSpacing) {
      continue;
    } else if (!base.isEmpty() && !base.endsWith(QLatin1Char('-'))) {
      base += QLatin1Char('-');
    }
  }
  // Room for a number after it within 64 characters.
  base = base.left(56);
  while (base.endsWith(QLatin1Char('-'))) {
    base.chop(1);
  }
  if (base.size() < 2) {
    base = fallback;
  }
  if (!taken.contains(base)) {
    return base;
  }
  for (int n = 2;; ++n) {
    const QString id = QStringLiteral("%1-%2").arg(base).arg(n);
    if (!taken.contains(id)) {
      return id;
    }
  }
}

namespace {

// A version's numbers, "" parts as nothing; empty when it is not numbers
// separated by dots (a label after '-' left out).
QList<qulonglong> versionNumbers(const QString& version) {
  QList<qulonglong> numbers;
  const QString head = version.trimmed().section(QLatin1Char('-'), 0, 0);
  if (head.isEmpty()) {
    return numbers;
  }
  for (const QString& part : head.split(QLatin1Char('.'))) {
    bool ok = false;
    const qulonglong number = part.toULongLong(&ok);
    if (!ok || part.isEmpty() || part.size() > 9) {
      return {};
    }
    numbers << number;
  }
  return numbers;
}

} // namespace

int compareVersions(const QString& a, const QString& b) {
  const QList<qulonglong> left = versionNumbers(a);
  const QList<qulonglong> right = versionNumbers(b);
  for (qsizetype i = 0; i < std::max(left.size(), right.size()); ++i) {
    const qulonglong x = i < left.size() ? left.at(i) : 0;
    const qulonglong y = i < right.size() ? right.at(i) : 0;
    if (x != y) {
      return x < y ? -1 : 1;
    }
  }
  return 0;
}

QString nextPatchVersion(const QString& version) {
  QList<qulonglong> numbers = versionNumbers(version);
  if (numbers.isEmpty()) {
    return QStringLiteral("1.0.0");
  }
  while (numbers.size() < 3) {
    numbers << 0;
  }
  numbers.last() += 1;
  QStringList parts;
  for (const qulonglong number : numbers) {
    parts << QString::number(number);
  }
  return parts.join(QLatin1Char('.'));
}

QString versionToSend(const QString& current, const QString& lastSent) {
  if (lastSent.trimmed().isEmpty() || compareVersions(current, lastSent) > 0) {
    return current.trimmed();
  }
  return nextPatchVersion(lastSent);
}

QString sentText(const QString& libraryName, const Review& review) {
  if (review.state == QLatin1String("in_review")) {
    return tr("Sent %1 %2 to MitCad Cloud: in review; it is public once a curator approves it.")
        .arg(libraryName, review.version);
  }
  if (review.state == QLatin1String("approved")) {
    return tr("Sent %1 %2 to MitCad Cloud: approved and listed in the Community library.")
        .arg(libraryName, review.version);
  }
  return tr("Sent %1 %2 to MitCad Cloud.").arg(libraryName, review.version);
}

// --- A Community library on this computer (mitcad#4192)

namespace {

// An address as compared: no scheme, lower case, '/' between folders, no
// trailing '/' or ".git".
QString addressKey(const QString& url) {
  QString text = url.trimmed().toLower();
  text.replace(QLatin1Char('\\'), QLatin1Char('/'));
  for (const QLatin1String scheme : {QLatin1String("https://"), QLatin1String("http://")}) {
    if (text.startsWith(scheme)) {
      text = text.mid(scheme.size());
      break;
    }
  }
  while (text.endsWith(QLatin1Char('/'))) {
    text.chop(1);
  }
  if (text.endsWith(QLatin1String(".git"))) {
    text.chop(4);
  }
  return text;
}

// A kept version's tag as its version: "v0.1.0" -> "0.1.0"; "" without one.
QString versionOfLabel(const QString& label) {
  const QString text = label.trimmed();
  if (text.size() > 1 && (text.at(0) == QLatin1Char('v') || text.at(0) == QLatin1Char('V')) && text.at(1).isDigit()) {
    return text.mid(1);
  }
  return text;
}

} // namespace

QString libraryOfAddress(const QString& service, const QString& url) {
  const QString base = addressKey(service);
  const QString key = addressKey(url);
  const QString prefix = base + QStringLiteral("/libraries/");
  if (base.isEmpty() || !key.startsWith(prefix)) {
    return {};
  }
  const QString id = key.mid(prefix.size());
  if (id.isEmpty() || id.contains(QLatin1Char('/'))) {
    return {};
  }
  // The id as the address writes it.
  QString written = url.trimmed();
  written.replace(QLatin1Char('\\'), QLatin1Char('/'));
  while (written.endsWith(QLatin1Char('/'))) {
    written.chop(1);
  }
  if (written.endsWith(QLatin1String(".git"), Qt::CaseInsensitive)) {
    written.chop(4);
  }
  return written.section(QLatin1Char('/'), -1);
}

QList<OfferedVersion> offeredVersions(const QJsonArray& kept, const QList<LibraryVersion>& cloud) {
  QList<OfferedVersion> out;
  for (const QJsonValue& value : kept) {
    const QJsonObject item = value.toObject();
    OfferedVersion version;
    version.rev = str(item, "rev");
    if (version.rev.isEmpty()) {
      continue;
    }
    version.version = versionOfLabel(str(item, "label"));
    version.text = str(item, "text").isEmpty() ? version.rev.left(7) : str(item, "text");
    out << version;
  }
  for (const LibraryVersion& known : cloud) {
    if (known.version.isEmpty()) {
      continue;
    }
    bool have = false;
    for (OfferedVersion& version : out) {
      // The cache tags a version as MitCad Cloud names it (v<version>).
      if (version.version == known.version) {
        version.sizeBytes = known.sizeBytes;
        have = true;
      }
    }
    if (!have) {
      OfferedVersion version;
      version.version = known.version;
      version.text = tr("%1 (not downloaded)").arg(known.version);
      version.sizeBytes = known.sizeBytes;
      out << version;
    }
  }
  std::stable_sort(out.begin(), out.end(), [](const OfferedVersion& a, const OfferedVersion& b) {
    if (a.version.isEmpty() || b.version.isEmpty()) {
      return !a.version.isEmpty() && b.version.isEmpty();
    }
    return compareVersions(a.version, b.version) > 0;
  });
  return out;
}

QString newerVersion(const QJsonArray& kept, const QList<LibraryVersion>& cloud) {
  QString newestKept;
  for (const QJsonValue& value : kept) {
    const QString version = versionOfLabel(str(value.toObject(), "label"));
    if (!version.isEmpty() && (newestKept.isEmpty() || compareVersions(version, newestKept) > 0)) {
      newestKept = version;
    }
  }
  QString newer;
  for (const LibraryVersion& known : cloud) {
    if (known.version.isEmpty() || (!newestKept.isEmpty() && compareVersions(known.version, newestKept) <= 0)) {
      continue;
    }
    if (newer.isEmpty() || compareVersions(known.version, newer) > 0) {
      newer = known.version;
    }
  }
  return newer;
}

} // namespace mitcad::cloudlibrary
