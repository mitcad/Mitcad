// SPDX-License-Identifier: MIT
#include "WingPartsDialog.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QAbstractItemView>
#include <QComboBox>
#include <QCoreApplication>
#include <QDialogButtonBox>
#include <QDir>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonValue>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QRegularExpression>
#include <QTableWidget>
#include <QTableWidgetItem>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/LengthUnits.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// Names of files in the warning before the rest is counted.
constexpr int kNamedFiles = 5;

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

QTableWidget* newTable(const QString& name, const QString& accessibleName, const QStringList& columns) {
  auto* table = new QTableWidget(0, static_cast<int>(columns.size()));
  table->setObjectName(name);
  table->setAccessibleName(accessibleName);
  table->setHorizontalHeaderLabels(columns);
  table->setEditTriggers(QAbstractItemView::NoEditTriggers);
  table->setSelectionBehavior(QAbstractItemView::SelectRows);
  table->setAlternatingRowColors(true);
  table->setShowGrid(false);
  table->verticalHeader()->setVisible(false);
  table->horizontalHeader()->setStretchLastSection(true);
  // Tab leaves the list; the arrow keys go through it.
  table->setTabKeyNavigation(false);
  return table;
}

void setCell(QTableWidget* table, int row, int column, const QString& value, const QString& toolTip = QString(),
             bool number = false) {
  auto* item = new QTableWidgetItem(value);
  item->setToolTip(toolTip);
  if (number) {
    item->setTextAlignment(Qt::AlignRight | Qt::AlignVCenter);
  }
  table->setItem(row, column, item);
}

QLabel* newLabel(const QString& name) {
  auto* label = new QLabel;
  label->setObjectName(name);
  label->setTextFormat(Qt::PlainText);
  label->setWordWrap(true);
  return label;
}

QString sideText(const QString& side) {
  if (side == QStringLiteral("left")) {
    return WingPartsDialog::tr("Left");
  }
  return side == QStringLiteral("right") ? WingPartsDialog::tr("Right") : WingPartsDialog::tr("Both");
}

// As the Wing Structure panel's Grain says it.
QString grainText(const QString& grain) {
  const char* words = grain == QStringLiteral("span")       ? "Along the Span"
                      : grain == QStringLiteral("chord")    ? "Along the Chord"
                      : grain == QStringLiteral("diagonal") ? "Diagonal"
                                                            : nullptr;
  return words == nullptr ? QString() : QCoreApplication::translate("Choice", words);
}

QString formText(const QString& form) {
  if (form == QStringLiteral("sheet")) {
    return WingPartsDialog::tr("Sheet");
  }
  if (form == QStringLiteral("bar")) {
    return WingPartsDialog::tr("Bar");
  }
  if (form == QStringLiteral("rod")) {
    return WingPartsDialog::tr("Rod");
  }
  if (form == QStringLiteral("tube")) {
    return WingPartsDialog::tr("Tube");
  }
  if (form == QStringLiteral("rectangular_tube")) {
    return WingPartsDialog::tr("Rectangular Tube");
  }
  if (form == QStringLiteral("block")) {
    return WingPartsDialog::tr("Block");
  }
  if (form == QStringLiteral("shell")) {
    return WingPartsDialog::tr("Hollow Shell");
  }
  return form == QStringLiteral("hardware") ? WingPartsDialog::tr("Hardware") : QString();
}

QString materialText(const QJsonObject& from, const QString& name) {
  return from.value(QStringLiteral("material")).isNull() ? WingPartsDialog::tr("No material") : name;
}

// "3.5°, 0°": how far a bar's ends are from square; empty for two square ones.
QString endsText(const QJsonValue& angles) {
  constexpr double kDegrees = 57.29577951308232;
  QStringList ends;
  bool square = true;
  for (const QJsonValue& angle : angles.toArray()) {
    const double degrees = std::round(angle.toDouble() * kDegrees * 10.0) / 10.0;
    square = square && std::abs(degrees) < 0.05;
    ends << QStringLiteral("%1\u00b0").arg(degrees);
  }
  return square ? QString() : ends.join(QStringLiteral(", "));
}

// A structure's name in its files' names, as the model writes it
// (`file_name_part`, core/model-api/src/pack.rs).
QString fileNamePart(QString name) {
  static const QRegularExpression refused(QStringLiteral(R"([<>:"/\\|?*\x{0}-\x{1f}\x{7f}-\x{9f}])"));
  static const QRegularExpression dots(QStringLiteral(R"(\.+$)"));
  return name.replace(refused, QStringLiteral("-")).trimmed().remove(dots).trimmed();
}

