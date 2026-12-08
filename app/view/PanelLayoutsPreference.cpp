// SPDX-License-Identifier: MIT
#include "view/PanelLayoutsPreference.hpp"

#include "MainWindow.hpp"
#include "WindowManager.hpp"
#include "framework/Dialogs.hpp"
#include "framework/PanelLayouts.hpp"

#include <QCoreApplication>
#include <QGridLayout>
#include <QHBoxLayout>
#include <QListWidget>
#include <QListWidgetItem>
#include <QPushButton>
#include <QSettings>
#include <QWidget>
#include <QtLogging>

#include <algorithm>

namespace mitcad {
namespace {

class PanelLayoutsEditor final : public QWidget {
  Q_DECLARE_TR_FUNCTIONS(PanelLayoutsEditor)

public:
  explicit PanelLayoutsEditor(QWidget* parent) : QWidget(parent) {
    setObjectName(QStringLiteral("panelLayouts"));
    auto* row = new QHBoxLayout(this);
    row->setContentsMargins(0, 0, 0, 0);
    m_list = new QListWidget;
    m_list->setObjectName(QStringLiteral("panelLayoutList"));
    m_list->setAccessibleName(tr("Panel layouts"));
    m_list->setToolTip(tr("Captured arrangements of the Docked panels; new designs start with the default"));
    m_list->setSelectionMode(QAbstractItemView::SingleSelection);
    // Four rows high: the page stays within a 1366 x 768 screen.
    m_list->setMaximumHeight(m_list->fontMetrics().height() * 4 + 4 * m_list->spacing() + 2 * m_list->frameWidth() + 8);
    row->addWidget(m_list, 1);
    // No mnemonics: every letter of these labels is taken on this page.
    auto* buttons = new QGridLayout;
    buttons->setContentsMargins(0, 0, 0, 0);
    m_capture = button(QStringLiteral("panelLayoutCapture"), tr("Capture…"),
                       tr("Captures the Docked panels of the design you work in, floating panels on any screen too"));
    m_apply = button(QStringLiteral("panelLayoutApply"), tr("Apply"),
                     tr("Gives the design you work in the chosen panel layout"));
    m_default = button(QStringLiteral("panelLayoutDefault"), tr("Set as Default"),
                       tr("New designs, and saved ones without their own arrangement, start with it"));
    m_rename = button(QStringLiteral("panelLayoutRename"), tr("Rename…"), tr("Renames the chosen panel layout"));
    m_up = button(QStringLiteral("panelLayoutUp"), tr("Move Up"), tr("Moves the chosen panel layout up the list"));
    m_down = button(QStringLiteral("panelLayoutDown"), tr("Move Down"),
                    tr("Moves the chosen panel layout down the list"));
    m_remove = button(QStringLiteral("panelLayoutRemove"), tr("Remove"),
                      tr("Removes the chosen panel layout; designs that keep their own arrangement keep it"));
    buttons->addWidget(m_capture, 0, 0);
    buttons->addWidget(m_apply, 0, 1);
    buttons->addWidget(m_default, 0, 2);
    buttons->addWidget(m_rename, 1, 0);
    buttons->addWidget(m_up, 1, 1);
    buttons->addWidget(m_down, 1, 2);
    buttons->addWidget(m_remove, 2, 0);
    buttons->setRowStretch(3, 1);
    row->addLayout(buttons);
    connect(m_list, &QListWidget::currentRowChanged, this, [this] { updateButtons(); });
    connect(m_capture, &QPushButton::clicked, this, [this] { capture(); });
    connect(m_apply, &QPushButton::clicked, this, [this] { apply(); });
    connect(m_default, &QPushButton::clicked, this, [this] { toggleDefault(); });
    connect(m_rename, &QPushButton::clicked, this, [this] { rename(); });
    connect(m_up, &QPushButton::clicked, this, [this] { move(-1); });
    connect(m_down, &QPushButton::clicked, this, [this] { move(1); });
    connect(m_remove, &QPushButton::clicked, this, [this] { remove(); });
    reload(QString());
  }

private:
  QPushButton* button(const QString& name, const QString& text, const QString& tip) {
    auto* push = new QPushButton(text);
    push->setObjectName(name);
    push->setToolTip(tip);
    push->setAutoDefault(false);
    return push;
  }

  // The design worked in: the active window's, where it keeps its docks.
  static MainWindow* designWindow() {
    WindowManager* manager = WindowManager::instance();
    MainWindow* window = manager != nullptr ? manager->activeWindow() : nullptr;
    return window != nullptr && !window->usesNativeUi() ? window : nullptr;
  }

  QString chosenId() const {
    const QListWidgetItem* item = m_list->currentItem();
    return item != nullptr ? item->data(Qt::UserRole).toString() : QString();
  }

