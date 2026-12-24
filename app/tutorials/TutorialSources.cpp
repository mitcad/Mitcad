// SPDX-License-Identifier: MIT
// Where in-app tutorials come from and where they are installed
// (mitcad#2012): see TutorialSources.hpp.
#include "TutorialSources.hpp"

#include <algorithm>
#include <utility>

#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QRegularExpression>
#include <QSettings>
#include <QStandardPaths>
#include <QUrl>

#include "../files/Libraries.hpp"

namespace mitcad {
namespace {

constexpr char kSourcesKey[] = "tutorials/sources";
// The trusted sources' repository keys and the trusted courses
// (mitcad#2679).
constexpr char kTrustedSourcesKey[] = "tutorials/trusted_sources";
constexpr char kTrustedCoursesKey[] = "tutorials/trusted_courses";
// tutorials/progress/<key> (mitcad#2346, mitcad#2680).
constexpr char kProgressKey[] = "tutorials/progress/";
// Set once the progress of 0.95 and earlier has its courses' keys.
constexpr char kProgressPerCourseKey[] = "tutorials/progress_per_course";

// A setting's JSON array of strings, each once, without empty ones.
QStringList stringList(const QSettings& settings, const char* key) {
  QStringList strings;
  const QJsonArray list = QJsonDocument::fromJson(settings.value(QLatin1String(key)).toString().toUtf8()).array();
  for (const QJsonValue& value : list) {
    const QString text = value.toString().trimmed();
    if (!text.isEmpty() && !strings.contains(text)) {
      strings << text;
    }
  }
  return strings;
}

QString compactJson(const QJsonArray& array) {
  return QString::fromUtf8(QJsonDocument(array).toJson(QJsonDocument::Compact));
}

// The trusted courses as the settings keep them: {"service", "publication"}.
QJsonArray trustedCourses() {
  return QJsonDocument::fromJson(QSettings().value(QLatin1String(kTrustedCoursesKey)).toString().toUtf8()).array();
}

bool sameCourse(const QJsonValue& value, const QString& service, const QString& publication) {
  const QJsonObject course = value.toObject();
  return course.value(QStringLiteral("service")).toString() == service &&
         course.value(QStringLiteral("publication")).toString() == publication;
}

} // namespace

TutorialSettings TutorialSettings::load() {
  QSettings settings;
  TutorialSettings loaded;
  loaded.trusted = stringList(settings, kTrustedSourcesKey);
  if (!settings.contains(QLatin1String(kSourcesKey))) {
    loaded.sources = {QString::fromLatin1(kPublicTutorials)};
    return loaded;
  }
  loaded.sources = stringList(settings, kSourcesKey);
  return loaded;
}

void TutorialSettings::save() const {
  QSettings settings;
  settings.setValue(QLatin1String(kSourcesKey), compactJson(QJsonArray::fromStringList(sources)));
  settings.setValue(QLatin1String(kTrustedSourcesKey), compactJson(QJsonArray::fromStringList(trusted)));
}

bool TutorialSettings::add(const QString& url) {
  const QString given = url.trimmed();
  if (given.isEmpty()) {
    return false;
  }
  const QString key = repositoryKey(given);
  if (std::any_of(sources.begin(), sources.end(), [&key](const QString& s) { return repositoryKey(s) == key; })) {
    return false;
  }
  sources << given;
  return true;
}

bool TutorialSettings::remove(const QString& url) {
  if (sources.removeAll(url) == 0) {
    return false;
  }
  // Its trust goes with it (mitcad#2679): added again, it is asked about
  // again.
  if (!lists(url)) {
    trusted.removeAll(repositoryKey(url));
  }
  return true;
}

bool TutorialSettings::lists(const QString& url) const {
  if (url.trimmed().isEmpty()) {
    return false;
  }
  const QString key = repositoryKey(url);
  return std::any_of(sources.begin(), sources.end(), [&key](const QString& s) { return repositoryKey(s) == key; });
}

bool TutorialSettings::trust(const QString& url) {
  if (!lists(url)) {
    return false;
  }
  const QString key = repositoryKey(url);
  if (!trusted.contains(key)) {
    trusted << key;
  }
  return true;
}

bool TutorialSettings::trusts(const QString& url) const { return lists(url) && trusted.contains(repositoryKey(url)); }

SourceTrust tutorialSourceTrust(const TutorialSettings& settings, const QString& url) {
  if (tutorialFromPublicSource(url)) {
    return SourceTrust::PublicRepository;
  }
  if (settings.trusts(url)) {
    return SourceTrust::Trusted;
  }
  return settings.lists(url) ? SourceTrust::NotConfirmed : SourceTrust::Unknown;
}

QString cloudServiceKey(const QString& service) {
  QString key = service.trimmed();
  while (key.endsWith(QLatin1Char('/'))) {
    key.chop(1);
  }
  return key;
}

bool cloudCourseTrusted(const QString& service, const QString& publication) {
  const QString key = cloudServiceKey(service);
  if (key.isEmpty() || publication.isEmpty()) {
    return false;
  }
  const QJsonArray courses = trustedCourses();
  return std::any_of(courses.begin(), courses.end(),
                     [&](const QJsonValue& value) { return sameCourse(value, key, publication); });
}

void trustCloudCourse(const QString& service, const QString& publication) {
  const QString key = cloudServiceKey(service);
  if (key.isEmpty() || publication.isEmpty() || cloudCourseTrusted(key, publication)) {
    return;
  }
  QJsonArray courses = trustedCourses();
  courses.append(QJsonObject{{QStringLiteral("service"), key}, {QStringLiteral("publication"), publication}});
  QSettings().setValue(QLatin1String(kTrustedCoursesKey), compactJson(courses));
}

void forgetCloudCourse(const QString& service, const QString& publication) {
  const QString key = cloudServiceKey(service);
  const QJsonArray courses = trustedCourses();
  QJsonArray kept;
  for (const QJsonValue& value : courses) {
    if (!sameCourse(value, key, publication)) {
      kept.append(value);
    }
  }
  if (kept.size() != courses.size()) {
    QSettings().setValue(QLatin1String(kTrustedCoursesKey), compactJson(kept));
  }
}

QString tutorialSourceWarning() {
  return QCoreApplication::translate(
      "Tutorials", "A tutorial runs its author's scripts in MitCad's web browser. A flaw in the browser could let a "
                   "harmful tutorial reach your computer, so add only sources whose authors you trust.");
}

QString cloudCourseWarning() {
  return QCoreApplication::translate(
      "Tutorials", "A lesson runs its author's scripts in MitCad's web browser. A flaw in the browser could let a "
                   "harmful lesson reach your computer, so open only courses whose authors you trust.");
}

QString tutorialsDirectory() {
  const QString given = qEnvironmentVariable("MITCAD_TUTORIALS_DIR");
  return given.isEmpty() ? QDir(QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation))
                               .filePath(QStringLiteral("tutorials"))
                         : QDir::cleanPath(given);
}

