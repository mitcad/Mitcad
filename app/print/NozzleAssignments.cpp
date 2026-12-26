// SPDX-License-Identifier: MIT
#include "NozzleAssignments.hpp"

#include <algorithm>
#include <set>

#include <QColor>
#include <QComboBox>
#include <QFont>
#include <QGridLayout>
#include <QHBoxLayout>
#include <QJsonValue>
#include <QLabel>
#include <QPixmap>
#include <QPushButton>
#include <QScrollArea>
#include <QStringList>
#include <QVBoxLayout>

#include "../framework/Theme.hpp"
#include "../platform/MacDialogs.hpp"

namespace mitcad {
namespace {

// A square of the filament's color.
QPixmap colorSquare(const QString& color, int size) {
  QPixmap pixmap(size, size);
  const QColor shown(color);
  pixmap.fill(shown.isValid() ? shown : QColor(Qt::transparent));
  return pixmap;
}

// The rows shown before the list scrolls.
constexpr int kRowsShown = 6;

} // namespace

NozzleAssignments::NozzleAssignments(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("nozzleAssignments"));
  auto* layout = new QVBoxLayout(this);
  layout->setContentsMargins(0, 0, 0, 0);
  layout->setSpacing(4);
  auto* top = new QHBoxLayout;
  auto* heading = new QLabel(tr("Nozzle assignments"));
  QFont bold = heading->font();
  bold.setBold(true);
  heading->setFont(bold);
  heading->setToolTip(tr("The nozzle each filament of the plate prints with"));
  m_clear = new QPushButton(tr("Clear"));
  m_clear->setObjectName(QStringLiteral("nozzlesClear"));
  m_clear->setAccessibleName(tr("Clear nozzle assignments"));
  m_clear->setToolTip(tr("Lets the slicer choose the nozzles again"));
  mac::auxiliaryButton(m_clear);
  top->addWidget(heading);
  top->addStretch(1);
  top->addWidget(m_clear);
  layout->addLayout(top);
  m_scroll = new QScrollArea;
  m_scroll->setWidgetResizable(true);
  m_scroll->setFrameShape(QFrame::NoFrame);
  m_scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  layout->addWidget(m_scroll);
  m_note = new QLabel;
  m_note->setObjectName(QStringLiteral("nozzlesNote"));
  m_note->setWordWrap(true);
  setRoleStyleSheet(m_note, ColorRole::TextSecondary);
  layout->addWidget(m_note);
  connect(m_clear, &QPushButton::clicked, this, [this] { emit assigned(QJsonArray()); });
}

NozzleAssignments::~NozzleAssignments() = default;

