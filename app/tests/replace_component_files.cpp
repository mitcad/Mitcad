// SPDX-License-Identifier: MIT
// Replace Component with a STEP, IGES or circuit board file (mitcad#4113)
// without the model: Browse…'s filters (one for every file it takes, then
// one each for designs, STEP files, IGES files and boards, in both cases),
// and the dialog with a model of the test's own: a design file keeps
// Linked to the file as the user sets it; a STEP file shows it off and
// disabled with a tooltip saying why, asks how its assembly comes in once
// and sends a copy with that choice; a board shows it on and disabled and
// sends a link; a design chosen again has the user's choice back.
#include "UnitTests.hpp"
#include "browser/ReplaceComponentDialog.hpp"

#include <cstdio>
#include <optional>

#include <QCheckBox>
#include <QJsonArray>
#include <QJsonObject>
#include <QPushButton>
#include <QString>
#include <QStringList>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "replace_component_files.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool hasAll(const QString& filter, const QStringList& patterns) {
  for (const QString& pattern : patterns) {
    if (!filter.contains(pattern)) {
      return false;
    }
  }
  return true;
}

void filterTests() {
  const QStringList filters = mitcad::ReplaceComponentDialog::fileFilter().split(QStringLiteral(";;"));
  CHECK(filters.size() == 5);
  if (filters.size() != 5) {
    return;
  }
  const QStringList designs{QStringLiteral("*.mitcad"), QStringLiteral("*.MITCAD")};
  const QStringList step{QStringLiteral("*.step"), QStringLiteral("*.STEP"), QStringLiteral("*.stp"),
                         QStringLiteral("*.STP")};
  const QStringList iges{QStringLiteral("*.iges"), QStringLiteral("*.IGES"), QStringLiteral("*.igs"),
                         QStringLiteral("*.IGS")};
  const QStringList boards{QStringLiteral("*.kicad_pcb"), QStringLiteral("*.KICAD_PCB")};
  // The first takes them all.
  CHECK(hasAll(filters[0], designs + step + iges + boards));
  CHECK(hasAll(filters[1], designs) && !filters[1].contains(QStringLiteral("*.step")));
  CHECK(hasAll(filters[2], step) && !filters[2].contains(QStringLiteral("*.iges")));
  CHECK(hasAll(filters[3], iges) && !filters[3].contains(QStringLiteral("*.kicad_pcb")));
  CHECK(hasAll(filters[4], boards) && !filters[4].contains(QStringLiteral("*.mitcad")));
}

void dialogTests() {
  QVector<QJsonObject> sent;
  const mitcad::ReplaceComponentDialog::Run run = [&sent](const QJsonObject& command, QJsonObject* result) {
    sent.append(command);
    const QString name = command.value(QStringLiteral("cmd")).toString();
    if (result != nullptr && name == QStringLiteral("begin_command")) {
      *result = QJsonObject{{QStringLiteral("token"), QStringLiteral("checkpoint")}};
    } else if (result != nullptr && name == QStringLiteral("replace_component")) {
      *result = QJsonObject{{QStringLiteral("name"), QStringLiteral("Switchover")},
                            {QStringLiteral("occurrences"), QJsonArray{QStringLiteral("O1")}},
                            {QStringLiteral("references"), QJsonArray()},
                            {QStringLiteral("unmatched"), 0}};
    }
    return true;
  };
  const auto lastReplace = [&sent] {
    for (auto it = sent.crbegin(); it != sent.crend(); ++it) {
      if (it->value(QStringLiteral("cmd")).toString() == QStringLiteral("replace_component")) {
        return *it;
      }
    }
    return QJsonObject();
  };
  QString next;
  int asked = 0;
  mitcad::ReplaceComponentSetup setup;
  setup.occurrence = QStringLiteral("O1");
  setup.occurrenceName = QStringLiteral("Switchover:1");
  setup.component = QStringLiteral("Switchover");
  setup.base = QStringLiteral("/designs");
  setup.chooseFile = [&next] { return next; };
  setup.chooseStructure = [&asked](const QString&) -> std::optional<QString> {
    ++asked;
    return QStringLiteral("base");
  };
  mitcad::ReplaceComponentDialog dialog(run, [] { return QString(); }, setup);
  auto* browse = dialog.findChild<QPushButton*>(QStringLiteral("replaceComponentBrowse"));
  auto* link = dialog.findChild<QCheckBox*>(QStringLiteral("replaceComponentLink"));
  CHECK(browse != nullptr && link != nullptr);
  if (browse == nullptr || link == nullptr) {
    return;
  }
  // A design file: linked as the user sets it; cleared here.
  next = QStringLiteral("/designs/Bracket_v2.mitcad");
  browse->click();
  CHECK(link->isEnabled() && link->isChecked());
  CHECK(lastReplace().value(QStringLiteral("link")).toBool(false));
  link->click();
  CHECK(!link->isChecked());
  CHECK(!lastReplace().value(QStringLiteral("link")).toBool(true));
  CHECK(asked == 0);

  // A STEP file: a copy, Linked to the file off and disabled, saying why;
  // its assembly asked about once.
  next = QStringLiteral("/designs/HD-45FMMT.STEP");
  browse->click();
  CHECK(!link->isEnabled());
  CHECK(!link->isChecked());
  CHECK(link->toolTip().contains(QStringLiteral("copy")));
  CHECK(asked == 1);
  const QJsonObject step = lastReplace();
  CHECK(step.value(QStringLiteral("path")).toString() == next);
  CHECK(!step.value(QStringLiteral("link")).toBool(true));
  CHECK(step.value(QStringLiteral("structure")).toString() == QStringLiteral("base"));
  CHECK(dialog.command() == step);
  browse->click();
  CHECK(asked == 1);

  // A board: linked, the box on and disabled.
  next = QStringLiteral("/designs/switchover.kicad_pcb");
  browse->click();
  CHECK(!link->isEnabled());
  CHECK(link->isChecked());
  CHECK(link->toolTip().contains(QStringLiteral("linked")));
  const QJsonObject board = lastReplace();
  CHECK(board.value(QStringLiteral("path")).toString() == next);
  CHECK(board.value(QStringLiteral("link")).toBool(false));
  CHECK(!board.contains(QStringLiteral("structure")));
  CHECK(asked == 1);

  // A design again: the user's choice back.
  next = QStringLiteral("/designs/Bracket_v3.mitcad");
  browse->click();
  CHECK(link->isEnabled());
  CHECK(!link->isChecked());
  CHECK(!lastReplace().value(QStringLiteral("link")).toBool(true));
  dialog.reject();
}

} // namespace

int replaceComponentFilesTests() {
  filterTests();
  dialogTests();
  return failures;
}
MITCAD_UNIT_TEST(replaceComponentFilesTests);
