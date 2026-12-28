// SPDX-License-Identifier: MIT
// Publish real snapshots and read them through the normal recovery path.
#include "UnitTests.hpp"
#include "files/Autosave.hpp"
#include "files/Recovery.hpp"
#include "files/RecoveryFiles.hpp"
#include "framework/AppSettings.hpp"

#include <QDir>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QThread>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLockFile>
#include <QSaveFile>
#include <QTemporaryDir>
#include <QUuid>

#include <cstdio>
#include <functional>
#include <thread>

int autosaveTests() {
  using namespace mitcad;
  int failures = 0;
  const auto check = [&failures](bool ok, const char* message) {
    if (!ok) {
      std::fprintf(stderr, "autosave: %s\n", message);
      ++failures;
    }
  };
  const auto read = [](const QString& path) {
    QFile file(path);
    return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
  };
  const auto write = [](const QString& path, const QByteArray& data, QString&) {
    QSaveFile file(path);
    return file.open(QIODevice::WriteOnly) && file.write(data) == data.size() && file.commit();
  };
  QTemporaryDir folder;
  check(folder.isValid(), "temporary folder");
  const QDir dir(folder.path());
  const QString session = QUuid::createUuid().toString(QUuid::WithoutBraces);
  const QString other = QUuid::createUuid().toString(QUuid::WithoutBraces);
  const QJsonObject about{{QStringLiteral("format"), QStringLiteral("mitcad-autosave")},
                          {QStringLiteral("session"), session},
                          {QStringLiteral("document"), QStringLiteral("Untitled")}};
  QString error;
  const QByteArray first(
      R"({"format":"mitcad","version":2,"parameters":[{"name":"Width","expression":"10 mm","unit":"mm","value":10}],"features":[]})");
  const QByteArray second(
      R"({"format":"mitcad","version":2,"parameters":[{"name":"Width","expression":"20 mm","unit":"mm","value":20}],"features":[]})");
  check(publishAutosave(folder.path(), session, first, about, error), "first generation published");
  const QByteArray metadata = read(dir.filePath(session + QStringLiteral(".json")));
  QString oldSnapshot;
  {
    auto found = findRecoverable(folder.path(), QString());
    check(found.size() == 1 && !found[0].damaged(), "first snapshot recoverable");
    if (!found.empty()) {
      oldSnapshot = found[0].designFile();
      check(read(oldSnapshot) == first, "normal recovery names the first bytes");
    }
  }
  // Both data-write failure and interruption after data publication leave
  // the old metadata pointer and bytes untouched. The latter leaves an
  // orphan on disk exactly as a stopped process would.
  for (bool failMetadata : {false, true}) {
    const AutosaveWriter fail = [&](const QString& path, const QByteArray& bytes, QString& reason) {
      if (path.endsWith(QStringLiteral(".json")) == failMetadata) {
        reason = QStringLiteral("injected write failure");
        return false;
      }
      return write(path, bytes, reason);
    };
    check(!publishAutosave(folder.path(), session, second, about, error, fail), "injected update fails");
    check(read(dir.filePath(session + QStringLiteral(".json"))) == metadata, "old metadata stays");
    check(read(oldSnapshot) == first, "old immutable snapshot stays");
    auto found = findRecoverable(folder.path(), QString());
    check(found.size() == 1 && !found[0].damaged(), "failed update is recoverable, one session");
    if (!found.empty()) {
      check(read(found[0].designFile()) == first, "recovery reads old generation after failure");
    }
  }
  check(publishAutosave(folder.path(), session, second, about, error), "successful replacement");
  check(!QFile::exists(oldSnapshot), "obsolete snapshot removed after publication");
  check(dir.entryList({session + QStringLiteral("*.mitcad")}, QDir::Files).size() == 1,
        "orphan and obsolete generations cleaned");
  {
    auto found = findRecoverable(folder.path(), QString());
    check(found.size() == 1 && !found[0].damaged(), "updated generation recoverable");
    if (!found.empty()) {
      check(read(found[0].designFile()) == second, "recovery reads updated bytes");
      discardSession(found[0]);
    }
  }
  check(dir.entryList(QDir::Files | QDir::Hidden).isEmpty(), "discard removes session files and lock");

  // Existing version 1 autosaves still recover and upgrade atomically.
  QJsonObject legacy = about;
  legacy.insert(QStringLiteral("version"), 1);
  legacy.insert(QStringLiteral("project"), session + QStringLiteral(".mitcad"));
  legacy.insert(QStringLiteral("size"), static_cast<qint64>(first.size()));
  legacy.insert(QStringLiteral("digest"), fileDigest(first));
  check(write(dir.filePath(session + QStringLiteral(".mitcad")), first, error), "legacy snapshot");
  check(write(dir.filePath(session + QStringLiteral(".json")), QJsonDocument(legacy).toJson(), error), "legacy metadata");
  {
    auto found = findRecoverable(folder.path(), QString());
    check(found.size() == 1 && !found[0].damaged() && read(found[0].designFile()) == first, "v1 recovery");
  }
  const AutosaveWriter failUpgrade = [&](const QString& path, const QByteArray& bytes, QString& reason) {
    return !path.endsWith(QStringLiteral(".json")) && write(path, bytes, reason);
  };
  check(!publishAutosave(folder.path(), session, second, about, error, failUpgrade), "failed v1 upgrade");
  {
    auto found = findRecoverable(folder.path(), QString());
    check(found.size() == 1 && !found[0].damaged() && read(found[0].designFile()) == first,
          "v1 remains recoverable after interrupted upgrade");
  }
  check(publishAutosave(folder.path(), session, second, about, error), "v1 upgrade");
  check(!QFile::exists(dir.filePath(session + QStringLiteral(".mitcad"))), "legacy snapshot cleaned after upgrade");
  check(publishAutosave(folder.path(), other, first, about, error), "another session");
  // Traversal, other-session pointers and unknown generations are rejected
  // before opening any metadata-named file.
  for (const QString& bad : {QStringLiteral("../outside.mitcad"),
                             dir.filePath(session + QStringLiteral(".mitcad")),
                             other + QStringLiteral(".mitcad"),
                             session + QStringLiteral(".invalid.mitcad")}) {
    QJsonObject unsafe = QJsonDocument::fromJson(read(dir.filePath(session + QStringLiteral(".json")))).object();
    unsafe.insert(QStringLiteral("project"), bad);
    check(write(dir.filePath(session + QStringLiteral(".json")), QJsonDocument(unsafe).toJson(), error), "bad metadata fixture");
    auto found = findRecoverable(folder.path(), other);
    check(found.size() == 1 && found[0].damaged(), "unsafe pointer rejected");
  }
  removeSessionFiles(folder.path(), session);
  {
    auto found = findRecoverable(folder.path(), QString());
    check(found.size() == 1 && found[0].session == other && !found[0].damaged(), "cleanup preserves another session");
    if (!found.empty()) {
      discardSession(found[0]);
    }
  }
  check(dir.entryList(QDir::Files | QDir::Hidden).isEmpty(), "final cleanup");

  // Two documents in one process own different records and live locks.
  // Closing or replacing one must not discard the other's work.
  const bool hadDirectory = qEnvironmentVariableIsSet("MITCAD_AUTOSAVE_DIR");
  const QByteArray oldDirectory = qgetenv("MITCAD_AUTOSAVE_DIR");
  qputenv("MITCAD_AUTOSAVE_DIR", folder.path().toUtf8());
  {
    AutosaveManager left;
    AutosaveManager right;
    check(left.session() != right.session(), "document sessions have distinct UUIDs");
    left.state = right.state = [] { return AutosaveManager::State{true, 1}; };
    left.snapshot = [&] { return AutosaveManager::Snapshot{first, QStringLiteral("Left"), QString()}; };
    right.snapshot = [&] { return AutosaveManager::Snapshot{second, QStringLiteral("Right"), QString()}; };
    GeneralSettings settings;
    settings.autosave = true;
    left.apply(settings);
    right.apply(settings);
    left.saveSoon();
    right.saveSoon();
    const auto waitFor = [&](const auto& ready) {
      QElapsedTimer elapsed;
      elapsed.start();
      while (!ready() && elapsed.elapsed() < 10000) {
        QCoreApplication::processEvents();
        QThread::msleep(1);
      }
      return ready();
    };
    const QString leftRecord = dir.filePath(left.session() + QStringLiteral(".json"));
    const QString rightRecord = dir.filePath(right.session() + QStringLiteral(".json"));
    check(waitFor([&] { return QFile::exists(leftRecord) && QFile::exists(rightRecord); }),
          "both real managers publish independently");
    check(findRecoverable(folder.path(), QString()).empty(), "both live document locks exclude recovery");
    left.replaced();
    check(!QFile::exists(leftRecord) && QFile::exists(rightRecord), "replacing left preserves right record");
    check(findRecoverable(folder.path(), QString()).empty(), "right lock survives replacing left");
    const auto record = QJsonDocument::fromJson(read(rightRecord)).object();
    check(read(dir.filePath(record.value(QStringLiteral("project")).toString())) == second,
          "right snapshot retains its own document bytes");
  }
  check(dir.entryList(QDir::Files | QDir::Hidden).isEmpty(), "normal document close removes both owned sessions");

  // The results computed since the last save are taken with the snapshot
  // on the UI thread and written on the manager's thread after the design
  // file; what was written comes back on the UI thread (mitcad#1796).
  {
    AutosaveManager manager;
    manager.state = [] { return AutosaveManager::State{true, 7}; };
    manager.snapshot = [&] { return AutosaveManager::Snapshot{first, QStringLiteral("Results"), QString()}; };
    QThread* const ui = QThread::currentThread();
    int taken = 0;
    bool takenOnUi = false;
    bool writtenOffUi = false;
    bool designFirst = false;
    QByteArray stored;
    bool storedOnUi = false;
    const QString record = dir.filePath(manager.session() + QStringLiteral(".json"));
    manager.results = [&]() -> std::function<QByteArray()> {
      ++taken;
      takenOnUi = QThread::currentThread() == ui;
      return [&] {
        writtenOffUi = QThread::currentThread() != ui;
        designFirst = QFile::exists(record);
        return QByteArrayLiteral("{\"results\":2}");
      };
    };
    manager.resultsStored = [&](const QByteArray& json) {
      stored = json;
      storedOnUi = QThread::currentThread() == ui;
    };
    GeneralSettings settings;
    settings.autosave = true;
    manager.apply(settings);
    manager.saveSoon();
    QElapsedTimer elapsed;
    elapsed.start();
    while (stored.isEmpty() && elapsed.elapsed() < 10000) {
      QCoreApplication::processEvents();
      QThread::msleep(1);
    }
    check(taken == 1 && takenOnUi, "the results are taken once, on the UI thread, with the snapshot");
    check(writtenOffUi, "the results are written on the autosave's thread");
    check(designFirst, "the design file is written before the results");
    check(stored == QByteArrayLiteral("{\"results\":2}") && storedOnUi,
          "what was written is reported on the UI thread");
    // The same revision again: nothing is taken (nothing new to recover).
    manager.saveSoon();
    elapsed.restart();
    while (elapsed.elapsed() < 200) {
      QCoreApplication::processEvents();
      QThread::msleep(1);
    }
    check(taken == 1, "an unchanged revision takes no results again");
    // A hook with nothing to write gives no report.
    manager.state = [] { return AutosaveManager::State{true, 8}; };
    manager.results = [&]() -> std::function<QByteArray()> {
      ++taken;
      return {};
    };
    stored.clear();
    manager.saveSoon();
    elapsed.restart();
    while (taken < 2 && elapsed.elapsed() < 10000) {
      QCoreApplication::processEvents();
      QThread::msleep(1);
    }
    elapsed.restart();
    while (elapsed.elapsed() < 200) {
      QCoreApplication::processEvents();
      QThread::msleep(1);
    }
    check(taken == 2 && stored.isEmpty(), "no results to write: nothing is reported");
  }
  check(dir.entryList(QDir::Files | QDir::Hidden).isEmpty(), "the results' session is removed at its end");

  // Work that would have to stop for the timer's write (the selection
  // card's reads, mitcad#6488): the timer reads nothing of the document
  // then; a copy asked for now is written all the same.
  {
    AutosaveManager manager;
    bool reading = true;
    int asked = 0;
    int documentRead = 0;
    manager.waits = [&] {
      ++asked;
      return reading;
    };
    manager.state = [&] {
      ++documentRead;
      return AutosaveManager::State{true, 3};
    };
    manager.snapshot = [&] { return AutosaveManager::Snapshot{first, QStringLiteral("Read"), QString()}; };
    GeneralSettings settings;
    settings.autosave = true;
    manager.apply(settings);
    const QString record = dir.filePath(manager.session() + QStringLiteral(".json"));
    const auto until = [](const std::function<bool()>& ready) {
      QElapsedTimer elapsed;
      elapsed.start();
      while (!ready() && elapsed.elapsed() < 10000) {
        QCoreApplication::processEvents();
        QThread::msleep(1);
      }
      return ready();
    };
    manager.saveSoon();
    check(until([&] { return asked == 1; }), "the timer asks whether to wait");
    check(documentRead == 0 && !QFile::exists(record), "the timer stops no read of the document");
    reading = false;
    manager.saveSoon();
    check(until([&] { return QFile::exists(record); }) && documentRead == 1,
          "the document is written once nothing reads it");
    reading = true;
    manager.state = [] { return AutosaveManager::State{true, 4}; };
    check(manager.writeNow(false), "a copy asked for now waits for no read");
  }
  check(dir.entryList(QDir::Files | QDir::Hidden).isEmpty(), "the waiting session is removed at its end");

  // What the document's file held as opened or saved is kept for its saves
  // (mitcad#7035), over a crash too: a design recovered knows it as well.
  {
    const FileContent opened = fileContentOf(first);
    AutosaveManager manager;
    check(manager.baseSha256().isEmpty(), "a new document has no file");
    manager.saved(opened);
    check(manager.baseDigest() == fileDigest(first) && manager.baseSha256() == opened.sha256 &&
              opened.sha256.size() == 64,
          "the content opened or saved is known");
    manager.state = [] { return AutosaveManager::State{true, 5}; };
    manager.snapshot = [&] { return AutosaveManager::Snapshot{second, QStringLiteral("Known"), QString()}; };
    check(manager.writeNow(true), "the recovery copy is written");
  }
  {
    auto found = findRecoverable(folder.path(), QString());
    check(found.size() == 1 && !found[0].damaged(), "the copy is offered");
    if (!found.empty()) {
      AutosaveManager manager;
      manager.recovered({found[0].baseDigest, found[0].baseSha256}, found[0].session, std::move(found[0].lock));
      check(manager.baseDigest() == fileDigest(first) && manager.baseSha256() == fileContentOf(first).sha256,
            "the recovered document knows the content its session opened");
      manager.replaced();
      check(manager.baseDigest().isEmpty() && manager.baseSha256().isEmpty(), "another document knows nothing of it");
    }
  }
  check(dir.entryList(QDir::Files | QDir::Hidden).isEmpty(), "the recovered session is removed");

  // A window that does not answer (mitcad#5863): the recovery copy is
  // written by another thread from the last finished state held, while this
  // one, the UI thread, runs no event loop and the document is in use.
  const auto written = [&](const QString& id) {
    const auto record = QJsonDocument::fromJson(read(dir.filePath(id + QStringLiteral(".json")))).object();
    const QString design = record.value(QStringLiteral("project")).toString();
    return design.isEmpty() ? QByteArray() : read(dir.filePath(design));
  };
  const auto writeAllHeld = [] {
    RecoveryFiles::Outcome outcome;
    std::thread([&outcome] { outcome = RecoveryFiles::writeAllHeld(); }).join();
    return outcome;
  };
  {
    AutosaveManager manager;
    AutosaveManager untouched;
    QString busy;
    AutosaveManager::State now{true, 1};
    QByteArray design = first;
    int documentRead = 0;
    manager.blocked = [&] { return busy; };
    manager.state = [&] { return now; };
    manager.snapshot = [&] {
      ++documentRead;
      return AutosaveManager::Snapshot{design, QStringLiteral("Held"), QString()};
    };
    manager.finished = [&] {
      return AutosaveManager::Finished{[design] { return design; }, QStringLiteral("Held"), QString()};
    };
    check(manager.copyCurrent(), "no change: nothing to write");
    check(!writeAllHeld().offered() && !QFile::exists(dir.filePath(manager.session() + QStringLiteral(".json"))),
          "no change: no copy is written, none is offered");
    manager.holdState(now);
    check(!manager.copyCurrent(), "a finished change is not written yet");
    // A preview is in the document: the state before it is the one written.
    busy = QStringLiteral("previewing");
    now.revision = 2;
    design = second;
    manager.holdState(now);
    RecoveryFiles::Outcome outcome = writeAllHeld();
    check(outcome.offered() && outcome.changed == 1, "one changed design, its copy written");
    check(written(manager.session()) == first && documentRead == 0,
          "the copy is the last finished state; the document is not read");
    check(manager.copyCurrent() && writeAllHeld().offered(), "written once, the copy stands");
    // The preview is finished: its state is the next one written, here by
    // the UI thread while a job has the document (a graphics reset).
    busy.clear();
    manager.holdState(now);
    check(!manager.copyCurrent(), "the next change is not written yet");
    busy = QStringLiteral("busy");
    check(manager.writeNow(false) && documentRead == 0 && written(manager.session()) == second,
          "a busy document's last finished state is written at once");
    // Undone back to the file: nothing is held; saved: the files go.
    busy.clear();
    now.modified = false;
    manager.holdState(now);
    manager.saved({});
    check(!writeAllHeld().offered() && written(manager.session()).isEmpty(), "a saved design has no copy");
  }
  check(dir.entryList(QDir::Files | QDir::Hidden).isEmpty(), "the held design's session is removed at its end");
  {
    // A copy that fails leaves the older one, and none is offered.
    const QString id = QUuid::createUuid().toString(QUuid::WithoutBraces);
    bool fails = false;
    const AutosaveWriter failing = [&](const QString& path, const QByteArray& bytes, QString& why) {
      if (fails) {
        why = QStringLiteral("injected write failure");
        return false;
      }
      return write(path, bytes, why);
    };
    const auto files = RecoveryFiles::make(folder.path(), id, failing);
    const auto hold = [&](quint64 revision, const QByteArray& bytes) {
      files->hold({revision, -1, QStringLiteral("Failing"), about, [bytes] { return bytes; }});
    };
    hold(1, first);
    check(files->writeHeld() == RecoveryFiles::Copy::Written, "the first copy is written");
    fails = true;
    hold(2, second);
    check(files->writeHeld() == RecoveryFiles::Copy::Failed && written(id) == first,
          "a copy that fails leaves the older one");
    check(!writeAllHeld().offered(), "a design without its copy: none is offered");
    fails = false;
    // The order of the states taken decides, not that of the writes.
    const quint64 older = files->ticket();
    const quint64 newer = files->ticket();
    check(files->publish(newer, 4, QStringLiteral("Failing"), second, about, error) &&
              files->publish(older, 3, QStringLiteral("Failing"), first, about, error) && written(id) == second,
          "an older state never replaces a newer one");
    check(files->writeHeld() == RecoveryFiles::Copy::Stands && files->current() && written(id) == second,
          "the state held before a newer copy is not written over it");
    const quint64 late = files->ticket();
    files->remove();
    check(!files->publish(late, 5, QStringLiteral("Failing"), first, about, error) && written(id).isEmpty(),
          "a state of files removed since is not written");
    files->unlock();
  }
  check(dir.entryList(QDir::Files | QDir::Hidden).isEmpty(), "nothing is left of the failing design");
  if (hadDirectory) qputenv("MITCAD_AUTOSAVE_DIR", oldDirectory);
  else qunsetenv("MITCAD_AUTOSAVE_DIR");
  return failures;
}
MITCAD_UNIT_TEST(autosaveTests);
