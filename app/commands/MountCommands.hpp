// SPDX-License-Identifier: MIT
#pragma once

// Place Component (mitcad#525; app/COMMANDS.md, "Component libraries"): the
// library component chosen in Insert from Library, placed by a mount frame
// on a face, a hole or a grid with the joint the frame asks for; Enter
// without a pick drops it in at the origin. One without a mount frame
// (mitcad#6923) shows at the origin with its options alone: Place puts it
// there and closes the card.
// A configurable part's options are on the card (mitcad#2778,
// library/PlacingOptions.hpp, MainWindowComponentOptions.cpp): a change
// there changes `library.config` and `parameters` and the preview follows,
// the pick kept.
// With Modeled Threads (mitcad#6716) the preview has the grooves that placing
// cuts, made in the background, and the card says beside the choice when a
// thread of the size stays cosmetic (mitcad#7715,
// library/ModeledThreadsPreview.hpp).

#include <functional>
#include <memory>
#include <mutex>

#include <QByteArray>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad {

class CommandRegistry;
class DocumentHost;
class ModeledThreadsPreview;

// The part Place Part places: Insert from Library's choice.
struct MountPart {
  // insert_component's `library`: {"id", "url", "rev", "component", "config"}.
  QJsonObject library;
  QString name;
  QString version; // "v1.0.0 (3f9a2c1)"
  QString license;
  bool link = true;
  // The manifest's `mounts` of the component.
  QJsonArray frames;
  // insert_component's `parameters`: an open table's options chosen
  // (mitcad#810); empty for none.
  QJsonObject parameters;
  // What the card's options are made from (mitcad#2778, mitcad#6923,
  // LibraryChoice's): library_show's entry of the component, its library's
  // suppliers and the supplier the choosers' filter starts with.
  QJsonObject component;
  QJsonArray suppliers;
  QString supplierFilter;
  // A design's form as the card left it: the row chosen on it (at first the
  // size that came with the choice) and the values tried.
  QString formConfig;
  QJsonObject formValues;
  // Modeled Threads (mitcad#6716): offered on the card for a component whose
  // design has a cosmetic thread to model in the size chosen, off at first.
  bool offersThreads = false;
  // Its bodies with the threads modeled, for each size asked for
  // (mitcad#7715); null: the preview shows them as thread data.
  std::shared_ptr<ModeledThreadsPreview> modeled;
  // What the card says beside the choice of the size shown, in the words of
  // the model: the threads that stay cosmetic; empty for none.
  QString threadsKept;
  // Called once a component without a mount frame is in at the origin: the
  // view fitted to it.
  std::function<void()> droppedIn;
  // OK is coming: the card's options take a field typed in and confirmed
  // at once first; true when that changed them. Set while the card shows
  // options.
  std::function<bool()> takeEdits;
  // What its bodies show in the options asked last (`mount_preview`'s
  // `looks`, mitcad#6717), kept so that a pointer move asks nothing again;
  // `key` names the options. The inspection's worker reads and writes it.
  struct Looks {
    std::mutex guard;
    QByteArray key;
    QJsonArray looks;
  };
  std::shared_ptr<Looks> looks = std::make_shared<Looks>();
  // The size follows the hole clicked (mitcad#6920) until a person sets it:
  // the options set by hand, in Insert from Library or on the card
  // (LibraryChoice::byHand, setByHand).
  QStringList byHand;
  // Mount Frame's choice now, as the command's state has it.
  QString frameChoice;
  // The frames whose size a hole can choose, with the options that set it
  // (`mount_preview`'s `sizes`), asked once for the component by the first
  // inspection; the inspection's worker writes it.
  struct Sizes {
    std::mutex guard;
    bool known = false;
    QJsonObject frames;
  };
  std::shared_ptr<Sizes> sizes = std::make_shared<Sizes>();
  bool sizesOffered = false; // Mount Frame was filled with them
  // Shows the size a hole chose in the card's options and takes it into
  // `library.config` and `parameters`; true when the panel changed with it
  // (the threads that size offers). Set while the card shows options.
  std::function<bool(const QJsonObject& size)> showSize;
  // The pick whose place the view shows elsewhere (mitcad#7310: the rim of
  // the hole the component goes into, not the collar's outer edge clicked),
  // by its log description; empty for none.
  QString shownElsewhere;
};

// The command's id, started by Insert from Library.
inline const char* const kMountPartCommand = "insert.mount_part";

// The card's options: the user set one by hand, or gave it back to its row
// (`byHand` false). A size set so stays (mitcad#6920): with Mount Frame on
// By Diameter it goes back to the frame alone.
void setByHand(MountPart& part, DocumentHost& host, const QString& option, bool byHand);

// Registers Place Part; `part` is what Insert from Library chose last.
void registerMountCommands(CommandRegistry& registry, DocumentHost& host, std::shared_ptr<MountPart> part);

} // namespace mitcad
