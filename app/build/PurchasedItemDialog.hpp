// SPDX-License-Identifier: MIT
#pragma once

// Add Purchased Item… and Edit Purchased Item… (mitcad#5005, app/COMMANDS.md
// "Purchased items in the application"): a dialog of an item's Designation,
// Quantity, Length, Supplier, Part Number and Product Page whose OK runs
// add_purchased_item or edit_purchased_item as one undo step and shows the
// model's refusal in its own words, staying open. Opened by the command
// Add Purchased Item… (Command Search), the Bill of Materials window's
// button and row menu, and the Browser's Purchased Items folder. The fields
// and commands are PurchasedItems.hpp.

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include "PurchasedItems.hpp"

class QLabel;
class QLineEdit;
class QPushButton;

namespace mitcad {

class CommandContext;
class DocumentHost;
struct CommandDef;

namespace build {

class PurchasedItemDialog : public QDialog {
  Q_OBJECT

public:
  // Adds an item (`item` empty) or edits `item`, an item of the
  // `purchased_items` query, in the design of `host`.
  PurchasedItemDialog(DocumentHost& host, const QJsonObject& item, QWidget* parent = nullptr);

  // The designation of the item added or edited, once OK was taken.
  QString designation() const { return m_done; }

private:
  PurchasedItemFields fields() const;
  // OK: the command run once the model is idle; the dialog closes when the
  // model took it (or when nothing changed), else shows why not.
  void apply();
  void showProblem(const QString& message);

  DocumentHost& m_host;
  bool m_editing = false;
  PurchasedItemFields m_before;
  QString m_done;
  QLineEdit* m_designation = nullptr;
  QLineEdit* m_quantity = nullptr;
  QLineEdit* m_length = nullptr;
  QLineEdit* m_supplier = nullptr;
  QLineEdit* m_partNumber = nullptr;
  QLineEdit* m_productPage = nullptr;
  QLabel* m_problem = nullptr;
  QPushButton* m_ok = nullptr;
};

// The design's own purchased items (the `purchased_items` query's `items`)
// and, in `root`, the root component's uid the query names; empty when the
// model cannot list them.
QJsonArray designPurchasedItems(const CommandContext& model, QJsonValue* root = nullptr);

// Add Purchased Item… over `parent`: true when an item was added.
bool addPurchasedItem(DocumentHost& host, QWidget* parent);
// Edit Purchased Item… of the design's item `designation`: true when it
// changed. Says in the status bar when the design has no such item.
bool editPurchasedItem(DocumentHost& host, QWidget* parent, const QString& designation);
// Removes the design's item `designation` (remove_purchased_item, one undo
// step); false, with the model's reason shown, when refused.
bool removePurchasedItem(DocumentHost& host, const QString& designation);

// The command Add Purchased Item… (`build.purchased_item`), found by
// Command Search.
CommandDef purchasedItemCommand(DocumentHost& host, QWidget* window);

} // namespace build
} // namespace mitcad
