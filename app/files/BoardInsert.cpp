// SPDX-License-Identifier: MIT
#include "BoardInsert.hpp"

#include <algorithm>

#include <QCheckBox>
#include <QComboBox>
#include <QDebug>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFileInfo>
#include <QFormLayout>
#include <QJsonArray>
#include <QLabel>
#include <QObject>
#include <QPushButton>
#include <QSettings>
#include <QStringList>
#include <QVBoxLayout>

#include "framework/Dialogs.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

namespace {

const char* const kHolesKey = "import/boardHoles";
const char* const kCopperKey = "import/boardCopper";
const char* const kSilkscreenKey = "import/boardSilkscreen";
const char* const kStandInsKey = "import/boardStandIns";
const char* const kBomExcludedKey = "import/boardBomExcluded";

QString onOff(bool on) { return on ? QStringLiteral("on") : QStringLiteral("off"); }

} // namespace

bool isBoardFile(const QString& path) {
  return QFileInfo(path).suffix().compare(QStringLiteral("kicad_pcb"), Qt::CaseInsensitive) == 0;
}

BoardChoice savedBoardChoice() {
  const QSettings settings;
  BoardChoice choice;
  const QString holes = settings.value(QString::fromLatin1(kHolesKey), choice.holes).toString();
  if (holes == QStringLiteral("all") || holes == QStringLiteral("mounting") || holes == QStringLiteral("none")) {
    choice.holes = holes;
  }
  choice.copper = settings.value(QString::fromLatin1(kCopperKey), false).toBool();
  choice.silkscreen = settings.value(QString::fromLatin1(kSilkscreenKey), false).toBool();
  choice.standIns = settings.value(QString::fromLatin1(kStandInsKey), true).toBool();
  choice.bomExcluded = settings.value(QString::fromLatin1(kBomExcludedKey), false).toBool();
  return choice;
}

namespace {

// What tells Insert Board and Board Options apart: the dialog's object
// name, title (also its log lines' first words), text and default
// button.
struct BoardDialogText {
  QString objectName;
  QString title;
  QString logName;
  QString text;
  QString accept;
};

// The board's options asked in a dialog (Insert Board, Board Options),
// starting from `initial`; the choices made, or none when cancelled.
// Logged `<logName> dialog opened: <subject>`, then `<logName>: holes …,
// copper …, silkscreen …` or `<logName> canceled`.
std::optional<BoardChoice> askBoardChoice(QWidget* parent, const BoardDialogText& words, const QString& subject,
                                          const BoardChoice& initial) {
  QDialog dialog(parent);
  dialog.setObjectName(words.objectName);
  dialog.setWindowTitle(words.title);
  auto* layout = new QVBoxLayout(&dialog);
  auto* text = new QLabel(words.text, &dialog);
  text->setWordWrap(true);
  layout->addWidget(text);
  auto* form = new QFormLayout;
  layout->addLayout(form);
  auto* holes = new QComboBox(&dialog);
  holes->setObjectName(QStringLiteral("boardHoles"));
  holes->addItem(QObject::tr("All holes"), QStringLiteral("all"));
  holes->addItem(QObject::tr("Mounting holes only"), QStringLiteral("mounting"));
  holes->addItem(QObject::tr("No holes"), QStringLiteral("none"));
  holes->setToolTip(QObject::tr("Which holes are drilled: every pad's and via's, mounting holes only, or none"));
  holes->setCurrentIndex(std::max(0, holes->findData(initial.holes)));
  form->addRow(QObject::tr("&Holes:"), holes);
  auto* copper = new QCheckBox(QObject::tr("&Copper as thin bodies"), &dialog);
  copper->setObjectName(QStringLiteral("boardCopper"));
  copper->setToolTip(
      QObject::tr("The pads, tracks, vias, filled zones and texts of the outer layers on the board's faces"));
  copper->setChecked(initial.copper);
  form->addRow(QString(), copper);
  auto* silkscreen = new QCheckBox(QObject::tr("&Silkscreen as thin bodies"), &dialog);
  silkscreen->setObjectName(QStringLiteral("boardSilkscreen"));
  silkscreen->setToolTip(
      QObject::tr("The silkscreen's lines, shapes and texts and the solder mask's artwork on the board's faces"));
  silkscreen->setChecked(initial.silkscreen);
  form->addRow(QString(), silkscreen);
  // mitcad#3193: what stands for a part without a 3D model, and the parts
  // left out of the bill of materials.
  auto* standIns = new QCheckBox(QObject::tr("S&tand-ins for parts without a 3D model"), &dialog);
  standIns->setObjectName(QStringLiteral("boardStandIns"));
  standIns->setToolTip(QObject::tr("A 1 mm high body of its outline for each part whose 3D model cannot be read"));
  standIns->setChecked(initial.standIns);
  form->addRow(QString(), standIns);
  auto* bomExcluded = new QCheckBox(QObject::tr("&Parts left out of the BOM"), &dialog);
  bomExcluded->setObjectName(QStringLiteral("boardBomExcluded"));
  bomExcluded->setToolTip(
      QObject::tr("Parts left out of the bill of materials come in with their 3D models, not counted"));
  bomExcluded->setChecked(initial.bomExcluded);
  form->addRow(QString(), bomExcluded);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, &dialog);
  if (QPushButton* ok = buttons->button(QDialogButtonBox::Ok)) {
    if (!words.accept.isEmpty()) {
      ok->setText(words.accept);
    }
    ok->setDefault(true);
  }
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  layout->addWidget(buttons);
  holes->setFocus();
  qDebug().noquote() << QStringLiteral("%1 dialog opened: %2").arg(words.logName, subject);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug().noquote() << QStringLiteral("%1 canceled").arg(words.logName);
    return std::nullopt;
  }
  BoardChoice choice;
  choice.holes = holes->currentData().toString();
  choice.copper = copper->isChecked();
  choice.silkscreen = silkscreen->isChecked();
  choice.standIns = standIns->isChecked();
  choice.bomExcluded = bomExcluded->isChecked();
  qDebug().noquote() << QStringLiteral("%1: holes %2, copper %3, silkscreen %4, stand-ins %5, parts left out of "
                                       "the BOM %6")
                            .arg(words.logName, choice.holes, onOff(choice.copper), onOff(choice.silkscreen),
                                 onOff(choice.standIns), onOff(choice.bomExcluded));
  return choice;
}

} // namespace

