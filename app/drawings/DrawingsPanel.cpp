// SPDX-License-Identifier: MIT
#include "DrawingsPanel.hpp"

#include <algorithm>
#include <utility>

#include <QAbstractItemDelegate>
#include <QEvent>
#include <QFont>
#include <QHeaderView>
#include <QHelpEvent>
#include <QJsonObject>
#include <QMenu>
#include <QMouseEvent>
#include <QPushButton>
#include <QScrollBar>
#include <QSet>
#include <QSignalBlocker>
#include <QStringList>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>
#include <QToolTip>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QVBoxLayout>
#include <QtLogging>

#include "DrawingTools.hpp"
#include "StaleView.hpp"
#include "browser/BrowserPreferences.hpp"
#include "browser/BrowserRows.hpp"
#include "framework/Diagnostics.hpp"
#include "framework/Dialogs.hpp"
#include "framework/InputTurn.hpp"
#include "framework/NoticeLevel.hpp"
#include "framework/PanelTree.hpp"
#include "framework/PlaceWatcher.hpp"
#include "framework/TestSync.hpp"
#include "framework/Theme.hpp"
#include "framework/UiSizes.hpp"

namespace mitcad::drawings {
namespace {

// Clear of the Browser's row roles (browser/BrowserRows.hpp, Qt::UserRole
// + 1 to + 17), which its delegate paints from.
constexpr int kDrawingRole = Qt::UserRole + 32;
constexpr int kSheetRole = Qt::UserRole + 33;
constexpr int kComponentRole = Qt::UserRole + 34;
constexpr int kNameRole = Qt::UserRole + 35;
constexpr int kComponentIdRole = Qt::UserRole + 36;
constexpr int kKindRole = Qt::UserRole + 37;
constexpr int kViewRole = Qt::UserRole + 38;
constexpr int kAnnotationRole = Qt::UserRole + 39;
// A sketch's row (mitcad#5811).
constexpr int kSketchRole = Qt::UserRole + 40;

const QString kRoot = QStringLiteral("C0");

// A view's name in the rows, as its panel's title has it ("Section View 2"),
// with a section's or a detail's letter. A model space view (mitcad#5591,
// the row's `model_space`) is "Model Space View 1", as its panel names it:
// `number` is its own (mitcad#6105), every other view's its id.
QString viewName(const QString& type, int number, const QString& letter, bool modelSpace) {
  const QString kind = modelSpace                            ? DrawingsPanel::tr("Model Space View")
                       : type == QStringLiteral("base")      ? DrawingsPanel::tr("Base View")
                       : type == QStringLiteral("projected") ? DrawingsPanel::tr("Projected View")
                       : type == QStringLiteral("section")   ? DrawingsPanel::tr("Section View")
                       // Square to an edge of its parent (mitcad#5184).
                       : type == QStringLiteral("auxiliary") ? DrawingsPanel::tr("Auxiliary View")
                       // A view of a linked design's drawing (mitcad#3661).
                       : type == QStringLiteral("linked") ? DrawingsPanel::tr("Linked View")
                                                          : DrawingsPanel::tr("Detail View");
  const QString name = DrawingsPanel::tr("%1 %2").arg(kind).arg(number);
  if (letter.isEmpty()) {
    return name;
  }
  return type == QStringLiteral("section") ? DrawingsPanel::tr("%1 (%2-%2)").arg(name, letter)
                                           : DrawingsPanel::tr("%1 (%2)").arg(name, letter);
}

void setGray(QTreeWidgetItem* row, bool gray) {
  row->setData(0, browserRows::kTextRole, gray ? QVariant(static_cast<int>(ColorRole::TextHidden)) : QVariant());
}

} // namespace

DrawingsPanel::DrawingsPanel(Hooks hooks, QWidget* parent) : QWidget(parent), m_hooks(std::move(hooks)) {
  setObjectName(QStringLiteral("drawingsPanel"));
  auto* column = new QVBoxLayout(this);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(6);
  m_list = new QTreeWidget;
  m_list->setObjectName(QStringLiteral("drawingsList"));
  m_list->setHeaderHidden(true);
  m_list->setColumnCount(1);
  m_list->setRootIsDecorated(true);
  // The drawings fold over their sheets, the sheets over their views, the
  // views over theirs and their annotations (mitcad#2620).
  panel::setCompactIndentation(m_list, panel::Indent::Tree);
  m_list->setFrameShape(QFrame::NoFrame);
  m_list->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  m_list->setTextElideMode(Qt::ElideRight);
  m_list->setEditTriggers(QAbstractItemView::NoEditTriggers);
  m_list->setSelectionMode(QAbstractItemView::SingleSelection);
  m_list->setContextMenuPolicy(Qt::CustomContextMenu);
  m_list->setMouseTracking(true);
  // The Browser's rows: its icon size, selection band, gray for what is
  // hidden and Show eye where Preferences › Display › Browser Show eye puts
  // it.
  m_list->setIconSize(uiIconSize(18, 18));
  m_delegate = browserRows::installDelegate(m_list);
  browserRows::setEyeRight(m_delegate, browserEyePlace() == BrowserControlPlace::Right);
  connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::controlPlacesChanged, this, [this] {
    browserRows::setEyeRight(m_delegate, browserEyePlace() == BrowserControlPlace::Right);
    m_list->viewport()->update();
  });
  m_list->viewport()->installEventFilter(this);
  column->addWidget(m_list, 1);
  m_add = new QPushButton(tr("+ Drawing"));
  m_add->setObjectName(QStringLiteral("drawingsAdd"));
  m_add->setToolTip(tr("Adds a drawing of the design and opens its sheet"));
  m_add->setAutoDefault(false);
  column->addWidget(m_add, 0, Qt::AlignLeft);

