// SPDX-License-Identifier: MIT
#include "ShortcutDialog.hpp"

#include <algorithm>
#include <utility>

#include <QAction>
#include <QApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QDebug>
#include <QDialogButtonBox>
#include <QEvent>
#include <QFontMetrics>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QKeyEvent>
#include <QKeySequenceEdit>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPainter>
#include <QPixmap>
#include <QPointer>
#include <QPushButton>
#include <QScopedValueRollback>
#include <QSet>
#include <QSettings>
#include <QSignalBlocker>
#include <QStyle>
#ifdef Q_OS_MACOS
#include <QStyleHints>
#endif
#include <QStyledItemDelegate>
#include <QTimer>
#include <QToolTip>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QVBoxLayout>
#include <QtLogging>

#include "CommandRegistry.hpp"

#include "CommandLayout.hpp"
#include "Diagnostics.hpp"
#include "Dialogs.hpp"
#include "FlowLayout.hpp"
#include "KeyNames.hpp"
#include "Language.hpp"
#include "NoticeLevel.hpp"
#include "PanelTree.hpp"
#include "ShortcutSetNameDialog.hpp"
#include "SortHeader.hpp"
#include "Theme.hpp"

#include "../mcp/LogNames.hpp"
#include "../platform/MacDialogs.hpp"
#include "../platform/NativeDialogs.hpp"

namespace mitcad {
namespace {

// A row's contexts (ShortcutContext bits), on its first column: a
// command's row all its contexts, a context's row its own.
constexpr int kContextsRole = Qt::UserRole + 1;
constexpr int kCommandColumn = 0;
constexpr int kContextColumn = 1;
constexpr int kShortcutColumn = 2;
// A reserved key's read-only row (mitcad#730): true, its keys in portable
// text for the log, and what a try to change it shows ("Ctrl+F is
// reserved for Search Timeline.").
constexpr int kReservedRole = Qt::UserRole + 2;
constexpr int kReservedKeysRole = Qt::UserRole + 3;
constexpr int kReservedMessageRole = Qt::UserRole + 4;
// A row's conflicts in its contexts (mitcad#3804): their words, and both
// keys of each in portable text (A; E and E, X), which a search for a key
// with Only conflicting shortcuts finds.
constexpr int kConflictRole = Qt::UserRole + 5;
constexpr int kConflictKeysRole = Qt::UserRole + 6;
// A command's other words (CommandDef::keywords), which the search finds it
// by as the command search does (mitcad#4632: "last command" finds Repeat).
constexpr int kKeywordsRole = Qt::UserRole + 7;
// A toolbar heading's row (mitcad#7315): its ShortcutSection::key.
constexpr int kHeadingRole = Qt::UserRole + 8;

// What the window keeps between openings (mitcad#7315): the Command
// column's order ("ascending", "descending"; else none), Group by toolbar,
// and which commands are shown (the list's data).
constexpr char kSortSetting[] = "keyboardShortcuts/sort";
constexpr char kGroupSetting[] = "keyboardShortcuts/groupByToolbar";
constexpr char kShowSetting[] = "keyboardShortcuts/show";
constexpr char kShowAll[] = "all";
constexpr char kShowWith[] = "with";
constexpr char kShowWithout[] = "without";
// Remember expanded rows (mitcad#7916): whether it is on, and the foldKeys of
// the rows left open and of those left folded. A row in neither is as at the
// first opening.
constexpr char kRememberSetting[] = "keyboardShortcuts/rememberExpanded";
constexpr char kExpandedSetting[] = "keyboardShortcuts/expandedRows";
constexpr char kCollapsedSetting[] = "keyboardShortcuts/collapsedRows";
// What a command's foldKey starts with; no heading's does.
constexpr char kCommandFold[] = "command:";

bool isHeading(const QTreeWidgetItem* item) {
  return item != nullptr && item->data(kCommandColumn, kHeadingRole).isValid();
}

// The command's row of one of its rows per context, or the row itself.
const QTreeWidgetItem* commandOf(const QTreeWidgetItem* item) {
  return item->parent() != nullptr && !isHeading(item->parent()) ? item->parent() : item;
}

// What a row's folding is remembered by.
QString foldKey(const QTreeWidgetItem* item) {
  return isHeading(item) ? item->data(kCommandColumn, kHeadingRole).toString()
                         : QLatin1String(kCommandFold) + item->data(kCommandColumn, Qt::UserRole).toString();
}

bool foldsRemembered() { return QSettings().value(QLatin1String(kRememberSetting), false).toBool(); }

// The folding saved, by foldKey; empty while it is not remembered.
QHash<QString, bool> savedFolds() {
  QHash<QString, bool> folds;
  if (!foldsRemembered()) return folds;
  const QSettings settings;
  const QStringList expanded = settings.value(QLatin1String(kExpandedSetting)).toStringList();
  const QStringList collapsed = settings.value(QLatin1String(kCollapsedSetting)).toStringList();
  for (const QString& key : expanded) folds.insert(key, true);
  for (const QString& key : collapsed) folds.insert(key, false);
  return folds;
}

void saveFolds(const QHash<QString, bool>& folds) {
  QStringList expanded;
  QStringList collapsed;
  for (auto it = folds.cbegin(); it != folds.cend(); ++it) (it.value() ? expanded : collapsed).append(it.key());
  expanded.sort();
  collapsed.sort();
  QSettings settings;
  settings.setValue(QLatin1String(kExpandedSetting), expanded);
  settings.setValue(QLatin1String(kCollapsedSetting), collapsed);
}

void collectCommandRows(QTreeWidgetItem* item, QList<QTreeWidgetItem*>& rows) {
  if (!isHeading(item)) {
    rows.append(item);
    return;
  }
  for (int i = 0; i < item->childCount(); ++i) collectCommandRows(item->child(i), rows);
}

bool sameEverywhere(const ContextShortcuts& keys) {
  const QList<QKeySequence> values = keys.values();
  return std::all_of(values.cbegin(), values.cend(),
                     [&values](const QKeySequence& key) { return key == values.front(); });
}

QString keyText(const QKeySequence& key) { return key.toString(QKeySequence::NativeText); }

// "All" for every context, else the names: "3D View, Sketch" for a command
// of two (Extrude), "Sketch" for one.
QString contextText(unsigned contexts) {
  return contexts == AllShortcutContexts ? ShortcutDialog::tr("All") : shortcutContextName(contexts);
}

// The keys of the contexts in `contexts`.
ContextShortcuts keysIn(const ContextShortcuts& keys, unsigned contexts) {
  ContextShortcuts own;
  for (auto it = keys.cbegin(); it != keys.cend(); ++it) {
    if ((it.key() & contexts) != 0) own.insert(it.key(), it.value());
  }
  return own;
}

// A selected row's command icon in the selected text's colour, as the
// Projects panel's status marks: the monochrome drawings would nearly
// vanish on the selection's colour.
class ShortcutIconDelegate : public QStyledItemDelegate {
public:
  using QStyledItemDelegate::QStyledItemDelegate;