std::optional<BoardChoice> askBoardInsert(QWidget* parent, const QString& file) {
  const QString name = QFileInfo(file).fileName();
  BoardDialogText words;
  words.objectName = QStringLiteral("insertBoard");
  words.title = QObject::tr("Insert Board");
  words.logName = QStringLiteral("Insert Board");
  words.text = QObject::tr("Insert %1 as a linked board: its components come with it, and it is read "
                           "again when the file changes.")
                   .arg(name);
  words.accept = QObject::tr("&Insert");
  const std::optional<BoardChoice> choice = askBoardChoice(parent, words, name, savedBoardChoice());
  if (choice) {
    QSettings settings;
    settings.setValue(QString::fromLatin1(kHolesKey), choice->holes);
    settings.setValue(QString::fromLatin1(kCopperKey), choice->copper);
    settings.setValue(QString::fromLatin1(kSilkscreenKey), choice->silkscreen);
    settings.setValue(QString::fromLatin1(kStandInsKey), choice->standIns);
    settings.setValue(QString::fromLatin1(kBomExcludedKey), choice->bomExcluded);
  }
  return choice;
}

std::optional<BoardChoice> askBoardOptions(QWidget* parent, const QString& name, const QString& file,
                                           const BoardChoice& current) {
  BoardDialogText words;
  words.objectName = QStringLiteral("boardOptions");
  words.title = QObject::tr("Board Options");
  words.logName = QStringLiteral("Board Options");
  words.text = QObject::tr("Read %1 again from %2 with these options. Its components and their placements stay.")
                   .arg(name, file);
  return askBoardChoice(parent, words, name, current);
}

BoardChoice boardChoiceOf(const QJsonObject& options) {
  BoardChoice choice;
  const QString holes = options.value(QStringLiteral("holes")).toString();
  if (holes == QStringLiteral("all") || holes == QStringLiteral("mounting") || holes == QStringLiteral("none")) {
    choice.holes = holes;
  }
  choice.copper = options.value(QStringLiteral("copper")).toBool();
  choice.silkscreen = options.value(QStringLiteral("silkscreen")).toBool();
  // A board linked before these options reads with stand-ins (mitcad#3193).
  choice.standIns = options.value(QStringLiteral("stand_ins")).toBool(true);
  choice.bomExcluded = options.value(QStringLiteral("bom_excluded")).toBool();
  return choice;
}

QJsonObject boardOptionsCommand(const QString& component, const BoardChoice& choice, const QString& base) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_board_options")},
                      {QStringLiteral("component"), component},
                      {QStringLiteral("holes"), choice.holes},
                      {QStringLiteral("copper"), choice.copper},
                      {QStringLiteral("silkscreen"), choice.silkscreen},
                      {QStringLiteral("stand_ins"), choice.standIns},
                      {QStringLiteral("bom_excluded"), choice.bomExcluded}};
  if (!base.isEmpty()) {
    command.insert(QStringLiteral("base"), base);
  }
  return command;
}

