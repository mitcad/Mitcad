// SPDX-License-Identifier: MIT
#include "CommunityData.hpp"

#include <algorithm>

#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDir>
#include <QJsonArray>
#include <QJsonValue>
#include <QStandardPaths>

namespace mitcad::community {
namespace {

// The context lupdate gives tr() in this namespace, where the catalogue keeps these texts.
QString tr(const char* text) { return QCoreApplication::translate("mitcad::community", text); }

QStringList strings(const QJsonValue& value) {
  QStringList list;
  for (const QJsonValue& item : value.toArray()) {
    if (item.isString()) {
      list << item.toString();
    }
  }
  return list;
}

bool failed(const QJsonObject& answer) { return answer.value(QStringLiteral("error")).isObject(); }

QJsonObject command(const char* name, const QString& service) {
  return {{QStringLiteral("cmd"), QString::fromLatin1(name)}, {QStringLiteral("service"), service}};
}

bool webAddress(const QString& url) {
  return url.startsWith(QLatin1String("https://")) || url.startsWith(QLatin1String("http://"));
}

} // namespace

const Licence* Meta::licence(const QString& id) const {
  for (const Licence& each : licences) {
    if (each.id == id) {
      return &each;
    }
  }
  return nullptr;
}

QJsonObject metaCommand(const QString& service) { return command("community", service); }

// A listing's command: the search box's text, the chip, the tags, the
// cursor, the page size and (Explore over projects) Show drafts.
static QJsonObject listingCommand(const char* name, const QString& service, const Query& query);

QJsonObject searchCommand(const QString& service, const Query& query) {
  QJsonObject cmd = listingCommand("publications", service, query);
  // The publications' search has no drafts (mitcad-cloud#54).
  cmd.remove(QStringLiteral("include_drafts"));
  return cmd;
}

QJsonObject projectsCommand(const QString& service, const Query& query) {
  return listingCommand("community_projects", service, query);
}

QJsonObject draftCommand(const QString& service, const QString& projectId) {
  QJsonObject cmd = command("project_public", service);
  cmd.insert(QStringLiteral("project_id"), projectId);
  return cmd;
}

static QJsonObject listingCommand(const char* name, const QString& service, const Query& query) {
  QJsonObject cmd = command(name, service);
  // The service takes 200 characters of text.
  const QString text = query.text.trimmed().left(200);
  if (!text.isEmpty()) {
    cmd.insert(QStringLiteral("q"), text);
  }
  if (!query.category.isEmpty()) {
    cmd.insert(QStringLiteral("category"), query.category);
  }
  QStringList tags;
  for (const QString& tag : query.tags) {
    if (!tag.trimmed().isEmpty() && !tags.contains(tag.trimmed()) && tags.size() < kMostTags) {
      tags << tag.trimmed();
    }
  }
  if (!tags.isEmpty()) {
    cmd.insert(QStringLiteral("tags"), QJsonArray::fromStringList(tags));
  }
  if (!query.cursor.isEmpty()) {
    cmd.insert(QStringLiteral("cursor"), query.cursor);
  }
  if (query.limit > 0) {
    cmd.insert(QStringLiteral("limit"), query.limit);
  }
  if (query.includeDrafts) {
    cmd.insert(QStringLiteral("include_drafts"), true);
  }
  return cmd;
}

QJsonObject publicationCommand(const QString& service, const QString& ref) {
  QJsonObject cmd = command("publication", service);
  cmd.insert(QStringLiteral("ref"), ref);
  return cmd;
}

QJsonObject pictureCommand(const QString& service, const QString& ref, int ord, const QString& path) {
  QJsonObject cmd = command("publication_file", service);
  cmd.insert(QStringLiteral("ref"), ref);
  cmd.insert(QStringLiteral("ord"), ord);
  cmd.insert(QStringLiteral("path"), path);
  return cmd;
}

QJsonObject projectPictureCommand(const QString& service, const Card& card, const QString& path) {
  QJsonObject cmd = command("project_picture", service);
  cmd.insert(QStringLiteral("project"), card.pictureProject);
  if (!card.pictureId.isEmpty()) {
    cmd.insert(QStringLiteral("picture"), card.pictureId);
  }
  if (!card.pictureVersion.isEmpty()) {
    cmd.insert(QStringLiteral("version"), card.pictureVersion);
  }
  cmd.insert(QStringLiteral("path"), path);
  return cmd;
}

QJsonObject forkCommand(const QString& service, const QString& ref, const QString& licence) {
  QJsonObject cmd = command("publication_fork", service);
  cmd.insert(QStringLiteral("ref"), ref);
  if (!licence.isEmpty()) {
    cmd.insert(QStringLiteral("licence"), licence);
  }
  return cmd;
}

QJsonObject openCommand(const QString& service, const QString& id, const QString& dir) {
  QJsonObject cmd = command("open", service);
  cmd.insert(QStringLiteral("id"), id);
  cmd.insert(QStringLiteral("dir"), dir);
  return cmd;
}

QJsonObject partCommand(const QString& service, const Publication& publication, const QString& licence,
                        const QString& dir) {
  QJsonObject cmd = command("publication_part", service);
  // A draft has no publication: its project (mitcad-cloud#54).
  if (publication.draft) {
    cmd.insert(QStringLiteral("project"), publication.projectId);
  } else {
    cmd.insert(QStringLiteral("ref"), publication.shortId);
  }
  cmd.insert(QStringLiteral("dir"), dir);
  if (!licence.isEmpty()) {
    cmd.insert(QStringLiteral("licence"), licence);
  }
  return cmd;
}

QJsonObject openPartCommand(const QString& service, const QString& ref, const QString& dir) {
  QJsonObject cmd = command("publication_open", service);
  cmd.insert(QStringLiteral("ref"), ref);
  cmd.insert(QStringLiteral("dir"), dir);
  return cmd;
}

Meta readMeta(const QJsonObject& answer) {
  Meta meta;
  if (failed(answer)) {
    return meta;
  }
  meta.read = true;
  meta.categories = strings(answer.value(QStringLiteral("categories")));
  for (const QJsonValue& value : answer.value(QStringLiteral("licences")).toArray()) {
    const QJsonObject item = value.toObject();
    Licence licence;
    licence.id = item.value(QStringLiteral("id")).toString();
    if (licence.id.isEmpty()) {
      continue;
    }
    licence.name = item.value(QStringLiteral("name")).toString();
    licence.url = item.value(QStringLiteral("url")).toString();
    licence.rule = item.value(QStringLiteral("rule")).toString();
    licence.forkTo = strings(item.value(QStringLiteral("fork_to")));
    licence.attribution = item.value(QStringLiteral("attribution")).toBool();
    licence.shareAlike = item.value(QStringLiteral("share_alike")).toBool();
    licence.nonCommercial = item.value(QStringLiteral("non_commercial")).toBool();
    meta.licences << licence;
  }
  return meta;
}

Page readPage(const QJsonObject& answer) {
  Page page;
  if (failed(answer)) {
    return page;
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("items")).toArray()) {
    const QJsonObject item = value.toObject();
    Card card;
    card.id = item.value(QStringLiteral("id")).toString();
    card.shortId = item.value(QStringLiteral("short_id")).toString();
    if (card.shortId.isEmpty()) {
      card.shortId = card.id;
    }
    if (card.shortId.isEmpty()) {
      continue;
    }
    card.title = item.value(QStringLiteral("title")).toString();
    card.licence = item.value(QStringLiteral("licence")).toString();
    card.category = item.value(QStringLiteral("category")).toString();
    card.author = item.value(QStringLiteral("author")).toObject().value(QStringLiteral("name")).toString();
    card.summary = item.value(QStringLiteral("summary")).toString();
    card.tags = strings(item.value(QStringLiteral("tags")));
    const QJsonValue ord = item.value(QStringLiteral("thumbnail_ord"));
    card.thumbnailOrd = ord.isDouble() && ord.toInt(-1) >= 0 ? ord.toInt() : -1;
    page.cards << card;
  }
  page.total = static_cast<qint64>(answer.value(QStringLiteral("total")).toDouble());
  page.nextCursor = answer.value(QStringLiteral("next_cursor")).toString();
  return page;
}

