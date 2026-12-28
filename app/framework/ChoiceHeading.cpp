// SPDX-License-Identifier: MIT
#include "ChoiceHeading.hpp"

#include <QAbstractItemModel>
#include <QBrush>
#include <QComboBox>
#include <QFont>
#include <QStandardItem>
#include <QStandardItemModel>
#include <QVariant>

#include "Theme.hpp"

namespace mitcad {
namespace {

// A row whose text colour is the theme's TextSecondary at the time it is
// asked for. The lists' delegates draw a row's own text colour also while the
// row is disabled.
class HeadingItem : public QStandardItem {
public:
  // `row`'s text, value, icon, tooltip and flags.
  explicit HeadingItem(const QStandardItem& row) : QStandardItem(row) {}

  QVariant data(int role) const override { return role == Qt::ForegroundRole ? ink() : QStandardItem::data(role); }

  void multiData(QModelRoleDataSpan roles) const override {
    QStandardItem::multiData(roles);
    for (QModelRoleData& each : roles) {
      if (each.role() == Qt::ForegroundRole) {
        each.setData(ink());
      }
    }
  }

private:
  static QVariant ink() { return QBrush(themeColor(ColorRole::TextSecondary)); }
};

} // namespace

void makeChoiceHeading(QComboBox* combo, int row) {
  auto* model = combo != nullptr ? qobject_cast<QStandardItemModel*>(combo->model()) : nullptr;
  const QStandardItem* plain = model != nullptr ? model->item(row) : nullptr;
  if (plain == nullptr) {
    return;
  }
  auto* heading = new HeadingItem(*plain);
  heading->setFlags(heading->flags() & ~(Qt::ItemIsEnabled | Qt::ItemIsSelectable));
  QFont font = combo->font();
  font.setBold(true);
  if (font.pointSizeF() > 0.0) {
    font.setPointSizeF(font.pointSizeF() * 0.9);
  }
  heading->setFont(font);
  model->setItem(row, heading); // deletes the plain one
}

} // namespace mitcad