QString marksText(const QJsonArray& marks) {
  QStringList names;
  for (const QJsonValue& mark : marks) {
    names << mark.toString();
  }
  return names.join(QStringLiteral(", "));
}

} // namespace

QString WingPartsDialog::filesText(const QStringList& files) {
  if (files.size() <= kNamedFiles) {
    return files.join(QStringLiteral(", "));
  }
  return tr("%1 and %n more", "names of files", static_cast<int>(files.size()) - kNamedFiles)
      .arg(files.mid(0, kNamedFiles).join(QStringLiteral(", ")));
}

WingPartsDialog::WingPartsDialog(const QList<QPair<QString, QString>>& structures, const QString& chosen,
                                 const QString& folder, WingPartsHost host, QWidget* parent)
    : QDialog(parent), m_host(std::move(host)) {
  setObjectName(QStringLiteral("wingPartsDialog"));
  setWindowTitle(tr("Wing Parts"));
  resize(980, 620);
  auto* layout = new QVBoxLayout(this);

  // A design with one structure has nothing to choose.
  auto* top = new QHBoxLayout;
  m_structures = new QComboBox;
  m_structures->setObjectName(QStringLiteral("wingPartsStructure"));
  m_structures->setToolTip(tr("The Wing Structure whose parts are listed"));
  for (const auto& [uid, name] : structures) {
    m_structures->addItem(name, uid);
  }
  m_structures->setCurrentIndex(std::max(0, m_structures->findData(chosen)));
  auto* structureLabel = new QLabel(tr("Wing &structure:"));
  structureLabel->setBuddy(m_structures);
  top->addWidget(structureLabel);
  top->addWidget(m_structures);
  top->addStretch(1);
  layout->addLayout(top);
  structureLabel->setVisible(structures.size() > 1);
  m_structures->setVisible(structures.size() > 1);

  m_list = newTable(QStringLiteral("wingPartsList"), tr("Wing parts"),
                    {tr("Mark"), tr("Name"), tr("Side"), tr("Quantity"), tr("Material"), tr("Stock"), tr("Length"),
                     tr("End Angles"), tr("Grain"), tr("Mass"), tr("File")});
  layout->addWidget(m_list, 3);
  m_total = newLabel(QStringLiteral("wingPartsTotal"));
  layout->addWidget(m_total);

  auto* stockLabel = new QLabel(tr("Sheets and stock"));
  layout->addWidget(stockLabel);
  m_stock = newTable(QStringLiteral("wingPartsStock"), tr("Sheets and stock"),
                     {tr("Material"), tr("Stock"), tr("Grain"), tr("Quantity"), tr("Total Length"), tr("Marks")});
  stockLabel->setBuddy(m_stock);
  layout->addWidget(m_stock, 2);
  m_leftOut = newLabel(QStringLiteral("wingPartsLeftOut"));
  layout->addWidget(m_leftOut);

  auto* files = new QHBoxLayout;
  m_folder = new QLineEdit(QDir::toNativeSeparators(folder));
  m_folder->setObjectName(QStringLiteral("wingPartsFolder"));
  m_folder->setToolTip(tr("The folder that Export writes a file for each part and their list into"));
  auto* folderLabel = new QLabel(tr("&Folder:"));
  folderLabel->setBuddy(m_folder);
  auto* choose = new QPushButton(tr("C&hoose…"));
  choose->setObjectName(QStringLiteral("wingPartsChooseFolder"));
  choose->setToolTip(tr("Chooses the folder"));
  choose->setAutoDefault(false);
  files->addWidget(folderLabel);
  files->addWidget(m_folder, 1);
  files->addWidget(choose);
  layout->addLayout(files);
  m_message = newLabel(QStringLiteral("wingPartsMessage"));
  m_message->setVisible(false);
  layout->addWidget(m_message);

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close);
  m_nest = buttons->addButton(tr("&Nest…"), QDialogButtonBox::ActionRole);
  m_nest->setObjectName(QStringLiteral("wingPartsNest"));
  m_nest->setAutoDefault(false);
  m_export = buttons->addButton(tr("&Export"), QDialogButtonBox::ActionRole);
  m_export->setObjectName(QStringLiteral("wingPartsExport"));
  buttons->button(QDialogButtonBox::Close)->setAutoDefault(false);
  m_export->setDefault(true);
  layout->addWidget(buttons);

  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  connect(m_export, &QPushButton::clicked, this, &WingPartsDialog::exportParts);
  connect(m_nest, &QPushButton::clicked, this, &WingPartsDialog::nestParts);
  connect(choose, &QPushButton::clicked, this, [this] {
    const QString picked = m_host.chooseFolder(chosenFolder());
    if (!picked.isEmpty()) {
      m_folder->setText(QDir::toNativeSeparators(picked));
    }
  });
  connect(m_folder, &QLineEdit::textChanged, this, [this] { updateExport(); });
  connect(m_structures, &QComboBox::currentIndexChanged, this, [this] { refresh(); });
  refresh();
  m_list->setFocus();
}

