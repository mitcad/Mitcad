// SPDX-License-Identifier: MIT
// Names that said something else (mitcad#4876): the turning operations are
// lathe turning, not rotating, in Estonian, Irish, Latvian, Lithuanian,
// Maltese, Dutch, Slovenian, Swedish and Vietnamese, in the command and in the model's
// name of the operation alike; the Render workspace's Pick Up, Save Shot
// and Look Through and its shots are no gunshots, no "open" and no "look
// through the window"; the web of a solid or a cell grid is not the World
// Wide Web; the machine elements and Build's end cap plates have names of
// the language, not English words.
#include "TranslationCatalogues.hpp"
#include "UnitTests.hpp"

#include <QRegularExpression>
#include <QString>
#include <QTranslator>

namespace {

mitcad::tests::CatalogueChecks checks("translation_names.cpp");

// A language and the word its turning names are made of (the lathe's
// turning, lower case; Irish lenites it after garbh-).
struct Turning {
  const char* code;
  const char* word;
};

const Turning kTurning[] = {
    {"et", "treimine"},  {"ga", "eileadh"},  {"lv", "virpošana"}, {"lt", "tekinimas"},
    {"mt", "tornitura"}, {"nl", "draaien"},  {"sl", "struženje"}, {"sv", "svarvning"},
    {"vi", "tiện"},
};

const char* const kTurningNames[] = {"Turn Facing", "Turn Roughing", "Turn Finishing"};
const char* const kOtherTurningNames[] = {"Grooving", "Parting Off", "Threading"};

// A language of the Render workspace's names and the words they had: a
// gunshot, machine guns, an injection, "open", "get lost", "look inside",
// "through the window" or the English word (lower case).
struct Wrong {
  const char* code;
  const char* words[3];
};

const Wrong kRenderWrong[] = {
    {"tr", {"atış", "shot", "içeri"}},     {"sl", {"poberi se", "shot", "strel"}},
    {"lv", {"šāvien", "shot", "pick"}},    {"da", {"skud", "afhentning", "shot"}},
    {"sv", {"skott", "shot", "plocka"}},   {"mt", {"injezzjoni", "sparatura", "shot"}},
    {"lt", {"šūvi", "langą", "shot"}},     {"et", {"kuulipild", "lask", "shot"}},
    {"sk", {"výstrel", "vyzdvihn", "shot"}}, {"ga", {"lámhaigh", "pioc suas", "shot"}},
    {"nl", {"schot", "ophalen", "shot"}},     {"vi", {"bắn", "cảnh quay", "shot"}},
};

struct Text {
  const char* context;
  const char* source;
};

const Text kRenderNames[] = {
    {"mitcad::RenderWorkspace", "Pick Up"},
    {"mitcad::RenderWorkspace", "Save Shot"},
    {"mitcad::RenderWorkspace", "Look Through"},
    {"mitcad::RenderWorkspace", "Shot"},
    {"mitcad::RenderWorkspace", "Shots"},
    {"mitcad::RenderWorkspace", "Shots to Render"},
    {"mitcad::RenderWorkspace", "Render All Shots"},
    {"mitcad::RenderWorkspace", "Update Shot to View"},
    {"mitcad::RenderWorkspace", "Rename Shot"},
    {"mitcad::RenderImagePanel", "Shot: %1"},
    {"mitcad::RenderImagePanel", "That shot is gone."},
    {"ModelMessage", "Add Shot %1"},
    {"ModelMessage", "Delete Shot %1"},
};

// The web in each language that had the World Wide Web's word.
const Text kWebWrong[] = {{"lt", "žiniatinkl"}, {"et", "veeb"}, {"sl", "splet"}, {"vi", "mạng"}};

// Machine elements and Build's plates: no English word left in the name.
const char* const kMachineCodes[] = {"et", "ga", "lt", "nl", "sk", "sl", "sv", "tr", "vi"};
const char* const kMachineNames[] = {"Gear", "Gear Pair", "Belt Drive", "Pulley", "Shaft Spline", "End Cap Plates"};

void turningTests() {
  for (const Turning& language : kTurning) {
    const QString code = QString::fromLatin1(language.code);
    const QTranslator* translator = CATALOGUE(code);
    if (translator == nullptr) {
      continue;
    }
    const QString word = QString::fromUtf8(language.word);
    for (const char* name : kTurningNames) {
      const QString command = translator->translate("mitcad::MainWindow", name);
      CHECK(command.toLower().contains(word),
            QStringLiteral("%1: %2 is turning on a lathe (%3), not \"%4\"").arg(code, QString::fromLatin1(name), word,
                                                                               command));
      CHECK(translator->translate("ModelMessage", name) == command,
            QStringLiteral("%1: the model names %2 as the command does (\"%3\")")
                .arg(code, QString::fromLatin1(name), command));
    }
    for (const char* name : kOtherTurningNames) {
      const QString command = translator->translate("mitcad::MainWindow", name);
      CHECK(!command.isEmpty() && command != QString::fromLatin1(name),
            QStringLiteral("%1: %2 is translated, not \"%3\"").arg(code, QString::fromLatin1(name), command));
    }
  }
}

void renderTests() {
  for (const Wrong& language : kRenderWrong) {
    const QString code = QString::fromLatin1(language.code);
    const QTranslator* translator = CATALOGUE(code);
    if (translator == nullptr) {
      continue;
    }
    for (const Text& text : kRenderNames) {
      const QString name = translator->translate(text.context, text.source);
      CHECK(!name.isEmpty(), QStringLiteral("%1: %2 is translated").arg(code, QString::fromLatin1(text.source)));
      for (const char* wrong : language.words) {
        CHECK(!name.toLower().contains(QString::fromUtf8(wrong)),
              QStringLiteral("%1: %2 says what it does, not \"%3\"").arg(code, QString::fromLatin1(text.source), name));
      }
    }
  }
}

void webTests() {
  for (const Text& language : kWebWrong) {
    const QString code = QString::fromLatin1(language.context);
    const QTranslator* translator = CATALOGUE(code);
    if (translator == nullptr) {
      continue;
    }
    const QString web = translator->translate("QObject", "Web");
    CHECK(!web.isEmpty() && !web.toLower().contains(QString::fromUtf8(language.source)),
          QStringLiteral("%1: the solid's Web is a wall, not \"%2\"").arg(code, web));
    CHECK(translator->translate("QObject", "Web", "Cell Grid: the wall between neighboring cells") == web,
          QStringLiteral("%1: the Cell Grid's web is the same wall").arg(code));
    CHECK(translator->translate("WhereUsedField", "Web") == web,
          QStringLiteral("%1: the Where Used field Web is the same wall").arg(code));
  }
}

void machineTests() {
  static const QRegularExpression englishWord(
      QStringLiteral("\\b(Gear|Pair|Belt|Drive|Pulley|Shaft|Spline|End|Cap|Plates)\\b"));
  for (const char* language : kMachineCodes) {
    const QString code = QString::fromLatin1(language);
    const QTranslator* translator = CATALOGUE(code);
    if (translator == nullptr) {
      continue;
    }
    for (const char* source : kMachineNames) {
      const QString name = translator->translate("QObject", source);
      CHECK(!name.isEmpty() && !name.contains(englishWord),
            QStringLiteral("%1: %2 is named in the language, not \"%3\"").arg(code, QString::fromLatin1(source), name));
    }
  }
}

} // namespace

int translationNamesTests() {
  return checks.run([] {
    turningTests();
    renderTests();
    webTests();
    machineTests();
  });
}

MITCAD_UNIT_TEST(translationNamesTests);