Publication readPublication(const QJsonObject& answer) {
  Publication publication;
  if (failed(answer)) {
    return publication;
  }
  const QJsonObject item = answer.value(QStringLiteral("publication")).toObject();
  publication.id = item.value(QStringLiteral("id")).toString();
  publication.shortId = item.value(QStringLiteral("short_id")).toString();
  if (publication.shortId.isEmpty()) {
    publication.shortId = publication.id;
  }
  const QString url = item.value(QStringLiteral("url")).toString();
  publication.url = webAddress(url) ? url : QString();
  publication.title = item.value(QStringLiteral("title")).toString();
  publication.description = item.value(QStringLiteral("description")).toString();
  publication.licence = item.value(QStringLiteral("licence")).toString();
  publication.category = item.value(QStringLiteral("category")).toString();
  publication.author = item.value(QStringLiteral("author")).toObject().value(QStringLiteral("name")).toString();
  publication.projectName = item.value(QStringLiteral("project_name")).toString();
  publication.attributionLine = item.value(QStringLiteral("attribution_line")).toString();
  publication.tags = strings(item.value(QStringLiteral("tags")));
  const QJsonArray designs = item.value(QStringLiteral("designs")).toArray();
  publication.designs = static_cast<int>(designs.size());
  for (const QJsonValue& value : designs) {
    const QString path = value.toObject().value(QStringLiteral("path")).toString();
    if (!path.isEmpty()) {
      publication.designPaths << path;
    }
  }
  publication.projectId = item.value(QStringLiteral("project_id")).toString();
  publication.createdAt = item.value(QStringLiteral("created_at")).toString();
  QVector<Picture> thumbs;
  for (const QJsonValue& value : item.value(QStringLiteral("files")).toArray()) {
    const QJsonObject file = value.toObject();
    Picture picture;
    picture.ord = file.value(QStringLiteral("ord")).toInt(-1);
    picture.kind = file.value(QStringLiteral("kind")).toString();
    picture.width = file.value(QStringLiteral("width")).toInt();
    picture.height = file.value(QStringLiteral("height")).toInt();
    if (picture.ord < 0) {
      continue;
    }
    if (picture.kind == QLatin1String("image")) {
      publication.pictures << picture;
    } else if (picture.kind == QLatin1String("thumb")) {
      thumbs << picture;
    }
  }
  // The thumbnail only where there is no image.
  if (publication.pictures.isEmpty()) {
    publication.pictures = thumbs;
  }
  return publication;
}