QString WingPartsDialog::structure() const { return m_structures->currentData().toString(); }

QString WingPartsDialog::message() const { return m_message->isHidden() ? QString() : m_message->text(); }

void WingPartsDialog::say(const QString& words, bool error) {
  m_asksFolder = false;
  m_message->setText(words);
  m_message->setStyleSheet(
      error ? QStringLiteral("color: %1").arg(noticeColor(NoticeLevel::Error, palette()).name()) : QString());
  m_message->setVisible(!words.isEmpty());
}

QString WingPartsDialog::chosenFolder() const { return QDir::fromNativeSeparators(m_folder->text().trimmed()); }

// Export with parts to write and a folder for them. A folder still to be
// chosen is the next input, no error (docs/ui/feedback.md): a hint.
void WingPartsDialog::updateExport() {
  const bool parts = !m_parts.value(QStringLiteral("parts")).toArray().isEmpty();
  const bool asks = parts && chosenFolder().isEmpty();
  m_export->setEnabled(parts && !asks);
  m_export->setToolTip(asks ? tr("Choose the folder for the files first")
                            : tr("Writes a DXF of each flat part, a STEP file of the others and the list as CSV"));
  if (asks != m_asksFolder) {
    say(asks ? tr("Choose the folder for the files.") : QString(), false);
    m_asksFolder = asks;
  }
}

// To the hundredth of a millimetre, as nobody cuts closer.
QString WingPartsDialog::length(double millimetres) const {
  return lengthToRead(std::round(millimetres * 100.0) / 100.0, m_host.unit);
}

// "Bar 3 × 6 mm" in the design's unit; `size` as the model writes it, in mm:
// "3 x 6 mm".
QString WingPartsDialog::stockText(const QString& form, const QString& size) const {
  static const QRegularExpression number(QStringLiteral(R"(\d+(?:\.\d+)?)"));
  QStringList sizes;
  auto found = number.globalMatch(size);
  while (found.hasNext()) {
    const double value = found.next().captured().toDouble();
    // The unit once, after the last.
    sizes << (found.hasNext() ? fieldNumberInUnit(value, m_host.unit) : lengthToRead(value, m_host.unit));
  }
  const QString words = sizes.join(QStringLiteral("\u00a0\u00d7\u00a0"));
  const QString name = formText(form);
  return name.isEmpty() || words.isEmpty() ? name + words
                                           : tr("%1 %2", "a stock's form and size, Bar 3 x 6 mm").arg(name, words);
}

void WingPartsDialog::refresh() {
  say(QString(), false);
  m_parts = QJsonObject();
  QString error;
  if (!m_host.read(structure(), m_parts, error)) {
    m_parts = QJsonObject();
    say(error, true);
    qInfo().noquote() << QStringLiteral("Wing Parts not listed: %1").arg(logname::text(error));
  }
  fillParts();
  fillStock();
  const QJsonArray parts = m_parts.value(QStringLiteral("parts")).toArray();
  const QJsonArray groups = m_parts.value(QStringLiteral("groups")).toArray();
  const QJsonArray leftOut = m_parts.value(QStringLiteral("left_out")).toArray();
  QStringList lines;
  for (const QJsonValue& value : leftOut) {
    const QJsonObject body = value.toObject();
    lines << tr("%1 is not among the parts: %2")
                 .arg(text(body, "name"), modelMessage(userText(text(body, "reason"))));
  }
  m_leftOut->setText(lines.join(QLatin1Char('\n')));
  m_leftOut->setVisible(!lines.isEmpty());

  updateExport();
  m_nest->setEnabled(m_host.nest && !groups.isEmpty());
  m_nest->setToolTip(!m_host.nest        ? m_host.nestRefusal
                     : groups.isEmpty() ? tr("None of the parts is flat")
                                        : tr("Lays the flat parts out on sheets, a nest for each material, thickness "
                                             "and grain"));
  qInfo().noquote() << QStringLiteral("Wing Parts listed: %1 parts, %2 sheets, %3 stock, %4 left out")
                           .arg(parts.size())
                           .arg(groups.size())
                           .arg(m_parts.value(QStringLiteral("stock")).toArray().size())
                           .arg(leftOut.size());
}

