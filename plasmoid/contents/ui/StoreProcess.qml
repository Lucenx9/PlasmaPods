import QtQuick
import org.kde.plasma.plasma5support as Support

Item {
    id: root
    property string method: ""
    property string running: ""
    property int failure: 0
    property string command: ""

    function run(action) {
        if (running || !["probe", "start", "apt", "dnf", "pacman", "user"].includes(action)) return
        if (action !== "probe") failure = 0
        running = action
        // Only a fixed action crosses the shell boundary. Quote the local URL as one argument.
        const path = decodeURIComponent(Qt.resolvedUrl("../setup/setup").toString().slice(7))
        command = "/usr/bin/bash '" + path.replace(/'/g, "'\\''") + "' " + action + " " + Date.now()
        if (action === "probe") timeout.restart()
        engine.connectSource(command)
    }

    Timer {
        id: timeout
        interval: 10000
        onTriggered: {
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
            const action = root.running
            const code = data["exit code"]
            root.running = ""
            if (action === "probe") {
                root.method = code === 0 ? data.stdout.trim() : "error"
            } else {
                root.failure = code === 0 ? 0 : (code || 1)
                root.run("probe")
            }
        }
    }
}
