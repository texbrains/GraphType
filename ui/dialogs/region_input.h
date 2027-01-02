#pragma once
#include "expression_input.h"
#include "editor/source_editor.h"
#include <QComboBox>
#include <QCheckBox>
#include <QCoreApplication>
#include <QFormLayout>
#include <QJsonObject>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QSpinBox>
#include <QStringListModel>
#include <QVBoxLayout>

// Shared creation/inspector form. Math remains in the Rust transaction.
class RegionInput final : public QWidget {
public:
    static QString tr(const char *s) {return QCoreApplication::translate("RegionInput",s);}
    RegionInput(const QStringList &boundaries,const QStringList &systems,
                const QStringList &values,const QStringList &functions,bool newCoordinate,
                const QString &preferred={}) {
        auto *layout=new QVBoxLayout(this);
        layout->setContentsMargins(0,0,0,0);
        auto *top=new QFormLayout;
        operation=new QComboBox;operation->setObjectName("regionOperation");
        operation->addItem(tr("Inequality region"),"inequality");
        operation->addItem(tr("Region from closed boundaries"),"region");
        operation->addItem(tr("Union"),"union");
        operation->addItem(tr("Intersection"),"intersection");
        operation->addItem(tr("Difference / cutout"),"difference");
        operation->addItem(tr("Exclusive or"),"xor");
        operation->addItem(tr("Clip to region"),"clip");
        top->addRow(tr("Operation"),operation);layout->addLayout(top);
        auto *mathPage=new QWidget;
        auto *math=new QFormLayout(mathPage);math->setContentsMargins(0,0,0,0);
        coordinate=new QComboBox;coordinate->setObjectName("regionCoordinate");
        for(const auto &name:systems)coordinate->addItem(name,name);
        if(newCoordinate)coordinate->addItem(tr("Create a coordinate system"),QString());
        if(!preferred.isEmpty() && coordinate->findData(preferred)>=0)coordinate->setCurrentIndex(coordinate->findData(preferred));
        math->addRow(tr("Coordinate system"),coordinate);
        expression=new QLineEdit("x^2+y^2-4");expression->setObjectName("regionExpression");
        math->addRow("F(x,y)",ExpressionInput::withValues(expression,values,functions,"x"));
        relation=new QComboBox;relation->setObjectName("regionRelation");
        relation->addItem(QString::fromUtf8("≤ 0"),"le");relation->addItem("< 0","lt");
        relation->addItem(QString::fromUtf8("≥ 0"),"ge");relation->addItem("> 0","gt");
        math->addRow(tr("Relation"),relation);
        auto *domain=new QLabel(tr("The coordinate-system bounds define the finite domain. Unresolved cells are diagnosed."));
        domain->setWordWrap(true);math->addRow(domain);layout->addWidget(mathPage);
        auto *setPage=new QWidget;
        auto *sets=new QFormLayout(setPage);sets->setContentsMargins(0,0,0,0);
        count=new QSpinBox;count->setObjectName("regionOperandCount");count->setRange(1,8);
        sets->addRow(tr("Operand count"),count);
        auto *model=new QStringListModel(boundaries,this);
        for(int i=0;i<8;++i){
            auto *box=new QComboBox;
            box->setObjectName(QString("regionOperand%1").arg(i));
            box->setModel(model);
            if(!boundaries.isEmpty())box->setCurrentIndex(qMin(i,int(boundaries.size()-1)));
            if(i==0 && boundaries.contains(preferred))box->setCurrentText(preferred);
            auto *label=new QLabel(tr("Operand %1").arg(i+1));
            operandLabels.append(label);operands.append(box);sets->addRow(label,box);
        }
        hint=new QLabel;hint->setWordWrap(true);sets->addRow(hint);
        hide=new QCheckBox(tr("Hide input drawings after creating the region"));
        hide->setObjectName("regionHideInputs");hide->setChecked(true);
        sets->addRow(hide);hide->setVisible(newCoordinate);
        layout->addWidget(setPage);
        layout->addStretch(1);
        auto updateCount=[this]{
            for(int i=0;i<operands.size();++i){
                const bool visible=i<count->value();
                operands[i]->setVisible(visible);operandLabels[i]->setVisible(visible);
            }
        };
        auto update=[this,mathPage,setPage,updateCount]{
            const auto op=operation->currentData().toString();
            mathPage->setVisible(op=="inequality");setPage->setVisible(op!="inequality");
            count->setRange(op=="region"?1:2,op=="clip"?2:8);
            count->setValue(op=="region"?1:2);
            if(op=="region"||op=="difference")hint->setText(tr("The first boundary is the subject; the following boundaries are subtracted."));
            else if(op=="clip")hint->setText(tr("Keep the portion of the first region inside the second."));
            else hint->setText(tr("Choose closed paths, circles, triangles or existing regions."));
            updateCount();
        };
        connect(count,&QSpinBox::valueChanged,this,updateCount);
        connect(operation,&QComboBox::currentIndexChanged,this,update);
        update();
    }
    bool isInequality() const{return operation->currentData().toString()=="inequality";}
    QStringList hiddenOperands() const { QStringList names; if(!isInequality()&&hide->isVisible()&&hide->isChecked())for(int i=0;i<count->value();++i)names<<operands[i]->currentText();names.removeDuplicates();return names; }
    void initialize(const QJsonObject &form){
        operation->setCurrentIndex(qMax(0,operation->findData(form["operation"].toString())));
        if(isInequality()){
            coordinate->setCurrentIndex(coordinate->findData(form["coordinate"].toString()));
            expression->setText(form["expression"].toString());
            relation->setCurrentIndex(relation->findData(form["relation"].toString()));
        }else{
            const auto args=form["operands"].toArray();
            if(!args.isEmpty())count->setValue(int(args.size()));
            for(qsizetype i=0;i<args.size()&&i<operands.size();++i)operands[i]->setCurrentText(args[i].toString());
        }
    }
    QString definition(const QString &selectedCoordinate,QString &error) const{
        const auto op=operation->currentData().toString();
        if(isInequality()){
            const auto expr=expression->text().trimmed();
            if(selectedCoordinate.isEmpty()||expr.isEmpty()||!SourceEditor::losslessInput(expr)||expr.contains('\n')||expr.contains('\r')){
                error=tr("Choose a coordinate system and enter a one-line expression.");return {};
            }
            return QString("inequality(%1, %2, %3)").arg(selectedCoordinate,expr,relation->currentData().toString());
        }
        QStringList refs;
        for(int i=0;i<count->value();++i){
            const auto name=operands[i]->currentText();
            if(name.isEmpty()){error=tr("Create or choose closed boundaries first.");return {};}
            refs<<name;
        }
        return op+"("+refs.join(", ")+")";
    }
    QComboBox *operation,*coordinate,*relation;
private:
    QLineEdit *expression;
    QSpinBox *count;
    QList<QComboBox*> operands;
    QList<QLabel*> operandLabels;
    QLabel *hint;
    QCheckBox *hide;
};
