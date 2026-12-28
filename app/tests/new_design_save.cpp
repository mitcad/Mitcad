// SPDX-License-Identifier: MIT
// Save of a new design (mitcad#2183): the question's message box (its
// texts, buttons, default, Esc and the check box Remember my choice) with
// each answer.
#include "UnitTests.hpp"
#include "files/NewDesignSave.hpp"
#include "view/PreferencePages.hpp"

#include <cstdio>
#include <optional>

#include <QApplication>
#include <QCheckBox>
#include <QMessageBox>
#include <QPushButton>
#include <QTimer>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "new_design_save.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// What the test does with the box: press a button, or Esc.
enum class Press { Computer, Project, Cancel, Escape };

std::optional<NewDesignSaveAnswer> answerWith(Press press, bool remember) {
  bool seen = false;
  QTimer::singleShot(0, [&seen, press, remember] {
    auto* box = qobject_cast<QMessageBox*>(QApplication::activeModalWidget());
    CHECK(box != nullptr);
    if (box == nullptr) {
      return;
    }
    seen = true;
    CHECK(box->objectName() == QStringLiteral("newDesignSaveQuestion"));
#ifndef Q_OS_MACOS
    // QMessageBox ignores window titles on macOS.
    CHECK(box->windowTitle() == QStringLiteral("Save"));
#endif
    CHECK(box->icon() == QMessageBox::Question);
    CHECK(box->text() == QStringLiteral("Save Bracket on this computer or to a project?"));
    CHECK(!box->informativeText().isEmpty());
    QPushButton* computer = nullptr;
    QPushButton* project = nullptr;
    QAbstractButton* cancel = box->button(QMessageBox::Cancel);
    for (QAbstractButton* button : box->buttons()) {
      if (button->text() == QStringLiteral("Save on This &Computer…")) {
        computer = qobject_cast<QPushButton*>(button);
      } else if (button->text() == QStringLiteral("Save to &Project…")) {
        project = qobject_cast<QPushButton*>(button);
      }
    }
    CHECK(computer != nullptr && project != nullptr && cancel != nullptr);
    CHECK(box->buttons().size() == 3);
    CHECK(box->defaultButton() == project);
    CHECK(box->escapeButton() == cancel);
    QCheckBox* again = box->checkBox();
    CHECK(again != nullptr && again->text() == QStringLiteral("&Remember my choice"));
    CHECK(again != nullptr && !again->isChecked());
    // The tooltip names the page the preference is on (mitcad#6454).
    const PreferencePage* page = findPreferencePage(preferencePageOfRow(QStringLiteral("newDesignSave")));
    CHECK(page != nullptr);
    CHECK(again != nullptr && page != nullptr &&
          again->toolTip() == QStringLiteral("Save of a new design on the %1 page of Tools › Preferences asks again")
                                  .arg(QLatin1String(page->name)));
    if (again != nullptr) {
      again->setChecked(remember);
    }
    switch (press) {
    case Press::Computer:
      if (computer != nullptr) {
        computer->click();
      }
      break;
    case Press::Project:
      if (project != nullptr) {
        project->click();
      }
      break;
    case Press::Cancel:
      if (cancel != nullptr) {
        cancel->click();
      }
      break;
    case Press::Escape:
      box->reject();
      break;
    }
  });
  const std::optional<NewDesignSaveAnswer> answer = askNewDesignSave(nullptr, QStringLiteral("Bracket"));
  CHECK(seen);
  return answer;
}

void questionTests() {
  const std::optional<NewDesignSaveAnswer> computer = answerWith(Press::Computer, false);
  CHECK(computer && computer->choice == NewDesignSave::Computer && !computer->remember);
  const std::optional<NewDesignSaveAnswer> project = answerWith(Press::Project, false);
  CHECK(project && project->choice == NewDesignSave::Project && !project->remember);
  const std::optional<NewDesignSaveAnswer> remembered = answerWith(Press::Project, true);
  CHECK(remembered && remembered->choice == NewDesignSave::Project && remembered->remember);
  const std::optional<NewDesignSaveAnswer> rememberedComputer = answerWith(Press::Computer, true);
  CHECK(rememberedComputer && rememberedComputer->choice == NewDesignSave::Computer && rememberedComputer->remember);
  // Cancel and Esc save nothing, whatever the check box.
  CHECK(!answerWith(Press::Cancel, true).has_value());
  CHECK(!answerWith(Press::Escape, false).has_value());
}

} // namespace

int newDesignSaveTests() {
  failures = 0;
  questionTests();
  return failures;
}
MITCAD_UNIT_TEST(newDesignSaveTests);
