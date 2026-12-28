// SPDX-License-Identifier: MIT
// Export on Save (mitcad#7241): what this computer keeps for a design
// (files/ExportOnSave: the folder chosen here, the files written last, a
// file the user lets be replaced, what Save As forgets), where a chosen
// folder is kept (inside the design's folder or project in the design, any
// other and every one of a MitCad Cloud working copy on this computer), the
// words for what became of a save's files, and the window
// (files/ExportOnSaveDialog): nothing ticked at first, a format ticked with
// the export dialog's options, OK off without a folder. On Qt's offscreen
// platform.
#include "UnitTests.hpp"
#include "files/ExportOnSave.hpp"
#include "files/ExportOnSaveDialog.hpp"
#include "files/ExportOnSaveText.hpp"

#include <cstdio>
#include <optional>

#include <QCheckBox>
#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonObject>
#include <QPushButton>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>

namespace {

namespace on_save = mitcad::export_on_save;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "export_on_save.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QString text(const char* words) { return QString::fromUtf8(words); }

bool touch(const QString& path) {
  QFile file(path);
  return file.open(QIODevice::WriteOnly) && file.write("x") == 1;
}

QJsonObject fileOf(const char* format, const char* status, const QString& path, const char* why = "",
                   const char* detail = "") {
  QJsonObject file{{text("format"), text(format)}, {text("status"), text(status)}, {text("path"), path}};
  if (*why != '\0') {
    file.insert(text("why"), text(why));
    file.insert(text("detail"), text(detail));
  }
  if (text(status) == text("written")) {
    file.insert(text("sha256"), text("abc"));
    file.insert(text("signature"), text("made of this"));
  }
  return file;
}

QJsonObject answerOf(const QJsonArray& files, bool rolledBack = false) {
  return {{text("files"), files}, {text("rolled_back"), rolledBack}};
}

QJsonObject folderIn(const char* where) { return {{text("in"), text(where)}}; }

QJsonObject folderIn(const char* where, const char* path) {
  return {{text("in"), text(where)}, {text("path"), text(path)}};
}

void recordTests() {
  QTemporaryDir temporary;
  CHECK(temporary.isValid());
  const QDir dir(temporary.path());
  QSettings settings(dir.filePath(text("settings.ini")), QSettings::IniFormat);
  const QString design = dir.filePath(text("Bracket.mitcad"));
  const QString copy = dir.filePath(text("Copy.mitcad"));
  CHECK(touch(design) && touch(copy));

  // Nothing is known of a design at first, nor of one without a file.
  CHECK(on_save::chosenFolder(settings, design).isEmpty());
  CHECK(on_save::writtenFiles(settings, design).isEmpty());
  CHECK(on_save::lastFolder(settings).isEmpty());

  // The folder chosen here is this design's, and offered to others.
  on_save::setChosenFolder(settings, design, dir.path());
  CHECK(on_save::chosenFolder(settings, design) == dir.path());
  CHECK(on_save::chosenFolder(settings, copy).isEmpty());
  CHECK(on_save::lastFolder(settings) == dir.path());

  // The files written are the last ones; those that were not are not.
  const QString stl = dir.filePath(text("Bracket.stl"));
  const QString step = dir.filePath(text("Bracket.step"));
  on_save::noteWritten(settings, design,
                       answerOf({fileOf("stl", "written", stl), fileOf("step", "failed", step, "disk_full")}));
  const QJsonObject written = on_save::writtenFiles(settings, design);
  CHECK(written.keys() == QStringList{text("stl")});
  const QJsonObject known = written.value(text("stl")).toObject();
  CHECK(known.value(text("path")).toString() == stl);
  CHECK(known.value(text("sha256")).toString() == text("abc"));
  CHECK(known.value(text("signature")).toString() == text("made of this"));
  CHECK(!known.value(text("replace")).toBool());

  // Replace holds for the file it was asked of, over later saves.
  on_save::allowReplacing(settings, design,
                          answerOf({fileOf("step", "foreign", step), fileOf("stl", "written", stl)}));
  const auto replaces = [&settings, &design](const char* format) {
    return on_save::writtenFiles(settings, design).value(text(format)).toObject().value(text("replace")).toBool();
  };
  CHECK(replaces("step") && !replaces("stl"));
  on_save::noteWritten(settings, design, answerOf({fileOf("step", "written", step)}));
  CHECK(replaces("step"));
  // Not for one in another folder.
  on_save::noteWritten(settings, design,
                       answerOf({fileOf("step", "written", dir.filePath(text("other/Bracket.step")))}));
  CHECK(!replaces("step"));

  // Save As over a design: what was known at its name is not the copy's,
  // and the folder is asked again, the last one offered.
  on_save::noteWritten(settings, copy, answerOf({fileOf("stl", "written", stl)}));
  on_save::setChosenFolder(settings, copy, dir.path());
  on_save::forget(settings, copy);
  CHECK(on_save::writtenFiles(settings, copy).isEmpty());
  CHECK(on_save::chosenFolder(settings, copy).isEmpty());
  CHECK(!on_save::writtenFiles(settings, design).isEmpty());
  CHECK(on_save::lastFolder(settings) == dir.path());
}

void placeTests() {
  QTemporaryDir temporary;
  CHECK(temporary.isValid());
  const QDir dir(temporary.path());
  CHECK(dir.mkpath(text("project/designs/exports/v2")) && dir.mkpath(text("project/shop")) &&
        dir.mkpath(text("elsewhere")) && dir.mkpath(text("project/.git/hooks")));
  const QString project = dir.filePath(text("project"));
  const QString design = dir.filePath(text("project/designs/Bracket.mitcad"));
  CHECK(touch(design));
  const auto place = [&](const char* folder, bool workingCopy = false) {
    return on_save::placeOf(dir.filePath(text(folder)), design, project, workingCopy);
  };
  CHECK(place("project/designs") == (on_save::FolderPlace{folderIn("beside"), QString()}));
  CHECK(place("project/designs/exports/v2") ==
        (on_save::FolderPlace{folderIn("design", "exports/v2"), QString()}));
  CHECK(place("project/designs/../shop") == (on_save::FolderPlace{folderIn("project", "shop"), QString()}));
  CHECK(place("project") == (on_save::FolderPlace{folderIn("project", ""), QString()}));
  // Outside, and where a project keeps its own data: on this computer.
  CHECK(place("elsewhere") ==
        (on_save::FolderPlace{folderIn("computer"), QDir::cleanPath(dir.filePath(text("elsewhere")))}));
  CHECK(place("project/.git/hooks").folder == folderIn("computer"));
  // A working copy's folder is none the user sees; a design without a file
  // has none yet.
  CHECK(place("project/designs", true).folder == folderIn("computer"));
  CHECK(on_save::placeOf(dir.filePath(text("elsewhere")), QString(), QString(), false).folder ==
        folderIn("computer"));

  CHECK(on_save::folderText({folderIn("beside"), QString()}) == text("Beside the design"));
  CHECK(on_save::folderText({folderIn("computer"), QString()}) == text("Not chosen on this computer"));
  // The folder chosen here holds whatever the design says.
  CHECK(on_save::folderText({folderIn("design", "exports"), project}) == QDir::toNativeSeparators(project));
  CHECK(on_save::needsFolder({folderIn("computer"), QString()}, false));
  CHECK(on_save::needsFolder({folderIn("beside"), QString()}, true));
  CHECK(!on_save::needsFolder({folderIn("beside"), QString()}, false));
  CHECK(!on_save::needsFolder({folderIn("computer"), project}, true));
}

void wordsTests() {
  const QString design = text("/designs/Bracket.v2.mitcad");
  const QString step = text("/designs/Bracket.v2.step");
  const QString stl = text("/designs/Bracket.v2.stl");
  CHECK(on_save::rowText({}) == text("Export on Save: Off"));
  CHECK(on_save::rowText({text("step"), text("3mf")}) == text("Export on Save: STEP, 3MF"));

  // Nothing to say of a save that changed nothing or was stopped.
  CHECK(on_save::outcomeOf(answerOf({fileOf("step", "unchanged", step), fileOf("stl", "stopped", stl)}), design)
            .text.isEmpty());
  on_save::Outcome outcome =
      on_save::outcomeOf(answerOf({fileOf("step", "written", step), fileOf("stl", "written", stl)}), design);
  CHECK(!outcome.problem() && outcome.text == text("Exported Bracket.v2.step, Bracket.v2.stl."));
  outcome = on_save::outcomeOf(answerOf({fileOf("step", "written", step)}, true), design);
  CHECK(!outcome.problem() && outcome.text.contains(text("The timeline is rolled back")));

  // One reason is said once; the details have each file with its path.
  outcome = on_save::outcomeOf(answerOf({fileOf("step", "failed", step, "folder_missing", "No such file"),
                                         fileOf("stl", "failed", stl, "folder_missing", "No such file")}),
                               design);
  CHECK(outcome.problem() && !outcome.folderWanted);
  CHECK(outcome.text == text("Could not export Bracket.v2.step, Bracket.v2.stl: its folder is not there."));
  CHECK(outcome.details.contains(QDir::toNativeSeparators(step)));
  CHECK(outcome.details.contains(text("The system says: No such file")));
  outcome = on_save::outcomeOf(answerOf({fileOf("step", "failed", step, "in_use"),
                                         fileOf("stl", "failed", stl, "disk_full"),
                                         fileOf("3mf", "written", text("/designs/Bracket.v2.3mf"))}),
                               design);
  CHECK(outcome.text ==
        text("Could not export Bracket.v2.step, Bracket.v2.stl. Exported Bracket.v2.3mf."));
  CHECK(outcome.details.contains(text("another program has the file open")) &&
        outcome.details.contains(text("the disk is full")));
  outcome = on_save::outcomeOf(on_save::folderNotChosen({text("stl")}), design);
  CHECK(outcome.folderWanted && outcome.failed == QStringList{text("Bracket.v2.stl")});
  outcome = on_save::outcomeOf(answerOf({fileOf("stl", "foreign", stl)}), design);
  CHECK(outcome.problem() && outcome.foreign.size() == 1 && outcome.text.contains(text("Replace it")));
}

void dialogTests() {
  QTemporaryDir temporary;
  CHECK(temporary.isValid());
  const QDir dir(temporary.path());
  CHECK(dir.mkpath(text("designs/exports")) && dir.mkpath(text("elsewhere")));
  const QString design = dir.filePath(text("designs/Bracket.mitcad"));
  CHECK(touch(design));
  const QJsonObject remembered{{text("refinement"), text("high")}, {text("ascii"), true}};
  QString picked;
  mitcad::ExportOnSaveSetup setup;
  setup.design = design;
  setup.place = {folderIn("beside"), QString()};
  setup.startOptions = [&remembered](const QString& format) {
    return format == text("stl") ? remembered : QJsonObject();
  };
  setup.askOptions = [](QWidget*, const QString& format, const QJsonObject& options) -> std::optional<QJsonObject> {
    if (format != text("stl")) {
      return std::nullopt; // cancelled
    }
    QJsonObject chosen = options;
    chosen.insert(text("refinement"), text("low"));
    return chosen;
  };
  setup.askFolder = [&picked](QWidget*, const QString&) { return picked; };
  {
    mitcad::ExportOnSaveDialog dialog(setup);
    CHECK(dialog.formats().isEmpty());
    CHECK(dialog.folderShown() == text("Beside the design") && dialog.okButton()->isEnabled());
    CHECK(!dialog.optionsButton(text("stl"))->isEnabled());
    // Ticked: the options the export dialog had last, then its own.
    dialog.formatBox(text("stl"))->setChecked(true);
    CHECK(dialog.formats() == (QJsonObject{{text("stl"), remembered}}));
    dialog.optionsButton(text("stl"))->click();
    CHECK(dialog.formats().value(text("stl")).toObject().value(text("refinement")).toString() == text("low"));
    dialog.formatBox(text("step"))->setChecked(true);
    dialog.optionsButton(text("step"))->click();
    CHECK(dialog.formats().keys() == (QStringList{text("step"), text("stl")}));
    // Unticked and ticked again, it has the options chosen here.
    dialog.formatBox(text("stl"))->setChecked(false);
    CHECK(!dialog.formats().contains(text("stl")));

    picked = dir.filePath(text("designs/exports"));
    dialog.folderButton()->click();
    CHECK(dialog.place().folder == folderIn("design", "exports") && dialog.place().chosen.isEmpty());
    picked = dir.filePath(text("elsewhere"));
    dialog.folderButton()->click();
    CHECK(dialog.place().folder == folderIn("computer"));
    CHECK(dialog.place().chosen == QDir::cleanPath(picked));
    CHECK(dialog.hint().contains(text("this computer only")));
    picked.clear(); // cancelled
    dialog.folderButton()->click();
    CHECK(!dialog.place().chosen.isEmpty());
    dialog.besideButton()->click();
    CHECK(dialog.place() == (on_save::FolderPlace{folderIn("beside"), QString()}));
  }
  // A design from another computer whose folder is not chosen here: asked,
  // with nothing written until then.
  setup.place = {folderIn("computer"), QString()};
  setup.formats = QJsonObject{{text("stl"), remembered}};
  {
    mitcad::ExportOnSaveDialog dialog(setup);
    CHECK(dialog.formatBox(text("stl"))->isChecked() && !dialog.okButton()->isEnabled());
    CHECK(dialog.hint().startsWith(text("Choose a folder")));
    dialog.formatBox(text("stl"))->setChecked(false);
    CHECK(dialog.okButton()->isEnabled()); // off needs none
  }
  // In a MitCad Cloud working copy: the folder used last is offered.
  setup.workingCopy = true;
  setup.place = {folderIn("beside"), QString()};
  {
    mitcad::ExportOnSaveDialog dialog(setup);
    CHECK(!dialog.okButton()->isEnabled() && dialog.besideButton()->isHidden());
  }
  setup.lastFolder = dir.filePath(text("elsewhere"));
  {
    mitcad::ExportOnSaveDialog dialog(setup);
    CHECK(dialog.okButton()->isEnabled());
    CHECK(dialog.place().chosen == QDir::cleanPath(setup.lastFolder));
  }
}

int exportOnSaveTests() {
  failures = 0;
  recordTests();
  placeTests();
  wordsTests();
  dialogTests();
  return failures;
}

MITCAD_UNIT_TEST(exportOnSaveTests);

} // namespace