Page readProjectPage(const QJsonObject& answer) {
  Page page;
  if (failed(answer)) {
    return page;
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("items")).toArray()) {
    const QJsonObject item = value.toObject();
    Card card;
    card.id = item.value(QStringLiteral("id")).toString();
    card.projectId = card.id;
    card.publicationRef = item.value(QStringLiteral("publication_short_id")).toString();
    // The logs' key: the publication's short id, a draft's project id.
    card.shortId = card.publicationRef.isEmpty() ? card.projectId : card.publicationRef;
    if (card.shortId.isEmpty()) {
      continue;
    }
    card.title = item.value(QStringLiteral("title")).toString();
    if (card.title.isEmpty()) {
      card.title = item.value(QStringLiteral("name")).toString();
    }
    card.licence = item.value(QStringLiteral("licence")).toString();
    card.category = item.value(QStringLiteral("category")).toString();
    card.author = item.value(QStringLiteral("owner")).toObject().value(QStringLiteral("name")).toString();
    card.summary = item.value(QStringLiteral("summary")).toString();
    card.tags = strings(item.value(QStringLiteral("tags")));
    const QJsonValue ord = item.value(QStringLiteral("thumbnail_ord"));
    // A thumbnail is its publication's file, or else (a draft's) its
    // project's own picture (mitcad#3997).
    card.thumbnailOrd =
        !card.publicationRef.isEmpty() && ord.isDouble() && ord.toInt(-1) >= 0 ? ord.toInt() : -1;
    const QJsonObject picture = item.value(QStringLiteral("thumbnail_picture")).toObject();
    if (card.thumbnailOrd < 0 && !picture.value(QStringLiteral("project")).toString().isEmpty()) {
      card.pictureProject = picture.value(QStringLiteral("project")).toString();
      card.pictureId = picture.value(QStringLiteral("picture")).toString();
      card.pictureVersion = picture.value(QStringLiteral("version")).toString();
    }
    card.draft = item.value(QStringLiteral("state")).toString() == QLatin1String("draft");
    page.cards << card;
  }
  page.total = std::max<qint64>(static_cast<qint64>(answer.value(QStringLiteral("total")).toDouble()),
                                page.cards.size());
  page.nextCursor = answer.value(QStringLiteral("next_cursor")).toString();
  return page;
}

