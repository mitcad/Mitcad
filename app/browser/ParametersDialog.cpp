// SPDX-License-Identifier: MIT
#include "ParametersDialog.hpp"
#include "DocumentSnapshot.hpp"
#include "ParameterDrop.hpp"
#include "ParameterPathMenu.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
#include <cmath>
#include <functional>
#include <iterator>
#include <numeric>
#include <optional>
#include <utility>

#include <QAbstractItemDelegate>
#include <QAction>
#include <QApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QDateTime>
#include <QDialogButtonBox>
#include <QDir>
#include <QDragEnterEvent>
#include <QDragLeaveEvent>
#include <QDragMoveEvent>
#include <QDropEvent>
#include <QEvent>
#include <QFile>
#include <QFileInfo>
#include <QFocusEvent>
#include <QFontMetrics>
#include <QFormLayout>
#include <QHideEvent>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QItemSelectionModel>
#include <QJsonArray>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QLineEdit>
#include <QMenu>
#include <QMessageBox>
#include <QMouseEvent>
#include <QPaintEvent>
#include <QPainter>
#include <QPen>
#include <QPersistentModelIndex>
#include <QPixmap>
#include <QPointer>
#include <QPushButton>
#include <QRegularExpression>
#include <QResizeEvent>
#include <QScopedValueRollback>
#include <QScreen>
#include <QScrollBar>
#include <QSet>
#include <QSettings>
#include <QShowEvent>
#include <QSignalBlocker>
#include <QSizePolicy>
#include <QSlider>
#include <QStyle>
#include <QStyleOptionSlider>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>
#include <QTabBar>
#include <QTabWidget>
#include <QTimer>
#include <QToolButton>
#include <QToolTip>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/DesignTags.hpp"
#include "../framework/DesignWindows.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/ExpressionCheck.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/FitToScreen.hpp"
#include "../framework/Icons.hpp"
#include "../framework/Numbers.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/ParameterField.hpp"
#include "../framework/ParameterUnits.hpp"
#include "../framework/FormulaEditor.hpp"
#include "../framework/IdleCall.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "../framework/UserText.hpp"
#include "../framework/WhereUsedDialog.hpp"
#include "../framework/WindowStyle.hpp"
#include "../platform/MacParameters.hpp"
#include "../platform/NativeDialogs.hpp"
#include "../platform/NativeInlineEditor.hpp"
#include "../platform/MacDialogs.hpp"
#include "../forms/FormPage.hpp"
#include "../forms/FormPropertiesDialog.hpp"
#include "../forms/ParameterForm.hpp"
#include "../library/PartStar.hpp"
#include "DecimalAlignDelegate.hpp"
#include "DocumentHost.hpp"
#include "FavoriteParameterRows.hpp"
#include "ParameterColumns.hpp"
#include "ParameterDraftMessage.hpp"
#include "ParameterSort.hpp"
#include "ParametersSearch.hpp"
#include "TablesPage.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

QColor refusedText() { return themeColor(ColorRole::ErrorText); }
QColor refusedFill() { return themeColor(ColorRole::ErrorFill); }
constexpr int kNameRole = Qt::UserRole;     // the parameter's name (rows of parameters)
constexpr int kKindRole = Qt::UserRole + 1; // user, linked, model or reference
// The open panel's own parameter (mitcad#564): its name and expression are
// changed in the panel.
constexpr int kHeldRole = Qt::UserRole + 64;
// Limits (mitcad#665): which limit changed a row's value ("min", "max",
// "step", empty when none did), whether it has limits of its own, and in
// the Min, Max and Step cells its own limit and a feature's fixed one
// shown in its place.
constexpr int kLimitedRole = Qt::UserRole + 65;
constexpr int kHasLimitsRole = Qt::UserRole + 66;
constexpr int kOwnLimitRole = Qt::UserRole + 67;
constexpr int kFixedLimitRole = Qt::UserRole + 68;
// The model's unit of a row, in its Name cell (mitcad#1920): the Unit cell
// shows Number for a parameter without a unit.
constexpr int kUnitRole = Qt::UserRole + 69;
// Groups of user parameters (mitcad#2180): a group row's path, the group a
// parameter's row is in, and which section a section row is ("favorites",
// "users", "models"; grouped, "grouped" for the user parameters and
// "grouped-models" for the model parameters, mitcad#3255 and mitcad#4492).
constexpr int kGroupRole = Qt::UserRole + 70;
constexpr int kInGroupRole = Qt::UserRole + 71;
constexpr int kSectionRole = Qt::UserRole + 72;
// The expression as saved, in a parameter's Expression cell (mitcad#2672):
// the cell shows only the number of a literal in the row's own unit (`10`
// of `10 mm`), its editor and Edit Formula the expression as saved; a
// refused expression is what the cell shows. After NewParameterRowRole
// (MacParameters.hpp).
constexpr int kSavedExpressionRole = Qt::UserRole + 74;
// Why a user parameter's row cannot be deleted now, in its delete cell
// (mitcad#3177): its delete button's tooltip while the button is disabled,
// empty while it is enabled; the context menu's Delete and the Delete key
// read it.
constexpr int kDeleteRefusalRole = Qt::UserRole + 75;
// A heading row of the grouped views (mitcad#3255): its key (a model
// path's, a formula's, another use's, Not Used's), in its Name cell; a
// parameter's row that heads its uses has none.
constexpr int kHeadingRole = Qt::UserRole + 76;
// A new parameter's row's destination (mitcad#4495), in its Name cell: a
// group's full path for a row at the top of that group, empty for the row
// at the end of User Parameters.
constexpr int kDraftGroupRole = Qt::UserRole + 77;
// A read-only group of a linked skeleton's parameters (mitcad#6566), in its
// Name cell: its path, the linked component's name and the groups the
// parameters have there. Never in kGroupRole: nothing is renamed, moved into
// it or typed in it.
constexpr int kLinkedGroupRole = Qt::UserRole + 78;

// Whether User Parameters shows a parameter of the `parameters` query: the
// design's own, and those of its linked skeletons (mitcad#6566).
bool onUserTab(const QJsonObject& parameter) {
  const QString kind = parameter.value(QStringLiteral("kind")).toString();
  return kind == QStringLiteral("user") || kind == QStringLiteral("linked");
}

// Why a linked skeleton's parameter is not changed here (mitcad#6566), in
// the words of the model's refusal.
QString linkedParameterReason(const QString& name) {
  return mitcad::modelMessage(
      QStringLiteral("parameter %1 is a linked design's: change it in that design, then update the link").arg(name));
}

// The heading rows the user closed in the grouped views, by design
// (DocumentHost::designId), for the session (mitcad#3255).
QHash<QString, QSet<QString>>& collapsedHeadings() {
  static QHash<QString, QSet<QString>> headings;
  return headings;
}

// A group path as the model writes it (mitcad#2180): each name trimmed,
// joined with /.
QString plainGroupPath(const QString& text) {
  QStringList names;
  for (const QString& name : text.split(QLatin1Char('/'))) {
    names << name.trimmed();
  }
  return names.join(QLatin1Char('/'));
}

// A group's parent group, empty at the top; and its own name.
QString parentGroup(const QString& path) {
  const qsizetype at = path.lastIndexOf(QLatin1Char('/'));
  return at < 0 ? QString() : path.left(at);
}

QString groupLeaf(const QString& path) {
  return path.mid(path.lastIndexOf(QLatin1Char('/')) + 1);
}

// The Published column's header (mitcad#2691): the favorite star, yellow
// (docs/ui-conventions.md, Colors: the recorded exception), filled; its
// word in the tooltip and the accessible text.
QIcon publishedStarIcon() {
  const int side = uiIconSize(16);
  constexpr qreal kRatio = 2.0; // sharp on a high-density screen too
  QPixmap pixmap(QSize(side, side) * kRatio);
  pixmap.setDevicePixelRatio(kRatio);
  pixmap.fill(Qt::transparent);
  QPainter painter(&pixmap);
  painter.setRenderHint(QPainter::Antialiasing);
  paintPartStar(&painter, QRectF(0.0, 0.0, side, side), true, QColor());
  painter.end();
  return QIcon(pixmap);
}

// Whether a parameter group publishes its parameters (mitcad#2691): its
// own choice, else its parent's, up to the top level, which publishes
// none. `groups` is the `parameter_groups` query's `groups`.
bool groupPublishes(const QJsonArray& groups, QString path) {
  while (!path.isEmpty()) {
    for (const QJsonValue& value : groups) {
      const QJsonObject group = value.toObject();
      if (group.value(QStringLiteral("path")).toString() == path &&
          group.value(QStringLiteral("published")).isBool()) {
        return group.value(QStringLiteral("published")).toBool();
      }
    }
    path = parentGroup(path);
  }
  return false;
}

// Whether `path` is `group` or one of its subgroups.
bool inGroup(const QString& path, const QString& group) {
  return path == group || path.startsWith(group + QLatin1Char('/'));
}

// A row's key for keeping it selected: a parameter's name, or "group "
// and a group's path (no parameter name has a space).
QString rowKey(const QTreeWidgetItem* item) {
  if (item == nullptr) {
    return {};
  }
  const QString group = item->data(0, kGroupRole).toString();
  const QString linked = item->data(0, kLinkedGroupRole).toString();
  if (!linked.isEmpty()) {
    return QStringLiteral("linked group ") + linked; // mitcad#6566
  }
  return group.isEmpty() ? item->data(0, kNameRole).toString() : QStringLiteral("group ") + group;
}

// The collapsed groups of each design (DocumentHost::designId), kept for
// the session (mitcad#2180).
QHash<QString, QSet<QString>>& collapsedGroups() {
  static QHash<QString, QSet<QString>> groups;
  return groups;
}

// The designs (DocumentHost::designId) whose Published section the user
// folded, kept for the session (mitcad#2691: it filled a low window).
QSet<QString>& publishedFolded() {
  static QSet<QString> designs;
  return designs;
}

// The section (Favorites, User Parameters, Model Parameters) a row is in.
QString sectionOf(const QTreeWidgetItem* item) {
  while (item != nullptr && item->parent() != nullptr) {
    item = item->parent();
  }
  return item != nullptr ? item->data(0, kSectionRole).toString() : QString();
}

// The empty row at the end of User Parameters (mitcad#2202), in its Name
// cell: no parameter's row (its kNameRole is empty) and no group's.
constexpr int kNewRowRole = mac::NewParameterRowRole;

// What the empty row's Name cell shows until a name is typed.
QString newRowPlaceholder() { return QCoreApplication::translate("mitcad::ParametersDialog", "New parameter"); }

// The mark of a limited value in its cell.
QString limitMark(const QString& limited) {
  if (limited == QStringLiteral("max")) {
    return QStringLiteral("▲max");
  }
  if (limited == QStringLiteral("min")) {
    return QStringLiteral("▼min");
  }
  return QStringLiteral("◆step");
}

// The limits' JSON keys of the Min, Max and Step columns.
QString limitKey(int column, int minColumn, int maxColumn) {
  return column == minColumn ? QStringLiteral("min")
                             : column == maxColumn ? QStringLiteral("max") : QStringLiteral("step");
}

// A column as log lines name it, in English whatever the interface
// language (mitcad#1471): in the order of the dialog's Column enum.
QString columnLogName(int column) {
  static const char* const names[] = {"name", "unit", "expression", "value",  "comment", "favorite",
                                      "min",  "max",  "step",       "strict", "slider",  "delete"};
  return column >= 0 && column < int(std::size(names)) ? QString::fromLatin1(names[column])
                                                         : QString::number(column);
}

// The table's sort (mitcad#1866) in the settings: "<column> ascending" or
// "<column> descending" with the column as the log names it, or "none"
// for the creation order.
const char* const kSortSetting = "parameters/sort";
// The tabs' order the user dragged (mitcad#4492): the pages' names one
// space apart, "user model form tables" by default.
const char* const kTabOrderSetting = "parameters/tabOrder";
// The window's place and size where any Parameters window was last closed
// (mitcad#6043), QWidget::saveGeometry's bytes, and the widths of the
// columns the user dragged: "<column>=<width>" one space apart, the
// columns as the log names them ("name=230 expression=180").
const char* const kGeometrySetting = "parameters/geometry";
const char* const kColumnWidthsSetting = "parameters/columnWidths";
// The Form tab's Update on each change (mitcad#6708), on without a saved value.
const char* const kUpdateAtOnceSetting = "parameters/updateAtOnce";
// A section row's role on the Model Parameters tab while grouped with All
// parameters (mitcad#4492): the model parameters' grouped rows.
QString groupedModels() { return QStringLiteral("grouped-models"); }

QString refusedKey(const QString& name, int column) {
  return QStringLiteral("%1|%2").arg(name).arg(column);
}

// The whole expression in its cell's editor (mitcad#2179): the editor
// grows with its text from the cell's width over the next columns up to
// the table's width, moving left where the table ends, so that neither the
// start nor the end (under the fx button) is out of sight; a text longer
// than the table's width is shown whole, wrapped, under the editor
// (parameterExpressionWhole). `cell` is the cell's place in the viewport.
const char* const kCellRectProperty = "mitcadCellRect";
const char* const kWholeTextProperty = "mitcadWholeText";

// What the editor needs besides its text: the frame, the margins, the side
// buttons (fx) and room for the caret.
int editorChrome(const QLineEdit* edit) {
  const int frame = edit->hasFrame() ? 2 * edit->style()->pixelMetric(QStyle::PM_DefaultFrameWidth, nullptr, edit) : 0;
  const QMargins margins = edit->textMargins();
  int side = 0;
  for (const QToolButton* button : edit->findChildren<QToolButton*>()) {
    if (button->isVisibleTo(edit)) {
      side += std::max(button->width(), button->sizeHint().width()) + 4;
    }
  }
  return frame + margins.left() + margins.right() + side + 2 * 2 /* the editor's own margin */ + 8;
}

void fitWholeText(QLineEdit* edit, const QRect& cell) {
  QWidget* viewport = edit->parentWidget();
  if (viewport == nullptr || !cell.isValid()) {
    return;
  }
  edit->setProperty(kCellRectProperty, cell);
  const int available = std::max(cell.width(), viewport->width());
  // An empty one's example too (mitcad#7368).
  const QString shown = edit->text().isEmpty() ? edit->placeholderText() : edit->text();
  const int needed = edit->fontMetrics().horizontalAdvance(shown) + editorChrome(edit);
  const int width = std::clamp(needed, cell.width(), available);
  const int x = cell.left() + width > available ? std::max(0, available - width) : cell.left();
  edit->setMinimumWidth(0);
  edit->setMaximumWidth(QWIDGETSIZE_MAX);
  const QRect place(x, cell.top(), width, cell.height());
  if (edit->geometry() != place) {
    edit->setGeometry(place);
  }
  // Longer than the table is wide: the whole text, wrapped, under it.
  auto* whole = qobject_cast<QLabel*>(edit->property(kWholeTextProperty).value<QObject*>());
  if (needed <= available) {
    if (whole != nullptr) {
      whole->hide();
    }
    return;
  }
  if (whole == nullptr) {
    whole = new QLabel(viewport);
    whole->setObjectName(QStringLiteral("parameterExpressionWhole"));
    whole->setWordWrap(true);
    whole->setTextFormat(Qt::PlainText);
    whole->setFrameShape(QFrame::Box);
    whole->setAutoFillBackground(true);
    whole->setBackgroundRole(QPalette::Base);
    whole->setAttribute(Qt::WA_TransparentForMouseEvents);
    QObject::connect(edit, &QObject::destroyed, whole, &QObject::deleteLater);
    edit->setProperty(kWholeTextProperty, QVariant::fromValue<QObject*>(whole));
  }
  whole->setFont(edit->font());
  whole->setText(shown);
  whole->setContentsMargins(4, 2, 4, 2);
  const int height = whole->heightForWidth(width);
  const int below = place.bottom() + 1;
  const int y = below + height <= viewport->height() ? below : std::max(0, place.top() - height);
  whole->setGeometry(x, y, width, height);
  whole->show();
  whole->raise();
}

// The Expression column's delegate: its numbers on their decimal axis
// (mitcad#566) and its editor showing the whole text (mitcad#2179). A
// selected row's cells are painted as unselected on the row's band
// (mitcad#2955), as with every column of the table.
class ExpressionDelegate : public TableCellDelegate<DecimalAlignDelegate> {
public:
  ExpressionDelegate(QTreeWidget* tree, std::vector<int> columns, int expressionColumn)
      : TableCellDelegate<DecimalAlignDelegate>(tree, std::move(columns)), m_expressionColumn(expressionColumn) {
    // The Parameters cells' own look (mitcad#4540: the delegate serves any
    // view, this one keeps it). A cut expression loses its middle
    // (mitcad#5632): its start and its end, the name a lookup or a sum
    // ends with, stay in sight, the whole one in its tooltip.
    setCellStyle([expressionColumn](QStyleOptionViewItem* option, const QModelIndex& index) {
      mac::styleParameterCell(option, index);
      if (index.column() == expressionColumn) {
        option->textElideMode = Qt::ElideMiddle;
      }
    });
  }

  void updateEditorGeometry(QWidget* editor, const QStyleOptionViewItem& option,
                            const QModelIndex& index) const override {
    DecimalAlignDelegate::updateEditorGeometry(editor, option, index);
    auto* edit = qobject_cast<QLineEdit*>(editor);
    if (edit != nullptr && index.column() == m_expressionColumn) {
      fitWholeText(edit, option.rect);
    }
  }

  // An Expression cell's editor holds the expression as saved
  // (mitcad#2672), the cell maybe only its number.
  void setEditorData(QWidget* editor, const QModelIndex& index) const override {
    auto* edit = qobject_cast<QLineEdit*>(editor);
    const QVariant saved = index.data(kSavedExpressionRole);
    if (edit != nullptr && index.column() == m_expressionColumn && saved.isValid()) {
      edit->setText(saved.toString());
      return;
    }
    DecimalAlignDelegate::setEditorData(editor, index);
  }

protected:
  bool eventFilter(QObject* editor, QEvent* event) override {
    // The application losing activation leaves the expression in edit mode.
    // Committing it here would apply the draft before the user can open fx
    // and cancel the formula editor.
    if (event->type() == QEvent::FocusOut &&
        static_cast<QFocusEvent*>(event)->reason() == Qt::ActiveWindowFocusReason &&
        QApplication::activeWindow() == nullptr) {
      return false;
    }
    return DecimalAlignDelegate::eventFilter(editor, event);
  }

private:
  int m_expressionColumn;
};

// A bare number gets the parameter's unit ("30" in a
// millimetre parameter is "30 mm"), and a decimal point ("2,5" is
// "2.5 mm"; the model writes other expressions' decimal commas as points).
QString withUnit(const QString& expression, const QString& unit) {
  QString number;
  // A text parameter's expression is a text (mitcad#664), never a number
  // with a unit.
  if (isTextUnit(unit) || !parsePlainNumber(expression, &number)) {
    return expression;
  }
  return unit.isEmpty() ? number : number + QLatin1Char(' ') + unit;
}

// A parameter's value as its Value cell shows it (mitcad#2672): the number
// in its unit without the unit, which the Unit column says; a text
// parameter's text.
QString numberText(const QJsonObject& parameter) {
  return parameter.value(QStringLiteral("number_text")).toString(parameter.value(QStringLiteral("text")).toString());
}

// A refusal of a parameter's change in the dialog's message line: the
// model's words when they name the parameter already ("The expression of
// width uses …", mitcad#2181: no name said twice), else the name before
// them ("width: …").
QString refusalLine(const QString& name, const QString& problem) {
  const QRegularExpression word(QStringLiteral("(^|[^\\w])%1($|[^\\w])").arg(QRegularExpression::escape(name)),
                                QRegularExpression::UseUnicodePropertiesOption);
  return word.match(problem).hasMatch() ? problem : QStringLiteral("%1: %2").arg(name, problem);
}

// The problem an Expression cell's editor shows, kept on it (mitcad#2181).
const char* const kCellProblemProperty = "mitcadExpressionProblem";

// The empty Expression cell's example for a text parameter, its editor's
// placeholder and tooltip (mitcad#7368): the text in quotes. Other units'
// cells show none, as before. The editor gets a name the UI tests find it by.
void showTextExample(QLineEdit* editor, const QString& unit) {
  editor->setObjectName(QStringLiteral("parameterExpressionEditor"));
  if (isTextUnit(unit)) {
    editor->setPlaceholderText(textExpressionExample());
    editor->setToolTip(textExpressionHelp());
  }
}

// An Expression cell's text checked while it is typed (mitcad#2181): what
// is wrong in words in the dialog's message line (in place of the limits'
// preview), the part it is about marked in the editor; the message goes
// when the text is right again. The empty row's (mitcad#2202, `isNew`) is
// no parameter yet: its text is checked as a new parameter's value in the
// row's unit, `name` (what is typed in its Name, maybe nothing) only told.
void checkCellExpression(DocumentHost& host, QLabel* message, QLineEdit* editor, const QString& name,
                         const QString& unit, const QString& text, bool isNew = false) {
  const ExpressionProblem problem =
      checkExpression([&host](const QJsonObject& query) { return host.model().queryObject(query); }, text,
                      withUnit(text.trimmed(), unit), unit, isNew ? QString() : name);
  markExpressionRange(editor, problem.start, problem.end);
  const QString shown = editor->property(kCellProblemProperty).toString();
  const QString told = expressionProblemText(problem.message, unit, text);
  if (!problem.isEmpty()) {
    message->setText(told);
  } else if (!shown.isEmpty() && message->text() == shown) {
    message->clear();
  }
  message->setVisible(!message->text().isEmpty()); // no room while empty (mitcad#2202)
  if (told != shown) {
    editor->setProperty(kCellProblemProperty, told);
    qDebug().noquote() << QStringLiteral("Parameter %1 expression problem while typed: %2")
                              .arg(name, problem.isEmpty() ? QStringLiteral("none")
                                                           : QStringLiteral("%1 (marked %2..%3)")
                                                                 .arg(logname::text(problem.message))
                                                                 .arg(problem.start)
                                                                 .arg(problem.end));
  }
}

// New Group… and Move to Group ▸ New Group… (mitcad#2180): the new group's
// name, which may nest with / (Doors/Hinges), in `parent` when one is
// given. `make` runs the model command for the whole path and returns the
// model's reason when it refuses; the dialog stays open with it.
class GroupNameDialog : public QDialog {
  Q_DECLARE_TR_FUNCTIONS(mitcad::GroupNameDialog)

public:
  GroupNameDialog(const QString& title, const QString& parent, std::function<QString(const QString&)> make,
                  QWidget* parentWidget)
      : QDialog(parentWidget), m_parent(parent), m_make(std::move(make)) {
    setObjectName(QStringLiteral("parameterGroupDialog"));
    setWindowTitle(title);
    auto* form = new QFormLayout(this);
    if (!parent.isEmpty()) {
      form->addRow(tr("In"), new QLabel(parent));
    }
    m_name = new QLineEdit;
    m_name->setObjectName(QStringLiteral("parameterGroupName"));
    m_name->setToolTip(tr("The group's name; a / nests groups, as in Cabinet/Doors"));
    m_error = new QLabel;
    m_error->setObjectName(QStringLiteral("parameterGroupError"));
    m_error->setWordWrap(true);
    setErrorStyleSheet(m_error);
    form->addRow(tr("Name"), m_name);
    form->addRow(m_error);
    auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
    form->addRow(buttons);
    connect(buttons, &QDialogButtonBox::accepted, this, &GroupNameDialog::make);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    mac::styleParameterForm(this, form);
    mac::styleDialogButtons(buttons, nullptr, true);
    m_name->setFocus();
  }

  // The new group's whole path.
  QString path() const { return m_path; }

private:
  void make() {
    const QString name = plainGroupPath(m_name->text());
    QString problem;
    if (name.isEmpty()) {
      problem = tr("Give the group a name.");
    } else {
      m_path = m_parent.isEmpty() ? name : m_parent + QLatin1Char('/') + name;
      problem = m_make(m_path);
      if (problem.isEmpty()) {
        accept();
        return;
      }
    }
    m_error->setText(problem);
    qDebug().noquote() << QStringLiteral("Parameter group %1 refused: %2").arg(name, logname::text(problem));
  }

  QString m_parent;
  std::function<QString(const QString&)> m_make;
  QLineEdit* m_name;
  QLabel* m_error;
  QString m_path;
};

// F2 edits the current cell, as double-click does. The Menu key and
// Shift+F10 open the current row's context menu. User parameters dragged
// onto a group row, onto User Parameters or onto a row in a group go in
// that group (mitcad#2180): the table moves no row itself, the model
// moves the parameters and the table is built again. An editor of the
// empty row for a new parameter (mitcad#2202) closed by Tab, Enter, Escape
// or leaving it goes to `closed` with the column it edited and how it
// closed: the dialog moves along that row or creates the parameter (a tree
// view's own Tab goes to the row below).
//
// A slow second click on the Name of the row that is selected (alone) and
// current opens its Name's editor, as on a Browser row (mitcad#3412, the
// Browser's mitcad#177): once the double-click interval has passed without
// a second click, so that a double-click keeps its own action, and not
// after a drag, a key, another selection or a refresh of the rows. Which
// rows take it is the dialog's (`setSlowRename`).
//
// While its user parameters are dragged (mitcad#4501, GitHub
// mitcad/Mitcad#1570), the row under the pointer has the Browser's rounded
// frame around it: DropAllowed where a release puts them in a group (or
// User Parameters), DropRefused where it changes nothing, then with the
// drag's no-entry cursor, as the drag is refused there. The frame and the
// release ask the same `dropGroup`. It follows the row under the pointer
// while the view scrolls or opens a group by itself during the drag, and
// goes over blank space, when the drag leaves the table or is canceled
// (Escape), on the drop and when the rows are built again.
class ParameterTable : public QTreeWidget {
public:
  using Closed = std::function<void(int column, QAbstractItemDelegate::EndEditHint hint)>;
  ParameterTable(std::function<void(QTreeWidgetItem*, int)> edit, Closed closed)
      : m_edit(std::move(edit)), m_closed(std::move(closed)) {
    // The band reaches over the branch's room, which the view does not
    // repaint with a row whose selection changes.
    QWidget* rows = viewport();
    connect(selectionModel(), &QItemSelectionModel::selectionChanged, rows, [rows] { rows->update(); });
    // Another selection or current row forgets a slow second click.
    connect(selectionModel(), &QItemSelectionModel::selectionChanged, this, [this] { cancelSlowClick(); });
    connect(selectionModel(), &QItemSelectionModel::currentChanged, this, [this] { cancelSlowClick(); });
    m_renameTimer.setSingleShot(true);
    connect(&m_renameTimer, &QTimer::timeout, this, &ParameterTable::slowClickRename);
    TestSync::watch(&m_renameTimer); // UI tests wait for the editor to open
    // A drag's frame follows the row under the pointer when the view
    // scrolls near its edge or opens a group under the pointer by itself
    // (mitcad#4501): Qt sends no drag move for either.
    connect(verticalScrollBar(), &QScrollBar::valueChanged, this, [this] { followDropAim(); });
    connect(horizontalScrollBar(), &QScrollBar::valueChanged, this, [this] { followDropAim(); });
    connect(this, &QTreeView::expanded, this, [this] { followDropAim(); });
    connect(this, &QTreeView::collapsed, this, [this] { followDropAim(); });
  }

  // Which rows' Name a slow second click renames: the user parameters'
  // that may be renamed now.
  void setSlowRename(std::function<bool(const QTreeWidgetItem*)> renames) { m_renames = std::move(renames); }

  // Called when the rows' room changes width (mitcad#5572): a vertical
  // scroll bar that comes or goes, not only the window's resize.
  void setRoomChanged(std::function<void()> changed) { m_roomChanged = std::move(changed); }

  // The dialog's callbacks forgotten, as the dialog goes before the table.
  void detach() {
    cancelSlowClick();
    m_edit = nullptr;
    m_closed = nullptr;
    m_dropped = nullptr;
    m_takesKey = nullptr;
    m_pressKey = nullptr;
    m_renames = nullptr;
    m_roomChanged = nullptr;
  }

  // Forgets a slow second click that has not yet opened the editor (the
  // dialog calls it when it builds the rows again).
  void cancelSlowClick() {
    m_renameTimer.stop();
    m_renamePress = false;
    m_renameRow = QPersistentModelIndex();
  }

  // Called after a drop with the group's path, empty for User Parameters.
  void setDropped(std::function<void(const QString&)> dropped) { m_dropped = std::move(dropped); }

  // The window's own keys on the table (mitcad#3177: Undo, Redo, Delete)
  // while no cell is edited: `takes` says whether the window takes a key,
  // `press` runs it. A key taken is no shortcut's.
  void setOwnKeys(std::function<bool(const QKeyEvent*)> takes, std::function<void(const QKeyEvent*)> press) {
    m_takesKey = std::move(takes);
    m_pressKey = std::move(press);
  }

  // Which of `spans` (a heading row's names in its Name text, mitcad#3255)
  // the viewport's point `pos` is on; -1 for none. The text starts where
  // the style puts a cell's text after its icon.
  int spanAt(QTreeWidgetItem* item, const QPoint& pos, const QVector<QPair<int, int>>& spans) const {
    for (int i = 0; i < spans.size(); ++i) {
      const QPair<int, int> place = spanPlace(item, spans.at(i));
      if (pos.x() >= place.first && pos.x() < place.second) {
        return i;
      }
    }
    return -1;
  }

  // Where a span's name is in the viewport (for the log): its center.
  QPoint spanCenter(QTreeWidgetItem* item, const QPair<int, int>& span) const {
    const QPair<int, int> place = spanPlace(item, span);
    return QPoint((place.first + place.second) / 2, visualItemRect(item).center().y());
  }

  // The group a drop of this table's own rows (`ownDrag`) at `pos` (in the
  // viewport) puts parameters in; none outside User Parameters with No
  // grouping (parameterDropGroup, the same for the drop frame, mitcad#4501).
  std::optional<QString> dropGroup(bool ownDrag, const QPoint& pos) const {
    const QTreeWidgetItem* item = itemAt(pos);
    if (item == nullptr) {
      return parameterDropGroup(ownDrag, std::nullopt);
    }
    ParameterDropRow row;
    row.section = sectionOf(item);
    if (!item->data(0, kLinkedGroupRole).toString().isEmpty() ||
        item->data(0, kKindRole).toString() == QStringLiteral("linked")) {
      row.section = QStringLiteral("linked"); // read-only: takes no parameter (mitcad#6566)
    }
    row.sectionRow = item->parent() == nullptr;
    row.group = item->data(0, kGroupRole).toString();
    row.inGroup = item->data(0, kInGroupRole).toString();
    return parameterDropGroup(ownDrag, row);
  }

  // The drop frame forgotten (mitcad#4501): the dialog builds the rows
  // again.
  void clearDropAim() { endDropAim(QStringLiteral("rows built again")); }

protected:
  // A selected row, a group's or a parameter's, as the inset translucent
  // band of the accent (mitcad#2727, docs/ui-conventions.md, States), not
  // the style's square highlight.
  void drawRow(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    QTreeWidget::drawRow(painter, paintTableRowBand(painter, this, option, index), index);
  }

  // The viewport's resizes come here too (QAbstractScrollArea).
  void resizeEvent(QResizeEvent* event) override {
    QTreeWidget::resizeEvent(event);
    if (m_roomChanged) {
      m_roomChanged();
    }
  }

  bool event(QEvent* event) override {
    // The context menu's keys are the table's, not a shortcut's.
    if (event->type() == QEvent::ShortcutOverride && menuKey(static_cast<QKeyEvent*>(event))) {
      event->accept();
      return true;
    }
    // Nor are the window's own keys (mitcad#3177).
    if (event->type() == QEvent::ShortcutOverride && ownKey(static_cast<QKeyEvent*>(event))) {
      event->accept();
      return true;
    }
    return QTreeWidget::event(event);
  }

  // A press on the Name of the row selected alone and current, without
  // modifiers: perhaps the slow second click that renames it.
  void mousePressEvent(QMouseEvent* event) override {
    cancelSlowClick();
    m_dragRelease = false;
    const QPoint at = event->position().toPoint();
    m_renamePress = event->button() == Qt::LeftButton && event->modifiers() == Qt::NoModifier &&
                    slowRenameAt(itemAt(at), at);
    m_pressAt = at;
    QTreeWidget::mousePressEvent(event);
  }

  void mouseMoveEvent(QMouseEvent* event) override {
    // A drag is no slow second click.
    if (m_renamePress &&
        (event->position().toPoint() - m_pressAt).manhattanLength() >= QApplication::startDragDistance()) {
      m_renamePress = false;
    }
    QTreeWidget::mouseMoveEvent(event);
  }

  void mouseReleaseEvent(QMouseEvent* event) override {
    if (m_dragRelease) {
      // The release that ended the table's own drag (mitcad#4501), handed
      // back after the drag on some systems: it selects nothing, so that a
      // refused drop keeps the dragged rows selected.
      m_dragRelease = false;
      m_renamePress = false;
      setState(QAbstractItemView::NoState);
      event->accept();
      return;
    }
    const bool slowClick = m_renamePress && event->button() == Qt::LeftButton;
    m_renamePress = false;
    QTreeWidget::mouseReleaseEvent(event);
    const QPoint at = event->position().toPoint();
    QTreeWidgetItem* item = itemAt(at);
    if (slowClick && (at - m_pressAt).manhattanLength() < QApplication::startDragDistance() &&
        slowRenameAt(item, at)) {
      // Renamed once the time for a double-click has passed.
      m_renameRow = QPersistentModelIndex(indexFromItem(item, kNameColumn));
      m_renameTimer.start(QApplication::doubleClickInterval());
    }
  }

  void mouseDoubleClickEvent(QMouseEvent* event) override {
    // A double-click keeps its own action (the dialog's edit): no slow
    // second click.
    cancelSlowClick();
    QTreeWidget::mouseDoubleClickEvent(event);
  }

  void hideEvent(QHideEvent* event) override {
    cancelSlowClick();
    QTreeWidget::hideEvent(event);
  }

