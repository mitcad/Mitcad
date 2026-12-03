// SPDX-License-Identifier: MIT
// Whether MitCad Cloud links reach this MitCad (mitcad#2450,
// cloud/LinkScheme.hpp): the registry command's and the desktop file's
// program read, programs compared, mimeapps.list read and written, the
// handler checked and this MitCad registered against a test's location
// (Windows: a scratch key under HKEY_CURRENT_USER\Software\MitcadTest,
// removed afterwards; Linux: scratch XDG folders; on every platform the
// macOS decision with its system calls stood in for), the start's
// question's rules, links/askScheme and the words a person reads.
#include "UnitTests.hpp"
#include "cloud/LinkScheme.hpp"

#include <cstdio>
#include <memory>

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>
#include <QUuid>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "link_scheme.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool writeFile(const QString& path, const QByteArray& content) {
  QDir().mkpath(QFileInfo(path).absolutePath());
  QFile file(path);
  return file.open(QIODevice::WriteOnly) && file.write(content) == content.size();
}

#ifndef Q_OS_WIN
QString readFile(const QString& path) {
  QFile file(path);
  return file.open(QIODevice::ReadOnly) ? QString::fromUtf8(file.readAll()) : QString();
}
#endif

void commands() {
  using namespace mitcad::links;
  CHECK(commandProgram(QStringLiteral("\"C:\\Program Files\\MitCad\\bin\\mitcad.exe\" -- \"%1\"")) ==
        QStringLiteral("C:\\Program Files\\MitCad\\bin\\mitcad.exe"));
  CHECK(commandProgram(QStringLiteral("C:\\Program Files\\MitCad\\bin\\mitcad.exe -- \"%1\"")) ==
        QStringLiteral("C:\\Program Files\\MitCad\\bin\\mitcad.exe"));
  CHECK(commandProgram(QStringLiteral("  mitcad %1")) == QStringLiteral("mitcad"));
  CHECK(commandProgram(QString()).isEmpty());
  // The installer's form: the link after "--", quoted.
  const QString command = commandFor(QStringLiteral("C:/MitCad/bin/mitcad.exe"));
  CHECK(command.endsWith(QStringLiteral("\" -- \"%1\"")));
  CHECK(sameProgram(commandProgram(command), QStringLiteral("C:/MitCad/bin/mitcad.exe")));
}

void programs(const QString& folder) {
  using namespace mitcad::links;
  const QString program = QCoreApplication::applicationFilePath();
  CHECK(sameProgram(program, program));
  CHECK(sameProgram(program, QFileInfo(program).absolutePath() + QStringLiteral("/./") +
                                 QFileInfo(program).fileName()));
#ifdef Q_OS_WIN
  CHECK(sameProgram(program.toUpper(), QDir::toNativeSeparators(program)));
#endif
  CHECK(!sameProgram(program, QString()));
  CHECK(!sameProgram(QString(), QString()));
  // Nothing when the handler is not there; another MitCad when it is.
  const QString other = QDir(folder).filePath(QStringLiteral("other/mitcad"));
  CHECK(stateForProgram(QString(), program) == SchemeState::None);
  CHECK(stateForProgram(other, program) == SchemeState::None);
  CHECK(writeFile(other, "other"));
  CHECK(stateForProgram(other, program) == SchemeState::OtherMitcad);
  CHECK(stateForProgram(program, program) == SchemeState::ThisMitcad);
}

