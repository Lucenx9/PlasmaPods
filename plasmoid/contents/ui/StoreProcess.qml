import QtQuick
import org.kde.plasma.plasma5support as Support

Item {
    id: root
    property Bridge api
    readonly property bool connected: !!api?.state.status
    onConnectedChanged: {
        if (!connected) return
        failure = 0
        if (running === "connecting") {
            timeout.stop()
            running = ""
        }
    }
    property string method: ""
    property string running: ""
    property int failure: 0
    // DNF installed and started the service but could not refresh its repository.
    // The service can connect before this result arrives, so connecting must not clear it.
    property bool updatesIncomplete: false
    property string command: ""

    function run(action) {
        if (running || !["probe", "start", "apt", "dnf", "pacman", "user"].includes(action)) return
        if (action !== "probe") failure = 0
        if (action !== "probe" && action !== "start") updatesIncomplete = false
        running = action
        // Only a fixed action crosses the shell boundary. Quote the local URL as one argument.
        const url = Qt.resolvedUrl("../setup/setup").toString()
        if (!url.startsWith("file:///")) {
            method = "error"
            running = ""
            return
        }
        const path = decodeURIComponent(url.slice(7))
        command = "/usr/bin/bash '" + path.replace(/'/g, "'\\''") + "' " + action + " " + Date.now()
        execute()
    }

    function execute() {
        if (running === "probe") timeout.restart()
        engine.connectSource(command)
    }

    function probeAfterFailure(code) {
        failure = code
        // A newly installed service changes the next action to Start. Keep the error.
        method = ""
        run("probe")
    }

    function finish(data) {
        const action = running
        running = ""
        const code = data["exit code"]
        const ok = data["exit status"] === 0 && code === 0
        if (action === "probe") {
            const next = ok && String(data.stdout ?? "").trim() || "error"
            if (method && method !== next) failure = 0
            method = next
            return
        }
        const partial = action === "dnf" && data["exit status"] === 0 && code === 78
        if (partial) updatesIncomplete = true
        if (!connected) {
            if (!ok) {
                probeAfterFailure(code === 78 && !partial ? 1 : code || 1)
                return
            }
            // Avoid a second Wait while one is in flight. Otherwise wake the idle bridge now.
            running = "connecting"
            timeout.restart()
            if (api.retry.running) {
                api.retry.stop()
                api.watch()
            }
        }
    }

    readonly property Timer timeout: Timer {
        interval: 10000
        onTriggered: {
            if (root.running === "connecting") {
                root.running = ""
                root.probeAfterFailure(1)
                return
            }
            engine.disconnectSource(root.command)
            root.method = "error"
            root.running = ""
        }
    }
    Support.DataSource {
        id: engine
        engine: "executable"
        onNewData: (source, data) => {
            if (source !== root.command || !root.running) return
            timeout.stop()
            disconnectSource(source)
            root.finish(data)
        }
    }
}
