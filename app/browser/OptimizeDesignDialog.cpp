// SPDX-License-Identifier: MIT
#include "OptimizeDesignDialog.hpp"

#include <exception>
#include <utility>

#include <QCheckBox>
#include <QDialogButtonBox>
#include <QFont>
#include <QFrame>
#include <QGridLayout>
#include <QHBoxLayout>
#include <QJsonValue>
#include <QLabel>
#include <QLocale>
#include <QPoint>
#include <QPushButton>
#include <QScrollArea>
#include <QScrollBar>
#include <QShowEvent>
#include <QVBoxLayout>
#include <QWidget>
#include <QtLogging>

#include "../framework/Diagnostics.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"
#include "../platform/MacDialogs.hpp"

namespace mitcad {

QString OptimizeDesignDialog::sizeText(qint64 bytes) {
  return QLocale().formattedDataSize(bytes, 1, QLocale::DataSizeSIFormat);
}

QString OptimizeDesignDialog::kindHeading(const QString& kind) {
  // In the model's order of the kinds (`ResourceKind::ALL`).
  static const std::pair<const char*, const char*> headings[] = {
      {"library_texture", QT_TR_NOOP("Textures of library appearances")},
      {"appearance", QT_TR_NOOP("Appearances")},
      {"material", QT_TR_NOOP("Materials")},
      {"print_profile", QT_TR_NOOP("Print profiles")},
      {"sketch_block", QT_TR_NOOP("Sketch blocks")},
      {"property_type", QT_TR_NOOP("Property types")},
      {"cam_machine", QT_TR_NOOP("CAM machines")},
      {"cam_post", QT_TR_NOOP("CAM posts")},
      {"cam_holder", QT_TR_NOOP("Tool holders")},
      {"table", QT_TR_NOOP("Tables")},
      {"parameter", QT_TR_NOOP("User parameters")},
  };
  for (const auto& [key, heading] : headings) {
    if (kind == QLatin1String(key)) {
      return tr(heading);
    }
  }
  return {};
}

bool OptimizeDesignDialog::checkedAtStart(const QString& kind) {
  return kind != QLatin1String("parameter") && kind != QLatin1String("table");
}

OptimizeDesignDialog::OptimizeDesignDialog(Query query, QWidget* parent) : QDialog(parent) {
  setObjectName(QStringLiteral("optimizeDesignDialog"));
  setWindowTitle(tr("Optimize Design"));
  QJsonObject answer;
  try {
    answer = query({{QStringLiteral("query"), QStringLiteral("unused_resources")}});
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Optimize Design: %1").arg(logname::text(QString::fromUtf8(e.what())));
  }

  // The items, by kind in the model's order; a kind this version does not
  // know is left out.
  QVector<std::pair<QString, qint64>> sections;
  QVector<std::pair<QString, QString>> references; // kind, id of each item
  QVector<QJsonArray> freeing;
  for (const QJsonValue& kindValue : answer.value(QStringLiteral("kinds")).toArray()) {
    const QJsonObject kind = kindValue.toObject();
    const QString key = kind.value(QStringLiteral("kind")).toString();
    const QString heading = kindHeading(key);
    if (heading.isEmpty()) {
      continue;
    }
    sections.append({heading, static_cast<qint64>(kind.value(QStringLiteral("bytes")).toDouble())});
    for (const QJsonValue& itemValue : kind.value(QStringLiteral("items")).toArray()) {
      const QJsonObject item = itemValue.toObject();
      Item entry;
      entry.kind = key;
      entry.id = item.value(QStringLiteral("id")).toString();
      entry.name = item.value(QStringLiteral("name")).toString();
      entry.heading = heading;
      entry.bytes = static_cast<qint64>(item.value(QStringLiteral("bytes")).toDouble());
      m_items.append(entry);
      references.append({key, entry.id});
      freeing.append(item.value(QStringLiteral("freed_by")).toArray());
    }
  }
  for (int i = 0; i < m_items.size(); ++i) {
    for (const QJsonValue& by : std::as_const(freeing[i])) {
      const QJsonObject reference = by.toObject();
      const int index = static_cast<int>(references.indexOf(
          {reference.value(QStringLiteral("kind")).toString(), reference.value(QStringLiteral("id")).toString()}));
      if (index >= 0) {
        m_items[i].freedBy.append(index);
      } else {
        // Freed by an item this window does not show: it stays.
        m_items[i].freedBy.append(i);
      }
    }
  }

  auto* layout = new QVBoxLayout(this);
  auto* buttons = new QDialogButtonBox(this);
  if (m_items.isEmpty()) {
    // The plain state: no list, only Close.
    auto* nothing = new QLabel(tr("Nothing in this design is unused: there is nothing to remove."));
    nothing->setWordWrap(true);
    layout->addWidget(nothing);
    m_cancel = buttons->addButton(QDialogButtonBox::Close);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    layout->addWidget(buttons);
    mac::styleDialogButtons(buttons);
    mac::styleDialog(this);
    qDebug().noquote() << QStringLiteral("Optimize Design opened: nothing unused");
    return;
  }

  auto* intro = new QLabel(tr("The design keeps these items, but nothing in it uses them. Removing them makes the "
                              "design file smaller; Undo brings them back."));
  intro->setWordWrap(true);
  layout->addWidget(intro);

  auto* list = new QWidget;
  auto* grid = new QGridLayout(list);
  grid->setColumnStretch(0, 1);
  int row = 0;
  int sectionIndex = -1;
  QString lastHeading;
  for (int i = 0; i < m_items.size(); ++i) {
    Item& item = m_items[i];
    if (item.heading != lastHeading) {
      lastHeading = item.heading;
      ++sectionIndex;
      auto* heading = new QLabel(item.heading);
      QFont bold = heading->font();
      bold.setBold(true);
      heading->setFont(bold);
      auto* total = new QLabel(sizeText(sections[sectionIndex].second));
      total->setFont(bold);
      total->setAlignment(Qt::AlignRight | Qt::AlignVCenter);
      grid->addWidget(heading, row, 0);
      grid->addWidget(total, row, 1);
      ++row;
    }
    // One level of items under their kinds' headings, as a grouped list
    // indents them (docs/ui-conventions.md, "Lists and trees").
    auto* holder = new QWidget;
    auto* line = new QHBoxLayout(holder);
    line->setContentsMargins(panel::kGroupedListIndentation, 0, 0, 0);
    item.check = new QCheckBox(item.name);
    item.check->setChecked(checkedAtStart(item.kind));
    line->addWidget(item.check, 1);
    auto* size = new QLabel(sizeText(item.bytes));
    size->setAlignment(Qt::AlignRight | Qt::AlignVCenter);
    setRoleStyleSheet(size, ColorRole::TextSecondary);
    if (!item.freedBy.isEmpty()) {
      QStringList names;
      for (int by : std::as_const(item.freedBy)) {
        if (by != i) {
          names << m_items[by].name;
        }
      }
      const QString note = names.isEmpty() ? tr("Something that stays uses it.")
                                           : tr("Unused once %1 is removed too.").arg(names.join(QStringLiteral(", ")));
      item.check->setToolTip(note);
      size->setToolTip(note);
    }
    grid->addWidget(holder, row, 0);
    grid->addWidget(size, row, 1);
    ++row;
    connect(item.check, &QCheckBox::toggled, this, [this, i] { checkChanged(i); });
  }
  grid->setRowStretch(row, 1);
  auto* scroll = new QScrollArea;
  scroll->setWidget(list);
  scroll->setWidgetResizable(true);
  scroll->setFrameShape(QFrame::NoFrame);
  scroll->setMinimumSize(420, 260);
  connect(scroll->verticalScrollBar(), &QScrollBar::valueChanged, this, [this] { scheduleLogPlaces(); });
  layout->addWidget(scroll, 1);

  // The bottom row: what the checked items free, then Remove and Cancel.
  auto* bottom = new QHBoxLayout;
  m_total = new QLabel;
  bottom->addWidget(m_total, 1);
  m_remove = buttons->addButton(tr("Remove"), QDialogButtonBox::AcceptRole);
  m_cancel = buttons->addButton(QDialogButtonBox::Cancel);
  connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  bottom->addWidget(buttons);
  layout->addLayout(bottom);
  mac::styleDialogButtons(buttons, m_remove, true);
  mac::styleDialog(this);

  followFreeing();
  updateTotal();
  qint64 all = 0;
  for (const Item& item : std::as_const(m_items)) {
    all += item.bytes;
  }
  qDebug().noquote() << QStringLiteral("Optimize Design opened: %1 unused items in %2 kinds, %3")
                            .arg(m_items.size())
                            .arg(sections.size())
                            .arg(sizeText(all));
  for (int i = 0; i < m_items.size(); ++i) {
    const Item& item = m_items[i];
    QString line = QStringLiteral("Optimize Design item %1/%2: %3, %4")
                       .arg(item.heading, item.name, sizeText(item.bytes),
                            item.check->isChecked() ? QStringLiteral("checked") : QStringLiteral("unchecked"));
    QStringList names;
    for (int by : item.freedBy) {
      names << (by == i ? QStringLiteral("something that stays") : m_items[by].name);
    }
    if (!names.isEmpty()) {
      line += QStringLiteral(", freed by %1").arg(names.join(QStringLiteral(", ")));
    }
    qDebug().noquote() << line;
  }
}

QJsonArray OptimizeDesignDialog::chosenItems() const {
  QJsonArray chosen;
  for (const Item& item : m_items) {
    if (item.check != nullptr && item.check->isChecked() && item.check->isEnabled()) {
      chosen.append(QJsonObject{{QStringLiteral("kind"), item.kind}, {QStringLiteral("id"), item.id}});
    }
  }
  return chosen;
}

QString OptimizeDesignDialog::chosenSize() const {
  qint64 bytes = 0;
  for (const Item& item : m_items) {
    if (item.check != nullptr && item.check->isChecked() && item.check->isEnabled()) {
      bytes += item.bytes;
    }
  }
  return sizeText(bytes);
}

void OptimizeDesignDialog::checkChanged(int index) {
  if (m_following) {
    return;
  }
  const Item& item = m_items[index];
  qDebug().noquote() << QStringLiteral("Optimize Design %1: %2")
                            .arg(item.name,
                                 item.check->isChecked() ? QStringLiteral("checked") : QStringLiteral("unchecked"));
  followFreeing();
  updateTotal();
}

void OptimizeDesignDialog::followFreeing() {
  m_following = true;
  // Until nothing changes: an item freed by one that is freed by another.
  bool changed = true;
  while (changed) {
    changed = false;
    for (int i = 0; i < m_items.size(); ++i) {
      Item& item = m_items[i];
      if (item.freedBy.isEmpty()) {
        continue;
      }
      bool available = true;
      for (int by : std::as_const(item.freedBy)) {
        const QCheckBox* check = m_items[by].check;
        available = available && by != i && check->isChecked() && check->isEnabled();
      }
      if (item.check->isEnabled() != available) {
        item.check->setEnabled(available);
        changed = true;
      }
      if (!available && item.check->isChecked()) {
        item.check->setChecked(false);
        changed = true;
      }
    }
  }
  m_following = false;
}

void OptimizeDesignDialog::updateTotal() {
  if (m_total == nullptr) {
    return;
  }
  const bool any = !chosenItems().isEmpty();
  m_total->setText(any ? tr("Frees %1").arg(chosenSize()) : tr("Nothing is checked."));
  m_remove->setEnabled(any);
  qDebug().noquote() << QStringLiteral("Optimize Design frees: %1").arg(m_total->text());
  scheduleLogPlaces();
}

void OptimizeDesignDialog::showEvent(QShowEvent* event) {
  QDialog::showEvent(event);
  m_loggedPlaces.clear();
  scheduleLogPlaces();
}

void OptimizeDesignDialog::scheduleLogPlaces() {
  TestSync::singleShot(0, this, [this] { logPlaces(); });
}

void OptimizeDesignDialog::logPlaces() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible() || parentWidget() == nullptr) {
    return;
  }
  // In the main window's coordinates, as the other logged places.
  const QPoint origin = parentWidget()->window()->mapToGlobal(QPoint(0, 0));
  const auto at = [&origin](const QWidget* widget) {
    const QPoint global = widget->mapToGlobal(widget->rect().center()) - origin;
    return QStringLiteral("%1,%2").arg(global.x()).arg(global.y());
  };
  QStringList lines;
  for (const Item& item : std::as_const(m_items)) {
    if (item.check != nullptr && item.check->isVisible() && !item.check->visibleRegion().isEmpty()) {
      lines << QStringLiteral("Optimize Design item %1 at %2").arg(item.name, at(item.check));
    }
  }
  if (m_remove != nullptr) {
    lines << QStringLiteral("Optimize Design remove at %1").arg(at(m_remove));
  }
  if (m_cancel != nullptr) {
    lines << QStringLiteral("Optimize Design %1 at %2")
                 .arg(m_remove != nullptr ? QStringLiteral("cancel") : QStringLiteral("close"), at(m_cancel));
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_loggedPlaces) {
    m_loggedPlaces = logged;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
  }
}

} // namespace mitcad
