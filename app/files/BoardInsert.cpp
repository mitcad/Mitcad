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
#include <QVBoxLayout>

#include "framework/Dialogs.hpp"

namespace mitcad {

namespace {

const char* const kHolesKey = "import/boardHoles";
const char* const kCopperKey = "import/boardCopper";
const char* const kSilkscreenKey = "import/boardSilkscreen";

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
  return choice;
}

std::optional<BoardChoice> askBoardInsert(QWidget* parent, const QString& file) {
  const BoardChoice saved = savedBoardChoice();
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("insertBoard"));
  dialog.setWindowTitle(QObject::tr("Insert Board"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* text = new QLabel(QObject::tr("Insert %1 as a linked board: its components come with it, and it is read "
                                      "again when the file changes.")
                              .arg(QFileInfo(file).fileName()),
                          &dialog);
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
  holes->setCurrentIndex(std::max(0, holes->findData(saved.holes)));
  form->addRow(QObject::tr("&Holes:"), holes);
  auto* copper = new QCheckBox(QObject::tr("&Copper as thin bodies"), &dialog);
  copper->setObjectName(QStringLiteral("boardCopper"));
  copper->setToolTip(QObject::tr("The pads, tracks, vias and filled zones of the outer layers on the board's faces"));
  copper->setChecked(saved.copper);
  form->addRow(QString(), copper);
  auto* silkscreen = new QCheckBox(QObject::tr("&Silkscreen as thin bodies"), &dialog);
  silkscreen->setObjectName(QStringLiteral("boardSilkscreen"));
  silkscreen->setToolTip(QObject::tr("The silkscreen's lines and shapes on the board's faces; its texts are left out"));
  silkscreen->setChecked(saved.silkscreen);
  form->addRow(QString(), silkscreen);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, &dialog);
  if (QPushButton* ok = buttons->button(QDialogButtonBox::Ok)) {
    ok->setText(QObject::tr("&Insert"));
    ok->setDefault(true);
  }
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  layout->addWidget(buttons);
  holes->setFocus();
  qDebug().noquote() << QStringLiteral("Insert Board dialog opened: %1").arg(QFileInfo(file).fileName());
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug().noquote() << QStringLiteral("Insert Board canceled");
    return std::nullopt;
  }
  BoardChoice choice;
  choice.holes = holes->currentData().toString();
  choice.copper = copper->isChecked();
  choice.silkscreen = silkscreen->isChecked();
  QSettings settings;
  settings.setValue(QString::fromLatin1(kHolesKey), choice.holes);
  settings.setValue(QString::fromLatin1(kCopperKey), choice.copper);
  settings.setValue(QString::fromLatin1(kSilkscreenKey), choice.silkscreen);
  qDebug().noquote() << QStringLiteral("Insert Board: holes %1, copper %2, silkscreen %3")
                            .arg(choice.holes, onOff(choice.copper), onOff(choice.silkscreen));
  return choice;
}

QJsonObject boardCommand(const QString& file, const BoardChoice& choice, const QString& base) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("insert_board")},
                      {QStringLiteral("path"), file},
                      {QStringLiteral("holes"), choice.holes},
                      {QStringLiteral("copper"), choice.copper},
                      {QStringLiteral("silkscreen"), choice.silkscreen}};
  if (!base.isEmpty()) {
    command.insert(QStringLiteral("base"), base);
  }
  return command;
}

QString boardInsertedLine(const QString& file, const QJsonObject& result) {
  return QStringLiteral("Inserted board %1 as %2: %3 component(s), %4 hole(s), %5 box(es)")
      .arg(QFileInfo(file).fileName(), result.value(QStringLiteral("name")).toString())
      .arg(result.value(QStringLiteral("components")).toArray().size())
      .arg(result.value(QStringLiteral("holes")).toInt())
      .arg(result.value(QStringLiteral("boxes")).toInt());
}

QString boardInsertedHint(const QString& file, const QJsonObject& result) {
  const QString name = QFileInfo(file).fileName();
  const int components = static_cast<int>(result.value(QStringLiteral("components")).toArray().size());
  const int boxes = result.value(QStringLiteral("boxes")).toInt();
  if (boxes == 0) {
    return QObject::tr("Inserted %1 with %n component(s).", nullptr, components).arg(name);
  }
  return QObject::tr("Inserted %1 with %n component(s); %2 without a 3D model that could be read are shown as boxes "
                     "(the log says why).",
                     nullptr, components)
      .arg(name)
      .arg(boxes);
}

} // namespace mitcad
