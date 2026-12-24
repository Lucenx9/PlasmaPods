import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "ListeningModeOsd"

    Pods.Bridge { id: bridge }
    Pods.ModeOsd { id: osd; api: bridge }
    SignalSpy { id: messages; target: osd; signalName: "show" }

    function initTestCase() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo)
    }

    function report(mode, updates = {}) {
        bridge.state = Object.assign({
            current: "buds", status: "ready", osd: true, language: 1,
            device: {settings: {mode: mode}}
        }, updates)
    }

    function test_confirmed_changes() {
        report(4)
        for (const state of ["sent", "unconfirmed"]) {
            const pendingEdits = {mode: {value: 3, state}}
            report(4, {device: {settings: {mode: 4}, pendingEdits}})
        }
        compare(messages.count, 0)
        report(3)
        report(3)
        tryCompare(messages, "count", 1)
        compare(messages.signalArguments[0][0], "Transparency")
        // A change from the stem has no pending request.
        report(2, {language: 2})
        tryCompare(messages, "count", 2)
        compare(messages.signalArguments[1][0], "Riduzione del rumore")
    }
    function init() {
        bridge.state = {}
        messages.clear()
    }

    function test_restart_with_same_pair_data() {
        return [{tag: "restart", revision: 1}, {tag: "downgrade"}]
    }
    function test_restart_with_same_pair(data) {
        report(4, {revision: 42})
        report(2, {revision: data.revision})
        wait(10)
        compare(messages.count, 0)
        report(3, {revision: 2})
        tryCompare(messages, "count", 1)
        compare(messages.signalArguments[0][0], "Transparency")
    }

    function test_reconnect_skipped_by_wait() {
        report(4, {revision: 10, sessionRevision: 1})
        report(2, {revision: 14, sessionRevision: 11})
        wait(10)
        compare(messages.count, 0)
        report(3, {revision: 15, sessionRevision: 11})
        tryCompare(messages, "count", 1)
    }

    function test_no_osd_on_connect_or_when_disabled() {
        report(3)
        report(1, {osd: false})
        report(1)
        report(4, {current: "max"})
        report(2)
        report(0, {status: "offline"})
        report(4)
        report(undefined)
        report(1)
        wait(10)
        compare(messages.count, 0)
    }
}