  void paint(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    QStyleOptionViewItem cell = option;
    initStyleOption(&cell, index);
    if ((cell.state & QStyle::State_Selected) && !cell.icon.isNull()) {
      QPixmap mark = cell.icon.pixmap(cell.decorationSize, painter->device()->devicePixelRatioF());
      QPainter tint(&mark);
      tint.setCompositionMode(QPainter::CompositionMode_SourceIn);
      tint.fillRect(mark.rect(), cell.palette.color(QPalette::HighlightedText));
      tint.end();
      cell.icon = QIcon();
      cell.icon.addPixmap(mark, QIcon::Normal);
      cell.icon.addPixmap(mark, QIcon::Selected);
    }
    const QWidget* widget = cell.widget;
    const QStyle* style = widget != nullptr ? widget->style() : QApplication::style();
    style->drawControl(QStyle::CE_ItemViewItem, &cell, painter, widget);
  }
};

} // namespace

ShortcutDialog::ShortcutDialog(CommandRegistry& registry, std::function<QString(const QString& key)> toolbarName,
                               QWidget* parent)
    : QDialog(parent), m_registry(registry), m_toolbarName(std::move(toolbarName)) {
  setWindowTitle(tr("Keyboard Shortcuts"));
  auto* layout = new QVBoxLayout(this);
  // The set whose keys the rows show (mitcad#7316). First, so that the
  // conflicts' message below does not move it.
  auto* sets = new QHBoxLayout;
  auto* setLabel = new QLabel(tr("Shortcut set"));
  m_setChooser = new QComboBox;
  m_setChooser->setObjectName(QStringLiteral("shortcutSetChooser"));
  m_setChooser->setToolTip(tr("The keyboard shortcuts that Apply and OK put to use"));
  // A long name is cut in the closed list, not the window made wider.
  m_setChooser->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
  m_setChooser->setMinimumContentsLength(16);
  setLabel->setBuddy(m_setChooser);
  m_setChooser->setAccessibleName(setLabel->text());
#ifdef Q_OS_MACOS
  m_setChooser->installEventFilter(this);
#endif
  auto* saveSetAs = new QPushButton(tr("Save As…"));
  saveSetAs->setObjectName(QStringLiteral("shortcutSetSaveAs"));
  saveSetAs->setToolTip(tr("Saves the shortcuts shown as a new set"));
  sets->addWidget(setLabel);
  sets->addWidget(m_setChooser, 1);
  sets->addWidget(saveSetAs);
  layout->addLayout(sets);
  // The conflicts in words (updateConflicts): those of the saved keys when
  // the window opens, then of the keys as edited; hidden without any.
  m_warning = new QLabel;
  m_warning->setObjectName(QStringLiteral("shortcutConflicts"));
  m_warning->setWordWrap(true);
  m_warning->hide();
  layout->addWidget(m_warning);
  auto* filters = new QHBoxLayout;
  m_search = new QLineEdit;
  m_search->setObjectName(QStringLiteral("shortcutSearch"));
  m_search->setPlaceholderText(tr("Search commands or shortcuts"));
  m_search->setClearButtonEnabled(true);
  mac::styleSearchField(m_search);
  // Down goes from the search to the first row found.
  m_search->installEventFilter(this);
  filters->addWidget(m_search, 1);
  // The rows of one context: the keys that work there (mitcad#720).
  m_contextFilter = new QComboBox;
  m_contextFilter->setObjectName(QStringLiteral("shortcutContextFilter"));
  m_contextFilter->setAccessibleName(tr("Context of the shortcuts shown"));
  m_contextFilter->addItem(tr("All Contexts"), unsigned(EveryShortcutContext));
  for (const unsigned context : shortcutContextList(EveryShortcutContext)) {
    m_contextFilter->addItem(shortcutContextName(context), context);
  }
  filters->addWidget(m_contextFilter);
  // The commands with or without a key (mitcad#7315, GitHub
  // mitcad/Mitcad#2001).
  const QSettings settings;
  m_showFilter = new QComboBox;
  m_showFilter->setObjectName(QStringLiteral("shortcutShowFilter"));
  m_showFilter->setAccessibleName(tr("Commands shown, by shortcut"));
  m_showFilter->setToolTip(tr("Shows all commands, or only those with or without a shortcut"));
  m_showFilter->addItem(tr("All Commands"), QString::fromLatin1(kShowAll));
  m_showFilter->addItem(tr("With Shortcuts"), QString::fromLatin1(kShowWith));
  m_showFilter->addItem(tr("Without Shortcuts"), QString::fromLatin1(kShowWithout));
  m_showFilter->setCurrentIndex(
      std::max(0, m_showFilter->findData(settings.value(QLatin1String(kShowSetting)).toString())));
  filters->addWidget(m_showFilter);
  layout->addLayout(filters);
  // The check boxes on a row of their own: beside the two lists they would
  // leave the search no room. They wrap where a narrow window or a larger
  // text has no room for them in one line.
  auto* listing = new FlowLayout(nullptr, 12);
  // The rows whose keys conflict alone (mitcad#3804, GitHub
  // mitcad/Mitcad#1282).
  m_conflictFilter = new QCheckBox(tr("Only conflicting shortcuts"));
  m_conflictFilter->setObjectName(QStringLiteral("shortcutConflictFilter"));
  m_conflictFilter->setToolTip(tr("Shows only the shortcuts that conflict with another shortcut"));
  listing->addWidget(m_conflictFilter);
  m_groupFilter = new QCheckBox(tr("Group by toolbar"));
  m_groupFilter->setObjectName(QStringLiteral("shortcutGroupFilter"));
  m_groupFilter->setToolTip(tr("Lists the commands under the toolbar's tabs and groups"));
  m_groupFilter->setChecked(settings.value(QLatin1String(kGroupSetting), false).toBool());
  listing->addWidget(m_groupFilter);
  // The rows open and folded as the user left them (mitcad#7916, GitHub
  // mitcad/Mitcad#2092); read before the first rows are made.
  m_rememberFolds = new QCheckBox(tr("Remember expanded rows"));
  m_rememberFolds->setObjectName(QStringLiteral("shortcutRememberExpanded"));
  m_rememberFolds->setToolTip(
      tr("Opens this window with the same tabs, groups and commands expanded, also in other designs"));
  m_rememberFolds->setChecked(foldsRemembered());
  m_remembered = savedFolds();
  listing->addWidget(m_rememberFolds);
  layout->addLayout(listing);

  m_tree = new QTreeWidget;
  panel::setCompactIndentation(m_tree, panel::Indent::Tree);
  m_tree->setObjectName(QStringLiteral("shortcutTree"));
  // Its Command column sorts, by a click and from the keyboard
  // (mitcad#7394); before anything is set on the header.
  auto* header = new SortHeader(kCommandColumn, m_tree);
  header->setObjectName(QStringLiteral("shortcutHeader"));
  header->setAccessibleName(tr("Sort by Command"));
  m_tree->setHeader(header);
  m_tree->setColumnCount(3);
  m_tree->setHeaderLabels({tr("Command"), tr("Context"), tr("Shortcut")});
  m_tree->setUniformRowHeights(true);
  m_tree->setAllColumnsShowFocus(true);
  m_tree->setAlternatingRowColors(true);
  m_tree->setSelectionMode(QAbstractItemView::SingleSelection);
  m_tree->setEditTriggers(QAbstractItemView::NoEditTriggers);
  m_tree->setItemDelegateForColumn(kCommandColumn, new ShortcutIconDelegate(m_tree));
  m_tree->setProperty(NativeSelectedIconTintProperty, QVariantList{kCommandColumn}); // its native cells (mitcad#1080)
  // Command takes the room left; Context is fitted to its rows (fitColumns).
  const QFontMetrics metrics(m_tree->font());
  const int padding = 4 * metrics.averageCharWidth();
  header->setStretchLastSection(false);
  header->setSectionResizeMode(kCommandColumn, QHeaderView::Stretch);
  header->setSectionResizeMode(kContextColumn, QHeaderView::Fixed);
  header->setSectionResizeMode(kShortcutColumn, QHeaderView::Fixed);
  header->resizeSection(kShortcutColumn,
                        metrics.horizontalAdvance(QKeySequence(Qt::CTRL | Qt::ALT | Qt::SHIFT | Qt::Key_F12)
                                                      .toString(QKeySequence::NativeText)) +
                            2 * padding);
  // The Command header sorts (mitcad#7315): A to Z, Z to A, then the
  // commands' own order again (Qt's clearable indicator, as Edit
  // Parameters').
  const QString sort = settings.value(QLatin1String(kSortSetting)).toString();
  m_sort = sort == QLatin1String("ascending")    ? ShortcutSort::Ascending
           : sort == QLatin1String("descending") ? ShortcutSort::Descending
                                                 : ShortcutSort::None;
  m_tree->headerItem()->setToolTip(kCommandColumn,
                                   tr("Sorts by command: A to Z, then Z to A, then not sorted (%1)")
                                       .arg(keyText(QKeySequence(Qt::Key_Space))));
  header->setSectionsClickable(true);
  header->setSortIndicatorShown(true);
  header->setSortIndicatorClearable(true);
  showSortIndicator();
  connect(header, &QHeaderView::sortIndicatorChanged, this, &ShortcutDialog::sortBy);
  // Return or F2 records a row's key; Delete clears it.
  m_tree->installEventFilter(this);
  m_tree->setContextMenuPolicy(Qt::ActionsContextMenu);
  auto* clearKey = new QAction(tr("Clear Shortcut"), m_tree);
  clearKey->setShortcuts({QKeySequence(Qt::Key_Delete), QKeySequence(Qt::Key_Backspace)});
  clearKey->setShortcutContext(Qt::WidgetShortcut);
  connect(clearKey, &QAction::triggered, this, [this] {
    if (QTreeWidgetItem* item = m_tree->currentItem()) changeKey(item, QKeySequence());
  });
  m_tree->addAction(clearKey);
  auto* defaultKey = new QAction(tr("Reset to Default"), m_tree);
  connect(defaultKey, &QAction::triggered, this, [this] {
    if (QTreeWidgetItem* item = m_tree->currentItem()) changeKey(item, m_registry.defaultShortcut(idOf(item)));
  });
  m_tree->addAction(defaultKey);
  layout->addWidget(m_tree);
  m_columnsLog = new QTimer(this);
  m_columnsLog->setSingleShot(true);
  m_columnsLog->setInterval(150);
  connect(m_columnsLog, &QTimer::timeout, this, &ShortcutDialog::logColumns);
  for (const auto& def : m_registry.commands()) {
    if (m_registry.shortcutLocked(def->id)) m_locked.insert(def->id);
  }
  m_savedSets = m_registry.shortcutSets();
  m_sets.append(EditedSet());
  m_setChooser->addItem(builtInShortcutSetName());
  for (const ShortcutSet& set : m_savedSets.all()) {
    EditedSet edited;
    edited.name = set.name;
    edited.from = set.keys;
    m_sets.append(edited);
    m_setChooser->addItem(set.name);
  }
  showSet(static_cast<int>(m_savedSets.names().indexOf(m_savedSets.selected())) + 1);

  connect(m_setChooser, &QComboBox::currentIndexChanged, this, &ShortcutDialog::showSet);
  connect(saveSetAs, &QPushButton::clicked, this, [this] { saveAs(QString()); });
  connect(m_search, &QLineEdit::textChanged, this, &ShortcutDialog::filter);
  connect(m_contextFilter, &QComboBox::currentIndexChanged, this, &ShortcutDialog::contextFilterChanged);
  connect(m_conflictFilter, &QCheckBox::toggled, this, [this](bool on) {
    filter();
    qDebug().noquote() << QStringLiteral("Keyboard Shortcuts only conflicting: %1 (%2)")
                              .arg(on ? QStringLiteral("on") : QStringLiteral("off"), shownRows());
  });
  connect(m_showFilter, &QComboBox::currentIndexChanged, this, &ShortcutDialog::showFilterChanged);
  connect(m_groupFilter, &QCheckBox::toggled, this, &ShortcutDialog::groupingChanged);
  connect(m_rememberFolds, &QCheckBox::toggled, this, &ShortcutDialog::rememberFoldsChanged);
  connect(m_tree, &QTreeWidget::currentItemChanged, this, [this, clearKey, defaultKey](QTreeWidgetItem* current) {
    // A reserved key's row is read-only, and one the organization locks; a
    // heading has no key.
    const bool open = !isReserved(current) && !isHeading(current) && !isLocked(current);
    clearKey->setEnabled(open);
    defaultKey->setEnabled(open);
    rememberSelection(current);
    logRow(current);
  });
  const auto folded = [this](QTreeWidgetItem* item, bool open) {
    // The headings the dialog opens and folds itself say nothing.
    if (m_folding && isHeading(item)) return;
    qDebug().noquote() << QStringLiteral("Keyboard Shortcuts %1: %2")
                              .arg(open ? QStringLiteral("expanded") : QStringLiteral("collapsed"),
                                   item->text(kCommandColumn));
    if (!m_folding && !(isHeading(item) && searching())) foldedByUser(foldKey(item), open);
  };
  connect(m_tree, &QTreeWidget::itemExpanded, this, [folded](QTreeWidgetItem* item) { folded(item, true); });
  connect(m_tree, &QTreeWidget::itemCollapsed, this, [folded](QTreeWidgetItem* item) { folded(item, false); });
  connect(m_tree, &QTreeWidget::itemDoubleClicked, this, [this](QTreeWidgetItem* item) { record(item); });
  connect(m_tree, &QTreeWidget::itemClicked, this, [this](QTreeWidgetItem* item, int column) {
    if (column == kShortcutColumn) record(item);
  });
  // A click elsewhere ends a recording without a key.
  connect(qApp, &QApplication::focusChanged, this, [this](QWidget* old, QWidget* now) {
    if (!m_recorder.isNull() && inRecorder(old) && now != nullptr && !inRecorder(now)) {
      finishRecording(QKeySequence(), false, false);
    }
  });

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Apply | QDialogButtonBox::Cancel |
                                       QDialogButtonBox::RestoreDefaults);
  connect(buttons, &QDialogButtonBox::accepted, this, &ShortcutDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &ShortcutDialog::reject);
  m_apply = buttons->button(QDialogButtonBox::Apply);
  m_apply->setObjectName(QStringLiteral("shortcutApply"));
  m_apply->setToolTip(tr("Saves the shortcuts and keeps this window open"));
  m_apply->setEnabled(hasPendingEdits());
  connect(m_apply, &QPushButton::clicked, this, &ShortcutDialog::apply);
  connect(&m_registry, &CommandRegistry::shortcutsRefreshed, this, &ShortcutDialog::takeSavedChanges);
  m_restoreDefaults = buttons->button(QDialogButtonBox::RestoreDefaults);
  // MitCad Default has them.
  m_restoreDefaults->setEnabled(m_shownSet != 0);
  connect(m_restoreDefaults, &QPushButton::clicked, this, &ShortcutDialog::restoreDefaults);
  layout->addWidget(buttons);
  // Only conflicting shortcuts comes after the table in the Tab order
  // (mitcad#3804): Shift+Tab from the table still reaches the context list
  // and then the search, as before the check box was there. So do the other
  // controls added since (mitcad#7315), the header that sorts last
  // (mitcad#7394).
  QWidget::setTabOrder(m_tree, m_showFilter);
  QWidget::setTabOrder(m_showFilter, m_conflictFilter);
  QWidget::setTabOrder(m_conflictFilter, m_groupFilter);
  QWidget::setTabOrder(m_groupFilter, m_rememberFolds);
  QWidget::setTabOrder(m_rememberFolds, header);
  mac::styleDialogButtons(buttons, nullptr, true);
  mac::styleDialog(this);
  m_search->setFocus();
  resize(600, 520);
  qDebug() << "Keyboard Shortcuts opened";
}

