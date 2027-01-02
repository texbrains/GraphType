#include "studio.h"
#include "theme.h"
#include "inspector.h"

#include <QCoreApplication>
#include <QDialog>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QPainter>
#include <QPlainTextEdit>
#include <QPointer>
#include <QStyledItemDelegate>
#include <QVBoxLayout>

#include <algorithm>

namespace {
enum Role { Id = Qt::UserRole, Shortcut, Keywords, Detail };

class CommandRow final : public QStyledItemDelegate {
public:
    using QStyledItemDelegate::QStyledItemDelegate;

    void paint(QPainter *p, const QStyleOptionViewItem &option, const QModelIndex &row) const override {
        QStyledItemDelegate::paint(p, option, row);
        const auto key = row.data(Shortcut).toString();
        if (key.isEmpty())
            return;
        p->save();
        p->setPen(option.state & QStyle::State_Enabled ? (option.state & QStyle::State_Selected ? Theme::colors().selectionText : Theme::colors().muted) : Theme::colors().disabled);
        p->drawText(option.rect.adjusted(0, 0, -14, 0), Qt::AlignRight | Qt::AlignVCenter, key);
        p->restore();
    }
};

class Picker final : public QDialog {
public:
    Picker(Studio *owner, const QString &id, const QString &title, const QString &placeholder,
           std::function<void(const QString &)> choose) : QDialog(owner) {
        setAttribute(Qt::WA_DeleteOnClose);
        setObjectName(id);
        setWindowTitle(title);
        resize(530, 402);
        setProperty("picker", true);
        auto *body = new QVBoxLayout(this);
        body->setContentsMargins(14, 14, 14, 10);
        search->setObjectName("search");
        search->setAccessibleName(placeholder);
        search->setPlaceholderText(placeholder);
        search->setClearButtonEnabled(true);
        search->installEventFilter(this);
        body->addWidget(search);
        list->setObjectName("results");
        list->setAccessibleName(title);
        list->setFocusPolicy(Qt::NoFocus);
        list->setItemDelegate(new CommandRow(list));
        list->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
        body->addWidget(list, 1);
        detail->setTextFormat(Qt::PlainText);
        detail->setWordWrap(true);
        body->addWidget(detail);

        connect(search, &QLineEdit::textChanged, this, &Picker::filter);
        connect(search, &QLineEdit::returnPressed, this, [this] {
            if (list->currentItem())
                accept();
        });
        connect(list, &QListWidget::itemClicked, this, [this](QListWidgetItem *item) {
            if (item->flags() & Qt::ItemIsEnabled)
                accept();
        });
        connect(list, &QListWidget::currentItemChanged, this, [this](QListWidgetItem *item) {
            if (item)
                detail->setText(item->data(Detail).toString());
        });
        QPointer<QWidget> previous = owner->focusWidget();
        connect(this, &QDialog::finished, this, [this, previous, choose](int result) {
            if (previous)
                previous->setFocus();
            if (result == Accepted && list->currentItem())
                choose(list->currentItem()->data(Id).toString());
        });
    }

    void add(const QString &id, const QString &title, const QString &hint, const QAction *action = nullptr) {
        auto *item = new QListWidgetItem(title, list);
        item->setData(Id, id);
        item->setData(Detail, hint);
        QString keywords = title + " " + id;
        if (action) {
            item->setIcon(action->icon());
            item->setToolTip(action->toolTip());
            item->setData(Shortcut, action->shortcut().toString(QKeySequence::NativeText));
            if (!action->isEnabled())
                item->setFlags(Qt::NoItemFlags);
            keywords += " " + action->shortcut().toString() + " " + action->statusTip();
        } else {
            keywords += " " + hint;
        }
        item->setData(Keywords, keywords);
    }

    void open() override {
        filter({});
        search->setFocus();
        QDialog::open();
    }

private:
    bool eventFilter(QObject *obj, QEvent *event) override {
        if (obj == search && event->type() == QEvent::KeyPress) {
            const auto key = static_cast<QKeyEvent *>(event)->key();
            if (key == Qt::Key_Up || key == Qt::Key_Down) {
                QCoreApplication::sendEvent(list, event);
                return true;
            }
        }
        return QDialog::eventFilter(obj, event);
    }

    void filter(const QString &query) {
        const auto words = query.simplified().split(' ', Qt::SkipEmptyParts);
        QListWidgetItem *first = nullptr;
        bool any = false;
        for (int i = 0; i < list->count(); ++i) {
            auto *item = list->item(i);
            const auto keywords = item->data(Keywords).toString();
            const bool match = std::ranges::all_of(words, [&](const QString &word) {
                return keywords.contains(word, Qt::CaseInsensitive);
            });
            item->setHidden(!match);
            any |= match;
            if (!first && match && (item->flags() & Qt::ItemIsEnabled))
                first = item;
        }
        list->setCurrentItem(first);
        if (first)
            list->scrollToItem(first);
        else
            detail->setText(any ? Studio::tr("No matching action is available right now.")
                                : Studio::tr("No matches."));
    }

