// SPDX-License-Identifier: MIT
// Auto Explode in the Explode panel (mitcad#6261, GitHub mitcad/Mitcad#1881)
// on a model of the test's own: no question without a view or for a view
// without steps; on a view with steps a question that names their number and
// the view, where Replace and Add after Existing send what they say and
// Cancel, Enter and Esc send nothing. The number of steps is said with the
// plural forms of the build's catalogues (mitcad#6384): the whole question in
// English, its text in every language.
#include "UnitTests.hpp"

#include <cstdio>
#include <memory>
#include <optional>

#include <QAbstractButton>
#include <QApplication>
#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QIODevice>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeyEvent>
#include <QMessageBox>
#include <QPushButton>
#include <QRegularExpression>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QTranslator>
#include <QTreeWidget>
#include <QVector>

#include "framework/Command.hpp"
#include "motion/ExplodeViewDialog.hpp"

namespace {

int failures = 0;

// The same for one step and for several.
const char* const kInformative =
    "Replace what is there, or add the new steps after it. Undo brings back what was replaced.";

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "explode_auto_question.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A design with at most one exploded view; `auto_explode` gives it three
// steps, in place of its own or after them, as the model does.
class ExplodeModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject& query) const override {
    if (query.value(QStringLiteral("query")).toString() != QStringLiteral("explode_views") || name.isEmpty()) {
      return QJsonArray();
    }
    QJsonArray list;
    for (const QString& step : steps) {
      list.append(QJsonObject{{QStringLiteral("name"), step}, {QStringLiteral("seconds"), 1.0}});
    }
    return QJsonArray{QJsonObject{{QStringLiteral("name"), name},
                                  {QStringLiteral("seconds"), static_cast<double>(steps.size())},
                                  {QStringLiteral("steps"), list}}};
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }

  bool run(const QJsonObject& command, QJsonObject* result) {
    commands.append(command);
    if (name.isEmpty()) {
      name = QStringLiteral("Explode1");
    }
    if (!command.value(QStringLiteral("append")).toBool()) {
      steps.clear();
    }
    steps << QStringLiteral("Base:1") << QStringLiteral("Pin:1") << QStringLiteral("Lid:1");
    if (result != nullptr) {
      *result = QJsonObject{{QStringLiteral("name"), name}, {QStringLiteral("steps"), static_cast<int>(steps.size())}};
    }
    return true;
  }

  QString name;
  QStringList steps;
  QVector<QJsonObject> commands;
};

ExplodeViewHost hostOf(ExplodeModel& model) {
  ExplodeViewHost host;
  host.model = &model;
  host.run = [&model](const QJsonObject& command, QJsonObject* result) { return model.run(command, result); };
  host.show = [](const QString&, std::optional<double>) {};
  host.editStep = [](const QString&, int) {};
  host.ready = [] { return true; };
  host.status = [](const QString&, bool) {};
  return host;
}

enum class Answer { Replace, AddAfter, Cancel, Enter, Escape };

// What the question showed; empty texts when there was none.
struct Asked {
  int times = 0;
  QString text;
  QString informative;
};