  connect(m_list, &QTreeWidget::itemClicked, this, [this](QTreeWidgetItem* item, int) { chosen(item); });
  connect(m_list, &QTreeWidget::itemActivated, this, [this](QTreeWidgetItem* item, int) { chosen(item); });
  connect(m_list, &QTreeWidget::customContextMenuRequested, this, &DrawingsPanel::contextMenu);
  // A sketch's row double-clicked: edited on the sheet (mitcad#5811).
  connect(m_list, &QTreeWidget::itemDoubleClicked, this, [this](QTreeWidgetItem* item, int) {
    if (kindOf(item) == Kind::Sketch) {
      editSketch(item);
    }
  });
  connect(m_list, &QTreeWidget::itemChanged, this, [this](QTreeWidgetItem* item, int) {
    if (m_building || kindOf(item) != Kind::Drawing) {
      return;
    }
    const QString name = item->text(0).trimmed();
    if (!name.isEmpty() && name != item->data(0, kNameRole).toString() && m_hooks.rename) {
      // After the editor closed: the model's change makes the rows anew.
      const QString drawing = drawingOf(item);
      TestSync::singleShot(0, this, onceReadable(this, [this, drawing, name] { m_hooks.rename(drawing, name); }));
    }
  });
  // An edit ended (taken or cancelled): the rows as the model has them,
  // a component's drawing named with its component again.
  connect(m_list->itemDelegate(), &QAbstractItemDelegate::closeEditor, this, [this] {
    TestSync::singleShot(0, this, [this] {
      const QSignalBlocker blocker(m_list);
      for (int i = 0; i < m_list->topLevelItemCount(); ++i) {
        QTreeWidgetItem* item = m_list->topLevelItem(i);
        const QString component = item->data(0, kComponentRole).toString();
        const QString name = item->data(0, kNameRole).toString();
        item->setFlags(item->flags() & ~Qt::ItemIsEditable);
        item->setText(0, component.isEmpty() ? name : tr("%1 (%2)").arg(name, component));
      }
    });
  });
  // Folded or unfolded by hand: kept across the rebuilds.
  const auto folded = [this](QTreeWidgetItem* item, bool expanded) {
    if (!m_building) {
      m_expanded.insert(keyOf(item), expanded);
    }
    emit contentHeightChanged();
  };
  connect(m_list, &QTreeWidget::itemExpanded, this, [folded](QTreeWidgetItem* item) { folded(item, true); });
  connect(m_list, &QTreeWidget::itemCollapsed, this, [folded](QTreeWidgetItem* item) { folded(item, false); });
  connect(m_list->verticalScrollBar(), &QScrollBar::valueChanged, this, [this] { logPlaces(); });
  connect(m_add, &QPushButton::clicked, this, [this] {
    qDebug().noquote() << "Drawings card: Create Drawing";
    if (m_hooks.create) {
      m_hooks.create();
    }
  });
  new PlaceWatcher(m_list, [this] { logPlaces(); });
}

QString DrawingsPanel::drawingOf(const QTreeWidgetItem* item) {
  return item != nullptr ? item->data(0, kDrawingRole).toString() : QString();
}

int DrawingsPanel::sheetOf(const QTreeWidgetItem* item) {
  return item != nullptr ? item->data(0, kSheetRole).toInt() : -1;
}

DrawingsPanel::Kind DrawingsPanel::kindOf(const QTreeWidgetItem* item) {
  return item != nullptr ? static_cast<Kind>(item->data(0, kKindRole).toInt()) : Kind::Drawing;
}

int DrawingsPanel::viewOf(const QTreeWidgetItem* item) {
  return item != nullptr ? item->data(0, kViewRole).toInt() : 0;
}

int DrawingsPanel::annotationOf(const QTreeWidgetItem* item) {
  return item != nullptr ? item->data(0, kAnnotationRole).toInt() : 0;
}

int DrawingsPanel::sketchOf(const QTreeWidgetItem* item) {
  return item != nullptr ? item->data(0, kSketchRole).toInt() : 0;
}

