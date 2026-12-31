#include "style_editor.h"
#include "icons/icons.h"

#include <QCheckBox>
#include <QColorDialog>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QDoubleSpinBox>
#include <QFormLayout>
#include <QLabel>
#include <QLineEdit>
#include <QPainter>
#include <QPushButton>
#include <QRegularExpressionValidator>
#include <QSlider>
#include <QVBoxLayout>

namespace {
QIcon sample(Qt::PenStyle stroke, const QString &arrow = {}) {
    QPixmap image(96, 32);
    image.fill(Qt::transparent);
    QPainter painter(&image);
    painter.setRenderHint(QPainter::Antialiasing);
    const QColor ink("#343947");
    painter.setPen(QPen(ink, 4, stroke, Qt::FlatCap));
    painter.drawLine(4, 16, 92, 16);
    auto tip = [&](int end, int base) {
        painter.setPen(QPen(ink, 4, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
        const QPolygon points{{base, 6}, {end, 16}, {base, 26}};
        if (arrow == "open")
            painter.drawPolyline(points);
        else {
            painter.setBrush(ink);
            painter.drawPolygon(points);
        }
    };
    if (arrow == "start" || arrow == "both")
        tip(4, 20);
    if (arrow == "end" || arrow == "both" || arrow == "open")
        tip(92, 76);
    return QIcon(image);
}
}

StyleEditor::StyleEditor(const QString &name, const QString &kind, const QJsonObject &style, QWidget *parent)
    : QDialog(parent), form(new QFormLayout), apply(new QPushButton(tr("Apply"))) {
    setObjectName("styleEditor");
    setWindowTitle(tr("Style · %1").arg(name));
    setMinimumWidth(374);
    setStyleSheet(R"(
        QDialog#styleEditor { background: white; }
        QLabel { color: #535967; }
        QLineEdit, QDoubleSpinBox, QComboBox {
            background: #f6f7fa; border: 1px solid #e1e4eb; border-radius: 6px;
            min-height: 30px; padding-left: 8px;
        }
        QDoubleSpinBox QLineEdit { background: transparent; border: 0; min-height: 0; padding: 0; }
        QLineEdit:focus, QDoubleSpinBox:focus, QComboBox:focus { border-color: #85a5f8; }
        QDoubleSpinBox { padding-right: 24px; }
        QDoubleSpinBox::up-button, QDoubleSpinBox::down-button {
            width: 22px; border: none; margin-right: 2px; background: transparent;
        }
        QDoubleSpinBox::up-button:hover, QDoubleSpinBox::down-button:hover { background: #e7eeff; }
        QDoubleSpinBox::up-arrow { image: url(:/up.svg); width: 10px; height: 7px; }
        QDoubleSpinBox::down-arrow { image: url(:/down.svg); width: 10px; height: 7px; }
        QSlider::groove:horizontal { height: 4px; background: #e1e4eb; border-radius: 2px; }
        QSlider::sub-page:horizontal { background: #3265ed; border-radius: 2px; }
        QSlider::handle:horizontal {
            background: #fff; border: 2px solid #3265ed; border-radius: 7px; width: 10px; margin: -5px 0;
        }
        QLineEdit:disabled { color: #858b98; }
        QComboBox::drop-down { border: none; width: 26px; }
        QComboBox::down-arrow { image: url(:/down.svg); width: 12px; height: 10px; }
    )");

    auto *body = new QVBoxLayout(this);
    body->setContentsMargins(20, 18, 20, 16);
    body->setSpacing(20);
    form->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);
    form->setLabelAlignment(Qt::AlignLeft | Qt::AlignVCenter);
    form->setHorizontalSpacing(18);
    form->setVerticalSpacing(12);
    body->addLayout(form);

    addColor(tr("Color"), "color", style["color"].toString());
    auto number = [&](const QString &title, const QString &key, double initial,
                      double min, double max, double step, double scale = 1.) {
        auto *field = new QDoubleSpinBox;
        field->setObjectName(key);
        field->setAccessibleName(title);
        field->setRange(min, max);
        field->setSingleStep(step);
        field->setAccelerated(true);
        field->setValue(style[key].toDouble(initial) * scale);
        connect(field, &QDoubleSpinBox::valueChanged, this, [this, key, scale, start = field->value()](double v) {
            setField(key, v / scale, start / scale);
        });
        return field;
    };
    auto choice = [&](const QString &title, const QString &key, const QString &fallback) {
        auto *field = new QComboBox;
        field->setObjectName(key);
        field->setIconSize({48, 16});
        form->addRow(title, field);
        const auto initial = style[key].toString(fallback);
        connect(field, &QComboBox::currentIndexChanged, this, [this, key, field, initial] {
            setField(key, field->currentData().toString(), initial);
        });
        return field;
    };
    if (style["defaultFontSize"].isDouble()) {
        const auto title = kind == "formula" || kind == "text" || kind == "axis" || kind == "legend"
            ? tr("Font size") : tr("Point name size");
        form->addRow(title, number(title, "fontSize", style["defaultFontSize"].toDouble(), 1, 512, 1));
    } else {
        form->addRow(tr("Line width"), number(tr("Line width"), "width", style["defaultWidth"].toDouble(),
                                             0.25, 24, 0.25));
        auto *dash = choice(tr("Line style"), "dash", "solid");
        dash->addItem(sample(Qt::SolidLine), tr("Solid"), "solid");
        dash->addItem(sample(Qt::DashLine), tr("Dashed"), "dashed");
        dash->addItem(sample(Qt::DotLine), tr("Dotted"), "dotted");
        dash->addItem(sample(Qt::DashDotLine), tr("Dash-dot"), "dashdot");
        dash->setCurrentIndex(dash->findData(style["dash"].toString("solid")));
        if (kind == "arrow") {
            auto *arrow = choice(tr("Arrowheads"), "arrow", "end");
            arrow->addItem(sample(Qt::SolidLine, "end"), tr("End"), "end");
            arrow->addItem(sample(Qt::SolidLine, "start"), tr("Start"), "start");
            arrow->addItem(sample(Qt::SolidLine, "both"), tr("Both ends"), "both");
            arrow->addItem(sample(Qt::SolidLine, "open"), tr("Open end"), "open");
            arrow->addItem(sample(Qt::SolidLine), tr("None"), "none");
            arrow->setCurrentIndex(arrow->findData(style["arrow"].toString("end")));
        } else if (kind == "circle" || kind == "incircle" || kind == "circumcircle" || kind == "triangle") {
            addColor(tr("Fill"), "fill", style["fill"].toString("none"));
        }
    }

    auto *opacity = number(tr("Opacity"), "opacity", 1, 0, 100, 5, 100);
    opacity->setSuffix("%");
    auto *slider = new QSlider(Qt::Horizontal);
    slider->setAccessibleName(tr("Opacity"));
    slider->setRange(0, 100);
    slider->setValue(qRound(opacity->value()));
    connect(slider, &QSlider::valueChanged, opacity, &QDoubleSpinBox::setValue);
    connect(opacity, &QDoubleSpinBox::valueChanged, slider, [slider](double value) {
        const QSignalBlocker blocked(slider);
        slider->setValue(qRound(value));
    });
    auto *opacityRow = new QHBoxLayout;
    opacityRow->addWidget(slider, 1);
    opacityRow->addWidget(opacity);
    form->addRow(tr("Opacity"), opacityRow);

    auto *buttons = new QDialogButtonBox;
    auto *reset = buttons->addButton(tr("Reset style"), QDialogButtonBox::ResetRole);
    reset->setObjectName("resetStyle");
    reset->setAutoDefault(false);
    auto *cancel = buttons->addButton(tr("Cancel"), QDialogButtonBox::RejectRole);
    cancel->setObjectName("cancelStyle");
    buttons->addButton(apply, QDialogButtonBox::AcceptRole);
    apply->setObjectName("apply");
    apply->setDefault(true);
    apply->setEnabled(false);
    body->addWidget(buttons);
    connect(cancel, &QPushButton::clicked, this, &QDialog::reject);
    connect(reset, &QPushButton::clicked, this, [this, name] {
        emit editRequested({{"op", "resetstyle"}, {"name", name}});
        accept();
    });
    connect(apply, &QPushButton::clicked, this, [this, name] {
        changes.insert("op", "style");
        changes.insert("name", name);
        emit editRequested(changes);
        accept();
    });
}

void StyleEditor::addColor(const QString &title, const QString &key, const QString &initial) {
    const auto start = initial.toLower();
    auto *row = new QHBoxLayout;
    auto *swatch = new QPushButton;
    swatch->setProperty("iconOnly", true);
    swatch->setAccessibleName(title);
    swatch->setAutoDefault(false);
    swatch->setFixedSize(32, 32);
    swatch->setIconSize({30, 30});
    auto *hex = new QLineEdit(start == "none" ? "#dce7ff" : start);
    hex->setObjectName(key);
    hex->setAccessibleName(title);
    hex->setValidator(new QRegularExpressionValidator(QRegularExpression("#?[0-9a-fA-F]{6}"), hex));
    hex->setToolTip(tr("Enter a six-digit hex color, for example #3565ed."));
    row->addWidget(swatch);
    row->addWidget(hex);
    QCheckBox *fill = nullptr;
    if (key == "fill") {
        fill = new QCheckBox(title);
        fill->setObjectName("fillEnabled");
        fill->setChecked(start != "none");
        form->addRow(fill, row);
    } else {
        form->addRow(title, row);
    }
    auto color = [hex] {
        const auto value = hex->text();
        return QColor(value.startsWith('#') ? value : "#" + value);
    };
    auto update = [this, key, start, fill, hex, swatch, color] {
        const bool enabled = !fill || fill->isChecked();
        hex->setEnabled(enabled);
        swatch->setEnabled(enabled);
        swatch->setIcon(hex->hasAcceptableInput() ? Icons::swatch(color(), false) : QIcon());
        if (!enabled || hex->hasAcceptableInput())
            setField(key, enabled ? color().name() : QString("none"), start);
        else
            setField(key, QJsonValue::Null, start);
    };
    update();
    if (fill)
        connect(fill, &QCheckBox::toggled, this, update);
    connect(hex, &QLineEdit::textChanged, this, update);
    connect(swatch, &QPushButton::clicked, this, [this, title, hex, color] {
        const auto selected = QColorDialog::getColor(color(), this, title);
        if (selected.isValid())
            hex->setText(selected.name());
    });
}

void StyleEditor::setField(const QString &key, const QJsonValue &value, const QJsonValue &initial) {
    if (value == initial)
        changes.remove(key);
    else
        changes.insert(key, value);
    apply->setEnabled(!changes.isEmpty() && !changes.value("color").isNull() && !changes.value("fill").isNull());
}
