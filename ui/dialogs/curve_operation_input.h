#pragma once
#include "expression_input.h"
#include "editor/source_editor.h"
#include <QComboBox>
#include <QCoreApplication>
#include <QFormLayout>
#include <QJsonArray>
#include <QJsonObject>
#include <QLabel>
#include <QLineEdit>
#include <QVBoxLayout>

class CurveOperationInput final:public QWidget {
public:
    static QString tr(const char *s){return QCoreApplication::translate("CurveOperationInput",s);}
    CurveOperationInput(const QStringList &curveNames,const QStringList &fieldNames,const QStringList &pointNames,
                        const QStringList &sliderNames,const QStringList &values,const QStringList &functions,
                        const QString &selected={}):curves(curveNames),fields(fieldNames),points(pointNames),sliders(sliderNames),preferred(selected){
        auto *form=new QFormLayout(this);form->setContentsMargins(0,0,0,0);
        operation=new QComboBox;operation->setObjectName("curveOperation");
        operation->addItem(tr("Point on curve"),"pointon");
        operation->addItem(tr("Tangent at parameter"),"tangentat");
        operation->addItem(tr("Curve intersection (two seeds)"),"curveintersect");
        operation->addItem(tr("Implicit intersection (bracket)"),"levelintersect");
        operation->addItem(tr("Implicit tangent at point"),"leveltangent");
        operation->addItem(tr("Trim parameter interval"),"trim");
        operation->addItem(tr("Point trajectory"),"locus");
        form->addRow(tr("Operation"),operation);
        first=new QComboBox;first->setObjectName("curveOperand0");
        second=new QComboBox;second->setObjectName("curveOperand1");
        firstLabel=new QLabel;secondLabel=new QLabel;
        form->addRow(firstLabel,first);form->addRow(secondLabel,second);
        for(int i=0;i<2;++i){
            param[i]=new QLineEdit(i?"1":"0");param[i]->setObjectName(QString("curveParameter%1").arg(i));
            paramLabel[i]=new QLabel;
            paramWidget[i]=ExpressionInput::withValues(param[i],values,functions);
            form->addRow(paramLabel[i],paramWidget[i]);
        }
        hint=new QLabel;hint->setWordWrap(true);form->addRow(hint);
        connect(operation,&QComboBox::currentIndexChanged,this,[this]{updateFields();});
        updateFields();
    }
    void initialize(const QJsonObject &info){
        operation->setCurrentIndex(operation->findData(info["operation"].toString()));
        const auto operands=info["operands"].toArray(),parameters=info["parameters"].toArray();
        if(!operands.isEmpty())first->setCurrentText(operands[0].toString());
        if(operands.size()>1)second->setCurrentText(operands[1].toString());
        for(int i=0;i<parameters.size()&&i<2;++i)param[i]->setText(parameters[i].toString());
        operation->setEnabled(false);
    }
    QString definition(QString &error)const{
        const auto op=operation->currentData().toString();QStringList args;
        if(first->currentText().isEmpty()){error=tr("Choose the required input objects.");return {};}
        args<<first->currentText();
        if(twoOperands(op)){
            if(second->currentText().isEmpty()){error=tr("Choose the required input objects.");return {};}
            args<<second->currentText();
        }
        for(int i=0;i<parameterCount(op);++i){
            const auto expr=param[i]->text().trimmed();
            if(expr.isEmpty()||!SourceEditor::losslessInput(expr)||expr.contains('\n')||expr.contains('\r')){error=tr("Enter valid one-line parameter expressions.");return {};}
            args<<expr;
        }
        return op+"("+args.join(", ")+")";
    }
    QComboBox *operation;
private:
    static bool twoOperands(const QString &op){return op=="curveintersect"||op=="levelintersect"||op=="leveltangent"||op=="locus";}
    static int parameterCount(const QString &op){return op=="leveltangent"?0:(op=="pointon"||op=="tangentat")?1:2;}
    void fill(QComboBox *box,const QStringList &names){
        const auto old=box->currentText();box->clear();box->addItems(names);
        if(names.contains(old))box->setCurrentText(old);else if(names.contains(preferred))box->setCurrentText(preferred);
    }
    void updateFields(){
        const auto op=operation->currentData().toString();
        const bool isPoint=op=="locus"||op=="leveltangent";
        fill(first,isPoint?points:curves);
        firstLabel->setText(isPoint?tr("Point"):tr("Curve"));
        const bool two=twoOperands(op);second->setVisible(two);secondLabel->setVisible(two);
        if(two){fill(second,op=="locus"?sliders:op=="curveintersect"?curves:fields);secondLabel->setText(op=="locus"?tr("Slider"):op=="curveintersect"?tr("Second curve"):tr("Implicit curve or conic"));}
        const int count=parameterCount(op);
        for(int i=0;i<2;++i){paramLabel[i]->setVisible(i<count);paramWidget[i]->setVisible(i<count);}
        if(count==1)paramLabel[0]->setText(tr("Parameter"));
        else if(op=="curveintersect"){paramLabel[0]->setText(tr("First seed"));paramLabel[1]->setText(tr("Second seed"));}
        else {paramLabel[0]->setText(tr("Lower parameter"));paramLabel[1]->setText(tr("Upper parameter"));}
        if(op=="curveintersect")hint->setText(tr("Select seeds near the desired transverse intersection. A residual and regularity check rejects unreliable roots."));
        else if(op=="levelintersect")hint->setText(tr("Choose a continuous sign-changing parameter bracket. Tangential roots require a different construction."));
        else if(op=="leveltangent")hint->setText(tr("The point must lie on the implicit curve at a regular point."));
        else if(op=="locus")hint->setText(tr("Trace the selected dependent point while the slider varies. General trajectories are numerical estimates."));
        else hint->setText(tr("Use the native curve parameter: x, t, angle in radians, path segment index, or line A+t(B-A)."));
    }
    QStringList curves,fields,points,sliders;QString preferred;
    QComboBox *first,*second;QLabel *firstLabel,*secondLabel,*paramLabel[2],*hint;
    QLineEdit *param[2];QWidget *paramWidget[2];
};
