// SPDX-License-Identifier: MIT
#include "CloudLibraryData.hpp"

#include <algorithm>

#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDateTime>
#include <QDir>
#include <QJsonArray>
#include <QJsonValue>
#include <QLocale>
#include <QRegularExpression>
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

// The names of a list of objects that each have a `name`.
QStringList namesOf(const QJsonValue& value) {
  QStringList list;
  for (const QJsonValue& item : value.toArray()) {
    list << str(item.toObject(), "name");
  }
  return list;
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

// A version's or a card's access level; "everyone" when it names none (a
// service without subscriptions).
QString accessOf(const QJsonObject& object) {
  const QString access = str(object, "access");
  return access.isEmpty() ? QStringLiteral("everyone") : access;
}

// The MitCad that a version needs and this one is not (its `needs_mitcad`,
// mitcad#7272); "" for one that works here.
QString mitcadNeeded(const QJsonObject& version) {
  return str(version.value(QStringLiteral("needs_mitcad")).toObject(), "mitcad");
}

} // namespace

QJsonObject groupsCommand(const QString& service, const QString& q) {
  QJsonObject command = withService("community_groups", service);
  if (!q.trimmed().isEmpty()) {
    command.insert(QStringLiteral("q"), q.trimmed());
  }
  return command;
}

QJsonObject groupCountsCommand(const QString& service, const QString& units, const QString& region) {
  QJsonObject command = groupsCommand(service, QString());
  if (!units.isEmpty()) {
    command.insert(QStringLiteral("units"), units);
  }
  if (!region.isEmpty()) {
    command.insert(QStringLiteral("region"), region);
  }
  return command;
}

QJsonObject componentsCommand(const QString& service, const QString& q, const QString& category, bool subscriber,
                              const QString& cursor) {
  QJsonObject command = withService("library_components", service);
  if (!q.trimmed().isEmpty()) {
    command.insert(QStringLiteral("q"), q.trimmed());
  }
  if (!category.trimmed().isEmpty()) {
    command.insert(QStringLiteral("category"), category.trimmed());
  }
  if (subscriber) {
    command.insert(QStringLiteral("subscriber"), true);
  }
  command.insert(QStringLiteral("limit"), kPageComponents);
  if (!cursor.isEmpty()) {
    command.insert(QStringLiteral("cursor"), cursor);
  }
  return command;
}

QString nextCursor(const QJsonObject& answer) { return str(answer, "next_cursor"); }

QJsonObject libraryComponentsCommand(const QString& service, const QString& library, bool subscriber,
                                     const QString& cursor) {
  QJsonObject command = withService("library_components", service);
  command.insert(QStringLiteral("library"), library);
  if (subscriber) {
    command.insert(QStringLiteral("subscriber"), true);
  }
  command.insert(QStringLiteral("limit"), kPageComponents);
  if (!cursor.isEmpty()) {
    command.insert(QStringLiteral("cursor"), cursor);
  }
  return command;
}

QJsonObject infoCommand(const QString& service, const QString& library, const QString& cache) {
  QJsonObject command = withService("library_info", service);
  command.insert(QStringLiteral("library"), library);
  if (!cache.isEmpty()) {
    command.insert(QStringLiteral("cache"), cache);
  }
  return command;
}

QJsonObject placementCommand(const QString& service, const QString& library, const QString& cache) {
  QJsonObject command = withService("library_placement", service);
  command.insert(QStringLiteral("library"), library);
  if (!cache.isEmpty()) {
    command.insert(QStringLiteral("cache"), cache);
  }
  return command;
}

QJsonObject changesCommand(const QString& service, const QString& dir) {
  QJsonObject command = withService("library_changes", service);
  command.insert(QStringLiteral("dir"), dir);
  return command;
}

QJsonObject viewsCommand(const QString& service, const QString& dir, const QString& stage) {
  QJsonObject command = withService("library_views", service);
  command.insert(QStringLiteral("dir"), dir);
  command.insert(QStringLiteral("stage"), stage);
  return command;
}