  void keyPressEvent(QKeyEvent* event) override {
    cancelSlowClick();
    if (event->key() == Qt::Key_F2 && m_edit && currentItem() != nullptr &&
        state() != QAbstractItemView::EditingState) {
      m_edit(currentItem(), currentColumn() >= 0 ? currentColumn() : 2);
      return;
    }
    if (menuKey(event) && currentItem() != nullptr && state() != QAbstractItemView::EditingState) {
      emit customContextMenuRequested(visualItemRect(currentItem()).center());
      return;
    }
    if (ownKey(event)) {
      event->accept();
      m_pressKey(event);
      return;
    }
    QTreeWidget::keyPressEvent(event);
  }

  // The table's own drag: the next release without a press in between
  // is the one that ended it (see mouseReleaseEvent).
  void startDrag(Qt::DropActions supportedActions) override {
    QTreeWidget::startDrag(supportedActions);
    m_dragRelease = true;
  }

  void dragEnterEvent(QDragEnterEvent* event) override {
    QTreeWidget::dragEnterEvent(event);
    // Its own rows only: the frame from the first row the drag is over.
    // The drag is taken anywhere here (Qt's answer), so that the moves
    // follow; a release before the first move asks dropGroup again.
    if (event->source() == this && event->isAccepted()) {
      m_dropAnswered = true;
      aimDropAt(event->position().toPoint());
    }
  }

  void dragMoveEvent(QDragMoveEvent* event) override {
    QTreeWidget::dragMoveEvent(event); // scrolls and opens groups while dragging
    const bool own = event->source() == this;
    const QPoint at = event->position().toPoint();
    const bool taken = dropGroup(own, at).has_value();
    if (taken) {
      event->setDropAction(Qt::MoveAction);
      event->accept();
    } else {
      // Refused: the drag shows the no-entry cursor, and a release here
      // ends it without a drop.
      event->ignore();
    }
    if (own) {
      m_dropAnswered = taken;
      aimDropAt(at);
    }
  }

  void dragLeaveEvent(QDragLeaveEvent* event) override {
    QTreeWidget::dragLeaveEvent(event);
    // Left the table, canceled (Escape) or let go where it was refused.
    endDropAim(QStringLiteral("left"));
  }

  void dropEvent(QDropEvent* event) override {
    const std::optional<QString> group = dropGroup(event->source() == this, event->position().toPoint());
    endDropAim(QStringLiteral("dropped"));
    // A copy for the drag, so that the view removes no row.
    event->setDropAction(Qt::CopyAction);
    event->accept();
    setState(QAbstractItemView::NoState);
    stopAutoScroll();
    viewport()->update();
    if (group && m_dropped) {
      m_dropped(*group);
    }
  }

  // The drop frame (mitcad#4501) over the rows: the Browser's rounded
  // 2 px frame around the row under the pointer, in DropAllowed or
  // DropRefused, inside the viewport.
  void paintEvent(QPaintEvent* event) override {
    QTreeWidget::paintEvent(event);
    QTreeWidgetItem* const item = m_dropRow.isValid() ? itemFromIndex(m_dropRow) : nullptr;
    if (item == nullptr) {
      return;
    }
    const QRectF frame = parameterDropFrame(visualItemRect(item), indentation(), viewport()->width());
    if (frame.isEmpty() || !frame.intersects(QRectF(viewport()->rect()))) {
      return;
    }
    QPainter painter(viewport());
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setPen(
        QPen(themeColor(m_dropAllowed ? ColorRole::DropAllowed : ColorRole::DropRefused, palette()), 2.0));
    painter.setBrush(Qt::NoBrush);
    painter.drawRoundedRect(frame, 3.0, 3.0);
  }

  void closeEditor(QWidget* editor, QAbstractItemDelegate::EndEditHint hint) override {
    QTreeWidgetItem* item = currentItem();
    if (item == nullptr || !item->data(0, kNewRowRole).toBool()) {
      QTreeWidget::closeEditor(editor, hint);
      return;
    }
    const int column = currentColumn();
    QTreeWidget::closeEditor(editor, QAbstractItemDelegate::NoHint);
    if (m_closed) {
      m_closed(column, hint);
    }
  }

private:
  // The Name column (ParametersDialog::kName).
  static constexpr int kNameColumn = 0;

  // Whether a click at `at` (in the viewport) on `item` is on a Name a
  // slow second click renames: the row selected alone and current, no
  // cell edited.
  bool slowRenameAt(QTreeWidgetItem* item, const QPoint& at) const {
    return item != nullptr && m_renames && item == currentItem() && item->isSelected() &&
           selectedItems().size() == 1 && state() != QAbstractItemView::EditingState &&
           indexAt(at).column() == kNameColumn && m_renames(item);
  }

  // The slow second click's time is up: the Name's editor, when the row is
  // still the one clicked, selected and current.
  void slowClickRename() {
    QTreeWidgetItem* item = m_renameRow.isValid() ? itemFromIndex(m_renameRow) : nullptr;
    m_renameRow = QPersistentModelIndex();
    if (item != nullptr && isVisible() && item == currentItem() && item->isSelected() &&
        state() != QAbstractItemView::EditingState && m_renames && m_renames(item)) {
      m_edit(item, kNameColumn);
    }
  }

  // A span of a row's Name text, from its first character for its length:
  // its left and right in the viewport, where the style puts the cell's
  // text after its icon.
  QPair<int, int> spanPlace(QTreeWidgetItem* item, const QPair<int, int>& span) const {
    QStyleOptionViewItem option;
    initViewItemOption(&option);
    option.rect = visualRect(indexFromItem(item, 0));
    option.text = item->text(0);
    option.font = item->font(0);
    option.icon = item->icon(0);
    option.features |= QStyleOptionViewItem::HasDisplay;
    if (!option.icon.isNull()) {
      option.features |= QStyleOptionViewItem::HasDecoration;
    }
    const QFontMetrics metrics(option.font);
    const QRect text = style()->subElementRect(QStyle::SE_ItemViewItemText, &option, this);
    const int left = text.left() + style()->pixelMetric(QStyle::PM_FocusFrameHMargin, nullptr, this) + 1;
    return {left + metrics.horizontalAdvance(option.text.left(span.first)),
            left + metrics.horizontalAdvance(option.text.left(span.first + span.second))};
  }

  static bool menuKey(const QKeyEvent* event) {
    return event->key() == Qt::Key_Menu || (event->key() == Qt::Key_F10 && event->modifiers() == Qt::ShiftModifier);
  }

  bool ownKey(const QKeyEvent* event) const {
    return m_takesKey && m_pressKey && state() != QAbstractItemView::EditingState && m_takesKey(event);
  }

  // A row in the drop frame's log lines (mitcad#4501): a parameter's and a
  // group's by their names, the empty row, a section's or a heading's row
  // by its label.
  static QString dropRowWords(const QTreeWidgetItem* item) {
    const QString name = item->data(0, kNameRole).toString();
    if (!name.isEmpty()) {
      return QStringLiteral("parameter %1").arg(name);
    }
    const QString group = item->data(0, kGroupRole).toString();
    if (!group.isEmpty()) {
      return QStringLiteral("group %1").arg(group);
    }
    if (item->data(0, kNewRowRole).toBool()) {
      return QStringLiteral("new parameter row");
    }
    return QStringLiteral("row %1").arg(item->text(0));
  }

  // The drag of this table's rows is at `at` (in the viewport): the frame
  // on the row there, green where a release now puts the parameters in a
  // group: dropGroup takes the row and the drag's last answer took the
  // drop (a release after a refused answer ends the drag without a drop).
  // Logged when it changes: "Parameters drop aim group Cabinet: allowed",
  // "...: refused", "Parameters drop aim nowhere" over blank space.
  void aimDropAt(const QPoint& at) {
    m_dragging = true;
    m_dragAt = at;
    QTreeWidgetItem* const item = itemAt(at);
    const bool allowed = item != nullptr && m_dropAnswered && dropGroup(true, at).has_value();
    QTreeWidgetItem* const shown = m_dropRow.isValid() ? itemFromIndex(m_dropRow) : nullptr;
    if (item == shown && allowed == m_dropAllowed && m_dropLogged) {
      return;
    }
    m_dropRow = item != nullptr ? QPersistentModelIndex(indexFromItem(item, 0)) : QPersistentModelIndex();
    m_dropAllowed = allowed;
    m_dropLogged = true;
    viewport()->update();
    if (item == nullptr) {
      qDebug().noquote() << QStringLiteral("Parameters drop aim nowhere");
      return;
    }
    qDebug().noquote() << QStringLiteral("Parameters drop aim %1: %2")
                              .arg(dropRowWords(item), allowed ? QStringLiteral("allowed") : QStringLiteral("refused"));
  }

  // The view scrolled or opened or closed a group during the drag: the
  // frame on the row now under the pointer.
  void followDropAim() {
    if (m_dragging) {
      aimDropAt(m_dragAt);
    }
  }

  // The drag is over here (`why`: left, dropped, rows built again): no
  // frame. Logged "Parameters drop aim cleared: <why>" when one was aimed.
  void endDropAim(const QString& why) {
    const bool was = m_dragging || m_dropRow.isValid();
    m_dragging = false;
    m_dropAnswered = false;
    m_dropAllowed = false;
    m_dropLogged = false;
    m_dropRow = QPersistentModelIndex();
    if (was) {
      viewport()->update();
      qDebug().noquote() << QStringLiteral("Parameters drop aim cleared: %1").arg(logname::text(why));
    }
  }

  std::function<void(QTreeWidgetItem*, int)> m_edit;
  std::function<void(const QString&)> m_dropped;
  Closed m_closed;
  std::function<bool(const QKeyEvent*)> m_takesKey;
  std::function<void(const QKeyEvent*)> m_pressKey;
  // A slow second click (mitcad#3412): the rows that take it, the press
  // that may be one and where it was, and the Name it renames when the
  // timer fires.
  std::function<bool(const QTreeWidgetItem*)> m_renames;
  std::function<void()> m_roomChanged; // mitcad#5572
  bool m_renamePress = false;
  QPoint m_pressAt;
  QTimer m_renameTimer;
  QPersistentModelIndex m_renameRow;
  // The drag of this table's rows (mitcad#4501): whether one is over the
  // table and where the pointer was last, whether its last answer took the
  // drop, and the row in the frame (gone with it), green or red, logged.
  bool m_dragging = false;
  QPoint m_dragAt;
  bool m_dropAnswered = false;
  QPersistentModelIndex m_dropRow;
  bool m_dropAllowed = false;
  bool m_dropLogged = false;
  // The table's drag has returned; the release that ended it may follow.
  bool m_dragRelease = false;
};

// The Name cells (mitcad#2202): the empty row's shows "New parameter" in
// the placeholder colour until a name is typed, and so does its editor.
// The other rows are painted as the table's own delegate paints them, a
// selected row's cells as unselected on the row's band (mitcad#2955).
class NameDelegate : public TableCellDelegate<QStyledItemDelegate> {
public:
  using TableCellDelegate<QStyledItemDelegate>::TableCellDelegate;

  QWidget* createEditor(QWidget* parent, const QStyleOptionViewItem& option,
                        const QModelIndex& index) const override {
    QWidget* editor = QStyledItemDelegate::createEditor(parent, option, index);
    if (auto* line = qobject_cast<QLineEdit*>(editor); line != nullptr && index.data(kNewRowRole).toBool()) {
      line->setPlaceholderText(newRowPlaceholder());
    }
    return editor;
  }

  // A driven dimension of a linked projection (mitcad#5756): after its
  // local name, the linked design's parameter it measures, read-only, in
  // TextSecondary and cut with "…" where the cell ends (whole in the
  // tooltip); nothing when the name alone fills the cell.
  void paint(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    TableCellDelegate<QStyledItemDelegate>::paint(painter, option, index);
    const QString source = index.data(kParameterSourceRole).toString();
    if (source.isEmpty()) {
      return;
    }
    QStyleOptionViewItem item(option);
    initStyleOption(&item, index);
    const QWidget* widget = item.widget;
    const QStyle* style = widget != nullptr ? widget->style() : QApplication::style();
    const QRect textRect = style->subElementRect(QStyle::SE_ItemViewItemText, &item, widget);
    const int margin = style->pixelMetric(QStyle::PM_FocusFrameHMargin, nullptr, widget) + 1;
    const QFontMetrics metrics(item.font);
    const int left = textRect.left() + margin + metrics.horizontalAdvance(item.text) + parameterSourceGap(metrics);
    const int right = textRect.right() - margin;
    if (left >= right) {
      return;
    }
    painter->save();
    painter->setFont(item.font);
    painter->setPen(themeColor(ColorRole::TextSecondary));
    painter->drawText(QRect(left, textRect.top(), right - left, textRect.height()), Qt::AlignLeft | Qt::AlignVCenter,
                      metrics.elidedText(source, Qt::ElideRight, right - left));
    painter->restore();
  }

protected:
  void initStyleOption(QStyleOptionViewItem* option, const QModelIndex& index) const override {
    QStyledItemDelegate::initStyleOption(option, index);
    mac::styleParameterCell(option, index);
    if (index.data(kNewRowRole).toBool() && option->text.isEmpty()) {
      option->text = newRowPlaceholder();
      option->palette.setColor(QPalette::Text, option->palette.color(QPalette::PlaceholderText));
    }
  }
};

// Where a slider's handle is in a slider of `size` (its own size, or the
// cell it fills before it is laid out).
QRect sliderHandleRect(const QSlider* slider, const QSize& size) {
  QStyleOptionSlider option;
  option.initFrom(slider);
  option.rect = QRect(QPoint(0, 0), size);
  option.state |= QStyle::State_Horizontal;
  option.orientation = slider->orientation();
  option.minimum = slider->minimum();
  option.maximum = slider->maximum();
  option.sliderPosition = slider->sliderPosition();
  option.sliderValue = slider->value();
  option.singleStep = slider->singleStep();
  option.pageStep = slider->pageStep();
  option.upsideDown = false;
  option.subControls = QStyle::SC_SliderGroove | QStyle::SC_SliderHandle;
  return slider->style()->subControlRect(QStyle::CC_Slider, &option, QStyle::SC_SliderHandle, slider);
}

// Import Parameters (mitcad#666): what importing a parameter CSV would do,
// as the model's `parameters_csv_preview` says, row by row; Import runs the
// import, Cancel leaves the design as it is.
class ImportPreviewDialog : public QDialog {
  Q_DECLARE_TR_FUNCTIONS(mitcad::ImportPreviewDialog)

public:
  ImportPreviewDialog(const QJsonObject& preview, const QString& file, QWidget* parent) : QDialog(parent) {
    setObjectName(QStringLiteral("parametersImportPreview"));
    setWindowTitle(tr("Import Parameters"));
    resize(780, 420);
    auto* layout = new QVBoxLayout(this);
    const bool table = preview.value(QStringLiteral("format")).toString() == QStringLiteral("parameter_table");
    const QString summary = preview.value(QStringLiteral("summary")).toString();
    auto* label = new QLabel(tr("%1 (%2): %3.")
                                 .arg(file,
                                      table ? tr("the parameter table of the .f3d application")
                                            : tr("a MitCad parameter table"),
                                      summary));
    label->setObjectName(QStringLiteral("parametersImportSummary"));
    label->setWordWrap(true);
    layout->addWidget(label);

    auto* rows = new QTreeWidget;
    rows->setObjectName(QStringLiteral("parametersImportRows"));
    panel::setCompactIndentation(rows, panel::Indent::Flat);
    rows->setRootIsDecorated(false);
    rows->setAlternatingRowColors(true);
    rows->setUniformRowHeights(true);
    rows->setSelectionMode(QAbstractItemView::NoSelection);
    rows->setColumnCount(6);
    rows->setHeaderLabels({tr("Name"), tr("Action"), tr("Expression"), tr("Value"), tr("Limits"), tr("Note")});
    rows->header()->resizeSection(0, 150);
    rows->header()->resizeSection(1, 150);
    rows->header()->resizeSection(2, 170);
    rows->header()->resizeSection(3, 100);
    rows->header()->resizeSection(4, 150);
    rows->header()->setStretchLastSection(true);
    qDebug().noquote() << QStringLiteral("Parameters import preview of %1: %2").arg(logname::file(file), summary);
    for (const QJsonValue& value : preview.value(QStringLiteral("rows")).toArray()) {
      const QJsonObject row = value.toObject();
      const QString name = row.value(QStringLiteral("name")).toString();
      const QString renamed = row.value(QStringLiteral("renamed")).toString();
      const QString action = row.value(QStringLiteral("action")).toString();
      const bool refused = action == QStringLiteral("refuse") || action == QStringLiteral("skip");
      const bool fromValue = row.value(QStringLiteral("from_value")).toBool();
      const QString expression = row.value(QStringLiteral("expression")).toString();
      const QString text = row.value(QStringLiteral("text")).toString();
      const QString reason = mitcad::modelMessage(row.value(QStringLiteral("reason")).toString());
      QStringList changes;
      for (const QJsonValue& change : row.value(QStringLiteral("changes")).toArray()) {
        changes << change.toString();
      }
      QStringList notes;
      for (const QJsonValue& note : row.value(QStringLiteral("notes")).toArray()) {
        notes << mitcad::modelMessage(note.toString());
      }
      QString shownAction;
      if (action == QStringLiteral("add")) {
        shownAction = tr("Add");
      } else if (action == QStringLiteral("change")) {
        shownAction = tr("Change: %1").arg(changes.join(QStringLiteral(", ")));
      } else if (action == QStringLiteral("unchanged")) {
        shownAction = tr("Unchanged");
      } else if (action == QStringLiteral("skip")) {
        shownAction = tr("Skipped");
      } else {
        shownAction = tr("Refused");
      }
      QStringList note;
      if (fromValue) {
        note << tr("From its value: %1").arg(reason);
      } else if (!reason.isEmpty()) {
        note << reason;
      }
      note << notes;
      // The limits after the import (mitcad#665): "min 10, max 80 mm,
      // step 0.5 mm, strict", and which one changed the value.
      const QJsonObject limitsOf = row.value(QStringLiteral("limits")).toObject();
      QStringList limitParts;
      for (const char* which : {"min", "max", "step"}) {
        const QString limit = limitsOf.value(QLatin1String(which)).toString();
        if (!limit.isEmpty()) {
          limitParts << QStringLiteral("%1 %2").arg(QLatin1String(which), limit);
        }
      }
      if (limitsOf.value(QStringLiteral("strict")).toBool()) {
        limitParts << QStringLiteral("strict");
      }
      const QString limits = limitParts.join(QStringLiteral(", "));
      const QString limited = row.value(QStringLiteral("limited")).toString();
      const QString shownText = limited.isEmpty() ? text : tr("%1 (limited by its %2)").arg(text, limited);
      const QString shownName = renamed.isEmpty() ? name : QStringLiteral("%1 → %2").arg(name, renamed);
      auto* item = new QTreeWidgetItem(rows, {shownName, shownAction, expression, shownText, limits,
                                              note.join(QStringLiteral("; "))});
      item->setToolTip(5, note.join(QLatin1Char('\n')));
      if (refused) {
        for (int column = 0; column < rows->columnCount(); ++column) {
          item->setForeground(column, refusedText());
        }
      }
      QString logged = QStringLiteral("Parameters import row %1").arg(name);
      if (!renamed.isEmpty()) {
        logged += QStringLiteral(" as %1").arg(renamed);
      }
      logged += QStringLiteral(": %1").arg(action);
      if (!changes.isEmpty()) {
        logged += QStringLiteral(" (%1)").arg(changes.join(QStringLiteral(", ")));
      }
      logged += refused ? QStringLiteral(": %1").arg(reason) : QStringLiteral(" %1 = %2").arg(expression, text);
      if (fromValue) {
        logged += QStringLiteral(", from its value: %1").arg(reason);
      }
      if (!limits.isEmpty()) {
        logged += QStringLiteral(", limits: %1").arg(limits);
      }
      if (!limited.isEmpty()) {
        logged += QStringLiteral(", limited by %1").arg(limited);
      }
      qDebug().noquote() << logged;
    }
    layout->addWidget(rows, 1);

    auto* buttons = new QDialogButtonBox;
    auto* importButton = new QPushButton(tr("Import"));
    importButton->setObjectName(QStringLiteral("parametersImportAccept"));
    auto* cancelButton = new QPushButton(tr("Cancel"));
    cancelButton->setObjectName(QStringLiteral("parametersImportCancel"));
    buttons->addButton(importButton, QDialogButtonBox::AcceptRole);
    buttons->addButton(cancelButton, QDialogButtonBox::RejectRole);
    // Nothing to import: only Cancel.
    const bool importable =
        preview.value(QStringLiteral("added")).toInt() + preview.value(QStringLiteral("changed")).toInt() > 0;
    importButton->setEnabled(importable);
    importButton->setDefault(importable);
    cancelButton->setDefault(!importable);
    layout->addWidget(buttons);
    connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    QPushButton* primary = importable ? importButton : cancelButton;
    // Return imports (or cancels when there is nothing to import) on every
    // platform: a confirmation, not a dialog of fields (mitcad#653).
    mac::styleDialogButtons(buttons, primary, true);
    primary->setFocus();
  }
};

// The tab bar of Edit Parameters: its tabs at least as high as the search
// at the row's end needs. A tab widget gives its corner widget no more height
// than its tab bar's hint less the bar's base, and the Windows style's tabs
// are lower than a line edit: the search stood 24 px high, below its
// minimum of 26, cut (0.94.0's Windows UI test parameter-tabs).
class SearchCornerTabBar : public QTabBar {
public:
  using QTabBar::QTabBar;
  void setCorner(QWidget* corner) {
    m_corner = corner;
    updateGeometry();
  }

protected:
  QSize tabSizeHint(int index) const override {
    QSize size = QTabBar::tabSizeHint(index);
    const bool horizontal = shape() == QTabBar::RoundedNorth || shape() == QTabBar::RoundedSouth ||
                            shape() == QTabBar::TriangularNorth || shape() == QTabBar::TriangularSouth;
    if (m_corner != nullptr && horizontal) {
      QWidget* tabs = parentWidget();
      const int base = (tabs != nullptr ? tabs->style() : style())->pixelMetric(QStyle::PM_TabBarBaseHeight, nullptr, tabs);
      size.setHeight(std::max(size.height(), m_corner->sizeHint().height() + base));
    }
    return size;
  }

private:
  QPointer<QWidget> m_corner;
};

// QTabWidget::setTabBar is protected.
class SearchCornerTabWidget : public QTabWidget {
public:
  SearchCornerTabWidget() : m_bar(new SearchCornerTabBar) {
    m_bar->setObjectName(QStringLiteral("parametersTabBar"));
    setTabBar(m_bar);
  }
  SearchCornerTabBar* searchTabBar() const { return m_bar; }

private:
  SearchCornerTabBar* m_bar;
};

// The bottom row's line of the edits not applied (mitcad#6708), in the room
// the buttons leave: elided at its end, whole in its tooltip.
class UnappliedNote : public QLabel {
public:
  UnappliedNote() {
    setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
    setTextFormat(Qt::PlainText);
  }
  void setNote(const QString& note) {
    m_note = note;
    setAccessibleName(note);
    fit();
  }

protected:
  void resizeEvent(QResizeEvent* event) override {
    QLabel::resizeEvent(event);
    fit();
  }

private:
  void fit() {
    const QString shown = fontMetrics().elidedText(m_note, Qt::ElideRight, contentsRect().width());
    setToolTip(shown == m_note ? QString() : m_note);
    if (shown != text()) {
      setText(shown);
    }
  }
  QString m_note;
};

} // namespace

