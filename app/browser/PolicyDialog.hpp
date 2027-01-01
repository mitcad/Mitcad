// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QSize>
#include <QString>
#include <QVector>

#include "../framework/FitToScreen.hpp"

class QCheckBox;
class QComboBox;
class QEvent;
class QLabel;
class QPushButton;
class QResizeEvent;
class QShowEvent;

namespace mitcad {

// Design Policy (mitcad#220): a component's (or the root's) seven
// settings, each with what it means in words (incoming and outgoing links
// told apart), the Assembly, Part and Defaults presets, and next to each
// blocked setting how many objects break it, a button that lists them.
// Counts follow the settings as edited (the model's `policy` query with
// the proposed policy); nothing changes until OK, which the caller turns
// into one `set_policy` command. Changing a policy changes no content.
// Drawing Only (mitcad#5815): its preset button and the Drawings only box
// (`drawing_only`, no model geometry whatever the containment settings say).
// With `presetChecks` (mitcad#3547: opened from the Browser Root's preset
// icon) a preset that what the owner holds now would break (the `policy`
// query's `presets` conflicts: a Component root that holds components, an
// Assembly root with sketches of its own) is unavailable, its button
// disabled and the reason in words below the buttons; the settings stay
// editable under the owner's usual rules.
//
// Own presets (mitcad#4973): the Own preset list applies one (the user's
// own and those the project's design policy stores); Save as Preset… keeps
// the settings as edited under a name, Rename… and Delete change the
// user's own. Under an enforced design policy of the project the root's
// presets it does not allow are unavailable, and settings it would refuse
// say why below them with OK disabled.
class PolicyDialog : public QDialog {
  Q_OBJECT

public:
  using Query = std::function<QJsonObject(const QJsonObject&)>;
  PolicyDialog(Query query, const QString& component, QWidget* parent = nullptr, bool presetChecks = false);

  // Why a preset does not fit the owner's present contents (mitcad#3547),
  // from one entry of the `policy` query's `presets`: "" when it fits.
  static QString conflictText(const QJsonObject& preset);

  // The settings as edited: the `policy` object of set_policy.
  QJsonObject policy() const;
  // Whether they differ from the component's.
  bool changed() const;

protected:
  bool event(QEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;
  void showEvent(QShowEvent* event) override;

private:
  struct Row {
    QString key;
    QCheckBox* box = nullptr;
    QLabel* explanation = nullptr;
    QPushButton* count = nullptr;
    QJsonArray items;
  };

  void applyPreset(const QString& preset);
  void refresh();
  void showItems(int row);
  // Own presets (mitcad#4973): the list read again, one applied, the
  // settings saved under a name, the chosen one renamed or deleted.
  void listOwnPresets(const QString& current = QString());
  void applyOwnPreset();
  void saveOwnPreset();
  void renameOwnPreset();
  void deleteOwnPreset();

  Query m_query;
  QString m_component;
  QString m_name;
  QJsonObject m_initial;
  QVector<Row> m_rows;
  QLabel* m_preset = nullptr;
  QLabel* m_message = nullptr;
  // The presets that do not fit, in words (presetChecks; hidden when all fit).
  QLabel* m_conflicts = nullptr;
  bool m_building = false;
  QString m_logged;
  // Own presets (mitcad#4973): the list, its buttons, and the presets the
  // project's policy stores ([{name, policy}], from the `policy` query).
  QComboBox* m_own = nullptr;
  QPushButton* m_ownRename = nullptr;
  QPushButton* m_ownDelete = nullptr;
  QJsonArray m_projectPresets;
  // OK, disabled while the project's design policy would refuse the settings.
  QPushButton* m_ok = nullptr;
  // How its components move (mitcad#5279): free, along joints only or posed
  // only, what the value allows in words, and the Moves and Captured
  // Positions it holds that the value would not allow now (counted, listed).
  QComboBox* m_movement = nullptr;
  QLabel* m_movementExplanation = nullptr;
  QPushButton* m_movementCount = nullptr;
  QJsonArray m_movementItems;
  void showMovementItems();
  // The settings, scrolling above OK and Cancel on a screen too low for them
  // (GitHub mitcad/Mitcad#2121), and the window fitted to them within the
  // screen: whether they scroll, and their size when the window was fitted.
  FittingScrollArea* m_form = nullptr;
  bool m_scrolls = false;
  bool m_fitting = false;
  QSize m_fittedForm;
  // The settings' least width, with the scroll bar's while they scroll.
  void setFormWidth();
  void fitForm(FitMode mode);
  // An error or a refusal below the settings, scrolled into sight when new.
  void showMessage(const QString& text);
};

} // namespace mitcad