ShortcutDialog::~ShortcutDialog() {
  // QDialog hides the window after our members have been destroyed. A
  // recorder losing focus then must not finish the edit or refocus the tree.
  disconnect(qApp, &QApplication::focusChanged, this, nullptr);
  if (!m_recorder.isNull()) {
    m_recorder->disconnect(this);
  }
}

void ShortcutDialog::openAt(unsigned context, const QString& tab) {
  m_tab = tab;
  const int index = m_contextFilter->findData(context);
  if (index >= 0 && index != m_contextFilter->currentIndex()) {
    m_contextFilter->setCurrentIndex(index); // the rows made anew, the tab's headings open
  } else {
    foldHeadings();
  }
  // Once the window has its size.
  QTimer::singleShot(0, this, &ShortcutDialog::showTab);
}

void ShortcutDialog::showTab() {
  QTreeWidgetItem* heading = m_headings.value(m_tab);
  if (heading == nullptr || heading->isHidden() || m_tree->currentItem() != nullptr) return;
  m_tree->scrollToItem(heading, QAbstractItemView::PositionAtTop);
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts tab in sight: %1").arg(heading->text(kCommandColumn));
}

void ShortcutDialog::showCommand(const QString& id) {
  const CommandDef* def = m_registry.find(id);
  if (def == nullptr) {
    qDebug().noquote() << QStringLiteral("Keyboard Shortcuts at: no command %1").arg(id);
    return;
  }
  finishRecording(QKeySequence(), false, false);
  m_conflictFilter->setChecked(false);
  showAllCommands();
  m_search->clear();
  QTreeWidgetItem* item = m_items.value(def->id);
  if (item == nullptr && m_contextFilter->currentIndex() != 0) {
    // Not a command of the context shown: all of them.
    m_contextFilter->setCurrentIndex(0);
    item = m_items.value(def->id);
  }
  if (item == nullptr) {
    qDebug().noquote() << QStringLiteral("Keyboard Shortcuts at: %1 is not listed").arg(def->name);
    return;
  }
  reveal(item);
  m_tree->setCurrentItem(item);
  m_tree->scrollToItem(item);
  m_tree->setFocus();
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts at %1").arg(def->name);
}

void ShortcutDialog::keepEdits() {
  if (m_shownSet < 0) return;
  EditedSet& set = m_sets[m_shownSet];
  set.keys = m_keys;
  set.edited = m_edited;
}

void ShortcutDialog::showSet(int index) {
  if (index < 0 || index >= m_sets.size() || index == m_shownSet) return;
  finishRecording(QKeySequence(), false, false);
  keepEdits();
  m_shownSet = index;
  EditedSet& set = m_sets[index];
  if (!set.read) {
    set.saved = m_registry.shortcutsOf(set.from);
    set.keys = set.saved;
    set.read = true;
  }
  m_keys = set.keys;
  m_edited = set.edited;
  {
    const QSignalBlocker quiet(m_setChooser);
    m_setChooser->setCurrentIndex(index);
  }
  if (m_restoreDefaults != nullptr) m_restoreDefaults->setEnabled(index != 0);
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts set: %1")
                            .arg(set.name.isEmpty() ? QStringLiteral("MitCad Default") : logname::text(set.name));
  build();
}

bool ShortcutDialog::saveAs(const QString& reason) {
  finishRecording(QKeySequence(), false, false);
  QStringList taken;
  for (const EditedSet& set : std::as_const(m_sets)) {
    if (!set.name.isEmpty()) taken.append(set.name);
  }
  const QString shown = m_sets.at(m_shownSet).name;
  ShortcutSetNameDialog dialog(freeShortcutSetName(shown.isEmpty() ? customShortcutSetName() : shown, taken), taken,
                               reason, this);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug() << "Keyboard Shortcuts Save As cancelled";
    return false;
  }
  // The copy starts with the edits, which the set they were made in keeps.
  keepEdits();
  EditedSet copy = m_sets.at(m_shownSet);
  copy.name = dialog.name();
  copy.added = true;
  m_sets.append(copy);
  {
    const QSignalBlocker quiet(m_setChooser);
    m_setChooser->addItem(copy.name);
  }
  showSet(static_cast<int>(m_sets.size()) - 1);
  return true;
}

void ShortcutDialog::restoreDefaults() {
  for (const auto& def : m_registry.commands()) {
    const auto keys = m_keys.find(def->id);
    // A command not offered now keeps its keys (mitcad#7161).
    if (keys == m_keys.end() || def->withheld || m_locked.contains(def->id)) continue;
    for (QKeySequence& key : keys.value()) key = def->shortcut;
  }
  build();
}

void ShortcutDialog::build() {
  finishRecording(QKeySequence(), false, false);
  // One context: a row per command of it, that context's key alone (a key
  // given there changes no other context). All of them: a command of
  // several contexts expands into a row per context, collapsed unless its
  // keys differ.
  const unsigned wanted = m_contextFilter->currentData().toUInt();
  const bool single = wanted != EveryShortcutContext;
  const QScopedValueRollback<bool> folding(m_folding, true);
  m_tree->clear();
  m_items.clear();
  m_headings.clear();
  // With one context, every row would repeat its name (mitcad#730).
  m_tree->setColumnHidden(kContextColumn, single);
  QStringList ids;
  QHash<QString, const CommandDef*> commands;
  for (const auto& def : m_registry.commands()) {
    const auto found = m_keys.constFind(def->id);
    if (found == m_keys.cend() || def->withheld) continue; // withheld: not offered now (mitcad#7161)
    unsigned contexts = 0;
    for (auto it = found.value().cbegin(); it != found.value().cend(); ++it) contexts |= it.key();
    if ((contexts & wanted) == 0) continue;
    ids.append(def->id);
    commands.insert(def->id, &*def);
  }
  // Sorted by the names shown, and grouped as the toolbar is (mitcad#7315).
  const auto nameOf = [this, &commands](const QString& id) { return m_registry.shortcutName(*commands.value(id)); };
  const QLocale locale(interfaceLanguage());
  if (m_groupFilter->isChecked()) {
    std::vector<ShortcutSection> sections = shortcutSections(commandLayout(), ids, m_toolbarName, tr("General"));
    sortShortcutSections(sections, nameOf, m_sort, locale);
    for (const ShortcutSection& section : sections) addSection(nullptr, section, wanted);
  } else {
    for (const QString& id : sortedShortcuts(ids, nameOf, m_sort, locale)) {
      addCommandRow(nullptr, *commands.value(id), wanted);
    }
  }
  addReservedRows(wanted);
  fitColumns();
  updateConflicts();
  filter();
  restoreSelection();
}

void ShortcutDialog::addSection(QTreeWidgetItem* parent, const ShortcutSection& section, unsigned wanted) {
  auto* heading = parent != nullptr ? new QTreeWidgetItem(parent) : new QTreeWidgetItem(m_tree);
  heading->setText(kCommandColumn, section.name);
  heading->setData(kCommandColumn, kHeadingRole, section.key);
  QFont bold = heading->font(kCommandColumn);
  bold.setBold(true);
  heading->setFont(kCommandColumn, bold);
  heading->setFirstColumnSpanned(true);
  m_headings.insert(section.key, heading);
  for (const ShortcutSection& group : section.groups) addSection(heading, group, wanted);
  for (const QString& id : section.commands) {
    if (const CommandDef* def = m_registry.find(id)) addCommandRow(heading, *def, wanted);
  }
}

