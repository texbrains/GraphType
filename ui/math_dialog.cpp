#include "studio.h"
#include "inspector.h"
#include "editor/source_editor.h"

#include <QComboBox>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QMap>
#include <QPushButton>
#include <QRegularExpression>
#include <QSet>
#include <QScrollArea>
#include <QTabWidget>
#include <QVBoxLayout>
#include <cmath>

namespace {
QString nextName(const QString &base, const QSet<QString> &used) {
    auto name = base;
    for (int index = 2; used.contains(name); ++index)
        name = base + QString::number(index);
    return name;
}

QString number(double value) {
    // The source language is independent of Qt's active display locale.
    return QString::number(value, 'g', 17);
}

QLineEdit *field(const QString &id, const QString &value) {
    auto *edit = new QLineEdit(value);
    edit->setObjectName(id);
    return edit;
}

QLineEdit *numeric(const QString &id, double value) {
    auto *edit = field(id, number(value));
    edit->setToolTip(Studio::tr("Decimal or scientific notation, for example 1e-9."));
    return edit;
}

bool readNumber(const QLineEdit *edit, double &value) {
    // Enforce source-language numeric notation rather than accepting a locale
    // thousands separator (which would become an extra DSL argument).
    static const QRegularExpression literal(R"(^[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?$)");
    const auto text = edit->text().trimmed();
    bool ok = false;
    value = text.toDouble(&ok);
    return literal.match(text).hasMatch() && ok && std::isfinite(value);
}

QString literal(const QLineEdit *edit) {
    return edit->text().trimmed();
}

QWidget *pairRow(QWidget *first, QWidget *second) {
    auto *widget = new QWidget;
    auto *row = new QHBoxLayout(widget);
    row->setContentsMargins(0, 0, 0, 0);
    row->addWidget(first);
    row->addWidget(second);
    return widget;
}

QString checkName(const QString &name, QSet<QString> &used) {
    static const QRegularExpression valid("^[A-Za-z_][A-Za-z0-9_]{0,63}$");
    if (!valid.match(name).hasMatch())
        return Studio::tr("Use a name of 1–64 letters, digits or underscores, starting with a letter or underscore.");
    if (used.contains(name))
        return Studio::tr("The name %1 is already in use.").arg(name);
    used.insert(name);
    return {};
}

QString checkExpression(const QString &expression) {
    if (expression.trimmed().isEmpty())
        return Studio::tr("Enter an expression.");
    if (!SourceEditor::losslessInput(expression) || expression.contains('\n') || expression.contains('\r'))
        return Studio::tr("Enter the expression on one line.");
    return {};
}

struct CoordinateFields {
    QWidget *widget = new QWidget;
    QLineEdit *name, *originName;
    QComboBox *origin;
    QWidget *newOrigin;
    QLineEdit *originX, *originY, *xMin, *xMax, *yMin, *yMax, *scaleX, *scaleY;

    CoordinateFields(const QString &prefix, const QStringList &points, const QSet<QString> &used,
                     const QString &preferredOrigin) {
        auto *form = new QFormLayout(widget);
        form->setContentsMargins(0, 0, 0, 0);
        name = field(prefix + "Name", nextName("cs", used));
        form->addRow(Studio::tr("Coordinate system name"), name);
        origin = new QComboBox;
        origin->setObjectName(prefix + "Origin");
        for (const auto &point : points)
            origin->addItem(point, point);
        origin->addItem(Studio::tr("Create a new origin point"), QString());
        const int preferred = origin->findData(preferredOrigin);
        if (preferred >= 0 && !preferredOrigin.isEmpty())
            origin->setCurrentIndex(preferred);
        else {
            const int o = origin->findData("O");
            origin->setCurrentIndex(o >= 0 ? o : origin->count() - 1);
        }
        form->addRow(Studio::tr("Origin point"), origin);
        newOrigin = new QWidget;
        auto *originForm = new QFormLayout(newOrigin);
        originForm->setContentsMargins(0, 0, 0, 0);
        originName = field(prefix + "OriginName", nextName("O", used));
        originX = numeric(prefix + "OriginX", 0.);
        originY = numeric(prefix + "OriginY", 0.);
        originX->setAccessibleName(Studio::tr("Origin x"));
        originY->setAccessibleName(Studio::tr("Origin y"));
        originForm->addRow(Studio::tr("New point name"), originName);
        originForm->addRow(Studio::tr("Origin (x, y)"), pairRow(originX, originY));
        form->addRow(newOrigin);
        auto updateOrigin = [combo = origin, section = newOrigin] {
            section->setVisible(combo->currentData().toString().isEmpty());
        };
        QObject::connect(origin, &QComboBox::currentIndexChanged, widget, updateOrigin);
        updateOrigin();
        xMin = numeric(prefix + "XMin", -6.);
        xMax = numeric(prefix + "XMax", 6.);
        yMin = numeric(prefix + "YMin", -4.);
        yMax = numeric(prefix + "YMax", 4.);
        xMin->setAccessibleName(Studio::tr("Minimum x"));
        xMax->setAccessibleName(Studio::tr("Maximum x"));
        yMin->setAccessibleName(Studio::tr("Minimum y"));
        yMax->setAccessibleName(Studio::tr("Maximum y"));
        form->addRow(Studio::tr("x range (min, max)"), pairRow(xMin, xMax));
        form->addRow(Studio::tr("y range (min, max)"), pairRow(yMin, yMax));
        scaleX = numeric(prefix + "XScale", 1.);
        scaleY = numeric(prefix + "YScale", 1.);
        scaleX->setAccessibleName(Studio::tr("World units per x unit"));
        scaleY->setAccessibleName(Studio::tr("World units per y unit"));
        form->addRow(Studio::tr("World units per x, y"), pairRow(scaleX, scaleY));
    }