QString DrawingsPanel::keyOf(const QTreeWidgetItem* item) {
  switch (kindOf(item)) {
  case Kind::Drawing:
    return drawingOf(item);
  case Kind::Sheet:
    return QStringLiteral("%1/%2").arg(drawingOf(item)).arg(sheetOf(item));
  case Kind::View:
    return QStringLiteral("%1/%2/v%3").arg(drawingOf(item)).arg(sheetOf(item)).arg(viewOf(item));
  default:
    return QString();
  }
}

void DrawingsPanel::setDrawings(const QJsonArray& drawings, const QString& open, int sheet) {
  // Another drawing: the selection was the one before's.
  if (open != m_open) {
    m_selectedView = 0;
    m_selectedAnnotation = 0;
  }
  m_open = open;
  m_sheet = sheet;
  m_building = true;
  {
    const QSignalBlocker blocker(m_list);
    // The scroll position stays across a model change.
    const int scrolled = m_list->verticalScrollBar()->value();
    m_list->clear();
    QTreeWidgetItem* current = nullptr;
    QStringList rows;
    QStringList contents;
    for (const QJsonValue& value : drawings) {
      const QJsonObject drawing = value.toObject();
      const QString uid = drawing.value(QStringLiteral("drawing")).toString();
      const QString name = drawing.value(QStringLiteral("name")).toString();
      const QString componentId = drawing.value(QStringLiteral("component")).toString();
      const QString component = componentId.isEmpty() || componentId == kRoot
                                    ? QString()
                                    : drawing.value(QStringLiteral("component_name")).toString();
      const bool cut = drawing.value(QStringLiteral("kind")).toString() == QStringLiteral("cut_sheet");
      const QJsonArray sheets = drawing.value(QStringLiteral("sheets")).toArray();
      auto* item = new QTreeWidgetItem(m_list);
      item->setText(0, component.isEmpty() ? name : tr("%1 (%2)").arg(name, component));
      item->setData(0, kDrawingRole, uid);
      item->setData(0, kSheetRole, -1);
      item->setData(0, kKindRole, static_cast<int>(Kind::Drawing));
      item->setData(0, kComponentRole, component);
      item->setData(0, kComponentIdRole, componentId.isEmpty() ? kRoot : componentId);
      item->setData(0, kNameRole, name);
      item->setToolTip(0, cut ? tr("%1: a cut sheet").arg(name)
                              : tr("%1: %n sheet(s)", nullptr, static_cast<int>(sheets.size())).arg(name));
      const bool isOpen = uid == open;
      if (isOpen) {
        QFont bold = item->font(0);
        bold.setBold(true);
        item->setFont(0, bold);
        current = item;
      }
      // A cut sheet is one sheet: no rows under it.
      if (!cut) {
        for (int i = 0; i < sheets.size(); ++i) {
          const QJsonObject sheetJson = sheets.at(i).toObject();
          auto* row = new QTreeWidgetItem(item);
          row->setText(0, sheetJson.value(QStringLiteral("name")).toString());
          row->setData(0, kDrawingRole, uid);
          row->setData(0, kSheetRole, i);
          row->setData(0, kKindRole, static_cast<int>(Kind::Sheet));
          const bool shown = isOpen && i == sheet;
          if (shown) {
            current = row;
          }
          addContents(row, sheetJson, shown, contents);
          // The open drawing's sheets unfold, the other drawings' stay
          // folded, unless folded or unfolded by hand.
          row->setExpanded(m_expanded.value(keyOf(row), isOpen));
        }
      }
      item->setExpanded(m_expanded.value(keyOf(item), true));
      rows << (isOpen ? cut ? QStringLiteral("%1 (open)").arg(name)
                            : QStringLiteral("%1 (open, sheet %2 of %3)").arg(name).arg(sheet + 1).arg(sheets.size())
                      : name);
    }
    // The selection on the sheet, else the sheet shown.
    if (QTreeWidgetItem* selected = rowOf(m_selectedView, m_selectedAnnotation)) {
      current = selected;
      for (QTreeWidgetItem* above = selected->parent(); above != nullptr; above = above->parent()) {
        above->setExpanded(true);
      }
      // Found once its sheet is shown (selected on another sheet).
      logSelected(selected);
    }
    m_list->setCurrentItem(current);
    m_list->verticalScrollBar()->setValue(scrolled);
    const QString logged = QStringLiteral("Drawings card: %1")
                               .arg(rows.isEmpty() ? QStringLiteral("none") : rows.join(QStringLiteral(" | ")));
    if (logged != m_loggedRows) {
      m_loggedRows = logged;
      qDebug().noquote() << logged;
    }
    const QString listed =
        contents.isEmpty() ? QString()
                           : QStringLiteral("Drawings card sheet %1: %2").arg(sheet + 1).arg(contents.join(QStringLiteral(" | ")));
    if (!listed.isEmpty() && listed != m_loggedContents) {
      m_loggedContents = listed;
      qDebug().noquote() << listed;
    }
  }
  m_building = false;
  emit contentHeightChanged();
  TestSync::singleShot(0, this, [this] { logPlaces(); });
}