ParametersDialog::ParametersDialog(DocumentHost& host, QWidget* parent)
    : QDialog(parent), m_host(host), m_sight(host, this) {
  setObjectName(QStringLiteral("parametersDialog"));
  // Its design is named in the row under the title bar (setDesignCue,
  // mitcad#6769).
  setWindowTitle(tr("Parameters"));
  setWindowIcon(themeIcon(QStringLiteral("parameters")));
  // Room for the limits' columns (mitcad#665), and for the tabs and the
  // OK row of mitcad#667 above and below the rows.
  resize(kParametersDialogWidth, 530);
  // The place and size any Parameters window was last closed at
  // (mitcad#6043); Qt moves a kept place no longer on a connected screen
  // onto one. Without one, the default size, centered over the design.
  // A natively presented window keeps the presenter's place and size.
  if (!nativeDialogsActive()) {
    m_placeKept = restoreGeometry(QSettings().value(QLatin1String(kGeometrySetting)).toByteArray());
  }
  m_keptWidths.assign(static_cast<std::size_t>(parameter_columns::Count), 0);
  auto* dialogLayout = new QVBoxLayout(this);
  // The design's dot and name across the window, right under its title bar
  // and outside the layout's margins (a layout's place for a menu bar), so
  // that they stand where a floated panel's title row has them.
  m_designRow = new DesignCueRow;
  m_designRow->setObjectName(QStringLiteral("parametersDesignRow"));
  dialogLayout->setMenuBar(m_designRow);
  // User Parameters and Model Parameters (mitcad#4492), Form and Tables
  // (mitcad#667); the user drags them into an order of their own.
  m_tabs = new SearchCornerTabWidget;
  m_tabs->setObjectName(QStringLiteral("parametersTabs"));
  m_tabs->setDocumentMode(true);
  m_tabs->setMovable(true);
  // The table's pane, on the parameter tab shown (showParameterPage).
  m_tablePane = new QWidget;
  m_tablePane->setObjectName(QStringLiteral("parametersTablePane"));
  auto* layout = new QVBoxLayout(m_tablePane);
  layout->setContentsMargins(0, 6, 0, 0);

  // A user parameter is added in the empty row at the end of User
  // Parameters and deleted by its row's button (mitcad#2202); Add User
  // Parameter above the table takes the keyboard to that row however long
  // the list is (mitcad#3269); New Group… beside it (mitcad#2180).
  auto* top = new QHBoxLayout;
  m_addParameter = new QPushButton(themeIcon(QStringLiteral("add")), tr("Add User Parameter"));
  m_addParameter->setObjectName(QStringLiteral("parametersAddParameter"));
  m_addParameter->setAutoDefault(false);
  updateAddParameterTip(false);
  // Groups of user parameters (mitcad#2180).
  m_newGroup = new QPushButton(themeIcon(QStringLiteral("folder")), tr("New Group…"));
  m_newGroup->setToolTip(tr("Make a group of user parameters, inside the selected group if there is one"));
  m_newGroup->setObjectName(QStringLiteral("parametersNewGroup"));
  m_newGroup->setAutoDefault(false);
  m_filter = new QLineEdit;
  m_filter->setObjectName(QStringLiteral("parametersFilter"));
  // The parameters as CSV (mitcad#666).
  m_import = new QPushButton(tr("Import…"));
  m_import->setObjectName(QStringLiteral("parametersImport"));
  m_import->setToolTip(tr("Import parameters from a CSV file"));
  m_import->setAutoDefault(false);
  m_export = new QPushButton(tr("Export…"));
  m_export->setObjectName(QStringLiteral("parametersExport"));
  m_export->setToolTip(tr("Export the parameters to a CSV file"));
  m_export->setAutoDefault(false);
  // The user parameters alone or all of them (mitcad#6294, GitHub
  // mitcad/Mitcad#1891).
  auto* exportMenu = new QMenu(m_export);
  exportMenu->setObjectName(QStringLiteral("parametersExportMenu"));
  exportMenu->setToolTipsVisible(true);
  fillExportMenu(exportMenu);
  m_export->setMenu(exportMenu);
  // Search above every tab (mitcad#4492): at the tab row's end.
  m_filter->setAccessibleName(tr("Search the parameters, the form and the tables"));
  m_filter->setPlaceholderText(tr("Search"));
  m_filter->setToolTip(tr("Find text on every tab: the tabs with a match are marked"));
  m_filter->setClearButtonEnabled(true);
  m_filter->setMinimumWidth(180);
  top->addWidget(m_addParameter);
  top->addWidget(m_newGroup);
  // Grouping by model location or by parameter name, and its scope
  // (mitcad#3255); the choice is the design's (followDesign).
  m_groupBy = new QComboBox;
  m_groupBy->setObjectName(QStringLiteral("parametersGrouping"));
  m_groupBy->setAccessibleName(tr("Grouping"));
  // Standard view (mitcad#4492, GitHub mitcad/Mitcad#1571): the trees as
  // they are without a usage grouping, also in a design without groups.
  m_groupBy->addItem(tr("Standard view"));
  m_groupBy->addItem(tr("Group by model location"));
  m_groupBy->addItem(tr("Group by parameter name"));
  m_groupBy->setItemData(0, tr("Saved groups on User Parameters, each owner's parameters on Model Parameters"),
                         Qt::ToolTipRole);
  m_groupBy->setItemData(1, tr("Each place in the model with the parameters it uses"), Qt::ToolTipRole);
  m_groupBy->setItemData(2, tr("Each parameter with the places that use it"), Qt::ToolTipRole);
  m_groupBy->setToolTip(tr("Standard view shows saved groups and owners; the other two show where parameters are used"));
  m_groupScope = new QComboBox;
  m_groupScope->setObjectName(QStringLiteral("parametersGroupScope"));
  m_groupScope->setAccessibleName(tr("Parameters grouped"));
  m_groupScope->addItem(tr("User parameters"));
  m_groupScope->addItem(tr("All parameters"));
  top->addWidget(m_groupBy);
  top->addWidget(m_groupScope);
  top->addStretch(1);
  // Only the parameters a limit changed (mitcad#665).
  m_limitedOnly = new QCheckBox(tr("Only limited"));
  m_limitedOnly->setObjectName(QStringLiteral("parametersLimitedOnly"));
  m_limitedOnly->setToolTip(tr("Show only the parameters whose value a minimum, maximum or step changed"));
  top->addWidget(m_limitedOnly);
  layout->addLayout(top);

  m_table = new ParameterTable(
      [this](QTreeWidgetItem* item, int column) { edit(item, column); },
      [this](int column, QAbstractItemDelegate::EndEditHint hint) {
        newRowEditorClosed(column, static_cast<int>(hint));
      });
  m_table->setObjectName(QStringLiteral("parametersTable"));
  panel::setCompactIndentation(m_table, panel::Indent::Tree);
  m_table->setColumnCount(12);
  m_table->setHeaderLabels({tr("Name"), tr("Unit"), tr("Expression"), tr("Value"), tr("Comment"), QStringLiteral("★"),
                            tr("Min"), tr("Max"), tr("Step"), tr("Strict"), tr("Slider"), QString()});
  // The delete buttons' column named by their icon (mitcad#5632), its
  // tooltip saying why some buttons are dimmed.
  m_table->headerItem()->setIcon(kDelete, themeIcon(QStringLiteral("delete")));
  m_table->headerItem()->setData(kDelete, Qt::AccessibleTextRole, tr("Delete"));
  m_table->headerItem()->setToolTip(
      kDelete, tr("Delete a user parameter; dimmed while something uses it, as its tooltip says"));
  m_table->headerItem()->setToolTip(kUnit, tr("Number for a number without a unit; Text for a text"));
  // Says that publishing stays in the design (mitcad#5678): the word alone
  // read as shared with the project's other designs. The input tooltip
  // limit (100 characters) leaves out the row's Form tab and card here.
  m_table->headerItem()->setToolTip(
      kFavorite, tr("Published: on the design's form and listed first. Other designs do not see it."));
  // Published right after Name (mitcad#2691), in sight in a narrow window
  // too; its header the yellow star with its word as the tooltip.
  m_table->header()->moveSection(m_table->header()->visualIndex(kFavorite), 1);
  m_table->headerItem()->setText(kFavorite, QString());
  m_table->headerItem()->setIcon(kFavorite, publishedStarIcon());
  m_table->headerItem()->setData(kFavorite, Qt::AccessibleTextRole, tr("Published"));
  m_table->headerItem()->setToolTip(kMin, tr("The smallest value: an expression, may use other parameters"));
  m_table->headerItem()->setToolTip(kMax, tr("The largest value: an expression, may use other parameters"));
  m_table->headerItem()->setToolTip(kStep, tr("Values are rounded to steps counted from the minimum"));
  // Both states in words (mitcad#5678): off, a value is clamped.
  m_table->headerItem()->setToolTip(
      kStrict, tr("Refuse a value below Min or above Max. Off: such a value is set to Min or Max."));
  m_table->headerItem()->setToolTip(kSlider, tr("Between the minimum and the maximum"));
  m_table->setEditTriggers(QAbstractItemView::NoEditTriggers);
  // Several user parameters at once for Move to Group and a drag
  // (mitcad#2180); the other commands work on the current row.
  m_table->setSelectionMode(QAbstractItemView::ExtendedSelection);
  m_table->setDragEnabled(true);
  m_table->setAcceptDrops(true);
  m_table->viewport()->setAcceptDrops(true);
  m_table->setDragDropMode(QAbstractItemView::DragDrop);
  m_table->setDefaultDropAction(Qt::MoveAction);
  m_table->setDropIndicatorShown(false);
  // A double-click renames a group row; it opens and closes the sections.
  m_table->setExpandsOnDoubleClick(false);
  m_table->setAlternatingRowColors(true);
  m_table->setUniformRowHeights(true);
  // The columns (mitcad#5572): each keeps its header's room, a cut label
  // ends in "…", Comment takes the free width (ParameterColumns).
  static_assert(static_cast<int>(kName) == parameter_columns::Name &&
                    static_cast<int>(kComment) == parameter_columns::Comment &&
                    static_cast<int>(kMin) == parameter_columns::Min &&
                    static_cast<int>(kSlider) == parameter_columns::Slider &&
                    static_cast<int>(kDelete) + 1 == parameter_columns::Count,
                "the fitted columns are the table's");
  setUpParameterHeader(m_table);
  readColumnWidths(); // the widths dragged in an earlier window (mitcad#6043)
  fitColumns(); // the wanted widths, narrowed only in a narrow window
  // A width the user drags is kept (Comment follows the others), and saved
  // for the next window when this one closes (mitcad#6043).
  connect(m_table->header(), &QHeaderView::sectionResized, this, [this](int column, int, int size) {
    if (!m_fittingColumns && column != kComment && isVisible()) {
      m_columnsByUser = true;
      if (column >= 0 && column < static_cast<int>(m_keptWidths.size())) {
        m_keptWidths[static_cast<std::size_t>(column)] = size;
      }
      fitColumns();
    }
  });
  // A vertical scroll bar that comes or goes changes the rows' room too.
  static_cast<ParameterTable*>(m_table)->setRoomChanged([this] { fitColumns(); });
  // Sorting (mitcad#1866): a header's click sorts by its column, the next
  // one in the reverse order, the third back to the creation order (Qt's
  // clearable sort indicator); the last choice comes from the settings.
  static_assert(kSlider == static_cast<int>(ParameterColumn::Slider), "the sort's columns are the table's");
  QHeaderView* header = m_table->header();
  header->setSectionsClickable(true);
  header->setSortIndicatorShown(true);
  header->setSortIndicatorClearable(true);
  const QStringList savedSort =
      QSettings().value(QLatin1String(kSortSetting)).toString().split(QLatin1Char(' '), Qt::SkipEmptyParts);
  if (savedSort.size() == 2) {
    for (int column = kName; column <= kSlider; ++column) {
      if (columnLogName(column) == savedSort.at(0)) {
        m_sortColumn = column;
        m_sortOrder = savedSort.at(1) == QStringLiteral("descending") ? Qt::DescendingOrder : Qt::AscendingOrder;
      }
    }
  }
  header->setSortIndicator(m_sortColumn, m_sortOrder);
  connect(header, &QHeaderView::sortIndicatorChanged, this, &ParametersDialog::sortBy);
  // The numbers of Expression and Value on one decimal axis each (mitcad#566).
  // A selected row's cells are painted as unselected, their text in its
  // usual colour on the row's band (mitcad#2955): a style may paint a
  // selected cell's fill and text in colours of its own, which hid the
  // Name, Unit and Comment of a selected row. Every column's delegate does
  // so; the default one serves Comment and the limits' columns.
  m_table->setItemDelegate(new TableCellDelegate<QStyledItemDelegate>(m_table));
  m_align = new ExpressionDelegate(m_table, {kExpression, kValue}, kExpression);
  m_table->setItemDelegateForColumn(kExpression, m_align);
  m_table->setItemDelegateForColumn(kValue, m_align);
  // Unit: Number for a parameter without a unit, edited in a Unit list
  // (mitcad#1920).
  m_table->setItemDelegateForColumn(kUnit, new TableCellDelegate<ParameterUnitDelegate>(m_table));
  // Name: the empty row's placeholder (mitcad#2202).
  m_table->setItemDelegateForColumn(kName, new NameDelegate(m_table));
  // The native cells line them up too (mitcad#1080).
  m_table->setProperty(NativeDecimalColumnsProperty,
                       QVariantList{static_cast<int>(kExpression), static_cast<int>(kValue)});
  layout->addWidget(m_table, 1);

  m_message = new QLabel;
  m_message->setObjectName(QStringLiteral("parametersMessage"));
  m_message->setWordWrap(true);
  setErrorStyleSheet(m_message);
  // No room while it is empty (mitcad#2202): setMessage shows it.
  m_message->hide();
  layout->addWidget(m_message);

  // The two parameter tabs (mitcad#4492): empty pages the table's pane
  // moves between.
  for (QWidget** page : {&m_userPage, &m_modelPage}) {
    *page = new QWidget;
    auto* box = new QVBoxLayout(*page);
    box->setContentsMargins(0, 0, 0, 0);
  }
  m_userPage->setObjectName(QStringLiteral("parametersUserPage"));
  m_modelPage->setObjectName(QStringLiteral("parametersModelPage"));
  // The design's own form, as the user of the design sees it (mitcad#2691):
  // its edits change the design as they would there, one undo step each, or
  // are held until Apply Changes (mitcad#6708).
  m_form = new ParameterForm([this](const QJsonObject& command) { formEdited(command); });
  m_form->setEmptyText(
      tr("No published parameters yet. Click a parameter's ★ in the User Parameters tab to put it on the form. A "
         "model parameter is moved to User Parameters first."));
  // The form keeps a form's width at the left itself (ParameterForm::kWidth):
  // its fields stay near their labels, and its controls' width does not
  // follow what the fields hold.
  // The page shows its scroll bar only while the form is higher than the
  // view and keeps the bar's room otherwise (mitcad#6527).
  m_formPage = new FormPage(m_form);
  m_formPage->setObjectName(QStringLiteral("parametersFormPage"));
  connect(m_formPage->verticalScrollBar(), &QScrollBar::rangeChanged, this,
          [this] { QTimer::singleShot(0, this, &ParametersDialog::logFormScrollBar); });
  connect(m_form, &ParameterForm::fieldMenuRequested, this,
          [this](const QString& name, const QPoint& at) { showFormMenu(name, QString(), at); });
  connect(m_form, &ParameterForm::sectionMenuRequested, this,
          [this](const QString& group, const QPoint& at) { showFormMenu(QString(), group, at); });
  connect(m_form, &ParameterForm::layoutChanged, this,
          [this] { QTimer::singleShot(0, this, &ParametersDialog::logLayout); });
  m_tablesPage = new TablesPage(host, m_sight);
  // The tabs in the user's order (parameters/tabOrder, by the pages' names),
  // the default User Parameters, Model Parameters, Form, Tables; a name the
  // setting lacks keeps its default place after the others.
  m_formPage->setProperty("parametersPageId", QStringLiteral("form"));
  m_tablesPage->setProperty("parametersPageId", QStringLiteral("tables"));
  m_userPage->setProperty("parametersPageId", QStringLiteral("user"));
  m_modelPage->setProperty("parametersPageId", QStringLiteral("model"));
  const QList<QWidget*> pages{m_userPage, m_modelPage, m_formPage, m_tablesPage};
  QList<QWidget*> ordered;
  const QStringList savedOrder =
      QSettings().value(QLatin1String(kTabOrderSetting)).toString().split(QLatin1Char(' '), Qt::SkipEmptyParts);
  for (const QString& id : savedOrder) {
    for (QWidget* page : pages) {
      if (pageId(page) == id && !ordered.contains(page)) {
        ordered << page;
      }
    }
  }
  for (QWidget* page : pages) {
    if (!ordered.contains(page)) {
      ordered << page;
    }
  }
  QStringList titles;
  for (QWidget* page : std::as_const(ordered)) {
    m_tabs->addTab(page, tabLabel(page));
    titles << tabLabel(page).remove(QLatin1Char('&'));
  }
  qDebug().noquote() << QStringLiteral("Parameters tab order: %1").arg(titles.join(QStringLiteral(", ")));
  // Search at the tab row's end, there on every tab (mitcad#4492).
  // The tab widget places its corner by the corner's size hint, and a line
  // edit's hint is narrower than its 180 px minimum, which then stood out
  // of the window's right edge: a holder whose layout reports the minimum.
  auto* searchCorner = new QWidget(m_tabs);
  searchCorner->setObjectName(QStringLiteral("parametersSearchCorner"));
  auto* searchLayout = new QHBoxLayout(searchCorner);
  searchLayout->setContentsMargins(0, 0, 0, 0);
  searchLayout->addWidget(m_filter);
  m_tabs->setCornerWidget(searchCorner, Qt::TopRightCorner);
  // The tabs as high as the search needs (SearchCornerTabBar).
  static_cast<SearchCornerTabWidget*>(m_tabs)->searchTabBar()->setCorner(searchCorner);
  dialogLayout->addWidget(m_tabs, 1);
  // One row at the bottom of the window (mitcad#2202): the Parameters
  // tab's Import…, Export… and Edit Formula… on the left, OK on the right,
  // on the window's margins. The Tables tab has its own Import CSV… and
  // Export CSV…: the parameters' buttons are hidden there.
  auto* bottom = new QHBoxLayout;
  bottom->addWidget(m_import);
  bottom->addWidget(m_export);
  // Alt+E: Alt+F is the Form tab's (mitcad#4492).
  m_formula = new QPushButton(tr("&Edit Formula…"));
  m_formula->setObjectName(QStringLiteral("parametersFormula"));
  m_formula->setAutoDefault(false);
  // A click leaves the keyboard where it is: an Expression cell being
  // edited stays open, and the button opens Edit Formula with what is
  // typed in it (mitcad#2290); Tab still reaches the button.
  m_formula->setFocusPolicy(Qt::TabFocus);
  m_formula->setToolTip(tr("Edit the selected parameter's formula and limits"));
  bottom->addWidget(m_formula);
  // The Form tab's own (mitcad#6708), in the same row, so that the form
  // keeps its height: Update on each change at the left, the edits not
  // applied in words, and the buttons for all of them.
  m_updateAtOnceBox = new QCheckBox(tr("Update &on each change"));
  m_updateAtOnceBox->setObjectName(QStringLiteral("parametersUpdateAtOnce"));
  m_updateAtOnceBox->setToolTip(tr("Compute the design after each change; off, change several and apply them together"));
  m_updateAtOnce = QSettings().value(QLatin1String(kUpdateAtOnceSetting), true).toBool();
  m_updateAtOnceBox->setChecked(m_updateAtOnce);
  m_form->setHolding(!m_updateAtOnce);
  bottom->addWidget(m_updateAtOnceBox);
  auto* unapplied = new UnappliedNote;
  unapplied->setObjectName(QStringLiteral("parametersUnapplied"));
  setRoleStyleSheet(unapplied, ColorRole::InfoText);
  m_unapplied = unapplied;
  bottom->addWidget(m_unapplied, 1);
  bottom->addStretch(0);
  m_revertChanges = new QPushButton(tr("&Revert Changes"));
  m_revertChanges->setObjectName(QStringLiteral("parametersRevertChanges"));
  m_revertChanges->setAutoDefault(false);
  bottom->addWidget(m_revertChanges);
  m_applyChanges = new QPushButton(tr("&Apply Changes"));
  m_applyChanges->setObjectName(QStringLiteral("parametersApplyChanges"));
  m_applyChanges->setAutoDefault(false);
  bottom->addWidget(m_applyChanges);
  connect(m_updateAtOnceBox, &QCheckBox::toggled, this, &ParametersDialog::setUpdateAtOnce);
  connect(m_revertChanges, &QPushButton::clicked, this, &ParametersDialog::revertHeldEdits);
  connect(m_applyChanges, &QPushButton::clicked, this,
          [this] { afterEventWhenIdle(m_host, this, [this, show = m_sight.onEdit()] { applyHeldEdits(show); }); });
  connect(m_form, &ParameterForm::typed, this, &ParametersDialog::updateHeldRow);
  auto* buttons = new QDialogButtonBox;
  m_ok = new QPushButton(tr("OK"));
  m_ok->setObjectName(QStringLiteral("parametersOK"));
  m_ok->setAutoDefault(false);
  buttons->addButton(m_ok, QDialogButtonBox::AcceptRole);
  bottom->addWidget(buttons);
  dialogLayout->addLayout(bottom);
  // A table's change changes the values of the parameters that use it.
  connect(m_tablesPage, &TablesPage::changed, this, &ParametersDialog::refresh);
  connect(m_tabs, &QTabWidget::currentChanged, this, &ParametersDialog::tabShown);
  // A tab dragged to another place (mitcad#4492): the order kept.
  connect(m_tabs->tabBar(), &QTabBar::tabMoved, this, [this] { saveTabOrder(); });
#ifdef Q_OS_MACOS
  // The next and the previous tab by macOS's own keys (mitcad#4658):
  // Command+Shift+] and [ (Command+} and Command+{) and Control+Tab and
  // Control+Shift+Tab. The tab widget's own Ctrl+Tab is Command+Tab on
  // macOS, which the system keeps for switching applications, and macOS
  // has no Alt+letter keys for the tabs.
  const auto stepTab = [this](int step) {
    const int count = m_tabs->count();
    m_tabs->setCurrentIndex((m_tabs->currentIndex() + step + count) % count);
  };
  auto* nextTab = new QAction(this);
  nextTab->setShortcuts({QKeySequence(Qt::CTRL | Qt::Key_BraceRight), QKeySequence(Qt::META | Qt::Key_Tab)});
  connect(nextTab, &QAction::triggered, this, [stepTab] { stepTab(1); });
  addAction(nextTab);
  auto* previousTab = new QAction(this);
  previousTab->setShortcuts(
      {QKeySequence(Qt::CTRL | Qt::Key_BraceLeft), QKeySequence(Qt::META | Qt::SHIFT | Qt::Key_Backtab)});
  connect(previousTab, &QAction::triggered, this, [stepTab] { stepTab(-1); });
  addAction(previousTab);
#endif
  // The table's pane on the parameter tab shown first, or on User
  // Parameters while another tab is first.
  showParameterPage(m_tabs->currentWidget() == m_modelPage ? m_modelPage : m_userPage);
  // The bottom row offers only the shown tab's actions (mitcad#2202).
  const bool parametersFirst = m_tabs->currentWidget() == m_userPage || m_tabs->currentWidget() == m_modelPage;
  for (QPushButton* button : {m_import, m_export, m_formula}) {
    button->setVisible(parametersFirst);
  }
  m_shownTab = m_tabs->currentWidget();
  updateHeldRow();
  m_table->setFocus();
  mac::styleParametersDialog(this, m_table, m_filter, m_ok);
  mac::styleDialogButtons(buttons, m_ok);

  connect(m_ok, &QPushButton::clicked, this, &QDialog::accept);
  connect(m_formula, &QPushButton::clicked, this, &ParametersDialog::editFormula);
  connect(m_import, &QPushButton::clicked, this, &ParametersDialog::importParameters);
  // Search filters the parameters' rows and finds the other tabs' text
  // (mitcad#4492).
  connect(m_filter, &QLineEdit::textChanged, this, [this] {
    applyFilter();
    searchTabs(true);
  });
  connect(m_limitedOnly, &QCheckBox::toggled, this, [this](bool on) {
    applyFilter();
    searchTabs(false); // the parameter tabs' marks follow (mitcad#4492)
    QStringList shown;
    for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
      const QString name = (*it)->data(kName, kNameRole).toString();
      if (!name.isEmpty() && !(*it)->isHidden() && !shown.contains(name)) {
        shown << name;
      }
    }
    qDebug().noquote() << QStringLiteral("Parameters only limited: %1: %2")
                              .arg(on ? QStringLiteral("on") : QStringLiteral("off"),
                                   shown.isEmpty() ? QStringLiteral("none") : shown.join(QStringLiteral(", ")));
  });
  // A single click's parameter into the sketch's value field waits for the
  // time of a double-click (mitcad#4577).
  m_rowInsert = new QTimer(this);
  m_rowInsert->setSingleShot(true);
  connect(m_rowInsert, &QTimer::timeout, this, &ParametersDialog::insertClickedRow);
  TestSync::watch(m_rowInsert); // UI tests wait for the name to go in
  connect(m_table, &QTreeWidget::itemDoubleClicked, this, [this](QTreeWidgetItem* item, int column) {
    // A double-click keeps its own action: its first click's parameter
    // goes into no value field (mitcad#4577).
    if (m_rowInsert->isActive()) {
      m_rowInsert->stop();
      qDebug().noquote() << QStringLiteral("Parameter row %1 not inserted: a double-click").arg(m_rowInsertName);
    }
    m_rowInsertName.clear();
    m_rowInsertField = nullptr;
    m_lastDoubleClick = QDateTime::currentMSecsSinceEpoch();
    // A section's row opens and closes (the tree does not on a
    // double-click, which renames a group row, mitcad#2180).
    if (item != nullptr && item->data(kName, kNameRole).toString().isEmpty() &&
        item->data(kName, kGroupRole).toString().isEmpty() && !item->data(kName, kNewRowRole).toBool()) {
      item->setExpanded(!item->isExpanded());
      return;
    }
    edit(item, column);
  });
  connect(m_table, &QTreeWidget::itemChanged, this, &ParametersDialog::cellEdited);
  connect(m_table, &QTreeWidget::itemSelectionChanged, this, &ParametersDialog::updateButtons);
  connect(m_table, &QTreeWidget::itemExpanded, this,
          [this](QTreeWidgetItem* item) { groupExpansionChanged(item, true); });
  connect(m_table, &QTreeWidget::itemCollapsed, this,
          [this](QTreeWidgetItem* item) { groupExpansionChanged(item, false); });
  // The empty row (mitcad#2202): a click edits its cell; leaving the row
  // for another one makes it a parameter when it has a name and an
  // expression.
  connect(m_table, &QTreeWidget::itemClicked, this, [this](QTreeWidgetItem* item, int column) {
    // (A click on the cell being edited goes to its editor.)
    if (item != nullptr && item->data(kName, kNewRowRole).toBool()) {
      edit(item, column);
    }
  });
  // A parameter's row into the sketch's value field that has the keyboard
  // (mitcad#4577).
  connect(m_table, &QTreeWidget::itemClicked, this, &ParametersDialog::rowClicked);
  // A slow second click on a user parameter's Name renames it, as a
  // Browser row (mitcad#3412): not a group's, a section's or the empty
  // row's, nor a model parameter's, nor the open panel's own parameter;
  // nor while a sketch's value field waits for a parameter's row
  // (mitcad#4577: the click puts it in).
  static_cast<ParameterTable*>(m_table)->setSlowRename([this](const QTreeWidgetItem* item) {
    return rowInsertTarget() == nullptr && !item->data(kName, kNameRole).toString().isEmpty() &&
           item->data(kName, kKindRole).toString() == QStringLiteral("user") &&
           !item->data(kName, kNewRowRole).toBool() && !item->data(kName, kHeldRole).toBool() &&
           item->flags().testFlag(Qt::ItemIsEditable);
  });
  connect(m_table, &QTreeWidget::currentItemChanged, this,
          [this](QTreeWidgetItem* current, QTreeWidgetItem* previous) {
            if (!m_building && previous != nullptr && previous != current &&
                previous->data(kName, kNewRowRole).toBool()) {
              // The draft of the row left, wherever it goes (mitcad#4495).
              createFromDraft(false, previous->data(kName, kDraftGroupRole).toString());
            }
            // The empty row becomes current without a selection
            // (mitcad#2202): Edit Formula… follows it too (mitcad#2290).
            updateButtons();
          });
  // User parameters dropped on a group (mitcad#2180), moved once the drag
  // has ended.
  static_cast<ParameterTable*>(m_table)->setDropped([this](const QString& group) {
    const QStringList names = selectedUserParameters();
    if (names.isEmpty()) {
      return;
    }
    qDebug().noquote() << QStringLiteral("Parameters dropped on %1: %2")
                              .arg(group.isEmpty() ? QStringLiteral("User Parameters") : group,
                                   names.join(QStringLiteral(", ")));
    afterEventWhenIdle(m_host, this,
                       [this, names, group, show = m_sight.onEdit()] { moveToGroup(names, group, show); });
  });
  // Undo, Redo and Delete on the table (mitcad#3177).
  static_cast<ParameterTable*>(m_table)->setOwnKeys(
      [this](const QKeyEvent* key) { return tableKey(key) != TableKey::None; },
      [this](const QKeyEvent* key) { pressTableKey(tableKey(key)); });
  // A user parameter's row: Add Comment… for an AI agent (mitcad#1119) and
  // Move to Group ▸; a group's row: New Group…, Rename, Delete
  // (mitcad#2180).
  m_table->setContextMenuPolicy(Qt::CustomContextMenu);
  connect(m_table, &QTreeWidget::customContextMenuRequested, this, &ParametersDialog::showContextMenu);
  connect(m_newGroup, &QPushButton::clicked, this, &ParametersDialog::newGroup);
  connect(m_addParameter, &QPushButton::clicked, this, &ParametersDialog::addUserParameter);
  // Grouping (mitcad#3255): a choice in either list regroups the table.
  connect(m_groupBy, qOverload<int>(&QComboBox::activated), this, [this](int index) {
    ParameterGroupingChoice choice = m_grouping;
    choice.grouping = index == 1 ? ParameterGrouping::Location : index == 2 ? ParameterGrouping::Name
                                                                            : ParameterGrouping::None;
    chooseGrouping(choice, QStringLiteral("the grouping list"));
  });
  connect(m_groupScope, qOverload<int>(&QComboBox::activated), this, [this](int index) {
    ParameterGroupingChoice choice = m_grouping;
    choice.scope = index == 1 ? ParameterGroupScope::All : ParameterGroupScope::User;
    chooseGrouping(choice, QStringLiteral("the scope list"));
  });
  // Beside the design's name (mitcad#8100); last in the Tab order, after OK.
  m_keepVisible = new QCheckBox(tr("&Keep visible"), m_designRow);
  m_keepVisible->setObjectName(QStringLiteral("parametersKeepVisible"));
  m_keepVisible->setToolTip(tr("Keep this window open when you choose another design's tab"));
  m_designRow->setTrailing(m_keepVisible);
  setTabOrder(m_ok, m_keepVisible);
  connect(m_keepVisible, &QCheckBox::toggled, this, [this](bool keep) {
    keepDesignWindow(this, keep);
    qDebug().noquote() << QStringLiteral("Parameters window keep visible: %1")
                              .arg(keep ? QStringLiteral("on") : QStringLiteral("off"));
    emit keepVisibleChanged(keep);
  });
  refresh();
}

QTreeWidgetItem* ParametersDialog::addRow(QTreeWidgetItem* parent, const QJsonObject& parameter) {
  const QString name = parameter.value(QStringLiteral("name")).toString();
  const bool user = parameter.value(QStringLiteral("kind")).toString() == QStringLiteral("user");
  // A linked skeleton's parameter (mitcad#6566): changed in that design, so
  // no cell of its row is edited.
  const bool linked = parameter.value(QStringLiteral("kind")).toString() == QStringLiteral("linked");
  auto* row = new QTreeWidgetItem(parent);
  row->setText(kName, name);
  // Number for a parameter without a unit (mitcad#1920): display only; the
  // model's unit is in kUnitRole, and the sort and the filter read the model.
  const QString unit = parameter.value(QStringLiteral("unit")).toString();
  row->setText(kUnit, unitDisplayText(unit));
  row->setData(kName, kUnitRole, unit);
  // No unit the Unit column says already (mitcad#2672): Value the number in
  // the row's unit, Expression the number alone of a literal in that unit
  // (`10` of `10 mm`), any other expression as written (`1 in`, `w + 1 mm`).
  // The expression as saved stays for the cell's editor and Edit Formula.
  const QString expression = parameter.value(QStringLiteral("expression")).toString();
  row->setText(kExpression, parameter.value(QStringLiteral("shown_expression")).toString(expression));
  row->setData(kExpression, kSavedExpressionRole, expression);
  row->setText(kValue, numberText(parameter));
  row->setText(kComment, parameter.value(QStringLiteral("comment")).toString());
  // An elided comment shows whole in its tooltip (mitcad#5572).
  row->setToolTip(kComment, row->text(kComment));
  row->setData(kName, kNameRole, name);
  row->setFlags(row->flags() | Qt::ItemIsEditable | Qt::ItemIsUserCheckable);
  // Its group (mitcad#2180): a user parameter's row under User Parameters
  // is dragged to another group and takes a drop as its group does.
  row->setData(kName, kInGroupRole, linked ? QString() : parameter.value(QStringLiteral("group")).toString());
  if (linked) {
    row->setFlags(row->flags() & ~(Qt::ItemIsEditable | Qt::ItemIsUserCheckable));
  }
  if (!user || sectionOf(parent) != QStringLiteral("users")) {
    row->setFlags(row->flags() & ~(Qt::ItemIsDragEnabled | Qt::ItemIsDropEnabled));
  }
  // What a driven dimension measures: renamed, never set (mitcad#231).
  const bool reference = parameter.value(QStringLiteral("kind")).toString() == QStringLiteral("reference");
  // A text parameter (mitcad#664): its value is its text; no limits, no
  // slider.
  const bool text = isTextUnit(unit);
  row->setData(kName, kKindRole,
               user        ? QStringLiteral("user")
               : linked    ? QStringLiteral("linked")
               : reference ? QStringLiteral("reference")
                           : QStringLiteral("model"));
  for (const int column : {kName, kUnit, kExpression, kValue, kComment, kFavorite, kMin, kMax, kStep, kStrict, kSlider}) {
    const bool limit = column == kMin || column == kMax || column == kStep;
    const bool editable = !linked && (column == kName || (column == kExpression && !reference) || column == kComment ||
                                      (column == kUnit && user) || (limit && !reference && !text));
    row->setData(column, NativeEditableRole, editable);
    row->setData(column, NativeControlIdentifierRole,
                 QStringLiteral("parameter.%1.%2").arg(name).arg(column));
  }
  if (reference) {
    row->setToolTip(kExpression, tr("Measured by a driven dimension; make it driving to set it"));
  }
  // The linked design's parameter a driven dimension of a linked projection
  // measures (mitcad#5756): shown beside the local name, which alone is
  // renamed; the whole text in the tooltip.
  const QString source = parameter.value(QStringLiteral("source_parameter")).toString();
  if (linked) {
    // The linked component beside the name, as above (mitcad#6566).
    const QString component = parameter.value(QStringLiteral("source_component")).toString();
    row->setData(kName, kParameterSourceRole, tr("from %1").arg(component));
    row->setToolTip(kName, parameter.value(QStringLiteral("source_gone")).toBool()
                               ? tr("The design of the linked component %1 no longer has %2: %3 keeps its last value")
                                     .arg(component, source, name)
                               : tr("%1 follows %2 of the linked component %3").arg(name, source, component));
  } else if (!source.isEmpty()) {
    const QString component = parameter.value(QStringLiteral("source_component")).toString();
    row->setData(kName, kParameterSourceRole, tr("from %1").arg(source));
    row->setToolTip(kName, tr("%1 measures %2 of the linked component %3").arg(name, source, component));
  }
  // Published on the design's form (mitcad#2691; `favorite` before it):
  // only a user parameter is, so a dimension's row has no star.
  if (user) {
    row->setCheckState(kFavorite, isPublished(parameter) ? Qt::Checked : Qt::Unchecked);
    // One literal, so the translation lookups find the whole text.
    row->setToolTip(
        kFavorite,
        tr("Published: on the design's form (Form tab, Published Parameters card). Other designs do not see it."));
  } else if (!reference && !linked) {
    // Why a model parameter's row has no star, and the way to one
    // (mitcad#4788, GitHub mitcad/Mitcad#1640): its context menu's Move to
    // User Parameters.
    row->setToolTip(kFavorite,
                    tr("Only user parameters are published: its context menu moves it to User Parameters"));
  } else {
    row->setToolTip(kFavorite, tr("Only user parameters are published"));
  }
  // A cut expression is whole in its tooltip (mitcad#5632), with the
  // parameters it uses.
  const QStringList uses = parameter.value(QStringLiteral("dependencies")).toVariant().toStringList();
  if (!reference) {
    QStringList tip;
    if (!row->text(kExpression).isEmpty()) {
      tip << row->text(kExpression);
    }
    if (!uses.isEmpty()) {
      tip << tr("Uses %1").arg(uses.join(QStringLiteral(", ")));
    }
    if (linked) {
      tip << linkedParameterReason(name); // mitcad#6566
    }
    row->setToolTip(kExpression, tip.join(QLatin1Char('\n')));
  } else if (!uses.isEmpty()) {
    row->setToolTip(kExpression, tr("Uses %1").arg(uses.join(QStringLiteral(", "))));
  }
  // Limits (mitcad#665): its own in Min, Max and Step, else a feature's
  // fixed ones in grey; the mark of a limited value and why.
  const QJsonObject limits = parameter.value(QStringLiteral("limits")).toObject();
  const QJsonArray intrinsic = parameter.value(QStringLiteral("intrinsic")).toArray();
  const QJsonObject fixed = intrinsic.isEmpty() ? QJsonObject() : intrinsic.first().toObject();
  row->setData(kName, kHasLimitsRole, !limits.isEmpty());
  for (const int column : {kMin, kMax, kStep}) {
    const QString key = limitKey(column, kMin, kMax);
    const QString own = limits.value(key).toString();
    row->setData(column, kOwnLimitRole, own);
    const QString fixedText = fixed.value(key + QStringLiteral("_text")).toString();
    if (!own.isEmpty()) {
      row->setText(column, own);
      const QString value = limits.value(key + QStringLiteral("_text")).toString();
      if (value != own) {
        row->setToolTip(column, QStringLiteral("%1 = %2").arg(own, value));
      }
    } else if (!fixedText.isEmpty()) {
      row->setText(column, fixedText);
      row->setData(column, kFixedLimitRole, fixedText);
      row->setForeground(column, m_table->palette().color(QPalette::Disabled, QPalette::Text));
      row->setToolTip(column, tr("Fixed by %1 (%2): %3")
                                  .arg(fixed.value(QStringLiteral("feature_name")).toString(),
                                       fixed.value(QStringLiteral("slot")).toString(),
                                       fixed.value(QStringLiteral("describe")).toString()));
    }
  }
  if (!reference && !text && !linked) {
    row->setCheckState(kStrict, limits.value(QStringLiteral("strict")).toBool() ? Qt::Checked : Qt::Unchecked);
    row->setToolTip(kStrict,
                    tr("Strict: refuse a value below Min or above Max. Off: such a value is set to Min or Max."));
  }
  if (text) {
    row->setToolTip(kValue, tr("A text: %1").arg(parameter.value(QStringLiteral("text")).toString()));
  }
  const QString limited = parameter.value(QStringLiteral("limited")).toString();
  row->setData(kName, kLimitedRole, limited);
  if (!limited.isEmpty()) {
    row->setText(kValue, QStringLiteral("%1 → %2 %3")
                             .arg(parameter.value(QStringLiteral("unclamped_number_text"))
                                      .toString(parameter.value(QStringLiteral("unclamped_text")).toString()),
                                  numberText(parameter), limitMark(limited)));
    QStringList why{parameter.value(QStringLiteral("limit_message")).toString()};
    const QString bound = limits.value(limited).toString();
    if (!bound.isEmpty()) {
      why << tr("%1 = %2").arg(limited == QStringLiteral("min")   ? tr("Minimum")
                               : limited == QStringLiteral("max") ? tr("Maximum")
                                                                  : tr("Step"),
                               bound);
    }
    const QStringList from = parameter.value(QStringLiteral("limit_references")).toVariant().toStringList();
    if (!from.isEmpty()) {
      why << tr("The limits use %1").arg(from.join(QStringLiteral(", ")));
    }
    row->setToolTip(kValue, why.join(QLatin1Char('\n')));
  }
  if (!reference && !text && !linked && !m_scope.holds(parameter)) {
    addSlider(row, parameter);
  }
  markOption(row, parameter);
  for (const int column : {kName, kUnit, kExpression, kComment, kMin, kMax, kStep}) {
    const auto refused = m_refused.constFind(refusedKey(name, column));
    if (refused != m_refused.cend()) {
      // A refused unit as the Unit list shows it: Number for none (mitcad#1920).
      row->setText(column, column == kUnit ? unitDisplayText(refused.value().first) : refused.value().first);
      if (column == kExpression) {
        row->setData(kExpression, kSavedExpressionRole, refused.value().first); // edited as shown
      }
      if (!mac::styleRefusedParameter(row, column)) {
        row->setForeground(column, refusedText());
        row->setBackground(column, refusedFill());
      }
      row->setToolTip(column, refused.value().second);
    }
  }
  if (m_scope.holds(parameter)) {
    // The open panel's own value (mitcad#564).
    row->setData(kName, kHeldRole, true);
    for (const int column : {kName, kExpression}) {
      row->setData(column, NativeEditableRole, false);
      row->setToolTip(column, m_scope.holdReason(name));
    }
  }
  if (user) {
    addDeleteButton(row, parameter);
  }
  return row;
}

// A user parameter's delete button at the end of its row (mitcad#2202):
// a flat icon button, disabled while something uses the parameter (the
// `parameters` query's `used_by`) or the open panel holds it, with the
// reason in its tooltip; a click deletes the parameter, one undo step.
void ParametersDialog::addDeleteButton(QTreeWidgetItem* row, const QJsonObject& parameter) {
  const QString name = parameter.value(QStringLiteral("name")).toString();
  const QStringList users = parameter.value(QStringLiteral("used_by")).toVariant().toStringList();
  auto* button = new QToolButton;
  button->setObjectName(QStringLiteral("parameterDelete_%1").arg(name));
  button->setIcon(themeIcon(QStringLiteral("delete")));
  button->setAutoRaise(true);
  button->setFocusPolicy(Qt::NoFocus);
  button->setAccessibleName(tr("Delete %1").arg(name));
  QString tip = tr("Delete %1").arg(name);
  if (!users.isEmpty()) {
    // In the words of the model's refusal of `delete_parameter`.
    tip = mitcad::modelMessage(
        QStringLiteral("parameter %1 is used by %2").arg(name, users.join(QStringLiteral(", "))));
  } else if (m_scope.holds(parameter)) {
    tip = m_scope.holdReason(name);
  }
  const bool deletable = users.isEmpty() && !m_scope.holds(parameter);
  button->setEnabled(deletable);
  button->setToolTip(tip);
  row->setToolTip(kDelete, tip);
  row->setData(kDelete, kDeleteRefusalRole, deletable ? QString() : tip);
  row->setData(kDelete, NativeControlIdentifierRole, QStringLiteral("parameter.%1.delete").arg(name));
  m_table->setItemWidget(row, kDelete, button);
  connect(button, &QToolButton::clicked, this, [this, name] { deleteParameter(name); });
}