void ShortcutDialog::addCommandRow(QTreeWidgetItem* heading, const CommandDef& def, unsigned wanted) {
  const ContextShortcuts keys = m_keys.value(def.id);
  const bool single = wanted != EveryShortcutContext;
  unsigned contexts = 0;
  for (auto it = keys.cbegin(); it != keys.cend(); ++it) contexts |= it.key();
  const unsigned shown = single ? wanted : contexts;
  QAction* action = m_registry.action(def.id);
  auto* top = heading != nullptr ? new QTreeWidgetItem(heading) : new QTreeWidgetItem(m_tree);
  top->setIcon(kCommandColumn, action != nullptr ? action->icon() : QIcon());
  // The drawing's Dimension told from the 3D view's (mitcad#6800).
  top->setText(kCommandColumn, m_registry.shortcutName(def));
  top->setData(kCommandColumn, Qt::UserRole, def.id);
  top->setData(kCommandColumn, kContextsRole, shown);
  top->setData(kCommandColumn, kKeywordsRole, def.keywords);
  top->setText(kContextColumn, contextText(shown));
  if (!single && keys.size() > 1) {
    for (auto it = keys.cbegin(); it != keys.cend(); ++it) {
      auto* child = new QTreeWidgetItem(top);
      child->setData(kCommandColumn, Qt::UserRole, def.id);
      child->setData(kCommandColumn, kContextsRole, it.key());
      child->setText(kContextColumn, contextText(it.key()));
    }
    top->setExpanded(commandOpen(top, !sameEverywhere(keys)));
  }
  m_items.insert(def.id, top);
  showKeys(def.id);
}

void ShortcutDialog::fitColumns() {
  // Every context a row shows ("3D View, Sketch"), not every combination
  // there could be: the four names joined took the Command column's room
  // (mitcad#2096). The Command column needs its longest name beside the
  // icon and the fold mark; the list is never narrower than that.
  const QFontMetrics metrics(m_tree->font());
  const int padding = 4 * metrics.averageCharWidth();
  QHeaderView* header = m_tree->header();
  const int icon = m_tree->style()->pixelMetric(QStyle::PM_SmallIconSize, nullptr, m_tree);
  int contextWidth = header->fontMetrics().horizontalAdvance(m_tree->headerItem()->text(kContextColumn));
  // The header keeps room for its sort indicator (mitcad#7315).
  int nameWidth = header->fontMetrics().horizontalAdvance(m_tree->headerItem()->text(kCommandColumn)) +
                  header->style()->pixelMetric(QStyle::PM_HeaderMarkSize, nullptr, header);
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    const QTreeWidgetItem* row = *it;
    contextWidth = std::max(contextWidth, metrics.horizontalAdvance(row->text(kContextColumn)));
    const QString name = row->text(kCommandColumn);
    if (name.isEmpty()) continue;
    // In from the left by its level under the headings; a heading is bold
    // and has no icon.
    int level = 1;
    for (const QTreeWidgetItem* over = row->parent(); over != nullptr; over = over->parent()) ++level;
    const int text = isHeading(row) ? QFontMetrics(row->font(kCommandColumn)).horizontalAdvance(name)
                                    : icon + metrics.horizontalAdvance(name);
    nameWidth = std::max(nameWidth, level * m_tree->indentation() + text);
  }
  const bool single = m_tree->isColumnHidden(kContextColumn);
  if (!single) header->resizeSection(kContextColumn, contextWidth + padding);
  m_commandNeeds = nameWidth + padding;
  const int frame = 2 * m_tree->frameWidth();
  const int scrollBar = m_tree->style()->pixelMetric(QStyle::PM_ScrollBarExtent, nullptr, m_tree);
  m_tree->setMinimumWidth(m_commandNeeds + (single ? 0 : header->sectionSize(kContextColumn)) +
                          header->sectionSize(kShortcutColumn) + frame + scrollBar);
}

void ShortcutDialog::resizeEvent(QResizeEvent* event) {
  QDialog::resizeEvent(event);
  if (m_columnsLog != nullptr) m_columnsLog->start();
}

void ShortcutDialog::logColumns() const {
  const QHeaderView* header = m_tree->header();
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts columns: Command %1 (needs %2), Context %3, Shortcut %4, "
                                       "dialog %5 x %6")
                            .arg(header->sectionSize(kCommandColumn))
                            .arg(m_commandNeeds)
                            .arg(m_tree->isColumnHidden(kContextColumn) ? 0 : header->sectionSize(kContextColumn))
                            .arg(header->sectionSize(kShortcutColumn))
                            .arg(width())
                            .arg(height());
  if (!uiPlacesLogged() || parentWidget() == nullptr) return;
  // The headers' middles in the main window's coordinates, as the other
  // logged places: a click there sorts (mitcad#7315).
  const QPoint origin = parentWidget()->window()->mapToGlobal(QPoint(0, 0));
  for (int column = 0; column < m_tree->columnCount(); ++column) {
    if (m_tree->isColumnHidden(column)) continue;
    const QPoint middle(header->sectionViewportPosition(column) + header->sectionSize(column) / 2,
                        header->viewport()->height() / 2);
    const QPoint place = header->viewport()->mapToGlobal(middle) - origin;
    qDebug().noquote() << QStringLiteral("Keyboard Shortcuts header %1 at %2,%3")
                              .arg(m_tree->headerItem()->text(column))
                              .arg(place.x())
                              .arg(place.y());
  }
}

void ShortcutDialog::addReservedRows(unsigned wanted) {
  // The keys no command here can take (Ctrl+F for Search Timeline, Enter
  // for OK, …), muted, marked and read-only: under the command of the same
  // name when it is listed (Search Timeline), else after the commands,
  // whatever their order; grouped, at General's end.
  const bool single = wanted != EveryShortcutContext;
  QTreeWidgetItem* general = m_headings.value(QString::fromLatin1(kGeneralShortcuts));
  const QBrush muted = palette().brush(QPalette::Disabled, QPalette::Text);
  for (const ReservedShortcut& reserved : reservedShortcuts()) {
    if ((reserved.contexts & wanted) == 0) continue;
    const unsigned shown = single ? wanted : reserved.contexts;
    QStringList portable;
    for (const QKeySequence& key : reserved.keys) {
      portable.append(key.toString(QKeySequence::PortableText));
    }
    // OK's main Enter key and the keypad's: one name, once (mitcad#7257).
    const QString keys = nativeKeyTexts(reserved.keys).join(QStringLiteral(", "));
    QTreeWidgetItem* command = m_items.value(reserved.id);
    QTreeWidgetItem* row = nullptr;
    if (command != nullptr) {
      row = new QTreeWidgetItem(command);
      command->setExpanded(commandOpen(command, true));
    } else {
      QAction* action = m_registry.action(reserved.id);
      row = general != nullptr ? new QTreeWidgetItem(general) : new QTreeWidgetItem(m_tree);
      row->setIcon(kCommandColumn, action != nullptr ? action->icon() : QIcon());
      row->setText(kCommandColumn, reserved.name);
    }
    row->setData(kCommandColumn, Qt::UserRole, reserved.id);
    row->setData(kCommandColumn, kContextsRole, shown);
    row->setData(kCommandColumn, kReservedRole, true);
    row->setData(kCommandColumn, kReservedKeysRole, portable.join(QStringLiteral(", ")));
    row->setData(kCommandColumn, kReservedMessageRole, tr("%1 is reserved for %2.").arg(keys, reserved.name));
    row->setText(kContextColumn, contextText(shown));
    // The mark stays readable on a selected row, unlike the muted colour.
    row->setText(kShortcutColumn, tr("%1 (reserved)").arg(keys));
    const QString tip = reserved.browserFocus ? tr("Works while the Browser or the timeline has the keyboard focus")
                                              : tr("Reserved; this key cannot be changed");
    for (int column = 0; column < m_tree->columnCount(); ++column) {
      row->setForeground(column, muted);
      row->setToolTip(column, tip);
    }
  }
}

void ShortcutDialog::rememberSelection(const QTreeWidgetItem* item) {
  // The rows made anew (filter changes, Restore Defaults) select nothing:
  // the row the user selected last is remembered over them, and not
  // replaced by the row restoreSelection() picks for another filter (All,
  // Model, All again comes back to the Sketch row chosen first).
  if (item == nullptr || m_restoring) return;
  // A heading is remembered beside the row before it, which is selected
  // again when the headings go.
  m_selectedHeading = isHeading(item) ? foldKey(item) : QString();
  if (isHeading(item)) return;
  m_selectedId = idOf(item);
  m_selectedContexts = contextOf(item);
  m_selectedReserved = isReserved(item);
}

void ShortcutDialog::restoreSelection() {
  if (QTreeWidgetItem* heading = m_selectedHeading.isEmpty() ? nullptr : m_headings.value(m_selectedHeading)) {
    const bool under = heading->parent() != nullptr && !heading->parent()->isExpanded();
    if (heading->isHidden() || under) return;
    const QScopedValueRollback<bool> restoring(m_restoring, true);
    m_tree->setCurrentItem(heading);
    m_tree->scrollToItem(heading);
    return;
  }
  if (m_selectedId.isEmpty()) return;
  QTreeWidgetItem* kept = nullptr;
  if (m_selectedReserved) {
    for (QTreeWidgetItemIterator it(m_tree); *it != nullptr && kept == nullptr; ++it) {
      if (isReserved(*it) && idOf(*it) == m_selectedId) kept = *it;
    }
  } else if (QTreeWidgetItem* top = m_items.value(m_selectedId)) {
    kept = top;
    // A context's row (or one context's flat row) chosen, all contexts
    // shown: that context's own row, the command's rows opened.
    for (int i = 0; i < top->childCount(); ++i) {
      QTreeWidgetItem* child = top->child(i);
      if (!isReserved(child) && contextOf(child) == m_selectedContexts && m_selectedContexts != contextOf(top)) {
        top->setExpanded(true);
        kept = child;
      }
    }
  }
  if (kept == nullptr || kept->isHidden() || (kept->parent() != nullptr && kept->parent()->isHidden())) return;
  // Not out of a heading the user folded; one that is folded as at the
  // opening is opened for it.
  for (const QTreeWidgetItem* over = kept->parent(); over != nullptr; over = over->parent()) {
    if (isHeading(over) && !over->isExpanded() && !m_folds.value(foldKey(over), true)) return;
  }
  reveal(kept);
  m_restoring = true;
  m_tree->setCurrentItem(kept);
  m_restoring = false;
  m_tree->scrollToItem(kept);
  const QTreeWidgetItem* command = commandOf(kept);
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts selection kept: %1 | %2")
                            .arg(command->text(kCommandColumn), kept->text(kContextColumn));
}

bool ShortcutDialog::isReserved(const QTreeWidgetItem* item) const {
  return item != nullptr && item->data(kCommandColumn, kReservedRole).toBool();
}