std::optional<InstalledTutorial> installedTutorial(const QString& root, const QString& id) {
  const QString folder = QDir(root).filePath(id);
  QFile mark(QDir(folder).filePath(QStringLiteral(".mitcad-tutorial-source.json")));
  if (!mark.open(QIODevice::ReadOnly)) {
    return std::nullopt;
  }
  const QJsonObject source = QJsonDocument::fromJson(mark.readAll()).object();
  InstalledTutorial installed;
  installed.id = id;
  installed.folder = folder;
  installed.url = source.value(QStringLiteral("url")).toString();
  installed.rev = source.value(QStringLiteral("rev")).toString();
  installed.version = source.value(QStringLiteral("version")).toString();
  if (installed.rev.isEmpty()) {
    return std::nullopt;
  }
  return installed;
}

QString sourceTutorialKey(const QString& url, const QString& id) {
  if (id.isEmpty() || tutorialFromPublicSource(url)) {
    return id;
  }
  const QByteArray source = QCryptographicHash::hash(repositoryKey(url).toUtf8(), QCryptographicHash::Sha256).toHex();
  return QStringLiteral("_source/%1/%2").arg(QString::fromLatin1(source.left(16)), id);
}

QString cloudLessonKey(const QString& course, const QString& lesson) {
  return lesson.isEmpty() ? QString() : QStringLiteral("_cloud/%1/%2").arg(course.toLower(), lesson);
}

QString tutorialKey(const QString& root, const QString& folder) {
  const QString id = QFileInfo(folder).fileName();
  if (tutorialInCloudStore(root, folder)) {
    // <root>/_cloud/<course>/tutorials/<lesson>
    const QString store = QFileInfo(QDir(root).filePath(QStringLiteral("_cloud"))).canonicalFilePath();
    const QString inStore = QDir(store).relativeFilePath(QFileInfo(folder).canonicalFilePath());
    return cloudLessonKey(inStore.section(QLatin1Char('/'), 0, 0), id);
  }
  const std::optional<InstalledTutorial> installed = installedTutorial(QFileInfo(folder).absolutePath(), id);
  return sourceTutorialKey(installed ? installed->url : QString(), id);
}

