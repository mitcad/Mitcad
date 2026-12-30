// SPDX-License-Identifier: MIT
#pragma once

// Links to the preferences behind a card (mitcad#3246, GitHub
// mitcad/Mitcad#857; mitcad#5827; app/COMMANDS.md "A card's settings
// button"): a command card whose command has settings in Preferences shows
// one settings button in its title row, between Edit Parameters and Help
// (MainWindow::addSettingsButton, settingsLinkOf), new and edited alike;
// the Selection card makes the same button itself for its own page
// (mitcad#6009, kSelectionCardSettingsLink); the Sketch Palettes have one
// for their whole page (PreferencePageButton, mitcad#5804). Their tooltips
// and accessible names name the preference (Preferences › Extrude › Extrude
// starts with; Settings on macOS) and say when it applies; a click opens
// Preferences on the setting's page and sub-tab, the setting brought into
// view, painted as a search match and given the keyboard
// (ViewController::showPreferences).
//
// The table in PreferenceLinks.cpp is the one mapping from fields to
// settings. A link names its page by the page's id and its control by the
// control's object name, which are the same in every interface language;
// the shown name is the page's name and the setting's own label as
// Preferences shows them, translated as there.

#include <functional>
#include <vector>

#include <QCoreApplication>
#include <QString>
#include <QToolButton>

class QEvent;
class QFocusEvent;
class QKeyEvent;
class QPaintEvent;
class QStyleOptionToolButton;
class QObject;
class QWidget;

namespace mitcad {

// When a preference acts on the field.
enum class PreferenceApplies {
  // It gives the starting value; a change in the field acts on this
  // command or sketch only, and a changed setting on the next one.
  Start,
  // It also acts on what is open while it changes.
  Session,
  // A card's settings (mitcad#5827): the settings its command starts with
  // or reads, behind the card's title row button.
  Card,
};

struct PreferenceLink {
  const char* id;       // stable: "extrude_start"
  const char* page;     // the Preferences page's id: "extrude"
  const char* pageName; // the page's name, translated in the context View
  const char* control;  // the setting's control's object name
  const char* label;    // the setting's label, translated as Preferences translates it
  const char* labelContext;
  const char* when;     // when it applies, translated in PreferenceLinks' context
  PreferenceApplies applies;
};

// The links' ids (PreferenceLink::id).
inline constexpr char kShowProfilesLink[] = "show_profiles_on_open";
inline constexpr char kExtrudeStartLink[] = "extrude_start";
inline constexpr char kDefaultDistanceLink[] = "default_distance";
// Project's Project the Face's Edges into a Sketch on a Face (mitcad#4700).
inline constexpr char kProjectFaceLink[] = "project_face_on_create";
// Every icon choice of a command panel as a list of its options' names
// (mitcad#7660, ChoiceDropDowns.hpp).
inline constexpr char kChoiceListsLink[] = "choice_lists";
// The card-level links (mitcad#5827, PreferenceApplies::Card): the
// settings of Extrude's card, of a card whose distance starts at Default
// distance (Chamfer, Offset Face, ...), of Project's card, and of a card
// with choices shown as icon buttons and none of the others (Joint, Gear).
inline constexpr char kExtrudeSettingsLink[] = "extrude_settings";
inline constexpr char kDistanceSettingsLink[] = "distance_settings";
inline constexpr char kProjectSettingsLink[] = "project_settings";
inline constexpr char kChoiceListsSettingsLink[] = "choice_lists_settings";
// The Selection card's settings (mitcad#6009): the lines it shows, on its
// own page (mitcad#5812). Not a command card: the card makes the button
// itself (MainWindow::createSelectionCardSettingsButton).
inline constexpr char kSelectionCardSettingsLink[] = "selection_card_settings";

class CommandState;
struct CommandDef;
struct InputDef;

// The card-level link of a field's link (extrude_start: extrude_settings);
// a link with no card-level row of its own: itself.
QString cardLinkOf(const QString& fieldLink);

// The settings behind the card of `def` (mitcad#5827: a link's id, the
// card's title row settings button): CommandDef::settingsLink when set;
// else derived from its inputs, list children included: Extrude's
// settings for the Operation of a command with `autoOperation`
// (CommandSession::startAutoOperation), the card-level link of an input's
// InputDef::preferenceLink, Default distance for a `defaultDistance`
// length (CommandSession::setDefaults), the drop-down lists for an icon
// choice (InputDef::iconChoice, mitcad#7660), in that order. Empty for a
// command with none: its card has no settings button. The same for a new feature
// and an edit. With the card's `state`, a `preferenceLink` counts only
// while the card shows its input's row (InputDef::visible): Project on a
// drawing sketch does not show its box for the next sketch on a face
// (mitcad#6815).
QString settingsLinkOf(const CommandDef& def, const CommandState* state = nullptr);

class PreferenceLinks {
  Q_DECLARE_TR_FUNCTIONS(mitcad::PreferenceLinks)

public:
  // Every link, in the order of Preferences' pages.
  static const std::vector<PreferenceLink>& all();
  // The link of `id`; nullptr for none.
  static const PreferenceLink* find(const QString& id);