    QLineEdit *search = new QLineEdit(this);
    QListWidget *list = new QListWidget(this);
    QLabel *detail = new QLabel(this);
};
}

void Studio::showPalette() {
    auto *picker = new Picker(this, "commandPalette", commands.palette->text(), tr("Search commands"),
                              [this](const QString &id) {
        auto *action = findChild<QAction *>(id, Qt::FindDirectChildrenOnly);
        if (action && action->isEnabled())
            action->trigger();
    });
    for (auto *action : findChildren<QAction *>(Qt::FindDirectChildrenOnly)) {
        if (action == commands.palette || action->objectName().isEmpty() || !action->isVisible())
            continue;
        if (action == commands.redo && source->hasFocus() && source->document()->isRedoAvailable())
            continue;
        const auto hint = action->statusTip().isEmpty() ? tr("↑ ↓  Navigate     Enter  Run     Esc  Cancel")
                                                        : action->statusTip();
        picker->add(action->objectName(), action->text(), hint, action);
    }
    picker->open();
}

void Studio::showDependents(const QString &name, const QStringList &dependents, const QStringList &inputs) {
    if (dependents.isEmpty()&&inputs.isEmpty()) {
        showNotice(tr("No construction dependencies for %1.").arg(name));
        return;
    }
    auto *picker = new Picker(this, "dependentObjects", tr("Dependencies of %1").arg(name),
                              tr("Search related objects"), [this](const QString &id) {
        panel->show();
        panel->select(id.toLongLong());
    });
    const auto items = document["objects"].toObject();
    for (const auto &dependent : dependents) {
        const auto id = items.value(dependent).toObject().value("id").toInteger();
        const auto detail = panel->objectTip(id);
        picker->add(QString::number(id), tr("Dependent: %1").arg(detail.section('\n', 0, 0)), tr("Downstream dependent")+"\n"+detail.section('\n', 1));
    }
    for(const auto &input:inputs){
        const auto id=items.value(input).toObject().value("id").toInteger();const auto detail=panel->objectTip(id);
        picker->add(QString::number(id),tr("Input: %1").arg(detail.section('\n',0,0)),tr("Upstream input")+"\n"+detail.section('\n',1));
    }
    picker->open();
}

void Studio::showExamples() {
    auto *picker = new Picker(this, "exampleLibrary", commands.examples->text(), tr("Search examples"),
                              [this](const QString &id) { openExample(id); });
    picker->add("geometry_numeric", tr("Geometry and numerical links"),
                tr("Move a point and watch linked numerical values and expression points update."));
    picker->add("curve_operations",tr("Curve geometry and trajectories"),
                tr("Explore intersections, tangents, mathematical trajectories and exact path trimming."));
    picker->add("regions", tr("Regions and Boolean operations"),
                tr("Explore inequalities, holes and editable Boolean regions."));
    picker->add("paths", tr("Paths and Bezier curves"),
                tr("Explore editable control points, mixed segments and filled closed contours."));
    picker->add("plane_curves", tr("Conics and implicit curves"),
                tr("Explore analytic conics, degeneracy and an implicit contour on a coordinate system."));
    picker->add("curves", tr("Parametric and polar curves"),
                tr("Explore editable parametric and polar expressions, with a slider."));
    picker->add("catenoid", tr("Catenoid existence diagram"),
                tr("Explore the catenoid existence condition and the two solution branches."));
    picker->add("functions", tr("Functions and coordinate systems"),
                tr("Explore four function plots with independent coordinate systems."));
    picker->add("complete_quadrilateral", tr("Complete quadrilateral"),
                tr("Drag a line endpoint to explore the 24 diameter circles and eight eight-point circles."));
    picker->add("feuerbach", tr("Feuerbach’s theorem"),
                tr("Drag A, B or C. The nine-point circle touches the incircle and all three excircles."));
    picker->add("measurements", tr("Dynamic measurements"),
                tr("Drag C to update the length, radius, angle, area and coordinates."));
    picker->add("similar", tr("Similar triangles"), tr("Move O. Triangle DEF stays half the size of ABC."));
    picker->add("inscribed", tr("Inscribed angle"), tr("Move C and watch the circle through A, B and C."));
    picker->add("orthocenter", tr("Orthocenter of a triangle"), tr("Move A. The three altitudes meet at H."));
    picker->add("tangents", tr("Tangents from an external point"), tr("Drag P toward the circle. Watch the two points of tangency."));
    picker->add("triangle", tr("Incircle and circumcircle"), tr("Drag a vertex to reshape both circles."));
    picker->add("circles", tr("Two circles on a diameter"), tr("Move A or B. Both centers follow the diameter."));
    picker->add("incline", tr("Forces on an incline"), tr("Inspect weight, normal force and static friction."));
    picker->add("axes", tr("Speed over time"), tr("Explore automatic ticks, axis titles and a two-series legend."));
    picker->add("midline", tr("Triangle midline"), tr("Drag A. DE stays parallel to BC and half as long."));
    picker->open();
}