void ParametersDialog::markOption(QTreeWidgetItem* row, const QJsonObject& parameter) {
  const QString name = parameter.value(QStringLiteral("name")).toString();
  const configurations::OptionReport* option = m_options.option(name);
  if (option == nullptr && !parameter.value(QStringLiteral("option")).toBool()) {
    return;
  }
  row->setIcon(kName, themeIcon(QStringLiteral("configurations")));
  // The configuration's words (mitcad#968, docs/ui-conventions.md
  // "Configurations").
  QStringList tip{tr("An option of the configuration (Configurations…)")};
  QString logged = name;
  if (option != nullptr && option->driven) {
    tip << tr("By formula: calculated from its expression; neither a chooser nor automatic adjustment sets it");
  }
  if (option != nullptr && !option->restrictedBy.isEmpty()) {
    const configurations::Domain& allowed = option->allowed;
    const QString rules = option->restrictedBy.join(QStringLiteral(", "));
    const QString narrowed = tr("Allowed values now: %2 (restricted by %1)").arg(rules, allowed.summary());
    tip << narrowed;
    logged += QStringLiteral(" (narrowed by %1: %2)").arg(rules, allowed.summary());
    if (allowed.kind == configurations::Domain::Kind::Range) {
      // The rules' bounds as a feature's fixed limits are shown: in grey
      // where the parameter has none of its own, else in the tooltip.
      const std::pair<int, QString> bounds[] = {{kMin, allowed.min ? allowed.minText : QString()},
                                                {kMax, allowed.max ? allowed.maxText : QString()},
                                                {kStep, allowed.step ? allowed.stepText : QString()}};
      const configurations::Domain& domain = option->domain;
      const QString own[] = {domain.min ? domain.minText : QString(), domain.max ? domain.maxText : QString(),
                             domain.step ? domain.stepText : QString()};
      for (int i = 0; i < 3; ++i) {
        const int column = bounds[i].first;
        const QString& bound = bounds[i].second;
        if (bound.isEmpty() || bound == own[i]) {
          continue;
        }
        const QString why = tr("Restricted to %1 by %2").arg(bound, rules);
        if (row->data(column, kOwnLimitRole).toString().isEmpty()) {
          row->setText(column, bound);
          row->setData(column, kFixedLimitRole, bound);
          row->setForeground(column, m_table->palette().color(QPalette::Disabled, QPalette::Text));
          row->setToolTip(column, why);
        } else {
          row->setToolTip(column, row->toolTip(column).isEmpty() ? why : row->toolTip(column) + QLatin1Char('\n') + why);
        }
      }
    } else {
      const QString value = row->toolTip(kValue);
      row->setToolTip(kValue, value.isEmpty() ? narrowed : value + QLatin1Char('\n') + narrowed);
    }
  }
  row->setToolTip(kName, tip.join(QLatin1Char('\n')));
  if (!m_optionRows.contains(logged)) {
    m_optionRows << logged;
  }
}

// The table and the pages go with the dialog's widgets, after this
// destructor and the dialog's members: a field still in use then (a rename
// the window closed under it, mitcad#3412; a column's name of a window kept
// visible as its design closes) commits as it loses the focus, and the
// table's selection changes as its rows go, which must not reach the dialog,
// its EditSight or the host any more.
ParametersDialog::~ParametersDialog() {
  // Closed with its design window while open: no hide event comes
  // (mitcad#6043).
  if (isVisible()) {
    saveWindowPlace();
  }
  m_rowInsert->stop(); // no parameter's row into a field after the window (mitcad#4577)
  static_cast<ParameterTable*>(m_table)->detach();
  m_table->selectionModel()->disconnect(this);
  m_table->model()->disconnect(this);
  m_table->disconnect(this);
  m_tablesPage->detach();
  m_form->detach();
  m_form->disconnect(this);
}

void ParametersDialog::setDesignCue(const QString& design, int tag, const QColor& override) {
  if (!m_designRow->setDesignCue(design, tag, override)) {
    return;
  }
  // Which of several windows' boxes it is, for a screen reader.
  m_keepVisible->setAccessibleDescription(tr("Parameters of %1").arg(design));
  qDebug().noquote() << QStringLiteral("Parameters window design cue: '%1' %2")
                            .arg(logname::design(design), designDotDescription(tag, override));
}

DocumentHost& ParametersDialog::designInSight() {
  m_sight.onEdit()();
  return m_host;
}

void ParametersDialog::refresh() {
  updateScope(); // what is edited now (mitcad#564)
  // The configuration's options (mitcad#807); none when the design has no
  // table or the model cannot report it.
  m_options = configurations::Report();
  m_optionRows.clear();
  try {
    if (!configurations::readTable(m_host.model().queryObject(configurations::configurationsQuery()))
             .options.isEmpty()) {
      m_options = configurations::readReport(m_host.model().queryObject(configurations::configureQuery()));
    }
  } catch (const std::exception&) {
    m_options = configurations::Report();
  }
  // The row selected stays selected; a row just renamed or added is
  // (mitcad#1866), wherever the sort puts it.
  // The selected row, not the current one: the empty row (mitcad#2202) can
  // be edited while the row just added stays selected.
  QString current = std::exchange(m_select, QString());
  // With several rows selected (mitcad#2180), the current one when it is
  // among them.
  QTreeWidgetItem* item = m_table->currentItem();
  if (item == nullptr || !item->isSelected()) {
    const QList<QTreeWidgetItem*> selectedBefore = m_table->selectedItems();
    if (!selectedBefore.isEmpty()) {
      item = selectedBefore.first();
    }
  }
  if (item != nullptr && current.isEmpty()) {
    current = rowKey(item); // a group's row too (mitcad#2180)
  }
  m_building = true;
  // Rows built again: no slow second click on the old ones (mitcad#3412).
  static_cast<ParameterTable*>(m_table)->cancelSlowClick();
  // Nor a drop frame on them (mitcad#4501); a drag still over the table
  // aims again at its next move.
  static_cast<ParameterTable*>(m_table)->clearDropAim();
  m_table->clear();
  QJsonArray parameters;
  QHash<QString, QString> featureNames;
  QHash<QString, QString> shownFeatures; // a mount frame's origin in words (mitcad#7050)
  try {
    parameters = m_host.model().queryArray(QStringLiteral("parameters"));
    for (const QJsonValue& value : m_host.model()
                                       .queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}})
                                       .value(QStringLiteral("features"))
                                       .toArray()) {
      const QJsonObject feature = value.toObject();
      const QString uid = feature.value(QStringLiteral("uid")).toString();
      const QString name = feature.value(QStringLiteral("name")).toString();
      featureNames.insert(uid, name);
      shownFeatures.insert(
          uid, DocumentSnapshot::Feature::shownName(feature.value(QStringLiteral("type")).toString(), name));
    }
  } catch (const std::exception& e) {
    setMessage(mitcad::modelMessage(e.what()));
  }
  // Grouped by model location or by parameter name (mitcad#3255): the
  // design's choice, and where the model has the parameters used.
  followDesign();
  const bool grouped = m_grouping.grouping != ParameterGrouping::None;
  const bool groupAll = grouped && m_grouping.scope == ParameterGroupScope::All;
  QHash<QString, QVector<ParameterReference>> locations;
  if (grouped) {
    try {
      locations = readParameterLocations(
          m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("parameter_locations")}}));
    } catch (const std::exception& e) {
      setMessage(mitcad::modelMessage(e.what()));
    }
  }
  // The published parameters first (P9, mitcad#2691: the favorites
  // before); they stay in their own groups too.
  auto* favorites = new QTreeWidgetItem(m_table, {tr("Published")});
  // Grouped, the user parameters' section holds the grouped rows
  // (mitcad#3255); with all parameters the model parameters' section holds
  // theirs, each on its own tab (mitcad#4492).
  auto* users = new QTreeWidgetItem(m_table, {tr("User Parameters")});
  auto* models = new QTreeWidgetItem(m_table, {tr("Model Parameters")});
  // Section rows' stable identifiers (native tests, mitcad#814).
  favorites->setData(kName, NativeControlIdentifierRole, QStringLiteral("parameters.group.favorites"));
  users->setData(kName, NativeControlIdentifierRole, QStringLiteral("parameters.group.users"));
  favorites->setData(kName, kSectionRole, QStringLiteral("favorites"));
  // A grouped section takes no drop: its headings are no groups.
  users->setData(kName, kSectionRole, grouped ? QStringLiteral("grouped") : QStringLiteral("users"));
  models->setData(kName, NativeControlIdentifierRole, QStringLiteral("parameters.group.models"));
  models->setData(kName, kSectionRole, groupAll ? groupedModels() : QStringLiteral("models"));
  // Only User Parameters takes dropped parameters (mitcad#2180); no
  // section is dragged.
  for (QTreeWidgetItem* section : {favorites, users, models}) {
    if (section == nullptr) {
      continue;
    }
    section->setFlags(section->flags() & ~Qt::ItemIsDragEnabled);
    if (section != users || grouped) {
      section->setFlags(section->flags() & ~Qt::ItemIsDropEnabled);
    }
  }
  // The groups of the user parameters (mitcad#2180) under User Parameters,
  // before the parameters: a parent before its subgroups, in the order
  // they were made, or by name when the rows sort by Name.
  QHash<QString, QTreeWidgetItem*> groupRows;
  m_groupPaths.clear();
  try {
    for (const QJsonValue& value : m_host.model()
                                       .queryObject({{QStringLiteral("query"), QStringLiteral("parameter_groups")}})
                                       .value(QStringLiteral("groups"))
                                       .toArray()) {
      m_groupPaths << value.toObject().value(QStringLiteral("path")).toString();
    }
  } catch (const std::exception&) {
    m_groupPaths.clear(); // a model without groups
  }
  QStringList groupOrder = m_groupPaths;
  if (m_sortColumn == kName) {
    // Name by name, a parent before its subgroups in either order.
    const Qt::SortOrder order = m_sortOrder;
    std::stable_sort(groupOrder.begin(), groupOrder.end(), [order](const QString& a, const QString& b) {
      const QStringList left = a.split(QLatin1Char('/'));
      const QStringList right = b.split(QLatin1Char('/'));
      for (qsizetype i = 0; i < std::min(left.size(), right.size()); ++i) {
        const int compared = naturalCompare(left.at(i), right.at(i));
        if (compared != 0) {
          return order == Qt::AscendingOrder ? compared < 0 : compared > 0;
        }
      }
      return left.size() < right.size();
    });
  }
  const QSet<QString> collapsed = collapsedGroups().value(m_host.designId());
  // Grouped (mitcad#3255): the headings instead of the user's groups,
  // which stay as they are for No grouping.
  if (grouped) {
    groupOrder.clear();
  }
  for (const QString& path : std::as_const(groupOrder)) {
    QTreeWidgetItem* parent = groupRows.value(parentGroup(path), users);
    auto* row = new QTreeWidgetItem(parent, {groupLeaf(path)});
    row->setData(kName, kGroupRole, path);
    row->setData(kName, NativeControlIdentifierRole, QStringLiteral("parameters.group.user.%1").arg(path));
    row->setData(kName, NativeEditableRole, true);
    row->setIcon(kName, themeIcon(QStringLiteral("folder")));
    //: %1 a group's name, %2 a key's: "Group Size: double-click or F2 renames it".
    row->setToolTip(kName, tr("Group %1: double-click or %2 renames it")
                               .arg(path, QKeySequence(Qt::Key_F2).toString(QKeySequence::NativeText)));
    row->setFlags((row->flags() | Qt::ItemIsEditable | Qt::ItemIsDropEnabled) &
                  ~(Qt::ItemIsDragEnabled | Qt::ItemIsUserCheckable));
    row->setFirstColumnSpanned(true);
    groupRows.insert(path, row);
  }
  // The groups of the linked skeletons' parameters (mitcad#6566) after the
  // user's own, each named after its linked component, with the groups the
  // parameters have in that design under it; read-only.
  QHash<QString, QTreeWidgetItem*> linkedRows;
  if (!grouped) {
    for (const QJsonValue& value : std::as_const(parameters)) {
      const QJsonObject parameter = value.toObject();
      if (parameter.value(QStringLiteral("kind")).toString() != QStringLiteral("linked")) {
        continue;
      }
      QTreeWidgetItem* parent = users;
      QString path;
      for (const QString& name : parameter.value(QStringLiteral("group")).toString().split(QLatin1Char('/'))) {
        const bool component = path.isEmpty();
        path += component ? name : QString(QLatin1Char('/') + name);
        QTreeWidgetItem*& row = linkedRows[path];
        if (row == nullptr) {
          row = new QTreeWidgetItem(parent, {name});
          row->setData(kName, kLinkedGroupRole, path);
          row->setData(kName, NativeControlIdentifierRole, QStringLiteral("parameters.group.linked.%1").arg(path));
          row->setIcon(kName, themeIcon(component ? QStringLiteral("component") : QStringLiteral("folder")));
          row->setToolTip(kName, tr("Parameters of the linked component %1, read-only: change them in its design, "
                                    "then update the link")
                                     .arg(parameter.value(QStringLiteral("source_component")).toString()));
          row->setFlags(row->flags() & ~(Qt::ItemIsEditable | Qt::ItemIsDragEnabled | Qt::ItemIsDropEnabled |
                                         Qt::ItemIsUserCheckable));
          row->setFirstColumnSpanned(true);
        }
        parent = row;
      }
    }
  }
  QHash<QString, QTreeWidgetItem*> owners;
  QStringList names;
  QStringList rows; // for the log
  QStringList limitedRows;
  QStringList favored;
  // The rows in the sorted order (mitcad#1866), each within its group;
  // the groups, the features' among them, in the creation order.
  std::vector<int> order(static_cast<size_t>(parameters.size()));
  std::iota(order.begin(), order.end(), 0);
  if (m_sortColumn >= 0) {
    order = sortedParameterOrder(parameters, static_cast<ParameterColumn>(m_sortColumn), m_sortOrder);
  }
  for (const int index : order) {
    const QJsonObject parameter = parameters.at(index).toObject();
    if (isPublished(parameter)) {
      favored << parameter.value(QStringLiteral("name")).toString();
      addRow(favorites, parameter);
    }
  }
  if (favored.isEmpty()) {
    delete favorites;
    favorites = nullptr;
  }
  for (const QJsonValue& value : parameters) {
    const QJsonObject parameter = value.toObject();
    names << parameter.value(QStringLiteral("name")).toString();
    // A limited value with its mark (mitcad#665).
    const QString limited = parameter.value(QStringLiteral("limited")).toString();
    rows << QStringLiteral("%1 = %2 (%3%4)")
                .arg(names.last(), parameter.value(QStringLiteral("expression")).toString(),
                     parameter.value(QStringLiteral("text")).toString(),
                     limited.isEmpty() ? QString() : QString(QLatin1Char(' ') + limitMark(limited)));
    if (!groupAll && !onUserTab(parameter)) {
      const QString owner = parameter.value(QStringLiteral("owner")).toString();
      if (!owners.contains(owner)) {
        auto* group = new QTreeWidgetItem(models, {shownFeatures.value(owner, owner)});
        group->setData(kName, NativeControlIdentifierRole,
                       QStringLiteral("parameters.group.%1").arg(featureNames.value(owner, owner)));
        group->setExpanded(true);
        owners.insert(owner, group);
      }
    }
  }
  QHash<QString, QString> limitedOf;
  QTreeWidgetItem* selected = nullptr;
  QString lastUser;  // the user parameter the empty row follows (mitcad#2202)
  QStringList inUse; // the user parameters whose delete button is disabled, for the log
  for (const int index : order) {
    const QJsonObject parameter = parameters.at(index).toObject();
    const QString name = parameter.value(QStringLiteral("name")).toString();
    // A user parameter in its group's row (mitcad#2180).
    QTreeWidgetItem* parent = groupRows.value(parameter.value(QStringLiteral("group")).toString(), users);
    const bool user = parameter.value(QStringLiteral("kind")).toString() == QStringLiteral("user");
    const bool linked = parameter.value(QStringLiteral("kind")).toString() == QStringLiteral("linked");
    if (linked) {
      parent = linkedRows.value(parameter.value(QStringLiteral("group")).toString(), users); // mitcad#6566
    } else if (!user) {
      parent = owners.value(parameter.value(QStringLiteral("owner")).toString(), models);
    } else {
      lastUser = name;
      const QStringList usedBy = parameter.value(QStringLiteral("used_by")).toVariant().toStringList();
      if (!usedBy.isEmpty()) {
        inUse << QStringLiteral("%1 (%2)").arg(name, usedBy.join(QStringLiteral(", ")));
      }
    }
    // Grouped (mitcad#3255): the grouped rows come after this loop.
    if (grouped && (user || linked || groupAll)) {
      continue;
    }
    QTreeWidgetItem* row = addRow(parent, parameter);
    if (name == current) {
      m_table->setCurrentItem(row);
      selected = row;
    }
    // The marked cell and its tooltip, for the log (mitcad#665).
    if (!parameter.value(QStringLiteral("limited")).toString().isEmpty()) {
      limitedOf.insert(name, QStringLiteral("%1 = %2 (%3)")
                                 .arg(name, row->text(kValue),
                                      row->toolTip(kValue).replace(QLatin1Char('\n'), QStringLiteral("; "))));
    }
  }
  if (grouped) {
    // Each tab's own kind grouped (mitcad#4492): the user parameters, and
    // with all parameters the model parameters on their tab.
    m_paths.clear();
    QStringList userGroups;
    QStringList modelGroups;
    if (QTreeWidgetItem* row = addGroupedRows(users, parameters, order, false, locations, current, userGroups)) {
      m_table->setCurrentItem(row);
      selected = row;
    }
    if (groupAll) {
      if (QTreeWidgetItem* row = addGroupedRows(models, parameters, order, true, locations, current, modelGroups)) {
        m_table->setCurrentItem(row);
        selected = row;
      }
    }
    const auto listed = [](const QStringList& groups) {
      return groups.isEmpty() ? QStringLiteral("none") : groups.join(QStringLiteral("; "));
    };
    const QString by = m_grouping.grouping == ParameterGrouping::Location ? QStringLiteral("model location")
                                                                          : QStringLiteral("parameter name");
    const QString shown =
        groupAll ? QStringLiteral("Parameters grouped by %1 (all parameters): User Parameters: %2; Model Parameters: %3")
                       .arg(by, listed(userGroups), listed(modelGroups))
                 : QStringLiteral("Parameters grouped by %1 (user parameters): %2").arg(by, listed(userGroups));
    if (shown != m_loggedGrouped && isVisible()) {
      m_loggedGrouped = shown;
      qDebug().noquote() << shown;
    }
  } else {
    m_paths.clear();
    // Grouped again later: told again, as it was left (mitcad#3435).
    m_loggedGrouped.clear();
  }
  // The empty row for a new parameter, last whatever the sort (mitcad#2202);
  // grouped, after the headings (mitcad#3255). A group's draft whose group
  // is not shown (gone, or the grouped views) gives the keyboard back to
  // that row, keeping what was typed in it (mitcad#4495).
  if (!m_new.group.isEmpty() && !groupRows.contains(m_new.group)) {
    activateDraft(QString());
  }
  addNewRow(users, lastUser);
  // The groups' drafts at the top of their groups, after the subgroups
  // (mitcad#4495, GitHub mitcad/Mitcad#1575): the one typed in, and those
  // that keep what was typed in them.
  QStringList draftGroups;
  if (!m_new.group.isEmpty()) {
    draftGroups << m_new.group;
  }
  for (auto it = m_drafts.cbegin(); it != m_drafts.cend(); ++it) {
    if (!it.key().isEmpty() && groupRows.contains(it.key())) {
      draftGroups << it.key();
    }
  }
  for (const QString& path : std::as_const(draftGroups)) {
    QTreeWidgetItem* groupRow = groupRows.value(path);
    NewRow* draft = draftOf(path);
    if (groupRow == nullptr || draft == nullptr) {
      continue;
    }
    int at = 0;
    while (at < groupRow->childCount() && !groupRow->child(at)->data(kName, kGroupRole).toString().isEmpty()) {
      ++at;
    }
    groupRow->insertChild(at, makeDraftRow(*draft));
    QString logged = QStringLiteral("Parameters new row in group %1: unit %2, at the top")
                         .arg(path, unitDisplayText(draft->unit));
    if (draft->typed()) {
      logged += QStringLiteral(", typed %1 = %2").arg(draft->name, draft->expression);
    }
    if (!draft->refusal.isEmpty()) {
      logged += QStringLiteral(", refused: %1").arg(draft->refusal);
    }
    if (logged != m_loggedDraftRows.value(path) && isVisible()) {
      m_loggedDraftRows.insert(path, logged);
      qDebug().noquote() << logged;
    }
  }
  for (const QString& name : std::as_const(names)) {
    const auto limited = limitedOf.constFind(name);
    if (limited != limitedOf.cend()) {
      limitedRows << limited.value();
    }
  }
  // Refusals of parameters that are gone are forgotten.
  for (auto it = m_refused.begin(); it != m_refused.end();) {
    it = names.contains(it.key().section(QLatin1Char('|'), 0, 0)) ? std::next(it) : m_refused.erase(it);
  }
  users->setExpanded(true);
  models->setExpanded(true);
  for (QTreeWidgetItem* group : {favorites, users, models}) {
    if (group == nullptr) {
      continue;
    }
    // Published as the user left it in this design.
    group->setExpanded(group != favorites || !publishedFolded().contains(m_host.designId()));
    QFont font = group->font(kName);
    font.setBold(true);
    group->setFont(kName, font);
    group->setFirstColumnSpanned(true);
  }
  // A feature's section row is bold too: the row delegate paints every row
  // without a parameter so; the font role says it to other presenters
  // (the AppKit table, mitcad#814).
  for (QTreeWidgetItem* group : std::as_const(owners)) {
    QFont font = group->font(kName);
    font.setBold(true);
    group->setFont(kName, font);
  }
  // The groups open but those collapsed in this design (mitcad#2180); the
  // selected group's row selected again.
  for (auto it = groupRows.cbegin(); it != groupRows.cend(); ++it) {
    it.value()->setExpanded(!collapsed.contains(it.key()));
    if (current == rowKey(it.value())) {
      m_table->setCurrentItem(it.value());
      selected = it.value();
    }
  }
  // Those of the linked skeletons alike (mitcad#6566).
  for (auto it = linkedRows.cbegin(); it != linkedRows.cend(); ++it) {
    it.value()->setExpanded(!collapsed.contains(rowKey(it.value())));
    if (current == rowKey(it.value())) {
      m_table->setCurrentItem(it.value());
      selected = it.value();
    }
  }
  // The selected row stays on the parameter tab shown (mitcad#4492): a
  // model parameter selected under Published stays selected there, not in
  // Model Parameters' hidden section.
  if (selected != nullptr && !onPage(selected)) {
    const QString name = selected->data(kName, kNameRole).toString();
    selected = nullptr;
    for (QTreeWidgetItemIterator it(m_table); *it != nullptr && !name.isEmpty(); ++it) {
      if ((*it)->data(kName, kNameRole).toString() == name && onPage(*it)) {
        selected = *it;
        break;
      }
    }
    m_table->setCurrentItem(selected);
  }
  m_building = false;
  m_align->invalidate();
  applyFilter();
  updateButtons();
  if (selected != nullptr && !selected->isHidden()) {
    m_table->scrollToItem(selected);
  }
  logOrder();
  const QString logged = rows.join(QStringLiteral("; "));
  if (logged != m_loggedRows && isVisible()) {
    m_loggedRows = logged;
    qDebug().noquote() << QStringLiteral("Parameters: %1").arg(logged);
  }
  // The parameters a limit changed, with the model's reason (mitcad#665).
  const QString limitedNames = limitedRows.join(QStringLiteral("; "));
  if (limitedNames != m_loggedLimited && isVisible()) {
    m_loggedLimited = limitedNames;
    qDebug().noquote() << QStringLiteral("Parameters limited: %1")
                              .arg(limitedNames.isEmpty() ? QStringLiteral("none") : limitedNames);
  }
  const QString favoriteNames = favored.join(QStringLiteral(", "));
  if (favoriteNames != m_loggedFavorites && isVisible()) {
    m_loggedFavorites = favoriteNames;
    qDebug().noquote() << QStringLiteral("Parameters favorites: %1")
                              .arg(favoriteNames.isEmpty() ? QStringLiteral("none") : favoriteNames);
  }
  // The options and the rules' restrictions (mitcad#807).
  const QString optionNames = m_optionRows.join(QStringLiteral("; "));
  if (optionNames != m_loggedOptions && isVisible()) {
    m_loggedOptions = optionNames;
    qDebug().noquote() << QStringLiteral("Parameters options: %1")
                              .arg(optionNames.isEmpty() ? QStringLiteral("none") : optionNames);
  }
  // The user parameters whose delete button is disabled, and what uses
  // them (mitcad#2202).
  const QString inUseNames = inUse.join(QStringLiteral("; "));
  if (inUseNames != m_loggedInUse && isVisible()) {
    m_loggedInUse = inUseNames;
    qDebug().noquote() << QStringLiteral("Parameters in use: %1")
                              .arg(inUseNames.isEmpty() ? QStringLiteral("none") : inUseNames);
  }
  // A parameter just made in the empty row: the new empty row takes the
  // keyboard (mitcad#2202), the parameter made stays selected. Enter on a
  // name without an expression: the row's Expression takes it, the typed
  // name and the message line's reason kept (mitcad#3458, GitHub
  // mitcad/Mitcad#1168).
  if (const int column = std::exchange(m_editNewRow, -1); column >= 0) {
    if (QTreeWidgetItem* row = newRow(); row != nullptr && !row->isHidden()) {
      m_table->scrollToItem(row);
      m_table->setFocus();
      edit(row, column);
    }
  }
  m_tablesPage->refresh(); // the tables, with the parameters that use them (mitcad#667)
  refreshForm();           // the design's form (mitcad#2691)
  searchTabs(false);       // the search's marks on the tabs as they are now (mitcad#4492)
  fitColumns();            // the limits' values and the sort's column as they are now (mitcad#5572)
  QTimer::singleShot(0, this, &ParametersDialog::logLayout);
}

void ParametersDialog::edit(QTreeWidgetItem* item, int column) {
  // A group's row: its name renamed in place (mitcad#2180).
  if (item != nullptr && !item->data(kName, kGroupRole).toString().isEmpty()) {
    m_table->editItem(item, kName);
    qDebug().noquote() << QStringLiteral("Editing parameter group %1").arg(item->data(kName, kGroupRole).toString());
    return;
  }
  if (item != nullptr && item->data(kName, kNewRowRole).toBool()) {
    // The empty row (mitcad#2202): its Name, Unit, Expression and Comment.
    if (column != kName && column != kUnit && column != kExpression && column != kComment) {
      return;
    }
    // Another destination's row (mitcad#4495): its draft is typed in now.
    activateDraft(item->data(kName, kDraftGroupRole).toString());
    // The row is current (Tab and Enter go by it); the parameter just made
    // stays selected.
    m_table->setCurrentItem(item, column, QItemSelectionModel::NoUpdate);
    m_table->editItem(item, column);
    if (column == kExpression) {
      if (auto* editor = qobject_cast<QLineEdit*>(m_table->itemWidget(item, column))) {
        ParameterFieldOptions suggest;
        suggest.kind = kindOfUnit(m_new.unit);
        suggest.label = QStringLiteral("new parameter expression");
        suggest.create = false;
        // Its fx opens Edit Formula for the parameter not yet made, never
        // the list (mitcad#2290).
        const QPointer<QLineEdit> cellEditor(editor);
        suggest.formula = [this, cellEditor](const QString& text) { formulaForNewRow(cellEditor.data(), text); };
        ParameterField::attach(editor, suggest);
        showTextExample(editor, m_new.unit);
        // The whole text in sight and what is wrong with it in words while
        // it is typed, as in a parameter's cell (mitcad#2179, mitcad#2181).
        connect(editor, &QLineEdit::textChanged, editor,
                [editor] { fitWholeText(editor, editor->property(kCellRectProperty).toRect()); });
        fitWholeText(editor, editor->property(kCellRectProperty).toRect());
        connect(editor, &QLineEdit::textEdited, this, [this, editor](const QString& text) {
          checkCellExpression(m_host, m_message, editor, m_new.name, m_new.unit, text, true);
        });
      }
    }
    qDebug().noquote() << QStringLiteral("Editing new parameter %1").arg(columnLogName(column));
    return;
  }
  if (item == nullptr || item->data(kName, kNameRole).toString().isEmpty() || column == kValue ||
      column == kFavorite || column == kStrict || column == kSlider) {
    return;
  }
  // A linked skeleton's parameter is changed in that design (mitcad#6566).
  if (item->data(kName, kKindRole).toString() == QStringLiteral("linked")) {
    const QString name = item->data(kName, kNameRole).toString();
    setMessage(linkedParameterReason(name));
    qDebug().noquote() << QStringLiteral("Parameter %1 is a linked design's: not edited").arg(name);
    return;
  }
  // A driven dimension's reference has no limits (mitcad#665), nor has a
  // text parameter (mitcad#664).
  if ((column == kMin || column == kMax || column == kStep) &&
      (item->data(kName, kKindRole).toString() == QStringLiteral("reference") ||
       isTextUnit(item->data(kName, kUnitRole).toString()))) {
    return;
  }
  if ((column == kName || column == kExpression) && item->data(kName, kHeldRole).toBool()) {
    // The open panel's own value (mitcad#564).
    const QString name = item->data(kName, kNameRole).toString();
    setMessage(m_scope.holdReason(name));
    qDebug().noquote() << QStringLiteral("Parameter %1 is held by the open panel of %2")
                              .arg(name, m_scope.editedName.isEmpty() ? m_scope.editedFeature : m_scope.editedName);
    return;
  }
  // A model parameter's unit is its feature's.
  if (column == kUnit && item->data(kName, kKindRole).toString() != QStringLiteral("user")) {
    return;
  }
  // A reference's expression is what its dimension measures (mitcad#231).
  if (column == kExpression && item->data(kName, kKindRole).toString() == QStringLiteral("reference")) {
    return;
  }
  m_table->editItem(item, column);
  if (column == kExpression) {
    // Parameter suggestions in the expression's editor (mitcad#567); its
    // fx opens Edit Formula with the text typed so far, ending the cell's
    // editing without applying it (mitcad#2179).
    if (auto* editor = qobject_cast<QLineEdit*>(m_table->itemWidget(item, column))) {
      ParameterFieldOptions suggest;
      suggest.kind = kindOfUnit(item->data(kName, kUnitRole).toString());
      suggest.own = item->data(kName, kNameRole).toString();
      suggest.label = QStringLiteral("%1 expression").arg(suggest.own);
      suggest.create = false;
      const QString unitOfRow = item->data(kName, kUnitRole).toString();
      const QPointer<QLineEdit> cellEditor(editor);
      suggest.formula = [this, name = suggest.own, unitOfRow, cellEditor](const QString& text) {
        formulaFromCell(cellEditor.data(), name, unitOfRow, text);
      };
      ParameterField::attach(editor, suggest);
      showTextExample(editor, unitOfRow);
      // The whole text in sight while it is typed (mitcad#2179).
      connect(editor, &QLineEdit::textChanged, editor,
              [editor] { fitWholeText(editor, editor->property(kCellRectProperty).toRect()); });
      fitWholeText(editor, editor->property(kCellRectProperty).toRect());
      // What the limits would make of it, while it is typed (mitcad#665).
      if (item->data(kName, kHasLimitsRole).toBool()) {
        const QString name = item->data(kName, kNameRole).toString();
        const QString unit = item->data(kName, kUnitRole).toString();
        connect(editor, &QLineEdit::textEdited, this, [this, name, unit](const QString& text) {
          previewExpression(name, withUnit(text.trimmed(), unit));
        });
      }
      // What is wrong with it in words, the part it is about marked in the
      // editor (mitcad#2181); after the limits' preview, which a problem
      // takes the place of.
      {
        const QString name = item->data(kName, kNameRole).toString();
        const QString unit = item->data(kName, kUnitRole).toString();
        connect(editor, &QLineEdit::textEdited, this, [this, editor, name, unit](const QString& text) {
          checkCellExpression(m_host, m_message, editor, name, unit, text);
        });
      }
    }
  }
  qDebug().noquote() << QStringLiteral("Editing parameter %1 %2")
                            .arg(item->data(kName, kNameRole).toString(), columnLogName(column));
  // What the Expression cell's editor holds: the expression as saved, the
  // cell maybe only its number (mitcad#2672).
  if (column == kExpression) {
    if (const auto* editor = qobject_cast<QLineEdit*>(m_table->itemWidget(item, column))) {
      qDebug().noquote() << QStringLiteral("Expression editor of parameter %1 holds: %2")
                                .arg(item->data(kName, kNameRole).toString(), editor->text());
    }
  }
}

