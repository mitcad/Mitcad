// SPDX-License-Identifier: MIT
// The interface language of every way MitCad is started on Linux
// (mitcad#7064, GitHub mitcad/Mitcad#1994): with language=es saved, a start
// that the graphics check began again in the same process found no catalogue
// folder and opened in English, as Qt took /proc/self for the program's
// folder; a start through a link (a system package's /usr/bin/mitcad) did
// the same with the link's folder.
//
// The test copies itself into an AppImage's layout (usr/bin,
// usr/share/mitcad/translations) and starts the copy, which chooses the
// language as MitCad does and prints what it found:
//   test_program_file --report          one start
//   test_program_file --report --again  first the graphics fallback's start
//                                       again (startProgramAgain)
#include "framework/Language.hpp"
#include "framework/ProgramFile.hpp"

#include <cstdio>
#include <string>
#include <vector>

#include <QByteArray>
#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QIODevice>
#include <QProcess>
#include <QProcessEnvironment>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>

namespace {

int failures = 0;
void check(bool condition, const char* expression, int line, const QString& output = QString()) {
  if (!condition) {
    std::fprintf(stderr, "program_file.cpp:%d: check failed: %s\n%s", line, expression, output.toUtf8().constData());
    ++failures;
  }
}
#define CHECK(expr) check((expr), #expr, __LINE__)
#define CHECK_IN(expr, output) check((expr), #expr, __LINE__, output)

constexpr const char* kAgainVariable = "MITCAD_TEST_PROGRAM_AGAIN";

void print(const char* name, const QString& value) {
  std::printf("%s=%s\n", name, value.toUtf8().constData());
}

int report(int argc, char* argv[]) {
  const std::vector<std::string> arguments(argv, argv + argc);
  QCoreApplication app(argc, argv);
  QCoreApplication::setOrganizationName(QStringLiteral("Mitcad"));
  QCoreApplication::setApplicationName(QStringLiteral("Mitcad"));
  const bool restarted = qEnvironmentVariableIsSet(kAgainVariable);
  if (arguments.back() == "--again" && !restarted) {
    qputenv(kAgainVariable, "1");
    std::fprintf(stderr, "cannot start again: %s\n", mitcad::startProgramAgain(arguments).toUtf8().constData());
    return 2;
  }
  print("again", restarted ? QStringLiteral("yes") : QStringLiteral("no"));
  print("language", mitcad::startInterfaceLanguage(QString()));
  QStringList codes;
  for (const mitcad::InterfaceLanguage& language : mitcad::availableLanguages()) {
    codes << language.code;
  }
  print("languages", codes.join(QLatin1Char(',')));
  print("translations", mitcad::translationsFolder());
  print("file", mitcad::runningProgramFile());
  print("qt", QCoreApplication::applicationFilePath());
  return 0;
}

// A start's standard output and error, "exit <n>" at the end.
QString started(const QString& program, const QStringList& arguments, const QString& config,
                const QString& folder = QString()) {
  QProcessEnvironment environment = QProcessEnvironment::systemEnvironment();
  for (const char* name : {"MITCAD_LANGUAGE", "MITCAD_TEST_INPUT", "MITCAD_TEST_TRANSLATIONS_DIR",
                           "MITCAD_RECORD_LOOKUPS", "QT_LOGGING_RULES"}) {
    environment.remove(QString::fromLatin1(name));
  }
  environment.remove(QString::fromLatin1(kAgainVariable));
  environment.insert(QStringLiteral("XDG_CONFIG_HOME"), config);
  environment.insert(QStringLiteral("QT_FORCE_STDERR_LOGGING"), QStringLiteral("1"));
  QProcess process;
  process.setProcessEnvironment(environment);
  process.setProcessChannelMode(QProcess::MergedChannels);
  if (!folder.isEmpty()) {
    process.setWorkingDirectory(folder);
  }
  process.start(program, arguments);
  if (!process.waitForFinished(20000)) {
    process.kill();
    process.waitForFinished();
    return QStringLiteral("no end: %1\n").arg(process.errorString());
  }
  return QString::fromUtf8(process.readAll()) + QStringLiteral("exit %1\n").arg(process.exitCode());
}

bool hasLine(const QString& output, const QString& line) {
  return output.split(QLatin1Char('\n')).contains(line);
}

} // namespace

