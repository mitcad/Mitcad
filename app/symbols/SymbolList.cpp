// SPDX-License-Identifier: MIT
#include "SymbolList.hpp"

#include <algorithm>
#include <utility>

#include <QEvent>
#include <QSettings>

#include "../framework/UiSizes.hpp"
#include "SymbolPicture.hpp"
#include "SymbolTexts.hpp"

namespace mitcad::symbols {

namespace {

constexpr int kSymbolRole = Qt::UserRole + 1;
constexpr int kPicturedRole = Qt::UserRole + 2;
constexpr int kPicture = 40;
// Pictures drawn at a time: the window keeps answering between.
constexpr int kAtOnce = 6;
constexpr int kRecent = 20;
const QString kRecentKey = QStringLiteral("symbols/recent");

} // namespace

QString symbolKey(const QJsonObject& symbol) {
  return symbol.value(QStringLiteral("library")).toString() + QLatin1Char(':') +
         symbol.value(QStringLiteral("id")).toString();
}

QStringList recentSymbols() { return QSettings().value(kRecentKey).toStringList(); }

void rememberSymbol(const QString& key) {
  QStringList recent = recentSymbols();
  recent.removeAll(key);
  recent.prepend(key);
  while (recent.size() > kRecent) {
    recent.removeLast();
  }
  QSettings().setValue(kRecentKey, recent);
}

QJsonObject findSymbols(const SymbolQuery& query, const QString& text, const QString& library, int limit) {
  QJsonObject ask{{QStringLiteral("query"), QStringLiteral("symbols")},
                  {QStringLiteral("text"), text},
                  {QStringLiteral("shown"), shownSymbolTexts()},
                  {QStringLiteral("used"), QJsonArray::fromStringList(recentSymbols())}};
  if (!library.isEmpty()) {
    ask.insert(QStringLiteral("libraries"), QJsonArray{library});
  }
  if (limit > 0) {
    ask.insert(QStringLiteral("limit"), limit);
  }
  return query ? query(ask) : QJsonObject();
}

SymbolList::SymbolList(SymbolQuery query, QWidget* parent) : QListWidget(parent), m_query(std::move(query)) {
  setIconSize(uiIconSize(kPicture, kPicture));
  setUniformItemSizes(true);
  setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  setTextElideMode(Qt::ElideRight);
  m_painting.setSingleShot(true);
  m_painting.setInterval(0);
  connect(&m_painting, &QTimer::timeout, this, &SymbolList::paintSome);
  const auto choose = [this](const QListWidgetItem* item) {
    if (item != nullptr) {
      emit chosen(item->data(kSymbolRole).toJsonObject());
    }
  };
  connect(this, &QListWidget::itemClicked, this, choose);
}

void SymbolList::showSymbols(const QJsonArray& symbols) {
  clear();
  QPixmap blank(iconSize());
  blank.fill(Qt::transparent);
  for (const QJsonValue& value : symbols) {
    const QJsonObject symbol = value.toObject();
    const QString name = shownSymbolText(symbol.value(QStringLiteral("name")).toString());
    QStringList under;
    const QString group = shownSymbolGroup(symbol.value(QStringLiteral("group")).toString());
    under << (group.isEmpty() ? symbolLibraryTitle(symbol.value(QStringLiteral("library")).toString()) : group);
    if (symbol.value(QStringLiteral("size")).toString() == QLatin1String("paper")) {
      under << tr("Paper Size");
    }
    const QString detail = under.join(QStringLiteral(" · "));
    auto* item = new QListWidgetItem(QIcon(blank), name + QLatin1Char('\n') + detail, this);
    item->setToolTip(name + QLatin1Char('\n') +
                     symbolLibraryTitle(symbol.value(QStringLiteral("library")).toString()) +
                     QStringLiteral(" · ") + detail);
    item->setData(kSymbolRole, symbol);
    item->setData(kPicturedRole, false);
  }
  if (count() > 0) {
    setCurrentRow(0);
    m_painting.start();
  }
}

QJsonObject SymbolList::currentSymbol() const {
  const QListWidgetItem* item = currentItem();
  return item != nullptr ? item->data(kSymbolRole).toJsonObject() : QJsonObject();
}

QStringList SymbolList::names() const {
  QStringList out;
  for (int row = 0; row < count(); ++row) {
    out << item(row)->text().section(QLatin1Char('\n'), 0, 0);
  }
  return out;
}

void SymbolList::step(int by) {
  if (count() > 0) {
    setCurrentRow(std::clamp(currentRow() + by, 0, count() - 1));
  }
}

void SymbolList::changeEvent(QEvent* event) {
  if (event->type() == QEvent::PaletteChange && !m_pictures.isEmpty()) {
    // The theme changed: the ink with it.
    m_pictures.clear();
    for (int row = 0; row < count(); ++row) {
      item(row)->setData(kPicturedRole, false);
    }
    m_painting.start();
  }
  QListWidget::changeEvent(event);
}

void SymbolList::paintSome() {
  // From the first row in sight on, then the others.
  const QListWidgetItem* top = itemAt(viewport()->rect().topLeft() + QPoint(4, 4));
  const int first = top != nullptr ? row(top) : 0;
  int left = kAtOnce;
  for (int i = 0; i < count(); ++i) {
    QListWidgetItem* each = item((first + i) % count());
    if (each->data(kPicturedRole).toBool()) {
      continue;
    }
    if (left == 0) {
      m_painting.start();
      return;
    }
    const QJsonObject symbol = each->data(kSymbolRole).toJsonObject();
    const QString key = symbolKey(symbol);
    const QString kept = key + QLatin1Char('@') + QString::number(symbol.value(QStringLiteral("version")).toInt());
    auto it = m_pictures.constFind(kept);
    if (it == m_pictures.cend()) {
      const QJsonObject picture = m_query ? m_query({{QStringLiteral("query"), QStringLiteral("symbol_picture")},
                                                     {QStringLiteral("symbol"), key},
                                                     {QStringLiteral("pixels"), iconSize().width()}})
                                          : QJsonObject();
      it = m_pictures.insert(kept, symbolIcon(picture, iconSize(), this));
      --left;
    }
    each->setIcon(it.value());
    each->setData(kPicturedRole, true);
  }
}

} // namespace mitcad::symbols