void ParametersDialog::cellEdited(QTreeWidgetItem* item, int column) {
  // A group's row renamed in place (mitcad#2180).
  const QString group = item->data(kName, kGroupRole).toString();
  if (!m_building && !group.isEmpty() && column == kName) {
    renameGroup(group, item->text(kName));
    return;
  }
  if (item->data(kName, kNewRowRole).toBool()) {
    if (!m_building) {
      newRowEdited(item, column);
    }
    return;
  }
  const QString name = item->data(kName, kNameRole).toString();
  if (m_building || name.isEmpty() || column == kValue) {
    return;
  }
  QString text = item->text(column).trimmed();
  QJsonObject command{{QStringLiteral("name"), name}};
  switch (column) {
  case kFavorite: {
    // The star (P9) publishes the parameter on the design's form
    // (mitcad#2691); the model makes no undo step when nothing changes.
    const bool on = item->checkState(kFavorite) == Qt::Checked;
    command.insert(QStringLiteral("cmd"), QStringLiteral("set_parameter"));
    command.insert(QStringLiteral("published"), on);
    text = on ? QStringLiteral("on") : QStringLiteral("off");
    break;
  }
  case kName:
    if (text == name) {
      return;
    }
    command.insert(QStringLiteral("cmd"), QStringLiteral("rename_parameter"));
    command.insert(QStringLiteral("new_name"), text);
    break;
  case kUnit:
    // The Unit list writes the model's unit, empty for Number (mitcad#1920).
    text = unitOfText(text);
    command.insert(QStringLiteral("cmd"), QStringLiteral("set_parameter"));
    command.insert(QStringLiteral("unit"), text);
    break;
  case kExpression: {
    // The expression as saved back from the editor unchanged (the cell
    // showed only its number, mitcad#2672): nothing to set, the cell shows
    // it as before.
    const QVariant saved = item->data(kExpression, kSavedExpressionRole);
    if (saved.isValid() && text == saved.toString().trimmed()) {
      afterEventWhenIdle(m_host, this, [this] { refresh(); });
      return;
    }
    command.insert(QStringLiteral("cmd"), QStringLiteral("set_parameter"));
    command.insert(QStringLiteral("expression"), withUnit(text, item->data(kName, kUnitRole).toString()));
    break;
  }
  case kComment:
    command.insert(QStringLiteral("cmd"), QStringLiteral("set_parameter"));
    command.insert(QStringLiteral("comment"), item->text(column));
    break;
  case kMin:
  case kMax:
  case kStep: {
    // A limit (mitcad#665); empty removes it. A feature's fixed limit
    // left as shown is no limit of the parameter's own.
    const QString own = item->data(column, kOwnLimitRole).toString();
    const QString fixed = item->data(column, kFixedLimitRole).toString();
    if (text == own || (own.isEmpty() && !fixed.isEmpty() && text == fixed)) {
      afterEventWhenIdle(m_host, this, [this] { refresh(); });
      return;
    }
    command.insert(QStringLiteral("cmd"), QStringLiteral("set_parameter"));
    command.insert(limitKey(column, kMin, kMax), text);
    break;
  }
  case kStrict: {
    // A row is built with its box set; a change is the user's.
    const bool on = item->checkState(kStrict) == Qt::Checked;
    command.insert(QStringLiteral("cmd"), QStringLiteral("set_parameter"));
    command.insert(QStringLiteral("strict"), on);
    text = on ? QStringLiteral("on") : QStringLiteral("off");
    break;
  }
  default:
    return;
  }
  submit(name, column, text, columnLogName(column), command);
}

void ParametersDialog::submit(const QString& name, int column, const QString& text, const QString& what,
                              const QJsonObject& command) {
  // The model command refreshes the window, this table too: not while the
  // table is still handling its edit.
  afterEventWhenIdle(m_host, this, [this, name, column, text, what, command, show = m_sight.onEdit()] {
    const CommandContext& model = m_host.model();
    // A new name is checked as every field that names a parameter checks it
    // (mitcad#6560).
    QString problem = column == kName ? parameterNameProblem(text, takenNames()) : QString();
    // The window logs what the change did to the bodies.
    if (problem.isEmpty()) {
      show();
    }
    if (problem.isEmpty() && m_host.runParameterCommand(command)) {
      m_refused.remove(refusedKey(name, column));
      setMessage(QString());
      QString value;
      QString limitMessage;
      const QString shown = column == kName ? text : name;
      for (const QJsonValue& parameter : model.queryArray(QStringLiteral("parameters"))) {
        if (parameter.toObject().value(QStringLiteral("name")).toString() == shown) {
          value = parameter.toObject().value(QStringLiteral("text")).toString();
          limitMessage = parameter.toObject().value(QStringLiteral("limit_message")).toString();
        }
      }
      qDebug().noquote() << QStringLiteral("Parameter %1 %2: %3 = %4").arg(name, what, text, value);
      // A renamed row stays selected under its new name (mitcad#1866).
      if (column == kName) {
        m_select = text;
      }
      // A limit took effect (mitcad#665): said at once.
      if (!limitMessage.isEmpty()) {
        setMessage(limitMessage);
        qDebug().noquote() << QStringLiteral("Parameter %1 limited: %2").arg(shown, logname::text(limitMessage));
      }
    } else if (problem.isEmpty() && m_host.lastCancelled()) {
      // Cancelled while it computed (P7): no refusal, and the cell shows
      // the parameter as it still is.
      m_refused.remove(refusedKey(name, column));
      setMessage(tr("%1: the change was canceled.").arg(name));
      qDebug().noquote() << QStringLiteral("Parameter %1 %2: %3 cancelled").arg(name, what, text);
    } else {
      // The reason stays with the cell; the document is unchanged.
      if (problem.isEmpty()) {
        problem = mitcad::modelMessage(m_host.lastError());
      }
      m_refused.insert(refusedKey(name, column), {text, problem});
      setMessage(refusalLine(name, problem));
      qDebug().noquote() << QStringLiteral("Parameter %1 %2: %3 refused: %4")
                                .arg(name, what, text, logname::text(problem));
    }
    refresh();
  });
}

// The names a new or renamed parameter cannot take: the parameters' and the
// tables', which share them.
QSet<QString> ParametersDialog::takenNames() const {
  QSet<QString> taken;
  for (const QJsonValue& parameter : m_host.model().queryArray(QStringLiteral("parameters"))) {
    taken.insert(parameter.toObject().value(QStringLiteral("name")).toString());
  }
  const QJsonObject help = m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("formula_help")}});
  for (const SuggestedTable& table : suggestedTables(help.value(QStringLiteral("tables")).toArray())) {
    taken.insert(table.name);
  }
  return taken;
}

// The empty row (mitcad#2202).
// The row of the draft typed in now: of its destination (mitcad#4495).
QTreeWidgetItem* ParametersDialog::newRow() const {
  for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
    if ((*it)->data(kName, kNewRowRole).toBool() && (*it)->data(kName, kDraftGroupRole).toString() == m_new.group) {
      return *it;
    }
  }
  return nullptr;
}

// A draft's row (mitcad#2202; a group's, mitcad#4495) with what was typed
// in it and not yet made a parameter, and the model's refusal of it.
QTreeWidgetItem* ParametersDialog::makeDraftRow(NewRow& draft) {
  if (!draft.unitChosen) {
    // The design's length unit first (mitcad#1452), as Add User Parameter.
    draft.unit = m_host.model().lengthUnit();
  }
  auto* row = new QTreeWidgetItem();
  row->setData(kName, kNewRowRole, true);
  row->setData(kName, kDraftGroupRole, draft.group);
  row->setText(kName, draft.name);
  row->setText(kUnit, unitDisplayText(draft.unit));
  row->setText(kExpression, draft.expression);
  row->setText(kComment, draft.comment);
  row->setToolTip(kComment, draft.comment); // whole when elided (mitcad#5572)
  row->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsEditable);
  row->setToolTip(kName, draft.group.isEmpty()
                             ? tr("A new user parameter: its name, Tab, its expression, Enter")
                             : tr("A new user parameter in %1: its name, Tab, its expression, Enter").arg(draft.group));
  for (int column = kName; column <= kDelete; ++column) {
    const bool editable = column == kName || column == kUnit || column == kExpression || column == kComment;
    row->setData(column, NativeEditableRole, editable);
    if (editable) {
      // A group's by the group's full path (mitcad#4495).
      row->setData(column, NativeControlIdentifierRole,
                   draft.group.isEmpty()
                       ? QStringLiteral("parameters.new.%1").arg(column)
                       : QStringLiteral("parameters.group.user.%1.new.%2").arg(draft.group).arg(column));
    }
  }
  if (!draft.refusal.isEmpty()) {
    // Refused: kept as typed, with the reason (mitcad#2202).
    for (const int column : {kName, kExpression}) {
      if (!mac::styleRefusedParameter(row, column)) {
        row->setForeground(column, refusedText());
        row->setBackground(column, refusedFill());
      }
      row->setToolTip(column, draft.refusal);
    }
  }
  return row;
}

// The draft for `group` (mitcad#4495).
ParametersDialog::NewRow* ParametersDialog::draftOf(const QString& group) {
  if (m_new.group == group) {
    return &m_new;
  }
  const auto it = m_drafts.find(group);
  return it == m_drafts.end() ? nullptr : &it.value();
}

// The draft for `group` typed in from now on (mitcad#4495): the one typed
// in before kept with its destination when anything was typed in it (User
// Parameters' always, as its row always shows).
bool ParametersDialog::activateDraft(const QString& group) {
  if (m_new.group == group) {
    return false;
  }
  NewRow next = m_drafts.take(group);
  next.group = group;
  if (m_new.group.isEmpty() || m_new.typed()) {
    m_drafts.insert(m_new.group, m_new);
  }
  const QString before = m_new.group;
  m_new = next;
  if (!m_new.unitChosen) {
    m_new.unit = m_host.model().lengthUnit();
  }
  qDebug().noquote() << QStringLiteral("Parameters new row from %1 to %2")
                            .arg(before.isEmpty() ? QStringLiteral("User Parameters") : QStringLiteral("group ") + before,
                                 group.isEmpty() ? QStringLiteral("User Parameters") : QStringLiteral("group ") + group);
  return true;
}

// The empty row at the end of User Parameters, after `after` (the last
// user parameter as sorted, empty when there is none), with what was typed
// in it and not yet made a parameter, and the model's refusal of it.
void ParametersDialog::addNewRow(QTreeWidgetItem* users, const QString& after) {
  // Its draft: the one typed in, or kept while a group's is (mitcad#4495).
  NewRow& draft = m_new.group.isEmpty() ? m_new : m_drafts[QString()];
  users->addChild(makeDraftRow(draft));
  // What it holds: its unit, where it is, and what was typed and kept.
  QString logged = QStringLiteral("Parameters new row: unit %1, after %2")
                       .arg(unitDisplayText(draft.unit), after.isEmpty() ? QStringLiteral("none") : after);
  if (!draft.name.isEmpty() || !draft.expression.isEmpty()) {
    logged += QStringLiteral(", typed %1 = %2").arg(draft.name, draft.expression);
  }
  if (!draft.refusal.isEmpty()) {
    logged += QStringLiteral(", refused: %1").arg(draft.refusal);
  }
  if (logged != m_loggedNewRow && isVisible()) {
    m_loggedNewRow = logged;
    qDebug().noquote() << logged;
  }
}

// A cell of the empty row typed in: kept until the row becomes a
// parameter. A unit is shown as the Unit list shows it (Number for none).
void ParametersDialog::newRowEdited(QTreeWidgetItem* item, int column) {
  // Typed in a row of another destination: its draft (mitcad#4495).
  activateDraft(item->data(kName, kDraftGroupRole).toString());
  const QString text = item->text(column);
  switch (column) {
  case kName:
    m_new.name = text.trimmed();
    break;
  case kUnit:
    m_new.unit = unitOfText(text);
    m_new.unitChosen = true;
    m_building = true;
    item->setText(kUnit, unitDisplayText(m_new.unit));
    m_building = false;
    break;
  case kExpression:
    m_new.expression = text.trimmed();
    break;
  case kComment:
    m_new.comment = text;
    break;
  default:
    return;
  }
  if (!m_new.refusal.isEmpty()) {
    // Typed again: no longer the refused row.
    m_new.refusal.clear();
    m_building = true;
    for (const int refused : {kName, kExpression}) {
      item->setData(refused, Qt::ForegroundRole, QVariant());
      item->setData(refused, Qt::BackgroundRole, QVariant());
      item->setData(refused, NativeRefusedRole, QVariant());
      QString tip;
      if (refused == kName) {
        tip = m_new.group.isEmpty()
                  ? tr("A new user parameter: its name, Tab, its expression, Enter")
                  : tr("A new user parameter in %1: its name, Tab, its expression, Enter").arg(m_new.group);
      }
      item->setToolTip(refused, tip);
    }
    m_building = false;
  }
  qDebug().noquote() << QStringLiteral("New parameter %1: %2")
                            .arg(columnLogName(column), column == kUnit ? unitDisplayText(m_new.unit) : text);
  // Enter checks the row as typed now again.
  clearNewRowMessage();
}

void ParametersDialog::setNewRowMessage(const QString& text) {
  m_new.message = text;
  setMessage(text);
}

// The message line said why the row as it was could not be made a parameter
// (mitcad#3049, GitHub mitcad/Mitcad#1070): no longer about the row as typed
// now. A line of another row's, or a newer one, stays.
void ParametersDialog::clearNewRowMessage() {
  if (m_new.message.isEmpty()) {
    return;
  }
  const QString shown = m_message->text();
  const QString kept = messageAfterDraftEdit(shown, m_new.message);
  m_new.message.clear();
  if (kept != shown) {
    setMessage(kept);
    qDebug().noquote() << QStringLiteral("New parameter message cleared after the edit");
  }
}

// An editor of the empty row closed (ParameterTable::closeEditor): Tab and
// Shift+Tab go along the row, Name, Expression, Comment, Unit and round
// (the unit starts as the design's, so a value follows the name); Enter
// makes the row a parameter; leaving the table does when the row has a
// name and an expression; Escape leaves the cell as it was.
void ParametersDialog::newRowEditorClosed(int column, int hint) {
  // Closed by its fx for Edit Formula (mitcad#2290): the window decides.
  if (m_building || m_newRowFormula) {
    return;
  }
  switch (static_cast<QAbstractItemDelegate::EndEditHint>(hint)) {
  case QAbstractItemDelegate::EditNextItem:
  case QAbstractItemDelegate::EditPreviousItem: {
    static constexpr int kOrder[] = {kName, kExpression, kComment, kUnit};
    constexpr int count = static_cast<int>(std::size(kOrder));
    const int* at = std::find(std::begin(kOrder), std::end(kOrder), column);
    int next = at == std::end(kOrder) ? 0 : static_cast<int>(at - std::begin(kOrder));
    next = (next + (hint == QAbstractItemDelegate::EditNextItem ? 1 : count - 1)) % count;
    if (QTreeWidgetItem* row = newRow()) {
      edit(row, kOrder[next]);
    }
    return;
  }
  case QAbstractItemDelegate::SubmitModelCache:
    createFromNewRow(true);
    return;
  case QAbstractItemDelegate::NoHint:
    // Left for another row: currentItemChanged; for another control of
    // the window: here, once the focus has moved.
    QTimer::singleShot(0, this, [this, show = m_sight.onEdit()] {
      QWidget* focus = QApplication::focusWidget();
      if (focus != m_table && !m_table->isAncestorOf(focus)) {
        createFromNewRow(false, show);
      }
    });
    return;
  case QAbstractItemDelegate::RevertModelCache:
    return;
  }
}

// The empty row made a user parameter (mitcad#2202): `add_parameter` with
// what was typed, one undo step. `asked` (Enter) says what is missing;
// leaving a row with only a name or only an expression keeps it as typed.
// `show` as createFromDraft's.
void ParametersDialog::createFromNewRow(bool asked, ShowDesign show) {
  createFromDraft(asked, m_new.group, std::move(show));
}

// A draft made a user parameter in its destination (mitcad#4495, GitHub
// mitcad/Mitcad#1575): `add_parameter` with the group's full path makes
// the parameter and its membership in one undo step. The draft is looked
// up when the command runs: another one may be typed in by then, whose
// cell is edited again after the table is read again. `show` is of the edit
// that led here when that was before (EditSight), else taken now.
void ParametersDialog::createFromDraft(bool asked, const QString& group, ShowDesign show) {
  if (!show) {
    show = m_sight.onEdit();
  }
  // The model command refreshes this table: not while the table is still
  // handling the edit that ended.
  afterEventWhenIdle(m_host, this, [this, asked, group, show = std::move(show)] {
    NewRow* draft = draftOf(group);
    if (draft == nullptr) {
      return; // a group's draft dropped empty meanwhile
    }
    const bool active = draft == &m_new;
    // The other draft's cell edited now, edited again after the refresh.
    const auto keepEditing = [this, active] {
      QTreeWidgetItem* row = newRow();
      if (!active && row != nullptr && m_table->currentItem() == row &&
          m_table->itemWidget(row, m_table->currentColumn()) != nullptr) {
        m_editNewRow = m_table->currentColumn();
      }
    };
    const QString name = draft->name.trimmed();
    const QString unit = draft->unit;
    const QString expression = withUnit(draft->expression.trimmed(), unit);
    // Where it goes, for the log: the button's row's lines as before.
    const QString where = group.isEmpty() ? QString() : QStringLiteral(" of group ") + group;
    if (name.isEmpty() && expression.isEmpty()) {
      return;
    }
    QString problem;
    // The name's own fault, which names it (mitcad#6560).
    QString badName;
    if (name.isEmpty() || expression.isEmpty()) {
      if (!asked) {
        return;
      }
      problem = name.isEmpty() ? tr("Give the new parameter a name.") : tr("Give %1 an expression.").arg(name);
      if (!name.isEmpty() && active) {
        // Its Expression edited again, so that the expression can be typed
        // at once (mitcad#3458, GitHub mitcad/Mitcad#1168).
        m_editNewRow = kExpression;
      }
    } else if (badName = parameterNameProblem(name, takenNames()); !badName.isEmpty()) {
      problem = badName;
    } else {
      QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("add_parameter")},
                          {QStringLiteral("name"), name},
                          {QStringLiteral("expression"), expression},
                          {QStringLiteral("unit"), unit},
                          {QStringLiteral("comment"), draft->comment}};
      if (!group.isEmpty()) {
        command.insert(QStringLiteral("group"), group);
      }
      show();
      if (m_host.runParameterCommand(command)) {
        if (active) {
          m_new = NewRow();
          m_new.group = group; // the next one typed in the same place
        } else {
          m_drafts.remove(group);
        }
        setMessage(QString());
        qDebug().noquote() << QStringLiteral("Created user parameter %1 = %2 (%3) in the new row%4")
                                  .arg(name, expression, unitDisplayText(unit), where);
        m_select = name; // selected where the sort puts it (mitcad#1866)
        if (active) {
          m_editNewRow = kName; // and the next one typed in the new empty row
        }
        keepEditing();
        refresh();
        return;
      }
      if (m_host.lastCancelled()) {
        const QString text = tr("%1: the change was canceled.").arg(name);
        draft->message = text;
        setMessage(text);
        qDebug().noquote() << QStringLiteral("New user parameter %1 cancelled").arg(name);
        keepEditing();
        refresh();
        return;
      }
      problem = mitcad::modelMessage(m_host.lastError());
    }
    draft->refusal = problem;
    const QString text = name.isEmpty() || !badName.isEmpty() ? tr("New parameter: %1").arg(problem)
                                                              : tr("New parameter %1: %2").arg(name, problem);
    draft->message = text;
    setMessage(text);
    qDebug().noquote() << QStringLiteral("New user parameter %1 refused%2: %3")
                              .arg(name.isEmpty() ? QStringLiteral("(no name)") : name, where, logname::text(problem));
    keepEditing();
    refresh();
  });
}

// Add User Parameter (mitcad#3269, GitHub mitcad/Mitcad#1053): the empty
// row's Name edited, the row brought into view first. The search and Only
// limited hide the row: they are cleared, and the message line says so
// (taken away again when the row is typed in, as a refusal's). User
// Parameters closed by hand is opened. What was typed in the row stays.
void ParametersDialog::addUserParameter() {
  addUserParameterIn(QString());
}

// From the button (`group` empty) or a group's row's context menu
// (mitcad#4495, GitHub mitcad/Mitcad#1575): that destination's draft typed
// in, its row shown (at the top of the group), the group and the groups
// and section around it opened when closed. What another destination's
// draft holds stays in its row.
void ParametersDialog::addUserParameterIn(const QString& group) {
  QStringList done; // for the log
  // The empty row is User Parameters' (mitcad#4492).
  if (m_page != ParameterPage::User) {
    m_tabs->setCurrentWidget(m_userPage);
    done << QStringLiteral("User Parameters shown");
  }
  // What is being typed in another destination's row is kept in its draft
  // first: the button takes no focus, so the cell's editor is still open,
  // and the refresh below would close it without its text.
  if (QTreeWidgetItem* current = m_table->currentItem();
      current != nullptr && current->data(kName, kNewRowRole).toBool() &&
      current->data(kName, kDraftGroupRole).toString() != group) {
    if (QWidget* editor = m_table->itemWidget(current, m_table->currentColumn())) {
      emit m_align->commitData(editor);
    }
  }
  if (activateDraft(group)) {
    refresh(); // the draft's row in its place
    if (!group.isEmpty() && m_new.group != group) {
      return; // the group is not shown (the grouped views)
    }
  }
  const bool searched = !m_filter->text().isEmpty();
  const bool limited = m_limitedOnly->isChecked();
  if (searched) {
    m_filter->clear(); // shows the row (applyFilter)
    done << QStringLiteral("the search cleared");
  }
  if (limited) {
    m_limitedOnly->setChecked(false);
    done << QStringLiteral("Only limited off");
  }
  QTreeWidgetItem* row = newRow();
  if (row == nullptr) {
    return; // none while the table is built
  }
  // User Parameters, then each group down to the draft's, opened.
  QList<QTreeWidgetItem*> around;
  for (QTreeWidgetItem* up = row->parent(); up != nullptr; up = up->parent()) {
    around.prepend(up);
  }
  for (QTreeWidgetItem* up : std::as_const(around)) {
    if (up->isExpanded()) {
      continue;
    }
    up->setExpanded(true);
    const QString path = up->data(kName, kGroupRole).toString();
    done << (path.isEmpty() ? QStringLiteral("User Parameters opened") : QStringLiteral("group %1 opened").arg(path));
  }
  // What was cleared, said before the row is scrolled to: showing the
  // message line lays the window out at once and makes the table lower,
  // which took a row just scrolled to the bottom out of view again. A
  // refusal of the row stays in the line.
  if ((searched || limited) && m_new.refusal.isEmpty()) {
    QString cleared = tr("Only limited was turned off to show the row for the new parameter.");
    if (searched) {
      cleared = limited ? tr("The search and Only limited were cleared to show the row for the new parameter.")
                        : tr("The search was cleared to show the row for the new parameter.");
    }
    setNewRowMessage(cleared);
    if (QLayout* page = m_tablePane->layout()) {
      page->activate(); // the table at its height with the line shown
    }
  }
  // The rows the cleared filters showed laid out now, with the scroll
  // range they need: the view does both only later, and scrolling to the
  // row before it stopped at the filtered list's end (mitcad#3269).
  m_table->doItemsLayout();
  // In view: the row's whole height inside the viewport (its width may
  // reach past it, over columns scrolled away).
  const auto inView = [this, row] {
    const QRect rect = m_table->visualItemRect(row);
    return !rect.isEmpty() && rect.top() >= 0 && rect.bottom() < m_table->viewport()->height();
  };
  if (!inView()) {
    done << QStringLiteral("the row scrolled into view");
  }
  m_table->scrollToItem(row);
  m_table->setFocus();
  edit(row, kName);
  const QRect rect = m_table->visualItemRect(row);
  qDebug().noquote() << QStringLiteral("Parameters add user parameter row from %1 to %2 of %3")
                            .arg(rect.top())
                            .arg(rect.bottom())
                            .arg(m_table->viewport()->height());
  qDebug().noquote() << QStringLiteral("Parameters add user parameter%1: %2; the new row %3, typed %4 = %5")
                            .arg(group.isEmpty() ? QString() : QStringLiteral(" in group ") + group,
                                 done.isEmpty() ? QStringLiteral("nothing to clear") : done.join(QStringLiteral(", ")),
                                 inView() ? QStringLiteral("in view") : QStringLiteral("out of view"), m_new.name,
                                 m_new.expression);
}

// What Add User Parameter does: the row typed in, or the filters that hide
// it cleared first.
void ParametersDialog::updateAddParameterTip(bool rowHidden) {
  if (m_addParameter == nullptr) {
    return;
  }
  m_addParameter->setToolTip(rowHidden ? tr("Clear the search and Only limited, and type a new user parameter")
                                       : tr("Type a new user parameter in the empty row of User Parameters"));
}

// A row's delete button (mitcad#2202): `delete_parameter`, one undo step,
// no question. The model refuses a parameter something uses (the button
// is disabled then, but the design may have changed meanwhile).
void ParametersDialog::deleteParameter(const QString& name) {
  deleteParameters({name}, QStringLiteral("its row button"));
}

// The row buttons' delete for several rows too (mitcad#3177: the context
// menu's Delete, the Delete key): one undo step, several parameters as one
// step through runModelCommands as Form Properties' commands go.
void ParametersDialog::deleteParameters(const QStringList& names, const QString& by) {
  if (names.isEmpty()) {
    return;
  }
  // The button goes with the rows the command refreshes: after its click.
  afterEventWhenIdle(m_host, this, [this, names, by, show = m_sight.onEdit()] {
    const QString subject = names.join(QStringLiteral(", "));
    const QString plural = names.size() == 1 ? QStringLiteral("parameter") : QStringLiteral("parameters");
    bool done = false;
    show();
    if (names.size() == 1) {
      done = m_host.runParameterCommand(
          {{QStringLiteral("cmd"), QStringLiteral("delete_parameter")}, {QStringLiteral("name"), names.first()}});
    } else {
      QJsonArray commands;
      for (const QString& name : names) {
        commands.append(
            QJsonObject{{QStringLiteral("cmd"), QStringLiteral("delete_parameter")}, {QStringLiteral("name"), name}});
      }
      done = m_host.runModelCommands(commands, tr("Delete Parameters"));
    }
    if (done) {
      setMessage(QString());
      qDebug().noquote() << QStringLiteral("Deleted user %1 %2 by %3").arg(plural, subject, by);
    } else if (m_host.lastCancelled()) {
      setMessage(tr("%1: the change was canceled.").arg(subject));
      qDebug().noquote() << QStringLiteral("Delete user %1 %2 cancelled").arg(plural, subject);
    } else {
      const QString problem = mitcad::modelMessage(m_host.lastError());
      setMessage(names.size() == 1 ? refusalLine(names.first(), problem) : problem);
      qDebug().noquote() << QStringLiteral("Delete user %1 %2 refused: %3")
                                .arg(plural, subject, logname::text(problem));
    }
    refresh();
  });
}

QString ParametersDialog::deleteRefusal(const QStringList& names) const {
  for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
    if ((*it)->data(kName, kKindRole).toString() == QStringLiteral("user") &&
        names.contains((*it)->data(kName, kNameRole).toString())) {
      const QString refusal = (*it)->data(kDelete, kDeleteRefusalRole).toString();
      if (!refusal.isEmpty()) {
        return refusal;
      }
    }
  }
  return QString();
}

// The window's own keys on the table (mitcad#3177): the main window's Undo
// and Redo keys as configured now, and Delete (Backspace too on macOS,
// whose keyboards call it Delete) without modifiers.
ParametersDialog::TableKey ParametersDialog::tableKey(const QKeyEvent* key) const {
  if (key->key() == Qt::Key_unknown || key->key() == 0 || key->key() == Qt::Key_Shift ||
      key->key() == Qt::Key_Control || key->key() == Qt::Key_Alt || key->key() == Qt::Key_Meta) {
    return TableKey::None;
  }
  Qt::KeyboardModifiers modifiers = key->modifiers();
  modifiers.setFlag(Qt::KeypadModifier, false);
  bool remove = key->key() == Qt::Key_Delete;
#ifdef Q_OS_MACOS
  remove = remove || key->key() == Qt::Key_Backspace;
#endif
  if (remove && modifiers == Qt::NoModifier) {
    return TableKey::Delete;
  }
  const QKeySequence pressed(QKeyCombination(modifiers, static_cast<Qt::Key>(key->key())));
  const auto among = [&pressed](const QList<QKeySequence>& keys) {
    return std::any_of(keys.begin(), keys.end(), [&pressed](const QKeySequence& one) { return one == pressed; });
  };
  if (among(m_host.commandKeys(QStringLiteral("edit.undo")))) {
    return TableKey::Undo;
  }
  if (among(m_host.commandKeys(QStringLiteral("edit.redo")))) {
    return TableKey::Redo;
  }
  return TableKey::None;
}

void ParametersDialog::pressTableKey(TableKey key) {
  switch (key) {
  case TableKey::Undo:
  case TableKey::Redo: {
    // As the main window's key: an open panel's own steps first, refused
    // while the window is read-only, after a computation that runs. The
    // rows follow when the design is shown again.
    const bool undo = key == TableKey::Undo;
    qDebug().noquote() << QStringLiteral("Parameters window: %1 by its key")
                              .arg(undo ? QStringLiteral("Undo") : QStringLiteral("Redo"));
    afterEventWhenIdle(m_host, this, [this, undo, show = m_sight.onEdit()] {
      setMessage(QString());
      show();
      m_host.runCommandByKey(undo ? QStringLiteral("edit.undo") : QStringLiteral("edit.redo"));
    });
    return;
  }
  case TableKey::Delete:
    deleteSelectedRows();
    return;
  case TableKey::None:
    return;
  }
}

// The Delete key (mitcad#3177): the selected user parameters as their
// delete buttons, or a group's row as its menu's Delete; refused with the
// buttons' reason in the message line.
void ParametersDialog::deleteSelectedRows() {
  const QStringList names = selectedUserParameters();
  if (names.isEmpty()) {
    const QTreeWidgetItem* item = m_table->currentItem();
    const QString group = item != nullptr && item->isSelected() ? item->data(kName, kGroupRole).toString() : QString();
    if (!group.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Parameters Delete key on group %1").arg(group);
      deleteGroup(group);
    }
    return;
  }
  const QString refusal = deleteRefusal(names);
  if (!refusal.isEmpty()) {
    setMessage(refusal);
    qDebug().noquote() << QStringLiteral("Parameters Delete key refused for %1: %2")
                              .arg(names.join(QStringLiteral(", ")), logname::text(refusal));
    return;
  }
  deleteParameters(names, QStringLiteral("the Delete key"));
}

void ParametersDialog::setMessage(const QString& text) {
  m_message->setText(text);
  m_message->setVisible(!text.isEmpty());
}

// Export…'s menu (mitcad#6294): the user parameters alone, to share them
// with another design without this one's model parameters, or all of them.
void ParametersDialog::fillExportMenu(QMenu* menu) {
  QAction* users = menu->addAction(tr("Export User Parameters…"));
  users->setObjectName(QStringLiteral("parametersExportUser"));
  connect(users, &QAction::triggered, this, [this] { exportParameters(true); });
  QAction* all = menu->addAction(tr("Export All Parameters…"));
  all->setObjectName(QStringLiteral("parametersExportAll"));
  all->setToolTip(tr("Export the user, model and reference parameters to a CSV file"));
  connect(all, &QAction::triggered, this, [this] { exportParameters(false); });
  connect(menu, &QMenu::aboutToShow, this, [this, users, all] {
    bool any = false;
    for (QTreeWidgetItemIterator it(m_table); *it != nullptr && !any; ++it) {
      any = !(*it)->data(kName, kNameRole).toString().isEmpty() &&
            (*it)->data(kName, kKindRole).toString() == QStringLiteral("user");
    }
    users->setEnabled(any);
    users->setToolTip(any ? tr("Export only the user parameters to a CSV file, to use them in another design")
                          : tr("The design has no user parameters"));
    qDebug().noquote() << QStringLiteral("Parameters export menu: %1%2 | %3")
                              .arg(users->text(), any ? QString() : QStringLiteral(" (disabled)"), all->text());
  });
}

void ParametersDialog::exportParameters(bool userOnly) {
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("parameters_csv")}};
  if (userOnly) {
    query.insert(QStringLiteral("kinds"), QJsonArray{QStringLiteral("user")});
  }
  QJsonObject table;
  try {
    table = m_host.model().queryObject(query);
  } catch (const std::exception& e) {
    setMessage(mitcad::modelMessage(e.what()));
    return;
  }
  const QString folder = dialogStartFolder(DialogGroup::Export, m_host.documentFolder());
  const QString name = userOnly ? QStringLiteral("user-parameters.csv") : QStringLiteral("parameters.csv");
  const QString suggested = folder.isEmpty() ? name : QDir(folder).filePath(name);
  const QString path =
      dialogSaveFileName(this, userOnly ? tr("Export User Parameters to CSV") : tr("Export Parameters to CSV"),
                         suggested, tr("CSV files (*.csv);;All files (*)"));
  if (path.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Export of the parameters cancelled");
    return;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  const QByteArray bytes = table.value(QStringLiteral("csv")).toString().toUtf8();
  QFile file(path);
  if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate) || file.write(bytes) != bytes.size()) {
    const QString problem = tr("Could not write %1: %2").arg(QDir::toNativeSeparators(path), file.errorString());
    setMessage(problem);
    qDebug().noquote() << QStringLiteral("Export of the parameters refused: %1").arg(logname::text(problem));
    return;
  }
  file.close();
  setMessage(QString());
  const int count = table.value(QStringLiteral("parameters")).toInt();
  if (userOnly) {
    QString message =
        tr("Exported %n user parameter(s) to %1.", nullptr, count).arg(QDir::toNativeSeparators(path));
    // Another design may lack those names or have its own (mitcad#6294).
    const int useOthers = table.value(QStringLiteral("use_left_out")).toInt();
    if (useOthers > 0) {
      message += QLatin1Char(' ') + tr("%n of them use(s) model parameters.", nullptr, useOthers);
    }
    designInSight().showStatus(message, NoticeLevel::Information);
    qDebug().noquote() << QStringLiteral("Exported user parameters to %1: %2 parameter(s), %3 using model parameters")
                              .arg(path)
                              .arg(count)
                              .arg(useOthers);
    return;
  }
  designInSight().showStatus(tr("Exported %n parameter(s) to %1.", nullptr, count).arg(QDir::toNativeSeparators(path)),
                    NoticeLevel::Information);
  qDebug().noquote() << QStringLiteral("Exported parameters to %1: %2 parameter(s)").arg(path).arg(count);
}

