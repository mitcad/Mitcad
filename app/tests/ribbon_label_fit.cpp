// SPDX-License-Identifier: MIT
// Every label under a toolbar icon is whole in every language where its
// English label is whole (mitcad#4800, mitcad#4842): each short label of
// the table (RibbonLabels.cpp, among them Sketch's Finish, Drawing's
// Finish and Sheet Parts' Bead of mitcad#4598), and each button of the
// default layout (app/resources/layout/default.json), whose label is its
// command's short label or else its name, and the Render workspace's own
// buttons. A label is measured as the toolbar shows it (shownButtonLabel
// in Ribbon.cpp): in the labels' font, 0.85 of the 9 pt interface font at
// the default Icon and Text sizes, elided past two and a half icons of the
// Floating layout's 30 px, the narrower of the two layouts (the Docked
// layout's icons are 32 px). The sheet-metal Bead and the Rib have names of
// their own in every language.
#include "UnitTests.hpp"
#include "framework/CommandLayout.hpp"
#include "framework/RibbonLabels.hpp"

#include <cstddef>
#include <cstdio>
#include <vector>

#include <QApplication>
#include <QByteArray>
#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFont>
#include <QFontMetrics>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QTranslator>

namespace {

#ifdef MITCAD_TEST_TRANSLATIONS_DIR

int failures = 0;

void check(bool condition, const QString& what) {
  if (!condition) {
    std::fprintf(stderr, "ribbon_label_fit.cpp: %s\n", what.toUtf8().constData());
    ++failures;
  }
}

// The Floating layout's icon at Icon size 100 % (kMacIconSize in
// Ribbon.cpp).
constexpr int kFloatingIconPixels = 30;

// A text of a catalogue: its context and its English source.
struct Text {
  const char* context;
  const char* source;
};

// The label of a default button whose command has no short label in the
// table: its own (CommandDef::shortLabel, set where the command is
// defined) or else its name, as its definition looks it up.
struct ButtonText {
  const char* command;
  Text text;
};

const ButtonText kButtonTexts[] = {
    // Own short labels.
    {"sketch.create", {"RibbonLabel", "Sketch"}},
    {"solid.appearances", {"RibbonLabel", "Appearances"}},
    {"solid.press_pull", {"RibbonLabel", "Press Pull"}},
    {"solid.new_component", {"RibbonLabel", "Component"}},
    {"inspect.section", {"RibbonLabel", "Section"}},
    {"build.fasteners", {"RibbonLabel", "Fasteners"}},
    {"build.joint", {"RibbonLabel", "Wood Joint"}},
    {"make.print3d", {"RibbonLabel", "Send to Slicer"}},
    {"make.cam_setup", {"RibbonLabel", "New Setup"}},
    {"make.cam_roughing_3d", {"RibbonLabel", "3D Roughing"}},
    {"make.cam_turn_rough", {"RibbonLabel", "Turn Roughing"}},
    {"sketch.auto_constrain", {"RibbonLabel", "Auto Constrain"}},
    {"surface.offset_curve", {"RibbonLabel", "Offset Curve"}},
    {"sheet.finger_joint", {"RibbonLabel", "Finger Joint"}},
    // Names.
    {"solid.extrude", {"QObject", "Extrude"}},
    {"solid.hole", {"QObject", "Hole"}},
    {"solid.shell", {"QObject", "Shell"}},
    {"solid.knurl", {"QObject", "Knurl"}},
    {"solid.material", {"QObject", "Material"}},
    {"surface.trim", {"QObject", "Trim"}},
    {"surface.thicken", {"QObject", "Thicken"}},
    {"sheet.face", {"QObject", "Face"}},
    {"sheet.flange", {"QObject", "Flange"}},
    {"sheet.bend", {"QObject", "Bend"}},
    {"sheet.unfold", {"QObject", "Unfold"}},
    {"assemble.constraint_one", {"QObject", "Constraint"}},
    {"inspect.measure", {"QObject", "Measure"}},
    {"build.profile", {"QObject", "Profile"}},
    {"build.panel", {"QObject", "Panel"}},
    {"build.wall", {"QObject", "Wall"}},
    {"build.weld", {"QObject", "Weld"}},
    {"build.length", {"QObject", "Length"}},
    {"build.ends", {"QObject", "Ends"}},
    {"make.printers", {"mitcad::MainWindow", "Printers…"}},
    {"make.processes", {"mitcad::MainWindow", "Processes…"}},
    {"make.dimension", {"mitcad::MainWindow", "Dimension"}},
    {"make.note", {"mitcad::MainWindow", "Note"}},
    {"make.cam_generate", {"mitcad::MainWindow", "Generate"}},
    {"make.cam_simulate", {"mitcad::MainWindow", "Simulate"}},
    {"sketch.line", {"QObject", "Line"}},
    {"sketch.point", {"QObject", "Point"}},
    {"sketch.trim", {"QObject", "Trim"}},
    {"sketch.offset", {"QObject", "Offset"}},
    {"sketch.constraint.equal", {"QObject", "Equal"}},
    {"drawing.edit_sheet", {"mitcad::MainWindow", "Sheet…"}},
    {"drawing.dimension", {"DrawingTools", "Dimension"}},
    {"drawing.text", {"DrawingTools", "Text"}},
    {"drawing.note", {"DrawingTools", "Note"}},
    {"file.print", {"mitcad::MainWindow", "Prin&t…"}},
    {"view.render_environment", {"mitcad::ViewController", "Render Environment…"}},
};

// The Render workspace's own buttons (RenderWorkspace, through
// Ribbon::createContentButton): their short labels, else their names.
const Text kContentLabels[] = {
    {"mitcad::RenderWorkspace", "Pause"},  {"mitcad::RenderWorkspace", "Resume"},
    {"mitcad::RenderWorkspace", "GPU"},    {"mitcad::RenderWorkspace", "CPU"},
    {"mitcad::RenderWorkspace", "Body"},   {"mitcad::RenderWorkspace", "Face"},
    {"mitcad::RenderWorkspace", "Component"}, {"mitcad::RenderWorkspace", "Paint"},
    {"RibbonLabel", "Pick Up"},            {"RibbonLabel", "Add Light"},
    {"mitcad::RenderWorkspace", "Reset"},  {"RibbonLabel", "Save Shot"},
    {"mitcad::RenderWorkspace", "Update"}, {"RibbonLabel", "Look Through"},
    {"mitcad::RenderWorkspace", "Check"},  {"mitcad::RenderWorkspace", "Render All"},
};

// The labels' font: the interface font at 9 pt (Linux's and Windows'
// size; Qt's offscreen platform of the tests says 12 pt), 0.85 of it at
// the default Icon and Text sizes (ribbonLabelFont in Ribbon.cpp).
QFont labelFont() {
  QFont font = QApplication::font();
  font.setPointSizeF(9.0 * mitcad::ribbonLabelFontScale(100, 100));
  return font;
}

// The label whole within the room under an icon.
bool whole(const QString& label) {
  const QFontMetrics metrics(labelFont());
  return metrics.elidedText(label, Qt::ElideRight, mitcad::ribbonLabelWidthLimit(kFloatingIconPixels)) == label;
}

// A label to check: what it is (for the message) and how it is looked up.
struct Label {
  QString what;
  QString context; // empty: the table's short label of the command `what`
  QByteArray source;
};

QString lookUp(const Label& label) {
  const QString text = label.context.isEmpty()
                           ? mitcad::defaultShortLabel(label.what)
                           : QCoreApplication::translate(label.context.toUtf8().constData(), label.source.constData());
  return mitcad::ribbonButtonLabel(QString(), text);
}

// The default layout's buttons: each command with a button of its own and
// each submenu's split button (its first command with a button).
void collectButtons(const std::vector<mitcad::LayoutEntry>& entries, bool submenu, QStringList* ids) {
  bool split = false;
  for (const mitcad::LayoutEntry& entry : entries) {
    if (entry.kind == mitcad::LayoutEntry::Kind::Submenu) {
      collectButtons(entry.entries, true, ids);
    } else if (entry.kind == mitcad::LayoutEntry::Kind::Command && entry.button && !(submenu && split)) {
      split = split || submenu;
      if (!ids->contains(entry.id)) {
        ids->append(entry.id);
      }
    }
  }
}

// Every label to check, in English (no catalogue installed): the table's
// short labels, the default buttons' labels (each button known to the
// tables here) and the Render workspace's.
std::vector<Label> labels() {
  std::vector<Label> all;
  const QStringList shortIds = mitcad::shortLabelIds();
  for (const QString& id : shortIds) {
    all.push_back({id, QString(), QByteArray()});
  }
  QFile file(QStringLiteral(":/layout/default.json"));
  check(file.open(QIODevice::ReadOnly), QStringLiteral("the default layout loads"));
  QString error;
  const mitcad::CommandLayout layout =
      mitcad::CommandLayout::fromJson(QJsonDocument::fromJson(file.readAll()).object(), &error);
  check(error.isEmpty(), QStringLiteral("the default layout reads: %1").arg(error));
  QStringList buttons;
  for (const mitcad::LayoutTab& tab : layout.tabs) {
    for (const mitcad::LayoutGroup& group : tab.groups) {
      collectButtons(group.entries, false, &buttons);
    }
  }
  check(buttons.size() > 100, QStringLiteral("the default layout has its buttons (%1 found)").arg(buttons.size()));
  for (const QString& id : buttons) {
    const ButtonText* known = nullptr;
    for (const ButtonText& entry : kButtonTexts) {
      if (id == QLatin1String(entry.command)) {
        known = &entry;
      }
    }
    if (known != nullptr) {
      all.push_back({id, QString::fromLatin1(known->text.context), QByteArray(known->text.source)});
    } else {
      check(shortIds.contains(id),
            QStringLiteral("%1: a default button whose label this test knows (kButtonTexts or the table)").arg(id));
    }
  }
  for (const Text& text : kContentLabels) {
    all.push_back({QStringLiteral("the Render workspace's %1").arg(QString::fromUtf8(text.source)),
                   QString::fromLatin1(text.context), QByteArray(text.source)});
  }
  return all;
}

// The labels of the installed catalogue (code) against their English
// labels.
void languageTests(const QString& code, const std::vector<Label>& all, const QStringList& english) {
  const QFontMetrics metrics(labelFont());
  const int room = mitcad::ribbonLabelWidthLimit(kFloatingIconPixels);
  for (std::size_t i = 0; i < all.size(); ++i) {
    const QString label = lookUp(all[i]);
    const QString source = english.at(static_cast<int>(i));
    if (!whole(source)) {
      continue;
    }
    check(!label.isEmpty() && whole(label),
          QStringLiteral("%1: %2's label \"%3\" is whole under its icon (%4 px of %5), as \"%6\" is in English")
              .arg(code, all[i].what, label)
              .arg(metrics.horizontalAdvance(label))
              .arg(room)
              .arg(source));
  }
  // The sheet-metal Bead is not the Rib (mitcad#4842: one name for both
  // in Lithuanian).
  const QString bead = QCoreApplication::translate("QObject", "Bead");
  check(bead != QCoreApplication::translate("QObject", "Rib"),
        QStringLiteral("%1: Bead and Rib have names of their own (\"%2\")").arg(code, bead));
}

#endif

} // namespace