void desktopFiles() {
  using namespace mitcad::links;
  CHECK(desktopExecProgram(QStringLiteral("[Desktop Entry]\nName=MitCad\nExec=mitcad -- %u\n")) ==
        QStringLiteral("mitcad"));
  CHECK(desktopExecProgram(QStringLiteral("[Desktop Entry]\r\nExec=\"/opt/Mit Cad/mitcad\" -- %u\r\n")) ==
        QStringLiteral("/opt/Mit Cad/mitcad"));
  // A value's escapes, then the quoted argument's (DesktopEntry writes both).
  CHECK(desktopExecProgram(QStringLiteral("[Desktop Entry]\nExec=\"/a\\\\\\\\b/mitcad\" -- %u\n")) ==
        QStringLiteral("/a\\b/mitcad"));
  CHECK(desktopExecProgram(QStringLiteral("[Desktop Entry]\nExec=/opt/mit\\scad/mitcad %u\n")) ==
        QStringLiteral("/opt/mit"));
  // Another group's Exec is not the entry's.
  CHECK(desktopExecProgram(QStringLiteral("[Desktop Action New]\nExec=other\n[Desktop Entry]\nName=MitCad\n"))
            .isEmpty());
  // The own desktop file runs the program and takes the scheme, hidden.
  const QString program = QStringLiteral("/home/ada/build/dev/app/mitcad");
  const QString own = ownDesktopFile(program);
  CHECK(desktopExecProgram(own) == program);
  CHECK(own.contains(QStringLiteral("MimeType=x-scheme-handler/mitcad;")));
  CHECK(own.contains(QStringLiteral("NoDisplay=true")));
  CHECK(own.contains(QStringLiteral(" -- %u")));
  CHECK(ownDesktopId(program).startsWith(QStringLiteral("mitcad-")));
  CHECK(ownDesktopId(program).endsWith(QStringLiteral(".desktop")));
  CHECK(ownDesktopId(program) == ownDesktopId(program));
  CHECK(ownDesktopId(program) != ownDesktopId(QStringLiteral("/opt/mitcad/mitcad")));
}

void mimeapps() {
  using namespace mitcad::links;
  const QString mime = QStringLiteral("x-scheme-handler/mitcad");
  CHECK(defaultHandlerIn(QString(), mime).isEmpty());
  const QString list = QStringLiteral("[Added Associations]\nx-scheme-handler/mitcad=added.desktop;\n\n"
                                      "[Default Applications]\ntext/plain=editor.desktop\n"
                                      "x-scheme-handler/mitcad=other.desktop;mitcad.desktop;\n");
  CHECK(defaultHandlerIn(list, mime) == QStringLiteral("other.desktop"));
  CHECK(defaultHandlerIn(list, QStringLiteral("text/plain")) == QStringLiteral("editor.desktop"));
  // Replaced in place, the rest kept.
  const QString replaced = withDefaultHandler(list, mime, QStringLiteral("mitcad-1.desktop"));
  CHECK(defaultHandlerIn(replaced, mime) == QStringLiteral("mitcad-1.desktop"));
  CHECK(defaultHandlerIn(replaced, QStringLiteral("text/plain")) == QStringLiteral("editor.desktop"));
  CHECK(replaced.contains(QStringLiteral("x-scheme-handler/mitcad=added.desktop;")));
  // Added to the section, before the next one.
  const QString added = withDefaultHandler(QStringLiteral("[Default Applications]\ntext/plain=editor.desktop\n\n"
                                                          "[Removed Associations]\n"),
                                           mime, QStringLiteral("mitcad.desktop"));
  CHECK(defaultHandlerIn(added, mime) == QStringLiteral("mitcad.desktop"));
  CHECK(added.indexOf(QStringLiteral("mitcad.desktop")) < added.indexOf(QStringLiteral("[Removed Associations]")));
  // A list without the section, and none at all.
  CHECK(defaultHandlerIn(withDefaultHandler(QStringLiteral("[Added Associations]\n"), mime,
                                            QStringLiteral("mitcad.desktop")),
                         mime) == QStringLiteral("mitcad.desktop"));
  CHECK(withDefaultHandler(QString(), mime, QStringLiteral("mitcad.desktop")) ==
        QStringLiteral("[Default Applications]\nx-scheme-handler/mitcad=mitcad.desktop;\n"));
}

// macOS's decision with its system calls stood in for (on every platform).
void standIn(const QString& folder) {
  using namespace mitcad::links;
  const QString bundle = QDir(folder).filePath(QStringLiteral("This MitCad.app"));
  const QString other = QDir(folder).filePath(QStringLiteral("Other MitCad.app"));
  QDir().mkpath(bundle);
  QDir().mkpath(other);
  auto handler = std::make_shared<QString>();
  auto refuse = std::make_shared<bool>(false);
  SchemeLocation location;
  location.program = bundle;
  location.notify = false;
  location.handler = [handler] { return *handler; };
  location.makeHandler = [handler, refuse, bundle](SchemeFailure* failure) {
    if (*refuse) {
      *failure = SchemeFailure::TooOld;
      return false;
    }
    *handler = bundle;
    return true;
  };
  CHECK(linkSchemeState(location) == SchemeState::None);
  *handler = other;
  CHECK(linkSchemeState(location) == SchemeState::OtherMitcad);
  *refuse = true;
  SchemeFailure failure = SchemeFailure::Refused;
  CHECK(!registerLinkScheme(location, &failure));
  CHECK(failure == SchemeFailure::TooOld);
  CHECK(linkSchemeState(location) == SchemeState::OtherMitcad);
  *refuse = false;
  CHECK(registerLinkScheme(location, &failure));
  CHECK(linkSchemeState(location) == SchemeState::ThisMitcad);
}