Publication readDraft(const QJsonObject& answer) {
  Publication draft;
  if (failed(answer)) {
    return draft;
  }
  const QJsonObject item = answer.value(QStringLiteral("project")).toObject();
  draft.projectId = item.value(QStringLiteral("id")).toString();
  draft.shortId = draft.projectId; // the logs' key; no publication
  draft.draft = true;
  draft.projectName = item.value(QStringLiteral("name")).toString();
  draft.title = item.value(QStringLiteral("title")).toString();
  if (draft.title.isEmpty()) {
    draft.title = draft.projectName;
  }
  draft.description = item.value(QStringLiteral("description")).toString();
  draft.licence = item.value(QStringLiteral("licence")).toString();
  draft.category = item.value(QStringLiteral("category")).toString();
  draft.author = item.value(QStringLiteral("owner")).toObject().value(QStringLiteral("name")).toString();
  draft.tags = strings(item.value(QStringLiteral("tags")));
  draft.createdAt = item.value(QStringLiteral("newest_at")).toString();
  for (const QJsonValue& value : item.value(QStringLiteral("files")).toArray()) {
    const QString path = value.toObject().value(QStringLiteral("path")).toString();
    if (!path.isEmpty()) {
      draft.designPaths << path;
    }
  }
  draft.designs = static_cast<int>(draft.designPaths.size());
  if (!draft.title.isEmpty()) {
    draft.attributionLine = QStringLiteral("%1 by %2 (%3)").arg(draft.title, draft.author, draft.licence);
  }
  return draft;
}

ForkOffer forkOffer(const Publication& publication, const Meta& meta, bool account) {
  ForkOffer offer;
  const Licence* licence = meta.licence(publication.licence);
  if (licence == nullptr || licence->forkTo.isEmpty()) {
    offer.offer = Offer::NotAllowed;
    offer.line = licence == nullptr
                     ? tr("Its license is not one MitCad Cloud offers for copies, so it cannot be copied "
                          "into your projects.")
                     : tr("Its license does not allow changed copies, so it cannot be copied into your projects.");
    return offer;
  }
  // The original's licence where a copy may keep it (most do), else the
  // first one it allows.
  offer.licence = licence->forkTo.contains(licence->id) ? licence->id : licence->forkTo.constFirst();
  if (!account) {
    offer.offer = Offer::SignIn;
    offer.line = tr("Copying it into your projects needs a MitCad Cloud account.");
    return offer;
  }
  offer.offer = Offer::Copy;
  if (offer.licence != licence->id) {
    offer.line = tr("Your copy will carry %1, as the original's license asks.").arg(licenceName(meta, offer.licence));
  }
  return offer;
}

QString licenceName(const Meta& meta, const QString& id) {
  const Licence* licence = meta.licence(id);
  if (licence != nullptr && !licence->name.isEmpty()) {
    return licence->name;
  }
  return id.isEmpty() ? tr("No license") : id;
}

