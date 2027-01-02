#include "feedback.h"
#include "theme.h"
#include "diagnostics.h"

#include <QAction>
#include <QApplication>
#include <QClipboard>
#include <QComboBox>
#include <QDesktopServices>
#include <QDialog>
#include <QEvent>
#include <QFileInfo>
#include <QFrame>
#include <QGridLayout>
#include <QHeaderView>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QScreen>
#include <QStyle>
#include <QScrollArea>
#include <QSignalBlocker>
#include <QTreeWidget>
#include <QUrl>
#include <QVBoxLayout>
#include <algorithm>
#include <utility>

namespace {
QPushButton *compact(const QString &id, QWidget *parent) {
    auto *button = new QPushButton(parent);
    button->setObjectName(id);
    button->setProperty("uiRole", "ghost");
    button->setAutoDefault(false);
    return button;
}
QLabel *plain(QWidget *parent = nullptr) {
    auto *label = new QLabel(parent);
    label->setTextFormat(Qt::PlainText);
    return label;
}

}

Feedback::Feedback(QWidget *host, QWidget *canvas, QPushButton *indicator,
                   QAction *openLogs, QAction *exportLogs)
    : QObject(host), host(host), canvas(canvas), indicator(indicator),
      openLogs(openLogs), exportLogs(exportLogs) {
    banner = new QFrame(host);
    banner->setObjectName("feedbackBar");
    auto *bar = new QHBoxLayout(banner);
    bar->setContentsMargins(10, 4, 6, 4);
    bar->setSpacing(4);
    bannerSymbol = new QLabel(banner);
    bannerSymbol->setObjectName("feedbackSymbol");
    bar->addWidget(bannerSymbol);
    bannerIcon = plain(banner);
    bannerIcon->setObjectName("feedbackIcon");
    bar->addWidget(bannerIcon);
    bannerMessage = plain(banner);
    bannerMessage->setObjectName("feedbackMessage");
    bannerMessage->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
    bannerMessage->setTextInteractionFlags(Qt::TextSelectableByMouse);
    bar->addWidget(bannerMessage, 1);
    bannerDetails = compact("feedbackDetails", banner);
    bannerRetry = compact("feedbackRetry", banner);
    bannerClose = compact("feedbackDismiss", banner);
    bar->addWidget(bannerDetails);
    bar->addWidget(bannerRetry);
    bar->addWidget(bannerClose);
    banner->hide();

    toastFrame = new QFrame(host);
    toastFrame->setObjectName("successToast");
    auto *toastLayout = new QHBoxLayout(toastFrame);
    toastLayout->setContentsMargins(10, 4, 6, 4);
    toastLayout->setSpacing(4);
    auto *toastSymbol = new QLabel(toastFrame);
    toastSymbol->setObjectName("toastSymbol");
    toastSymbol->setPixmap(qApp->style()->standardIcon(QStyle::SP_DialogApplyButton).pixmap(16, 16));
    toastLayout->addWidget(toastSymbol);
    toastMessage = plain(toastFrame);
    toastMessage->setObjectName("toastMessage");
    toastMessage->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
    toastLayout->addWidget(toastMessage, 1);
    toastOpen = compact("toastOpen", toastFrame);
    toastClose = compact("toastDismiss", toastFrame);
    toastLayout->addWidget(toastOpen);
    toastLayout->addWidget(toastClose);
    toastFrame->hide();
    toastTimer.setSingleShot(true);
    toastTimer.setInterval(4500);
    connect(&toastTimer, &QTimer::timeout, this, &Feedback::clearToast);
    connect(toastClose, &QPushButton::clicked, this, &Feedback::clearToast);
    connect(toastOpen, &QPushButton::clicked, this, [this] {
        if (!toastFile.isEmpty() && QFileInfo::exists(toastFile))
            QDesktopServices::openUrl(QUrl::fromLocalFile(toastFile));
        clearToast();
    });
    connect(bannerClose, &QPushButton::clicked, this, &Feedback::dismissBanner);
    connect(bannerDetails, &QPushButton::clicked, this, &Feedback::showCenter);
    connect(bannerRetry, &QPushButton::clicked, this, [this] {
        if (!retry) return;
        if (bannerKind == "engine") retry("engine.disconnected");
        else if (bannerKind == "operation" && !operations.isEmpty()) retry(operations.front().code);
    });
    connect(indicator, &QPushButton::clicked, this, &Feedback::showCenter);
    host->installEventFilter(this);
    canvas->installEventFilter(this);
    connect(&Theme::controller(), &Theme::Controller::changed, this, [this, toastSymbol] {
        toastSymbol->setPixmap(qApp->style()->standardIcon(QStyle::SP_DialogApplyButton).pixmap(16, 16));
        bannerSymbol->setProperty("error", QVariant());
        refresh();
    });
    retranslate();
}

