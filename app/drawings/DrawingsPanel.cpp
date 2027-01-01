// SPDX-License-Identifier: MIT
#include "DrawingsPanel.hpp"

#include <algorithm>
#include <utility>

#include <QAbstractItemDelegate>
#include <QApplication>
#include <QEvent>
#include <QFont>
#include <QHeaderView>
#include <QHelpEvent>
#include <QItemSelectionModel>
#include <QJsonObject>
#include <QKeyEvent>
#include <QMenu>
#include <QMouseEvent>
#include <QPushButton>
#include <QScrollBar>
#include <QSet>
#include <QSignalBlocker>
#include <QStringList>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>
#include <QTimer>
#include <QToolTip>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QVBoxLayout>
#include <QVariantList>
#include <QtLogging>

#include "DrawingTools.hpp"
#include "MoveToSheet.hpp"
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
// What a view's row converts to (mitcad#6966): "base", "projected" or none.
constexpr int kConvertRole = Qt::UserRole + 41;
// The view a view's row was made from (0: none), and a drawn rectangle's
// four sides (mitcad#7451).
constexpr int kParentRole = Qt::UserRole + 42;
constexpr int kSidesRole = Qt::UserRole + 43;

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

// Delete, and Backspace (the delete key of a Mac's keyboard), as the sheet
// takes them (DrawingSheetView::keyPressEvent).
bool deletes(const QKeyEvent* key) {
  return (key->key() == Qt::Key_Delete || key->key() == Qt::Key_Backspace) &&
         !(key->modifiers() & (Qt::ShiftModifier | Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier));
}

QString namesOf(const QList<QTreeWidgetItem*>& rows) {
  QStringList names;
  for (const QTreeWidgetItem* row : rows) {
    names << row->text(0);
  }
  return names.join(QStringLiteral(", "));
}