void NozzleAssignments::setFilaments(const QJsonArray& filaments, int nozzles) {
  int offered = std::max(2, nozzles);
  for (const QJsonValue& value : filaments) {
    offered = std::max(offered, value.toObject().value(QStringLiteral("nozzle")).toInt());
  }
  m_rows.clear();
  auto* page = new QWidget;
  auto* grid = new QGridLayout(page);
  grid->setContentsMargins(0, 0, 0, 0);
  grid->setHorizontalSpacing(8);
  grid->setVerticalSpacing(4);
  grid->setColumnStretch(1, 1);
  int line = 0;
  for (const QJsonValue& value : filaments) {
    const QJsonObject filament = value.toObject();
    const QString name = filament.value(QStringLiteral("name")).toString();
    const int nozzle = filament.value(QStringLiteral("nozzle")).toInt();
    const int volume = filament.value(QStringLiteral("volume")).toInt();
    auto* color = new QLabel;
    color->setPixmap(colorSquare(filament.value(QStringLiteral("color")).toString(), 12));
    auto* label = new QLabel(filament.value(QStringLiteral("printed")).toBool() ? name : tr("%1 (not printed)").arg(name));
    label->setTextFormat(Qt::PlainText);
    label->setWordWrap(true);
    Row row;
    row.assignment = filament.value(QStringLiteral("assignment")).toObject();
    row.nozzle = new QComboBox;
    row.nozzle->setObjectName(QStringLiteral("nozzle_%1").arg(line));
    row.nozzle->setAccessibleName(tr("Nozzle of %1").arg(name));
    row.nozzle->setToolTip(tr("The nozzle this filament prints with"));
    row.nozzle->addItem(tr("Not assigned"), 0);
    for (int n = 1; n <= offered; ++n) {
      row.nozzle->addItem(tr("Nozzle %1").arg(n), n);
    }
    row.nozzle->setCurrentIndex(std::max(0, row.nozzle->findData(nozzle)));
    row.flow = new QComboBox;
    row.flow->setObjectName(QStringLiteral("nozzleFlow_%1").arg(line));
    row.flow->setAccessibleName(tr("Nozzle flow of %1").arg(name));
    row.flow->setToolTip(tr("The flow of the nozzle fitted there"));
    row.flow->addItem(tr("Standard"), 0);
    row.flow->addItem(tr("High flow"), 1);
    // One an import brought that is offered nowhere else stays as it is.
    if (volume == 2) {
      row.flow->addItem(tr("Hybrid"), volume);
    } else if (volume == 3) {
      row.flow->addItem(tr("TPU high flow"), volume);
    } else if (volume > 3) {
      row.flow->addItem(tr("As imported"), volume);
    }
    row.flow->setCurrentIndex(std::max(0, row.flow->findData(volume)));
    for (QComboBox* box : {row.nozzle, row.flow}) {
      connect(box, &QComboBox::activated, this, &NozzleAssignments::changed);
    }
    grid->addWidget(color, line, 0);
    grid->addWidget(label, line, 1);
    grid->addWidget(row.nozzle, line, 2);
    grid->addWidget(row.flow, line, 3);
    m_rows.push_back(row);
    ++line;
  }
  grid->setRowStretch(line, 1);
  m_scroll->setWidget(page); // the page before is deleted
  const int height = page->sizeHint().height();
  const int most = line > kRowsShown ? height * kRowsShown / line : height;
  m_scroll->setFixedHeight(most);
  follow();
}

QJsonArray NozzleAssignments::assignments() const {
  QJsonArray list;
  for (const Row& row : m_rows) {
    const int nozzle = row.nozzle->currentData().toInt();
    if (nozzle <= 0) {
      continue;
    }
    QJsonObject assignment = row.assignment;
    assignment.insert(QStringLiteral("nozzle"), nozzle);
    assignment.insert(QStringLiteral("volume"), row.flow->currentData().toInt());
    list.append(assignment);
  }
  return list;
}

void NozzleAssignments::changed() {
  follow();
  emit assigned(assignments());
}

void NozzleAssignments::follow() {
  int given = 0;
  for (const Row& row : m_rows) {
    const bool has = row.nozzle->currentData().toInt() > 0;
    row.flow->setEnabled(has);
    given += has ? 1 : 0;
  }
  m_clear->setEnabled(given > 0);
  const int all = static_cast<int>(m_rows.size());
  QString note;
  if (all == 0) {
    note = tr("Nothing is printed here yet. Give the bodies materials to assign their nozzles.");
  } else if (given == 0) {
    note = tr("The slicer chooses the nozzles.");
  } else if (given < all) {
    note = tr("Filaments without a nozzle are sent to nozzle 1.");
  }
  m_note->setText(note);
  m_note->setVisible(!note.isEmpty());
}

QString nozzlesText(const QJsonArray& nozzles) {
  std::set<int> used;
  for (const QJsonValue& value : nozzles) {
    used.insert(value.toObject().value(QStringLiteral("nozzle")).toInt());
  }
  if (used.empty()) {
    return {};
  }
  if (used.size() == 1) {
    return QObject::tr("nozzle %1").arg(*used.begin());
  }
  QStringList numbers;
  for (const int nozzle : used) {
    numbers << QString::number(nozzle);
  }
  return QObject::tr("nozzles %1").arg(numbers.join(QStringLiteral(", ")));
}

bool nozzlesOffered(const QJsonObject& answer, const QJsonObject& owner) {
  return answer.value(QStringLiteral("printer_nozzles")).toInt() > 1 ||
         !owner.value(QStringLiteral("nozzles")).toArray().isEmpty();
}

} // namespace mitcad