void Feedback::setLocate(std::function<bool(qint64, int, bool)> callback) { locate = std::move(callback); }
void Feedback::setObjectNameResolver(std::function<QString(qint64)> callback) { nameForId = std::move(callback); }
void Feedback::setRetry(std::function<void(const QString &)> callback) { retry = std::move(callback); }

QString Feedback::bounded(QString value, int max) {
    if (value.size() > max)
        return value.left(max - 1) + QStringLiteral("…");
    return value;
}

QString Feedback::key(const Entry &entry) {
    return QString("%1:%2:%3:%4").arg(entry.code).arg(entry.objectId).arg(entry.line).arg(entry.state);
}

QString Feedback::levelName(Level level) {
    switch (level) {
    case Level::Info: return tr("Information");
    case Level::Success: return tr("Success");
    case Level::Warning: return tr("Warning");
    case Level::Error: return tr("Error");
    }
    return {};
}

void Feedback::remember(Entry entry) {
    entry.message = bounded(entry.message, 4096);
    // Repeated gesture/error messages are one recent event, not a scroll flood.
    if (!history.isEmpty() && key(history.front()) == key(entry) &&
        history.front().level == entry.level && history.front().message == entry.message)
        history.removeFirst();
    history.prepend(std::move(entry));
    while (history.size() > 128)
        history.removeLast();
}

void Feedback::post(Entry entry, bool persistent, const QString &file) {
    remember(entry);
    if (persistent) {
        resolve(entry.code);
        operations.prepend(entry);
        while (operations.size() > 32) operations.removeLast();
        clearToast(); // An actionable failure must not be masked by success.
    }
    if (entry.level == Level::Success) {
        resolve(entry.code);
        if (!engineFailure)
            toast(entry, file);
    }
    refresh();
}

void Feedback::setSourceError(std::optional<Entry> entry, bool record) {
    if (!entry && !sourceFailure) return;
    if (record && entry && (!sourceFailure || sourceFailure->message != entry->message || sourceFailure->line != entry->line)) {
        remember(*entry);
        clearToast();
    }
    sourceFailure = std::move(entry);
    refresh();
}

void Feedback::setEngineError(std::optional<Entry> entry) {
    if (!entry && !engineFailure) return;
    if (entry && (!engineFailure || engineFailure->message != entry->message)) {
        remember(*entry);
        engineDismissed = false;
        clearToast();
    }
    engineFailure = std::move(entry);
    refresh();
}

void Feedback::resolve(const QString &code) {
    if (operations.removeIf([&](const Entry &entry) { return entry.code == code; })) refresh();
}

void Feedback::revealDrawingIssues() {
    drawingDismissed = false;
    refresh();
}