void DrawingsPanel::addContents(QTreeWidgetItem* sheetRow, const QJsonObject& sheet, bool shown, QStringList& logged) {
  const QString drawing = drawingOf(sheetRow);
  const int index = sheetOf(sheetRow);
  const auto row = [&](QTreeWidgetItem* owner, Kind kind, const QString& text) {
    auto* item = new QTreeWidgetItem(owner);
    item->setText(0, text);
    item->setData(0, kDrawingRole, drawing);
    item->setData(0, kSheetRole, index);
    item->setData(0, kKindRole, static_cast<int>(kind));
    return item;
  };
  // The frame and the title block, as the sheet's template draws them.
  const bool frame = sheet.value(QStringLiteral("frame")).toBool(true);
  QTreeWidgetItem* frameRow = row(sheetRow, Kind::Frame, tr("Frame"));
  frameRow->setToolTip(0, frame ? tr("The sheet's frame: Edit Title Block sets whether it is drawn")
                                : tr("The sheet's frame is not drawn: Edit Title Block draws it"));
  setGray(frameRow, !frame);
  const bool block = sheet.value(QStringLiteral("title_block")).toBool(true);
  QTreeWidgetItem* blockRow = row(sheetRow, Kind::TitleBlock, tr("Title Block"));
  blockRow->setToolTip(0, block ? tr("The sheet's title block: a click edits it on the sheet")
                                : tr("The sheet's title block is not drawn: Edit Title Block draws it"));
  setGray(blockRow, !block);
  if (shown) {
    logged << (frame ? tr("Frame") : QStringLiteral("%1 (hidden)").arg(tr("Frame")));
    logged << (block ? tr("Title Block") : QStringLiteral("%1 (hidden)").arg(tr("Title Block")));
  }
  // Its views out of date (mitcad#3649): the warning's triangle on the
  // sheet's row and theirs, the views from them traced to them.
  QSet<int> staleViews;
  for (const QJsonValue& id : sheet.value(QStringLiteral("out_of_date_views")).toArray()) {
    staleViews.insert(id.toInt());
  }
  if (!staleViews.isEmpty()) {
    sheetRow->setIcon(0, noticeIcon(NoticeLevel::Warning));
    sheetRow->setToolTip(0, tr("%1: %n view(s) out of date", nullptr, static_cast<int>(staleViews.size()))
                                .arg(sheetRow->text(0)));
  }
  // The views, each under the view it comes from (a parent comes before
  // the views from it), with its annotations.
  QHash<int, QTreeWidgetItem*> viewRows;
  for (const QJsonValue& value : sheet.value(QStringLiteral("contents")).toArray()) {
    const QJsonObject view = value.toObject();
    const int id = view.value(QStringLiteral("view")).toInt();
    const int parentId = view.value(QStringLiteral("parent")).toInt();
    const bool hidden = view.value(QStringLiteral("hidden")).toBool();
    const QString name = viewName(view.value(QStringLiteral("type")).toString(),
                                  view.value(QStringLiteral("model_space_number")).toInt(id),
                                  view.value(QStringLiteral("letter")).toString(),
                                  view.value(QStringLiteral("model_space")).toBool());
    QTreeWidgetItem* under = viewRows.value(parentId, sheetRow);
    QTreeWidgetItem* viewRow = row(under, Kind::View, name);
    viewRow->setData(0, kViewRole, id);
    viewRow->setData(0, browserRows::kEyeRole, !hidden);
    viewRow->setData(0, browserRows::kEyeTipRole,
                     hidden ? tr("Show it on the sheet again") : tr("Hide it on the sheet, with its annotations"));
    const QString label = view.value(QStringLiteral("label")).toString();
    viewRow->setToolTip(0, label.isEmpty() ? name : tr("%1: %2").arg(name, label));
    const int staleBase = view.value(QStringLiteral("out_of_date_from")).toInt();
    const bool stale = staleMarked(view) || staleViews.contains(staleBase);
    if (staleMarked(view)) {
      viewRow->setToolTip(0, tr("%1: out of date, %2").arg(name, staleText(view)));
    } else if (stale) {
      viewRow->setToolTip(0, tr("%1: out of date, as the view it is made from").arg(name));
    }
    if (stale) {
      viewRow->setIcon(0, noticeIcon(NoticeLevel::Warning));
    }
    // Its Display State deleted (mitcad#5547): the warning's triangle, said
    // in its tooltip.
    const bool stateGone = view.value(QStringLiteral("display_state_gone")).toBool();
    if (stateGone) {
      viewRow->setIcon(0, noticeIcon(NoticeLevel::Warning));
      viewRow->setToolTip(0, tr("%1: its Display State was deleted, it shows what the 3D view shows")
                                 .arg(viewRow->toolTip(0)));
    }
    setGray(viewRow, hidden);
    viewRows.insert(id, viewRow);
    QStringList notes;
    for (const QJsonValue& entry : view.value(QStringLiteral("annotations")).toArray()) {
      const QJsonObject annotation = entry.toObject();
      const int annotationId = annotation.value(QStringLiteral("annotation")).toInt();
      const bool own = annotation.value(QStringLiteral("hidden")).toBool();
      const QString text = tr("%1 %2").arg(annotationName(annotation.value(QStringLiteral("type")).toString()))
                               .arg(annotationId);
      QTreeWidgetItem* note = row(viewRow, Kind::Annotation, text);
      note->setData(0, kViewRole, id);
      note->setData(0, kAnnotationRole, annotationId);
      note->setData(0, browserRows::kEyeRole, !own);
      note->setData(0, browserRows::kEyeTipRole,
                    own ? tr("Show it on the sheet again") : tr("Hide it on the sheet"));
      note->setToolTip(0, hidden && !own ? tr("%1: its view is hidden").arg(text) : text);
      // Its view hidden takes it off the sheet too: gray, its eye its own.
      setGray(note, own || hidden);
      notes << (own ? QStringLiteral("%1 (hidden)").arg(text) : text);
    }
    // Its parametric sketches (mitcad#5811), after its annotations.
    QStringList sketches;
    for (const QJsonValue& entry : view.value(QStringLiteral("sketches")).toArray()) {
      const QJsonObject sketch = entry.toObject();
      const int sketchId = sketch.value(QStringLiteral("sketch")).toInt();
      const bool off = sketch.value(QStringLiteral("hidden")).toBool();
      const QString text = sketch.value(QStringLiteral("name")).toString();
      QTreeWidgetItem* sketchRow = row(viewRow, Kind::Sketch, text);
      sketchRow->setData(0, kViewRole, id);
      sketchRow->setData(0, kSketchRole, sketchId);
      sketchRow->setData(0, browserRows::kEyeRole, !off);
      sketchRow->setData(0, browserRows::kEyeTipRole,
                         off ? tr("Draw it on the sheet again") : tr("Leave it off the sheet"));
      sketchRow->setToolTip(0, tr("%1: a sketch of the view; double-click to edit it").arg(text));
      setGray(sketchRow, off || hidden);
      sketches << (off ? QStringLiteral("%1 (hidden)").arg(text) : text);
    }
    if (shown) {
      QString line = hidden ? QStringLiteral("%1 (hidden)").arg(name) : name;
      if (stale) {
        line += QStringLiteral(" (out of date)");
      }
      if (stateGone) {
        line += QStringLiteral(" (display state deleted)");
      }
      if (!notes.isEmpty()) {
        line += QStringLiteral(" [%1]").arg(notes.join(QStringLiteral(", ")));
      }
      if (!sketches.isEmpty()) {
        line += QStringLiteral(" {%1}").arg(sketches.join(QStringLiteral(", ")));
      }
      logged << line;
    }
  }
  // Unfolded, their views and annotations in sight, unless folded by hand;
  // once every row is made.
  for (QTreeWidgetItem* viewRow : std::as_const(viewRows)) {
    viewRow->setExpanded(m_expanded.value(keyOf(viewRow), true));
  }
}

