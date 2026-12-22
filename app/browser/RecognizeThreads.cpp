// SPDX-License-Identifier: MIT
#include "RecognizeThreads.hpp"

#include <exception>
#include <utility>

#include <QComboBox>
#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QLabel>
#include <QListWidget>
#include <QListWidgetItem>
#include <QPushButton>
#include <QSignalBlocker>
#include <QStringList>
#include <QVBoxLayout>
#include <QVariant>
#include <QVector>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/ModelMessages.hpp"
#include "DocumentHost.hpp"

namespace mitcad {
namespace {

struct Text {
  Q_DECLARE_TR_FUNCTIONS(RecognizeThreads)
};

QString millimeters(double value) {
  return Text::tr("%1 mm").arg(QString::number(value, 'f', value < 10.0 ? 2 : 1));
}

// One thread's row: what the query said and the size chosen for it.
struct Row {
  QJsonObject thread;
  QJsonArray sizes;
  // The chosen size's index in `sizes`; -1 while none is chosen.
  int size = -1;
  bool usable = false;
};

} // namespace

QString recognizeThreadsText() { return Text::tr("Recognize Threads…"); }

QString recognizedThreadText(const QJsonObject& thread) {
  const bool internal = thread.value(QStringLiteral("internal")).toBool();
  const QString status = thread.value(QStringLiteral("status")).toString();
  const QString length = millimeters(thread.value(QStringLiteral("length")).toDouble());
  const QString pitch = millimeters(thread.value(QStringLiteral("pitch")).toDouble());
  QString text;
  if (status == QStringLiteral("matched")) {
    const QString designation = thread.value(QStringLiteral("designation")).toString();
    text = internal ? Text::tr("%1 internal thread, %2 long").arg(designation, length)
                    : Text::tr("%1 external thread, %2 long").arg(designation, length);
  } else if (status == QStringLiteral("ambiguous")) {
    text = internal ? Text::tr("Internal thread of pitch %1, %2 long: choose its size").arg(pitch, length)
                    : Text::tr("External thread of pitch %1, %2 long: choose its size").arg(pitch, length);
  } else {
    const QString major = millimeters(thread.value(QStringLiteral("major_diameter")).toDouble());
    text = internal ? Text::tr("Internal thread of Ø%1 and pitch %2: no size of the thread table fits")
                          .arg(major, pitch)
                    : Text::tr("External thread of Ø%1 and pitch %2: no size of the thread table fits")
                          .arg(major, pitch);
  }
  if (!thread.value(QStringLiteral("right_handed")).toBool(true)) {
    text = Text::tr("%1, left-hand").arg(text);
  }
  const QJsonArray problems = thread.value(QStringLiteral("problems")).toArray();
  if (!problems.isEmpty()) {
    text = Text::tr("%1 (cannot be converted: %2)").arg(text, modelMessage(problems.first().toString()));
  }
  return text;
}

void recognizeThreads(DocumentHost& host, QWidget* parent, const QString& body, const QString& bodyName) {
  if (!host.canChangeModel()) {
    const QString readOnly = host.readOnlyReason();
    host.showStatus(readOnly.isEmpty() ? host.changeBlockedReason() : readOnly, NoticeLevel::Error);
    return;
  }
  QJsonObject found;
  try {
    found = host.model().queryObject(
        {{QStringLiteral("query"), QStringLiteral("recognize_threads")}, {QStringLiteral("body"), body}});
  } catch (const std::exception& e) {
    const QString error = QString::fromUtf8(e.what());
    qDebug().noquote() << QStringLiteral("Recognize Threads in %1 refused: %2").arg(body, error);
    host.showStatus(Text::tr("Could not recognize threads in %1: %2").arg(bodyName, modelMessage(error)),
                    NoticeLevel::Warning);
    return;
  }
  const QJsonArray threads = found.value(QStringLiteral("threads")).toArray();
  qDebug().noquote() << QStringLiteral("Recognize Threads in %1: %2 thread(s)").arg(body).arg(threads.size());
  if (threads.isEmpty()) {
    host.showStatus(Text::tr("No modeled threads found in %1.").arg(bodyName), NoticeLevel::Information);
    return;
  }

  QVector<Row> rows;
  for (const QJsonValue& value : threads) {
    Row row;
    row.thread = value.toObject();
    row.sizes = row.thread.value(QStringLiteral("sizes")).toArray();
    row.usable = row.thread.value(QStringLiteral("problems")).toArray().isEmpty() && !row.sizes.isEmpty();
    if (row.thread.value(QStringLiteral("status")).toString() == QStringLiteral("matched")) {
      row.size = 0;
    }
    rows.append(row);
  }

  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("recognize threads"));
  dialog.setWindowTitle(Text::tr("Recognize Threads"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* intro = new QLabel(Text::tr("Threads modeled as grooves in %1. Checked threads become cosmetic threads: "
                                    "the grooves are replaced by the plain hole or shaft, and the imported "
                                    "body stays as it was before the conversion.")
                               .arg(bodyName),
                           &dialog);
  intro->setTextFormat(Qt::PlainText);
  intro->setWordWrap(true);
  layout->addWidget(intro);
  auto* list = new QListWidget(&dialog);
  list->setObjectName(QStringLiteral("threads"));
  layout->addWidget(list);
  auto* form = new QFormLayout;
  auto* sizes = new QComboBox(&dialog);
  sizes->setObjectName(QStringLiteral("size"));
  form->addRow(Text::tr("Size"), sizes);
  layout->addLayout(form);
  auto* buttons = new QDialogButtonBox(&dialog);
  QPushButton* convert = buttons->addButton(Text::tr("Convert"), QDialogButtonBox::AcceptRole);
  buttons->addButton(QDialogButtonBox::Cancel);
  convert->setDefault(true);
  layout->addWidget(buttons);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);

  for (const Row& row : std::as_const(rows)) {
    auto* item = new QListWidgetItem(recognizedThreadText(row.thread), list);
    Qt::ItemFlags flags = Qt::ItemIsSelectable | Qt::ItemIsEnabled;
    if (row.usable) {
      flags |= Qt::ItemIsUserCheckable;
    }
    item->setFlags(flags);
    item->setData(Qt::CheckStateRole,
                  row.usable ? QVariant(row.size >= 0 ? Qt::Checked : Qt::Unchecked) : QVariant());
  }

  // Convert needs a checked thread, each checked one with a size.
  const auto refresh = [&rows, list, convert] {
    int checked = 0;
    bool sized = true;
    for (int i = 0; i < list->count(); ++i) {
      if (list->item(i)->checkState() == Qt::Checked) {
        ++checked;
        sized = sized && rows.at(i).size >= 0;
      }
    }
    convert->setEnabled(checked > 0 && sized);
  };
  // The current row's sizes in the Size list, its faces selected as its
  // preview.
  const auto show = [&rows, &host, body, list, sizes, refresh](int index) {
    const QSignalBlocker blocker(sizes);
    sizes->clear();
    if (index < 0 || index >= rows.size()) {
      sizes->setEnabled(false);
      return;
    }
    const Row& row = rows.at(index);
    if (row.size < 0) {
      sizes->addItem(Text::tr("Choose a size"));
    }
    for (const QJsonValue& size : row.sizes) {
      sizes->addItem(size.toObject().value(QStringLiteral("designation")).toString());
    }
    sizes->setCurrentIndex(row.size < 0 ? 0 : row.size);
    sizes->setEnabled(row.usable && row.sizes.size() > 1);
    Selection faces;
    for (const QJsonValue& face : row.thread.value(QStringLiteral("faces")).toArray()) {
      SelectionItem item;
      item.kind = SelectKind::Face;
      item.owner = body;
      item.name = face.toString();
      faces.append(item);
    }
    host.pickItems(faces);
    refresh();
  };
  QObject::connect(list, &QListWidget::currentRowChanged, &dialog, show);
  QObject::connect(list, &QListWidget::itemChanged, &dialog, [refresh](QListWidgetItem*) { refresh(); });
  QObject::connect(sizes, qOverload<int>(&QComboBox::currentIndexChanged), &dialog,
                   [&rows, list, sizes, refresh](int chosen) {
                     const int index = list->currentRow();
                     if (index < 0 || index >= rows.size() || chosen < 0) {
                       return;
                     }
                     Row& row = rows[index];
                     const int offset = row.size < 0 ? 1 : 0;
                     if (chosen - offset < 0) {
                       return;
                     }
                     row.size = chosen - offset;
                     if (offset == 1) {
                       // The placeholder goes once a size is chosen.
                       const QSignalBlocker blocker(sizes);
                       sizes->removeItem(0);
                       sizes->setCurrentIndex(row.size);
                     }
                     if (row.usable) {
                       list->item(index)->setCheckState(Qt::Checked);
                     }
                     refresh();
                   });
  list->setCurrentRow(0);
  show(0);

  prepareModal(&dialog);
  const bool accepted = execDialog(&dialog) == QDialog::Accepted;
  // The preview's selection goes either way.
  host.pickItems({});
  if (!accepted) {
    qDebug().noquote() << QStringLiteral("Recognize Threads in %1 cancelled").arg(body);
    return;
  }
  QJsonArray picks;
  QStringList designations;
  for (int i = 0; i < list->count(); ++i) {
    const Row& row = rows.at(i);
    if (list->item(i)->checkState() != Qt::Checked || row.size < 0 || row.size >= row.sizes.size()) {
      continue;
    }
    const QJsonObject size = row.sizes.at(row.size).toObject();
    picks.append(QJsonObject{{QStringLiteral("index"), row.thread.value(QStringLiteral("index"))},
                             {QStringLiteral("standard"), size.value(QStringLiteral("standard"))},
                             {QStringLiteral("designation"), size.value(QStringLiteral("designation"))}});
    designations << size.value(QStringLiteral("designation")).toString();
  }
  if (picks.isEmpty()) {
    return;
  }
  QJsonObject result;
  if (!host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("convert_threads")},
                             {QStringLiteral("body"), body},
                             {QStringLiteral("threads"), picks}},
                            &result)) {
    qDebug().noquote() << QStringLiteral("Convert Threads in %1 refused: %2").arg(body, host.lastError());
    return;
  }
  const int converted = static_cast<int>(result.value(QStringLiteral("converted")).toArray().size());
  qInfo().noquote() << QStringLiteral("Converted %1 thread(s) of %2: %3")
                           .arg(converted)
                           .arg(body, designations.join(QStringLiteral(", ")));
  host.showStatus(Text::tr("%n thread(s) converted to cosmetic threads.", nullptr, converted),
                  NoticeLevel::Information);
}

} // namespace mitcad