void WingPartsDialog::fillParts() {
  const QJsonArray parts = m_parts.value(QStringLiteral("parts")).toArray();
  m_list->setRowCount(0);
  m_list->setRowCount(static_cast<int>(parts.size()));
  for (int row = 0; row < parts.size(); ++row) {
    const QJsonObject part = parts.at(row).toObject();
    const QString stock = stockText(text(part, "form"), text(part, "size"));
    const QJsonValue cut = part.value(QStringLiteral("length"));
    const QJsonValue mass = part.value(QStringLiteral("mass"));
    const bool flat = text(part, "output") == QStringLiteral("dxf");
    const QString file = flat ? QStringLiteral("DXF") : QStringLiteral("STEP");
    const QString why = modelMessage(userText(text(part, "reason")));
    int column = 0;
    setCell(m_list, row, column++, text(part, "mark"));
    setCell(m_list, row, column++, text(part, "name"));
    setCell(m_list, row, column++, sideText(text(part, "side")),
            tr("Seen from the seat, the leading edge ahead"));
    setCell(m_list, row, column++, QString::number(part.value(QStringLiteral("quantity")).toInt()), QString(), true);
    setCell(m_list, row, column++, materialText(part, text(part, "material_name")));
    setCell(m_list, row, column++, stock);
    setCell(m_list, row, column++, cut.isDouble() ? length(cut.toDouble()) : QString(), QString(), true);
    setCell(m_list, row, column++, endsText(part.value(QStringLiteral("end_angles"))),
            tr("How far the inner and the outer end are from square"), true);
    setCell(m_list, row, column++, grainText(text(part, "grain")));
    setCell(m_list, row, column++, mass.isDouble() ? m_host.mass(mass.toDouble()) : QString(),
            mass.isDouble() ? tr("Of one of them") : tr("Known when it has a material"), true);
    setCell(m_list, row, column++, file, flat ? tr("Its outline, to cut from a sheet") : why);
    qDebug().noquote() << QStringLiteral("Wing Parts part: %1, %2, %3")
                              .arg(text(part, "mark"), withPlainSpaces(stock), file);
  }
  m_list->resizeColumnsToContents();
  if (!parts.isEmpty()) {
    m_list->setCurrentCell(0, 0);
  }

  const QJsonObject totals = m_parts.value(QStringLiteral("totals")).toObject();
  const int count = totals.value(QStringLiteral("parts")).toInt();
  const int unweighed = static_cast<int>(totals.value(QStringLiteral("without_material")).toArray().size());
  QString total = tr("%n part(s), %1 in all.", "a wing's parts and their mass", count)
                      .arg(m_host.mass(totals.value(QStringLiteral("mass")).toDouble()));
  if (unweighed > 0) {
    total += QLatin1Char(' ') + tr("%n without a material, not weighed.", "parts of a wing", unweighed);
  }
  m_total->setText(total);
  m_total->setVisible(count > 0);
}