// The platform's own check and registration against a test's location.
void platform(const QString& folder) {
  using namespace mitcad::links;
  const QString program = QCoreApplication::applicationFilePath();
#if defined(Q_OS_WIN)
  // A scratch key under HKEY_CURRENT_USER\Software\MitcadTest, removed.
  const QString name = QStringLiteral("unit-%1").arg(QUuid::createUuid().toString(QUuid::Id128).left(12));
  CHECK(validTestKeyName(name));
  CHECK(!validTestKeyName(QStringLiteral("..\\Classes")));
  CHECK(!validTestKeyName(QString()));
  const SchemeLocation location = testSchemeLocation(name, program);
  CHECK(location.userClasses.startsWith(QStringLiteral("HKEY_CURRENT_USER\\Software\\MitcadTest\\")));
  CHECK(location.machineClasses.isEmpty());
  CHECK(linkSchemeState(location) == SchemeState::None);
  const QString other = QDir(folder).filePath(QStringLiteral("other/mitcad.exe"));
  CHECK(writeFile(other, "other"));
  {
    QSettings classes(location.userClasses, QSettings::Registry64Format);
    classes.setValue(QStringLiteral("mitcad/shell/open/command/Default"), commandFor(other));
  }
  CHECK(linkSchemeState(location) == SchemeState::OtherMitcad);
  CHECK(registerLinkScheme(location));
  CHECK(linkSchemeState(location) == SchemeState::ThisMitcad);
  {
    // The installer's keys, the user's own.
    const QSettings classes(location.userClasses, QSettings::Registry64Format);
    CHECK(classes.value(QStringLiteral("mitcad/Default")).toString() == QStringLiteral("URL:MitCad link"));
    CHECK(classes.contains(QStringLiteral("mitcad/URL Protocol")));
    CHECK(classes.value(QStringLiteral("mitcad/DefaultIcon/Default")).toString().endsWith(QStringLiteral("\",0")));
    CHECK(classes.value(QStringLiteral("mitcad/shell/open/command/Default")).toString() == commandFor(program));
  }
  QSettings(QStringLiteral("HKEY_CURRENT_USER\\Software\\MitcadTest"), QSettings::Registry64Format).remove(name);
#elif defined(Q_OS_MACOS)
  // The test's location stands in for NSWorkspace with a file.
  const SchemeLocation location = testSchemeLocation(folder, folder);
  CHECK(linkSchemeState(location) == SchemeState::None);
  CHECK(registerLinkScheme(location));
  CHECK(readFile(QDir(folder).filePath(QStringLiteral("handler"))).trimmed() == folder);
  CHECK(linkSchemeState(location) == SchemeState::ThisMitcad);
#else
  // Scratch XDG folders: nothing, then another MitCad's desktop file as the
  // default, then this one's own desktop file made the default.
  const SchemeLocation location = testSchemeLocation(folder, program);
  CHECK(location.isolated && location.dataHome.startsWith(folder));
  CHECK(linkSchemeState(location) == SchemeState::None);
  const QString other = QDir(folder).filePath(QStringLiteral("other/mitcad"));
  CHECK(writeFile(other, "other"));
  CHECK(writeFile(QDir(folder).filePath(QStringLiteral("data/applications/other-mitcad.desktop")),
                  QStringLiteral("[Desktop Entry]\nType=Application\nName=MitCad\nExec=\"%1\" -- %u\n"
                                 "MimeType=x-scheme-handler/mitcad;\n")
                      .arg(other)
                      .toUtf8()));
  CHECK(writeFile(QDir(folder).filePath(QStringLiteral("config/mimeapps.list")),
                  "[Default Applications]\nx-scheme-handler/mitcad=other-mitcad.desktop;\n"));
  CHECK(linkSchemeState(location) == SchemeState::OtherMitcad);
  CHECK(registerLinkScheme(location));
  CHECK(linkSchemeState(location) == SchemeState::ThisMitcad);
  const QString id = ownDesktopId(program);
  CHECK(readFile(QDir(folder).filePath(QStringLiteral("data/applications/") + id)) == ownDesktopFile(program));
  CHECK(defaultHandlerIn(readFile(QDir(folder).filePath(QStringLiteral("config/mimeapps.list"))),
                         QStringLiteral("x-scheme-handler/mitcad")) == id);
  // Registered again: the same.
  CHECK(registerLinkScheme(location));
  CHECK(linkSchemeState(location) == SchemeState::ThisMitcad);
#endif
}