QString errorText(const QJsonObject& answer) {
  const QJsonObject error = answer.value(QStringLiteral("error")).toObject();
  if (error.isEmpty()) {
    return {};
  }
  const QString cls = error.value(QStringLiteral("class")).toString();
  const QString code = error.value(QStringLiteral("detail")).toObject().value(QStringLiteral("code")).toString();
  if (code == QLatin1String("cloud_off")) {
    return tr("MitCad Cloud is off.");
  }
  if (cls == QLatin1String("network") || cls == QLatin1String("timed_out")) {
    return tr("MitCad Cloud is not reachable just now.");
  }
  if (cls == QLatin1String("too_many_requests")) {
    return tr("MitCad Cloud has had many requests from this computer. Try again in a while.");
  }
  if (cls == QLatin1String("not_found")) {
    return tr("It is no longer in the community.");
  }
  if (cls == QLatin1String("signed_out")) {
    return tr("Copying needs a MitCad Cloud account: sign in first.");
  }
  if (cls == QLatin1String("sign_in_ended")) {
    return tr("Your MitCad Cloud sign-in has ended. Sign in again.");
  }
  if (cls == QLatin1String("forbidden")) {
    return tr("You do not have the right for this.");
  }
  if (cls == QLatin1String("quota_exceeded")) {
    return tr("Your MitCad Cloud storage is full.");
  }
  if (cls == QLatin1String("bad_request") && code == QLatin1String("licence_not_allowed")) {
    return tr("The original's license does not allow that license for a copy.");
  }
  if (cls == QLatin1String("too_large")) {
    return tr("The picture is larger than MitCad takes.");
  }
  if (cls == QLatin1String("cancelled")) {
    return tr("Stopped.");
  }
  return tr("MitCad Cloud could not answer this just now.");
}

QString openErrorText(const QJsonObject& answer) {
  const QJsonObject error = answer.value(QStringLiteral("error")).toObject();
  const QString cls = error.value(QStringLiteral("class")).toString();
  const QString code = error.value(QStringLiteral("detail")).toObject().value(QStringLiteral("code")).toString();
  // MitCad Cloud gives the files without an account (mitcad-cloud#100); a
  // service that does not asks for one. Later opens read the cache.
  if (cls == QLatin1String("signed_out")) {
    return tr("Opening it the first time needs a MitCad Cloud account: sign in first.");
  }
  if (code == QLatin1String("project_not_public")) {
    return tr("Its maker has made the project private, so it opens only as a copy in your own projects.");
  }
  if (code == QLatin1String("no_design")) {
    return tr("It has no design to open.");
  }
  if (code == QLatin1String("bad_package")) {
    return tr("Its files from MitCad Cloud were damaged, so it was not opened.");
  }
  if (cls == QLatin1String("too_large")) {
    return tr("It is larger than MitCad takes.");
  }
  return errorText(answer);
}

QJsonObject offAnswer() {
  return {{QStringLiteral("error"),
           QJsonObject{{QStringLiteral("class"), QStringLiteral("other")},
                       {QStringLiteral("message"), QStringLiteral("MitCad Cloud is off")},
                       {QStringLiteral("detail"), QJsonObject{{QStringLiteral("code"), QStringLiteral("cloud_off")}}}}},
          {QStringLiteral("session"), QJsonValue()}};
}

// "community/<SHA-1 of the key>.png" in the previews' folder ("" none).
static QString keptPicture(const QString& key) {
  QString folder = qEnvironmentVariable("MITCAD_THUMBNAIL_DIR"); // tests
  if (folder.isEmpty()) {
    const QString data = QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation);
    if (!data.isEmpty()) {
      folder = QDir(data).filePath(QStringLiteral("thumbnails"));
    }
  }
  if (folder.isEmpty()) {
    return {};
  }
  const QByteArray hash = QCryptographicHash::hash(key.toUtf8(), QCryptographicHash::Sha1).toHex();
  return QDir(folder).filePath(QStringLiteral("community/%1.png").arg(QString::fromLatin1(hash)));
}

QString picturePath(const QString& service, const QString& ref, int ord) {
  if (ref.isEmpty() || ord < 0) {
    return {};
  }
  return keptPicture(QStringLiteral("%1\n%2\n%3").arg(service, ref).arg(ord));
}