    QString build(QStringList &declarations, QString &coordinate, QSet<QString> &used) const {
        coordinate = name->text().trimmed();
        if (auto error = checkName(coordinate, used); !error.isEmpty())
            return error;
        double xmin, xmax, ymin, ymax, sx, sy;
        if (!readNumber(xMin, xmin) || !readNumber(xMax, xmax) || !readNumber(yMin, ymin)
            || !readNumber(yMax, ymax) || !readNumber(scaleX, sx) || !readNumber(scaleY, sy))
            return Studio::tr("Enter finite numbers in decimal or scientific notation.");
        if (!(xmin < xmax && ymin < ymax))
            return Studio::tr("Coordinate ranges must increase.");
        if (!(sx > 0. && sy > 0.))
            return Studio::tr("Coordinate scales must be positive.");
        auto originPoint = origin->currentData().toString();
        if (originPoint.isEmpty()) {
            originPoint = originName->text().trimmed();
            if (auto error = checkName(originPoint, used); !error.isEmpty())
                return error;
            double x, y;
            if (!readNumber(originX, x) || !readNumber(originY, y))
                return Studio::tr("Enter finite numbers in decimal or scientific notation.");
            if (std::abs(x) > 10000. || std::abs(y) > 10000.)
                return Studio::tr("Origin coordinates must be between -10000 and 10000.");
            declarations << QString("%1 = (%2, %3)").arg(originPoint, literal(originX), literal(originY));
        }
        declarations << QString("%1 = coords(%2, %3, %4, %5, %6, %7, %8)")
            .arg(coordinate, originPoint, literal(xMin), literal(xMax),
                 literal(yMin), literal(yMax), literal(scaleX), literal(scaleY));
        return {};
    }
};

class MathDialog final : public QDialog {
public:
    MathDialog(QWidget *parent, const QSet<QString> &used, const QStringList &points,
               const QMap<QString, QJsonObject> &systems, const QString &selected)
        : QDialog(parent), existing(used), coordinates("coords", points, used, selected),
          plotCoordinates("plotCoords", points, used, selected) {
        setObjectName("mathDialog");
        setWindowTitle(Studio::tr("Math objects"));
        auto *layout = new QVBoxLayout(this);
        auto *hint = new QLabel(Studio::tr("Create editable numerical objects. Expressions use the drawing source language."));
        hint->setWordWrap(true);
        layout->addWidget(hint);
        tabs = new QTabWidget;
        tabs->setObjectName("mathTabs");
        auto *scalarPage = new QWidget;
        auto *scalarForm = new QFormLayout(scalarPage);
        scalarName = field("scalarName", nextName("a", used));
        scalarExpression = field("scalarExpression", "2+3");
        scalarForm->addRow(Studio::tr("Scalar name"), scalarName);
        scalarForm->addRow(Studio::tr("Expression"), scalarExpression);
        tabs->addTab(scalarPage, Studio::tr("Scalar"));
        tabs->addTab(coordinates.widget, Studio::tr("Coordinates"));

        auto *plotPage = new QWidget;
        auto *plotForm = new QFormLayout(plotPage);
        plotName = field("plotName", nextName("f", used));
        plotForm->addRow(Studio::tr("Plot name"), plotName);
        plotCoordinate = new QComboBox;
        plotCoordinate->setObjectName("plotCoordinate");
        for (auto it = systems.cbegin(); it != systems.cend(); ++it)
            plotCoordinate->addItem(it.key(), it.key());
        plotCoordinate->addItem(Studio::tr("Create a coordinate system"), QString());
        const int preferred = plotCoordinate->findData(selected);
        if (!selected.isEmpty() && preferred >= 0)
            plotCoordinate->setCurrentIndex(preferred);
        plotForm->addRow(Studio::tr("Coordinate system"), plotCoordinate);
        auto *newSystem = new QGroupBox(Studio::tr("New coordinate system"));
        auto *group = new QVBoxLayout(newSystem);
        group->addWidget(plotCoordinates.widget);
        plotForm->addRow(newSystem);
        plotExpression = field("plotExpression", "sin(x)");
        plotExpression->setPlaceholderText("a*sin(x)");
        plotForm->addRow(Studio::tr("Function of x"), plotExpression);
        domainMin = numeric("plotDomainMin", -6.);
        domainMax = numeric("plotDomainMax", 6.);
        domainMin->setAccessibleName(Studio::tr("Domain minimum"));
        domainMax->setAccessibleName(Studio::tr("Domain maximum"));
        plotForm->addRow(Studio::tr("Domain (min, max)"), pairRow(domainMin, domainMax));
        auto systemChanged = [this, newSystem, systems] {
            const auto name = plotCoordinate->currentData().toString();
            newSystem->setVisible(name.isEmpty());
            const auto range = systems.value(name)["xRange"].toArray();
            domainMin->setText(range.size() == 2 ? number(range[0].toDouble()) : plotCoordinates.xMin->text());
            domainMax->setText(range.size() == 2 ? number(range[1].toDouble()) : plotCoordinates.xMax->text());
        };
        connect(plotCoordinate, &QComboBox::currentIndexChanged, this, systemChanged);
        connect(plotCoordinates.xMin, &QLineEdit::textChanged, this, [this](const QString &value) {
            domainMin->setText(value);
        });
        connect(plotCoordinates.xMax, &QLineEdit::textChanged, this, [this](const QString &value) {
            domainMax->setText(value);
        });
        auto *plotScroll = new QScrollArea;
        plotScroll->setWidgetResizable(true);
        plotScroll->setFrameShape(QFrame::NoFrame);
        plotScroll->setWidget(plotPage);
        tabs->addTab(plotScroll, Studio::tr("Function plot"));
        systemChanged();
        layout->addWidget(tabs);
        error = new QLabel;
        error->setObjectName("mathError");
        error->setWordWrap(true);
        error->setStyleSheet("color: #a3381d");
        error->hide();
        layout->addWidget(error);
        auto *buttons = new QDialogButtonBox(QDialogButtonBox::Cancel | QDialogButtonBox::Ok);
        auto *insert = buttons->button(QDialogButtonBox::Ok);
        insert->setObjectName("mathInsert");
        insert->setText(Studio::tr("Insert"));
        connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
        connect(buttons, &QDialogButtonBox::accepted, this, [this] {
            const auto message = build();
            error->setText(message);
            error->setVisible(!message.isEmpty());
            if (message.isEmpty())
                accept();
        });
        layout->addWidget(buttons);
        // Start with the plot page when a coordinate system is selected.
        if (systems.contains(selected))
            tabs->setCurrentIndex(2);
        resize(520, 580);
    }