void rules() {
  using namespace mitcad::links;
  CHECK(runBlocker(true, false, false, false) == QStringLiteral("a screenshot run"));
  CHECK(runBlocker(false, true, true, true) == QStringLiteral("a headless run"));
  CHECK(runBlocker(false, false, true, false) == QStringLiteral("a test run"));
  // A UI test of the question gives a location of its own.
  CHECK(runBlocker(false, false, true, true).isEmpty());
  CHECK(runBlocker(false, false, false, false).isEmpty());
  CHECK(askBlocker(false, true) == QStringLiteral("MitCad Cloud is off"));
  CHECK(askBlocker(true, false) == QStringLiteral("don't ask again"));
  CHECK(askBlocker(true, true).isEmpty());
  CHECK(stateBlocker(SchemeState::ThisMitcad) == QStringLiteral("links open this MitCad"));
  CHECK(stateBlocker(SchemeState::OtherMitcad).isEmpty());
  CHECK(stateBlocker(SchemeState::None).isEmpty());
  CHECK(schemeStateLog(SchemeState::ThisMitcad) == QStringLiteral("this MitCad"));
  CHECK(schemeStateLog(SchemeState::OtherMitcad) == QStringLiteral("another MitCad"));
  CHECK(schemeStateLog(SchemeState::None) == QStringLiteral("nothing"));
}

void preference(const QString& folder) {
  using namespace mitcad::links;
  QSettings settings(folder + QStringLiteral("/scheme.ini"), QSettings::IniFormat);
  // Asked by default; Don't ask again writes false.
  CHECK(schemeAskIn(settings));
  setSchemeAskIn(settings, false);
  CHECK(!schemeAskIn(settings));
  for (const QString& key : settings.allKeys()) {
    CHECK(key == QStringLiteral("links/askScheme"));
  }
}

void words() {
  using namespace mitcad::links;
  CHECK(schemeQuestion(SchemeState::None) == QStringLiteral("Let MitCad open MitCad Cloud links from web pages?"));
  CHECK(schemeQuestion(SchemeState::OtherMitcad) ==
        QStringLiteral("MitCad Cloud links open another MitCad. Open them in this one?"));
  CHECK(schemeStatusText(SchemeState::ThisMitcad).contains(QStringLiteral("this MitCad")));
  CHECK(schemeStatusText(SchemeState::OtherMitcad).contains(QStringLiteral("another MitCad")));
  CHECK(schemeStatusText(SchemeState::None).contains(QStringLiteral("nothing")));
  CHECK(registerFailedText(SchemeFailure::Refused).startsWith(QStringLiteral("MitCad could not register its links: ")));
  // Words only: no key, path or file in what a person reads.
  for (const SchemeFailure failure : {SchemeFailure::Refused, SchemeFailure::NotTaken, SchemeFailure::DesktopFile,
                                      SchemeFailure::DefaultsList, SchemeFailure::TooOld, SchemeFailure::NoAnswer}) {
    const QString text = registerFailedText(failure);
    CHECK(!text.contains(QStringLiteral("HKEY")) && !text.contains(QLatin1Char('\\')) &&
          !text.contains(QStringLiteral(".desktop")) && !text.contains(QStringLiteral("mimeapps")));
    CHECK(!failureLog(failure).isEmpty());
  }
}

int linkSchemeTests() {
  failures = 0;
  QTemporaryDir folder;
  commands();
  programs(folder.path());
  desktopFiles();
  mimeapps();
  standIn(folder.path());
  {
    QTemporaryDir location;
    platform(location.path());
  }
  rules();
  preference(folder.path());
  words();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(linkSchemeTests);
