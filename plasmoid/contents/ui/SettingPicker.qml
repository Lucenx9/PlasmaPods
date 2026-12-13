import QtQuick
import QtQuick.Controls as QQC

QQC.ComboBox {
    required property Bridge api
    required property int reportedIndex
    property int revision: 0
    currentIndex: reportedIndex

    function submit(key, amount) {
        const version = ++revision
        api.send(key, amount, accepted => {
            if (!accepted && version === revision)
                currentIndex = Qt.binding(() => reportedIndex)
        })
    }
}