bool sameIds(const QList<int>& a, const QList<int>& b) {
  return QSet<int>(a.begin(), a.end()) == QSet<int>(b.begin(), b.end());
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
  // Several rows with Ctrl+click and Shift+click: views to move to another
  // sheet together (mitcad#6961), and views, annotations and sheet items to
  // edit or delete together (mitcad#7451).
  m_list->setSelectionMode(QAbstractItemView::ExtendedSelection);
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
  m_list->installEventFilter(this);
  m_dragScroll = new QTimer(this);
  m_dragScroll->setInterval(60);
  connect(m_dragScroll, &QTimer::timeout, this, [this] {
    constexpr int kEdge = 14;
    QScrollBar* bar = m_list->verticalScrollBar();
    const int step = m_dragAt.y() < kEdge ? -1 : m_dragAt.y() > m_list->viewport()->height() - kEdge ? 1 : 0;
    if (!m_drag.dragging() || step == 0) {
      m_dragScroll->stop();
      return;
    }
    bar->setValue(bar->value() + step * bar->singleStep());
    aimDrop(m_dragAt);
  });
  column->addWidget(m_list, 1);
  m_add = new QPushButton(tr("+ Drawing"));
  m_add->setObjectName(QStringLiteral("drawingsAdd"));
  m_add->setToolTip(tr("Adds a drawing of the design and opens its sheet"));
  m_add->setAutoDefault(false);
  column->addWidget(m_add, 0, Qt::AlignLeft);

  connect(m_list, &QTreeWidget::itemClicked, this, [this](QTreeWidgetItem* item, int) {
    // Added to the rows selected, or taken out.
    if (m_pressAdds && isItemKind(kindOf(item))) {
      chosenWith(item);
    } else {
      chosen(item);
    }
  });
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

QList<int> DrawingsPanel::annotationsOf(const QTreeWidgetItem* item) {
  const Kind kind = kindOf(item);
  if (item == nullptr || (kind != Kind::Annotation && kind != Kind::SheetItem)) {
    return {};
  }
  QList<int> sides;
  for (const QVariant& side : item->data(0, kSidesRole).toList()) {
    sides << side.toInt();
  }
  return sides.isEmpty() ? QList<int>{annotationOf(item)} : sides;
}

bool DrawingsPanel::isItemKind(Kind kind) {
  return kind == Kind::View || kind == Kind::Annotation || kind == Kind::Sketch || kind == Kind::SheetItem;
}

int DrawingsPanel::sketchOf(const QTreeWidgetItem* item) {
  return item != nullptr ? item->data(0, kSketchRole).toInt() : 0;
}

bool DrawingsPanel::isOpenSketch(const QTreeWidgetItem* item) const {
  return kindOf(item) == Kind::Sketch && m_hooks.sketchOpen &&
         m_hooks.sketchOpen(drawingOf(item), viewOf(item), sketchOf(item));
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

QString DrawingsPanel::rowKeyOf(const QTreeWidgetItem* item) {
  if (item == nullptr) {
    return QString();
  }
  return QStringLiteral("%1/%2/%3/%4/%5/%6")
      .arg(drawingOf(item))
      .arg(sheetOf(item))
      .arg(static_cast<int>(kindOf(item)))
      .arg(viewOf(item))
      .arg(annotationOf(item))
      .arg(sketchOf(item));
}

void DrawingsPanel::setDrawings(const QJsonArray& drawings, const QString& open, int sheet) {
  // The rows dragged go with the list's.
  endDrag();
  // Another drawing: the selection was the one before's.
  if (open != m_open) {
    m_selectedViews.clear();
    m_selectedAnnotations.clear();
    // But a sketch of the one being opened was chosen in it.
    m_sketches.rows.removeIf([&open](const QString& key) { return !key.startsWith(open + QLatin1Char('/')); });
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
      const bool saw = drawing.value(QStringLiteral("saw_plan")).toBool();
      item->setToolTip(0, saw   ? tr("%1: a saw plan").arg(name)
                          : cut ? tr("%1: a cut sheet").arg(name)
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
        m_sheetNames.clear();
        for (const QJsonValue& entry : sheets) {
          m_sheetNames << entry.toObject().value(QStringLiteral("name")).toString();
        }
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
    // A sketch deleted, or gone with its view, is not chosen any more, not
    // even when Undo brings it back.
    if (!m_sketches.rows.isEmpty()) {
      QSet<QString> there;
      for (const QTreeWidgetItem* row : rowsFrom(nullptr)) {
        if (kindOf(row) == Kind::Sketch) {
          there.insert(rowKeyOf(row));
        }
      }
      m_sketches.rows.intersect(there);
    }
    // The selection on the sheet, else the sheet shown.
    if (const QList<QTreeWidgetItem*> selected = rowsToSelect(); !selected.isEmpty()) {
      selectRows(selected);
      // Found once their sheet is shown (selected on another sheet).
      logSelected(selected);
    } else {
      makeCurrent(current);
    }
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
    viewRow->setData(0, kParentRole, parentId);
    viewRow->setData(0, kConvertRole,
                     viewConversion(view.value(QStringLiteral("type")).toString(),
                                    !view.value(QStringLiteral("model_space")).toBool() &&
                                        !view.value(QStringLiteral("flat_pattern")).toBool()));
    viewRow->setData(0, browserRows::kEyeRole, !hidden);
    viewRow->setData(0, browserRows::kEyeTipRole,
                     hidden ? tr("Show it on the sheet again") : tr("Hide it on the sheet, with its annotations"));
    const QString label = view.value(QStringLiteral("label")).toString();
    viewRow->setToolTip(0, label.isEmpty() ? name : tr("%1: %2").arg(name, label));
    const int staleBase = view.value(QStringLiteral("out_of_date_from")).toInt();
    // A view whose out-of-date base view is on another sheet is marked
    // itself (mitcad#6961).
    const bool stale = staleMarked(view) || staleViews.contains(staleBase) || staleViews.contains(id);
    if (staleMarked(view)) {
      viewRow->setToolTip(0, tr("%1: out of date, %2").arg(name, staleText(view)));
    } else if (stale) {
      viewRow->setToolTip(0, tr("%1: out of date, as the view it is made from").arg(name));
    }
    if (stale) {
      viewRow->setIcon(0, noticeIcon(NoticeLevel::Warning));
    }
    // Its parent on another sheet (mitcad#6961): which one.
    const QJsonValue parentSheet = view.value(QStringLiteral("parent_sheet"));
    if (parentSheet.isDouble()) {
      viewRow->setToolTip(0, tr("%1; made from a view on %2")
                                 .arg(viewRow->toolTip(0), m_sheetNames.value(parentSheet.toInt())));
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
    // What is drawn in it, its hatches too (mitcad#7451).
    notes << addSheetItems(viewRow, view.value(QStringLiteral("items")).toArray(), hidden);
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
  // The sheet's own items, on no view (mitcad#7451), after its views.
  const QStringList own = addSheetItems(sheetRow, sheet.value(QStringLiteral("items")).toArray(), false);
  if (shown) {
    logged << own;
  }
  // Unfolded, their views and annotations in sight, unless folded by hand;
  // once every row is made.
  for (QTreeWidgetItem* viewRow : std::as_const(viewRows)) {
    viewRow->setExpanded(m_expanded.value(keyOf(viewRow), true));
  }
}

QStringList DrawingsPanel::addSheetItems(QTreeWidgetItem* owner, const QJsonArray& items, bool hidden) {
  QStringList names;
  for (const QJsonValue& value : items) {
    const QJsonObject entry = value.toObject();
    const int id = entry.value(QStringLiteral("annotation")).toInt();
    const QString text =
        tr("%1 %2").arg(annotationName(entry.value(QStringLiteral("type")).toString(), entry)).arg(id);
    auto* item = new QTreeWidgetItem(owner);
    item->setText(0, text);
    item->setToolTip(0, hidden ? tr("%1: its view is hidden").arg(text) : text);
    item->setData(0, kDrawingRole, drawingOf(owner));
    item->setData(0, kSheetRole, sheetOf(owner));
    item->setData(0, kKindRole, static_cast<int>(Kind::SheetItem));
    item->setData(0, kAnnotationRole, id);
    // A drawn rectangle: its four sides, selected and deleted as one.
    if (const QJsonArray sides = entry.value(QStringLiteral("sides")).toArray(); !sides.isEmpty()) {
      item->setData(0, kSidesRole, sides.toVariantList());
    }
    setGray(item, hidden);
    names << text;
  }
  return names;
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

QList<QTreeWidgetItem*> DrawingsPanel::rowsFrom(QTreeWidgetItem* top) const {
  QList<QTreeWidgetItem*> rows;
  // The next one last, so that the list's order comes out.
  QList<QTreeWidgetItem*> pending;
  if (top != nullptr) {
    pending << top;
  } else {
    for (int i = m_list->topLevelItemCount() - 1; i >= 0; --i) {
      pending << m_list->topLevelItem(i);
    }
  }
  while (!pending.isEmpty()) {
    QTreeWidgetItem* row = pending.takeLast();
    rows << row;
    for (int i = row->childCount() - 1; i >= 0; --i) {
      pending << row->child(i);
    }
  }
  return rows;
}

QList<QTreeWidgetItem*> DrawingsPanel::rowsToSelect() const {
  QTreeWidgetItem* sheetRow = shownSheetRow();
  const QSet<QString>& sketches = m_sketches.rows;
  // The sheet may not have the selection asked for with the sketches yet.
  QList<int> views = sketches.isEmpty() ? m_selectedViews : m_sketches.views;
  const QList<int>& annotations = sketches.isEmpty() ? m_selectedAnnotations : m_sketches.annotations;
  if (!sketches.isEmpty() && m_sketches.alone) {
    views.clear();
  }
  if ((views.isEmpty() && annotations.isEmpty() && sketches.isEmpty()) || sheetRow == nullptr ||
      kindOf(sheetRow) != Kind::Sheet) {
    return {};
  }
  const QSet<int> ofViews(views.begin(), views.end());
  const QSet<int> ofAnnotations(annotations.begin(), annotations.end());
  QList<QTreeWidgetItem*> rows;
  for (QTreeWidgetItem* row : rowsFrom(sheetRow)) {
    const QList<int> own = annotationsOf(row);
    if ((kindOf(row) == Kind::View && ofViews.contains(viewOf(row))) ||
        (kindOf(row) == Kind::Sketch && sketches.contains(rowKeyOf(row))) ||
        std::any_of(own.begin(), own.end(), [&ofAnnotations](int id) { return ofAnnotations.contains(id); })) {
      rows << row;
    }
  }
  return rows;
}

void DrawingsPanel::showSelection(const QList<int>& views, const QList<int>& annotations) {
  m_selectedViews = views;
  m_selectedAnnotations = annotations;
  if (!m_sketches.rows.isEmpty()) {
    if (sameIds(views, m_sketches.views) && sameIds(annotations, m_sketches.annotations)) {
      m_sketches.awaited = false;
    } else if (!m_sketches.awaited || !views.isEmpty() || !annotations.isEmpty()) {
      m_sketches = ChosenSketches(); // selected on the sheet since: the sketches let go
    }
  }
  const QList<QTreeWidgetItem*> rows = rowsToSelect();
  // Chosen in the card: its rows are selected as they are to be, those of
  // other sheets among them stay.
  if (!rowsSelected(rows)) {
    const QSignalBlocker blocker(m_list);
    m_ranged.clear();
    if (!rows.isEmpty()) {
      selectRows(rows);
      m_rangeStart = rowKeyOf(rows.first());
      m_list->scrollToItem(rows.first());
    } else if (QTreeWidgetItem* sheetRow = shownSheetRow()) {
      makeCurrent(sheetRow);
      m_rangeStart = rowKeyOf(sheetRow);
      m_list->scrollToItem(sheetRow);
    } else {
      return;
    }
  }
  logSelected(rows);
  emit contentHeightChanged();
}

void DrawingsPanel::logSelected(const QList<QTreeWidgetItem*>& rows) {
  const QString logged =
      QStringLiteral("Drawings card selected %1").arg(rows.isEmpty() ? QStringLiteral("the sheet") : namesOf(rows));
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
  m_rangeStart = rowKeyOf(item);
  m_ranged.clear();
  const QString drawing = drawingOf(item);
  const int sheet = sheetOf(item);
  const Kind kind = kindOf(item);
  // An annotation's row is its own, not its view's; a sketch's row
  // selects its view (mitcad#5811).
  const int view = kind == Kind::View || kind == Kind::Sketch ? viewOf(item) : 0;
  const int annotation = annotationOf(item);
  m_sketches = ChosenSketches();
  if (kind == Kind::Sketch && !isOpenSketch(item)) {
    // Its row stays selected with its view selected on the sheet, so that
    // Delete is for it (mitcad#8160).
    m_sketches.rows = {rowKeyOf(item)};
    m_sketches.alone = true;
    m_sketches.views = {view};
    m_sketches.awaited = drawing != m_open || sheet != m_sheet || !sameIds(m_selectedViews, {view}) ||
                         !m_selectedAnnotations.isEmpty();
  }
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
    const bool listHadKeys = m_list->hasFocus();
    if (drawing != m_open && m_hooks.open && !m_hooks.open(drawing)) {
      return;
    }
    // Opening gives the sheet the keyboard, where Delete is for the sketch's
    // view: back to the list, where it is for the sketch (mitcad#8160).
    if (kind == Kind::Sketch && listHadKeys) {
      m_list->setFocus(Qt::OtherFocusReason);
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
    case Kind::SheetItem:
      if (m_hooks.select) {
        m_hooks.select(sheet, view, annotation);
      }
      break;
    }
  }));
}

void DrawingsPanel::selectRange(QTreeWidgetItem* to) {
  const QList<QTreeWidgetItem*> rows = rowsFrom(nullptr);
  const auto indexOf = [&rows](const QString& key) {
    const auto at = std::find_if(rows.begin(), rows.end(),
                                 [&key](const QTreeWidgetItem* row) { return rowKeyOf(row) == key; });
    return at != rows.end() ? at - rows.begin() : qsizetype(-1);
  };
  const qsizetype end = rows.indexOf(to);
  qsizetype start = indexOf(m_rangeStart);
  if (start < 0) {
    // Gone with its item: from the current row, as the list does.
    start = indexOf(m_currentBefore);
    m_rangeStart = rowKeyOf(start < 0 ? to : rows.at(start));
  }
  if (start < 0) {
    start = end;
  }
  const auto inSight = [](const QTreeWidgetItem* row) {
    for (const QTreeWidgetItem* above = row->parent(); above != nullptr; above = above->parent()) {
      if (!above->isExpanded()) {
        return false;
      }
    }
    return true;
  };
  const QString drawing = drawingOf(to);
  const QSet<QString> before = std::exchange(m_ranged, QSet<QString>());
  QSet<QString> selected;
  QItemSelection selection;
  for (qsizetype i = 0; i < rows.size(); ++i) {
    const QTreeWidgetItem* row = rows.at(i);
    if (!isItemKind(kindOf(row)) || drawingOf(row) != drawing) {
      continue;
    }
    const QString key = rowKeyOf(row);
    const bool within = i >= std::min(start, end) && i <= std::max(start, end) && inSight(row);
    if (within) {
      m_ranged.insert(key);
    }
    if (within || (m_selectedBefore.contains(key) && !before.contains(key))) {
      const QModelIndex index = m_list->indexFromItem(row, 0);
      selection.select(index, index);
      selected.insert(key);
    }
  }
  // A double-click's second click comes without a press of its own.
  m_selectedBefore = selected;
  const QSignalBlocker blocker(m_list);
  m_list->selectionModel()->select(selection, QItemSelectionModel::ClearAndSelect | QItemSelectionModel::Rows);
}

void DrawingsPanel::chosenWith(QTreeWidgetItem* item) {
  if (item == nullptr || m_building) {
    return;
  }
  if (m_pressRanges) {
    selectRange(item);
  } else {
    m_rangeStart = rowKeyOf(item);
    m_ranged.clear();
  }
  const QString drawing = drawingOf(item);
  {
    // What is selected together: the items of one drawing. A sheet's or a
    // title block's row in a range, or the row selected before, is not.
    const QSignalBlocker blocker(m_list);
    for (QTreeWidgetItem* row : m_list->selectedItems()) {
      if (!isItemKind(kindOf(row)) || drawingOf(row) != drawing) {
        row->setSelected(false);
      }
    }
  }
  if (drawing != m_open) {
    return; // to be moved or deleted: no sheet of it is shown
  }
  // What is selected on the sheet and has no row here (a leader between
  // views, an inspection balloon) stays selected with them.
  QList<int> views = m_selectedViews;
  QList<int> annotations = m_selectedAnnotations;
  QSet<QString> sketches;
  QList<QTreeWidgetItem*> rows;
  for (QTreeWidgetItem* row : rowsFrom(shownSheetRow())) {
    const QList<int> own = annotationsOf(row);
    if (kindOf(row) == Kind::View) {
      views.removeAll(viewOf(row));
    }
    for (const int id : own) {
      annotations.removeAll(id);
    }
    if (row->isSelected() && isItemKind(kindOf(row))) {
      rows << row;
    }
  }
  for (const QTreeWidgetItem* row : std::as_const(rows)) {
    if (kindOf(row) == Kind::View) {
      views << viewOf(row);
    }
    annotations << annotationsOf(row);
    if (kindOf(row) == Kind::Sketch) {
      sketches.insert(rowKeyOf(row));
    }
  }
  // The sheet cannot select the sketches among them (mitcad#8160).
  m_sketches = ChosenSketches();
  if (!sketches.isEmpty()) {
    m_sketches.rows = sketches;
    m_sketches.views = views;
    m_sketches.annotations = annotations;
    m_sketches.awaited = !sameIds(views, m_selectedViews) || !sameIds(annotations, m_selectedAnnotations);
  }
  const int sheet = m_sheet;
  qDebug().noquote() << QStringLiteral("Drawings card chose %1 sheet %2: %3")
                            .arg(drawing)
                            .arg(sheet + 1)
                            .arg(rows.isEmpty() ? QStringLiteral("nothing") : namesOf(rows));
  // After the click's handling, as a row chosen alone.
  TestSync::singleShot(0, this, onceReadable(this, [this, drawing, sheet, views, annotations] {
    if (drawing == m_open && sheet == m_sheet && m_hooks.selectSeveral) {
      m_hooks.selectSeveral(sheet, views, annotations);
    }
  }));
}

std::function<void()> DrawingsPanel::deletionOf(const QList<QTreeWidgetItem*>& selected) {
  // Not the sketch open in the sketch editor (mitcad#8160).
  QList<QTreeWidgetItem*> rows = selected;
  rows.removeIf([this](const QTreeWidgetItem* row) { return isOpenSketch(row); });
  if (rows.isEmpty() || !m_hooks.deleteItems) {
    return [] {};
  }
  QTreeWidgetItem* owner = rows.first();
  const QString drawing = drawingOf(owner);
  while (owner->parent() != nullptr) {
    owner = owner->parent();
  }
  QList<int> views;
  QList<int> annotations;
  SketchIds sketches;
  for (const QTreeWidgetItem* row : std::as_const(rows)) {
    if (kindOf(row) == Kind::View) {
      views << viewOf(row);
    } else if (kindOf(row) == Kind::Sketch) {
      sketches << std::pair(viewOf(row), sketchOf(row));
    }
    annotations << annotationsOf(row);
  }
  // A view made from another one of them, on whichever sheet, goes with it.
  QHash<int, int> parents;
  for (const QTreeWidgetItem* row : rowsFrom(owner)) {
    if (kindOf(row) == Kind::View) {
      parents.insert(viewOf(row), row->data(0, kParentRole).toInt());
    }
  }
  const QSet<int> chosenViews(views.begin(), views.end());
  views.removeIf([&parents, &chosenViews](int view) {
    QSet<int> seen{view};
    for (int from = parents.value(view); from != 0 && !seen.contains(from); from = parents.value(from)) {
      if (chosenViews.contains(from)) {
        return true;
      }
      seen.insert(from);
    }
    return false;
  });
  const QString name = owner->data(0, kNameRole).toString();
  return [this, names = namesOf(rows), drawing, name, views, annotations, sketches] {
    qDebug().noquote() << QStringLiteral("Drawings card delete %1").arg(names);
    // After the event: the model's change makes the rows anew.
    TestSync::singleShot(0, this, onceReadable(this, [this, drawing, name, views, annotations, sketches] {
      m_hooks.deleteItems(drawing, name, views, annotations, sketches);
    }));
  };
}

void DrawingsPanel::contextMenu(const QPoint& at) {
  QTreeWidgetItem* item = m_list->itemAt(at);
  const Kind kind = kindOf(item);
  if (item != nullptr && (isItemKind(kind) || kind == Kind::Frame || kind == Kind::TitleBlock)) {
    // A view's, an annotation's or a sketch's own (mitcad#2620): Hide or
    // Show, and Delete, which a sheet's own item has alone (mitcad#7451) and
    // the sketch open in the sketch editor has not (mitcad#8160); the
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
      // Its conversion (mitcad#6966), in the sheet's menu's words.
      const QString to = kind == Kind::View ? item->data(0, kConvertRole).toString() : QString();
      if (!to.isEmpty() && m_hooks.convert) {
        entries << viewConversionName(to);
        menu.addAction(entries.last(), this,
                       [this, drawing = drawingOf(item), sheet = sheetOf(item), view = viewOf(item), to] {
                         // After the menu: the model's change makes the rows anew.
                         TestSync::singleShot(0, this, onceReadable(this, [this, drawing, sheet, view, to] {
                           if (drawing != m_open && m_hooks.open && !m_hooks.open(drawing)) {
                             return;
                           }
                           m_hooks.convert(drawing, sheet, view, to);
                         }));
                       });
      }
      if (item->data(0, browserRows::kEyeRole).isValid()) {
        const bool hidden = !item->data(0, browserRows::kEyeRole).toBool();
        entries << (hidden ? tr("Show") : tr("Hide"));
        QTreeWidgetItem* row = item;
        menu.addAction(entries.last(), this, [this, row] { eyeClicked(row); });
      }
      if (kind == Kind::View && m_hooks.moveViews) {
        // The views selected with it to another sheet (mitcad#6961).
        const QString drawing = drawingOf(item);
        QList<int> views;
        QList<int> on;
        for (const QTreeWidgetItem* with : viewRowsWith(item)) {
          views << viewOf(with);
          on << sheetOf(with);
        }
        const QTreeWidgetItem* owner = item;
        while (owner->parent() != nullptr) {
          owner = owner->parent();
        }
        QStringList sheets;
        for (int i = 0; i < owner->childCount(); ++i) {
          sheets << owner->child(i)->text(0);
        }
        const QString added =
            addMoveToSheet(menu, sheets, on, [this, drawing, views](int sheet) { moveViews(drawing, views, sheet); });
        if (!added.isEmpty()) {
          entries << added;
        }
      }
      if (!isOpenSketch(item) && m_hooks.deleteItems) {
        // The rows selected with it (mitcad#7451).
        entries << tr("Delete");
        menu.addAction(entries.last(), this, deletionOf(itemRowsWith(item)));
      }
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

void DrawingsPanel::makeCurrent(QTreeWidgetItem* item) {
  m_list->setCurrentItem(item, 0, QItemSelectionModel::ClearAndSelect | QItemSelectionModel::Rows);
}

void DrawingsPanel::selectRows(const QList<QTreeWidgetItem*>& rows) {
  for (const QTreeWidgetItem* row : rows) {
    for (QTreeWidgetItem* above = row->parent(); above != nullptr; above = above->parent()) {
      above->setExpanded(true);
    }
  }
  makeCurrent(rows.first());
  for (QTreeWidgetItem* row : rows) {
    row->setSelected(true);
  }
}

bool DrawingsPanel::rowsSelected(const QList<QTreeWidgetItem*>& rows) const {
  const QList<QTreeWidgetItem*> selected = m_list->selectedItems();
  qsizetype here = 0;
  for (const QTreeWidgetItem* row : selected) {
    if (!isItemKind(kindOf(row))) {
      return false;
    }
    here += drawingOf(row) == m_open && sheetOf(row) == m_sheet ? 1 : 0;
  }
  return !selected.isEmpty() && here == rows.size() &&
         std::all_of(rows.begin(), rows.end(), [](const QTreeWidgetItem* row) { return row->isSelected(); });
}

QList<QTreeWidgetItem*> DrawingsPanel::itemRowsWith(QTreeWidgetItem* item) const {
  if (!item->isSelected()) {
    return {item};
  }
  // In the list's order, not in the order they were chosen.
  QList<QTreeWidgetItem*> rows = rowsFrom(nullptr);
  rows.removeIf([drawing = drawingOf(item)](const QTreeWidgetItem* row) {
    return !row->isSelected() || !isItemKind(kindOf(row)) || drawingOf(row) != drawing;
  });
  return rows;
}

QList<QTreeWidgetItem*> DrawingsPanel::viewRowsWith(QTreeWidgetItem* item) const {
  QList<QTreeWidgetItem*> rows = itemRowsWith(item);
  rows.removeIf([](const QTreeWidgetItem* row) { return kindOf(row) != Kind::View; });
  return rows;
}

void DrawingsPanel::moveViews(const QString& drawing, const QList<int>& views, int sheet) {
  if (!m_hooks.moveViews) {
    return;
  }
  // After the event: the model's change makes the rows anew.
  TestSync::singleShot(0, this, onceReadable(this, [this, drawing, views, sheet] {
    m_hooks.moveViews(drawing, views, sheet);
  }));
}

bool DrawingsPanel::pressed(QMouseEvent* event) {
  endDrag();
  m_pressAdds = (event->modifiers() & (Qt::ControlModifier | Qt::ShiftModifier | Qt::MetaModifier)) != 0;
  m_pressRanges = (event->modifiers() & Qt::ShiftModifier) != 0;
  if (m_pressRanges) {
    m_selectedBefore.clear();
    for (const QTreeWidgetItem* row : m_list->selectedItems()) {
      m_selectedBefore.insert(rowKeyOf(row));
    }
    m_currentBefore = rowKeyOf(m_list->currentItem());
  }
  QTreeWidgetItem* item = m_list->itemAt(event->position().toPoint());
  if (event->button() != Qt::LeftButton || item == nullptr || kindOf(item) != Kind::View || !m_hooks.moveViews) {
    return false;
  }
  m_drag.press(m_list->indexFromItem(item, 0), event->position().toPoint());
  if (m_pressAdds || !item->isSelected() || viewRowsWith(item).size() < 2) {
    return false;
  }
  // One of several selected: they stay selected for a drag.
  m_pressedInSelection = m_list->indexFromItem(item, 0);
  m_list->setFocus(Qt::MouseFocusReason);
  return true;
}

bool DrawingsPanel::moved(QMouseEvent* event) {
  if ((event->buttons() & Qt::LeftButton) == 0) {
    return false;
  }
  const QPoint at = event->position().toPoint();
  const bool wasDragging = m_drag.dragging();
  if (m_drag.move(at, QApplication::startDragDistance())) {
    if (!wasDragging) {
      QTreeWidgetItem* item = m_list->itemFromIndex(m_drag.item());
      m_dragDrawing = drawingOf(item);
      QStringList names;
      for (const QTreeWidgetItem* row : viewRowsWith(item)) {
        m_dragViews << viewOf(row);
        m_dragSheets << sheetOf(row);
        names << row->text(0);
      }
      m_dragNames = names.join(QStringLiteral(", "));
      qDebug().noquote() << QStringLiteral("Drawings card dragging %1").arg(m_dragNames);
    }
    m_dragAt = at;
    aimDrop(at);
    if (!m_dragScroll->isActive()) {
      m_dragScroll->start();
    }
  }
  // Never the list's own selection by dragging over rows, which would take
  // more than the row pressed.
  return true;
}

bool DrawingsPanel::released(QMouseEvent* event) {
  const QPersistentModelIndex alone = std::exchange(m_pressedInSelection, QPersistentModelIndex());
  if (!m_drag.dragging()) {
    m_drag.clear();
    if (!alone.isValid() || event->button() != Qt::LeftButton) {
      return false;
    }
    // A click on one of several selected: that one alone.
    QTreeWidgetItem* item = m_list->itemFromIndex(alone);
    makeCurrent(item);
    chosen(item);
    return true;
  }
  if (event->button() != Qt::LeftButton) {
    return true;
  }
  aimDrop(event->position().toPoint());
  const QTreeWidgetItem* onto = m_list->itemFromIndex(m_dropRow);
  const QString drawing = m_dragDrawing;
  const QList<int> views = m_dragViews;
  const int sheet = onto != nullptr ? sheetOf(onto) : -1;
  qDebug().noquote() << QStringLiteral("Drawings card drop: %1 %2")
                            .arg(m_dragNames,
                                 onto != nullptr ? QStringLiteral("to %1/%2").arg(
                                                       onto->parent()->data(0, kNameRole).toString(), onto->text(0))
                                                 : QStringLiteral("nowhere"));
  endDrag();
  if (sheet >= 0) {
    moveViews(drawing, views, sheet);
  }
  return true;
}

void DrawingsPanel::aimDrop(const QPoint& at) {
  QTreeWidgetItem* row = m_list->viewport()->rect().contains(at) ? m_list->itemAt(at) : nullptr;
  while (row != nullptr && kindOf(row) != Kind::Sheet) {
    row = row->parent();
  }
  // Another sheet of the same drawing: one that not every view is on.
  if (row != nullptr && (drawingOf(row) != m_dragDrawing ||
                         m_dragSheets.count(sheetOf(row)) == m_dragSheets.size())) {
    row = nullptr;
  }
  setDropRow(row);
  m_list->viewport()->setCursor(row != nullptr ? Qt::DragMoveCursor : Qt::ForbiddenCursor);
  const QString over = row != nullptr ? QStringLiteral("%1/%2").arg(row->parent()->data(0, kNameRole).toString(),
                                                                    row->text(0))
                                      : QStringLiteral("no sheet");
  if (over != m_loggedOver) {
    m_loggedOver = over;
    qDebug().noquote() << QStringLiteral("Drawings card drag over %1").arg(over);
  }
}

void DrawingsPanel::setDropRow(QTreeWidgetItem* sheetRow) {
  QTreeWidgetItem* before = m_list->itemFromIndex(m_dropRow);
  if (before == sheetRow) {
    return;
  }
  const QSignalBlocker blocker(m_list);
  if (before != nullptr) {
    before->setData(0, browserRows::kOwnerMarkRole, QVariant());
  }
  m_dropRow = QPersistentModelIndex();
  if (sheetRow != nullptr) {
    m_dropRow = m_list->indexFromItem(sheetRow, 0);
    // The rows' mark for one that is meant but not selected: an outline of
    // the accent color, in both layouts.
    sheetRow->setData(0, browserRows::kOwnerMarkRole, true);
  }
  m_list->viewport()->update();
}

void DrawingsPanel::endDrag() {
  setDropRow(nullptr);
  m_dragScroll->stop();
  m_pressedInSelection = QPersistentModelIndex();
  m_drag.clear();
  if (m_dragViews.isEmpty()) {
    return;
  }
  m_dragViews.clear();
  m_dragSheets.clear();
  m_dragDrawing.clear();
  m_dragNames.clear();
  m_loggedOver.clear();
  m_list->viewport()->unsetCursor();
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
    // Open in the sketch editor, it is not the row that Delete is for: the
    // card shows what the sheet has selected (mitcad#8160).
    m_sketches = ChosenSketches();
    showSelection(m_selectedViews, m_selectedAnnotations);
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
  if (watched == m_list && !m_dragViews.isEmpty() &&
      (event->type() == QEvent::ShortcutOverride || event->type() == QEvent::KeyPress) &&
      static_cast<QKeyEvent*>(event)->key() == Qt::Key_Escape) {
    // Esc during a drag of views (mitcad#6961): they stay where they are.
    if (event->type() == QEvent::KeyPress) {
      qDebug().noquote() << QStringLiteral("Drawings card drop: %1 nowhere").arg(m_dragNames);
      endDrag();
    }
    event->accept();
    return true;
  }
  if (watched == m_list && (event->type() == QEvent::ShortcutOverride || event->type() == QEvent::KeyPress) &&
      deletes(static_cast<QKeyEvent*>(event))) {
    // Delete (mitcad#7451) for the selected rows' items. On a drawing's, a
    // sheet's or a title block's row, and held down after its rows went, it
    // does nothing: taken all the same, as the main window's Delete is for
    // what is selected in the design behind the drawing.
    const QList<QTreeWidgetItem*> rows = rowsFrom(nullptr);
    const auto first = std::find_if(rows.begin(), rows.end(), [](const QTreeWidgetItem* row) {
      return row->isSelected() && isItemKind(kindOf(row));
    });
    if (first != rows.end() && event->type() == QEvent::KeyPress && !static_cast<QKeyEvent*>(event)->isAutoRepeat()) {
      deletionOf(itemRowsWith(*first))();
    }
    event->accept();
    return true;
  }
  if (watched == m_list->viewport()) {
    if (event->type() == QEvent::MouseButtonPress || event->type() == QEvent::MouseButtonDblClick) {
      auto* mouse = static_cast<QMouseEvent*>(event);
      const QPoint at = mouse->position().toPoint();
      QTreeWidgetItem* item = m_list->itemAt(at);
      if (mouse->button() == Qt::LeftButton && eyeRect(item).contains(at)) {
        // The eye: hidden or shown, the row not chosen.
        if (event->type() == QEvent::MouseButtonPress) {
          endDrag();
          eyeClicked(item);
        }
        return true;
      }
      if (event->type() == QEvent::MouseButtonPress && pressed(mouse)) {
        return true;
      }
    } else if (event->type() == QEvent::MouseMove) {
      if (moved(static_cast<QMouseEvent*>(event))) {
        return true;
      }
    } else if (event->type() == QEvent::MouseButtonRelease) {
      if (released(static_cast<QMouseEvent*>(event))) {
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