// Auto Explode clicked in the panel, its question (if any) answered.
Asked clickAuto(ExplodeViewDialog& panel, Answer answer) {
  Asked asked;
  auto* button = panel.findChild<QPushButton*>(QStringLiteral("explodeAuto"));
  CHECK(button != nullptr);
  if (button == nullptr) {
    return asked;
  }
  // Fires in the question's own event loop, until the question is there.
  QTimer answering;
  QObject::connect(&answering, &QTimer::timeout, &answering, [&asked, &answering, answer] {
    auto* box = qobject_cast<QMessageBox*>(QApplication::activeModalWidget());
    if (box == nullptr) {
      return;
    }
    answering.stop();
    ++asked.times;
    asked.text = box->text();
    asked.informative = box->informativeText();
    CHECK(box->icon() == QMessageBox::Question);
    auto* replace = box->findChild<QPushButton*>(QStringLiteral("explodeAutoReplace"));
    auto* add = box->findChild<QPushButton*>(QStringLiteral("explodeAutoAddAfter"));
    QAbstractButton* cancel = box->button(QMessageBox::Cancel);
    CHECK(box->buttons().size() == 3);
    CHECK(replace != nullptr && replace->text() == QStringLiteral("&Replace"));
    CHECK(add != nullptr && add->text() == QStringLiteral("&Add after Existing"));
    CHECK(cancel != nullptr);
    CHECK(box->defaultButton() == cancel);
    CHECK(box->escapeButton() == cancel);
    const auto press = [box](Qt::Key key) {
      QKeyEvent event(QEvent::KeyPress, key, Qt::NoModifier);
      QCoreApplication::sendEvent(box, &event);
    };
    switch (answer) {
    case Answer::Replace:
      if (replace != nullptr) {
        replace->click();
      }
      break;
    case Answer::AddAfter:
      if (add != nullptr) {
        add->click();
      }
      break;
    case Answer::Cancel:
      if (cancel != nullptr) {
        cancel->click();
      }
      break;
    case Answer::Enter:
      press(Qt::Key_Return);
      break;
    case Answer::Escape:
      press(Qt::Key_Escape);
      break;
    }
    // macOS animates the Escape button before closing the message box.
    // If the answer never closes it, fail and unblock the test.
    QTimer::singleShot(1000, box, [box] {
      CHECK(!box->isVisible());
      if (box->isVisible()) {
        box->reject();
      }
    });
  });
  answering.start(0);
  button->click();
  answering.stop();
  return asked;
}

int rowsOf(const ExplodeViewDialog& panel) {
  const auto* list = panel.findChild<QTreeWidget*>(QStringLiteral("explodeSteps"));
  return list != nullptr ? list->topLevelItemCount() : -1;
}

// No view yet, and a view without steps: it runs at once, as before.
void unaskedTests() {
  ExplodeModel model;
  ExplodeViewDialog panel(hostOf(model), QString(), nullptr);
  CHECK(clickAuto(panel, Answer::Cancel).times == 0);
  CHECK(model.commands.size() == 1);
  if (model.commands.size() == 1) {
    CHECK(!model.commands.first().contains(QStringLiteral("name")));
    CHECK(!model.commands.first().contains(QStringLiteral("append")));
  }
  CHECK(panel.view() == QStringLiteral("Explode1"));
  CHECK(rowsOf(panel) == 3);

  ExplodeModel empty;
  empty.name = QStringLiteral("Apart");
  ExplodeViewDialog emptyPanel(hostOf(empty), QString(), nullptr);
  CHECK(clickAuto(emptyPanel, Answer::Cancel).times == 0);
  CHECK(empty.commands.size() == 1);
  if (empty.commands.size() == 1) {
    CHECK(empty.commands.first().value(QStringLiteral("name")).toString() == QStringLiteral("Apart"));
    CHECK(!empty.commands.first().contains(QStringLiteral("append")));
  }
}

// The reported case: a view with seven steps made by hand.
void askedTests() {
  QStringList own;
  for (int i = 1; i <= 7; ++i) {
    own << QStringLiteral("Step %1").arg(i);
  }
  ExplodeModel model;
  model.name = QStringLiteral("Explode1");
  model.steps = own;
  ExplodeViewDialog panel(hostOf(model), QString(), nullptr);

  for (const Answer answer : {Answer::Cancel, Answer::Enter, Answer::Escape}) {
    const Asked asked = clickAuto(panel, answer);
    CHECK(asked.times == 1);
    CHECK(asked.text == QStringLiteral("Auto Explode replaces the 7 steps of Explode1."));
    CHECK(asked.informative == QString::fromLatin1(kInformative));
    CHECK(model.commands.isEmpty());
    CHECK(model.steps == own);
    CHECK(rowsOf(panel) == 7);
  }

  CHECK(clickAuto(panel, Answer::AddAfter).times == 1);
  CHECK(model.commands.size() == 1);
  if (model.commands.size() == 1) {
    const QJsonObject& sent = model.commands.first();
    CHECK(sent.value(QStringLiteral("cmd")).toString() == QStringLiteral("auto_explode"));
    CHECK(sent.value(QStringLiteral("name")).toString() == QStringLiteral("Explode1"));
    CHECK(sent.value(QStringLiteral("append")).toBool());
  }
  CHECK(model.steps.size() == 10 && model.steps.mid(0, 7) == own);
  CHECK(rowsOf(panel) == 10);

  CHECK(clickAuto(panel, Answer::Replace).text == QStringLiteral("Auto Explode replaces the 10 steps of Explode1."));
  CHECK(model.commands.size() == 2);
  if (model.commands.size() == 2) {
    CHECK(!model.commands.last().contains(QStringLiteral("append")));
  }
  CHECK(model.steps.size() == 3);
  CHECK(rowsOf(panel) == 3);
}

