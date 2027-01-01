// SPDX-License-Identifier: MIT
#include "SelectionCreate.hpp"

#include <algorithm>
#include <cstddef>
#include <cstdlib>
#include <initializer_list>
#include <utility>

#include <QChar>
#include <QIcon>
#include <QLabel>
#include <QLayout>
#include <QLayoutItem>
#include <QList>
#include <QMargins>
#include <QRect>
#include <QSize>
#include <QSizePolicy>
#include <QToolButton>
#include <QVBoxLayout>

#include "Command.hpp"
#include "Icons.hpp"
#include "UiSizes.hpp"
#include "WindowStyle.hpp"

namespace mitcad {
namespace {

bool isPlanarFace(const SelectionItem& item) {
  return item.kind == SelectKind::Face && item.geometry == QStringLiteral("plane");
}

bool isRound(const SelectionItem& item) {
  return (item.kind == SelectKind::Face && item.geometry == QStringLiteral("cylinder")) ||
         (item.kind == SelectKind::Edge && item.geometry == QStringLiteral("circle"));
}

template <typename Test> bool allOf(const Selection& selection, Test test) {
  return std::all_of(selection.begin(), selection.end(), test);
}

} // namespace

SelectionCreateKind selectionCreateKind(const Selection& selection) {
  if (selection.isEmpty()) {
    return SelectionCreateKind::None;
  }
  const auto is = [](SelectKind kind) { return [kind](const SelectionItem& item) { return item.kind == kind; }; };
  if (allOf(selection,is(SelectKind::Profile))) {
    return SelectionCreateKind::Profiles;
  }
  if (allOf(selection,isPlanarFace)) {
    return SelectionCreateKind::PlanarFaces;
  }
  if (allOf(selection,isRound)) {
    return SelectionCreateKind::Round;
  }
  if (allOf(selection,is(SelectKind::SketchPoint))) {
    return SelectionCreateKind::SketchPoints;
  }
  if (allOf(selection,[](const SelectionItem& item) {
        return item.kind == SelectKind::SketchCurve || item.kind == SelectKind::Edge;
      })) {
    return SelectionCreateKind::Path;
  }
  if (allOf(selection,is(SelectKind::Body))) {
    return SelectionCreateKind::Bodies;
  }
  if (allOf(selection,is(SelectKind::Plane))) {
    return SelectionCreateKind::Planes;
  }
  // Placed components (mitcad#4355): each an occurrence, not the root.
  if (allOf(selection, [](const SelectionItem& item) {
        return item.kind == SelectKind::Component && !item.occurrence.isEmpty();
      })) {
    return SelectionCreateKind::Components;
  }
  return SelectionCreateKind::None;
}

QStringList selectionCreateCandidates(const Selection& selection) {
  // The lists of mitcad#619, each after Extrude: the row shows Extrude
  // first whenever it can take the selection.
  QStringList list;
  switch (selectionCreateKind(selection)) {
  case SelectionCreateKind::None:
  case SelectionCreateKind::Components: // the Component row's (mitcad#4355)
    return {};
  case SelectionCreateKind::Profiles:
    list = {QStringLiteral("solid.revolve"), QStringLiteral("solid.sweep")};
    if (selection.size() >= 2) {
      list << QStringLiteral("solid.loft"); // a loft needs two sections
    }
    break;
  case SelectionCreateKind::PlanarFaces:
    list = {QStringLiteral("sketch.create"), QStringLiteral("solid.hole"), QStringLiteral("solid.emboss")};
    break;
  case SelectionCreateKind::Round:
    list = {QStringLiteral("solid.thread"), QStringLiteral("solid.pulley"), QStringLiteral("solid.gear"),
            QStringLiteral("solid.bearing")};
    break;
  case SelectionCreateKind::SketchPoints:
    list = {QStringLiteral("solid.hole"), QStringLiteral("solid.pattern_at_points")};
    break;
  case SelectionCreateKind::Path:
    list = {QStringLiteral("solid.sweep"), QStringLiteral("solid.pipe"), QStringLiteral("solid.path_pattern")};
    break;
  case SelectionCreateKind::Bodies:
    list = {QStringLiteral("solid.rectangular_pattern"), QStringLiteral("solid.circular_pattern"),
            QStringLiteral("solid.mirror"), QStringLiteral("solid.combine")};
    break;
  case SelectionCreateKind::Planes:
    list = {QStringLiteral("sketch.create")};
    break;
  }
  list.prepend(QStringLiteral("solid.extrude"));
  return list;
}

QStringList selectionCreateCommands(const Selection& selection, const std::function<bool(const QString& id)>& fits) {
  QStringList shown;
  for (const QString& id : selectionCreateCandidates(selection)) {
    if (shown.size() >= kSelectionCreateButtons) {
      break;
    }
    if (fits && fits(id)) {
      shown << id;
    }
  }
  return shown;
}

QStringList simulationCreateCandidates(const Selection& selection, const QString& kind) {
  if (selection.isEmpty()) {
    return {};
  }
  const SelectKind first = selection.first().kind;
  if (std::any_of(selection.begin(), selection.end(), [first](const SelectionItem& item) { return item.kind != first; })) {
    return {};
  }
  const bool thermal = kind == QLatin1String("thermal");
  const auto ids = [](std::initializer_list<const char*> names) {
    QStringList list;
    for (const char* name : names) {
      list << QStringLiteral("simulate.") + QLatin1String(name);
    }
    return list;
  };
  switch (first) {
  case SelectKind::Face:
    return thermal ? ids({"temperature", "convection", "radiation", "heat_flux"})
                   : ids({"fixed", "force", "pressure", "frictionless"});
  case SelectKind::Body:
    return thermal ? ids({"material", "heat_generation", "radiation"}) : ids({"material"});
  case SelectKind::Edge:
  case SelectKind::Vertex:
    return thermal ? ids({"temperature"}) : ids({"fixed", "displacement", "force"});
  default:
    return {};
  }
}

QStringList simulationCreateCommands(const Selection& selection, const QString& kind,
                                     const std::function<bool(const QString& id)>& fits) {
  QStringList shown;
  for (const QString& id : simulationCreateCandidates(selection, kind)) {
    if (shown.size() >= kSelectionCreateButtons) {
      break;
    }
    if (fits && fits(id)) {
      shown << id;
    }
  }
  return shown;
}

bool takesWholeSelection(const CommandDef& def, const Selection& selection) {
  // Hidden in the UI (mitcad#4451): never offered.
  if (selection.isEmpty() || def.hiddenInUi) {
    return false;
  }
  if (def.kind == CommandDef::Kind::Action) {
    // Create Sketch starts a sketch on one selected plane or planar face
    // (MainWindow::startSketch); other actions take no selection.
    const SelectionItem& item = selection.first();
    return def.id == QStringLiteral("sketch.create") && selection.size() == 1 &&
           (item.kind == SelectKind::Plane || isPlanarFace(item));
  }
  if (def.kind != CommandDef::Kind::Feature || def.surfaceBodiesOnly) {
    return false;
  }
  const InputDef* first = def.primarySelection();
  if (first == nullptr || (first->max > 0 && selection.size() > first->max)) {
    return false;
  }
  // As the command starts (CommandSession: the selection goes to the
  // shown inputs that take it in the start's state): shown then, and
  // taking each item in that state (Extrude takes sketch curves only as a
  // thin extrusion, which is not its default).
  const CommandState start = def.initialState();
  const bool topLevel = std::any_of(def.inputs.begin(), def.inputs.end(),
                                    [first](const InputDef& input) { return &input == first; });
  if (topLevel && first->visible && !first->visible(start)) {
    return false;
  }
  if (!allOf(selection,[first, topLevel, &start](const SelectionItem& item) {
        return topLevel ? first->takesIn(item, start) : first->takes(item);
      })) {
    return false;
  }
  return !def.offeredFor || def.offeredFor(selection);
}

QString selectionCreateLogText(const QStringList& names) {
  return names.isEmpty() ? QStringLiteral("none") : names.join(QStringLiteral(" | "));
}

QStringList selectionComponentCommands(const Selection& selection, bool allGrounded) {
  if (selectionCreateKind(selection) != SelectionCreateKind::Components) {
    return {};
  }
  return {QLatin1String(kComponentCopy), QLatin1String(kComponentMoveCopy), QLatin1String(kComponentMaterial),
          QLatin1String(allGrounded ? kComponentUnground : kComponentGround), QLatin1String(kComponentSelectable)};
}

// ---------------------------------------------------------------------------
// The tiles' layout (mitcad#5574)

// The row's buttons in as many columns as SelectionCreatePanel::tileColumns
// gives for the width the layout is given: each tile at least as wide as
// the widest shown label needs, the columns sharing the width, the hidden
// buttons taking no room. Its height for a width counts the rows, so the
// card's scroll area and the card's height see them. It places the tiles
// only in setGeometry and changes nothing of its own there: a resize never
// asks for another layout (the first version moved the buttons from the
// panel's resize event, and the idle page's scroll area resized its page
// without end).
class SelectionTileLayout : public QLayout {
public:
  explicit SelectionTileLayout(int gap) {
    setContentsMargins(0, 0, 0, 0);
    setSpacing(gap);
  }
  ~SelectionTileLayout() override {
    while (QLayoutItem* item = SelectionTileLayout::takeAt(0)) {
      delete item;
    }
  }
  SelectionTileLayout(const SelectionTileLayout&) = delete;
  SelectionTileLayout& operator=(const SelectionTileLayout&) = delete;

