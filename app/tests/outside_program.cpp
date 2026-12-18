// SPDX-License-Identifier: MIT
// Outside programs started with the user's environment (mitcad#4099,
// GitHub mitcad/Mitcad#1401, framework/OutsideProgram.hpp): a slicer
// started at Interface size 125 % took MitCad's QT_SCALE_FACTOR=1.25 and
// opened 1.25 times too large. The user's QT_SCALE_FACTOR comes back,
// MitCad's own variables stay out, the user's own MITCAD_ variables stay
// in, and the log line names what differs. On Linux and macOS a started
// shell shows what it got. The environment is put back afterwards.
#include "UnitTests.hpp"
#include "framework/InterfaceSize.hpp"
#include "framework/OutsideProgram.hpp"

#include <cstdio>

#include <QByteArray>
#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QProcessEnvironment>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QThread>
#include <QtGlobal>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "outside_program.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// An environment variable as it was, put back when the test ends.
class KeptVariable {
public:
  explicit KeptVariable(const char* name)
      : m_name(name), m_set(qEnvironmentVariableIsSet(name)), m_value(qgetenv(name)) {}
  ~KeptVariable() {
    if (m_set) {
      qputenv(m_name, m_value);
    } else {
      qunsetenv(m_name);
    }
  }
  KeptVariable(const KeptVariable&) = delete;
  KeptVariable& operator=(const KeptVariable&) = delete;

private:
  const char* m_name;
  bool m_set;
  QByteArray m_value;
};

QProcessEnvironment environmentOf(const QStringList& pairs) {
  QProcessEnvironment environment;
  for (const QString& pair : pairs) {
    const qsizetype equals = pair.indexOf(QLatin1Char('='));
    environment.insert(pair.left(equals), pair.mid(equals + 1));
  }
  return environment;
}

void givenEnvironmentTests() {
  // MitCad at Interface size 125 % without the user's factor, Qt's platform
  // changed by a graphics fallback from the user's wayland, its crash folder
  // for the workers; a test's own variable and PATH as the user had them.
  const QProcessEnvironment own = environmentOf(
      {QStringLiteral("QT_SCALE_FACTOR=1.25"), QStringLiteral("MITCAD_USER_QT_SCALE_FACTOR=none"),
       QStringLiteral("QT_QPA_PLATFORM=xcb"), QStringLiteral("MITCAD_USER_QT_QPA_PLATFORM=wayland"),
       QStringLiteral("MITCAD_CRASH_DIR=/home/u/crash"), QStringLiteral("MITCAD_USER_MITCAD_CRASH_DIR=none"),
       QStringLiteral("MITCAD_TEST_WORK=/home/u/work"), QStringLiteral("PATH=/usr/bin")});
  const QProcessEnvironment user = mitcad::userEnvironment(own);
  CHECK(!user.contains(QStringLiteral("QT_SCALE_FACTOR")));
  CHECK(user.value(QStringLiteral("QT_QPA_PLATFORM")) == QStringLiteral("wayland"));
  CHECK(!user.contains(QStringLiteral("MITCAD_CRASH_DIR")));
  CHECK(user.value(QStringLiteral("MITCAD_TEST_WORK")) == QStringLiteral("/home/u/work"));
  CHECK(user.value(QStringLiteral("PATH")) == QStringLiteral("/usr/bin"));
  CHECK(!user.contains(QStringLiteral("MITCAD_USER_QT_SCALE_FACTOR")));
  CHECK(!user.contains(QStringLiteral("MITCAD_USER_QT_QPA_PLATFORM")));
  CHECK(!user.contains(QStringLiteral("MITCAD_USER_MITCAD_CRASH_DIR")));
  CHECK(user.keys().size() == 3);
  // The log line: MitCad's own variables without their values, the
  // records not named.
  CHECK(mitcad::environmentDifferences(own, user) ==
        QStringLiteral("without MITCAD_CRASH_DIR, QT_QPA_PLATFORM=wayland (MitCad's xcb), "
                       "without QT_SCALE_FACTOR=1.25"));

  // The user's own factor 2 at 125 %: MitCad's 2.5, the program's 2.
  const QProcessEnvironment scaled = environmentOf(
      {QStringLiteral("QT_SCALE_FACTOR=2.5"), QStringLiteral("MITCAD_USER_QT_SCALE_FACTOR=2")});
  CHECK(mitcad::userEnvironment(scaled).value(QStringLiteral("QT_SCALE_FACTOR")) == QStringLiteral("2"));
  CHECK(mitcad::environmentDifferences(scaled, mitcad::userEnvironment(scaled)) ==
        QStringLiteral("QT_SCALE_FACTOR=2 (MitCad's 2.5)"));

  // A variable MitCad removed comes back.
  const QProcessEnvironment removed = environmentOf({QStringLiteral("MITCAD_USER_MITCAD_GIT=/opt/git")});
  CHECK(mitcad::userEnvironment(removed).value(QStringLiteral("MITCAD_GIT")) == QStringLiteral("/opt/git"));
  CHECK(mitcad::environmentDifferences(removed, mitcad::userEnvironment(removed)) ==
        QStringLiteral("MITCAD_GIT=/opt/git"));

  // Nothing of MitCad's: as it is.
  const QProcessEnvironment plain = environmentOf({QStringLiteral("PATH=/usr/bin")});
  CHECK(mitcad::userEnvironment(plain) == plain);
  CHECK(mitcad::environmentDifferences(plain, mitcad::userEnvironment(plain)) == QStringLiteral("as MitCad's"));
}