QString tutorialDesignsFolder(const QString& key) {
  const QString given = qEnvironmentVariable("MITCAD_TUTORIALS_WORK_DIR");
  const QString root = given.isEmpty() ? QDir(QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation))
                                             .filePath(QStringLiteral("tutorial-designs"))
                                       : QDir::cleanPath(given);
  return QDir(root).filePath(key);
}

int compareVersions(const QString& a, const QString& b) {
  const QStringList left = a.trimmed().split(QLatin1Char('.'));
  const QStringList right = b.trimmed().split(QLatin1Char('.'));
  const qsizetype count = std::max(left.size(), right.size());
  for (qsizetype i = 0; i < count; ++i) {
    // "0.68.0-rc1": the number before the suffix.
    const auto number = [](const QStringList& parts, qsizetype at) {
      if (at >= parts.size()) {
        return 0;
      }
      QString part = parts.at(at);
      const qsizetype dash = part.indexOf(QLatin1Char('-'));
      if (dash >= 0) {
        part.truncate(dash);
      }
      return part.toInt();
    };
    const int l = number(left, i);
    const int r = number(right, i);
    if (l != r) {
      return l < r ? -1 : 1;
    }
  }
  return 0;
}

QJsonObject TutorialProgress::toJson() const {
  static const char* const states[] = {"not_started", "in_progress", "done"};
  QJsonObject json{{QStringLiteral("state"), QLatin1String(states[static_cast<int>(state)])}};
  if (step > 0) {
    json.insert(QStringLiteral("step"), step);
  }
  if (steps > 0) {
    json.insert(QStringLiteral("steps"), steps);
  }
  return json;
}

QString TutorialProgress::words() const {
  switch (state) {
  case State::NotStarted:
    return QStringLiteral("not started");
  case State::Done:
    return QStringLiteral("done");
  case State::InProgress:
    break;
  }
  if (step > 0 && steps > 0) {
    return QStringLiteral("in progress (step %1 of %2)").arg(step).arg(steps);
  }
  if (step > 0) {
    return QStringLiteral("in progress (step %1)").arg(step);
  }
  return QStringLiteral("in progress");
}

TutorialProgress loadTutorialProgress(const QString& key) {
  const QJsonObject json =
      QJsonDocument::fromJson(QSettings().value(QLatin1String(kProgressKey) + key).toString().toUtf8()).object();
  TutorialProgress progress;
  const QString state = json.value(QStringLiteral("state")).toString();
  if (state == QLatin1String("done")) {
    progress.state = TutorialProgress::State::Done;
  } else if (state == QLatin1String("in_progress")) {
    progress.state = TutorialProgress::State::InProgress;
    progress.step = std::max(0, json.value(QStringLiteral("step")).toInt());
    progress.steps = std::max(0, json.value(QStringLiteral("steps")).toInt());
  }
  return progress;
}

void saveTutorialProgress(const QString& key, const TutorialProgress& progress) {
  if (progress.state == TutorialProgress::State::NotStarted) {
    forgetTutorialProgress(key);
    return;
  }
  QSettings().setValue(QLatin1String(kProgressKey) + key,
                       QString::fromUtf8(QJsonDocument(progress.toJson()).toJson(QJsonDocument::Compact)));
}

void forgetTutorialProgress(const QString& key) { QSettings().remove(QLatin1String(kProgressKey) + key); }

int keepEarlierTutorialProgress(const QString& root) {
  QSettings settings;
  if (settings.value(QLatin1String(kProgressPerCourseKey)).toBool()) {
    return 0;
  }
  settings.beginGroup(QStringLiteral("tutorials/progress"));
  const QStringList ids = settings.childKeys();
  settings.endGroup();
  const QDir store(QDir(root).filePath(QStringLiteral("_cloud")));
  const QStringList courses = store.entryList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name);
  int kept = 0;
  for (const QString& id : ids) {
    QStringList keys;
    if (const std::optional<InstalledTutorial> installed = installedTutorial(root, id)) {
      keys << sourceTutorialKey(installed->url, id);
    }
    for (const QString& course : courses) {
      if (QFileInfo(store.filePath(QStringLiteral("%1/tutorials/%2").arg(course, id))).isDir()) {
        keys << cloudLessonKey(course, id);
      }
    }
    // The public repository's, or of a tutorial no longer installed: where
    // it is.
    const bool stays = keys.isEmpty() || keys.contains(id);
    keys.removeAll(id);
    const QVariant progress = settings.value(QLatin1String(kProgressKey) + id);
    for (const QString& key : std::as_const(keys)) {
      if (!settings.contains(QLatin1String(kProgressKey) + key)) {
        settings.setValue(QLatin1String(kProgressKey) + key, progress);
        ++kept;
      }
    }
    if (!stays) {
      settings.remove(QLatin1String(kProgressKey) + id);
    }
  }
  settings.setValue(QLatin1String(kProgressPerCourseKey), true);
  return kept;
}

