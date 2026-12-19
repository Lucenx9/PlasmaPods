import QtQuick
import "../../plasmoid/contents/ui" as Pods

// Feed snapshots through the real Wait loop independently of SetFor replies.
Pods.Bridge {
    property var commands: []
    property var replies: []
    property var waitReply
    function call(method, args, callback) {
        if (method === "Wait") {
            waitReply = callback
            return
        }
        commands.push(args)
        replies.push(callback)
    }

    function publish(test, snapshot) {
        test.tryVerify(() => !!waitReply)
        const reply = waitReply
        waitReply = null
        reply({value: JSON.stringify(snapshot)})
    }
}