void processEnvironmentTests() {
  const KeptVariable qtScale("QT_SCALE_FACTOR");
  const KeptVariable userScale("MITCAD_USER_QT_SCALE_FACTOR");
  const KeptVariable own("MITCAD_OUTSIDE_TEST");
  const KeptVariable ownRecord("MITCAD_USER_MITCAD_OUTSIDE_TEST");

  // The reported case: no QT_SCALE_FACTOR of the user's, Interface size
  // 125 %. MitCad scales by 1.25; the outside program gets none.
  qunsetenv("QT_SCALE_FACTOR");
  qunsetenv("MITCAD_USER_QT_SCALE_FACTOR");
  mitcad::applyInterfaceSize(125);
  CHECK(qgetenv("QT_SCALE_FACTOR") == QByteArray("1.25"));
  QProcessEnvironment user = mitcad::userEnvironment();
  CHECK(!user.contains(QStringLiteral("QT_SCALE_FACTOR")));
  CHECK(!user.contains(QStringLiteral("MITCAD_USER_QT_SCALE_FACTOR")));
  CHECK(mitcad::environmentDifferences(QProcessEnvironment::systemEnvironment(), user)
            .contains(QStringLiteral("without QT_SCALE_FACTOR=1.25")));

  // The user's own 2 at 150 %: MitCad's 3, the program's 2.
  qputenv("QT_SCALE_FACTOR", QByteArray("2"));
  qunsetenv("MITCAD_USER_QT_SCALE_FACTOR");
  mitcad::applyInterfaceSize(150);
  CHECK(qgetenv("QT_SCALE_FACTOR") == QByteArray("3"));
  CHECK(mitcad::userEnvironment().value(QStringLiteral("QT_SCALE_FACTOR")) == QStringLiteral("2"));

  // setOwnVariable keeps the user's value once: the first change's.
  qunsetenv("MITCAD_OUTSIDE_TEST");
  qunsetenv("MITCAD_USER_MITCAD_OUTSIDE_TEST");
  mitcad::setOwnVariable("MITCAD_OUTSIDE_TEST", QByteArray("a"));
  mitcad::setOwnVariable("MITCAD_OUTSIDE_TEST", QByteArray("b"));
  CHECK(qgetenv("MITCAD_OUTSIDE_TEST") == QByteArray("b"));
  CHECK(qgetenv("MITCAD_USER_MITCAD_OUTSIDE_TEST") == QByteArray("none"));
  CHECK(!mitcad::userEnvironment().contains(QStringLiteral("MITCAD_OUTSIDE_TEST")));
  // The user's own value, removed by MitCad, comes back; a restart that
  // inherits the record keeps it.
  qputenv("MITCAD_OUTSIDE_TEST", QByteArray("mine"));
  qunsetenv("MITCAD_USER_MITCAD_OUTSIDE_TEST");
  mitcad::unsetOwnVariable("MITCAD_OUTSIDE_TEST");
  CHECK(!qEnvironmentVariableIsSet("MITCAD_OUTSIDE_TEST"));
  mitcad::setOwnVariable("MITCAD_OUTSIDE_TEST", QByteArray("restart"));
  CHECK(mitcad::userEnvironment().value(QStringLiteral("MITCAD_OUTSIDE_TEST")) == QStringLiteral("mine"));

#ifdef Q_OS_UNIX
  // A started shell writes what it got: no QT_SCALE_FACTOR of MitCad's
  // 1.25, the user's own MITCAD_OUTSIDE_TEST.
  qunsetenv("QT_SCALE_FACTOR");
  qunsetenv("MITCAD_USER_QT_SCALE_FACTOR");
  mitcad::applyInterfaceSize(125);
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString written = directory.filePath(QStringLiteral("environment.txt"));
  QString differences;
  qint64 pid = 0;
  CHECK(mitcad::startOutsideProgram(
      QStringLiteral("/bin/sh"),
      {QStringLiteral("-c"),
       QStringLiteral("printf '%s %s' \"${QT_SCALE_FACTOR-none}\" \"${MITCAD_OUTSIDE_TEST-none}\" > written.part "
                      "&& mv written.part environment.txt")},
      directory.path(), &pid, &differences));
  CHECK(pid > 0);
  CHECK(differences.contains(QStringLiteral("without QT_SCALE_FACTOR=1.25")));
  CHECK(differences.contains(QStringLiteral("MITCAD_OUTSIDE_TEST=mine (MitCad's restart)")));
  QElapsedTimer clock;
  clock.start();
  while (!QFile::exists(written) && clock.elapsed() < 20000) {
    QThread::msleep(20);
  }
  QFile file(written);
  CHECK(file.open(QIODevice::ReadOnly));
  CHECK(file.readAll() == QByteArray("none mine"));
#endif
}

} // namespace

int outsideProgramTests() {
  givenEnvironmentTests();
  processEnvironmentTests();
  return failures;
}
MITCAD_UNIT_TEST(outsideProgramTests);