int ribbonLabelFitTests() {
#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  failures = 0;
  const std::vector<Label> all = labels();
  QStringList english;
  for (const Label& label : all) {
    english.append(lookUp(label));
  }
  // English's own labels: none empty; those not whole are left to the
  // languages (none of them is checked).
  for (std::size_t i = 0; i < all.size(); ++i) {
    check(!english.at(static_cast<int>(i)).isEmpty(), QStringLiteral("en: %1 has a label").arg(all[i].what));
  }
  const QDir folder(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR));
  QStringList codes;
  for (const QString& file : folder.entryList({QStringLiteral("mitcad_*.qm")}, QDir::Files, QDir::Name)) {
    const QString code = file.mid(7, file.size() - 10);
    // English's plural forms and the tests' pseudo-language are no language.
    if (code != QStringLiteral("en") && code != QStringLiteral("xx")) {
      codes.append(code);
    }
  }
  check(codes.size() >= 29, QStringLiteral("the build provides the languages' catalogues (%1 found)").arg(codes.size()));
  for (const QString& code : codes) {
    QTranslator translator;
    if (!translator.load(folder.filePath(QStringLiteral("mitcad_%1.qm").arg(code)))) {
      check(false, QStringLiteral("%1: the catalogue loads").arg(code));
      continue;
    }
    QCoreApplication::installTranslator(&translator);
    languageTests(code, all, english);
    QCoreApplication::removeTranslator(&translator);
  }
  return failures;
#else
  std::fprintf(stderr, "ribbon_label_fit.cpp: note: the build has no catalogues; nothing to check\n");
  return 0;
#endif
}

MITCAD_UNIT_TEST(ribbonLabelFitTests);