  void addItem(QLayoutItem* item) override { m_items.append(item); }
  QLayoutItem* itemAt(int index) const override {
    return index >= 0 && index < m_items.size() ? m_items.at(index) : nullptr;
  }
  QLayoutItem* takeAt(int index) override {
    return index >= 0 && index < m_items.size() ? m_items.takeAt(index) : nullptr;
  }
  int count() const override { return static_cast<int>(m_items.size()); }
  Qt::Orientations expandingDirections() const override { return Qt::Horizontal; }
  bool hasHeightForWidth() const override { return true; }
  int heightForWidth(int width) const override {
    const Tiles tiles = shownTiles();
    if (tiles.count == 0) {
      return 0;
    }
    const QMargins margins = contentsMargins();
    const int rows = rowsOf(tiles.count, columnsAt(tiles, width - margins.left() - margins.right()));
    return rows * tiles.height + (rows - 1) * gap() + margins.top() + margins.bottom();
  }
  // One row's height and no width of its own: a long name does not widen
  // the card (the buttons' Ignored width as before); the height for the
  // width the card gives counts the rows.
  QSize sizeHint() const override { return minimumSize(); }
  QSize minimumSize() const override {
    const QMargins margins = contentsMargins();
    return QSize(margins.left() + margins.right(), shownTiles().height + margins.top() + margins.bottom());
  }
  void setGeometry(const QRect& rect) override {
    QLayout::setGeometry(rect);
    const Tiles tiles = shownTiles();
    if (tiles.count == 0) {
      return;
    }
    const QRect area = rect.marginsRemoved(contentsMargins());
    const int columnCount = columnsAt(tiles, area.width());
    m_columns = columnCount;
    const int share = std::max(0, area.width() - gap() * (columnCount - 1));
    const int base = share / columnCount;
    const int extra = share % columnCount; // one pixel more for the first columns
    int index = 0;
    for (QLayoutItem* item : std::as_const(m_items)) {
      if (item->isEmpty()) {
        continue; // a hidden button: no cell
      }
      const int row = index / columnCount;
      const int column = index % columnCount;
      const int x = area.x() + column * (base + gap()) + std::min(column, extra);
      const int y = area.y() + row * (tiles.height + gap());
      item->setGeometry(QRect(x, y, base + (column < extra ? 1 : 0), tiles.height));
      ++index;
    }
  }
  // The columns of the last setGeometry; before that, one row of all.
  int columns() const { return m_columns > 0 ? m_columns : count(); }

private:
  // The shown tiles: how many, the widest whole label's tile (the button's
  // own size hint, not the layout item's, which drops an Ignored width) and
  // the tallest.
  struct Tiles {
    int count = 0;
    int need = 0;
    int height = 0;
  };
  Tiles shownTiles() const {
    Tiles tiles;
    for (const QLayoutItem* item : m_items) {
      if (item->isEmpty()) {
        continue;
      }
      ++tiles.count;
      const QWidget* widget = item->widget();
      tiles.need = std::max(tiles.need, widget != nullptr ? widget->sizeHint().width() : item->sizeHint().width());
      tiles.height = std::max(tiles.height, item->sizeHint().height());
    }
    return tiles;
  }
  int gap() const { return std::max(0, spacing()); }
  int columnsAt(const Tiles& tiles, int width) const {
    return SelectionCreatePanel::tileColumns(tiles.count, tiles.need, width, gap());
  }
  static int rowsOf(int tileCount, int columnCount) { return (tileCount + columnCount - 1) / columnCount; }