void Feedback::setDrawing(const QJsonArray &details, const QJsonArray &warnings,
                          const QString &publicationError, qint64 revision, bool replaced) {
    if (replaced) {
        drawing.clear();
        history.clear();
        sourceFailure.reset();
        operations.clear();
        engineFailure.reset();
        drawingSignature.clear();
        drawingDismissed = false;
        engineDismissed = false;
        clearToast();
    }
    QSet<QString> known, exactMessages, priorMessages;
    for (const auto &entry : drawing) {
        known.insert(key(entry));
        priorMessages.insert(entry.message);
    }
    QList<Entry> next;
    QSet<QString> collected;
    for (const auto &value : details) {
        const auto row = value.toObject();
        const auto id = row["objectId"].toInteger();
        const auto line = row["line"].toInt();
        const auto reason = row["code"].toString();
        const auto message = row["message"].toString();
        if (id <= 0 || line <= 0 || reason.isEmpty() || message.isEmpty())
            continue;
        const auto logCode = Diagnostics::geometryEvent(reason);
        Entry entry{Level::Warning, logCode ? QString::fromLatin1(logCode) : reason, message, id, line, revision, 0,
                    QDateTime::currentDateTime(), row["state"].toString()};
        if (collected.contains(key(entry)))
            continue;
        collected.insert(key(entry));
        exactMessages.insert(message);
        next.append(entry);
        if (!known.contains(key(entry)))
            remember(entry);
    }
    // Older/other engine warnings without structured object identity still
    // deserve a readable diagnostic, not guessed associations.
    for (const auto &value : warnings) {
        const auto message = value.toString();
        if (message.isEmpty() || exactMessages.contains(message)) continue;
        Entry entry{Level::Warning, "drawing.warning", message, 0, 0, revision};
        exactMessages.insert(message);
        next.append(entry);
        if (!priorMessages.contains(message)) remember(entry);
    }
    if (!publicationError.isEmpty()) {
        Entry entry{Level::Warning, "geometry.publication_unavailable", bounded(publicationError, 4096), 0, 0, revision};
        next.append(entry);
        if (!known.contains(key(entry))) remember(entry);
    }
    QStringList ids;
    for (const auto &e : next)
        // Localized messages are display data, not identity (except untyped fallback).
        ids << key(e) + (e.code == "drawing.warning" ? e.message : QString());
    ids.sort();
    const auto signature = ids.join('|');
    if (signature != drawingSignature) drawingDismissed = false;
    drawingSignature = signature;
    if (!replaced && drawing.isEmpty() && next.isEmpty()) return;
    drawing = std::move(next);
    refresh();
}

QList<Feedback::Entry> Feedback::current() const {
    QList<Entry> entries;
    if (engineFailure) entries.append(*engineFailure);
    entries.append(operations);
    if (sourceFailure) entries.append(*sourceFailure);
    entries.append(drawing);
    return entries;
}

void Feedback::refresh() {
    const auto active = current();
    indicator->setText(active.isEmpty() ? tr("Diagnostics") : tr("Diagnostics (%1)").arg(active.size()));
    indicator->setAccessibleName(indicator->text());
    indicator->setToolTip(tr("Show drawing diagnostics and recent activity"));
    QString message;
    bannerKind.clear();
    bool error = false;
    if (engineFailure && !engineDismissed) {
        message = engineFailure->message;
        error = true;
        bannerKind = "engine";
    } else if (!operations.isEmpty()) {
        message = operations.front().message;
        error = operations.front().level == Level::Error;
        bannerKind = "operation";
    } else if (!drawing.isEmpty() && !drawingDismissed) {
        message = tr("Drawing has %1 diagnostic issue(s).").arg(drawing.size());
        bannerKind = "drawing";
    }
    if (message.isEmpty()) banner->hide();
    else {
        Theme::setTone(banner, error ? "error" : "warning");
        bannerIcon->setText(error ? tr("Error") : tr("Warning"));
        if (bannerSymbol->property("error").isNull() || bannerSymbol->property("error").toBool() != error) {
            bannerSymbol->setProperty("error", error);
            bannerSymbol->setPixmap(qApp->style()->standardIcon(error ? QStyle::SP_MessageBoxCritical : QStyle::SP_MessageBoxWarning).pixmap(16,16));
        }
        bannerMessage->setToolTip(message);
        bannerMessage->setAccessibleName(message);
        bannerMessage->setProperty("fullMessage", message);
        const auto op = operations.isEmpty() ? QString() : operations.front().code;
        const bool actionable = bannerKind == "engine" ||
            (bannerKind == "operation" && (op == "native.save" || op == "native.save_as" || op == "native.snapshot" || op == "native.append" ||
                                          op == "publication.export" || op == "publication.print"));
        bannerRetry->setText(bannerKind == "engine" ? tr("Retry engine") :
            (op == "native.save_as" || op == "native.snapshot") ? tr("Choose location...") : tr("Retry"));
        bannerRetry->setVisible(actionable && bool(retry));
        banner->show();
        position();
    }
    refreshCenter();
}

void Feedback::dismissBanner() {
    if (bannerKind == "engine") engineDismissed = true;
    else if (bannerKind == "operation" && !operations.isEmpty()) operations.removeFirst();
    else if (bannerKind == "drawing") drawingDismissed = true;
    refresh();
}