QString projectPicturePath(const QString& service, const Card& card) {
  if (card.pictureProject.isEmpty()) {
    return {};
  }
  // A newer preview (another version) is another file.
  return keptPicture(QStringLiteral("%1\nproject\n%2\n%3\n%4")
                         .arg(service, card.pictureProject, card.pictureId, card.pictureVersion));
}

bool hasThumbnail(const Card& card) {
  return (!card.publicationRef.isEmpty() && card.thumbnailOrd >= 0) || !card.pictureProject.isEmpty();
}

QString designName(const QString& path) {
  QString name = path.section(QLatin1Char('/'), -1);
  if (name.endsWith(QLatin1String(".mitcad"), Qt::CaseInsensitive)) {
    name.chop(7);
  }
  name.replace(QLatin1Char('-'), QLatin1Char(' '));
  name.replace(QLatin1Char('_'), QLatin1Char(' '));
  name = name.simplified();
  if (!name.isEmpty() && name == name.toLower()) {
    name[0] = name.at(0).toUpper();
  }
  return name.isEmpty() ? path : name;
}

QVector<DesignChoice> designChoices(const Publication& publication) {
  QVector<DesignChoice> choices;
  for (const QString& path : publication.designPaths) {
    if (path.endsWith(QLatin1String(".mitcad"), Qt::CaseInsensitive)) {
      choices.append({path, designName(path)});
    }
  }
  // Two designs of one name: each with its folder.
  QVector<DesignChoice> named = choices;
  for (qsizetype i = 0; i < choices.size(); ++i) {
    const QString& name = choices.at(i).name;
    const auto same = std::count_if(choices.cbegin(), choices.cend(), [&name](const DesignChoice& other) {
      return other.name.compare(name, Qt::CaseInsensitive) == 0;
    });
    const QString folder = choices.at(i).path.section(QLatin1Char('/'), -2, -2);
    if (same > 1 && !folder.isEmpty()) {
      named[i].name += QStringLiteral(" (%1)").arg(folder);
    }
  }
  return named;
}

bool isLibrary(const Publication& publication) {
  return std::any_of(publication.designPaths.cbegin(), publication.designPaths.cend(), [](const QString& path) {
    return path.section(QLatin1Char('/'), -1).compare(QLatin1String("mitcad-library.json"), Qt::CaseInsensitive) == 0;
  });
}

// "A, B and C".
static QString listed(const QStringList& names) {
  if (names.size() <= 1) {
    return names.value(0);
  }
  return tr("%1 and %2").arg(names.mid(0, names.size() - 1).join(QStringLiteral(", ")), names.constLast());
}

QString contentsText(const Publication& publication) {
  const QVector<DesignChoice> choices = designChoices(publication);
  QStringList names;
  for (const DesignChoice& choice : choices) {
    names << choice.name;
  }
  if (choices.isEmpty()) {
    return tr("No MitCad design to insert.");
  }
  if (isLibrary(publication)) {
    return choices.size() == 1 ? tr("A component library of one design: %1.").arg(names.constFirst())
                               : tr("A component library of %1 designs: %2.").arg(choices.size()).arg(listed(names));
  }
  return choices.size() == 1 ? tr("One design.") : tr("%1 designs: %2.").arg(choices.size()).arg(listed(names));
}

QString cardNote(const Card& card, const Publication* details) {
  QStringList notes;
  if (card.draft) {
    notes << tr("Draft");
  }
  if (details != nullptr) {
    const qsizetype designs = designChoices(*details).size();
    if (isLibrary(*details)) {
      notes << tr("Component library");
    } else if (designs > 1) {
      notes << tr("%1 designs").arg(designs);
    }
  }
  return notes.join(QStringLiteral(" · "));
}

QString cardsLine(const QVector<Card>& cards, qint64 total) {
  QStringList keys;
  for (const Card& card : cards) {
    keys << QStringLiteral("%1 %2").arg(card.shortId, card.title);
  }
  QString line = QStringLiteral("Start page community cards: %1 of %2").arg(cards.size()).arg(total);
  if (!keys.isEmpty()) {
    line += QStringLiteral(" (%1)").arg(keys.join(QStringLiteral(" | ")));
  }
  return line;
}

} // namespace mitcad::community
