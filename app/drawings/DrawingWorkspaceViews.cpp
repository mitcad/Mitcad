// SPDX-License-Identifier: MIT
// Named views of 2D drafting in the Drawing workspace (mitcad#5226,
// app/COMMANDS.md "2D drafting: named views", docs/ui-conventions.md
// "Named views"): the window the Model tab or the sheet shows given with
// each command line input (`shown`, which View's Save saves), a view
// restored by View or from the sheet panel's Named views list shown on its
// own space (the Model tab for a model space view, its sheet for a paper
// space one, switching to it) as Zoom's window is, and the Model tab's
// window written as the file's active view by Export DXF. Logs "Drafting
// named view restored: <name> on the model space" (or "on sheet <n>") and
// the list's rows as "Drafting named views: Model › Detail | Sheet1 ›
// Title".
#include "DrawingWorkspace.hpp"

#include <algorithm>
#include <exception>

#include <QDebug>
#include <QFont>
#include <QFormLayout>
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QLabel>
#include <QStringList>
#include <QTabBar>
#include <QToolButton>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QVariant>

#include "../browser/DocumentHost.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"
#include "DraftingCanvas.hpp"
#include "DrawingSheetView.hpp"

namespace mitcad::drawings {
namespace {

QPointF pointOf(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  return {xy.at(0).toDouble(), xy.at(1).toDouble()};
}

QJsonArray cornersJson(const QRectF& window) {
  const QRectF w = window.normalized();
  return QJsonArray{QJsonArray{w.left(), w.top()}, QJsonArray{w.right(), w.bottom()}};
}

// The data of a view's row: its name, its sheet (-1 for the model space)
// and its window's corners.
constexpr int kViewNameRole = Qt::UserRole;
constexpr int kViewSheetRole = Qt::UserRole + 1;
constexpr int kViewWindowRole = Qt::UserRole + 2;

} // namespace

QJsonArray DrawingWorkspace::draftShownWindow() const {
  // What the Model tab shows in the drawing's units, or what the sheet
  // shows in its millimetres.
  if (m_modelShown && m_draftCanvas != nullptr && m_draftCanvas->placed()) {
    return cornersJson(m_draftCanvas->shownWindow());
  }
  if (!m_modelShown && m_sheetView != nullptr && m_sheetView->width() > 0 && m_sheetView->height() > 0) {
    return cornersJson(m_sheetView->shownSheetWindow());
  }
  return {};
}

QJsonValue DrawingWorkspace::draftActiveView() const {
  // Only a view the Model tab has shown for this drawing: otherwise the
  // file's own active view stays as it was read.
  if (m_draftCanvas == nullptr || m_draftCanvas->drawing() != m_drawing || !m_draftCanvas->placed()) {
    return QJsonValue();
  }
  const QRectF shown = m_draftCanvas->shownWindow();
  if (!(shown.width() > 0.0) || !(shown.height() > 0.0)) {
    return QJsonValue();
  }
  return cornersJson(shown);
}

void DrawingWorkspace::restoreNamedView(const QString& name, int sheet, const QRectF& window) {
  if (!isOpen() || window.isNull()) {
    return;
  }
  if (sheet < 0) {
    // On the Model tab, shown first.
    showModelSpace(true);
    m_draftCanvas->showWindow(window);
    qDebug().noquote() << QStringLiteral("Drafting named view restored: %1 on the model space").arg(name);
    return;
  }
  if (sheet >= m_tabs->count() - kFirstSheetTab) {
    return;
  }
  const bool other = sheet != m_sheet || m_modelShown;
  if (sheet != m_sheet) {
    if (!switchSheet(sheet)) {
      return; // the title block edited was refused (mitcad#6418)
    }
  } else {
    showModelSpace(false);
  }
  qDebug().noquote() << QStringLiteral("Drafting named view restored: %1 on sheet %2").arg(name).arg(sheet + 1);
  m_sheetView->showSheetWindow(window);
  m_sheetView->update();
  if (other) {
    // Once the sheet shown is laid out again.
    afterEvent([this, sheet, window] {
      if (isOpen() && !m_modelShown && m_sheet == sheet) {
        m_sheetView->showSheetWindow(window);
        m_sheetView->update();
      }
    });
  }
}

void DrawingWorkspace::addDraftViewsSection() {
  if (!isOpen()) {
    return;
  }
  QJsonObject answer;
  try {
    answer = readModel().queryObject(QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_named_views")},
                                                    {QStringLiteral("drawing"), m_drawing}});
  } catch (const std::exception& error) {
    qDebug().noquote() << QStringLiteral("Drafting named views not read: %1")
                              .arg(logname::text(QString::fromUtf8(error.what())));
    return;
  }
  const QJsonArray views = answer.value(QStringLiteral("views")).toArray();
  // A drawing without named views shows no section.
  if (views.isEmpty()) {
    return;
  }
  // Its heading folds the section, as Drawing settings' does (mitcad#5347).
  QToolButton* heading = foldingHeading(QStringLiteral("draftViewsToggle"), tr("Named views"),
                                        tr("Shows or hides the drawing's named views"));
  m_form->addRow(heading);
  const int viewsFrom = m_form->rowCount();
  // A row for each space with views, the Model tab's first and then the
  // sheets' in their order, each with its views under it by name.
  auto* list = new QTreeWidget;
  list->setObjectName(QStringLiteral("draftViewList"));
  list->setAccessibleName(tr("Named views"));
  list->setHeaderHidden(true);
  list->setColumnCount(1);
  list->setRootIsDecorated(true);
  // One level of views under their spaces' rows.
  panel::setCompactIndentation(list, panel::Indent::GroupedList);
  list->setUniformRowHeights(true);
  list->setSelectionMode(QAbstractItemView::SingleSelection);
  list->setToolTip(tr("Shows a view on its Model tab or sheet"));
  // A panel list never scrolls sideways (mitcad#5543): a long name is
  // elided, whole in its row's tooltip.
  list->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  list->setTextElideMode(Qt::ElideRight);
  list->header()->setStretchLastSection(true);
  const QJsonArray sheets = m_answer.value(QStringLiteral("sheets")).toArray();
  QStringList logged;
  int rows = 0;
  for (int space = -1; space < static_cast<int>(sheets.size()); ++space) {
    QList<QJsonObject> of;
    for (const QJsonValue& value : views) {
      const QJsonObject view = value.toObject();
      const bool paper = view.value(QStringLiteral("space")).toString() == QLatin1String("paper");
      const int sheet = paper ? view.value(QStringLiteral("sheet")).toInt(-2) : -1;
      if (sheet == space) {
        of.append(view);
      }
    }
    if (of.isEmpty()) {
      continue;
    }
    std::sort(of.begin(), of.end(), [](const QJsonObject& a, const QJsonObject& b) {
      return QString::localeAwareCompare(a.value(QStringLiteral("name")).toString(),
                                         b.value(QStringLiteral("name")).toString()) < 0;
    });
    const QString spaceName =
        space < 0 ? tr("Model") : sheets.at(space).toObject().value(QStringLiteral("name")).toString();
    auto* spaceRow = new QTreeWidgetItem(list, QStringList{spaceName});
    spaceRow->setFlags(Qt::ItemIsEnabled);
    spaceRow->setToolTip(0, spaceName);
    ++rows;
    for (const QJsonObject& view : of) {
      const QString name = view.value(QStringLiteral("name")).toString();
      auto* row = new QTreeWidgetItem(spaceRow, QStringList{name});
      row->setData(0, kViewNameRole, name);
      row->setData(0, kViewSheetRole, space);
      row->setData(0, kViewWindowRole, view.value(QStringLiteral("window")).toArray().toVariantList());
      const QString description = view.value(QStringLiteral("description")).toString();
      row->setToolTip(0, description.isEmpty() ? name : QStringLiteral("%1\n%2").arg(name, description));
      logged << QStringLiteral("%1 › %2").arg(space < 0 ? QStringLiteral("Model") : spaceName, name);
      ++rows;
    }
    spaceRow->setExpanded(true);
  }
  const QString line = QStringLiteral("Drafting named views: %1").arg(logged.join(QStringLiteral(" | ")));
  if (line != m_loggedDraftViews) {
    m_loggedDraftViews = line;
    qDebug().noquote() << line;
  }
  {
    // Its rows, up to eight before it scrolls, as the layer list.
    const int shown = std::clamp(rows, 1, 8);
    const int row = std::max(list->sizeHintForRow(0), list->fontMetrics().height() + 4);
    list->setFixedHeight(shown * row + 2 * list->frameWidth());
  }
  m_form->addRow(list);
  foldRows(heading, viewsFrom, &m_draftViewsOpen);
  // Its rows' places logged again once it is laid out (the UI tests click
  // them).
  new PlaceWatcher(list, [this] { logButtons(); });
  // A click on a view restores it; a space's row only folds.
  connect(list, &QTreeWidget::itemClicked, this, [this](QTreeWidgetItem* item, int) {
    const QString name = item->data(0, kViewNameRole).toString();
    if (name.isEmpty()) {
      return;
    }
    const int sheet = item->data(0, kViewSheetRole).toInt();
    const QVariantList corners = item->data(0, kViewWindowRole).toList();
    if (corners.size() != 2) {
      return;
    }
    const QRectF window(pointOf(QJsonValue::fromVariant(corners.at(0))),
                        pointOf(QJsonValue::fromVariant(corners.at(1))));
    // After the click's signal: showing another sheet builds the panel
    // again.
    afterEvent([this, name, sheet, window] { restoreNamedView(name, sheet, window); });
  });
}

} // namespace mitcad::drawings