void ParametersDialog::importParameters() {
  if (!m_scope.isEmpty()) {
    return;
  }
  const QString path = dialogOpenFileName(this, tr("Import Parameters from CSV"),
                                          dialogStartFolder(DialogGroup::Import, m_host.documentFolder()),
                                          tr("CSV files (*.csv);;All files (*)"));
  if (path.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Import of parameters cancelled");
    return;
  }
  rememberDialogFolder(DialogGroup::Import, path);
  const QString file = QFileInfo(path).fileName();
  QFile input(path);
  if (!input.open(QIODevice::ReadOnly)) {
    const QString problem = tr("Could not read %1: %2").arg(QDir::toNativeSeparators(path), input.errorString());
    setMessage(problem);
    qDebug().noquote() << QStringLiteral("Import of parameters from %1 refused: %2")
                              .arg(logname::file(file), logname::text(problem));
    return;
  }
  // The model reads the table (Mitcad's or the .f3d application's).
  const QString csv = QString::fromUtf8(input.readAll());
  input.close();
  QJsonObject preview;
  try {
    preview = m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("parameters_csv_preview")},
                                          {QStringLiteral("csv"), csv}});
  } catch (const std::exception& e) {
    const QString problem = mitcad::modelMessage(e.what());
    setMessage(QStringLiteral("%1: %2").arg(file, problem));
    qDebug().noquote() << QStringLiteral("Import of parameters from %1 refused: %2")
                              .arg(logname::file(file), logname::text(problem));
    return;
  }
  ImportPreviewDialog dialog(preview, file, this);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug().noquote() << QStringLiteral("Import of parameters from %1 cancelled").arg(logname::file(file));
    return;
  }
  QJsonObject result;
  if (designInSight().runModelCommand({{QStringLiteral("cmd"), QStringLiteral("import_parameters_csv")},
                              {QStringLiteral("csv"), csv}},
                             &result)) {
    setMessage(QString());
    const QString summary = result.value(QStringLiteral("summary")).toString();
    m_host.showStatus(tr("Imported parameters from %1: %2.").arg(file, summary), NoticeLevel::Information);
    qDebug().noquote() << QStringLiteral("Imported parameters from %1: %2").arg(logname::file(file), summary);
  } else if (m_host.lastCancelled()) {
    setMessage(tr("%1: the import was canceled.").arg(file));
    qDebug().noquote() << QStringLiteral("Import of parameters from %1 cancelled while computing")
                              .arg(logname::file(file));
  } else {
    setMessage(QStringLiteral("%1: %2").arg(file, mitcad::modelMessage(m_host.lastError())));
    qDebug().noquote() << QStringLiteral("Import of parameters from %1 refused: %2")
                              .arg(logname::file(file), logname::text(m_host.lastError()));
  }
  refresh();
}

void ParametersDialog::editFormula() {
  QTreeWidgetItem* item=m_table->currentItem();
  // The selected row of the parameter tab shown (mitcad#4492).
  if (!item || !onPage(item)) return;
  // An Expression cell being edited (the button takes no keyboard focus on
  // a click, so the cell's editor stays open): as its fx, with what is
  // typed in it so far (mitcad#2290).
  if (auto* editor = qobject_cast<QLineEdit*>(m_table->itemWidget(item, kExpression))) {
    if (ParameterField* field = ParameterField::of(editor); field != nullptr && field->options().formula) {
      field->activateFx();
      return;
    }
  }
  // The empty row (mitcad#2290): Edit Formula for the parameter not yet
  // made, with what its Expression holds.
  if (item->data(kName, kNewRowRole).toBool()) {
    activateDraft(item->data(kName, kDraftGroupRole).toString()); // its own destination (mitcad#4495)
    formulaForNewRow(nullptr, m_new.expression);
    return;
  }
  const QString name=item->data(kName,kNameRole).toString();
  if (name.isEmpty() || item->data(kName,kKindRole).toString()==QStringLiteral("reference")) return;
  if (item->data(kName, kKindRole).toString() == QStringLiteral("linked")) {
    setMessage(linkedParameterReason(name)); // mitcad#6566
    return;
  }
  if (item->data(kName,kHeldRole).toBool()) {
    setMessage(m_scope.holdReason(name));
    return;
  }
  // The expression as saved, which the cell may show only the number of
  // (mitcad#2672).
  const QVariant saved = item->data(kExpression, kSavedExpressionRole);
  runFormulaEditor(name, item->data(kName, kUnitRole).toString(),
                   saved.isValid() ? saved.toString() : item->text(kExpression));
}

void ParametersDialog::formulaFromCell(QLineEdit* editor, const QString& name, const QString& unit,
                                       const QString& text) {
  // The cell's editing ends without applying what it holds (no commit:
  // the window opens with it, and Cancel leaves the parameter as it was).
  if (editor != nullptr) {
    emit m_align->closeEditor(editor, QAbstractItemDelegate::NoHint);
  }
  // Out of the fx button's handling first: a window opens.
  QTimer::singleShot(0, this, [this, name, unit, text] { runFormulaEditor(name, unit, text); });
}

void ParametersDialog::runFormulaEditor(const QString& name, const QString& unit, const QString& text) {
  const ParameterSource* source=parameterSourceOf(this);
  if (!source || !source->query) return;
  ParameterFieldOptions options;
  options.own=name;
  options.label=name;
  options.kind=kindOfUnit(unit);
  options.anyKind=true;
  FormulaEditor dialog(*source,options,text,this);
  qDebug().noquote() << QStringLiteral("Formula editor opened for parameter %1 with: %2").arg(name, text);
  if (execDialog(&dialog)!=QDialog::Accepted) {
    qDebug().noquote() << QStringLiteral("Formula editor for parameter %1 canceled").arg(name);
    return;
  }
  // The formula and its limits as one parameter command: one undo step.
  submit(name,kExpression,dialog.expression(),QStringLiteral("Edited formula"),dialog.parameterCommand());
}

void ParametersDialog::formulaForNewRow(QLineEdit* editor, const QString& text) {
  // The cell's editing ends without applying what it holds; its closing
  // makes no parameter of the row while the window is open.
  m_newRowFormula = true;
  if (editor != nullptr) {
    emit m_align->closeEditor(editor, QAbstractItemDelegate::NoHint);
  }
  // Out of the fx button's handling first: a window opens.
  QTimer::singleShot(0, this, [this, text] { runNewRowFormula(text); });
}

void ParametersDialog::runNewRowFormula(const QString& text) {
  const ParameterSource* source = parameterSourceOf(this);
  if (source == nullptr || !source->query) {
    m_newRowFormula = false;
    return;
  }
  // No parameter yet: no own name (none to leave out, no limits to show:
  // the window says that limits belong to a saved parameter), the row's
  // unit as the kind.
  const QString name = m_new.name.trimmed();
  const QString shownName = name.isEmpty() ? QStringLiteral("(no name)") : name;
  ParameterFieldOptions options;
  options.label = name;
  options.kind = kindOfUnit(m_new.unit);
  options.anyKind = true;
  FormulaEditor dialog(*source, options, text, this);
  qDebug().noquote() << QStringLiteral("Formula editor opened for new parameter %1 with: %2").arg(shownName, text);
  const bool accepted = execDialog(&dialog) == QDialog::Accepted;
  m_newRowFormula = false;
  if (!accepted) {
    qDebug().noquote() << QStringLiteral("Formula editor for new parameter %1 canceled").arg(shownName);
    return;
  }
  // As if typed in the row and Enter pressed: `add_parameter`, one undo
  // step; without a name the row keeps the formula and asks for one.
  m_new.expression = dialog.expression();
  m_new.refusal.clear();
  qDebug().noquote() << QStringLiteral("New parameter %1 expression from Edit Formula: %2")
                            .arg(shownName, m_new.expression);
  clearNewRowMessage();
  createFromNewRow(true);
}

void ParametersDialog::updateButtons() {
  QTreeWidgetItem* item = m_table->currentItem();
  // Also the empty row's: Edit Formula for the parameter not yet made
  // (mitcad#2290). Only a row of the parameter tab shown (mitcad#4492).
  m_formula->setEnabled(item != nullptr && onPage(item) &&
                        (item->data(kName, kNewRowRole).toBool() ||
                         (!item->data(kName, kNameRole).toString().isEmpty() &&
                          item->data(kName, kKindRole).toString() != QStringLiteral("reference") &&
                          item->data(kName, kKindRole).toString() != QStringLiteral("linked"))));
  // An import changes many parameters at once: not while a sketch or a
  // panel holds some (mitcad#666).
  m_import->setEnabled(m_scope.isEmpty());
  m_import->setToolTip(m_scope.isEmpty()
                           ? tr("Import parameters from a CSV file")
                           : tr("Finish the sketch or the command to import parameters"));
}

void ParametersDialog::applyFilter() {
  const QString filter = m_filter->text().trimmed();
  const bool limitedOnly = m_limitedOnly != nullptr && m_limitedOnly->isChecked();
  // A parameter group whose name (or a parent group's) matches shows all
  // its parameters (mitcad#2180), and so does a heading of the grouped
  // views by model location (mitcad#3255).
  const auto isGroup = [](const QTreeWidgetItem* item) {
    return !item->data(kName, kGroupRole).toString().isEmpty() ||
           !item->data(kName, kLinkedGroupRole).toString().isEmpty() ||
           !item->data(kName, kHeadingRole).toString().isEmpty();
  };
  const auto groupMatches = [&filter, &isGroup](const QTreeWidgetItem* item) {
    for (; item != nullptr; item = item->parent()) {
      if (isGroup(item) && item->text(kName).contains(filter, Qt::CaseInsensitive)) {
        return true;
      }
    }
    return false;
  };
  // By parameter name, a parameter whose use's label matches shows.
  const auto useMatches = [&filter](const QTreeWidgetItem* item) {
    for (int i = 0; i < item->childCount(); ++i) {
      const QTreeWidgetItem* use = item->child(i);
      if (!use->data(kName, kHeadingRole).toString().isEmpty() &&
          use->text(kName).contains(filter, Qt::CaseInsensitive)) {
        return true;
      }
    }
    return false;
  };
  for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
    QTreeWidgetItem* item = *it;
    if (item->data(kName, kNewRowRole).toBool()) {
      // The empty row (mitcad#2202) is no parameter a search or Only
      // limited finds: hidden while either filters the rows.
      const bool hidden = !filter.isEmpty() || limitedOnly;
      item->setHidden(hidden);
      updateAddParameterTip(hidden); // Add User Parameter clears them (mitcad#3269)
      if (static_cast<int>(hidden) != m_loggedNewHidden && isVisible()) {
        m_loggedNewHidden = static_cast<int>(hidden);
        qDebug().noquote() << (hidden ? QStringLiteral("Parameters new row hidden by the filter")
                                      : QStringLiteral("Parameters new row shown"));
      }
      continue;
    }
    if (item->data(kName, kNameRole).toString().isEmpty()) {
      continue; // a section or a group
    }
    const QString section = sectionOf(item);
    const bool shown = (filter.isEmpty() || item->text(kName).contains(filter, Qt::CaseInsensitive) ||
                        item->text(kComment).contains(filter, Qt::CaseInsensitive) ||
                        ((section == QStringLiteral("users") || section == QStringLiteral("grouped") ||
                          section == groupedModels()) &&
                         (groupMatches(item->parent()) || useMatches(item)))) &&
                       (!limitedOnly || !item->data(kName, kLimitedRole).toString().isEmpty());
    item->setHidden(!shown);
  }
  // A group's row shows while nothing is filtered, and else when it holds
  // a shown parameter or its name matches; a heading's by model location
  // too (mitcad#3255).
  const std::function<bool(QTreeWidgetItem*)> showsRows = [&](QTreeWidgetItem* item) {
    bool any = false;
    for (int i = 0; i < item->childCount(); ++i) {
      QTreeWidgetItem* child = item->child(i);
      if (isGroup(child)) {
        const bool holds = showsRows(child); // its subgroups first
        const bool shown = (filter.isEmpty() && !limitedOnly) || holds ||
                           (!filter.isEmpty() && !limitedOnly && groupMatches(child));
        child->setHidden(!shown);
        any = any || shown;
      } else if (!child->data(kName, kNameRole).toString().isEmpty()) {
        any = any || !child->isHidden();
      }
    }
    return any;
  };
  for (int i = 0; i < m_table->topLevelItemCount(); ++i) {
    showsRows(m_table->topLevelItem(i));
  }
  // The other parameter tab's sections hidden (mitcad#4492).
  for (int i = 0; i < m_table->topLevelItemCount(); ++i) {
    QTreeWidgetItem* section = m_table->topLevelItem(i);
    section->setHidden(!onPage(section));
  }
}

void ParametersDialog::logLayout() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible() || parentWidget() == nullptr) {
    return;
  }
  // In the main window's coordinates, as the other logged places.
  const QPoint origin = parentWidget()->window()->mapToGlobal(QPoint(0, 0));
  const auto at = [&origin](QWidget* widget, const QPoint& point) {
    const QPoint global = widget->mapToGlobal(point) - origin;
    return QStringLiteral("%1,%2").arg(global.x()).arg(global.y());
  };
  QStringList lines;
  // A parameter's first row only: grouped by model location it may be
  // under several headings (mitcad#3255).
  QSet<QString> placed;
  for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
    QTreeWidgetItem* item = *it;
    const QString name = item->data(kName, kNameRole).toString();
    if (name.isEmpty() || item->isHidden() || !onPage(item) || placed.contains(name)) {
      continue;
    }
    placed.insert(name);
    for (const int column : {kName, kUnit, kExpression, kComment, kFavorite, kMin, kMax, kStep, kStrict}) {
      const QRect rect = m_table->visualItemRect(item);
      const QRect cell(m_table->header()->sectionViewportPosition(column), rect.top(),
                       m_table->header()->sectionSize(column), rect.height());
      // The favourite's and Strict's check boxes sit at the cell's left.
      const QPoint point =
          column == kFavorite || column == kStrict ? QPoint(cell.left() + 10, cell.center().y()) : cell.center();
      lines << QStringLiteral("Parameters %1 %2 at %3")
                   .arg(name, columnLogName(column), at(m_table->viewport(), point));
    }
    // A user parameter's delete button (mitcad#2202).
    if (m_table->itemWidget(item, kDelete) != nullptr) {
      const QRect rect = m_table->visualItemRect(item);
      const QPoint center(m_table->header()->sectionViewportPosition(kDelete) +
                              m_table->header()->sectionSize(kDelete) / 2,
                          rect.center().y());
      lines << QStringLiteral("Parameters %1 delete at %2").arg(name, at(m_table->viewport(), center));
    }
  }
  // The empty row's cells (mitcad#2202).
  if (QTreeWidgetItem* row = newRow(); row != nullptr && !row->isHidden() && onPage(row)) {
    const QRect rect = m_table->visualItemRect(row);
    for (const int column : {kName, kUnit, kExpression, kComment}) {
      const QPoint center(m_table->header()->sectionViewportPosition(column) +
                              m_table->header()->sectionSize(column) / 2,
                          rect.center().y());
      lines << QStringLiteral("Parameters new %1 at %2").arg(columnLogName(column), at(m_table->viewport(), center));
    }
  }
  // Where each aligned number's decimal separator and unit are (mitcad#566);
  // a text that is no number, or a column too narrow for its numbers, has none.
  for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
    QTreeWidgetItem* item = *it;
    const QString name = item->data(kName, kNameRole).toString();
    if (name.isEmpty() || item->isHidden() || !onPage(item)) {
      continue;
    }
    const QRect rect = m_table->visualItemRect(item);
    for (const int column : {kExpression, kValue}) {
      const int left = m_table->header()->sectionViewportPosition(column);
      const std::optional<DecimalAlignDelegate::Placement> place = m_align->placement(
          item->text(column), column, m_table->font(), m_table->header()->sectionSize(column));
      if (!place) {
        continue;
      }
      const QString what = columnLogName(column);
      lines << QStringLiteral("Parameters %1 %2 decimal at %3")
                   .arg(name, what, at(m_table->viewport(), QPoint(left + place->axisX, rect.center().y())));
      if (place->unitX >= 0) {
        lines << QStringLiteral("Parameters %1 %2 unit at %3")
                     .arg(name, what, at(m_table->viewport(), QPoint(left + place->unitX, rect.center().y())));
      }
    }
  }
  // The sliders and their handles (mitcad#665).
  for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
    QTreeWidgetItem* item = *it;
    const QString name = item->data(kName, kNameRole).toString();
    auto* slider = qobject_cast<QSlider*>(m_table->itemWidget(item, kSlider));
    if (name.isEmpty() || item->isHidden() || !onPage(item) || slider == nullptr) {
      continue;
    }
    // From the cell the slider fills, as it may not be laid out yet.
    const QRect rect = m_table->visualItemRect(item);
    const QRect cell(m_table->header()->sectionViewportPosition(kSlider), rect.top(),
                     m_table->header()->sectionSize(kSlider), rect.height());
    const QRect handle = sliderHandleRect(slider, cell.size());
    lines << QStringLiteral("Parameters %1 slider at %2").arg(name, at(m_table->viewport(), cell.center()));
    lines << QStringLiteral("Parameters %1 slider handle at %2")
                 .arg(name, at(m_table->viewport(), cell.topLeft() + handle.center()));
  }
  // The groups' rows (mitcad#2180): in the Name column, where a click
  // selects them; none inside a collapsed group.
  for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
    QString group = (*it)->data(kName, kGroupRole).toString();
    if (group.isEmpty()) {
      group = (*it)->data(kName, kLinkedGroupRole).toString(); // a linked skeleton's (mitcad#6566)
    }
    const QRect rect = m_table->visualItemRect(*it);
    if (group.isEmpty() || (*it)->isHidden() || rect.isEmpty()) {
      continue;
    }
    const QPoint point(m_table->header()->sectionViewportPosition(kName) + m_table->header()->sectionSize(kName) / 2,
                       rect.center().y());
    lines << QStringLiteral("Parameters group %1 at %2").arg(group, at(m_table->viewport(), point));
  }
  // The sections' own rows (mitcad#4501: dragged parameters let go on
  // User Parameters, or refused on Model Parameters), in the Name column.
  for (int i = 0; i < m_table->topLevelItemCount(); ++i) {
    QTreeWidgetItem* section = m_table->topLevelItem(i);
    const QRect rect = m_table->visualItemRect(section);
    if (section->isHidden() || rect.isEmpty()) {
      continue;
    }
    const QPoint point(m_table->header()->sectionViewportPosition(kName) + m_table->header()->sectionSize(kName) / 2,
                       rect.center().y());
    lines << QStringLiteral("Parameters section %1 at %2").arg(section->text(kName), at(m_table->viewport(), point));
  }
  // The grouped views' heading and use rows (mitcad#3255): each row in its
  // Name column, and each name of a model path where a right-click finds
  // it; none inside a closed row.
  for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
    const QString key = (*it)->data(kName, kHeadingRole).toString();
    const QRect rect = m_table->visualItemRect(*it);
    if (key.isEmpty() || (*it)->isHidden() || rect.isEmpty()) {
      continue;
    }
    const QString label = (*it)->text(kName);
    const QPoint point(m_table->header()->sectionViewportPosition(kName) + m_table->header()->sectionSize(kName) / 2,
                       rect.center().y());
    lines << QStringLiteral("Parameters heading %1 at %2").arg(label, at(m_table->viewport(), point));
    const ModelPath path = m_paths.value(key);
    const QVector<QPair<int, int>> spans = modelPathSpans(path);
    for (int i = 0; i < spans.size(); ++i) {
      const QPoint name = static_cast<ParameterTable*>(m_table)->spanCenter(*it, spans.at(i));
      lines << QStringLiteral("Parameters heading %1 name %2 at %3")
                   .arg(label, path.at(i).name, at(m_table->viewport(), name));
    }
  }
  lines << QStringLiteral("Parameters grouping at %1").arg(at(m_groupBy, m_groupBy->rect().center()));
  lines << QStringLiteral("Parameters group scope at %1").arg(at(m_groupScope, m_groupScope->rect().center()));
  // The columns' headers, which sort the rows (mitcad#1866).
  QHeaderView* header = m_table->header();
  for (int column = kName; column <= kSlider; ++column) {
    if (header->isSectionHidden(column)) {
      continue;
    }
    const QPoint center(header->sectionViewportPosition(column) + header->sectionSize(column) / 2,
                        header->viewport()->height() / 2);
    lines << QStringLiteral("Parameters header %1 at %2").arg(columnLogName(column), at(header->viewport(), center));
    // Its right edge, where a drag sets its width (mitcad#6043).
    const QPoint edge(header->sectionViewportPosition(column) + header->sectionSize(column) - 1,
                      header->viewport()->height() / 2);
    lines << QStringLiteral("Parameters edge of header %1 at %2")
                 .arg(columnLogName(column), at(header->viewport(), edge));
  }
  lines << QStringLiteral("Parameters only limited at %1")
               .arg(at(m_limitedOnly, QPoint(10, m_limitedOnly->rect().center().y())));
  lines << QStringLiteral("Parameters new group at %1").arg(at(m_newGroup, m_newGroup->rect().center()));
  lines << QStringLiteral("Parameters add parameter at %1").arg(at(m_addParameter, m_addParameter->rect().center()));
  lines << QStringLiteral("Parameters OK at %1").arg(at(m_ok, m_ok->rect().center()));
  lines << QStringLiteral("Parameters import at %1").arg(at(m_import, m_import->rect().center()));
  lines << QStringLiteral("Parameters export at %1").arg(at(m_export, m_export->rect().center()));
  lines << QStringLiteral("Parameters formula at %1").arg(at(m_formula, m_formula->rect().center()));
  lines << QStringLiteral("Parameters search at %1").arg(at(m_filter, m_filter->rect().center()));
  // The tabs (mitcad#667).
  for (int i = 0; i < m_tabs->count(); ++i) {
    lines << QStringLiteral("Parameters tab %1 at %2")
                 .arg(m_tabs->tabText(i).remove(QLatin1Char('&')), at(m_tabs->tabBar(), m_tabs->tabBar()->tabRect(i).center()));
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_logged) {
    m_logged = logged;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
  }
  // The form's fields and sections while the Form tab shows them (mitcad#2691).
  if (m_tabs->currentWidget() == m_formPage) {
    m_form->logPlaces(parentWidget()->window());
    logFormScrollBar();
  }
}

// Whether the Form tab shows its scroll bar, told when the tab is shown and
// when the bar comes or goes (mitcad#6527).
void ParametersDialog::logFormScrollBar() {
  if (!m_formPage->isVisible()) {
    return;
  }
  const bool shown = m_formPage->verticalScrollBar()->isVisible();
  if (m_loggedFormBar == shown) {
    return;
  }
  m_loggedFormBar = shown;
  qDebug().noquote() << QStringLiteral("Parameters Form tab scroll bar %1").arg(m_formPage->scrollBarText());
}

// While a sketch or a feature is edited (mitcad#564).
void ParametersDialog::updateScope() {
  m_scope = m_host.parameterScope();
  if (m_scopeNote == nullptr) {
    // Above the tabs: it holds for the tables too (mitcad#667).
    m_scopeNote = new QLabel(this);
    m_scopeNote->setObjectName(QStringLiteral("parametersScope"));
    m_scopeNote->setWordWrap(true);
    if (auto* box = qobject_cast<QVBoxLayout*>(layout())) {
      box->insertWidget(0, m_scopeNote);
    }
  }
  const QString note = m_scope.note();
  m_scopeNote->setText(note);
  m_scopeNote->setVisible(!note.isEmpty());
  const QString logged = QStringLiteral("Parameters during %1").arg(m_scope.describe());
  if (isVisible() && logged != m_loggedScope) {
    m_loggedScope = logged;
    qDebug().noquote() << logged;
  }
}

bool ParametersDialog::event(QEvent* event) {
  // Activated in another edit than the one it shows (a panel opened or
  // closed meanwhile): the open panel's own parameters change (a cell
  // editor left open goes with the rows).
  if (event->type() == QEvent::WindowActivate && m_host.parameterScope() != m_scope) {
    refresh();
  }
  // Left open for another window (mitcad#6701): its place, size and widths
  // are the last used ones, where the next design's window opens.
  if (event->type() == QEvent::WindowDeactivate && isVisible()) {
    keepWindowPlace();
  }
  if (event->type() == QEvent::Hide) {
    m_loggedScope.clear(); // told again when it opens again
    m_loggedOrder.clear();
    m_loggedFormBar.reset();
    m_logged.clear(); // the places too (mitcad#2180: a group's row)
    m_loggedNewRow.clear(); // the empty row and the buttons too (mitcad#2202)
    m_loggedInUse.clear();
    m_loggedNewHidden = -1;
    m_loggedGrouped.clear(); // the grouped view too (mitcad#3435)
  }
  const bool handled = QDialog::event(event);
  // A window narrower than the columns want (a small screen clamps it):
  // the columns narrowed so that the delete buttons stay in view.
  if (event->type() == QEvent::Resize || event->type() == QEvent::Show) {
    fitColumns();
    QTimer::singleShot(0, this, &ParametersDialog::logLayout);
  }
  return handled;
}

void ParametersDialog::fitColumns() {
  if (m_fittingColumns || m_table == nullptr) {
    return;
  }
  // Every shown column keeps its header's room; in a narrow window the
  // limits' and the slider's columns narrow first, then Expression and
  // Comment share the room beside the whole Name, then the slider and the
  // limits are hidden (mitcad#6031), and Name narrows last; in a wide
  // one Comment takes the free width, never less than its header
  // (ParameterColumns, mitcad#5572, mitcad#5632). Widths the user dragged stay, and
  // Comment follows them; those dragged in an earlier window are the widths
  // their columns want (mitcad#6043). Before the first show the viewport
  // has no width of its own yet.
  const int room = m_table->isVisible() ? m_table->viewport()->width()
                                        : wantedParameterColumnsWidth(m_table, m_sortColumn, m_keptWidths);
  m_fittingColumns = true;
  fitParameterColumns(m_table, room, m_sortColumn, m_columnsByUser, m_keptWidths);
  m_fittingColumns = false;
}

// A parameter with a minimum and a maximum of its own (mitcad#665): a
// slider between them, in its steps when it has a step (a thousand
// positions otherwise, and when it has more than ten thousand steps). A
// released handle or a key sets the expression to the number, in the
// parameter's unit.
void ParametersDialog::addSlider(QTreeWidgetItem* row, const QJsonObject& parameter) {
  const QJsonObject limits = parameter.value(QStringLiteral("limits")).toObject();
  const QJsonValue minValue = limits.value(QStringLiteral("min_value"));
  const QJsonValue maxValue = limits.value(QStringLiteral("max_value"));
  if (!minValue.isDouble() || !maxValue.isDouble() || !(maxValue.toDouble() > minValue.toDouble())) {
    return;
  }
  const double minNumber = limits.value(QStringLiteral("min_number")).toDouble();
  const double maxNumber = limits.value(QStringLiteral("max_number")).toDouble();
  const double step = limits.value(QStringLiteral("step_number")).toDouble(0.0);
  int positions = 1000;
  double increment = (maxNumber - minNumber) / positions;
  if (step > 0.0) {
    const double steps = std::floor((maxNumber - minNumber) / step + 1e-9);
    if (steps >= 1.0 && steps <= 10000.0) {
      positions = static_cast<int>(steps);
      increment = step;
    }
  }
  // Where the value is, from the canonical values (the same proportion).
  const double fraction = (parameter.value(QStringLiteral("value")).toDouble() - minValue.toDouble()) /
                          (maxValue.toDouble() - minValue.toDouble());
  const double number = minNumber + fraction * (maxNumber - minNumber);
  const int at = std::clamp(static_cast<int>(std::lround((number - minNumber) / increment)), 0, positions);

  auto* slider = new QSlider(Qt::Horizontal);
  slider->setObjectName(QStringLiteral("parameterSlider"));
  slider->setRange(0, positions);
  slider->setSingleStep(1);
  slider->setPageStep(std::max(1, positions / 10));
  slider->setValue(at);
  slider->setFocusPolicy(Qt::StrongFocus);
  slider->setToolTip(tr("%1 to %2").arg(limits.value(QStringLiteral("min_text")).toString(),
                                         limits.value(QStringLiteral("max_text")).toString()));
  slider->setAccessibleName(tr("%1 slider").arg(parameter.value(QStringLiteral("name")).toString()));
  m_table->setItemWidget(row, kSlider, slider);

  const QString name = parameter.value(QStringLiteral("name")).toString();
  const QString unit = parameter.value(QStringLiteral("unit")).toString();
  // The number of a handle's position, in the parameter's unit, and its
  // expression with the unit.
  const auto numberAt = [minNumber, maxNumber, increment, positions](int position) {
    const double value = position == positions && increment * positions > maxNumber - minNumber
                             ? maxNumber
                             : minNumber + increment * position;
    return QString::number(value, 'g', 12);
  };
  const auto textAt = [unit, numberAt](int position) { return withUnit(numberAt(position), unit); };
  const auto commit = [this, name, textAt, at](int position) {
    if (position == at) {
      return; // the handle clicked, not moved
    }
    const QString text = textAt(position);
    submit(name, kSlider, text, QStringLiteral("slider"),
           {{QStringLiteral("cmd"), QStringLiteral("set_parameter")},
            {QStringLiteral("name"), name},
            {QStringLiteral("expression"), text}});
  };
  // While the handle is dragged (mitcad#2202): the row's Expression and
  // Value and a tooltip at the handle show the value at the handle; the
  // model gets it when the handle is released, as before. The cells show
  // the number as the table does, without the unit the Unit column says
  // (mitcad#2672); the tooltip, away from that column, with it.
  connect(slider, &QSlider::sliderMoved, this, [this, row, slider, name, numberAt, textAt](int position) {
    const QString text = textAt(position);
    m_building = true; // shown, not edited: no command
    row->setText(kExpression, numberAt(position));
    row->setText(kValue, numberAt(position));
    m_building = false;
    m_align->invalidate();
    const QRect handle = sliderHandleRect(slider, slider->size());
    QToolTip::showText(slider->mapToGlobal(QPoint(handle.center().x(), handle.top())), text, slider);
    const QString logged = QStringLiteral("Parameter %1 slider held at %2: expression %3, value %4, tooltip %5")
                               .arg(name, text, row->text(kExpression), row->text(kValue),
                                    QToolTip::isVisible() ? QToolTip::text() : QStringLiteral("none"));
    if (logged != m_loggedHeld) {
      m_loggedHeld = logged;
      qDebug().noquote() << logged;
    }
  });
  connect(slider, &QSlider::sliderReleased, this, [this, slider, commit] {
    QToolTip::hideText();
    m_loggedHeld.clear();
    commit(slider->value());
  });
  connect(slider, &QSlider::valueChanged, this, [this, slider, commit](int position) {
    if (!m_building && !slider->isSliderDown()) {
      commit(position);
    }
  });
}

// What the limits would make of an expression typed into a limited
// parameter's cell, said at once (mitcad#665): limited to a bound, or
// refused by a strict parameter.
void ParametersDialog::previewExpression(const QString& name, const QString& text) {
  QString message;
  if (!text.isEmpty()) {
    try {
      const QJsonObject answer =
          m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("evaluate")},
                                      {QStringLiteral("expression"), text},
                                      {QStringLiteral("parameter"), name}});
      const QString limited = answer.value(QStringLiteral("limited")).toString();
      if (!limited.isEmpty()) {
        message = tr("%1: %2 will be limited to %3 (%4)")
                      .arg(name, answer.value(QStringLiteral("text")).toString(),
                           answer.value(QStringLiteral("limited_text")).toString(), limitMark(limited));
      }
    } catch (const std::exception& e) {
      // A strict parameter refuses it; other problems (a half-typed
      // expression) are told when the edit ends.
      const QString problem = mitcad::modelMessage(userText(QString::fromUtf8(e.what())));
      if (problem.contains(QStringLiteral("minimum")) || problem.contains(QStringLiteral("maximum")) ||
          problem.contains(QStringLiteral("not on a step"))) {
        message = tr("%1: will be refused: %2").arg(name, problem);
      }
    }
  }
  setMessage(message);
  if (message != m_loggedPreview) {
    m_loggedPreview = message;
    qDebug().noquote() << QStringLiteral("Parameter %1 typed %2: %3")
                              .arg(name, text, message.isEmpty() ? QStringLiteral("within its limits") : logname::text(message));
  }
}

// A header's click (mitcad#1866): the rows sorted by its column, or in the
// creation order again; kept for the next opening.
void ParametersDialog::sortBy(int column, Qt::SortOrder order) {
  if (column == kDelete) {
    // The delete buttons' column sorts nothing (mitcad#2202).
    const QSignalBlocker blocker(m_table->header());
    m_table->header()->setSortIndicator(m_sortColumn, m_sortOrder);
    return;
  }
  if (column < 0 || column >= m_table->columnCount()) {
    column = -1;
  }
  if (column == m_sortColumn && (column < 0 || order == m_sortOrder)) {
    return;
  }
  m_sortColumn = column;
  m_sortOrder = order;
  const QString sort =
      column < 0 ? QStringLiteral("none")
                 : QStringLiteral("%1 %2").arg(columnLogName(column), order == Qt::AscendingOrder
                                                                          ? QStringLiteral("ascending")
                                                                          : QStringLiteral("descending"));
  QSettings().setValue(QLatin1String(kSortSetting), sort);
  qDebug().noquote() << (column < 0 ? QStringLiteral("Parameters sorted in creation order")
                                    : QStringLiteral("Parameters sorted by %1").arg(sort));
  refresh();
}

// The rows as shown, group by group (mitcad#1866): "[User Parameters] a,
// b [Model Parameters] [Extrude1] d1", and the selected row.
void ParametersDialog::logOrder() {
  if (!isVisible()) {
    return;
  }
  QString order;
  bool afterRow = false;
  // A section's or a group's label; a group's is its path (mitcad#2180).
  const auto label = [](const QTreeWidgetItem* item) {
    const QString group = item->data(kName, kGroupRole).toString();
    const QString linked = item->data(kName, kLinkedGroupRole).toString(); // read-only (mitcad#6566)
    return !linked.isEmpty() ? linked : group.isEmpty() ? item->text(kName) : group;
  };
  const QTreeWidgetItem* heading = nullptr; // the last label written
  QStringList collapsed;
  for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
    if ((*it)->data(kName, kNewRowRole).toBool()) {
      continue; // the empty row: "Parameters new row" (mitcad#2202)
    }
    const QString name = (*it)->data(kName, kNameRole).toString();
    if (name.isEmpty()) {
      order += QStringLiteral("%1[%2]").arg(order.isEmpty() ? QString() : QStringLiteral(" "), label(*it));
      afterRow = false;
      heading = *it;
      if ((!(*it)->data(kName, kGroupRole).toString().isEmpty() ||
           !(*it)->data(kName, kLinkedGroupRole).toString().isEmpty()) &&
          !(*it)->isExpanded()) {
        collapsed << label(*it);
      }
    } else {
      // A row after its group's subgroups: its group's label again.
      if ((*it)->parent() != nullptr && heading != nullptr && (*it)->parent() != heading) {
        heading = (*it)->parent();
        order += QStringLiteral(" [%1]").arg(label(heading));
        afterRow = false;
      }
      order += (afterRow ? QStringLiteral(", ") : QStringLiteral(" ")) + name;
      afterRow = true;
    }
  }
  if (!collapsed.isEmpty()) {
    order += QStringLiteral("; collapsed %1").arg(collapsed.join(QStringLiteral(", ")));
  }
  // The selected row: the empty row can be edited while the row just made
  // in it stays selected (mitcad#2202); of several selected, the current
  // one (mitcad#2180).
  const QTreeWidgetItem* current = m_table->currentItem();
  if (current == nullptr || !current->isSelected()) {
    const QList<QTreeWidgetItem*> chosen = m_table->selectedItems();
    current = chosen.isEmpty() ? nullptr : chosen.first();
  }
  const QString selected = rowKey(current);
  if (!selected.isEmpty()) {
    order += QStringLiteral("; selected %1").arg(selected);
  }
  if (order != m_loggedOrder) {
    m_loggedOrder = order;
    qDebug().noquote() << QStringLiteral("Parameters order: %1").arg(order);
  }
}