bool tutorialProgressFromCall(const QJsonObject& args, TutorialProgress* progress, QString* error) {
  if (args.value(QStringLiteral("done")).toBool()) {
    *progress = TutorialProgress();
    progress->state = TutorialProgress::State::Done;
    return true;
  }
  const QJsonValue step = args.value(QStringLiteral("step"));
  const QJsonValue steps = args.value(QStringLiteral("steps"));
  // Whole numbers only: 2.5 is no step.
  const auto whole = [](const QJsonValue& value) {
    return value.isDouble() && value.toDouble() == static_cast<double>(value.toInt()) ? value.toInt() : -1;
  };
  const int at = whole(step);
  const int of = steps.isUndefined() || steps.isNull() ? 0 : whole(steps);
  if (at < 1 || of < 0 || (of > 0 && at > of) || of > 10000) {
    *error = QStringLiteral("set_progress takes {\"step\": n, \"steps\": m} with 1 <= n <= m, or {\"done\": true}");
    return false;
  }
  *progress = TutorialProgress();
  progress->state = TutorialProgress::State::InProgress;
  progress->step = at;
  progress->steps = of;
  return true;
}

QString ListedTutorial::id() const { return tutorial.value(QStringLiteral("id")).toString(); }

QString ListedTutorial::language() const { return tutorial.value(QStringLiteral("language")).toString(); }

QString ListedTutorial::key() const {
  return course.isEmpty() ? sourceTutorialKey(url, id()) : cloudLessonKey(course, id());
}

QList<ListedTutorial> listedTutorials(const QJsonArray& sources, const QStringList& configured) {
  QStringList keys;
  for (const QString& url : configured) {
    keys << repositoryKey(url);
  }
  QList<QJsonObject> ordered;
  for (const QJsonValue& value : sources) {
    ordered << value.toObject();
  }
  // The sources in the settings' order; a stable sort keeps the model's
  // order among those that are not there.
  const auto rank = [&keys](const QJsonObject& source) {
    const qsizetype at = keys.indexOf(repositoryKey(source.value(QStringLiteral("url")).toString()));
    return at < 0 ? keys.size() : at;
  };
  std::stable_sort(ordered.begin(), ordered.end(),
                   [&rank](const QJsonObject& a, const QJsonObject& b) { return rank(a) < rank(b); });
  QList<ListedTutorial> listed;
  QStringList ids;
  for (const QJsonObject& source : std::as_const(ordered)) {
    const QString url = source.value(QStringLiteral("url")).toString();
    const QString name = source.value(QStringLiteral("name")).toString();
    for (const QJsonValue& entry : source.value(QStringLiteral("tutorials")).toArray()) {
      ListedTutorial tutorial;
      tutorial.url = url;
      tutorial.source = name.isEmpty() ? url : name;
      tutorial.rev = source.value(QStringLiteral("rev")).toString();
      tutorial.tutorial = entry.toObject();
      // One tutorial per id: it is installed into a folder by its id.
      if (tutorial.id().isEmpty() || ids.contains(tutorial.id())) {
        continue;
      }
      ids << tutorial.id();
      listed << tutorial;
    }
  }
  return listed;
}

QStringList tutorialLanguages(const QList<ListedTutorial>& tutorials) {
  QStringList languages;
  for (const ListedTutorial& tutorial : tutorials) {
    const QString language = tutorial.language().section(QLatin1Char('-'), 0, 0).toLower();
    if (!language.isEmpty() && !languages.contains(language)) {
      languages << language;
    }
  }
  languages.sort();
  return languages;
}