  // "Preferences › Extrude › Extrude starts with" (Settings on macOS): the
  // page's name and the setting's label as Preferences shows them, without
  // mnemonic and colon.
  static QString settingPath(const PreferenceLink& link);
  // The setting's label alone, as settingPath shows it.
  static QString settingName(const PreferenceLink& link);
  // The button's accessible name: what it opens and whether the setting
  // gives a starting value or acts on what is open too ("Starting value:
  // Preferences › Sketch › Show profiles when a sketch opens"); a card's
  // "Settings: Preferences › Extrude › Extrude starts with".
  static QString accessibleName(const PreferenceLink& link);
  // The button's tooltip: the accessible name and when it applies.
  static QString tooltip(const PreferenceLink& link);
  // The button's accessible description: when it applies and what a click
  // does.
  static QString accessibleDescription(const PreferenceLink& link);

  // What opens Preferences on a page (its id) at a control (its object
  // name) for the widgets under `host` (a design window, with the cards and
  // panels it owns): set by the window's ViewController, kept while `owner`
  // lives.
  using Opener = std::function<void(const QString& page, const QString& control)>;
  static void setOpener(QWidget* host, QObject* owner, Opener opener);
  // Opens the setting of `id` for a button under `from` (its window's
  // opener: the first host above it, else the active window's, else any),
  // once the event that asked has returned. False for an unknown id or
  // with no opener.
  static bool open(const QString& id, QWidget* from);
  // Opens Preferences on the whole page `page` (its id: "sketch"), with no
  // setting singled out, for a button under `from` (mitcad#5804: a card's
  // settings button), once the event that asked has returned. Logged as
  // "Preference page <id> opened". False with no opener.
  static bool openPage(const QString& page, QWidget* from);
};

// A command card's settings button (mitcad#5827, mitcad#6317), and the
// Selection card's (mitcad#6453): the `settings` icon in the card's title
// row, flat, as the row's other buttons (CommandPanel::addHeaderStop). Tab reaches it, a click leaves the
// keyboard where it was. A click, Space, Return or Enter opens the setting;
// the keys are its own while it has the keyboard, never the card's OK. It
// draws its focus ring itself, in the accent, so that the ring is there in
// every layout, theme and platform style. A window that becomes active
// with no widget to give the keyboard to (a card in a window of its own,
// whose keys go on to the 3D view) does not give it to this button: only
// Tab does, and a window that had it here gives it back. Nor does it take
// the keyboard of a field that is hidden or disabled (mitcad#7660), which Qt
// hands on in the window's Tab order, also as a drop-down's list closes
// (mitcad#7863, KeyboardStop.hpp): Return stays the card's OK; Tab from
// a widget that hides once it lost the keyboard does reach it. Logged as
// "Preference link <id> opened" when used. Named by its owner.
class PreferenceLinkButton : public QToolButton {
  Q_OBJECT

public:
  explicit PreferenceLinkButton(const PreferenceLink& link, QWidget* parent = nullptr);
  // A button for the link of `id`; nullptr for an unknown id.
  static PreferenceLinkButton* create(const QString& id, QWidget* parent = nullptr);

  QString linkId() const { return m_id; }

  // Gives the button the keyboard as Tab does (`reason`), also from another
  // window of the same design window (mitcad#6453: a card in a window of its
  // own, a torn-off dock), which is activated for it.
  void giveKeyboard(Qt::FocusReason reason);

protected:
  bool event(QEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void focusInEvent(QFocusEvent* event) override;
  void focusOutEvent(QFocusEvent* event) override;
  void paintEvent(QPaintEvent* event) override;
  void initStyleOption(QStyleOptionToolButton* option) const override;
  void changeEvent(QEvent* event) override;

private:
  void applyTexts();

  QString m_id;
};

// A card's settings button (mitcad#5804, the Sketch Palettes; the card
// settings button rule of docs/ui-conventions.md): the `settings` icon,
// flat, at the right end of the card's title row (before Help where the
// card has one). A click, Space or Return opens Preferences on the whole
// page `page` (PreferenceLinks::openPage); its tooltip and accessible name
// say so ("Opens Preferences › Sketch"; Settings on macOS). As the button
// above it takes the keyboard from the user's Tab only, so that Space stays
// the sketch tool's (KeyboardStop.hpp). `pageName` is
// the page's name as Preferences shows it, translated in the context View
// (QT_TRANSLATE_NOOP("View", "Sketch")). Named by its owner.
class PreferencePageButton : public QToolButton {
  Q_OBJECT

public:
  PreferencePageButton(const QString& page, const char* pageName, QWidget* parent = nullptr);

  QString page() const { return m_page; }
  // "Preferences › Sketch" (Settings on macOS).
  QString pagePath() const;

protected:
  void focusInEvent(QFocusEvent* event) override;
  void focusOutEvent(QFocusEvent* event) override;
  void changeEvent(QEvent* event) override;

private:
  void applyTexts();

  QString m_page;
  const char* m_pageName;
};

} // namespace mitcad