QJsonObject boardCommand(const QString& file, const BoardChoice& choice, const QString& base) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("insert_board")},
                      {QStringLiteral("path"), file},
                      {QStringLiteral("holes"), choice.holes},
                      {QStringLiteral("copper"), choice.copper},
                      {QStringLiteral("silkscreen"), choice.silkscreen},
                      {QStringLiteral("stand_ins"), choice.standIns},
                      {QStringLiteral("bom_excluded"), choice.bomExcluded}};
  if (!base.isEmpty()) {
    command.insert(QStringLiteral("base"), base);
  }
  return command;
}

QString boardInsertedLine(const QString& file, const QJsonObject& result) {
  return QStringLiteral("Inserted board %1 as %2: %3 component(s), %4 hole(s), %5 box(es)")
      .arg(logname::file(QFileInfo(file).fileName()),
           logname::component(result.value(QStringLiteral("name")).toString()))
      .arg(result.value(QStringLiteral("components")).toArray().size())
      .arg(result.value(QStringLiteral("holes")).toInt())
      .arg(result.value(QStringLiteral("boxes")).toInt());
}

namespace {

// The words of a layer insert_board left out (its `layers_left_out` key).
QString leftOutLayerName(const QString& key) {
  if (key == QStringLiteral("copper_top")) {
    return QObject::tr("the top copper");
  }
  if (key == QStringLiteral("copper_bottom")) {
    return QObject::tr("the bottom copper");
  }
  if (key == QStringLiteral("silkscreen_top")) {
    return QObject::tr("the top silkscreen");
  }
  if (key == QStringLiteral("silkscreen_bottom")) {
    return QObject::tr("the bottom silkscreen");
  }
  if (key == QStringLiteral("mask_top")) {
    return QObject::tr("the artwork on the top solder mask");
  }
  if (key == QStringLiteral("mask_bottom")) {
    return QObject::tr("the artwork on the bottom solder mask");
  }
  return key;
}

} // namespace

QString boardInsertedHint(const QString& file, const QJsonObject& result) {
  const QString name = QFileInfo(file).fileName();
  const int components = static_cast<int>(result.value(QStringLiteral("components")).toArray().size());
  const int boxes = result.value(QStringLiteral("boxes")).toInt();
  QString hint = boxes == 0
                     ? QObject::tr("Inserted %1 with %n component(s).", nullptr, components).arg(name)
                     : QObject::tr("Inserted %1 with %n component(s); %2 without a 3D model that could be read are "
                                   "shown as boxes (the log says why).",
                                   nullptr, components)
                           .arg(name)
                           .arg(boxes);
  // The copper or silkscreen layers that could not be built (mitcad#3009).
  const QString layers = boardLayersLeftOutText(result.value(QStringLiteral("layers_left_out")).toArray());
  if (!layers.isEmpty()) {
    hint += QLatin1Char(' ') + layers;
  }
  return hint;
}

QString boardLayersLeftOutText(const QJsonArray& keys) {
  QStringList layers;
  for (const QJsonValue& key : keys) {
    layers << leftOutLayerName(key.toString());
  }
  if (layers.isEmpty()) {
    return {};
  }
  const int count = static_cast<int>(layers.size());
  return QObject::tr("%n layer(s) could not be built and are left out: %1 (the log says why).", nullptr, count)
      .arg(layers.join(QStringLiteral(", ")));
}

QStringList linkedBoardLayersLeftOutLines(const QJsonObject& result, const QString& board) {
  QStringList lines;
  const QString line = QStringLiteral("Board %1: the layer %2 could not be built and is left out (the board's line "
                                      "says why)");
  for (const QJsonValue& value : result.value(QStringLiteral("layers_left_out")).toArray()) {
    if (value.isString()) {
      // set_board_options: the one board's keys.
      lines << line.arg(board, value.toString());
      continue;
    }
    const QJsonObject linked = value.toObject();
    const QString name = linked.value(QStringLiteral("name")).toString();
    for (const QJsonValue& key : linked.value(QStringLiteral("layers")).toArray()) {
      lines << line.arg(name, key.toString());
    }
  }
  return lines;
}

void logBoardInserted(const QString& file, const QJsonObject& result) {
  qInfo().noquote() << boardInsertedLine(file, result);
  for (const QJsonValue& message : result.value(QStringLiteral("messages")).toArray()) {
    qInfo().noquote() << QStringLiteral("Board: %1").arg(logname::text(message.toString()));
  }
  for (const QJsonValue& key : result.value(QStringLiteral("layers_left_out")).toArray()) {
    qWarning().noquote() << QStringLiteral("Board %1: the layer %2 could not be built and is left out (the line above "
                                           "says why)")
                                .arg(logname::file(QFileInfo(file).fileName()), key.toString());
  }
}

} // namespace mitcad