QTreeWidgetItem* DrawingsPanel::shownSheetRow() const {
  for (int i = 0; i < m_list->topLevelItemCount(); ++i) {
    QTreeWidgetItem* item = m_list->topLevelItem(i);
    if (drawingOf(item) != m_open) {
      continue;
    }
    for (int j = 0; j < item->childCount(); ++j) {
      if (sheetOf(item->child(j)) == m_sheet) {
        return item->child(j);
      }
    }
    return item;
  }
  return nullptr;
}

QTreeWidgetItem* DrawingsPanel::rowOf(int view, int annotation) const {
  if (view == 0 && annotation == 0) {
    return nullptr;
  }
  QTreeWidgetItem* sheetRow = shownSheetRow();
  if (sheetRow == nullptr || kindOf(sheetRow) != Kind::Sheet) {
    return nullptr;
  }
  QList<QTreeWidgetItem*> pending{sheetRow};
  while (!pending.isEmpty()) {
    QTreeWidgetItem* item = pending.takeFirst();
    const Kind kind = kindOf(item);
    if ((annotation != 0 && kind == Kind::Annotation && annotationOf(item) == annotation) ||
        (annotation == 0 && kind == Kind::View && viewOf(item) == view)) {
      return item;
    }
    for (int i = 0; i < item->childCount(); ++i) {
      pending << item->child(i);
    }
  }
  return nullptr;
}