void Feedback::toast(const Entry &entry, const QString &file) {
    toastFile = file;
    toastMessage->setProperty("fullMessage", tr("Success: %1").arg(entry.message));
    toastMessage->setToolTip(entry.message);
    toastMessage->setAccessibleName(toastMessage->property("fullMessage").toString());
    toastOpen->setVisible(!file.isEmpty());
    toastFrame->show();
    position();
    toastTimer.start();
}
void Feedback::clearToast() {
    toastTimer.stop();
    toastFrame->hide();
    toastFile.clear();
}

bool Feedback::eventFilter(QObject *watched, QEvent *event) {
    if ((watched == host || watched == canvas) &&
        (event->type() == QEvent::Resize || event->type() == QEvent::Move || event->type() == QEvent::Show))
        position();
    return QObject::eventFilter(watched, event);
}

void Feedback::position() {
    const auto top = canvas->mapTo(host, QPoint(0, 0));
    const auto space = canvas->size();
    // Overlays are not layout children: an accepted warning never moves the
    // viewport or changes a drag trajectory. On narrow windows the footer
    // diagnostics button remains usable even if there is no overlay room.
    if (!bannerKind.isEmpty()) {
        if (space.width() >= 280 && space.height() >= 100) {
            banner->show();
            banner->resize(qMin(740, space.width() - 20), banner->sizeHint().height());
            banner->move(top + QPoint(10, 10));
            const int available = qMax(10, banner->width() - 200 - (bannerRetry->isVisible() ? 90 : 0));
            bannerMessage->setText(bannerMessage->fontMetrics().elidedText(
                bannerMessage->property("fullMessage").toString(), Qt::ElideRight, available));
            banner->raise();
        } else banner->hide();
    }
    if (toastTimer.isActive() || !toastFrame->isHidden()) {
        if (space.width() >= 240 && space.height() >= 100) {
            const int w = qMin(445, space.width() - 20);
            toastFrame->show();
            toastFrame->resize(w, toastFrame->sizeHint().height());
            toastFrame->move(top + QPoint(space.width() - w - 10, space.height() - toastFrame->height() - 10));
            toastMessage->setText(toastMessage->fontMetrics().elidedText(
                toastMessage->property("fullMessage").toString(), Qt::ElideRight,
                qMax(10, w - (toastOpen->isVisible() ? 160 : 80))));
            toastFrame->raise();
        } else toastFrame->hide();
    }
}