int main(int argc, char* argv[]) {
  if (argc > 1 && std::string(argv[1]) == "--report") {
    return report(argc, argv);
  }
  QCoreApplication app(argc, argv);
  QTemporaryDir temporary;
  CHECK(temporary.isValid());
  // Without links of its own, as the program's file is given without them.
  const QDir root(QDir(temporary.path()).canonicalPath());
  const QString bin = root.filePath(QStringLiteral("usr/bin"));
  const QString translations = root.filePath(QStringLiteral("usr/share/mitcad/translations"));
  const QString config = root.filePath(QStringLiteral("config"));
  for (const QString& folder : {bin, translations, config + QStringLiteral("/Mitcad"),
                                root.filePath(QStringLiteral("links")), root.filePath(QStringLiteral("bare"))}) {
    CHECK(QDir().mkpath(folder));
  }
  // The preference as the report has it.
  {
    QFile settings(config + QStringLiteral("/Mitcad/Mitcad.conf"));
    CHECK(settings.open(QIODevice::WriteOnly));
    settings.write("[interface]\nlanguage=es\n");
  }
  // Every catalogue of the build but the tests' pseudo-language.
  const QDir catalogues(QStringLiteral(MITCAD_TEST_CATALOGUES));
  QStringList codes{QStringLiteral("en")};
  for (const QString& file : catalogues.entryList({QStringLiteral("mitcad_*.qm")}, QDir::Files, QDir::Name)) {
    const QString code = file.mid(7, file.size() - 7 - 3);
    if (code == QLatin1String("xx")) {
      continue;
    }
    CHECK(QFile::copy(catalogues.filePath(file), QDir(translations).filePath(file)));
    if (code != QLatin1String("en")) {
      codes << code;
    }
  }
  CHECK(codes.contains(QStringLiteral("es")));
  CHECK(codes.size() > 2);
  // QFile::copy keeps the permissions.
  const QString program = bin + QStringLiteral("/mitcad");
  CHECK(QFile::copy(mitcad::runningProgramFile(), program));
  const QString link = root.filePath(QStringLiteral("links/mitcad"));
  CHECK(QFile::link(program, link));

  const QString one = QStringLiteral("--report");
  const QString again = QStringLiteral("--again");
  struct Start {
    QString program;
    QStringList arguments;
    QString folder;
    bool again;
  };
  const QString shell = QStringLiteral("/bin/sh");
  const QString relative = QStringLiteral("exec ./mitcad \"$@\"");
  const QList<Start> starts{
      {program, {one}, QString(), false},
      {program, {one, again}, QString(), true},
      {link, {one}, QString(), false},
      {link, {one, again}, QString(), true},
      {shell, {QStringLiteral("-c"), relative, QStringLiteral("sh"), one}, bin, false},
      {shell, {QStringLiteral("-c"), relative, QStringLiteral("sh"), one, again}, bin, true},
  };
  for (const Start& start : starts) {
    const QString output = QStringLiteral("%1 %2\n").arg(start.program, start.arguments.join(QLatin1Char(' '))) +
                           started(start.program, start.arguments, config, start.folder);
    CHECK_IN(hasLine(output, QStringLiteral("exit 0")), output);
    CHECK_IN(hasLine(output, start.again ? QStringLiteral("again=yes") : QStringLiteral("again=no")), output);
    CHECK_IN(hasLine(output, QStringLiteral("Language: es (preference)")), output);
    CHECK_IN(hasLine(output, QStringLiteral("language=es")), output);
    CHECK_IN(hasLine(output, QStringLiteral("languages=%1").arg(codes.join(QLatin1Char(',')))), output);
    CHECK_IN(hasLine(output, QStringLiteral("translations=%1").arg(translations)), output);
    CHECK_IN(hasLine(output, QStringLiteral("file=%1").arg(program)), output);
    // Qt's own path too after the start again: what Qt itself finds beside
    // the program (qt.conf), and what starts the program by that path.
    if (start.again) {
      CHECK_IN(hasLine(output, QStringLiteral("qt=%1").arg(program)), output);
    }
  }

  // No catalogue folder: the log line says where it was looked for.
  const QString bare = root.filePath(QStringLiteral("bare/mitcad"));
  CHECK(QFile::copy(program, bare));
  const QString output = started(bare, {one}, config);
  CHECK_IN(output.contains(QStringLiteral("; no catalogue for the preference es; no catalogue folder found, searched "
                                          "%1/bare/translations, %1/share/mitcad/translations, "
                                          "%1/Resources/translations)")
                               .arg(root.path())),
           output);
  CHECK_IN(hasLine(output, QStringLiteral("languages=en")), output);
  if (failures == 0) {
    std::printf("ok: %d starts\n", static_cast<int>(starts.size()) + 1);
  }
  return failures == 0 ? 0 : 1;
}