void WingPartsDialog::fillStock() {
  const QJsonArray groups = m_parts.value(QStringLiteral("groups")).toArray();
  const QJsonArray stock = m_parts.value(QStringLiteral("stock")).toArray();
  // The materials' names: the stock says the ids only.
  const auto nameOf = [this](const QString& material) {
    for (const QJsonValue& value : m_parts.value(QStringLiteral("parts")).toArray()) {
      if (const QJsonObject part = value.toObject(); text(part, "material") == material) {
        return text(part, "material_name");
      }
    }
    return material;
  };
  m_stock->setRowCount(0);
  m_stock->setRowCount(static_cast<int>(groups.size() + stock.size()));
  int row = 0;
  for (const QJsonValue& value : groups) {
    const QJsonObject group = value.toObject();
    setCell(m_stock, row, 0, materialText(group, text(group, "material_name")));
    setCell(m_stock, row, 1,
            tr("%1 %2", "a stock's form and size, Bar 3 x 6 mm")
                .arg(formText(QStringLiteral("sheet")), length(group.value(QStringLiteral("thickness")).toDouble())));
    setCell(m_stock, row, 2, grainText(text(group, "grain")));
    setCell(m_stock, row, 3, QString::number(group.value(QStringLiteral("quantity")).toInt()),
            tr("How many parts are cut from it"), true);
    setCell(m_stock, row, 4, QString());
    setCell(m_stock, row, 5, marksText(group.value(QStringLiteral("marks")).toArray()));
    ++row;
  }
  for (const QJsonValue& value : stock) {
    const QJsonObject bar = value.toObject();
    const QJsonArray lengths = bar.value(QStringLiteral("lengths")).toArray();
    QStringList cuts;
    for (const QJsonValue& one : lengths) {
      cuts << length(one.toDouble());
    }
    setCell(m_stock, row, 0, materialText(bar, nameOf(text(bar, "material"))));
    setCell(m_stock, row, 1, stockText(text(bar, "form"), text(bar, "size")));
    setCell(m_stock, row, 2, QString());
    setCell(m_stock, row, 3, QString::number(lengths.size()), tr("How many parts are cut from it"), true);
    setCell(m_stock, row, 4, length(bar.value(QStringLiteral("total_length")).toDouble()),
            tr("Cut to %1").arg(cuts.join(QStringLiteral(", "))), true);
    setCell(m_stock, row, 5, marksText(bar.value(QStringLiteral("marks")).toArray()));
    ++row;
  }
  m_stock->resizeColumnsToContents();
}

QStringList WingPartsDialog::filesThere(const QString& folder) const {
  // As the model names them: "<structure> <mark>.dxf", and not another
  // structure's files beside them, which stay.
  const QString structure = fileNamePart(text(m_parts, "structure"));
  QStringList names{structure + QStringLiteral(" Parts.csv")};
  for (const QJsonValue& value : m_parts.value(QStringLiteral("parts")).toArray()) {
    const QJsonObject part = value.toObject();
    const bool flat = text(part, "output") == QStringLiteral("dxf");
    names << structure + QLatin1Char(' ') + text(part, "mark") +
                 (flat ? QStringLiteral(".dxf") : QStringLiteral(".step"));
  }
  const QDir written(folder);
  names.removeIf([&written](const QString& name) { return !written.exists(name); });
  names.sort();
  return names;
}

void WingPartsDialog::exportParts() {
  if (!m_export->isEnabled()) {
    return;
  }
  const QString folder = chosenFolder();
  const auto refused = [this](const QString& error) {
    say(error, true);
    qInfo().noquote() << QStringLiteral("Wing Parts not exported: %1")
                             .arg(error.isEmpty() ? QStringLiteral("canceled") : logname::text(error));
  };
  QJsonObject answer;
  QString error;
  // First without leave to write over anything: the model refuses before it
  // writes the first file.
  if (!m_host.write(structure(), folder, false, answer, error)) {
    const QStringList there = error.isEmpty() ? QStringList() : filesThere(folder);
    if (there.isEmpty()) {
      refused(error);
      return;
    }
    if (!m_host.mayReplace(there)) {
      refused(QString());
      return;
    }
    if (!m_host.write(structure(), folder, true, answer, error)) {
      refused(error);
      return;
    }
  }
  m_exported = folder;
  const int written = static_cast<int>(answer.value(QStringLiteral("files")).toArray().size());
  QStringList lines{tr("%n file(s) written to %1.", nullptr, written).arg(QDir::toNativeSeparators(folder))};
  const QJsonArray warnings = answer.value(QStringLiteral("warnings")).toArray();
  for (const QJsonValue& warning : warnings) {
    lines << modelMessage(userText(warning.toString()));
  }
  say(lines.join(QLatin1Char('\n')), false);
  qInfo().noquote() << QStringLiteral("Wing Parts exported: %1 files, %2 stale")
                           .arg(written)
                           .arg(answer.value(QStringLiteral("stale")).toArray().size());
}

void WingPartsDialog::nestParts() {
  if (!m_host.nest) {
    return;
  }
  QString done;
  QString error;
  if (!m_host.nest(structure(), done, error)) {
    if (!error.isEmpty()) {
      say(error, true);
      qInfo().noquote() << QStringLiteral("Wing Parts not nested: %1").arg(logname::text(error));
    }
    return;
  }
  say(done, false);
}

} // namespace mitcad