bool tutorialInLanguage(const QString& tutorialLanguage, const QString& language) {
  if (language.isEmpty()) {
    return true;
  }
  return tutorialLanguage.compare(language, Qt::CaseInsensitive) == 0 ||
         tutorialLanguage.section(QLatin1Char('-'), 0, 0).compare(language, Qt::CaseInsensitive) == 0;
}

QString defaultTutorialLanguage(const QStringList& languages, const QString& interface) {
  const QString base = interface.section(QLatin1Char('-'), 0, 0).section(QLatin1Char('_'), 0, 0);
  if (base.isEmpty()) {
    return QString();
  }
  const bool any = std::any_of(languages.cbegin(), languages.cend(),
                               [&base](const QString& language) { return tutorialInLanguage(language, base); });
  return any ? base.toLower() : QString();
}

bool tutorialListsDesign(const QJsonObject& manifest, const QString& relative) {
  const QString wanted = QDir::cleanPath(relative);
  if (wanted.isEmpty() || wanted == QLatin1String("..") || wanted.startsWith(QLatin1String("../"))) {
    return false;
  }
  const QJsonArray designs = manifest.value(QStringLiteral("designs")).toArray();
  return std::any_of(designs.begin(), designs.end(), [&wanted](const QJsonValue& value) {
    const QString listed = value.toString();
    return !listed.isEmpty() && QDir::cleanPath(listed) == wanted;
  });
}

QString tutorialSourceName(const QString& url) {
  const QString given = url.trimmed();
  if (given.isEmpty()) {
    return QString();
  }
  const bool fileAddress = given.startsWith(QLatin1String("file:"), Qt::CaseInsensitive);
  const bool network = !fileAddress && (given.contains(QLatin1String("://")) ||
                                        (given.contains(QLatin1Char('@')) && given.contains(QLatin1Char(':'))));
  if (network) {
    // Its host and path, without user information or ".git".
    return repositoryKey(given);
  }
  // A folder: its own name.
  QString path = fileAddress ? QUrl(given).toLocalFile() : given;
  path.replace(QLatin1Char('\\'), QLatin1Char('/'));
  while (path.size() > 1 && path.endsWith(QLatin1Char('/'))) {
    path.chop(1);
  }
  QString name = path.section(QLatin1Char('/'), -1);
  if (name.endsWith(QLatin1String(".git"), Qt::CaseInsensitive) && name.size() > 4) {
    name.chop(4);
  }
  return name;
}

bool tutorialFromPublicSource(const QString& url) {
  return !url.trimmed().isEmpty() && repositoryKey(url) == repositoryKey(QString::fromLatin1(kPublicTutorials));
}

bool guideCommandOutward(const QString& id) {
  static const QStringList outward = {
      QStringLiteral("export"),   QStringLiteral("publish"),     QStringLiteral("cloud"),
      QStringLiteral("feedback"), QStringLiteral("account"),     QStringLiteral("accounts"),
      QStringLiteral("settings"), QStringLiteral("preferences"), QStringLiteral("ini"),
      QStringLiteral("order"),    QStringLiteral("orders"),      QStringLiteral("upload"),
      QStringLiteral("share"),    QStringLiteral("sync"),        QStringLiteral("remote"),
      QStringLiteral("send"),     QStringLiteral("script"),      QStringLiteral("macro"),
      QStringLiteral("quit"),     QStringLiteral("exit"),        QStringLiteral("updates"),
      QStringLiteral("assistant"), QStringLiteral("web"),        QStringLiteral("print3d"),
      QStringLiteral("discord"),  QStringLiteral("sign"),        QStringLiteral("login"),
      QStringLiteral("logout")};
  // The command's words: its group and its name's parts ("file.export_step":
  // file, export, step).
  const QStringList words = id.toLower().split(QRegularExpression(QStringLiteral("[._]")), Qt::SkipEmptyParts);
  return std::any_of(words.cbegin(), words.cend(), [](const QString& word) { return outward.contains(word); });
}

bool tutorialInCloudStore(const QString& root, const QString& folder) {
  const QString store = QFileInfo(QDir(root).filePath(QStringLiteral("_cloud"))).canonicalFilePath();
  const QString path = QFileInfo(folder).canonicalFilePath();
  if (store.isEmpty() || path.isEmpty()) {
    return false;
  }
#if defined(Q_OS_WIN)
  const Qt::CaseSensitivity sensitivity = Qt::CaseInsensitive;
#else
  const Qt::CaseSensitivity sensitivity = Qt::CaseSensitive;
#endif
  return path.startsWith(store + QLatin1Char('/'), sensitivity);
}

} // namespace mitcad