// Groups of user parameters (mitcad#2180).

QStringList ParametersDialog::selectedUserParameters() const {
  QStringList names;
  for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
    const QString name = (*it)->data(kName, kNameRole).toString();
    if ((*it)->isSelected() && (*it)->data(kName, kKindRole).toString() == QStringLiteral("user") &&
        !names.contains(name)) {
      names << name;
    }
  }
  return names;
}

QStringList ParametersDialog::selectedModelParameters() const {
  QStringList names;
  for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
    const QString name = (*it)->data(kName, kNameRole).toString();
    if ((*it)->isSelected() && (*it)->data(kName, kKindRole).toString() == QStringLiteral("model") &&
        !names.contains(name)) {
      names << name;
    }
  }
  return names;
}

// Move to User Parameters (mitcad#4788): the model makes each a user
// parameter with its name, expression and value, which its feature or
// sketch then uses, in one undo step; a parameter more than one value uses
// is refused in its words, with nothing moved.
void ParametersDialog::moveToUserParameters(const QStringList& names) {
  if (names.isEmpty()) {
    return;
  }
  if (designInSight().runParameterCommand({{QStringLiteral("cmd"), QStringLiteral("move_to_user_parameters")},
                                  {QStringLiteral("names"), QJsonArray::fromStringList(names)}})) {
    setMessage(QString());
    m_select = names.first();
    qDebug().noquote() << QStringLiteral("Parameters moved to User Parameters: %1")
                              .arg(names.join(QStringLiteral(", ")));
  } else {
    const QString problem = mitcad::modelMessage(m_host.lastError());
    setMessage(problem);
    qDebug().noquote() << QStringLiteral("Parameters move to User Parameters refused: %1").arg(logname::text(problem));
  }
  refresh();
}

QString ParametersDialog::selectedGroup(bool ofParameter) const {
  const QTreeWidgetItem* item = m_table->currentItem();
  if (item == nullptr) {
    return {};
  }
  const QString group = item->data(kName, kGroupRole).toString();
  if (!group.isEmpty() || !ofParameter || item->data(kName, kKindRole).toString() != QStringLiteral("user")) {
    return group;
  }
  return item->data(kName, kInGroupRole).toString();
}

QString ParametersDialog::askGroupName(const QString& title, const QString& parent,
                                       const std::function<QString(const QString&)>& make) {
  GroupNameDialog dialog(title, parent, make, this);
  qDebug().noquote() << QStringLiteral("%1 dialog opened%2")
                            .arg(title, parent.isEmpty() ? QString() : QStringLiteral(" in %1").arg(parent));
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug().noquote() << QStringLiteral("%1 cancelled").arg(title);
    return {};
  }
  return dialog.path();
}

// New Group…: a group in the selected group, or at the top.
void ParametersDialog::newGroup() {
  const QString path = askGroupName(tr("New Group"), selectedGroup(false), [this](const QString& made) {
    if (designInSight().runParameterCommand({{QStringLiteral("cmd"), QStringLiteral("add_parameter_group")},
                                    {QStringLiteral("group"), made}})) {
      return QString();
    }
    return mitcad::modelMessage(m_host.lastError());
  });
  if (!path.isEmpty()) {
    setMessage(QString());
    m_select = QStringLiteral("group ") + path;
    qDebug().noquote() << QStringLiteral("Parameter group added: %1").arg(path);
  }
  refresh();
}

// A group's row renamed in place to `name`: the group keeps its parent.
void ParametersDialog::renameGroup(const QString& path, const QString& name) {
  const QString leaf = plainGroupPath(name);
  const QString parent = parentGroup(path);
  const QString renamed = leaf.isEmpty() ? QString() : parent.isEmpty() ? leaf : parent + QLatin1Char('/') + leaf;
  // The model command refreshes the table: not while it handles its edit.
  afterEventWhenIdle(m_host, this, [this, path, renamed, show = m_sight.onEdit()] {
    if (renamed == path) {
      refresh();
      return;
    }
    if (!renamed.isEmpty()) {
      show();
    }
    if (!renamed.isEmpty() && m_host.runParameterCommand({{QStringLiteral("cmd"), QStringLiteral("rename_parameter_group")},
                                                          {QStringLiteral("group"), path},
                                                          {QStringLiteral("new_group"), renamed}})) {
      // The collapsed groups follow the new path.
      QSet<QString>& collapsed = collapsedGroups()[m_host.designId()];
      QSet<QString> moved;
      for (const QString& group : std::as_const(collapsed)) {
        moved.insert(inGroup(group, path) ? renamed + group.mid(path.size()) : group);
      }
      collapsed = moved;
      // The drafts of new parameters follow their groups (mitcad#4495).
      if (inGroup(m_new.group, path) && !m_new.group.isEmpty()) {
        m_new.group = renamed + m_new.group.mid(path.size());
      }
      QHash<QString, NewRow> drafts;
      for (auto it = m_drafts.begin(); it != m_drafts.end(); ++it) {
        if (!it.key().isEmpty() && inGroup(it.key(), path)) {
          it.value().group = renamed + it.key().mid(path.size());
        }
        drafts.insert(it.value().group, it.value());
      }
      m_drafts = drafts;
      setMessage(QString());
      m_select = QStringLiteral("group ") + renamed;
      qDebug().noquote() << QStringLiteral("Parameter group %1 renamed to %2").arg(path, renamed);
    } else {
      const QString problem = renamed.isEmpty() ? tr("Give the group a name.") : mitcad::modelMessage(m_host.lastError());
      setMessage(QStringLiteral("%1: %2").arg(path, problem));
      qDebug().noquote() << QStringLiteral("Parameter group %1 rename to %2 refused: %3")
                                .arg(path, renamed, logname::text(problem));
    }
    refresh();
  });
}

// Delete on a group's row: asked only when it holds parameters, which
// move up a level (none is deleted).
void ParametersDialog::deleteGroup(const QString& path) {
  QStringList own; // the parameters in the group itself
  int held = 0;    // and those in its subgroups too
  for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
    const QString name = (*it)->data(kName, kNameRole).toString();
    const QString in = (*it)->data(kName, kInGroupRole).toString();
    if (name.isEmpty() || sectionOf(*it) != QStringLiteral("users") || in.isEmpty() || !inGroup(in, path)) {
      continue;
    }
    ++held;
    if (in == path) {
      own << name;
    }
  }
  const QString parent = parentGroup(path);
  const QString destination = parent.isEmpty() ? tr("User Parameters") : parent;
  if (held > 0) {
    QMessageBox box(QMessageBox::Question, tr("Delete Group"),
                    tr("Delete the group %1? Its %n parameter(s) move up a level, to %2; no parameter is deleted.",
                       nullptr, held)
                        .arg(path, destination),
                    QMessageBox::NoButton, this);
    QPushButton* remove = box.addButton(tr("Delete Group"), QMessageBox::AcceptRole);
    box.addButton(QMessageBox::Cancel);
    box.setDefaultButton(remove);
    qDebug().noquote() << QStringLiteral("Delete parameter group %1 asked: %2 parameter(s)").arg(path).arg(held);
    prepareModal(&box);
    execDialog(&box);
    if (box.clickedButton() != remove) {
      qDebug().noquote() << QStringLiteral("Delete parameter group %1 cancelled").arg(path);
      return;
    }
  }
  if (designInSight().runParameterCommand({{QStringLiteral("cmd"), QStringLiteral("delete_parameter_group")},
                                  {QStringLiteral("group"), path}})) {
    QSet<QString>& collapsed = collapsedGroups()[m_host.designId()];
    for (auto it = collapsed.begin(); it != collapsed.end();) {
      it = inGroup(*it, path) ? collapsed.erase(it) : std::next(it);
    }
    // The group's draft of a new parameter goes up a level with its
    // parameters (mitcad#4495) where that level's draft holds nothing.
    if (NewRow* draft = draftOf(path); draft != nullptr && draft->typed()) {
      const NewRow* there = draftOf(parent);
      if (there == nullptr || !there->typed()) {
        NewRow moved = *draft;
        moved.group = parent;
        if (m_new.group == path || m_new.group == parent) {
          activateDraft(parent);
          m_drafts.remove(path);
          m_new = moved;
        } else {
          m_drafts.remove(path);
          m_drafts.insert(parent, moved);
        }
      }
    }
    setMessage(QString());
    m_select = !own.isEmpty() ? own.first() : parent.isEmpty() ? QString() : QStringLiteral("group ") + parent;
    qDebug().noquote() << QStringLiteral("Parameter group %1 deleted: %2 moved to %3")
                              .arg(path,
                                   own.isEmpty() ? QStringLiteral("no parameter") : own.join(QStringLiteral(", ")),
                                   parent.isEmpty() ? QStringLiteral("User Parameters") : parent);
  } else {
    const QString problem = mitcad::modelMessage(m_host.lastError());
    setMessage(QStringLiteral("%1: %2").arg(path, problem));
    qDebug().noquote() << QStringLiteral("Delete parameter group %1 refused: %2").arg(path, logname::text(problem));
  }
  refresh();
}

// Parameters into a group (empty: out of their groups), one undo step;
// `show` is the drop's, else taken now.
void ParametersDialog::moveToGroup(const QStringList& names, const QString& group, ShowDesign show) {
  if (names.isEmpty()) {
    return;
  }
  const QString where = group.isEmpty() ? QStringLiteral("User Parameters") : QStringLiteral("group %1").arg(group);
  if (!show) {
    show = m_sight.onEdit();
  }
  show();
  if (m_host.runParameterCommand({{QStringLiteral("cmd"), QStringLiteral("set_parameter_group")},
                                  {QStringLiteral("names"), QJsonArray::fromStringList(names)},
                                  {QStringLiteral("group"), group}})) {
    setMessage(QString());
    m_select = names.first();
    qDebug().noquote() << QStringLiteral("Parameters moved to %1: %2").arg(where, names.join(QStringLiteral(", ")));
  } else {
    const QString problem = mitcad::modelMessage(m_host.lastError());
    setMessage(problem);
    qDebug().noquote() << QStringLiteral("Parameters move to %1 refused: %2").arg(where, logname::text(problem));
  }
  refresh();
}

void ParametersDialog::showContextMenu(const QPoint& at) {
  QTreeWidgetItem* item = m_table->itemAt(at);
  if (item == nullptr) {
    return;
  }
  // A heading's or a use's row of the grouped views (mitcad#3255): Find in
  // Browser and Find in Timeline of its model path's names.
  if (!item->data(kName, kHeadingRole).toString().isEmpty()) {
    showPathMenu(item, at);
    return;
  }
  std::function<void()> chosen; // run once the menu is closed
  QMenu menu(this);
  QStringList entries; // logged as the other context menus log theirs
  const auto add =[&](QMenu* into, const QString& text, bool enabled, std::function<void()> run) {
    QAction* action = into->addAction(text);
    action->setEnabled(enabled);
    connect(action, &QAction::triggered, this, [&chosen, run = std::move(run)] { chosen = run; });
    return action;
  };
  const QString group = item->data(kName, kGroupRole).toString();
  if (!group.isEmpty()) {
    // A group's row: a parameter typed in it (mitcad#4495, GitHub
    // mitcad/Mitcad#1575, the button's words), a subgroup, a new name, or
    // no group.
    m_table->setCurrentItem(item);
    add(&menu, tr("Add User Parameter"), true, [this, group] { addUserParameterIn(group); })
        ->setIcon(themeIcon(QStringLiteral("add")));
    add(&menu, tr("New Group…"), true, [this] { newGroup(); })->setIcon(themeIcon(QStringLiteral("folder")));
    add(&menu, tr("Rename"), true, [this, group] {
      for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
        if ((*it)->data(kName, kGroupRole).toString() == group) {
          edit(*it, kName);
          return;
        }
      }
    });
    add(&menu, tr("Delete"), true, [this, group] { deleteGroup(group); })->setIcon(themeIcon(QStringLiteral("delete")));
    // How the group shows on the design's form (mitcad#2691).
    menu.addSeparator();
    add(&menu, tr("Form Properties…"), true, [this, group] { openGroupFormProperties(group); });
    entries << tr("Add User Parameter") << tr("New Group…") << tr("Rename") << tr("Delete") << tr("Form Properties…");
  } else if (item->data(kName, kKindRole).toString() == QStringLiteral("user")) {
    // A user parameter's row: the selected user parameters, this one when
    // it is not among them.
    if (!item->isSelected()) {
      m_table->setCurrentItem(item);
    }
    const QStringList names = selectedUserParameters();
    const QString name = item->data(kName, kNameRole).toString();
    if (names.size() <= 1) {
      // Add Comment… for an AI agent (mitcad#1119).
      add(&menu, tr("Add To-do…"), true, [this, name] {
        designInSight().addCommentOn({{QStringLiteral("parameter"), name}}, name);
      })->setIcon(themeIcon(QStringLiteral("comment")));
      // How the parameter shows on the design's form (mitcad#2691).
      add(&menu, tr("Form Properties…"), true, [this, name] { openFormProperties(name); });
      entries << tr("Add To-do…") << tr("Form Properties…");
      // Every use of it in the design, read-only (mitcad#3112).
      add(&menu, tr("Where Used…"), true, [this, name] { openWhereUsed(m_table->viewport(), {name}); });
      entries << tr("Where Used…");
    }
    // Move to Group ▸: User Parameters (no group), each group, New Group….
    QSet<QString> now;
    for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
      if ((*it)->isSelected() && (*it)->data(kName, kKindRole).toString() == QStringLiteral("user")) {
        now.insert((*it)->data(kName, kInGroupRole).toString());
      }
    }
    const auto there = [&now](const QString& path) { return now.size() == 1 && now.contains(path); };
    QMenu* move = menu.addMenu(themeIcon(QStringLiteral("folder")), tr("Move to Group"));
    add(move, tr("User Parameters"), !there(QString()), [this, names] { moveToGroup(names, QString()); });
    if (!m_groupPaths.isEmpty()) {
      move->addSeparator();
    }
    for (const QString& path : std::as_const(m_groupPaths)) {
      add(move, path, !there(path), [this, names, path] { moveToGroup(names, path); });
    }
    move->addSeparator();
    add(move, tr("New Group…"), true, [this, names] {
      const QString path = askGroupName(tr("New Group"), QString(), [this, names](const QString& made) {
        if (designInSight().runParameterCommand({{QStringLiteral("cmd"), QStringLiteral("set_parameter_group")},
                                        {QStringLiteral("names"), QJsonArray::fromStringList(names)},
                                        {QStringLiteral("group"), made}})) {
          return QString();
        }
        return mitcad::modelMessage(m_host.lastError());
      });
      if (!path.isEmpty()) {
        setMessage(QString());
        m_select = names.first();
        qDebug().noquote() << QStringLiteral("Parameters moved to group %1: %2")
                                  .arg(path, names.join(QStringLiteral(", ")));
      }
      refresh();
    });
    entries << tr("Move to Group");
    // Delete, as the rows' delete buttons (mitcad#3177): disabled with
    // their reason while one of them is in use or held by the open panel.
    menu.addSeparator();
    const QString refusal = deleteRefusal(names);
    QAction* remove = add(&menu, tr("Delete"), refusal.isEmpty(), [this, names] {
      deleteParameters(names, QStringLiteral("the context menu"));
    });
    remove->setIcon(themeIcon(QStringLiteral("delete")));
    if (refusal.isEmpty()) {
      entries << tr("Delete");
    } else {
      remove->setToolTip(refusal);
      menu.setToolTipsVisible(true);
      entries << QStringLiteral("%1 (disabled)").arg(tr("Delete"));
      qDebug().noquote() << QStringLiteral("Parameters Delete disabled for %1: %2")
                                .arg(names.join(QStringLiteral(", ")), logname::text(refusal));
    }
  } else if (const QString name = item->data(kName, kNameRole).toString(); !name.isEmpty()) {
    // A model parameter's row, automatic or named, or a driven dimension's
    // measured value: its uses in the design, read-only (mitcad#3112).
    if (!item->isSelected() || item->data(kName, kKindRole).toString() != QStringLiteral("model")) {
      m_table->setCurrentItem(item);
    }
    // A model parameter, a feature's or a sketch dimension's, moved to the
    // user parameters with its name, expression and value, the selected
    // ones together, one undo step (mitcad#4788, GitHub
    // mitcad/Mitcad#1640); disabled while the open panel holds one.
    if (item->data(kName, kKindRole).toString() == QStringLiteral("model")) {
      const QStringList names = selectedModelParameters();
      QString held;
      for (QTreeWidgetItemIterator it(m_table); *it != nullptr && held.isEmpty(); ++it) {
        const QString each = (*it)->data(kName, kNameRole).toString();
        if ((*it)->data(kName, kHeldRole).toBool() && names.contains(each)) {
          held = m_scope.holdReason(each);
        }
      }
      const QString text = names.size() == 1 ? tr("Move %1 to User Parameters").arg(names.first())
                                             : tr("Move %n Parameter(s) to User Parameters", nullptr,
                                                  static_cast<int>(names.size()));
      QAction* move = add(&menu, text, held.isEmpty(), [this, names] { moveToUserParameters(names); });
      if (held.isEmpty()) {
        entries << text;
      } else {
        move->setToolTip(held);
        menu.setToolTipsVisible(true);
        entries << QStringLiteral("%1 (disabled)").arg(text);
      }
    }
    add(&menu, tr("Where Used…"), true, [this, name] { openWhereUsed(m_table->viewport(), {name}); });
    entries << tr("Where Used…");
  } else {
    return;
  }
  qDebug().noquote() << QStringLiteral("Context menu: %1").arg(entries.join(QStringLiteral(", ")));
  execMenu(&menu, m_table->viewport()->mapToGlobal(at));
  // What was chosen runs once the menu is closed: it may open a dialog.
  if (chosen) {
    chosen();
  }
}

// A group's row opened or closed: kept for the design for the session.
void ParametersDialog::groupExpansionChanged(QTreeWidgetItem* item, bool expanded) {
  // A heading row of the grouped views, or a parameter's row heading its
  // uses (mitcad#3255): kept per design for the session.
  if (!m_building && item != nullptr && item->parent() != nullptr &&
      (sectionOf(item) == QStringLiteral("grouped") || sectionOf(item) == groupedModels())) {
    QString heading = item->data(kName, kHeadingRole).toString();
    if (heading.isEmpty() && !item->data(kName, kNameRole).toString().isEmpty()) {
      heading = QStringLiteral("parameter ") + item->data(kName, kNameRole).toString();
    }
    if (!heading.isEmpty()) {
      QSet<QString>& closed = collapsedHeadings()[m_host.designId()];
      if (expanded) {
        closed.remove(heading);
      } else {
        closed.insert(heading);
      }
      qDebug().noquote() << QStringLiteral("Parameters heading %1 %2")
                                .arg(item->text(kName), expanded ? QStringLiteral("expanded")
                                                                 : QStringLiteral("collapsed"));
      logOrder();
      QTimer::singleShot(0, this, &ParametersDialog::logLayout);
      return;
    }
  }
  if (!m_building && item != nullptr && item->parent() == nullptr &&
      item->data(kName, kSectionRole).toString() == QStringLiteral("favorites")) {
    if (expanded) {
      publishedFolded().remove(m_host.designId());
    } else {
      publishedFolded().insert(m_host.designId());
    }
    qDebug().noquote() << QStringLiteral("Parameters section Published %1")
                              .arg(expanded ? QStringLiteral("expanded") : QStringLiteral("collapsed"));
    return;
  }
  // User Parameters closed and opened by hand (for the tests of Add User
  // Parameter, which opens it, mitcad#3269); each refresh opens it.
  if (!m_building && item != nullptr && item->parent() == nullptr &&
      item->data(kName, kSectionRole).toString() == QStringLiteral("users")) {
    qDebug().noquote() << QStringLiteral("Parameters section User Parameters %1")
                              .arg(expanded ? QStringLiteral("expanded") : QStringLiteral("collapsed"));
    QTimer::singleShot(0, this, &ParametersDialog::logLayout);
    return;
  }
  QString group = item != nullptr ? item->data(kName, kGroupRole).toString() : QString();
  if (item != nullptr && !item->data(kName, kLinkedGroupRole).toString().isEmpty()) {
    group = rowKey(item); // a linked skeleton's, apart from a group of the same name (mitcad#6566)
  }
  if (m_building || group.isEmpty()) {
    return;
  }
  QSet<QString>& collapsed = collapsedGroups()[m_host.designId()];
  if (expanded) {
    collapsed.remove(group);
  } else {
    collapsed.insert(group);
  }
  qDebug().noquote() << QStringLiteral("Parameters group %1 %2")
                            .arg(group, expanded ? QStringLiteral("expanded") : QStringLiteral("collapsed"));
  logOrder();
  QTimer::singleShot(0, this, &ParametersDialog::logLayout);
}

// The design's form (mitcad#2691): the `form` query, as the design's user
// sees it; empty when the model has none to give. With edits held
// (mitcad#6708) the form in their values, which the query tries on a copy;
// returns why the model cannot try one, which is then not held.
QString ParametersDialog::refreshForm() {
  if (m_form == nullptr) {
    return {};
  }
  m_heldUntried = false;
  const auto ask = [this](const QJsonObject& query, QString* problem) {
    try {
      return m_host.model().queryObject(query);
    } catch (const std::exception& e) {
      *problem = mitcad::modelMessage(e.what());
      return QJsonObject();
    }
  };
  QString unread;
  const QJsonObject design = ask({{QStringLiteral("query"), QStringLiteral("form")}}, &unread);
  forms::HeldEdits::Answer answer;
  answer.form = design;
  if (!unread.isEmpty()) {
    // Nothing is said about the edits held: they stay.
    qDebug().noquote() << QStringLiteral("Parameter form not read: %1").arg(logname::text(unread));
  } else if (!m_held.isEmpty()) {
    answer = m_held.tryOn(design, [&ask](const QJsonObject& values, QString* problem) {
      return ask({{QStringLiteral("query"), QStringLiteral("form")}, {QStringLiteral("values"), values}}, problem);
    });
  }
  m_heldAnswer = m_held.isEmpty() ? QJsonObject() : answer.form;
  m_form->setApplied(m_held.isEmpty() ? QJsonObject() : design);
  m_form->setPictureFolder(m_host.documentFolder());
  m_form->setForm(answer.form);
  updateHeldRow();
  return answer.problem;
}

// An edit of the form: run, or with Update on each change off held
// (mitcad#6708)
// and tried on the form. Both out of the control's own handling, as they
// give the form again; the edit is held now, so that a click on Apply
// Changes that ends it takes it along.
void ParametersDialog::formEdited(const QJsonObject& command) {
  const bool values = command.value(QStringLiteral("cmd")).toString() == QStringLiteral("configure");
  if (!m_updateAtOnce && values && m_host.readOnlyReason().isEmpty()) {
    m_held.hold(command);
    m_heldUntried = true;
    updateHeldRow();
    afterEventWhenIdle(m_host, this, [this] {
      if (m_heldUntried) { // else tried, or applied, meanwhile
        tryHeldEdits();
      }
    });
    return;
  }
  afterEventWhenIdle(m_host, this, [this, command, show = m_sight.onEdit()] {
    // A preset sets values of its own, in one update as it is: what is held
    // is asked about before, as before any command.
    if (settleHeldEdits() == HeldAnswer::Kept) {
      refreshForm(); // the drop-down back
      return;
    }
    runFormCommand(command, show);
  });
}

// The edits held shown on the form: what the rules move or refuse for them,
// or why the last one is no value.
void ParametersDialog::tryHeldEdits() {
  const QString problem = refreshForm();
  searchTabs(false); // the search's marks follow the values shown
  if (!problem.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Parameter form refused: %1").arg(logname::text(problem));
    m_form->showRefusal(problem);
  } else {
    m_form->showResult(m_heldAnswer);
  }
}

// An edit of the form: `configure` (or `apply_configuration` for a row),
// one undo step, with the values adjusted to allowed ones as its notice;
// refused as the Configuration bar refuses, while the design cannot change.
// True when the design has the values. `show`: from when the edit was made.
bool ParametersDialog::runFormCommand(const QJsonObject& command, const ShowDesign& show) {
  show();
  QString blocked = m_host.readOnlyReason();
  if (blocked.isEmpty() && !m_host.canChangeModel()) {
    blocked = m_host.changeBlockedReason();
  }
  if (!blocked.isEmpty()) {
    m_form->showRefusal(blocked);
    qDebug().noquote() << QStringLiteral("Parameter form refused: %1").arg(logname::text(blocked));
    refreshForm();
    return false;
  }
  QJsonObject result;
  if (m_host.runModelCommand(command, &result)) {
    setMessage(QString());
    const bool applied = !result.value(QStringLiteral("refused")).isObject();
    if (applied) {
      m_held.clear(); // with the design now, or nothing was held
    }
    refresh();
    m_form->showResult(result);
    return applied;
  }
  if (m_host.lastCancelled()) {
    refresh();
  } else {
    const QString problem = mitcad::modelMessage(m_host.lastError());
    qDebug().noquote() << QStringLiteral("Parameter form refused: %1").arg(logname::text(problem));
    refresh();
    m_form->showRefusal(problem);
  }
  return false;
}

// Several edits applied together (mitcad#6708).

// The bottom row's Form tab part: Update on each change, and while it is
// off the edits not applied and their buttons.
void ParametersDialog::updateHeldRow() {
  const bool form = m_tabs->currentWidget() == m_formPage;
  const bool holding = form && !m_updateAtOnce;
  m_updateAtOnceBox->setVisible(form);
  m_unapplied->setVisible(holding);
  m_revertChanges->setVisible(holding);
  m_applyChanges->setVisible(holding);
  const QStringList names = m_held.names();
  QStringList labels;
  for (const QString& name : names) {
    const forms::Field* field = m_form->form().field(name);
    labels << (field != nullptr ? field->shownLabel() : name);
  }
  static_cast<UnappliedNote*>(m_unapplied)
      ->setNote(labels.isEmpty() ? QString() : tr("Not applied: %1").arg(labels.join(QStringLiteral(", "))));
  // Also while a value is typed in: a click on the button ends it.
  const bool any = !names.isEmpty() || (!m_updateAtOnce && m_form->typing());
  const QString none = tr("No changes to apply");
  m_applyChanges->setEnabled(any);
  m_applyChanges->setToolTip(any ? tr("Apply all the changes and compute the design once, as one undo step") : none);
  m_revertChanges->setEnabled(any);
  m_revertChanges->setToolTip(any ? tr("Drop the changes: the form shows the design's values again") : none);
  const QString logged = names.isEmpty() ? QStringLiteral("none") : names.join(QStringLiteral(", "));
  if (logged != m_loggedHeldEdits) {
    m_loggedHeldEdits = logged;
    qDebug().noquote() << QStringLiteral("Parameter form edits held: %1").arg(logged);
  }
}

void ParametersDialog::setUpdateAtOnce(bool on) {
  if (on == m_updateAtOnce) {
    return;
  }
  if (on && settleHeldEdits() == HeldAnswer::Kept) {
    const QSignalBlocker blocker(m_updateAtOnceBox);
    m_updateAtOnceBox->setChecked(false);
    return;
  }
  m_updateAtOnce = on;
  m_form->setHolding(!on);
  QSettings().setValue(QLatin1String(kUpdateAtOnceSetting), on);
  qDebug().noquote() << QStringLiteral("Parameter form update at once: %1")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  updateHeldRow();
}

// Every edit held in one `configure`: one cascade, one computation, one
// undo step. A refusal keeps them held, its reason in the form's notice.
// `show` is the click's on Apply Changes, else taken now.
bool ParametersDialog::applyHeldEdits(ShowDesign show) {
  if (!show) {
    show = m_sight.onEdit();
  }
  m_form->commitTyped();
  const QString problem = refreshForm(); // the last edit tried, when it was not yet
  if (!problem.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Parameter form refused: %1").arg(logname::text(problem));
    m_form->showRefusal(problem);
    return false;
  }
  if (m_held.isEmpty()) {
    m_form->clearNotice();
    return true; // the design's own values
  }
  const QJsonObject command = m_held.command();
  m_form->noteSent(command);
  return runFormCommand(command, show);
}

void ParametersDialog::revertHeldEdits() {
  m_form->dropTyped();
  m_held.clear();
  refreshForm();
  searchTabs(false);
  m_form->clearNotice();
  qDebug().noquote() << QStringLiteral("Parameter form changes reverted");
}

ParametersDialog::HeldAnswer ParametersDialog::settleHeldEdits() {
  if (m_updateAtOnce) {
    return HeldAnswer::None;
  }
  if (m_askingHeld) {
    return HeldAnswer::Kept; // asked already, not answered yet
  }
  if (m_form->typing()) {
    m_form->commitTyped();
    tryHeldEdits();
  }
  if (m_held.isEmpty()) {
    return HeldAnswer::None;
  }
  const QScopedValueRollback<bool> asking(m_askingHeld, true);
  QMessageBox box(QMessageBox::Question, tr("Apply Changes"),
                  tr("Apply the changes to %n parameter(s)?", nullptr, m_held.count()), QMessageBox::NoButton, this);
  box.setObjectName(QStringLiteral("parametersHeldQuestion"));
  box.setInformativeText(tr("Discard drops the changes and keeps the design as it is."));
  QPushButton* apply = box.addButton(tr("&Apply"), QMessageBox::AcceptRole);
  QPushButton* discard = box.addButton(tr("&Discard"), QMessageBox::DestructiveRole);
  QPushButton* cancel = box.addButton(QMessageBox::Cancel);
  box.setDefaultButton(apply);
  box.setEscapeButton(cancel);
  prepareModal(&box);
  qDebug().noquote() << QStringLiteral("Parameter form question: apply %1").arg(m_held.names().join(QStringLiteral(", ")));
  execDialog(&box);
  if (box.clickedButton() == discard) {
    qDebug().noquote() << QStringLiteral("Parameter form question answered: discard");
    revertHeldEdits();
    return HeldAnswer::Discarded;
  }
  if (box.clickedButton() == apply) {
    qDebug().noquote() << QStringLiteral("Parameter form question answered: apply");
    // What refuses them is said on the form, which stays with them.
    return applyHeldEdits() ? HeldAnswer::Applied : HeldAnswer::Kept;
  }
  qDebug().noquote() << QStringLiteral("Parameter form question answered: cancel");
  return HeldAnswer::Kept;
}

// OK, Esc and the window's close alike (QDialog's accept, reject and
// closeEvent all end here).
void ParametersDialog::done(int result) {
  if (settleHeldEdits() == HeldAnswer::Kept) {
    return;
  }
  const QPointer<ParametersDialog> guard = this;
  QDialog::done(result);
  if (guard) {
    m_keepVisible->setChecked(false);
  }
}

// Form Properties… of a user parameter (mitcad#2691): its entry of the
// `parameters` query as the model has it now.
void ParametersDialog::openFormProperties(const QString& name) {
  QJsonObject parameter;
  QJsonArray groups;
  try {
    for (const QJsonValue& value : m_host.model().queryArray(QStringLiteral("parameters"))) {
      if (value.toObject().value(QStringLiteral("name")).toString() == name) {
        parameter = value.toObject();
      }
    }
    groups = m_host.model()
                 .queryObject({{QStringLiteral("query"), QStringLiteral("parameter_groups")}})
                 .value(QStringLiteral("groups"))
                 .toArray();
  } catch (const std::exception& e) {
    setMessage(mitcad::modelMessage(e.what()));
    return;
  }
  if (parameter.isEmpty() || parameter.value(QStringLiteral("kind")).toString() != QStringLiteral("user")) {
    return;
  }
  // What As its group gives (the dialog names it).
  parameter.insert(QStringLiteral("group_published"),
                   groupPublishes(groups, parameter.value(QStringLiteral("group")).toString()));
  FormPropertiesDialog dialog(FormPropertiesDialog::Kind::Parameter, parameter, this);
  if (execDialog(&dialog) == QDialog::Accepted) {
    runFormPropertiesCommands(name, dialog.commands());
  }
}

