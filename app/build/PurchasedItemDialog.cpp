// SPDX-License-Identifier: MIT
#include "PurchasedItemDialog.hpp"

#include <algorithm>
#include <exception>

#include <QDialogButtonBox>
#include <QFormLayout>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QStringList>
#include <QVBoxLayout>
#include <QtLogging>

#include "../browser/DocumentHost.hpp"
#include "../framework/Command.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/IdleCall.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../mcp/LogNames.hpp"
#include "../platform/MacDialogs.hpp"

namespace mitcad::build {
namespace {

// The model's reason as a sentence of the dialog: "Could not add the
// purchased item: the quantity has a unit; …."
QString sentence(const QString& start, const QString& reason) {
  QString text = start.arg(reason.trimmed());
  if (!text.endsWith(QLatin1Char('.'))) {
    text += QLatin1Char('.');
  }
  return text;
}

// A field of the dialog: its label with its key, its tooltip and its name
// for the UI tests.
QLineEdit* addField(QFormLayout* form, const QString& label, const QString& name, const QString& value,
                    const QString& toolTip, const QString& placeholder = QString()) {
  auto* field = new QLineEdit(value);
  field->setObjectName(name);
  field->setToolTip(toolTip);
  field->setPlaceholderText(placeholder);
  auto* caption = new QLabel(label);
  caption->setBuddy(field);
  form->addRow(caption, field);
  return field;
}

} // namespace

PurchasedItemDialog::PurchasedItemDialog(DocumentHost& host, const QJsonObject& item, QWidget* parent)
    : QDialog(parent), m_host(host), m_editing(!item.isEmpty()) {
  setObjectName(QStringLiteral("purchasedItemDialog"));
  setWindowTitle(m_editing ? tr("Edit Purchased Item") : tr("Add Purchased Item"));
  if (m_editing) {
    m_before = purchasedItemFields(item);
  } else {
    m_before.quantity = QStringLiteral("1");
  }
  auto* layout = new QVBoxLayout(this);
  auto* intro = new QLabel(tr("Something bought that the design does not model, such as grease, paint or a fluid: "
                              "a row of the Bill of Materials after the components."));
  intro->setWordWrap(true);
  layout->addWidget(intro);
  auto* form = new QFormLayout;
  m_designation = addField(form, tr("&Designation:"), QStringLiteral("purchasedItemDesignation"), m_before.designation,
                           tr("What the row of the Bill of Materials names; a mass or volume goes here too"),
                           tr("Grease EP2, 400 g cartridge"));
  m_quantity = addField(form, tr("&Quantity:"), QStringLiteral("purchasedItemQuantity"), m_before.quantity,
                        tr("How many, a count without a unit: a number or an expression of parameters"),
                        tr("1, or an expression such as Cells * 4"));
  m_length = addField(form, tr("&Length:"), QStringLiteral("purchasedItemLength"), m_before.length,
                      tr("Optional: the length each is cut to, as a length or an expression"), tr("Optional"));
  m_supplier = addField(form, tr("&Supplier:"), QStringLiteral("purchasedItemSupplier"), m_before.supplier,
                        tr("Where it is bought"));
  m_partNumber = addField(form, tr("Part &Number:"), QStringLiteral("purchasedItemPartNumber"), m_before.partNumber,
                          tr("The number it is ordered by"));
  m_productPage = addField(form, tr("Product &Page:"), QStringLiteral("purchasedItemProductPage"),
                           m_before.productPage, tr("A web page of the product, opened from the Bill of Materials"),
                           tr("https://"));
  layout->addLayout(form);
  // The model's refusal, in its own words, until the fields change.
  m_problem = new QLabel;
  m_problem->setObjectName(QStringLiteral("purchasedItemProblem"));
  m_problem->setWordWrap(true);
  m_problem->setTextFormat(Qt::PlainText);
  m_problem->setStyleSheet(QStringLiteral("color: %1").arg(noticeColor(NoticeLevel::Error, palette()).name()));
  m_problem->setVisible(false);
  layout->addWidget(m_problem);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  m_ok = buttons->button(QDialogButtonBox::Ok);
  m_ok->setText(m_editing ? tr("OK") : tr("Add"));
  m_ok->setObjectName(QStringLiteral("purchasedItemOk"));
  mac::styleDialogButtons(buttons, m_ok);
  layout->addWidget(buttons);
  connect(buttons, &QDialogButtonBox::accepted, this, &PurchasedItemDialog::apply);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  for (QLineEdit* field : {m_designation, m_quantity, m_length, m_supplier, m_partNumber, m_productPage}) {
    connect(field, &QLineEdit::textEdited, this, [this] { m_problem->setVisible(false); });
  }
  resize(std::max(sizeHint().width(), 460), sizeHint().height());
  m_designation->setFocus();
  qInfo().noquote() << (m_editing ? QStringLiteral("Purchased item dialog: edit %1").arg(m_before.designation)
                                  : QStringLiteral("Purchased item dialog: add"));
  mac::styleDialog(this);
}

PurchasedItemFields PurchasedItemDialog::fields() const {
  PurchasedItemFields now;
  now.designation = m_designation->text();
  now.quantity = m_quantity->text();
  now.length = m_length->text();
  now.supplier = m_supplier->text();
  now.partNumber = m_partNumber->text();
  now.productPage = m_productPage->text();
  return now;
}

void PurchasedItemDialog::showProblem(const QString& message) {
  m_problem->setText(message);
  m_problem->setVisible(true);
  qInfo().noquote() << QStringLiteral("Purchased item refused: %1").arg(logname::text(message));
}

void PurchasedItemDialog::apply() {
  const PurchasedItemFields now = fields();
  const QJsonObject command = m_editing ? editPurchasedItemCommand(m_before, now) : addPurchasedItemCommand(now);
  if (command.isEmpty()) {
    // Nothing changed: no undo step.
    m_done = m_before.designation;
    accept();
    return;
  }
  if (!m_host.canChangeModel()) {
    showProblem(m_host.changeBlockedReason());
    return;
  }
  m_ok->setEnabled(false);
  const QString name = now.designation.trimmed().isEmpty() ? m_before.designation : now.designation.trimmed();
  // The model refreshes the window: not while the button still handles its
  // click.
  afterEventWhenIdle(m_host, this, [this, command, name] {
    m_ok->setEnabled(true);
    if (m_host.runModelCommand(command)) {
      m_done = name;
      QStringList changed;
      for (auto it = command.constBegin(); it != command.constEnd(); ++it) {
        // An added item's empty fields left out; an edit's emptied ones
        // named.
        if (it.key() != QStringLiteral("cmd") && it.key() != QStringLiteral("designation") &&
            (m_editing || !it.value().toString().isEmpty())) {
          changed << QStringLiteral("%1 %2").arg(it.key(), it.value().toString());
        }
      }
      qInfo().noquote() << (m_editing ? QStringLiteral("Purchased item edited: %1: %2")
                                            .arg(m_before.designation, changed.join(QStringLiteral(", ")))
                                      : QStringLiteral("Purchased item added: %1: %2")
                                            .arg(name, changed.join(QStringLiteral(", "))));
      accept();
      return;
    }
    const QString reason = m_host.lastCancelled() ? tr("it was canceled") : modelMessage(m_host.lastError());
    showProblem(sentence(m_editing ? tr("Could not change the purchased item: %1")
                                   : tr("Could not add the purchased item: %1"),
                         reason));
  });
}

QJsonArray designPurchasedItems(const CommandContext& model, QJsonValue* root) {
  try {
    const QJsonObject answer = model.queryObject({{QStringLiteral("query"), QStringLiteral("purchased_items")}});
    if (root != nullptr) {
      *root = answer.value(QStringLiteral("component"));
    }
    return answer.value(QStringLiteral("items")).toArray();
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Purchased items not read: %1")
                                .arg(logname::text(QString::fromUtf8(error.what())));
  }
  return {};
}

bool addPurchasedItem(DocumentHost& host, QWidget* parent) {
  if (!host.canChangeModel()) {
    host.showStatus(host.changeBlockedReason(), NoticeLevel::Warning);
    return false;
  }
  PurchasedItemDialog dialog(host, QJsonObject(), parent);
  prepareModal(&dialog);
  return execDialog(&dialog) == QDialog::Accepted && !dialog.designation().isEmpty();
}

bool editPurchasedItem(DocumentHost& host, QWidget* parent, const QString& designation) {
  if (!host.canChangeModel()) {
    host.showStatus(host.changeBlockedReason(), NoticeLevel::Warning);
    return false;
  }
  const QJsonObject item = purchasedItemNamed(designPurchasedItems(host.model()), designation);
  if (item.isEmpty()) {
    host.showStatus(QObject::tr("The design has no purchased item %1.").arg(designation), NoticeLevel::Warning);
    return false;
  }
  PurchasedItemDialog dialog(host, item, parent);
  prepareModal(&dialog);
  return execDialog(&dialog) == QDialog::Accepted;
}

bool removePurchasedItem(DocumentHost& host, const QString& designation) {
  if (!host.canChangeModel()) {
    host.showStatus(host.changeBlockedReason(), NoticeLevel::Warning);
    return false;
  }
  const bool done = host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("remove_purchased_item")},
                                          {QStringLiteral("designation"), designation}});
  qInfo().noquote() << (done ? QStringLiteral("Purchased item removed: %1").arg(designation)
                             : QStringLiteral("Purchased item not removed: %1: %2")
                                   .arg(designation, logname::text(modelMessage(host.lastError()))));
  return done;
}

CommandDef purchasedItemCommand(DocumentHost& host, QWidget* window) {
  CommandDef def;
  def.id = QStringLiteral("build.purchased_item");
  def.name = QObject::tr("Add Purchased Item…");
  def.icon = QStringLiteral("parts-list");
  def.tooltip = QObject::tr("Adds something bought but not modeled, such as grease, to the Bill of Materials");
  def.keywords = {QStringLiteral("purchased"), QStringLiteral("buy"),     QStringLiteral("bought"),
                  QStringLiteral("consumable"), QStringLiteral("grease"), QStringLiteral("paint"),
                  QStringLiteral("fluid"),     QStringLiteral("oil"),     QStringLiteral("virtual"),
                  QStringLiteral("phantom"),   QStringLiteral("bom"),     QStringLiteral("bill of materials"),
                  QStringLiteral("parts list"), QStringLiteral("part number")};
  def.kind = CommandDef::Kind::Action;
  def.run = [&host, window] { addPurchasedItem(host, window); };
  return def;
}

} // namespace mitcad::build