bool ShortcutDialog::isLocked(const QTreeWidgetItem* item) const {
  return item != nullptr && !isReserved(item) && m_locked.contains(idOf(item));
}

ContextShortcuts ShortcutDialog::keysOf(const QTreeWidgetItem* item) const {
  return keysIn(m_keys.value(idOf(item)), contextOf(item));
}

void ShortcutDialog::showKeys(const QString& id) {
  QTreeWidgetItem* top = m_items.value(id);
  if (top == nullptr) return;
  const auto show = [this](QTreeWidgetItem* row) {
    const ContextShortcuts keys = keysOf(row);
    const bool same = sameEverywhere(keys);
    QFont font = row->font(kShortcutColumn);
    font.setItalic(!same);
    row->setFont(kShortcutColumn, font);
    QString text = keys.isEmpty() ? QString() : same ? keyText(keys.first()) : tr("Varies");
    // Said in words, as a reserved key is: not by the muted colour alone.
    if (isLocked(row)) text = text.isEmpty() ? tr("(locked)") : tr("%1 (locked)").arg(text);
    row->setText(kShortcutColumn, text);
  };
  show(top);
  for (int i = 0; i < top->childCount(); ++i) {
    if (!isReserved(top->child(i))) show(top->child(i));
  }
}

void ShortcutDialog::contextFilterChanged() {
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts context filter: %1").arg(m_contextFilter->currentText());
  build();
  QStringList columns;
  for (int column = 0; column < m_tree->columnCount(); ++column) {
    if (!m_tree->isColumnHidden(column)) columns.append(m_tree->headerItem()->text(column));
  }
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts columns: %1").arg(columns.join(QStringLiteral(", ")));
}

void ShortcutDialog::filter() {
  const QString needle = m_search->text().trimmed();
  // Only conflicting shortcuts (mitcad#3804): the rows with a conflict
  // marked. A search that is a conflict's key finds that key's conflicts
  // alone (A, not every name with an "a" in it), else names and keys as
  // without it.
  const bool conflictsOnly = m_conflictFilter->isChecked();
  QString conflictKey;
  if (conflictsOnly && !needle.isEmpty()) {
    const QKeySequence typed = QKeySequence::fromString(needle, QKeySequence::NativeText);
    for (const ShortcutConflict& conflict : std::as_const(m_conflicts)) {
      if (!typed.isEmpty() && (conflict.keys == typed || conflict.otherKeys == typed)) {
        conflictKey = typed.toString(QKeySequence::PortableText);
      }
    }
  }
  // With or without a shortcut (mitcad#7315): the command by all the keys
  // its row shows, a row per context by its own.
  const QString show = m_showFilter->currentData().toString();
  const bool with = show == QLatin1String(kShowWith);
  const bool without = show == QLatin1String(kShowWithout);
  QSet<QTreeWidgetItem*> headings;
  for (QTreeWidgetItem* top : commandRows()) {
    const bool shown = rowMatches(top, needle, conflictsOnly, conflictKey) && (!with || hasShortcut(top)) &&
                       (!without || !hasShortcut(top));
    top->setHidden(!shown);
    for (int i = 0; i < top->childCount(); ++i) top->child(i)->setHidden(with && !hasShortcut(top->child(i)));
    if (!shown) continue;
    for (QTreeWidgetItem* over = top->parent(); over != nullptr; over = over->parent()) headings.insert(over);
  }
  // A heading with no row left goes.
  for (QTreeWidgetItem* heading : std::as_const(m_headings)) heading->setHidden(!headings.contains(heading));
  foldHeadings();
}

bool ShortcutDialog::rowMatches(const QTreeWidgetItem* top, const QString& needle, bool conflictsOnly,
                                const QString& conflictKey) const {
  bool match = needle.isEmpty() || top->text(kCommandColumn).contains(needle, Qt::CaseInsensitive);
  if (isReserved(top)) {
    // Its keys are its own, not those of a command of the same id
    // (Search Timeline).
    return !conflictsOnly && (match || top->text(kShortcutColumn).contains(needle, Qt::CaseInsensitive));
  }
  if (conflictsOnly) {
    const QStringList keys = top->data(kCommandColumn, kConflictKeysRole).toStringList();
    if (keys.isEmpty()) return false;
    if (!conflictKey.isEmpty()) return keys.contains(conflictKey);
  }
  const QStringList keywords = top->data(kCommandColumn, kKeywordsRole).toStringList();
  for (const QString& keyword : keywords) {
    match = match || keyword.contains(needle, Qt::CaseInsensitive);
  }
  const ContextShortcuts keys = keysOf(top);
  for (auto it = keys.cbegin(); !match && it != keys.cend(); ++it) {
    match = keyText(it.value()).contains(needle, Qt::CaseInsensitive);
  }
  // A reserved key under the command: Ctrl+F finds Search Timeline.
  for (int c = 0; !match && c < top->childCount(); ++c) {
    const QTreeWidgetItem* child = top->child(c);
    match = isReserved(child) && child->text(kShortcutColumn).contains(needle, Qt::CaseInsensitive);
  }
  return match;
}

bool ShortcutDialog::hasShortcut(const QTreeWidgetItem* row) const {
  if (isReserved(row)) return true;
  const ContextShortcuts keys = keysOf(row);
  for (auto it = keys.cbegin(); it != keys.cend(); ++it) {
    if (!it.value().isEmpty()) return true;
  }
  // Search Timeline has its reserved Ctrl+F.
  for (int i = 0; i < row->childCount(); ++i) {
    if (isReserved(row->child(i))) return true;
  }
  return false;
}

QList<QTreeWidgetItem*> ShortcutDialog::commandRows() const {
  QList<QTreeWidgetItem*> rows;
  for (int i = 0; i < m_tree->topLevelItemCount(); ++i) collectCommandRows(m_tree->topLevelItem(i), rows);
  return rows;
}

QTreeWidgetItem* ShortcutDialog::firstRow() const {
  for (QTreeWidgetItem* row : commandRows()) {
    bool open = !row->isHidden();
    for (const QTreeWidgetItem* over = row->parent(); open && over != nullptr; over = over->parent()) {
      open = over->isExpanded();
    }
    if (open) return row;
  }
  for (int i = 0; i < m_tree->topLevelItemCount(); ++i) {
    if (!m_tree->topLevelItem(i)->isHidden()) return m_tree->topLevelItem(i);
  }
  return nullptr;
}

bool ShortcutDialog::searching() const {
  return !m_search->text().trimmed().isEmpty() || m_conflictFilter->isChecked();
}

bool ShortcutDialog::openAtFirst(const QString& heading) const {
  const bool inTab = !m_tab.isEmpty() && (heading == m_tab || heading.startsWith(m_tab + QLatin1Char('/')));
  return m_remembered.value(heading, inTab);
}

bool ShortcutDialog::commandOpen(const QTreeWidgetItem* command, bool byDefault) const {
  const QString key = foldKey(command);
  return m_folds.value(key, m_remembered.value(key, byDefault));
}

void ShortcutDialog::foldedByUser(const QString& key, bool open) {
  m_folds.insert(key, open);
  if (!m_rememberFolds->isChecked()) return;
  m_remembered.insert(key, open);
  // This row alone: another design's window may have saved others since.
  QHash<QString, bool> folds = savedFolds();
  folds.insert(key, open);
  saveFolds(folds);
}

void ShortcutDialog::rememberFoldsNow() {
  QHash<QString, bool> folds = savedFolds();
  // The rows not listed now, by what is known of them.
  folds.insert(m_remembered);
  folds.insert(m_folds);
  // The headings a search has opened, as they are without it.
  const bool search = searching();
  for (auto it = m_headings.cbegin(); it != m_headings.cend(); ++it) {
    folds.insert(it.key(), search ? m_folds.value(it.key(), openAtFirst(it.key())) : it.value()->isExpanded());
  }
  for (const QTreeWidgetItem* command : std::as_const(m_items)) {
    if (command->childCount() > 0) folds.insert(foldKey(command), command->isExpanded());
  }
  m_remembered = folds;
  saveFolds(folds);
}

void ShortcutDialog::rememberFoldsChanged(bool on) {
  QSettings settings;
  settings.setValue(QLatin1String(kRememberSetting), on);
  if (on) {
    rememberFoldsNow();
  } else {
    // m_remembered stays: the rows of this window do not move.
    settings.remove(QLatin1String(kExpandedSetting));
    settings.remove(QLatin1String(kCollapsedSetting));
  }
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts remember expanded rows: %1")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
}

void ShortcutDialog::foldHeadings() {
  if (m_headings.isEmpty()) return;
  const QScopedValueRollback<bool> folding(m_folding, true);
  // The row selected stays in sight, unless the user folds its heading: one
  // found by the search and chosen is not lost when the search is cleared.
  QSet<const QTreeWidgetItem*> kept;
  const QTreeWidgetItem* current = m_tree->currentItem();
  if (current != nullptr && !isHeading(current) && !current->isHidden() && !commandOf(current)->isHidden()) {
    for (const QTreeWidgetItem* over = current->parent(); over != nullptr; over = over->parent()) kept.insert(over);
  }
  const bool open = searching();
  for (auto it = m_headings.cbegin(); it != m_headings.cend(); ++it) {
    const bool first = kept.contains(it.value()) || openAtFirst(it.key());
    it.value()->setExpanded(open || m_folds.value(it.key(), first));
  }
}

void ShortcutDialog::reveal(QTreeWidgetItem* item) {
  const QScopedValueRollback<bool> folding(m_folding, true);
  for (QTreeWidgetItem* over = item->parent(); over != nullptr; over = over->parent()) {
    if (isHeading(over) && !m_folds.value(foldKey(over), true)) m_folds.remove(foldKey(over));
    over->setExpanded(true);
  }
}

void ShortcutDialog::showSortIndicator() {
  const QSignalBlocker blocker(m_tree->header());
  m_tree->header()->setSortIndicator(m_sort == ShortcutSort::None ? -1 : kCommandColumn,
                                     m_sort == ShortcutSort::Descending ? Qt::DescendingOrder : Qt::AscendingOrder);
}

