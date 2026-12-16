import QtQuick

Timer {
    property var lastAccepted: null
    interval: 4000

    // Replies can arrive out of order. Only a newer accepted edit gets a fresh deadline.
    function startFor(edit, requests) {
        if (requests.indexOf(edit) <= requests.indexOf(lastAccepted)) return
        lastAccepted = edit
        restart()
    }

    function expired(edit) {
        return edit === lastAccepted && !running
    }
}