QJsonObject submitCommand(const QString& service, const QString& dir, const QString& stage, const QString& notes,
                          const QJsonArray& views) {
  QJsonObject command = withService("library_submit", service);
  command.insert(QStringLiteral("dir"), dir);
  command.insert(QStringLiteral("stage"), stage);
  if (!notes.trimmed().isEmpty()) {
    command.insert(QStringLiteral("notes"), notes.trimmed());
  }
  if (!views.isEmpty()) {
    command.insert(QStringLiteral("views"), views);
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
    group.shown = item.value(QStringLiteral("components_shown")).toInt(-1);
    group.formerPaths = strings(item.value(QStringLiteral("former_paths")));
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
    component.votes = readVotes(item);
    component.access = accessOf(library);
    component.unitSystem = str(item, "unit_system");
    component.standardsRegions = strings(item.value(QStringLiteral("standards_regions")));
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
  const QJsonObject connections = answer.value(QStringLiteral("connections")).toObject();
  changes.connectionsAdded = namesOf(connections.value(QStringLiteral("added")));
  changes.connectionsRemoved = namesOf(connections.value(QStringLiteral("removed")));
  changes.connectionsChanged = namesOf(connections.value(QStringLiteral("changed")));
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
    version.access = accessOf(item);
    // Null when the core does not know: the download then says.
    version.fetchable = item.value(QStringLiteral("can_fetch")).toBool(true);
    version.needsMitcad = mitcadNeeded(item);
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

namespace {

// The limit a refusal of the class too_many_requests names: "download.account",
// "download.space", "calls.account", "calls.token"; "" for another one.
QString refusedLimit(const QJsonObject& error) {
  if (error.value(QStringLiteral("class")).toString() != QLatin1String("too_many_requests")) {
    return {};
  }
  return error.value(QStringLiteral("detail"))
      .toObject()
      .value(QStringLiteral("details"))
      .toObject()
      .value(QStringLiteral("limit"))
      .toString();
}

// The service's own sentence of a daily limit that is used up ("Your daily
// download allowance is used up. It starts again at midnight UTC."), "" for
// any other failure.
QString dailyLimitWords(const QJsonObject& error) {
  constexpr int kLongest = 300;
  const QString limit = refusedLimit(error);
  if (!limit.startsWith(QLatin1String("download.")) && !limit.startsWith(QLatin1String("calls."))) {
    return {};
  }
  const QString said =
      error.value(QStringLiteral("detail")).toObject().value(QStringLiteral("message")).toString().simplified();
  return said.size() <= kLongest ? said : QString();
}

} // namespace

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
    // A daily limit used up: the service says which one and when it starts
    // again (mitcad#6917).
    const QString limit = dailyLimitWords(error);
    return limit.isEmpty() ? tr("MitCad Cloud has had many requests from this computer. Try again in a while.") : limit;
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
  if (needsSubscription(answer)) {
    return subscriptionText(error.value(QStringLiteral("detail"))
                                .toObject()
                                .value(QStringLiteral("details"))
                                .toObject()
                                .value(QStringLiteral("level"))
                                .toString());
  }
  if (cls == QLatin1String("needs_mitcad")) {
    const QJsonObject detail = error.value(QStringLiteral("detail")).toObject();
    return needsMitcadText(str(detail, "library"), str(detail, "mitcad"));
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

QString withoutText(const QJsonObject& answer) {
  // The first of them by name with the reason, the others counted.
  static constexpr qsizetype kNamed = 5;
  const auto listed = [&answer](const char* what) {
    const QJsonArray without =
        answer.value(QLatin1String(what)).toObject().value(QStringLiteral("without")).toArray();
    QStringList lines;
    for (const QJsonValue& value : without) {
      if (lines.size() == kNamed) {
        lines << tr("and %1 more").arg(without.size() - kNamed);
        break;
      }
      lines << tr("%1 (%2)").arg(str(value.toObject(), "name"), str(value.toObject(), "reason"));
    }
    return lines.join(QStringLiteral("; "));
  };
  QStringList text;
  if (const QString views = listed("views"); !views.isEmpty()) {
    text << tr("Sent without a 3D view: %1.").arg(views);
  }
  if (const QString tables = listed("tables"); !tables.isEmpty()) {
    text << tr("Sent without a table of sizes: %1.").arg(tables);
  }
  return text.join(QLatin1Char('\n'));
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

} // namespace

QString versionOfLabel(const QString& label) {
  const QString text = label.trimmed();
  if (text.size() > 1 && (text.at(0) == QLatin1Char('v') || text.at(0) == QLatin1Char('V')) && text.at(1).isDigit()) {
    return text.mid(1);
  }
  return text;
}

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
    version.text = keptVersionText(item);
    version.needsMitcad = mitcadNeeded(item);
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
      version.text = known.fetchable && known.needsMitcad.isEmpty() ? tr("%1 (not downloaded)").arg(known.version)
                                                                    : versionLabel(known);
      version.sizeBytes = known.sizeBytes;
      version.fetchable = known.fetchable;
      version.needsMitcad = known.needsMitcad;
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

namespace {

// The newest kept version that works here; "" for none.
QString newestKeptVersion(const QJsonArray& kept) {
  QString newest;
  for (const QJsonValue& value : kept) {
    const QString version = versionOfLabel(str(value.toObject(), "label"));
    if (!version.isEmpty() && mitcadNeeded(value.toObject()).isEmpty() &&
        (newest.isEmpty() || compareVersions(version, newest) > 0)) {
      newest = version;
    }
  }
  return newest;
}

} // namespace

QString newerVersion(const QJsonArray& kept, const QList<LibraryVersion>& cloud) {
  const QString newestKept = newestKeptVersion(kept);
  QString newer;
  for (const LibraryVersion& known : cloud) {
    if (known.version.isEmpty() || !known.needsMitcad.isEmpty() ||
        (!newestKept.isEmpty() && compareVersions(known.version, newestKept) <= 0)) {
      continue;
    }
    if (newer.isEmpty() || compareVersions(known.version, newer) > 0) {
      newer = known.version;
    }
  }
  return newer;
}

bool readSubscriberLibrariesShown(const QJsonObject& answer) {
  return answer.value(QStringLiteral("subscriber_libraries_shown")).toBool(false);
}

bool notOffered(const QJsonObject& answer) {
  return str(answer.value(QStringLiteral("error")).toObject(), "class") == QLatin1String("not_found");
}

QString accessBadge(const QString& access) {
  if (access == QLatin1String("pro")) {
    return tr("Pro");
  }
  return access == QLatin1String("enterprise") ? tr("Enterprise") : QString();
}

QList<LibraryVersion> shownVersions(const QList<LibraryVersion>& versions, bool shown) {
  if (shown) {
    return versions;
  }
  QList<LibraryVersion> open;
  for (const LibraryVersion& version : versions) {
    if (accessBadge(version.access).isEmpty()) {
      open << version;
    }
  }
  return open;
}

QString fetchErrorText(const QJsonObject& answer, bool shown) {
  if (!shown && needsSubscription(answer)) {
    return tr("MitCad Cloud does not offer this version now.");
  }
  if (str(answer.value(QStringLiteral("error")).toObject(), "class") == QLatin1String("signed_out")) {
    return tr("Downloading a library needs a MitCad Cloud account: sign in first.");
  }
  return errorText(answer);
}

// --- Votes on and reports of a component (mitcad#1962)

namespace {

// The longest text of a report the service takes.
constexpr int kMaxReportDetails = 4000;

QJsonObject ofComponent(const char* cmd, const QString& service, const QString& library, const QString& component) {
  QJsonObject command = withService(cmd, service);
  command.insert(QStringLiteral("library"), library);
  command.insert(QStringLiteral("component"), component);
  return command;
}

} // namespace

QJsonObject componentCommand(const QString& service, const QString& library, const QString& component) {
  return ofComponent("library_component", service, library, component);
}

QJsonObject voteCommand(const QString& service, const QString& library, const QString& component, int value) {
  QJsonObject command = ofComponent("library_component_vote", service, library, component);
  command.insert(QStringLiteral("value"), value);
  return command;
}

Votes readVotes(const QJsonObject& answer, int openReports) {
  Votes votes;
  votes.ups = answer.value(QStringLiteral("ups")).toInt();
  votes.downs = answer.value(QStringLiteral("downs")).toInt();
  votes.mine = answer.value(QStringLiteral("my_vote")).toInt();
  votes.openReports = answer.value(QStringLiteral("open_reports")).toInt(openReports);
  return votes;
}

int nextVote(int mine, int pressed) { return mine == pressed ? 0 : pressed; }

QString voteErrorText(const QJsonObject& answer) {
  const QJsonObject error = answer.value(QStringLiteral("error")).toObject();
  const QJsonObject detail = error.value(QStringLiteral("detail")).toObject();
  const QString cls = str(error, "class");
  const QString code = str(detail, "code");
  if (code == QLatin1String("own_library")) {
    return tr("You cannot vote on a component of your own library.");
  }
  if (code == QLatin1String("email_unverified")) {
    return tr("Your account's e-mail address is not verified yet. Open the link MitCad Cloud sent you, or ask for a "
              "new one on your account's page.");
  }
  if (code == QLatin1String("account_too_new")) {
    const QDateTime from = QDateTime::fromString(
        str(detail.value(QStringLiteral("details")).toObject(), "vote_from"), Qt::ISODateWithMs);
    return from.isValid() ? tr("Your account is new: it can vote from %1 on. You can report a problem now.")
                                .arg(QLocale().toString(from.toLocalTime(), QLocale::ShortFormat))
                          : tr("Your account is too new to vote yet. You can report a problem now.");
  }
  if (cls == QLatin1String("signed_out")) {
    return tr("Voting needs a MitCad Cloud account: sign in first.");
  }
  if (cls == QLatin1String("too_many_requests")) {
    return tr("You voted many times in a short while. Vote again later.");
  }
  return errorText(answer);
}

QList<QPair<QString, QString>> reportReasons() {
  return {{QStringLiteral("wrong_dimensions"), tr("Wrong dimensions against the standard")},
          {QStringLiteral("broken"), tr("Broken: it does not rebuild or open")},
          {QStringLiteral("wrong_rows"), tr("Wrong sizes in its table")},
          {QStringLiteral("licence"), tr("Wrong or missing license")},
          {QStringLiteral("copyright"), tr("It copies someone else's work (copyright)")},
          {QStringLiteral("trademark"), tr("It uses someone else's trademark")},
          {QStringLiteral("spam"), tr("Spam or ads")},
          {QStringLiteral("illegal"), tr("Illegal content")},
          {QStringLiteral("other"), tr("Something else")}};
}

QString reportMissing(const Report& report, bool account) {
  if (report.reason.isEmpty()) {
    return tr("Choose what is wrong.");
  }
  if (report.details.trimmed().toUcs4().size() > kMaxReportDetails) {
    return tr("Keep the details under 4,000 characters.");
  }
  if (!account) {
    const QString email = report.email.trimmed();
    if (report.reason == QLatin1String("copyright") && (report.name.trimmed().isEmpty() || email.isEmpty())) {
      return tr("Give your name and e-mail address: a copyright notice needs them, so that the uploader can answer.");
    }
    static const QRegularExpression address(QStringLiteral("^[^\\s@]+@[^\\s@]+\\.[^\\s@]+$"));
    if (!email.isEmpty() && !address.match(email).hasMatch()) {
      return tr("Enter an e-mail address like name@example.org, or leave it empty.");
    }
  }
  if (!report.goodFaith) {
    return tr("Confirm that the report is accurate and complete.");
  }
  return {};
}

QJsonObject reportCommand(const QString& service, const QString& library, const QString& component,
                          const Report& report, bool account) {
  QJsonObject command = ofComponent("library_component_report", service, library, component);
  command.insert(QStringLiteral("reason"), report.reason);
  command.insert(QStringLiteral("good_faith"), report.goodFaith);
  QList<QPair<QString, QString>> fields{{QStringLiteral("details"), report.details}};
  if (report.reason == QLatin1String("wrong_dimensions")) {
    fields << qMakePair(QStringLiteral("row"), report.row) << qMakePair(QStringLiteral("dimension"), report.dimension)
           << qMakePair(QStringLiteral("standard_value"), report.standardValue)
           << qMakePair(QStringLiteral("model_value"), report.modelValue);
  }
  if (!account) {
    fields << qMakePair(QStringLiteral("name"), report.name) << qMakePair(QStringLiteral("email"), report.email);
  }
  for (const auto& [field, text] : fields) {
    if (!text.trimmed().isEmpty()) {
      command.insert(field, text.trimmed());
    }
  }
  return command;
}

LinkedComponent readLinkedComponent(const QJsonObject& target) {
  LinkedComponent linked;
  const QList<Component> read = readComponents(
      {{QStringLiteral("items"), QJsonArray{target.value(QStringLiteral("component")).toObject()}}});
  if (!read.isEmpty()) {
    linked.component = read.first();
  }
  linked.versions = readVersions(target);
  linked.row = str(target, "row");
  linked.copy = target.value(QStringLiteral("copy")).toBool();
  return linked;
}

// --- Libraries for Pro and Enterprise subscribers (mitcad#6093)

LibraryVersion versionNamed(const QList<LibraryVersion>& versions, const QString& version) {
  for (const LibraryVersion& known : versions) {
    if (known.version == version) {
      return known;
    }
  }
  LibraryVersion named;
  named.version = version;
  return named;
}

QString versionLabel(const LibraryVersion& version) {
  if (!version.needsMitcad.isEmpty()) {
    return tr("%1 (needs MitCad %2)").arg(version.version, version.needsMitcad);
  }
  if (version.fetchable) {
    return version.version;
  }
  if (version.access == QLatin1String("enterprise")) {
    return tr("%1 (needs Enterprise)").arg(version.version);
  }
  return tr("%1 (needs Pro or Enterprise)").arg(version.version);
}

int preferredVersion(const QList<OfferedVersion>& versions) {
  for (qsizetype i = 0; i < versions.size(); ++i) {
    if (versions[i].needsMitcad.isEmpty() && (versions[i].downloaded() || versions[i].fetchable)) {
      return static_cast<int>(i);
    }
  }
  return versions.isEmpty() ? -1 : 0;
}

QString versionToGet(const QList<OfferedVersion>& versions, const QString& linked) {
  if (!linked.isEmpty()) {
    for (const OfferedVersion& version : versions) {
      if (versionOfLabel(version.version) == versionOfLabel(linked)) {
        return version.downloaded() ? QString() : version.version;
      }
    }
  }
  const int at = preferredVersion(versions);
  if (at < 0 || versions[at].downloaded() || !versions[at].fetchable || !versions[at].needsMitcad.isEmpty()) {
    return {};
  }
  return versions[at].version;
}

QString subscriptionText(const QString& access) {
  if (access == QLatin1String("enterprise")) {
    return tr("This library is for MitCad Enterprise subscribers: getting it needs an Enterprise subscription. "
              "Versions on this computer keep working without one.");
  }
  if (access == QLatin1String("pro")) {
    return tr("This library is for MitCad Pro subscribers: getting it needs a Pro or Enterprise subscription. "
              "Versions on this computer keep working without one.");
  }
  return tr("This library is for MitCad's subscribers: getting it needs a subscription. Versions on this computer "
            "keep working without one.");
}

bool needsSubscription(const QJsonObject& answer) {
  return str(answer.value(QStringLiteral("error")).toObject(), "class") == QLatin1String("subscription_required");
}

// --- Update in Insert from Library (mitcad#6917)

NewerVersions newerVersions(const QJsonArray& kept, const QList<LibraryVersion>& cloud) {
  QList<LibraryVersion> open;
  for (const LibraryVersion& version : cloud) {
    if (version.fetchable) {
      open << version;
    }
  }
  NewerVersions newer;
  newer.get = newerVersion(kept, open);
  const QString newest = newerVersion(kept, cloud);
  if (newest != newer.get) {
    newer.closed = versionNamed(cloud, newest);
  }
  newer.waiting = waitingVersion(cloud, newestKeptVersion(kept));
  return newer;
}

bool dailyDownloadsUsedUp(const QJsonObject& answer) {
  return refusedLimit(answer.value(QStringLiteral("error")).toObject()) == QLatin1String("download.account");
}

QString updateReportText(const UpdateReport& report) {
  const auto pairs = [](const QList<QPair<QString, QString>>& list, const QString& line) {
    QStringList lines;
    for (const auto& [name, what] : list) {
      lines << line.arg(name, what);
    }
    return lines.join(QLatin1Char('\n'));
  };
  QStringList parts;
  if (report.canceled) {
    parts << (report.updated.isEmpty()
                  ? tr("Update was canceled. No newer version was downloaded.")
                  : tr("Update was canceled. The versions downloaded before that stay on this computer."));
  }
  if (!report.updated.isEmpty()) {
    parts << tr("Updated:\n%1").arg(pairs(report.updated, QStringLiteral("%1 %2")));
  }
  if (!report.failed.isEmpty()) {
    parts << tr("Not updated:\n%1").arg(pairs(report.failed, QStringLiteral("%1: %2")));
  }
  if (!report.left.isEmpty()) {
    const QString names = report.left.join(QLatin1Char('\n'));
    if (!report.limit.isEmpty()) {
      parts << tr("Not downloaded:\n%1\n\n%2").arg(names, report.limit);
    } else if (report.signedOut) {
      parts << tr("Newer versions not downloaded, because that needs a MitCad Cloud account:\n%1").arg(names);
    } else {
      parts << tr("Not downloaded:\n%1").arg(names);
    }
  }
  if (!report.waiting.isEmpty()) {
    parts << report.waiting.join(QLatin1Char('\n'));
  }
  if (parts.isEmpty()) {
    return tr("The libraries on this computer have no newer versions.");
  }
  if (!report.updated.isEmpty()) {
    parts << tr("Components already in a design keep their versions.");
  }
  return parts.join(QStringLiteral("\n\n"));
}

// --- Whose library a component is of (mitcad#7305)

QJsonObject componentItem(const Component& component) {
  return QJsonObject{{QStringLiteral("item"), QStringLiteral("cloudcomponent")},
                     {QStringLiteral("library"), component.library},
                     {QStringLiteral("library_name"), component.libraryName},
                     {QStringLiteral("version"), component.version},
                     {QStringLiteral("id"), component.key},
                     {QStringLiteral("name"), component.name},
                     {QStringLiteral("standard"), component.standard},
                     {QStringLiteral("group"), component.groupPath.isEmpty() ? component.category : component.groupPath},
                     {QStringLiteral("other_groups"), QJsonArray::fromStringList(component.otherGroupPaths)},
                     {QStringLiteral("license"), component.licence},
                     {QStringLiteral("tags"), QJsonArray::fromStringList(component.tags)},
                     {QStringLiteral("verified"), component.verified},
                     {QStringLiteral("official"), component.official},
                     {QStringLiteral("preview_url"), component.previewUrl},
                     {QStringLiteral("access"), component.access},
                     {QStringLiteral("unit_system"), component.unitSystem},
                     {QStringLiteral("standards_regions"), QJsonArray::fromStringList(component.standardsRegions)},
                     {QStringLiteral("rows"), component.rows}};
}

QString badgesText(const QJsonObject& item) {
  // MitCad is a name, the same in every language. The other words have the
  // window's context, whose Source filter says Community too.
  QStringList badges{item.value(QStringLiteral("official")).toBool()
                         ? QStringLiteral("MitCad")
                         : QCoreApplication::translate("mitcad::LibraryBrowser", "Community")};
  if (item.value(QStringLiteral("verified")).toBool()) {
    badges << QCoreApplication::translate("mitcad::LibraryBrowser", "Verified");
  }
  return badges.join(QStringLiteral(" · "));
}

bool readOfficial(const QJsonObject& answer) {
  return answer.value(QStringLiteral("library")).toObject().value(QStringLiteral("official")).toBool();
}

// --- Libraries for a newer MitCad (mitcad#7272)

QString needsMitcadText(const QString& library, const QString& mitcad) {
  // The tutorials' message (MainWindow::tutorialRunsHere), in its context.
  return QCoreApplication::translate("mitcad::MainWindow", "%1 needs MitCad %2 or newer.").arg(library, mitcad);
}

QString newerNeedsMitcadText(const QString& library, const QString& mitcad) {
  return tr("A newer version of %1 needs MitCad %2 or newer.").arg(library, mitcad);
}

QString needsMitcadOf(const QJsonObject& answer) {
  const QJsonObject needs = answer.value(QStringLiteral("needs_mitcad")).toObject();
  return needs.isEmpty() ? QString() : needsMitcadText(str(needs, "library"), str(needs, "mitcad"));
}

QString newerNeedsMitcadOf(const QJsonObject& answer) {
  const QJsonObject needs = answer.value(QStringLiteral("newer_needs_mitcad")).toObject();
  return needs.isEmpty() ? QString() : newerNeedsMitcadText(str(needs, "library"), str(needs, "mitcad"));
}

QString keptVersionText(const QJsonObject& version) {
  const QString text = str(version, "text").isEmpty() ? str(version, "rev").left(7) : str(version, "text");
  const QString needed = mitcadNeeded(version);
  if (needed.isEmpty()) {
    return text;
  }
  LibraryVersion named;
  named.version = str(version, "label").isEmpty() ? text : str(version, "label");
  named.needsMitcad = needed;
  return versionLabel(named);
}

QString versionShown(const QList<LibraryVersion>& versions, const QString& current) {
  if (versionNamed(versions, current).needsMitcad.isEmpty()) {
    return current;
  }
  QString shown;
  for (const LibraryVersion& known : versions) {
    if (known.needsMitcad.isEmpty() && known.fetchable &&
        (shown.isEmpty() || compareVersions(known.version, shown) > 0)) {
      shown = known.version;
    }
  }
  return shown.isEmpty() ? current : shown;
}

LibraryVersion waitingVersion(const QList<LibraryVersion>& versions, const QString& version) {
  LibraryVersion waiting;
  for (const LibraryVersion& known : versions) {
    if (known.needsMitcad.isEmpty() || (!version.isEmpty() && compareVersions(known.version, version) <= 0)) {
      continue;
    }
    if (waiting.version.isEmpty() || compareVersions(known.version, waiting.version) > 0) {
      waiting = known;
    }
  }
  return waiting;
}

} // namespace mitcad::cloudlibrary