  QList<QLayoutItem*> m_items;
  int m_columns = 0;
};

// ---------------------------------------------------------------------------
// The row

SelectionCreatePanel::SelectionCreatePanel(QWidget* parent)
    : SelectionCreatePanel(tr("Create"), QStringLiteral("selectionCreate"), kSelectionCreateRowButtons, parent) {}

SelectionCreatePanel::SelectionCreatePanel(const QString& title, const QString& name, int buttons, QWidget* parent)
    : QGroupBox(title, parent), m_rowTitle(title) {
  setObjectName(name + QStringLiteral("Panel"));
  auto* column = new QVBoxLayout(this);
  // The tiles (mitcad#5574): one row while every label fits whole, more
  // rows where it would not (SelectionTileLayout).
  m_tiles = new SelectionTileLayout(2);
  for (int i = 0; i < std::max(buttons, 1); ++i) {
    auto* button = new QToolButton(this);
    button->setObjectName(name + QString::number(i));
    button->setToolButtonStyle(Qt::ToolButtonTextUnderIcon);
    button->setIconSize(uiIconSize(24, 24));
    button->setAutoRaise(true);
    button->setFocusPolicy(Qt::NoFocus);
    // The buttons share the row's width: a long name does not widen the card.
    button->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
    button->hide();
    connect(button, &QToolButton::clicked, this, [this, i, button] {
      if (i < m_entries.size()) {
        // A copy: the window may change the entries while it runs.
        const Entry entry = m_entries.at(i);
        // A check shows the state the window gives it (setEntries), not
        // the click's: the command may be refused.
        if (entry.checked >= 0) {
          button->setChecked(entry.checked == 1);
        }
        emit commandRequested(entry.id);
      }
    });
    m_tiles->addWidget(button);
    m_buttons.append(button);
  }
  column->addLayout(m_tiles);
  hide();
}

int SelectionCreatePanel::tileColumns(int count, int need, int width, int spacing) {
  if (count <= 1) {
    return 1;
  }
  if (width <= 0) {
    return count;
  }
  int columns = count;
  while (columns > 1 && (width - spacing * (columns - 1)) / columns < need) {
    --columns;
  }
  // As many rows as needed, the tiles spread evenly over them.
  const int rows = (count + columns - 1) / columns;
  return std::max(1, (count + rows - 1) / rows);
}

QStringList SelectionCreatePanel::cutLabels() const {
  QStringList cut;
  for (qsizetype index = 0; index < m_entries.size() && index < m_buttons.size(); ++index) {
    const QToolButton* button = m_buttons.at(index);
    if (button->width() < button->sizeHint().width()) {
      cut << m_entries.at(index).name;
    }
  }
  return cut;
}

int SelectionCreatePanel::columns() const { return m_tiles != nullptr ? m_tiles->columns() : 1; }

QToolButton* SelectionCreatePanel::button(int index) const {
  return index >= 0 && index < m_buttons.size() ? m_buttons.at(index) : nullptr;
}

QString SelectionCreatePanel::buttonText(const QString& name) {
  const qsizetype middle = name.size() / 2;
  qsizetype best = -1;
  for (qsizetype i = 0; i < name.size(); ++i) {
    if (name.at(i) == QLatin1Char(' ') && (best < 0 || std::abs(i - middle) < std::abs(best - middle))) {
      best = i;
    }
  }
  if (best < 0) {
    return name;
  }
  QString text = name;
  text[best] = QLatin1Char('\n');
  return text;
}

bool SelectionCreatePanel::setEntries(const QVector<Entry>& entries) {
  const QVector<Entry> shown = entries.mid(0, m_buttons.size());
  if (shown == m_entries) {
    return false;
  }
  m_entries = shown;
  // Changed in place: the same buttons, new names and icons.
  for (qsizetype index = 0; index < m_buttons.size(); ++index) {
    QToolButton* button = m_buttons.at(index);
    if (index < m_entries.size()) {
      const Entry& entry = m_entries.at(index);
      button->setText(buttonText(entry.name));
      button->setIcon(themeIcon(entry.icon));
      button->setToolTip(entry.tooltip.isEmpty() ? entry.name
                                                 : QStringLiteral("%1\n%2").arg(entry.name, entry.tooltip));
      button->setAccessibleName(entry.name);
      button->setCheckable(entry.checked >= 0);
      button->setChecked(entry.checked == 1);
      button->show();
    } else {
      button->hide();
      button->setText(QString());
      button->setIcon(QIcon());
      button->setToolTip(QString());
      button->setAccessibleName(QString());
      button->setChecked(false);
      button->setCheckable(false);
    }
  }
  setVisible(!m_entries.isEmpty());
  return true;
}

void SelectionCreatePanel::setSectionTitle(QWidget* title) {
  if (title == nullptr) {
    return;
  }
  setAccessibleName(title->accessibleName().isEmpty() ? this->title() : title->accessibleName());
  // No frame and no title of the group box's own, as AutoselectPanel.
  m_section = true;
  m_sectionTitle = title;
  setTitle(QString());
  setFlat(true);
  if (auto* column = qobject_cast<QVBoxLayout*>(layout())) {
    column->setContentsMargins(0, 6, 0, 0);
    column->setSpacing(4);
    column->insertWidget(0, title);
  }
}

void SelectionCreatePanel::setRowTitle(const QString& title) {
  if (title == m_rowTitle) {
    return;
  }
  m_rowTitle = title;
  setAccessibleName(title);
  if (!m_section) {
    setTitle(title);
  } else if (auto* section = qobject_cast<SectionTitle*>(m_sectionTitle)) {
    section->setText(title);
  } else if (auto* label = qobject_cast<QLabel*>(m_sectionTitle)) {
    label->setText(title);
  }
}

void SelectionCreatePanel::paintEvent(QPaintEvent* event) {
  if (m_section) {
    return; // the section title over the buttons is the panel's look
  }
  QGroupBox::paintEvent(event);
}

} // namespace mitcad