void Feedback::showCenter() {
    if (center) {
        center->show();
        center->raise();
        center->activateWindow();
        return;
    }
    center = new QDialog(host);
    center->setObjectName("diagnosticsCenter");
    center->setAttribute(Qt::WA_DeleteOnClose);
    center->setModal(false);
    auto *layout = new QVBoxLayout(center);
    auto *filters = new QHBoxLayout;
    centerMode = new QComboBox(center);
    centerMode->setObjectName("diagnosticMode");
    centerLevel = new QComboBox(center);
    centerLevel->setObjectName("diagnosticLevel");
    centerSearch = new QLineEdit(center);
    centerSearch->setObjectName("diagnosticSearch");
    centerSearch->setClearButtonEnabled(true);
    filters->addWidget(centerMode, 1);
    filters->addWidget(centerLevel, 1);
    layout->addLayout(filters);
    layout->addWidget(centerSearch);
    centerList = new QTreeWidget(center);
    centerList->setObjectName("diagnosticList");
    centerList->setColumnCount(4);
    centerList->setRootIsDecorated(false);
    centerList->setUniformRowHeights(true);
    centerList->setSelectionMode(QAbstractItemView::SingleSelection);
    centerList->header()->setSectionResizeMode(0, QHeaderView::ResizeToContents);
    centerList->header()->setSectionResizeMode(1, QHeaderView::ResizeToContents);
    centerList->header()->setSectionResizeMode(2, QHeaderView::ResizeToContents);
    centerList->header()->setSectionResizeMode(3, QHeaderView::Stretch);
    layout->addWidget(centerList, 1);
    auto *detailScroll = new QScrollArea(center);
    detailScroll->setWidgetResizable(true);
    detailScroll->setMaximumHeight(140);
    detailScroll->setMinimumHeight(68);
    centerDetail = plain(detailScroll);
    centerDetail->setObjectName("diagnosticDetail");
    centerDetail->setWordWrap(true);
    centerDetail->setAlignment(Qt::AlignLeft | Qt::AlignTop);
    centerDetail->setTextInteractionFlags(Qt::TextSelectableByMouse | Qt::TextSelectableByKeyboard);
    detailScroll->setWidget(centerDetail);
    layout->addWidget(detailScroll);
    auto *actions = new QGridLayout;
    locateObject = compact("diagnosticLocateObject", center);
    locateLine = compact("diagnosticLocateSource", center);
    copyDetail = compact("diagnosticCopy", center);
    clearHistory = compact("diagnosticClearHistory", center);
    actions->addWidget(locateObject, 0, 0);
    actions->addWidget(locateLine, 0, 1);
    actions->addWidget(copyDetail, 1, 0);
    actions->addWidget(clearHistory, 1, 1);
    layout->addLayout(actions);
    auto *footer = new QGridLayout;
    openLogsButton = compact("diagnosticOpenLogs", center);
    exportLogsButton = compact("diagnosticExportLogs", center);
    closeCenter = new QPushButton(center);
    closeCenter->setObjectName("diagnosticClose");
    closeCenter->setAutoDefault(false);
    footer->addWidget(openLogsButton, 0, 0);
    footer->addWidget(exportLogsButton, 0, 1);
    footer->addWidget(closeCenter, 1, 1, Qt::AlignRight);
    layout->addLayout(footer);
    connect(centerMode, &QComboBox::currentIndexChanged, this, &Feedback::refreshCenter);
    connect(centerLevel, &QComboBox::currentIndexChanged, this, &Feedback::refreshCenter);
    connect(centerSearch, &QLineEdit::textChanged, this, &Feedback::refreshCenter);
    connect(centerList, &QTreeWidget::currentItemChanged, this, &Feedback::refreshDetail);
    connect(centerList, &QTreeWidget::itemDoubleClicked, this, [this] { navigate(true); });
    connect(locateObject, &QPushButton::clicked, this, [this] { navigate(false); });
    connect(locateLine, &QPushButton::clicked, this, [this] { navigate(true); });
    connect(copyDetail, &QPushButton::clicked, this, [this] {
        QApplication::clipboard()->setText(centerDetail->text());
    });
    connect(clearHistory, &QPushButton::clicked, this, [this] { history.clear(); refreshCenter(); });
    connect(openLogsButton, &QPushButton::clicked, openLogs, &QAction::trigger);
    connect(exportLogsButton, &QPushButton::clicked, exportLogs, &QAction::trigger);
    connect(closeCenter, &QPushButton::clicked, center, &QDialog::close);
    retranslate();
    const auto area = host->screen()->availableGeometry();
    center->resize(qMin(760, qMax(280, area.width() - 30)), qMin(560, qMax(290, area.height() - 60)));
    center->move(area.center() - QPoint(center->width() / 2, center->height() / 2));
    center->show();
}

void Feedback::retranslate() {
    bannerDetails->setText(tr("Details"));
    bannerRetry->setText(tr("Retry engine"));
    bannerClose->setText(tr("Dismiss"));
    toastOpen->setText(tr("Open file"));
    toastClose->setText(tr("Dismiss"));
    if (center) {
        center->setWindowTitle(tr("Diagnostics center"));
        const QSignalBlocker modeBlock(centerMode), levelBlock(centerLevel);
        const auto mode = centerMode->currentIndex(), level = centerLevel->currentIndex();
        centerMode->clear();
        centerMode->addItems({tr("Current issues"), tr("Recent activity")});
        centerMode->setCurrentIndex(qMax(0, mode));
        centerLevel->clear();
        centerLevel->addItems({tr("All levels"), tr("Information"), tr("Success"), tr("Warning"), tr("Error")});
        centerLevel->setCurrentIndex(qMax(0, level));
        centerMode->setAccessibleName(tr("Diagnostic scope"));
        centerLevel->setAccessibleName(tr("Diagnostic severity"));
        centerSearch->setPlaceholderText(tr("Search diagnostics"));
        centerSearch->setAccessibleName(tr("Search diagnostics"));
        centerList->setHeaderLabels({tr("Level"), tr("Object"), tr("Line"), tr("Message")});
        locateObject->setText(tr("Select object"));
        locateLine->setText(tr("Locate source"));
        copyDetail->setText(tr("Copy details"));
        clearHistory->setText(tr("Clear history"));
        openLogsButton->setText(openLogs->text());
        exportLogsButton->setText(exportLogs->text());
        closeCenter->setText(tr("Close"));
    }
    refresh();
}