void ShortcutDialog::sortBy(int section, Qt::SortOrder order) {
  if (section > kCommandColumn) {
    showSortIndicator();
    return;
  }
  m_sort = section < 0                    ? ShortcutSort::None
           : order == Qt::AscendingOrder ? ShortcutSort::Ascending
                                         : ShortcutSort::Descending;
  const QString saved = m_sort == ShortcutSort::Ascending    ? QStringLiteral("ascending")
                        : m_sort == ShortcutSort::Descending ? QStringLiteral("descending")
                                                             : QStringLiteral("none");
  QSettings().setValue(QLatin1String(kSortSetting), saved);
  build();
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts sorted: %1 (%2)").arg(saved, shownRows(6));
  logHeadings();
}

void ShortcutDialog::showFilterChanged() {
  QSettings().setValue(QLatin1String(kShowSetting), m_showFilter->currentData().toString());
  filter();
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts show: %1 (%2)")
                            .arg(m_showFilter->currentText(), shownRows(6));
  logHeadings();
}

void ShortcutDialog::groupingChanged(bool on) {
  QSettings().setValue(QLatin1String(kGroupSetting), on);
  build();
  if (on && m_rememberFolds->isChecked()) {
    // Remembered from a list without headings: the headings as they come.
    const QList<QString> known = savedFolds().keys();
    const bool headings = std::any_of(known.cbegin(), known.cend(), [](const QString& key) {
      return !key.startsWith(QLatin1String(kCommandFold));
    });
    if (!headings) rememberFoldsNow();
  }
  showTab();
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts group by toolbar: %1 (%2)")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"), shownRows(6));
  logHeadings();
}

void ShortcutDialog::showAllCommands() {
  if (m_showFilter->currentIndex() == 0) return;
  {
    const QSignalBlocker blocker(m_showFilter);
    m_showFilter->setCurrentIndex(0);
  }
  filter();
}

void ShortcutDialog::logHeadings() const {
  if (m_headings.isEmpty()) return;
  QStringList tabs;
  for (int i = 0; i < m_tree->topLevelItemCount(); ++i) {
    const QTreeWidgetItem* tab = m_tree->topLevelItem(i);
    if (tab->isHidden()) continue;
    QStringList groups;
    for (int g = 0; g < tab->childCount(); ++g) {
      const QTreeWidgetItem* group = tab->child(g);
      if (isHeading(group) && !group->isHidden()) groups.append(group->text(kCommandColumn));
    }
    tabs.append(groups.isEmpty() ? tab->text(kCommandColumn)
                                 : QStringLiteral("%1 (%2)").arg(tab->text(kCommandColumn),
                                                                 groups.join(QStringLiteral(", "))));
  }
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts headings: %1").arg(tabs.join(QStringLiteral("; ")));
}

void ShortcutDialog::changeKey(QTreeWidgetItem* item, const QKeySequence& key) {
  if (item == nullptr || isReserved(item) || isHeading(item) || isLocked(item)) return;
  const ContextShortcuts now = keysOf(item);
  const bool same = std::all_of(now.cbegin(), now.cend(), [&key](const QKeySequence& own) { return own == key; });
  if (m_shownSet != 0 || same) {
    setKey(item, key);
    return;
  }
  // MitCad Default stays as it is: the change goes into a copy. Asked for
  // once the recorder has closed; the rows are made anew then.
  const QString id = idOf(item);
  const unsigned contexts = contextOf(item);
  QTimer::singleShot(0, this, [this, id, contexts, key] {
    if (m_shownSet != 0) return;
    if (!saveAs(tr("MitCad Default always keeps its own shortcuts. To change one, save them as a set of yours."))) {
      m_tree->setFocus(Qt::OtherFocusReason);
      return;
    }
    QTreeWidgetItem* row = m_items.value(id);
    for (int i = 0; row != nullptr && contextOf(row) != contexts && i < row->childCount(); ++i) {
      QTreeWidgetItem* child = row->child(i);
      if (!isReserved(child) && contextOf(child) == contexts) row = child;
    }
    setKey(row, key);
    // The rows were made anew: its headings opened again (mitcad#7315).
    if (row != nullptr) {
      reveal(row);
      m_tree->setCurrentItem(row);
    }
    m_tree->setFocus(Qt::OtherFocusReason);
  });
}

void ShortcutDialog::setKey(QTreeWidgetItem* item, const QKeySequence& key) {
  if (item == nullptr || isReserved(item) || isHeading(item) || isLocked(item)) return;
  const QString id = idOf(item);
  if (!m_keys.contains(id)) return;
  // The row's contexts only: a command's row all of them, a context's row
  // (or the one row of a single context shown) its own; the command's keys
  // may then differ, or match again.
  ContextShortcuts& keys = m_keys[id];
  const unsigned contexts = contextOf(item);
  for (auto it = keys.begin(); it != keys.end(); ++it) {
    if ((it.key() & contexts) != 0) it.value() = key;
  }
  m_edited.removeAll(id);
  m_edited.append(id);
  showKeys(id);
  QTreeWidgetItem* top = m_items.value(id);
  if (top != nullptr && top->childCount() > 0 && !sameEverywhere(keys)) {
    const QScopedValueRollback<bool> folding(m_folding, true); // not the user's choice
    top->setExpanded(true);
  }
  const QString name = top != nullptr ? top->text(kCommandColumn) : id;
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts key: %1 | %2 = %3")
                            .arg(name, item->text(kContextColumn), loggedKey(item));
  if (item != top && top != nullptr) logRow(top);
  QStringList all;
  for (auto it = keys.cbegin(); it != keys.cend(); ++it) {
    all.append(QStringLiteral("%1 %2").arg(shortcutContextName(it.key()),
                                           it.value().isEmpty() ? QStringLiteral("(none)")
                                                                : it.value().toString(QKeySequence::PortableText)));
  }
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts keys of %1: %2").arg(name, all.join(QStringLiteral(", ")));
  // A conflict put right loses its marks at once (mitcad#3804).
  updateConflicts();
  filter();
}

void ShortcutDialog::record(QTreeWidgetItem* item) {
  if (item == nullptr || item == m_recording || isHeading(item)) return;
  if (isReserved(item)) {
    // Enter, F2, a double-click or a click on the key: say why nothing
    // happens, at the row.
    const QString message = item->data(kCommandColumn, kReservedMessageRole).toString();
    const QRect cell = m_tree->visualItemRect(item);
    QToolTip::showText(m_tree->viewport()->mapToGlobal(cell.bottomLeft()), message, m_tree->viewport(), cell);
    const QTreeWidgetItem* command = commandOf(item);
    qDebug().noquote() << QStringLiteral("Keyboard Shortcuts reserved: %1 | %2")
                              .arg(command->text(kCommandColumn), logname::text(message));
    return;
  }
  if (isLocked(item)) {
    const QRect cell = m_tree->visualItemRect(item);
    QToolTip::showText(m_tree->viewport()->mapToGlobal(cell.bottomLeft()),
                       tr("Set by the organization's profile"), m_tree->viewport(), cell);
    qDebug().noquote() << QStringLiteral("Keyboard Shortcuts locked: %1").arg(idOf(item));
    return;
  }
  finishRecording(QKeySequence(), false, false);
  m_tree->setCurrentItem(item);
  m_recording = item;
  auto* recorder = new QKeySequenceEdit;
  recorder->setObjectName(QStringLiteral("shortcutRecorder"));
  // Up to three key combinations (mitcad#2095: G, L): the recording ends at
  // the third, or at Qt's pause after the last one.
  recorder->setMaximumSequenceLength(3);
  m_recorder = recorder;
  m_tree->setItemWidget(item, kShortcutColumn, recorder);
  // Esc and Return are the window's, never a key of a command: Return ends
  // the recording keeping what was recorded (G, L then Return gives G, L),
  // Esc cancels it and keeps the key the row had.
  recorder->installEventFilter(this);
  for (QWidget* child : recorder->findChildren<QWidget*>()) child->installEventFilter(this);
  connect(recorder, &QKeySequenceEdit::editingFinished, this, [this] {
    if (!m_recorder.isNull()) finishRecording(m_recorder->keySequence(), true, true);
  });
  recorder->setFocus(Qt::OtherFocusReason);
  const QTreeWidgetItem* top = m_items.value(idOf(item));
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts recording: %1 | %2")
                            .arg(top != nullptr ? top->text(kCommandColumn) : idOf(item), item->text(kContextColumn));
}

void ShortcutDialog::finishRecording(const QKeySequence& key, bool keep, bool refocus) {
  if (m_recorder.isNull()) {
    m_recording = nullptr;
    return;
  }
  QTreeWidgetItem* item = m_recording;
  m_recorder = nullptr;
  m_recording = nullptr;
  m_tree->removeItemWidget(item, kShortcutColumn); // deleted later
  const bool windowKey = key == QKeySequence(Qt::Key_Escape) || key == QKeySequence(Qt::Key_Return) ||
                         key == QKeySequence(Qt::Key_Enter);
  if (keep && !key.isEmpty() && !windowKey) {
    changeKey(item, key);
  } else {
    qDebug() << "Keyboard Shortcuts recording cancelled";
  }
  if (refocus) {
    m_tree->setCurrentItem(item);
    m_tree->setFocus(Qt::OtherFocusReason);
  }
}

bool ShortcutDialog::inRecorder(QObject* object) const {
  const auto* widget = qobject_cast<QWidget*>(object);
  return widget != nullptr && !m_recorder.isNull() && (widget == m_recorder || m_recorder->isAncestorOf(widget));
}

