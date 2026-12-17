import QtQuick
import qs.controls
import qs.theme

// Something the agent needs a person for: leave to do a thing, or the answers to a form.
Rectangle {
    id: root

    required property Chat chat
    required property var question

    readonly property var params: question.params
    readonly property bool permission: question.method === "session/request_permission"
    readonly property string detail: permission ? chat.plain(params.subject?.toolCall?.content ?? []) : ""
    readonly property var required: params.requestedSchema?.required ?? []
    readonly property var fields: (params.requestedSchema?.order ?? []).map(key => ({key, schema: params.requestedSchema.properties[key]}))
    readonly property bool complete: required.every(key => answers[key] !== undefined) && !Object.values(answers).some(Number.isNaN)

    readonly property Item focused: Window.activeFocusItem

    // By the name of the field; NaN is what was typed where a number goes and isn't one.
    property var answers: ({})

    function set(key: string, value: var): void {
        const next = Object.assign({}, answers);
        if (value === undefined || value === "" || value?.length === 0)
            delete next[key];
        else
            next[key] = value;
        answers = next;
    }

    function choices(schema: var): var {
        const source = schema.type === "array" ? schema.items ?? {} : schema;
        if (schema.type === "boolean")
            return [{const: true, title: "Yes"}, {const: false, title: "No"}];
        return source.oneOf ?? source.anyOf ?? (source.enum ?? []).map(value => ({const: value, title: String(value)}));
    }

    function pick(field: var, value: var): void {
        const held = answers[field.key];
        if (field.schema.type !== "array")
            set(field.key, held === value ? undefined : value);
        else
            set(field.key, held?.includes(value) ? held.filter(v => v !== value) : [...(held ?? []), value]);
    }

    function typed(field: var, text: string): void {
        const type = field.schema.type;
        if (!["number", "integer"].includes(type) || !text.trim()) {
            set(field.key, text.trim() && text);
            return;
        }
        // Some write 1,5 and others 1.5.
        const number = Number(text.replace(",", "."));
        set(field.key, Number.isFinite(number) && (type === "number" || Number.isInteger(number)) ? number : NaN);
    }

    // Tab also reaches what is out of sight in a long form.
    onFocusedChanged: {
        let item = focused;
        while (item && item !== content)
            item = item.parent;
        if (!item)
            return;
        const top = focused.mapToItem(content, 0, 0).y;
        scroll.contentY = Math.max(0, Math.min(top - 14, Math.max(scroll.contentY, top + focused.height + 14 - scroll.height)));
    }

    implicitHeight: content.implicitHeight + buttons.implicitHeight + 46
    radius: Theme.radiusLarge
    color: Theme.raised
    border.width: 1
    border.color: Theme.line

    Flickable {
        id: scroll

        anchors.top: parent.top
        anchors.bottom: buttons.top
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.margins: 16
        anchors.bottomMargin: 14
        contentHeight: content.implicitHeight
        boundsBehavior: Flickable.StopAtBounds
        clip: true

        Column {
            id: content

            width: scroll.width
            spacing: 14

            Text {
                width: parent.width
                text: root.chat.words(root.question)
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: Theme.text
                font.family: Theme.sans
                font.pixelSize: Theme.body
                font.variableAxes: Theme.strong
            }

            CodeBox {
                visible: root.detail !== ""
                width: parent.width
                maximumHeight: 180
                color: Theme.background
                text: root.detail
            }

            Repeater {
                model: root.permission ? [] : root.fields

                Column {
                    id: field

                    required property var modelData
                    readonly property var options: root.choices(modelData.schema)
                    readonly property string name: modelData.schema.description ?? modelData.schema.title ?? modelData.key
                    readonly property bool wrong: Number.isNaN(root.answers[modelData.key])

                    width: content.width
                    spacing: 8

                    Text {
                        width: parent.width
                        text: root.required.includes(field.modelData.key) ? field.name : `${field.name} (optional)`
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        color: Theme.text
                        font.family: Theme.sans
                        font.pixelSize: Theme.body
                    }

                    Flow {
                        width: parent.width
                        visible: field.options.length > 0
                        spacing: 8

                        Repeater {
                            model: field.options

                            TextButton {
                                required property var modelData
                                readonly property var held: root.answers[field.modelData.key]

                                width: Math.min(implicitWidth, content.width)
                                text: modelData.title ?? String(modelData.const)
                                checked: Array.isArray(held) ? held.includes(modelData.const) : held === modelData.const
                                onClicked: root.pick(field.modelData, modelData.const)
                            }
                        }
                    }

                    Field {
                        visible: field.options.length === 0
                        width: parent.width
                        color: Theme.background
                        label: field.name
                        wrong: field.wrong
                        onTextChanged: root.typed(field.modelData, text)
                        onSubmitted: if (root.complete) send.clicked()
                    }

                    Label {
                        visible: field.wrong
                        text: field.modelData.schema.type === "integer" ? "This needs a whole number." : "This needs a number."
                        color: Theme.danger
                    }
                }
            }
        }
    }

    // They stay in sight while a long form scrolls.
    Flow {
        id: buttons

        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.margins: 16
        spacing: 8
        layoutDirection: Qt.RightToLeft

        Repeater {
            model: root.permission ? root.params.options : []

            TextButton {
                required property var modelData

                width: Math.min(implicitWidth, content.width)
                text: modelData.name
                filled: modelData.kind === "allow_once"
                onClicked: root.chat.reply(root.question, {outcome: {outcome: "selected", optionId: modelData.optionId}})
            }
        }

        TextButton {
            id: send

            visible: !root.permission
            enabled: root.complete
            opacity: enabled ? 1 : 0.5
            text: "Send answers"
            filled: true
            onClicked: root.chat.reply(root.question, {action: "accept", content: root.answers})
        }

        TextButton {
            visible: !root.permission
            text: "Skip"
            onClicked: root.chat.reply(root.question, {action: "decline"})
        }
    }
}
