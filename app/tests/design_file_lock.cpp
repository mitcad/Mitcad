// SPDX-License-Identifier: MIT
// A design outside projects that another MitCad edits or changes
// (mitcad#5170): the owner file (what it holds, when its owner is gone, who
// gets it, who may remove it), the comparison of the design's file with the
// digest it was opened with, and the watch of it (a change told once, a file
// renamed over the watched one, the window's own saves told never).
#include "UnitTests.hpp"
#include "files/Autosave.hpp"
#include "files/DesignFileLock.hpp"
#include "files/DesignFileWatch.hpp"
#include "files/DesignOwner.hpp"
#include "files/DiskChange.hpp"

#include <cstdio>
#include <functional>

#include <QByteArray>
#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDateTime>
#include <QDir>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QFile>
#include <QSaveFile>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QThread>

namespace {

using namespace mitcad;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "design_file_lock.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QByteArray contentOf(const QString& path) {
  QFile file(path);
  return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

// Written as a save writes: a temporary file renamed over it.
bool replace(const QString& path, const QByteArray& content) {
  // On Windows no file is renamed over one that is being read, and the watch
  // reads it every poll: tried again for a while, as another program does.
  QElapsedTimer clock;
  clock.start();
  do {
    QSaveFile file(path);
    if (file.open(QIODevice::WriteOnly) && file.write(content) == content.size() && file.commit()) {
      return true;
    }
    QThread::msleep(20);
  } while (clock.elapsed() < 2000);
  return false;
}

bool waitFor(const std::function<bool()>& condition, int ms = 10000) {
  QElapsedTimer clock;
  clock.start();
  while (!condition()) {
    if (clock.elapsed() > ms) {
      return false;
    }
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
    QThread::msleep(5);
  }
  return true;
}

void ownerTextTests() {
  CHECK(QDir::fromNativeSeparators(ownerFilePath(QStringLiteral("/a b/part.mitcad")))
            .endsWith(QStringLiteral("/a b/.part.mitcad.mitcad-lock")));
  DesignOwner owner = ownerHere(QStringLiteral("session-1"), QStringLiteral("  Ada Tester "));
  CHECK(owner.isValid());
  CHECK(owner.name == QStringLiteral("Ada Tester"));
  CHECK(owner.pid == QCoreApplication::applicationPid());
  CHECK(owner.pidStarted != 0);
  const DesignOwner read = DesignOwner::fromJson(owner.toJson());
  CHECK(read.session == owner.session && read.name == owner.name && read.login == owner.login);
  CHECK(read.machine == owner.machine && read.boot == owner.boot && read.pidSpace == owner.pidSpace);
  CHECK(read.pid == owner.pid && read.pidStarted == owner.pidStarted);
  CHECK(read.since.secsTo(owner.since) == 0 && read.active.secsTo(owner.active) == 0);

  // Other files, and what a sync has not brought whole, are no owner.
  CHECK(!DesignOwner::fromJson(QByteArray()).isValid());
  CHECK(!DesignOwner::fromJson(owner.toJson().left(60)).isValid());
  const QByteArray another = QByteArrayLiteral("{\"format\":\"other\",\"session\":\"x\"}");
  CHECK(!DesignOwner::fromJson(another).isValid());
  // A name is one line and not endless.
  owner.name = QStringLiteral("Ada\nTester ") + QString(500, QLatin1Char('x'));
  const QString shown = DesignOwner::fromJson(owner.toJson()).name;
  CHECK(shown.startsWith(QStringLiteral("Ada Tester x")) && shown.size() <= 80);
}

void ownerRunsTests() {
  DesignOwner here = ownerHere(QStringLiteral("here"), QStringLiteral("Ada"));
  here.login = QStringLiteral("ada");
  here.machine = QStringLiteral("machine-1");
  here.boot = QStringLiteral("boot-1");
  here.pidSpace = QStringLiteral("pid:[1]");
  here.pid = 100;
  here.pidStarted = 7;
  bool processes = false;
  bool holds = false;
  OwnerProbe probe;
  probe.processRuns = [&processes](qint64, qint64) { return processes; };
  probe.sessionHolds = [&holds](const QString&) { return holds; };

  DesignOwner owner = here;
  owner.session = QStringLiteral("there");
  CHECK(!ownerRuns(DesignOwner(), here, probe));
  // A window of this process: while it holds a design.
  CHECK(!ownerRuns(owner, here, probe));
  holds = true;
  CHECK(ownerRuns(owner, here, probe));
  holds = false;
  // This process's id, but of a process before it.
  owner.pidStarted = 6;
  CHECK(!ownerRuns(owner, here, probe));
  // Another process of this computer.
  owner.pid = 200;
  CHECK(!ownerRuns(owner, here, probe));
  processes = true;
  CHECK(ownerRuns(owner, here, probe));
  // The computer was started again: the process with that id is another.
  owner.boot = QStringLiteral("boot-0");
  CHECK(!ownerRuns(owner, here, probe));
  owner.boot = here.boot;
  // A container's process ids say nothing here.
  processes = false;
  owner.pidSpace = QStringLiteral("pid:[2]");
  CHECK(ownerRuns(owner, here, probe));
  owner.pidSpace = here.pidSpace;
  // Another computer: nothing here can tell.
  owner.machine = QStringLiteral("machine-2");
  CHECK(ownerRuns(owner, here, probe));

  CHECK(!sameComputer(owner, here));
  CHECK(sameUser(owner, here)); // the same login and name
  owner.name = QStringLiteral("Sam");
  CHECK(!sameUser(owner, here));
  owner.machine = here.machine;
  CHECK(sameUser(owner, here)); // one login of one computer
  owner.login = QStringLiteral("sam");
  CHECK(!sameUser(owner, here));
  // A copy of its disk image has its id and another name, and so has a
  // renamed computer: neither's process can be told gone from here.
  owner = here;
  owner.session = QStringLiteral("there");
  owner.computer = QStringLiteral("A-CLONE");
  owner.pid = 200;
  processes = false;
  CHECK(!sameComputer(owner, here));
  CHECK(ownerRuns(owner, here, probe));
  owner.computer = here.computer;
  CHECK(!ownerRuns(owner, here, probe));
  // Without an id of the computer, its name tells.
  owner.machine.clear();
  owner.computer = here.computer.toUpper();
  CHECK(here.computer.isEmpty() || sameComputer(owner, here));

  // This process runs; one with another start time is not it.
  const OwnerProbe real = ownerProbe();
  const DesignOwner self = ownerHere(QStringLiteral("self"), QString());
  CHECK(real.processRuns(self.pid, self.pidStarted));
  CHECK(real.processRuns(self.pid, 0));
  CHECK(!real.processRuns(self.pid, self.pidStarted + 1));
}

void ownerFileTests(const QDir& dir) {
  const QString design = dir.filePath(QStringLiteral("part.mitcad"));
  const QString file = ownerFilePath(design);
  const DesignOwner first = ownerHere(QStringLiteral("first"), QStringLiteral("Ada"));
  const DesignOwner second = ownerHere(QStringLiteral("second"), QStringLiteral("Ada"));
  using Kind = OwnerAnswer::Kind;

  CHECK(lookAtOwner(design, first).kind == Kind::Free);
  holdSession(first.session, true);
  CHECK(takeOwner(design, first, false).kind == Kind::Ours);
  CHECK(QFile::exists(file));
  CHECK(dir.entryList({QStringLiteral("*mitcad-lock*")}, QDir::Files | QDir::Hidden).size() == 1);
  CHECK(keepOwner(design, first, false).kind == Kind::Ours);

  // Held: the second one gets the first one's name, and the file stays.
  const QByteArray held = contentOf(file);
  const OwnerAnswer refused = takeOwner(design, second, false);
  CHECK(refused.kind == Kind::Other && refused.owner.session == first.session);
  CHECK(contentOf(file) == held);
  // Not its to remove.
  releaseOwner(design, second.session);
  CHECK(QFile::exists(file));

  // Taken over: the first one finds that and does not write over it.
  holdSession(second.session, true);
  CHECK(takeOwner(design, second, true).kind == Kind::Ours);
  const OwnerAnswer lost = keepOwner(design, first, true);
  CHECK(lost.kind == Kind::Other && lost.owner.session == second.session);
  releaseOwner(design, first.session);
  CHECK(QFile::exists(file));

  // Let go without its file removed (a program that was killed): free.
  holdSession(second.session, false);
  CHECK(lookAtOwner(design, first).kind == Kind::Free);
  CHECK(takeOwner(design, first, false).kind == Kind::Ours);
  // Removed by someone: written again.
  CHECK(QFile::remove(file));
  CHECK(keepOwner(design, first, false).kind == Kind::Ours);
  CHECK(QFile::exists(file));
  // Not an owner file: written over.
  CHECK(replace(file, "{"));
  CHECK(takeOwner(design, first, false).kind == Kind::Ours);
  releaseOwner(design, first.session);
  CHECK(!QFile::exists(file));
  holdSession(first.session, false);

  // A folder that is not there, as one that cannot be written.
  CHECK(takeOwner(dir.filePath(QStringLiteral("none/part.mitcad")), first, false).kind == Kind::Failed);
#ifndef Q_OS_WIN
  // A link is neither followed nor written.
  const QString target = dir.filePath(QStringLiteral("target.txt"));
  CHECK(replace(target, "kept"));
  CHECK(QFile::link(target, file));
  const OwnerAnswer linked = takeOwner(design, first, true);
  CHECK(linked.kind == Kind::Failed && linked.unread);
  CHECK(contentOf(target) == "kept");
  CHECK(QFile::remove(file));

  // A link to a design has the design's owner file.
  const QString real = dir.filePath(QStringLiteral("real.mitcad"));
  CHECK(replace(real, "design"));
  CHECK(QDir(dir.path()).mkdir(QStringLiteral("links")));
  const QString link = dir.filePath(QStringLiteral("links/other.mitcad"));
  CHECK(QFile::link(real, link));
  CHECK(ownerFilePath(link) == ownerFilePath(real));
  CHECK(ownerFilePath(real).endsWith(QStringLiteral("/.real.mitcad.mitcad-lock")));
#endif
}

void diskStateTests(const QDir& dir) {
  const QString path = dir.filePath(QStringLiteral("state.mitcad"));
  const QByteArray content = QByteArray(3 * 1024 * 1024 + 17, 'a'); // read in pieces
  CHECK(diskStateOf(path, fileDigest(content)) == DiskState::Missing);
  CHECK(!stampOfFile(path).isValid());
  CHECK(replace(path, content));
  CHECK(digestOfFile(path) == fileDigest(content));
  CHECK(!digestOfFile(path, [] { return true; }).has_value());
  CHECK(diskStateOf(path, fileDigest(content)) == DiskState::AsKnown);
  CHECK(diskStateOf(path, fileDigest("other")) == DiskState::Changed);
  CHECK(diskStateOf(path, QString()) == DiskState::NotCompared);
  CHECK(stampOfFile(path).size == content.size());
  CHECK(diskStateOf(dir.path(), fileDigest(content)) == DiskState::NotCompared); // a folder

  // Overwrite is for what was asked about: the file as it was then.
  OverwriteConsent consent;
  const DiskLook known{DiskState::AsKnown, QStringLiteral("base")};
  const DiskLook asked{DiskState::Changed, QStringLiteral("a")};
  const DiskLook later{DiskState::Changed, QStringLiteral("b")};
  const DiskLook unread{DiskState::NotCompared, QString()};
  CHECK(consent.covers(known));
  CHECK(consent.covers(DiskLook{DiskState::Missing, QString()}));
  CHECK(!consent.covers(asked) && !consent.covers(unread));
  consent.give(asked);
  CHECK(consent.covers(asked));
  CHECK(!consent.covers(later) && !consent.covers(unread));
  consent.give(later);
  CHECK(consent.covers(later) && !consent.covers(asked));
  consent.give(unread);
  CHECK(consent.covers(unread) && !consent.covers(asked));
  CHECK(lookAtDisk(path, fileDigest("other")).digest == fileDigest(content));
  // What a save in a MitCad Cloud project goes over (mitcad#6895): the
  // whole file's SHA-256, of the last look, whatever was agreed to before.
  CHECK(lookAtDisk(path, fileDigest(content)).sha256.isEmpty());
  CHECK(consent.over().sha256.isEmpty());
  const FileContent opened = fileContentOf("opened");
  consent.goesOver(lookAtDisk(path, fileDigest(content), true), opened.sha256);
  CHECK(consent.over().sha256 ==
        QString::fromLatin1(QCryptographicHash::hash(content, QCryptographicHash::Sha256).toHex()));
  // A missing file (mitcad#7035): what the window opened or last saved, so
  // that the upload asks when a newer version came there meanwhile.
  CHECK(opened.digest == fileDigest("opened"));
  CHECK(opened.sha256 ==
        QString::fromLatin1(QCryptographicHash::hash("opened", QCryptographicHash::Sha256).toHex()));
  const DiskLook gone = lookAtDisk(dir.filePath(QStringLiteral("none.mitcad")), opened.digest, true);
  OverwriteConsent unasked;
  CHECK(gone.state == DiskState::Missing && gone.sha256.isEmpty() && unasked.covers(gone));
  unasked.goesOver(gone, opened.sha256);
  CHECK(unasked.over().state == DiskState::Missing && unasked.over().sha256 == opened.sha256);
  // One that went after the user agreed to overwrite another content: that
  // one, not asked about twice.
  OverwriteConsent agreed;
  agreed.give(lookAtDisk(path, opened.digest, true));
  agreed.goesOver(gone, opened.sha256);
  CHECK(agreed.over().sha256 == fileContentOf(content).sha256);
  // Agreed to without its content read: what the window knew, as unasked.
  agreed.give(unread);
  agreed.goesOver(gone, opened.sha256);
  CHECK(agreed.over().sha256 == opened.sha256);

  // Each content told once, again after it was as known in between.
  const QString base = QStringLiteral("base");
  ToldChanges told;
  CHECK(!told.tell(base, base));
  CHECK(told.tell(QStringLiteral("x"), base));
  CHECK(!told.tell(QStringLiteral("x"), base));
  CHECK(told.tell(QStringLiteral("y"), base));
  CHECK(!told.tell(base, base));
  CHECK(told.tell(QStringLiteral("y"), base));
  CHECK(!told.tell(QStringLiteral("z"), QString()));
  told.know(QStringLiteral("w"));
  CHECK(!told.tell(QStringLiteral("w"), base));
}

// How long nothing more may be told: seven of the watch's 100 ms polls, and
// past the folder watcher's own 400 ms pause after a change.
constexpr int kQuietMs = 700;

void watchTests(const QDir& dir) {
  const QString path = dir.filePath(QStringLiteral("watched.mitcad"));
  CHECK(replace(path, "opened"));
  QString base = fileDigest("opened");
  int told = 0;
  DesignFileWatch watch([&base] { return base; }, 100);
  QObject::connect(&watch, &DesignFileWatch::changedOnDisk, &watch, [&told](const QString&) { ++told; });
  watch.watch(path, false);

  // Twice renamed over: still watched after the first.
  CHECK(replace(path, "another program's"));
  CHECK(waitFor([&told] { return told == 1; }));
  CHECK(replace(path, "another program's second"));
  CHECK(waitFor([&told] { return told == 2; }));
  CHECK(!waitFor([&told] { return told > 2; }, kQuietMs));

  // The window's own save: the base goes with it.
  CHECK(replace(path, "saved here"));
  base = fileDigest("saved here");
  watch.baseChanged();
  watch.watch(path, false);
  CHECK(!waitFor([&told] { return told > 2; }, kQuietMs));
  CHECK(replace(path, "changed after the save"));
  CHECK(waitFor([&told] { return told == 3; }));

  // A recovered design's file, changed already: known.
  base = fileDigest("of the earlier session");
  watch.baseChanged();
  watch.watch(path, true);
  CHECK(!waitFor([&told] { return told > 3; }, kQuietMs));
  watch.watch(QString(), false);
  CHECK(replace(path, "not watched"));
  CHECK(!waitFor([&told] { return told > 3; }, kQuietMs));
}

void lockTests(const QDir& dir) {
  using State = DesignFileLock::State;
  const QString design = dir.filePath(QStringLiteral("locked.mitcad"));
  const QString file = ownerFilePath(design);
  // 300 ms polls, and the owner file's reads and writes that fail tried
  // again every 6 ms (about 50 ms in all, not 3 s).
  const auto fast = [](double seconds) { return static_cast<int>(seconds * 20.0); };
  DesignFileLock first(fast);
  first.take(design, QStringLiteral("window-1"), QStringLiteral("Ada"), false);
  CHECK(first.state() == State::Taking);
  CHECK(waitFor([&first] { return first.state() == State::Ours; }));
  CHECK(QFile::exists(file));
  {
    DesignFileLock second(fast);
    second.take(design, QStringLiteral("window-2"), QStringLiteral("Ada"), false);
    CHECK(waitFor([&second] { return second.state() == State::Other; }));
    CHECK(second.other().session == QStringLiteral("window-1"));
    CHECK(sameUser(second.other(), second.mine()));

    // Take Over: the first one sees it.
    second.take(design, QStringLiteral("window-2"), QStringLiteral("Ada"), true);
    CHECK(waitFor([&second] { return second.state() == State::Ours; }));
    CHECK(waitFor([&first] { return first.state() == State::Other; }));
    CHECK(first.other().session == QStringLiteral("window-2"));
    CHECK(second.confirm());
  }
  // The second window is gone, its file with it.
  CHECK(waitFor([&first] { return first.state() == State::Free; }));
  CHECK(!QFile::exists(file));
  first.take(design, QStringLiteral("window-1"), QStringLiteral("Ada"), false);
  CHECK(waitFor([&first] { return first.state() == State::Ours; }));
  // Another computer's, found by the save before any poll.
  DesignOwner sam = ownerHere(QStringLiteral("window-3"), QStringLiteral("Sam"));
  sam.machine = QStringLiteral("another");
  CHECK(replace(file, sam.toJson()));
  CHECK(!first.confirm());
  CHECK(first.state() == State::Other && first.other().name == QStringLiteral("Sam"));
  // A save that comes before the window has turned read-only is refused
  // too; the design was this window's.
  CHECK(!first.confirm());
  CHECK(first.wasOurs());
  first.release();
  CHECK(first.state() == State::None);
  CHECK(!waitFor([&file] { return !QFile::exists(file); }, 500)); // not its to remove

  // A take-over that cannot be written: the one who has it keeps it.
#ifndef Q_OS_WIN
  const QFile::Permissions open = QFile::permissions(dir.path());
  CHECK(QFile::setPermissions(dir.path(), QFile::ReadOwner | QFile::ExeOwner));
  if (!replace(dir.filePath(QStringLiteral("probe")), "x")) { // not as root, who may write anyway
    first.take(design, QStringLiteral("window-1"), QStringLiteral("Ada"), true);
    CHECK(waitFor([&first] { return first.state() != State::Taking; }, 20000));
    CHECK(first.state() == State::Other && first.takeOverFailed() && !first.wasOurs());
    CHECK(first.other().name == QStringLiteral("Sam"));
    CHECK(!first.confirm());
    first.release();
  }
  CHECK(QFile::setPermissions(dir.path(), open));
#endif
  CHECK(QFile::remove(file));

  // An owner file that cannot be read for long: edited without a lock, and
  // taken once it is out of the way.
  CHECK(QDir().mkdir(file));
  first.take(design, QStringLiteral("window-1"), QStringLiteral("Ada"), false);
  CHECK(waitFor([&first] { return first.state() == State::Failed; }, 20000));
  CHECK(first.unread() && first.confirm());
  CHECK(QDir().rmdir(file));
  CHECK(waitFor([&first] { return first.state() == State::Ours; }));
  first.release();
  CHECK(waitFor([&file] { return !QFile::exists(file); }));
}

} // namespace

int designFileLockTests() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  const QDir dir(folder.path());
  ownerTextTests();
  ownerRunsTests();
  ownerFileTests(dir);
  diskStateTests(dir);
  watchTests(dir);
  lockTests(dir);
  return failures;
}

MITCAD_UNIT_TEST(designFileLockTests);