// One step, in the singular.
void singularTests() {
  ExplodeModel model;
  model.name = QStringLiteral("Explode1");
  model.steps = QStringList{QStringLiteral("Step 1")};
  ExplodeViewDialog panel(hostOf(model), QString(), nullptr);
  const Asked asked = clickAuto(panel, Answer::Cancel);
  CHECK(asked.text == QStringLiteral("Auto Explode replaces the one step of Explode1."));
  CHECK(asked.informative == QString::fromLatin1(kInformative));
  CHECK(model.commands.isEmpty());
}

#if defined(MITCAD_TEST_TRANSLATIONS_DIR) && defined(MITCAD_TEST_LANGUAGES_LIST)
// The languages of languages.txt but English (askedTests, singularTests).
// Not the catalogues in the build's folder: an earlier build may have left
// one there of a language this tree does not have.
QStringList languageCodes() {
  QStringList codes;
  QFile file(QStringLiteral(MITCAD_TEST_LANGUAGES_LIST));
  if (!file.open(QIODevice::ReadOnly)) {
    return codes;
  }
  const QStringList lines = QString::fromUtf8(file.readAll()).split(QLatin1Char('\n'));
  for (const QString& line : lines) {
    const QString code = line.section(QLatin1Char('#'), 0, 0).simplified().section(QLatin1Char(' '), 0, 0);
    if (!code.isEmpty() && code != QStringLiteral("en")) {
      codes << code;
    }
  }
  return codes;
}

// The question's text in every language of the list: its own words, with the
// view and the number (one and two may be said in words) and no plural ending
// in brackets. The numbers cover the forms of every language's rule.
void languageTests() {
  const char* const source = "Auto Explode replaces the %n step(s) of %1.";
  const QString view = QStringLiteral("Explode");
  const QRegularExpression bracketed(QStringLiteral("\\p{L}\\(\\p{L}+\\)"));
  const QDir folder(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR));
  const QStringList codes = languageCodes();
  CHECK(!codes.isEmpty());
  for (const QString& code : codes) {
    const int before = failures;
    QTranslator language;
    CHECK(language.load(folder.filePath(QStringLiteral("mitcad_%1.qm").arg(code))));
    CHECK(QCoreApplication::installTranslator(&language));
    for (const int steps : {1, 2, 3, 5, 7, 11, 20, 21, 22}) {
      const QString text = ExplodeViewDialog::tr(source, nullptr, steps).arg(view);
      CHECK(!text.startsWith(QStringLiteral("Auto Explode")));
      CHECK(text.contains(view));
      CHECK(steps <= 2 || text.contains(QString::number(steps)));
      CHECK(!text.contains(QLatin1Char('%')));
      CHECK(!text.contains(bracketed));
    }
    CHECK(ExplodeViewDialog::tr(kInformative) != QString::fromLatin1(kInformative));
    QCoreApplication::removeTranslator(&language);
    if (failures != before) {
      std::fprintf(stderr, "explode_auto_question.cpp: in the language %s\n", qPrintable(code));
    }
  }
}
#endif

} // namespace

int explodeAutoQuestionTests() {
  failures = 0;
#if defined(MITCAD_TEST_TRANSLATIONS_DIR) && defined(MITCAD_TEST_LANGUAGES_LIST)
  languageTests();
#endif
#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  // English's plural forms, which the app installs in every language.
  QTranslator english;
  CHECK(english.load(QDir(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR)).filePath(QStringLiteral("mitcad_en.qm"))));
  CHECK(QCoreApplication::installTranslator(&english));
#endif
  unaskedTests();
  askedTests();
  singularTests();
#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  QCoreApplication::removeTranslator(&english);
#endif
  return failures;
}
MITCAD_UNIT_TEST(explodeAutoQuestionTests);