void DrawingsPanel::showSelection(int view, int annotation) {
  // One selected alone: a view's, else an annotation's row.
  m_selectedView = annotation != 0 ? 0 : view;
  m_selectedAnnotation = annotation;
  QTreeWidgetItem* row = rowOf(m_selectedView, m_selectedAnnotation);
  if (row != nullptr) {
    const QSignalBlocker blocker(m_list);
    for (QTreeWidgetItem* above = row->parent(); above != nullptr; above = above->parent()) {
      above->setExpanded(true);
    }
  } else {
    row = shownSheetRow();
  }
  if (row == nullptr) {
    return;
  }
  {
    const QSignalBlocker blocker(m_list);
    m_list->setCurrentItem(row);
  }
  m_list->scrollToItem(row);
  logSelected(row);
  emit contentHeightChanged();
}

void DrawingsPanel::logSelected(const QTreeWidgetItem* item) {
  const Kind kind = kindOf(item);
  const QString logged = QStringLiteral("Drawings card selected %1")
                             .arg(kind == Kind::View || kind == Kind::Annotation ? item->text(0)
                                                                                  : QStringLiteral("the sheet"));
  if (logged != m_loggedSelected) {
    m_loggedSelected = logged;
    qDebug().noquote() << logged;
  }
}

QSize DrawingsPanel::sizeHint() const {
  return {minimumSizeHint().width(), QWidget::sizeHint().height()};
}

int DrawingsPanel::contentHeight() const {
  int rows = 0;
  QList<const QTreeWidgetItem*> pending;
  for (int i = 0; i < m_list->topLevelItemCount(); ++i) {
    pending << m_list->topLevelItem(i);
  }
  while (!pending.isEmpty()) {
    const QTreeWidgetItem* item = pending.takeFirst();
    ++rows;
    if (item->isExpanded()) {
      for (int i = 0; i < item->childCount(); ++i) {
        pending << item->child(i);
      }
    }
  }
  const int rowHeight = std::max(m_list->sizeHintForRow(0), fontMetrics().height() + 6);
  const int spacing = std::max(0, layout()->spacing());
  return std::max(1, rows) * rowHeight + 2 * m_list->frameWidth() + spacing + m_add->sizeHint().height();
}

void DrawingsPanel::chosen(QTreeWidgetItem* item) {
  if (item == nullptr || m_building) {
    return;
  }
  const QString drawing = drawingOf(item);
  const int sheet = sheetOf(item);
  const Kind kind = kindOf(item);
  // An annotation's row is its own, not its view's; a sketch's row
  // selects its view (mitcad#5811).
  const int view = kind == Kind::View || kind == Kind::Sketch ? viewOf(item) : 0;
  const int annotation = annotationOf(item);
  switch (kind) {
  case Kind::Drawing:
    qDebug().noquote() << QStringLiteral("Drawings card chose %1").arg(drawing);
    break;
  case Kind::Sheet:
    qDebug().noquote() << QStringLiteral("Drawings card chose %1 sheet %2").arg(drawing).arg(sheet + 1);
    break;
  default:
    qDebug().noquote() << QStringLiteral("Drawings card chose %1 sheet %2: %3").arg(drawing).arg(sheet + 1).arg(item->text(0));
    break;
  }
  // After the click's handling: opening a drawing makes the rows anew. Not
  // while a job holds the model (mitcad#6319), as the card's other actions.
  TestSync::singleShot(0, this, onceReadable(this, [this, drawing, sheet, kind, view, annotation] {
    if (drawing != m_open && m_hooks.open && !m_hooks.open(drawing)) {
      return;
    }
    switch (kind) {
    case Kind::Drawing:
      break;
    case Kind::Sheet:
      if (m_hooks.showSheet) {
        m_hooks.showSheet(sheet);
      }
      break;
    case Kind::Frame:
    case Kind::TitleBlock:
      if (m_hooks.editTitleBlock) {
        m_hooks.editTitleBlock(sheet);
      }
      break;
    case Kind::View:
    case Kind::Annotation:
    case Kind::Sketch:
      if (m_hooks.select) {
        m_hooks.select(sheet, view, annotation);
      }
      break;
    }
  }));
}