    QString declarations;
    QString primary;

private:
    QString build() {
        QSet<QString> used = existing;
        QStringList lines;
        if (tabs->currentIndex() == 0) {
            primary = scalarName->text().trimmed();
            const auto expression = scalarExpression->text().trimmed();
            if (auto e = checkName(primary, used); !e.isEmpty())
                return e;
            if (auto e = checkExpression(expression); !e.isEmpty())
                return e;
            lines << QString("%1 = scalar(%2)").arg(primary, expression);
        } else if (tabs->currentIndex() == 1) {
            if (auto e = coordinates.build(lines, primary, used); !e.isEmpty())
                return e;
        } else {
            primary = plotName->text().trimmed();
            if (auto e = checkName(primary, used); !e.isEmpty())
                return e;
            auto coordinate = plotCoordinate->currentData().toString();
            if (coordinate.isEmpty())
                if (auto e = plotCoordinates.build(lines, coordinate, used); !e.isEmpty())
                    return e;
            const auto expression = plotExpression->text().trimmed();
            if (auto e = checkExpression(expression); !e.isEmpty())
                return e;
            double minimum, maximum;
            if (!readNumber(domainMin, minimum) || !readNumber(domainMax, maximum))
                return Studio::tr("Enter finite numbers in decimal or scientific notation.");
            if (!(minimum < maximum))
                return Studio::tr("The function domain must increase.");
            lines << QString("%1 = plot(%2, %3, %4, %5)")
                .arg(primary, coordinate, expression, literal(domainMin), literal(domainMax));
        }
        declarations = lines.join('\n');
        return {};
    }

    const QSet<QString> existing;
    CoordinateFields coordinates, plotCoordinates;
    QTabWidget *tabs;
    QLineEdit *scalarName, *scalarExpression, *plotName, *plotExpression;
    QComboBox *plotCoordinate;
    QLineEdit *domainMin, *domainMax;
    QLabel *error;
};
}

void Studio::showMathDialog() {
    if (!idle() || pending())
        return;
    const auto names = document["objects"].toObject().keys();
    auto *dialog = new MathDialog(this, QSet<QString>(names.cbegin(), names.cend()), panel->pointNames(),
                                  panel->coordinateSystems(), panel->nameOf(panel->selectedId()));
    connect(dialog, &QDialog::accepted, this, [this, dialog] {
        const auto text = dialog->declarations;
        const auto name = dialog->primary;
        // A coordinate system and its first plot are one normal source edit.
        // The Rust engine alone parses and evaluates expressions.
        session.submit({{"op", "append"}, {"source", text}}, [this, text, name](bool ok) {
            if (ok) {
                panel->select(document["objects"].toObject().value(name).toObject().value("id").toInteger());
            } else {
                const auto error = notice->text();
                source->appendPlainText(text);
                source->setFocus();
                showNotice(error, true);
            }
        });
    });
    panel->openInput(dialog);
}