void Feedback::refreshCenter() {
    if (!center) return;
    const auto previous = centerList->currentItem() ? centerList->currentItem()->data(0, Qt::UserRole).toString() : QString();
    const auto filter = centerSearch->text().trimmed();
    QList<Entry> entries = centerMode->currentIndex() == 1 ? history : current();
    shown.clear();
    const QSignalBlocker block(centerList);
    centerList->clear();
    QTreeWidgetItem *selected = nullptr;
    for (const auto &entry : entries) {
        if (centerLevel->currentIndex() > 0 && int(entry.level) != centerLevel->currentIndex() - 1)
            continue;
        const auto name = nameForId && entry.objectId ? nameForId(entry.objectId) : QString();
        const auto level = levelName(entry.level);
        const auto line = entry.line ? QString::number(entry.line) : QString();
        if (!filter.isEmpty() && !QStringList{entry.message,name,entry.code,line,level}.join(' ').contains(filter,Qt::CaseInsensitive))
            continue;
        auto *row = new QTreeWidgetItem(centerList, {level,name,line,bounded(entry.message, 150)});
        row->setData(0, Qt::UserRole, key(entry));
        row->setData(0, Qt::UserRole + 1, shown.size());
        row->setToolTip(3, entry.message);
        if (entry.level == Level::Error) row->setForeground(0, Theme::colors().errorText);
        if (entry.level == Level::Warning) row->setForeground(0, Theme::colors().warningText);
        if (entry.level == Level::Success) row->setForeground(0, Theme::colors().successText);
        if (key(entry) == previous) selected = row;
        shown.append(entry);
    }
    if (selected) centerList->setCurrentItem(selected);
    else if (centerList->topLevelItemCount()) centerList->setCurrentItem(centerList->topLevelItem(0));
    clearHistory->setVisible(centerMode->currentIndex() == 1);
    refreshDetail();
}

void Feedback::refreshDetail() {
    if (!center) return;
    const auto *item = centerList->currentItem();
    const int i = item ? item->data(0, Qt::UserRole + 1).toInt() : -1;
    if (i < 0 || i >= shown.size()) {
        centerDetail->setText(tr("No diagnostics match this view."));
        locateObject->setEnabled(false);
        locateLine->setEnabled(false);
        copyDetail->setEnabled(false);
        return;
    }
    const auto &e = shown.at(i);
    QString details = e.message + "\n" + tr("Event: %1").arg(e.code);
    if (!e.state.isEmpty()) {
        const auto state = e.state == "undefined" ? tr("Undefined") :
                           e.state == "unavailable" ? tr("Unavailable") : tr("Warning");
        details += "\n" + tr("State: %1").arg(state);
    }
    if (sessionId) details += "\n" + tr("Session: %1").arg(sessionId);
    if (e.objectId > 0) details += " · " + tr("Object ID: %1").arg(e.objectId);
    if (e.revision >= 0) details += "\n" + tr("Revision: %1").arg(e.revision);
    if (e.request) details += " · " + tr("Request: %1").arg(e.request);
    if (centerMode->currentIndex() == 1)
        details += "\n" + e.time.toLocalTime().toString(Qt::ISODate);
    centerDetail->setText(details);
    // Historical source may have changed. Only live issues have navigable identity.
    const bool live = centerMode->currentIndex() == 0;
    locateObject->setEnabled(live && e.objectId > 0);
    locateLine->setEnabled(live && (e.line > 0 || e.objectId > 0));
    copyDetail->setEnabled(true);
}

void Feedback::navigate(bool line) {
    if (!center || !locate || centerMode->currentIndex() != 0) return;
    const auto *item = centerList->currentItem();
    const int i = item ? item->data(0, Qt::UserRole + 1).toInt() : -1;
    if (i < 0 || i >= shown.size()) return;
    const auto entry = shown.at(i);
    if (locate(entry.objectId, entry.line, line)) center->hide();
    else centerDetail->setText(centerDetail->text() + "\n" +
                              tr("Finish or revert the source draft before navigating to this accepted object."));
}