bool ShortcutDialog::eventFilter(QObject* watched, QEvent* event) {
  if (event->type() == QEvent::KeyPress) {
    const auto* key = static_cast<QKeyEvent*>(event);
    const bool plain = (key->modifiers() & ~Qt::KeypadModifier) == Qt::NoModifier;
    const bool enter = key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter;
#ifdef Q_OS_MACOS
    // QWidget advances to Save As in this dialog even in text-and-list mode.
    // Keep the chooser and search adjacent when the system skips buttons.
    if ((watched == m_setChooser || watched == m_search) &&
        QGuiApplication::styleHints()->tabFocusBehavior() != Qt::TabFocusAllControls) {
      if (watched == m_setChooser && key->key() == Qt::Key_Tab && plain) {
        m_search->setFocus(Qt::TabFocusReason);
        return true;
      }
      if (watched == m_search && key->key() == Qt::Key_Backtab &&
          key->modifiers() == Qt::ShiftModifier) {
        m_setChooser->setFocus(Qt::BacktabFocusReason);
        return true;
      }
    }
#endif
    if (watched == m_search && key->key() == Qt::Key_Down && plain) {
      if (QTreeWidgetItem* first = firstRow()) {
        m_tree->setCurrentItem(first);
        m_tree->setFocus(Qt::OtherFocusReason);
        return true;
      }
    } else if (watched == m_tree && m_recorder.isNull() && plain && (enter || key->key() == Qt::Key_F2)) {
      record(m_tree->currentItem());
      return true;
    } else if (inRecorder(watched) && (enter || key->key() == Qt::Key_Escape)) {
      if (enter && !m_recorder.isNull() && !m_recorder->keySequence().isEmpty()) {
        qDebug().noquote() << QStringLiteral("Keyboard Shortcuts recording ended by Enter");
        finishRecording(m_recorder->keySequence(), true, true);
      } else {
        finishRecording(QKeySequence(), false, true);
      }
      return true;
    }
  }
  return QDialog::eventFilter(watched, event);
}

QTreeWidgetItem* ShortcutDialog::itemFor(const QString& id, unsigned context) const {
  QTreeWidgetItem* top = m_items.value(id);
  if (top == nullptr) return nullptr;
  for (int i = 0; i < top->childCount(); ++i) {
    if (!isReserved(top->child(i)) && (contextOf(top->child(i)) & context) != 0) return top->child(i);
  }
  return (contextOf(top) & context) != 0 ? top : nullptr;
}

QString ShortcutDialog::idOf(const QTreeWidgetItem* item) const {
  return item != nullptr ? item->data(kCommandColumn, Qt::UserRole).toString() : QString();
}

unsigned ShortcutDialog::contextOf(const QTreeWidgetItem* item) const {
  return item != nullptr ? item->data(kCommandColumn, kContextsRole).toUInt() : 0u;
}

QString ShortcutDialog::loggedKey(const QTreeWidgetItem* item) const {
  if (isReserved(item)) {
    return QStringLiteral("%1 (reserved)").arg(item->data(kCommandColumn, kReservedKeysRole).toString());
  }
  const ContextShortcuts keys = keysOf(item);
  if (item == nullptr || keys.isEmpty()) return QString();
  if (!sameEverywhere(keys)) return QStringLiteral("Varies");
  const QKeySequence key = keys.first();
  return key.isEmpty() ? QStringLiteral("(none)") : key.toString(QKeySequence::PortableText);
}

void ShortcutDialog::logRow(const QTreeWidgetItem* item) const {
  if (item == nullptr) return;
  if (isHeading(item)) {
    qDebug().noquote() << QStringLiteral("Keyboard Shortcuts heading: %1").arg(item->text(kCommandColumn));
    return;
  }
  const QTreeWidgetItem* top = commandOf(item);
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts row: %1 | %2 | %3")
                            .arg(top->text(kCommandColumn), item->text(kContextColumn), loggedKey(item));
  const QStringList conflicts = item->data(kCommandColumn, kConflictRole).toStringList();
  if (!conflicts.isEmpty()) {
    // The row's tooltip and accessible description (mitcad#3804).
    qDebug().noquote() << QStringLiteral("Keyboard Shortcuts row conflict: %1")
                              .arg(item->data(kShortcutColumn, Qt::AccessibleDescriptionRole).toString());
  }
}

void ShortcutDialog::showConflict(const ShortcutConflict& conflict) {
  // The row to change: the command changed here last, else the second.
  QString id;
  for (const ShortcutBinding* binding : {&conflict.first, &conflict.second}) {
    if (binding->fixed || !m_keys.contains(binding->id)) continue;
    if (id.isEmpty() || m_edited.lastIndexOf(binding->id) >= m_edited.lastIndexOf(id)) id = binding->id;
  }
  if (id.isEmpty()) return;
  unsigned contexts = 0;
  const ContextShortcuts keys = m_keys.value(id);
  for (auto it = keys.cbegin(); it != keys.cend(); ++it) contexts |= it.key();
  const QList<unsigned> meet = shortcutContextList(conflict.contexts & contexts);
  const unsigned context = meet.isEmpty() ? contexts : meet.front();
  QTreeWidgetItem* item = itemFor(id, context);
  if (item == nullptr || item->isHidden() || (item->parent() != nullptr && item->parent()->isHidden())) {
    // Not shown under the filters: all of them shown again (the rows are
    // made again for all contexts).
    showAllCommands();
    m_search->clear();
    m_contextFilter->setCurrentIndex(0);
    item = itemFor(id, context);
  }
  if (item == nullptr) return;
  reveal(item);
  m_tree->setCurrentItem(item);
  m_tree->scrollToItem(item);
  m_tree->setFocus(Qt::OtherFocusReason);
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts conflict at: %1 | %2")
                            .arg(m_items.value(id)->text(kCommandColumn), item->text(kContextColumn));
}

void ShortcutDialog::updateConflicts() {
  m_conflicts = m_registry.shortcutConflicts(m_keys);
  // Each command's conflicts, by their place in m_conflicts; a reserved
  // key's side has no row to mark (its read-only row stays as it is).
  QHash<QString, QList<qsizetype>> byCommand;
  QStringList words;
  for (qsizetype i = 0; i < m_conflicts.size(); ++i) {
    const ShortcutConflict& conflict = m_conflicts.at(i);
    for (const ShortcutBinding* binding : {&conflict.first, &conflict.second}) {
      if (!binding->fixed && !byCommand.value(binding->id).contains(i)) byCommand[binding->id].append(i);
    }
    const QString text = conflict.description();
    if (!words.contains(text)) words.append(text);
  }
  // The error colour on the key, and the error icon beside it: a conflict
  // is never told by its colour alone (docs/ui-conventions.md, "Messages
  // and severity").
  const QBrush error(themeColor(ColorRole::ErrorText, m_tree->palette()));
  const QIcon mark = noticeIcon(NoticeLevel::Error);
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    QTreeWidgetItem* row = *it;
    if (isReserved(row) || isHeading(row)) continue;
    const unsigned contexts = contextOf(row);
    QStringList rowWords;
    QStringList rowKeys;
    for (const qsizetype index : byCommand.value(idOf(row))) {
      const ShortcutConflict& conflict = m_conflicts.at(index);
      // Only where the keys meet: a command's 3D view row stays unmarked
      // when its key clashes in a sketch alone.
      if ((conflict.contexts & contexts) == 0) continue;
      const QString text = conflict.description();
      if (!rowWords.contains(text)) rowWords.append(text);
      for (const QKeySequence& key : {conflict.keys, conflict.otherKeys}) {
        const QString portable = key.toString(QKeySequence::PortableText);
        if (!key.isEmpty() && !rowKeys.contains(portable)) rowKeys.append(portable);
      }
    }
    const bool clash = !rowWords.isEmpty();
    const bool locked = isLocked(row);
    QStringList tips = rowWords;
    if (locked) tips.append(tr("Set by the organization's profile"));
    const QString tip = tips.join(QLatin1Char('\n'));
    row->setData(kCommandColumn, kConflictRole, rowWords);
    row->setData(kCommandColumn, kConflictKeysRole, rowKeys);
    row->setIcon(kShortcutColumn, clash ? mark : QIcon());
    row->setData(kShortcutColumn, Qt::ForegroundRole,
                 clash    ? QVariant(error)
                 : locked ? QVariant(palette().brush(QPalette::Disabled, QPalette::Text))
                          : QVariant());
    for (int column = 0; column < m_tree->columnCount(); ++column) row->setToolTip(column, tip);
    row->setData(kShortcutColumn, Qt::AccessibleDescriptionRole,
                 clash ? QVariant(tr("Conflict: %1").arg(rowWords.join(QLatin1Char(' ')))) : QVariant());
  }
  // The message above the rows: the saved keys' conflicts, which keep
  // their keys disabled, or those of the keys changed here, which OK
  // refuses.
  m_warning->setVisible(!words.isEmpty());
  if (!words.isEmpty()) {
    const QString list = words.join(QLatin1Char('\n'));
    const bool inUse = m_sets.at(m_shownSet).name == m_savedSets.selected();
    m_warning->setText(inUse && m_edited.isEmpty() && !m_registry.shortcutWarnings().isEmpty()
                           ? tr("Some saved shortcuts conflict and are disabled. The commands remain in menus. "
                                "Change these bindings or restore defaults:\n%1")
                                 .arg(list)
                           : tr("These shortcuts conflict. Change one shortcut of each conflict before you click "
                                "Apply or OK:\n%1")
                                 .arg(list));
  }
  if (m_apply != nullptr) m_apply->setEnabled(hasPendingEdits());
  const QString logged = words.isEmpty() ? QStringLiteral("none")
                                         : QStringLiteral("%1: %2").arg(words.size()).arg(words.join(QStringLiteral(" | ")));
  if (logged != m_loggedConflicts) {
    m_loggedConflicts = logged;
    qDebug().noquote() << QStringLiteral("Keyboard Shortcuts marked conflicts: %1").arg(logged);
  }
}

QString ShortcutDialog::shownRows(qsizetype most) const {
  QStringList names;
  for (const QTreeWidgetItem* top : commandRows()) {
    if (top->isHidden()) continue;
    if (most > 0 && names.size() == most) {
      names.append(QStringLiteral("…"));
      break;
    }
    names.append(top->text(kCommandColumn));
  }
  return names.isEmpty() ? QStringLiteral("none") : names.join(QStringLiteral(", "));
}

void ShortcutDialog::showConflicts(const QKeySequence& key, unsigned context) {
  finishRecording(QKeySequence(), false, false);
  showAllCommands();
  m_conflictFilter->setChecked(true);
  const int index = m_contextFilter->findData(context);
  m_contextFilter->setCurrentIndex(index >= 0 ? index : 0);
  m_search->setText(keyText(key));
  QTreeWidgetItem* first = nullptr;
  for (QTreeWidgetItem* row : commandRows()) {
    if (first == nullptr && !row->isHidden()) first = row;
  }
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts showing conflicts of %1 in %2: %3")
                            .arg(key.toString(QKeySequence::PortableText), m_contextFilter->currentText(), shownRows());
  if (first == nullptr) return;
  m_tree->setCurrentItem(first);
  m_tree->scrollToItem(first);
  m_tree->setFocus(Qt::OtherFocusReason);
}