// Form Properties… of a parameter group: its entry of the
// `parameter_groups` query, with its own parameters in their form order
// (the group's `order`, then the others as they were made) and its
// subgroups' own names in their order.
void ParametersDialog::openGroupFormProperties(const QString& group) {
  QJsonObject entry;
  QStringList made; // its own parameters as they were made
  QJsonObject labels; // their labels, where they have one
  QJsonArray groups;
  try {
    groups = m_host.model()
                 .queryObject({{QStringLiteral("query"), QStringLiteral("parameter_groups")}})
                 .value(QStringLiteral("groups"))
                 .toArray();
    for (const QJsonValue& value : std::as_const(groups)) {
      if (value.toObject().value(QStringLiteral("path")).toString() == group) {
        entry = value.toObject();
      }
    }
    for (const QJsonValue& value : m_host.model().queryArray(QStringLiteral("parameters"))) {
      const QJsonObject parameter = value.toObject();
      if (parameter.value(QStringLiteral("kind")).toString() == QStringLiteral("user") &&
          parameter.value(QStringLiteral("group")).toString() == group) {
        const QString name = parameter.value(QStringLiteral("name")).toString();
        made << name;
        const QString label = parameter.value(QStringLiteral("label")).toString();
        labels.insert(name, label.isEmpty() ? QString(name).replace(QLatin1Char('_'), QLatin1Char(' ')) : label);
      }
    }
  } catch (const std::exception& e) {
    setMessage(mitcad::modelMessage(e.what()));
    return;
  }
  if (entry.isEmpty()) {
    entry.insert(QStringLiteral("path"), group);
  }
  QStringList ordered;
  for (const QJsonValue& value : entry.value(QStringLiteral("order")).toArray()) {
    if (made.contains(value.toString()) && !ordered.contains(value.toString())) {
      ordered << value.toString();
    }
  }
  for (const QString& name : std::as_const(made)) {
    if (!ordered.contains(name)) {
      ordered << name;
    }
  }
  QStringList subgroups;
  for (const QString& path : std::as_const(m_groupPaths)) {
    if (parentGroup(path) == group) {
      subgroups << groupLeaf(path);
    }
  }
  entry.insert(QStringLiteral("parameters"), QJsonArray::fromStringList(ordered));
  entry.insert(QStringLiteral("parameter_labels"), labels);
  entry.insert(QStringLiteral("subgroups"), QJsonArray::fromStringList(subgroups));
  // What As its parent group gives (the dialog names it).
  entry.insert(QStringLiteral("parent_published"), groupPublishes(groups, parentGroup(group)));
  FormPropertiesDialog dialog(FormPropertiesDialog::Kind::Group, entry, this);
  if (execDialog(&dialog) == QDialog::Accepted) {
    runFormPropertiesCommands(group, dialog.commands());
  }
}

// The commands of Form Properties…: one undo step, through the parameter
// table's path while a sketch or a panel is open; the refusal in the
// window's message line.
void ParametersDialog::runFormPropertiesCommands(const QString& subject, const QJsonArray& commands) {
  if (commands.isEmpty()) {
    return;
  }
  const bool done = commands.size() == 1
                        ? designInSight().runParameterCommand(commands.first().toObject())
                        : designInSight().runModelCommands(commands, tr("Edit Parameter Group %1").arg(subject));
  if (done) {
    setMessage(QString());
    qDebug().noquote() << QStringLiteral("Form properties of %1 set").arg(subject);
  } else if (!m_host.lastCancelled()) {
    const QString problem = mitcad::modelMessage(m_host.lastError());
    setMessage(refusalLine(subject, problem));
    qDebug().noquote() << QStringLiteral("Form properties of %1 refused: %2").arg(subject, logname::text(problem));
  }
  refresh();
}

// A field's or a section's context menu on the Form tab: its Form
// Properties….
void ParametersDialog::showFormMenu(const QString& name, const QString& group, const QPoint& global) {
  std::function<void()> chosen;
  QMenu menu(this);
  QAction* action = menu.addAction(tr("Form Properties…"));
  connect(action, &QAction::triggered, this, [&chosen, this, name, group] {
    chosen = [this, name, group] {
      if (!name.isEmpty()) {
        openFormProperties(name);
      } else {
        openGroupFormProperties(group);
      }
    };
  });
  qDebug().noquote() << QStringLiteral("Context menu: %1").arg(tr("Form Properties…"));
  execMenu(&menu, global);
  // It changes the design the edits held are for (mitcad#6708).
  if (chosen && settleHeldEdits() != HeldAnswer::Kept) {
    chosen();
  }
}

// Grouping by model location or by parameter name (mitcad#3255).

// The choice of the design shown: read when another design is shown (or
// the first time), and kept under the design's file once it has one.
void ParametersDialog::followDesign() {
  const QString design = m_host.designId();
  const QString file = m_host.designFile();
  if (!m_groupingRead || design != m_groupingDesign) {
    m_groupingRead = true;
    m_groupingDesign = design;
    m_groupingFile = file;
    m_grouping = ParameterGroupingChoice::load(file, design);
    updateGroupingControls();
    qDebug().noquote() << QStringLiteral("Parameters grouping of the design: %1").arg(m_grouping.text());
    return;
  }
  if (file != m_groupingFile) {
    // Saved under a file now (or another one): the choice goes with it.
    m_groupingFile = file;
    m_grouping.save(file, design);
  }
}

void ParametersDialog::chooseGrouping(const ParameterGroupingChoice& choice, const QString& by) {
  if (choice == m_grouping) {
    updateGroupingControls();
    return;
  }
  m_grouping = choice;
  m_groupingFile = m_host.designFile();
  m_grouping.save(m_groupingFile, m_host.designId());
  qDebug().noquote() << QStringLiteral("Parameters grouping: %1 (from %2)").arg(choice.text(), by);
  updateGroupingControls();
  refresh();
}

void ParametersDialog::updateGroupingControls() {
  const bool grouped = m_grouping.grouping != ParameterGrouping::None;
  {
    const QSignalBlocker byBlocker(m_groupBy);
    const QSignalBlocker scopeBlocker(m_groupScope);
    m_groupBy->setCurrentIndex(m_grouping.grouping == ParameterGrouping::Location ? 1
                               : m_grouping.grouping == ParameterGrouping::Name   ? 2
                                                                                  : 0);
    m_groupScope->setCurrentIndex(m_grouping.scope == ParameterGroupScope::All ? 1 : 0);
  }
  m_groupScope->setEnabled(grouped);
  m_groupScope->setToolTip(grouped ? tr("User parameters groups User Parameters alone; All parameters groups both tabs")
                                   : tr("Choose a grouping to group the user parameters or all parameters"));
  // The user's own groups are made and shown without grouping.
  m_newGroup->setEnabled(!grouped);
  m_newGroup->setToolTip(grouped ? tr("Choose Standard view to make and see groups of user parameters")
                                 : tr("Make a group of user parameters, inside the selected group if there is one"));
}

// The grouped rows in `section`: the parameters of the scope in the
// table's order (`order` of `parameters`), under their places or with
// their uses under them. Returns the first row of `current`, if any.
QTreeWidgetItem* ParametersDialog::addGroupedRows(QTreeWidgetItem* section, const QJsonArray& parameters,
                                                  const std::vector<int>& order, bool models,
                                                  const QHash<QString, QVector<ParameterReference>>& locations,
                                                  const QString& current, QStringList& logged) {
  QStringList names;
  QHash<QString, QJsonObject> byName;
  for (const int index : order) {
    const QJsonObject parameter = parameters.at(index).toObject();
    if (onUserTab(parameter) == models) {
      continue;
    }
    const QString name = parameter.value(QStringLiteral("name")).toString();
    names << name;
    byName.insert(name, parameter);
  }
  QTreeWidgetItem* selected = nullptr;
  const auto addParameter = [&](QTreeWidgetItem* parent, const QString& name) {
    QTreeWidgetItem* row = addRow(parent, byName.value(name));
    if (selected == nullptr && !current.isEmpty() && name == current) {
      selected = row;
    }
    return row;
  };
  // The headings' labels and the uses' in the sort's direction (by label
  // ascending in the creation order).
  const Qt::SortOrder labels = m_sortColumn < 0 ? Qt::AscendingOrder : m_sortOrder;
  const QSet<QString> collapsed = collapsedHeadings().value(m_host.designId());
  if (m_grouping.grouping == ParameterGrouping::Location) {
    for (const ParameterHeading& heading : locationHeadings(names, locations, labels)) {
      QTreeWidgetItem* row = addHeadingRow(section, heading.kind, heading.key, heading.label, heading.path, QString());
      for (const QString& name : heading.parameters) {
        addParameter(row, name);
      }
      row->setExpanded(!collapsed.contains(heading.key));
      logged << QStringLiteral("[%1] %2").arg(heading.label, heading.parameters.join(QStringLiteral(", ")));
    }
  } else {
    for (const ParameterHeading& heading : nameHeadings(names, locations, labels)) {
      QTreeWidgetItem* row = addParameter(section, heading.label);
      QStringList uses;
      for (const ParameterHeading::Use& use : heading.uses) {
        addHeadingRow(row, use.kind, use.key, use.label, use.path, use.detail);
        uses << use.label;
      }
      if (heading.uses.isEmpty()) {
        // Unused: said in its only row, which leads nowhere.
        QTreeWidgetItem* none = addHeadingRow(row, ParameterHeading::Kind::NotUsed,
                                              QStringLiteral("no uses ") + heading.label, noUsesLabel(), ModelPath(),
                                              QString());
        none->setForeground(kName, m_table->palette().color(QPalette::Disabled, QPalette::Text));
        none->setToolTip(kName, tr("Nothing in the design uses %1").arg(heading.label));
        uses << QStringLiteral("no uses");
      }
      row->setExpanded(!collapsed.contains(heading.key));
      logged << QStringLiteral("%1: %2").arg(heading.label, uses.join(QStringLiteral(" | ")));
    }
  }
  return selected;
}

// A heading's row (by model location) or a use's row (under a parameter by
// name): its label across the row, no cell to edit, the icon of its kind
// (a path's first place's), and in its tooltip what it is and, for a model
// path, the uses' words and the right-click's offer.
QTreeWidgetItem* ParametersDialog::addHeadingRow(QTreeWidgetItem* parent, ParameterHeading::Kind kind,
                                                 const QString& key, const QString& label, const ModelPath& path,
                                                 const QString& detail) {
  auto* row = new QTreeWidgetItem(parent, {label});
  row->setData(kName, kHeadingRole, key);
  row->setData(kName, NativeControlIdentifierRole, QStringLiteral("parameters.heading.%1").arg(key));
  row->setFlags((row->flags() | Qt::ItemIsEnabled | Qt::ItemIsSelectable) &
                ~(Qt::ItemIsEditable | Qt::ItemIsDragEnabled | Qt::ItemIsDropEnabled | Qt::ItemIsUserCheckable));
  row->setFirstColumnSpanned(true);
  QString icon;
  QStringList tip;
  switch (kind) {
  case ParameterHeading::Kind::Path:
    if (!path.isEmpty()) {
      switch (path.first().kind) {
      case ModelPlace::Kind::Sketch:
        icon = QStringLiteral("sketch");
        break;
      case ModelPlace::Kind::Body:
        icon = QStringLiteral("body");
        break;
      case ModelPlace::Kind::Component:
        icon = QStringLiteral("component");
        break;
      case ModelPlace::Kind::Feature:
        icon = QStringLiteral("feature");
        break;
      }
    }
    tip << label;
    if (!detail.isEmpty()) {
      tip << detail;
    }
    tip << tr("Right-click a name to find it in the browser or the timeline");
    m_paths.insert(key, path);
    break;
  case ParameterHeading::Kind::Formula:
    icon = QStringLiteral("parameters");
    tip << tr("Used in another parameter's formula");
    break;
  case ParameterHeading::Kind::Other:
    icon = QStringLiteral("link");
    tip << tr("Used outside the model's sketches and features");
    break;
  case ParameterHeading::Kind::NotUsed:
  case ParameterHeading::Kind::Parameter:
    tip << tr("Nothing in the design uses these parameters");
    break;
  }
  if (!icon.isEmpty()) {
    row->setIcon(kName, themeIcon(icon));
  }
  row->setToolTip(kName, tip.join(QLatin1Char('\n')));
  return row;
}

// Find in Browser and Find in Timeline on a heading's or a use's row: the
// name under the pointer's, else each name's (ParameterPathMenu.hpp); none
// for a row without a model place, or a name without a destination.
bool ParametersDialog::showPathMenu(QTreeWidgetItem* item, const QPoint& at) {
  const ModelPath path = m_paths.value(item->data(kName, kHeadingRole).toString());
  m_table->setCurrentItem(item);
  const int on = static_cast<ParameterTable*>(m_table)->spanAt(item, at, modelPathSpans(path));
  std::function<void()> chosen; // run once the menu is closed
  QList<PathMenuName> offers;
  for (int i = 0; i < path.size(); ++i) {
    if (on >= 0 && i != on) {
      continue;
    }
    const ModelPlace place = path.at(i);
    PathMenuName offer;
    offer.name = place.name;
    if (m_navigation.inBrowser && m_navigation.findInBrowser && m_navigation.inBrowser(place)) {
      offer.browser = [&chosen, this, place] { chosen = [this, place] { m_navigation.findInBrowser(place); }; };
    }
    if (m_navigation.inTimeline && m_navigation.findInTimeline && m_navigation.inTimeline(place)) {
      offer.timeline = [&chosen, this, place] { chosen = [this, place] { m_navigation.findInTimeline(place); }; };
    }
    if (offer.browser || offer.timeline) {
      offers.append(offer);
    }
  }
  const QString where = on >= 0 ? path.at(on).name : item->text(kName);
  if (offers.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Context menu on %1: none").arg(where);
    return false;
  }
  QMenu menu(this);
  const PathMenuIcons icons{themeIcon(QStringLiteral("browser")), themeIcon(QStringLiteral("timeline"))};
  const QStringList entries =
      on >= 0 ? addPathNameEntries(menu, offers.constFirst(), icons) : addPathMenuEntries(menu, offers, icons);
  qDebug().noquote() << QStringLiteral("Context menu on %1: %2").arg(where, entries.join(QStringLiteral(", ")));
  execMenu(&menu, m_table->viewport()->mapToGlobal(at));
  if (chosen) {
    designInSight(); // the Browser and the Timeline that show it
    chosen();
  }
  return true;
}

// The two parameter tabs (mitcad#4492, GitHub mitcad/Mitcad#1572).

namespace {

// The parameter tab a section of the table is on: Published, User
// Parameters and its grouped rows on User Parameters, the model's on Model
// Parameters.
bool modelSection(const QString& section) {
  return section == QStringLiteral("models") || section == groupedModels();
}

} // namespace

bool ParametersDialog::onPage(const QTreeWidgetItem* item) const {
  return modelSection(sectionOf(item)) == (m_page == ParameterPage::Model);
}

void ParametersDialog::showParameterPage(QWidget* page) {
  const ParameterPage wanted = page == m_modelPage ? ParameterPage::Model : ParameterPage::User;
  // The table's pane moves to the tab shown.
  if (m_tablePane->parentWidget() != page) {
    if (QWidget* before = m_tablePane->parentWidget(); before != nullptr && before->layout() != nullptr) {
      before->layout()->removeWidget(m_tablePane);
    }
    page->layout()->addWidget(m_tablePane);
    m_tablePane->show();
  }
  // Adding a user parameter and a group are User Parameters' (the
  // window's bottom row follows the tab shown, tabShown).
  m_addParameter->setVisible(wanted == ParameterPage::User);
  m_newGroup->setVisible(wanted == ParameterPage::User);
  m_page = wanted;
  // The selected rows of the other tab are no longer selected: Edit
  // Formula… and the keys act on the tab shown. The empty row keeps what
  // is typed in it for when User Parameters shows again (no parameter is
  // made of it by leaving it so).
  const bool building = std::exchange(m_building, true);
  const QList<QTreeWidgetItem*> selected = m_table->selectedItems();
  for (QTreeWidgetItem* item : selected) {
    if (!onPage(item)) {
      item->setSelected(false);
    }
  }
  if (QTreeWidgetItem* current = m_table->currentItem(); current != nullptr && !onPage(current)) {
    m_table->setCurrentItem(nullptr, 0, QItemSelectionModel::NoUpdate);
  }
  m_building = building;
  applyFilter();
  updateButtons();
}

QString ParametersDialog::pageId(const QWidget* page) {
  return page != nullptr ? page->property("parametersPageId").toString() : QString();
}

// The tabs' titles: Alt+U, Alt+M, Alt+F and Alt+T on Windows and Linux
// (mitcad#4492; Edit Formula… is Alt+E, the Tables tab's Remove Column
// Alt+C).
QString ParametersDialog::tabLabel(const QWidget* page) const {
  if (page == m_userPage) {
    return tr("&User Parameters");
  }
  if (page == m_modelPage) {
    return tr("&Model Parameters");
  }
  if (page == m_formPage) {
    return tr("&Form");
  }
  return tr("&Tables");
}

void ParametersDialog::saveTabOrder() {
  QStringList ids;
  QStringList titles;
  for (int i = 0; i < m_tabs->count(); ++i) {
    ids << pageId(m_tabs->widget(i));
    titles << m_tabs->tabText(i).remove(QLatin1Char('&'));
  }
  QSettings().setValue(QLatin1String(kTabOrderSetting), ids.join(QLatin1Char(' ')));
  qDebug().noquote() << QStringLiteral("Parameters tab order: %1").arg(titles.join(QStringLiteral(", ")));
  m_logged.clear();
  QTimer::singleShot(0, this, &ParametersDialog::logLayout);
}

void ParametersDialog::tabShown(int index) {
  QWidget* shown = m_tabs->widget(index);
  if (m_shownTab == m_formPage && shown != m_formPage && !m_updateAtOnce &&
      (!m_held.isEmpty() || m_form->typing())) {
    // Edits held (mitcad#6708): the Form tab stays until they are asked
    // about, out of the tab bar's own handling of the click.
    {
      const QSignalBlocker blocker(m_tabs);
      m_tabs->setCurrentWidget(m_formPage);
    }
    QTimer::singleShot(0, this, [this, shown] {
      if (settleHeldEdits() != HeldAnswer::Kept) {
        m_tabs->setCurrentWidget(shown);
      }
    });
    return;
  }
  m_shownTab = shown;
  qDebug().noquote() << QStringLiteral("Parameters tab shown: %1").arg(m_tabs->tabText(index).remove(QLatin1Char('&')));
  const bool parameters = shown == m_userPage || shown == m_modelPage;
  if (parameters) {
    showParameterPage(shown);
  } else if (shown == m_formPage) {
    refreshForm(); // the form as it is now (mitcad#2691)
    m_loggedFormBar.reset(); // its scroll bar told again (mitcad#6527)
  }
  // The keys go to the tab's table or grid, unless the search opened the
  // tab: the keyboard stays in Search (mitcad#4492), or the arrow keys
  // moved through the focused tab row: it keeps the keyboard for the
  // next arrow (mitcad#4658).
  if (!m_searching && !m_tabs->tabBar()->hasFocus()) {
    if (shown == m_tablesPage) {
      m_tablesPage->takeFocus();
    } else if (parameters) {
      m_table->setFocus();
    }
  }
  // The bottom row offers only the shown tab's actions (mitcad#2202): the
  // CSV operations and Edit Formula… on both parameter tabs.
  for (QPushButton* button : {m_import, m_export, m_formula}) {
    button->setVisible(parameters);
  }
  updateHeldRow(); // the Form tab's Update on each change (mitcad#6708)
  qDebug().noquote() << QStringLiteral("Parameters bottom row: %1")
                            .arg(parameters               ? QStringLiteral("Import, Export, Edit Formula, OK")
                                 : shown != m_formPage    ? QStringLiteral("OK")
                                 : m_updateAtOnce         ? QStringLiteral("Update on each change, OK")
                                                          : QStringLiteral("Update on each change, Revert Changes, Apply Changes, OK"));
  m_logged.clear();
  QTimer::singleShot(0, this, &ParametersDialog::logLayout);
}

// Search across the tabs (mitcad#4492): each tab's matches, the tabs with
// one marked in the search's colour, and with `open` the tab to show (the
// current one when it matches, else the first matching one) and its first
// hit in view.
void ParametersDialog::searchTabs(bool open) {
  const QString query = m_filter->text().trimmed();
  QHash<const QWidget*, bool> hits;
  if (!query.isEmpty()) {
    // The parameter tabs: the rows the filter leaves (with Only limited).
    bool user = false;
    bool model = false;
    for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
      if ((*it)->data(kName, kNameRole).toString().isEmpty() || (*it)->isHidden()) {
        continue;
      }
      (modelSection(sectionOf(*it)) ? model : user) = true;
    }
    hits.insert(m_userPage, user);
    hits.insert(m_modelPage, model);
    hits.insert(m_formPage, !parameters_search::formHits(m_form->form(), query).isEmpty());
    hits.insert(m_tablesPage, !parameters_search::tableHits(m_tablesPage->tables(), query).isEmpty());
  }
  QVector<bool> matching;
  QStringList marked;
  const QColor color = themeColor(ColorRole::SearchMatch);
  for (int i = 0; i < m_tabs->count(); ++i) {
    const bool hit = hits.value(m_tabs->widget(i), false);
    matching << hit;
    // An invalid colour gives the tab its usual text colour back.
    m_tabs->tabBar()->setTabTextColor(i, hit ? color : QColor());
    if (hit) {
      marked << m_tabs->tabText(i).remove(QLatin1Char('&'));
    }
  }
  const int current = m_tabs->currentIndex();
  // Edits held keep the Form tab (mitcad#6708): a letter typed in Search
  // asks nothing; the other tabs' matches are marked.
  const bool stays = m_tabs->currentWidget() == m_formPage && !m_held.isEmpty();
  const int target = stays ? current : parameters_search::tabToOpen(matching, current);
  if (open && target >= 0 && target != current) {
    const bool typing = m_filter->hasFocus();
    m_searching = true;
    m_tabs->setCurrentIndex(target);
    m_searching = false;
    if (typing) {
      m_filter->setFocus();
    }
  }
  QString logged;
  if (query.isEmpty()) {
    logged = m_loggedSearch.isEmpty() ? QString() : QStringLiteral("Parameters search cleared");
  } else {
    logged = QStringLiteral("Parameters search \"%1\": %2; showing %3")
                 .arg(query, marked.isEmpty() ? QStringLiteral("no matches") : marked.join(QStringLiteral(", ")),
                      m_tabs->tabText(m_tabs->currentIndex()).remove(QLatin1Char('&')));
  }
  if (!logged.isEmpty() && logged != m_loggedSearch) {
    m_loggedSearch = query.isEmpty() ? QString() : logged;
    qDebug().noquote() << logged;
  }
  if (open && target >= 0) {
    revealHit(m_tabs->widget(target));
  }
}

// The first hit of the search on `page` brought into view; the selection
// and the keyboard stay as they are.
void ParametersDialog::revealHit(QWidget* page) {
  const QString query = m_filter->text().trimmed();
  QString shown;
  if (page == m_userPage || page == m_modelPage) {
    for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
      const QString name = (*it)->data(kName, kNameRole).toString();
      if (!name.isEmpty() && !(*it)->isHidden() && onPage(*it)) {
        m_table->scrollToItem(*it);
        shown = name;
        break;
      }
    }
  } else if (page == m_formPage) {
    const QVector<parameters_search::FormHit> found = parameters_search::formHits(m_form->form(), query);
    if (!found.isEmpty()) {
      const parameters_search::FormHit& hit = found.first();
      QWidget* place = hit.field.isEmpty() ? nullptr : m_form->fieldRow(hit.field);
      if (place == nullptr || !place->isVisible()) {
        place = m_form->section(hit.section); // a field in a closed section: the section's heading
      }
      if (place != nullptr) {
        m_formPage->ensureWidgetVisible(place);
      }
      shown = QStringLiteral("%1 %2").arg(hit.field.isEmpty() ? hit.section : hit.field, hit.what);
    }
  } else if (page == m_tablesPage) {
    const QVector<parameters_search::TableHit> found = parameters_search::tableHits(m_tablesPage->tables(), query);
    if (!found.isEmpty()) {
      const parameters_search::TableHit& hit = found.first();
      m_tablesPage->reveal(hit.table, hit.row, hit.column);
      shown = hit.row >= 0 ? QStringLiteral("%1 %2 %3,%4").arg(hit.table, hit.what).arg(hit.row + 1).arg(hit.column + 1)
              : hit.column >= 0 ? QStringLiteral("%1 %2 %3").arg(hit.table, hit.what).arg(hit.column + 1)
                                : QStringLiteral("%1 %2").arg(hit.table, hit.what);
    }
  }
  if (!shown.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Parameters search reveals on %1: %2")
                              .arg(tabLabel(page).remove(QLatin1Char('&')), shown);
  }
}

void ParametersDialog::showEvent(QShowEvent* event) {
  const bool onScreen = !testAttribute(Qt::WA_DontShowOnScreen);
  // Opened again (mitcad#6043): where any Parameters window was last
  // closed, this one or another design's; a moved place also tells Qt's
  // dialog not to center it over its design's window again. The widths
  // dragged there too, unless the user dragged some in this window.
  // Beside one kept visible (mitcad#8100) it keeps the place it had, which is
  // not the last used one: that may be the kept window's.
  QList<QRect> kept;
  if (onScreen && !event->spontaneous()) {
    for (const QWidget* window : QApplication::topLevelWidgets()) {
      if (window != this && window->isVisible() && designWindowKept(window)) {
        kept << window->frameGeometry();
      }
    }
  }
  const bool returning = m_placed && !kept.isEmpty() && testAttribute(Qt::WA_Moved);
  if (onScreen && m_placed && !event->spontaneous()) {
    const QByteArray saved = QSettings().value(QLatin1String(kGeometrySetting)).toByteArray();
    if (!saved.isEmpty() && !returning) {
      m_placeKept = restoreGeometry(saved) || m_placeKept;
    }
    if (!m_columnsByUser) {
      readColumnWidths();
    }
  }
  if (!kept.isEmpty()) {
    placeBesideKept(kept, returning);
  }
  QDialog::showEvent(event);
  if (m_tabs->currentWidget() != nullptr) {
    qDebug().noquote() << QStringLiteral("Parameters opened on the %1 tab")
                              .arg(tabLabel(m_tabs->currentWidget()).remove(QLatin1Char('&')));
  }
  // Update on each change as last chosen, in another design's window too
  // (mitcad#6708); not while edits are held here.
  if (!event->spontaneous() && m_held.isEmpty()) {
    m_updateAtOnceBox->setChecked(QSettings().value(QLatin1String(kUpdateAtOnceSetting), true).toBool());
  }
  // The places again on each opening, also when they are as they were.
  m_logged.clear();
  QTimer::singleShot(0, this, &ParametersDialog::logLayout);
  if (!onScreen) {
    return;
  }
  m_placed = true;
  // On a connected screen and within it at every opening, and while it is
  // shown, with its real frame (known once the window is on the screen):
  // a place kept on a screen no longer connected lands on one.
  QTimer::singleShot(0, this, [this] {
    capWindowToScreen(this);
    keepWindowOnScreen(this);
    const QRect frame = frameGeometry();
    bool whole = false;
    for (const QScreen* screen : QGuiApplication::screens()) {
      whole = whole || screen->availableGeometry().contains(frame);
    }
    qDebug().noquote() << QStringLiteral("Parameters window opened at %1 (%2), %3 on a screen; %4")
                              .arg(placeText(),
                                   m_placeKept ? QStringLiteral("kept") : QStringLiteral("default size"),
                                   whole ? QStringLiteral("wholly") : QStringLiteral("not wholly"),
                                   draggedWidthsText());
  });
}

void ParametersDialog::placeBesideKept(const QList<QRect>& kept, bool returning) {
  const QScreen* on = QGuiApplication::screenAt(kept.constFirst().center());
  if (on == nullptr) {
    on = screen();
  }
  // Its frame is not known before it is on the screen: a title bar's height
  // is allowed for.
  const int titleBar = style()->pixelMetric(QStyle::PM_TitleBarHeight, nullptr, this);
  const int step = titleBar + 8;
  const QRect wanted(pos(), size() + QSize(0, titleBar));
  if (returning && titleBarsClear(wanted.topLeft(), kept, step)) {
    return;
  }
  const QPoint place = placeBeside(wanted, kept, on->availableGeometry(), step);
  if (place == wanted.topLeft()) {
    return;
  }
  move(place);
  qDebug().noquote() << QStringLiteral("Parameters window placed beside a kept one at %1,%2").arg(place.x()).arg(place.y());
}

void ParametersDialog::hideEvent(QHideEvent* event) {
  saveWindowPlace();
  QDialog::hideEvent(event);
}

void ParametersDialog::saveWindowPlace() {
  if (keepWindowPlace()) {
    qDebug().noquote() << QStringLiteral("Parameters window closed at %1; %2").arg(placeText(), draggedWidthsText());
  }
}

bool ParametersDialog::keepWindowPlace() {
  // A window presented natively is never on the screen itself.
  if (!m_placed || testAttribute(Qt::WA_DontShowOnScreen)) {
    return false;
  }
  QSettings settings;
  settings.setValue(QLatin1String(kGeometrySetting), saveGeometry());
  QStringList widths;
  for (std::size_t column = 0; column < m_keptWidths.size(); ++column) {
    if (m_keptWidths[column] > 0) {
      widths << QStringLiteral("%1=%2").arg(columnLogName(static_cast<int>(column))).arg(m_keptWidths[column]);
    }
  }
  // None dragged here: those another window saved stay.
  if (!widths.isEmpty()) {
    settings.setValue(QLatin1String(kColumnWidthsSetting), widths.join(QLatin1Char(' ')));
  }
  return true;
}

void ParametersDialog::readColumnWidths() {
  m_keptWidths.assign(static_cast<std::size_t>(parameter_columns::Count), 0);
  const QStringList saved = QSettings()
                                .value(QLatin1String(kColumnWidthsSetting))
                                .toString()
                                .split(QLatin1Char(' '), Qt::SkipEmptyParts);
  for (const QString& entry : saved) {
    const QStringList parts = entry.split(QLatin1Char('='));
    bool number = false;
    const int width = parts.size() == 2 ? parts.at(1).toInt(&number) : 0;
    if (!number || width <= 0) {
      continue;
    }
    // Comment takes the free width and the delete buttons' column is an
    // icon's: neither is dragged.
    for (int column = kName; column <= kSlider; ++column) {
      if (column != kComment && columnLogName(column) == parts.at(0)) {
        m_keptWidths[static_cast<std::size_t>(column)] = std::min(width, 4000);
      }
    }
  }
}

QString ParametersDialog::placeText() const {
  const QPoint place = pos();
  return QStringLiteral("%1,%2 size %3x%4").arg(place.x()).arg(place.y()).arg(width()).arg(height());
}

QString ParametersDialog::draggedWidthsText() const {
  QStringList widths;
  for (std::size_t column = 0; column < m_keptWidths.size(); ++column) {
    if (m_keptWidths[column] > 0) {
      const int shown = m_table->header()->sectionSize(static_cast<int>(column));
      widths << QStringLiteral("%1 %2").arg(columnLogName(static_cast<int>(column))).arg(shown);
    }
  }
  return QStringLiteral("dragged column widths: %1")
      .arg(widths.isEmpty() ? QStringLiteral("none") : widths.join(QStringLiteral(", ")));
}

} // namespace mitcad

namespace mitcad {

QLineEdit* ParametersDialog::rowInsertTarget() const {
  // The design's window, this window's parent: the widget that has its
  // keyboard, also while this window has the application's (a field keeps
  // its caret and selection then). A document's window inside a document
  // frame is no window of its own, and the frame's other designs are
  // hidden (mitcad#1172): a field of theirs is not shown.
  const QWidget* home = parentWidget();
  if (home == nullptr) {
    return nullptr;
  }
  auto* edit = qobject_cast<QLineEdit*>(home->focusWidget());
  const ParameterField* field = ParameterField::of(edit);
  if (field == nullptr || !field->options().rowInsert || !edit->isVisible() || !edit->isEnabled() ||
      edit->isReadOnly()) {
    return nullptr;
  }
  return edit;
}

void ParametersDialog::rowClicked(QTreeWidgetItem* item, int column) {
  if (item == nullptr) {
    return;
  }
  // A parameter's row: not a section's, a group's, a grouped view's
  // heading or the new row, nor its controls (the ★, Strict, the slider,
  // the delete button), nor a click that extends the selection.
  const QString name = item->data(kName, kNameRole).toString();
  const Qt::KeyboardModifiers held = QApplication::keyboardModifiers();
  if (name.isEmpty() || item->data(kName, kNewRowRole).toBool() ||
      !item->data(kName, kHeadingRole).toString().isEmpty() || column == kFavorite || column == kStrict ||
      column == kSlider || column == kDelete || held.testFlag(Qt::ControlModifier) ||
      held.testFlag(Qt::ShiftModifier) || held.testFlag(Qt::MetaModifier)) {
    return;
  }
  // The release that ends a double-click, where it counts as a click too.
  if (m_lastDoubleClick >= 0 &&
      QDateTime::currentMSecsSinceEpoch() - m_lastDoubleClick < QApplication::doubleClickInterval()) {
    return;
  }
  QLineEdit* target = rowInsertTarget();
  if (target == nullptr) {
    return; // only selected, as before
  }
  m_rowInsertName = name;
  m_rowInsertField = target;
  qDebug().noquote() << QStringLiteral("Parameter row %1 clicked for %2")
                            .arg(name, ParameterField::of(target)->options().label);
  m_rowInsert->start(QApplication::doubleClickInterval());
}

void ParametersDialog::insertClickedRow() {
  const QString name = std::exchange(m_rowInsertName, QString());
  const QPointer<QLineEdit> clicked = std::exchange(m_rowInsertField, QPointer<QLineEdit>());
  if (name.isEmpty()) {
    return;
  }
  // The field the click was for, still the one with the keyboard: not one
  // closed meanwhile, nor another one (another tool, another design).
  QLineEdit* target = rowInsertTarget();
  if (clicked.isNull() || target != clicked.data()) {
    qDebug().noquote() << QStringLiteral("Parameter row %1 not inserted: the value field closed").arg(name);
    return;
  }
  const QString problem = ParameterField::of(target)->insertFromParameterRow(name);
  if (!problem.isEmpty()) {
    // The field left as it was; why, under the table.
    m_rowInsertMessage = problem;
    setMessage(problem);
    return;
  }
  if (!m_rowInsertMessage.isEmpty() && m_message->text() == m_rowInsertMessage) {
    setMessage(QString());
  }
  m_rowInsertMessage.clear();
  // The AppKit frontend's editor that stands in for the field.
  focusNativeInlineEditor(target);
}

} // namespace mitcad