void DrawingsPanel::contextMenu(const QPoint& at) {
  QTreeWidgetItem* item = m_list->itemAt(at);
  const Kind kind = kindOf(item);
  if (item != nullptr && (kind == Kind::View || kind == Kind::Annotation || kind == Kind::Frame ||
                          kind == Kind::TitleBlock || kind == Kind::Sketch)) {
    // A view's or an annotation's own (mitcad#2620): Hide or Show; the
    // frame's and the title block's: Edit Title Block.
    QMenu menu(this);
    QStringList entries;
    if (kind == Kind::Frame || kind == Kind::TitleBlock) {
      const QString drawing = drawingOf(item);
      const int sheet = sheetOf(item);
      entries << tr("Edit Title Block");
      menu.addAction(entries.last(), this, [this, drawing, sheet] {
        TestSync::singleShot(0, this, onceReadable(this, [this, drawing, sheet] {
          if (drawing != m_open && m_hooks.open && !m_hooks.open(drawing)) {
            return;
          }
          if (m_hooks.editTitleBlock) {
            m_hooks.editTitleBlock(sheet);
          }
        }));
      });
    } else {
      if (kind == Kind::Sketch) {
        // A sketch's own (mitcad#5811): Edit Sketch first.
        entries << tr("Edit Sketch");
        QTreeWidgetItem* sketchRow = item;
        menu.addAction(entries.last(), this, [this, sketchRow] { editSketch(sketchRow); });
      }
      const bool hidden = !item->data(0, browserRows::kEyeRole).toBool();
      entries << (hidden ? tr("Show") : tr("Hide"));
      QTreeWidgetItem* row = item;
      menu.addAction(entries.last(), this, [this, row] { eyeClicked(row); });
    }
    qDebug().noquote() << QStringLiteral("Drawings card menu: %1").arg(entries.join(QStringLiteral(" | ")));
    execMenu(&menu, m_list->viewport()->mapToGlobal(at));
    return;
  }
  if (item != nullptr && kind == Kind::Sheet) {
    // A sheet's own (mitcad#3129): the sheet tab's menu and Add Sheet, for
    // this sheet alone; the drawing's actions stay on the drawing's row.
    const QString drawing = drawingOf(item);
    const int sheet = sheetOf(item);
    QString drawingName;
    if (const QTreeWidgetItem* parent = item->parent()) {
      drawingName = parent->data(0, kNameRole).toString();
    }
    qDebug().noquote() << QStringLiteral("Drawings card sheet menu: %1/%2").arg(drawingName, item->text(0));
    if (m_hooks.sheetMenu) {
      m_hooks.sheetMenu(drawing, sheet, m_list->viewport()->mapToGlobal(at));
    }
    return;
  }
  // Under the drawing's row: its actions.
  while (item != nullptr && item->parent() != nullptr) {
    item = item->parent();
  }
  if (item == nullptr) {
    // Beside the rows: a new drawing.
    if (m_hooks.create) {
      m_hooks.create();
    }
    return;
  }
  if (!m_hooks.menu) {
    return;
  }
  const QString drawing = drawingOf(item);
  const auto startRename = [this, drawing] {
    for (int i = 0; i < m_list->topLevelItemCount(); ++i) {
      QTreeWidgetItem* row = m_list->topLevelItem(i);
      if (drawingOf(row) == drawing) {
        const QSignalBlocker blocker(m_list);
        // The name alone while it is edited.
        row->setText(0, row->data(0, kNameRole).toString());
        row->setFlags(row->flags() | Qt::ItemIsEditable);
        m_list->editItem(row, 0);
        qDebug().noquote() << QStringLiteral("Drawings card rename %1").arg(drawing);
        return;
      }
    }
  };
  m_hooks.menu(drawing, item->data(0, kComponentIdRole).toString(), item->data(0, kNameRole).toString(),
               m_list->viewport()->mapToGlobal(at), startRename);
}

void DrawingsPanel::eyeClicked(QTreeWidgetItem* item) {
  const Kind kind = kindOf(item);
  if (item != nullptr && kind == Kind::Sketch) {
    // A sketch drawn on the sheet or not (mitcad#5811).
    if (!m_hooks.hideSketch) {
      return;
    }
    const bool hiding = item->data(0, browserRows::kEyeRole).toBool();
    const QString drawing = drawingOf(item);
    const int view = viewOf(item);
    const int sketch = sketchOf(item);
    qDebug().noquote() << QStringLiteral("Drawings card eye click %1").arg(item->text(0));
    TestSync::singleShot(0, this, onceReadable(this, [this, drawing, view, sketch, hiding] {
      m_hooks.hideSketch(drawing, view, sketch, hiding);
    }));
    return;
  }
  if (item == nullptr || (kind != Kind::View && kind != Kind::Annotation) || !m_hooks.hide) {
    return;
  }
  const bool hiding = item->data(0, browserRows::kEyeRole).toBool();
  const QString drawing = drawingOf(item);
  const int view = kind == Kind::View ? viewOf(item) : 0;
  const int annotation = annotationOf(item);
  qDebug().noquote() << QStringLiteral("Drawings card eye click %1").arg(item->text(0));
  // After the event: the model's change makes the rows anew.
  TestSync::singleShot(0, this, onceReadable(this, [this, drawing, view, annotation, hiding] {
    m_hooks.hide(drawing, view, annotation, hiding);
  }));
}