bool ShortcutDialog::hasPendingEdits() const {
  if (m_shownSet < 0) return false;
  if (m_sets.at(m_shownSet).name != m_savedSets.selected()) return true;
  // The set shown has its edits in the rows until keepEdits().
  if (m_keys != m_sets.at(m_shownSet).saved) return true;
  return std::any_of(m_sets.cbegin(), m_sets.cend(), [this](const EditedSet& set) {
    return &set == &m_sets.at(m_shownSet) ? set.added : set.changed();
  });
}

QSet<QString> ShortcutDialog::takeSavedKeys(EditedSet& set) const {
  QSet<QString> changed;
  if (!set.read) return changed; // read once it is shown
  const QHash<QString, ContextShortcuts> now = m_registry.shortcutsOf(set.from);
  for (auto it = now.cbegin(); it != now.cend(); ++it) {
    const QString& id = it.key();
    const ContextShortcuts& theirs = it.value();
    ContextShortcuts& mine = set.keys[id];
    const ContextShortcuts before = std::exchange(set.saved[id], theirs);
    const ContextShortcuts shown = mine;
    if (m_locked.contains(id)) {
      mine = theirs; // the organization's
    } else {
      for (auto key = theirs.cbegin(); key != theirs.cend(); ++key) {
        if (before.value(key.key()) == key.value()) continue; // not changed there
        if (mine.value(key.key()) == before.value(key.key())) {
          mine.insert(key.key(), key.value());
        } else if (mine.value(key.key()) != key.value()) {
          set.elsewhere.insert(id);
        }
      }
    }
    if (mine == theirs) {
      set.edited.removeAll(id);
      set.elsewhere.remove(id);
    }
    if (mine != shown) changed.insert(id);
  }
  return changed;
}

void ShortcutDialog::takeSavedChanges() {
  if (m_saving || m_shownSet < 0) return;
  const bool follows = !hasPendingEdits() && m_recorder.isNull();
  keepEdits();
  const ShortcutSets now = m_registry.shortcutSets();
  const QSet<QString> lockedBefore = std::exchange(m_locked, QSet<QString>());
  for (const auto& def : m_registry.commands()) {
    if (m_registry.shortcutLocked(def->id)) m_locked.insert(def->id);
  }
  for (int i = 0; i < m_sets.size(); ++i) {
    EditedSet& set = m_sets[i];
    // One the settings lost meanwhile is as one made here: saved again with
    // the next save.
    if (!set.name.isEmpty() && !now.names().contains(set.name)) set.added = true;
    // A set made here whose name another window has used since: its own one,
    // under another name.
    if (!set.added || shortcutSetNameProblem(set.name, now.names()) != ShortcutSetNameProblem::Taken) continue;
    QStringList taken = now.names();
    for (const EditedSet& other : std::as_const(m_sets)) taken.append(other.name);
    const QString name = freeShortcutSetName(set.name, taken);
    qDebug().noquote() << QStringLiteral("Keyboard Shortcuts set renamed: %1 is %2")
                              .arg(logname::text(set.name), logname::text(name));
    set.name = name;
    m_setChooser->setItemText(i, name);
  }
  for (const ShortcutSet& theirs : now.all()) {
    const auto own = std::find_if(m_sets.begin(), m_sets.end(),
                                  [&theirs](const EditedSet& set) { return set.name == theirs.name; });
    if (own == m_sets.end()) {
      EditedSet added;
      added.name = theirs.name;
      added.from = theirs.keys;
      m_sets.append(added);
      const QSignalBlocker quiet(m_setChooser);
      m_setChooser->addItem(added.name);
      continue;
    }
    own->from = theirs.keys;
  }
  // The rows shown whose key changed, or its lock.
  QSet<QString> changed = (lockedBefore - m_locked) + (m_locked - lockedBefore);
  for (int i = 0; i < m_sets.size(); ++i) {
    const QSet<QString> keys = takeSavedKeys(m_sets[i]);
    if (i == m_shownSet) changed += keys;
  }
  const bool same = changed.isEmpty() && now.names() == m_savedSets.names() && now.selected() == m_savedSets.selected();
  m_savedSets = now;
  m_keys = m_sets.at(m_shownSet).keys;
  m_edited = m_sets.at(m_shownSet).edited;
  if (same) return;
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts changed in another window: %1 shown").arg(changed.size());
  const int used = static_cast<int>(now.names().indexOf(now.selected()));
  const QString wanted = used < 0 ? QString() : now.selected();
  for (int i = 0; follows && i < m_sets.size(); ++i) {
    if (m_sets.at(i).name != wanted || i == m_shownSet) continue;
    showSet(i); // the rows made anew
    return;
  }
  refreshRows(changed);
}

void ShortcutDialog::refreshRows(const QSet<QString>& ids) {
  for (const QString& id : ids) showKeys(id);
  updateConflicts();
  if (!ids.isEmpty()) filter();
}

bool ShortcutDialog::save() {
  finishRecording(QKeySequence(), false, false);
  takeSavedChanges();
  keepEdits();
  // The set to use first, then the others changed here: one that conflicts
  // is shown, with the row to change, and nothing is saved.
  QList<int> checked{m_shownSet};
  for (int i = 0; i < m_sets.size(); ++i) {
    if (i != m_shownSet && m_sets.at(i).changed()) checked.append(i);
  }
  for (const int index : std::as_const(checked)) {
    const auto conflicts = m_registry.shortcutConflicts(m_sets.at(index).keys);
    if (conflicts.isEmpty()) continue;
    QString message = conflicts.front().description();
    qDebug().noquote() << QStringLiteral("Keyboard Shortcuts conflict: %1").arg(logname::text(message));
    if (index != m_shownSet) {
      message = tr("The shortcut set “%1” has a conflict. %2").arg(m_sets.at(index).name, message);
      showSet(index);
    }
    showConflict(conflicts.front());
    sheetWarning(this, windowTitle(), message);
    return false;
  }
  // Changed here and in another window since: whose key it is to be.
  QStringList names;
  for (const EditedSet& set : std::as_const(m_sets)) {
    for (const QString& id : set.elsewhere) {
      const CommandDef* def = m_registry.find(id);
      const QString command = def != nullptr ? m_registry.shortcutName(*def) : QString();
      if (!command.isEmpty() && !names.contains(command)) names.append(command);
    }
  }
  if (!names.isEmpty()) {
    names.sort(Qt::CaseInsensitive);
    qDebug().noquote() << QStringLiteral("Keyboard Shortcuts changed elsewhere too: %1").arg(names.join(QStringLiteral(", ")));
    const QPointer<ShortcutDialog> self(this);
    const auto answer = sheetQuestion(this, windowTitle(),
                                      tr("Another window has also changed the shortcuts of these commands: %1.\n\n"
                                         "Do you want to replace those changes with yours?")
                                          .arg(names.join(QStringLiteral(", "))),
                                      QMessageBox::Yes | QMessageBox::No, QMessageBox::No);
    if (self.isNull() || answer != QMessageBox::Yes) return false;
    for (EditedSet& set : m_sets) set.elsewhere.clear();
    return save(); // what came while it was asked is read and checked too
  }
  ShortcutSets sets = m_savedSets;
  for (const EditedSet& set : std::as_const(m_sets)) {
    if (!set.name.isEmpty() && set.changed()) sets.put(set.name, m_registry.changedShortcuts(set.from, set.keys));
  }
  const QString name = m_sets.at(m_shownSet).name;
  sets.select(name);
  {
    const QScopedValueRollback<bool> saving(m_saving, true);
    m_registry.setShortcutSets(sets);
  }
  // What is saved is where the next edits start, and what Cancel leaves.
  m_savedSets = m_registry.shortcutSets();
  for (EditedSet& set : m_sets) {
    set.from = m_savedSets.keys(set.name);
    set.added = false;
    set.edited.clear();
    if (!set.read) continue;
    set.saved = m_registry.shortcutsOf(set.from);
    set.keys = set.saved;
  }
  const QHash<QString, ContextShortcuts> before = std::exchange(m_keys, m_sets.at(m_shownSet).keys);
  m_edited.clear();
  QSet<QString> changed; // a default key that gives way, or comes back
  for (auto it = m_keys.cbegin(); it != m_keys.cend(); ++it) {
    if (before.value(it.key()) != it.value()) changed.insert(it.key());
  }
  refreshRows(changed);
  qDebug().noquote() << QStringLiteral("Keyboard Shortcuts set in use: %1")
                            .arg(name.isEmpty() ? QStringLiteral("MitCad Default") : logname::text(name));
  qDebug() << "Keyboard Shortcuts saved";
  emit keysSaved();
  return true;
}

bool ShortcutDialog::apply() {
  if (!save()) return false;
  qDebug() << "Keyboard Shortcuts applied, still open";
  return true;
}

void ShortcutDialog::accept() {
  if (save()) QDialog::accept();
}

bool ShortcutDialog::event(QEvent* event) {
  // Switched meanwhile in another design's window.
  if (event->type() == QEvent::WindowActivate && m_rememberFolds != nullptr) {
    const QSignalBlocker quiet(m_rememberFolds);
    m_rememberFolds->setChecked(foldsRemembered());
  }
#ifdef Q_OS_MACOS
  // The system's menu bar would run its command for a key pressed here
  // (mitcad#7828); Qt asks the window with the keyboard first. The keys with
  // Command stay the menu bar's, and Delete the rows' own.
  if (event->type() == QEvent::ShortcutOverride) {
    const auto* key = static_cast<QKeyEvent*>(event);
    const bool rows = key->key() == Qt::Key_Delete || key->key() == Qt::Key_Backspace;
    if (!rows && (key->modifiers() & Qt::ControlModifier) == Qt::NoModifier) {
      event->accept();
      return true;
    }
  }
#endif
  return QDialog::event(event);
}

void ShortcutDialog::changeEvent(QEvent* event) {
  QDialog::changeEvent(event);
  // Another theme while it is open: the rows have its colours and icons.
  if (event->type() != QEvent::PaletteChange || !isVisible() || m_recolouring) return;
  m_recolouring = true;
  QTimer::singleShot(0, this, [this] {
    m_recolouring = false;
    if (m_recorder.isNull()) build();
  });
}

} // namespace mitcad