  void reload(const QString& select) {
    const QSettings settings;
    const QList<PanelLayout> layouts = savedPanelLayouts(settings);
    const QString chosen = defaultPanelLayoutId(settings);
    const QString keep = select.isEmpty() ? chosenId() : select;
    m_list->clear();
    int row = layouts.isEmpty() ? -1 : 0;
    for (int index = 0; index < layouts.size(); ++index) {
      const PanelLayout& layout = layouts.at(index);
      // The default named in words, not by a mark alone.
      auto* item = new QListWidgetItem(layout.id == chosen ? tr("%1 (default)").arg(layout.name) : layout.name);
      item->setData(Qt::UserRole, layout.id);
      m_list->addItem(item);
      if (layout.id == keep) {
        row = index;
      }
    }
    m_list->setCurrentRow(row);
    updateButtons();
  }

  void updateButtons() {
    const QSettings settings;
    const QString id = chosenId();
    const int row = m_list->currentRow();
    const bool any = !id.isEmpty();
    MainWindow* window = designWindow();
    m_capture->setEnabled(window != nullptr);
    m_apply->setEnabled(any && window != nullptr && window->hasDesign());
    const bool isDefault = any && id == defaultPanelLayoutId(settings);
    m_default->setText(isDefault ? tr("Clear Default") : tr("Set as Default"));
    m_default->setToolTip(isDefault ? tr("New designs start with the Docked layout's own arrangement again")
                                    : tr("New designs, and saved ones without their own arrangement, start with it"));
    m_default->setEnabled(any);
    m_rename->setEnabled(any);
    m_up->setEnabled(any && row > 0);
    m_down->setEnabled(any && row >= 0 && row + 1 < m_list->count());
    m_remove->setEnabled(any);
  }

  static void logList() {
    qDebug().noquote() << QStringLiteral("Panel layouts: %1").arg(panelLayoutsDescription(QSettings()));
  }

  void capture() {
    MainWindow* window = designWindow();
    if (window == nullptr) {
      return;
    }
    QString suggested;
    {
      const QSettings settings;
      suggested = uniquePanelLayoutName(settings, tr("Panel layout"));
    }
    bool accepted = false;
    const QString name = dialogText(this, tr("Capture Panel Layout"), tr("Name:"), suggested, &accepted);
    if (!accepted || name.simplified().isEmpty()) {
      return;
    }
    // The window may have gone while the name was asked.
    window = designWindow();
    if (window == nullptr) {
      return;
    }
    const DesignPanelLayout captured = window->capturePanelLayout();
    if (!captured.valid()) {
      qWarning().noquote() << QStringLiteral("Panel layout not captured: the design keeps no Docked panels");
      return;
    }
    QString id;
    {
      QSettings settings;
      id = addPanelLayout(settings, name, captured.kept, captured.shapes);
    }
    reload(id);
    logList();
  }

  void apply() {
    MainWindow* window = designWindow();
    const QString id = chosenId();
    if (window == nullptr || id.isEmpty()) {
      return;
    }
    const PanelLayout layout = savedPanelLayout(QSettings(), id);
    if (layout.valid()) {
      window->applyPanelLayout(layout);
    }
  }

  void toggleDefault() {
    const QString id = chosenId();
    if (id.isEmpty()) {
      return;
    }
    {
      QSettings settings;
      setDefaultPanelLayout(settings, id == defaultPanelLayoutId(settings) ? QString() : id);
    }
    reload(id);
    logList();
  }

  void rename() {
    const QString id = chosenId();
    const PanelLayout layout = savedPanelLayout(QSettings(), id);
    if (!layout.valid()) {
      return;
    }
    bool accepted = false;
    const QString name = dialogText(this, tr("Rename Panel Layout"), tr("Name:"), layout.name, &accepted);
    if (!accepted) {
      return;
    }
    bool renamed = false;
    {
      QSettings settings;
      renamed = renamePanelLayout(settings, id, name);
    }
    if (renamed) {
      reload(id);
      logList();
    }
  }

  void move(int delta) {
    const QString id = chosenId();
    bool moved = false;
    {
      QSettings settings;
      moved = movePanelLayout(settings, id, delta);
    }
    if (moved) {
      reload(id);
      logList();
    }
  }

  void remove() {
    const QString id = chosenId();
    const int row = m_list->currentRow();
    bool removed = false;
    {
      QSettings settings;
      removed = removePanelLayout(settings, id);
    }
    if (!removed) {
      return;
    }
    reload(QString());
    // The row that took its place chosen, else the one before it.
    m_list->setCurrentRow(std::min(row, m_list->count() - 1));
    logList();
  }

  QListWidget* m_list = nullptr;
  QPushButton* m_capture = nullptr;
  QPushButton* m_apply = nullptr;
  QPushButton* m_default = nullptr;
  QPushButton* m_rename = nullptr;
  QPushButton* m_up = nullptr;
  QPushButton* m_down = nullptr;
  QPushButton* m_remove = nullptr;
};

} // namespace

QWidget* createPanelLayoutsEditor(QWidget* parent) { return new PanelLayoutsEditor(parent); }

} // namespace mitcad