void DrawingsPanel::editSketch(QTreeWidgetItem* item) {
  if (item == nullptr || kindOf(item) != Kind::Sketch || !m_hooks.editSketch) {
    return;
  }
  const QString drawing = drawingOf(item);
  const int sheet = sheetOf(item);
  const int view = viewOf(item);
  const int sketch = sketchOf(item);
  qDebug().noquote() << QStringLiteral("Drawings card edit sketch %1").arg(item->text(0));
  // After the event: opening its drawing makes the rows anew. Once the
  // model is idle: the session keeps the undo depth it starts at.
  TestSync::singleShot(0, this, onceReadable(this, [this, drawing, sheet, view, sketch] {
    if (drawing != m_open && m_hooks.open && !m_hooks.open(drawing)) {
      return;
    }
    m_hooks.editSketch(drawing, sheet, view, sketch);
  }));
}

QRect DrawingsPanel::eyeRect(QTreeWidgetItem* item) const {
  if (item == nullptr || !item->data(0, browserRows::kEyeRole).isValid()) {
    return QRect();
  }
  const QModelIndex index = m_list->indexFromItem(item, 0);
  QStyleOptionViewItem option;
  option.initFrom(m_list);
  option.widget = m_list;
  option.rect = m_list->visualItemRect(item);
  option.font = m_list->font();
  option.decorationSize = m_list->iconSize();
  option.showDecorationSelected = true;
  return browserRows::rowParts(m_delegate, option, index).eye;
}

bool DrawingsPanel::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_list->viewport()) {
    if (event->type() == QEvent::MouseButtonPress || event->type() == QEvent::MouseButtonDblClick) {
      auto* mouse = static_cast<QMouseEvent*>(event);
      const QPoint at = mouse->position().toPoint();
      QTreeWidgetItem* item = m_list->itemAt(at);
      if (mouse->button() == Qt::LeftButton && eyeRect(item).contains(at)) {
        // The eye: hidden or shown, the row not chosen.
        if (event->type() == QEvent::MouseButtonPress) {
          eyeClicked(item);
        }
        return true;
      }
    } else if (event->type() == QEvent::ToolTip) {
      auto* help = static_cast<QHelpEvent*>(event);
      QTreeWidgetItem* item = m_list->itemAt(help->pos());
      if (eyeRect(item).contains(help->pos())) {
        QToolTip::showText(help->globalPos(), item->data(0, browserRows::kEyeTipRole).toString(), m_list->viewport());
        return true;
      }
      if (item != nullptr) {
        // The row's own, which the list shows (mitcad#6105).
        qDebug().noquote() << QStringLiteral("Drawings card tooltip: %1").arg(item->toolTip(0));
      }
    }
  }
  return QWidget::eventFilter(watched, event);
}

void DrawingsPanel::logPlaces() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible() || window() == nullptr) {
    return;
  }
  QStringList lines;
  const QRect seen = m_list->viewport()->rect();
  const auto place = [this](const QPoint& point) {
    const QPoint at = m_list->viewport()->mapTo(window(), point);
    return QStringLiteral("%1,%2").arg(at.x()).arg(at.y());
  };
  // Each row in sight by its path: a sheet's "Drawing1/Sheet1", what is on
  // it "Drawing1/Sheet1 › Base View 1" (also under a view), so that a
  // pattern for the drawings' and the sheets' rows matches none of those;
  // and a view's or an annotation's eye.
  const auto visit = [&](const auto& self, QTreeWidgetItem* row, const QString& path) -> void {
    const QRect rect = m_list->visualItemRect(row);
    if (!rect.isEmpty() && seen.contains(rect.center())) {
      lines << QStringLiteral("Drawings card %1 at %2").arg(path, place(rect.center()));
      const QRect eye = eyeRect(row);
      if (!eye.isEmpty()) {
        lines << QStringLiteral("Drawings card %1 eye at %2").arg(path, place(eye.center()));
      }
    }
    if (!row->isExpanded()) {
      return;
    }
    for (int i = 0; i < row->childCount(); ++i) {
      QTreeWidgetItem* child = row->child(i);
      if (kindOf(child) == Kind::Sheet) {
        self(self, child, QStringLiteral("%1/%2").arg(path, child->text(0)));
        continue;
      }
      // A view's rows under it are named from the sheet's.
      const QString sheetPath = kindOf(row) == Kind::View ? path.section(QStringLiteral(" › "), 0, 0) : path;
      self(self, child, QStringLiteral("%1 › %2").arg(sheetPath, child->text(0)));
    }
  };
  for (int i = 0; i < m_list->topLevelItemCount(); ++i) {
    QTreeWidgetItem* item = m_list->topLevelItem(i);
    visit(visit, item, item->data(0, kNameRole).toString());
  }
  const QPoint add = m_add->mapTo(window(), m_add->rect().center());
  lines << QStringLiteral("Drawings card add at %1,%2").arg(add.x()).arg(add.y());
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged == m_loggedPlaces) {
    return;
  }
  m_loggedPlaces = logged;
  for (const QString& line : std::as_const(lines)) {
    qDebug().noquote() << line;
  }
}

} // namespace mitcad::drawings
